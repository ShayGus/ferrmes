//! Schema-guided tool argument type coercion.
//!
//! Ported from Hermes Agent v1.0.8 `tools/arg_coercion.py` (MIT, see `test-kit/HERMES-LICENSE`).
//! Repairs string-typed values emitted by models (`"42"` -> `42`, `"true"` -> `true`,
//! JSON-encoded arrays/objects, bare scalars for array schemas, type-less `anyOf`/`oneOf`
//! unions, sanitized property-key unrenaming) conservatively, keeping originals on ambiguity.

use std::{borrow::Cow, collections::HashSet, ptr, sync::LazyLock};

use regex::Regex;
use serde_json::{Map, Number, Value};
use tracing::{debug, info, warn};

use crate::{
    json_fmt::{compile_regex, json_loads, python_type_name, strip},
    registry::ToolRegistry,
    results::is_truthy_value,
    schema_sanitizer::{ResolvedSchema, unrename_tool_args},
};

static DECIMAL_DIGIT: LazyLock<Regex> = LazyLock::new(|| compile_regex(r"^\p{Nd}$"));

#[derive(Clone, Debug, PartialEq, Eq)]
enum ExpectedType {
    Single(String),
    List(Vec<String>),
}

impl ExpectedType {
    fn is_single(&self, target: &str) -> bool {
        matches!(self, Self::Single(s) if s == target)
    }
}

/// Coerces string-typed arguments against `tool_name`'s schema from `registry`.
#[must_use]
pub fn coerce_tool_args_with_registry(
    registry: &ToolRegistry,
    tool_name: &str,
    args: Value,
) -> Value {
    let schema = registry.get_schema(tool_name);
    coerce_tool_args(tool_name, args, schema.as_ref())
}

/// Coerces string-typed arguments to their JSON-Schema types; originals are kept on failure.
#[must_use]
pub fn coerce_tool_args(tool_name: &str, args: Value, schema: Option<&Value>) -> Value {
    let Some(args_obj) = args.as_object() else {
        return args;
    };
    if args_obj.is_empty() {
        return args;
    }
    let Some(parameters) = schema
        .and_then(|s| s.get("parameters"))
        .filter(|p| p.is_object())
    else {
        return args;
    };
    let Some(properties) = parameters.get("properties").and_then(Value::as_object) else {
        return args;
    };
    if properties.is_empty() {
        return args;
    }

    let unrenamed = unrename_tool_args(parameters, &args);
    let Value::Object(mut out) = unrenamed else {
        return args;
    };

    let keys: Vec<String> = out.keys().cloned().collect();
    for key in keys {
        let Some(prop_schema) = properties
            .get(&key)
            .filter(|schema| schema.as_object().is_some_and(|map| !map.is_empty()))
            .and_then(|schema| ResolvedSchema::follow(schema, parameters))
        else {
            continue;
        };
        let Some(value) = out.get(&key) else {
            continue;
        };
        if let Some(coerced) = coerce_arg(tool_name, &key, value, &prop_schema, parameters) {
            out.insert(key, coerced);
        }
    }

    Value::Object(out)
}

/// `None` when the value stays as the model sent it.
fn coerce_arg(
    tool_name: &str,
    key: &str,
    value: &Value,
    schema: &ResolvedSchema<'_>,
    root_schema: &Value,
) -> Option<Value> {
    let expected = extract_expected_type(schema, root_schema);
    let expects = |kind| expected.as_ref().is_some_and(|e| e.is_single(kind));
    match value {
        Value::Null => None,
        Value::Array(_) => {
            expects("array").then(|| normalize_json_strings_for_schema(value, schema, root_schema))
        }
        // A string goes through the coercion first, so that a JSON array is parsed and a nullable "null" does not
        // become ["null"].
        Value::String(text) if expects("array") => {
            let coerced = coerce_value(text, expected.as_ref(), schema);
            if coerced.is_some() {
                return coerced;
            }
            if strip(text).starts_with('[') {
                warn!(
                    target: "model_tools",
                    "coerce_tool_args: {tool_name}.{key} looks like a JSON array string but could not be parsed — \
                     model may have emitted a JSON-encoded string instead of a native array. Falling back to \
                     single-element list."
                );
            }
            info!(
                target: "model_tools",
                "coerce_tool_args: wrapped bare string in list for {tool_name}.{key}"
            );
            Some(Value::Array(vec![value.clone()]))
        }
        _ if expects("array") => {
            info!(
                target: "model_tools",
                "coerce_tool_args: wrapped bare {} in list for {tool_name}.{key}",
                python_type_name(value)
            );
            Some(Value::Array(vec![value.clone()]))
        }
        Value::Object(_) => {
            expects("object").then(|| normalize_json_strings_for_schema(value, schema, root_schema))
        }
        Value::String(text) => {
            let coerced = coerce_value(text, expected.as_ref(), schema)?;
            if coerced.is_array() || coerced.is_object() {
                return Some(normalize_json_strings_for_schema(
                    &coerced,
                    schema,
                    root_schema,
                ));
            }
            Some(coerced)
        }
        Value::Bool(_) | Value::Number(_) => None,
    }
}

fn extract_expected_type(schema: &ResolvedSchema<'_>, root_schema: &Value) -> Option<ExpectedType> {
    match schema.get("type") {
        Some(Value::String(kind)) if !kind.is_empty() => Some(ExpectedType::Single(kind.clone())),
        Some(Value::Array(kinds)) if !kinds.is_empty() => {
            let kinds = kinds.iter().filter_map(Value::as_str);
            Some(ExpectedType::List(kinds.map(str::to_owned).collect()))
        }
        // Any other type is unknown, and an unknown type changes no text. Only an empty one leads to the union.
        Some(other) if is_truthy_value(other) => None,
        _ => union_branch_types(schema, root_schema),
    }
}

fn union_branch_types(schema: &ResolvedSchema<'_>, root_schema: &Value) -> Option<ExpectedType> {
    let branches = ["anyOf", "oneOf"].into_iter().find_map(|union_key| {
        schema
            .get(union_key)
            .and_then(Value::as_array)
            .filter(|branches| !branches.is_empty())
    })?;
    let mut types: Vec<String> = Vec::new();
    for branch in branches {
        let kind = ResolvedSchema::follow(branch, root_schema)?
            .get("type")
            .and_then(Value::as_str)
            .filter(|kind| *kind != "string")?;
        if !types.iter().any(|known| known == kind) {
            types.push(kind.to_owned());
        }
    }
    if types.len() == 1 {
        types.pop().map(ExpectedType::Single)
    } else {
        Some(ExpectedType::List(types))
    }
}

/// True when `schema` permits the JSON type `kind` through `type` or any branch below it.
///
/// Hermes walks every path and stops where a path meets itself. A path without a repeat leads to each place that any
/// path reaches, so one visit per place gives the same answer, and a schema that refers to itself costs no more.
fn schema_accepts_kind(schema: &ResolvedSchema<'_>, kind: &str, root_schema: &Value) -> bool {
    let mut seen: HashSet<*const Value> = HashSet::new();
    let mut waiting = vec![schema.clone()];
    while let Some(schema) = waiting.pop() {
        let is_accepted = match schema.get("type") {
            Some(Value::String(own)) => own == kind,
            Some(Value::Array(kinds)) => kinds.iter().any(|own| own.as_str() == Some(kind)),
            _ => false,
        };
        if is_accepted {
            return true;
        }
        let branches = ["anyOf", "oneOf", "allOf"]
            .into_iter()
            .filter_map(|union_key| schema.get(union_key)?.as_array())
            .flatten();
        for branch in branches {
            if seen.insert(ptr::from_ref(branch)) {
                waiting.extend(ResolvedSchema::follow(branch, root_schema));
            }
        }
    }
    false
}

fn normalize_json_strings_for_schema(
    value: &Value,
    schema: &ResolvedSchema<'_>,
    root_schema: &Value,
) -> Value {
    let value = match value {
        Value::String(text) => match parse_json_container(text, schema, root_schema) {
            Some(parsed) => Cow::Owned(parsed),
            None => return value.clone(),
        },
        other => Cow::Borrowed(other),
    };
    match value.as_ref() {
        Value::Array(items) => {
            let Some(of_item) = schema
                .get("items")
                .and_then(|items| ResolvedSchema::follow(items, root_schema))
            else {
                return value.into_owned();
            };
            let items = items
                .iter()
                .map(|item| normalize_json_strings_for_schema(item, &of_item, root_schema));
            Value::Array(items.collect())
        }
        Value::Object(map) => {
            let Some(props) = schema.get("properties").and_then(Value::as_object) else {
                return value.into_owned();
            };
            let fields = map.iter().map(|(name, field)| {
                let field = props
                    .get(name)
                    .and_then(|of_field| ResolvedSchema::follow(of_field, root_schema))
                    .map_or_else(
                        || field.clone(),
                        |of_field| normalize_json_strings_for_schema(field, &of_field, root_schema),
                    );
                (name.clone(), field)
            });
            Value::Object(fields.collect::<Map<String, Value>>())
        }
        _ => value.into_owned(),
    }
}

/// The array or object in `text`, where the schema expects one. A field of type `string` that looks like JSON stays.
fn parse_json_container(
    text: &str,
    schema: &ResolvedSchema<'_>,
    root_schema: &Value,
) -> Option<Value> {
    let trimmed = strip(text);
    let expects_array = schema_accepts_kind(schema, "array", root_schema);
    let expects_object = schema_accepts_kind(schema, "object", root_schema);
    if !((expects_array && trimmed.starts_with('['))
        || (expects_object && trimmed.starts_with('{')))
    {
        return None;
    }
    let parsed = json_loads(trimmed).ok()?;
    ((parsed.is_array() && expects_array) || (parsed.is_object() && expects_object))
        .then_some(parsed)
}

/// Returns `Some(coerced)` when `value` was coerced, or `None` when the original string stays.
fn coerce_value(
    value: &str,
    expected: Option<&ExpectedType>,
    schema: &ResolvedSchema<'_>,
) -> Option<Value> {
    if allows_null(schema) && is_null_text(value) {
        return Some(Value::Null);
    }
    match expected? {
        ExpectedType::List(types) => types.iter().find_map(|t| coerce_scalar(value, t)),
        ExpectedType::Single(t) => coerce_scalar(value, t),
    }
}

fn is_null_text(value: &str) -> bool {
    strip(value).eq_ignore_ascii_case("null")
}

fn coerce_scalar(value: &str, expected_type: &str) -> Option<Value> {
    match expected_type {
        "integer" => coerce_number(value, true),
        "number" => coerce_number(value, false),
        "boolean" => coerce_boolean(value),
        "array" => coerce_json(value, true),
        "object" => coerce_json(value, false),
        "null" => is_null_text(value).then_some(Value::Null),
        _ => None,
    }
}

/// True when a JSON Schema fragment explicitly permits `null`.
#[must_use]
pub fn schema_allows_null(schema: &Value) -> bool {
    ResolvedSchema::unfollowed(schema).is_some_and(|schema| allows_null(&schema))
}

fn allows_null(schema: &ResolvedSchema<'_>) -> bool {
    let is_null = |kind: &Value| kind.as_str() == Some("null");
    let has_null_type = match schema.get("type") {
        Some(Value::Array(kinds)) => kinds.iter().any(is_null),
        Some(kind) => is_null(kind),
        None => false,
    };
    has_null_type
        || schema.get("nullable") == Some(&Value::Bool(true))
        || ["anyOf", "oneOf"].into_iter().any(|union_key| {
            let branches = schema.get(union_key).and_then(Value::as_array);
            branches.is_some_and(|branches| {
                branches
                    .iter()
                    .any(|branch| branch.get("type").is_some_and(is_null))
            })
        })
}

fn coerce_json(value: &str, expect_array: bool) -> Option<Value> {
    let expected_name = if expect_array { "list" } else { "dict" };
    match json_loads(value) {
        Ok(parsed) => {
            if (expect_array && parsed.is_array()) || (!expect_array && parsed.is_object()) {
                debug!(
                    target: "model_tools",
                    "coerce_tool_args: coerced string to {expected_name} via json.loads"
                );
                Some(parsed)
            } else {
                // `json_loads` has null for `NaN` and `Infinity`, which are numbers in Python.
                let is_nan_or_infinity = parsed.is_null() && strip(value) != "null";
                let found = if is_nan_or_infinity {
                    "float"
                } else {
                    python_type_name(&parsed)
                };
                warn!(
                    target: "model_tools",
                    "coerce_tool_args: JSON-parsed value is {found}, expected {expected_name} — skipping coercion"
                );
                None
            }
        }
        Err(err) => {
            warn!(
                target: "model_tools",
                "coerce_tool_args: failed to parse string as JSON for expected type {expected_name}: {err}"
            );
            None
        }
    }
}

fn coerce_boolean(value: &str) -> Option<Value> {
    let text = strip(value);
    if text.eq_ignore_ascii_case("true") {
        Some(Value::Bool(true))
    } else if text.eq_ignore_ascii_case("false") {
        Some(Value::Bool(false))
    } else {
        None
    }
}

/// Python reads the decimal digits of every script as numbers.
fn with_ascii_digits(text: &str) -> Cow<'_, str> {
    if text.is_ascii() {
        return Cow::Borrowed(text);
    }
    text.chars()
        .map(|ch| ascii_digit(ch).unwrap_or(ch))
        .collect()
}

/// Unicode encodes the digits of each script as ten characters in a row from zero to nine. So the count of digits
/// right before a digit gives its value.
fn ascii_digit(ch: char) -> Option<char> {
    let is_digit = |ch: char| DECIMAL_DIGIT.is_match(ch.encode_utf8(&mut [0; 4]));
    if !is_digit(ch) {
        return None;
    }
    let digits_before = (1..=u32::from(ch))
        .map_while(|distance| char::from_u32(u32::from(ch) - distance))
        .take_while(|before| is_digit(*before))
        .count();
    char::from_digit(u32::try_from(digits_before % 10).ok()?, 10)
}

/// Strips Python numeric underscores only when syntactically valid (no leading/trailing/adjacent
/// underscores around signs, dots, or exponent).
fn strip_python_underscores(s: &str) -> Option<String> {
    if !s.contains('_') {
        return Some(s.to_owned());
    }
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'_' {
            let prev = i.checked_sub(1).and_then(|j| bytes.get(j)).copied();
            let next = bytes.get(i + 1).copied();
            if !prev.is_some_and(|c| c.is_ascii_digit())
                || !next.is_some_and(|c| c.is_ascii_digit())
            {
                return None;
            }
            continue;
        }
        out.push(char::from(b));
    }
    Some(out)
}

fn parse_i64_or_u64(cleaned: &str) -> Option<Number> {
    if let Ok(n) = cleaned.parse::<i64>() {
        return Some(Number::from(n));
    }
    if let Ok(n) = cleaned.parse::<u64>() {
        return Some(Number::from(n));
    }
    None
}

/// Exact integer value spelled by a decimal or scientific literal (e.g. `"1e3"`, `"2.0"`,
/// `"9007199254740993e0"`), matching Python's `_exact_integer` using `Decimal`.
/// Returns `None` for non-integers like `"1.5"` or underflows like `"1e-500"`.
fn parse_exact_decimal_integer(trimmed: &str) -> Option<Number> {
    if trimmed.is_empty() {
        return None;
    }
    let (neg, rest) = if let Some(r) = trimmed.strip_prefix('-') {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix('+') {
        (false, r)
    } else {
        (false, trimmed)
    };
    if rest.is_empty() {
        return None;
    }
    let (mantissa, exp): (&str, i64) = match rest.find(['e', 'E']) {
        Some(idx) => {
            let exp_part = &rest[idx + 1..];
            let parsed_exp = exp_part.parse::<i64>().ok()?;
            (&rest[..idx], parsed_exp)
        }
        None => (rest, 0),
    };
    let (int_part, frac_part) = match mantissa.split_once('.') {
        Some((i, f)) => (i, f),
        None => (mantissa, ""),
    };
    if (int_part.is_empty() && frac_part.is_empty())
        || !int_part.bytes().all(|b| b.is_ascii_digit())
        || !frac_part.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }

    let mut digits = String::with_capacity(int_part.len() + frac_part.len());
    digits.push_str(int_part);
    digits.push_str(frac_part);
    // Strip leading zeros.
    let trimmed_digits = digits.trim_start_matches('0');
    if trimmed_digits.is_empty() {
        return Some(Number::from(0));
    }
    let frac_len = i64::try_from(frac_part.len()).ok()?;
    let scale = exp.checked_sub(frac_len)?;

    let integer_digits = if scale >= 0 {
        let trailing_zeros = usize::try_from(scale).ok()?;
        if trimmed_digits.len().saturating_add(trailing_zeros) > 30 {
            // Outside JSON i64/u64 range.
            return None;
        }
        let mut s = String::with_capacity(trimmed_digits.len() + trailing_zeros);
        s.push_str(trimmed_digits);
        for _ in 0..trailing_zeros {
            s.push('0');
        }
        s
    } else {
        let drop_count = usize::try_from(scale.checked_neg()?).ok()?;
        if drop_count > trimmed_digits.len() {
            return None;
        }
        let split = trimmed_digits.len() - drop_count;
        if trimmed_digits[split..].bytes().any(|b| b != b'0') {
            return None;
        }
        if split == 0 {
            return Some(Number::from(0));
        }
        trimmed_digits[..split].to_owned()
    };

    if neg {
        let signed = format!("-{integer_digits}");
        signed.parse::<i64>().ok().map(Number::from)
    } else {
        parse_i64_or_u64(&integer_digits)
    }
}

fn coerce_number(value: &str, integer_only: bool) -> Option<Value> {
    let digits = with_ascii_digits(strip(value));
    let cleaned = strip_python_underscores(&digits)?;
    if let Some(num) = parse_i64_or_u64(&cleaned) {
        return Some(Value::Number(num));
    }
    // `strip` takes the separators `\x1c` to `\x1f` away, and `trim` does not. Neither does `float`.
    if value.trim() != strip(value) {
        return None;
    }
    let Ok(f) = cleaned.parse::<f64>() else {
        return None;
    };
    if !f.is_finite() {
        return None;
    }
    if f.fract() == 0.0
        && let Some(exact) = parse_exact_decimal_integer(&cleaned)
    {
        return Some(Value::Number(exact));
    }
    if integer_only {
        None
    } else {
        Number::from_f64(f).map(Value::Number)
    }
}
