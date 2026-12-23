//! Whether two ids name the same person.

use std::collections::BTreeSet;

use serde_json::Value;

use super::whatsapp::{self, Names};
use crate::gateway::{
    python::strip,
    rules::{
        Call, HermesError,
        values::{Object, is_true, to_text},
    },
};

/// The people of one chat app. In WhatsApp a person has several ids. All other apps compare the text.
pub(super) struct People {
    names: Option<Names>,
}

/// Baileys and the cloud service of Meta have the same rules for phone numbers.
/// It is `gateway.pairing:_platform_uses_whatsapp_identity` of Hermes.
pub(super) fn is_whatsapp(platform: &str) -> bool {
    ["whatsapp", "whatsapp_cloud"].contains(&strip(platform).to_lowercase().as_str())
}

impl People {
    /// People of an app where each person has one id.
    #[cfg(test)]
    pub(super) fn with_one_id() -> Self {
        Self { names: None }
    }

    /// `call` must have the needs of [`Names::of`].
    pub(super) fn of(call: &Call, platform: &str) -> Option<Self> {
        let names = if is_whatsapp(platform) {
            Some(Names::of(call, None)?)
        } else {
            None
        };
        Some(Self { names })
    }

    /// The id for a file or a list.
    /// It is `gateway.pairing:_normalize_user_id` of Hermes.
    pub(super) fn clean(&self, id: &str) -> String {
        let id = strip(id);
        let number = self.names.as_ref().map(|_| whatsapp::normalize(id));
        number
            .filter(|number| !number.is_empty())
            .unwrap_or_else(|| id.to_owned())
    }

    /// All ids of the person.
    /// It is `gateway.pairing:_user_id_aliases` of Hermes.
    pub(super) fn ids(&self, id: &str) -> BTreeSet<String> {
        let id = strip(id);
        if id.is_empty() {
            return BTreeSet::new();
        }
        let mut ids = BTreeSet::from([id.to_owned(), self.clean(id)]);
        if let Some(names) = &self.names {
            ids.extend(names.all(id));
        }
        ids
    }

    /// It is `gateway.pairing:_user_ids_match` of Hermes.
    pub(super) fn are_same(&self, one: &str, other: &str) -> bool {
        !self.ids(one).is_disjoint(&self.ids(other))
    }
}

/// The ids in a list with commas.
/// It is `gateway.pairing:_split_allowlist` of Hermes.
pub(super) fn split(list: &str) -> impl Iterator<Item = &str> {
    list.split(',').map(strip).filter(|id| !id.is_empty())
}

/// The name of the chat app that an adapter serves.
/// It is `gateway.pairing:_adapter_platform_name` of Hermes.
pub(super) async fn platform_of(call: &Call, adapter: &Object) -> Result<String, HermesError> {
    for field in ["platform.value", "name"] {
        let value: Option<Value> = call.field(adapter, field).await?;
        if let Some(value) = value.filter(is_true) {
            let name = to_text(&value).unwrap_or_default();
            return Ok(strip(&name).to_lowercase());
        }
    }
    Ok(String::new())
}
