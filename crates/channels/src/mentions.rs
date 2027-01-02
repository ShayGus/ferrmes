//! `WhatsApp` and Telegram both accept Python regular expressions as wake words.
//! The adapters give environment and configuration different precedence.

use fancy_regex::Regex;
use serde_json::Value;
use tracing::{info, warn};

use crate::{Platform, python};

const TELEGRAM: &str = "plugins.platforms.telegram.adapter";
const WHATSAPP: &str = "gateway.platforms.whatsapp_common";

/// Only an environment variable can hold JSON or a list separated by newlines.
/// A string from the profile itself is one expression, even with a newline.
pub(crate) fn environment(raw: &str) -> Option<Value> {
    let text = python::strip(raw);
    if text.is_empty() {
        return None;
    }
    Some(serde_json::from_str(text).unwrap_or_else(|_| {
        Value::Array(
            python::lines(text)
                .map(python::strip)
                .filter(|s| !s.is_empty())
                .map(|s| Value::String(s.to_owned()))
                .collect(),
        )
    }))
}

pub(crate) enum Adapter {
    Telegram,
    /// A personal or a business account.
    WhatsApp(Platform),
}

impl Adapter {
    pub(crate) fn compile(&self, patterns: Option<&Value>) -> Vec<Regex> {
        let items = match patterns {
            Some(Value::Array(items)) => items.as_slice(),
            Some(value @ Value::String(_)) => std::slice::from_ref(value),
            Some(Value::Null) | None => return Vec::new(),
            Some(other) => {
                let kind = python::json_type(other);
                match self {
                    Self::Telegram => {
                        warn!(target: TELEGRAM, "[Telegram] telegram mention_patterns must be a list or string; got {kind}");
                    }
                    Self::WhatsApp(account) => {
                        let name = account.log_name();
                        warn!(target: WHATSAPP, "[{name}] whatsapp mention_patterns must be a list or string; got {kind}");
                    }
                }
                return Vec::new();
            }
        };
        let mut compiled = Vec::new();
        for pattern in items.iter().filter_map(Value::as_str) {
            if python::strip(pattern).is_empty() {
                continue;
            }
            match python::pattern::compile(pattern, true) {
                Ok(regex) => compiled.push(regex),
                Err(error) => {
                    let quoted = python::str_repr(pattern);
                    match self {
                        Self::Telegram => {
                            warn!(target: TELEGRAM, "[Telegram] Invalid Telegram mention pattern {quoted}: {error}");
                        }
                        Self::WhatsApp(account) => {
                            let name = account.log_name();
                            warn!(target: WHATSAPP, "[{name}] Invalid WhatsApp mention pattern {quoted}: {error}");
                        }
                    }
                }
            }
        }
        let count = compiled.len();
        if count > 0 {
            match self {
                Self::Telegram => {
                    info!(target: TELEGRAM, "[Telegram] Loaded {count} Telegram mention pattern(s)");
                }
                Self::WhatsApp(account) => {
                    let name = account.log_name();
                    info!(target: WHATSAPP, "[{name}] Loaded {count} WhatsApp mention pattern(s)");
                }
            }
        }
        compiled
    }
}
