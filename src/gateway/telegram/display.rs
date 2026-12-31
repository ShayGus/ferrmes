//! The settings under `display` for Telegram, as `gateway/display_config.py` of Hermes reads them.

use ferrmes_tools::is_truthy_value;
use serde_json::Value;

const NAME: &str = "telegram";

/// How the answers and the notices look in this turn.
pub(super) struct Display {
    settings: Value,
}

impl Display {
    /// `settings` is the whole `config.yaml`.
    pub(super) const fn new(settings: Value) -> Self {
        Self { settings }
    }

    /// The setting for this platform, or the one for all.
    fn value(&self, name: &str) -> Option<&Value> {
        let display = self.settings.get("display")?;
        let platform = display
            .get("platforms")
            .and_then(|platforms| platforms.get(NAME))
            .and_then(|own| own.get(name));
        platform
            .or_else(|| display.get(name))
            .filter(|value| !value.is_null())
    }

    pub(super) fn is_on(&self, name: &str, default: bool) -> bool {
        match self.value(name) {
            Some(Value::String(text)) => {
                ["true", "1", "yes", "on"].contains(&&*text.trim().to_lowercase())
            }
            Some(value) => is_true(value),
            None => default,
        }
    }

    pub(super) fn text(&self, name: &str) -> Option<&str> {
        self.value(name)?.as_str()
    }

    /// `warning_notifications_enabled`.
    pub(super) fn shows_warnings(&self) -> bool {
        !self.is_on("suppress_warning_notifications", false)
    }

    /// `security.redact_phone_numbers: false`. Each other value hides them.
    pub(super) fn keeps_phone_numbers(&self) -> bool {
        self.settings["security"]["redact_phone_numbers"] == Value::Bool(false)
    }

    /// Which calls of tools the chat shows (`resolve_tool_progress`). A word that is no mode counts for nothing.
    pub(super) fn tool_mode(&self, of_environment: Option<&str>) -> ToolMode {
        let display = &self.settings["display"];
        let from_file = [
            &display["platforms"][NAME]["tool_progress"],
            &display["tool_progress_overrides"][NAME],
            &display["tool_progress"],
        ];
        let of_environment = of_environment.map(Value::from);
        let mut all = from_file.into_iter().chain(&of_environment);
        all.find_map(ToolMode::parse).unwrap_or(ToolMode::Off)
    }

    pub(super) fn number(&self, name: &str) -> Option<u64> {
        let value = self.value(name)?;
        value
            .as_u64()
            .or_else(|| value.as_str()?.trim().parse().ok())
    }

    /// `display.tool_progress_command`: whether a person may change with `/verbose` what the chat shows.
    pub(super) fn allows_verbose(&self) -> bool {
        is_truthy_value(&self.settings["display"]["tool_progress_command"])
    }

    /// The mode of the settings, without the one of the environment.
    pub(super) fn saved_tool_mode(&self) -> ToolMode {
        let display = &self.settings["display"];
        let saved = [
            &display["platforms"][NAME]["tool_progress"],
            &display["tool_progress"],
        ];
        let saved = saved.into_iter().find_map(ToolMode::parse);
        saved.unwrap_or(ToolMode::All)
    }

    /// Whether an answer has a line below it, and the names of the parts of that line.
    pub(super) fn footer(&self) -> (bool, Vec<String>) {
        let display = self.settings.get("display");
        let own = display
            .and_then(|display| display.get("platforms"))
            .and_then(|platforms| platforms.get(NAME));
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ToolMode {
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
        let text = match value {
            Value::Bool(true) => return Some(Self::All),
            Value::Bool(false) => return Some(Self::Off),
            Value::String(text) => text.trim().to_lowercase(),
            _ => return None,
        };
        Some(match &*text {
            "off" | "false" | "no" | "0" => Self::Off,
            "new" => Self::New,
            "all" | "true" | "yes" | "on" | "1" => Self::All,
            "verbose" => Self::Verbose,
            "log" => Self::Log,
            _ => return None,
        })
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
