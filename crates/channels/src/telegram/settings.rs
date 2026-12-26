//! Read all configuration from the profile. Bot tokens, webhook secrets and
//! proxy credentials never appear in a derived Debug representation.

use std::collections::{BTreeSet, HashMap};
use std::net::Ipv4Addr;
use std::time::Duration;

use fancy_regex::Regex;
use serde_json::Value;

use crate::AutoSkill;
use crate::httpx::Timeouts;
use crate::platform_lock::PlatformLock;
use crate::python::{json_str, strip};
pub(super) const MEDIA_WRITE_TIMEOUT: Duration = Duration::from_secs(60);

/// Options used by one Telegram adapter, including its own profile credentials.
#[derive(Clone)]
pub struct TelegramSettings {
    pub(super) token: String,
    pub(super) lock: PlatformLock,
    pub(super) webhook: Option<Webhook>,
    pub(super) network: Network,
    pub(super) gates: Gates,
    gate_env: HashMap<String, String>,
    pub(super) batching: Batching,
    pub(super) max_concurrent_updates: usize,
    pub(super) output: Output,
    drop_cold: bool,
    pub(super) reactions: bool,
    pub(super) menu_limit: usize,
    pub(super) direct: Vec<super::topics::Chat>,
    pub(super) groups: Vec<super::topics::Chat>,
    pub(super) indicator: super::status::Indicator,
}

#[derive(Clone)]
pub(super) struct Webhook {
    pub url: String,
    pub secret: String,
    pub host: String,
    pub port: i32,
}

#[derive(Clone)]
pub(super) struct Network {
    pub base: Option<Base>,
    pub local_mode: bool,
    pub local_root: Option<std::path::PathBuf>,
    pub proxy: Option<String>,
    pub pool_size: usize,
    pub max_idle: usize,
    pub keep_alive: Duration,
    pub timeouts: Timeouts,
    pub classic_key_exchange: bool,
    pub fallback_ips: Vec<Ipv4Addr>,
    pub discovery_timeout: Option<Duration>,
    pub init_timeout: Duration,
}

#[derive(Clone)]
pub(super) struct Base {
    pub api: String,
    pub file: String,
}

#[derive(Clone, Copy)]
pub(super) struct Batching {
    pub text: Duration,
    pub split: Duration,
    pub media: Duration,
    pub album: Duration,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ReplyMode {
    First,
    Off,
    All,
}

#[derive(Clone)]
pub(super) struct Output {
    pub profile: Option<String>,
    pub reply_mode: ReplyMode,
    pub anchor: bool,
    pub disable_previews: bool,
    pub notify_all: Option<bool>,
    pub typing_cooldown: Option<Duration>,
    pub retrigger: Duration,
    pub rich: Rich,
}

#[derive(Clone, Copy)]
pub(super) struct Rich {
    pub enabled: bool,
    pub allow_cjk: bool,
    pub drafts: Drafts,
}

#[derive(Clone)]
pub(super) struct Gates {
    pub groups: Groups,
    pub senders: Senders,
    pub allowed_chats: BTreeSet<String>,
    pub ignored_threads: BTreeSet<i64>,
    pub allowed_topics: BTreeSet<String>,
    pub free_chats: BTreeSet<String>,
    pub free_topics: BTreeSet<String>,
    pub patterns: Vec<Regex>,
    pub voice_mentions: bool,
    pub command_lobbies: BTreeSet<String>,
    pub topics: HashMap<(String, String), Topic>,
    pub prompts: HashMap<String, String>,
}

#[derive(Clone)]
pub(super) struct Groups {
    pub require_mention: bool,
    pub exclusive: bool,
    pub bots_require_mention: bool,
    pub unlisted: Unlisted,
    pub unmentioned: Unmentioned,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Unlisted {
    Reject,
    Guest,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Unmentioned {
    Ignore,
    Observe,
}

#[derive(Clone)]
pub(super) struct Senders {
    pub users: Option<BTreeSet<String>>,
    pub group_users: Option<BTreeSet<String>>,
    pub profile_users: BTreeSet<String>,
    pub profile_groups: BTreeSet<String>,
    pub configured: bool,
    pub allow_bots: bool,

    pub pass_private: bool,
    pub callback_allow_all: bool,
}

struct Profile<'a> {
    variable: &'a dyn Fn(&str) -> Option<String>,
    extra: &'a dyn Fn(&str) -> Option<Value>,
}

type Version = Option<(std::time::SystemTime, u64)>;

pub(super) struct LiveGates {
    version: Version,
    failed: Option<Version>,
    gates: std::sync::Arc<Gates>,
}

impl LiveGates {
    fn version(meta: std::fs::Metadata) -> Version {
        Some((meta.modified().ok()?, meta.len()))
    }

    pub fn new(home: &std::path::Path, gates: &Gates) -> Self {
        Self {
            version: std::fs::metadata(home.join("config.yaml"))
                .ok()
                .and_then(Self::version),
            failed: None,
            gates: std::sync::Arc::new(gates.clone()),
        }
    }
}

impl super::Core {
    pub(super) async fn gates(&self) -> std::sync::Arc<Gates> {
        let mut live = self.live_gates.lock().await;
        let path = self.cache.home().join("config.yaml");
        let version = match tokio::fs::metadata(&path).await {
            Ok(meta) => LiveGates::version(meta),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => return live.gates.clone(),
        };
        if live.version != version {
            let result = tokio::task::spawn_blocking(move || {
                if version.is_none() {
                    return Ok(Value::Null);
                }
                super::topics::profile::parse(&std::fs::read_to_string(path)?)
            })
            .await;
            if let Ok(Ok(doc)) = result {
                let extra = |key: &str| {
                    doc["telegram"]
                        .get(key)
                        .or_else(|| doc["platforms"]["telegram"]["extra"].get(key))
                        .cloned()
                };
                let profile = Profile {
                    variable: &|name| self.settings.gate_env.get(name).cloned(),
                    extra: &extra,
                };
                let base = &self.settings.gates;
                let gates = std::sync::Arc::make_mut(&mut live.gates);
                let mut senders = profile.senders();
                senders.pass_private = base.senders.pass_private;
                senders.callback_allow_all = base.senders.callback_allow_all;
                senders.configured = base.senders.configured;
                if let Some(users) = &senders.users {
                    senders.profile_users.clone_from(users);
                }
                gates.senders = senders;
                gates.allowed_chats = profile.list("allowed_chats");
                gates.allowed_topics = profile.list("allowed_topics");
                live.version = version;
                live.failed = None;
            } else if live.failed != Some(version) {
                live.failed = Some(version);
                tracing::warn!(target:super::runtime::LOG,"[Telegram] config.yaml changed but cannot be loaded; keeping the current allowlists");
            }
        }
        live.gates.clone()
    }

    pub(super) async fn control_authorized(
        &self,
        user: &str,
        kind: crate::ChatKind,
        chat: &str,
    ) -> bool {
        let gates = self.gates().await;
        let senders = &gates.senders;
        self.gateway
            .is_sender_authorized(user, kind, chat)
            .unwrap_or_else(|| {
                if senders.profile_users.is_empty() {
                    senders.callback_allow_all
                } else {
                    senders.profile_users.contains("*") || senders.profile_users.contains(user)
                }
            })
    }
}

impl TelegramSettings {
    /// Reads scoped environment variables and `platforms.telegram.extra`.
    /// Preserve the profile's value types. A string such as `[12]` is one
    /// mention pattern, while a list of integers supplies no patterns.
    /// Pass `token` and `reply_to_mode`, if set at platform
    /// level, through `TELEGRAM_BOT_TOKEN` and `TELEGRAM_REPLY_TO_MODE`.
    #[must_use]
    pub fn read(
        variable: impl Fn(&str) -> Option<String>,
        extra: impl Fn(&str) -> Option<Value>,
    ) -> Self {
        let profile = Profile {
            variable: &variable,
            extra: &extra,
        };
        let webhook = profile.env("TELEGRAM_WEBHOOK_URL").map(|url| Webhook {
            url,
            host: profile
                .env("TELEGRAM_WEBHOOK_HOST")
                .or_else(|| profile.option("webhook_host"))
                .unwrap_or_default(),
            port: profile
                .env("TELEGRAM_WEBHOOK_PORT")
                .and_then(|value| value.parse().ok())
                .unwrap_or(8443),
            secret: profile.env("TELEGRAM_WEBHOOK_SECRET").unwrap_or_default(),
        });
        let direct = profile.topic_rows("dm_topics");
        let groups = profile.topic_rows("group_topics");
        Self {
            token: variable("TELEGRAM_BOT_TOKEN").unwrap_or_default(),
            lock: PlatformLock::read(&variable),
            webhook,
            network: profile.network(),
            gates: profile.gates(bindings(&groups, &direct)),
            gate_env: [
                ("allow_from", "TELEGRAM_ALLOWED_USERS"),
                ("group_allow_from", "TELEGRAM_GROUP_ALLOWED_USERS"),
                ("group_allowed_chats", "TELEGRAM_GROUP_ALLOWED_CHATS"),
                ("allowed_chats", "TELEGRAM_ALLOWED_CHATS"),
                ("allowed_topics", "TELEGRAM_ALLOWED_TOPICS"),
                ("allow_bots", "TELEGRAM_ALLOW_BOTS"),
            ]
            .into_iter()
            .filter(|(key, _)| profile.raw(key).is_none())
            .filter_map(|(_, var)| Some((var.to_owned(), profile.env(var)?)))
            .collect(),
            groups,
            direct,
            batching: profile.batching(),
            max_concurrent_updates: profile
                .option("max_concurrent_updates")
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|&value| value > 0)
                .unwrap_or(32)
                .min(tokio::sync::Semaphore::MAX_PERMITS),
            output: profile.output(),
            menu_limit: extra("command_menu")
                .and_then(|value| crate::python::as_integer(&value["max_commands"]))
                .and_then(|limit| usize::try_from(limit.clamp(1, 100)).ok())
                .unwrap_or(60),
            drop_cold: profile.flag("drop_pending_on_cold_boot", false),
            reactions: profile
                .scoped("reactions")
                .is_some_and(|s| !matches!(s.to_ascii_lowercase().as_str(), "false" | "0" | "no")),
            indicator: super::status::Indicator {
                enabled: profile.flag("status_indicator", false),
                online: profile
                    .raw("status_online")
                    .unwrap_or_else(|| "Online".to_owned()),
                offline: profile
                    .raw("status_offline")
                    .unwrap_or_else(|| "Offline".to_owned()),
            },
        }
    }

    /// Stamp the gateway profile that owns this adapter. A routed delivery
    /// can override it using `TelegramRoute::hermes_profile`.
    pub fn set_profile_name(&mut self, name: &str) {
        self.output.profile = (!name.is_empty()).then(|| name.to_owned());
    }

    pub(super) fn drop_pending(&self, is_reconnect: bool) -> bool {
        self.drop_cold && !is_reconnect
    }
}

fn bool_token(value: &str) -> Option<bool> {
    match strip(value).to_ascii_lowercase().as_str() {
        "true" | "yes" | "1" | "on" => Some(true),
        "false" | "no" | "0" | "off" => Some(false),
        _ => None,
    }
}

fn trimmed(value: Option<String>) -> Option<String> {
    value
        .map(|s| strip(&s).to_owned())
        .filter(|s| !s.is_empty())
}

fn parts(raw: &str) -> Vec<String> {
    let entries = serde_json::from_str::<Vec<Value>>(raw).map_or_else(
        |_| raw.split(',').map(str::to_owned).collect(),
        |items| items.iter().map(json_str).collect::<Vec<_>>(),
    );
    entries
        .into_iter()
        .filter_map(|s| trimmed(Some(s)))
        .collect()
}

fn number(value: Option<String>, default: f64) -> f64 {
    value
        .and_then(|s| s.parse().ok())
        .filter(|v: &f64| v.is_finite())
        .unwrap_or(default)
}

fn notification_mode(value: &str) -> bool {
    let mode = value.trim().to_ascii_lowercase();
    match mode.as_str() {
        "all" => true,
        "" | "important" => false,
        _ => {
            tracing::warn!(
                "Unknown telegram notifications mode '{mode}', defaulting to 'important' (valid: all, important)"
            );
            false
        }
    }
}
impl Output {
    pub fn resolve_notifications(&mut self, home: &std::path::Path) {
        self.notify_all.get_or_insert_with(|| {
            std::fs::read_to_string(home.join("config.yaml"))
                .ok()
                .and_then(|raw| serde_saphyr::from_str::<Value>(&raw).ok())
                .is_some_and(|config| {
                    notification_mode(
                        config["display"]["platforms"]["telegram"]["notifications"]
                            .as_str()
                            .unwrap_or_default(),
                    )
                })
        });
    }
}

fn duration(seconds: f64) -> Duration {
    Duration::try_from_secs_f64(seconds.max(0.0)).unwrap_or(Duration::MAX)
}

fn normalize(url: &str, suffix: &str) -> String {
    // PTB appends the bot token directly. Only add the Bot API path when
    // the operator supplied a bare server, preserving reverse proxy paths.
    match reqwest::Url::parse(url) {
        Ok(parsed) if matches!(parsed.path(), "" | "/") => {
            format!("{}{suffix}", url.trim_end_matches('/'))
        }
        _ => url.to_owned(),
    }
}

pub(super) fn fallback_ip(value: &str) -> Option<Ipv4Addr> {
    let raw = strip(value);
    let address = match raw.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => ip,
        Ok(_) => {
            tracing::warn!(target:super::network::LOG,"Ignoring non-IPv4 Telegram fallback IP: {raw}");
            return None;
        }
        Err(_) => {
            if !raw.is_empty() {
                tracing::warn!(target:super::network::LOG,"Ignoring invalid Telegram fallback IP: {}",crate::python::str_repr(raw));
            }
            return None;
        }
    };
    // Python 3.14's IPv4Address.is_private also covers the IANA special
    // purpose ranges, except for the PCP/TURN anycast addresses.
    if address.is_private()
        || address.is_loopback()
        || address.is_link_local()
        || address.is_documentation()
        || matches!(address.octets(),
            [0 | 240.., ..] | [198,18|19,..] | [192,0,0,0..=8|11..])
    {
        tracing::warn!(target:super::network::LOG,"Ignoring private/internal Telegram fallback IP: {raw}");
        None
    } else {
        Some(address)
    }
}

impl Profile<'_> {
    fn env(&self, name: &str) -> Option<String> {
        trimmed((self.variable)(name))
    }

    fn raw(&self, key: &str) -> Option<String> {
        match (self.extra)(key)? {
            Value::Null => None,
            Value::String(text) => Some(text),
            value => Some(value.to_string()),
        }
    }

    fn option(&self, key: &str) -> Option<String> {
        trimmed(self.raw(key))
    }

    fn scoped(&self, key: &str) -> Option<String> {
        self.env(&format!("TELEGRAM_{}", key.to_ascii_uppercase()))
            .or_else(|| self.option(key))
    }

    fn gate(&self, key: &str, default: bool) -> bool {
        self.scoped(key)
            .map_or(default, |s| bool_token(&s) == Some(true))
    }

    fn flag(&self, key: &str, default: bool) -> bool {
        self.option(key)
            .as_deref()
            .and_then(bool_token)
            .unwrap_or(default)
    }

    fn list(&self, key: &str) -> BTreeSet<String> {
        parts(&self.scoped(key).unwrap_or_default())
            .into_iter()
            .collect()
    }

    fn timing(&self, key: &str, default: f64, min: f64, max: f64) -> Duration {
        let parsed = number(self.option(key), default);
        let value = if parsed < 0. { default } else { parsed }.max(min);
        if value > max {
            tracing::warn!("{key}={value:?} exceeds the {max:?} ceiling; clamped");
        }
        duration(value.min(max))
    }

    fn output(&self) -> Output {
        let reply_mode = match self.env("TELEGRAM_REPLY_TO_MODE").as_deref() {
            Some("off") => ReplyMode::Off,
            Some("all") => ReplyMode::All,
            _ => ReplyMode::First,
        };
        Output {
            profile: None,
            reply_mode,
            anchor: self.flag("anchor_multipart_replies", true),
            disable_previews: self.flag("disable_link_previews", false),
            notify_all: self
                .env("HERMES_TELEGRAM_NOTIFICATIONS")
                .map(|s| notification_mode(&s)),
            typing_cooldown: self
                .flag("typing_indicator", true)
                .then(|| self.timing("typing_cooldown_seconds", 30., 1., 300.)),
            retrigger: self.timing("typing_retrigger_min_interval_seconds", 2., 0., 30.),
            rich: Rich {
                enabled: self.flag("rich_messages", false),
                allow_cjk: self.flag("allow_cjk_rich_messages", false),
                drafts: if self.flag("plain_drafts", false) {
                    Drafts::Plain
                } else if self.flag("rich_drafts", false) {
                    Drafts::Rich
                } else {
                    Drafts::Markdown
                },
            },
        }
    }

    fn network(&self) -> Network {
        let timeout = |name: &str, default: f64| {
            duration(number(
                self.env(&format!("HERMES_TELEGRAM_HTTP_{name}_TIMEOUT")),
                default,
            ))
        };
        let base = self.option("base_url").map(|api| {
            let file = self.option("base_file_url");
            Base {
                api: normalize(&api, "/bot"),
                file: normalize(file.as_deref().unwrap_or(&api), "/file/bot"),
            }
        });
        let fallback_ips = parts(&self.scoped("fallback_ips").unwrap_or_default())
            .iter()
            .filter_map(|v| fallback_ip(v))
            .collect();
        let disabled = self
            .env("HERMES_TELEGRAM_DISABLE_FALLBACK_IPS")
            .as_deref()
            .and_then(bool_token)
            == Some(true);
        Network {
            base,
            local_mode: self.flag("local_mode", false),
            local_root: self
                .option("local_bot_api_root")
                .map(std::path::PathBuf::from),
            proxy: self
                .env("TELEGRAM_PROXY")
                .or_else(|| self.option("proxy_url")),
            pool_size: self
                .env("HERMES_TELEGRAM_HTTP_POOL_SIZE")
                .and_then(|s| s.parse().ok())
                .unwrap_or(512),
            max_idle: self
                .env("HERMES_GATEWAY_HTTPX_MAX_KEEPALIVE")
                .and_then(|s| s.parse().ok())
                .unwrap_or(10),
            keep_alive: duration(
                self.env("HERMES_GATEWAY_HTTPX_KEEPALIVE_EXPIRY")
                    .and_then(|s| s.parse::<f64>().ok())
                    .filter(|v| v.is_finite() && *v > 0.)
                    .unwrap_or(2.),
            ),
            timeouts: Timeouts {
                pool: timeout("POOL", 8.),
                connect: timeout("CONNECT", 10.),
                read: timeout("READ", 20.),
                write: timeout("WRITE", 20.),
            },
            classic_key_exchange: self.flag("tls_classic_key_exchange", false),
            fallback_ips,
            discovery_timeout: (!disabled).then(|| {
                duration(number(
                    self.env("HERMES_TELEGRAM_FALLBACK_DISCOVERY_TIMEOUT"),
                    5.,
                ))
            }),
            init_timeout: duration(number(self.env("HERMES_TELEGRAM_INIT_TIMEOUT"), 30.)),
        }
    }

    fn batching(&self) -> Batching {
        let delay = |kind: &str, default| {
            number(
                self.env(&format!("HERMES_TELEGRAM_{kind}_BATCH_DELAY_SECONDS")),
                default,
            )
        };
        let text = delay("TEXT", 1.5).clamp(0.08, 2.);
        let split = number(
            self.env("HERMES_TELEGRAM_TEXT_BATCH_SPLIT_DELAY_SECONDS"),
            2.,
        )
        .clamp(text, 4.);
        Batching {
            text: duration(text),
            split: duration(split),
            media: duration(delay("MEDIA", 0.8)),
            album: self.timing("media_group_wait_seconds", 1.5, 0., 10.),
        }
    }

    fn gates(&self, topics: HashMap<(String, String), Topic>) -> Gates {
        let observe = self.gate(
            "observe_unmentioned_group_messages",
            self.flag("ingest_unmentioned_group_messages", false),
        );
        let groups = Groups {
            require_mention: self.gate("require_mention", false),
            exclusive: self.gate("exclusive_bot_mentions", true),
            bots_require_mention: self.gate("bots_require_mention", false),
            unlisted: if self.gate("guest_mode", false) {
                Unlisted::Guest
            } else {
                Unlisted::Reject
            },
            unmentioned: if observe {
                Unmentioned::Observe
            } else {
                Unmentioned::Ignore
            },
        };
        let command_lobbies = if self.flag("ignore_root_dm", false) {
            (self.extra)("dm_topics")
                .as_ref()
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|v| v.get("chat_id").map(json_str))
                .collect()
        } else {
            BTreeSet::new()
        };
        Gates {
            groups,
            command_lobbies,
            topics,
            prompts: (self.extra)("channel_prompts")
                .and_then(|value| serde_json::from_value(value).ok())
                .unwrap_or_default(),
            senders: self.senders(),
            allowed_chats: self.list("allowed_chats"),
            ignored_threads: self
                .list("ignored_threads")
                .into_iter()
                .filter_map(|id| id.parse().ok())
                .collect(),
            allowed_topics: self.list("allowed_topics"),
            free_chats: self.list("free_response_chats"),
            free_topics: self.list("free_response_topics"),
            patterns: self.mention_patterns(),
            voice_mentions: self.flag("voice_mention_patterns", false),
        }
    }

    fn mention_patterns(&self) -> Vec<Regex> {
        let patterns = (self.variable)("TELEGRAM_MENTION_PATTERNS")
            .as_deref()
            .and_then(crate::mentions::environment)
            .or_else(|| (self.extra)("mention_patterns"));
        crate::mentions::Adapter::Telegram.compile(patterns.as_ref())
    }

    fn senders(&self) -> Senders {
        let users = |name: &str| self.raw(name).map(|s| parts(&s).into_iter().collect());
        let configured = [
            "TELEGRAM_ALLOWED_USERS",
            "TELEGRAM_GROUP_ALLOWED_USERS",
            "TELEGRAM_GROUP_ALLOWED_CHATS",
            "TELEGRAM_ALLOW_ALL_USERS",
            "GATEWAY_ALLOWED_USERS",
            "GATEWAY_ALLOW_ALL_USERS",
        ]
        .iter()
        .any(|key| self.env(key).is_some());
        let profile_users = self
            .env("TELEGRAM_ALLOWED_USERS")
            .into_iter()
            .flat_map(|raw| parts(&raw))
            .collect();
        Senders {
            users: users("allow_from"),
            group_users: users("group_allow_from"),
            profile_users,
            profile_groups: self.list("group_allowed_chats"),
            configured,
            allow_bots: self
                .option("allow_bots")
                .or_else(|| self.env("TELEGRAM_ALLOW_BOTS"))
                .is_some_and(|m| matches!(m.to_lowercase().as_str(), "all" | "mentions")),
            callback_allow_all: self
                .env("GATEWAY_ALLOW_ALL_USERS")
                .is_some_and(|s| matches!(s.to_ascii_lowercase().as_str(), "1" | "true" | "yes")),
            pass_private: matches!(
                self.option("unauthorized_dm_behavior").as_deref(),
                Some("pair" | "decline")
            ),
        }
    }
}

#[derive(Clone)]
pub(super) struct Topic {
    pub name: Option<String>,
    pub skill: Option<AutoSkill>,
}

impl Profile<'_> {
    fn topic_rows(&self, key: &str) -> Vec<super::topics::Chat> {
        (self.extra)(key).map_or_else(Vec::new, |value| super::topics::Chat::parse(&value))
    }
}

pub(super) fn skill(entry: &Value) -> Option<AutoSkill> {
    match &entry["skill"] {
        Value::String(s) => Some(AutoSkill::One(s.clone())),
        Value::Array(parts) => Some(AutoSkill::Many(parts.iter().map(json_str).collect())),
        _ => None,
    }
}

fn bindings(
    groups: &[super::topics::Chat],
    direct: &[super::topics::Chat],
) -> HashMap<(String, String), Topic> {
    let mut bindings = HashMap::new();
    for row in groups.iter().chain(direct) {
        for entry in &row.topics {
            if let Some(id) = entry.get("thread_id").filter(|value| !value.is_null()) {
                bindings
                    .entry((row.id.clone(), json_str(id)))
                    .or_insert_with(|| Topic {
                        name: entry["name"].as_str().map(str::to_owned),
                        skill: skill(entry),
                    });
            }
        }
    }
    bindings
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Drafts {
    Markdown,
    Plain,
    Rich,
}

#[test]
fn hermes_negative_delays_and_profile_notifications() {
    let mut settings = TelegramSettings::read(
        |_| None,
        |k| k.ends_with("_seconds").then(|| Value::from(-1)),
    );
    assert_eq!(settings.batching.album, Duration::from_millis(1500));
    assert_eq!(
        settings.output.typing_cooldown,
        Some(Duration::from_secs(30))
    );
    assert_eq!(settings.output.retrigger, Duration::from_secs(2));
    let home = tempfile::tempdir().unwrap();
    std::fs::write(
        home.path().join("config.yaml"),
        "display:\n  platforms:\n    telegram:\n      notifications: all\n",
    )
    .unwrap();
    settings.output.resolve_notifications(home.path());
    assert_eq!(settings.output.notify_all, Some(true));
}
