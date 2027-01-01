//! What the files of a profile say about Telegram, and no other chat app reads.
//!
//! Ported from `plugins/platforms/telegram/adapter.py`, `plugins/platforms/telegram/gateway_env.py` and
//! `gateway/config_env.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::sync::{Arc, Mutex, PoisonError};

use ferrmes_channels::{SettingsError, TelegramSettings, python_text};
use ferrmes_tools::is_truthy_value;
use serde_json::{Map, Value};

use crate::gateway::chat_apps::{
    app::App,
    config::{AppProfile, Bridge, DM_BEHAVIOR, EXTRA, Warned, keep, known_mode},
    live::{LiveProfile, Moment},
    strip,
    variables::{Variables, is_blank},
};

const NAME: &str = "telegram";
pub(super) const TOKEN: &str = "TELEGRAM_BOT_TOKEN";
pub(super) const HOME_CHANNEL: &str = "TELEGRAM_HOME_CHANNEL";
const REPLY_MODE: &str = "TELEGRAM_REPLY_TO_MODE";
const REQUIRE_MENTION: &str = "TELEGRAM_REQUIRE_MENTION";

/// The settings of a block that only Telegram has in `extra`.
pub(super) const OWN_KEYS: [&str; 4] = [
    "allowed_chats",
    "group_allowed_chats",
    "allowed_topics",
    "observe_unmentioned_group_messages",
];

/// The settings of `telegram: extra:` that the shared settings already carry.
const GENERIC_KEYS: [&str; 13] = [
    "reply_prefix",
    "reply_in_thread",
    "reply_to_mode",
    DM_BEHAVIOR,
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

/// `_apply_env_overrides`: a token in the variables turns Telegram on.
pub(super) fn take_variables(
    app: &dyn App,
    profile: &mut AppProfile,
    variables: &Variables,
    warned: &Warned,
) {
    if let Some(token) = variables.filled(TOKEN).filter(|token| !is_blank(token)) {
        profile.turn_on(app, TOKEN, warned);
        profile.set_token(token);
    }
    let mode = variables.filled(REPLY_MODE);
    if let Some(mode) = mode.and_then(|mode| known_mode(&mode.to_lowercase())) {
        profile.is_known = true;
        profile.reply_to_mode = Some(mode);
    }
    if let Some(addresses) = variables.filled("TELEGRAM_FALLBACK_IPS") {
        let addresses = addresses.split(',').map(strip);
        let addresses = addresses.filter(|part| !part.is_empty()).collect();
        profile.is_known = true;
        profile.extra.insert("fallback_ips".to_owned(), addresses);
    }
}

/// The settings of the bot. They read the lists of this profile again when a file changed.
pub(in crate::gateway::chat_apps) fn of(live: &Arc<LiveProfile>) -> TelegramSettings {
    let mut settings = at(&live.now());
    let seen = Mutex::new(live.profile());
    let live = Arc::clone(live);
    settings.set_profile_loader(move || Ok(newer(&live, &seen)));
    settings
}

/// `None` if the lists are the ones that the caller has.
pub(in crate::gateway::chat_apps) fn newer(
    live: &LiveProfile,
    seen: &Mutex<Arc<AppProfile>>,
) -> Option<TelegramSettings> {
    let now = live.at_an_event();
    let mut seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
    if Arc::ptr_eq(&seen, &now.profile) {
        return None;
    }
    seen.clone_from(&now.profile);
    Some(at(&now))
}

fn at(now: &Moment) -> TelegramSettings {
    TelegramSettings::read(
        |name| bot_variable(now, name),
        |name| now.profile.bot_extra(name),
    )
}

pub(in crate::gateway::chat_apps) fn bot_variable(now: &Moment, name: &str) -> Option<String> {
    match name {
        TOKEN => now.profile.token.clone(),
        REPLY_MODE => now.profile.reply_to_mode.map(str::to_owned),
        _ => now.variable(name).map(str::to_owned),
    }
}

/// `_apply_yaml_config`.
pub(super) fn bridge(
    bridge: &mut Bridge,
    yaml: &Value,
    block: &Map<String, Value>,
) -> Result<Map<String, Value>, SettingsError> {
    let mut extra = Map::new();
    let present = |name| block.get(name).filter(|value: &&Value| !value.is_null());
    let empty = Map::new();
    let inner = block
        .get(EXTRA)
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    for name in ["disable_topic_auto_rename", "dm_topic_auto_transfer"] {
        keep(&mut extra, name, block.get(name));
    }
    let mention = block
        .get("require_mention")
        .or_else(|| yaml.get("require_mention"));
    if let Some(mention) = mention.filter(|value| !value.is_null()) {
        bridge.set_lower(REQUIRE_MENTION, mention)?;
    }
    if let Some(patterns) = block.get("mention_patterns") {
        bridge.set_text("TELEGRAM_MENTION_PATTERNS", patterns.to_string())?;
    }
    for (name, variable) in [
        ("exclusive_bot_mentions", "TELEGRAM_EXCLUSIVE_BOT_MENTIONS"),
        ("allow_bots", "TELEGRAM_ALLOW_BOTS"),
        ("bots_require_mention", "TELEGRAM_BOTS_REQUIRE_MENTION"),
        ("guest_mode", "TELEGRAM_GUEST_MODE"),
        (
            "observe_unmentioned_group_messages",
            "TELEGRAM_OBSERVE_UNMENTIONED_GROUP_MESSAGES",
        ),
    ] {
        if let Some(value) = block.get(name) {
            keep(&mut extra, name, Some(value));
            bridge.set_lower(variable, value)?;
        }
    }
    for (name, variable, is_kept) in [
        ("free_response_chats", "TELEGRAM_FREE_RESPONSE_CHATS", true),
        (
            "free_response_topics",
            "TELEGRAM_FREE_RESPONSE_TOPICS",
            false,
        ),
        ("allowed_chats", "TELEGRAM_ALLOWED_CHATS", false),
        ("allowed_topics", "TELEGRAM_ALLOWED_TOPICS", false),
        ("ignored_threads", "TELEGRAM_IGNORED_THREADS", true),
    ] {
        if let Some(value) = present(name) {
            keep(&mut extra, name, is_kept.then_some(value));
            bridge.set(variable, value)?;
        }
    }
    if let Some(reactions) = block.get("reactions") {
        keep(&mut extra, "reactions", Some(reactions));
        bridge.set_lower("TELEGRAM_REACTIONS", reactions)?;
    }
    if let Some(proxy) = block.get("proxy_url") {
        let proxy = strip(&python_text(proxy)).to_owned();
        keep(&mut extra, "proxy_url", Some(&proxy.clone().into()));
        bridge.set_text("TELEGRAM_PROXY", proxy)?;
    }
    let mode = block
        .get("reply_to_mode")
        .or_else(|| inner.get("reply_to_mode"));
    match mode {
        None | Some(Value::Null) => {}
        // YAML reads a bare `off` as false.
        Some(Value::Bool(false)) => bridge.set_text(REPLY_MODE, "off".to_owned())?,
        Some(mode) => bridge.set_lower(REPLY_MODE, mode)?,
    }
    bridge_lists(bridge, block, inner)?;
    for name in [
        "guest_mode",
        "disable_link_previews",
        "observe_unmentioned_group_messages",
        "free_response_topics",
    ] {
        keep(&mut extra, name, block.get(name));
    }
    for (name, value) in inner {
        if !GENERIC_KEYS.contains(&name.as_str()) {
            keep(&mut extra, name, Some(value));
        }
    }
    Ok(extra)
}

/// The lists of people and groups that may use the bot.
fn bridge_lists(
    bridge: &mut Bridge,
    block: &Map<String, Value>,
    inner: &Map<String, Value>,
) -> Result<(), SettingsError> {
    let of_groups = |name| {
        let direct = block.get(name).filter(|value| is_truthy_value(value));
        direct
            .or_else(|| inner.get(name))
            .filter(|value| !value.is_null())
    };
    for (variable, list) in [
        (
            "TELEGRAM_ALLOWED_USERS",
            block.get("allow_from").filter(|list| !list.is_null()),
        ),
        (
            "TELEGRAM_GROUP_ALLOWED_USERS",
            of_groups("group_allow_from"),
        ),
        (
            "TELEGRAM_GROUP_ALLOWED_CHATS",
            of_groups("group_allowed_chats"),
        ),
    ] {
        if let Some(list) = list {
            bridge.set(variable, list)?;
        }
    }
    Ok(())
}

/// `require_mention` at the top of the file, in `bridge_core_env_settings`.
pub(super) fn bridge_top(
    bridge: &mut Bridge,
    yaml: &Value,
    platforms: &mut Map<String, Value>,
) -> Result<(), SettingsError> {
    let Some(mention) = yaml.get("require_mention").filter(|value| !value.is_null()) else {
        return Ok(());
    };
    let has_own = match &yaml[NAME] {
        Value::Object(block) => block.contains_key("require_mention"),
        Value::Array(items) => items.iter().any(|item| item == "require_mention"),
        Value::String(text) => text.contains("require_mention"),
        other if is_truthy_value(other) => {
            return Err(SettingsError::new(
                "TypeError",
                "the `telegram` section is not a mapping",
            ));
        }
        _ => false,
    };
    if has_own {
        return Ok(());
    }
    let wrong = || SettingsError::new("TypeError", "platforms.telegram is not a mapping");
    let block = platforms.entry(NAME).or_insert_with(|| Map::new().into());
    let block = block.as_object_mut().ok_or_else(wrong)?;
    let extra = block.entry(EXTRA).or_insert_with(|| Map::new().into());
    let extra = extra.as_object_mut().ok_or_else(wrong)?;
    keep(extra, "require_mention", Some(mention));
    if !bridge.seen.contains(REQUIRE_MENTION) {
        bridge.set_lower(REQUIRE_MENTION, mention)?;
    }
    Ok(())
}
