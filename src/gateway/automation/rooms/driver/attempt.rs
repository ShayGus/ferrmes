//! One attempt of a turn: opens the chat of the member, sends the words there, and keeps the answer. An attempt that
//! reached its member never counts as failed without a proof, because the member can still answer.

use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};

use super::{
    KEPT, NO_ROOM, Rooms, STALE_LEASE, STALE_TASK, Task, WRONG_STATE,
    chat::{Chat, about},
    leases::{ends_at, number_of},
    monotonic,
    receipt::{Receipt, receipt_of},
    says, text_of, whole,
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::{
        ask::{Done, is_a},
        dictionary::Dictionary,
    },
    automation::tools::with_all,
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Record, Tuple, is_true},
    },
    turn::tools::{inside, tell},
};

const NO_FILES: &str = "tui_gateway.hosted_room_driver:AttachmentsUnsupportedError";
const TOO_LARGE: &str = "request_too_large";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[flow!(
    "tui_gateway.hosted_room_driver:HostedRoomRuntime._on_terminal",
    |call, receipt: Dictionary| async {
        let (rooms, binding) = (Rooms::of(call), Live::argument(call, "binding"));
        let attempt = Live::argument(call, "attempt");
        let done = if receipt.value("status") == "cancelled" {
            Ok(())
        } else {
            rooms.keep_answer(&binding, &attempt, &receipt).await
        };
        rooms.wake().await?;
        done
    }
)
.keeps(KEPT)];

/// The names of an attempt.
struct Attempt<'a> {
    object: Live<'a>,
    room: Value,
    id: Value,
    generation: i64,
}

impl<'a> Attempt<'a> {
    async fn of(object: &Live<'a>) -> Done<Self> {
        let identity: Record<Dictionary> = object.field("identity").await?;
        Ok(Self {
            room: identity.fields.value("room_id"),
            id: identity.fields.value("task_id"),
            generation: object.field("execution_generation").await?,
            object: object.clone(),
        })
    }
}

impl<'a> Rooms<'a> {
    /// Runs one attempt until its turn ends, or until somebody else must go on with it.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._execute_attempt` of Hermes.
    pub(super) async fn run(
        &self,
        binding: &Live<'a>,
        task: &Task<'a>,
        attempt: &Live<'a>,
    ) -> Done<()> {
        let room: Value = binding.field("room_id").await?;
        let identity = attempt.part("identity").await?;
        self.locked(self.0.put("_current_tasks", &room, identity))
            .await?;
        let is_sent = AtomicBool::new(false);
        let done = match self.send(binding, task, attempt, &is_sent).await {
            Err(error) if !error.is_cancel() => {
                self.after(
                    binding,
                    task,
                    attempt,
                    &error,
                    is_sent.load(Ordering::Relaxed),
                )
                .await
            }
            done => done,
        };
        let end = async {
            tell(&self.0, "_current_tasks.pop", (&room, Value::Null)).await?;
            // The answer can be the next turn of the same room. This thread had the place of the room, so the room gets
            // one more look after it.
            tell(&self.0, "_rooms_needing_reschedule.add", [&room]).await
        };
        self.locked(end).await?;
        done
    }

    async fn send(
        &self,
        binding: &Live<'a>,
        task: &Task<'a>,
        attempt: &Live<'a>,
        is_sent: &AtomicBool,
    ) -> Done<()> {
        let transport = self.transport(binding, task).await?;
        let missing = || {
            let text = "'NoneType' object has no attribute 'resolve_exact'";
            HermesError::new("builtins:AttributeError", text)
        };
        let transport = transport.ok_or_else(missing)?;
        let files = task.row.part("payload").value("attachments");
        if is_true(&files) && !says(&transport, &transport, "accepts_attachments").await? {
            // The member would answer without the files, and a new try has the same way.
            let text =
                "attachments_unsupported_on_route: this member's route cannot carry attached files";
            return Err(HermesError::new(NO_FILES, text));
        }
        // Another turn can hold the profile longer than a lease lasts, so the lease stays alive during the wait too.
        let renew = json!({(NEW.as_str()): "functools:partial", "named": {"force": true},
            "args": [inside(&self.0, "_renew_lease_if_needed")]});
        let interval = self.seconds("lease_ttl_seconds").await? / 3.0;
        let keeper = self.0.other("tui_gateway.hosted_room_driver:LeaseKeeper");
        let args = (inside(attempt, "lease"), renew);
        let scope = keeper.open("", args, json!({"interval": interval})).await?;
        let work = async {
            // An error here means that the lease is lost, before the member got anything.
            tell(&scope.object()?, "renew_now", ()).await?;
            self.talk(binding, task, attempt, &transport, &files, is_sent)
                .await
        };
        let done = self.0.within("turn_lock", [task.profile()], work).await;
        scope.leave(done).await
    }

    /// The part that holds the profile of the member.
    async fn talk(
        &self,
        binding: &Live<'a>,
        task: &Task<'a>,
        attempt: &Live<'a>,
        transport: &Live<'a>,
        files: &Value,
        is_sent: &AtomicBool,
    ) -> Done<()> {
        let room: Value = binding.field("room_id").await?;
        let profile = task.profile();
        let id = Chat::open(transport, &room, &profile, true).await?;
        let chat = Chat {
            transport: transport.clone(),
            profile,
            id: id.unwrap_or_default(),
        };
        // From here an error says nothing about the member: it can have the words already.
        is_sent.store(true, Ordering::Relaxed);
        let deadline = monotonic(&self.0).await? + self.seconds("turn_timeout_seconds").await?;
        let on_terminal = json!({(NEW.as_str()): "functools:partial", "named": {},
            "args": [inside(&self.0, "_on_terminal"), binding, attempt]});
        let more = json!({
            "prompt": task.row.part("payload").value("prompt"),
            "task": inside(attempt, "identity"),
            "execution_generation": inside(attempt, "execution_generation"),
            "attachments": files,
            "member_id": task.member(),
            "on_terminal": on_terminal,
        });
        let named = with_all(super::chat::its_name(&chat.profile, &chat.id), more);
        transport.make_named("submit", (), named).await?;
        let args = (task.route(), Value::Null);
        tell(&self.0, "_unavailable_route_retries.pop", args).await?;
        if let Some(receipt) = self.wait(binding, attempt, &chat, deadline).await? {
            let named = with_all(receipt.fields.named(), json!({"clock": self.clock()}));
            self.quiet_step("settle_task", vec![json!(attempt)], named)
                .await?;
        }
        Ok(())
    }

    /// What an error of an attempt means for its turn.
    async fn after(
        &self,
        binding: &Live<'a>,
        task: &Task<'a>,
        object: &Live<'a>,
        error: &HermesError,
        is_sent: bool,
    ) -> Done<()> {
        let attempt = Attempt::of(object).await?;
        let room: Value = binding.field("room_id").await?;
        if is_a(&self.0, error, &[STALE_LEASE, STALE_TASK]).await? {
            self.drop_lease(&room).await?;
            return self.note_error(&about(&attempt.id, "fenced"), error).await;
        }
        // The error can have words of the person or a key. The log gets only one of two fixed words.
        let args = (error, "reason", Value::Null);
        let reason: Value = self.0.function("builtins:getattr", args).await?;
        let reason = if reason == TOO_LARGE {
            TOO_LARGE
        } else {
            "attempt_failed"
        };
        tracing::warn!("hosted room task {}: {reason}", str_of(&attempt.id));
        // The work with the files said no before the start, and a new try cannot change that.
        if says(&self.0, error, "refused_before_submit").await? || !is_sent {
            return self.fail(&attempt, error).await;
        }
        let is_refused = !says(&self.0, error, "ambiguous").await?
            && says(&self.0, error, "not_admitted").await?;
        if !is_refused {
            self.doubt(&room, &attempt).await?;
            let start = about(&attempt.id, "observation failed after submit");
            return self.note_error(&start, error).await;
        }
        let named = json!({"clock": self.clock()});
        let step = "requeue_not_admitted_task";
        match self.quiet_step(step, vec![json!(object)], named).await {
            Err(error) if is_a(&self.0, &error, &[STALE_LEASE, STALE_TASK]).await? => {
                self.doubt(&room, &attempt).await?;
                let start = about(&attempt.id, "not-admitted proof lost its fence");
                self.note_error(&start, &error).await
            }
            done => {
                done?;
                let delay = self.wait_with_route(task).await?;
                let delay: String = self.0.function("builtins:format", (delay, "g")).await?;
                let text = format!("was not admitted; queued for retry in {delay}s");
                self.note(&about(&attempt.id, &text)).await
            }
        }
    }

    /// The member refused the turn, so its next try waits longer each time.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._defer_unavailable_route` of Hermes.
    async fn wait_with_route(&self, task: &Task<'a>) -> Done<f64> {
        let route = task.route();
        let least = self.seconds("unavailable_retry_min_seconds").await?;
        let most = self.seconds("unavailable_retry_max_seconds").await?;
        let before: Option<Dictionary> = self
            .0
            .call("_unavailable_route_retries.get", [&route])
            .await?;
        let delay = match before {
            Some(before) => {
                let before = before.value("delay").as_f64().unwrap_or_default();
                (before * 2.0).max(least).min(most)
            }
            None => least,
        };
        let row = json!({"delay": delay, "next_attempt_at": self.now().await? + delay});
        self.0.put("_unavailable_route_retries", route, row).await?;
        Ok(delay)
    }

    /// Nobody knows what the member did. The room waits until the lease ends, and then a new lease looks for the
    /// answer.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._mark_ambiguous` of Hermes.
    async fn doubt(&self, room: &Value, attempt: &Attempt<'a>) -> Done<()> {
        let pop = self.0.make("_leases.pop", (room, Value::Null));
        let known = self.locked(pop).await?;
        let lease = attempt.object.part("lease").await?;
        let mut end = ends_at(&lease).await?;
        if let Some(known) = known
            && number_of(&known).await? == number_of(&lease).await?
        {
            end = end.max(ends_at(&known).await?);
        }
        self.0.put("_ambiguous_rooms", room, end).await
    }

    /// Keeps the answer that the member gave to this program.
    async fn keep_answer(
        &self,
        binding: &Live<'a>,
        object: &Live<'a>,
        receipt: &Dictionary,
    ) -> Done<()> {
        let attempt = Attempt::of(object).await?;
        let receipt = receipt_of(receipt, &str_of(&attempt.id), attempt.generation);
        let named = with_all(
            receipt.fields.named(),
            json!({"clock": self.clock(), "allow_expired_lease": true}),
        );
        let keep = async {
            let done = self.step("settle_task", vec![json!(object)], named).await?;
            self.publish(binding, &done).await
        };
        let Err(error) = keep.await else {
            return Ok(());
        };
        if is_a(&self.0, &error, &[STALE_LEASE, STALE_TASK]).await? {
            let done = self.keep_late_answer(binding, &attempt, &receipt).await;
            return self.or_log(done, &attempt).await;
        }
        if is_a(&self.0, &error, &[WRONG_STATE]).await? {
            // An answer that is not good must not go on as an error, because the member holds its profile now.
            let text = text_of(&self.0, &error).await?;
            let text = format!("terminal result could not be committed: {text}");
            let error = HermesError::new("builtins:RuntimeError", text);
            return self.fail(&attempt, &error).await;
        }
        Err(error)
    }

    /// Somebody changed the turn before its answer came. A stop and a turn of unknown state still take the answer.
    async fn keep_late_answer(
        &self,
        binding: &Live<'a>,
        attempt: &Attempt<'a>,
        receipt: &Receipt,
    ) -> Done<()> {
        let object = &attempt.object;
        let now = self.task(inside(object, "identity")).await?;
        if now.is(&["stopping"]) {
            let fence = json!({"expected_execution_generation": attempt.generation});
            let lease = object.part("lease").await?;
            let (step, more) = (
                "settle_stopping_task",
                with_all(receipt.fields.named(), fence),
            );
            self.fenced(step, Some(binding), &now, &lease, more).await?;
            return Ok(());
        }
        let cancels: i64 = object.field("cancel_generation").await?;
        if now.is(&["indeterminate"])
            && now.generation()? == attempt.generation
            && whole(&now.row, "cancel_generation")? == cancels
        {
            let lease = self.0.make("_ensure_lease", [binding]).await?;
            let args = (binding, &now.object, lease, receipt);
            self.0.make("_resolve_indeterminate", args).await?;
            let key = (&attempt.room, &attempt.id, attempt.generation);
            let key = Tuple { items: key };
            tell(&self.0, "_inspected_indeterminate_attempts.discard", [key]).await?;
        }
        Ok(())
    }

    async fn or_log(&self, done: Done<()>, attempt: &Attempt<'a>) -> Done<()> {
        let Err(error) = done else {
            return Ok(());
        };
        if error.is_cancel() {
            return Err(error);
        }
        if is_a(&self.0, &error, &[STALE_LEASE, STALE_TASK, NO_ROOM]).await? {
            return Ok(());
        }
        let log = self.0.other("tui_gateway.hosted_room_driver:logger");
        let args = ("task %s terminal reconciliation failed", &attempt.id);
        let named = json!({"exc_info": error});
        log.call_named("error", args, named).await
    }

    /// Ends the turn as failed, if this is still its attempt.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._settle_failure_if_current` of Hermes.
    async fn fail(&self, attempt: &Attempt<'a>, error: &HermesError) -> Done<()> {
        let id = str_of(&attempt.id);
        let text = text_of(&self.0, error).await?;
        let named = json!({
            "settlement_id": format!("failure:{id}:{}", attempt.generation),
            "status": "failed", "result": {"error": text}, "clock": self.clock(),
        });
        let object = json!(attempt.object);
        match self.quiet_step("settle_task", vec![object], named).await {
            Err(error) if is_a(&self.0, &error, &[WRONG_STATE, NO_ROOM]).await? => {}
            done => drop(done?),
        }
        self.note(&format!("task {id} failed: {text}")).await
    }
}
