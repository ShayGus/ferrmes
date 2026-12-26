//! Render once over the configured template. Text inserted from a payload
//! cannot itself introduce another placeholder.

use super::{
    pattern,
    value::{pretty, text, truth},
};
use crate::python::strip;
use serde_json::{Map, Value};
use std::sync::LazyLock;

static KEY: LazyLock<regex::Regex> = LazyLock::new(|| pattern(r"\{([a-zA-Z0-9_.]+)\}"));

pub(super) struct Prompt<'a> {
    pub payload: &'a Value,
    pub event: &'a Value,
    pub name: &'a str,
}

fn truncate(s: &str, max: usize) -> &str {
    s.char_indices().nth(max).map_or(s, |(i, _)| &s[..i])
}

impl Prompt<'_> {
    pub(super) fn render(&self, template: &str) -> Result<String, ()> {
        if !self.event.is_string() && template.contains("{event_type}") {
            return Err(());
        }
        Ok(self.render_text(template))
    }

    fn render_text(&self, template: &str) -> String {
        if template.is_empty() {
            let raw = pretty(self.payload, true);
            return format!(
                "Webhook event '{}' on route '{}':\n\n\x60\x60\x60json\n{}\n\x60\x60\x60",
                text(self.event),
                self.name,
                truncate(&raw, 4000)
            );
        }
        KEY.replace_all(template, |caps: &regex::Captures<'_>| {
            let key = &caps[1];
            match key {
                "__raw__" => truncate(&pretty(self.payload, true), 4000).to_owned(),
                "event_type" => text(self.event),
                _ => {
                    let mut value = self.payload;
                    for part in key.split('.') {
                        let Some(next) = value.get(part) else {
                            return caps[0].to_owned();
                        };
                        value = next;
                    }
                    if value.is_array() || value.is_object() {
                        truncate(&pretty(value, true), 2000).to_owned()
                    } else {
                        text(value)
                    }
                }
            }
        })
        .into_owned()
    }

    pub(super) fn message(&self, route: &Value) -> Result<String, ()> {
        let template = route["prompt"].as_str().unwrap_or_default();
        if !route["mcp_event"].is_object()
            || !self.payload.is_object()
            || !template.contains("{data}")
        {
            return self.render(template);
        }
        let mut data = pretty(&self.payload["data"], false);
        let count = data.chars().count();
        if count > 32_000 {
            data = format!(
                "{}\n[truncated: the first 32,000 of {} characters]",
                truncate(&data, 32_000),
                commas(count)
            );
        }
        let mut parts = template.split("{data}");
        let mut out = String::new();
        if let Some(prefix) = parts.next()
            && !prefix.is_empty()
        {
            out = self.render(prefix)?;
        }
        for part in parts {
            out.push_str(&data);
            if !part.is_empty() {
                out.push_str(&self.render(part)?);
            }
        }
        Ok(out)
    }

    pub(super) fn extra(&self, values: &Value) -> Value {
        let blank = Prompt {
            payload: self.payload,
            event: &Value::String(String::new()),
            name: "",
        };
        let mut extra = Map::new();
        if let Some(values) = values.as_object() {
            for (name, value) in values {
                let rendered = if let Some(template) = value.as_str() {
                    Value::String(blank.render_text(template))
                } else {
                    value.clone()
                };
                extra.insert(name.clone(), rendered);
            }
        }
        Value::Object(extra)
    }

    pub(super) fn group_key(&self, key: &str) -> Result<Option<String>, ()> {
        let key = strip(key);
        let rendered = if key.contains('{') {
            self.render(key)
        } else {
            self.render(&format!("{{{key}}}"))
        }?;
        Ok((!KEY.is_match(&rendered)).then(|| format!("{}|{rendered}", self.name)))
    }
}

pub(super) fn event_name(payload: &Value, headers: &axum::http::HeaderMap) -> Option<Value> {
    for name in ["x-github-event", "x-gitlab-event"] {
        if let Some(value) = headers.get(name).filter(|s| !s.is_empty()) {
            return Some(Value::String(
                String::from_utf8_lossy(value.as_bytes()).into_owned(),
            ));
        }
    }
    let data = payload.as_object()?;
    Some(
        data.get("event_type")
            .filter(|v| truth(v))
            .or_else(|| data.get("type").filter(|v| truth(v)))
            .cloned()
            .unwrap_or_else(|| Value::String("unknown".to_owned())),
    )
}

fn commas(value: usize) -> String {
    if value < 1000 {
        value.to_string()
    } else {
        format!("{},{:03}", commas(value / 1000), value % 1000)
    }
}
