//! From the files `config.yaml` and `gateway.json` to one dictionary of settings. It is `gateway/config_loader.py` of
//! Hermes.
//!
//! Hermes accepts a setting in several places. A setting at the top of `config.yaml` wins over the same one in the part
//! `gateway:`, and both win over the old `gateway.json`. The settings of the administrator of the computer win over
//! all.

use std::{fs, path::Path};

use serde_json::{Value, json};

use super::{
    adapters::text,
    ask::{Done, variable},
    dictionary::{Dictionary, is_dictionary},
    settings::{KNOWN_KEYS, TO_STRANGERS, choice},
    source::App,
};
use crate::gateway::{
    python::{self, class_name},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{HermesPath, Object, Set, Tuple, is_true, members, to_text},
    },
};

const PAIR: &str = "pair";
/// The app was on or off in the settings, so a variable of the environment does not turn it on.
pub(super) const EXPLICIT: &str = "_enabled_explicit";
const GRANT: &str = "GATEWAY_ALLOW_ALL_USERS";
const OWNS_GRANT: &str = ":_BRIDGED_ALLOW_ALL_USERS";

/// A rule that asks Python.
macro_rules! flow {
    ($name:literal, |$call:ident| $body:expr) => {
        flow!($name, &[], |$call| $body)
    };
    ($name:literal, $needs:expr, |$call:ident| $body:expr) => {
        Rule::flow(concat!("gateway.config_loader:", $name), $needs, |$call| {
            Box::pin(async move { Some(Answer::result($body.await)) })
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!("load_legacy_gateway_json", |call| old_file(&call)),
    Rule::plain(
        "gateway.config_loader:bridged_allow_all_users",
        &[OWNS_GRANT, "$env:GATEWAY_ALLOW_ALL_USERS"],
        |call| {
            let grant: Option<Value> = call.need("$env:GATEWAY_ALLOW_ALL_USERS");
            Some(json!(grant.filter(|_| call.need(OWNS_GRANT) == Some(true))).into())
        },
    ),
    flow!("_set_bridged_allow_all", |call| async {
        let owned: Value = call.get("owned").unwrap_or_default();
        set_owner_of_grant(&Live::argument(&call, "owned"), &owned).await
    }),
    flow!("drop_bridged_env", |call| async {
        let env = Live::argument(&call, "env");
        let grant = env.other("gateway.config_loader:bridged_allow_all_users");
        let grant: Value = grant.call("", json!([]), json!({})).await?;
        if !grant.is_null() {
            env.call::<Value>("pop", json!([GRANT, null]), json!({}))
                .await?;
        }
        Ok::<_, HermesError>(json!(env))
    }),
    Rule::plain("gateway.config_loader:_quick_commands_ok", &[], |call| {
        Some(are_commands(&call.get("value")?).into())
    }),
    Rule::plain("gateway.config_loader:_dm_behavior_choice", &[], |call| {
        let value: Value = call.get("value")?;
        let choice = choice(Some(&value), &TO_STRANGERS).map(Value::from);
        Some(choice.or_else(|| call.get("default"))?.into())
    }),
    Rule::plain("gateway.config_loader:_bridge_lookup", &[], |call| {
        let [settings, section, known]: [Value; 3] = [
            call.get("yaml_cfg")?,
            call.get("gateway_section")?,
            call.get("gw_data")?,
        ];
        let found = Mode::named(&call.get::<String>("mode")?)?.find(
            &Dictionary::of(&settings)?,
            &section,
            &Dictionary::of(&known)?,
            &call.get::<String>("key")?,
        );
        let is_found = found.is_some();
        Answer::of(&Tuple {
            items: (is_found, found.unwrap_or_default()),
        })
    }),
    flow!("bridge_toplevel_keys", |call| async {
        let mut known = Dictionary::default();
        let [settings, section, old] = ["yaml_cfg", "gateway_section", "gw_data"];
        let part = |name| Dictionary::or_empty(call.get(name).as_ref());
        let section: Value = call.get(section).unwrap_or_default();
        for (key, value) in top_settings(&part(settings), &section, &part(old)) {
            known.set(key.into(), value);
        }
        let old = Live::argument(&call, old);
        old.call::<Value>("update", json!([known]), json!({}))
            .await
            .map(|_| ())
    }),
    flow!("merge_platform_sections", |call| async {
        let near = Live::argument(&call, "gw_data");
        let slot = super::settings::slot(&near, &"platforms".into()).await?;
        let mut apps: Dictionary = slot.field("").await?;
        let part = |name| call.get(name).unwrap_or_default();
        let also: Option<Set<String>> = call.get("also");
        let also = also.map_or_else(Vec::new, |also| also.items);
        merge_apps(
            &near,
            &part("yaml_cfg"),
            &part("gateway_cfg"),
            &mut apps,
            &also,
        )
        .await?;
        slot.call::<Value>("update", json!([apps]), json!({}))
            .await?;
        Ok::<_, HermesError>(json!(slot))
    }),
    flow!("_is_platform_name", |call| async {
        let key: Value = call.get("key").unwrap_or_default();
        is_app(&Live::argument(&call, "key"), &key).await
    }),
    Rule::plain("gateway.config_loader:platform_section", &[], |call| {
        let settings = Dictionary::of(&call.get("yaml_cfg")?)?;
        let section = app_section(
            &settings,
            &call.get::<String>("name")?,
            &call.get("gateway_platforms")?,
        );
        Answer::of(&Tuple { items: section })
    }),
    Rule::plain("gateway.config_loader:_str_keyed", &[], |call| {
        Some(with_text_keys(&call.get("value")?)?.into())
    }),
    Rule::plain("gateway.config_loader:_bridged_keys", &[], |call| {
        let App(app) = call.get("plat")?;
        let settings = Dictionary::of(&call.get("platform_cfg")?)?;
        let is_root = is_true(&call.get("root_block")?);
        let keys = shared_keys(
            &app,
            &settings,
            &Dictionary::of(&call.get("gw_data")?)?,
            is_root,
        )?;
        Answer::of(&keys)
    }),
    flow!("shared_loop_targets", |call| async {
        let near = Live::argument(&call, "registry");
        let entries = if call
            .get::<Value>("entries")
            .is_some_and(|entries| !entries.is_null())
        {
            Some(Live::argument(&call, "entries"))
        } else {
            None
        };
        all_apps(&near, entries).await.map(|apps| json!(apps))
    }),
    Rule::plain(
        "gateway.config_loader:snapshot_authored_extra",
        &[],
        |call| Answer::of(&authored(&Dictionary::of(&call.get("platforms_data")?)?)),
    ),
    Rule::flow("gateway.config_loader:_apply_managed_extra", &[], |call| {
        Box::pin(async move {
            let part = |name| Dictionary::of(&call.get(name)?);
            let (mut own, mut apps) = (part("authored")?, part("platforms_data")?);
            let near = Live::argument(&call, "managed");
            let pins = pin(&near, &mut own, &part("managed")?, &mut apps).await;
            Some(match pins {
                Ok(pins) => Answer::of(&pins)?
                    .changes("authored", own)
                    .changes("platforms_data", apps),
                Err(error) => Answer::raises(error),
            })
        })
    }),
    Rule::plain("gateway.config_loader:_authored_wins", &[], |call| {
        let part = |name| Dictionary::of(&call.get(name)?);
        let warned: Option<Set<Tuple<(Value, Value)>>> = call.get("warned")?;
        let mut told = Told(
            warned
                .iter()
                .flat_map(|warned| &warned.items)
                .map(|Tuple { items }| items.clone())
                .collect(),
        );
        let name: String = call.get("plat_name")?;
        let block = own_wins(
            &part("extra")?,
            &part("block")?,
            &name,
            is_true(&call.get("toplevel")?),
            &mut told,
        );
        let answer = Answer::of(&block)?;
        Some(if warned.is_some() {
            answer.changes("warned", told.set())
        } else {
            answer
        })
    }),
    Rule::plain(
        "gateway.config_loader:bridge_platform_shared_keys",
        &[],
        |call| {
            let part = |name| Dictionary::of(&call.get(name)?);
            let mut apps = part("platforms_data")?;
            let targets: Value = call.get("targets")?;
            let name = |target: &Value| {
                let name = target.get("v").or_else(|| target.get("f")?.get("value"))?;
                name.as_str().map(str::to_owned)
            };
            let targets: Vec<_> = members(&targets)?.iter().map(name).collect::<Option<_>>()?;
            let warned: Option<Set<Tuple<(Value, Value)>>> = call.get("warned")?;
            let mut told = Told(
                warned
                    .iter()
                    .flat_map(|warned| &warned.items)
                    .map(|Tuple { items }| items.clone())
                    .collect(),
            );
            let known: Value = call.get("authored")?;
            let own = Dictionary::of(&known).unwrap_or_else(|| authored(&apps));
            share_keys(
                &part("yaml_cfg")?,
                &call.get("gateway_platforms")?,
                &part("gw_data")?,
                &mut apps,
                &targets,
                &own,
                &mut told,
            )?;
            let answer = Answer::from(Value::Null).changes("platforms_data", apps);
            Some(if warned.is_some() {
                answer.changes("warned", told.set())
            } else {
                answer
            })
        },
    ),
    Rule::flow(
        "gateway.config_loader:apply_plugin_yaml_hooks",
        &[],
        |call| {
            Box::pin(async move {
                let registry = Live::argument(&call, "registry");
                let part = |name| Dictionary::of(&call.get(name)?);
                let none = Answer::from(Value::Null);
                if call.get::<Value>("registry")?.is_null() {
                    return Some(none);
                }
                let mut apps = part("platforms_data")?;
                let warned: Option<Set<Tuple<(Value, Value)>>> = call.get("warned")?;
                let mut told = Told(
                    warned
                        .iter()
                        .flat_map(|warned| &warned.items)
                        .map(|Tuple { items }| items.clone())
                        .collect(),
                );
                let own = part("authored").unwrap_or_else(|| authored(&apps));
                let entries = if call.get::<Value>("entries")?.is_null() {
                    registry.make("all_entries", json!([]), json!({})).await
                } else {
                    Ok(Some(Live::argument(&call, "entries")))
                };
                let given = Given {
                    settings: part("yaml_cfg")?,
                    section_apps: call.get("gateway_platforms")?,
                    own,
                    pins: part("managed_extra").unwrap_or_default(),
                };
                let done =
                    async { ask_plugins(&registry, entries?, &given, &mut apps, &mut told).await };
                Some(match done.await {
                    Ok(()) if warned.is_some() => none
                        .changes("platforms_data", apps)
                        .changes("warned", told.set()),
                    Ok(()) => none.changes("platforms_data", apps),
                    Err(error) => Answer::raises(error),
                })
            })
        },
    ),
    Rule::flow(
        "gateway.config_loader:bridge_core_env_settings",
        &[],
        |call| {
            Box::pin(async move {
                let settings = Dictionary::of(&call.get("yaml_cfg")?)?;
                let mut apps = Dictionary::of(&call.get("platforms_data")?)?;
                let near = Live::argument(&call, "yaml_cfg");
                Some(match core_variables(&near, &settings, &mut apps).await {
                    Ok(()) => Answer::from(Value::Null).changes("platforms_data", apps),
                    Err(error) => Answer::raises(error),
                })
            })
        },
    ),
    Rule::flow(
        "gateway.config_loader:seed_core_bridge_extra",
        &[],
        |call| {
            Box::pin(async move {
                let settings = Dictionary::of(&call.get("yaml_cfg")?)?;
                let mut apps = Dictionary::of(&call.get("platforms_data")?)?;
                let set = Live::argument(&call, "set_env");
                let done = seed_mentions(&settings, &mut apps, &set).await;
                let answer = done.map_or_else(Answer::raises, |()| Value::Null.into());
                Some(answer.changes("platforms_data", apps))
            })
        },
    ),
    flow!("read_yaml_layers", |call| async {
        let home = Live::argument(&call, "home");
        let is_on = |name| call.get(name).as_ref().is_some_and(is_true);
        read_layers(&home, is_on("strict_managed"), is_on("local_file")).await
    }),
    flow!("with_yaml_fallback", |call| async {
        let home = Live::argument(&call, "home");
        let read = Live::argument(&call, "read");
        let error = match read.make("", json!([]), json!({})).await {
            Ok(value) => return Ok(json!(value)),
            Err(error) => error,
        };
        if call.get("strict").as_ref().is_some_and(is_true) {
            return Err(error);
        }
        let folder = call.get::<HermesPath>("home").map(|home| home.path);
        warn_about(&home, &folder.unwrap_or_default(), &error).await?;
        let fallback = Live::argument(&call, "fallback");
        fallback
            .make("", json!([]), json!({}))
            .await
            .map(|value| json!(value))
    }),
    flow!("read_systemd_watchdog_setting", |call| watchdog(&call)),
    flow!("load_yaml_layer", |call| async {
        let near = Live::argument(&call, "home");
        let scope = near.other("gateway.platforms._shared:yaml_env_refresh");
        let scope = scope.enter("", json!([]), json!({})).await?;
        let read = near.other("gateway.config_loader:_load_yaml_layer");
        let args = json!([near, Object::argument("gw_data")]);
        match read.call::<Value>("", args, json!({})).await {
            Ok(_) => scope.leave().await,
            Err(error) => Err(scope.fail(error).await),
        }
    }),
    Rule::flow("gateway.config_loader:_load_yaml_layer", &[], |call| {
        Box::pin(async move {
            let mut known = Dictionary::of(&call.get("gw_data")?)?;
            Some(match load(&call, &mut known).await {
                Ok(()) => Answer::from(Value::Null).changes("gw_data", known),
                Err(error) => Answer::raises(error),
            })
        })
    }),
    flow!("platform_blocks", |call| app_blocks(&call)),
    flow!("_yaml_platform_blocks", |call| async {
        let home = Live::argument(&call, "home");
        let is_local = call.get("local_file").as_ref().is_some_and(is_true);
        let settings = read_layers_by_name(&home, is_local).await?;
        merged_blocks(&call, &home, &settings).await
    }),
    flow!("_merge_yaml_platform_blocks", |call| async {
        let near = Live::argument(&call, "yaml_cfg");
        let settings: Value = call.get("yaml_cfg").unwrap_or_default();
        merged_blocks(&call, &near, &settings).await
    }),
    flow!("load_gateway_config_file", |call| async {
        let file: String = call.get("gateway_config_file").unwrap_or_default();
        let near = Live::argument(&call, "gateway_config_file");
        let can_read = near.other("hermes_cli.config_backend:require_file_tooling");
        let what = json!(["gateway --config <file>"]);
        can_read.call::<Value>("", what, json!({})).await?;
        let content = fs::read_to_string(file).map_err(|error| HermesError::os(&error))?;
        let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
        let read = near.other("hermes_yaml:safe_load");
        let settings: Value = read.call("", json!([content]), json!({})).await?;
        let settings = if is_true(&settings) {
            settings
        } else {
            json!({})
        };
        let make = near.other("gateway.config:GatewayConfig");
        let made = make.make("from_dict", json!([settings]), json!({})).await?;
        Ok::<_, HermesError>(json!(made))
    }),
];

/// The settings from the time before `config.yaml`.
async fn old_file(call: &Call) -> Done<Value> {
    let home: HermesPath = Live::argument(call, "home").field("").await?;
    let path = home.path.join("gateway.json");
    let shown = path.display();
    if !path.exists() {
        return Ok(json!({}));
    }
    let content = fs::read(&path);
    let content = content
        .ok()
        .and_then(|content| String::from_utf8(content).ok());
    let settings = content.as_deref().map(python::parse);
    if let Some(Ok(settings)) = settings {
        tracing::info!("Loaded legacy {shown} — consider moving settings to config.yaml");
        return Ok(if is_true(&settings) {
            settings
        } else {
            json!({})
        });
    }
    // Python writes its own words about the mistake into the log, and it can read some texts that Rust cannot.
    let near = Live::argument(call, "home");
    let open = near.other("builtins:open");
    let named = json!({"encoding": "utf-8-sig"});
    let read = async {
        let file = open
            .make("", json!([HermesPath { path: path.clone() }]), named)
            .await?;
        let read = near.other("json:load");
        let settings: Value = read.call("", json!([file]), json!({})).await?;
        if let Some(file) = file {
            file.call::<Value>("close", json!([]), json!({})).await?;
        }
        Ok::<_, HermesError>(settings)
    };
    match read.await {
        Ok(settings) => {
            tracing::info!("Loaded legacy {shown} — consider moving settings to config.yaml");
            Ok(if is_true(&settings) {
                settings
            } else {
                json!({})
            })
        }
        Err(error) => {
            tracing::warn!("Failed to load {shown}: {}", words(&near, &error).await?);
            Ok(json!({}))
        }
    }
}

/// `str(error)`. Some classes make their own text.
pub(super) async fn words(near: &Live<'_>, error: &HermesError) -> Done<String> {
    let write = near.other("builtins:str");
    write.call("", json!([error]), json!({})).await
}

/// The log says that `config.yaml` does not count.
pub(super) async fn warn_about(near: &Live<'_>, home: &Path, error: &HermesError) -> Done<()> {
    let words = words(near, error).await?;
    let file = home.join("config.yaml");
    tracing::warn!(
        "Failed to process config.yaml — falling back to .env / gateway.json values. Check {} for syntax errors. \
         Error: {words}",
        file.display()
    );
    Ok(())
}

/// Hermes notes whether it set the variable that lets everybody write, or the owner.
async fn set_owner_of_grant(near: &Live<'_>, is_ours: &Value) -> Done<()> {
    let module = near.other("gateway.config_loader:__dict__");
    let args = json!(["_BRIDGED_ALLOW_ALL_USERS", is_ours]);
    module
        .call::<Value>("__setitem__", args, json!({}))
        .await
        .map(drop)
}

fn are_commands(value: &Value) -> bool {
    let is_right = is_dictionary(value);
    if !is_right {
        let kind = class_name(value);
        tracing::warn!(
            "Ignoring invalid quick_commands in config.yaml (expected mapping, got {kind})"
        );
    }
    is_right
}

/// When a setting in the part `gateway:` counts.
#[derive(Clone, Copy)]
enum Mode {
    /// The top has no such key.
    Presence,
    /// The same, and `gateway.json` has no such key.
    LastOfAll,
    /// The value at the top is nothing.
    NoValue,
    /// The value at the top is no dictionary.
    NoDictionary,
    /// Always. The top does not count.
    OnlyThere,
}

impl Mode {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "presence" => Self::Presence,
            "gwdata" => Self::LastOfAll,
            "none" => Self::NoValue,
            "dict" => Self::NoDictionary,
            "nested" => Self::OnlyThere,
            _ => return None,
        })
    }

    fn find(
        self,
        settings: &Dictionary,
        section: &Value,
        old: &Dictionary,
        key: &str,
    ) -> Option<Value> {
        let section = Dictionary::or_empty(Some(section));
        let (here, there) = (settings.named(key), section.named(key));
        let found = match self {
            Self::Presence => here.or(there),
            Self::LastOfAll => here.or_else(|| there.filter(|_| !old.has(key))),
            Self::NoValue => {
                let is_value = |value: &&Value| !value.is_null();
                here.filter(is_value).or(there).filter(is_value)
            }
            Self::NoDictionary => {
                let is_right = |value: &&Value| is_dictionary(value);
                here.filter(is_right).or(there).filter(is_right)
            }
            Self::OnlyThere => there,
        };
        found.cloned()
    }
}

/// The settings that do not belong to one app.
const TOP: [(&str, Mode); 21] = [
    ("quick_commands", Mode::NoValue),
    ("stt", Mode::Presence),
    ("stt_echo_transcripts", Mode::Presence),
    ("group_sessions_per_user", Mode::Presence),
    ("thread_sessions_per_user", Mode::Presence),
    ("multiplex_profiles", Mode::LastOfAll),
    ("room_link_url", Mode::Presence),
    ("profile_routes", Mode::NoValue),
    ("max_concurrent_sessions", Mode::Presence),
    ("systemd_watchdog_seconds", Mode::OnlyThere),
    ("streaming", Mode::NoDictionary),
    ("reset_triggers", Mode::Presence),
    ("always_log_local", Mode::Presence),
    ("write_sessions_json", Mode::Presence),
    ("loop_watchdog", Mode::Presence),
    ("loop_watchdog_probe_interval_s", Mode::Presence),
    ("loop_watchdog_probe_timeout_s", Mode::Presence),
    ("loop_watchdog_max_strikes", Mode::Presence),
    ("filter_silence_narration", Mode::Presence),
    ("session_store_max_age_days", Mode::Presence),
    ("unauthorized_dm_behavior", Mode::Presence),
];
const SORRY: &str = "unauthorized_dm_decline_message";

fn top_settings(
    settings: &Dictionary,
    section: &Value,
    old: &Dictionary,
) -> Vec<(&'static str, Value)> {
    let mut found = Vec::new();
    for (key, mode) in TOP.into_iter().chain([(SORRY, Mode::Presence)]) {
        let Some(value) = mode.find(settings, section, old, key) else {
            continue;
        };
        let value = match key {
            "quick_commands" if !are_commands(&value) => continue,
            "stt" if !is_dictionary(&value) => continue,
            "profile_routes" if !value.is_array() => continue,
            "unauthorized_dm_behavior" => {
                let choice = choice(Some(&value), &TO_STRANGERS);
                choice.unwrap_or_else(|| PAIR.to_owned()).into()
            }
            _ => value,
        };
        found.push((key, value));
    }
    found
}

/// Python cannot open this value as a dictionary in `{**value}`.
fn no_mapping(value: &Value) -> HermesError {
    let kind = class_name(value);
    HermesError::new(
        "builtins:TypeError",
        format!("'{kind}' object is not a mapping"),
    )
}

/// Puts the settings of an app from all places together. A later place wins, but `extra` keeps the keys of the
/// earlier ones.
fn merge_blocks(apps: &mut Dictionary, blocks: &Dictionary) -> Done<()> {
    for (name, block) in &blocks.0 {
        let Some(block) = Dictionary::of(block) else {
            continue;
        };
        let mut merged = Dictionary::or_empty(apps.get(name));
        let mut extra = merged.part("extra");
        if let Some(more) = block.named("extra") {
            extra.update(Dictionary::of(more).ok_or_else(|| no_mapping(more))?);
        }
        if block.has("enabled") {
            extra.set(EXPLICIT.into(), true.into());
        }
        merged.update(block);
        if !extra.0.is_empty() {
            merged.set("extra".into(), extra.into());
        }
        apps.set(name.clone(), merged.into());
    }
    Ok(())
}

async fn merge_apps(
    near: &Live<'_>,
    settings: &Value,
    section: &Value,
    apps: &mut Dictionary,
    also: &[String],
) -> Done<()> {
    let section = Dictionary::or_empty(Some(section));
    merge_blocks(apps, &section.part("platforms"))?;
    merge_blocks(
        apps,
        &Dictionary::or_empty(Some(settings)).part("platforms"),
    )?;
    let mut short = Dictionary::default();
    for (key, block) in section.0 {
        if key == "platforms" || !is_dictionary(&block) {
            continue;
        }
        let is_moved = key
            .as_str()
            .is_some_and(|key| also.iter().any(|name| name == key));
        if is_moved || is_app(near, &key).await? {
            short.set(key, block);
        }
    }
    merge_blocks(apps, &short)
}

/// Whether the key names a chat app that Hermes knows now.
async fn is_app(near: &Live<'_>, key: &Value) -> Done<bool> {
    match near
        .other("gateway.config:Platform")
        .make("", json!([key]), json!({}))
        .await
    {
        Ok(_) => Ok(true),
        Err(error) if error.is("builtins:ValueError") || error.is("builtins:AttributeError") => {
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

/// The settings of one app, and whether they are at the top of the file.
fn app_section(settings: &Dictionary, name: &str, section_apps: &Value) -> (Value, bool) {
    let own = settings.named(name);
    if own.is_some_and(is_dictionary) {
        return (own.cloned().unwrap_or_default(), true);
    }
    let nested = |apps: &Value| {
        let own = Dictionary::of(apps)?.named(name)?.clone();
        is_dictionary(&own).then_some(own)
    };
    let found = nested(section_apps).or_else(|| nested(settings.named("platforms")?));
    (found.or_else(|| own.cloned()).unwrap_or_default(), false)
}

/// The id of a chat can be a number in YAML, and all others use a text. `None` is a key that only Python can write.
fn with_text_keys(value: &Value) -> Option<Value> {
    let Some(Dictionary(rows)) = Dictionary::of(value) else {
        return Some(value.clone());
    };
    let mut named = Dictionary::default();
    for (key, value) in rows {
        named.set(to_text(&key)?.into(), value);
    }
    Some(named.into())
}

/// The settings that all apps have. Some are only for the named apps.
const SHARED: [(&str, &[&str]); 28] = [
    ("unauthorized_dm_behavior", &[]),
    ("notice_delivery", &[]),
    ("reply_prefix", &[]),
    ("reply_in_thread", &[]),
    ("cron_continuable_surface", &[]),
    ("require_mention", &[]),
    ("send_read_receipts", &[]),
    ("allowed_chats", &["telegram"]),
    ("group_allowed_chats", &["telegram"]),
    ("allowed_topics", &["telegram"]),
    ("free_response_channels", &[]),
    ("mention_patterns", &[]),
    ("voice_mention_patterns", &[]),
    ("exclusive_bot_mentions", &[]),
    ("observe_unmentioned_group_messages", &["telegram"]),
    ("dm_policy", &[]),
    ("allow_from", &[]),
    ("allow_admin_from", &[]),
    ("user_allowed_commands", &[]),
    ("group_policy", &[]),
    ("group_allow_from", &[]),
    ("group_allow_admin_from", &[]),
    ("group_user_allowed_commands", &[]),
    ("channel_skill_bindings", &["discord", "slack"]),
    ("channel_prompts", &[]),
    ("gateway_restart_notification", &[]),
    ("typing_indicator", &[]),
    ("typing_status_text", &[]),
];

/// The settings of an app for its `extra`. A block at the top of the file gives all settings of the adapter.
fn shared_keys(app: &str, own: &Dictionary, all: &Dictionary, is_root: bool) -> Option<Dictionary> {
    let mut keys = Dictionary::default();
    if is_root {
        keys = own.clone();
        let is_known = |key: &Value| key.as_str().is_some_and(|key| KNOWN_KEYS.contains(&key));
        keys.0.retain(|(key, _)| !is_known(key));
        keys.update(own.part("extra"));
    }
    for (key, apps) in SHARED {
        let Some(value) = own
            .named(key)
            .filter(|_| apps.is_empty() || apps.contains(&app))
        else {
            continue;
        };
        let value = match key {
            "unauthorized_dm_behavior" => {
                let normal = all.named(key).cloned().unwrap_or_else(|| PAIR.into());
                choice(Some(value), &TO_STRANGERS).map_or(normal, Value::from)
            }
            "notice_delivery" => {
                let choice = choice(Some(value), &["public", "private"]);
                choice.unwrap_or_else(|| "public".to_owned()).into()
            }
            "channel_prompts" => with_text_keys(value)?,
            _ => value.clone(),
        };
        keys.set(key.into(), value);
    }
    Some(keys)
}

/// All apps that can have settings: the ones of Hermes, and then the ones of the plugins.
async fn all_apps(near: &Live<'_>, entries: Option<Live<'_>>) -> Done<Vec<App>> {
    let list = near.other("builtins:list");
    let apps = json!([Object::name("gateway.config:Platform")]);
    let mut apps: Vec<App> = list.call("", apps, json!({})).await?;
    let entries = match entries {
        Some(entries) => Some(entries),
        None if near.child("").await?.is_none() => None,
        None => near.make("plugin_entries", json!([]), json!({})).await?,
    };
    let Some(entries) = list.make("", json!([json!(entries)]), json!({})).await? else {
        return Ok(apps);
    };
    for index in 0..entries.length().await? {
        let Some(entry) = entries.item(index).await? else {
            continue;
        };
        let name: Value = entry.field("name").await?;
        let app = near.other("gateway.config:Platform");
        match app.call::<App>("", json!([name]), json!({})).await {
            Ok(app) if !apps.contains(&app) => apps.push(app),
            Ok(_) => {}
            Err(error) if error.is("builtins:ValueError") || error.is("builtins:KeyError") => {}
            Err(error) => return Err(error),
        }
    }
    Ok(apps)
}

/// The `extra` of each app as a person wrote it. Later steps add other settings to it.
fn authored(apps: &Dictionary) -> Dictionary {
    let extra = |(name, own): &(Value, Value)| {
        Some((name.clone(), Dictionary::of(own)?.part("extra").into()))
    };
    Dictionary(apps.0.iter().filter_map(extra).collect())
}

/// `_deep_merge` of Hermes. Nothing in the place of a dictionary does not count.
fn deep_merge(base: &mut Dictionary, other: Dictionary) {
    for (key, value) in other.0 {
        let old = base.get(&key).and_then(Dictionary::of);
        match (old, Dictionary::of(&value)) {
            (Some(mut old), Some(new)) => {
                deep_merge(&mut old, new);
                base.set(key, old.into());
            }
            (Some(_), None) if value.is_null() => {}
            _ => base.set(key, value),
        }
    }
}

/// The settings of the administrator win over the `extra` of a person. Returns what the plugins must know of it.
async fn pin(
    near: &Live<'_>,
    own: &mut Dictionary,
    managed: &Dictionary,
    apps: &mut Dictionary,
) -> Done<Dictionary> {
    let mut pins = Dictionary::default();
    if managed.0.is_empty() {
        return Ok(pins);
    }
    let mut blocks = Dictionary::default();
    let section = managed.named("gateway").cloned().unwrap_or_default();
    merge_apps(near, &managed.clone().into(), &section, &mut blocks, &[]).await?;
    for (name, extra) in &mut own.0 {
        let root = Dictionary::or_empty(managed.get(name));
        let nested = Dictionary::or_empty(blocks.get(name));
        let managed = nested.part("extra");
        let mut mine = Dictionary::or_empty(Some(extra));
        let names = [&root, &root.part("extra"), &nested].map(|part| part.0.clone());
        for (key, _) in names.into_iter().flatten() {
            if managed.get(&key).is_none() {
                mine.remove(&key);
            }
        }
        deep_merge(&mut mine, managed.clone());
        if !managed.0.is_empty() {
            let mut app = Dictionary::or_empty(apps.get(name));
            let mut place = app.part("extra");
            deep_merge(&mut place, managed.clone());
            app.set("extra".into(), place.into());
            apps.set(name.clone(), app.into());
            let is_known = |key: &Value| key.as_str().is_some_and(|key| KNOWN_KEYS.contains(&key));
            let rows = managed.0.iter().filter(|(key, _)| !is_known(key));
            let rows =
                rows.map(|(key, _)| (key.clone(), mine.get(key).cloned().unwrap_or_default()));
            pins.set(name.clone(), Dictionary(rows.collect()).into());
        }
        *extra = mine.into();
    }
    Ok(pins)
}

/// The app and the key of each warning that is in the log already.
struct Told(Vec<(Value, Value)>);

impl Told {
    fn set(self) -> Value {
        let items = self.0.into_iter().map(|items| Tuple { items }).collect();
        json!(Set {
            items,
            is_frozen: false
        })
    }
}

/// The settings of an app, with the ones that a person wrote under `platforms.<app>.extra`. Those win.
fn own_wins(
    extra: &Dictionary,
    block: &Dictionary,
    app: &str,
    is_top: bool,
    told: &mut Told,
) -> Dictionary {
    let place = if is_top {
        format!("the top-level '{app}:' block")
    } else {
        format!("platforms.{app}")
    };
    let mut overlay = |source: &Dictionary| {
        let mut effective = source.clone();
        for (key, value) in &mut effective.0 {
            let Some(own) = extra.get(key) else {
                continue;
            };
            let warning = (app.into(), key.clone());
            if value != own && !told.0.contains(&warning) {
                told.0.push(warning);
                let key = to_text(key).unwrap_or_default();
                tracing::warn!(
                    "{key} set in both {place} and platforms.{app}.extra; platforms.{app}.extra took precedence"
                );
            }
            *value = own.clone();
        }
        effective
    };
    let mut effective = overlay(block);
    if let Some(inner) = block.named("extra").and_then(Dictionary::of) {
        effective.set("extra".into(), overlay(&inner).into());
        // A plugin reads the key directly under the app.
        for (key, _) in inner.0 {
            let is_known = key.as_str().is_some_and(|key| KNOWN_KEYS.contains(&key));
            if let Some(own) = extra.get(&key).filter(|_| !is_known) {
                effective.set(key, own.clone());
            }
        }
    }
    effective
}

/// Copies the settings that all apps have into the `extra` of each app. `None` is a key that only Python can write.
fn share_keys(
    settings: &Dictionary,
    section_apps: &Value,
    all: &Dictionary,
    apps: &mut Dictionary,
    targets: &[String],
    own: &Dictionary,
    told: &mut Told,
) -> Option<()> {
    for app in targets.iter().filter(|app| *app != "local") {
        let (block, is_top) = app_section(settings, app, section_apps);
        let Some(block) = Dictionary::of(&block) else {
            continue;
        };
        let effective = own_wins(&own.part(app), &block, app, is_top, told);
        let keys = shared_keys(app, &effective, all, is_top)?;
        let is_explicit = is_top && block.has("enabled");
        if keys.0.is_empty() && !is_explicit && !block.has("channel_overrides") {
            continue;
        }
        let mut place = apps.part(app);
        let mut extra = place.part("extra");
        if let Some(chats) = block.named("channel_overrides").and_then(Dictionary::of) {
            let mut wishes = Dictionary::default();
            for (chat, wish) in chats.0 {
                if is_dictionary(&wish) {
                    wishes.set(to_text(&chat)?.into(), wish);
                }
            }
            place.set("channel_overrides".into(), wishes.into());
        }
        if let Some(is_on) = block.named("enabled").filter(|_| is_explicit) {
            place.set("enabled".into(), is_on.clone());
            extra.set(EXPLICIT.into(), true.into());
        }
        extra.update(keys);
        place.set("extra".into(), extra.into());
        apps.set(app.as_str().into(), place.into());
    }
    Some(())
}

/// What the plugins read.
struct Given {
    settings: Dictionary,
    /// `gateway.platforms`.
    section_apps: Value,
    /// The `extra` of each app from a person.
    own: Dictionary,
    /// The settings of the administrator.
    pins: Dictionary,
}

/// Each plugin can set variables of the environment from its settings, and add more settings.
async fn ask_plugins(
    near: &Live<'_>,
    entries: Option<Live<'_>>,
    given: &Given,
    apps: &mut Dictionary,
    told: &mut Told,
) -> Done<()> {
    let list = near.other("builtins:list");
    let Some(entries) = list.make("", json!([entries]), json!({})).await? else {
        return Ok(());
    };
    for index in 0..entries.length().await? {
        let Some(entry) = entries.item(index).await? else {
            continue;
        };
        let Some(hook) = entry.child("apply_yaml_config_fn").await? else {
            continue;
        };
        let app: String = entry.field("name").await?;
        let (block, is_top) = app_section(&given.settings, &app, &given.section_apps);
        let Some(block) = Dictionary::of(&block) else {
            continue;
        };
        let mut effective = own_wins(&given.own.part(&app), &block, &app, is_top, told);
        effective.update(given.pins.part(&app));
        let more: Value = match hook
            .call("", json!([given.settings, effective]), json!({}))
            .await
        {
            Ok(more) => more,
            Err(error) => {
                keep_old_variables(near).await?;
                let words = words(near, &error).await?;
                tracing::debug!("apply_yaml_config_fn for {app} raised: {words}");
                continue;
            }
        };
        if let Some(more) = Dictionary::of(&more).filter(|more| !more.0.is_empty()) {
            let mut place = apps.part(&app);
            let mut extra = place.part("extra");
            extra.update(more);
            place.set("extra".into(), extra.into());
            apps.set(app.into(), place.into());
        }
    }
    Ok(())
}

/// Something did not work, so a setting that is not there now is maybe not deleted.
async fn keep_old_variables(near: &Live<'_>) -> Done<()> {
    let cancel = near.other("gateway.platforms._shared:cancel_yaml_env_refresh");
    cancel
        .call::<Value>("", json!([]), json!({}))
        .await
        .map(drop)
}

/// The settings that all of Hermes reads as variables of the environment.
async fn core_variables(near: &Live<'_>, settings: &Dictionary, apps: &mut Dictionary) -> Done<()> {
    let shared = |name: &str| near.other(&format!("gateway.platforms._shared:{name}"));
    let is_skipped: bool = shared("bridge_env_skipped")
        .call("", json!([]), json!({}))
        .await?;
    let set = shared("yaml_env_setter")
        .make("", json!([]), json!({"fallback": true}))
        .await?;
    let is_value = |value: &&Value| !value.is_null();
    let section = settings.part("gateway");
    let all = settings.named("allow_all_users").filter(is_value);
    let all = all
        .or_else(|| section.named("allow_all_users"))
        .filter(is_value);
    let is_ours: bool = near
        .other("gateway.config_loader:_BRIDGED_ALLOW_ALL_USERS")
        .field("")
        .await?;
    let grant = variable(near, GRANT).await?;
    // The word of the owner in the environment wins.
    if !is_skipped && (is_ours || grant.is_none_or(|grant| grant.is_empty())) {
        let undo = near.other("functools:partial");
        let owner = Object::name("gateway.config_loader:_set_bridged_allow_all");
        let undo = undo.make("", json!([owner, is_ours]), json!({})).await?;
        let note = shared("record_yaml_env_prior");
        note.call::<Value>("", json!([GRANT, undo]), json!({}))
            .await?;
        let word = match all {
            Some(all) => text(near, all).await?.to_lowercase(),
            None => String::new(),
        };
        let is_granted = ["true", "1", "yes"].contains(&word.as_str());
        set_owner_of_grant(near, &is_granted.into()).await?;
        let variables = near.other("os:environ");
        if is_granted {
            let args = json!([GRANT, "true"]);
            variables
                .call::<Value>("__setitem__", args, json!({}))
                .await?;
            tracing::warn!(
                "config.yaml allow_all_users: true grants every sender on every platform access (bridged to \
                 GATEWAY_ALLOW_ALL_USERS; an explicit env var wins)."
            );
        } else {
            variables
                .call::<Value>("pop", json!([GRANT, null]), json!({}))
                .await?;
        }
    }
    match set {
        Some(set) => seed_mentions(settings, apps, &set).await,
        None => Ok(()),
    }
}

/// `require_mention` at the top of the file is for Telegram. Signal has its own one.
async fn seed_mentions(settings: &Dictionary, apps: &mut Dictionary, set: &Live<'_>) -> Done<()> {
    let telegram = settings.named("telegram").filter(|own| is_true(own));
    let has_own = |own: &Value| match own {
        own if is_dictionary(own) => Ok(Dictionary::or_empty(Some(own)).has("require_mention")),
        Value::Array(items) => Ok(items.contains(&"require_mention".into())),
        Value::String(text) => Ok(text.contains("require_mention")),
        own => {
            let text = format!("argument of type '{}' is not iterable", class_name(own));
            Err(HermesError::new("builtins:TypeError", text))
        }
    };
    let top = settings
        .named("require_mention")
        .filter(|value| !value.is_null());
    if let Some(top) = top
        && !telegram.map_or(Ok(false), has_own)?
    {
        seed(apps, "telegram", top)?;
        let word = text(set, top).await?.to_lowercase();
        let args = json!(["TELEGRAM_REQUIRE_MENTION", word]);
        set.call::<Value>("", args, json!({})).await?;
    }
    if let Some(own) = settings.part("signal").named("require_mention") {
        seed(apps, "signal", own)?;
        let word = text(set, own).await?.to_lowercase();
        set.call::<Value>("", json!(["SIGNAL_REQUIRE_MENTION", word]), json!({}))
            .await?;
    }
    Ok(())
}

/// `apps.setdefault(app, {}).setdefault("extra", {}).setdefault("require_mention", value)`.
fn seed(apps: &mut Dictionary, app: &str, value: &Value) -> Done<()> {
    let part = |content: &Dictionary, key: &str| match content.named(key) {
        None => Ok(Dictionary::default()),
        Some(value) => Dictionary::of(value).ok_or_else(|| {
            let kind = class_name(value);
            let text = format!("'{kind}' object has no attribute 'setdefault'");
            HermesError::new("builtins:AttributeError", text)
        }),
    };
    let mut own = part(apps, app)?;
    let mut extra = part(&own, "extra")?;
    if !extra.has("require_mention") {
        extra.set("require_mention".into(), value.clone());
    }
    own.set("extra".into(), extra.into());
    apps.set(app.into(), own.into());
    Ok(())
}

/// `config.yaml` of the person, with the settings of the administrator on top.
async fn read_layers(home: &Live<'_>, is_strict: bool, is_local: bool) -> Done<Value> {
    let folder: HermesPath = home.field("").await?;
    let path = json!(HermesPath {
        path: folder.path.join("config.yaml")
    });
    let backend = |name: &str| home.other(&format!("hermes_cli.config_backend:{name}"));
    let mut settings = Value::Null;
    if is_local {
        let layer = backend("local_file_layer")
            .make("", json!([path]), json!({}))
            .await?;
        if let Some(layer) = layer
            && let Some(files) = layer.item(0).await?
        {
            let base = json!([layer.item(1).await?]);
            if files
                .call::<bool>("exists", base.clone(), json!({}))
                .await?
            {
                settings = files.call("read_user_doc", base, json!({})).await?;
            }
        }
    } else if backend("config_exists")
        .call("", json!([path]), json!({}))
        .await?
    {
        settings = backend("read_config_doc")
            .call("", json!([path]), json!({}))
            .await?;
    }
    if !is_true(&settings) {
        settings = json!({});
    }
    let fill = home.other("hermes_cli.config:_expand_env_vars");
    let settings = fill.make("", json!([settings]), json!({})).await?;
    let overlay = home.other("hermes_cli.managed_scope:apply_managed_overlay");
    let named = json!({"strict": is_strict});
    overlay.call("", json!([settings]), named).await
}

/// The same through its name in Python, because a test can replace it.
async fn read_layers_by_name(home: &Live<'_>, is_local: bool) -> Done<Value> {
    let read = home.other("gateway.config_loader:read_yaml_layers");
    let named = if is_local {
        json!({"local_file": true})
    } else {
        json!({})
    };
    read.call("", json!([home]), named).await
}

/// The apps that are a plugin now and were a part of Hermes before.
async fn moved_apps(near: &Live<'_>) -> Done<Vec<String>> {
    let moved = near.other("hermes_cli.left_core_migration:LEFT_CORE");
    let list = near.other("builtins:list");
    let mut names = Vec::new();
    if let Some(moved) = list.make("", json!([moved]), json!({})).await? {
        for index in 0..moved.length().await? {
            if let Some(entry) = moved.item(index).await? {
                let name: Option<String> = entry.field("platform").await?;
                names.extend(name.filter(|name| !name.is_empty()));
            }
        }
    }
    Ok(names)
}

async fn managed_settings(near: &Live<'_>) -> Done<Dictionary> {
    let overlay = near.other("hermes_cli.managed_scope:apply_managed_overlay");
    let managed: Value = overlay.call("", json!([{}]), json!({})).await?;
    Ok(Dictionary::or_empty(Some(&managed)))
}

/// The settings of some apps as the gateway reads them from `config.yaml`, for a look at another profile. `layers`
/// takes the parts of these apps from the settings of the administrator.
pub(super) async fn apps_of_profile(
    near: &Live<'_>,
    (top, nested): (Dictionary, Dictionary),
    names: &[String],
    layers: impl Fn(&Dictionary) -> (Dictionary, Dictionary),
) -> Done<Dictionary> {
    let mut apps = Dictionary::default();
    let section_apps = nested.named("platforms").cloned().unwrap_or_default();
    merge_apps(near, &top.clone().into(), &nested.into(), &mut apps, &[]).await?;
    let mut own = authored(&apps);
    let (mut managed, section) = layers(&managed_settings(near).await?);
    managed.set("gateway".into(), section.into());
    pin(near, &mut own, &managed, &mut apps).await?;
    let mut told = Told(Vec::new());
    let shared = share_keys(
        &top,
        &section_apps,
        &Dictionary::default(),
        &mut apps,
        names,
        &own,
        &mut told,
    );
    shared.ok_or_else(wrong_id)?;
    // The home is not a part of the answer, and a wrong one would be an error.
    for (_, block) in &mut apps.0 {
        let mut rest = Dictionary::or_empty(Some(block));
        rest.remove(&"home_channel".into());
        *block = rest.into();
    }
    Ok(apps)
}

fn wrong_id() -> HermesError {
    let text = "a chat in the settings has an id that is no text and no number";
    HermesError::new("builtins:TypeError", text)
}

/// Puts `config.yaml` on top of the settings of `gateway.json`.
async fn load(call: &Call, known: &mut Dictionary) -> Done<()> {
    let home = Live::argument(call, "home");
    let settings = read_layers_by_name(&home, false).await?;
    if !is_true(&settings) {
        return Ok(());
    }
    let Some(settings) = Dictionary::of(&settings) else {
        return Err(no_mapping(&settings));
    };
    let section = settings.named("gateway").cloned().unwrap_or_default();
    for (key, value) in top_settings(&settings, &section, known) {
        known.set(key.into(), value);
    }
    let section_apps = Dictionary::or_empty(Some(&section))
        .named("platforms")
        .cloned();
    let section_apps = section_apps.unwrap_or_default();
    let moved = moved_apps(&home).await?;
    let whole = Value::from(settings.clone());
    let mut apps = known.part("platforms");
    merge_apps(&home, &whole, &section, &mut apps, &moved).await?;

    let registry = registry(&home).await?;
    // Only the apps with settings get their plugin, because all of them need half a second.
    let entries = match &registry {
        Some(registry) => Some(configured(&home, registry, &whole, &apps).await?),
        None => None,
    };
    let own_plugins = only_plugins(&home, entries.as_ref()).await?;
    let targets = all_apps(&home, own_plugins).await?;
    let targets: Vec<_> = targets.into_iter().map(|App(name)| name).collect();
    // Only `config.yaml` is from the person now, and not the old `gateway.json`.
    let mut written = Dictionary::default();
    merge_apps(&home, &whole, &section, &mut written, &moved).await?;
    let mut own = authored(&written);
    let managed = managed_settings(&home).await?;
    let pins = pin(&home, &mut own, &managed, &mut apps).await?;
    let mut told = Told(Vec::new());
    let shared = share_keys(
        &settings,
        &section_apps,
        known,
        &mut apps,
        &targets,
        &own,
        &mut told,
    );
    if shared.is_none() {
        return Err(wrong_id());
    }
    if registry.is_some() {
        let more = json!({"warned": told.set(), "authored": own, "managed_extra": pins, "entries": entries});
        let hooks = "apply_plugin_yaml_hooks";
        apps = with_apps(
            &home,
            hooks,
            apps,
            |apps| json!([whole, section_apps, apps, registry]),
            more,
        )
        .await?;
    }
    let core = "bridge_core_env_settings";
    apps = with_apps(&home, core, apps, |apps| json!([whole, apps]), json!({})).await?;
    known.set("platforms".into(), apps.into());
    Ok(())
}

/// A function of this module that changes the settings of the apps. It has its Python name, because a test can
/// replace it.
async fn with_apps<'a>(
    near: &Live<'a>,
    name: &str,
    apps: Dictionary,
    args: impl FnOnce(&Live<'a>) -> Value,
    named: Value,
) -> Done<Dictionary> {
    // Python changes a dictionary in its place, so this one must live there.
    let there = near
        .other("builtins:dict")
        .make("", json!([apps]), json!({}))
        .await?;
    let Some(there) = there else {
        return Ok(apps);
    };
    let change = near.other(&format!("gateway.config_loader:{name}"));
    change.call::<Value>("", args(&there), named).await?;
    there.field("").await
}

/// The list of the plugins with chat apps.
async fn registry<'a>(near: &Live<'a>) -> Done<Option<Live<'a>>> {
    let find = async {
        let discover = near.other("hermes_cli.plugins:discover_plugins");
        discover.make("", json!([]), json!({})).await?;
        let registry = near.other("gateway.platform_registry:platform_registry");
        registry.child("").await
    };
    match find.await {
        Ok(registry) => Ok(registry),
        Err(error) => {
            keep_old_variables(near).await?;
            tracing::debug!("plugin discovery skipped: {}", words(near, &error).await?);
            Ok(None)
        }
    }
}

/// The plugins of the apps with settings.
async fn configured<'a>(
    home: &Live<'a>,
    registry: &Live<'a>,
    settings: &Value,
    apps: &Dictionary,
) -> Done<Live<'a>> {
    let wanted = home.other("gateway.platform_activation:activation_predicate");
    let named =
        json!({"yaml_cfg": settings, "platform_names": apps, "home": home, "registry": registry});
    let wanted = wanted.make("", json!([]), named).await?;
    let found = registry
        .make("configured_load", json!([wanted]), json!({}))
        .await?;
    let found = found.unwrap_or_else(|| registry.clone());
    let missing: Value = found.value(1).await?;
    if is_true(&missing) {
        keep_old_variables(home).await?;
    }
    Ok(found.item(0).await?.unwrap_or(found))
}

/// The entries that come from a plugin.
async fn only_plugins<'a>(near: &Live<'a>, entries: Option<&Live<'a>>) -> Done<Option<Live<'a>>> {
    let mut own = Vec::new();
    if let Some(entries) = entries {
        for index in 0..entries.length().await? {
            if let Some(entry) = entries.item(index).await?
                && entry.field::<Value>("source").await? == "plugin"
            {
                own.push(entry);
            }
        }
    }
    let list = near.other("builtins:list");
    list.make("", json!([own]), json!({})).await
}

/// The settings of each app, as they are in the files. Nothing of it changes a variable or loads a plugin.
async fn app_blocks(call: &Call) -> Done<Value> {
    let home = Live::argument(call, "home");
    let old = async || {
        let read = home.other("gateway.config_loader:load_legacy_gateway_json");
        let old: Value = read.call("", json!([home]), json!({})).await?;
        Ok::<_, HermesError>(if is_dictionary(&old) { old } else { json!({}) })
    };
    let read = home.other("gateway.config_loader:_yaml_platform_blocks");
    let also = home.other("builtins:frozenset");
    let also = also
        .make("", json!([Object::argument("also")]), json!({}))
        .await?;
    let blocks = match read
        .call("", json!([home, also, old().await?]), json!({}))
        .await
    {
        Ok(blocks) => Dictionary::or_empty(Some(&blocks)),
        Err(error) => {
            let folder: HermesPath = home.field("").await?;
            warn_about(&home, &folder.path, &error).await?;
            let old = Dictionary::or_empty(Some(&old().await?));
            old.part("platforms")
        }
    };
    let mut named = Dictionary::default();
    for (key, block) in blocks.0 {
        let app: String = app_name(&home, &key).await?;
        if !app.is_empty() && is_dictionary(&block) {
            // The last key with the name of an app wins, and it takes the place of the first one.
            named.set(app.into(), block);
        }
    }
    Ok(named.into())
}

async fn app_name(near: &Live<'_>, key: &Value) -> Done<String> {
    let name = near.other("gateway.config:platform_value");
    name.call("", json!([key]), json!({})).await
}

/// All settings of the apps from the document of `config.yaml`. The other parameters are the ones of the function.
async fn merged_blocks(call: &Call, near: &Live<'_>, settings: &Value) -> Done<Value> {
    let mut known = Dictionary::or_empty(call.get("gw_data").as_ref());
    let old = Live::argument(call, "gw_data");
    let settings = Dictionary::or_empty(Some(settings));
    let section = settings.named("gateway").cloned().unwrap_or_default();
    let mut changed = Dictionary::default();
    for (key, value) in top_settings(&settings, &section, &known) {
        changed.set(key.into(), value);
    }
    known.update(changed.clone());
    old.call::<Value>("update", json!([changed]), json!({}))
        .await?;
    let also: Option<Set<String>> = call.get("also");
    let also = also.map_or_else(Vec::new, |also| also.items);
    let mut short = Vec::new();
    for (key, _) in Dictionary::or_empty(Some(&section)).0 {
        if also.contains(&app_name(near, &key).await?) {
            short.extend(key.as_str().map(str::to_owned));
        }
    }
    let whole = Value::from(settings.clone());
    let slot = super::settings::slot(&old, &"platforms".into()).await?;
    let mut apps = known.part("platforms");
    merge_apps(near, &whole, &section, &mut apps, &short).await?;
    let mut written = Dictionary::default();
    merge_apps(near, &whole, &section, &mut written, &short).await?;
    let mut own = authored(&written);
    let mut managed = managed_settings(near).await?;
    let mut managed_apps = Dictionary::default();
    let managed_section = managed.named("gateway").cloned().unwrap_or_default();
    merge_apps(
        near,
        &managed.clone().into(),
        &managed_section,
        &mut managed_apps,
        &short,
    )
    .await?;
    managed.set("platforms".into(), managed_apps.into());
    pin(near, &mut own, &managed, &mut apps).await?;

    let kinds = near.other("gateway.config:Platform");
    let bundled: Tuple<(Set<String>, Value)> = kinds
        .call("_bundled_plugin_platforms", json!([]), json!({}))
        .await?;
    let mut named = also;
    for (key, _) in &apps.0 {
        named.push(app_name(near, key).await?);
    }
    let blocks = settings.0.iter().filter(|(_, block)| is_dictionary(block));
    let blocks = blocks.filter_map(|(key, _)| key.as_str().map(str::to_owned));
    named.extend(blocks.filter(|key| bundled.items.0.items.contains(key)));
    named.sort();
    named.dedup();
    let list = near.other("builtins:list");
    let all: Vec<App> = list
        .call(
            "",
            json!([Object::name("gateway.config:Platform")]),
            json!({}),
        )
        .await?;
    let mut targets: Vec<_> = all.into_iter().map(|App(name)| name).collect();
    named.retain(|name| !name.is_empty() && !targets.contains(name));
    targets.extend(named);
    let section_apps = Dictionary::or_empty(Some(&section))
        .named("platforms")
        .cloned();
    let mut told = Told(Vec::new());
    let section_apps = section_apps.unwrap_or_default();
    if share_keys(
        &settings,
        &section_apps,
        &known,
        &mut apps,
        &targets,
        &own,
        &mut told,
    )
    .is_none()
    {
        return Err(wrong_id());
    }
    slot.call::<Value>("update", json!([apps]), json!({}))
        .await?;
    Ok(json!(slot))
}

/// `systemd_watchdog_seconds` of another home. Only reading: no plugin runs, and no variable changes.
async fn watchdog(call: &Call) -> Done<Value> {
    const KEY: &str = "systemd_watchdog_seconds";
    let home = Live::argument(call, "home");
    let old = home.other("gateway.config_loader:load_legacy_gateway_json");
    let old: Value = old.call("", json!([home]), json!({})).await?;
    if !is_dictionary(&old) {
        return Ok(Value::Null);
    }
    let is_local = call.get("local_file").as_ref().is_some_and(is_true);
    let overlay = async {
        let copy = home.other("copy:deepcopy");
        let layered = copy.make("", json!([old]), json!({})).await?;
        let settings = read_layers_by_name(&home, is_local).await?;
        let moved = Set {
            items: moved_apps(&home).await?,
            is_frozen: true,
        };
        let merge = home.other("gateway.config_loader:_merge_yaml_platform_blocks");
        let apps: Value = merge
            .call("", json!([settings, moved, layered]), json!({}))
            .await?;
        if is_true(&settings) {
            let Some(settings) = Dictionary::of(&settings) else {
                return Err(no_mapping(&settings));
            };
            let apps = Dictionary::or_empty(Some(&apps));
            let args = |apps: &Live<'_>| {
                json!([
                    settings,
                    apps,
                    Object::name("gateway.bridged_env:check_bridged_env")
                ])
            };
            with_apps(&home, "seed_core_bridge_extra", apps, args, json!({})).await?;
        }
        match layered {
            Some(layered) => layered.field("").await,
            None => Ok(Value::Null),
        }
    };
    let settings = match overlay.await {
        Ok(settings) => settings,
        Err(error) => {
            let folder: HermesPath = home.field("").await?;
            warn_about(&home, &folder.path, &error).await?;
            old
        }
    };
    let settings = Dictionary::or_empty(Some(&settings));
    let here = settings.named(KEY).cloned();
    let there = || settings.part("gateway").named(KEY).cloned();
    Ok(here.or_else(there).unwrap_or_default())
}
