//! Old chats of this computer, from before a gateway kept them. Only the owner of the computer can take one over. It
//! keeps its id, and nobody copies its messages.

use serde_json::{Map, Value, json};

use super::super::{
    discard::storage,
    history::is_history,
    loose::{is_text, text},
    picker::{has, is_native},
    step::{Step, is_a, new, read, reason, refusal},
};
use super::{
    create::{of_policy, parse, replace, with_changes},
    restore::{RESTORE, source},
};
use crate::gateway::{
    python::{json_dumps, repr, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Tuple, is_true, members},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.session_local_migration:bind_native_transport",
        |call| {
            let authority = Live::argument(&call, "authority");
            let actor = Live::argument(&call, "actor");
            let bound = bind(&authority, &actor, &call.get("identity")?).await;
            bound.map(|()| Value::Null)
        }
    ),
    function!(
        "gateway.session_local_migration:unbind_native_transport",
        |call| {
            let authority = Live::argument(&call, "authority");
            let actor = Live::argument(&call, "actor");
            let unbind = async {
                if let Some(natives) = authority.child(NATIVES).await? {
                    let id: Value = actor.field("transport_id").await?;
                    natives.call::<Value>("pop", (id, Value::Null)).await?;
                }
                Ok(Value::Null)
            };
            unbind.await
        }
    ),
    function!("gateway.session_local_migration:legacy_row", |call| {
        stored_row(&Live::argument(&call, "row")).await
    }),
    function!(
        "gateway.session_local_migration:resolve_local_target",
        |call| {
            let authority = Live::argument(&call, "authority");
            let actor = Live::argument(&call, "actor");
            find(&authority, &actor, &call.get("sid")?).await
        }
    ),
    function!("gateway.session_local_migration:_adoptable_cwd", |call| {
        let row = Live::argument(&call, "row");
        folder(&row, call.get("value")?).await
    }),
    function!(
        "gateway.session_local_migration:legacy_launch_params",
        |call| {
            let launch = launch(&Live::argument(&call, "row")).await;
            launch.map(|launch| json!(Tuple { items: launch }))
        }
    ),
    function!("gateway.session_local_migration:bot_chat_row", |call| {
        match Live::optional(&call, "row") {
            Some(row) => is_bot_chat(&row).await,
            None => Ok(false),
        }
    }),
    function!(
        "gateway.session_local_migration:canonical_bot_chat",
        |call| {
            let store = Live::argument(&call, "store");
            let row = Live::optional(&call, "row");
            is_the_bot_chat(&store, &call.get("session_id")?, row.as_ref()).await
        }
    ),
    Rule::plain(
        "gateway.session_local_migration:managed_workers_on",
        &[],
        |call| Some(has_workers(&call.get("config")?).into()),
    ),
    function!("gateway.session_local_migration:desktop_bot_chat", |call| {
        let authority = Live::argument(&call, "authority");
        let policy = Live::argument(&call, "policy");
        let moved = on_desktop(&authority, &call.get("session_id")?, &policy).await;
        moved.map(|moved| json!(moved.as_ref().unwrap_or(&policy)))
    }),
    function!(
        "gateway.session_local_migration:composer_pick_holds",
        |call| {
            let config = Live::argument(&call, "config");
            let row = Live::optional(&call, "row");
            is_pick_good(row.as_ref(), &config).await
        }
    ),
    function!(BOT_LAUNCH, |call| {
        let row = Live::argument(&call, "row");
        let config = Live::argument(&call, "config");
        let launch = (call.get("params")?, call.get("api_mode")?);
        let launch = bot_launch(&row, launch, &config).await;
        launch.map(|launch| json!(Tuple { items: launch }))
    }),
    function!("gateway.session_local_migration:follow_bot_chat", |call| {
        let given = Follow {
            authority: Live::argument(&call, "authority"),
            id: call.get("session_id")?,
            policy: Live::argument(&call, "policy"),
            profile: Live::argument(&call, "live"),
            picked: Live::argument(&call, "picked"),
        };
        let policy = given.policy().await;
        policy.map(|policy| json!(policy.as_ref().unwrap_or(&given.policy)))
    }),
    function!(
        "gateway.session_local_migration:_route_is_usage_stamp",
        |call| is_only_stamp(&Live::argument(&call, "row")).await
    ),
    Rule::plain(
        "gateway.session_local_migration:_profile_default",
        &[],
        |call| Some(default_model(&call.get("model_cfg")?).into()),
    ),
    function!(
        "gateway.session_local_migration:_configured_owner",
        |call| {
            let config = Live::argument(&call, "config");
            owner_of(&call.get("saved")?, &config).await
        }
    ),
    function!("gateway.session_local_migration:_endpoint_owner", |call| {
        let config = Live::argument(&call, "config");
        provider_of(&call.get("saved")?, &config).await
    }),
    function!(
        "gateway.session_local_migration:adopts_client_history",
        |call| {
            let authority = Live::argument(&call, "authority");
            let actor = Live::argument(&call, "actor");
            may_take(&authority, &actor, &Live::argument(&call, "row")).await
        }
    ),
    function!(ADOPT, |call| {
        let given = Adoption {
            authority: Live::argument(&call, "authority"),
            actor: Live::argument(&call, "actor"),
            row: Live::argument(&call, "row"),
        };
        given.adopt().await
    }),
    function!("gateway.session_local_migration:writer_held", |call| {
        let held = is_held(&Live::argument(&call, "entry")).await;
        held.map(|held| json!(held))
    }),
    function!(
        "gateway.session_local_migration:registry_unprovable",
        |call| {
            drop(call);
            Ok(json!(no_registry()))
        }
    ),
];

const ADOPT: &str = "gateway.session_local_migration:adopt_legacy_session";
const BOT_LAUNCH: &str = "gateway.session_local_migration:legacy_bot_chat_launch";
/// The field of an owner with the clients that the owner of this computer started.
const NATIVES: &str = "_native_legacy_transports";
/// The title of the chat that the desktop app always shows.
const BOT_CHAT: &str = "Bot Chat";
/// The labels of the chats of a terminal.
const TERMINALS: [&str; 2] = ["cli", "tui"];
const ROUTES: &str = "gateway.session_route_identity";

type Fields = Map<String, Value>;

/// The settings with which a chat starts, and how the program talks to the model.
type Launch = (Fields, Value);

/// `str(value or "").strip()`.
fn trimmed(value: Option<&Value>) -> String {
    value.map_or_else(String::new, |value| strip(&text(value)).to_owned())
}

/// The text without the space around it. Another kind of value and an empty text give none.
fn some_text(value: Option<&Value>) -> Option<&str> {
    let text = strip(value?.as_str()?);
    (!text.is_empty()).then_some(text)
}

// ---- Who can take an old chat over ----

async fn bind(authority: &Live<'_>, actor: &Live<'_>, identity: &Fields) -> Step<()> {
    let owner: Tuple<(Value, Value)> = read(authority, &["profile_id", "instance_id"]).await?;
    let (profile, instance) = owner.items;
    let get = |name| identity.get(name).unwrap_or(&Value::Null);
    let is_ours = get("provider") == "local"
        && *get("profile_id") == profile
        && *get("instance_id") == instance;
    let person: Tuple<(Value, Value, Value)> =
        read(actor, &["subject", "profile_id", "transport_id"]).await?;
    let (subject, of_profile, id) = person.items;
    // The owner who signed in with a browser is the same person.
    let host = "gateway.owner_identity:host_owner_subject";
    let is_owner = is_ours || subject == authority.function::<Value>(host, ()).await?;
    if !is_owner || of_profile != profile || !has(actor, "session:create").await? {
        return Ok(());
    }
    if authority.child(NATIVES).await?.is_none() {
        authority.set(NATIVES, json!({})).await?;
    }
    let natives = authority.part(NATIVES).await?;
    natives.call::<Value>("__setitem__", (id, actor)).await?;
    Ok(())
}

/// The columns that decide whose chat it is.
async fn stored_row(row: &Live<'_>) -> Step<Value> {
    let names = [
        "source",
        "user_id",
        "session_key",
        "chat_id",
        "origin",
        "profile_name",
    ];
    let row: Tuple<(Value, Value, Value, Value, Value, Value)> = read(row, &names).await?;
    let (source, user, key, chat, origin, profile) = row.items;
    let origin = match origin {
        Value::Null => Value::Null,
        origin => json_dumps(&origin)
            .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))?
            .into(),
    };
    Ok(json!({
        "source": source, "user_id": user, "session_key": key, "chat_id": chat, "origin_json": origin,
        "profile_name": profile,
    }))
}

/// The stored chat with this id as a client can use it. An old chat goes to the client.
async fn find(authority: &Live<'_>, actor: &Live<'_>, id: &Value) -> Step<Value> {
    let store = storage(authority).await?;
    let Some(row) = store.make("sessions.get", [id]).await? else {
        return Err(refusal("not_found"));
    };
    let chat: Value = row.field("chat_id").await?;
    let is_part = is_true(&chat);
    let named = json!({"lineage_of": is_part.then_some(id)});
    let marks = store.part_of_named(
        "bindings.binding_marks",
        [if is_part { &chat } else { id }],
        named,
    );
    let fields = ["policy", "legacy", "lineage_owner"];
    let marks: Tuple<(Value, Value, Value)> = read(&marks.await?, &fields).await?;
    let (policy, legacy, owner) = marks.items;
    let is_bound = is_true(&policy) || is_true(&legacy);
    // A copy of the id of a chat does not prove that this one is a part of it.
    if is_bound && is_part && owner != chat {
        return Err(refusal("storage_unavailable"));
    }
    if is_bound || text(&chat).starts_with("local-") {
        let profile: Value = authority.field("profile_id").await?;
        let make = authority.other("gateway.session_contract:SessionRef");
        let place = make.part_of("", (profile, &chat)).await?;
        let args = (actor, &place, "session:read");
        authority.call::<Value>("authorize", args).await?;
        if is_bound {
            return authority.function(RESTORE, (authority, &chat)).await;
        }
        return Ok(json!(place));
    }
    authority.function(ADOPT, (authority, actor, row)).await
}

/// Whether the old chat comes from a phone app of the owner, so that a client can go on with it.
async fn may_take(authority: &Live<'_>, actor: &Live<'_>, row: &Live<'_>) -> Step<bool> {
    let rule = owner_rule(authority).await?;
    let columns = stored_row(row).await?;
    let is_app = "session_rules.legacy_local:client_history_row";
    if !is_true(&row.function(is_app, (&columns, &rule)).await?) {
        return Ok(false);
    }
    let id: Value = row.field("session_id").await?;
    if let Some(live) = authority.make("sessions.get", [id]).await?
        && !is_history(&live).await?
    {
        return Ok(false);
    }
    if !is_native(authority, actor).await? {
        return Ok(false);
    }
    match check_owner(authority, actor, columns, &rule).await {
        Err(error) if reason(&error).is_some() => Ok(false),
        checked => checked.map(|()| true),
    }
}

async fn owner_rule(authority: &Live<'_>) -> Step<Value> {
    let rule = authority.other("gateway.session_persistence:owner_rule");
    Ok(json!(rule.make("", ()).await?))
}

async fn check_owner(
    authority: &Live<'_>,
    actor: &Live<'_>,
    columns: Value,
    rule: &Value,
) -> Step<()> {
    let store = storage(authority).await?;
    let owner: Value = store.call("sessions.store_owner", ()).await?;
    let subject: Value = actor.field("subject").await?;
    let check = authority.other("session_rules.legacy_local:validate_legacy_row");
    let named = json!({"subject": subject, "rule": rule});
    check
        .call_named::<Value>("", (owner, columns), named)
        .await?;
    Ok(())
}

// ---- How the old chat goes on ----

async fn saved_settings(row: &Live<'_>) -> Step<Fields> {
    let config: Value = row.field("model_config").await?;
    let read = "persistence.conversation.sessions:parse_model_config";
    row.function(read, [config]).await
}

/// The folder of the chat, when this computer still has it. Else the chat goes on in the folder of the profile.
async fn folder(row: &Live<'_>, value: Value) -> Step<Option<Value>> {
    if let Some(path) = value.as_str().filter(|path| path.starts_with('/')) {
        let path = row.other("pathlib:Path").part_of("", [path]).await?;
        match path.call::<bool>("is_dir", ()).await {
            Ok(true) => return Ok(Some(value)),
            Ok(false) => {}
            // This computer cannot start there.
            Err(error) if is_a(row, &error, &["builtins:OSError"]).await? => {}
            Err(error) => return Err(error),
        }
    }
    if is_true(&value) {
        let id: Value = row.field("session_id").await?;
        tracing::warn!(
            "legacy session {}: saved cwd {} is not an existing directory on this host; adopting on the profile's cwd",
            text(&id),
            repr(&value)
        );
    }
    Ok(None)
}

/// The settings of the chat from before, and not those that its profile has now.
async fn launch(row: &Live<'_>) -> Step<Launch> {
    let names = ["model", "cwd", "source", "billing_base_url"];
    let columns: Tuple<(Value, Value, Value, Value)> = read(row, &names).await?;
    let (model, cwd, source, billing_url) = columns.items;
    let mut params = Fields::new();
    let mut add = |name: &str, value: Value| params.insert(name.to_owned(), value);
    if is_true(&model) {
        add("model", model);
    }
    let mut place = folder(row, cwd).await?;
    let saved = saved_settings(row).await?;
    let mut route = route(row, &billing_url).await?;
    let is_custom = |route: &Fields| {
        let provider = route.get("provider").and_then(Value::as_str);
        provider.is_some_and(|name| name.to_lowercase() == "custom")
    };
    if route
        .get("provider")
        .is_some_and(|provider| provider != "custom")
        && let Some(url) = route.get("base_url")
    {
        let split = row.other("urllib.parse:urlsplit");
        let scheme: String = split.part_of("", [url]).await?.field("scheme").await?;
        if !["", "http", "https"].contains(&scheme.as_str()) {
            // A provider has such an address for itself, and nobody can choose it.
            route.shift_remove("base_url");
        }
    }
    if is_custom(&route) && !route.contains_key("base_url") {
        // An older app wrote this when it did not know the name. It is no route.
        route.shift_remove("provider");
        route.shift_remove("api_mode");
    }
    if source == "acp" && place.is_none() {
        // An older editor chat has its folder only there.
        place = folder(row, saved.get("cwd").cloned().unwrap_or_default()).await?;
    }
    if let Some(place) = place {
        add("cwd", place);
    }
    for name in ["provider", "base_url"] {
        if let Some(value) = route.get(name) {
            add(name, value.clone());
        }
    }
    let effort = match saved.get("reasoning_config") {
        Some(Value::Object(effort)) if effort.get("enabled") == Some(&false.into()) => {
            "none".into()
        }
        Some(Value::Object(effort)) => effort.get("effort").cloned().unwrap_or_default(),
        effort => effort.cloned().unwrap_or_default(),
    };
    if is_text(&effort) {
        let known = "hermes_constants:parse_reasoning_effort";
        if !row.function::<Value>(known, [&effort]).await?.is_null() {
            add("reasoning", effort);
        }
    }
    if let Some(tier) = saved.get("service_tier").filter(|tier| is_text(tier)) {
        let known = "agent.fast_mode:parse_exact_service_tier";
        match row.function::<Value>(known, [tier]).await {
            Ok(_) => {
                add("service_tier", tier.clone());
            }
            Err(error) if is_a(row, &error, &["builtins:ValueError"]).await? => {}
            Err(error) => return Err(error),
        }
    }
    let mode = route.shift_remove("api_mode").unwrap_or_default();
    Ok((params, mode))
}

/// The provider, the address and the mode that the chat used.
async fn route(row: &Live<'_>, billing_url: &Value) -> Step<Fields> {
    let stamps: Tuple<(Value, Value)> = read(row, &["model_config", "billing_provider"]).await?;
    let (config, provider) = stamps.items;
    let get = row.other("persistence.gateway.routing:gateway_runtime");
    let named = json!({"billing_provider": provider, "billing_base_url": billing_url});
    let runtime = get.part_of_named("", [config], named).await?;
    let mut route = Fields::new();
    for name in ["provider", "base_url", "api_mode"] {
        let value: Value = runtime.field(name).await?;
        if let Some(value) = some_text(Some(&value)) {
            route.insert(name.to_owned(), value.into());
        }
    }
    if !route.contains_key("base_url")
        && let Some(url) = some_text(Some(billing_url))
    {
        route.insert("base_url".to_owned(), url.into());
        // An address without a provider never goes with the provider of the profile.
        route
            .entry("provider".to_owned())
            .or_insert_with(|| "custom".into());
    }
    Ok(route)
}

// ---- The chat of the desktop app ----

/// Whether the chat follows the settings of its profile.
async fn is_bot_chat(row: &Live<'_>) -> Step<bool> {
    let saved = saved_settings(row).await?;
    if saved.get("follow_profile_config") == Some(&true.into()) {
        return Ok(true);
    }
    has_bot_title(row).await
}

async fn has_bot_title(row: &Live<'_>) -> Step<bool> {
    let title: Value = row.field("title").await?;
    Ok(strip(&text(&title)) == BOT_CHAT)
}

/// Whether it is the chat that the desktop app shows, or a later part of it. The title can stay with an earlier part.
async fn is_the_bot_chat(store: &Live<'_>, id: &Value, row: Option<&Live<'_>>) -> Step<bool> {
    let has_title = match row {
        Some(row) => has_bot_title(row).await?,
        None => match store.make("sessions.get", [id]).await? {
            Some(row) => has_bot_title(&row).await?,
            None => false,
        },
    };
    if has_title {
        return Ok(true);
    }
    let Some(titled) = store.make("sessions.get_by_title", [BOT_CHAT]).await? else {
        return Ok(false);
    };
    let titled: Value = titled.field("session_id").await?;
    let line = store.part_of("bindings.conversation_ids", [id]).await?;
    if line.call("__contains__", [&titled]).await? {
        return Ok(true);
    }
    let line = store.part_of("lineage.chain", [titled]).await?;
    line.call("__contains__", [id]).await
}

/// Whether the turns of the chats run in other programs. Such a program knows only the terminal.
fn has_workers(config: &Value) -> bool {
    config["gateway"]["managed_workers"] == true
}

/// The settings of the chat of the desktop app, when a terminal started it. `None` keeps them.
async fn on_desktop<'a>(
    authority: &Live<'a>,
    id: &Value,
    policy: &Live<'a>,
) -> Step<Option<Live<'a>>> {
    let names = ["ignore_user_config", "source", "platform"];
    let fields: Tuple<(Value, String, Value)> = read(policy, &names).await?;
    let (is_bare, source, platform) = fields.items;
    if is_true(&is_bare) || !TERMINALS.contains(&source.as_str()) {
        return Ok(None);
    }
    let surfaces: Fields = of_policy(policy, "SURFACES").field("").await?;
    if surfaces.get(&source) != Some(&platform) {
        return Ok(None);
    }
    if has_workers(&policy.call("config", ()).await?) {
        return Ok(None);
    }
    let store = "gateway.session_local_migration:authority_persistence";
    let store = authority.other(store).part_of("", [authority]).await?;
    if !is_the_bot_chat(&store, id, None).await? {
        return Ok(None);
    }
    let names = ["request_json", "editor_mcp_json", "config_json", "toolsets"];
    let fields: Tuple<(String, Value, String, Value)> = read(policy, &names).await?;
    let (request, editor, config, mut tools) = fields.items;
    if parse(&request)?.get("toolsets").is_none() && editor.is_null() {
        let config = parse(&config)?;
        let off = "agent.skill_utils:parse_config_string_list";
        let off = policy.function(off, [&config["agent"]["disabled_toolsets"]]);
        let off: Vec<String> = off.await?;
        let of_clients = policy.other("tools.toolsets:CLIENT_SURFACE_TOOLSETS");
        let of_clients: Vec<String> = policy.function("builtins:list", [of_clients]).await?;
        let own = members(&tools).cloned().unwrap_or_default();
        let mut all: Vec<_> = own.iter().map(text).collect();
        let is_on = |tool: &String| tool == "desktop_ui" || !off.contains(tool);
        all.extend(of_clients.into_iter().filter(is_on));
        all.sort();
        all.dedup();
        tools = json!(Tuple { items: all });
    }
    let changes = json!({"source": "gui", "platform": surfaces["gui"], "toolsets": tools});
    replace(policy, changes).await.map(Some)
}

/// Whether the model that a person chose for the chat still counts: until the profile gets another one.
async fn is_pick_good(row: Option<&Live<'_>>, config: &Live<'_>) -> Step<bool> {
    let saved = match row {
        Some(row) => saved_settings(row).await?,
        None => Fields::new(),
    };
    let Some(before) = saved
        .get("composer_override_profile")
        .and_then(Value::as_object)
    else {
        return Ok(false);
    };
    let before = (
        trimmed(before.get("model")),
        trimmed(before.get("provider")),
    );
    Ok(target(config).await? == json!(Tuple { items: before }))
}

/// The model and the provider of a profile.
async fn target(config: &Live<'_>) -> Step<Value> {
    of_policy(config, "profile_target").call("", [config]).await
}

/// The chat of the desktop app follows its profile, except for a model that a person chose.
async fn bot_launch(row: &Live<'_>, launch: Launch, config: &Live<'_>) -> Step<Launch> {
    let (mut params, mut mode) = launch;
    if !is_bot_chat(row).await? {
        return Ok((params, mode));
    }
    if !params.contains_key("model") || !is_pick_good(Some(row), config).await? {
        params.retain(|name, _| name == "cwd" || name == "source");
        mode = Value::Null;
    }
    params.insert("follow_profile_config".to_owned(), true.into());
    Ok((params, mode))
}

/// A client opens the chat of the desktop app, which an older version kept with fixed settings.
struct Follow<'a> {
    authority: Live<'a>,
    id: Value,
    policy: Live<'a>,
    /// The settings of the profile now.
    profile: Live<'a>,
    /// The names of the settings that a person changed in the chat.
    picked: Live<'a>,
}

impl<'a> Follow<'a> {
    /// The settings that follow the profile. `None` keeps them as they are.
    async fn policy(&self) -> Step<Option<Live<'a>>> {
        let names = ["follows_profile", "ignore_user_config"];
        let fixed: Tuple<Vec<Value>> = read(&self.policy, &names).await?;
        if fixed.items.iter().any(is_true) {
            return Ok(None);
        }
        let request: String = self.policy.field("request_json").await?;
        if parse(&request)?.get("follow_profile_config").is_some() {
            return Ok(None);
        }
        let store = storage(&self.authority).await?;
        let row = store.make("sessions.get", [&self.id]).await?;
        let is_bot = match &row {
            Some(row) => is_bot_chat(row).await?,
            None => false,
        };
        if !is_bot {
            let titled = store.make("sessions.get_by_title", [BOT_CHAT]).await?;
            let Some(titled) = titled else {
                return Ok(None);
            };
            let titled: Value = titled.field("session_id").await?;
            let line = store.part_of("bindings.conversation_ids", [&self.id]);
            if !line.await?.call("__contains__", [titled]).await? {
                return Ok(None);
            }
        }
        let has_picked = async |name: &str| self.picked.call("__contains__", [name]).await;
        let profile = of_policy(&self.policy, "present_sections");
        let profile = profile.part_of("", [&self.profile]).await?;
        let json: String = self.policy.field("config_json").await?;
        let config = parse(&json)?;
        let mut changes = Fields::new();
        let model = config.get("model");
        let is_fixed = model.is_none_or(|model| model["selection_profile"].is_null());
        if is_pick_good(row.as_ref(), &profile).await? || (has_picked("model").await? && is_fixed) {
            // It counts until the profile gets another model or provider.
            let target = target(&profile).await?;
            let mut model = match model {
                None => Fields::new(),
                Some(Value::Object(model)) => model.clone(),
                Some(_) => {
                    let why = "the model of the chat is no dictionary";
                    return Err(HermesError::new("builtins:TypeError", why));
                }
            };
            model.insert("selection_profile".to_owned(), json!(members(&target)));
            changes.insert("model".to_owned(), model.into());
        }
        let pins = config.get("session_pins").and_then(Value::as_object);
        let mut pins = pins.cloned().unwrap_or_default();
        if !pins.get("reasoning").is_some_and(Value::is_boolean) && has_picked("reasoning").await? {
            pins.insert("reasoning".to_owned(), true.into());
            changes.insert("session_pins".to_owned(), pins.into());
        }
        changes.insert("follow_adopted".to_owned(), true.into());
        let config = with_changes(&self.policy, &json, changes.into(), false).await?;
        replace(&self.policy, json!({"config_json": config}))
            .await
            .map(Some)
    }
}

// ---- The provider of the old chat ----

/// Whether the chat knows its provider only from the last bill. A person did not choose it.
async fn is_only_stamp(row: &Live<'_>) -> Step<bool> {
    let saved = saved_settings(row).await?;
    if is_true(
        &saved.get("gateway_runtime").map_or(Value::Null, |runtime| {
            runtime.get("provider").cloned().unwrap_or_default()
        }),
    ) {
        return Ok(false);
    }
    let has = |name| some_text(saved.get(name)).is_some();
    if has("provider") || has("base_url") {
        return Ok(false);
    }
    let provider: Value = row.field("billing_provider").await?;
    Ok(strip(&text(&provider)).to_lowercase() == "custom")
}

fn default_model(model: &Value) -> String {
    match model {
        Value::Object(model) => trimmed(model.get("default")),
        model => trimmed(Some(model)),
    }
}

/// The name of the provider and its address, as the settings have them.
async fn resolved(route: impl Into<Value>, config: &Live<'_>) -> Step<(Value, Value)> {
    let resolve = format!("{ROUTES}:resolved_route");
    let route: Value = route.into();
    let route: Tuple<_> = config.function(&resolve, (route, config)).await?;
    Ok(route.items)
}

async fn is_same_route(one: &Value, other: Value, config: &Live<'_>) -> Step<bool> {
    let is_same = format!("{ROUTES}:same_route");
    let is_same = config.function(&is_same, (one, other, config)).await?;
    Ok(is_true(&is_same))
}

/// The provider in the settings that has the saved address, or none.
async fn owner_of(saved: &Value, config: &Live<'_>) -> Step<Option<Value>> {
    let get = async |name: &str| config.call::<Value>("get", [name]).await;
    let mut names: Vec<Value> = match get("providers").await? {
        Value::Object(all) => all.keys().map(|name| name.as_str().into()).collect(),
        _ => Vec::new(),
    };
    if let Value::Array(all) = get("custom_providers").await? {
        let all = all.iter().filter_map(Value::as_object);
        names.extend(all.map(|entry| entry.get("name").cloned().unwrap_or_default()));
    }
    for name in names {
        let (owner, url) = resolved(json!({"provider": text(&name)}), config).await?;
        let entry = json!({"provider": owner, "base_url": url});
        if is_true(&url) && is_same_route(saved, entry, config).await? {
            return Ok(Some(owner));
        }
    }
    Ok(None)
}

/// The provider whose key can go to the saved address. The key of a provider that moved never goes to its old address.
async fn provider_of(saved: &Value, config: &Live<'_>) -> Step<Value> {
    let (name, url) = resolved(json!({"provider": saved["provider"]}), config).await?;
    let entry = json!({"provider": name, "base_url": url});
    if !is_true(&url) || is_same_route(saved, entry, config).await? {
        return Ok(saved["provider"].clone());
    }
    if let Some(owner) = owner_of(saved, config).await?
        && is_true(&owner)
    {
        return Ok(owner);
    }
    let why = format!(
        "{} no longer serves the saved endpoint; select a model to continue",
        text(&name)
    );
    Err(refusal("launch_credentials_unavailable")
        .with("field", "provider")
        .with("detail", why))
}

// ---- The adoption ----

/// The refusal while another program writes to the chat. It says which program, but not more about it.
async fn is_held(entry: &Live<'_>) -> Step<HermesError> {
    let facts = "hermes_cli.active_sessions:lease_holder_facts";
    let facts: Value = entry.function(facts, [entry]).await?;
    let why = "another session writer holds this session";
    let class = "gateway.session_local_migration:WriterHeldRefusal";
    let refusal = HermesError::new(class, "runtime_coordination_required")
        .with("reason", "runtime_coordination_required")
        .with("field", "session_writer")
        .with("detail", why);
    Ok(refusal.with("holder", facts))
}

/// The refusal when nobody can say if another program writes to the chat.
fn no_registry() -> HermesError {
    let why = "the active-session registry is unreadable, so no writer can be ruled out";
    refusal("runtime_coordination_required")
        .with("field", "session_registry")
        .with("detail", why)
}

struct Adoption<'a> {
    authority: Live<'a>,
    actor: Live<'a>,
    row: Live<'a>,
}

impl<'a> Adoption<'a> {
    async fn adopt(&self) -> Step<Value> {
        let (authority, actor, row) = (&self.authority, &self.actor, &self.row);
        let profile: Value = authority.field("profile_id").await?;
        if actor.field::<Value>("profile_id").await? != profile {
            return Err(refusal("profile_mismatch"));
        }
        let can = async |right| has(actor, right).await;
        if !is_native(authority, actor).await?
            || !can("session:read").await?
            || !can("session:create").await?
        {
            return Err(refusal("not_found"));
        }
        let rule = owner_rule(authority).await?;
        let columns = stored_row(row).await?;
        check_owner(authority, actor, columns.clone(), &rule).await?;
        authority
            .call::<Value>("_require_admission_open", ())
            .await?;
        let label = "session_rules.legacy_local:legacy_creation_source";
        let label: Value = row.function(label, (columns, &rule)).await?;
        let secrets = authority.other("builtins:dict").part_of("", ()).await?;
        let policy = self.policy(label, &secrets).await?;
        self.commit(&profile, &rule, &policy).await?;
        let id: Value = row.field("session_id").await?;
        authority.function(RESTORE, (authority, id)).await
    }

    /// The settings with which the chat goes on.
    async fn policy(&self, mut label: Value, secrets: &Live<'a>) -> Step<Live<'a>> {
        let (authority, row) = (&self.authority, &self.row);
        let (mut params, mode) = launch(row).await?;
        let config = authority.other("gateway.run:_load_gateway_config");
        let config = config.part_of("", ()).await?;
        let id: Value = row.field("session_id").await?;
        if label
            .as_str()
            .is_some_and(|label| TERMINALS.contains(&label))
            && !has_workers(&config.field("").await?)
        {
            let store = storage(authority).await?;
            if is_the_bot_chat(&store, &id, Some(row)).await? {
                label = "gui".into();
            }
        }
        params.insert("source".to_owned(), label);
        let args = (row, params, mode, &config);
        let launch: Tuple<Launch> = row.function(BOT_LAUNCH, args).await?;
        let (mut params, mut mode) = launch.items;
        self.choose_provider(&mut params, &mut mode, &config)
            .await?;
        let build = of_policy(authority, "build_policy");
        let named = json!({"private_secrets": secrets});
        let mut policy = build.part_of_named("", (params, &config), named).await?;
        if is_true(&mode) {
            let json: String = policy.field("config_json").await?;
            let mut model = match parse(&json)?.get("model") {
                Some(Value::Object(model)) => model.clone(),
                _ => Fields::new(),
            };
            model.insert("api_mode".to_owned(), mode);
            let config = with_changes(&policy, &json, json!({"model": model}), false).await?;
            policy = replace(&policy, json!({"config_json": config})).await?;
        }
        policy = self.with_model(policy).await?;
        let bind = of_policy(authority, "bind_launch_key");
        let named = json!({"config_secrets": secrets});
        let args = (authority, id, policy, Value::Null);
        bind.part_of_named("", args, named).await
    }

    /// Takes the provider of the profile, where the old one has no meaning any more.
    async fn choose_provider(
        &self,
        params: &mut Fields,
        mode: &mut Value,
        config: &Live<'a>,
    ) -> Step<()> {
        let model: Value = config.call("get", ["model"]).await?;
        let mut is_healed = false;
        let wanted = params.get("model").filter(|wanted| is_true(wanted));
        if !params.contains_key("provider")
            && let Some(wanted) = wanted
            && *wanted != default_model(&model)
        {
            // The profile has another model, so its provider can be wrong for this one. The old address can come from
            // such a mistake.
            let find = "hermes_cli.runtime_provider_custom:empty_provider_identity";
            let url = params.get("base_url").cloned().unwrap_or_default();
            let provider: Value = config.function(find, (url, wanted)).await?;
            if is_true(&provider) {
                params.insert("provider".to_owned(), provider);
                params.shift_remove("base_url");
                *mode = Value::Null;
                is_healed = true;
            }
        }
        let Some(own) = model.as_object() else {
            return Ok(());
        };
        if !params.contains_key("provider") && !params.contains_key("base_url") {
            return Ok(());
        }
        let provider = params.get("provider").or_else(|| own.get("provider"));
        let url = params.get("base_url").cloned().unwrap_or_default();
        let saved = json!({"provider": provider, "base_url": url});
        let is_same = !is_healed
            && resolved(model.clone(), config).await?.0 != "auto"
            && resolved(saved.clone(), config).await?.0 != "auto"
            && is_same_route(&saved, model.clone(), config).await?;
        let is_dead = async || -> Step<bool> {
            Ok(is_only_stamp(&self.row).await?
                && is_true(&url)
                && resolved(saved.clone(), config).await?.0 == "custom"
                && !owner_of(&saved, config)
                    .await?
                    .is_some_and(|owner| is_true(&owner)))
        };
        if is_same || is_dead().await? {
            params.shift_remove("provider");
            params.shift_remove("base_url");
            return Ok(());
        }
        // Another route than that of the profile. The key and the address of the profile must not go with it.
        let bound = config.other(&format!("{ROUTES}:ROUTE_BOUND_KEYS"));
        let bound: Vec<String> = config.function("builtins:list", [bound]).await?;
        let mut rest = own.clone();
        rest.retain(|name, _| name == "provider" || !bound.contains(name));
        config.call::<Value>("__setitem__", ("model", rest)).await?;
        if is_true(&url) {
            let provider = provider_of(&saved, config).await?;
            params.insert("provider".to_owned(), provider);
        }
        Ok(())
    }

    /// The next start of the gateway refuses a chat without a model, so its receipt gets the name.
    async fn with_model(&self, policy: Live<'a>) -> Step<Live<'a>> {
        let model: Value = policy.field("model").await?;
        let mut name = strip(&text(&model)).to_owned();
        if name.is_empty() {
            let config = policy.part_of("config", ()).await?;
            let resolve = "gateway.run:_resolve_gateway_model";
            let resolved: Value = policy.function(resolve, [config]).await?;
            strip(&text(&resolved)).clone_into(&mut name);
        }
        if name.is_empty() {
            let own: Value = self.row.field("model").await?;
            strip(&text(&own)).clone_into(&mut name);
        }
        if name.is_empty() {
            let why = "the profile names no model and the saved session has none";
            return Err(refusal("invalid_params")
                .with("field", "model")
                .with("detail", why));
        }
        if model == name {
            return Ok(policy);
        }
        replace(&policy, json!({"model": name})).await
    }

    async fn receipt(&self, profile: &Value, policy: &Live<'a>) -> Step<Value> {
        let authority = &self.authority;
        let person: Value = self.actor.field("subject").await?;
        let row: Tuple<(Value, Value)> = read(&self.row, &["session_id", "started_at"]).await?;
        let (id, started) = row.items;
        let source = source(authority, &id, &person).await?;
        let store = authority.part("runner.session_store").await?;
        let route: Value = store.call("_generate_session_key", [&source]).await?;
        let now = new("datetime:datetime.fromtimestamp", [started], json!({}));
        let named = json!({
            "origin": source, "platform": authority.other("gateway.config:Platform.LOCAL"),
        });
        let entry = authority.other("gateway.session:SessionEntry");
        let entry = entry.part_of_named("", (&route, &id, &now, &now), named);
        let entry: Value = entry.await?.call("to_dict", ()).await?;
        let policy: Value = policy.function("dataclasses:asdict", [policy]).await?;
        Ok(json!({
            "profile_id": profile, "principal_id": person, "request_id": format!("legacy:{}", text(&id)),
            "session_id": id, "route": route, "entry": entry, "policy": policy, "legacy_session_id": id,
            "lineage": [id],
        }))
    }

    /// Nobody else writes to the chat, and that stays true until the receipt is in the database.
    async fn commit(&self, profile: &Value, rule: &Value, policy: &Live<'a>) -> Step<()> {
        let authority = &self.authority;
        let receipt = self.receipt(profile, policy).await?;
        let store = storage(authority).await?;
        let home = store.part("scope.profile_dir").await?;
        let guard = authority.other("hermes_cli.active_sessions:active_session_holders_guard");
        let write = async {
            let named = json!({"registry_home": home});
            let holders = guard.open("", [&receipt["session_id"]], named).await?;
            let object = holders.object();
            let write = async {
                let all = object?;
                for index in 0..all.length().await? {
                    let entry = all.part_of("__getitem__", [index]).await?;
                    let is_ours = "hermes_cli.active_sessions:is_authority_lease";
                    if !is_true(&entry.function(is_ours, [&entry]).await?) {
                        return Err(is_held(&entry).await?);
                    }
                }
                let epoch: Value = authority.field("epoch").await?;
                let named = json!({"epoch": epoch, "receipt": receipt, "owner": rule});
                let commit = authority.other("gateway.session_local:commit_local_session");
                let written = commit.call_named::<Value>("", [&store], named).await;
                let Err(error) = written else {
                    return Ok(());
                };
                let guards = authority.other("persistence.core.errors:MUTATION_GUARD_REFUSALS");
                if authority
                    .function("builtins:isinstance", (&error, guards))
                    .await?
                {
                    let why = "a turn is running in another session writer";
                    return Err(refusal("runtime_coordination_required")
                        .with("field", "session_writer")
                        .with("detail", why)
                        .because(&error));
                }
                Err(error)
            };
            let written = write.await;
            holders.leave(written).await
        };
        match write.await {
            Err(error) if error.is("hermes_cli.active_sessions:ActiveSessionRegistryError") => {
                Err(no_registry().because(&error))
            }
            written => written,
        }
    }
}
