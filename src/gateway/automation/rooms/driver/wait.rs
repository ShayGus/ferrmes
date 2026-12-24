//! Waits for the end of a turn. The member answers in its own chat, so this looks there some times each second, and
//! also shows the person what the member does now.

use serde_json::{Value, json};

use super::{
    KEPT, Rooms, STALE_LEASE, Task, WRONG_STATE, chat::Chat, monotonic, receipt::Receipt, says,
    stop::WAITS,
};
use crate::gateway::{
    access::{
        ask::{Done, is_a},
        dictionary::Dictionary,
    },
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
    },
    turn::tools::{or_nothing, tell},
};

/// The looks of a while. They are a call of their own, so Python can forget their objects.
const WHILE: &str =
    "tui_gateway.hosted_room_driver:HostedRoomRuntime._wait_for_terminal.<locals>.a_while";
const LOOKS: usize = 40;
/// The start of the id of a stop that no person asked for.
const LIMIT: &str = "deadline:";
const TOO_LONG: &str = "This Group Chat turn exceeded its configured time limit and was stopped.";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    inner!(WHILE, |call,
                   profile: Value,
                   session_id: String,
                   deadline: f64,
                   failed_at: Option<f64>| async {
        let wait = Wait {
            rooms: Rooms::of(call),
            binding: Live::argument(call, "binding"),
            attempt: Live::argument(call, "attempt"),
            chat: Chat {
                transport: Live::argument(call, "transport"),
                profile,
                id: session_id,
            },
            deadline,
        };
        let lease = Live::argument(call, "lease");
        let (lease, failed_at, end) = wait.a_while(lease, failed_at).await?;
        Ok(json!([lease, failed_at, end]))
    })
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime._report_pending_action",
        |call, session_id: String, info: Dictionary| async {
            let task = Task::of(call).await?;
            Rooms::of(call).report(&task, &session_id, &info).await
        }
    )
    .keeps(KEPT),
];

/// The end of a wait: the receipt, or `None` when the turn ended without this one.
type End = Option<(Option<Receipt>,)>;

struct Wait<'a> {
    rooms: Rooms<'a>,
    binding: Live<'a>,
    attempt: Live<'a>,
    chat: Chat<'a>,
    deadline: f64,
}

impl<'a> Rooms<'a> {
    /// Waits for the receipt of an attempt. `None` when somebody else ended the turn, or when this program stops.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._wait_for_terminal` of Hermes.
    pub(super) async fn wait(
        &self,
        binding: &Live<'a>,
        attempt: &Live<'a>,
        chat: &Chat<'a>,
        deadline: f64,
    ) -> Done<Option<Receipt>> {
        let known = json!({
            "self": self.0, "binding": binding, "attempt": attempt, "transport": chat.transport,
            "profile": chat.profile, "session_id": chat.id, "deadline": deadline,
        });
        let a_while = self
            .0
            .callback(WHILE, known, &["lease", "failed_at"])
            .await?;
        let Some(a_while) = a_while else {
            return Ok(None);
        };
        let mut lease = attempt.part("lease").await?;
        let mut failed_at: Option<f64> = None;
        while !self.is_stopping().await? {
            let state = a_while.part_of("", (&lease, failed_at)).await?;
            if let Some((receipt,)) = state.value::<End>(2).await? {
                return Ok(receipt);
            }
            failed_at = state.value(1).await?;
            lease = state.part_of("__getitem__", [0]).await?;
        }
        Ok(None)
    }

    /// [`Rooms::report`] by its name in Python.
    pub(super) async fn report_by_name(
        &self,
        task: &Task<'a>,
        chat: &str,
        info: &Dictionary,
    ) -> Done<()> {
        let named = json!({"session_id": chat, "info": info});
        let report = "_report_pending_action";
        self.0.call_named(report, [&task.object], named).await
    }

    /// Shows what the member does, and the question that waits for the person.
    pub(super) async fn report(&self, task: &Task<'a>, chat: &str, info: &Dictionary) -> Done<()> {
        self.show_progress(task, info).await?;
        if self.0.child("pending_action").await?.is_none() {
            return Ok(());
        }
        let question = info.some("pending_approval").cloned();
        let question = question.unwrap_or_else(|| info.value("approval"));
        let action = match Dictionary::of(&question) {
            None => Value::Null,
            Some(mut question) => {
                let mut choices = members_of(&question.value("choices"));
                // An answer for all later questions is not possible from a room.
                choices.retain(|choice| choice == "once" || choice == "deny");
                if choices.is_empty() {
                    choices = vec!["once".into(), "deny".into()];
                }
                question.put("choices", choices);
                json!({
                    "kind": "approval", "task_id": task.id(),
                    "execution_generation": task.generation()?,
                    "run_id": info.value("run_id"), "session_id": chat,
                    "request_id": question.value("request_id"), "approval": question,
                })
            }
        };
        let args = (task.room(), task.member(), action);
        tell(&self.0, "pending_action", args).await
    }

    /// Ends a turn whose member stopped. A turn that lasted too long failed, and says so.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._complete_acknowledged_stop` of Hermes.
    pub(super) async fn end_stopped(
        &self,
        binding: &Live<'a>,
        task: &Task<'a>,
        lease: &Live<'a>,
    ) -> Done<()> {
        if !is_limit(task) {
            return self.complete(task, None).await;
        }
        let seconds: Value = self.0.field("turn_timeout_seconds").await?;
        let more = json!({
            "settlement_id": limit(task)?, "status": "failed",
            "result": {
                "error": TOO_LONG, "reason_code": "turn_deadline_exceeded",
                "timeout_seconds": seconds,
            },
        });
        let step = "settle_stopping_task";
        self.fenced(step, Some(binding), task, lease, more)
            .await
            .map(drop)
    }

    /// Stops an attempt that lasted too long.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._expire_attempt_deadline` of Hermes.
    pub(super) async fn end_late(
        &self,
        binding: &Live<'a>,
        task: &Task<'a>,
        lease: &Live<'a>,
    ) -> Done<()> {
        let task = if task.is(&["running", "indeterminate"]) {
            let named = json!({
                "clock": self.clock(), "cancel_id": limit(task)?,
                "expected_cancel_generation": super::whole(&task.row, "cancel_generation")?,
            });
            let args = vec![task.lazy("identity")];
            Task::read(self.step("begin_task_cancel", args, named).await?).await?
        } else {
            task.clone()
        };
        // The stop of a person that came first stays a stop of a person.
        if !task.is(&["stopping"]) || !is_limit(&task) {
            return Ok(());
        }
        let lease = self.renewed(lease.clone(), true).await?;
        if !self.finish_stop(binding, &task, &lease).await? {
            let text = "exceeded its deadline; stop remains pending";
            self.note(&format!("task {} {text}", task.id())).await?;
        }
        Ok(())
    }

    /// Waits until something new happens, or for some seconds.
    async fn pause(&self, seconds: f64) -> Done<()> {
        tell(&self.0, "_wake.wait", [seconds]).await?;
        tell(&self.0, "_wake.clear", ()).await
    }
}

fn limit(task: &Task<'_>) -> Done<String> {
    Ok(format!("{LIMIT}{}", task.generation()?))
}

fn is_limit(task: &Task<'_>) -> bool {
    or_nothing(&task.value("cancel_id")).starts_with(LIMIT)
}

fn members_of(value: &Value) -> Vec<Value> {
    crate::gateway::rules::values::members(value)
        .cloned()
        .unwrap_or_default()
}

impl<'a> Wait<'a> {
    async fn a_while(
        &self,
        mut lease: Live<'a>,
        mut failed_at: Option<f64>,
    ) -> Done<(Live<'a>, Option<f64>, End)> {
        let rooms = &self.rooms;
        // The lease must get a new end in the second half of its time, also when a look comes only now and then.
        let seconds = rooms.seconds("active_poll_interval_seconds").await?;
        let most = seconds.min(rooms.seconds("lease_ttl_seconds").await? / 4.0);
        for _ in 0..LOOKS {
            let end = self.look(&mut lease, &mut failed_at, most).await?;
            if end.is_some() || rooms.is_stopping().await? {
                return Ok((lease, failed_at, end));
            }
        }
        Ok((lease, failed_at, None))
    }

    async fn look(
        &self,
        lease: &mut Live<'a>,
        failed_at: &mut Option<f64>,
        most: f64,
    ) -> Done<End> {
        let rooms = &self.rooms;
        let task = rooms.task(self.attempt.part("identity").await?).await?;
        if task.has_ended() {
            return Ok(Some((None,)));
        }
        if task.is(&["stopping"]) {
            let is_ended = self.stop(&task, lease, failed_at).await?;
            if !is_ended {
                rooms.pause(most).await?;
            }
            return Ok(is_ended.then_some((None,)));
        }
        if monotonic(&rooms.0).await? >= self.deadline {
            rooms.end_late(&self.binding, &task, lease).await?;
            return Ok(Some((None,)));
        }
        *lease = rooms.renewed(lease.clone(), false).await?;
        match self.watch(&task).await {
            Ok(None) => *failed_at = None,
            Ok(receipt) => return Ok(Some((receipt,))),
            Err(error) => {
                if self.must_raise(&error).await? {
                    return Err(error);
                }
                let about = format!("task {} observation failed after submit", task.id());
                rooms.note_error(&about, &error).await?;
                if self.is_silent(failed_at).await? {
                    let args = vec![json!(self.attempt), json!(lease)];
                    let named = json!({"clock": rooms.clock()});
                    let step = "mark_attempt_indeterminate";
                    rooms.quiet_step(step, args, named).await?;
                    return Ok(Some((None,)));
                }
            }
        }
        let rest = self.deadline - monotonic(&rooms.0).await?;
        rooms.pause(most.min(rest.max(0.0))).await?;
        Ok(None)
    }

    async fn watch(&self, task: &Task<'a>) -> Done<Option<Receipt>> {
        if let Some(receipt) = self.chat.receipt(task).await? {
            return Ok(Some(receipt));
        }
        let info = self.chat.info().await?;
        self.rooms
            .report_by_name(task, &self.chat.id, &info)
            .await?;
        Ok(None)
    }

    /// Whether an error ends the wait. The others come from a member that cannot answer for a moment.
    async fn must_raise(&self, error: &HermesError) -> Done<bool> {
        let near = &self.rooms.0;
        Ok(error.is_cancel()
            || is_a(near, error, &[WRONG_STATE]).await?
            || says(near, error, "not_admitted").await?
            || says(near, error, "refused_before_submit").await?)
    }

    /// Goes on with a stop. Whether the wait ends: the scan of the room can go on with the stop too.
    async fn stop(
        &self,
        task: &Task<'a>,
        lease: &mut Live<'a>,
        failed_at: &mut Option<f64>,
    ) -> Done<bool> {
        let rooms = &self.rooms;
        let stop = async {
            *lease = rooms.renewed(lease.clone(), false).await?;
            rooms.finish_stop(&self.binding, task, lease).await
        };
        match stop.await {
            Ok(true) => return Ok(true),
            Ok(false) => {}
            Err(error) => {
                if error.is_cancel() || is_a(&rooms.0, &error, &[STALE_LEASE]).await? {
                    return Err(error);
                }
                rooms.note_error(WAITS, &error).await?;
                if self.is_silent(failed_at).await? {
                    return Ok(true);
                }
            }
        }
        rooms.give_up_stop(&self.binding, task).await
    }

    /// Whether the member did not answer for as long as a lease lasts.
    async fn is_silent(&self, failed_at: &mut Option<f64>) -> Done<bool> {
        let since = match *failed_at {
            Some(since) => since,
            None => *failed_at.insert(self.rooms.now().await?),
        };
        let seconds = self.rooms.now().await? - since;
        Ok(seconds >= self.rooms.seconds("lease_ttl_seconds").await?)
    }
}
