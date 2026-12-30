//! Tool JSON Schema sanitization and property-key unrenaming.
//!
//! Ported from Hermes Agent v1.0.8 `tools/schema_sanitizer.py` (MIT, see `test-kit/HERMES-LICENSE`).
//! Normalizes schemas for strict LLM backends (llama.cpp, Anthropic/Bedrock/Vertex, Fireworks,
//! Codex, xAI), renames provider-illegal property keys deterministically, and resolves local
//! RFC 6901 `$ref` pointers.

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use fancy_regex::Regex as FancyRegex;
use ferrmes_types::str_repr;
use percent_encoding::percent_decode_str;
use regex::Regex;
use serde_json::{Map, Value};
use tracing::{debug, info};

use crate::json_fmt::{compile_fancy_regex, compile_regex};

// A `$` of Python also matches before a line break at the end, so Hermes keeps such a key.
static PROP_KEY_RE: LazyLock<Regex> = LazyLock::new(|| compile_regex(r"^[a-zA-Z0-9_.-]{1,64}\n?$"));
static PROP_KEY_BAD_CHARS: LazyLock<Regex> = LazyLock::new(|| compile_regex(r"[^a-zA-Z0-9_.-]"));
static POINTER_INDEX: LazyLock<Regex> = LazyLock::new(|| compile_regex(r"^(?:0|[1-9][0-9]*)$"));
static BAD_POINTER_ESCAPE: LazyLock<FancyRegex> =
    LazyLock::new(|| compile_fancy_regex(r"~(?![01])"));

const UNION_KEYS: [&str; 2] = ["anyOf", "oneOf"];
const UNION_META_KEYS: [&str; 4] = ["title", "description", "default", "examples"];
const REF_FORBIDDEN_SIBLINGS: [&str; 1] = ["default"];
const TOP_LEVEL_FORBIDDEN_KEYS: [&str; 5] = ["allOf", "anyOf", "oneOf", "enum", "not"];
const BARE_TYPE_NAMES: [&str; 7] = [
    "object", "string", "number", "integer", "boolean", "array", "null",
];
const NON_SCHEMA_LIST_KEYS: [&str; 4] = ["required", "enum", "examples", "dependentRequired"];
const SCHEMA_MAP_KEYS: [&str; 5] = [
    "properties",
    "$defs",
    "definitions",
    "patternProperties",
    "dependentSchemas",
];
const SCHEMA_CHILD_KEYS: [&str; 15] = [
    "items",
    "additionalItems",
    "additionalProperties",
    "unevaluatedItems",
    "unevaluatedProperties",
    "contains",
    "propertyNames",
    "not",
    "if",
    "then",
    "else",
    "anyOf",
    "oneOf",
    "allOf",
    "prefixItems",
];
const STRIP_ON_RECOVERY_KEYS: [&str; 2] = ["pattern", "format"];
const SCHEMA_MARKERS: [&str; 4] = ["type", "anyOf", "oneOf", "allOf"];

fn empty_object() -> Value {
    let mut map = Map::new();
    map.insert("type".to_owned(), Value::String("object".to_owned()));
    map.insert("properties".to_owned(), Value::Object(Map::new()));
    map.insert("required".to_owned(), Value::Array(Vec::new()));
    Value::Object(map)
}

fn rewrite_bottom_up(schema: &Value, f: &impl Fn(Map<String, Value>) -> Value) -> Value {
    match schema {
        Value::Array(items) => {
            Value::Array(items.iter().map(|i| rewrite_bottom_up(i, f)).collect())
        }
        Value::Object(map) => {
            let mut next = Map::with_capacity(map.len());
            for (k, v) in map {
                next.insert(k.clone(), rewrite_bottom_up(v, f));
            }
            f(next)
        }
        other => other.clone(),
    }
}

/// Deterministically maps an arbitrary property key to a provider-conforming key (`^[a-zA-Z0-9_.-]{1,64}$`).
#[must_use]
pub fn sanitize_property_key(key: &str) -> String {
    let replaced = PROP_KEY_BAD_CHARS.replace_all(key, "_");
    let truncated: String = replaced.chars().take(64).collect();
    if truncated.is_empty() {
        "param".to_owned()
    } else {
        truncated
    }
}

fn rename_property_keys(props: &Map<String, Value>, path: &str) -> HashMap<String, String> {
    let mut renames = HashMap::new();
    let mut taken: HashSet<String> = props
        .keys()
        .filter(|k| PROP_KEY_RE.is_match(k))
        .cloned()
        .collect();
    for key in props.keys().filter(|k| !PROP_KEY_RE.is_match(k)) {
        let base = sanitize_property_key(key);
        let mut candidate = base.clone();
        let mut suffix: usize = 2;
        while taken.contains(&candidate) {
            let suffix_str = format!("_{suffix}");
            let prefix_len = 64usize.saturating_sub(suffix_str.len());
            let prefix: String = base.chars().take(prefix_len).collect();
            candidate = format!("{prefix}{suffix_str}");
            suffix += 1;
        }
        taken.insert(candidate.clone());
        debug!(
            target: "tools.schema_sanitizer",
            "schema_sanitizer[{path}]: renamed property key {} -> {} (provider key-pattern compat)",
            str_repr(key.as_str()),
            str_repr(candidate.as_str())
        );
        renames.insert(key.clone(), candidate);
    }
    renames
}

/// A schema with its document-local `$ref` followed, read without a copy.
///
/// The view holds the schema and each schema that a reference led to. It borrows from the document, so that the same
/// place in a schema that refers to itself keeps the same address, and a walk can see that it was there before.
#[derive(Clone, Debug)]
pub(crate) struct ResolvedSchema<'a> {
    referring: Vec<&'a Map<String, Value>>,
    /// Where the references end. It keeps a `$ref` that leads nowhere: remote, malformed, dangling or in a circle.
    last: &'a Map<String, Value>,
}

impl<'a> ResolvedSchema<'a> {
    /// `None` when `schema` is no JSON object.
    pub(crate) fn follow(schema: &'a Value, root_schema: &'a Value) -> Option<Self> {
        let mut view = Self::unfollowed(schema)?;
        let mut seen_refs: HashSet<&str> = HashSet::new();
        while let Some(reference) = view.last.get("$ref").and_then(Value::as_str)
            && !seen_refs.contains(reference)
            && let Some(target) = local_ref_target(reference, root_schema)
        {
            seen_refs.insert(reference);
            view.referring.push(view.last);
            view.last = target;
        }
        Some(view)
    }

    /// `None` when `schema` is no JSON object.
    pub(crate) fn unfollowed(schema: &'a Value) -> Option<Self> {
        Some(Self {
            referring: Vec::new(),
            last: schema.as_object()?,
        })
    }

    /// The keyword of the referenced schema, else the one beside the closest `$ref`.
    pub(crate) fn get(&self, key: &str) -> Option<&'a Value> {
        self.last.get(key).or_else(|| {
            (key != "$ref")
                .then(|| self.referring.iter().rev().find_map(|layer| layer.get(key)))
                .flatten()
        })
    }

    fn to_map(&self) -> Map<String, Value> {
        let mut combined = self.last.clone();
        for (key, value) in self.referring.iter().rev().copied().flatten() {
            if key != "$ref" && !combined.contains_key(key) {
                combined.insert(key.clone(), value.clone());
            }
        }
        combined
    }
}

/// The object at a document-local `$ref` (RFC 6901 JSON Pointer), or `None` when it leads to none.
fn local_ref_target<'a>(reference: &str, root_schema: &'a Value) -> Option<&'a Map<String, Value>> {
    root_schema.as_object()?;
    let pointer = percent_decode_str(reference.strip_prefix('#')?).decode_utf8_lossy();
    if !pointer.is_empty() && !pointer.starts_with('/') {
        return None;
    }
    let mut target = root_schema;
    for raw_token in pointer.split('/').skip(1) {
        if BAD_POINTER_ESCAPE.is_match(raw_token).unwrap_or(false) {
            return None;
        }
        let token = raw_token.replace("~1", "/").replace("~0", "~");
        target = match target {
            Value::Object(map) => map.get(&token)?,
            Value::Array(items) if POINTER_INDEX.is_match(&token) => {
                items.get(token.parse::<usize>().ok()?)?
            }
            _ => return None,
        };
    }
    target.as_object()
}

/// Follows a document-local `$ref` in `schema` against `root_schema` (RFC 6901 JSON Pointer).
///
/// Remote, malformed, cyclic, or dangling refs return `schema` unchanged. Sibling keywords are
/// preserved, with referenced schema keys winning on conflict.
#[must_use]
pub fn resolve_local_schema_ref(schema: &Value, root_schema: &Value) -> Value {
    ResolvedSchema::follow(schema, root_schema)
        .map_or_else(|| schema.clone(), |view| Value::Object(view.to_map()))
}

/// Maps sanitized property keys in model-emitted `args` back to the original registry wire names.
///
/// Recurses into nested objects and array items, following local `$ref`s. Unknown keys pass through.
#[must_use]
pub fn unrename_tool_args(params_schema: &Value, args: &Value) -> Value {
    ResolvedSchema::follow(params_schema, params_schema).map_or_else(
        || args.clone(),
        |schema| unrename_args(&schema, args, params_schema),
    )
}

fn unrename_args(schema: &ResolvedSchema<'_>, args: &Value, root_schema: &Value) -> Value {
    let (Some(props), Some(args_obj)) = (
        schema.get("properties").and_then(Value::as_object),
        args.as_object(),
    ) else {
        return args.clone();
    };
    let reverse: HashMap<String, String> = rename_property_keys(props, "<unrename>")
        .into_iter()
        .map(|(orig, renamed)| (renamed, orig))
        .collect();
    let mut out = Map::with_capacity(args_obj.len());
    for (key, value) in args_obj {
        let orig = reverse.get(key).unwrap_or(key);
        let sub = props
            .get(orig)
            .and_then(|sub| ResolvedSchema::follow(sub, root_schema));
        let next_value = match (&sub, value) {
            (Some(sub), Value::Object(_)) => unrename_args(sub, value, root_schema),
            (Some(sub), Value::Array(items)) => sub
                .get("items")
                .and_then(|items| ResolvedSchema::follow(items, root_schema))
                .map_or_else(
                    || value.clone(),
                    |of_item| {
                        let items = items
                            .iter()
                            .map(|item| unrename_args(&of_item, item, root_schema));
                        Value::Array(items.collect())
                    },
                ),
            _ => value.clone(),
        };
        out.insert(orig.clone(), next_value);
    }
    Value::Object(out)
}

/// Returns deep-copied OpenAI-format tool definitions with sanitized parameter schemas.
#[must_use]
pub fn sanitize_tool_schemas(tools: &[Value]) -> Vec<Value> {
    tools.iter().map(sanitize_single_tool).collect()
}

fn sanitize_single_tool(tool: &Value) -> Value {
    let mut out = tool.clone();
    let Some(fn_obj) = out.get_mut("function").and_then(Value::as_object_mut) else {
        return out;
    };
    let Some(params) = fn_obj.get("parameters").cloned() else {
        fn_obj.insert("parameters".to_owned(), empty_object());
        return out;
    };
    if !params.is_object() {
        fn_obj.insert("parameters".to_owned(), empty_object());
        return out;
    }
    let name = fn_obj
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("<tool>")
        .to_owned();
    let sanitized = sanitize_node(&params, &name);
    let mut top = match sanitized {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    top.insert("type".to_owned(), Value::String("object".to_owned()));
    if !top.get("properties").is_some_and(Value::is_object) {
        top.insert("properties".to_owned(), Value::Object(Map::new()));
    }
    if !top.get("required").is_some_and(Value::is_array) {
        top.insert("required".to_owned(), Value::Array(Vec::new()));
    }
    let top_val = strip_nullable_unions(&Value::Object(top), true);
    let top_val = strip_top_level_combinators(&top_val, &name);
    let top_val = strip_ref_siblings(&top_val);
    fn_obj.insert("parameters".to_owned(), top_val);
    out
}

fn strip_ref_siblings(node: &Value) -> Value {
    rewrite_bottom_up(node, &|mut obj| {
        if obj.contains_key("$ref") {
            for key in REF_FORBIDDEN_SIBLINGS {
                obj.shift_remove(key);
            }
        }
        Value::Object(obj)
    })
}

fn strip_top_level_combinators(params: &Value, path: &str) -> Value {
    let Some(obj) = params.as_object() else {
        return params.clone();
    };
    let mut out = obj.clone();
    for key in TOP_LEVEL_FORBIDDEN_KEYS {
        if out.shift_remove(key).is_some() {
            debug!(
                target: "tools.schema_sanitizer",
                "schema_sanitizer[{path}]: stripped top-level {} combinator from tool parameters \
                 (strict-backend compat)",
                str_repr(key)
            );
        }
    }
    Value::Object(out)
}

fn is_null_branch(item: &Value) -> bool {
    item.as_object()
        .and_then(|o| o.get("type"))
        .and_then(Value::as_str)
        == Some("null")
}

fn carry_union_meta(
    outer: &Map<String, Value>,
    replacement: &mut Map<String, Value>,
    skip_default_on_ref: bool,
) {
    let has_ref = replacement.contains_key("$ref");
    for meta_key in UNION_META_KEYS {
        if let Some(val) = outer.get(meta_key)
            && !replacement.contains_key(meta_key)
            && !(skip_default_on_ref && meta_key == "default" && has_ref)
        {
            replacement.insert(meta_key.to_owned(), val.clone());
        }
    }
}

/// Collapses `anyOf`/`oneOf` nullable unions with a single non-null branch to that branch.
#[must_use]
pub fn strip_nullable_unions(schema: &Value, keep_nullable_hint: bool) -> Value {
    fn collapse_map(stripped: Map<String, Value>, keep_nullable_hint: bool) -> Value {
        for key in UNION_KEYS {
            let Some(variants) = stripped.get(key).and_then(Value::as_array) else {
                continue;
            };
            let non_null: Vec<&Value> = variants.iter().filter(|i| !is_null_branch(i)).collect();
            if non_null.len() == 1 && non_null.len() != variants.len() {
                let mut replacement = non_null[0].as_object().cloned().unwrap_or_default();
                if keep_nullable_hint && !replacement.contains_key("nullable") {
                    replacement.insert("nullable".to_owned(), Value::Bool(true));
                }
                carry_union_meta(&stripped, &mut replacement, true);
                let val = Value::Object(replacement);
                return rewrite_bottom_up(&val, &|m| collapse_map(m, keep_nullable_hint));
            }
        }
        Value::Object(stripped)
    }

    rewrite_bottom_up(schema, &|m| collapse_map(m, keep_nullable_hint))
}

fn const_branch_type(branch: &Value) -> Option<&'static str> {
    let obj = branch.as_object()?;
    let const_val = obj.get("const")?;
    for key in obj.keys() {
        if !matches!(key.as_str(), "const" | "type" | "title" | "description") {
            return None;
        }
    }
    let json_type = match const_val {
        Value::Bool(_) => "boolean",
        Value::Number(n) if n.is_i64() || n.is_u64() => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        _ => return None,
    };
    match obj.get("type") {
        None | Some(Value::Null) => Some(json_type),
        Some(Value::String(t)) if t == json_type => Some(json_type),
        _ => None,
    }
}

/// Collapses `anyOf`/`oneOf` unions of same-typed primitive `const` branches into `enum`.
#[must_use]
pub fn collapse_const_unions(schema: &Value) -> Value {
    rewrite_bottom_up(schema, &|out| {
        for key in UNION_KEYS {
            let Some(variants) = out.get(key).and_then(Value::as_array) else {
                continue;
            };
            if variants.is_empty() {
                continue;
            }
            let mut null_count = 0usize;
            let mut const_branches: Vec<&Value> = Vec::new();
            for item in variants {
                let is_pure_null = is_null_branch(item)
                    && !item.as_object().is_some_and(|o| o.contains_key("const"));
                if is_pure_null {
                    null_count += 1;
                } else {
                    const_branches.push(item);
                }
            }
            if null_count > 1 || const_branches.is_empty() {
                continue;
            }
            let mut expected_type: Option<&'static str> = None;
            let mut all_match = true;
            for branch in &const_branches {
                if let Some(t) = const_branch_type(branch) {
                    match expected_type {
                        None => expected_type = Some(t),
                        Some(prev) if prev == t => {}
                        Some(_) => {
                            all_match = false;
                            break;
                        }
                    }
                } else {
                    all_match = false;
                    break;
                }
            }
            if !all_match {
                continue;
            }
            let Some(branch_type) = expected_type else {
                continue;
            };
            let mut replacement = Map::new();
            replacement.insert("type".to_owned(), Value::String(branch_type.to_owned()));
            let enum_values: Vec<Value> = const_branches
                .iter()
                .filter_map(|b| b.get("const").cloned())
                .collect();
            replacement.insert("enum".to_owned(), Value::Array(enum_values));
            if null_count > 0 {
                replacement.insert("nullable".to_owned(), Value::Bool(true));
            }
            carry_union_meta(&out, &mut replacement, false);
            return Value::Object(replacement);
        }
        Value::Object(out)
    })
}

/// Normalizes a JSON Schema `type: [...]` array into `out`.
pub fn normalize_type_array(value: &[Value], out: &mut Map<String, Value>) {
    let has_null = value.iter().any(|v| v.as_str() == Some("null"));
    let non_null: Vec<&str> = value
        .iter()
        .filter_map(Value::as_str)
        .filter(|t| *t != "null")
        .collect();
    if non_null.is_empty() {
        out.insert(
            "type".to_owned(),
            Value::String(if has_null { "null" } else { "object" }.to_owned()),
        );
        return;
    }
    if non_null.len() == 1 {
        out.insert("type".to_owned(), Value::String(non_null[0].to_owned()));
    } else {
        let branches: Vec<Value> = non_null
            .into_iter()
            .map(|t| {
                let mut m = Map::new();
                m.insert("type".to_owned(), Value::String(t.to_owned()));
                Value::Object(m)
            })
            .collect();
        out.insert("anyOf".to_owned(), Value::Array(branches));
    }
    if has_null && !out.contains_key("nullable") {
        out.insert("nullable".to_owned(), Value::Bool(true));
    }
}

fn sanitize_node(node: &Value, path: &str) -> Value {
    match node {
        Value::String(s) => {
            if BARE_TYPE_NAMES.contains(&s.as_str()) {
                debug!(
                    target: "tools.schema_sanitizer",
                    "schema_sanitizer[{path}]: replacing bare-string schema '{s}' with {{'type': '{s}'}}"
                );
                if s == "object" {
                    empty_object()
                } else {
                    let mut m = Map::new();
                    m.insert("type".to_owned(), Value::String(s.clone()));
                    Value::Object(m)
                }
            } else {
                debug!(
                    target: "tools.schema_sanitizer",
                    "schema_sanitizer[{path}]: replacing non-schema string {} with empty object schema",
                    str_repr(s.as_str())
                );
                empty_object()
            }
        }
        Value::Array(items) => Value::Array(
            items
                .iter()
                .enumerate()
                .map(|(i, item)| sanitize_node(item, &format!("{path}[{i}]")))
                .collect(),
        ),
        Value::Object(obj) => sanitize_object_node(obj, path),
        other => other.clone(),
    }
}

fn sanitize_object_node(obj: &Map<String, Value>, path: &str) -> Value {
    let props_in = obj.get("properties").and_then(Value::as_object);
    let prop_renames =
        props_in.map_or_default(|p| rename_property_keys(p, &format!("{path}.properties")));

    let mut out = Map::with_capacity(obj.len());
    for (key, value) in obj {
        sanitize_object_entry(key, value, path, &prop_renames, &mut out);
    }
    lift_boolean_required(props_in, &prop_renames, &mut out);
    finalize_object_required(&mut out);
    Value::Object(out)
}

fn sanitize_object_entry(
    key: &str,
    value: &Value,
    path: &str,
    prop_renames: &HashMap<String, String>,
    out: &mut Map<String, Value>,
) {
    if key == "type"
        && let Some(arr) = value.as_array()
    {
        normalize_type_array(arr, out);
    } else if SCHEMA_MAP_KEYS.contains(&key)
        && let Some(sub_map) = value.as_object()
    {
        let mut next_map = Map::with_capacity(sub_map.len());
        for (k, v) in sub_map {
            let renamed_key = if key == "properties" {
                prop_renames.get(k).unwrap_or(k)
            } else {
                k
            };
            next_map.insert(
                renamed_key.clone(),
                sanitize_node(v, &format!("{path}.{key}.{renamed_key}")),
            );
        }
        out.insert(key.to_owned(), Value::Object(next_map));
    } else if key == "dependencies"
        && let Some(sub_map) = value.as_object()
    {
        let mut next_map = Map::with_capacity(sub_map.len());
        for (k, v) in sub_map {
            let val = if v.is_object() {
                sanitize_node(v, &format!("{path}.{key}.{k}"))
            } else {
                v.clone()
            };
            next_map.insert(k.clone(), val);
        }
        out.insert(key.to_owned(), Value::Object(next_map));
    } else if matches!(key, "items" | "additionalProperties") {
        let val = if value.is_boolean() {
            value.clone()
        } else {
            sanitize_node(value, &format!("{path}.{key}"))
        };
        out.insert(key.to_owned(), val);
    } else if NON_SCHEMA_LIST_KEYS.contains(&key) {
        if key == "required" && value.is_boolean() {
            return;
        }
        if key == "required"
            && !prop_renames.is_empty()
            && let Some(arr) = value.as_array()
        {
            let remapped: Vec<Value> = arr
                .iter()
                .map(|r| match r.as_str() {
                    Some(s) => Value::String(
                        prop_renames
                            .get(s)
                            .map_or_else(|| s.to_owned(), Clone::clone),
                    ),
                    None => r.clone(),
                })
                .collect();
            out.insert(key.to_owned(), Value::Array(remapped));
        } else {
            out.insert(key.to_owned(), value.clone());
        }
    } else if SCHEMA_CHILD_KEYS.contains(&key) {
        out.insert(
            key.to_owned(),
            sanitize_node(value, &format!("{path}.{key}")),
        );
    } else {
        out.insert(key.to_owned(), value.clone());
    }
}

fn lift_boolean_required(
    props_in: Option<&Map<String, Value>>,
    prop_renames: &HashMap<String, String>,
    out: &mut Map<String, Value>,
) {
    let Some(props) = props_in else {
        return;
    };
    let lifted: Vec<String> = props
        .iter()
        .filter_map(|(k, v)| {
            let is_req = v.as_object()?.get("required")?.as_bool()?;
            if is_req {
                Some(prop_renames.get(k).unwrap_or(k).clone())
            } else {
                None
            }
        })
        .collect();
    if !lifted.is_empty() {
        let mut req = out
            .get("required")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for key in lifted {
            let val = Value::String(key);
            if !req.contains(&val) {
                req.push(val);
            }
        }
        out.insert("required".to_owned(), Value::Array(req));
    }
}

fn finalize_object_required(out: &mut Map<String, Value>) {
    if out.get("type").and_then(Value::as_str) != Some("object") {
        return;
    }
    if !out.get("properties").is_some_and(Value::is_object) {
        out.insert("properties".to_owned(), Value::Object(Map::new()));
    }
    let prop_keys: HashSet<String> = out
        .get("properties")
        .and_then(Value::as_object)
        .map_or_default(|m| m.keys().cloned().collect());
    let filtered_required: Vec<Value> = out
        .get("required")
        .and_then(Value::as_array)
        .map_or_default(|arr| {
            arr.iter()
                .filter(|item| item.as_str().is_some_and(|s| prop_keys.contains(s)))
                .cloned()
                .collect()
        });
    out.insert("required".to_owned(), Value::Array(filtered_required));
}

fn reactive_strip_walk(
    node: &mut Value,
    strip_node: &impl Fn(&mut Map<String, Value>) -> usize,
) -> usize {
    match node {
        Value::Object(map) => {
            let mut count = strip_node(map);
            for val in map.values_mut() {
                count += reactive_strip_walk(val, strip_node);
            }
            count
        }
        Value::Array(items) => items
            .iter_mut()
            .map(|item| reactive_strip_walk(item, strip_node))
            .sum(),
        _ => 0,
    }
}

fn reactive_strip(
    tools: &mut [Value],
    strip_node: impl Fn(&mut Map<String, Value>) -> usize,
    log_label: &str,
) -> usize {
    let mut stripped = 0usize;
    for tool in tools {
        let Some(obj) = tool.as_object_mut() else {
            continue;
        };
        if let Some(params) = obj
            .get_mut("function")
            .and_then(Value::as_object_mut)
            .and_then(|f| f.get_mut("parameters"))
            .filter(|v| v.is_object())
        {
            stripped += reactive_strip_walk(params, &strip_node);
        } else if let Some(params) = obj.get_mut("parameters").filter(|v| v.is_object()) {
            stripped += reactive_strip_walk(params, &strip_node);
        }
    }
    if stripped > 0 {
        info!(target: "tools.schema_sanitizer", "schema_sanitizer: stripped {stripped} {log_label}");
    }
    stripped
}

/// Reactively strips `pattern` and `format` keywords from schema nodes (llama.cpp grammar recovery).
///
/// Only strips beside `type`/`anyOf`/`oneOf`/`allOf` so a property literally named `"pattern"` stays.
pub fn strip_pattern_and_format(tools: &mut [Value]) -> usize {
    reactive_strip(
        tools,
        |node| {
            let is_schema = SCHEMA_MARKERS.iter().any(|k| node.contains_key(*k));
            if !is_schema {
                return 0;
            }
            let mut count = 0usize;
            for key in STRIP_ON_RECOVERY_KEYS {
                if node.shift_remove(key).is_some() {
                    count += 1;
                }
            }
            count
        },
        "pattern/format keyword(s) from tool schemas (llama.cpp grammar-parse recovery)",
    )
}

/// Reactively strips `enum` keywords containing `/` in any string value (xAI grammar recovery).
pub fn strip_slash_enum(tools: &mut [Value]) -> usize {
    reactive_strip(
        tools,
        |node| {
            let has_slash = node
                .get("enum")
                .and_then(Value::as_array)
                .is_some_and(|arr| {
                    arr.iter()
                        .any(|v| v.as_str().is_some_and(|s| s.contains('/')))
                });
            if has_slash {
                node.shift_remove("enum");
                1
            } else {
                0
            }
        },
        "enum keyword(s) containing '/' from tool schemas (xAI Responses grammar-compile recovery)",
    )
}
