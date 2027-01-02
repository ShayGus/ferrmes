//! Peer identifiers in one `WhatsApp` profile. A LID is an opaque identifier,
//! and the matching phone number must come from this profile's own mappings.
use std::{
    collections::BTreeSet,
    io,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value};
use tracing::debug;
use unicode_general_category::{GeneralCategory, get_general_category};

use super::{
    WhatsAppSettings,
    session::{self, legacy_or},
    settings::{Policy, lets_all_in, list},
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

pub(crate) fn broadcast(jid: &str) -> bool {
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

/// The people that one `WhatsApp` session knows. Each can write with a phone number or with a LID, and the files of the
/// session say which two belong together. All methods read these files, so call them where a thread may block.
#[derive(Clone, Debug)]
pub struct WhatsAppPeople {
    session: PathBuf,
}

/// The two kinds of ids. The same digits in both are not the same person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Phone,
    Lid,
}

impl WhatsAppPeople {
    /// The session in its usual folder, as a program outside the gateway finds it.
    #[must_use]
    pub fn of_home(home: &Path) -> Self {
        let session = legacy_or(home, "whatsapp/session", "platforms/whatsapp/session");
        Self { session }
    }

    /// The session of a bot. `extra` has its settings, and `user_home` is the folder that `~` means.
    #[must_use]
    pub fn of_bot(home: &Path, extra: &Map<String, Value>, user_home: Option<&str>) -> Self {
        let custom = extra.get("session_path").and_then(Value::as_str);
        session::directory(home, custom, user_home)
            .map_or_else(|_| Self::of_home(home), |session| Self { session })
    }

    /// Every id of the same person (`expand_whatsapp_aliases`).
    #[must_use]
    pub fn aliases(&self, id: &str) -> BTreeSet<String> {
        aliases_in(&self.session, id)
    }

    /// The one id that stands for the person in the key of a conversation (`canonical_whatsapp_identifier`).
    #[must_use]
    pub fn canonical(&self, id: &str) -> String {
        shortest(self.aliases(id)).unwrap_or_else(|| normalize(id))
    }

    /// Whether a list of the bot names the person (`_matches_whatsapp_allowlist`).
    #[must_use]
    pub fn are_in(&self, entries: &BTreeSet<String>, id: &str) -> bool {
        if entries.is_empty() {
            return false;
        }
        if entries.contains(id) {
            return true;
        }
        let ids = self.aliases(id);
        !ids.is_empty()
            && entries.iter().any(|entry| {
                entry == "*"
                    || ids.contains(&normalize(entry))
                    || !ids.is_disjoint(&self.aliases(entry))
            })
    }

    /// Whether a list of a business account names the person (`WhatsAppCloudAdapter._entry_matches`).
    #[must_use]
    pub(super) fn are_in_business(&self, entries: &BTreeSet<String>, id: &str) -> bool {
        let id = python::strip(id);
        let known: BTreeSet<_> = entries.iter().map(|entry| business_id(entry)).collect();
        if is_of_business(id) {
            return known.contains(id) || known.contains("*");
        }
        known.contains(&business_id(id)) || self.are_in(entries, id)
    }

    /// Whether a list of the gateway names the person (`_principal_matches_allowlist`).
    #[must_use]
    pub fn are_allowed(&self, entries: &BTreeSet<String>, id: &str) -> bool {
        let known: BTreeSet<_> = entries.iter().flat_map(|id| self.aliases(id)).collect();
        let known = if known.is_empty() { entries } else { &known };
        known.contains(id) || known.contains(&normalize(id)) || !self.aliases(id).is_disjoint(known)
    }

    /// Whether one of these admins is the person. A LID is the same as a phone number only if a file of the session says
    /// so (`_whatsapp_principal_matcher`).
    #[must_use]
    pub fn are_admins(&self, admins: &BTreeSet<String>, id: &str) -> bool {
        let sender = self.principals(id);
        !sender.is_empty()
            && admins
                .iter()
                .any(|admin| !sender.is_disjoint(&self.principals(admin)))
    }

    fn principals(&self, id: &str) -> BTreeSet<(Kind, String)> {
        let domain = python::strip(id)
            .split_once('@')
            .map_or("", |(_, rest)| rest);
        let first = match domain.to_lowercase().as_str() {
            "lid" => Kind::Lid,
            "" | "s.whatsapp.net" | "c.us" => Kind::Phone,
            _ => return BTreeSet::new(),
        };
        let mut queue = vec![(first, normalize(id))];
        let mut seen = BTreeSet::new();
        while let Some((kind, id)) = queue.pop() {
            if !is_safe(&id) || seen.contains(&(kind, id.clone())) {
                continue;
            }
            let (suffix, other) = match kind {
                Kind::Phone => ("", Kind::Lid),
                Kind::Lid => ("_reverse", Kind::Phone),
            };
            let name = format!("lid-mapping-{id}{suffix}.json");
            let next = mapping(&self.session.join(name)).filter(|id| !id.is_empty());
            queue.extend(next.map(|next| (other, next)));
            seen.insert((kind, id));
        }
        seen
    }
}

/// Whether Meta made this id for one person and one business. Its letters count, other than the signs in a phone number.
fn is_of_business(id: &str) -> bool {
    id.split_once('.').is_some_and(|(country, rest)| {
        country.len() == 2
            && country.bytes().all(|b| b.is_ascii_uppercase())
            && (1..=128).contains(&rest.len())
            && rest.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}

/// A phone number as the Cloud API writes it, and each other entry as it is (`_normalize_allow_id`).
fn business_id(entry: &str) -> String {
    let bare = python::strip(entry.split('@').next().unwrap_or_default());
    let is_digit = |c: char| get_general_category(c) == GeneralCategory::DecimalNumber;
    let number = bare.strip_prefix('+').unwrap_or(bare);
    let is_number = number
        .chars()
        .all(|c| is_digit(c) || python::is_whitespace(c) || "().-".contains(c));
    let digits: String = number.chars().filter(|c| is_digit(*c)).collect();
    if is_number
        && (6..=15).contains(&digits.len())
        && !digits.starts_with('0')
        && digits.bytes().all(|b| b.is_ascii_digit())
    {
        digits
    } else if is_of_business(bare) {
        bare.to_owned()
    } else {
        python::strip(entry).to_owned()
    }
}

fn shortest(ids: BTreeSet<String>) -> Option<String> {
    // The set is in order, and the first one of the same length counts.
    ids.into_iter().min_by_key(|id| id.chars().count())
}

/// Whether the id can be a part of the name of a file.
fn is_safe(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"@.+-".contains(&b))
}

fn aliases_in(session: &Path, jid: &str) -> BTreeSet<String> {
    let mut queue = vec![normalize(jid)];
    let mut seen = BTreeSet::new();
    while let Some(id) = queue.pop() {
        if !is_safe(&id) || seen.contains(&id) {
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
        shortest(aliases(&self.session, jid).await).unwrap_or_else(|| normalize(jid))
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
        let people = WhatsAppPeople {
            session: self.session.clone(),
        };
        let (entries, jid) = (entries.clone(), jid.to_owned());
        match tokio::task::spawn_blocking(move || people.are_in(&entries, &jid)).await {
            Ok(is_allowed) => is_allowed,
            Err(error) => std::panic::resume_unwind(error.into_panic()),
        }
    }

    pub(super) async fn direct_allowed(&self, sender: &str) -> bool {
        let sender = python::strip(sender);
        if sender.is_empty() {
            return false;
        }
        let read = &self.source.read;
        match self.direct.policy {
            Policy::Open => lets_all_in(
                &**read,
                &["WHATSAPP_ALLOW_ALL_USERS", "GATEWAY_ALLOW_ALL_USERS"],
            ),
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
