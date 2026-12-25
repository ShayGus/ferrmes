//! Capability negotiation for `gateway/relay/descriptor.py` (Hermes v1.0.8,
//! MIT, see `hermes/relay_LICENSE`). A legacy connector omits `supported_ops`.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

const LEGACY: [&str; 4] = ["send", "edit", "typing", "follow_up"];

/// One immutable capability announcement per fronted platform.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "The handshake has independently negotiable feature flags"
)]
pub struct RelayDescriptor {
    pub contract_version: i64,
    pub platform: String,
    pub label: String,
    #[serde(deserialize_with = "limit")]
    max_message_length: Value,
    pub supports_draft_streaming: bool,
    pub supports_edit: bool,
    pub supports_threads: bool,
    pub markdown_dialect: String,
    pub len_unit: String,
    #[serde(default = "plug")]
    pub emoji: String,
    #[serde(default)]
    pub platform_hint: String,
    #[serde(default)]
    pub pii_safe: bool,
    #[serde(default)]
    pub supports_context: bool,
    #[serde(default)]
    pub supports_inchannel_continuable: bool,
    #[serde(default)]
    pub supports_block_formatting: bool,
    #[serde(default, deserialize_with = "operations")]
    pub supported_ops: Vec<String>,
}

impl RelayDescriptor {
    /// A positive integer is usable for chunking. Hermes validates with
    /// `int(value)` but retains the original wire value on success.
    #[must_use]
    pub fn max_message_length(&self) -> usize {
        numeric_limit(&self.max_message_length).unwrap_or(4096)
    }

    #[must_use]
    pub fn supports_op(&self, operation: &str) -> bool {
        if self.supported_ops.is_empty() {
            LEGACY.contains(&operation)
        } else {
            self.supported_ops.iter().any(|op| op == operation)
        }
    }

    #[must_use]
    pub fn message_length(&self, text: &str) -> usize {
        if self.len_unit == "utf16" {
            text.encode_utf16().count()
        } else {
            text.chars().count()
        }
    }

    pub(super) fn initial(platform: String) -> Self {
        Self {
            contract_version: 1,
            platform,
            label: "Relay".into(),
            max_message_length: Value::from(4096),
            supports_draft_streaming: false,
            supports_edit: true,
            supports_threads: false,
            markdown_dialect: "plain".into(),
            len_unit: "chars".into(),
            emoji: plug(),
            platform_hint: String::new(),
            pii_safe: false,
            supports_context: false,
            supports_inchannel_continuable: false,
            supports_block_formatting: false,
            supported_ops: Vec::new(),
        }
    }
}

fn plug() -> String {
    "🔌".into()
}

fn numeric_limit(value: &Value) -> Option<usize> {
    if let Some(n) = crate::python::as_integer(value) {
        return (n > 0).then(|| usize::try_from(n).unwrap_or(usize::MAX));
    }
    // Python integers may exceed the maximum length of a Rust string.
    let positive = match value {
        Value::String(s) => {
            crate::python::parse_int(s).is_ok_and(|n| n != "0" && !n.starts_with('-'))
        }
        Value::Number(n) => n.as_f64().is_some_and(|n| n >= 1.0),
        _ => false,
    };
    positive.then_some(usize::MAX)
}

fn limit<'de, D: Deserializer<'de>>(input: D) -> Result<Value, D::Error> {
    let value = Value::deserialize(input)?;
    Ok(if numeric_limit(&value).is_some() {
        value
    } else {
        Value::from(4096)
    })
}

fn operations<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<String>, D::Error> {
    let value = Value::deserialize(input)?;
    let Value::Array(items) = value else {
        return Ok(Vec::new());
    };
    Ok(items
        .into_iter()
        .filter_map(|v| match v {
            Value::String(op) if !op.is_empty() => Some(op),
            _ => None,
        })
        .collect())
}
