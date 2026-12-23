//! The text for the agent. A route has a template, and the parts in braces come from the event.

use serde_json::{Map, Value};

use crate::gateway::{
    python::{json_dumps_pretty, str_of},
    rules::{Answer, Rule, values::Plain},
};

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.webhook:WebhookAdapter._render_prompt",
        &[],
        |call| {
            let template: Option<String> = call.get("template")?;
            let Plain(payload) = call.get("payload")?;
            let event = Event {
                payload: &payload,
                kind: &call.get::<String>("event_type")?,
                route: &call.get::<String>("route_name")?,
            };
            Some(event.render(&template.unwrap_or_default()).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.webhook:WebhookAdapter._render_delivery_extra",
        &[],
        |call| {
            let (Plain(Value::Object(extra)), Plain(payload)) =
                (call.get("extra")?, call.get("payload")?)
            else {
                return None;
            };
            Answer::of(&Plain(render_target(extra, &payload).into()))
        },
    ),
];

/// The most letters of the whole event, and of one value of it.
const ALL_LETTERS: usize = 4000;
const VALUE_LETTERS: usize = 2000;

/// An event of a service.
pub(super) struct Event<'a> {
    pub(super) payload: &'a Value,
    pub(super) kind: &'a str,
    pub(super) route: &'a str,
}

impl Event<'_> {
    /// Fills a template. Without a template, the text has the whole event.
    pub(super) fn render(&self, template: &str) -> String {
        if template.is_empty() {
            return format!(
                "Webhook event '{}' on route '{}':\n\n```json\n{}\n```",
                self.kind,
                self.route,
                json_text(self.payload, ALL_LETTERS)
            );
        }
        let mut text = String::with_capacity(template.len());
        let mut rest = template;
        while let Some((before, name, after)) = next_name(rest) {
            text.push_str(before);
            text.push_str(&self.value(name));
            rest = after;
        }
        text + rest
    }

    /// What comes in the place of `{name}`. A name that the event does not have stays as it is.
    fn value(&self, name: &str) -> String {
        match name {
            "__raw__" => return json_text(self.payload, ALL_LETTERS),
            "event_type" => return self.kind.to_owned(),
            _ => {}
        }
        let missing = || format!("{{{name}}}");
        let mut parts = name.split('.');
        match parts.try_fold(self.payload, |value, part| value.as_object()?.get(part)) {
            Some(value @ (Value::Object(_) | Value::Array(_))) => json_text(value, VALUE_LETTERS),
            Some(value) => str_of(value),
            None => missing(),
        }
    }
}

/// The first `{name}` in a text, with the text before and after it.
fn next_name(text: &str) -> Option<(&str, &str, &str)> {
    let is_part = |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, '_' | '.');
    text.match_indices('{').find_map(|(place, _)| {
        let rest = &text[place + 1..];
        let after = rest.trim_start_matches(is_part);
        let name = &rest[..rest.len() - after.len()];
        let after = after.strip_prefix('}')?;
        (!name.is_empty()).then_some((&text[..place], name, after))
    })
}

/// Whether a filled template still has a name that the event does not have.
pub(super) fn has_name(text: &str) -> bool {
    next_name(text).is_some()
}

fn json_text(value: &Value, letters: usize) -> String {
    // To write a value of JSON as text cannot fail.
    let text = json_dumps_pretty(value).unwrap_or_default();
    text.chars().take(letters).collect()
}

/// Fills the templates in the target of an answer, for example the chat.
pub(super) fn render_target(target: Map<String, Value>, payload: &Value) -> Map<String, Value> {
    let event = Event {
        payload,
        kind: "",
        route: "",
    };
    target
        .into_iter()
        .map(|(name, value)| match value {
            Value::String(template) => (name, event.render(&template).into()),
            other => (name, other),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The texts come from `_render_prompt` of Hermes.
    #[test]
    fn a_template_is_filled_as_in_hermes() {
        let payload = json!({"a": {"b": [1, "é"], "c": null, "d": 1.0}, "n": "{a.c}", "": 1});
        let event = Event {
            payload: &payload,
            kind: "push",
            route: "r",
        };
        for (template, text) in [
            ("{a.c} {a.d} {event_type}", "None 1.0 push"),
            ("{a.b}", "[\n  1,\n  \"\\u00e9\"\n]"),
            (
                "{a.x} {a.d.e} {{n}} {} { n} {n",
                "{a.x} {a.d.e} {{a.c}} {} { n} {n",
            ),
            ("{.}", "{.}"),
        ] {
            assert_eq!(event.render(template), text, "{template}");
        }
    }
}
