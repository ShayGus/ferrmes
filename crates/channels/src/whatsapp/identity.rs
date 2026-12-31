//! Peer identifiers in one `WhatsApp` profile. A LID is an opaque identifier,
//! and the matching phone number must come from this profile's own mappings.
use std::{collections::BTreeSet, io, path::Path};

use serde_json::Value;
use tracing::debug;
use unicode_general_category::{GeneralCategory, get_general_category};

use super::{
    WhatsAppSettings,
    session::legacy_or,
    settings::{Policy, list},
};
use crate::python;

const LOG: &str = "gateway.whatsapp_identity";

pub(super) fn target(value: &str) -> String {
    let value = python::strip(value);
    if let Some((user, domain)) = value.split_once('@') {
        return format!("{}@{domain}", user.split(':').next().unwrap_or_default());
    }
    let mut digits = String::new();
    for c in value.strip_prefix('+').unwrap_or(value).chars() {
        if get_general_category(c) == GeneralCategory::DecimalNumber {
            digits.push(c);
        } else if !python::is_whitespace(c) && !"().-".contains(c) {
            return value.to_owned();
        }
    }
    if digits.is_empty() {
        value.to_owned()
    } else {
        format!("{digits}@s.whatsapp.net")
    }
}

pub(super) fn device_free(jid: &str) -> String {
    let jid = python::strip(jid);
    if let Some((user, domain)) = jid.split_once('@')
        && let Some((user, device)) = user.rsplit_once(':')
        && !device.is_empty()
        && device.bytes().all(|b| b.is_ascii_digit())
    {
        return format!("{user}@{domain}");
    }
    jid.to_owned()
}

pub(super) fn broadcast(jid: &str) -> bool {
    let cleaned = python::strip(jid).to_ascii_lowercase();
    cleaned.ends_with("@broadcast") || cleaned.ends_with("@newsletter")
}

pub(super) fn bridge_ids(entries: &BTreeSet<String>) -> indexmap::IndexSet<&str> {
    entries
        .iter()
        .flat_map(|item| item.split(','))
        .map(|id| {
            let id = python::strip(id);
            let id = id
                .split_once('@')
                .map_or(id, |(name, _)| name.split(':').next().unwrap_or_default());
            id.strip_prefix('+').unwrap_or(id)
        })
        .filter(|id| !id.is_empty())
        .collect()
}

fn normalize(jid: &str) -> String {
    python::strip(jid)
        .replacen('+', "", 1)
        .split([':', '@'])
        .next()
        .unwrap_or_default()
        .to_owned()
}

fn mapping(path: &Path) -> Option<String> {
    let text = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                debug!(target: LOG, "whatsapp_identity: failed to read {}: {error}", path.display());
            }
            return None;
        }
    };
    match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
        Ok(Value::Null) => None,
        Ok(v) => Some(normalize(&python::json_str(&v))),
        Err(error) => {
            debug!(target: LOG, "whatsapp_identity: failed to read {}: {error}", path.display());
            None
        }
    }
}

pub(super) async fn aliases(session: &Path, jid: &str) -> BTreeSet<String> {
    let (session, jid) = (session.to_owned(), jid.to_owned());
    match tokio::task::spawn_blocking(move || aliases_in(&session, &jid)).await {
        Ok(ids) => ids,
        Err(error) => std::panic::resume_unwind(error.into_panic()),
    }
}

/// The id without its device and domain, as the pairing files of a home have it.
#[must_use]
pub fn whatsapp_id(jid: &str) -> String {
    normalize(jid)
}

/// Every id of the same person that the `WhatsApp` session in the home knows. It reads files.
#[must_use]
pub fn whatsapp_aliases(home: &Path, jid: &str) -> BTreeSet<String> {
    let session = legacy_or(home, "whatsapp/session", "platforms/whatsapp/session");
    aliases_in(&session, jid)
}

fn aliases_in(session: &Path, jid: &str) -> BTreeSet<String> {
    let mut queue = vec![normalize(jid)];
    let mut seen = BTreeSet::new();
    while let Some(id) = queue.pop() {
        if id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"@.+-".contains(&b))
            || seen.contains(&id)
        {
            continue;
        }
        for suffix in ["", "_reverse"] {
            let name = session.join(format!("lid-mapping-{id}{suffix}.json"));
            if let Some(next) = mapping(&name) {
                queue.push(next);
            }
        }
        seen.insert(id);
    }
    seen
}

impl WhatsAppSettings {
    pub(super) async fn canonical(&self, jid: &str) -> String {
        aliases(&self.session, jid)
            .await
            .into_iter()
            .min_by_key(String::len)
            .unwrap_or_else(|| normalize(jid))
    }

    /// The early transport check consults the precomputed bridge allowlist
    /// before downloading media. The adapter checks both directions again.
    pub(super) async fn bridge_matches(&self, entries: &BTreeSet<String>, jid: &str) -> bool {
        let entries = bridge_ids(entries);
        if entries.is_empty() {
            return false;
        }
        if entries.contains("*") {
            return true;
        }
        let ids = aliases(&self.session, jid).await;
        entries.iter().any(|entry| ids.contains(*entry))
    }

    async fn allowed(&self, entries: &BTreeSet<String>, jid: &str) -> bool {
        if entries.is_empty() {
            return false;
        }
        if entries.contains(jid) {
            return true;
        }
        let ids = aliases(&self.session, jid).await;
        if ids.is_empty() {
            return false;
        }
        for entry in entries {
            if entry == "*"
                || ids.contains(&normalize(entry))
                || !ids.is_disjoint(&aliases(&self.session, entry).await)
            {
                return true;
            }
        }
        false
    }

    pub(super) async fn direct_allowed(&self, sender: &str) -> bool {
        let sender = python::strip(sender);
        if sender.is_empty() {
            return false;
        }
        let read = &self.source.read;
        match self.direct.policy {
            Policy::Open => ["WHATSAPP_ALLOW_ALL_USERS", "GATEWAY_ALLOW_ALL_USERS"]
                .iter()
                .any(|k| {
                    read(k).is_some_and(|s| {
                        matches!(
                            python::strip(&s).to_ascii_lowercase().as_str(),
                            "true" | "1" | "yes"
                        )
                    })
                }),
            Policy::Pairing => true,
            Policy::Disabled => false,
            Policy::AllowList if self.source.live_dm => {
                let ids =
                    read("WHATSAPP_ALLOWED_USERS").map_or_default(|s| list(&Value::String(s)));
                self.allowed(&ids, sender).await
            }
            Policy::AllowList => self.allowed(&self.direct.ids, sender).await,
        }
    }

    pub(super) async fn group_allowed(&self, jid: &str) -> bool {
        match self.groups.policy {
            Policy::Open => true,
            Policy::AllowList => self.allowed(&self.groups.ids, jid).await,
            Policy::Pairing | Policy::Disabled => false,
        }
    }
}
