//! The way to a member, and its chat for one room. Each member has one hidden chat for each room.

use serde_json::{Value, json};

use super::{
    KEPT, Rooms, SOURCE, Task,
    receipt::{self, Receipt},
};
use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    automation::tools::with_all,
    python::str_of,
    rules::{HermesError, Rule, live::Live, macros::flow, values::Items},
};

pub(in crate::gateway::automation) const RULES: &[Rule] = &[flow!(
    "tui_gateway.hosted_room_driver:HostedRoomRuntime._transport_for",
    |call| async {
        let rooms = Rooms::of(call).0;
        if rooms.child("transport_resolver").await?.is_some() {
            let args = (
                Live::argument(call, "binding"),
                Live::argument(call, "task"),
            );
            return rooms.make("transport_resolver", args).await;
        }
        let plain = rooms.child("rpc").await?;
        let missing = || HermesError::new(RUNTIME_ERROR, "hosted room transport is unavailable");
        plain.map(Some).ok_or_else(missing)
    }
)
.keeps(KEPT)];

const RUNTIME_ERROR: &str = "builtins:RuntimeError";

/// The chat of a member for one room.
pub(super) struct Chat<'a> {
    /// The object that carries the calls to the member.
    pub(super) transport: Live<'a>,
    pub(super) profile: Value,
    pub(super) id: String,
}

/// What is there of the chat of a member.
pub(super) enum Way<'a> {
    Open(Chat<'a>),
    /// The member has no chat for this room.
    NoChat(Live<'a>),
    /// Nothing carries a call to the member.
    None,
}

impl<'a> Way<'a> {
    pub(super) fn chat(self) -> Option<Chat<'a>> {
        match self {
            Self::Open(chat) => Some(chat),
            Self::NoChat(_) | Self::None => None,
        }
    }
}

impl<'a> Chat<'a> {
    /// The chat of a room, open again. A new one only when it must be there.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._resolve_or_create` of Hermes.
    pub(super) async fn open(
        transport: &Live<'a>,
        room: &Value,
        profile: &Value,
        can_make: bool,
    ) -> Done<Option<String>> {
        let named = json!({
            "profile": profile, "title": receipt::title(room), "source": SOURCE,
        });
        let known = transport.call_named("resolve_exact", (), named.clone());
        let known: Option<Dictionary> = known.await?;
        let chat = match known {
            Some(known) => {
                let named = its_name(profile, &receipt::chat_id(&known)?);
                transport.call_named("resume", (), named).await?
            }
            None if can_make => transport.call_named("create", (), named).await?,
            None => return Ok(None),
        };
        // The member can give the chat another id when it opens it again.
        receipt::chat_id(&chat).map(Some)
    }

    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._resume_exact` of Hermes.
    pub(super) async fn resume(
        transport: &Live<'a>,
        room: &Value,
        profile: &Value,
    ) -> Done<Option<String>> {
        Self::open(transport, room, profile, false).await
    }

    /// What the member does now.
    pub(super) async fn info(&self) -> Done<Dictionary> {
        self.report("info", json!({})).await
    }

    /// Calls the member about one of its turns.
    pub(super) async fn report(&self, what: &str, more: Value) -> Done<Dictionary> {
        let answer: Option<Dictionary> = self.ask(what, more).await?;
        let mut answer = answer.unwrap_or_default();
        // A member in this program gives its state as a member of an enumeration.
        let word = answer.value("status")["v"].clone();
        if word.is_string() {
            answer.put("status", word);
        }
        Ok(answer)
    }

    /// Calls the member about this chat.
    pub(super) async fn ask<T: serde::de::DeserializeOwned>(
        &self,
        what: &str,
        more: Value,
    ) -> Done<T> {
        let named = with_all(its_name(&self.profile, &self.id), more);
        self.transport.call_named(what, (), named).await
    }

    /// The receipt of the turn in the messages of the chat.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._terminal_from_history` of Hermes.
    pub(super) async fn receipt(&self, task: &Task<'a>) -> Done<Option<Receipt>> {
        let messages: Items<Value> = self.ask("history", json!({})).await?;
        Ok(receipt::find(&messages.0, &task.id(), task.generation()?))
    }
}

/// The name of a chat for a call to its member. `tui_gateway.hosted_room_driver:_session_kw` of Hermes.
pub(super) fn its_name(profile: &Value, id: &str) -> Value {
    json!({"profile": profile, "session_id": id, "source": SOURCE})
}

impl<'a> Rooms<'a> {
    pub(super) async fn transport(
        &self,
        binding: &Live<'a>,
        task: &Task<'a>,
    ) -> Done<Option<Live<'a>>> {
        let args = (binding, &task.object);
        self.0.make("_transport_for", args).await
    }

    /// Whether the turns of this member run in this program, with the plain way to its chats.
    pub(super) async fn is_plain(&self, transport: Option<&Live<'a>>) -> Done<bool> {
        match (self.0.child("rpc").await?, transport) {
            (Some(plain), Some(transport)) => plain.same(transport).await,
            (plain, transport) => Ok(plain.is_none() && transport.is_none()),
        }
    }

    /// Opens the chat of the member of a turn.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._open_session` of Hermes.
    pub(super) async fn way(&self, binding: &Live<'a>, task: &Task<'a>) -> Done<Way<'a>> {
        let Some(transport) = self.transport(binding, task).await? else {
            return Ok(Way::None);
        };
        let room: Value = binding.field("room_id").await?;
        let profile = task.profile();
        let id = Chat::resume(&transport, &room, &profile).await?;
        Ok(match id {
            Some(id) => Way::Open(Chat {
                transport,
                profile,
                id,
            }),
            None => Way::NoChat(transport),
        })
    }

    /// Whether another program serves this member. That one can go away while this one stays.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._served_elsewhere` of Hermes.
    pub(super) async fn is_elsewhere(&self, binding: &Live<'a>, task: &Task<'a>) -> Done<bool> {
        if self.is_remote(task).await? {
            return Ok(true);
        }
        let is_elsewhere = async {
            let transport = self.transport(binding, task).await?;
            let Some(transport) = transport else {
                return Ok(false);
            };
            super::says(&transport, &transport, "served_elsewhere").await
        };
        // The way to a member that is gone does not end here.
        Ok(except(is_elsewhere.await)?.unwrap_or(true))
    }

    /// The room of a turn, if this gateway still owns it.
    pub(super) async fn need_binding(&self, room: &Value) -> Done<Live<'a>> {
        let missing = || HermesError::new(super::NO_ROOM, "hosted room is unavailable");
        self.binding(room).await?.ok_or_else(missing)
    }
}

/// The start of a note about a turn. `tui_gateway.hosted_room_driver:HostedRoomRuntime._record_task_error` of Hermes.
pub(super) fn about(id: &Value, text: &str) -> String {
    format!("task {} {text}", str_of(id))
}
