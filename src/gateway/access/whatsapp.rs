//! The names of one person in WhatsApp. It is `gateway/whatsapp_identity.py` of Hermes.
//!
//! WhatsApp names the same person by the phone number or by a LID, a number that hides the phone number. The bridge to
//! WhatsApp writes small files that say which LID belongs to which phone number.

use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::LazyLock,
};

use regex::Regex;
use serde_json::{Value, json};

use super::layout;
use crate::gateway::{
    python::{pattern, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        values::{AnyText, HermesPath, Object, Set, Tuple, is_true, to_text},
    },
};

pub(super) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.whatsapp_identity:register_bridge_session_dir",
        &[FOLDERS],
        |call| Box::pin(async move { register(&call).await }),
    ),
    Rule::plain("gateway.whatsapp_identity:_home_key", &[], |call| {
        let HermesPath { path } = call.get("home")?;
        Some(layout::absolute(&path)?.to_str()?.into())
    }),
    Rule::plain(
        "gateway.whatsapp_identity:_lid_mapping_session_dir",
        &[FOLDERS, HOME, LAUNCH_HOME],
        |call| {
            let path = Names::of(call, call.get("bridge_home")?)?.folder;
            Answer::of(&HermesPath { path })
        },
    ),
    Rule::plain(
        "gateway.whatsapp_identity:normalize_whatsapp_identifier",
        &[],
        |call| {
            let AnyText(value) = call.get("value")?;
            Some(normalize(&value).into())
        },
    ),
    Rule::plain("gateway.whatsapp_identity:to_whatsapp_jid", &[], |call| {
        let AnyText(value) = call.get("value")?;
        Some(address(&value).into())
    }),
    Rule::plain(
        "gateway.whatsapp_identity:normalize_whatsapp_mention_jid",
        &[],
        |call| {
            let AnyText(value) = call.get("value")?;
            Some(mention(&value).unwrap_or_default().into())
        },
    ),
    Rule::plain(
        "gateway.whatsapp_identity:expand_whatsapp_aliases",
        &[FOLDERS, HOME, LAUNCH_HOME],
        |call| {
            let AnyText(name) = call.get("identifier")?;
            let items = Names::of(call, call.get("bridge_home")?)?.all(&name);
            Answer::of(&Set {
                items: Vec::from_iter(items),
                is_frozen: false,
            })
        },
    ),
    Rule::plain("gateway.whatsapp_identity:_read_mapping", &[], |call| {
        let HermesPath { path } = call.get("mapping_path")?;
        Some(read(&path).unwrap_or_default().into())
    }),
    Rule::plain(
        "gateway.whatsapp_identity:whatsapp_principals",
        &[FOLDERS, HOME, LAUNCH_HOME],
        |call| {
            let AnyText(name) = call.get("identifier")?;
            let people = Names::of(call, call.get("bridge_home")?)?.accounts(&name);
            let items = people.into_iter().map(|account| Tuple {
                items: match account {
                    Account::Lid(number) => ("lid", number),
                    Account::Phone(number) => ("pn", number),
                },
            });
            Answer::of(&Set {
                items: items.collect(),
                is_frozen: true,
            })
        },
    ),
    Rule::plain(
        "gateway.whatsapp_identity:canonical_whatsapp_identifier",
        &[FOLDERS, HOME, LAUNCH_HOME],
        |call| {
            let AnyText(name) = call.get("identifier")?;
            let main = Names::of(call, call.get("bridge_home")?)?.main(&name);
            Some(Answer::result(main.map_err(HermesError::from)))
        },
    ),
];

static PHONE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\+?[\d\s().\-]+$"));
static DIGIT: LazyLock<Regex> = LazyLock::new(|| pattern(r"\d"));

/// What [`Names::of`] needs. The names are complete, because functions of other modules need them too.
pub(in crate::gateway) const FOLDERS: &str = "gateway.whatsapp_identity:_BRIDGE_SESSION_DIRS";
pub(in crate::gateway) const HOME: &str = "gateway.whatsapp_identity:get_hermes_home()";
pub(in crate::gateway) const LAUNCH_HOME: &str =
    "gateway.whatsapp_identity:get_routing_process_hermes_home()";

/// Notes where the bridge of a profile keeps its files. The table stays in Python for now, because Python and its
/// tests read it.
async fn register(call: &Call) -> Option<Answer> {
    let HermesPath { path: home } = call.get("profile_home")?;
    let folder: HermesPath = call.get("session_dir")?;
    let row = json!([layout::absolute(&home)?, folder]);
    let table = Object::need(FOLDERS);
    let done = call
        .python::<Value>(&table, "__setitem__", row, json!({}))
        .await;
    Some(Answer::result(done))
}

/// The files of one bridge. Two bridges can disagree about a LID, so their files never count together.
pub(in crate::gateway) struct Names {
    folder: PathBuf,
}

/// An account under one of its two numbers. The same digits are two accounts as long as no file connects them.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Account {
    Phone(String),
    Lid(String),
}

/// A name with letters that no name in WhatsApp has. Hermes breaks with this error.
#[derive(Debug, thiserror::Error)]
#[error("min() iterable argument is empty")]
pub(super) struct NotAName;

impl From<NotAName> for HermesError {
    fn from(error: NotAName) -> Self {
        Self::new("builtins:ValueError", error.to_string())
    }
}

impl Names {
    /// The files of the bridge that got the message. If the caller does not know its home, it is the bridge of the
    /// active profile, or else the one of the home that the gateway started with.
    pub(in crate::gateway) fn of(call: &Call, receiver: Option<HermesPath>) -> Option<Self> {
        let folders: HashMap<String, HermesPath> = call.need(FOLDERS)?;
        let homes = match receiver {
            Some(home) => vec![home],
            None => vec![call.need(HOME)?, call.need(LAUNCH_HOME)?],
        };
        for HermesPath { path } in &homes {
            if let Some(folder) = folders.get(layout::absolute(path)?.to_str()?) {
                let folder = folder.path.clone();
                return Some(Self { folder });
            }
        }
        let HermesPath { path: home } = homes.last()?;
        let folder = layout::folder(home, "platforms/whatsapp/session", "whatsapp/session");
        Some(Self { folder })
    }

    /// All names that the files connect with this one, and the name itself without its additions.
    pub(in crate::gateway) fn all(&self, name: &str) -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        let mut waiting = VecDeque::from([normalize(name)]);
        while let Some(name) = waiting.pop_front() {
            if found.contains(&name) || !is_safe(&name) {
                continue;
            }
            waiting.extend(self.other(&name, ""));
            waiting.extend(self.other(&name, "_reverse"));
            found.insert(name);
        }
        found
    }

    /// The accounts with this name. It is empty for a group or a broadcast.
    pub(super) fn accounts(&self, name: &str) -> BTreeSet<Account> {
        let number = normalize(name);
        let domain = strip(name).split_once('@').map_or("", |(_, domain)| domain);
        let first = match domain.to_lowercase().as_str() {
            _ if number.is_empty() => return BTreeSet::new(),
            "lid" => Account::Lid(number),
            "" | "s.whatsapp.net" | "c.us" => Account::Phone(number),
            _ => return BTreeSet::new(),
        };
        let mut found = BTreeSet::new();
        let mut next = Some(first);
        while let Some(account) = next.take() {
            let (Account::Phone(number) | Account::Lid(number)) = &account;
            if found.contains(&account) || !is_safe(number) {
                break;
            }
            next = match &account {
                Account::Phone(number) => self.other(number, "").map(Account::Lid),
                Account::Lid(number) => self.other(number, "_reverse").map(Account::Phone),
            };
            found.insert(account);
        }
        found
    }

    /// The one name that stands for the person in the key of a chat: the shortest one.
    pub(super) fn main(&self, name: &str) -> Result<String, NotAName> {
        if normalize(name).is_empty() {
            return Ok(String::new());
        }
        let all = self.all(name);
        all.into_iter().min_by_key(String::len).ok_or(NotAName)
    }

    fn other(&self, name: &str, ending: &str) -> Option<String> {
        read(&self.folder.join(format!("lid-mapping-{name}{ending}.json")))
    }
}

/// The name in a file of the bridge. `None` if there is no such file, or if it is broken.
fn read(file: &Path) -> Option<String> {
    let broken = |error: &dyn std::fmt::Display| {
        tracing::debug!(
            "whatsapp_identity: failed to read {}: {error}",
            file.display()
        );
    };
    if !file.exists() {
        return None;
    }
    let text = fs::read_to_string(file)
        .inspect_err(|error| broken(error))
        .ok()?;
    let value: Value = serde_json::from_str(text.strip_prefix('\u{feff}').unwrap_or(&text))
        .inspect_err(|error| broken(error))
        .ok()?;
    let name = to_text(&value).filter(|_| is_true(&value))?;
    Some(normalize(&name)).filter(|name| !name.is_empty())
}

/// The name becomes a part of a file name, so it has only plain letters.
fn is_safe(name: &str) -> bool {
    let name = name.strip_suffix('\n').unwrap_or(name);
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "@.+-".contains(letter);
    !name.is_empty() && name.chars().all(is_plain)
}

/// The bare number: `6012` for `6012:47@s.whatsapp.net`, `6012@lid` and `+6012`.
pub(in crate::gateway) fn normalize(name: &str) -> String {
    let name = strip(name).replacen('+', "", 1);
    let end = name.find([':', '@']).unwrap_or(name.len());
    name[..end].to_owned()
}

/// The address for a message that the gateway sends. The bridge breaks with a bare phone number, so this adds the
/// domain. A text that is no phone number stays as it is, and the bridge shows the error.
pub(in crate::gateway) fn address(name: &str) -> String {
    let mut name = strip(name).to_owned();
    if let Some((user, domain)) = name.split_once('@') {
        if name.contains(':') {
            let user = user.split(':').next().unwrap_or_default();
            name = format!("{user}@{domain}");
        }
        return name;
    }
    if PHONE.is_match(&name) {
        let digits: String = DIGIT.find_iter(&name).map(|digit| digit.as_str()).collect();
        if !digits.is_empty() {
            name = format!("{digits}@s.whatsapp.net");
        }
    }
    name
}

/// The address of a person that a message names. `None` for all other addresses.
pub(in crate::gateway) fn mention(name: &str) -> Option<String> {
    let address = address(name);
    let (user, domain) = address.split_once('@')?;
    let is_person = !user.is_empty()
        && user.bytes().all(|letter| letter.is_ascii_digit())
        && ["s.whatsapp.net", "lid"].contains(&domain);
    is_person.then_some(address)
}
