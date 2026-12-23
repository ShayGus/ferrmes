//! Variables of the environment that win over the settings of the gateway: the key of an app turns the app on. It is
//! `gateway/config_env.py` of Hermes.
//!
//! An app that is off in `config.yaml` stays off, also with a key in the environment.

use serde_json::{Value, json};

use super::{
    adapters::{self, flag, text},
    ask::{Done, ask, make, must, things},
    credentials::{put, put_list, put_number, variable as from_step},
    dictionary::Dictionary,
    settings::{HomeChannel, is_strong},
    settings_files::{EXPLICIT, apps_of_profile, warn_about},
    source::App,
};
use crate::gateway::{
    python::{quoted, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{HermesPath, Truth, Tuple, is_true, members},
    },
};

/// The first profile has one web server for all profiles, so these apps are not on in the others.
const SERVERS: [&str; 2] = ["api_server", "webhook"];
/// These apps bring no messages of people, so they can stay on next to the relay.
const WITHOUT_PEOPLE: [&str; 5] = ["local", "api_server", "webhook", "push", "relay"];
const RELAY: &str = "relay";

/// A rule that asks Python.
macro_rules! flow {
    ($name:literal, |$call:ident| $body:expr) => {
        Rule::flow(concat!("gateway.config_env:", $name), &[], |$call| {
            Box::pin(async move { Some(Answer::result($body.await)) })
        })
    };
}

/// A rule that changes the settings of the gateway.
macro_rules! step {
    ($name:literal, $step:path) => {
        flow!($name, |call| async {
            $step(&Live::argument(&call, "config")).await
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!("_enable_credential_names", |call| async {
        let near = Live::argument(&call, "platform");
        names_of_keys(&near, &near.field("").await?).await
    }),
    flow!("_warn_explicit_disable_beats_env", |call| async {
        let near = Live::argument(&call, "platform");
        warn_about_off(&near, &near.field("").await?).await
    }),
    flow!("_loading_secondary_under_multiplexer", |call| {
        is_other_profile(Live::name(
            &call,
            "hermes_constants:get_hermes_home_override",
        ))
    }),
    flow!("_enable_from_env", |call| async {
        let settings = Live::argument(&call, "config");
        let app = Live::argument(&call, "platform").field("").await?;
        let is_on = |name| call.get(name).as_ref().map(is_true);
        let (takes_mark, warns) = (
            is_on("pop_marker").unwrap_or(false),
            is_on("warn").unwrap_or(true),
        );
        enable(&settings, &app, takes_mark, warns)
            .await
            .map(|own| json!(own))
    }),
    step!("_api_server", web_server),
    step!("_webhook", webhook),
    step!("_msgraph_webhook", microsoft),
    step!("_relay", relay),
    step!("_scrub_explicit_markers", remove_marks),
    flow!("_plugin_probe_seed", |call| async {
        Ok::<_, HermesError>(
            from_plugin(&Live::argument(&call, "entry"))
                .await?
                .map(Value::from),
        )
    }),
    Rule::flow("gateway.config_env:_plugin_is_configured", &[], |call| {
        Box::pin(async move {
            let entry = Live::argument(&call, "entry");
            let mut extra = Dictionary::of(&call.get("existing_extra")?)?;
            let more = Dictionary::of(&call.get("seed")?);
            let answer = Answer::result(is_configured(&entry, &mut extra, more.as_ref()).await);
            Some(answer.changes("existing_extra", extra))
        })
    }),
    flow!("_enable_plugin_platform", |call| async {
        enable_plugin(
            &Live::argument(&call, "config"),
            &Live::argument(&call, "entry"),
        )
        .await
    }),
    flow!("_configured_plugin_entries", |call| async {
        plugins(&Live::argument(&call, "config"))
            .await
            .map(|entries| json!(entries))
    }),
    flow!("_bundled_env_fallbacks", |call| async {
        let settings = Live::argument(&call, "config");
        let entries = things(&settings, json!(Live::argument(&call, "entries"))).await?;
        let only: Option<App> = call.get("only").unwrap_or_default();
        without_plugin(&settings, &entries, only.as_ref())
            .await
            .map(|entries| json!(entries))
    }),
    flow!("_platform_rank", |call| async {
        let entry = Live::argument(&call, "entry");
        rank(&entry, &all_apps(&entry).await?).await
    }),
    flow!("_apply_plugin_env_overrides", |call| async {
        let settings = Live::argument(&call, "config");
        let entries = things(&settings, json!(Live::argument(&call, "entries"))).await?;
        run_steps(&settings, entries).await
    }),
    flow!("_enable_plugin_platforms_from_env", |call| async {
        let settings = Live::argument(&call, "config");
        let entries = things(&settings, json!(Live::argument(&call, "entries"))).await?;
        enable_plugins(&settings, &entries).await
    }),
    flow!("_apply_env_overrides", |call| async {
        let only: Option<App> = call.get("only").unwrap_or_default();
        apply(&Live::argument(&call, "config"), only.as_ref()).await
    }),
    flow!("builtin_platform_status", |call| status(&call)),
    Rule::plain("gateway.config_env:_platform_layers", &[], |call| {
        let settings = Dictionary::of(&call.get("yaml_cfg")?)?;
        let names: Value = call.get("names")?;
        let (top, nested) = layers(&settings, members(&names)?);
        Some(
            json!(Tuple {
                items: (top, nested)
            })
            .into(),
        )
    }),
    Rule::plain("gateway.config_env:_only_keys", &[], |call| {
        let section: Value = call.get("section")?;
        let names: Value = call.get("names")?;
        Answer::of(&only(Some(&section), members(&names)?))
    }),
];

async fn variable(near: &Live<'_>, name: &str) -> Done<String> {
    ask(near, "gateway.config_env:getenv", json!([name])).await
}

async fn is_on(near: &Live<'_>, name: &str) -> Done<bool> {
    let value = variable(near, name).await?;
    Ok(["1", "true", "yes", "on"].contains(&strip(&value).to_lowercase().as_str()))
}

/// The settings of an app, if there are any.
pub(super) async fn find<'a>(settings: &Live<'a>, app: &App) -> Done<Option<Live<'a>>> {
    adapters::get(settings.child("platforms").await?.as_ref(), &json!(app)).await
}

/// The settings of an app. An app without settings gets the normal ones.
pub(super) async fn app_settings<'a>(settings: &Live<'a>, app: &App) -> Done<Live<'a>> {
    if let Some(own) = find(settings, app).await? {
        return Ok(own);
    }
    let own = must(make(settings, "gateway.config:PlatformConfig", json!([])).await?)?;
    let apps = must(settings.child("platforms").await?)?;
    apps.call::<Value>("__setitem__", json!([app, own]), json!({}))
        .await?;
    Ok(own)
}

/// The names of the variables that turn an app on, for the log.
async fn names_of_keys(near: &Live<'_>, app: &App) -> Done<Value> {
    if app.0 == RELAY {
        return Ok(json!(Tuple {
            items: ["GATEWAY_RELAY_URL"]
        }));
    }
    let known = near.other("gateway.platform_registry:platform_registry");
    let own = match known.make("get", json!([app.0]), json!({})).await? {
        Some(entry) => entry.known_field::<Value>("env_enable_credentials").await?,
        None => None,
    };
    if let Some(own) = own.filter(is_true) {
        return ask(near, "builtins:tuple", json!([own])).await;
    }
    let rows = make(
        near,
        "gateway.platform_env:bundled_env_rows",
        json!([app.0]),
    )
    .await?;
    match rows {
        Some(rows) => rows.value(1).await,
        None => Ok(json!(Tuple { items: json!([]) })),
    }
}

/// The log says one time that an app stays off, because the owner maybe waits for it.
async fn warn_about_off(near: &Live<'_>, app: &App) -> Done<()> {
    let told = near.other("gateway.config_env:_EXPLICIT_DISABLE_WARNED");
    if told.call("__contains__", json!([app]), json!({})).await? || is_only_a_look(near).await? {
        return Ok(());
    }
    told.call::<Value>("add", json!([app]), json!({})).await?;
    let names = names_of_keys(near, app).await?;
    let names: Vec<_> = members(&names)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut present = Vec::new();
    for name in &names {
        let value = super::ask::variable(near, name).await?;
        if value.is_some_and(|value| !strip(&value).is_empty()) {
            present.push(*name);
        }
    }
    let keys = if present.is_empty() { names } else { present }.join(", ");
    let keys = if keys.is_empty() {
        "its credentials"
    } else {
        &keys
    };
    let App(app) = app;
    tracing::warn!(
        "Platform '{app}' is explicitly disabled by platforms.{app}.enabled: false in config.yaml, so the credentials \
         found in the environment ({keys}) will NOT start its adapter. Environment credentials no longer override an \
         explicit disable. Remove the key or set platforms.{app}.enabled: true to turn it back on."
    );
    Ok(())
}

/// Whether Hermes only looks at the settings of another profile. It does so again and again, and the log stays quiet.
async fn is_only_a_look(near: &Live<'_>) -> Done<bool> {
    let look = near.other("gateway.config_env:_STATUS_READ");
    look.call("get", json!([]), json!({})).await
}

/// Whether the gateway with many profiles reads the settings of a profile that is not the first one.
async fn is_other_profile(home: Live<'_>) -> Done<bool> {
    let other: Value = home.call("", json!([]), json!({})).await?;
    if !is_true(&other) || !ask(&home, "agent.secret_scope:is_multiplex_active", json!([])).await? {
        return Ok(false);
    }
    let name: Value = ask(
        &home,
        "hermes_constants:profile_name_for_home",
        json!([other]),
    )
    .await?;
    Ok(name != "default")
}

/// Turns an app on, but not when the owner turned it off in `config.yaml`.
pub(super) async fn enable<'a>(
    settings: &Live<'a>,
    app: &App,
    takes_mark: bool,
    warns: bool,
) -> Done<Live<'a>> {
    let own = app_settings(settings, app).await?;
    let extra = must(own.child("extra").await?)?;
    let look = if takes_mark { "pop" } else { "get" };
    let Truth(is_decided) = extra
        .call(look, json!([EXPLICIT, false]), json!({}))
        .await?;
    if flag(&own, "enabled").await? {
        return Ok(own);
    }
    let home = settings.other("hermes_constants:get_hermes_home_override");
    let is_kept_off =
        is_decided || SERVERS.contains(&app.0.as_str()) && is_other_profile(home).await?;
    if !is_kept_off {
        own.set("enabled", true).await?;
    } else if warns {
        warn_about_off(settings, app).await?;
    }
    Ok(own)
}

fn app(name: &str) -> App {
    App(name.to_owned())
}

/// Without a good key the web server does not start, so the app stays off then.
async fn web_server(settings: &Live<'_>) -> Done<()> {
    let key = variable(settings, "API_SERVER_KEY").await?.into();
    if !is_strong(settings, &key).await? {
        return Ok(());
    }
    let own = enable(settings, &app("api_server"), true, false).await?;
    let extra = must(own.child("extra").await?)?;
    put(&extra, &"key".into(), key).await?;
    put_list(
        &extra,
        "cors_origins",
        &variable(settings, "API_SERVER_CORS_ORIGINS").await?,
    )
    .await?;
    port(&extra, "API_SERVER_PORT").await?;
    for (key, name) in [
        ("host", "API_SERVER_HOST"),
        ("model_name", "API_SERVER_MODEL_NAME"),
    ] {
        put_text(&extra, key, name).await?;
    }
    Ok(())
}

async fn port(extra: &Live<'_>, name: &str) -> Done<()> {
    let port = from_step(extra, &name.into(), "").await?;
    put_number(extra, &"port".into(), &port).await
}

/// A variable without a value does not change the setting.
async fn put_text(extra: &Live<'_>, key: &str, name: &str) -> Done<()> {
    let value = from_step(extra, &name.into(), "").await?;
    if value.is_empty() {
        return Ok(());
    }
    put(extra, &key.into(), value.into()).await
}

async fn webhook(settings: &Live<'_>) -> Done<()> {
    let app = app("webhook");
    let own = if is_on(settings, "WEBHOOK_ENABLED").await? {
        Some(enable(settings, &app, true, false).await?)
    } else {
        find(settings, &app).await?
    };
    if let Some(own) = own {
        let extra = must(own.child("extra").await?)?;
        port(&extra, "WEBHOOK_PORT").await?;
        put_text(&extra, "secret", "WEBHOOK_SECRET").await?;
    }
    Ok(())
}

async fn microsoft(settings: &Live<'_>) -> Done<()> {
    let app = app("msgraph_webhook");
    let is_wanted = is_on(settings, "MSGRAPH_WEBHOOK_ENABLED").await?;
    let state = variable(settings, "MSGRAPH_WEBHOOK_CLIENT_STATE").await?;
    let resources = variable(settings, "MSGRAPH_WEBHOOK_ACCEPTED_RESOURCES").await?;
    let networks = variable(settings, "MSGRAPH_WEBHOOK_ALLOWED_SOURCE_CIDRS").await?;
    let has_word = [&state, &resources, &networks]
        .iter()
        .any(|word| !word.is_empty());
    let is_there = find(settings, &app).await?.is_some();
    if !(is_wanted
        || is_there
        || has_word
        || !variable(settings, "MSGRAPH_WEBHOOK_PORT").await?.is_empty())
    {
        return Ok(());
    }
    let own = app_settings(settings, &app).await?;
    if is_wanted {
        enable(settings, &app, false, false).await?;
    }
    let extra = must(own.child("extra").await?)?;
    port(&extra, "MSGRAPH_WEBHOOK_PORT").await?;
    if !state.is_empty() {
        put(&extra, &"client_state".into(), state.into()).await?;
    }
    put_list(&extra, "accepted_resources", &resources).await?;
    put_list(&extra, "allowed_source_cidrs", &networks).await
}

/// The settings that a plugin finds in the environment.
async fn from_plugin(entry: &Live<'_>) -> Done<Option<Dictionary>> {
    let Some(find) = entry.child("env_enablement_fn").await? else {
        return Ok(None);
    };
    match find.call::<Value>("", json!([]), json!({})).await {
        Ok(more) => Ok(Dictionary::of(&more).filter(|more| !more.0.is_empty())),
        Err(error) => {
            debug(entry, "env_enablement_fn for {} raised", &error, "").await?;
            Ok(None)
        }
    }
}

/// A line of the log about a plugin with a mistake. The text has `{}` for the name of the plugin.
async fn debug(entry: &Live<'_>, what: &str, error: &HermesError, then: &str) -> Done<()> {
    let name: Value = entry.known_field("name").await?.unwrap_or_default();
    let what = what.replace("{}", &text(entry, &name).await?);
    tracing::debug!("{what}: {}{then}", error.text());
    Ok(())
}

/// Asks the plugin whether its app has all that it needs. The plugin sees a copy of the settings.
async fn is_configured(
    entry: &Live<'_>,
    extra: &mut Dictionary,
    more: Option<&Dictionary>,
) -> Done<bool> {
    for (key, value) in more.iter().flat_map(|more| &more.0) {
        if key != "home_channel" && extra.get(key).is_none() {
            extra.set(key.clone(), value.clone());
        }
    }
    let check = async {
        let named = json!({"enabled": true, "extra": extra});
        let copy = entry
            .other("gateway.config:PlatformConfig")
            .make("", json!([]), named)
            .await?;
        let answer: Truth = entry.call("is_connected", json!([copy]), json!({})).await?;
        Ok(answer)
    };
    match check.await {
        Ok(Truth(true)) => Ok(true),
        Ok(Truth(false)) => {
            let name: Value = entry.field("name").await?;
            tracing::debug!(
                "Plugin platform '{}' available but not configured (is_connected returned False) — skipping enable",
                text(entry, &name).await?
            );
            Ok(false)
        }
        Err(error) => {
            debug(
                entry,
                "is_connected for {} raised",
                &error,
                " — skipping enablement",
            )
            .await?;
            Ok(false)
        }
    }
}

/// Turns on the app of a plugin that has all that it needs.
async fn enable_plugin(settings: &Live<'_>, entry: &Live<'_>) -> Done<()> {
    let name: Value = entry.field("name").await?;
    let app: App = match ask(entry, "gateway.config:Platform", json!([name])).await {
        Ok(app) => app,
        Err(error) => {
            let name = name.as_str().map_or_else(|| name.to_string(), quoted);
            tracing::debug!("unknown platform name {name}: {}", error.text());
            return Ok(());
        }
    };
    let old = find(settings, &app).await?;
    let mut extra = Dictionary::default();
    let mut is_enabled = false;
    if let Some(old) = &old {
        extra = Dictionary::or_empty(Some(&old.field("extra").await?));
        is_enabled = flag(old, "enabled").await?;
        if !is_enabled && extra.named(EXPLICIT).is_some_and(is_true) {
            return Ok(());
        }
    }
    let more = from_plugin(entry).await?;
    let must_ask = !is_enabled && entry.child("is_connected").await?.is_some();
    if must_ask && !is_configured(entry, &mut extra, more.as_ref()).await? {
        return Ok(());
    }
    // This is the last question, and it never installs a thing. The gateway installs what is missing when it starts
    // the app.
    let has_parts = match entry.call("check_fn", json!([]), json!({})).await {
        Ok(Truth(has_parts)) => has_parts,
        Err(error) => {
            debug(entry, "check_fn for {} raised", &error, "").await?;
            false
        }
    };
    if !has_parts && entry.child("ensure_deps_fn").await?.is_none() {
        return Ok(());
    }
    let own = app_settings(settings, &app).await?;
    own.set("enabled", true).await?;
    let Some(mut more) = more else {
        return Ok(());
    };
    let home = more.part("home_channel");
    more.remove(&"home_channel".into());
    let extra = must(own.child("extra").await?)?;
    extra
        .call::<Value>("update", json!([more]), json!({}))
        .await?;
    let part = |key: &str| home.named(key).filter(|value| is_true(value));
    if let Some(chat) = part("chat_id") {
        let chat = text(entry, chat).await?;
        let name = match part("name") {
            Some(name) => text(entry, name).await?,
            None => "Home".to_owned(),
        };
        let mut home = HomeChannel::of(app, chat.into(), name.into());
        if let Some(thread) = part("thread_id") {
            home.thread_id = text(entry, thread).await?.into();
        }
        own.set("home_channel", home.record()).await?;
    }
    Ok(())
}

/// The plugins of the apps that the owner maybe uses. A mistake in one of them must not stop the gateway.
async fn plugins<'a>(settings: &Live<'a>) -> Done<Vec<Live<'a>>> {
    let find = async {
        make(settings, "hermes_cli.plugins:discover_plugins", json!([])).await?;
        let registry = settings.other("gateway.platform_registry:platform_registry");
        let find = settings.other("gateway.platform_activation:configured_plugin_entries");
        let named = json!({"yaml_cfg": {}, "platform_names": settings.child("platforms").await?});
        let entries = find.make("", json!([registry]), named).await?;
        things(settings, json!(entries)).await
    };
    match find.await {
        Ok(entries) => Ok(entries),
        Err(error) => {
            tracing::debug!(
                "Plugin platform discovery for env overrides failed: {}",
                error.text()
            );
            Ok(Vec::new())
        }
    }
}

/// The tables of the apps whose plugin is not there, for example because it is off.
async fn without_plugin<'a>(
    settings: &Live<'a>,
    entries: &[Live<'a>],
    only: Option<&App>,
) -> Done<Vec<Live<'a>>> {
    let mut names: Vec<Value> = if let Some(App(name)) = only {
        vec![name.as_str().into()]
    } else {
        let all = "gateway.config:Platform._bundled_plugin_platforms";
        let all: Value = must(make(settings, all, json!([])).await?)?
            .value(0)
            .await?;
        members(&all).cloned().unwrap_or_default()
    };
    for entry in entries {
        let name: Option<Value> = entry.known_field("name").await?;
        names.retain(|other| Some(other) != name.as_ref());
    }
    let mut found = Vec::new();
    if names.is_empty() {
        return Ok(found);
    }
    names.sort_by_cached_key(|name| name.as_str().map(str::to_owned));
    let decide = settings.other("gateway.platform_activation:activation_predicate");
    let given = json!({"yaml_cfg": {}, "platform_names": settings.child("platforms").await?});
    let decide = must(decide.make("", json!([]), given).await?)?;
    for name in names {
        let Truth(is_wanted) = decide.call("", json!([name]), json!({})).await?;
        if !is_wanted {
            continue;
        }
        let rows = make(
            settings,
            "gateway.platform_env:bundled_env_rows",
            json!([name]),
        )
        .await?;
        let Some(rows) = rows else {
            continue;
        };
        let (steps, keys) = (must(rows.item(0).await?)?, rows.item(1).await?);
        if steps.length().await? > 0 {
            let given =
                json!({"name": name, "env_overrides": steps, "env_enable_credentials": keys});
            let entry = settings
                .other("types:SimpleNamespace")
                .make("", json!([]), given)
                .await?;
            found.extend(entry);
        }
    }
    Ok(found)
}

/// All apps in the order of the class.
async fn all_apps<'a>(near: &Live<'a>) -> Done<Live<'a>> {
    let apps = make(
        near,
        "gateway.config:Platform.__members__.values",
        json!([]),
    )
    .await?;
    must(make(near, "builtins:list", json!([apps])).await?)
}

/// The place of an app. Its settings always come in the same order.
async fn rank(entry: &Live<'_>, all: &Live<'_>) -> Done<usize> {
    let find = async {
        let name: Value = entry.field("name").await?;
        let app = make(entry, "gateway.config:Platform", json!([name])).await?;
        all.call("index", json!([app]), json!({})).await
    };
    match find.await {
        Err(error) if error.is("builtins:ValueError") || error.is("builtins:KeyError") => {
            all.length().await
        }
        place => place,
    }
}

/// Runs the steps of each app. A mistake in one app must not stop the others.
async fn run_steps<'a>(settings: &Live<'a>, entries: Vec<Live<'a>>) -> Done<()> {
    let mut ranked = Vec::new();
    if !entries.is_empty() {
        let all = all_apps(settings).await?;
        for entry in entries {
            ranked.push((rank(&entry, &all).await?, entry));
        }
    }
    ranked.sort_by_key(|(rank, _)| *rank);
    for (_, entry) in ranked {
        let Some(steps) = entry.child("env_overrides").await? else {
            continue;
        };
        for step in things(settings, json!(steps)).await? {
            if let Err(error) = step.call::<Value>("", json!([settings]), json!({})).await {
                debug(&entry, "env override for {} raised", &error, "").await?;
            }
        }
    }
    Ok(())
}

async fn enable_plugins(settings: &Live<'_>, entries: &[Live<'_>]) -> Done<()> {
    for entry in entries {
        if let Err(error) = enable_plugin(settings, entry).await {
            debug(
                entry,
                "Plugin platform enable pass failed for {}",
                &error,
                "",
            )
            .await?;
        }
    }
    Ok(())
}

/// The relay brings the messages of all apps. With its address in the environment the other apps are off, because the
/// same message would come two times.
async fn relay(settings: &Live<'_>) -> Done<()> {
    let from_owner = variable(settings, "GATEWAY_RELAY_URL").await?;
    let from_owner = strip(&from_owner);
    let mut address = from_owner.to_owned();
    if address.is_empty()
        && let Some(own) = find(settings, &app(RELAY)).await?
    {
        let extra = must(own.child("extra").await?)?;
        let known: Value = extra.call("get", json!(["relay_url"]), json!({})).await?;
        if is_true(&known) {
            strip(&text(settings, &known).await?).clone_into(&mut address);
        }
    }
    if !address.is_empty() {
        let own = enable(settings, &app(RELAY), false, true).await?;
        let extra = must(own.child("extra").await?)?;
        put(
            &extra,
            &"relay_url".into(),
            address.trim_end_matches('/').into(),
        )
        .await?;
        if !flag(&own, "enabled").await? {
            return Ok(());
        }
    }
    if from_owner.is_empty() || is_on(settings, "GATEWAY_RELAY_ALLOW_DIRECT_PLATFORMS").await? {
        return Ok(());
    }
    let is_quiet = is_only_a_look(settings).await?;
    let apps = make(
        settings,
        "builtins:list",
        json!([settings
            .make("platforms.items", json!([]), json!({}))
            .await?]),
    );
    for row in things(settings, json!(apps.await?)).await? {
        let (name, own): (String, _) = (
            must(row.item(0).await?)?.field("value").await?,
            must(row.item(1).await?)?,
        );
        if WITHOUT_PEOPLE.contains(&name.as_str()) || !flag(&own, "enabled").await? {
            continue;
        }
        let Truth(is_decided) = own.call("extra.get", json!([EXPLICIT]), json!({})).await?;
        match (is_quiet, is_decided) {
            (true, _) => {}
            (false, true) => tracing::warn!(
                "Relay connector is configured via GATEWAY_RELAY_URL; disabling directly-connected platform '{name}' \
                 even though it is explicitly enabled in this profile's configuration. All inbound messaging goes \
                 through the connector on this deployment. Set GATEWAY_RELAY_ALLOW_DIRECT_PLATFORMS=true to keep \
                 direct platforms alongside the relay."
            ),
            (false, false) => tracing::info!(
                "Relay connector is configured via GATEWAY_RELAY_URL; disabling directly-connected platform '{name}'."
            ),
        }
        own.set("enabled", false).await?;
        own.set("disabled_by_relay", true).await?;
    }
    Ok(())
}

/// The mark says that the owner decided on or off. Nobody needs it later.
async fn remove_marks(settings: &Live<'_>) -> Done<()> {
    let apps = settings
        .make("platforms.values", json!([]), json!({}))
        .await?;
    for own in things(settings, json!(apps)).await? {
        own.call::<Value>("extra.pop", json!([EXPLICIT, null]), json!({}))
            .await?;
    }
    Ok(())
}

/// All of it, in this order. With `only` it is for one app of Hermes.
async fn apply(settings: &Live<'_>, only: Option<&App>) -> Done<()> {
    let entries = match only {
        None => plugins(settings).await?,
        Some(app) => {
            let known = "gateway.config:_discovered_registry_entry";
            make(settings, known, json!([app]))
                .await?
                .into_iter()
                .collect()
        }
    };
    let mut with_steps = entries.clone();
    with_steps.extend(without_plugin(settings, &entries, only).await?);
    run_steps(settings, with_steps).await?;
    web_server(settings).await?;
    webhook(settings).await?;
    microsoft(settings).await?;
    enable_plugins(settings, &entries).await?;
    relay(settings).await?;
    remove_marks(settings).await
}

/// Copies of the parts of a dictionary with these names.
fn only(section: Option<&Value>, names: &[Value]) -> Dictionary {
    let rows = Dictionary::or_empty(section).0.into_iter();
    Dictionary(rows.filter(|(key, _)| names.contains(key)).collect())
}

/// The settings of some apps in the two places of `config.yaml`.
fn layers(settings: &Dictionary, names: &[Value]) -> (Dictionary, Dictionary) {
    let layer = |place: &Dictionary| {
        let apps = only(place.named("platforms"), names);
        let mut layer = Dictionary(vec![("platforms".into(), apps.into())]);
        layer.update(only(Some(&place.clone().into()), names));
        layer
    };
    (layer(settings), layer(&settings.part("gateway")))
}

/// Whether one app of Hermes is on in a profile, and whether it has all that it needs. The profile is not the one of
/// this program, so only this app and the relay count.
async fn status(call: &Call) -> Done<Value> {
    let near = Live::argument(call, "yaml_cfg");
    let name = Live::argument(call, "platform_id");
    let known = near.other("gateway.config_env:_BUILTIN_PLATFORM_VALUES");
    if !known
        .call::<bool>("__contains__", json!([name]), json!({}))
        .await?
    {
        return Ok(Value::Null);
    }
    let app: App = ask(&near, "gateway.config:Platform", json!([name])).await?;
    let given = Dictionary::or_empty(call.get("yaml_cfg").as_ref());
    let read = async |settings: Value| {
        must(
            make(
                &near,
                "gateway.config:GatewayConfig.from_dict",
                json!([settings]),
            )
            .await?,
        )
    };
    let own = async {
        let names = [app.0.as_str().into(), RELAY.into()];
        let targets = [app.0.clone(), RELAY.to_owned()];
        let apps = apps_of_profile(&near, layers(&given, &names), &targets, |managed| {
            layers(managed, &names)
        });
        read(json!({"platforms": apps.await?})).await
    };
    let settings = match own.await {
        Ok(settings) => settings,
        Err(error) => {
            let home: HermesPath =
                ask(&near, "hermes_constants:get_hermes_home", json!([])).await?;
            warn_about(&near, &home.path, &error).await?;
            read(json!({})).await?
        }
    };
    let look = near.other("gateway.config_env:_STATUS_READ");
    let token = look.make("set", json!([true]), json!({})).await?;
    let answer = async {
        apply(&settings, Some(&app)).await?;
        let Some(own) = find(&settings, &app).await? else {
            return Ok(json!(Tuple {
                items: (false, false)
            }));
        };
        let is_enabled = flag(&own, "enabled").await?;
        let is_connected: Value = settings
            .call("_is_platform_connected", json!([app, own]), json!({}))
            .await?;
        Ok(json!(Tuple {
            items: (is_enabled, is_connected)
        }))
    };
    let answer = answer.await;
    look.call::<Value>("reset", json!([token]), json!({}))
        .await?;
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_has_only_the_named_apps() {
        let settings = json!({
            "telegram": {"a": 1}, "slack": {"b": 1}, "model": "x",
            "platforms": {"telegram": {"c": 1}, "discord": {}},
            "gateway": {"relay": {"url": "u"}, "port": 1},
        });
        let (top, nested) = layers(
            &Dictionary::of(&settings).unwrap(),
            &["telegram".into(), "relay".into()],
        );
        assert_eq!(
            Value::from(top),
            json!({"platforms": {"telegram": {"c": 1}}, "telegram": {"a": 1}})
        );
        assert_eq!(
            Value::from(nested),
            json!({"platforms": {}, "relay": {"url": "u"}})
        );
    }
}
