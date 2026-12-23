//! What a turn and the start of the gateway read from the settings: the model, the prompt, the pace of the answers and
//! the times to wait. It is `gateway/run_config_loaders.py` of Hermes.
//!
//! One gateway can serve many profiles. The settings of the chat then come from the profile that runs the turn, and
//! never from the profile that started the gateway.

use serde_json::{Value, json};

use super::{
    adapters::{flag, text},
    ask::{Done, ask, except, must, variable},
    dictionary::{self, Dictionary, is_dictionary},
    settings::{as_float, float, yes},
    settings_files::warn_about,
    steps::member,
};
use crate::gateway::{
    python::{quoted, repr, strip, whole_number, yes_or_no},
    rules::{
        Call, Rule,
        live::Live,
        values::{Object, Truth, Tuple, is_true},
    },
};

const SETTINGS: &str = "gateway.run:_load_gateway_config";
const DEBOUNCE: &str = "gateway.platforms.base:DEFAULT_BUSY_TEXT_DEBOUNCE_SECONDS";
const HARD_CAP: &str = "gateway.platforms.base:DEFAULT_BUSY_TEXT_HARD_CAP_SECONDS";
const DEFAULT_GRACE: &str =
    "gateway.run_config_loaders:DEFAULT_GATEWAY_SIGNAL_INTERRUPT_GRACE_TIMEOUT";
/// The mark of a conversation without its own choice of the speed.
const NO_SPEED: &str = "gateway.run_config_loaders:_SERVICE_TIER_UNSET";
/// The pause before an answer that looks like a person, in thousandths of a second.
const NATURAL_PAUSE: [i64; 2] = [800, 2500];
/// What a new message does while the agent works.
const BUSY_MODES: [&str; 3] = ["interrupt", "queue", "steer"];
const TEXT_MODES: [&str; 2] = ["interrupt", "queue"];
/// The kinds of a chat with one person. A chat without a kind counts as one, because a question there must get an
/// answer that the person can see.
const PRIVATE_CHATS: [&str; 4] = ["dm", "private", "direct", ""];

macro_rules! loader {
    ($name:literal, |$near:ident, $call:ident| $work:expr) => {
        loader!($name, &[], |$near, $call| $work)
    };
    ($name:literal, $needs:expr, |$near:ident, $call:ident| $work:expr) => {
        function!(
            concat!("gateway.run_config_loaders:", $name),
            $needs,
            |$call| {
                let $near = Live::name(&$call, SETTINGS);
                $work.map(|done| json!(done))
            }
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    loader!("_profile_channel_overrides", |near, call| {
        let app = near.given("platform");
        settings_of_app(&near.given("home"), &app).await
    }),
    loader!("streaming_config_for_source", |near, call| {
        streaming(&near.given("runner"), &near.given("source")).await
    }),
    Rule::plain(
        "gateway.run_config_loaders:_allow_silence_value",
        &[],
        |call| Some(may_be_silent(&call.get("value")?).into()),
    ),
    loader!("_effective_allow_silence", |near, call| {
        let settings = Live::optional(&call, "platform_config");
        silence_of(settings.as_ref(), &near.given("source")).await
    }),
    loader!("GatewayConfigLoadersMixin._cfg_str", |near, call| {
        let place: [String; 2] = [call.get("section")?, call.get("key")?];
        async {
            let settings = settings(&near).await?;
            word(&near, &settings, place.each_ref().map(String::as_str)).await
        }
        .await
    }),
    loader!("GatewayConfigLoadersMixin._env_or_cfg_str", |near, call| {
        let place = [call.get("section")?, call.get("key")?];
        let name: String = call.get("env_var")?;
        word_or_variable(&near, &name, place.each_ref().map(String::as_str)).await
    }),
    loader!(
        "GatewayConfigLoadersMixin._load_prefill_messages",
        |near, call| first_messages(&near).await
    ),
    loader!(
        "GatewayConfigLoadersMixin._load_ephemeral_system_prompt",
        |near, call| prompt(&near).await
    ),
    loader!(
        "GatewayConfigLoadersMixin._channel_override",
        |near, call| {
            let place = ["platform", "chat_id", "thread_id", "parent_id"];
            let place = place.map(|name| json!(Object::argument(name)));
            let source = Live::optional(&call, "source");
            of_channel(&near.given("self"), place, source.as_ref()).await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._idle_compact_after_for_source",
        |near, call| {
            let settings: Option<Value> = call.get("user_config")?;
            let settings = settings.unwrap_or_default();
            idle_time(&near.given("self"), &near.given("source"), &settings).await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._serving_channel_config",
        |near, call| {
            let Truth(reads_home) = call.get("unbound_reads_home")?;
            serving(&near.given("self"), &near.given("source"), reads_home).await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._silence_allowed_for_source",
        |near, call| can_stay_silent(&near.given("self"), &near.given("source")).await
    ),
    loader!(
        "GatewayConfigLoadersMixin._silence_notice_suppressed",
        |near, call| has_no_warnings(&near.given("self"), &near.given("source")).await
    ),
    loader!(
        "GatewayConfigLoadersMixin._room_allow_silence",
        |near, call| silence_of_room(&near.given("self"), &near.given("source")).await
    ),
    loader!(
        "GatewayConfigLoadersMixin._resolve_model_for_channel",
        |near, call| {
            async {
                let choice = own_choice(&call, &near).await?;
                let settings = [Object::argument("user_config")];
                let model: Value = near
                    .function("gateway.run:_resolve_gateway_model", settings)
                    .await?;
                let pick = "hermes_cli.model_switch:resolve_effective_model";
                near.function::<Value>(pick, (Value::Null, choice, model))
                    .await
            }
            .await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._get_system_prompt_for_channel",
        |near, call| {
            async {
                if let Some(choice) = own_choice(&call, &near).await? {
                    let prompt: Value = choice.field("system_prompt").await?;
                    if is_true(&prompt) {
                        return Ok(json!(strip(&text(&near, &prompt).await?)));
                    }
                }
                prompt(&near).await
            }
            .await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._load_reasoning_config",
        |near, call| {
            async {
                let args = (near.part_of("", ()).await?, Object::argument("model"));
                let find = "hermes_constants:resolve_reasoning_config";
                near.made_by(find, args).await
            }
            .await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._parse_reasoning_command_args",
        |near, call| {
            let typed: Value = call.get("raw_args")?;
            effort_words(&near, &typed).await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._resolve_session_reasoning_config",
        |near, call| effort(&near.given("self")).await
    ),
    loader!(
        "GatewayConfigLoadersMixin._set_session_reasoning_override",
        |near, call| {
            let key: Value = call.get("session_key")?;
            async {
                if !is_true(&key) {
                    return Ok(());
                }
                let new = match Live::optional(&call, "reasoning_config") {
                    Some(new) => near.made_by("builtins:dict", [new]).await?,
                    None => None,
                };
                let state = conversation(&near.given("self"), &key).await?;
                state.set("reasoning_override", new).await
            }
            .await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._resolve_session_service_tier",
        |near, call| speed(&near.given("self")).await
    ),
    loader!(
        "GatewayConfigLoadersMixin._set_session_service_tier_override",
        |near, call| {
            let key: Value = call.get("session_key")?;
            let Truth(must_clear) = call.get("clear")?;
            async {
                if !is_true(&key) {
                    return Ok(());
                }
                let new = if must_clear {
                    near.other(NO_SPEED)
                } else {
                    near.given("service_tier")
                };
                let state = conversation(&near.given("self"), &key).await?;
                state.set("service_tier_override", new).await
            }
            .await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._load_service_tier",
        |near, call| {
            async {
                let class = near.given("cls");
                let word: Value = class.call("_cfg_str", ("agent", "service_tier")).await?;
                let read = "hermes_cli.cli_config_load:_parse_service_tier_config";
                near.function::<Value>(read, [word]).await
            }
            .await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._daybreak_surface",
        |near, call| { is_chat_of_owner(&near.given("self"), &near.given("source")).await }
    ),
    loader!("GatewayConfigLoadersMixin._load_daybreak", |near, call| {
        async {
            let gateway = near.given("self");
            let source = [near.given("source")];
            let Truth(is_owner) = gateway.call("_daybreak_surface", source).await?;
            let settings = if is_owner {
                settings(&near).await?
            } else {
                Value::Null
            };
            Ok(at(&settings, ["agent", "daybreak"]) == Some(&Value::Bool(true)))
        }
        .await
    }),
    loader!(
        "GatewayConfigLoadersMixin._load_show_reasoning",
        |near, call| {
            let settings = settings(&near).await;
            settings.map(|settings| yes(at(&settings, ["display", "show_reasoning"]), false))
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._load_busy_input_mode",
        |near, call| {
            let place = ["display", "busy_input_mode"];
            let word = word_or_variable(&near, "HERMES_GATEWAY_BUSY_INPUT_MODE", place).await;
            word.map(|word| Some(word.to_lowercase()).filter(|word| is_in(word, &BUSY_MODES[1..])))
                .map(|word| word.unwrap_or_else(|| "interrupt".to_owned()))
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._load_busy_text_mode",
        |near, call| {
            async {
                let place = ["display", "busy_text_mode"];
                let word = word_or_variable(&near, "HERMES_GATEWAY_BUSY_TEXT_MODE", place).await?;
                let word = word.to_lowercase();
                if is_in(&word, &TEXT_MODES) {
                    return Ok(word);
                }
                let class = near.other("gateway.run:GatewayRunner");
                let mode: Value = class.call("_load_busy_input_mode", ()).await?;
                Ok(text_mode(mode.as_str()).to_owned())
            }
            .await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._busy_modes_from_config",
        |near, call| {
            let settings: Value = call.get("config")?;
            let normal = [call.get("fallback_input")?, call.get("fallback_text")?];
            busy_modes(&near, &settings, normal).await
        }
    ),
    Rule::plain(
        "gateway.run_config_loaders:GatewayConfigLoadersMixin._busy_text_timing_from_config",
        &[DEBOUNCE, HARD_CAP],
        |call| {
            let settings: Value = call.get("config")?;
            Some(busy_times(&settings, normal_times(call)?).into())
        },
    ),
    loader!(
        "GatewayConfigLoadersMixin._human_delay_from_config",
        |near, call| {
            let settings: Value = call.get("config")?;
            pause(&near, &settings).await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._snapshot_profile_busy_modes",
        &[DEBOUNCE, HARD_CAP],
        |near, call| {
            let settings: Value = call.get("config")?;
            let times = busy_times(&settings, normal_times(&call)?);
            remember_modes(&near.given("self"), &settings, times).await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._busy_profile_name_for_source",
        |near, call| busy_profile(&near.given("self"), &near.given("source")).await
    ),
    loader!(
        "GatewayConfigLoadersMixin._effective_busy_mode",
        |near, call| {
            let field: String = call.get("attr")?;
            busy_mode(&near.given("self"), &near.given("source"), &field).await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._effective_busy_input_mode",
        |near, call| busy_mode(
            &near.given("self"),
            &near.given("source"),
            "_busy_input_mode"
        )
        .await
    ),
    loader!(
        "GatewayConfigLoadersMixin._effective_busy_text_mode",
        |near, call| busy_mode(
            &near.given("self"),
            &near.given("source"),
            "_busy_text_mode"
        )
        .await
    ),
    loader!(
        "GatewayConfigLoadersMixin._warn_unparsable_timeout",
        |near, call| {
            let (key, value): (String, Value) = (call.get("cfg_key")?, call.get("raw")?);
            let normal = as_float(&call.get("default")?)?;
            warn_about_time(&near, &key, &value, normal).await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._load_restart_drain_timeout",
        |near, call| {
            async {
                let key = "restart_drain_timeout";
                let name = "HERMES_RESTART_DRAIN_TIMEOUT";
                let word = word_or_variable(&near, name, ["agent", key]).await?;
                let time = Time::of(&near, "restart_drain_timeout", "RESTART_DRAIN_TIMEOUT");
                let seconds = time.read(&json!(word)).await?;
                if !word.is_empty() && seconds == time.normal().await? {
                    time.warn(&json!(word)).await?;
                }
                Ok(seconds)
            }
            .await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._load_launchd_exit_timeout",
        |near, call| {
            let seconds = as_float(&call.get("drain_timeout")?)?;
            limit_of_mac(&near, seconds).await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._load_env_or_agent_cfg_timeout",
        |near, call| {
            let (name, key): (String, String) = (call.get("env_var")?, call.get("cfg_key")?);
            let time = Time {
                key: &key,
                parse: near.given("parse"),
                normal: near.given("default"),
            };
            time.read_variable_or_agent(&name).await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._load_restart_after_turn_timeout",
        |near, call| {
            let time = "restart_after_turn_timeout";
            let time = Time::of(&near, time, "RESTART_AFTER_TURN_TIMEOUT");
            time.read_variable_or_agent("HERMES_RESTART_AFTER_TURN_TIMEOUT")
                .await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._load_cron_drain_timeout",
        |near, call| {
            let time = Time::of(&near, "cron_drain_timeout", "CRON_DRAIN_TIMEOUT");
            time.read_variable_or_agent("HERMES_CRON_DRAIN_TIMEOUT")
                .await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._load_signal_interrupt_grace_timeout",
        |near, call| {
            async {
                let key = "signal_interrupt_grace_timeout";
                let settings = settings(&near).await?;
                let value = at(&settings, ["gateway", key]).cloned().unwrap_or_default();
                let time = Time::of(&near, key, "SIGNAL_INTERRUPT_GRACE_TIMEOUT");
                let seconds = time.read(&value).await?;
                if !value.is_null() && value != "" {
                    time.warn(&value).await?;
                }
                Ok(seconds)
            }
            .await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._post_interrupt_grace_timeout",
        |near, call| grace(&near.given("self")).await
    ),
    loader!(
        "GatewayConfigLoadersMixin._load_background_notifications_mode",
        |near, call| notice_mode(&near).await
    ),
    loader!(
        "GatewayConfigLoadersMixin._load_provider_routing",
        |near, call| {
            async {
                let read = async {
                    let settings = near.part_of("", ()).await?;
                    settings.make("get", ["provider_routing"]).await
                };
                Ok(match except(read.await)?.unwrap_or_default() {
                    Some(routing) if routing.is_true().await? => json!(routing),
                    _ => json!({}),
                })
            }
            .await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._load_fallback_model",
        |near, call| {
            async {
                let settings = async { chain(&near.part_of("", ()).await?).await };
                except(settings.await).map(Result::unwrap_or_default)
            }
            .await
        }
    ),
    loader!(
        "GatewayConfigLoadersMixin._refresh_fallback_model",
        |near, call| read_chain_again(&near.given("self")).await
    ),
    loader!(
        "GatewayConfigLoadersMixin._apply_fallback_chain_to_agent",
        |near, call| {
            let is_there = Live::optional(&call, "agent").is_some();
            async {
                if is_there {
                    give_chain(&near.given("agent")).await?;
                }
                Ok(())
            }
            .await
        }
    ),
];

/// The settings of the active profile.
async fn settings(near: &Live<'_>) -> Done<Value> {
    near.function(SETTINGS, ()).await
}

/// A value in a section of the settings.
fn at<'a>(settings: &'a Value, [section, key]: [&str; 2]) -> Option<&'a Value> {
    dictionary::field(dictionary::field(settings, section)?, key)
}

/// The same as a text without spaces at its ends. A value that counts as false in Python is an empty text.
async fn word(near: &Live<'_>, settings: &Value, place: [&str; 2]) -> Done<String> {
    match at(settings, place).filter(|value| is_true(value)) {
        Some(value) => Ok(strip(&text(near, value).await?).to_owned()),
        None => Ok(String::new()),
    }
}

/// A variable of the environment wins over the settings.
async fn word_or_variable(near: &Live<'_>, name: &str, place: [&str; 2]) -> Done<String> {
    let known = variable(near, name).await?.unwrap_or_default();
    let known = strip(&known);
    if !known.is_empty() {
        return Ok(known.to_owned());
    }
    near.given("cls").call("_cfg_str", place).await
}

fn is_in(word: &str, words: &[&str]) -> bool {
    words.contains(&word)
}

/// The profile that runs the turn, if it is not the profile that started the gateway.
async fn other_profile(gateway: &Live<'_>, source: &Live<'_>) -> Done<Option<Value>> {
    let identity = "gateway.session_identity:identity_of";
    let identity = gateway.made_by(identity, [source]).await?;
    let profile: Option<Value> = match identity {
        Some(identity) => identity.field("runtime_profile").await?,
        None => source.known_field("profile").await?,
    };
    let Some(profile) = profile.filter(is_true) else {
        return Ok(None);
    };
    let first: Option<Value> = gateway.known_field("_primary_profile_name").await?;
    let first = first.filter(is_true).unwrap_or_else(|| "default".into());
    Ok((profile != first).then_some(profile))
}

/// The settings of live answers for the profile that runs the turn.
async fn streaming<'a>(gateway: &Live<'a>, source: &Live<'_>) -> Done<Live<'a>> {
    let mut config = gateway.child("config").await?;
    let has_profiles: Value = match &config {
        Some(config) => {
            super::turn_text::attribute(config, Some(config), "multiplex_profiles", false).await?
        }
        None => Value::Null,
    };
    if has_profiles == true
        && source.child("").await?.is_some()
        && let Some(profile) = other_profile(gateway, source).await?
        && let Some(all) = gateway.child("_profile_configs").await?
        && all.is_true().await?
    {
        config = all.make("get", (profile, config)).await?;
    }
    let live = match config {
        Some(config) => config.child("streaming").await?,
        None => None,
    };
    if let Some(live) = live
        && live.is_true().await?
    {
        return Ok(live);
    }
    must(
        gateway
            .made_by("gateway.config:StreamingConfig", ())
            .await?,
    )
}

/// The settings with only the rooms of one app and its choice for silence, from the file of a profile. The gateway
/// reads the file of its own profile in the same way.
async fn settings_of_app<'a>(home: &Live<'a>, app: &Live<'_>) -> Done<Live<'a>> {
    let name: Value = app.field("value").await?;
    let name = text(home, &name).await?;
    let (rooms, may_be_silent) = match except(rooms_of_app(home, &name).await)? {
        Ok(found) => found,
        Err(error) => {
            let folder: String = home.function("builtins:str", [home]).await?;
            warn_about(home, folder.as_ref(), &error).await?;
            (json!({}), Value::Null)
        }
    };
    let app = json!({"channel_overrides": rooms, "allow_silence": may_be_silent});
    let settings = home.other("gateway.config:GatewayConfig");
    let settings = settings.part_of("from_dict", [json!({"platforms": {name: app}})]);
    settings.await
}

/// The rooms of an app with their own settings, and whether the app can stay silent.
async fn rooms_of_app(home: &Live<'_>, name: &str) -> Done<(Value, Value)> {
    let file = home.make("__truediv__", ["config.yaml"]).await?;
    let all: Value = home.function(SETTINGS, [file]).await?;
    let gateway = dictionary::field(&all, "gateway");
    let merge = "gateway.config_loader:merge_platform_sections";
    let merged: Value = home.function(merge, (&all, gateway, json!({}))).await?;
    let merged = dictionary::field(&merged, name).filter(|app| is_true(app));
    let merged = merged.cloned().unwrap_or_else(|| json!({}));
    let mut rooms = dictionary::field(&merged, "channel_overrides").cloned();
    let config = home.other("gateway.config:PlatformConfig");
    let extra = async |app: &Value| -> Done<Dictionary> {
        let config = config.part_of("from_dict", [app]).await?;
        config.field("extra").await
    };
    let mut choices = extra(&merged).await?;
    let nested = gateway.and_then(|gateway| dictionary::field(gateway, "platforms"));
    let find = home.other("gateway.config_loader:platform_section");
    let found = find.part_of("", (&all, name, nested)).await?;
    let (section, Truth(is_at_top)): (Value, Truth) =
        (found.value(0).await?, found.value(1).await?);
    let own = dictionary::field(&section, "channel_overrides").filter(|rooms| is_dictionary(rooms));
    rooms = own.cloned().or(rooms);
    if is_at_top && is_dictionary(&section) {
        // The keys at the top win, but not over what the person wrote into the part `extra` of the app.
        choices.update(extra(&section).await?);
        choices.update(Dictionary::or_empty(dictionary::field(&merged, "extra")));
    }
    let rooms = rooms.filter(is_dictionary).unwrap_or_else(|| json!({}));
    let choice = choices.named("allow_silence").cloned();
    Ok((rooms, choice.unwrap_or_default()))
}

/// Whether the agent can stay silent in a room or in an app. To allow it takes a real yes, and a text such as "true"
/// is none.
fn may_be_silent(value: &Value) -> Value {
    match value {
        Value::Bool(_) => value.clone(),
        Value::String(word) if !yes_or_no(word, true) => false.into(),
        _ => Value::Null,
    }
}

/// The first room of the chat, the thread and the chat above it decides. A room without a choice leaves it to the app.
async fn silence_of(settings: Option<&Live<'_>>, source: &Live<'_>) -> Done<Value> {
    let Some(settings) = settings else {
        return Ok(Value::Null);
    };
    let rooms = settings.child("channel_overrides").await?;
    let find = source.other("gateway.run:_channel_override_lookup_keys");
    let named = json!({
        "thread_id": source.field::<Value>("thread_id").await?,
        "parent_id": source.field::<Value>("parent_chat_id").await?,
    });
    let chat: Value = source.field("chat_id").await?;
    let keys: Vec<Value> = find.call_named("", [chat], named).await?;
    if let Some(rooms) = rooms {
        for key in keys {
            if let Some(room) = rooms.make("get", [key]).await? {
                let choice = may_be_silent(&room.field("allow_silence").await?);
                if !choice.is_null() {
                    return Ok(choice);
                }
                break;
            }
        }
    }
    Ok(match settings.child("extra").await? {
        Some(extra) => may_be_silent(&extra.call("get", ["allow_silence"]).await?),
        None => Value::Null,
    })
}

/// Messages that Hermes puts before each chat. They are in a file with a list.
async fn first_messages(near: &Live<'_>) -> Done<Value> {
    let nothing = || json!([]);
    let known = variable(near, "HERMES_PREFILL_MESSAGES_FILE").await?;
    let mut file = known.unwrap_or_default();
    if file.is_empty() {
        let settings = settings(near).await?;
        let key = "prefill_messages_file";
        let own = dictionary::field(&settings, key).filter(|file| is_true(file));
        let old = at(&settings, ["agent", key]).filter(|file| is_true(file));
        if let Some(name) = own.or(old) {
            file = text(near, name).await?;
        }
    }
    if file.is_empty() {
        return Ok(nothing());
    }
    let mut path = must(
        near.made_by("gateway.run_config_loaders:Path", [file])
            .await?,
    )?;
    path = path.part_of("expanduser", ()).await?;
    let Truth(is_full) = path.call("is_absolute", ()).await?;
    if !is_full {
        let home = near.made_by("gateway.run:_gateway_config_home", ()).await?;
        path = must(home)?.part_of("__truediv__", [path]).await?;
    }
    let name: String = near.function("builtins:str", [&path]).await?;
    let Truth(is_there) = path.call("exists", ()).await?;
    if !is_there {
        tracing::warn!("Prefill messages file not found: {name}");
        return Ok(nothing());
    }
    let read = async {
        let content: Value = path.call("read_text", ["utf-8-sig"]).await?;
        near.function::<Value>("json:loads", [content]).await
    };
    Ok(match except(read.await)? {
        Ok(messages) if messages.is_array() => messages,
        Ok(_) => {
            tracing::warn!("Prefill messages file must contain a JSON array: {name}");
            nothing()
        }
        Err(error) => {
            let error = error.text();
            tracing::warn!("Failed to load prefill messages from {name}: {error}");
            nothing()
        }
    })
}

/// The prompt of the program that the person uses, or that of the settings.
async fn prompt(near: &Live<'_>) -> Done<Value> {
    let name = ["HERMES_EPHEMERAL_SYSTEM_PROMPT"];
    let find = "agent.session_client_env:session_env";
    let prompt: Value = near.function(find, name).await?;
    if is_true(&prompt) {
        return Ok(prompt);
    }
    let settings = near.make("", ()).await?;
    let find = "gateway.run_config_loaders:resolve_ephemeral_system_prompt";
    near.function(find, [settings]).await
}

/// The settings with the rooms that count for the chat. The number of a chat can be the same in the bots of two
/// profiles, so the profile that started the gateway must not decide for another one.
async fn serving<'a>(
    gateway: &Live<'a>,
    source: &Live<'_>,
    reads_home: bool,
) -> Done<Option<Live<'a>>> {
    let config = gateway.child("config").await?;
    let is_other = other_profile(gateway, source).await?.is_some();
    if is_other || (config.is_none() && reads_home) {
        let home = gateway
            .part_of("_resolve_profile_home_for_source", [source])
            .await?;
        let app = source.part("platform").await?;
        return settings_of_app(&home, &app).await.map(Some);
    }
    Ok(config)
}

/// The own settings of a room: of the chat, of the thread, or of the chat above it.
async fn of_channel<'a>(
    gateway: &Live<'a>,
    [app, chat, thread, parent]: [Value; 4],
    source: Option<&Live<'_>>,
) -> Done<Option<Live<'a>>> {
    let config = match source {
        Some(source) => gateway.make("_serving_channel_config", [source]).await?,
        None => gateway.child("config").await?,
    };
    let Some(config) = config else {
        return Ok(None);
    };
    if !config.is_true().await? {
        return Ok(None);
    }
    let find = gateway.other("gateway.run:_get_channel_override");
    let named = json!({"thread_id": thread, "parent_id": parent});
    find.make_named("", (config, app, chat), named).await
}

/// The same for the arguments of a function.
async fn own_choice<'a>(call: &'a Call, near: &Live<'a>) -> Done<Option<Live<'a>>> {
    let place = ["platform", "chat_id", "thread_id", "parent_id"];
    let place = place.map(|name| json!(Object::argument(name)));
    let source = Live::optional(call, "source");
    of_channel(&near.given("self"), place, source.as_ref()).await
}

/// The seconds without a message after which Hermes makes the conversation shorter.
async fn idle_time(gateway: &Live<'_>, source: &Live<'_>, settings: &Value) -> Done<Value> {
    let mut place = [const { Value::Null }; 4];
    for (value, name) in
        place
            .iter_mut()
            .zip(["platform", "chat_id", "thread_id", "parent_chat_id"])
    {
        *value = source.field(name).await?;
    }
    if !is_true(&place[1]) {
        place[1] = "".into();
    }
    if let Some(room) = of_channel(gateway, place, Some(source)).await? {
        let own: Option<Value> = room.known_field("idle_compact_after_seconds").await?;
        if let Some(own) = own.filter(|own| !own.is_null()) {
            return Ok(own);
        }
    }
    let seconds = at(settings, ["compression", "idle_compact_after_seconds"]);
    let seconds = seconds.and_then(whole_number).unwrap_or_default();
    Ok(seconds.max(0).into())
}

/// Whether an answer without words is right here. A clear choice of the room or of the app wins. Without one, a shared
/// chat without warnings stays silent. A chat with one person always gets the notice, because it is the only answer.
async fn can_stay_silent(gateway: &Live<'_>, source: &Live<'_>) -> Done<Value> {
    let check = gateway.other("gateway.response_filters:silence_allowed");
    let turn = [
        Object::argument("display_kind"),
        Object::argument("reply_expected"),
    ];
    let is_right: Value = check.call("", &turn).await?;
    if is_true(&is_right) {
        return Ok(true.into());
    }
    let with = |choice: Value| json!({"allow_silence": choice, "agent_result": Object::argument("agent_result")});
    let choice: Value = gateway.call("_room_allow_silence", [source]).await?;
    if choice.is_null() && is_shared(source).await? {
        let Truth(is_quiet) = gateway.call("_silence_notice_suppressed", [source]).await?;
        if is_quiet {
            let is_silent: Value = check.call_named("", &turn, with(true.into())).await?;
            if is_true(&is_silent) {
                let app: Value = source.field("platform.value").await?;
                let chat: Value = source.field("chat_id").await?;
                let chat = Some(chat)
                    .filter(is_true)
                    .unwrap_or_else(|| "unknown".into());
                let (app, chat) = (text(source, &app).await?, text(source, &chat).await?);
                tracing::info!(
                    "silence marker kept silent: warning notifications are suppressed for {app} chat={chat}"
                );
            }
            return Ok(is_silent);
        }
    }
    check.call_named("", &turn, with(choice)).await
}

async fn is_shared(source: &Live<'_>) -> Done<bool> {
    let kind: Option<Value> = source.known_field("chat_type").await?;
    let kind = match kind.filter(is_true) {
        Some(kind) => text(source, &kind).await?,
        None => String::new(),
    };
    let kind = strip(&kind).to_lowercase();
    Ok(!is_in(&kind, &PRIVATE_CHATS))
}

/// Whether the profile that runs the turn has no warnings in this app. After an error it has them.
async fn has_no_warnings(gateway: &Live<'_>, source: &Live<'_>) -> Done<bool> {
    let check = async {
        let app = [source.child("platform").await?];
        let check = "gateway.warning_notifications:warning_notifications_enabled";
        gateway.function::<Truth>(check, app).await
    };
    let scope = "_media_delivery_scope_for_source";
    match except(gateway.within(scope, [source], check).await)? {
        Ok(Truth(has_warnings)) => Ok(!has_warnings),
        Err(error) => {
            let chat = chat_of(source).await?;
            let error = error.text();
            tracing::debug!("Warning policy lookup failed for {chat}; keeping the notice: {error}");
            Ok(false)
        }
    }
}

async fn chat_of(source: &Live<'_>) -> Done<String> {
    let chat: Value = source.known_field("chat_id").await?.unwrap_or_default();
    text(source, &chat).await
}

/// The choice of the room or of the app. After an error there is none, and the normal rule counts.
async fn silence_of_room(gateway: &Live<'_>, source: &Live<'_>) -> Done<Value> {
    let read = async {
        let named = json!({"unbound_reads_home": true});
        let method = "_serving_channel_config";
        let config = gateway.make_named(method, [source], named).await?;
        let apps = match config {
            Some(config) => config.child("platforms").await?,
            None => None,
        };
        let app = [source.child("platform").await?];
        let settings = match apps {
            Some(apps) => apps.make("get", app).await?,
            None => None,
        };
        silence_of(settings.as_ref(), source).await
    };
    match except(read.await)? {
        Ok(choice) => Ok(choice),
        Err(error) => {
            let chat = chat_of(source).await?;
            let error = error.text();
            tracing::warn!(
                "Room allow_silence lookup failed for {chat}; keeping the reply rule: {error}"
            );
            Ok(Value::Null)
        }
    }
}

/// The words after `/reasoning`, and whether the choice is for all chats.
async fn effort_words(near: &Live<'_>, typed: &Value) -> Done<Value> {
    let typed = if is_true(typed) {
        strip(&text(near, typed).await?).replace('—', "--")
    } else {
        String::new()
    };
    let words: Vec<String> = if typed.is_empty() {
        Vec::new()
    } else {
        match near.function("shlex:split", [&typed]).await {
            Err(error) if error.is("builtins:ValueError") => crate::gateway::python::words(&typed)
                .map(str::to_owned)
                .collect(),
            words => words?,
        }
    };
    let (marks, words): (Vec<_>, Vec<_>) = words.into_iter().partition(|word| word == "--global");
    let words = strip(&words.join(" ")).to_lowercase();
    let items = (words, !marks.is_empty());
    Ok(json!(Tuple { items }))
}

/// The key of the conversation that a function works for.
async fn key_of(gateway: &Live<'_>) -> Done<Value> {
    let args = (Object::argument("source"), Object::argument("session_key"));
    gateway.call("_resolve_session_key_or_none", args).await
}

async fn conversation<'a>(gateway: &Live<'a>, key: &Value) -> Done<Live<'a>> {
    let state = gateway.part_of("_session_state", [key]).await?;
    state.part("conversation").await
}

/// How much the agent thinks: the choice of the conversation, that of a chat on this computer, or that of the settings.
async fn effort<'a>(gateway: &Live<'a>) -> Done<Option<Live<'a>>> {
    let key = key_of(gateway).await?;
    if is_true(&key)
        && let Some(state) = gateway.make("_peek_session_state", [&key]).await?
        && let Some(own) = state.child("conversation.reasoning_override").await?
    {
        return Ok(Some(own));
    }
    let policy = "gateway.session_setting_commands:local_policy";
    let args = (gateway, Object::argument("source"));
    if let Some(policy) = gateway.made_by(policy, args).await? {
        return policy
            .make("current_reasoning_config", (gateway, key))
            .await;
    }
    let model = [Object::argument("model")];
    gateway.make("_load_reasoning_config", model).await
}

/// How fast the answers come. The choice of the conversation can also be the normal speed, so `None` is a choice.
async fn speed(gateway: &Live<'_>) -> Done<Value> {
    let key = key_of(gateway).await?;
    if is_true(&key)
        && let Some(state) = gateway.make("_peek_session_state", [&key]).await?
    {
        let own = state.child("conversation.service_tier_override").await?;
        let is_open = match &own {
            Some(own) => own.same(&own.other(NO_SPEED)).await?,
            None => false,
        };
        if !is_open {
            return Ok(json!(own));
        }
    }
    let find = "gateway.session_setting_commands:local_live_for_route";
    if let Some(live) = gateway.made_by(find, (gateway, &key)).await? {
        let policy = "gateway.session_setting_commands:local_policy";
        let args = (gateway, live.child("source").await?);
        if let Some(policy) = gateway.made_by(policy, args).await? {
            return policy.call("current_service_tier", (gateway, key)).await;
        }
    }
    gateway.call("_load_service_tier", ()).await
}

/// Whether the chat is the own chat of the owner on this computer. Other people can be in all other chats. A chat with
/// rules that cannot be read is none.
async fn is_chat_of_owner(gateway: &Live<'_>, source: &Live<'_>) -> Done<bool> {
    if source.child("platform").await?.is_none() || member(source, "platform").await? != "local" {
        return Ok(false);
    }
    let policy = "gateway.session_policy:policy_for_source";
    let policy = gateway.made_by(policy, (gateway, source)).await;
    let Ok(Some(policy)) = except(policy)? else {
        return Ok(false);
    };
    let label: Value = policy.known_field("source").await?.unwrap_or_default();
    let labels = gateway.other("gateway.session_policy:DAYBREAK_LABELS");
    let Truth(is_owner) = labels.call("__contains__", [label]).await?;
    Ok(is_owner)
}

fn text_mode(input: Option<&str>) -> &'static str {
    if input == Some("queue") {
        "queue"
    } else {
        "interrupt"
    }
}

/// What a new message does while the agent works, and what a new text does.
async fn busy_modes(near: &Live<'_>, settings: &Value, normal: [Value; 2]) -> Done<Value> {
    let [normal_input, normal_text] = normal;
    let read = async |key| -> Done<String> {
        let word = word(near, settings, ["display", key]).await?;
        Ok(word.to_lowercase())
    };
    let (input, words) = (
        read("busy_input_mode").await?,
        read("busy_text_mode").await?,
    );
    let is_known = is_in(&input, &BUSY_MODES);
    let words = match () {
        () if is_in(&words, &TEXT_MODES) => words.into(),
        () if is_known => text_mode(Some(&input)).into(),
        () => normal_text,
    };
    let input = if is_known { input.into() } else { normal_input };
    let items = (input, words);
    Ok(json!(Tuple { items }))
}

fn normal_times(call: &Call) -> Option<[f64; 2]> {
    let [short, long]: [Value; 2] = [call.need(DEBOUNCE)?, call.need(HARD_CAP)?];
    Some([as_float(&short)?, as_float(&long)?])
}

/// How long Hermes waits for more texts of the person. A wrong value gets a warning and counts as not there.
fn busy_times(settings: &Value, normal: [f64; 2]) -> Value {
    let keys = ["busy_text_debounce_seconds", "busy_text_hard_cap_seconds"];
    let mut items = Vec::new();
    for (key, normal) in keys.into_iter().zip(normal) {
        let value = at(settings, ["display", key]).filter(|value| *value != "");
        let seconds = value.map(|value| {
            let seconds = as_float(value).filter(|seconds| *seconds >= 0.0);
            seconds.unwrap_or_else(|| {
                let (value, normal) = (repr(value), repr(&float(normal)));
                tracing::warn!(
                    "display.{key}={value} is not a non-negative number; using {normal}"
                );
                f64::NAN
            })
        });
        let seconds = seconds.filter(|seconds| !seconds.is_nan());
        items.push(float(seconds.unwrap_or(normal)));
    }
    json!(Tuple { items })
}

/// The shortest and the longest pause before an answer. A wrong value gets a warning and counts as not there.
async fn pause(near: &Live<'_>, settings: &Value) -> Done<Value> {
    let natural = json!(Tuple {
        items: NATURAL_PAUSE
    });
    let mode = word(near, settings, ["human_delay", "mode"])
        .await?
        .to_lowercase();
    match mode.as_str() {
        // An empty text is not the same as a missing one, but Python reads only the missing one as off.
        "" if at(settings, ["human_delay", "mode"]).is_none_or(|mode| !is_true(mode)) => {
            return Ok(Value::Null);
        }
        "off" => return Ok(Value::Null),
        "natural" => return Ok(natural),
        "custom" => {}
        _ => {
            let mode = quoted(&mode);
            tracing::warn!("human_delay.mode={mode} is not off/natural/custom; using natural");
            return Ok(natural);
        }
    }
    let mut items = NATURAL_PAUSE;
    for (key, time) in ["min_ms", "max_ms"].into_iter().zip(&mut items) {
        let value = at(settings, ["human_delay", key]).filter(|value| *value != "");
        let Some(value) = value else {
            continue;
        };
        if let Some(number) = whole_number(value).filter(|number| *number >= 0) {
            *time = number;
        } else {
            let value = repr(value);
            tracing::warn!("human_delay.{key}={value} is not a non-negative integer; using {time}");
        }
    }
    let [shortest, longest] = items;
    if shortest > longest {
        tracing::warn!(
            "human_delay.min_ms={shortest} exceeds human_delay.max_ms={longest}; using natural range"
        );
        return Ok(natural);
    }
    Ok(json!(Tuple { items }))
}

/// Keeps what a profile wants while its agent works. It counts until the gateway stops.
async fn remember_modes(gateway: &Live<'_>, settings: &Value, times: Value) -> Done<()> {
    let mut normal = ["_busy_input_mode", "_busy_text_mode"].map(Value::from);
    for name in &mut normal {
        let known = gateway.known_field(name.as_str().unwrap_or_default());
        *name = known.await?.unwrap_or_else(|| "interrupt".into());
    }
    let modes = busy_modes(gateway, settings, normal).await?;
    let pause = pause(gateway, settings).await?;
    let rows = [
        ("_busy_input_modes_by_profile", modes["$tuple"][0].clone()),
        ("_busy_text_modes_by_profile", modes["$tuple"][1].clone()),
        ("_busy_text_timing_by_profile", times),
        ("_human_delay_by_profile", pause),
    ];
    for (name, value) in rows {
        let all = gateway.part_of("__dict__.setdefault", (name, json!({})));
        let row = (Object::argument("profile_name"), value);
        all.await?.call::<Value>("__setitem__", row).await?;
    }
    Ok(())
}

/// The profile whose choice counts, if the gateway serves many.
async fn busy_profile(gateway: &Live<'_>, source: &Live<'_>) -> Done<Option<String>> {
    if !flag(gateway, "config.multiplex_profiles").await? {
        return Ok(None);
    }
    let name: Option<Value> = source.known_field("profile").await?;
    let mut name = match name.filter(is_true) {
        Some(name) => strip(&text(source, &name).await?).to_owned(),
        None => String::new(),
    };
    if name.is_empty() {
        let found = gateway.call::<Value>("_profile_name_for_source", [source]);
        let found = except(found.await)?.unwrap_or_default();
        if is_true(&found) {
            strip(&text(source, &found).await?).clone_into(&mut name);
        }
    }
    Ok(Some(name).filter(|name| !name.is_empty()))
}

async fn busy_mode(gateway: &Live<'_>, source: &Live<'_>, field: &str) -> Done<Value> {
    let normal: Option<Value> = gateway.known_field(field).await?;
    let normal = normal.unwrap_or_else(|| "interrupt".into());
    let Some(profile) = busy_profile(gateway, source).await? else {
        return Ok(normal);
    };
    match gateway.child(&format!("{field}s_by_profile")).await? {
        Some(modes) if modes.is_one_of(&["builtins:dict"]).await? => {
            modes.call("get", (profile, normal)).await
        }
        _ => Ok(normal),
    }
}

/// A warning when a time in the settings is no number.
async fn warn_about_time(near: &Live<'_>, key: &str, value: &Value, normal: f64) -> Done<()> {
    if as_float(value).is_none() {
        let value = text(near, value).await?;
        tracing::warn!("Invalid {key} '{value}', using default {normal:.0}s");
    }
    Ok(())
}

/// A time to wait, in seconds.
struct Time<'a, 'b> {
    /// Its name in the settings.
    key: &'b str,
    /// The function of Hermes that reads it.
    parse: Live<'a>,
    normal: Live<'a>,
}

impl<'a, 'b> Time<'a, 'b> {
    fn of(near: &Live<'a>, key: &'b str, normal: &str) -> Self {
        let name = |name: String| near.other(&format!("gateway.run_config_loaders:{name}"));
        Self {
            key,
            parse: name(format!("parse_{key}")),
            normal: name(format!("DEFAULT_GATEWAY_{normal}")),
        }
    }

    async fn read(&self, value: &Value) -> Done<Value> {
        self.parse.call("", [value]).await
    }

    async fn normal(&self) -> Done<Value> {
        self.normal.field("").await
    }

    async fn warn(&self, value: &Value) -> Done<()> {
        let normal = as_float(&self.normal().await?).unwrap_or_default();
        warn_about_time(&self.parse, self.key, value, normal).await
    }

    /// The variable of the environment, or the value in the section `agent`. Zero is a value too.
    async fn read_variable_or_agent(&self, name: &str) -> Done<Value> {
        let known = variable(&self.parse, name).await?;
        let known = known.filter(|known| !strip(known).is_empty());
        let value = if let Some(known) = known {
            known.into()
        } else {
            let settings = settings(&self.parse).await?;
            at(&settings, ["agent", self.key])
                .cloned()
                .unwrap_or_default()
        };
        let seconds = self.read(&value).await?;
        if !value.is_null() && !strip(&text(&self.parse, &value).await?).is_empty() {
            self.warn(&value).await?;
        }
        Ok(seconds)
    }
}

/// How long macOS waits for the gateway when it stops it. `None` is no limit.
async fn limit_of_mac(near: &Live<'_>, wanted: f64) -> Done<Value> {
    let of = |name: &str| near.other(&format!("gateway.run_config_loaders:{name}"));
    let label: Value = of("launchd_service_label").call("", ()).await?;
    if label.is_null() {
        return Ok(Value::Null);
    }
    let limit: Value = of("read_launchd_exit_timeout_s").call("", [&label]).await?;
    let Some(seconds) = as_float(&limit) else {
        return Ok(Value::Null);
    };
    let capped = of("resolve_launchd_capped_drain");
    let capped: Value = capped.call("", (float(wanted), &limit)).await?;
    let capped = as_float(&capped).unwrap_or(wanted);
    let label = text(near, &label).await?;
    if capped < wanted {
        tracing::warn!(
            "restart_drain_timeout={wanted:.0}s exceeds the live launchd exit timeout ({seconds:.0}s) for {label}; \
             signal-driven stops will drain at most {capped:.0}s so teardown finishes before launchd SIGKILLs \
             (launchd clamps ExitTimeOut in the per-user domain)."
        );
    } else {
        tracing::info!(
            "launchd exit timeout for {label} is {seconds:.0}s (drain {wanted:.0}s fits)"
        );
    }
    Ok(limit)
}

/// The seconds that a stopped agent gets for its end. After a signal that nobody expected it gets more.
async fn grace(gateway: &Live<'_>) -> Done<Value> {
    let is_signal = flag(gateway, "_signal_initiated_shutdown").await?;
    if is_signal && !flag(gateway, "_restart_requested").await? {
        let own: Option<Value> = gateway
            .known_field("_signal_interrupt_grace_timeout")
            .await?;
        let seconds = match own {
            Some(own) => own,
            None => gateway.other(DEFAULT_GRACE).field("").await?,
        };
        let seconds: Value = ask(gateway, "builtins:float", json!([seconds])).await?;
        let seconds = as_float(&seconds).unwrap_or_default();
        return Ok(float(if seconds > 0.0 { seconds } else { 0.0 }));
    }
    let normal = "gateway.run_config_loaders:DEFAULT_GATEWAY_POST_INTERRUPT_GRACE_TIMEOUT";
    gateway.other(normal).field("").await
}

/// How much Hermes says about a program that ran in the background.
async fn notice_mode(near: &Live<'_>) -> Done<String> {
    let name = ["HERMES_BACKGROUND_NOTIFICATIONS"];
    let read = "gateway.platforms._shared:platform_gate_env";
    let known: Value = near.function(read, name).await?;
    let mut mode = String::new();
    if is_true(&known) {
        mode = text(near, &known).await?;
    } else {
        let settings = settings(near).await?;
        match at(&settings, ["display", "background_process_notifications"]) {
            None => {}
            Some(Value::Bool(false)) => "off".clone_into(&mut mode),
            Some(value) => mode = text(near, value).await?,
        }
    }
    if mode.is_empty() {
        "concise".clone_into(&mut mode);
    }
    let mode = strip(&mode).to_lowercase();
    if !is_in(&mode, &["concise", "all", "result", "error", "off"]) {
        tracing::warn!(
            "Unknown background_process_notifications '{mode}', defaulting to 'concise'"
        );
        return Ok("concise".to_owned());
    }
    Ok(mode)
}

/// The models that Hermes takes when the first one does not work. An empty list is none.
async fn chain<'a>(settings: &Live<'a>) -> Done<Option<Live<'a>>> {
    let read = "gateway.run_config_loaders:get_fallback_chain";
    let chain = settings.made_by(read, [settings]).await?;
    Ok(match chain {
        Some(chain) if chain.is_true().await? => Some(chain),
        _ => None,
    })
}

/// Reads the models again for the next agent. The person can have the file half written. Then the last good models of
/// the profile stay.
async fn read_chain_again<'a>(gateway: &Live<'a>) -> Done<Option<Live<'a>>> {
    let field = "_fallback_model";
    let home = must(
        gateway
            .made_by("gateway.run:_gateway_config_home", ())
            .await?,
    )?;
    let mut all = gateway.child("_fallback_model_by_home").await?;
    if all.is_none() {
        all = gateway.made_by("builtins:dict", ()).await?;
        gateway.set("_fallback_model_by_home", &all).await?;
    }
    let all = must(all)?;
    let key: Value = gateway
        .function("hermes_constants:hermes_home_key", [&home])
        .await?;
    let read = async {
        let file = home.part_of("__truediv__", ["config.yaml"]).await?;
        let is_there = "hermes_cli.config_backend:config_exists";
        let Truth(is_there) = gateway.function(is_there, [&file]).await?;
        if !is_there {
            return Ok(None);
        }
        let load = gateway.other("hermes_cli.config_effective:load_user_config_effective");
        let named = json!({"fail_closed": true});
        load.part_of_named("", [file], named).await.map(Some)
    };
    let new = match except(read.await)? {
        Ok(Some(settings)) => chain(&settings).await?,
        Ok(None) => None,
        Err(error) => {
            let error = error.text();
            tracing::debug!(
                "fallback_providers refresh: config.yaml read failed; keeping last known-good chain: {error}"
            );
            let last = all.make("get", (key, gateway.child(field).await?)).await?;
            gateway.set(field, &last).await?;
            return Ok(last);
        }
    };
    all.call::<Value>("__setitem__", (key, &new)).await?;
    gateway.set(field, &new).await?;
    Ok(new)
}

/// Gives an agent that already works the models of now. An agent that uses another model after an error keeps its
/// list, until it can go back to the first model.
async fn give_chain(agent: &Live<'_>) -> Done<()> {
    let list = agent.other("builtins:list");
    let new = agent.given("chain").child("").await?;
    let new = match new {
        Some(chain) if chain.is_true().await? => list.part_of("", [chain]).await?,
        _ => list.part_of("", ()).await?,
    };
    let is_on_other = flag(agent, "_fallback_activated").await?;
    if is_on_other {
        let until: Option<Value> = agent.known_field("_rate_limited_until").await?;
        let until = until.as_ref().and_then(as_float).unwrap_or_default();
        let now: f64 = agent.function("hermes_time:deadline_clock", ()).await?;
        if until > now {
            return Ok(());
        }
    }
    let old: Value = agent
        .known_field("_fallback_chain")
        .await?
        .unwrap_or_default();
    let values: Value = new.field("").await?;
    agent.set("_fallback_chain", &new).await?;
    let first = if is_true(&values) {
        new.item(0).await?
    } else {
        None
    };
    agent.set("_fallback_model", first).await?;
    if !is_on_other {
        agent.set("_fallback_index", 0).await?;
    }
    // The person changed the models, so those that did not work get another chance.
    let is_same = values == old || (!is_true(&values) && !is_true(&old));
    if !is_same
        && let Some(refused) = agent.child("_unavailable_fallback_keys").await?
        && refused.is_true().await?
    {
        refused.call::<Value>("clear", ()).await?;
    }
    Ok(())
}
