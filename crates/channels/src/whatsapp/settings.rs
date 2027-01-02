//! Settings of one profile. The bridge and the adapter use different precedence for the reply prefix.
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use fancy_regex::Regex;
use serde_json::{Map, Value};
use tracing::warn;

use super::{LOG, WhatsAppPeople, session};
use crate::{ConnectError, Platform, platform_lock::PlatformLock, python};

pub(super) const PREFIX: &str = "❖ *ferrmes*\n────────────\n";
const BASE_LOG: &str = "gateway.platforms.base";
const DEFAULT_LIMIT: usize = 4096;
type Variables = dyn Fn(&str) -> Option<String> + Send + Sync;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Policy {
    Open,
    Pairing,
    AllowList,
    Disabled,
}

impl Policy {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Pairing => "pairing",
            Self::AllowList => "allowlist",
            Self::Disabled => "disabled",
        }
    }

    fn read(text: &str) -> Self {
        match text {
            "open" => Self::Open,
            "pairing" => Self::Pairing,
            "allowlist" => Self::AllowList,
            _ => Self::Disabled,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    SelfChat,
    Bot,
}

#[derive(Clone)]
pub(super) struct Access {
    pub(super) policy: Policy,
    pub(super) ids: BTreeSet<String>,
}

#[derive(Clone)]
pub(super) struct SettingsSource {
    pub(super) group_per_user: bool,
    pub(super) read: Arc<Variables>,
    /// Only an env-seeded allowlist changes immediately on pairing/revocation.
    pub(super) live_dm: bool,
}

#[derive(Clone)]
pub(super) struct MentionRules {
    required: Option<bool>,
    pub(super) voice: bool,
    free_chats: BTreeSet<String>,
    pub(super) patterns: Vec<Regex>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Delays {
    pub(super) text: Duration,
    pub(super) split: Duration,
    pub(super) chunks: Duration,
    pub(super) send_timeout: Duration,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PortSource {
    Explicit,
    Profile,
}

/// Who may write to the bot, as its own settings say it. The gateway asks for the same rules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhatsAppRules {
    /// `dm_policy`: `open`, `allowlist`, `disabled` or `pairing`. Each other word lets nobody in.
    pub direct: String,
    /// `group_policy`.
    pub groups: String,
    /// The people of `allowlist` in direct messages.
    pub people: BTreeSet<String>,
    /// The variable that has the list, so an approval or its end counts at once. `None`: the list is in `extra`, or there
    /// is none.
    list_variable: Option<&'static str>,
    account: Account,
}

/// The two ways to have an account of `WhatsApp`. Their lists do not have the same ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Account {
    Personal,
    Business,
}

const LISTS: [&str; 2] = ["allow_from", "allowFrom"];

impl WhatsAppRules {
    /// A variable wins over `extra` for a policy, and `extra` wins for a list.
    #[must_use]
    pub fn read(extra: &Map<String, Value>, variable: impl Fn(&str) -> Option<String>) -> Self {
        let policy = |key: &str, env: &str| {
            let is_set = |text: &String| !python::strip(text).is_empty();
            let set = extra.get(key).filter(|value| !value.is_null());
            let policy = variable(env)
                .filter(is_set)
                .or_else(|| set.map(python::json_str).filter(is_set));
            policy.map_or_else(
                || "pairing".to_owned(),
                |policy| python::strip(&policy).to_lowercase(),
            )
        };
        let (people, list_variable) =
            allow_list(extra, &LISTS, &["WHATSAPP_ALLOWED_USERS"], &variable);
        Self {
            direct: policy("dm_policy", "WHATSAPP_DM_POLICY"),
            groups: policy("group_policy", "WHATSAPP_GROUP_POLICY"),
            people,
            list_variable,
            account: Account::Personal,
        }
    }

    /// The rules of a business account. Its own variables win over those of a personal account, and `extra` wins over both
    /// (`WhatsAppCloudAdapter.__init__`).
    #[must_use]
    pub fn read_business(
        extra: &Map<String, Value>,
        variable: impl Fn(&str) -> Option<String>,
    ) -> Self {
        let (people, list_variable) = allow_list(
            extra,
            &LISTS,
            &["WHATSAPP_CLOUD_ALLOW_FROM", "WHATSAPP_CLOUD_ALLOWED_USERS"],
            &variable,
        );
        let is_open =
            people.is_empty() || lets_all_in(&variable, &["WHATSAPP_CLOUD_ALLOW_ALL_USERS"]);
        let policy = |key: &str, variables: [&str; 2], usual: &str| {
            let set = extra.get(key).filter(|value| python::truth(value));
            let policy = set.map(python::json_str).or_else(|| {
                let mut texts = variables.into_iter().filter_map(&variable);
                texts.find(|text| !text.is_empty())
            });
            python::strip(policy.as_deref().unwrap_or(usual)).to_lowercase()
        };
        Self {
            direct: policy(
                "dm_policy",
                ["WHATSAPP_CLOUD_DM_POLICY", "WHATSAPP_DM_POLICY"],
                if is_open { "open" } else { "allowlist" },
            ),
            groups: policy(
                "group_policy",
                ["WHATSAPP_CLOUD_GROUP_POLICY", "WHATSAPP_GROUP_POLICY"],
                "open",
            ),
            people,
            list_variable,
            account: Account::Business,
        }
    }

    /// Whether the list names the person. This reads the files of a session, so call it where a thread may block.
    #[must_use]
    pub fn name(&self, people: &WhatsAppPeople, id: &str) -> bool {
        match self.account {
            Account::Personal => people.are_in(&self.people, id),
            Account::Business => people.are_in_business(&self.people, id),
        }
    }

    /// The same rules with the list that the variable has now, if the list came from there (`_live_dm_allow_from`).
    #[must_use]
    pub fn with_list_of_now(&self, variable: impl Fn(&str) -> Option<String>) -> Self {
        let mut now = self.clone();
        if let Some(name) = self.list_variable {
            now.people = variable(name).map_or_default(|ids| list(&Value::String(ids)));
        }
        now
    }
}

fn access(
    extra: &Map<String, Value>,
    variable: &impl Fn(&str) -> Option<String>,
) -> (Access, Access, bool) {
    let rules = WhatsAppRules::read(extra, variable);
    let (groups, _) = allow_list(
        extra,
        &["group_allow_from", "groupAllowFrom"],
        &["WHATSAPP_GROUP_ALLOW_FROM", "WHATSAPP_GROUP_ALLOWED_USERS"],
        variable,
    );
    let direct = Access {
        policy: Policy::read(&rules.direct),
        ids: rules.people,
    };
    let groups = Access {
        policy: Policy::read(&rules.groups),
        ids: groups,
    };
    (direct, groups, rules.list_variable.is_some())
}

/// The wake words of an account. Mistakes in them go to the log.
pub(crate) fn mention_patterns(
    platform: Platform,
    extra: &Map<String, Value>,
    variable: impl Fn(&str) -> Option<String>,
) -> Vec<Regex> {
    let configured = extra.get("mention_patterns").filter(|v| !v.is_null());
    let env = if configured.is_none() {
        variable("WHATSAPP_MENTION_PATTERNS")
            .as_deref()
            .and_then(crate::mentions::environment)
    } else {
        None
    };
    crate::mentions::Adapter::WhatsApp(platform).compile(configured.or(env.as_ref()))
}

fn mention_rules(extra: &Map<String, Value>, variable: &Variables) -> MentionRules {
    MentionRules {
        required: extra
            .get("require_mention")
            .filter(|v| !v.is_null())
            .map(enabled),
        voice: extra.get("voice_mention_patterns").is_some_and(enabled),
        free_chats: extra.get("free_response_chats").map_or_default(list),
        patterns: mention_patterns(Platform::WhatsApp, extra, variable),
    }
}

impl WhatsAppSettings {
    /// Hermes compiles the patterns once, but reads these profile options on
    /// each incoming message. Their environment precedence differs.
    pub(super) fn require_mention(&self) -> bool {
        self.mentions.required.unwrap_or_else(|| {
            (self.source.read)("WHATSAPP_REQUIRE_MENTION")
                .as_deref()
                .is_some_and(truthy)
        })
    }

    pub(super) fn free_response(&self, chat: &str) -> bool {
        match (self.source.read)("WHATSAPP_FREE_RESPONSE_CHATS") {
            Some(text) if !python::strip(&text).is_empty() => {
                list(&Value::String(text)).contains(chat)
            }
            _ => self.mentions.free_chats.contains(chat),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProfileRole {
    Launch,
    Secondary,
}

/// Shared settings of the `WhatsApp` adapter and its local HTTP interface.
#[derive(Clone)]
pub struct WhatsAppSettings {
    pub(super) bots: Vec<String>,
    pub(super) home: PathBuf,
    pub(super) session: PathBuf,
    pub(super) port: u16,
    pub(super) port_error: Option<String>,
    pub(super) lock: PlatformLock,
    pub(super) port_source: PortSource,
    role: ProfileRole,
    pub(super) version: Option<(String, [u32; 3])>,
    raw_mode: Option<String>,
    raw_prefix: Option<String>,
    pub(super) mode: Mode,
    pub(super) source: SettingsSource,
    pub(super) direct: Access,
    pub(super) groups: Access,
    pub(super) mentions: MentionRules,
    pub(super) debug: bool,
    pub(super) forward_owner: bool,
    pub(super) receipts: bool,
    pub(super) adapter_prefix: String,
    pub(super) bridge_prefix: String,
    pub(super) max_units: usize,
    pub(super) delays: Delays,
}

impl WhatsAppSettings {
    /// Read an individual profile's `platforms.whatsapp.extra` and scoped variables.
    /// The reader is retained to observe changes in DM authorization after pairing.
    /// This call consults the profile's session and port files. Call outside the async executor.
    ///
    /// # Errors
    ///
    /// Returns the adapter's fatal error if an operator pinned an invalid `WhatsApp` build or the
    /// session path cannot be resolved.
    pub fn read(
        home: PathBuf,
        extra: &Map<String, Value>,
        variable: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) -> Result<Self, ConnectError> {
        let raw_mode = Some(variable("WHATSAPP_MODE").unwrap_or_else(|| "self-chat".into()))
            .filter(|s| !s.is_empty());
        let mode = match raw_mode.as_deref() {
            Some("bot") => Mode::Bot,
            _ => Mode::SelfChat,
        };
        let prefix = extra.get("reply_prefix").and_then(Value::as_str);
        let env_prefix = variable("WHATSAPP_REPLY_PREFIX");
        let bridge_prefix = env_prefix.as_deref().filter(|s| !s.is_empty()).or(prefix);
        let adapter_prefix = match mode {
            Mode::SelfChat => prefix.or(env_prefix.as_deref()).unwrap_or(PREFIX),
            Mode::Bot => "",
        };
        let (direct, groups, live_dm) = access(extra, &variable);
        let mentions = mention_rules(extra, &variable);
        let session = session::directory(
            &home,
            extra.get("session_path").and_then(Value::as_str),
            variable("HOME").as_deref(),
        )?;
        let (port, port_error) = match session::standalone_port(&home, extra.get("bridge_port")) {
            Ok(port) => (port, None),
            Err(error) => {
                warn!(target: LOG, "[whatsapp] {error}; using port 3000");
                (3000, Some(error))
            }
        };
        let version = configured_version(extra)?;
        let text = delay(extra, "text_batch_delay_seconds", 0.3, 0.0, 2.0);
        let split = delay(
            extra,
            "text_batch_split_delay_seconds",
            1.0,
            text.as_secs_f64(),
            4.0,
        );
        let milliseconds = |name, default| {
            let ms = variable(name)
                .as_deref()
                .filter(|v| !v.is_empty())
                .map_or(default, |s| number(s).unwrap_or(0));
            Duration::from_millis(ms)
        };
        let max_units = variable("WHATSAPP_MAX_MESSAGE_LENGTH")
            .as_deref()
            .filter(|s| !s.is_empty())
            .map_or(DEFAULT_LIMIT, |s| {
                number(s).and_then(|n| usize::try_from(n).ok()).unwrap_or(0)
            });
        Ok(Self {
            bots: crate::event::bot_users(
                extra.get("bot_users").unwrap_or(&serde_json::Value::Null),
            ),
            home,
            session,
            port,
            port_error,
            lock: PlatformLock::read(&variable),
            port_source: if extra.get("bridge_port").is_some_and(|x| !x.is_null()) {
                PortSource::Explicit
            } else {
                PortSource::Profile
            },
            role: ProfileRole::Launch,
            version,
            mode,
            direct,
            groups,
            mentions,
            debug: variable("WHATSAPP_DEBUG").as_deref().is_some_and(truthy),
            forward_owner: variable("WHATSAPP_FORWARD_OWNER_MESSAGES")
                .as_deref()
                .is_some_and(truthy),
            receipts: extra
                .get("send_read_receipts")
                .is_some_and(|v| truthy(python::strip(&python::json_str(v)))),
            adapter_prefix: adapter_prefix.replace("\\n", "\n"),
            raw_mode,
            raw_prefix: bridge_prefix.map(str::to_owned),
            bridge_prefix: bridge_prefix.unwrap_or(PREFIX).replace("\\n", "\n"),
            max_units,
            delays: Delays {
                text,
                split,
                chunks: milliseconds("WHATSAPP_CHUNK_DELAY_MS", 300),
                send_timeout: milliseconds("WHATSAPP_SEND_TIMEOUT_MS", 60_000),
            },
            source: SettingsSource {
                group_per_user: extra.get("group_sessions_per_user").is_none_or(enabled),
                read: Arc::new(variable),
                live_dm,
            },
        })
    }

    /// Use the persisted port of a multiplexed profile, allocating a free one on its first start.
    #[must_use]
    pub fn secondary(mut self) -> Self {
        self.role = ProfileRole::Secondary;
        self
    }

    pub(super) fn is_secondary(&self) -> bool {
        self.role == ProfileRole::Secondary
    }

    /// The session folder, also used by the dashboard.
    #[must_use]
    pub fn session_path(&self) -> &Path {
        &self.session
    }

    pub(super) fn chunk_limit(&self) -> usize {
        DEFAULT_LIMIT
            .saturating_sub(self.adapter_prefix.chars().count())
            .max(1024)
    }
}

fn number(text: &str) -> Option<u64> {
    // The bridge reads a decimal prefix with JavaScript parseInt.
    let text = text.trim_start().trim_start_matches('+');
    text[..text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len())]
        .parse()
        .ok()
}

fn delay(extra: &Map<String, Value>, name: &str, fallback: f64, low: f64, high: f64) -> Duration {
    let parsed = extra
        .get(name)
        .and_then(|v| match v {
            Value::Bool(b) => Some(f64::from(*b)),
            Value::String(s) => s.trim().parse().ok(),
            _ => v.as_f64(),
        })
        .filter(|v| v.is_finite() && *v >= 0.)
        .unwrap_or(fallback)
        .max(low);
    if parsed > high {
        warn!(target: BASE_LOG, "{name}={parsed:?} exceeds the {high:?} ceiling; clamped");
    }
    Duration::from_secs_f64(parsed.min(high))
}

fn truthy(text: &str) -> bool {
    matches!(
        text.to_ascii_lowercase().as_str(),
        "true" | "1" | "yes" | "on"
    )
}

fn enabled(value: &Value) -> bool {
    match value {
        Value::Bool(b) => *b,
        Value::String(s) => truthy(s),
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
        Value::Null => false,
    }
}

/// Read an allow list from a configuration value or the environment.
#[must_use]
pub fn list(value: &Value) -> BTreeSet<String> {
    if value.is_null() {
        return BTreeSet::new();
    }
    if let Value::String(text) = value
        && let Ok(Value::Array(values)) = serde_json::from_str(text)
    {
        return list(&Value::Array(values));
    }
    let entries: Vec<_> = match value {
        Value::Array(values) => values.iter().map(python::json_str).collect(),
        _ => python::json_str(value)
            .split(',')
            .map(str::to_owned)
            .collect(),
    };
    entries
        .iter()
        .map(|s| python::strip(s))
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The list, and the variable that it came from.
fn allow_list(
    extra: &Map<String, Value>,
    keys: &[&str],
    env: &[&'static str],
    read: &impl Fn(&str) -> Option<String>,
) -> (BTreeSet<String>, Option<&'static str>) {
    if let Some(config) = keys.iter().find_map(|key| extra.get(*key)) {
        return (list(config), None);
    }
    let value = env
        .iter()
        .filter_map(|name| Some((*name, read(name)?)))
        .find(|(_, text)| !text.is_empty());
    value.map_or_default(|(name, text)| (list(&Value::String(text)), Some(name)))
}

/// Whether one of these variables lets everybody write (`_open_dm_opted_in`).
pub(crate) fn lets_all_in(read: impl Fn(&str) -> Option<String>, variables: &[&str]) -> bool {
    variables.iter().any(|name| {
        read(name).is_some_and(|text| {
            matches!(
                python::strip(&text).to_ascii_lowercase().as_str(),
                "true" | "1" | "yes"
            )
        })
    })
}

pub(super) fn configured_version(
    extra: &Map<String, Value>,
) -> Result<Option<(String, [u32; 3])>, ConnectError> {
    web_version(extra.get("web_version").unwrap_or(&Value::Null)).map_err(|text| {
        warn!(target: LOG, "[Whatsapp] {text}");
        ConnectError::Fatal {
            code: "whatsapp_web_version_invalid",
            text,
            is_retryable: false,
        }
    })
}

/// Hermes keeps any leading zeroes until the bridge parses the three integers.
pub(super) fn web_version(value: &Value) -> Result<Option<(String, [u32; 3])>, String> {
    let text = match value {
        Value::Null => return Ok(None),
        Value::Array(parts) if parts.iter().all(|x| x.is_i64() || x.is_u64()) => parts
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("."),
        _ => python::strip(&python::json_str(value)).to_owned(),
    };
    if text.is_empty() {
        return Ok(None);
    }
    let version: Option<Vec<u32>> = text
        .split('.')
        .map(|s| {
            if s.bytes().all(|b| b.is_ascii_digit()) {
                s.parse().ok()
            } else {
                None
            }
        })
        .collect();
    let Some(parts) = version.and_then(|v| v.try_into().ok()) else {
        return Err(format!(
            "whatsapp.web_version must be three dot-separated numbers such as 2.3000.1023456789; got {}. \
             Fix it in config.yaml, or remove it to use automatic version resolution.",
            python::str_repr(&text)
        ));
    };
    Ok(Some((text, parts)))
}

impl WhatsAppSettings {
    /// Compare all settings that the bridge reads at startup.
    pub(super) fn fingerprint(&self) -> std::io::Result<String> {
        use crate::{FileCache, FileKind};
        let cache = FileCache::new(self.home.clone(), None, None);
        let paths = [
            cache.folder(FileKind::Image)?,
            cache.folder(FileKind::Audio)?,
            cache.folder(FileKind::Document)?,
        ];
        Ok(self.bridge_identity(paths.each_ref().map(|p| p.to_string_lossy().into_owned())))
    }

    pub(super) fn bridge_identity(&self, folders: [String; 3]) -> String {
        use sha2::{Digest, Sha256};
        const PASSTHROUGH: [&str; 13] = [
            "WHATSAPP_ALLOWED_USERS",
            "WHATSAPP_ALLOW_FROM",
            "WHATSAPP_DM_POLICY",
            "WHATSAPP_GROUP_POLICY",
            "WHATSAPP_GROUP_ALLOWED_USERS",
            "WHATSAPP_GROUP_ALLOW_FROM",
            "WHATSAPP_REQUIRE_MENTION",
            "WHATSAPP_MENTION_PATTERNS",
            "WHATSAPP_FREE_RESPONSE_CHATS",
            "WHATSAPP_DEBUG",
            "WHATSAPP_FORWARD_OWNER_MESSAGES",
            "WHATSAPP_MAX_MESSAGE_LENGTH",
            "WHATSAPP_CHUNK_DELAY_MS",
        ];
        let mut hash = Sha256::new();
        hash.update(b"package.json\0");
        hash.update("1b7a937d2ce17689");
        hash.update(b"\0");
        let mut add = |key: &str, value: Option<String>| {
            hash.update(key);
            if let Some(value) = value {
                hash.update(b"\x01");
                hash.update(value);
            } else {
                hash.update(b"\x00");
            }
            hash.update(b"\x00");
        };
        let ids = |access: &Access| {
            (!access.ids.is_empty())
                .then(|| access.ids.iter().cloned().collect::<Vec<_>>().join(","))
        };
        for key in PASSTHROUGH.into_iter().chain(["WHATSAPP_SEND_TIMEOUT_MS"]) {
            let value = match key {
                "WHATSAPP_ALLOWED_USERS" => ids(&self.direct),
                "WHATSAPP_GROUP_ALLOWED_USERS" => ids(&self.groups),
                "WHATSAPP_DM_POLICY" => Some(self.direct.policy.as_str().into()),
                "WHATSAPP_GROUP_POLICY" => Some(self.groups.policy.as_str().into()),
                _ => (self.source.read)(key).filter(|s| !s.is_empty()),
            };
            add(key, value);
        }
        add("WHATSAPP_MODE", self.raw_mode.clone());
        add("WHATSAPP_REPLY_PREFIX", self.raw_prefix.clone());
        add(
            "WHATSAPP_SEND_READ_RECEIPTS",
            Some(self.receipts.to_string()),
        );
        add(
            "WHATSAPP_WEB_VERSION",
            self.version.as_ref().map(|(text, _)| text.clone()),
        );
        for (name, folder) in ["IMAGE", "AUDIO", "DOCUMENT"].into_iter().zip(folders) {
            add(&format!("HERMES_{name}_CACHE_DIR"), Some(folder));
        }
        base16ct::lower::encode_string(&hash.finalize()[..8])
    }
}
