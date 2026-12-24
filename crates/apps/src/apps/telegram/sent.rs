//! What a send to Telegram gives back (`SendResult` of Hermes).

use std::ops::{Deref, DerefMut};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{
    python::str_of,
    rules::values::{Record, Tuple, members},
};

const CLASS: &str = "gateway.platforms.base:SendResult";

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(super) struct Fields {
    pub(super) success: bool,
    pub(super) message_id: Value,
    pub(super) error: Value,
    pub(super) raw_response: Value,
    pub(super) retryable: bool,
    pub(super) retry_after: Value,
    pub(super) continuation_message_ids: Value,
    #[serde(default)]
    pub(super) link_fallback: bool,
    #[serde(default)]
    pub(super) error_kind: Value,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(transparent)]
pub(super) struct Sent(Record<Fields>);

impl Deref for Sent {
    type Target = Record<Fields>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for Sent {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

fn new(fields: Fields) -> Sent {
    Sent(Record {
        class: CLASS.to_owned(),
        fields: Fields {
            continuation_message_ids: json!({"$tuple": []}),
            ..fields
        },
    })
}

/// The message is in the chat.
pub(super) fn sent(id: impl Into<Value>) -> Sent {
    new(Fields {
        success: true,
        message_id: id.into(),
        ..Fields::default()
    })
}

pub(super) fn failed(error: impl Into<Value>) -> Sent {
    new(Fields {
        error: error.into(),
        ..Fields::default()
    })
}

/// Telegram wants fewer messages. The delivery ledger of Hermes sends this one again after the wait.
pub(super) fn flooded(wait: &Value) -> Sent {
    let mut result = failed(format!("flood_control:{}", str_of(wait)));
    result.fields.retry_after = wait.as_f64().map_or_else(|| wait.clone(), Value::from);
    result
}

impl Sent {
    /// A later send can help.
    pub(super) fn retryable(mut self) -> Self {
        self.fields.retryable = true;
        self
    }

    pub(super) fn with_raw(mut self, raw: impl Into<Value>) -> Self {
        self.fields.raw_response = raw.into();
        self
    }

    /// The details, when they are a dictionary.
    pub(super) fn raw(&self) -> Option<&Map<String, Value>> {
        let raw = self.fields.raw_response.as_object();
        raw.filter(|raw| raw.keys().next().is_none_or(|key| !key.starts_with('$')))
    }

    /// One of the details, or `None`.
    pub(super) fn detail(&self, name: &str) -> &Value {
        self.raw()
            .and_then(|raw| raw.get(name))
            .unwrap_or(&Value::Null)
    }

    /// The numbers in one of the details.
    pub(super) fn details(&self, name: &str) -> Vec<Value> {
        members(self.detail(name)).cloned().unwrap_or_default()
    }

    /// Adds details to the ones that are there.
    pub(super) fn add<const N: usize>(&mut self, details: [(&str, Value); N]) {
        let mut raw = self.raw().cloned().unwrap_or_default();
        raw.extend(
            details
                .into_iter()
                .map(|(name, value)| (name.to_owned(), value)),
        );
        self.fields.raw_response = raw.into();
    }

    pub(super) fn with_more_ids(mut self, ids: &[String]) -> Self {
        self.fields.continuation_message_ids = json!(Tuple { items: ids });
        self
    }
}
