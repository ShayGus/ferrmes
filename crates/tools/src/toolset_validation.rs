//! Validation and parsing for the `platform_toolsets` configuration section and platform scope rules.
//!
//! Ported from Hermes Agent v1.0.8 `hermes_cli/toolset_validation.py`,
//! `hermes_cli/toolset_scope.py`, and `hermes_cli/platforms.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::collections::BTreeSet;

use serde_json::{Number, Value};

use crate::{
    json_fmt::{python_str, python_type_name, strip},
    registry::ToolRegistry,
    toolsets::{mcp_server_configs, plugin_platform_bundle, validate_toolset},
};

const NO_TOOLS_NOTICE: &str =
    "the agent will have no tools on this platform. Run `hermes tools` to reconfigure.";

/// Canonical built-in platform definitions `(key, label, default_toolset)` matching
/// `hermes_cli/platforms.py::PLATFORMS`.
pub const PLATFORMS: [(&str, &str, &str); 14] = [
    ("cli", "🖥️  CLI", "hermes-cli"),
    ("telegram", "📱 Telegram", "hermes-telegram"),
    ("discord", "💬 Discord", "hermes-discord"),
    ("slack", "💼 Slack", "hermes-slack"),
    ("whatsapp", "📱 WhatsApp", "hermes-whatsapp"),
    (
        "whatsapp_cloud",
        "📱 WhatsApp Business (Cloud)",
        "hermes-whatsapp",
    ),
    ("signal", "📡 Signal", "hermes-signal"),
    ("bluebubbles", "💙 BlueBubbles", "hermes-bluebubbles"),
    ("email", "📧 Email", "hermes-email"),
    ("mattermost", "💬 Mattermost", "hermes-mattermost"),
    ("matrix", "💬 Matrix", "hermes-matrix"),
    ("webhook", "🔗 Webhook", "hermes-webhook"),
    ("api_server", "🌐 API Server", "hermes-api-server"),
    ("cron", "⏰ Cron", "hermes-cron"),
];

/// The platforms whose plugin Hermes ships under `plugins/platforms`.
pub const BUNDLED_PLATFORMS: [&str; 21] = [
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

/// The platforms that left the core of Hermes for a plugin of its catalog.
const LEFT_CORE_PLATFORMS: [&str; 8] = [
    "homeassistant",
    "yuanbao",
    "dingtalk",
    "wecom",
    "wecom_callback",
    "weixin",
    "qqbot",
    "feishu",
];

/// How deep Python nests brackets before it refuses a literal.
const DEEPEST_LITERAL: usize = 200;

/// What other parts of the program know about the toolsets of this home and run. The toolset rules only read it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolsetFacts {
    /// An xAI login or an `XAI_API_KEY` is present.
    pub has_xai_credentials: bool,
    /// The MCP servers that enabled plugins bring.
    pub plugin_mcp_servers: BTreeSet<String>,
    /// The platforms whose plugins are installed in this home, loaded or not.
    pub platform_plugins: BTreeSet<String>,
    /// The kanban dispatcher started this run for a task (`HERMES_KANBAN_TASK`), and it is no delegated child or cron
    /// job inside such a run. It then gets the kanban tools even when its profile has fewer toolsets.
    pub is_kanban_worker: bool,
}

/// Returns the default composite toolset name for `platform` (e.g. `"cli"` -> `"hermes-cli"`,
/// `"whatsapp_cloud"` -> `"hermes-whatsapp"`, unknown -> `"hermes-{platform}"`).
#[must_use]
pub fn platform_default_toolset(platform: &str) -> String {
    PLATFORMS
        .iter()
        .find(|(key, _, _)| *key == platform)
        .map_or_else(
            || format!("hermes-{platform}"),
            |(_, _, def)| (*def).to_owned(),
        )
}

/// Returns whether `ts_key` is allowed on `platform` (`hermes_cli/toolset_scope.py`).
#[must_use]
pub fn toolset_allowed_for_platform(ts_key: &str, platform: &str) -> bool {
    match ts_key {
        "discord" | "discord_admin" => platform == "discord",
        _ => true,
    }
}

/// Parses a saved `platform_toolsets.<platform>` JSON value into a list of toolset strings,
/// or `None` for invalid/null/scalar shapes.
///
/// Older `hermes config set` builds stored a list as text, so a text with a Python list literal is the
/// list that it encodes (issue #115866).
#[must_use]
pub fn parse_platform_toolsets_value(value: &Value) -> Option<Vec<String>> {
    match value {
        Value::Array(items) => Some(items.iter().map(python_str).collect()),
        Value::String(text) => parse_list_literal(text),
        _ => None,
    }
}

/// The items of a text with a Python list literal, each as `str(item)`, or `None` for any other text.
///
/// It reads what `ast.literal_eval` reads for texts, numbers, constants and lists of them. Tuples, dicts, sets and
/// bytes make no toolset name and count as unreadable.
pub(crate) fn parse_list_literal(text: &str) -> Option<Vec<String>> {
    let mut literal = Literal {
        rest: strip(text),
        depth: 0,
    };
    literal.rest.starts_with('[').then_some(())?;
    let items = literal.list()?;
    literal.skip_space();
    literal
        .rest
        .is_empty()
        .then(|| items.iter().map(python_str).collect())
}

struct Literal<'a> {
    rest: &'a str,
    depth: usize,
}

impl Literal<'_> {
    fn next(&mut self) -> Option<char> {
        let ch = self.rest.chars().next()?;
        self.rest = &self.rest[ch.len_utf8()..];
        Some(ch)
    }

    fn eat(&mut self, ch: char) -> bool {
        let rest = self.rest.strip_prefix(ch);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    fn skip_space(&mut self) {
        loop {
            self.rest = self
                .rest
                .trim_start_matches([' ', '\t', '\n', '\r', '\u{c}']);
            if !self.rest.starts_with('#') {
                return;
            }
            self.rest = self.rest.trim_start_matches(|ch| ch != '\n');
        }
    }

    fn list(&mut self) -> Option<Vec<Value>> {
        self.eat('[').then_some(())?;
        self.depth += 1;
        (self.depth <= DEEPEST_LITERAL).then_some(())?;
        let mut items = Vec::new();
        loop {
            self.skip_space();
            if self.eat(']') {
                break;
            }
            items.push(self.value()?);
            self.skip_space();
            if !self.eat(',') {
                self.eat(']').then_some(())?;
                break;
            }
        }
        self.depth -= 1;
        Some(items)
    }

    fn value(&mut self) -> Option<Value> {
        if self.rest.starts_with('[') {
            return self.list().map(Value::Array);
        }
        if !self.starts_text() {
            let end = self
                .rest
                .find([',', ']', '#', ' ', '\t', '\n', '\r', '\u{c}'])?;
            let word;
            (word, self.rest) = self.rest.split_at(end);
            return constant(word);
        }
        // Python joins texts that follow each other.
        let mut text = String::new();
        while self.starts_text() {
            let is_raw = self.eat('r') || self.eat('R');
            if !is_raw && !self.eat('u') {
                self.eat('U');
            }
            self.quoted(is_raw, &mut text)?;
            self.skip_space();
        }
        Some(Value::String(text))
    }

    fn starts_text(&self) -> bool {
        let rest = self.rest.strip_prefix(['r', 'R', 'u', 'U']);
        rest.unwrap_or(self.rest).starts_with(['\'', '"'])
    }

    fn quoted(&mut self, is_raw: bool, text: &mut String) -> Option<()> {
        let quote = self.next()?;
        loop {
            match self.next()? {
                ch if ch == quote => return Some(()),
                '\n' | '\r' => return None,
                '\\' if is_raw => text.extend(['\\', self.next()?]),
                '\\' => self.escape(text)?,
                ch => text.push(ch),
            }
        }
    }

    fn escape(&mut self, text: &mut String) -> Option<()> {
        let decoded = match self.next()? {
            '\n' => return Some(()),
            ch @ ('\\' | '\'' | '"') => ch,
            'a' => '\u{7}',
            'b' => '\u{8}',
            'f' => '\u{c}',
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'v' => '\u{b}',
            'x' => self.code(2)?,
            'u' => self.code(4)?,
            'U' => self.code(8)?,
            'N' => return None,
            first @ '0'..='7' => {
                let mut code = first.to_digit(8)?;
                for _ in 0..2 {
                    let Some(digit) = self.rest.chars().next().and_then(|ch| ch.to_digit(8)) else {
                        break;
                    };
                    self.next();
                    code = code * 8 + digit;
                }
                char::from_u32(code)?
            }
            other => {
                text.push('\\');
                other
            }
        };
        text.push(decoded);
        Some(())
    }

    fn code(&mut self, digits: usize) -> Option<char> {
        let mut code = 0;
        for _ in 0..digits {
            code = code * 16 + self.next()?.to_digit(16)?;
        }
        char::from_u32(code)
    }
}

fn constant(word: &str) -> Option<Value> {
    match word {
        "None" => return Some(Value::Null),
        "True" => return Some(Value::Bool(true)),
        "False" => return Some(Value::Bool(false)),
        _ => {}
    }
    if let Some(number) = integer(word) {
        return Some(Value::from(number));
    }
    let is_float = word.contains(['.', 'e', 'E'])
        && word
            .bytes()
            .all(|byte| byte.is_ascii_digit() || b"+-.eE".contains(&byte));
    is_float
        .then(|| word.parse().ok().and_then(Number::from_f64))
        .flatten()
        .map(Value::Number)
}

fn integer(word: &str) -> Option<i64> {
    let digits = word.strip_prefix(['+', '-']).unwrap_or(word);
    let sign = &word[..word.len() - digits.len()];
    let (radix, digits) = match digits.as_bytes() {
        [b'0', b'x' | b'X', ..] => (16, &digits[2..]),
        [b'0', b'o' | b'O', ..] => (8, &digits[2..]),
        [b'0', b'b' | b'B', ..] => (2, &digits[2..]),
        _ => (10, digits),
    };
    // One underscore can stand between two digits, and after the letter of the base.
    let digits = digits
        .strip_prefix('_')
        .filter(|_| radix != 10)
        .unwrap_or(digits);
    let is_number = digits
        .split('_')
        .all(|group| !group.is_empty() && group.chars().all(|ch| ch.is_digit(radix)));
    let digits = digits.replace('_', "");
    // Python refuses a decimal integer with a zero before other digits.
    let is_octal_of_c = radix == 10 && digits.starts_with('0') && digits.contains(|ch| ch != '0');
    (is_number && !is_octal_of_c)
        .then(|| i64::from_str_radix(&format!("{sign}{digits}"), radix).ok())
        .flatten()
}

/// True when `name` is the `hermes-<platform>` bundle of a platform that Hermes knows: built in, shipped as a plugin,
/// moved to the catalog, or brought by a loaded plugin.
///
/// A config from the example of Hermes has such rows for platforms that nobody set up (teams, homeassistant). They do
/// nothing until the plugin loads, so they are no mistake. A misspelt platform with its own bundle still is one.
#[must_use]
pub fn is_known_platform_bundle(platform: &str, name: &str, registry: &ToolRegistry) -> bool {
    name == platform_default_toolset(platform)
        && (PLATFORMS.iter().any(|(key, _, _)| *key == platform)
            || BUNDLED_PLATFORMS.contains(&platform)
            || LEFT_CORE_PLATFORMS.contains(&platform)
            || registry.is_platform_registered(platform))
}

/// Tells whether a name in a saved `platform_toolsets` list is one that the resolution of the toolsets lets through.
///
/// An MCP server counts before its first connect and while it is disabled: it is not active, but it is no mistake.
pub fn saved_toolset_resolver<'a>(
    config: &'a Value,
    registry: &'a ToolRegistry,
    facts: &'a ToolsetFacts,
) -> impl Fn(&str) -> bool + 'a {
    let configured = mcp_server_configs(config);
    let is_server = move |name: &str| {
        configured.is_some_and(|servers| servers.contains_key(name))
            || facts.plugin_mcp_servers.contains(name)
    };
    move |name| {
        validate_toolset(name, Some(registry))
            || name == "no_mcp"
            || is_server(name)
            || name.strip_prefix("mcp-").is_some_and(is_server)
            || name.strip_prefix("hermes-").is_some_and(|platform| {
                BUNDLED_PLATFORMS.contains(&platform) || facts.platform_plugins.contains(platform)
            })
            || !plugin_platform_bundle(name, registry).is_empty()
    }
}

/// Returns human-readable warnings for a `platform_toolsets` mapping, matching
/// `hermes_cli/toolset_validation.py::validate_platform_toolsets` word-for-word.
#[must_use]
pub fn validate_platform_toolsets(
    platform_toolsets: &Value,
    is_valid_toolset: impl Fn(&str) -> bool,
    registry: &ToolRegistry,
) -> Vec<String> {
    let mut warnings = Vec::new();
    let Some(platform_toolsets) = platform_toolsets.as_object().filter(|map| !map.is_empty())
    else {
        return warnings;
    };

    let mut has_valid = false;
    for (platform, raw) in platform_toolsets {
        let default = platform_default_toolset(platform);
        // The bundle of a platform from a plugin resolves although no table has it.
        let default_valid = (is_valid_toolset(&default)
            && toolset_allowed_for_platform(&default, platform))
            || registry.is_platform_registered(platform);
        let mut platform_has_valid = false;

        let Some(toolsets) = parse_platform_toolsets_value(raw) else {
            has_valid |= default_valid;
            let fallback_detail = if default_valid {
                format!("falling back to '{default}'")
            } else {
                format!("falling back to unknown default '{default}'")
            };
            let value_detail = match raw {
                Value::Null => "a null toolset value".to_owned(),
                Value::String(s) => format!("invalid toolset value '{s}'"),
                other => format!("invalid {} toolset value", python_type_name(other)),
            };
            warnings.push(format!(
                "platform '{platform}' has {value_detail} — {fallback_detail}. \
                 Run `hermes tools` to configure explicitly."
            ));
            if !default_valid {
                warnings.push(format!(
                    "platform '{platform}' has no valid toolsets configured — {NO_TOOLS_NOTICE}"
                ));
            }
            continue;
        };

        for (index, name) in toolsets.iter().enumerate() {
            // Only the names in a real list keep their type. The ones from a text are all texts.
            let is_name = raw.get(index).is_none_or(Value::is_string);
            if !is_name || name.is_empty() {
                continue;
            }
            if !is_valid_toolset(name) && !is_known_platform_bundle(platform, name, registry) {
                let hint = if default_valid {
                    format!(" — did you mean '{default}'?")
                } else {
                    String::new()
                };
                warnings.push(format!(
                    "platform '{platform}' references unknown toolset '{name}'{hint}"
                ));
            } else if toolset_allowed_for_platform(name, platform) {
                platform_has_valid = true;
            } else {
                warnings.push(format!(
                    "platform '{platform}' references toolset '{name}' which is not available on this platform"
                ));
            }
        }

        has_valid |= platform_has_valid;
        if !platform_has_valid {
            let reason = if toolsets.is_empty() {
                "is configured with an empty toolset list"
            } else {
                "has no valid toolsets configured"
            };
            warnings.push(format!(
                "platform '{platform}' {reason} — {NO_TOOLS_NOTICE}"
            ));
        }
    }

    if !has_valid {
        warnings.push(
            "platform_toolsets resolves to zero valid toolsets — the agent will \
             have no tools. Run `hermes tools` to reconfigure."
                .to_owned(),
        );
    }

    warnings
}
