//! The bots by which a timed job can send: the bots of its profile, and the bot of the default profile for the chats
//! that a route gives to this profile. A part of `cron.scheduler_preflight`.

use std::cmp::Reverse;

use ferrmes_access::access::ask::{Done, ask, except, make, must, things};
use ferrmes_base::{
    files,
    rules::{
        Call, Rule,
        live::Live,
        macros::{flow, plain},
        values::{AnyPath, HermesPath, Plain, Truth, Tuple, is_true},
    },
};
use serde_json::{Value, json};

use super::log_to;

/// The apps where the number of a thread has a meaning only in its chat.
const THREADS_OF_CHATS: &[&str] = &["telegram", "slack", "matrix", "mattermost"];

const RELAY: &str = "relay";
const TABLES: &str = "cron.scheduler_preflight:_primary_route_tables_for_current_home";
const SHARED: &str = "cron.scheduler_preflight:SharedRouteAdapters";
const PASS: &str = "cron.scheduler_preflight:_RoutePass";

async fn debug(near: &Live<'_>, text: &str) -> Done<()> {
    log_to(near, "cron.scheduler_preflight", "debug", text).await
}

fn resolved(path: &std::path::Path) -> std::path::PathBuf {
    files::resolve(path)
}

async fn expanded(near: &Live<'_>, path: AnyPath) -> Done<std::path::PathBuf> {
    let AnyPath(path) = ask(
        near,
        "os.path:expanduser",
        json!([HermesPath { path: path.0 }]),
    )
    .await?;
    Ok(resolved(&path))
}

/// `_resolved_profile_dir(name)`. An error is the same as no folder.
async fn folder_of(near: &Live<'_>, name: &Value) -> Done<Option<HermesPath>> {
    let find = async {
        let folder = ask(near, "hermes_cli.profiles:get_profile_dir", json!([name])).await?;
        expanded(near, folder).await
    };
    Ok(except(find.await)?.ok().map(|path| HermesPath { path }))
}

/// `_RoutePass.profile_dir(name)`: the folder of a profile, looked up once for one pass.
async fn folder_in_pass(pass: &Live<'_>, name: &Value) -> Done<Option<HermesPath>> {
    let known = pass.part("dirs").await?;
    let found: Option<HermesPath> = known.call("get", [name]).await?;
    if found.is_some() {
        return Ok(found);
    }
    let folder: Option<HermesPath> = ask(
        pass,
        "cron.scheduler_preflight:_resolved_profile_dir",
        json!([name]),
    )
    .await?;
    pass.hold("lock", async {
        match folder {
            None => known.call("get", [name]).await,
            Some(folder) => known.call("setdefault", (name, folder)).await,
        }
    })
    .await
}

/// `_primary_routes(primary_home, strict_managed=…)`: the routes in the settings of the default profile.
async fn read_routes(near: &Live<'_>, home: &HermesPath, is_strict: bool) -> Done<Value> {
    let scope = make(near, "agent.runtime_scope:scope_for_profile", json!([home])).await?;
    let Truth(is_own) = ask(
        near,
        "hermes_cli.profile_env:is_process_home",
        json!([home]),
    )
    .await?;
    let named = json!({"hydrate_secrets": false, "terminal": false, "stamp_home": !is_own});
    let bind = near.other("agent.runtime_scope:bind_state");
    let Plain(layers) = bind
        .within_named("", (scope,), named, async {
            let AnyPath(folder) = ask(near, "os.path:expanduser", json!([home])).await?;
            let named = json!({"strict_managed": is_strict});
            let read = near.other("gateway.config_loader:read_yaml_layers");
            read.call_named("", [HermesPath { path: folder }], named)
                .await
        })
        .await?;
    let mut raw = &layers["profile_routes"];
    if raw.is_null() {
        raw = &layers["gateway"]["profile_routes"];
    }
    if !raw.is_array() {
        return Ok(json!([]));
    }
    let parse = near.other("gateway.profile_routing:parse_profile_routes");
    parse.call("", [Plain(raw.clone())]).await
}

async fn routes_by_name(near: &Live<'_>, home: &HermesPath, is_strict: bool) -> Done<Value> {
    let read = near.other("cron.scheduler_preflight:_primary_routes");
    let named = if is_strict {
        json!({"strict_managed": true})
    } else {
        json!({})
    };
    read.call_named("", [home], named).await
}

/// The routes, and the memory of this pass.
async fn routes_of_pass<'a>(near: &Live<'a>, home: &HermesPath) -> Done<(Value, Live<'a>)> {
    let pass = near
        .other("cron.scheduler_preflight:_ROUTE_PASS")
        .make("get", ())
        .await?;
    let shared = match pass {
        Some(pass) if pass.field::<Truth>("open").await?.0 => pass,
        _ => {
            let routes = routes_by_name(near, home, false).await?;
            return Ok((routes, must(make(near, PASS, json!([])).await?)?));
        }
    };
    let known = async || shared.field::<Value>("routes").await;
    let mut routes = known().await?;
    if !routes.is_null() {
        return Ok((routes, shared));
    }
    match except(routes_by_name(near, home, true).await)? {
        Ok(read) => {
            routes = shared
                .hold("lock", async {
                    if known().await?.is_null() {
                        shared.set("routes", &read).await?;
                    }
                    known().await
                })
                .await?;
        }
        Err(_) => {
            routes = known().await?;
            if routes.is_null() {
                match except(routes_by_name(near, home, false).await)? {
                    Ok(read) => {
                        let now = shared.hold("lock", known()).await?;
                        routes = if now.is_null() { read } else { now };
                    }
                    Err(error) => {
                        routes = known().await?;
                        if routes.is_null() {
                            return Err(error);
                        }
                    }
                }
            }
        }
    }
    Ok((routes, shared))
}

/// The routes of the default profile to this profile, and all routes by which its bot gives a message to a profile.
/// `None` for the second one: they cannot be read. It is `_primary_route_tables_for_current_home()`.
async fn tables(near: &Live<'_>) -> Done<Tuple<(Vec<Value>, Option<Vec<Value>>)>> {
    let read = async {
        let AnyPath(primary) =
            ask(near, "hermes_constants:get_default_hermes_root", json!([])).await?;
        let home = ask(near, "hermes_constants:get_hermes_home", json!([])).await?;
        let home = expanded(near, home).await?;
        if expanded(near, AnyPath(primary.clone())).await? == home {
            return Ok((Vec::new(), Some(Vec::new())));
        }
        let (routes, pass) = routes_of_pass(near, &HermesPath { path: primary }).await?;
        let (mut own, mut dispatched) = (Vec::new(), Vec::new());
        for route in things(near, routes).await? {
            let Truth(is_on) = route.field("enabled").await?;
            if !is_on {
                continue;
            }
            let profile: Value = route.field("profile").await?;
            let folder: Option<HermesPath> = pass.call("profile_dir", [profile]).await?;
            if folder.is_some_and(|folder| folder.path == home) {
                own.push(json!(route));
            }
            if route.field::<Value>("bot_profile").await?.is_null() {
                dispatched.push(json!(route));
            }
        }
        Ok((own, Some(dispatched)))
    };
    let items = match except(read.await)? {
        Ok(tables) => tables,
        Err(error) => {
            let text = format!("primary-gateway profile-route lookup unavailable: {error}");
            debug(near, &text).await?;
            (Vec::new(), None)
        }
    };
    Ok(Tuple { items })
}

/// `with primary_routes_pass():` for the part of the caller.
async fn one_pass(call: &Call) -> Done<()> {
    let near = Live::name(call, PASS);
    let shared = near.part_of("", ()).await?;
    let variable = near.other("cron.scheduler_preflight:_ROUTE_PASS");
    let token = variable.part_of("set", [&shared]).await?;
    let done = call.give::<serde::de::IgnoredAny>(Value::Null).await;
    shared.set("open", false).await?;
    variable.call::<Value>("reset", [token]).await?;
    done.map(drop)
}

/// `_platform_key(platform)`: the name of an app, from the app or from its name.
async fn app_name(platform: &Live<'_>) -> Done<String> {
    let value: Option<Value> = platform.known_field("value").await?;
    let value = match value {
        Some(value) => value,
        None => return Ok(text(platform).await?.to_lowercase()),
    };
    let text: String = ask(platform, "builtins:str", json!([value])).await?;
    Ok(text.to_lowercase())
}

async fn text(thing: &Live<'_>) -> Done<String> {
    ask(thing, "builtins:str", json!([thing])).await
}

async fn has_app(near: &Live<'_>, apps: &Live<'_>, platform: &Live<'_>, name: &str) -> Done<bool> {
    if !apps.is_true().await? {
        return Ok(false);
    }
    let Truth(is_there) = ask(near, "operator:contains", json!([apps, platform])).await?;
    if is_there {
        return Ok(true);
    }
    for app in things(near, json!(apps)).await? {
        if app_name(&app).await? == name {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A value, or what a function gives now.
async fn now<'a>(near: &Live<'a>, field: Option<Live<'a>>) -> Done<Option<Live<'a>>> {
    let Some(field) = field else {
        return Ok(None);
    };
    let Truth(is_function) = ask(near, "builtins:callable", json!([field])).await?;
    if is_function {
        field.make("", ()).await
    } else {
        Ok(Some(field))
    }
}

/// One route of the default profile.
struct Route<'a> {
    route: Live<'a>,
    weight: Value,
}

/// The chat of a timed job, as the routes see it.
struct Place {
    app: String,
    chat: Option<String>,
    thread: Option<String>,
}

impl Place {
    async fn of(near: &Live<'_>, app: String, target: &Live<'_>) -> Done<Self> {
        let id = async |name: &str| {
            let id: Value = target.call("get", [name]).await?;
            Done::Ok(if is_true(&id) {
                Some(ask::<String>(near, "builtins:str", json!([id])).await?)
            } else {
                None
            })
        };
        Ok(Self {
            app,
            chat: id("chat_id").await?,
            thread: id("thread_id").await?,
        })
    }

    async fn is_of(&self, route: &Live<'_>, guild: &Value, person: Option<&str>) -> Done<bool> {
        let app = text(&route.part("platform").await?).await?;
        let named = json!({
            "guild_id": guild, "chat_id": self.chat, "thread_id": self.thread, "user_id": person,
        });
        let Truth(fits) = route.call_named("matches", [app], named).await?;
        Ok(fits)
    }
}

/// `SharedRouteAdapters.serves(platform, target)`: whether the default bot sends the answers of this profile there.
async fn serves(this: &Live<'_>, platform: &Live<'_>, target: Option<Live<'_>>) -> Done<bool> {
    let Some(target) = target else {
        return Ok(false);
    };
    let Some(dispatched) = this.child("_dispatch_routes").await? else {
        return Ok(false);
    };
    if !target.is_true().await? || this.call::<Truth>("owns", [platform]).await?.0 {
        return Ok(false);
    }
    let place = Place::of(this, app_name(platform).await?, &target).await?;
    let has_open_thread = place.thread.is_some() && !THREADS_OF_CHATS.contains(&place.app.as_str());
    let is_telegram = place.app == "telegram";
    let own = things(this, json!(this.child("_routes").await?)).await?;
    for route in &own {
        if text(&route.part("platform").await?).await?.to_lowercase() != place.app {
            continue;
        }
        let chat: Value = route.field("chat_id").await?;
        let thread: Value = route.field("thread_id").await?;
        let person: Value = route.field("user_id").await?;
        if ![&chat, &thread, &person].into_iter().any(is_true)
            || (has_open_thread && thread.as_str() != place.thread.as_deref())
        {
            continue;
        }
        // In Telegram, the private chat with a person has the number of the person.
        let unknown = "None".to_owned();
        let person = (is_true(&person) && is_telegram)
            .then(|| place.chat.as_ref().unwrap_or(&unknown).as_str());
        let guild: Value = route.field("guild_id").await?;
        if !place.is_of(route, &guild, person).await? {
            continue;
        }
        let profile: Value = route.field("profile").await?;
        let person = if is_telegram {
            place.chat.as_deref()
        } else {
            person
        };
        if winner(this, &dispatched, &own, &place, person)
            .await?
            .is_none_or(|winner| winner == profile)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The profile that gets a message from this place. It is `_dispatch_winner(…)`.
async fn winner(
    near: &Live<'_>,
    dispatched: &Live<'_>,
    own: &[Live<'_>],
    place: &Place,
    person: Option<&str>,
) -> Done<Option<Value>> {
    let mut all = Vec::new();
    for route in things(near, json!(dispatched)).await? {
        let weight = route.field("specificity").await?;
        all.push(Route { route, weight });
    }
    for route in own {
        let (route, weight) = (route.part("").await?, route.field("specificity").await?);
        all.push(Route { route, weight });
    }
    all.sort_by_key(|route| Reverse(route.weight.as_i64()));
    for Route { route, .. } in all {
        let guild: Value = route.field("guild_id").await?;
        if place.is_of(&route, &guild, person).await? {
            return route.field("profile").await.map(Some);
        }
    }
    Ok(None)
}

/// `SharedRouteAdapters.owns(platform)`: the profile has a bot of its own for this app.
async fn owns(this: &Live<'_>, platform: &Live<'_>) -> Done<bool> {
    let name = app_name(platform).await?;
    if name == "local" {
        return Ok(false);
    }
    for field in ["_live_own", "_live_owned"] {
        let apps = this.part_of(field, ()).await?;
        if has_app(this, &apps, platform, &name).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `SharedRouteAdapters.get(platform, target, default)`.
async fn adapter<'a>(
    this: &Live<'a>,
    platform: &Live<'a>,
    target: Option<Live<'a>>,
    other: Option<Live<'a>>,
) -> Done<Option<Live<'a>>> {
    if app_name(platform).await? == "local" {
        return Ok(other);
    }
    if this.call::<Truth>("owns", [platform]).await?.0 {
        let own = this.part_of("_live_own", ()).await?;
        return own.make("get", (platform, other)).await;
    }
    let primary = this.part("_primary").await?;
    let found = primary.make("get", [platform]).await?;
    if found.is_some() && this.call::<Truth>("serves", (platform, target)).await?.0 {
        return Ok(found);
    }
    Ok(other)
}

/// `SharedRouteAdapters.__init__(…)`.
async fn start(call: &Call) -> Done<()> {
    let this = Live::argument(call, "self");
    let given = |name| Live::optional(call, name);
    this.set("_own", given("own_adapters")).await?;
    let owned = match given("owned") {
        Some(owned) => {
            let Truth(is_function) = ask(&this, "builtins:callable", json!([owned])).await?;
            let is_ready = is_function
                || owned
                    .is_one_of(&[
                        "builtins:set",
                        "builtins:frozenset",
                        "builtins:list",
                        "builtins:tuple",
                        "builtins:dict",
                    ])
                    .await?;
            if is_ready {
                Some(owned)
            } else {
                make(&this, "builtins:tuple", json!([owned])).await?
            }
        }
        None => None,
    };
    this.set("_owned", owned).await?;
    match given("primary_adapters") {
        Some(primary) => this.set("_primary", primary).await?,
        None => this.set("_primary", json!({})).await?,
    }
    let list = async |routes: Option<Live<'_>>| match routes {
        Some(routes) => ask::<Value>(&this, "builtins:list", json!([routes])).await,
        None => Ok(json!([])),
    };
    this.set("_routes", list(given("routes")).await?).await?;
    let mut dispatched = given("dispatch_routes");
    let unread = this.other("cron.scheduler_preflight:_READ_DISPATCH_ROUTES");
    if let Some(routes) = &dispatched
        && routes.same(&unread).await?
    {
        dispatched = must(make(&this, TABLES, json!([])).await?)?.item(1).await?;
    }
    let dispatched = match dispatched {
        Some(routes) => list(Some(routes)).await?,
        None => Value::Null,
    };
    this.set("_dispatch_routes", dispatched).await
}

/// `shared_route_adapters_for_current_home(primary_adapters, own_adapters, owned)`.
async fn shared<'a>(
    near: &Live<'a>,
    primary: Option<&Live<'a>>,
    own: Option<&Live<'a>>,
    owned: Option<&Live<'a>>,
) -> Done<Live<'a>> {
    let tables = must(make(near, TABLES, json!([])).await?)?;
    let (routes, dispatched) = (tables.item(0).await?, tables.item(1).await?);
    let named = json!({"dispatch_routes": dispatched, "own_adapters": own, "owned": owned});
    near.other(SHARED)
        .part_of_named("", (primary, routes), named)
        .await
}

/// `shared_route_serves(target)`: the chat gets its answers from the default bot, also when its own bot is not known.
async fn is_shared_chat(near: &Live<'_>, target: &Live<'_>) -> Done<bool> {
    let tables = must(make(near, TABLES, json!([])).await?)?;
    let (routes, dispatched) = (tables.item(0).await?, tables.item(1).await?);
    let named = json!({"dispatch_routes": dispatched});
    let shared = near
        .other(SHARED)
        .part_of_named("", (json!({}), routes), named)
        .await?;
    let platform = target.part_of("__getitem__", ["platform"]).await?;
    if !shared.call::<Truth>("serves", (&platform, target)).await?.0 {
        return Ok(false);
    }
    let connected = async {
        let config = must(make(near, "gateway.config:load_gateway_config", json!([])).await?)?;
        config.make("get_connected_platforms", ()).await
    };
    let connected = match except(connected.await)? {
        Ok(connected) => connected,
        Err(error) => {
            let text = format!("shared-route check: gateway config unavailable: {error}");
            debug(near, &text).await?;
            return Ok(true);
        }
    };
    let name = app_name(&platform).await?;
    if let Some(connected) = connected
        && connected.is_true().await?
    {
        for app in things(near, json!(connected)).await? {
            let app = app_name(&app).await?;
            if app != "local" && app == name {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// Whether there is a bot for an app that needs a login.
async fn has_login(
    near: &Live<'_>,
    adapters: Option<Live<'_>>,
    owned: Option<Live<'_>>,
) -> Done<bool> {
    if let Some(owned) = owned
        && owned.is_true().await?
    {
        return Ok(true);
    }
    let Some(adapters) = adapters else {
        return Ok(false);
    };
    if !adapters.is_true().await? {
        return Ok(false);
    }
    for app in things(near, json!(adapters)).await? {
        let value: Option<Value> = app.known_field("value").await?;
        let is_local = match value {
            Some(value) => value == "local",
            None => app.field::<Value>("").await? == "local",
        };
        if !is_local {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `cron_default_provider(cfg)`.
pub fn default_provider(settings: &Value) -> String {
    let provider = &settings["cron"]["model_provider"];
    let text = ferrmes_base::rules::values::to_text(provider).unwrap_or_default();
    if is_true(provider) {
        ferrmes_base::python::strip(&text).to_owned()
    } else {
        String::new()
    }
}

const OWN_BOTS: &str = "cron.scheduler_preflight:_resolve_own_adapters";

pub const RULES: &[Rule] = &[
    plain!(
        "cron.scheduler_preflight:cron_default_provider",
        &[],
        |call, cfg: Plain| default_provider(&cfg.0)
    ),
    flow!(
        "cron.scheduler_preflight:_RoutePass.__init__",
        |call| async {
            let this = Live::argument(call, "self");
            this.set("open", true).await?;
            this.set("routes", Value::Null).await?;
            this.set("dirs", json!({})).await?;
            let lock = make(&this, "threading:Lock", json!([])).await?;
            this.set("lock", lock).await
        }
    )
    .keeps(&["self"]),
    flow!(
        "cron.scheduler_preflight:_RoutePass.profile_dir",
        |call, name: Value| async {
            let this = Live::argument(call, "self");
            folder_in_pass(&this, &name).await
        }
    )
    .keeps(&["self"]),
    flow!("cron.scheduler_preflight:primary_routes_pass", |call| {
        one_pass(call)
    }),
    flow!(
        "cron.scheduler_preflight:_resolved_profile_dir",
        |call, name: Value| async { folder_of(&Live::name(call, PASS), &name).await }
    ),
    flow!(
        "cron.scheduler_preflight:_primary_route_tables_for_current_home",
        |call| async { tables(&Live::name(call, PASS)).await }
    ),
    flow!(
        "cron.scheduler_preflight:_primary_routes",
        |call, primary_home: HermesPath, strict_managed: Truth| async {
            read_routes(&Live::name(call, PASS), &primary_home, strict_managed.0).await
        }
    ),
    flow!("cron.scheduler_preflight:_platform_key", |call| async {
        app_name(&Live::argument(call, "platform")).await
    }),
    flow!(
        "cron.scheduler_preflight:SharedRouteAdapters.__init__",
        |call| { start(call) }
    )
    .keeps(&["self"]),
    flow!(
        "cron.scheduler_preflight:SharedRouteAdapters._live_own",
        |call| async {
            let this = Live::argument(call, "self");
            match now(&this, this.child("_own").await?).await? {
                Some(own) => Ok(json!(own)),
                None => Ok(json!({})),
            }
        }
    )
    .keeps(&["self"]),
    flow!(
        "cron.scheduler_preflight:SharedRouteAdapters._live_owned",
        |call| async {
            let this = Live::argument(call, "self");
            match now(&this, this.child("_owned").await?).await? {
                Some(owned) => Ok(json!(owned)),
                None => Ok(json!(Tuple {
                    items: Vec::<Value>::new()
                })),
            }
        }
    )
    .keeps(&["self"]),
    flow!(
        "cron.scheduler_preflight:SharedRouteAdapters.__bool__",
        |call| async {
            let this = Live::argument(call, "self");
            let relay = this.part_of("relay_adapters", ()).await?;
            Done::Ok(
                relay.is_true().await?
                    || (this.part("_primary").await?.is_true().await?
                        && this.part("_routes").await?.length().await? > 0),
            )
        }
    )
    .keeps(&["self"]),
    flow!(
        "cron.scheduler_preflight:SharedRouteAdapters.relay_adapters",
        |call| async {
            let this = Live::argument(call, "self");
            let platform = this
                .other("gateway.config:Platform")
                .part_of("", [RELAY])
                .await?;
            let relay = this
                .part("_primary")
                .await?
                .make("get", [&platform])
                .await?;
            Done::Ok(match relay {
                Some(relay) => json!({"$map": [[platform, relay]]}),
                None => json!({}),
            })
        }
    )
    .keeps(&["self"]),
    flow!(
        "cron.scheduler_preflight:SharedRouteAdapters.owns",
        |call| async {
            owns(
                &Live::argument(call, "self"),
                &Live::argument(call, "platform"),
            )
            .await
        }
    )
    .keeps(&["self"]),
    flow!(
        "cron.scheduler_preflight:SharedRouteAdapters.get",
        |call| async {
            adapter(
                &Live::argument(call, "self"),
                &Live::argument(call, "platform"),
                Live::optional(call, "target"),
                Live::optional(call, "default"),
            )
            .await
        }
    )
    .keeps(&["self"]),
    flow!(
        "cron.scheduler_preflight:SharedRouteAdapters.serves",
        |call| async {
            serves(
                &Live::argument(call, "self"),
                &Live::argument(call, "platform"),
                Live::optional(call, "target"),
            )
            .await
        }
    )
    .keeps(&["self"]),
    flow!(
        "cron.scheduler_preflight:shared_route_adapters_for_current_home",
        |call| async {
            shared(
                &Live::name(call, PASS),
                Live::optional(call, "primary_adapters").as_ref(),
                Live::optional(call, "own_adapters").as_ref(),
                Live::optional(call, "owned").as_ref(),
            )
            .await
        }
    ),
    flow!(
        "cron.scheduler_preflight:_resolve_own_adapters",
        |call| async {
            let Some(own) = Live::optional(call, "own_adapters") else {
                return Ok(Value::Null);
            };
            let Truth(is_function) = ask(&own, "builtins:callable", json!([own])).await?;
            if !is_function {
                return Ok(json!(own));
            }
            Ok(match own.make("", ()).await? {
                Some(own) => json!(own),
                None => json!({}),
            })
        }
    ),
    flow!(
        "cron.scheduler_preflight:cron_delivery_adapters",
        |call| async {
            let near = Live::name(call, PASS);
            let own = Live::optional(call, "own_adapters");
            if let Some(primary) = Live::optional(call, "primary_adapters")
                && primary.is_true().await?
            {
                let named = json!({"own_adapters": own, "owned": Live::optional(call, "owned")});
                let shared = near
                    .other("cron.scheduler_preflight:shared_route_adapters_for_current_home")
                    .part_of_named("", [primary], named)
                    .await?;
                if shared.is_true().await? {
                    return Ok(Some(shared));
                }
            }
            make(&near, OWN_BOTS, json!([own])).await
        }
    ),
    flow!(
        "cron.scheduler_preflight:has_credential_platform",
        |call| async {
            has_login(
                &Live::name(call, PASS),
                Live::optional(call, "adapters"),
                Live::optional(call, "owned"),
            )
            .await
        }
    ),
    flow!(
        "cron.scheduler_preflight:shared_route_serves",
        |call| async {
            is_shared_chat(&Live::name(call, PASS), &Live::argument(call, "target")).await
        }
    ),
];
