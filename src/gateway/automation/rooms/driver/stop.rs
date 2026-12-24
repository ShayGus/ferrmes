//! The stop of a turn. The storage keeps the wish of the person first. The turn ends when its member says that it
//! stopped, or with the answer that was ready before.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::{
    KEPT, Rooms, STALE_TASK, Task, WRONG_STATE, WRONG_STEP, can,
    chat::{Chat, Way},
    lost::{DISCARD, is_unknown},
    receipt::{Outcome, is_active, is_active_for},
    wrong_step,
};
use crate::gateway::{
    access::{
        ask::{Done, is_a},
        dictionary::Dictionary,
    },
    rules::{HermesError, Rule, live::Live, macros::flow},
    turn::tools::or_nothing,
};

/// So often a stop looks at the turn again, when the turn changed at the same time.
const TRIES: usize = 8;
/// A member that stopped says one of these words.
const STOPPED: [&str; 2] = ["cancelled", "interrupted"];
/// The start of the note about a stop that must wait.
pub(super) const WAITS: &str = "stop retry remains pending";
/// The function that takes a turn out of the queue of its member. Only some members have it.
const WITHDRAW: &str = "withdraw";
const HAS_STOPPED: &str =
    "tui_gateway.hosted_room_driver:HostedRoomRuntime._peer_stop_acknowledged";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime.cancel",
        |call, cancel_id: String, acknowledge: bool| async {
            let identity = Live::argument(call, "identity");
            let rooms = Rooms::of(call);
            rooms.cancel(&identity, cancel_id, acknowledge).await
        }
    )
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime.deferred_stop_confirmed",
        |call, room_id: Value| async {
            let (rooms, task) = (Rooms::of(call), Task::of(call).await?);
            rooms.can_cancel_waiting(&room_id, &task).await
        }
    )
    .keeps(KEPT),
    flow!(HAS_STOPPED, |call| async {
        let (rooms, task) = (Rooms::of(call), Task::of(call).await?);
        rooms
            .has_stopped(&Live::argument(call, "binding"), &task)
            .await
    })
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime._interrupt_stopping_task",
        |call| async {
            let (rooms, task) = (Rooms::of(call), Task::of(call).await?);
            let binding = Live::argument(call, "binding");
            let end = rooms.stop_member(&binding, &task).await?;
            Ok(matches!(end, Outcome::IsStopped(true)))
        }
    )
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime._interrupt_stale_admission",
        |call, profile: Value, session_id: String, info: Dictionary| async {
            let binding = Live::argument(call, "binding");
            let transport = Live::argument(call, "transport");
            let chat = Chat {
                transport,
                profile,
                id: session_id,
            };
            Rooms::of(call).stop_old(&chat, &binding, &info).await?;
            Ok(false)
        }
    )
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime._settle_stopping_completion",
        |call| async {
            let (rooms, task) = (Rooms::of(call), Task::of(call).await?);
            let (binding, lease) = (
                Live::argument(call, "binding"),
                Live::argument(call, "lease"),
            );
            rooms.end_with_answer(&binding, &task, &lease).await
        }
    )
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime._retry_stopping_tasks",
        |call| async {
            let (binding, lease) = (
                Live::argument(call, "binding"),
                Live::argument(call, "lease"),
            );
            Rooms::of(call).retry_stops(&binding, lease).await
        }
    )
    .keeps(KEPT),
];

impl<'a> Rooms<'a> {
    /// Keeps the wish to stop, and ends the turn when its member stopped. Without `can_ask` only the storage changes:
    /// the caller holds a lock then, and the worker asks the member later.
    async fn cancel(
        &self,
        identity: &Live<'a>,
        mut cancel_id: String,
        can_ask: bool,
    ) -> Done<Live<'a>> {
        for _ in 0..TRIES {
            let before = self.task(identity).await?;
            if before.is(&["cancelled"]) {
                return Ok(before.object);
            }
            if before.has_ended() {
                let text = format!("cannot cancel task in state '{}'", before.status());
                return Err(wrong_step(text));
            }
            if before.is(&["stopping"]) {
                // This stop joins the one that the storage has already.
                cancel_id = or_nothing(&before.value("cancel_id"));
            }
            let is_waiting = before.is(&["deferred"]);
            if is_waiting && self.0.child("confirm_deferred_stop").await?.is_some() {
                if !can_ask {
                    return Ok(before.object);
                }
                let args = (before.room(), &before.object);
                let is_sure = self.0.make("confirm_deferred_stop", args).await?;
                let is_sure = match is_sure {
                    Some(is_sure) => is_sure.is_true().await?,
                    None => false,
                };
                if !is_sure {
                    // The question can end the turn with an answer, so the state is read again.
                    return Ok(self.task(identity).await?.object);
                }
            }
            let is_direct = is_waiting || before.is(&["queued"]);
            let step = if is_direct {
                "cancel_task"
            } else {
                "begin_task_cancel"
            };
            let named = json!({
                "cancel_id": cancel_id,
                "expected_cancel_generation": before.value("cancel_generation"),
                "clock": self.clock(),
            });
            let result = match self.step(step, vec![json!(identity)], named).await {
                Err(error) if is_a(&self.0, &error, &[WRONG_STEP, STALE_TASK]).await? => continue,
                result => Task::read(result?).await?,
            };
            if is_direct && can_ask && is_waiting {
                self.withdraw(&before).await?;
            }
            if !is_direct && can_ask {
                let end = self.stop_now(&result, &cancel_id).await;
                self.or_note("stop remains pending", end).await?;
            }
            self.wake().await?;
            return Ok(if is_direct {
                result.object
            } else {
                self.task(identity).await?.object
            });
        }
        let last = self.task(identity).await?;
        if last.is(&["cancelled"]) {
            return Ok(last.object);
        }
        Err(wrong_step(format!(
            "cancel kept losing races with task transitions (last observed state '{}')",
            last.status()
        )))
    }

    async fn stop_now(&self, task: &Task<'a>, cancel_id: &str) -> Done<()> {
        let Some(binding) = self.binding(&task.room()).await? else {
            return Ok(());
        };
        let lease = self.lease(&binding).await?;
        let is_stopped = self.has_stopped_by_name(&binding, task).await?
            || (!self.end_with_answer(&binding, task, &lease).await?
                && self.stop_or_end(&binding, task, &lease).await? == Some(true));
        if is_stopped {
            self.complete(task, Some(cancel_id)).await?;
        }
        Ok(())
    }

    /// Takes a cancelled turn out of the queue of its member. It cannot run there any more, so this is not a must.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._withdraw_cancelled` of Hermes.
    async fn withdraw(&self, task: &Task<'a>) -> Done<()> {
        let Some(binding) = self.binding(&task.room()).await? else {
            return Ok(());
        };
        if self.is_remote(task).await? {
            return Ok(());
        }
        let withdraw = async {
            let Some(chat) = self.way(&binding, task).await?.chat() else {
                return Ok(());
            };
            if !can(&chat.transport, WITHDRAW).await? {
                return Ok(());
            }
            let generation = task.generation()?;
            let more = json!({"expected_task_id": task.id(), "execution_generation": generation});
            chat.ask::<Value>(WITHDRAW, more).await.map(drop)
        };
        let done = withdraw.await;
        if let Err(error) = &done
            && !error.is_cancel()
        {
            let log = self.0.other("tui_gateway.hosted_room_driver:logger");
            let args = ("Cancelled turn left queued at its member: %s", error);
            let named = json!({"exc_info": error});
            log.call_named::<()>("warning", args, named).await?;
        }
        let about = "cancelled turn left queued at its member";
        self.or_note(about, done).await.map(drop)
    }

    /// Whether a turn that waits for the person can end as cancelled. Another program can still run it, so that one must
    /// say that nothing runs. When the member has an answer, the turn ends with it here, and not as cancelled.
    async fn can_cancel_waiting(&self, room: &Value, task: &Task<'a>) -> Done<bool> {
        let Some(binding) = self.binding(room).await? else {
            return Ok(false);
        };
        let is_elsewhere = self.is_elsewhere(&binding, task).await?;
        let about = format!("stop of deferred task {} is unconfirmed", task.id());
        let end = self.end_of_waiting(&binding, task, is_elsewhere).await;
        match self.or_note(&about, end).await? {
            Some(Outcome::IsStopped(is_stopped)) => Ok(is_stopped),
            None => Ok(false),
            Some(Outcome::Ended(receipt)) => {
                let lease = self.lease(&binding).await?;
                let step = "reopen_deferred_task";
                let open = self.fenced(step, None, task, &lease, json!({})).await?;
                self.resolve(Some(&binding), &open, &lease, &receipt)
                    .await?;
                Ok(false)
            }
        }
    }

    async fn end_of_waiting(
        &self,
        binding: &Live<'a>,
        task: &Task<'a>,
        is_elsewhere: bool,
    ) -> Done<Outcome> {
        let chat = match self.way(binding, task).await? {
            Way::Open(chat) => chat,
            // Without a chat nothing runs. Another program gave the same answer.
            Way::NoChat(_) => return Ok(Outcome::IsStopped(true)),
            Way::None => return Ok(Outcome::IsStopped(false)),
        };
        match self.stop_member(binding, task).await? {
            Outcome::IsStopped(_) if !is_elsewhere => self.clear_lost(binding, task).await,
            // An earlier call can have kept the answer while only its reply was lost.
            Outcome::IsStopped(true) => {
                let receipt = chat.receipt(task).await?;
                Ok(receipt.map_or(Outcome::IsStopped(true), Outcome::Ended))
            }
            end => Ok(end),
        }
    }

    /// Ends the cancelled turn in the storage.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._complete_cancel` of Hermes.
    pub(super) async fn complete(&self, task: &Task<'a>, cancel_id: Option<&str>) -> Done<()> {
        let known = || task.value("cancel_id");
        let named = json!({
            "clock": self.clock(),
            "cancel_id": cancel_id.map_or_else(known, Value::from),
            "expected_cancel_generation": task.value("cancel_generation"),
        });
        let args = vec![task.lazy("identity")];
        self.step("complete_task_cancel", args, named)
            .await
            .map(drop)
    }

    /// Ends a turn that must stop, with its receipt or because its member stopped. Whether it ended.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._finish_stop` of Hermes.
    pub(super) async fn finish_stop(
        &self,
        binding: &Live<'a>,
        task: &Task<'a>,
        lease: &Live<'a>,
    ) -> Done<bool> {
        match self.end_with_answer(binding, task, lease).await {
            Err(error) if !is_a(&self.0, &error, &[WRONG_STATE]).await? => {
                // A member that cannot give its messages can still stop.
                self.or_note(WAITS, Err::<(), HermesError>(error)).await?;
            }
            is_ended => {
                if is_ended? {
                    return Ok(true);
                }
            }
        }
        let is_stopped = self.stop_or_end(binding, task, lease).await?;
        if is_stopped == Some(true) {
            self.end_stopped(binding, task, lease).await?;
        }
        Ok(is_stopped != Some(false))
    }

    /// Whether the member stopped. `None`: it had an answer, and the turn ended with it here.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._stop_or_settle` of Hermes.
    async fn stop_or_end(
        &self,
        binding: &Live<'a>,
        task: &Task<'a>,
        lease: &Live<'a>,
    ) -> Done<Option<bool>> {
        match self.stop_member(binding, task).await? {
            Outcome::IsStopped(is_stopped) => Ok(Some(is_stopped)),
            Outcome::Ended(receipt) => {
                let step = "settle_stopping_task";
                let more = receipt.fields.named();
                self.fenced(step, Some(binding), task, lease, more).await?;
                Ok(None)
            }
        }
    }

    async fn has_stopped_by_name(&self, binding: &Live<'a>, task: &Task<'a>) -> Done<bool> {
        let args = (binding, &task.object);
        self.0.call("_peer_stop_acknowledged", args).await
    }

    /// Whether a member outside this program says already that exactly this attempt stopped.
    async fn has_stopped(&self, binding: &Live<'a>, task: &Task<'a>) -> Done<bool> {
        let transport = self.transport(binding, task).await?;
        if transport.is_none() || self.is_plain(transport.as_ref()).await? {
            return Ok(false);
        }
        let Some(chat) = self.way(binding, task).await?.chat() else {
            return Ok(false);
        };
        let info = chat.info().await?;
        let generation = info.value("execution_generation").as_i64();
        Ok(!is_active(&info)
            && has_stopped(&info)
            && or_nothing(&info.value("task_id")) == task.id()
            && generation.unwrap_or_default() == task.generation()?)
    }

    /// Stops the member of a turn.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._stop_outcome` of Hermes.
    async fn stop_member(&self, binding: &Live<'a>, task: &Task<'a>) -> Done<Outcome> {
        let chat = match self.way(binding, task).await? {
            Way::Open(chat) => chat,
            // A turn of this program cannot live without its chat. Nobody knows that about another gateway.
            Way::NoChat(transport) => {
                let is_plain = self.is_plain(Some(&transport)).await?;
                return Ok(Outcome::IsStopped(is_plain));
            }
            Way::None => return Ok(Outcome::IsStopped(false)),
        };
        let info = chat.info().await?;
        if is_unknown(&info)
            && task.is(&["stopping", "deferred"])
            && can(&chat.transport, DISCARD).await?
        {
            return chat.discard(task, &info).await;
        }
        if !is_active(&info) {
            // The answer can be there since the last look, and then it counts more than the stop.
            let receipt = chat.receipt(task).await?;
            return Ok(receipt.map_or(Outcome::IsStopped(true), Outcome::Ended));
        }
        if !is_active_for(&info, &task.id(), true) {
            self.stop_old(&chat, binding, &info).await?;
            return Ok(Outcome::IsStopped(false));
        }
        let result = chat.interrupt(&task.id()).await?;
        let is_stopped = result.value("interrupted") == true || has_stopped(&result);
        Ok(Outcome::IsStopped(is_stopped))
    }

    /// Stops an old turn that still holds the chat of the member, when no attempt of the storage belongs to it. The next
    /// try of the stop then finds the chat free.
    async fn stop_old(&self, chat: &Chat<'a>, binding: &Live<'a>, info: &Dictionary) -> Done<()> {
        let old = or_nothing(&info.value("task_id"));
        if old.is_empty() {
            return Ok(());
        }
        let room: Value = binding.field("room_id").await?;
        let mut alive = HashSet::new();
        for status in ["running", "indeterminate"] {
            let tasks = self.tasks(&room, Some(status)).await?;
            alive.extend(tasks.iter().map(Task::id));
        }
        if alive.contains(&old) {
            return Ok(());
        }
        let mut all = self.tasks(&room, None).await?.into_iter();
        let Some(task) = all.find(|task| task.id() == old) else {
            return Ok(());
        };
        // An attempt on another gateway stays, because a new try of the person finds it again.
        if self.is_remote(&task).await? {
            return Ok(());
        }
        match chat.interrupt(&old).await {
            Err(error) if is_a(&self.0, &error, &super::NO_ANSWER).await? => Ok(()),
            done => done.map(drop),
        }
    }

    /// Ends a turn that must stop with the answer that came before the stop.
    async fn end_with_answer(
        &self,
        binding: &Live<'a>,
        task: &Task<'a>,
        lease: &Live<'a>,
    ) -> Done<bool> {
        let Some(chat) = self.way(binding, task).await?.chat() else {
            return Ok(false);
        };
        let Some(receipt) = chat.receipt(task).await? else {
            return Ok(false);
        };
        let (step, more) = ("settle_stopping_task", receipt.fields.named());
        self.fenced(step, Some(binding), task, lease, more).await?;
        Ok(true)
    }

    /// Goes on with the stops of a room. Whether one of them still waits for its member.
    pub(super) async fn retry_stops(&self, binding: &Live<'a>, mut lease: Live<'a>) -> Done<bool> {
        let room: Value = binding.field("room_id").await?;
        for task in self.tasks(&room, Some("stopping")).await? {
            let stop = async {
                lease = self.renewed(lease.clone(), false).await?;
                if self.has_stopped_by_name(binding, &task).await? {
                    return self.complete(&task, None).await.map(|()| true);
                }
                self.finish_stop(binding, &task, &lease).await
            };
            let is_ended = stop.await;
            if self.or_note(WAITS, is_ended).await? == Some(true) {
                continue;
            }
            if !self.give_up_stop(binding, &task).await? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// A member outside this program that does not answer to a stop can be away for long, so the queue of the room goes
    /// on. The turn waits for the person then, because it can still run there.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._defer_unconfirmed_stop` of Hermes.
    pub(super) async fn give_up_stop(&self, binding: &Live<'a>, task: &Task<'a>) -> Done<bool> {
        if !self.is_elsewhere(binding, task).await? {
            return Ok(false);
        }
        let since = task.time("updated_at").unwrap_or_default();
        if self.now().await? < since + self.seconds("indeterminate_defer_seconds").await? {
            return Ok(false);
        }
        // The question to the member can last longer than the lease.
        let lease = self.lease(binding).await?;
        let (step, more) = (
            "defer_unconfirmed_stop",
            json!({"reason": "member_unavailable"}),
        );
        self.fenced(step, Some(binding), task, &lease, more).await?;
        Ok(true)
    }
}

impl Chat<'_> {
    /// Stops the turn that the member works on, if it is this one.
    async fn interrupt(&self, id: &str) -> Done<Dictionary> {
        let more = json!({"expected_task_id": id});
        self.report("interrupt", more).await
    }
}

fn has_stopped(info: &Dictionary) -> bool {
    STOPPED.contains(&or_nothing(&info.value("status")).as_str())
}
