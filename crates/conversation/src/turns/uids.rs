//! The numbers of messages and of calls of tools. The number of a call can come two times in one chat, so each call has
//! a number of its own in `_tool_call_uids`.

use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;

use serde_json::{Map, Value};
use uuid::Uuid;

use super::content::{Message, field, has};
use crate::python::strip;

pub(super) const UID: &str = "message_uid";
pub(crate) const ABSORBED: &str = "_absorbed_message_uids";
pub(super) const CALL_UIDS: &str = "_tool_call_uids";

/// Makes the new numbers in place of [`Uuid::new_v4`], for a test that compares them with the ones of Python.
pub static NEW_UID: OnceLock<fn() -> String> = OnceLock::new();

/// A new number, never one that comes from the content.
pub(crate) fn new_uid() -> String {
    NEW_UID
        .get()
        .map_or_else(|| Uuid::new_v4().simple().to_string(), |make| make())
}

/// The numbers in a list, each one time.
pub(crate) fn uids_of(value: &Value) -> Vec<String> {
    let mut uids = Vec::new();
    for uid in value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if !uid.is_empty() && !uids.iter().any(|known| known == uid) {
            uids.push(uid.to_owned());
        }
    }
    uids
}

pub(crate) fn uid_of(message: &Message) -> Option<&str> {
    field(message, UID).as_str().filter(|uid| !uid.is_empty())
}

/// Notes in a message that another one went into it. The number of the first text stays.
pub(crate) fn absorb(message: &mut Message, dropped: &Message, dropped_leads: bool) {
    let is_empty = match field(dropped, "content") {
        Value::Null => true,
        Value::Array(parts) => parts.is_empty(),
        Value::String(text) => strip(text).is_empty(),
        _ => false,
    };
    if !is_empty {
        forget_ask(message);
    }
    let own = uid_of(message).map(str::to_owned);
    let other = uid_of(dropped).map(str::to_owned);
    let (mine, theirs) = (
        uids_of(field(message, ABSORBED)),
        uids_of(field(dropped, ABSORBED)),
    );
    let all = if dropped_leads && let Some(other) = &other {
        message.insert(UID.to_owned(), other.clone().into());
        theirs
            .into_iter()
            .chain(own)
            .chain(mine)
            .collect::<Vec<_>>()
    } else {
        mine.into_iter().chain(other).chain(theirs).collect()
    };
    let own = field(message, UID).as_str().map(str::to_owned);
    let mut kept: Vec<String> = Vec::new();
    for uid in all {
        if own.as_ref() != Some(&uid) && !kept.contains(&uid) {
            kept.push(uid);
        }
    }
    if !kept.is_empty() {
        message.insert(ABSORBED.to_owned(), kept.into());
    }
}

/// A message that is no longer only what a person asked loses the copy of the question.
pub(crate) fn forget_ask(message: &mut Message) {
    if let Some(Value::Object(about)) = message.get_mut("display_metadata") {
        about.shift_remove("typed_ask");
    }
}

/// The newest row of a person with this number, or with a part that has it.
pub(crate) fn row_with(messages: &[Value], uid: &str) -> Option<usize> {
    if uid.is_empty() {
        return None;
    }
    messages.iter().rposition(|message| {
        let has_part = || uids_of(&message[ABSORBED]).iter().any(|part| part == uid);
        message["role"] == "user" && (message[UID] == uid || has_part())
    })
}

/// All forms of the number of a call: `call_id` and `id` can also be together in one text, with `|` between them.
fn forms<'a>(values: impl IntoIterator<Item = &'a Value>) -> BTreeSet<String> {
    let mut forms = BTreeSet::new();
    for value in values.into_iter().filter_map(Value::as_str).map(strip) {
        if !value.is_empty() {
            forms.insert(value.to_owned());
            let parts = value.split('|').map(strip).filter(|part| !part.is_empty());
            forms.extend(parts.map(str::to_owned));
        }
    }
    forms
}

pub(crate) fn call_forms(call: &Value) -> BTreeSet<String> {
    forms(["call_id", "id", "response_item_id"].map(|name| &call[name]))
}

pub(crate) fn result_forms(id: &Value) -> BTreeSet<String> {
    forms([id])
}

/// The number of a call that its result has too.
pub(crate) fn call_id(call: &Value) -> String {
    let ids = ["call_id", "id"].map(|name| strip(call[name].as_str().unwrap_or_default()));
    let Some(id) = ids.into_iter().find(|id| !id.is_empty()) else {
        return String::new();
    };
    match strip(id.split('|').next().unwrap_or_default()) {
        "" => id.to_owned(),
        first => first.to_owned(),
    }
}

fn all_of(value: &Value) -> Vec<Value> {
    match value {
        Value::Array(uids) => uids.clone(),
        uid => vec![uid.clone()],
    }
}

/// Puts the numbers of two rows together. A call that is in both keeps both numbers, in the order of the calls.
pub(crate) fn merged(own: &Map<String, Value>, other: &Map<String, Value>) -> Map<String, Value> {
    let mut merged = own.clone();
    for (id, uid) in other {
        let uids = match merged.get(id) {
            Some(own) => [all_of(own), all_of(uid)].concat().into(),
            None => uid.clone(),
        };
        merged.insert(id.clone(), uids);
    }
    merged
}

/// Writes the number of a call for each time that it is in the row.
pub(crate) fn for_each_call(uids: &Map<String, Value>, calls: &[Value]) -> Map<String, Value> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for id in calls.iter().map(call_id).filter(|id| !id.is_empty()) {
        *counts.entry(id).or_default() += 1;
    }
    let mut all = uids.clone();
    for (id, count) in counts {
        if count > 1
            && let Some(Value::String(uid)) = uids.get(&id)
        {
            all.insert(id, vec![uid.clone(); count].into());
        }
    }
    all
}

/// The own number of each call, in their order.
pub(crate) fn in_order(calls: &[Value], uids: &Value) -> Vec<Option<String>> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let uid = |call| {
        let id = call_id(call);
        let uid = match &uids[id.as_str()] {
            Value::Array(all) => {
                let place = seen.entry(id).or_default();
                *place += 1;
                all.get(*place - 1)?
            }
            uid => uid,
        };
        uid.as_str()
            .filter(|uid| !uid.is_empty())
            .map(str::to_owned)
    };
    calls.iter().map(uid).collect()
}

/// Notes the calls of a row of the agent, so that a later result finds its call. Returns all forms of the numbers.
pub(crate) fn note_calls(index: &mut Map<String, Value>, message: &Message) -> BTreeSet<String> {
    let empty = Vec::new();
    let calls = field(message, "tool_calls").as_array().unwrap_or(&empty);
    let forms: Vec<_> = calls.iter().map(call_forms).collect();
    let all: BTreeSet<_> = forms.iter().flatten().cloned().collect();
    for form in &all {
        index.shift_remove(form);
    }
    if has(message, CALL_UIDS) {
        for (uid, forms) in in_order(calls, field(message, CALL_UIDS))
            .into_iter()
            .zip(forms)
        {
            for form in uid.iter().flat_map(|_| &forms) {
                index.insert(form.clone(), uid.clone().into());
            }
        }
    }
    all
}

pub(crate) fn uid_of_call(index: &Map<String, Value>, id: &Value) -> Option<String> {
    let forms = result_forms(id);
    let mut uids = forms.iter().filter_map(|form| index.get(form)?.as_str());
    uids.find(|uid| !uid.is_empty()).map(str::to_owned)
}

/// The numbers of the calls of a new row. A call without a number gets a new one.
pub(crate) fn numbered(known: &Value, calls: &[Value]) -> Map<String, Value> {
    let is_good = |uid: &Value| match uid {
        Value::String(uid) => !uid.is_empty(),
        Value::Array(uids) => {
            !uids.is_empty()
                && uids
                    .iter()
                    .all(|uid| uid.as_str().is_some_and(|uid| !uid.is_empty()))
        }
        _ => false,
    };
    let known = known.as_object().into_iter().flatten();
    let known = known.filter(|(id, uid)| !id.is_empty() && is_good(uid));
    let mut uids: Map<_, _> = known.map(|(id, uid)| (id.clone(), uid.clone())).collect();
    for id in calls.iter().map(call_id).filter(|id| !id.is_empty()) {
        uids.entry(id).or_insert_with(|| new_uid().into());
    }
    uids
}
