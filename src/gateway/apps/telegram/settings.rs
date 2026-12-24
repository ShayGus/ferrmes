//! The settings of the person for Telegram: from `config.yaml` and from the variables to the adapter.

use serde_json::{Map, Value, json};

use super::{ADAPTER, Done, network::public, start::nested};
use crate::gateway::{
    delivery::caught,
    python::{is_true, str_of, strip, yes_or_no},
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Dict, Object, Truth, members},
    },
};

/// Settings that the adapter reads from a variable, in small letters.
const WORDS: [(&str, &str); 5] = [
    ("exclusive_bot_mentions", "TELEGRAM_EXCLUSIVE_BOT_MENTIONS"),
    ("allow_bots", "TELEGRAM_ALLOW_BOTS"),
    ("bots_require_mention", "TELEGRAM_BOTS_REQUIRE_MENTION"),
    ("guest_mode", "TELEGRAM_GUEST_MODE"),
    (
        "observe_unmentioned_group_messages",
        "TELEGRAM_OBSERVE_UNMENTIONED_GROUP_MESSAGES",
    ),
];
/// Lists of chats and topics, and whether the adapter gets the list itself too. The others are already there with
/// their type.
const LISTS: [(&str, &str, bool); 5] = [
    ("free_response_chats", "TELEGRAM_FREE_RESPONSE_CHATS", true),
    (
        "free_response_topics",
        "TELEGRAM_FREE_RESPONSE_TOPICS",
        false,
    ),
    ("allowed_chats", "TELEGRAM_ALLOWED_CHATS", false),
    ("allowed_topics", "TELEGRAM_ALLOWED_TOPICS", false),
    ("ignored_threads", "TELEGRAM_IGNORED_THREADS", true),
];
/// Lists of people and chats that can also be under `extra`.
const RIGHTS: [(&str, &str); 2] = [
    ("group_allow_from", "TELEGRAM_GROUP_ALLOWED_USERS"),
    ("group_allowed_chats", "TELEGRAM_GROUP_ALLOWED_CHATS"),
];
/// Settings of all apps. The step before this one has put them in their place.
const GENERAL: [&str; 13] = [
    "reply_prefix",
    "reply_in_thread",
    "reply_to_mode",
    "unauthorized_dm_behavior",
    "notice_delivery",
    "require_mention",
    "channel_skill_bindings",
    "channel_prompts",
    "gateway_restart_notification",
    "allow_from",
    "allow_admin_from",
    "dm_policy",
    "group_policy",
];

/// `str(value).lower()`.
fn small(value: &Value) -> Value {
    str_of(value).to_lowercase().into()
}

/// Reads the settings from `config.yaml`. The answer goes to the adapter. The variables are for the parts that read
/// them, and Python does not write the ones of a second profile, because all profiles would see them.
async fn read_yaml(
    near: &Live<'_>,
    all: &Map<String, Value>,
    own: &Map<String, Value>,
) -> Done<Option<Map<String, Value>>> {
    let extra = own.get("extra").filter(|extra| extra.is_object()).cloned();
    let extra = extra
        .map(serde_json::from_value)
        .transpose()
        .map_err(|_| for_python())?;
    let Dict(extra) = extra.unwrap_or_default();
    let set = near
        .other("gateway.platforms._shared:yaml_env_setter")
        .part_of("", ())
        .await?;
    let set = async |name: &str, value: Value| {
        if value.is_null() {
            return Ok(());
        }
        set.call::<()>("", (name, value)).await
    };
    let mut kept = Map::new();
    let mut keep = |name: &str, value: &Value| {
        kept.entry(name).or_insert_with(|| value.clone());
    };
    for name in ["disable_topic_auto_rename", "dm_topic_auto_transfer"] {
        if let Some(value) = own.get(name) {
            keep(name, value);
        }
    }
    let wish = own
        .get("require_mention")
        .or_else(|| all.get("require_mention"));
    if let Some(wish) = wish.filter(|wish| !wish.is_null()) {
        set("TELEGRAM_REQUIRE_MENTION", small(wish)).await?;
    }
    if let Some(patterns) = own.get("mention_patterns") {
        let patterns: String = near.function("json:dumps", [patterns]).await?;
        set("TELEGRAM_MENTION_PATTERNS", patterns.into()).await?;
    }
    for (name, variable) in WORDS {
        if let Some(value) = own.get(name) {
            keep(name, value);
            set(variable, small(value)).await?;
        }
    }
    for (name, variable, is_kept) in LISTS {
        if let Some(value) = own.get(name).filter(|value| !value.is_null()) {
            if is_kept {
                keep(name, value);
            }
            set(variable, value.clone()).await?;
        }
    }
    if let Some(value) = own.get("reactions") {
        keep("reactions", value);
        set("TELEGRAM_REACTIONS", small(value)).await?;
    }
    if let Some(value) = own.get("proxy_url") {
        let address: Value = strip(&str_of(value)).into();
        keep("proxy_url", &address);
        set("TELEGRAM_PROXY", address).await?;
    }
    let mode = own
        .get("reply_to_mode")
        .or_else(|| extra.get("reply_to_mode"));
    if let Some(mode) = mode.filter(|mode| !mode.is_null()) {
        // YAML reads the word `off` as `false`.
        let mode = if *mode == false {
            "off".into()
        } else {
            small(mode)
        };
        set("TELEGRAM_REPLY_TO_MODE", mode).await?;
    }
    set(
        "TELEGRAM_ALLOWED_USERS",
        own.get("allow_from").cloned().unwrap_or_default(),
    )
    .await?;
    for (name, variable) in RIGHTS {
        let value = own
            .get(name)
            .filter(|value| is_true(value))
            .or_else(|| extra.get(name));
        set(variable, value.cloned().unwrap_or_default()).await?;
    }
    for name in [
        "guest_mode",
        "disable_link_previews",
        "observe_unmentioned_group_messages",
        "free_response_topics",
    ] {
        if let Some(value) = own.get(name) {
            keep(name, value);
        }
    }
    for (name, value) in &extra {
        if !GENERAL.contains(&name.as_str()) {
            keep(name, value);
        }
    }
    Ok(Some(kept).filter(|kept| !kept.is_empty()))
}

/// Whether there is a token for the bot. The token stays in Python.
async fn has_token(near: &Live<'_>) -> Done<bool> {
    let own = nested("builtins:getattr", &json!([near, "token", null]));
    let variable = nested(
        "hermes_cli.gateway:get_env_value",
        &json!(["TELEGRAM_BOT_TOKEN"]),
    );
    for token in [own, variable] {
        if near.function("builtins:bool", [&token]).await? {
            let token = nested(
                "builtins:str.strip",
                &json!([nested("builtins:str", &json!([token]))]),
            );
            return near.function("builtins:bool", [token]).await;
        }
    }
    Ok(false)
}

/// A number from a variable, between two limits. Without a good one, it is the usual number.
fn limited(value: Option<f64>, usual: f64, [least, most]: [Option<f64>; 2]) -> f64 {
    let value = value.filter(|value| value.is_finite()).unwrap_or(usual);
    let value = least.map_or(value, |least| value.max(least));
    most.map_or(value, |most| value.min(most))
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:_apply_yaml_config",
        |call, yaml_cfg: Dict, telegram_cfg: Dict| async {
            read_yaml(&Live::name(call, ADAPTER), &yaml_cfg.0, &telegram_cfg.0).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:_is_connected",
        |call| async { has_token(&Live::argument(call, "config")).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:_build_adapter",
        |call| async {
            let near = Live::argument(call, "config");
            let class = near.other(&format!("{ADAPTER}:TelegramAdapter"));
            let adapter = class.part_of("", [&near]).await?;
            let mode =
                near.function::<String>(&format!("{ADAPTER}:resolve_notifications_mode"), ());
            let mode = caught(mode.await)?.unwrap_or_else(|_| "important".to_owned());
            adapter.set("_notifications_mode", mode).await?;
            Ok(adapter)
        }
    ),
    plain!(
        "plugins.platforms.telegram.adapter:telegram_deps_present",
        &[":TELEGRAM_AVAILABLE"],
        |call| call.need::<bool>(":TELEGRAM_AVAILABLE")?
    ),
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._coerce_bool_extra",
        &["config.extra"],
        |call, key: String, default: Value| {
            let own = call.need::<Option<Dict>>("config.extra").flatten();
            match own.and_then(|Dict(own)| own.get(&key).cloned()) {
                None | Some(Value::Null) => default,
                Some(Value::String(word)) => match yes_or_no(&word, false) {
                    is if is == yes_or_no(&word, true) => is.into(),
                    _ => default,
                },
                Some(value) => is_true(&value).into(),
            }
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._env_float_clamped",
        |call, name: String, default: f64, min_value: Option<f64>, max_value: Option<f64>| async {
            let near = Live::name(call, ADAPTER);
            let own: Option<String> = near
                .function(&format!("{ADAPTER}:os.getenv"), [&name])
                .await?;
            let own = own.and_then(|own| strip(&own).parse().ok());
            Ok(limited(own, default, [min_value, max_value]))
        }
    ),
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._fallback_ips",
        &["config.extra"],
        |call| {
            let own = call
                .need::<Option<Dict>>("config.extra")
                .flatten()
                .unwrap_or_default();
            let own: Vec<String> = match own.0.get("fallback_ips") {
                Some(Value::String(own)) => vec![own.clone()],
                own => own
                    .and_then(members)
                    .into_iter()
                    .flatten()
                    .map(str_of)
                    .collect(),
            };
            public(own.iter().flat_map(|own| own.split(',')))
        }
    ),
    flow!(
        "plugins.platforms.telegram.gateway_env:_fallback_ips",
        |call| async {
            let config = Live::argument(call, "config");
            let here = |name: &str| format!("plugins.platforms.telegram.gateway_env:{name}");
            let own: Option<String> = config
                .function(&here("getenv"), ["TELEGRAM_FALLBACK_IPS"])
                .await?;
            let Some(own) = own.filter(|own| !own.is_empty()) else {
                return Ok(());
            };
            let new = nested(&here("PlatformConfig"), &json!([]));
            let app = Object::name(&here("Platform.TELEGRAM"));
            let entry = config.part_of("platforms.setdefault", (app, new)).await?;
            let list = nested(&here("csv_list"), &json!([own]));
            entry.put("extra", "fallback_ips", list).await
        }
    ),
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.message_len_fn",
        &[],
        || Object::name(&format!("{ADAPTER}:utf16_len"))
    ),
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_path_degraded",
        &["_send_path_degraded"],
        |call| call
            .need::<Truth>("_send_path_degraded")
            .is_some_and(|is| is.0)
    ),
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.supports_draft_streaming",
        &["_bot", "_bot.send_message_draft"],
        |call, chat_type: Option<String>| {
            let kind = chat_type.unwrap_or_default().to_lowercase();
            call.need::<Truth>("_bot").is_some_and(|bot| bot.0)
                && call.need::<Value>("_bot.send_message_draft").is_some()
                && matches!(kind.as_str(), "dm" | "private")
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.set_topic_transfer_fn",
        |call| async {
            let adapter = Live::argument(call, "self");
            adapter
                .set("_topic_transfer_fn", Object::argument("fn"))
                .await
        }
    ),
];
