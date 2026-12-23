//! The settings of the gateway: the chat apps, the chats that are the home of an app, and the live answers. It is
//! `gateway/config.py` of Hermes.
//!
//! A wrong value in the settings must not stop the gateway. So most values have a normal value in place of a wrong
//! one, and the log says it.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{
    adapters::text,
    dictionary::{Dictionary, is_dictionary},
    source::App,
};
use crate::gateway::{
    python::{number, pattern, repr, strip, whole_number, yes_or_no},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{HermesPath, Object, Record, is_true, members, to_text},
    },
};

const HOME: &str = "gateway.config:get_hermes_home";
const MULTIPLEX: &str = "$env:GATEWAY_MULTIPLEX_PROFILES";
const ALL_DOWN: &str = "$env:GATEWAY_ON_ALL_ADAPTERS_DOWN";
const LONGEST_WATCHDOG: i64 = 2_147_483_647;
/// What the gateway does with a private message of a stranger.
pub(super) const TO_STRANGERS: [&str; 3] = ["pair", "ignore", "decline"];
const PUBLIC: [&str; 2] = ["public", "private"];
const WHEN_ALL_DOWN: [&str; 2] = ["exit", "stay_alive"];
const REPLY_MODES: [&str; 3] = ["off", "first", "all"];
/// The settings of an app that Hermes knows. All others belong to the adapter, and they go to `extra`.
pub(super) const KNOWN_KEYS: [&str; 10] = [
    "enabled",
    "token",
    "api_key",
    "home_channel",
    "reply_to_mode",
    "channel_overrides",
    "extra",
    "gateway_restart_notification",
    "typing_indicator",
    "typing_status_text",
];
/// The settings that `GatewayConfig.to_dict` writes as they are.
const PLAIN_FIELDS: [&str; 18] = [
    "write_sessions_json",
    "always_log_local",
    "filter_silence_narration",
    "stt_enabled",
    "stt_echo_transcripts",
    "group_sessions_per_user",
    "thread_sessions_per_user",
    "max_concurrent_sessions",
    "multiplex_profiles",
    "on_all_adapters_down",
    "room_link_url",
    "systemd_watchdog_seconds",
    "loop_watchdog",
    "loop_watchdog_probe_interval_s",
    "loop_watchdog_probe_timeout_s",
    "loop_watchdog_max_strikes",
    "unauthorized_dm_behavior",
    "unauthorized_dm_decline_message",
];
/// The normal values of the watchdog for the event loop.
const WATCHDOG: &[&str] = &[
    MULTIPLEX,
    ALL_DOWN,
    ":DEFAULT_LOOP_WATCHDOG_INTERVAL_S",
    ":DEFAULT_LOOP_WATCHDOG_TIMEOUT_S",
    ":DEFAULT_LOOP_WATCHDOG_MAX_STRIKES",
];

type Done<T> = Result<T, HermesError>;

/// A rule with a value that only needs its parameters.
macro_rules! plain {
    ($name:literal, |$call:ident| $body:expr) => {
        Rule::plain(concat!("gateway.config:", $name), &[], |$call| {
            Some($body.into())
        })
    };
}

/// A rule that asks Python.
macro_rules! flow {
    ($name:literal, |$call:ident| $body:expr) => {
        flow!($name, &[], |$call| $body)
    };
    ($name:literal, $needs:expr, |$call:ident| $body:expr) => {
        Rule::flow(concat!("gateway.config:", $name), $needs, |$call| {
            Box::pin(async move { Some(Answer::result($body.await)) })
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.config:_env_multiplex_profiles_override",
        &[MULTIPLEX],
        |call| Some(has_all_profiles(call).into()),
    ),
    Rule::plain(
        "gateway.config:_env_on_all_adapters_down_override",
        &[ALL_DOWN],
        |call| Some(when_all_down(call).into()),
    ),
    plain!("_normalize_transport_token", |call| transport(
        &call.get("value")?
    )?),
    Rule::plain("gateway.config:_coerce_num", &[], |call| {
        let value: Value = call.get("value")?;
        let number: Option<Value> = match call.get("cast")? {
            Object::Name { name } if name == "builtins:int" => whole_number(&value).map(Into::into),
            Object::Name { name } if name == "builtins:float" => as_float(&value).map(float),
            _ => return None,
        };
        number.map_or_else(
            || Answer::of(&Object::argument("default")),
            |number| Some(number.into()),
        )
    }),
    Rule::plain("gateway.config:_coerce_float", &[], |call| {
        let value = as_float(&call.get("value")?).map(float);
        Some(value.or_else(|| call.get("default"))?.into())
    }),
    Rule::plain("gateway.config:_coerce_int", &[], |call| {
        let value = whole_number(&call.get("value")?).map(Value::from);
        Some(value.or_else(|| call.get("default"))?.into())
    }),
    plain!("_coerce_optional_positive_int", |call| positive_number(
        &call.get("value")?,
        &call.get::<String>("key")?
    )?),
    plain!("coerce_systemd_watchdog_seconds", |call| watchdog_seconds(
        &call.get("value")?,
        &call.get::<String>("key")?
    )),
    Rule::plain("gateway.config:_coerce_dict", &[], |call| {
        if is_dictionary(&call.get("value")?) {
            Answer::of(&Object::argument("value"))
        } else {
            Some(json!({}).into())
        }
    }),
    plain!("_gateway_bool", |call| yes(
        call.get::<Value>("value").as_ref(),
        call.get("default")?
    )),
    Rule::plain("gateway.config:_normalize_choice", &[], |call| {
        let choices: Value = call.get("choices")?;
        let choices: Vec<_> = members(&choices)?
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let value: Value = call.get("value")?;
        let choice = choice(Some(&value), &choices).map(Value::from);
        Some(choice.or_else(|| call.get("default"))?.into())
    }),
    plain!("_reply_to_mode_choice", |call| reply_mode(
        call.get("value").as_ref()
    )?),
    flow!("_dict_slot", |call| async {
        slot(
            &Live::argument(&call, "container"),
            &call.get("key").unwrap_or_default(),
        )
        .await
        .map(|slot| json!(slot))
    }),
    flow!("_getenv", |call| async {
        let name = json!(Object::argument("name"));
        let own = Live::name(&call, "gateway.config:current_secret_scope");
        let value: Value = if own.make("", json!([]), json!({})).await?.is_some() {
            let read = Live::name(&call, "gateway.config:_get_secret");
            read.call("", json!([name, null]), json!({})).await?
        } else {
            let read = Live::name(&call, "os:environ");
            read.call("get", json!([name]), json!({})).await?
        };
        let default = || call.get("default").unwrap_or_default();
        Ok(if value.is_null() { default() } else { value })
    }),
    flow!("_getenv_str", |call| async {
        let default: Value = call.get("default").unwrap_or_default();
        let read = Live::name(&call, "gateway.config:_getenv");
        let args = json!([Object::argument("name"), default]);
        let value: Value = read.call("", args, json!({})).await?;
        Ok::<_, HermesError>(if value.is_null() { default } else { value })
    }),
    Rule::plain("gateway.config:discord_channel_id_from_link", &[], |call| {
        Some(channel_of_link(&call.get::<String>("value")?).into())
    }),
    Rule::plain(
        "gateway.config:HomeChannel.__post_init__",
        &["platform", "chat_id"],
        |call| {
            let answer = Answer::from(Value::Null);
            let App(app) = call.need("platform")?;
            let chat: Value = call.need("chat_id")?;
            Some(match normal_chat(&app, &chat) {
                Some(id) => answer.changes("self.chat_id", id),
                None => answer,
            })
        },
    ),
    plain!("HomeChannel.to_dict", |call| own::<HomeChannel>(call)?
        .written()),
    flow!("HomeChannel.from_dict", |call| async {
        let settings: Dictionary = call.get("data").unwrap_or_default();
        HomeChannel::read(&call, &settings).await
    }),
    flow!("persist_home_channel", |call| save_home(&call)),
    Rule::plain("gateway.config:ChannelOverride.to_dict", &[], |call| {
        Answer::of(&written_override(&own(call)?))
    }),
    plain!("ChannelOverride.from_dict", |call| {
        json!(override_of(&Dictionary::or_empty(
            call.get("data").as_ref()
        )))
    }),
    Rule::plain("gateway.config:PlatformConfig.to_dict", &[], |call| {
        Answer::of(&own::<PlatformConfig>(call)?.written()?)
    }),
    Rule::flow("gateway.config:PlatformConfig.from_dict", &[], |call| {
        Box::pin(async move {
            let settings = Dictionary::or_empty(call.get("data").as_ref());
            Some(Answer::result(
                PlatformConfig::read(&call, &settings).await?,
            ))
        })
    }),
    plain!("StreamingConfig.globally_enabled", |call| {
        is_live(&own(call)?)
    }),
    plain!("StreamingConfig.enabled_for", |call| {
        let one: Value = call.get("platform_override")?;
        is_live(&own(call)?) && (one.is_null() || is_true(&one))
    }),
    plain!("StreamingConfig.to_dict", |call| own::<Value>(call)?),
    Rule::plain("gateway.config:StreamingConfig.from_dict", &[], |call| {
        Answer::of(&live_text(call.get("data").as_ref())?)
    }),
    flow!("_has_usable_api_server_key", |call| async {
        let key: Value = call.get("key").unwrap_or_default();
        is_strong(&Live::argument(&call, "key"), &key).await
    }),
    flow!("_discovered_registry_entry", |call| async {
        let App(app) = call.get("platform").unwrap_or(App(String::new()));
        Ok::<_, HermesError>(json!(
            plugin(&Live::argument(&call, "platform"), &app).await
        ))
    }),
    Rule::plain(
        "gateway.config:GatewayConfig.__post_init__",
        &["systemd_watchdog_seconds"],
        |call| {
            let value: Value = call.need("systemd_watchdog_seconds")?;
            let seconds = watchdog_seconds(&value, "gateway.systemd_watchdog_seconds");
            let answer = Answer::from(Value::Null);
            Some(answer.changes("self.systemd_watchdog_seconds", seconds))
        },
    ),
    Rule::flow(
        "gateway.config:GatewayConfig.get_connected_platforms",
        &["platforms"],
        |call| Box::pin(async move { Some(Answer::result(connected(&call).await?)) }),
    ),
    Rule::flow(
        "gateway.config:GatewayConfig._is_platform_connected",
        &[],
        |call| {
            Box::pin(async move {
                let App(app) = call.get("platform")?;
                let settings = own_as(&call, "config")?;
                let near = Live::argument(&call, "config");
                Some(Answer::result(is_connected(&near, &app, &settings).await))
            })
        },
    ),
    flow!("GatewayConfig.get_home_channel", |call| async {
        let apps = Live::argument(&call, "self.platforms");
        let args = json!([Object::argument("platform")]);
        let settings = apps.make("get", args, json!({})).await?;
        Ok::<_, HermesError>(match settings {
            Some(settings) => json!(settings.child("home_channel").await?),
            None => Value::Null,
        })
    }),
    Rule::plain("gateway.config:GatewayConfig.to_dict", &[], |call| {
        Answer::of(&written(&own(call)?)?)
    }),
    Rule::flow("gateway.config:GatewayConfig.from_dict", WATCHDOG, |call| {
        Box::pin(async move {
            let settings = Dictionary::or_empty(call.get("data").as_ref());
            Some(Answer::result(gateway(&call, &settings).await?))
        })
    }),
    Rule::plain(
        "gateway.config:GatewayConfig._extra_choice",
        &["platforms"],
        |call| {
            let choices: Value = call.get("choices")?;
            let choices: Vec<_> = members(&choices)?
                .iter()
                .filter_map(Value::as_str)
                .collect();
            let default: String = call.get("default")?;
            let app: Value = call.get("platform")?;
            Some(choice_of_app(call, &app, &call.get::<String>("key")?, &choices, &default)?.into())
        },
    ),
    Rule::plain(
        "gateway.config:GatewayConfig.get_unauthorized_dm_behavior",
        &["platforms", "unauthorized_dm_behavior"],
        |call| {
            let all: String = call.need("unauthorized_dm_behavior")?;
            let app: Value = call.get("platform")?;
            let key = "unauthorized_dm_behavior";
            let choice = choice_of_app(call, &app, key, &TO_STRANGERS, &all)?;
            let is_mail = || serde_json::from_value(app).is_ok_and(|App(app)| app == "email");
            // A mailbox gets a lot of mail from strangers.
            let normal = || if is_mail() { "ignore".to_owned() } else { all };
            Some(
                if choice.is_null() {
                    normal().into()
                } else {
                    choice
                }
                .into(),
            )
        },
    ),
    Rule::plain(
        "gateway.config:GatewayConfig.get_notice_delivery",
        &["platforms"],
        |call| {
            let app: Value = call.get("platform")?;
            let choice = choice_of_app(call, &app, "notice_delivery", &PUBLIC, "public")?;
            Some(if choice.is_null() {
                "public".into()
            } else {
                choice.into()
            })
        },
    ),
    flow!("load_gateway_config", |call| load(&call)),
    flow!("_load_gateway_config_layers", |call| load_layers(&call)),
    flow!("_validate_gateway_config", |call| validate(&call)),
    flow!("_apply_env_overrides", |call| async {
        let apply = Live::name(&call, "gateway.config_env:_apply_env_overrides");
        let args = json!([Object::argument("config")]);
        apply.call::<Value>("", args, json!({})).await.map(|_| ())
    }),
];

/// The fields of the record with the method.
fn own<T: serde::de::DeserializeOwned>(call: &Call) -> Option<T> {
    own_as(call, "self")
}

fn own_as<T: serde::de::DeserializeOwned>(call: &Call, name: &str) -> Option<T> {
    call.get::<Record<T>>(name).map(|record| record.fields)
}

/// Whether one gateway serves all profiles. `None` leaves it to the settings.
fn has_all_profiles(call: &Call) -> Option<bool> {
    let word: String = call.need(MULTIPLEX)?;
    if strip(&word).is_empty() {
        return None;
    }
    let answer = yes_or_no(&word, true);
    if answer == yes_or_no(&word, false) {
        return Some(answer);
    }
    tracing::warn!(
        "Ignoring unrecognized GATEWAY_MULTIPLEX_PROFILES={} (expected one of ['1', 'on', 'true', 'yes'] or ['0', \
         'false', 'no', 'off']); falling back to config.yaml.",
        crate::gateway::python::quoted(&word)
    );
    None
}

/// What the gateway does when no chat app works any more. `None` leaves it to the settings.
fn when_all_down(call: &Call) -> Option<String> {
    let word: String = call.need(ALL_DOWN)?;
    if strip(&word).is_empty() {
        return None;
    }
    let choice = choice(Some(&word.as_str().into()), &WHEN_ALL_DOWN);
    if choice.is_none() {
        tracing::warn!(
            "Ignoring unrecognized GATEWAY_ON_ALL_ADAPTERS_DOWN={} (expected one of ['exit', 'stay_alive']); falling \
             back to config.yaml.",
            crate::gateway::python::quoted(&word)
        );
    }
    choice
}

/// How live text goes to a chat. YAML reads the words `on` and `off` as yes and no.
fn transport(value: &Value) -> Option<String> {
    Some(match value {
        Value::Null | Value::Bool(true) => "auto".to_owned(),
        Value::Bool(false) => "off".to_owned(),
        value => {
            let word = strip(&to_text(value)?).to_lowercase();
            if word.is_empty() {
                "auto".to_owned()
            } else {
                word
            }
        }
    })
}

/// `float(value)`, also for a number that JSON does not have.
pub(super) fn as_float(value: &Value) -> Option<f64> {
    let special = value.get("$float").and_then(Value::as_str);
    special.map_or_else(|| number(value), |number| number.parse().ok())
}

/// A number with a point for Python.
pub(super) fn float(number: f64) -> Value {
    if number.is_finite() {
        return number.into();
    }
    json!({"$float": crate::gateway::python::float_text(number).to_lowercase()})
}

/// A number above zero, or nothing. `None` is a value that only Python can write into the log.
fn positive_number(value: &Value, key: &str) -> Option<Value> {
    if value.is_null() {
        return Some(Value::Null);
    }
    let is_whole = |number: f64| number.fract() == 0.0;
    let number = match value {
        Value::Bool(_) => None,
        Value::Number(number) if !number.as_f64().is_some_and(is_whole) => None,
        value => whole_number(value),
    };
    if number.is_none() {
        let value = repr(value)?;
        tracing::warn!(
            "Ignoring invalid {key}={value} (expected a positive integer; 0/null disables)"
        );
    }
    Some(number.filter(|number| *number > 0).into())
}

/// Seconds between two signs of life for systemd. Zero is off.
fn watchdog_seconds(value: &Value, key: &str) -> i64 {
    let number = match value {
        Value::Null => return 0,
        Value::Number(number) => number.as_i64(),
        Value::String(text) => {
            let text = strip(text);
            let is_number = !text.is_empty() && text.bytes().all(|digit| digit.is_ascii_digit());
            text.parse().ok().filter(|_| is_number)
        }
        _ => None,
    };
    match number {
        None => tracing::warn!("Ignoring invalid {key} (expected a positive integer)"),
        Some(seconds @ 0..=LONGEST_WATCHDOG) => return seconds,
        Some(_) => tracing::warn!(
            "Ignoring invalid {key} (expected an integer from 1 to {LONGEST_WATCHDOG})"
        ),
    }
    0
}

/// Whether a setting is on. A text must be a word such as `yes`, and Python decides about another value.
pub(super) fn yes(value: Option<&Value>, default: bool) -> bool {
    match value {
        None | Some(Value::Null) => default,
        Some(Value::String(word)) => yes_or_no(word, default),
        Some(value) => is_true(value),
    }
}

/// One of the words, in any case.
pub(super) fn choice(value: Option<&Value>, choices: &[&str]) -> Option<String> {
    let word = strip(value?.as_str()?).to_lowercase();
    choices.contains(&word.as_str()).then_some(word)
}

/// Whether an answer in a chat shows the message that it is for: never, for the first part, or for all parts. YAML
/// reads the word `off` as no.
fn reply_mode(value: Option<&Value>) -> Option<String> {
    let value = value.unwrap_or(&Value::Null);
    Some(match value {
        Value::Null => "first".to_owned(),
        Value::Bool(false) => "off".to_owned(),
        value => {
            if let Some(mode) = choice(Some(value), &REPLY_MODES) {
                return Some(mode);
            }
            let value = repr(value)?;
            tracing::warn!(
                "Ignoring invalid reply_to_mode {value} (expected one of: off, first, all); using 'first'"
            );
            "first".to_owned()
        }
    })
}

/// The dictionary behind a key. Another value there makes place for an empty one.
pub(super) async fn slot<'a>(content: &Live<'a>, key: &Value) -> Done<Live<'a>> {
    let known: Value = content.call("get", json!([key]), json!({})).await?;
    if !is_dictionary(&known) {
        let args = json!([key, {}]);
        content
            .call::<Value>("__setitem__", args, json!({}))
            .await?;
    }
    let slot = content.make("__getitem__", json!([key]), json!({})).await?;
    Ok(slot.unwrap_or_else(|| content.clone()))
}

/// The id of a Discord channel in its link. A link to a message is no link to a channel.
fn channel_of_link(link: &str) -> Option<String> {
    let link_of_channel = pattern(
        r"^https://(?:(?:ptb|canary)\.)?discord(?:app)?\.com/channels/(?:[0-9]+|@me)/([0-9]+)/?$",
    );
    let found = link_of_channel.captures(link)?;
    Some(found.get(1)?.as_str().to_owned())
}

/// People copy the link of a Discord channel in place of its id.
fn normal_chat(app: &str, chat: &Value) -> Option<String> {
    let chat = chat.as_str().filter(|_| app == "discord")?;
    channel_of_link(strip(chat))
}

/// The chat of an app that gets messages without a target.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct HomeChannel {
    pub(super) platform: App,
    pub(super) chat_id: Value,
    pub(super) name: Value,
    pub(super) thread_id: Value,
    pub(super) user_id: Value,
    pub(super) scope_id: Value,
}

impl HomeChannel {
    /// The record for Python.
    pub(super) fn record(self) -> Value {
        let class = "gateway.config:HomeChannel".to_owned();
        let fields = self;
        json!(Record { class, fields })
    }

    pub(super) fn of(app: App, chat: Value, name: Value) -> Self {
        let chat_id = normal_chat(&app.0, &chat).map_or(chat, Value::from);
        Self {
            platform: app,
            chat_id,
            name,
            thread_id: Value::Null,
            user_id: Value::Null,
            scope_id: Value::Null,
        }
    }

    async fn read(call: &Call, settings: &Dictionary) -> Done<Value> {
        let near = Live::name(call, "builtins:str");
        let must = |key: &str| {
            let missing = || HermesError::new("builtins:KeyError", key);
            settings.named(key).ok_or_else(missing)
        };
        let optional = async |key: &str| match settings.named(key).filter(|id| is_true(id)) {
            Some(id) => Ok::<_, HermesError>(text(&near, id).await?.into()),
            None => Ok(Value::Null),
        };
        let ids = [
            optional("thread_id").await?,
            optional("user_id").await?,
            optional("scope_id").await?,
        ];
        let app = App::named(call, must("platform")?).await?;
        let chat = text(&near, must("chat_id")?).await?.into();
        let name = settings.named("name").cloned();
        let mut home = Self::of(app, chat, name.unwrap_or_else(|| "Home".into()));
        [home.thread_id, home.user_id, home.scope_id] = ids;
        Ok(home.record())
    }

    fn written(self) -> Value {
        let mut content = json!({
            "platform": self.platform.0,
            "chat_id": self.chat_id,
            "name": self.name,
        });
        let ids = [
            ("thread_id", self.thread_id),
            ("user_id", self.user_id),
            ("scope_id", self.scope_id),
        ];
        for (name, id) in ids {
            if is_true(&id) {
                content[name] = id;
            }
        }
        content
    }
}

/// Writes the home of an app into the settings of the person.
async fn save_home(call: &Call) -> Done<()> {
    let load = Live::name(call, "hermes_cli.config:load_config");
    let Some(settings) = load.make("", json!([]), json!({})).await? else {
        return Ok(());
    };
    let home = Live::argument(call, "home");
    let app: Value = home.field("platform.value").await?;
    let apps = slot(&settings, &"platforms".into()).await?;
    let own = slot(&apps, &app).await?;
    if call.get("enabled_if_new").as_ref().is_some_and(is_true) {
        own.call::<Value>("setdefault", json!(["enabled", true]), json!({}))
            .await?;
    }
    let written = home.make("to_dict", json!([]), json!({})).await?;
    own.call::<Value>("__setitem__", json!(["home_channel", written]), json!({}))
        .await?;
    let save = settings.other("hermes_cli.config:save_config");
    save.call::<Value>("", json!([settings]), json!({})).await?;
    Ok(())
}

/// What the owner wants in one chat: another model, another prompt.
const OVERRIDE: [&str; 5] = [
    "model",
    "provider",
    "system_prompt",
    "allow_silence",
    "idle_compact_after_seconds",
];

fn override_of(settings: &Dictionary) -> Record<Value> {
    let value = |name: &str| settings.named(name).cloned().unwrap_or_default();
    let mut fields: Map<_, _> = OVERRIDE
        .iter()
        .map(|name| ((*name).to_owned(), value(name)))
        .collect();
    let idle = value("idle_compact_after_seconds");
    let idle = whole_number(&idle).filter(|_| !idle.is_boolean());
    let idle = idle.map(|seconds| seconds.max(0));
    fields.insert("idle_compact_after_seconds".to_owned(), idle.into());
    Record {
        class: "gateway.config:ChannelOverride".to_owned(),
        fields: fields.into(),
    }
}

fn written_override(fields: &Map<String, Value>) -> Map<String, Value> {
    let fields = fields.iter().filter(|(_, value)| !value.is_null());
    fields
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

/// The settings of one chat app.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct PlatformConfig {
    pub(super) enabled: Value,
    pub(super) token: Value,
    pub(super) api_key: Value,
    pub(super) home_channel: Value,
    reply_to_mode: Value,
    gateway_restart_notification: Value,
    typing_indicator: Value,
    typing_status_text: Value,
    channel_overrides: Dictionary,
    pub(super) extra: Dictionary,
    disabled_by_relay: Value,
    loaded_version: Value,
}

impl PlatformConfig {
    fn record(self) -> Value {
        let class = "gateway.config:PlatformConfig".to_owned();
        let fields = self;
        json!(Record { class, fields })
    }

    /// `None` is a value that only Python can write into the log.
    async fn read(call: &Call, settings: &Dictionary) -> Option<Done<Value>> {
        let value = |key: &str| settings.named(key).cloned().unwrap_or_default();
        // People write `port` directly under the app, as the documents say. `extra` wins.
        let mut extra = settings.clone();
        let is_known = |key: &Value| key.as_str().is_some_and(|key| KNOWN_KEYS.contains(&key));
        extra.0.retain(|(key, _)| !is_known(key));
        extra.update(settings.part("extra"));
        let here_or_there = |key: &str| {
            let here = settings.named(key).filter(|value| !value.is_null());
            here.or_else(|| extra.named(key)).cloned()
        };
        let mut chats = Dictionary::default();
        for (chat, wishes) in settings.part("channel_overrides").0 {
            if let Some(wishes) = Dictionary::of(&wishes) {
                chats.set(to_text(&chat)?.into(), json!(override_of(&wishes)));
            }
        }
        let home = match settings.named("home_channel").and_then(Dictionary::of) {
            Some(home) => match HomeChannel::read(call, &home).await {
                Ok(home) => home,
                Err(error) => return Some(Err(error)),
            },
            None => Value::Null,
        };
        let is_on = |key| yes(here_or_there(key).as_ref(), true).into();
        let own = Self {
            enabled: yes(settings.named("enabled"), false).into(),
            token: value("token"),
            api_key: value("api_key"),
            home_channel: home,
            reply_to_mode: reply_mode(settings.named("reply_to_mode"))?.into(),
            gateway_restart_notification: is_on("gateway_restart_notification"),
            typing_indicator: is_on("typing_indicator"),
            typing_status_text: here_or_there("typing_status_text").unwrap_or_default(),
            channel_overrides: chats,
            extra,
            disabled_by_relay: false.into(),
            loaded_version: Value::Null,
        };
        Some(Ok(own.record()))
    }

    /// `None` is a part that only Python can write.
    fn written(self) -> Option<Value> {
        let mut content = json!({
            "enabled": self.enabled,
            "extra": self.extra,
            "reply_to_mode": self.reply_to_mode,
            "gateway_restart_notification": self.gateway_restart_notification,
            "typing_indicator": self.typing_indicator,
        });
        if !self.typing_status_text.is_null() {
            content["typing_status_text"] = self.typing_status_text;
        }
        for (name, value) in [("token", self.token), ("api_key", self.api_key)] {
            if is_true(&value) {
                content[name] = value;
            }
        }
        if is_true(&self.home_channel) {
            let home: Record<HomeChannel> = serde_json::from_value(self.home_channel).ok()?;
            content["home_channel"] = home.fields.written();
        }
        let Dictionary(mut chats) = self.channel_overrides;
        if !chats.is_empty() {
            for (_, wishes) in &mut chats {
                let record: Record<Map<_, _>> = serde_json::from_value(wishes.take()).ok()?;
                *wishes = written_override(&record.fields).into();
            }
            content["channel_overrides"] = Dictionary(chats).into();
        }
        Some(content)
    }
}

/// The settings for live text in the chats.
fn live_text(settings: Option<&Value>) -> Option<Value> {
    let settings = Dictionary::or_empty(settings);
    let value = |key: &str| settings.named(key).filter(|value| !value.is_null());
    let mode = value("mode").map(transport);
    // `mode` also turns it on or off. `transport` alone does not.
    let is_on = if settings.has("enabled") {
        yes(settings.named("enabled"), false)
    } else {
        match &mode {
            Some(mode) => mode.as_deref()? != "off",
            None => false,
        }
    };
    let float_of = |key, normal| float(value(key).and_then(as_float).unwrap_or(normal));
    let least = value("buffer_threshold").and_then(whole_number);
    let cursor = settings.named("cursor").cloned();
    let fields = json!({
        "enabled": is_on,
        "transport": match value("transport") {
            Some(way) => transport(way)?,
            None => mode.unwrap_or_else(|| transport(&Value::Null))?,
        },
        "edit_interval": float_of("edit_interval", 0.8),
        "buffer_threshold": least.unwrap_or(24),
        "cursor": cursor.unwrap_or_else(|| " ▉".into()),
        "fresh_final_after_seconds": float_of("fresh_final_after_seconds", 0.0),
    });
    let class = "gateway.config:StreamingConfig".to_owned();
    Some(json!(Record { class, fields }))
}

fn is_live(settings: &Value) -> bool {
    is_true(&settings["enabled"]) && settings["transport"] != "off"
}

/// Whether the key of the web server is good enough. Without a good key the server does not start.
pub(super) async fn is_strong(near: &Live<'_>, key: &Value) -> Done<bool> {
    if !is_true(key) {
        return Ok(false);
    }
    let check = near.other("hermes_cli.auth:has_usable_secret");
    let named = json!({"min_length": 16});
    match check.call("", json!([key]), named).await {
        Err(error) if error.is("builtins:ImportError") => {
            Ok(strip(&text(near, key).await?).chars().count() >= 16)
        }
        answer => answer,
    }
}

/// What a plugin says about its chat app. It is `None` for an app without a plugin.
pub(super) async fn plugin<'a>(near: &Live<'a>, app: &str) -> Option<Live<'a>> {
    let discover = near.other("hermes_cli.plugins:discover_plugins");
    // An error there must not hide a plugin that is already known.
    discover.make("", json!([]), json!({})).await.ok();
    let known = near.other("gateway.platform_registry:platform_registry");
    known.make("get", json!([app]), json!({})).await.ok()?
}

/// Whether the owner gave an app all that it needs. `near` is the object with the settings.
pub(super) async fn is_connected(
    near: &Live<'_>,
    app: &str,
    settings: &PlatformConfig,
) -> Done<bool> {
    let has_token = is_true(&settings.token) || is_true(&settings.api_key);
    let extra = |key: &str| settings.extra.named(key).filter(|value| is_true(value));
    match app {
        "webhook" => return Ok(true),
        "api_server" => {
            let key = extra("key").cloned().unwrap_or_default();
            return Ok(has_token || is_strong(near, &key).await?);
        }
        "msgraph_webhook" => {
            let Some(state) = extra("client_state") else {
                return Ok(has_token);
            };
            return Ok(has_token || !strip(&text(near, state).await?).is_empty());
        }
        "relay" => return Ok(has_token || extra("relay_url").or(extra("url")).is_some()),
        _ => {}
    }
    let plugin = plugin(near, app).await;
    let ask = async |check: Live<'_>| -> Done<bool> {
        let answer: Value = check.call("", json!([near]), json!({})).await?;
        Ok(is_true(&answer))
    };
    if let Some(plugin) = &plugin
        && let Some(check) = plugin.child("config_connected_fn").await?
    {
        return ask(check).await;
    }
    if has_token {
        return Ok(true);
    }
    let Some(plugin) = plugin else {
        return Ok(false);
    };
    let check = match plugin.child("is_connected").await? {
        Some(check) => Some(check),
        None => plugin.child("validate_config").await?,
    };
    Ok(match check {
        Some(check) => ask(check).await.unwrap_or(false),
        None => true,
    })
}

/// The apps that are on and have what they need. The order of the names stays the same, because the prompt has them.
async fn connected(call: &Call) -> Option<Done<Value>> {
    let Dictionary(apps) = call.need("platforms")?;
    let all = Live::argument(call, "self.platforms");
    let mut connected = Vec::new();
    for (key, settings) in apps {
        let App(app) = serde_json::from_value(key.clone()).ok()?;
        let settings: Record<PlatformConfig> = serde_json::from_value(settings).ok()?;
        if !is_true(&settings.fields.enabled) {
            continue;
        }
        let check = async {
            let own = all.make("__getitem__", json!([key]), json!({})).await?;
            is_connected(own.as_ref().unwrap_or(&all), &app, &settings.fields).await
        };
        match check.await {
            Ok(true) => connected.push(app),
            Ok(false) => {}
            Err(error) => return Some(Err(error)),
        }
    }
    connected.sort();
    let connected: Vec<_> = connected.into_iter().map(App).collect();
    Some(Ok(json!(connected)))
}

/// A setting of one app that is one of some words. The value is null for an app without the setting. `None` is an app
/// that only Python knows.
fn choice_of_app(
    call: &Call,
    app: &Value,
    key: &str,
    choices: &[&str],
    default: &str,
) -> Option<Value> {
    let apps: Dictionary = call.need("platforms")?;
    let Some(settings) = apps.get(app) else {
        return Some(Value::Null);
    };
    let settings: Record<PlatformConfig> = serde_json::from_value(settings.clone()).ok()?;
    let extra = settings.fields.extra;
    let word = extra
        .has(key)
        .then(|| choice(extra.named(key), choices).unwrap_or_else(|| default.to_owned()));
    Some(word.into())
}

/// `GatewayConfig.to_dict`. `None` is a part that only Python can write.
fn written(settings: &Map<String, Value>) -> Option<Value> {
    let field = |name: &str| settings.get(name).cloned();
    let Dictionary(apps) = Dictionary::of(settings.get("platforms")?)?;
    let mut platforms = Dictionary::default();
    for (key, own) in apps {
        let App(app) = serde_json::from_value(key).ok()?;
        let own: Record<PlatformConfig> = serde_json::from_value(own).ok()?;
        platforms.set(app.into(), own.fields.written()?);
    }
    let folder: HermesPath = serde_json::from_value(field("sessions_dir")?).ok()?;
    let mut content = json!({
        "platforms": platforms,
        "reset_triggers": field("reset_triggers")?,
        "quick_commands": field("quick_commands")?,
        "sessions_dir": folder.path,
    });
    for name in PLAIN_FIELDS {
        content[name] = field(name)?;
    }
    content["streaming"] = field("streaming")?.get("f")?.clone();
    content["session_store_max_age_days"] = field("session_store_max_age_days")?;
    let routes = field("profile_routes")?;
    let route = |route: &Value| match serde_json::from_value::<Record<Map<_, _>>>(route.clone()) {
        Ok(Record { mut fields, .. }) => {
            fields.retain(|name, value| name != "user_id" || !value.is_null());
            Value::Object(fields)
        }
        Err(_) => route.clone(),
    };
    let routes = members(&routes)?.iter().map(route);
    content["profile_routes"] = routes.collect::<Vec<_>>().into();
    Some(content)
}

/// `GatewayConfig.from_dict`. `None` is a value that only Python can read.
async fn gateway(call: &Call, settings: &Dictionary) -> Option<Done<Value>> {
    let whole = Whole {
        call,
        settings,
        section: settings.part("gateway"),
    };
    let parts = async {
        let folder = whole.folder().await?;
        let routes = whole.routes().await?;
        Ok((folder, routes, whole.sorry().await?))
    };
    let (days, apps) = match (whole.days(), whole.apps().await?) {
        (Ok(days), Ok(apps)) => (days, apps),
        (Err(error), _) | (_, Err(error)) => return Some(Err(error)),
    };
    let (folder, routes, sorry) = match parts.await {
        Ok(parts) => parts,
        Err(error) => return Some(Err(error)),
    };
    let speech = settings.part("stt");
    let speech = |here: &str, there: &str| {
        let here = settings.named(here).filter(|value| !value.is_null());
        yes(here.or_else(|| speech.named(there)), true)
    };
    let all_down = when_all_down(call)
        .or_else(|| choice(whole.pick("on_all_adapters_down"), &WHEN_ALL_DOWN))
        .unwrap_or_else(|| "exit".to_owned());
    let triggers = settings.named("reset_triggers").cloned();
    let is_on = |key: &str, normal| yes(settings.named(key), normal);
    let behavior = choice(settings.named("unauthorized_dm_behavior"), &TO_STRANGERS);
    let [seconds, most] = ["systemd_watchdog_seconds", "max_concurrent_sessions"]
        .map(|key| (whole.pick(key).unwrap_or(&Value::Null), whole.label(key)));
    let mut fields = json!({
        "platforms": apps,
        "reset_triggers": triggers.unwrap_or_else(|| json!(["/new", "/reset"])),
        "quick_commands": settings.part("quick_commands"),
        "sessions_dir": folder,
        "write_sessions_json": is_on("write_sessions_json", true),
        "always_log_local": is_on("always_log_local", true),
        "filter_silence_narration": is_on("filter_silence_narration", true),
        "stt_enabled": speech("stt_enabled", "enabled"),
        "stt_echo_transcripts": speech("stt_echo_transcripts", "echo_transcripts"),
        "group_sessions_per_user": is_on("group_sessions_per_user", true),
        "thread_sessions_per_user": is_on("thread_sessions_per_user", false),
        "max_concurrent_sessions": positive_number(most.0, &most.1)?,
        "multiplex_profiles": whole.has_all_profiles(),
        "room_link_url": settings.named("room_link_url").filter(|link| link.is_string()),
        "systemd_watchdog_seconds": watchdog_seconds(seconds.0, &seconds.1),
        "on_all_adapters_down": all_down,
        "unauthorized_dm_behavior": behavior.unwrap_or_else(|| "pair".to_owned()),
        "unauthorized_dm_decline_message": sorry,
        "streaming": live_text(settings.named("streaming"))?,
        "session_store_max_age_days": days,
        "profile_routes": routes,
        "loaded_from_home": false,
    });
    for (name, value) in whole.loop_watchdog()? {
        fields[name] = value;
    }
    let class = "gateway.config:GatewayConfig".to_owned();
    Some(Ok(json!(Record { class, fields })))
}

/// The settings of the gateway. Many of them can also be in the part `gateway:`.
struct Whole<'a> {
    call: &'a Call,
    settings: &'a Dictionary,
    section: Dictionary,
}

impl Whole<'_> {
    fn pick(&self, key: &str) -> Option<&Value> {
        let here = self.settings.named(key);
        here.or_else(|| self.section.named(key))
    }

    /// The name of a setting for the log.
    fn label(&self, key: &str) -> String {
        let place = if self.settings.has(key) {
            ""
        } else {
            "gateway."
        };
        format!("{place}{key}")
    }

    /// `None` is a value that only Python can read.
    async fn apps(&self) -> Option<Done<Dictionary>> {
        let mut apps = Dictionary::default();
        for (name, own) in self.settings.part("platforms").0 {
            let Some(own) = Dictionary::of(&own) else {
                continue;
            };
            let read = match PlatformConfig::read(self.call, &own).await? {
                Ok(own) => App::named(self.call, &name).await.map(|app| (app, own)),
                Err(error) => Err(error),
            };
            match read {
                Ok((app, own)) => apps.set(json!(app), own),
                Err(error) if error.is("builtins:ValueError") => {}
                Err(error) => return Some(Err(error)),
            }
        }
        Some(Ok(apps))
    }

    async fn folder(&self) -> Done<HermesPath> {
        let near = Live::name(self.call, HOME);
        Ok(HermesPath {
            path: if let Some(folder) = self.settings.named("sessions_dir") {
                match serde_json::from_value(folder.clone()) {
                    Ok(HermesPath { path }) => path,
                    Err(_) => text(&near, folder).await?.into(),
                }
            } else {
                let home: HermesPath = near.call("", json!([]), json!({})).await?;
                home.path.join("sessions")
            },
        })
    }

    async fn routes(&self) -> Done<Value> {
        let read = Live::name(self.call, "gateway.profile_routing:parse_profile_routes");
        let routes = self.settings.named("profile_routes");
        let routes = routes.filter(|routes| is_true(routes));
        let args = json!([routes.unwrap_or(&json!([]))]);
        read.call("", args, json!({})).await
    }

    /// The answer to a stranger who may not write.
    async fn sorry(&self) -> Done<String> {
        let sorry = self.settings.named("unauthorized_dm_decline_message");
        Ok(match sorry.filter(|sorry| is_true(sorry)) {
            Some(sorry) => {
                let sorry = text(&Live::name(self.call, HOME), sorry).await?;
                strip(&sorry).to_owned()
            }
            None => String::new(),
        })
    }

    /// How long the gateway keeps the note about a conversation.
    fn days(&self) -> Done<i64> {
        let days = self.settings.named("session_store_max_age_days");
        let is_endless = |days: &&Value| as_float(days).is_some_and(f64::is_infinite);
        if days
            .filter(|days| days.is_object())
            .is_some_and(|days| is_endless(&days))
        {
            let text = "cannot convert float infinity to integer";
            return Err(HermesError::new("builtins:OverflowError", text));
        }
        Ok(days.map_or(Some(90), whole_number).unwrap_or(90).max(0))
    }

    /// Whether one gateway serves all profiles. Nothing means that nobody decided it.
    fn has_all_profiles(&self) -> Option<bool> {
        let key = "multiplex_profiles";
        let is_value = |value: &&Value| !value.is_null();
        let here = self.settings.named(key).filter(is_value);
        let value = here.or_else(|| self.section.named(key)).filter(is_value);
        has_all_profiles(self.call).or_else(|| Some(yes(Some(value?), true)))
    }

    /// The watchdog ends the gateway when its event loop stands still. A strange number counts as no number.
    fn loop_watchdog(&self) -> Option<[(&'static str, Value); 4]> {
        let limited = |name: &str, normal: &str, limits: RangeInclusive<f64>| {
            let normal: f64 = self.call.need(normal)?;
            let number = self.pick(name).and_then(as_float);
            Some(float(
                number
                    .filter(|number| limits.contains(number))
                    .unwrap_or(normal),
            ))
        };
        let [every, wait] = [
            "loop_watchdog_probe_interval_s",
            "loop_watchdog_probe_timeout_s",
        ];
        let strikes = "loop_watchdog_max_strikes";
        let count = self.pick(strikes).and_then(whole_number);
        let normal: i64 = self.call.need(":DEFAULT_LOOP_WATCHDOG_MAX_STRIKES")?;
        let count = count.filter(|count| (1..=1000).contains(count));
        Some([
            (
                "loop_watchdog",
                yes(self.pick("loop_watchdog"), true).into(),
            ),
            (
                every,
                limited(every, ":DEFAULT_LOOP_WATCHDOG_INTERVAL_S", 1.0..=3600.0)?,
            ),
            (
                wait,
                limited(wait, ":DEFAULT_LOOP_WATCHDOG_TIMEOUT_S", 1.0..=600.0)?,
            ),
            (strikes, count.unwrap_or(normal).into()),
        ])
    }
}

/// Reads all settings. A variable of the environment wins over `config.yaml`, and `config.yaml` over the old
/// `gateway.json`. When it fails, the variables that it already changed get their old values.
async fn load(call: &Call) -> Done<Value> {
    let near = Live::name(call, HOME);
    let none = || (json!([]), json!({}));
    let run = async |name: &str| {
        let (args, named) = none();
        near.other(name).make("", args, named).await
    };
    let (args, named) = none();
    let home = near.make("", args, named).await?;
    // The version comes before the reading, so a change in between counts as a new one.
    let version = run("gateway.platforms._shared:gate_config_version").await?;
    let old = near.other("gateway.config_loader:load_legacy_gateway_json");
    let old = old.make("", json!([home]), json!({})).await?;
    let (args, named) = none();
    let scope = near.other("gateway.platforms._shared:yaml_env_transaction");
    let scope = scope.enter("", args, named).await?;
    let read = near.other("gateway.config:_load_gateway_config_layers");
    let strict: Value = call.get("strict").unwrap_or_default();
    let settings = match read.make("", json!([home, old, strict]), json!({})).await {
        Ok(settings) => {
            scope.leave().await?;
            settings
        }
        Err(error) => return Err(scope.fail(error).await),
    };
    let Some(settings) = settings else {
        return Ok(Value::Null);
    };
    if let Some(apps) = settings.child("platforms").await? {
        let apps = apps.make("values", json!([]), json!({})).await?;
        let list = near.other("builtins:list");
        if let Some(apps) = list.make("", json!([apps]), json!({})).await? {
            for index in 0..apps.length().await? {
                if let Some(app) = apps.item(index).await? {
                    app.set("loaded_version", &version).await?;
                }
            }
        }
    }
    settings.set("loaded_from_home", true).await?;
    Ok(json!(settings))
}

async fn load_layers(call: &Call) -> Done<Value> {
    let near = Live::argument(call, "_home");
    let home: HermesPath = near.field("").await?;
    let old = json!(Object::argument("gw_data"));
    // A copy, because a wrong part can stop the reading in the middle.
    let copy = near.other("copy:deepcopy");
    let layered = copy.make("", json!([old]), json!({})).await?;
    let read = near.other("gateway.config_loader:load_yaml_layer");
    let done = read
        .call::<Value>("", json!([near, layered]), json!({}))
        .await;
    let strict = call.get("strict").as_ref().is_some_and(is_true);
    let content = match done {
        Ok(_) => json!(layered),
        Err(error) if strict => return Err(error),
        Err(error) => {
            super::settings_files::warn_about(&near, &home.path, &error).await?;
            let abort = near.other("gateway.platforms._shared:abort_yaml_env_refresh");
            abort.call::<Value>("", json!([]), json!({})).await?;
            old
        }
    };
    let make = near.other("gateway.config:GatewayConfig");
    let settings = make.make("from_dict", json!([content]), json!({})).await?;
    for step in ["_apply_env_overrides", "_validate_gateway_config"] {
        let step = near.other(&format!("gateway.config:{step}"));
        step.call::<Value>("", json!([settings]), json!({})).await?;
    }
    Ok(json!(settings))
}

/// The apps that need a token, each with its variable.
const TOKENS: [(&str, &str); 5] = [
    ("telegram", "TELEGRAM_BOT_TOKEN"),
    ("discord", "DISCORD_BOT_TOKEN"),
    ("slack", "SLACK_BOT_TOKEN"),
    ("mattermost", "MATTERMOST_TOKEN"),
    ("matrix", "MATRIX_ACCESS_TOKEN"),
];

/// Turns an app off when its token is only the example text of the documents.
async fn validate(call: &Call) -> Done<()> {
    let apps = Live::argument(call, "config.platforms");
    let Dictionary(rows) = apps.field("").await?;
    let mut checked = Vec::new();
    for (key, own) in rows {
        let App(app) = serde_json::from_value(key.clone()).unwrap_or(App(String::new()));
        let variable = TOKENS.iter().find(|(name, _)| *name == app);
        let own = serde_json::from_value::<Record<PlatformConfig>>(own);
        if let (Some((_, variable)), Ok(own)) = (variable, own)
            && is_true(&own.fields.enabled)
            && let Some(token) = own.fields.token.as_str()
        {
            checked.push((key, app, *variable, token.to_owned()));
        }
    }
    for (_, app, variable, token) in &checked {
        if strip(token).is_empty() {
            tracing::warn!(
                "{app} is enabled but {variable} is empty. The adapter will likely fail to connect."
            );
        }
    }
    for (key, app, variable, token) in checked {
        if strip(&token).is_empty() {
            continue;
        }
        let check = apps.other("hermes_cli.auth:has_usable_secret");
        let named = json!({"min_length": 4});
        if check.call("", json!([token]), named).await? {
            continue;
        }
        tracing::error!(
            "{app} is enabled but {variable} is set to a placeholder value. Set a real bot token before starting the \
             gateway. The adapter will NOT be started."
        );
        if let Some(own) = apps.make("__getitem__", json!([key]), json!({})).await? {
            own.set("enabled", false).await?;
        }
    }
    Ok(())
}
