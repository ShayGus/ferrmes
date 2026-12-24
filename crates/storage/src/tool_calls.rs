//! Which tool result belongs to which tool call.
//!
//! The provider gives each call an id, but it can use the same id again in a later answer. So Hermes gives each call
//! a name of its own that never changes, and stores it with the call and with its result.

use std::{
    collections::{BTreeMap, HashMap},
    iter,
};

use serde::Serialize;
use serde_json::Value;

use crate::{names::random_name, python::strip};

/// The fixed names of the calls in one message, by the id that the provider gave.
pub type ToolCallUids = BTreeMap<String, CallUid>;

/// The fixed name for one id of a provider.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum CallUid {
    /// All calls with the id have this name.
    One(String),
    /// Hermes joined two answers that use the same id. Each call with the id has its own name, in order.
    Each(Vec<String>),
}

impl CallUid {
    fn is_complete(&self) -> bool {
        match self {
            Self::One(uid) => !uid.is_empty(),
            Self::Each(uids) => !uids.is_empty() && uids.iter().all(|uid| !uid.is_empty()),
        }
    }
}

/// The names that count, without the empty ones.
pub(crate) fn complete(uids: &ToolCallUids) -> ToolCallUids {
    let mut uids = uids.clone();
    uids.retain(|id, uid| !id.is_empty() && uid.is_complete());
    uids
}

/// Makes a name for each call that has none.
pub(crate) fn name_calls(uids: &mut ToolCallUids, calls: &[Value]) {
    for id in calls.iter().filter_map(call_id) {
        uids.entry(id.to_owned())
            .or_insert_with(|| CallUid::One(random_name()));
    }
}

/// The id of a call. The Responses API puts it in `call_id`, the Chat Completions API in `id`. A bridge between the
/// two can write `call_id|response_item_id`.
pub(crate) fn call_id(call: &Value) -> Option<&str> {
    let id = ids(call, ["call_id", "id"]).next()?;
    let start = id.split('|').next().map(strip);
    start.filter(|start| !start.is_empty()).or(Some(id))
}

/// The ids in these fields that are not empty.
fn ids<'a, const N: usize>(
    call: &'a Value,
    fields: [&'static str; N],
) -> impl Iterator<Item = &'a str> {
    fields
        .into_iter()
        .filter_map(|field| call.get(field)?.as_str())
        .map(strip)
        .filter(|id| !id.is_empty())
}

/// Each form of an id: as it is, and each part of `call_id|response_item_id`.
fn forms(id: &str) -> impl Iterator<Item = &str> {
    let parts = id.split('|').map(strip).filter(|part| !part.is_empty());
    iter::once(id).chain(parts)
}

/// The calls in a group of messages that a later message of the group can answer.
#[derive(Default)]
pub(crate) struct OpenCalls(HashMap<String, String>);

impl OpenCalls {
    /// Adds the calls of an answer. An older call with the same id gets no more results.
    pub(crate) fn add(&mut self, calls: &[Value], uids: &ToolCallUids) {
        let forms_of = |call| ids(call, ["call_id", "id", "response_item_id"]).flat_map(forms);
        for form in calls.iter().flat_map(forms_of) {
            self.0.remove(form);
        }
        let mut seen = HashMap::<&str, usize>::new();
        for call in calls {
            let Some(id) = call_id(call) else {
                continue;
            };
            let uid = match uids.get(id) {
                Some(CallUid::One(uid)) => Some(uid),
                Some(CallUid::Each(uids)) => {
                    let place = seen.entry(id).or_default();
                    *place += 1;
                    uids.get(*place - 1)
                }
                None => None,
            };
            if let Some(uid) = uid {
                self.0
                    .extend(forms_of(call).map(|form| (form.to_owned(), uid.clone())));
            }
        }
    }

    /// A result never belongs to a call from before a message of the user.
    pub(crate) fn close(&mut self) {
        self.0.clear();
    }

    /// The fixed name of the call that a result with this id answers.
    pub(crate) fn uid(&self, id: &str) -> Option<&str> {
        let id = strip(id);
        let mut found = forms(id).filter_map(|form| self.0.get(form));
        found.next().map(String::as_str)
    }
}
