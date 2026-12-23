//! What a chat app says about a message that it got.

use serde_json::{Map, Value, json};

use super::{
    Result,
    objects::shown,
    values::{dictionary, is_true},
};
use crate::gateway::rules::{
    Call, HermesError,
    live::Live,
    values::{Object, members},
};

/// What a chat app says about a message that it got, or the error of the call.
pub(super) struct Sent {
    /// The same for Python.
    pub(super) object: Value,
    pub(super) fields: Map<String, Value>,
    pub(super) class: String,
    pub(super) text: String,
}

impl Sent {
    pub(super) fn failed(error: &HermesError) -> Self {
        const FIELDS: [&str; 3] = ["raw_response", "retryable", "retry_after"];
        let fields = FIELDS.map(|name| (name.to_owned(), error.field(name).clone()));
        Self {
            object: json!(error),
            fields: fields
                .into_iter()
                .filter(|(_, value)| !value.is_null())
                .collect(),
            class: error.class_name().to_owned(),
            text: error.text(),
        }
    }

    /// `getattr(result, name, None)`.
    pub(super) fn get(&self, name: &str) -> &Value {
        self.fields.get(name).unwrap_or(&Value::Null)
    }

    /// `result.success`. Python raises an error for an object without this field.
    pub(super) fn success(&self) -> Result<bool> {
        let value = self.fields.get("success").map(is_true);
        value.ok_or_else(|| {
            let text = format!("'{}' object has no attribute 'success'", self.class);
            HermesError::new("builtins:AttributeError", text)
        })
    }

    pub(super) fn is_success(&self) -> bool {
        is_true(self.get("success"))
    }

    pub(super) fn message_id(&self) -> &Value {
        self.get("message_id")
    }

    /// What the chat app said in its own words, if it is a dictionary.
    pub(super) fn raw(&self) -> Option<&Map<String, Value>> {
        dictionary(self.get("raw_response"))
    }

    pub(super) fn raw_field(&self, name: &str) -> &Value {
        self.raw()
            .and_then(|raw| raw.get(name))
            .unwrap_or(&Value::Null)
    }

    pub(super) fn has(&self, name: &str) -> bool {
        is_true(self.raw_field(name))
    }

    /// The other messages of a long text.
    pub(super) fn more_ids(&self) -> &[Value] {
        members(self.get("continuation_message_ids")).map_or(&[], Vec::as_slice)
    }

    /// All messages of the text.
    pub(super) fn all_ids(&self) -> impl Iterator<Item = &Value> {
        let raw = members(self.raw_field("message_ids")).map_or(&[][..], Vec::as_slice);
        [self.message_id()]
            .into_iter()
            .chain(self.more_ids())
            .chain(raw)
    }

    pub(super) fn error(&self) -> String {
        match self.get("error") {
            error if is_true(error) => shown(error),
            _ => String::new(),
        }
    }

    /// Whether the chat app wants less messages.
    /// It is `gateway.stream_consumer_fallback:StreamFallbackMixin._is_flood_error` of Hermes.
    pub(super) fn is_flood(&self) -> bool {
        let error = self.error().to_lowercase();
        ["flood", "retry after", "rate"]
            .iter()
            .any(|sign| error.contains(sign))
    }

    /// How long to wait, as the chat app says it.
    pub(super) fn retry_after(&self) -> Option<f64> {
        self.get("retry_after")
            .as_f64()
            .filter(|seconds| *seconds > 0.0)
    }

    /// Whether the text can be in the chat although the call failed. Then a second try would show it twice.
    /// It is `gateway.stream_consumer_fallback:StreamFallbackMixin._send_failure_may_have_delivered` of Hermes.
    pub(super) fn may_have_arrived(&self) -> bool {
        if *self.get("retryable") == Value::Bool(true) {
            return false;
        }
        let error = match self.error() {
            error if error.is_empty() => self.text.to_lowercase(),
            error => error.to_lowercase(),
        };
        self.has("delivery_uncertain")
            || error.contains("timeout")
            || error.contains("timed out")
            || self.class.to_lowercase().contains("timeout")
    }

    /// Whether the connector may not write to this chat. It is `gateway.relay.egress:declined_send`.
    pub(super) fn is_refused(&self) -> bool {
        const MARK: &str = "egress declined:";
        if let Some(raw) = self.raw() {
            let text = |name| {
                let value = raw.get(name).filter(|value| is_true(value));
                value.map_or_else(String::new, shown)
            };
            let is = |name| raw.get(name).is_some_and(is_true);
            return !is("success")
                && !is("ambiguous")
                && (text("code") == "egress_declined"
                    || text("error").to_lowercase().contains(MARK));
        }
        let error = self.error().to_lowercase();
        !error.contains("ack lost") && error.contains(MARK)
    }

    /// Reads the answer of a chat app. It is a `SendResult`, but a test can use another object.
    pub(super) async fn read(call: &Call, object: Value) -> Result<Self> {
        const FIELDS: [&str; 7] = [
            "success",
            "message_id",
            "error",
            "raw_response",
            "retryable",
            "retry_after",
            "continuation_message_ids",
        ];
        let (mut fields, mut class) = (Map::new(), "NoneType".to_owned());
        let mut text = shown(&object);
        if let Some(record) = object.get("f").and_then(Value::as_object) {
            fields = record.clone();
            class = object["$"].as_str().unwrap_or_default().to_owned();
        } else if object.get("$ref").is_some() {
            let on: Object = serde_json::from_value(object.clone())
                .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))?;
            for name in FIELDS {
                if let Some(value) = call.field::<Value>(&on, name).await? {
                    fields.insert(name.to_owned(), value);
                }
            }
            class = match call.field(&on, "__class__").await? {
                Some(Object::Name { name }) => name,
                _ => String::new(),
            };
            let to_text = Object::name("builtins:str");
            text = call.python(&to_text, "", json!([on]), json!({})).await?;
        } else if dictionary(&object).is_some() {
            "builtins:dict".clone_into(&mut class); // `getattr` does not read its content
        }
        Ok(Self {
            object,
            fields,
            class,
            text,
        })
    }

    /// The same for an answer that goes on to another function of Python as the same object.
    pub(super) async fn of(call: &Call, object: Option<Live<'_>>) -> Result<Self> {
        let Some(object) = object else {
            return Self::read(call, Value::Null).await;
        };
        let sent = Self::read(call, object.field("").await?).await?;
        let object = json!(object);
        Ok(Self { object, ..sent })
    }
}
