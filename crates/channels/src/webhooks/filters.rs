//! Declarative route filters. Missing paths are distinct from JSON null,
//! and Python considers booleans numerically equal to 0 and 1.

use super::{
    script::resolve,
    value::{equal, repr, sorted, text, truth},
};
use crate::{
    python::{lines, os_error, strip},
    web_client::json::parse,
};
use serde_json::Value;
use std::{collections::HashMap, path::Path};
use tokio::fs;
use tracing::warn;

pub(super) const LOG: &str = "gateway.platforms.webhook_filters";

pub(super) struct Filters<'a> {
    pub root: &'a Path,
    pub variables: &'a HashMap<String, String>,
    pub payload: &'a Value,
    pub event: &'a Value,
    pub headers: &'a Value,
}

fn stringify(value: &Value) -> String {
    if value.is_object() || value.is_array() {
        sorted(value.clone(), false)
    } else {
        text(value)
    }
}

impl Filters<'_> {
    fn get(&self, path: &Value) -> Option<&Value> {
        let mut parts = strip(path.as_str()?)
            .split('.')
            .filter(|p| !p.is_empty())
            .peekable();
        let mut value = match *parts.peek()? {
            "event" | "event_type" => self.event,
            "headers" => self.headers,
            "payload" => self.payload.get("payload").unwrap_or(self.payload),
            _ => return descend(self.payload, parts),
        };
        parts.next();
        for part in parts {
            value = member(value, part)?;
        }
        Some(value)
    }

    pub(super) async fn matches(&self, filters: &Value) -> Result<bool, String> {
        if !truth(filters) {
            return Ok(true);
        }
        match filters {
            Value::Object(_) => self.spec(filters).await,
            Value::Array(items) => self.combine(items, true).await,
            _ => {
                warn!(target:LOG,"[webhook] filters must be a list or object");
                Ok(false)
            }
        }
    }

    async fn combine(&self, items: &[Value], all: bool) -> Result<bool, String> {
        for item in items {
            if Box::pin(self.spec(item)).await? != all {
                return Ok(!all);
            }
        }
        Ok(all)
    }

    async fn spec(&self, spec: &Value) -> Result<bool, String> {
        if !spec.is_object() {
            warn!(target:LOG,"[webhook] Ignoring invalid filter spec: {}",repr(spec));
            return Ok(false);
        }
        for (name, all) in [("all", true), ("any", false)] {
            if let Some(items) = spec.get(name) {
                return match items.as_array() {
                    Some(a) => self.combine(a, all).await,
                    None => Ok(false),
                };
            }
        }
        if let Some(item) = spec.get("not") {
            return Box::pin(self.spec(item)).await.map(|v| !v);
        }
        if !self.payload.is_object()
            && spec["field"]
                .as_str()
                .is_some_and(|s| !strip(s).trim_matches('.').is_empty())
        {
            return Err(format!(
                "'{}' object has no attribute 'get'",
                crate::python::json_type(self.payload)
            ));
        }
        let value = self.get(&spec["field"]);
        if let Some(e) = spec.get("exists") {
            return Ok(value.is_some() == truth(e));
        }
        if spec["missing"] == true {
            return Ok(value.is_none());
        }
        if let Some(other) = spec.get("equals") {
            return Ok(value.is_some_and(|v| equal(v, other)));
        }
        if let Some(other) = spec.get("not_equals") {
            return Ok(!value.is_some_and(|v| equal(v, other)));
        }
        if let Some(needle) = spec.get("contains") {
            if value.is_some_and(Value::is_object) && (needle.is_array() || needle.is_object()) {
                let kind = crate::python::json_type(needle);
                return Err(format!(
                    "cannot use '{kind}' as a dict key (unhashable type: '{kind}')"
                ));
            }
            return Ok(value.is_some_and(|v| match v {
                Value::Array(items) => items.iter().any(|i| equal(i, needle)),
                Value::Object(map) => needle.as_str().is_some_and(|name| map.contains_key(name)),
                _ => stringify(v).contains(&text(needle)),
            }));
        }
        if let Some(items) = spec.get("in") {
            return Ok(items.as_array().is_some_and(|items| contains(items, value)));
        }
        if let Some(path) = spec.get("in_file") {
            return Ok(contains(&self.load(path).await?, value));
        }
        if let Some(pattern) = spec.get("regex") {
            return Ok(value.is_some_and(|v| search(&text(pattern), &stringify(v))));
        }
        warn!(target:LOG,"[webhook] Filter spec has no supported operator: {}",repr(spec));
        Ok(false)
    }

    async fn load(&self, raw: &Value) -> Result<Vec<Value>, String> {
        let Some(path) = raw.as_str().map(strip).filter(|p| !p.is_empty()) else {
            return Ok(Vec::new());
        };
        let path = resolve(self.root, self.variables, path, false);
        let data = match fs::read(&path).await {
            Ok(s) => s,
            Err(error) => {
                let reason = error.raw_os_error().map_or_else(
                    || error.to_string(),
                    |n| format!("{}: '{}'", os_error(n), path.display()),
                );
                warn!(target:LOG,"[webhook] filter in_file read failed for {}: {reason}",path.display());
                return Ok(Vec::new());
            }
        };
        let bytes = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data);
        let raw =
            std::str::from_utf8(bytes).map_err(|error| crate::python::utf8_error(bytes, error))?;
        Ok(match parse(raw) {
            Ok(Value::Array(items)) => items,
            Ok(Value::Object(obj)) => obj.into_iter().map(|(key, _)| Value::String(key)).collect(),
            Ok(item) => vec![item],
            Err(_) => lines(raw)
                .map(strip)
                .filter(|s| !s.is_empty())
                .map(|s| Value::String(s.to_owned()))
                .collect(),
        })
    }
}

fn member<'a>(value: &'a Value, part: &str) -> Option<&'a Value> {
    if value.is_array() {
        let index = part
            .chars()
            .map(crate::python::decimal_digit)
            .collect::<Option<String>>()?;
        value.get(index.parse::<usize>().ok()?)
    } else {
        value.get(part)
    }
}

fn descend<'a, 'b>(
    mut value: &'a Value,
    parts: impl Iterator<Item = &'b str>,
) -> Option<&'a Value> {
    for part in parts {
        value = member(value, part)?;
    }
    Some(value)
}

fn contains(items: &[Value], value: Option<&Value>) -> bool {
    value.is_some_and(|v| items.iter().any(|item| equal(item, v)))
}

fn search(pattern: &str, haystack: &str) -> bool {
    match crate::python::pattern::compile(pattern, false)
        .and_then(|re| re.is_match(haystack).map_err(|error| error.to_string()))
    {
        Ok(matched) => matched,
        Err(error) => {
            warn!(target: LOG, "[webhook] Invalid webhook filter regex: {error}");
            false
        }
    }
}

#[test]
fn hermes_decimal_array_paths_work_with_and_without_payload_prefix() {
    let data = serde_json::json!({"items":["yes"]});
    let filters = Filters {
        root: Path::new("."),
        variables: &HashMap::new(),
        payload: &data,
        event: &Value::Null,
        headers: &Value::Null,
    };
    for path in ["items.０", "payload.items.٠"] {
        assert_eq!(filters.get(&Value::from(path)), Some(&Value::from("yes")));
    }
}

#[tokio::test]
async fn hermes_in_file_decode_errors_abort_even_a_negated_denylist() {
    let home = tempfile::tempdir().unwrap();
    let payload = serde_json::json!({"user":"abc"});
    let filters = Filters {
        root: home.path(),
        variables: &HashMap::new(),
        payload: &payload,
        event: &Value::Null,
        headers: &Value::Null,
    };
    let spec = serde_json::json!({"not":{"any":[{"all":[{"field":"user","in_file":"deny"}]}]}});
    assert!(filters.matches(&spec).await.unwrap());
    let path = home.path().join("deny");
    fs::write(&path, b"\xef\xbb\xbfabc\n").await.unwrap();
    assert!(!filters.matches(&spec).await.unwrap());
    fs::write(&path, b"abc\n\x80").await.unwrap();
    assert_eq!(
        filters.matches(&spec).await.unwrap_err(),
        "'utf-8' codec can't decode byte 0x80 in position 4: invalid start byte"
    );
}
