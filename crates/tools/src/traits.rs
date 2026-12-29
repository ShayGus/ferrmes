//! What a tool is: its interface, its result and its errors.
//!
//! The result and the limits are the ones of Hermes Agent v1.0.8 (`tools/registry.py` and `tools/results.py`; MIT, see
//! `test-kit/HERMES-LICENSE`).

use std::{future::Future, pin::Pin, sync::Arc};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{
    context::ToolContext,
    json_fmt::{python_int, python_json, python_str},
};

/// Object-safe boxed future used by async tool traits (`ToolHandler`, `ApprovalGate`).
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Default limits from Hermes `tools/results.py` (`tool_output` section in `config.yaml`).
pub const DEFAULT_MAX_BYTES: usize = 50_000;
pub const DEFAULT_MAX_LINES: usize = 2_000;
pub const DEFAULT_MAX_LINE_LENGTH: usize = 2_000;

/// Resolved `tool_output` configuration limits (`max_bytes`, `max_lines`, `max_line_length`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolOutputLimits {
    /// Terminal output byte/char cap (`tool_output.max_bytes`, default 50,000).
    pub max_bytes: usize,
    /// `read_file` pagination line cap (`tool_output.max_lines`, default 2,000).
    pub max_lines: usize,
    /// Per-line cap before `... [truncated]` (`tool_output.max_line_length`, default 2,000).
    pub max_line_length: usize,
}

impl Default for ToolOutputLimits {
    fn default() -> Self {
        Self {
            max_bytes: DEFAULT_MAX_BYTES,
            max_lines: DEFAULT_MAX_LINES,
            max_line_length: DEFAULT_MAX_LINE_LENGTH,
        }
    }
}

impl ToolOutputLimits {
    /// Reads the `tool_output` section from a parsed `ferrmes_yaml::Yaml` config root.
    /// Never fails: missing, malformed, or non-positive values fall back to Hermes defaults.
    #[must_use]
    pub fn from_yaml(config: &ferrmes_yaml::Yaml) -> Self {
        let Some(section) = config.get("tool_output") else {
            return Self::default();
        };
        if !matches!(section, ferrmes_yaml::Yaml::Map(_)) {
            return Self::default();
        }
        Self {
            max_bytes: coerce_positive_yaml_int(section.get("max_bytes"), DEFAULT_MAX_BYTES),
            max_lines: coerce_positive_yaml_int(section.get("max_lines"), DEFAULT_MAX_LINES),
            max_line_length: coerce_positive_yaml_int(
                section.get("max_line_length"),
                DEFAULT_MAX_LINE_LENGTH,
            ),
        }
    }

    /// Reads the `tool_output` section from a `serde_json::Value` config root.
    #[must_use]
    pub fn from_json(config: &Value) -> Self {
        let Some(section) = config.get("tool_output").and_then(Value::as_object) else {
            return Self::default();
        };
        Self {
            max_bytes: coerce_positive_json_int(section.get("max_bytes"), DEFAULT_MAX_BYTES),
            max_lines: coerce_positive_json_int(section.get("max_lines"), DEFAULT_MAX_LINES),
            max_line_length: coerce_positive_json_int(
                section.get("max_line_length"),
                DEFAULT_MAX_LINE_LENGTH,
            ),
        }
    }
}

fn coerce_positive_yaml_int(value: Option<&ferrmes_yaml::Yaml>, default: usize) -> usize {
    let Some(val) = value else {
        return default;
    };
    let Some(parsed) = val.to_integer() else {
        return default;
    };
    if parsed < 1 {
        return default;
    }
    usize::try_from(parsed).unwrap_or(default)
}

fn coerce_positive_json_int(value: Option<&Value>, default: usize) -> usize {
    let Some(val) = value else {
        return default;
    };
    let parsed = match val {
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i128::from(i)
            } else if let Some(u) = n.as_u64() {
                i128::from(u)
            } else if let Some(f) = n.as_f64() {
                if !f.is_finite() {
                    return default;
                }
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "matches Python int(float) truncation toward zero for positive config limits"
                )]
                let truncated = f as i128;
                truncated
            } else {
                return default;
            }
        }
        Value::Bool(b) => i128::from(*b),
        Value::String(s) => match python_int(s) {
            Some(n) => n,
            None => return default,
        },
        _ => return default,
    };
    if parsed < 1 {
        return default;
    }
    usize::try_from(parsed).unwrap_or(default)
}

/// Result returned by a [`ToolHandler`].
///
/// Matches Hermes `ToolRegistry._normalize_handler_result`: either a text/JSON string
/// or the multimodal envelope `{"_multimodal": true, "content": [...], "text_summary": ...}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ToolOutput {
    /// Plain or JSON-encoded string result (the normal case for almost all tools).
    Text(String),
    /// Multimodal envelope carrying structured content parts (text + image blocks) and a fallback summary.
    Multimodal {
        content: Vec<Value>,
        text_summary: String,
    },
}

impl ToolOutput {
    /// Builds a JSON-string `ToolOutput` using Python-compatible `json.dumps(..., ensure_ascii=False)`.
    #[must_use]
    pub fn json(value: &Value) -> Self {
        Self::Text(python_json(value))
    }

    /// Builds a bounded `{"error": "<message>"}` JSON string result.
    #[must_use]
    pub fn error(message: impl AsRef<str>) -> Self {
        Self::Text(crate::registry::tool_error(message.as_ref()))
    }

    /// Returns the inner text if this is `ToolOutput::Text`.
    #[must_use]
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            Self::Multimodal { .. } => None,
        }
    }

    /// The result as a text: the summary of a result with pictures, or its texts (`_multimodal_text_summary`).
    #[must_use]
    pub fn text_summary(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Multimodal {
                content,
                text_summary,
            } => {
                if !text_summary.is_empty() {
                    return text_summary.clone();
                }
                let texts = content
                    .iter()
                    .filter(|part| part.get("type").and_then(Value::as_str) == Some("text"));
                let texts: Vec<_> = texts
                    .map(|part| part.get("text").map_or_default(python_str))
                    .collect();
                if texts.is_empty() {
                    "[multimodal tool result]".to_owned()
                } else {
                    texts.join("\n")
                }
            }
        }
    }

    /// Total text character count (matching `_content_text_size` in `tools/results.py`).
    #[must_use]
    pub fn text_char_len(&self) -> usize {
        match self {
            Self::Text(text) => text.chars().count(),
            Self::Multimodal { content, .. } => content
                .iter()
                .filter_map(|part| {
                    let obj = part.as_object()?;
                    if obj.get("type").and_then(Value::as_str) == Some("text") {
                        obj.get("text").and_then(Value::as_str)
                    } else {
                        None
                    }
                })
                .map(|s| s.chars().count())
                .sum(),
        }
    }

    /// Converts to a `serde_json::Value` suitable for a chat message's `content` field.
    #[must_use]
    pub fn to_content_value(&self) -> Value {
        match self {
            Self::Text(text) => Value::String(text.clone()),
            Self::Multimodal { content, .. } => Value::Array(content.clone()),
        }
    }

    /// Converts to the Hermes multimodal envelope dict when multimodal, or JSON string when text.
    #[must_use]
    pub fn to_wire_value(&self) -> Value {
        match self {
            Self::Text(text) => Value::String(text.clone()),
            Self::Multimodal {
                content,
                text_summary,
            } => {
                let mut map = Map::new();
                map.insert("_multimodal".to_owned(), Value::Bool(true));
                map.insert("content".to_owned(), Value::Array(content.clone()));
                map.insert(
                    "text_summary".to_owned(),
                    Value::String(text_summary.clone()),
                );
                Value::Object(map)
            }
        }
    }
}

impl From<String> for ToolOutput {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<&str> for ToolOutput {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}

/// Errors returned directly from a [`ToolHandler::execute`] implementation.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ToolError {
    /// Mirrors Hermes `ToolNotStarted`: handler refused to start (e.g., cancelled or unrecorded dispatch).
    #[error("{0}")]
    NotStarted(String),
    /// Mirrors an unexpected exception raised inside a handler.
    #[error("Tool execution failed: {error_type}: {message}")]
    Execution { error_type: String, message: String },
}

impl ToolError {
    /// Helper for creating an `Execution` error with a type name and message.
    #[must_use]
    pub fn execution(error_type: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Execution {
            error_type: error_type.into(),
            message: message.into(),
        }
    }
}

/// Async handler interface implemented by every tool (e.g. `crates/file-tools`, `crates/terminal-tool`).
pub trait ToolHandler: Send + Sync {
    /// Executes the tool with coerced, validated JSON arguments and execution context.
    ///
    /// Slow work without `await` belongs on a thread of its own, or the deadline and the stop of the user cannot end
    /// the call. After a stop, the tool has 3 seconds to end by itself. Then the executor drops the future.
    fn execute<'a>(
        &'a self,
        args: Value,
        ctx: &'a ToolContext,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolError>>;
}

/// Adapter that wraps a synchronous closure as a [`ToolHandler`]. The closure runs on a thread for blocking work.
pub struct SyncToolHandler<F>(Arc<F>);

impl<F> SyncToolHandler<F>
where
    F: Fn(Value, &ToolContext) -> Result<ToolOutput, ToolError> + Send + Sync + 'static,
{
    /// Constructs a [`SyncToolHandler`] with higher-ranked lifetime inference for closures.
    #[must_use]
    pub fn new(f: F) -> Self {
        Self(Arc::new(f))
    }
}

impl<F> ToolHandler for SyncToolHandler<F>
where
    F: Fn(Value, &ToolContext) -> Result<ToolOutput, ToolError> + Send + Sync + 'static,
{
    fn execute<'a>(
        &'a self,
        args: Value,
        ctx: &'a ToolContext,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolError>> {
        let run = Arc::clone(&self.0);
        let ctx = ctx.clone();
        Box::pin(async move {
            match tokio::task::spawn_blocking(move || run(args, &ctx)).await {
                Ok(result) => result,
                Err(error) => match error.try_into_panic() {
                    Ok(panic) => std::panic::resume_unwind(panic),
                    Err(error) => Err(ToolError::execution("RuntimeError", error.to_string())),
                },
            }
        })
    }
}
