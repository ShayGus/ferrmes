//! Which tool result belongs to which tool call.
//!
//! The provider gives each call an id, but it can use the same id again in a later answer. So Hermes gives each call
//! an id of its own that never changes, and stores it with the call and with its result.

use std::{
    collections::{HashMap, HashSet},
    iter,
};

use ferrmes_types::{
    CallUids, MessageLinks, Role, ToolCall, ToolCallId, ToolCallUid, ToolCallUids,
};

use super::Fields;
use crate::hermes_format::strip;

/// The calls in a group of messages that a later message of the group can answer, by each form of their ids.
#[derive(Default)]
pub(super) struct OpenCalls(HashMap<String, ToolCallUid>);

impl OpenCalls {
    /// Adds the links that the caller does not know: ids for the tool calls, and the call that a result answers.
    pub(super) fn complete(&mut self, fields: Fields<'_>, mut links: MessageLinks) -> MessageLinks {
        let mut seen = HashSet::new();
        links.absorbed.retain(|uid| seen.insert(uid.clone()));
        links.tool_calls.retain(|id, uids| {
            !id.as_str().is_empty() && !matches!(uids, CallUids::Each(uids) if uids.is_empty())
        });
        match fields.role {
            Role::Assistant => {
                for id in fields.tool_calls.iter().filter_map(call_id) {
                    links
                        .tool_calls
                        .entry(id.into())
                        .or_insert_with(|| CallUids::One(ToolCallUid::random()));
                }
                self.open(fields.tool_calls, &links.tool_calls);
            }
            // A result never belongs to a call from before a message of the user.
            Role::User => self.0.clear(),
            Role::Tool if links.answered_call.is_none() => {
                links.answered_call = fields.call_id.and_then(|id| self.find(id)).cloned();
            }
            _ => {}
        }
        links
    }

    /// Adds the calls of an answer. An older call with the same id gets no more results.
    fn open(&mut self, calls: &[ToolCall], uids: &ToolCallUids) {
        for form in calls.iter().flat_map(id_forms) {
            self.0.remove(form);
        }
        let mut uses = HashMap::<&str, usize>::new();
        for call in calls {
            let Some(id) = call_id(call) else {
                continue;
            };
            let uid = match uids.get(&ToolCallId::from(id)) {
                Some(CallUids::One(uid)) => Some(uid),
                Some(CallUids::Each(uids)) => {
                    let earlier_uses = uses.entry(id).or_default();
                    let uid = uids.get(*earlier_uses);
                    *earlier_uses += 1;
                    uid
                }
                None => None,
            };
            if let Some(uid) = uid {
                self.0
                    .extend(id_forms(call).map(|form| (form.to_owned(), uid.clone())));
            }
        }
    }

    /// The call that a result with this id answers.
    fn find(&self, id: &ToolCallId) -> Option<&ToolCallUid> {
        with_parts(strip(id.as_str())).find_map(|form| self.0.get(form))
    }
}

/// The id of a call. The Responses API puts it in `call_id`, the Chat Completions API in `id`. A bridge between the
/// two can write `call_id|response_item_id`.
pub(super) fn call_id(call: &ToolCall) -> Option<&str> {
    let id = ids(call, ["call_id", "id"]).next()?;
    let first_part = id.split('|').next().map(strip);
    first_part.filter(|part| !part.is_empty()).or(Some(id))
}

/// Each text that a result can use for the call.
fn id_forms(call: &ToolCall) -> impl Iterator<Item = &str> {
    ids(call, ["call_id", "id", "response_item_id"]).flat_map(with_parts)
}

/// The ids in these fields that are not empty.
fn ids<'a, const N: usize>(
    call: &'a ToolCall,
    fields: [&'static str; N],
) -> impl Iterator<Item = &'a str> {
    fields
        .into_iter()
        .filter_map(|field| call.as_json().get(field)?.as_str())
        .map(strip)
        .filter(|id| !id.is_empty())
}

/// The id as it is, and each part of `call_id|response_item_id`.
fn with_parts(id: &str) -> impl Iterator<Item = &str> {
    let parts = id.split('|').map(strip).filter(|part| !part.is_empty());
    iter::once(id).chain(parts)
}
