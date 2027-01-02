//! Approval configuration, context, and timeout wording.
//!
//! Ported from Hermes Agent v1.0.8 `approval/context.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::path::Path;
use std::sync::{
    Arc, LazyLock,
    atomic::{AtomicBool, Ordering::Relaxed},
};

use ferrmes_redact::python::is_space;
use ferrmes_tools::{Interrupt, approval::HumanWaitClock};
use ferrmes_yaml::{Yaml, safe_load};
use tracing::warn;

use crate::re::Re;

/// Platform-safe timeout ceiling (~1 year, matching `agent.deadline.MAX_SAFE_TIMEOUT_S`).
pub const MAX_SAFE_TIMEOUT_S: u64 = 31_536_000;
pub const DEFAULT_APPROVAL_TIMEOUT_S: u64 = 300;
pub const DEFAULT_DENIAL_BREAKER_THRESHOLD: i64 = 3;

const UNATTENDED_APPROVAL_PLATFORMS: &[&str] = &["webhook", "msgraph_webhook", "api_server"];
const NOTIFIER_BLIND_APPROVAL_PLATFORMS: &[&str] = &["webhook", "msgraph_webhook"];

static DENY_KEY_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r#"(?<![\w-])["']?deny["']?\s*:"#));

/// `approvals.mode`: `manual`, `smart`, or `off`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalMode {
    Manual,
    Smart,
    Off,
}

impl ApprovalMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Smart => "smart",
            Self::Off => "off",
        }
    }

    #[must_use]
    pub const fn strictness_rank(self) -> u8 {
        match self {
            Self::Manual => 0,
            Self::Smart => 1,
            Self::Off => 2,
        }
    }

    /// Return the stricter of two approval modes (`manual` < `smart` < `off`).
    #[must_use]
    pub const fn stricter(self, other: Self) -> Self {
        if self.strictness_rank() <= other.strictness_rank() {
            self
        } else {
            other
        }
    }
}

/// Normalize a YAML value for `approvals.mode` (YAML 1.1 parses bare `off` as `Bool(false)`).
#[must_use]
pub fn normalize_approval_mode_yaml(value: &Yaml) -> ApprovalMode {
    match value {
        Yaml::Bool(false) => ApprovalMode::Off,
        Yaml::Text(s) => normalize_approval_mode_str(s),
        _ => ApprovalMode::Manual,
    }
}

/// Normalize a string value for `approvals.mode`; unknown values warn and fall back to `Manual`.
#[must_use]
pub fn normalize_approval_mode_str(mode: &str) -> ApprovalMode {
    match normal(mode).as_str() {
        "manual" | "" => ApprovalMode::Manual,
        "smart" => ApprovalMode::Smart,
        "off" => ApprovalMode::Off,
        other => {
            warn!(
                mode = other,
                "Unknown approvals.mode — defaulting to 'manual'. Valid values: manual, smart, off"
            );
            ApprovalMode::Manual
        }
    }
}

/// Binary mode for unattended contexts (`cron_mode`, `single_query_mode`, `unattended_mode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BinaryApprovalMode {
    #[default]
    Deny,
    Approve,
}

impl BinaryApprovalMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Deny => "deny",
            Self::Approve => "approve",
        }
    }
}

/// A bare `off` or `yes` is a boolean in YAML 1.1. Hermes reads its text (`False`, `True`), which allows nothing, so only
/// the quoted words approve.
#[must_use]
pub fn parse_binary_mode_yaml(value: &Yaml) -> BinaryApprovalMode {
    parse_binary_mode_str(&value.to_text())
}

#[must_use]
pub fn parse_binary_mode_str(mode: &str) -> BinaryApprovalMode {
    match normal(mode).as_str() {
        "approve" | "off" | "allow" | "yes" => BinaryApprovalMode::Approve,
        _ => BinaryApprovalMode::Deny,
    }
}

/// `text.strip().lower()`.
fn normal(text: &str) -> String {
    text.trim_matches(is_space).to_lowercase()
}

/// `not value`.
fn is_falsy(value: &Yaml) -> bool {
    match value {
        Yaml::Null | Yaml::Bool(false) => true,
        Yaml::Integer(digits) => digits == "0",
        Yaml::Float(number) => *number == 0.0,
        Yaml::Text(text) => text.is_empty(),
        Yaml::List(items) => items.is_empty(),
        Yaml::Map(pairs) => pairs.is_empty(),
        _ => false,
    }
}

/// The patterns that Python finds when it goes through `approvals.deny`, or nothing if it cannot: a text gives its
/// characters, and a map its keys.
fn deny_patterns(value: &Yaml) -> Option<Vec<String>> {
    let texts: Vec<String> = match value {
        value if is_falsy(value) => Vec::new(),
        Yaml::List(items) => items.iter().filter_map(plain_text).collect(),
        Yaml::Map(pairs) => pairs
            .iter()
            .filter_map(|(key, _)| plain_text(key))
            .collect(),
        Yaml::Text(text) => text.chars().map(String::from).collect(),
        _ => return None,
    };
    let stripped = texts.iter().map(|text| text.trim_matches(is_space));
    Some(
        stripped
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
            .collect(),
    )
}

fn plain_text(value: &Yaml) -> Option<String> {
    match value {
        Yaml::Text(text) => Some(text.clone()),
        _ => None,
    }
}

/// The ids in a list of people (`_coerce_id_list` in `gateway/slash_access.py`). A text holds them with commas between,
/// and any other value is one id.
#[must_use]
pub(crate) fn id_list(value: &Yaml) -> Vec<String> {
    let ids: Vec<String> = match value {
        Yaml::Null => Vec::new(),
        Yaml::List(items) => items.iter().map(Yaml::to_text).collect(),
        Yaml::Text(text) => text.split(',').map(str::to_owned).collect(),
        other => vec![other.to_text()],
    };
    let stripped = ids.iter().map(|id| id.trim_matches(is_space));
    stripped
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The way to ask about a command that `security.approval` in `config.yaml` names instead of the built-in one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovalTransport {
    pub name: String,
    /// `transport_fallback: builtin`: when this way fails, Hermes asks in the built-in one.
    pub falls_back: bool,
}

/// The transport that the value of `security.approval` selects, or nothing for the built-in one. Each value counts as
/// the name that its text gives, so a name that no plugin can have selects a transport that is not there.
///
/// Hermes: `_get_approval_transport_config` in `approval/context.py`.
fn selected_transport(section: &Yaml) -> Option<ApprovalTransport> {
    if is_falsy(section) {
        return None;
    }
    if !matches!(section, Yaml::Map(_)) {
        return Some(ApprovalTransport {
            name: "config-error".to_owned(),
            falls_back: false,
        });
    }
    let word = |key: &str| {
        let value = section.get(key).filter(|value| !is_falsy(value));
        value.map(|value| normal(&value.to_text()))
    };
    let name = word("transport").filter(|name| !name.is_empty() && name != "builtin")?;
    Some(ApprovalTransport {
        name,
        falls_back: word("transport_fallback").is_some_and(|fallback| fallback == "builtin"),
    })
}

/// Parsed approval policy from `config.yaml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovalConfig {
    pub mode: ApprovalMode,
    pub timeout_seconds: u64,
    pub cron_mode: BinaryApprovalMode,
    pub single_query_mode: BinaryApprovalMode,
    pub unattended_mode: BinaryApprovalMode,
    pub deny: Vec<String>,
    /// True when `config.yaml` could not be read/parsed and may have declared `approvals.deny` rules.
    pub deny_unverifiable: bool,
    pub smart_policy: String,
    pub denial_breaker_threshold: i64,
    pub approvers: Vec<String>,
    pub approvers_only: bool,
    pub command_allowlist: Vec<String>,
    pub redact_secrets: bool,
    /// Nothing is the built-in way to ask.
    pub transport: Option<ApprovalTransport>,
}

impl Default for ApprovalConfig {
    fn default() -> Self {
        Self {
            mode: ApprovalMode::Smart,
            timeout_seconds: DEFAULT_APPROVAL_TIMEOUT_S,
            cron_mode: BinaryApprovalMode::Deny,
            single_query_mode: BinaryApprovalMode::Deny,
            unattended_mode: BinaryApprovalMode::Deny,
            deny: Vec::new(),
            deny_unverifiable: false,
            smart_policy: String::new(),
            denial_breaker_threshold: DEFAULT_DENIAL_BREAKER_THRESHOLD,
            approvers: vec!["*".to_owned()],
            approvers_only: false,
            command_allowlist: Vec::new(),
            redact_secrets: true,
            transport: None,
        }
    }
}

/// Check raw `config.yaml` text after a parse failure to decide if `approvals.deny` rules may exist.
#[must_use]
pub fn raw_config_may_declare_deny(raw_text: &str) -> bool {
    raw_text.contains('\0') || DENY_KEY_RE.is_match(raw_text)
}

impl ApprovalConfig {
    /// Load `ApprovalConfig` from a `config.yaml` file on disk.
    ///
    /// Missing file returns clean defaults. An unreadable file, NUL bytes, YAML syntax error with
    /// a possible `deny:` key, or malformed `approvals` section sets `deny_unverifiable = true`
    /// so the deny floor fails closed. See [`Self::from_yaml_text`] for `expand`.
    #[must_use]
    pub fn load_from_file(path: &Path, expand: impl FnOnce(&Yaml) -> Yaml) -> Self {
        match std::fs::read(path) {
            Ok(bytes) => {
                if bytes.contains(&0) {
                    return Self {
                        deny_unverifiable: true,
                        ..Self::default()
                    };
                }
                let text = String::from_utf8_lossy(&bytes);
                let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
                Self::from_yaml_text(text, expand)
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(_) => Self {
                deny_unverifiable: true,
                ..Self::default()
            },
        }
    }

    /// Parse `ApprovalConfig` from YAML text (using Hermes's YAML 1.1 `ferrmes-yaml` loader). `expand` replaces each
    /// `${NAME}` in the texts, as Hermes does before it reads a setting: a deny rule can hold one.
    #[must_use]
    pub fn from_yaml_text(text: &str, expand: impl FnOnce(&Yaml) -> Yaml) -> Self {
        if text.contains('\0') {
            return Self {
                deny_unverifiable: true,
                ..Self::default()
            };
        }
        let Ok(root) = safe_load(text) else {
            return Self {
                deny_unverifiable: raw_config_may_declare_deny(text),
                ..Self::default()
            };
        };
        if matches!(root, Yaml::Null) {
            return Self::default();
        }
        if !matches!(root, Yaml::Map(_)) {
            return Self {
                deny_unverifiable: raw_config_may_declare_deny(text),
                ..Self::default()
            };
        }
        Self::from_yaml(&expand(&root))
    }

    /// Extract `ApprovalConfig` from an already-parsed root `Yaml` mapping whose `${NAME}` texts have their values.
    #[must_use]
    pub fn from_yaml(root: &Yaml) -> Self {
        let unreadable = Self {
            mode: ApprovalMode::Manual,
            deny_unverifiable: true,
            ..Self::default()
        };
        let mut cfg = Self::default();

        match root.get("security") {
            Some(section @ Yaml::Map(_)) => {
                if let Some(redact) = section.get("redact_secrets")
                    && !matches!(redact, Yaml::Null)
                {
                    let redact = redact.to_text().to_lowercase();
                    cfg.redact_secrets = matches!(redact.as_str(), "1" | "true" | "yes" | "on");
                }
                cfg.transport = section.get("approval").and_then(selected_transport);
            }
            // Hermes cannot load a file with such a section.
            Some(section) if !is_falsy(section) => {
                return Self {
                    transport: selected_transport(section),
                    ..unreadable
                };
            }
            _ => {}
        }

        if let Some(raw_allow) = root.get("command_allowlist") {
            cfg.command_allowlist = parse_command_allowlist_yaml(raw_allow);
        }

        let Some(approvals) = root.get("approvals") else {
            return cfg;
        };
        match approvals {
            Yaml::Null => return cfg,
            Yaml::Map(_) => {}
            // This value replaces the defaults, and Hermes takes `manual` when the mode is missing.
            falsy if is_falsy(falsy) => {
                cfg.mode = ApprovalMode::Manual;
                return cfg;
            }
            _ => {
                return Self {
                    command_allowlist: cfg.command_allowlist,
                    redact_secrets: cfg.redact_secrets,
                    ..unreadable
                };
            }
        }

        if let Some(mode_val) = approvals.get("mode") {
            cfg.mode = normalize_approval_mode_yaml(mode_val);
        }
        if let Some(timeout_val) = approvals.get("timeout")
            && let Some(raw_i) = timeout_val.to_integer()
        {
            let non_neg = u64::try_from(raw_i).unwrap_or(0);
            if non_neg > MAX_SAFE_TIMEOUT_S {
                warn!(
                    timeout = non_neg,
                    safe_cap = MAX_SAFE_TIMEOUT_S,
                    "approvals.timeout exceeds platform-safe maximum; clamping"
                );
                cfg.timeout_seconds = MAX_SAFE_TIMEOUT_S;
            } else {
                cfg.timeout_seconds = non_neg;
            }
        }
        if let Some(v) = approvals.get("cron_mode") {
            cfg.cron_mode = parse_binary_mode_yaml(v);
        }
        if let Some(v) = approvals.get("single_query_mode") {
            cfg.single_query_mode = parse_binary_mode_yaml(v);
        }
        if let Some(v) = approvals.get("unattended_mode") {
            cfg.unattended_mode = parse_binary_mode_yaml(v);
        }
        if let Some(value) = approvals.get("deny") {
            match deny_patterns(value) {
                Some(patterns) => cfg.deny = patterns,
                // Hermes raises an error here, and the command does not run.
                None => cfg.deny_unverifiable = true,
            }
        }
        if let Some(Yaml::Text(policy)) = approvals.get("smart_policy") {
            policy
                .trim_matches(is_space)
                .clone_into(&mut cfg.smart_policy);
        }
        if let Some(thresh_val) = approvals.get("denial_breaker_threshold")
            && let Some(n) = thresh_val.to_integer()
        {
            cfg.denial_breaker_threshold = n;
        }
        if let Some(value) = approvals.get("approvers")
            && !matches!(value, Yaml::Null)
        {
            cfg.approvers = id_list(value);
        }
        if let Some(Yaml::Bool(only)) = approvals.get("approvers_only") {
            cfg.approvers_only = *only;
        }

        cfg
    }
}

fn parse_command_allowlist_yaml(raw: &Yaml) -> Vec<String> {
    match raw {
        Yaml::Null => Vec::new(),
        Yaml::List(items) => {
            if items.iter().all(|i| matches!(i, Yaml::Text(_))) {
                items
                    .iter()
                    .filter_map(|i| match i {
                        Yaml::Text(s) => Some(s.clone()),
                        _ => None,
                    })
                    .collect()
            } else {
                warn!("Ignoring malformed command_allowlist; configure a list of strings.");
                Vec::new()
            }
        }
        Yaml::Text(legacy_str) => {
            if let Ok(Yaml::List(items)) = safe_load(legacy_str)
                && items.iter().all(|i| matches!(i, Yaml::Text(_)))
            {
                warn!(
                    "Recovered legacy string command_allowlist; re-save it as a list of strings."
                );
                return items
                    .into_iter()
                    .filter_map(|i| match i {
                        Yaml::Text(s) => Some(s),
                        _ => None,
                    })
                    .collect();
            }
            warn!("Ignoring malformed command_allowlist; configure a list of strings.");
            Vec::new()
        }
        _ => {
            warn!("Ignoring malformed command_allowlist; configure a list of strings.");
            Vec::new()
        }
    }
}

/// Origin of a gateway turn that Hermes started by itself with nobody known to be waiting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnattendedTurnOrigin {
    KanbanWake,
    ProcessNotification,
    DelegationResult,
}

impl UnattendedTurnOrigin {
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::KanbanWake => "a Kanban notification",
            Self::ProcessNotification => "a background process notification",
            Self::DelegationResult => "a background delegation's result",
        }
    }
}

/// Execution context for one approval decision (no hidden thread-locals required).
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "models every Hermes approval context predicate cleanly"
)]
pub struct ApprovalContext {
    pub session_key: String,
    pub platform: String,
    pub is_interactive_cli: bool,
    pub is_gateway_session: bool,
    pub exec_ask: bool,
    pub is_cron: bool,
    pub is_single_query: bool,
    pub hermes_launched_single_query: bool,
    pub unattended_turn_origin: Option<UnattendedTurnOrigin>,
    pub detached_fork_origin: Option<String>,
    pub machine_id: Option<String>,
    pub actor_id: String,
    pub actor_name: String,
    /// A text of a second person joined the turn, so nobody asked for all of it (`get_session_env` in
    /// `gateway/session_context.py`).
    pub has_many_actors: Arc<AtomicBool>,
    pub chat_type: String,
    pub api_turn_without_approver: Arc<AtomicBool>,
    /// `hermes_home_key()` when the turn runs in another profile than the one that Hermes started with
    /// (`get_hermes_home_override()`), for each route. That profile has its own permanent grants.
    pub profile_routed_home: Option<String>,
    pub room_approval_mode: Option<ApprovalMode>,
    /// `profile_routed()`: a helper agent runs as another profile. Its session grants are apart too.
    pub is_profile_routed: bool,
    pub unattended_turn_yolo: bool,
    /// The stop of the turn. It ends the wait for a person, and the action does not run.
    pub interrupt: Interrupt,
    /// Runs while a person has an open question, so that the deadline of a tool does not count this time.
    pub human_wait: Arc<HumanWaitClock>,
}

impl Default for ApprovalContext {
    fn default() -> Self {
        Self {
            session_key: "default".to_owned(),
            platform: String::new(),
            is_interactive_cli: false,
            is_gateway_session: false,
            exec_ask: false,
            is_cron: false,
            is_single_query: false,
            hermes_launched_single_query: false,
            unattended_turn_origin: None,
            detached_fork_origin: None,
            machine_id: None,
            actor_id: String::new(),
            actor_name: String::new(),
            has_many_actors: Arc::default(),
            chat_type: String::new(),
            api_turn_without_approver: Arc::default(),
            profile_routed_home: None,
            room_approval_mode: None,
            is_profile_routed: false,
            unattended_turn_yolo: false,
            interrupt: Interrupt::new(),
            human_wait: Arc::default(),
        }
    }
}

impl ApprovalContext {
    /// The id and the name of the person who asks now.
    pub(crate) fn requester(&self) -> (String, String) {
        if self.has_many_actors.load(Relaxed) {
            return Default::default();
        }
        (self.actor_id.clone(), self.actor_name.clone())
    }

    #[must_use]
    pub fn interactive_cli(session_key: impl Into<String>) -> Self {
        Self {
            session_key: session_key.into(),
            is_interactive_cli: true,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn gateway(session_key: impl Into<String>, platform: impl Into<String>) -> Self {
        Self {
            session_key: session_key.into(),
            platform: platform.into(),
            is_gateway_session: true,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn is_unattended_platform(&self) -> bool {
        UNATTENDED_APPROVAL_PLATFORMS.contains(&self.platform.as_str())
    }

    #[must_use]
    pub fn is_notifier_blind_platform(&self) -> bool {
        NOTIFIER_BLIND_APPROVAL_PLATFORMS.contains(&self.platform.as_str())
    }

    #[must_use]
    pub fn is_unattended_turn(&self) -> bool {
        self.unattended_turn_origin.is_some()
    }

    #[must_use]
    pub fn no_user_can_answer(&self) -> bool {
        self.is_single_query || self.is_cron || self.is_unattended_platform()
    }

    #[must_use]
    pub fn is_gateway_approval_context(&self) -> bool {
        if self.is_cron || self.is_unattended_platform() {
            return false;
        }
        self.is_gateway_session || !self.platform.is_empty()
    }

    #[must_use]
    pub fn unattended_clause(&self) -> String {
        if self.is_unattended_platform() {
            format!(
                "this session runs on an unattended platform ({}) with no user present to approve it",
                self.platform
            )
        } else if let Some(origin) = self.unattended_turn_origin {
            format!(
                "this turn was started by {}, not by a user present to approve it",
                origin.description()
            )
        } else {
            "this turn was started by None, not by a user present to approve it".to_owned()
        }
    }

    /// Resolve effective `ApprovalMode`, honoring hosted-room execution policy overrides.
    #[must_use]
    pub fn effective_mode(&self, config: &ApprovalConfig) -> ApprovalMode {
        match self.room_approval_mode {
            Some(room_mode) if !self.is_profile_routed => room_mode,
            Some(room_mode) => room_mode.stricter(config.mode),
            None => config.mode,
        }
    }
}

/// Human wording for an approval timeout window (`300` -> `"5 minutes"`, `90` -> `"90 seconds"`).
#[must_use]
pub fn format_approval_window(seconds: u64) -> String {
    let (count, singular, plural) = if seconds > 0 && seconds.is_multiple_of(3600) {
        (seconds / 3600, "hour", "hours")
    } else if seconds > 0 && seconds.is_multiple_of(60) {
        (seconds / 60, "minute", "minutes")
    } else {
        (seconds, "second", "seconds")
    };
    let unit = if count == 1 { singular } else { plural };
    format!("{count} {unit}")
}

/// CLI timeout notice string matching Hermes `locales/en.yaml` `approval.timeout`.
#[must_use]
pub fn format_timeout_notice(seconds: u64) -> String {
    let waited = format_approval_window(seconds);
    let suggested = seconds.saturating_mul(3);
    format!(
        "      ⏱ No answer in {waited} — the command was not run. Ask again to retry, or raise the limit: hermes config set approvals.timeout {suggested}"
    )
}
