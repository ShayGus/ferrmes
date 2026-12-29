//! Which tool result belongs to which tool call.
//!
//! The provider gives each call an id, but it can use the same id again in a later answer. So Hermes gives each call
//! an id of its own that never changes, and stores it with the call and with its result.

use std::{
    collections::{HashMap, HashSet},
    iter,
};

use ferrmes_types::{
    BatchMessage, CallUids, MessageLinks, Role, ToolCall, ToolCallId, ToolCallUid, ToolCallUids,
    Wtf8, Wtf8Buf,
};

use super::Fields;
use crate::hermes_format::strip;

/// Stands between the two ids of `call_id|response_item_id`.
const SEPARATOR: &str = "|";

/// The calls of earlier messages that a later message can answer, by each form of their ids.
///
/// The store makes one for each group. A program that saves the messages of one round in more than one group keeps its
/// own and [links](Self::link) each message with it, or a result would not know the call that it answers.
#[derive(Clone, Debug, Default)]
pub struct OpenCalls(HashMap<Wtf8Buf, ToolCallUid>);

impl OpenCalls {
    /// Adds the links that the store would add if the message was in one group with the earlier ones.
    pub fn link(&mut self, message: &mut BatchMessage) {
        let fields = Fields::from(&message.message.body);
        message.links = self.complete(fields, std::mem::take(&mut message.links));
    }

    /// Adds the links that the caller does not know: ids for the tool calls, and the call that a result answers.
    pub(super) fn complete(&mut self, fields: Fields<'_>, mut links: MessageLinks) -> MessageLinks {
        let mut seen = HashSet::new();
        links.absorbed.retain(|uid| seen.insert(uid.clone()));
        links.tool_calls.retain(|id, uids| {
            !id.as_wtf8().is_empty() && !matches!(uids, CallUids::Each(uids) if uids.is_empty())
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
        for form in calls.iter().flat_map(call_id_forms) {
            self.0.remove(&form);
        }
        let mut uses = HashMap::<_, usize>::new();
        for call in calls {
            let Some(id) = call_id(call).map(ToolCallId::from) else {
                continue;
            };
            let uid = match uids.get(&id) {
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
                    .extend(call_id_forms(call).map(|form| (form, uid.clone())));
            }
        }
    }

    /// The call that a result with this id answers.
    fn find(&self, id: &ToolCallId) -> Option<&ToolCallUid> {
        result_id_forms(id).find_map(|form| self.0.get(form))
    }
}

/// The id of a call. The Responses API puts it in `call_id`, the Chat Completions API in `id`. A bridge between the
/// two can write `call_id|response_item_id`.
#[must_use]
pub fn call_id(call: &ToolCall) -> Option<Wtf8Buf> {
    let id = ids(call, ["call_id", "id"]).next()?;
    let first_part = id.split(SEPARATOR.into()).next().map(strip);
    let first_part = first_part.filter(|part| !part.is_empty());
    Some(first_part.unwrap_or(&id).to_owned())
}

/// Each text that a result can use for the call.
pub fn call_id_forms(call: &ToolCall) -> impl Iterator<Item = Wtf8Buf> {
    let ids = ids(call, ["call_id", "id", "response_item_id"]);
    ids.flat_map(|id| with_parts(&id).map(Wtf8::to_owned).collect::<Vec<_>>())
}

/// Each text by which a result can name its call. They match [`call_id_forms`].
pub fn result_id_forms(id: &ToolCallId) -> impl Iterator<Item = &Wtf8> {
    with_parts(strip(id.as_wtf8())).filter(|form| !form.is_empty())
}

/// The ids in these fields that are not empty.
fn ids<const N: usize>(
    call: &ToolCall,
    fields: [&'static str; N],
) -> impl Iterator<Item = Wtf8Buf> {
    let call = call.as_json().to_object().unwrap_or_default();
    fields
        .into_iter()
        .filter_map(move |field| call.get(field)?.to_text())
        .map(|id| strip(&id).to_owned())
        .filter(|id| !id.is_empty())
}

/// The id as it is, and each part of `call_id|response_item_id`.
fn with_parts(id: &Wtf8) -> impl Iterator<Item = &Wtf8> {
    let parts = id.split(SEPARATOR.into());
    let parts = parts.map(strip).filter(|part| !part.is_empty());
    iter::once(id).chain(parts)
}
