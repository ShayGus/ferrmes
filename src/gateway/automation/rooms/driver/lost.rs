//! Turns whose program ended while they ran. The gateway of the member keeps such an attempt as unknown, and it blocks
//! each later turn of the member. So its state is found first: an answer that is there counts and never runs again.

use serde_json::{Value, json};

use super::{
    Rooms, Task, can,
    chat::Chat,
    receipt::{Outcome, discarded, is_active},
    wrong_step,
};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    rules::live::Live,
};

const UNKNOWN: &str = "unknown";
/// The call that ends such an attempt. Only some members have it.
pub(super) const DISCARD: &str = "discard";

/// Whether a member talks about exactly this attempt.
fn is_of(info: &Dictionary, task: &Task<'_>) -> Done<bool> {
    let generation = info.named("execution_generation").and_then(Value::as_i64);
    Ok(info.value("task_id") == task.id() && generation == Some(task.generation()?))
}

pub(super) fn is_unknown(info: &Dictionary) -> bool {
    info.value("status") == UNKNOWN
}

impl<'a> Chat<'a> {
    /// Ends exactly this lost attempt, and no other one. When the member kept an answer, its receipt comes.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._discard_unknown_stop` of Hermes.
    pub(super) async fn discard(&self, task: &Task<'a>, info: &Dictionary) -> Done<Outcome> {
        if is_active(info) || !is_of(info, task)? {
            return Ok(Outcome::IsStopped(false));
        }
        let generation = task.generation()?;
        let more = json!({"expected_task_id": task.id(), "execution_generation": generation});
        let result = self.report(DISCARD, more).await?;
        if result.value("discarded") != true || !is_of(&result, task)? {
            return Ok(Outcome::IsStopped(false));
        }
        let receipt = discarded(&result, &task.id(), generation);
        let is_cancelled = result.value("status") == "cancelled";
        Ok(receipt.map_or(Outcome::IsStopped(is_cancelled), Outcome::Ended))
    }
}

impl<'a> Rooms<'a> {
    /// Whether the attempt still holds the chat of its member, lost or at work.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._attempt_heads_session` of Hermes.
    async fn holds_chat(&self, binding: &Live<'a>, task: &Task<'a>) -> Done<bool> {
        let Some(chat) = self.way(binding, task).await?.chat() else {
            return Ok(false);
        };
        let info = chat.info().await?;
        Ok(is_of(&info, task)? && (is_unknown(&info) || is_active(&info)))
    }

    /// What a restart left of the attempt, before a stop or a new try of its turn. "Stopped" says that nothing of it
    /// holds the chat of its member any more.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime.resolve_lost_attempt` of Hermes.
    pub(super) async fn clear_lost(&self, binding: &Live<'a>, task: &Task<'a>) -> Done<Outcome> {
        let can_discard = match self.transport(binding, task).await? {
            Some(transport) => can(&transport, DISCARD).await?,
            None => false,
        };
        if !can_discard {
            return Ok(Outcome::IsStopped(true));
        }
        let Some(chat) = self.way(binding, task).await?.chat() else {
            return Ok(Outcome::IsStopped(true));
        };
        let info = chat.info().await?;
        if is_unknown(&info) {
            match chat.discard(task, &info).await? {
                Outcome::IsStopped(false) if self.holds_chat(binding, task).await? => {
                    return Ok(Outcome::IsStopped(false));
                }
                Outcome::IsStopped(_) => {}
                ended @ Outcome::Ended(_) => return Ok(ended),
            }
        }
        // An earlier call can have ended the attempt while only its reply was lost.
        if let Some(receipt) = chat.receipt(task).await? {
            return Ok(Outcome::Ended(receipt));
        }
        let holds_chat = self.holds_chat(binding, task).await?;
        Ok(Outcome::IsStopped(!holds_chat))
    }

    /// Ends a turn with the answer of its lost attempt, before the person starts it again. Without an answer the turn
    /// can run again.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime.settle_lost_attempt_for_retry` of Hermes.
    pub(super) async fn answer_of_lost(
        &self,
        binding: &Live<'a>,
        task: &Task<'a>,
    ) -> Done<Option<Task<'a>>> {
        match self.clear_lost(binding, task).await? {
            Outcome::IsStopped(true) => Ok(None),
            Outcome::IsStopped(false) => Err(wrong_step(
                "the lost attempt is still being resolved; retry shortly",
            )),
            Outcome::Ended(receipt) => {
                let lease = self.lease(binding).await?;
                let step = "reopen_deferred_task";
                let open = self.fenced(step, None, task, &lease, json!({})).await?;
                let done = self.resolve(Some(binding), &open, &lease, &receipt);
                done.await.map(Some)
            }
        }
    }

    /// Before a lost turn waits for the person: ends its attempt where that still holds the chat of the member. Whether
    /// the attempt had an answer, and the turn ended with it.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._settled_lost_attempt` of Hermes.
    pub(super) async fn ended_lost(&self, binding: &Live<'a>, task: &Task<'a>) -> Done<bool> {
        let look = async {
            let Some(chat) = self.way(binding, task).await?.chat() else {
                return Ok(Outcome::IsStopped(false));
            };
            if !can(&chat.transport, DISCARD).await? {
                return Ok(Outcome::IsStopped(false));
            }
            let info = chat.info().await?;
            if !is_unknown(&info) {
                return Ok(Outcome::IsStopped(false));
            }
            chat.discard(task, &info).await
        };
        let about = format!("task {} lost run is unresolved", task.id());
        let Some(Outcome::Ended(receipt)) = self.or_note(&about, look.await).await? else {
            return Ok(false);
        };
        let lease = self.lease(binding).await?;
        self.resolve(Some(binding), task, &lease, &receipt).await?;
        Ok(true)
    }
}
