//! What the files of a profile say about Telegram, and whether they connect it.
//!
//! Ported from `gateway/config_loader.py`, `gateway/config_env.py`, `gateway/config.py` and
//! `plugins/platforms/telegram/adapter.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    io,
    path::Path,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

use ferrmes_channels::{
    SettingsError, TelegramSettings, legacy_settings, overlay, python_text, warn_unusable_yaml,
    yaml_layers,
};
use ferrmes_settings::os_error_class;
use ferrmes_tools::{
    is_truthy_value,
    json_fmt::{python_int, python_type_name},
};
use ferrmes_types::str_repr;
use serde_json::{Map, Value};
use tracing::{error, info, warn};

use super::{
    strip,
    variables::{Variables, is_blank},
};

const LOG: &str = "gateway.config";
pub(super) const TELEGRAM: &str = "telegram";
const RELAY: &str = "relay";
/// The mark that a file says on or off itself. A token alone does not turn such a platform on.
const EXPLICIT: &str = "_enabled_explicit";
pub(super) const EXTRA: &str = "extra";
pub(super) const DM_BEHAVIOR: &str = "unauthorized_dm_behavior";
const TOKEN: &str = "TELEGRAM_BOT_TOKEN";
const REPLY_MODE: &str = "TELEGRAM_REPLY_TO_MODE";
const HOME_CHANNEL: &str = "TELEGRAM_HOME_CHANNEL";
const QUICK_COMMANDS: &str = "quick_commands";

/// The settings of a platform block that are no settings of its adapter.
const TYPED_KEYS: [&str; 10] = [
    "enabled",
    "token",
    "api_key",
    "home_channel",
    "reply_to_mode",
    "channel_overrides",
    EXTRA,
    "gateway_restart_notification",
    "typing_indicator",
    "typing_status_text",
];

/// The settings that go into `extra` from each place where a block can stand.
const SHARED_KEYS: [&str; 26] = [
    "reply_prefix",
    "reply_in_thread",
    "cron_continuable_surface",
    "require_mention",
    "send_read_receipts",
    "allowed_chats",
    "group_allowed_chats",
    "allowed_topics",
    "free_response_channels",
    "mention_patterns",
    "voice_mention_patterns",
    "exclusive_bot_mentions",
    "observe_unmentioned_group_messages",
    "dm_policy",
    "allow_from",
    "allow_admin_from",
    "user_allowed_commands",
    "group_policy",
    "group_allow_from",
    "group_allow_admin_from",
    "group_user_allowed_commands",
    "channel_prompts",
    "gateway_restart_notification",
    "typing_indicator",
    "typing_status_text",
    DM_BEHAVIOR,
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

/// The lists that a running bot takes from a changed `config.yaml`.
const LIVE_KEYS: [&str; 6] = [
    "allow_from",
    "group_allow_from",
    "allowed_chats",
    "group_allowed_chats",
    "allowed_topics",
    "allow_bots",
];

/// `Platform` of `gateway/config.py`, without the ones that are plugins too.
const CORE_PLATFORMS: [&str; 5] = ["local", "api_server", "webhook", "msgraph_webhook", "relay"];
/// The folders of `plugins/platforms`. The manifest of each one has the name with `-platform`.
const PLUGIN_PLATFORMS: [&str; 21] = [
    "a2a",
    "bluebubbles",
    "buzz",
    "discord",
    "email",
    "google_chat",
    "irc",
    "line",
    "matrix",
    "mattermost",
    "ntfy",
    "photon",
    "raft",
    "signal",
    "simplex",
    "slack",
    "sms",
    "teams",
    "telegram",
    "whatsapp",
    "whatsapp_cloud",
];

#[derive(Debug, thiserror::Error)]
pub(crate) enum ProfileError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("config.yaml has a mistake: {0}")]
    Yaml(SettingsError),
    /// The setting that is missing.
    #[error("the home_channel of a platform needs a `platform` and a `chat_id`")]
    HomeChannel(&'static str),
}

impl ProfileError {
    /// The class and the text of the error that Hermes has here, on one line.
    pub(super) fn in_python(&self) -> String {
        let (class, text) = match self {
            Self::Io(error) => (os_error_class(error), error.to_string()),
            Self::Yaml(error) => (error.class, error.text.clone()),
            Self::HomeChannel(name) => ("KeyError", str_repr(name)),
        };
        let words = text
            .split(|sign: char| strip(sign.encode_utf8(&mut [0; 4])).is_empty())
            .filter(|word| !word.is_empty());
        format!("{class}: {}", words.collect::<Vec<_>>().join(" "))
    }
}

impl From<ProfileError> for io::Error {
    fn from(error: ProfileError) -> Self {
        match error {
            ProfileError::Io(error) => error,
            other => Self::other(other),
        }
    }
}

/// What a person gets who writes to the bot and may not use it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum UnauthorizedDm {
    /// A code that the owner can approve.
    #[default]
    Pair,
    Ignore,
    /// One polite refusal a day.
    Decline,
}

impl UnauthorizedDm {
    pub(super) fn parse(value: Option<&Value>) -> Option<Self> {
        match choice(value?)?.as_str() {
            "pair" => Some(Self::Pair),
            "ignore" => Some(Self::Ignore),
            "decline" => Some(Self::Decline),
            _ => None,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Pair => "pair",
            Self::Ignore => "ignore",
            Self::Decline => "decline",
        }
    }
}

/// The chat that gets the messages which answer nobody.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HomeChannel {
    pub(crate) chat_id: String,
    pub(crate) name: String,
    pub(crate) thread_id: Option<String>,
}

/// Whether a gateway starts Telegram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StartGate {
    /// Nobody connected it, or somebody turned it off.
    Off,
    /// A file turns it on and gives no token. Hermes reports this and does not connect.
    NoToken,
    Start,
}

/// The settings of Telegram in one profile. It has the token, so it has no `Debug`.
#[derive(Clone, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a switch of the owner in config.yaml"
)]
pub(crate) struct TelegramProfile {
    /// Whether the files or the variables say anything about Telegram.
    pub(super) is_known: bool,
    pub(crate) enabled: bool,
    token: Option<String>,
    reply_to_mode: Option<&'static str>,
    pub(crate) home_channel: Option<HomeChannel>,
    pub(crate) gateway_restart_notification: bool,
    pub(crate) typing_indicator: bool,
    pub(crate) typing_status_text: Option<String>,
    /// The settings that Hermes compares as they stand in the file.
    as_written: Map<String, Value>,
    pub(crate) extra: Map<String, Value>,
    /// A relay carries all chats, so this bot stays off.
    pub(crate) disabled_by_relay: bool,
    pub(crate) group_sessions_per_user: bool,
    pub(crate) thread_sessions_per_user: bool,
    pub(crate) unauthorized_dm: UnauthorizedDm,
    /// The text of the owner for a refusal. Empty: the text of Hermes.
    pub(crate) decline_message: String,
    /// The commands that the owner added. A change counts after a new start of the gateway.
    pub(super) quick_commands: Map<String, Value>,
    /// Whether the owner wants the text of a voice message. The model reads another note without it.
    pub(crate) hears_voices: bool,
}

/// What a wrong `config.yaml` means. A running gateway reads the files again after each change.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Load {
    /// A wrong `config.yaml` counts as no file.
    First,
    /// A wrong `config.yaml` is an error, so the bot stays as it is.
    Again,
}

/// The warnings that a gateway writes once, however often it reads its files (`_EXPLICIT_DISABLE_WARNED`).
#[derive(Default)]
pub(super) struct Warned {
    telegram: AtomicBool,
    relay: AtomicBool,
}

impl TelegramProfile {
    /// Reads the files, and gives the variables what `config.yaml` sets. After a mistake the variables stay as they are.
    pub(super) fn load(
        home: &Path,
        managed: Option<&Path>,
        variables: &mut Variables,
        load: Load,
        warned: &Warned,
    ) -> Result<Self, ProfileError> {
        let legacy = legacy_settings(home);
        let mut bridge = Bridge {
            variables: variables.clone(),
            seen: BTreeSet::new(),
            has_mistake: false,
        };
        let layered = yaml_layers(home, managed, variables.all())
            .and_then(|(yaml, managed)| merge(legacy.clone(), &yaml, &managed, &mut bridge));
        let base = match layered {
            Ok(base) => {
                if !bridge.has_mistake {
                    bridge.variables.retract(&bridge.seen);
                }
                base
            }
            Err(error) if load == Load::Again => return Err(ProfileError::Yaml(error)),
            Err(error) => {
                warn_unusable_yaml(home, &error);
                bridge.variables = variables.clone();
                object(legacy)
            }
        };
        let mut profile = Self::typed(&base)?;
        profile.take_variables(&bridge.variables, warned);
        profile.check_token();
        *variables = bridge.variables;
        Ok(profile)
    }

    /// `GatewayConfig.from_dict` and `PlatformConfig.from_dict`.
    fn typed(base: &Map<String, Value>) -> Result<Self, ProfileError> {
        let relay = block_of(base, RELAY);
        let relay_is_off = relay.is_some_and(|relay| {
            relay[EXTRA].get(EXPLICIT).is_some_and(is_truthy_value)
                && !flag(relay.get("enabled"), false)
        });
        let mut profile = Self {
            group_sessions_per_user: flag(base.get("group_sessions_per_user"), true),
            thread_sessions_per_user: flag(base.get("thread_sessions_per_user"), false),
            unauthorized_dm: UnauthorizedDm::parse(base.get(DM_BEHAVIOR)).unwrap_or_default(),
            decline_message: base
                .get("unauthorized_dm_decline_message")
                .filter(|text| is_truthy_value(text))
                .map_or_default(|text| strip(&python_text(text)).to_owned()),
            quick_commands: object(base.get(QUICK_COMMANDS).cloned().unwrap_or_default()),
            hears_voices: flag(
                base.get("stt_enabled")
                    .filter(|value| !value.is_null())
                    .or_else(|| base.get("stt")?.get("enabled")),
                true,
            ),
            gateway_restart_notification: true,
            typing_indicator: true,
            // The variables decide later whether a relay is there at all.
            disabled_by_relay: !relay_is_off,
            ..Self::default()
        };
        profile.as_written = as_written(&Map::new(), None);
        let Some(block) = block_of(base, TELEGRAM).and_then(Value::as_object) else {
            return Ok(profile);
        };
        let home_channel = match block.get("home_channel").and_then(Value::as_object) {
            None => None,
            // Hermes drops the whole block then, and a token in the variables can still turn Telegram on.
            Some(home) if !HomeChannel::names_platform(home)? => return Ok(profile),
            Some(home) => Some(HomeChannel::from_file(home)?),
        };
        profile.is_known = true;
        profile.home_channel = home_channel;
        let mut extra = block.clone();
        extra.retain(|name, _| !TYPED_KEYS.contains(&name.as_str()));
        extra.extend(object(block.get(EXTRA).cloned().unwrap_or_default()));
        let either = |name| {
            let direct = block.get(name).filter(|value| !value.is_null());
            direct.or_else(|| extra.get(name))
        };
        profile.enabled = flag(block.get("enabled"), false);
        profile.token = block
            .get("token")
            .filter(|token| !token.is_null())
            .map(python_text);
        profile.reply_to_mode = block.get("reply_to_mode").and_then(reply_mode);
        profile.gateway_restart_notification = flag(either("gateway_restart_notification"), true);
        profile.typing_indicator = flag(either("typing_indicator"), true);
        let status_text = either("typing_status_text").filter(|text| !text.is_null());
        profile.typing_status_text = status_text.map(python_text);
        profile.as_written = as_written(block, status_text);
        profile.extra = extra;
        Ok(profile)
    }

    /// `_apply_env_overrides`: a token in the variables turns Telegram on, if no file turns it off.
    fn take_variables(&mut self, variables: &Variables, warned: &Warned) {
        let value = |name| {
            variables
                .value(name)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        };
        let relay_is_on = std::mem::take(&mut self.disabled_by_relay);
        let is_explicit = self.extra.get(EXPLICIT).is_some_and(is_truthy_value);
        if let Some(token) = value(TOKEN).filter(|token| !is_blank(token)) {
            if !self.enabled && is_explicit && !warned.telegram.swap(true, Relaxed) {
                warn!(target: LOG, "Platform 'telegram' is explicitly disabled by platforms.telegram.enabled: false in config.yaml, so the credentials found in the environment ({TOKEN}) will NOT start its adapter. Environment credentials no longer override an explicit disable. Remove the key or set platforms.telegram.enabled: true to turn it back on.");
            }
            self.is_known = true;
            self.enabled |= !is_explicit;
            self.as_written
                .insert("token".to_owned(), token.clone().into());
            self.token = Some(token);
        }
        if let Some(mode) = value(REPLY_MODE).and_then(|mode| known_mode(&mode.to_lowercase())) {
            self.is_known = true;
            self.reply_to_mode = Some(mode);
        }
        if let Some(addresses) = value("TELEGRAM_FALLBACK_IPS") {
            let addresses = addresses
                .split(',')
                .map(strip)
                .filter(|part| !part.is_empty());
            self.is_known = true;
            self.extra
                .insert("fallback_ips".to_owned(), addresses.collect());
        }
        if let Some(chat_id) = value(HOME_CHANNEL).filter(|_| self.is_known) {
            self.home_channel = Some(HomeChannel {
                chat_id,
                name: variables
                    .value("TELEGRAM_HOME_CHANNEL_NAME")
                    .unwrap_or("Home")
                    .to_owned(),
                thread_id: value("TELEGRAM_HOME_CHANNEL_THREAD_ID"),
            });
        }
        let relay = value("GATEWAY_RELAY_URL").is_some_and(|url| !is_blank(&url));
        let allows_both = value("GATEWAY_RELAY_ALLOW_DIRECT_PLATFORMS")
            .is_some_and(|value| truth_token(&value) == Some(true));
        if relay && !relay_is_on && !warned.relay.swap(true, Relaxed) {
            warn!(target: LOG, "Platform 'relay' is explicitly disabled by platforms.relay.enabled: false in config.yaml, so the credentials found in the environment (GATEWAY_RELAY_URL) will NOT start its adapter. Environment credentials no longer override an explicit disable. Remove the key or set platforms.relay.enabled: true to turn it back on.");
        }
        if self.enabled && relay && relay_is_on && !allows_both {
            if is_explicit {
                warn!(target: LOG, "Relay connector is configured via GATEWAY_RELAY_URL; disabling directly-connected platform 'telegram' even though it is explicitly enabled in this profile's configuration. All inbound messaging goes through the connector on this deployment. Set GATEWAY_RELAY_ALLOW_DIRECT_PLATFORMS=true to keep direct platforms alongside the relay.");
            } else {
                info!(target: LOG, "Relay connector is configured via GATEWAY_RELAY_URL; disabling directly-connected platform 'telegram'.");
            }
            self.enabled = false;
            self.disabled_by_relay = true;
        }
        self.extra.shift_remove(EXPLICIT);
    }

    /// `_validate_gateway_config`.
    fn check_token(&mut self) {
        let Some(token) = self.token.as_deref().filter(|_| self.enabled) else {
            return;
        };
        if is_blank(token) {
            warn!(target: LOG, "telegram is enabled but {TOKEN} is empty. The adapter will likely fail to connect.");
        } else if is_placeholder(token) {
            error!(target: LOG, "telegram is enabled but {TOKEN} is set to a placeholder value. Set a real bot token before starting the gateway. The adapter will NOT be started.");
            self.enabled = false;
        }
    }

    /// Whether the gateway connects this bot. `sessions_only` is the option of `gateway run` that serves no chat app.
    pub(crate) fn start_gate(&self, sessions_only: bool) -> StartGate {
        if !self.enabled || sessions_only {
            StartGate::Off
        } else if self.is_connected() {
            StartGate::Start
        } else {
            StartGate::NoToken
        }
    }

    /// Whether Telegram is one of the connected platforms that the model reads about.
    pub(crate) fn is_connected(&self) -> bool {
        self.enabled && self.token.as_deref().is_some_and(|token| !is_blank(token))
    }

    /// The settings of the bot. The gateway adds how it splits groups into chats, unless `extra` says it.
    pub(super) fn settings(&self, variables: &Variables) -> TelegramSettings {
        TelegramSettings::read(
            |name| self.bot_variable(name, variables),
            |name| self.bot_extra(name),
        )
    }

    pub(super) fn bot_variable(&self, name: &str, variables: &Variables) -> Option<String> {
        match name {
            TOKEN => self.token.clone(),
            REPLY_MODE => self.reply_to_mode.map(str::to_owned),
            _ => variables.value(name).map(str::to_owned),
        }
    }

    pub(super) fn bot_extra(&self, name: &str) -> Option<Value> {
        let ours = match name {
            "typing_indicator" => return Some(self.typing_indicator.into()),
            "group_sessions_per_user" => Some(self.group_sessions_per_user.into()),
            "thread_sessions_per_user" => Some(self.thread_sessions_per_user.into()),
            _ => None,
        };
        self.extra.get(name).cloned().or(ours)
    }

    /// What decides whether the bot must start again after a change of the files (`BuildPrint` in
    /// `gateway/run_platform_reconcile.py`). The home channel does not, because the gateway reads it for each message.
    pub(super) fn build(&self) -> Value {
        let mut extra = self.extra.clone();
        extra.retain(|name, _| {
            !["group_sessions_per_user", "thread_sessions_per_user"].contains(&name.as_str())
        });
        serde_json::json!([
            self.enabled,
            self.as_written,
            self.reply_to_mode.unwrap_or("first"),
            self.gateway_restart_notification,
            self.typing_indicator,
            self.disabled_by_relay,
            extra,
        ])
    }

    /// Takes what a newer load says about Telegram. The settings of the whole gateway stay until it starts again.
    pub(super) fn take_platform(&mut self, newer: Self) {
        *self = Self {
            group_sessions_per_user: self.group_sessions_per_user,
            thread_sessions_per_user: self.thread_sessions_per_user,
            unauthorized_dm: self.unauthorized_dm,
            decline_message: std::mem::take(&mut self.decline_message),
            quick_commands: std::mem::take(&mut self.quick_commands),
            hears_voices: self.hears_voices,
            ..newer
        };
    }

    /// Takes the lists of a newer load. Everything else stays until the bot or the gateway starts again.
    pub(super) fn take_lists(&mut self, newer: &mut Self) {
        for name in LIVE_KEYS {
            match newer.extra.shift_remove(name) {
                Some(list) => {
                    self.extra.insert(name.to_owned(), list);
                }
                None => {
                    self.extra.shift_remove(name);
                }
            }
        }
    }

    #[cfg(test)]
    pub(super) fn shown(&self) -> Value {
        let home = self.home_channel.as_ref();
        serde_json::json!({
            "enabled": self.enabled,
            "token": self.token,
            "reply_to_mode": self.reply_to_mode.unwrap_or("first"),
            "home_channel": home.map(|home| serde_json::json!([home.chat_id, home.name, home.thread_id])),
            "gateway_restart_notification": self.gateway_restart_notification,
            "typing_indicator": self.typing_indicator,
            "typing_status_text": self.typing_status_text,
            "extra": self.extra,
            "disabled_by_relay": self.disabled_by_relay,
            "group_sessions_per_user": self.group_sessions_per_user,
            "thread_sessions_per_user": self.thread_sessions_per_user,
            "unauthorized_dm_behavior": self.unauthorized_dm.as_str(),
            "unauthorized_dm_decline_message": self.decline_message,
            "quick_commands": self.quick_commands,
            "stt_enabled": self.hears_voices,
            "connected": self.is_connected(),
        })
    }
}

impl HomeChannel {
    /// `Platform(home["platform"])`: whether Hermes has this chat app or a plugin for it.
    fn names_platform(home: &Map<String, Value>) -> Result<bool, ProfileError> {
        let name = home
            .get("platform")
            .ok_or(ProfileError::HomeChannel("platform"))?;
        let name = name.as_str().map(|name| strip(name).to_lowercase());
        Ok(name.is_some_and(|name| {
            let of_plugin = name.strip_suffix("-platform").unwrap_or(&name);
            CORE_PLATFORMS.contains(&name.as_str()) || PLUGIN_PLATFORMS.contains(&of_plugin)
        }))
    }

    fn from_file(home: &Map<String, Value>) -> Result<Self, ProfileError> {
        let chat = home
            .get("chat_id")
            .ok_or(ProfileError::HomeChannel("chat_id"))?;
        Ok(Self {
            chat_id: python_text(chat),
            name: home
                .get("name")
                .map_or_else(|| "Home".to_owned(), python_text),
            thread_id: home
                .get("thread_id")
                .filter(|thread| is_truthy_value(thread))
                .map(python_text),
        })
    }
}

/// `_load_yaml_layer`: the settings of the gateway from all files, before a setting has a type.
fn merge(
    base: Value,
    yaml: &Value,
    managed: &Value,
    bridge: &mut Bridge,
) -> Result<Map<String, Value>, SettingsError> {
    if !is_truthy_value(yaml) {
        return Ok(object(base));
    }
    if is_truthy_value(&base) && !base.is_object() {
        return Err(SettingsError::new(
            "TypeError",
            "gateway.json is not a mapping",
        ));
    }
    let mut base = object(base);
    let gateway = &yaml["gateway"];
    for name in [
        "group_sessions_per_user",
        "thread_sessions_per_user",
        "unauthorized_dm_decline_message",
        DM_BEHAVIOR,
    ] {
        let Some(value) = yaml.get(name).or_else(|| gateway.get(name)) else {
            continue;
        };
        let value = if name == DM_BEHAVIOR {
            UnauthorizedDm::parse(Some(value))
                .unwrap_or(UnauthorizedDm::Pair)
                .as_str()
                .into()
        } else {
            value.clone()
        };
        base.insert(name.to_owned(), value);
    }
    let quick_commands = [yaml, gateway].map(|place| place.get(QUICK_COMMANDS));
    let quick_commands = quick_commands.into_iter().flatten();
    if let Some(commands) = quick_commands.into_iter().find(|all| !all.is_null()) {
        if commands.is_object() {
            base.insert(QUICK_COMMANDS.to_owned(), commands.clone());
        } else {
            let kind = python_type_name(commands);
            warn!(target: LOG, "Ignoring invalid quick_commands in config.yaml (expected mapping, got {kind})");
        }
    }
    if let Some(speech) = yaml.get("stt").or_else(|| gateway.get("stt"))
        && speech.is_object()
    {
        base.insert("stt".to_owned(), speech.clone());
    }
    let dm_default = base.get(DM_BEHAVIOR).cloned().unwrap_or("pair".into());

    let mut platforms = object(base.shift_remove("platforms").unwrap_or_default());
    merge_sections(yaml, &mut platforms);
    let mut authored = Map::new();
    merge_sections(yaml, &mut authored);
    let mut authored: BTreeMap<String, Map<String, Value>> = authored
        .into_iter()
        .map(|(name, mut block)| (name, object(block[EXTRA].take())))
        .collect();
    let pins = pin_managed(&mut authored, managed, &mut platforms);

    let mut warned = HashSet::new();
    for name in [TELEGRAM, RELAY] {
        let ours = authored.get(name);
        share_keys(yaml, name, ours, &dm_default, &mut platforms, &mut warned);
    }
    if let Some((block, is_root)) = section(yaml, TELEGRAM) {
        let ours = authored.get(TELEGRAM);
        let mut block = effective(ours, block, TELEGRAM, is_root, &mut warned);
        block.extend(pins);
        // Hermes ignores a mistake here and goes on with what it has.
        match bridge.telegram(yaml, &block) {
            Ok(extra) => slot(slot(&mut platforms, TELEGRAM), EXTRA).extend(extra),
            Err(_) => bridge.has_mistake = true,
        }
    }
    bridge.whole_gateway(yaml, &mut platforms)?;
    base.insert("platforms".to_owned(), platforms.into());
    Ok(base)
}

/// `merge_platform_sections`: a later place wins over an earlier one.
pub(super) fn merge_sections(yaml: &Value, platforms: &mut Map<String, Value>) {
    let gateway = &yaml["gateway"];
    let short = gateway.as_object().into_iter().flatten();
    let short = short.filter(|(name, _)| *name != "platforms");
    let blocks = |section: &'_ Value| section.as_object().cloned().unwrap_or_default();
    let sections = [
        blocks(&gateway["platforms"]),
        blocks(&yaml["platforms"]),
        short
            .map(|(name, block)| (name.clone(), block.clone()))
            .collect(),
    ];
    for (name, block) in sections.into_iter().flatten() {
        let Value::Object(block) = block else {
            continue;
        };
        if platform_of(&name).is_none() {
            continue;
        }
        let merged = slot(platforms, &name);
        let mut extra = object(merged.get(EXTRA).cloned().unwrap_or_default());
        extra.extend(object(block.get(EXTRA).cloned().unwrap_or_default()));
        if block.contains_key("enabled") {
            extra.insert(EXPLICIT.to_owned(), true.into());
        }
        merged.extend(block);
        if !extra.is_empty() {
            merged.insert(EXTRA.to_owned(), extra.into());
        }
    }
}

/// The platform of a block, if this file needs it. A block can also have the name of the plugin.
fn platform_of(name: &str) -> Option<&'static str> {
    match strip(name).to_lowercase().as_str() {
        TELEGRAM | "telegram-platform" => Some(TELEGRAM),
        RELAY => Some(RELAY),
        _ => None,
    }
}

/// The last block that names the platform.
fn block_of<'a>(base: &'a Map<String, Value>, platform: &str) -> Option<&'a Value> {
    let blocks = base.get("platforms")?.as_object()?.iter();
    let named =
        blocks.filter(|(name, block)| platform_of(name) == Some(platform) && block.is_object());
    named.map(|(_, block)| block).next_back()
}

/// `platform_section`: the block, and whether it stands at the top of the file.
pub(super) fn section<'a>(yaml: &'a Value, name: &str) -> Option<(&'a Map<String, Value>, bool)> {
    if let Some(root) = yaml[name].as_object() {
        return Some((root, true));
    }
    [&yaml["gateway"]["platforms"], &yaml["platforms"]]
        .into_iter()
        .find_map(|places| Some((places.get(name)?.as_object()?, false)))
}

/// `_apply_managed_extra`: a setting of the administrator wins, whatever place it has. Gives what the administrator set
/// for Telegram.
fn pin_managed(
    authored: &mut BTreeMap<String, Map<String, Value>>,
    managed: &Value,
    platforms: &mut Map<String, Value>,
) -> Map<String, Value> {
    let mut pins = Map::new();
    if !is_truthy_value(managed) {
        return pins;
    }
    let mut nested = Map::new();
    merge_sections(managed, &mut nested);
    for (name, extra) in authored {
        let root = object(managed.get(name).cloned().unwrap_or_default());
        let root_extra = object(root.get(EXTRA).cloned().unwrap_or_default());
        let nested = object(nested.get(name).cloned().unwrap_or_default());
        let ours = object(nested.get(EXTRA).cloned().unwrap_or_default());
        extra.retain(|key, _| {
            let is_pinned = [&root, &root_extra, &nested]
                .iter()
                .any(|place| place.contains_key(key));
            !is_pinned || ours.contains_key(key)
        });
        if ours.is_empty() {
            continue;
        }
        let ours = Value::Object(ours);
        overlay_map(extra, &ours);
        overlay_map(slot(slot(platforms, name), EXTRA), &ours);
        if name == TELEGRAM {
            let names = ours.as_object().into_iter().flatten().map(|(key, _)| key);
            let names = names.filter(|key| !TYPED_KEYS.contains(&key.as_str()));
            pins = names
                .filter_map(|key| Some((key.clone(), extra.get(key)?.clone())))
                .collect();
        }
    }
    pins
}

fn overlay_map(target: &mut Map<String, Value>, source: &Value) {
    let mut merged = Value::Object(std::mem::take(target));
    overlay(&mut merged, source);
    *target = object(merged);
}

/// `_authored_wins`: what the owner wrote under `platforms.<name>.extra` wins over the same setting in the block.
fn effective(
    authored: Option<&Map<String, Value>>,
    block: &Map<String, Value>,
    name: &str,
    is_root: bool,
    warned: &mut HashSet<(String, String)>,
) -> Map<String, Value> {
    let empty = Map::new();
    let authored = authored.unwrap_or(&empty);
    let place = if is_root {
        format!("the top-level '{name}:' block")
    } else {
        format!("platforms.{name}")
    };
    let mut over = |source: &Map<String, Value>| {
        let mut result = source.clone();
        for (key, value) in &mut result {
            let Some(ours) = authored.get(key) else {
                continue;
            };
            if ours != value && warned.insert((name.to_owned(), key.clone())) {
                warn!(target: LOG, "{key} set in both {place} and platforms.{name}.extra; platforms.{name}.extra took precedence");
            }
            value.clone_from(ours);
        }
        result
    };
    let mut result = over(block);
    if let Some(extra) = block.get(EXTRA).and_then(Value::as_object) {
        result.insert(EXTRA.to_owned(), over(extra).into());
        for key in extra
            .keys()
            .filter(|key| !TYPED_KEYS.contains(&key.as_str()))
        {
            if let Some(value) = authored.get(key) {
                result.insert(key.clone(), value.clone());
            }
        }
    }
    result
}

/// `bridge_platform_shared_keys` for one platform.
fn share_keys(
    yaml: &Value,
    name: &str,
    authored: Option<&Map<String, Value>>,
    dm_default: &Value,
    platforms: &mut Map<String, Value>,
    warned: &mut HashSet<(String, String)>,
) {
    let Some((block, is_root)) = section(yaml, name) else {
        return;
    };
    let ours = effective(authored, block, name, is_root, warned);
    let mut shared = Map::new();
    if is_root {
        let own = ours
            .iter()
            .filter(|(key, _)| !TYPED_KEYS.contains(&key.as_str()));
        shared.extend(own.map(|(key, value)| (key.clone(), value.clone())));
        shared.extend(object(ours.get(EXTRA).cloned().unwrap_or_default()));
    }
    for (key, value) in &ours {
        let value = match (key.as_str(), value) {
            (DM_BEHAVIOR, value) => UnauthorizedDm::parse(Some(value))
                .map_or_else(|| dm_default.clone(), |behavior| behavior.as_str().into()),
            ("notice_delivery", value) => {
                let way = choice(value).filter(|way| way == "private");
                way.unwrap_or_else(|| "public".to_owned()).into()
            }
            (known, value) if SHARED_KEYS.contains(&known) => value.clone(),
            _ => continue,
        };
        shared.insert(key.clone(), value);
    }
    let enabled = block.get("enabled").filter(|_| is_root);
    let places = block.get("channel_overrides");
    if shared.is_empty() && enabled.is_none() && places.is_none() {
        return;
    }
    let target = slot(platforms, name);
    if let Some(places) = places.and_then(Value::as_object) {
        let mut places = places.clone();
        places.retain(|_, settings| settings.is_object());
        target.insert("channel_overrides".to_owned(), places.into());
    }
    if let Some(enabled) = enabled {
        target.insert("enabled".to_owned(), enabled.clone());
        shared.insert(EXPLICIT.to_owned(), true.into());
    }
    slot(target, EXTRA).extend(shared);
}

/// The settings that `config.yaml` gives to the program as variables.
struct Bridge {
    variables: Variables,
    /// The names that this `config.yaml` has a setting for.
    seen: BTreeSet<&'static str>,
    /// A mistake is no proof that a missing setting left the file.
    has_mistake: bool,
}

impl Bridge {
    fn set(&mut self, name: &'static str, value: &Value) -> Result<(), SettingsError> {
        let text = match value {
            Value::Array(items) => items.iter().map(python_text).collect::<Vec<_>>().join(","),
            other => python_text(other),
        };
        self.set_text(name, text)
    }

    fn set_text(&mut self, name: &'static str, text: String) -> Result<(), SettingsError> {
        if text.contains('\0') {
            return Err(SettingsError::new("ValueError", "embedded null byte"));
        }
        self.seen.insert(name);
        self.variables.bridge(name, text);
        Ok(())
    }

    fn set_lower(&mut self, name: &'static str, value: &Value) -> Result<(), SettingsError> {
        self.set_text(name, python_text(value).to_lowercase())
    }

    /// The lists of people and groups that may use the bot.
    fn lists(
        &mut self,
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
                self.set(variable, list)?;
            }
        }
        Ok(())
    }

    /// `_apply_yaml_config` of the Telegram plugin. Gives the settings for `extra`.
    fn telegram(
        &mut self,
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
            self.set_lower("TELEGRAM_REQUIRE_MENTION", mention)?;
        }
        if let Some(patterns) = block.get("mention_patterns") {
            self.set_text("TELEGRAM_MENTION_PATTERNS", patterns.to_string())?;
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
                self.set_lower(variable, value)?;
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
                self.set(variable, value)?;
            }
        }
        if let Some(reactions) = block.get("reactions") {
            keep(&mut extra, "reactions", Some(reactions));
            self.set_lower("TELEGRAM_REACTIONS", reactions)?;
        }
        if let Some(proxy) = block.get("proxy_url") {
            let proxy = strip(&python_text(proxy)).to_owned();
            keep(&mut extra, "proxy_url", Some(&proxy.clone().into()));
            self.set_text("TELEGRAM_PROXY", proxy)?;
        }
        let mode = block
            .get("reply_to_mode")
            .or_else(|| inner.get("reply_to_mode"));
        match mode {
            None | Some(Value::Null) => {}
            // YAML reads a bare `off` as false.
            Some(Value::Bool(false)) => self.set_text(REPLY_MODE, "off".to_owned())?,
            Some(mode) => self.set_lower(REPLY_MODE, mode)?,
        }
        self.lists(block, inner)?;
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

    /// `bridge_core_env_settings`.
    fn whole_gateway(
        &mut self,
        yaml: &Value,
        platforms: &mut Map<String, Value>,
    ) -> Result<(), SettingsError> {
        let everyone = yaml.get("allow_all_users").filter(|value| !value.is_null());
        let everyone = everyone.or_else(|| yaml["gateway"].get("allow_all_users"));
        let is_open = everyone.is_some_and(|value| {
            ["true", "1", "yes"].contains(&python_text(value).to_lowercase().as_str())
        });
        self.variables.open_to_all(is_open);
        let Some(mention) = yaml.get("require_mention").filter(|value| !value.is_null()) else {
            return Ok(());
        };
        let has_own = match &yaml[TELEGRAM] {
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
        let block = platforms
            .entry(TELEGRAM)
            .or_insert_with(|| Map::new().into());
        let block = block.as_object_mut().ok_or_else(wrong)?;
        let extra = block.entry(EXTRA).or_insert_with(|| Map::new().into());
        let extra = extra.as_object_mut().ok_or_else(wrong)?;
        keep(extra, "require_mention", Some(mention));
        if !self.seen.contains("TELEGRAM_REQUIRE_MENTION") {
            self.set_lower("TELEGRAM_REQUIRE_MENTION", mention)?;
        }
        Ok(())
    }
}

/// The settings of a block that the typed ones do not show exactly.
fn as_written(block: &Map<String, Value>, status_text: Option<&Value>) -> Map<String, Value> {
    let written = [
        ("token", block.get("token").cloned()),
        ("api_key", block.get("api_key").cloned()),
        ("typing_status_text", status_text.cloned()),
        ("channel_overrides", Some(overrides_of(block))),
    ];
    let written = written.into_iter();
    written
        .map(|(name, value)| (name.to_owned(), value.unwrap_or_default()))
        .collect()
}

/// `ChannelOverride.from_dict` of each place.
fn overrides_of(block: &Map<String, Value>) -> Value {
    let places = block.get("channel_overrides").and_then(Value::as_object);
    let places = places.into_iter().flatten();
    let places = places.filter_map(|(place, settings)| {
        let settings = settings.as_object()?;
        let of = |name: &str| settings.get(name).cloned().unwrap_or_default();
        let idle = match of("idle_compact_after_seconds") {
            Value::String(text) => python_int(&text),
            #[expect(
                clippy::cast_possible_truncation,
                reason = "no conversation waits for longer than an i128 of seconds"
            )]
            Value::Number(number) => number.as_i128().or_else(|| Some(number.as_f64()? as i128)),
            _ => None,
        };
        let settings = serde_json::json!([
            of("model"),
            of("provider"),
            of("system_prompt"),
            of("allow_silence"),
            idle.map(|idle| idle.max(0).to_string()),
        ]);
        Some((place.clone(), settings))
    });
    Value::Object(places.collect())
}

/// Adds a setting that is not there yet.
fn keep(extra: &mut Map<String, Value>, name: &str, value: Option<&Value>) {
    if let Some(value) = value {
        extra.entry(name).or_insert_with(|| value.clone());
    }
}

/// The mapping with this name. Another value makes room for it.
fn slot<'a>(target: &'a mut Map<String, Value>, name: &str) -> &'a mut Map<String, Value> {
    let place = target.entry(name).or_insert(Value::Null);
    if !place.is_object() {
        *place = Map::new().into();
    }
    match place {
        Value::Object(map) => map,
        _ => unreachable!("the line above made a mapping"),
    }
}

pub(super) fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

/// The text of a setting that has a few possible values.
fn choice(value: &Value) -> Option<String> {
    Some(strip(value.as_str()?).to_lowercase())
}

pub(super) fn truth_token(text: &str) -> Option<bool> {
    match strip(text).to_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

/// `_gateway_bool`.
fn flag(value: Option<&Value>, default: bool) -> bool {
    match value {
        None | Some(Value::Null) => default,
        Some(Value::String(text)) => truth_token(text).unwrap_or(default),
        Some(value) => is_truthy_value(value),
    }
}

fn known_mode(mode: &str) -> Option<&'static str> {
    ["off", "first", "all"]
        .into_iter()
        .find(|known| *known == mode)
}

/// `_reply_to_mode_choice`.
fn reply_mode(value: &Value) -> Option<&'static str> {
    let mode = match value {
        Value::Null => return None,
        Value::Bool(false) => Some("off"),
        value => choice(value).and_then(|mode| known_mode(&mode)),
    };
    if mode.is_none() {
        let shown = value.as_str().map_or_else(|| python_text(value), str_repr);
        warn!(target: LOG, "Ignoring invalid reply_to_mode {shown} (expected one of: off, first, all); using 'first'");
    }
    mode
}

/// The opposite of `has_usable_secret`: a text that stands for a token in an example.
pub(super) fn is_placeholder(token: &str) -> bool {
    let token = strip(token);
    let lower = token.to_lowercase();
    let is_crossed = |text: &str| !text.is_empty() && text.chars().all(|sign| sign == 'x');
    let known = [
        "*",
        "**",
        "***",
        "changeme",
        "your_api_key",
        "your_api_key_here",
        "your-api-key",
        "placeholder",
        "example",
        "dummy",
        "null",
        "none",
    ];
    token.chars().count() < 4
        || known.contains(&lower.as_str())
        || (lower.starts_with("your_") && lower.ends_with("_here"))
        || ["sk-", "ghp_", "hf_"]
            .iter()
            .any(|start| lower.strip_prefix(start).is_some_and(is_crossed))
        || is_crossed(&lower.replace([' ', '-', '_'], ""))
}
