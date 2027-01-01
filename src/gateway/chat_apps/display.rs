//! The settings under `display` for one chat app, as `gateway/display_config.py` of Hermes reads them.

use std::{
    collections::HashSet,
    sync::{LazyLock, Mutex, PoisonError},
    time::Duration,
};

use ferrmes_tools::json_fmt::{python_int, python_repr};
use serde_json::Value;
use tracing::warn;

use super::app::App;
use crate::gateway::config::says_yes;

const YES: [&str; 4] = ["true", "1", "yes", "on"];
const YES_OR_RAW: [&str; 6] = ["true", "1", "yes", "on", "raw", "verbose"];
/// The app, the setting and the word of a warning.
type Warning = (&'static str, &'static str, String);
/// The warnings that the log has.
static TOLD: LazyLock<Mutex<HashSet<Warning>>> = LazyLock::new(Mutex::default);

/// A setting that is on or off.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Switch {
    ShowsReasoning,
    /// What the model says between two tools.
    ShowsComments,
    /// What the model thinks before it uses a tool or answers.
    ShowsThoughts,
    HidesWarnings,
    ShowsHeartbeats,
    ShowsBusyDetail,
    SaysThatItSteered,
    /// The list of the tools goes away after a good answer.
    CleansUp,
    HasFriendlyLabels,
}

impl Switch {
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::ShowsReasoning => "show_reasoning",
            Self::ShowsComments => "interim_assistant_messages",
            Self::ShowsThoughts => "thinking_progress",
            Self::HidesWarnings => "suppress_warning_notifications",
            Self::ShowsHeartbeats => "long_running_notifications",
            Self::ShowsBusyDetail => "busy_ack_detail",
            Self::SaysThatItSteered => "busy_steer_ack_enabled",
            Self::CleansUp => "cleanup_progress",
            Self::HasFriendlyLabels => "friendly_tool_labels",
        }
    }

    const fn is_on_by_default(self, shown: &Shown) -> bool {
        match self {
            Self::ShowsComments => shown.comments,
            Self::ShowsHeartbeats => shown.heartbeats,
            Self::ShowsBusyDetail => shown.busy_detail,
            Self::SaysThatItSteered | Self::HasFriendlyLabels => true,
            Self::ShowsReasoning | Self::ShowsThoughts | Self::HidesWarnings | Self::CleansUp => {
                false
            }
        }
    }
}

/// What a chat app shows while no setting says it. It differs between the apps, because some cannot change a message.
#[derive(Clone, Copy)]
pub(crate) struct Shown {
    pub(super) tools: ToolMode,
    /// What the model says between two tools.
    pub(super) comments: bool,
    /// That a long turn still works.
    pub(super) heartbeats: bool,
    /// How far a turn is, in the answer to a message that waits for it.
    pub(super) busy_detail: bool,
    /// The most signs of what a tool works on. 0 is no limit.
    pub(super) preview: usize,
    pub(super) thoughts: Thoughts,
}

impl Shown {
    /// `_TIER_HIGH`: for an app that changes its messages.
    pub(super) const HIGH: Self = Self {
        tools: ToolMode::All,
        comments: true,
        heartbeats: true,
        busy_detail: true,
        preview: 40,
        thoughts: Thoughts::Code,
    };

    /// `_TIER_MEDIUM`: the same where strangers read along.
    pub(super) const MEDIUM: Self = Self {
        tools: ToolMode::New,
        ..Self::HIGH
    };

    /// `_TIER_LOW`: for an app that cannot change a message. Each one stays in the chat, so few come.
    pub(super) const LOW: Self = Self {
        tools: ToolMode::Off,
        comments: false,
        heartbeats: false,
        busy_detail: false,
        ..Self::HIGH
    };

    /// `_GLOBAL_DEFAULTS`: for an app that says nothing about itself.
    pub(super) const UNTOLD: Self = Self {
        preview: 0,
        ..Self::HIGH
    };

    /// `_TIER_MINIMAL`: for an app where each message is a letter of its own. Only the answer comes.
    pub(super) const MINIMAL: Self = Self {
        preview: 0,
        ..Self::LOW
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Heartbeat {
    Off,
    /// With the tool and the number of calls.
    Exact,
    General,
}

/// How the chat shows what the model thought.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Thoughts {
    Code,
    Quote,
    Small,
}

/// How the answers and the notices look in this turn.
pub(super) struct Display {
    settings: Value,
    pub(super) app: &'static dyn App,
}

impl Display {
    /// `settings` is the whole `config.yaml`.
    pub(super) const fn new(settings: Value, app: &'static dyn App) -> Self {
        Self { settings, app }
    }

    /// What the settings say, the most exact first. As in Hermes, null says nothing.
    fn values(&self, name: &str) -> impl Iterator<Item = &Value> {
        let display = &self.settings["display"];
        let app = self.app.name();
        let old = (name == "tool_progress").then(|| &display["tool_progress_overrides"][app]);
        let own = &display["platforms"][app][name];
        let all = [Some(own), old, Some(&display[name])];
        all.into_iter().flatten().filter(|value| !value.is_null())
    }

    fn value(&self, name: &str) -> Option<&Value> {
        self.values(name).next()
    }

    pub(super) fn is_on(&self, switch: Switch) -> bool {
        let Some(value) = self.value(switch.name()) else {
            return switch.is_on_by_default(&self.app.shown());
        };
        let words: &[&str] = match switch {
            // Only an open yes may hide a warning.
            Switch::HidesWarnings | Switch::CleansUp => &YES,
            Switch::HasFriendlyLabels => return is_true(value),
            _ => &YES_OR_RAW,
        };
        match value {
            Value::String(text) if switch == Switch::CleansUp => {
                words.contains(&&*text.to_lowercase())
            }
            Value::String(text) => words.contains(&&*super::strip(text).to_lowercase()),
            value if switch == Switch::HidesWarnings => *value == Value::Bool(true),
            value => is_true(value),
        }
    }

    /// `warning_notifications_enabled`.
    pub(super) fn shows_warnings(&self) -> bool {
        !self.is_on(Switch::HidesWarnings)
    }

    /// What a long turn says about itself.
    pub(super) fn heartbeat(&self) -> Heartbeat {
        let value = self.value(Switch::ShowsHeartbeats.name());
        let word = value.and_then(Value::as_str).map(super::strip);
        if word.is_some_and(|word| word.to_lowercase() == "generic") {
            Heartbeat::General
        } else if self.is_on(Switch::ShowsHeartbeats) {
            Heartbeat::Exact
        } else {
            Heartbeat::Off
        }
    }

    pub(super) fn thoughts(&self) -> Thoughts {
        match self.word("reasoning_style").as_deref() {
            None => self.app.shown().thoughts,
            Some("blockquote") => Thoughts::Quote,
            Some("subtext") => Thoughts::Small,
            Some(_) => Thoughts::Code,
        }
    }

    /// Whether each call of a tool gets a message of its own.
    pub(super) fn separates_tools(&self) -> bool {
        self.word("tool_progress_grouping").as_deref() == Some("separate")
    }

    fn word(&self, name: &str) -> Option<String> {
        Some(self.value(name)?.as_str()?.to_lowercase())
    }

    /// The most signs of what a tool works on. 0 is no limit.
    pub(super) fn preview_length(&self) -> usize {
        let Some(value) = self.value("tool_preview_length") else {
            return self.app.shown().preview;
        };
        let length = match value {
            Value::Bool(is_one) => u64::from(*is_one),
            Value::Number(number) => {
                let whole = || Duration::try_from_secs_f64(number.as_f64()?).ok();
                number
                    .as_u64()
                    .or_else(|| Some(whole()?.as_secs()))
                    .unwrap_or(0)
            }
            Value::String(text) => {
                let number = python_int(text);
                number.map_or(0, |number| u64::try_from(number).unwrap_or(0))
            }
            _ => 0,
        };
        usize::try_from(length).unwrap_or(usize::MAX)
    }

    /// `security.redact_phone_numbers: false`. Each other value hides them.
    pub(super) fn keeps_phone_numbers(&self) -> bool {
        self.settings["security"]["redact_phone_numbers"] == Value::Bool(false)
    }

    /// Which calls of tools the chat shows (`resolve_tool_progress`). A word that is no mode counts for nothing.
    pub(super) fn tool_mode(&self, of_environment: Option<&str>) -> ToolMode {
        self.chosen_tool_mode(of_environment)
            .unwrap_or_else(|| self.app.shown().tools)
    }

    /// [`Self::tool_mode`] if somebody chose one. What a chat app shows by itself is nobody's choice.
    pub(super) fn chosen_tool_mode(&self, of_environment: Option<&str>) -> Option<ToolMode> {
        let of_environment = of_environment
            .filter(|mode| !mode.is_empty())
            .map(Value::from);
        let mut all = self.values("tool_progress").chain(&of_environment);
        all.find_map(|value| {
            let mode = ToolMode::parse(value);
            if mode.is_none() {
                warn_of_value(self.app.name(), "tool_progress", value);
            }
            mode
        })
    }

    /// What the line "typing…" says of a running tool. Only some chat apps show a text there.
    pub(super) fn live_status(&self) -> LiveStatus {
        let chosen = self.values("live_status").find_map(|value| {
            let status = LiveStatus::parse(value);
            if status.is_none() {
                warn_of_value(self.app.name(), "live_status", value);
            }
            status
        });
        chosen.unwrap_or(LiveStatus::Full)
    }

    /// `display.tool_progress_command`: whether a person may change with `/verbose` what the chat shows.
    pub(super) fn allows_verbose(&self) -> bool {
        says_yes(&self.settings["display"]["tool_progress_command"])
    }

    /// Whether an answer has a line below it, and the names of the parts of that line.
    pub(super) fn footer(&self) -> (bool, Vec<String>) {
        let display = self.settings.get("display");
        let own = display
            .and_then(|display| display.get("platforms"))
            .and_then(|platforms| platforms.get(self.app.name()));
        let sections = [display, own].map(|section| section?.get("runtime_footer"));
        let mut is_on = false;
        let mut fields: Vec<String> = ["model", "context_pct", "cwd"].map(str::to_owned).into();
        for section in sections.into_iter().flatten().filter_map(Value::as_object) {
            if let Some(enabled) = section.get("enabled") {
                is_on = is_true(enabled);
            }
            if let Some(Value::Array(names)) = section.get("fields")
                && !names.is_empty()
            {
                fields = names
                    .iter()
                    .map(|name| {
                        name.as_str()
                            .map_or_else(|| name.to_string(), str::to_owned)
                    })
                    .collect();
            }
        }
        (is_on, fields)
    }
}

/// What the line "typing…" says while a tool runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LiveStatus {
    Off,
    /// What the tool does, without what it works on.
    Verb,
    Full,
}

impl LiveStatus {
    fn parse(value: &Value) -> Option<Self> {
        Some(match &*word_of(value)? {
            "off" | "false" | "no" | "0" => Self::Off,
            "verb" => Self::Verb,
            "full" | "all" | "true" | "yes" | "on" | "1" => Self::Full,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ToolMode {
    Off,
    /// Only when the next call is of another tool.
    New,
    All,
    /// With all that the tool gets.
    Verbose,
    /// In a file and not in the chat.
    Log,
}

impl ToolMode {
    pub(super) const ALL: [Self; 5] = [Self::Off, Self::New, Self::All, Self::Verbose, Self::Log];

    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::New => "new",
            Self::All => "all",
            Self::Verbose => "verbose",
            Self::Log => "log",
        }
    }

    pub(super) const fn next(self) -> Self {
        match self {
            Self::Off => Self::New,
            Self::New => Self::All,
            Self::All => Self::Verbose,
            Self::Verbose => Self::Log,
            Self::Log => Self::Off,
        }
    }

    /// What a person reads who chose this mode.
    pub(super) const fn told(self) -> &'static str {
        match self {
            Self::Off => "⚙️ Tool progress: **OFF** — no tool activity shown.",
            Self::New => {
                "⚙️ Tool progress: **NEW** — shown when tool changes (preview length: `display.tool_preview_length`, default 40)."
            }
            Self::All => {
                "⚙️ Tool progress: **ALL** — every tool call shown (preview length: `display.tool_preview_length`, default 40)."
            }
            Self::Verbose => "⚙️ Tool progress: **VERBOSE** — every tool call with full arguments.",
            Self::Log => {
                "⚙️ Tool progress: **LOG** — silent in chat; tool calls written to ~/.hermes/logs/tool_calls.log."
            }
        }
    }

    fn parse(value: &Value) -> Option<Self> {
        Some(match &*word_of(value)? {
            "off" | "false" | "no" | "0" => Self::Off,
            "new" => Self::New,
            "all" | "true" | "yes" | "on" | "1" => Self::All,
            "verbose" => Self::Verbose,
            "log" => Self::Log,
            _ => return None,
        })
    }
}

/// The word of a setting that takes yes, no or a word.
fn word_of(value: &Value) -> Option<String> {
    match value {
        Value::Bool(is_on) => Some(is_on.to_string()),
        Value::String(text) => Some(super::strip(text).to_lowercase()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// `_warn_unsupported_value`: once for each word.
fn warn_of_value(app: &'static str, name: &'static str, value: &Value) {
    let shown = python_repr(value);
    let key = value.as_str().unwrap_or(&shown);
    let key = super::strip(key).to_lowercase();
    let mut told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
    if told.insert((app, name, key)) {
        warn!(
            target: "gateway.display_config",
            "display.{name} for platform '{app}' is set to unsupported value {shown}; ignoring it and \
             inheriting the platform default (accepted values are listed in \
             apps/docs/content/en/user-guide/messaging/index.md)"
        );
    }
}

/// `bool(value)` of Python.
pub(super) fn is_true(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(is_on) => *is_on,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(items) => !items.is_empty(),
    }
}
