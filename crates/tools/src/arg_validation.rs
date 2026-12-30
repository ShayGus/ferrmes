//! Argument-name validation for built-in and closed-schema third-party tools.
//!
//! Ported from Hermes Agent v1.0.8 `tools/arg_validation.py` (MIT, see `test-kit/HERMES-LICENSE`).
//!
//! - Built-in tools: missing required arguments are refused before the handler runs; unknown
//!   argument names reach the handler untouched and are annotated in `_warning` on JSON-object
//!   string results.
//! - Third-party tools (MCP / plugins): open schemas are left alone; a schema that closes its
//!   object (`additionalProperties: false`) refuses undeclared names before the handler runs.

use serde_json::{Map, Value};
use tracing::debug;

use crate::{
    json_fmt::{json_loads, python_json, python_str},
    registry::{ToolEntry, tool_error},
    traits::ToolOutput,
};

const OPEN_ROOT_KEYWORDS: [&str; 5] = ["anyOf", "oneOf", "allOf", "$ref", "patternProperties"];

/// Result of [`check_tool_args`] for a single tool invocation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArgCheckResult {
    /// If `Some`, the JSON error string to return instead of invoking the handler.
    pub refusal: Option<String>,
    /// Argument names present in the call that the schema does not declare.
    pub unknown: Vec<String>,
    /// Comma-separated declared parameter names (in schema insertion order).
    pub valid: String,
}

fn has_open_root_keyword(params: &Map<String, Value>) -> bool {
    OPEN_ROOT_KEYWORDS.iter().any(|k| params.contains_key(*k))
}

fn closed_parameters(entry: &ToolEntry) -> Option<Map<String, Value>> {
    if !entry.is_builtin_tool() {
        return None;
    }
    let params = entry.schema.get("parameters")?.as_object()?;
    let props = params.get("properties")?.as_object()?;
    if props.is_empty() {
        return None;
    }
    if is_truthy_json(params.get("additionalProperties")) || has_open_root_keyword(params) {
        return None;
    }
    Some(params.clone())
}

fn is_truthy_json(val: Option<&Value>) -> bool {
    match val {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(m)) => !m.is_empty(),
    }
}

fn served_parameters(entry: &ToolEntry, params: &Map<String, Value>) -> Option<Map<String, Value>> {
    let Some(ref override_fn) = entry.dynamic_schema_overrides else {
        return Some(params.clone());
    };
    let live_overrides = match (override_fn)() {
        Ok(map) => map,
        Err(err) => {
            debug!(
                target: "tools.arg_validation",
                "Dynamic schema unavailable for {}; skipping argument checks\n{err}",
                entry.name
            );
            return None;
        }
    };
    let Some(live_params) = live_overrides.get("parameters").and_then(Value::as_object) else {
        return Some(params.clone());
    };
    let mut merged = live_params.clone();
    let mut merged_props = params
        .get("properties")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if let Some(live_props) = live_params.get("properties").and_then(Value::as_object) {
        for (k, v) in live_props {
            merged_props.insert(k.clone(), v.clone());
        }
    }
    merged.insert("properties".to_owned(), Value::Object(merged_props));
    Some(merged)
}

fn missing_and_unknown(
    entry: &ToolEntry,
    params: &Map<String, Value>,
    args: &Map<String, Value>,
) -> (Vec<String>, Vec<String>) {
    let props = params
        .get("properties")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let unknown: Vec<String> = args
        .keys()
        .filter(|k| !props.contains_key(*k) && !entry.compat_args.contains(*k))
        .cloned()
        .collect();
    if args.keys().any(|k| entry.compat_args.contains(k)) {
        return (Vec::new(), unknown);
    }
    let missing: Vec<String> = params
        .get("required")
        .and_then(Value::as_array)
        .map_or_default(|req| {
            req.iter()
                .filter_map(Value::as_str)
                .filter(|key| !args.contains_key(*key) && !entry.self_checked_args.contains(*key))
                .map(str::to_owned)
                .collect()
        });
    (missing, unknown)
}

fn with_choices(key: &str, properties: &Map<String, Value>) -> String {
    let choices = properties
        .get(key)
        .and_then(Value::as_object)
        .and_then(|spec| spec.get("enum"))
        .and_then(Value::as_array)
        .filter(|arr| !arr.is_empty());
    match choices {
        Some(arr) => {
            let joined = arr.iter().map(python_str).collect::<Vec<_>>().join(", ");
            format!("{key} (one of: {joined})")
        }
        None => key.to_owned(),
    }
}

fn closed_schema_refusal(entry: &ToolEntry, args: &Map<String, Value>) -> Option<String> {
    if entry.is_builtin_tool() {
        return None;
    }
    let params = entry.schema.get("parameters")?.as_object()?;
    let mut properties = match params.get("properties") {
        None => Map::new(),
        Some(Value::Object(m)) => m.clone(),
        Some(_) => return None,
    };
    if params.get("additionalProperties") != Some(&Value::Bool(false))
        || has_open_root_keyword(params)
    {
        return None;
    }
    let mut unknown: Vec<String> = args
        .keys()
        .filter(|k| !properties.contains_key(*k))
        .cloned()
        .collect();
    if !unknown.is_empty() && entry.dynamic_schema_overrides.is_some() {
        let mut base = params.clone();
        base.insert("properties".to_owned(), Value::Object(properties));
        let served = served_parameters(entry, &base)?;
        if served.get("additionalProperties") != Some(&Value::Bool(false))
            && served.contains_key("additionalProperties")
        {
            return None;
        }
        if has_open_root_keyword(&served) {
            return None;
        }
        properties = served
            .get("properties")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        unknown.retain(|k| !properties.contains_key(k));
    }
    if unknown.is_empty() {
        return None;
    }
    let valid = if properties.is_empty() {
        "none".to_owned()
    } else {
        properties.keys().cloned().collect::<Vec<_>>().join(", ")
    };
    let unwrap = if unknown.iter().any(|k| k == "arguments") {
        " Do not wrap the arguments in an \"arguments\" field (that shape is only for tool_call); \
         pass each one at the top level."
    } else {
        ""
    };
    Some(tool_error(&format!(
        "{}: not a parameter of {}. The tool was NOT invoked. Valid parameters: {}.{unwrap}",
        unknown.join(", "),
        entry.name,
        valid
    )))
}

/// Checks a tool call's arguments against its registered schema (and dynamic overrides if needed).
#[must_use]
pub fn check_tool_args(entry: Option<&ToolEntry>, args: &Value) -> ArgCheckResult {
    let Some(entry) = entry else {
        return ArgCheckResult::default();
    };
    let Some(args_obj) = args.as_object() else {
        return ArgCheckResult::default();
    };
    if let Some(refusal) = closed_schema_refusal(entry, args_obj) {
        return ArgCheckResult {
            refusal: Some(refusal),
            unknown: Vec::new(),
            valid: String::new(),
        };
    }
    let Some(mut params) = closed_parameters(entry) else {
        return ArgCheckResult::default();
    };
    let (mut missing, mut unknown) = missing_and_unknown(entry, &params, args_obj);
    if (!missing.is_empty() || !unknown.is_empty()) && entry.dynamic_schema_overrides.is_some() {
        let Some(served) = served_parameters(entry, &params) else {
            return ArgCheckResult::default();
        };
        params = served;
        (missing, unknown) = missing_and_unknown(entry, &params, args_obj);
    }
    let props = params
        .get("properties")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let valid = props.keys().cloned().collect::<Vec<_>>().join(", ");
    if !missing.is_empty() {
        let missing_formatted = missing
            .iter()
            .map(|k| with_choices(k, &props))
            .collect::<Vec<_>>()
            .join(", ");
        let refusal = tool_error(&format!(
            "{} is missing required argument(s): {missing_formatted}. The tool was NOT invoked. \
             Valid parameters: {valid}.",
            entry.name
        ));
        return ArgCheckResult {
            refusal: Some(refusal),
            unknown: Vec::new(),
            valid,
        };
    }
    ArgCheckResult {
        refusal: None,
        unknown,
        valid,
    }
}

/// Annotates `unknown` parameter names in `_warning` of a JSON-object string tool result;
/// any other result (non-JSON, non-object, multimodal) is returned unchanged.
#[must_use]
pub fn flag_unknown_args(
    result: ToolOutput,
    name: &str,
    unknown: &[String],
    valid: &str,
) -> ToolOutput {
    if unknown.is_empty() {
        return result;
    }
    let ToolOutput::Text(ref text) = result else {
        return result;
    };
    let Ok(Value::Object(mut payload)) = json_loads(text) else {
        return result;
    };
    let warning = format!(
        "{}: not a parameter of {name} and was probably ignored. Valid parameters: {valid}.",
        unknown.join(", ")
    );
    let previous = payload.get("_warning");
    let warning = match previous {
        Some(Value::String(previous)) if !previous.is_empty() => {
            if previous.contains(&warning) {
                return result;
            }
            format!("{previous}\n{warning}")
        }
        previous if is_truthy_json(previous) => return result,
        _ => warning,
    };
    payload.insert("_warning".to_owned(), Value::String(warning));
    ToolOutput::Text(python_json(&Value::Object(payload)))
}
