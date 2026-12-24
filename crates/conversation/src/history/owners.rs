//! Whose an old chat is: `session_rules.legacy_local`.
//!
//! Older versions of Hermes stored a chat without an owner, or with a mark of a sign-in. One person uses Hermes, so
//! each sign-in is the owner of the computer.

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::{
    loose::dict,
    python::{equal, is_true, parse, strip},
    rules::{
        Rule,
        macros::{inner, plain},
        values::{Record, Set, Tuple},
    },
    step::{Step, refusal},
};

macro_rules! here {
    ($name:literal) => {
        concat!("session_rules.legacy_local:", $name)
    };
}

type Row = Map<String, Value>;

/// The names of the screens of Hermes itself in old chats.
const LOCAL: [&str; 7] = ["cli", "tui", "gui", "desktop", "oneshot", "tool", "acp"];
/// Names of work without a person, of an app that is gone, and of a foreign program that writes here.
const NO_APP: [&str; 15] = [
    "cron",
    "subagent",
    "kanban",
    "bot_room",
    "a2a",
    "webhook",
    "api_server",
    "import",
    "recovered",
    "curator",
    "batch",
    "homeassistant",
    "webui",
    "local",
    "unknown",
];
/// These fields say that a chat has a way to a chat app.
const WAY: [&str; 3] = ["session_key", "chat_id", "origin_json"];

/// `OwnerRule`: what this computer knows about its owner.
#[derive(Deserialize)]
struct Host {
    /// The account of the computer, such as `uid:501`.
    host_subject: String,
    login_providers: Set<String>,
    messaging_labels: Set<String>,
}

pub const RULES: &[Rule] = &[
    plain!(
        here!("parse_authenticated_subject"),
        &[],
        |call, subject: Value| { login(&subject).map(|items| Tuple { items }) }
    ),
    plain!(here!("login_label"), &[], |call, subject: Value| label(
        &subject
    )),
    plain!(
        here!("same_owner"),
        &[],
        |call, stored: Value, subject: Value, rule: Option<Record<Host>>| {
            same(&stored, &subject, host(rule.as_ref()))
        }
    ),
    plain!(
        here!("owners_agree"),
        &[],
        |call, first: Value, second: Value, rule: Option<Record<Host>>| {
            agree(&first, &second, host(rule.as_ref()))
        }
    ),
    plain!(
        here!("binding_names"),
        &[],
        |call, saved: Value, subject: Value, rule: Option<Record<Host>>| {
            bound(&saved).is_some_and(|owner| same(&owner, &subject, host(rule.as_ref())))
        }
    ),
    plain!(here!("bindings_agree"), &[], |call,
                                          first: Value,
                                          second: Value,
                                          rule: Option<
        Record<Host>,
    >| {
        if equal(&first, &second) || first.is_null() || second.is_null() {
            equal(&first, &second)
        } else {
            let both = bound(&first).zip(bound(&second));
            both.is_some_and(|(first, second)| agree(&first, &second, host(rule.as_ref())))
        }
    }),
    plain!(
        here!("client_label"),
        &[],
        |call, source: Value, rule: Option<Record<Host>>| { is_app(&source, host(rule.as_ref())) }
    ),
    plain!(here!("client_history_row"), &[], |call,
                                              row: Value,
                                              rule: Option<
        Record<Host>,
    >| {
        is_app_chat(dict(&row)?, host(rule.as_ref()))
    }),
    plain!(here!("legacy_history_row"), &[], |call,
                                              row: Value,
                                              rule: Option<
        Record<Host>,
    >| {
        is_old(dict(&row)?, host(rule.as_ref()))
    }),
    plain!(here!("legacy_creation_source"), &[], |call,
                                                  row: Value,
                                                  rule: Option<
        Record<Host>,
    >| {
        let row = dict(&row)?;
        let source = row.get("source")?;
        if is_app_chat(row, host(rule.as_ref())) || source == "desktop" {
            "gui".into()
        } else {
            source.clone()
        }
    }),
    plain!(here!("legacy_account_label"), &[], |call, row: Value| {
        let rule: Option<Record<Host>> = call.get("rule").flatten();
        has_account(dict(&row)?, host(rule.as_ref()))
    }),
    plain!(here!("login_owned_by"), &[], |call,
                                          row: Value,
                                          subject: Value,
                                          rule: Option<
        Record<Host>,
    >| {
        is_login_of(dict(&row)?, &subject, host(rule.as_ref()))
    }),
    inner!(
        here!("validate_legacy_row"),
        |call, own_profile: Option<String>, row: Value| async {
            let row = dict(&row).cloned().unwrap_or_default();
            let rule: Option<Record<Host>> = call.get("rule").flatten();
            let subject: Value = call.get("subject").unwrap_or_default();
            check(own_profile.as_deref(), &row, &subject, host(rule.as_ref()))
        }
    ),
];

fn host(rule: Option<&Record<Host>>) -> Option<&Host> {
    rule.map(|rule| &rule.fields)
}

fn field<'a>(row: &'a Row, name: &str) -> &'a Value {
    row.get(name).unwrap_or(&Value::Null)
}

/// The provider, the issuer and the person of `auth:v1:[provider, issuer, person]`.
fn login(subject: &Value) -> Option<Vec<String>> {
    let parts = parse(subject.as_str()?.strip_prefix("auth:v1:")?).ok()?;
    let parts: Vec<String> = serde_json::from_value(parts).ok()?;
    (parts.len() == 3).then_some(parts)
}

/// The `provider:person` that Desktop writes for a sign-in. It has no place for an issuer, so a sign-in with an issuer
/// has no such mark.
fn label(subject: &Value) -> Option<String> {
    let parts = login(subject)?;
    let [provider, issuer, person] = parts.as_slice() else {
        return None;
    };
    let (name, person) = (strip(provider), strip(person));
    if !issuer.is_empty() || provider.contains(':') || name.is_empty() || person.is_empty() {
        return None;
    }
    let label = format!("{name}:{person}");
    // It must never look like the long form itself.
    (!label.starts_with("auth:")).then_some(label)
}

/// Whether a stored provider and person are the owner of this computer.
fn is_owner(provider: &str, person: &str, host: &Host) -> bool {
    if strip(person).is_empty() {
        false
    } else if provider == "local" {
        strip(person) == host.host_subject
    } else {
        host.login_providers
            .items
            .iter()
            .any(|name| name == provider)
    }
}

/// The rule for the owner: a stored mark belongs to this person when it is the same, when it is the short form of their
/// sign-in, or, for the owner of the computer, when it is any sign-in. It has only this direction.
fn same(stored: &Value, subject: &Value, host: Option<&Host>) -> bool {
    if equal(stored, subject) {
        return true;
    }
    let Some(text) = stored
        .as_str()
        .filter(|text| !text.is_empty() && is_true(subject))
    else {
        return false;
    };
    if label(subject).as_deref() == Some(text) {
        return true;
    }
    let Some(host) = host.filter(|host| subject == &host.host_subject) else {
        return false;
    };
    let is_login = login(stored).is_some_and(|parts| is_owner(&parts[0], &parts[2], host));
    // A mark of `nous` has a rule of its own: `has_account`.
    let mut short = text
        .split_once(':')
        .filter(|(provider, _)| *provider != "nous")
        .into_iter();
    is_login || short.any(|(provider, person)| is_owner(provider, person, host))
}

fn agree(first: &Value, second: &Value, host: Option<&Host>) -> bool {
    same(first, second, host) || same(second, first, host)
}

/// The owner in a stored `[profile, owner]`. The profile is the folder that wrote it, so it never names another one.
fn bound(saved: &Value) -> Option<Value> {
    let (_, owner): (String, Value) = serde_json::from_value(parse(saved.as_str()?).ok()?).ok()?;
    (!owner.is_null()).then_some(owner)
}

/// Whether this is the own name of an app of the person, such as `ios`.
fn is_app(source: &Value, host: Option<&Host>) -> bool {
    let (Some(source), Some(host)) = (source.as_str(), host) else {
        return false;
    };
    !strip(source).is_empty()
        && !LOCAL.contains(&source)
        && !NO_APP.contains(&source)
        && !host
            .messaging_labels
            .items
            .iter()
            .any(|name| name == source)
}

fn has_way(row: &Row) -> bool {
    WAY.iter().any(|name| is_true(field(row, name)))
}

fn is_app_chat(row: &Row, host: Option<&Host>) -> bool {
    is_app(field(row, "source"), host) && !has_way(row)
}

fn is_old(row: &Row, host: Option<&Host>) -> bool {
    field(row, "source")
        .as_str()
        .is_some_and(|source| LOCAL.contains(&source))
        || is_app_chat(row, host)
}

/// Whether the mark is only the Nous account, which Desktop and the phone apps wrote on their chats. It is no owner.
fn has_account(row: &Row, host: Option<&Host>) -> bool {
    let is_account = field(row, "user_id")
        .as_str()
        .is_some_and(|mark| mark.starts_with("nous:"));
    is_account && (field(row, "source") == "desktop" || is_app_chat(row, host))
}

fn is_login_of(row: &Row, subject: &Value, host: Option<&Host>) -> bool {
    let mark = field(row, "user_id");
    let Some(text) = mark.as_str().filter(|_| is_true(subject)) else {
        return false;
    };
    // A socket of the web page wrote the Nous sign-in of the owner on a `gui` chat.
    let is_nous = || {
        let person = text
            .strip_prefix("nous:")
            .is_some_and(|person| !strip(person).is_empty());
        person
            && field(row, "source") == "gui"
            && host.is_some_and(|host| {
                subject == &host.host_subject
                    && host.login_providers.items.iter().any(|name| name == "nous")
            })
    };
    same(mark, subject, host) || is_nous()
}

/// Refuses a chat that is not old history of this computer: a chat with a way to an app, of another profile or of
/// another person has rules of its own.
fn check(own: Option<&str>, row: &Row, subject: &Value, host: Option<&Host>) -> Step<()> {
    let is_foreign = is_true(field(row, "user_id"))
        && !has_account(row, host)
        && !is_login_of(row, subject, host);
    let own = own.filter(|own| !own.is_empty()).unwrap_or("default");
    let is_here = match field(row, "profile_name") {
        Value::Null => true,
        name => name == "" || name == own,
    };
    if is_old(row, host) && !has_way(row) && !is_foreign && is_here {
        Ok(())
    } else {
        Err(refusal("not_found"))
    }
}
