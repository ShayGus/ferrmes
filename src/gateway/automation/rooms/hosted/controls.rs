//! What a person can do about a turn that did not end: drop it, or try it again. The gateway never runs a turn two
//! times, so it first asks the member what became of the turn.

use serde_json::{Value, json};

use super::{
    super::{
        driver::{Rooms, receipt::discarded},
        remote::http::ERROR,
        service::{
            PLANS, Service, WRONG_STEP, attempt_of, facts::action, member_of, name_of,
            stall::RETRY, status_of,
        },
    },
    homes,
};
use crate::gateway::{
    access::{
        ask::{Done, is_a, must},
        dictionary::Dictionary,
    },
    automation::tools::{refusal, refusal_with},
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple, is_word, members},
    },
    turn::tools::inside,
};

const BINDING: &str = "tui_gateway.hosted_room_driver:HostedRoomBinding";
const CANCEL: &str = "gateway.hosted_room_driver:cancel_task";
/// The permit for the other gateway has no use any more.
const NO_PERMIT: [&str; 2] = ["invalid_room_grant", "room_reauthorization_required"];
const TOO_OLD: &str = "the member's gateway is too old to confirm this turn never started; update it, then Discard \
                       again";
const STILL_RUNS: &str =
    "the member's gateway has not confirmed this turn's run stopped; Discard again once it has";
/// These arguments stay in Python.
const KEPT: &[&str] = &["binding"];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_hosted_controls:HostedControls._control_task",
        |call, room_id: Value, member_id: Value, task_id: Value, execution_generation: Value| async {
            let wanted = Wanted::of(room_id, &member_id, &task_id, &execution_generation)?;
            let items = Service::of(call).find(&wanted).await?;
            Ok(Tuple { items })
        }
    ),
    flow!(
        "gateway.session_hosted_controls:HostedControls.discard_room_task",
        |call, room_id: Value, member_id: Value, task_id: Value, execution_generation: Value| async {
            let wanted = Wanted::of(room_id, &member_id, &task_id, &execution_generation);
            Service::of(call).discard(wanted).await
        }
    ),
    flow!(
        "gateway.session_hosted_controls:HostedControls._discard_local",
        |call, task: Dictionary, cancel_id: String| async {
            let binding = Live::argument(call, "binding");
            Service::of(call)
                .discard_here(&binding, &task, &cancel_id)
                .await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_controls:HostedControls._discard_peer",
        |call, task: Dictionary, cancel_id: String| async {
            let binding = Live::argument(call, "binding");
            Service::of(call)
                .discard_away(&binding, &task, &cancel_id)
                .await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_controls:HostedControls.retry_room_task",
        |call, room_id: Value, member_id: Value, task_id: Value, execution_generation: Value| async {
            let service = Service::of(call);
            if let Some(id) = task_id.as_str().filter(|id| id.starts_with(RETRY)) {
                // This is the preparation of a room and no turn.
                return service.prepare_again(&room_id, id).await;
            }
            let member = str_of(&member_id);
            let wanted = Wanted::of(room_id.clone(), &member_id, &task_id, &execution_generation);
            service.again(&room_id, &member, wanted).await
        }
    ),
    flow!(
        "gateway.session_hosted_controls:HostedControls._local_retry_probe",
        |call, room_id: Value, member_id: Value, task_id: Value, execution_generation: Value| async {
            let wanted = Wanted::of(room_id, &member_id, &task_id, &execution_generation)?;
            Service::of(call).probe(&wanted).await
        }
    ),
    flow!(
        "gateway.session_hosted_controls:HostedControls._retry_peer",
        |call, task: Dictionary| async {
            let binding = Live::argument(call, "binding");
            Service::of(call).again_away(&binding, &task).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_controls:HostedControls._attempt_actions",
        |call, room_id: Value, tasks_shown: Vec<Dictionary>| async {
            Service::of(call).actions(&room_id, &tasks_shown).await
        }
    ),
];

/// The attempt of a turn that a person means.
struct Wanted {
    room: Value,
    member: String,
    task: String,
    attempt: i64,
}

impl Wanted {
    fn of(room: Value, member: &Value, task: &Value, attempt: &Value) -> Done<Self> {
        let text = |value: &Value| {
            value
                .as_str()
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        };
        let attempt = attempt.as_i64().filter(|attempt| *attempt > 0);
        let (Some(member), Some(task), Some(attempt)) = (text(member), text(task), attempt) else {
            return Err(refusal("invalid_params"));
        };
        Ok(Self {
            room,
            member,
            task,
            attempt,
        })
    }
}

fn profile_of(task: &Dictionary) -> Value {
    task.part("payload").value("target_profile")
}

/// The refusal for an error of the other gateway.
fn unreachable(error: &HermesError) -> HermesError {
    let code = error.field("error_code").as_str();
    let code = code.filter(|code| NO_PERMIT.contains(code));
    refusal(code.unwrap_or("peer_unreachable")).because(error)
}

impl<'a> Service<'a> {
    async fn find(&self, wanted: &Wanted) -> Done<(Dictionary, Live<'a>)> {
        let (gateway, epoch) = self.owned(&wanted.room).await?;
        let tasks = self.all_tasks(&wanted.room).await?;
        let mut tasks = tasks.into_iter();
        let task = tasks.find(|task| name_of(task, "task_id") == wanted.task.as_str());
        let is_it = |task: &Dictionary| {
            attempt_of(task) == wanted.attempt && member_of(task) == wanted.member
        };
        let task = task
            .filter(is_it)
            .ok_or_else(|| refusal("stale_generation"))?;
        let room = self.room(&wanted.room).await?;
        let profile = profile_of(&task);
        let seats = room.value("members");
        let mut seats = members(&seats)
            .map_or_default(Vec::as_slice)
            .iter()
            .filter_map(Dictionary::of);
        let has_seat = seats.any(|seat| {
            seat.value("member_id") == wanted.member.as_str() && seat.value("profile") == profile
        });
        if !has_seat {
            return Err(refusal("permission_denied"));
        }
        let binding = self.0.other(BINDING);
        let binding = binding.part_of("", (&wanted.room, gateway, epoch)).await?;
        Ok((task, binding))
    }

    async fn discard(&self, wanted: Done<Wanted>) -> Done<Option<Live<'a>>> {
        let look = async {
            let wanted = wanted?;
            let (task, binding) = self.find(&wanted).await?;
            let cancel = format!("discard:{}", wanted.attempt);
            if status_of(&task) == "cancelled" && task.value("cancel_id") == cancel.as_str() {
                return Ok(Err(self.0.made_by("builtins:dict", [&task]).await?));
            }
            if !self.is_remote(&wanted.room, &wanted.member).await? {
                let done = self.discard_here(&binding, &task, &cancel).await?;
                return Ok(Err(done));
            }
            Ok(Ok((binding, task, cancel)))
        };
        match self.locked(PLANS, look).await? {
            Err(done) => Ok(done),
            // The other gateway gets a question over the network, so no lock is taken now.
            Ok((binding, task, cancel)) => self.discard_away(&binding, &task, &cancel).await,
        }
    }

    async fn discard_here(
        &self,
        binding: &Live<'a>,
        task: &Dictionary,
        cancel: &str,
    ) -> Done<Option<Live<'a>>> {
        if status_of(task) != "indeterminate" {
            return Err(refusal("stale_generation"));
        }
        let rpc = self.0.part_of("_resolve_member_transport", (binding, task));
        let rpc = rpc.await?;
        let chat: Value = rpc.field("ref.session_id").await?;
        // The chat of the member writes its end first. When this gateway fails after that, the same request gives the
        // same end again.
        let named = json!({
            "profile": profile_of(task), "source": "bot_room", "session_id": chat,
            "expected_task_id": name_of(task, "task_id"), "execution_generation": attempt_of(task),
        });
        let dropped: Option<Dictionary> = rpc.call_named("discard", (), named).await?;
        let lease = self.0.make("runtime._ensure_lease", [binding]).await?;
        let id = str_of(&name_of(task, "task_id"));
        // A lost attempt can have an answer. Then the room gets this answer.
        let receipt = discarded(&dropped.unwrap_or_default(), &id, attempt_of(task));
        let done = if let Some(receipt) = receipt {
            let args = (binding, task, lease, receipt);
            self.0.make("runtime._resolve_indeterminate", args).await?
        } else {
            let runtime = self.0.part("runtime").await?;
            let task = self.0.other("builtins:dict").part_of("", [task]).await?;
            Some(Rooms::cancel_lost(runtime, binding, &task, &must(lease)?, cancel).await?)
        };
        let room: Value = binding.field("room_id").await?;
        self.0.make("runtime._set_blocked", (room, false)).await?;
        self.wake().await?;
        Ok(done)
    }

    /// Drops a turn that waits for another gateway, in the way in which a room ends. The turn never starts there:
    /// its key is closed, or the other gateway says that its run is over.
    async fn discard_away(
        &self,
        binding: &Live<'a>,
        task: &Dictionary,
        cancel: &str,
    ) -> Done<Option<Live<'a>>> {
        if status_of(task) != "deferred" {
            return Err(refusal("unsupported_operation"));
        }
        let closed = self.0.call("close_peer_admission", (binding, task)).await;
        let is_closed: bool = match closed {
            Err(error) if error.is(ERROR) => {
                let refused = unreachable(&error);
                let is_old = matches!(error.field("status_code").as_u64(), Some(404 | 405));
                if is_old && refused.field("reason") == "peer_unreachable" {
                    let refused = refusal_with("peer_unreachable", None, TOO_OLD);
                    return Err(refused.because(&error));
                }
                return Err(refused);
            }
            // There is no way to the other gateway now.
            Err(error) if is_a(&self.0, &error, &["builtins:RuntimeError"]).await? => {
                return Err(refusal("peer_unreachable").because(&error));
            }
            closed => closed?,
        };
        if !is_closed {
            let room: Value = binding.field("room_id").await?;
            let has_stopped: bool = self.0.call("_stop_deferred_peer", (room, task)).await?;
            if !has_stopped {
                return Err(refusal_with("session_busy", None, STILL_RUNS));
            }
        }
        self.cancel(task, cancel).await
    }

    async fn cancel(&self, task: &Dictionary, cancel: &str) -> Done<Option<Live<'a>>> {
        let clock = inside(&self.0, "runtime.clock");
        let named = json!({
            "placement": inside(&self.0, "placement"),
            "cancel_id": cancel, "expected_cancel_generation": task.value("cancel_generation"),
            "clock": clock,
        });
        let store = inside(&self.0, "store");
        let args = (store, task.value("identity"));
        let done = self.0.other(CANCEL).make_named("", args, named).await?;
        self.wake().await?;
        Ok(done)
    }

    async fn again(
        &self,
        room: &Value,
        member: &str,
        wanted: Done<Wanted>,
    ) -> Done<Option<Live<'a>>> {
        let is_local = !self.is_remote(room, member).await?;
        let wanted = wanted?;
        if is_local {
            // Each home gets its question before the lock: an answer can need the lock too. A turn that waits does
            // not start in the meantime.
            let settled = self
                .0
                .make_named(
                    "_local_retry_probe",
                    (room, member, &wanted.task, wanted.attempt),
                    json!({}),
                )
                .await?;
            if settled.is_some() {
                return Ok(settled);
            }
        }
        let start = async {
            let (task, binding) = self.find(&wanted).await?;
            match status_of(&task) {
                // Nobody knows if the turn ran, so a new attempt could be the second one.
                "indeterminate" => return Err(refusal("unknown_execution")),
                "deferred" => {}
                _ => return Err(refusal("stale_generation")),
            }
            if !is_local {
                return Ok(Ok((binding, task)));
            }
            let lease = self.0.make("runtime._ensure_lease", [&binding]).await?;
            let again = Object::name("gateway.hosted_room_driver:requeue_deferred_task");
            let args = (again, task, lease, room);
            Ok(Err(self.0.make("runtime._requeue", args).await?))
        };
        match self.locked(PLANS, start).await? {
            Err(done) => Ok(done),
            Ok((binding, task)) => self.again_away(&binding, &task).await,
        }
    }

    /// Refuses a new attempt while any home can still run this one. It gives the end of the turn, when the turn had
    /// one already.
    async fn probe(&self, wanted: &Wanted) -> Done<Option<Live<'a>>> {
        let (task, binding) = self.find(wanted).await?;
        if status_of(&task) != "deferred" {
            return Ok(None);
        }
        let held = homes::still_held(self, &wanted.room, &task).await?;
        if let Some(home) = held.first() {
            let line = "an older home of this profile may still run this turn";
            let line = format!("{line}: {}", homes::text(home));
            return Err(refusal_with("session_busy", Some("home"), &line));
        }
        if homes::has_moved(self, &wanted.room, &task).await? {
            return Ok(None);
        }
        // After a restart the chat of the bot can still have this attempt, or even its answer.
        let settle = "runtime.settle_lost_attempt_for_retry";
        let settled = match self.0.make(settle, (&binding, &task)).await {
            Err(error) if is_a(&self.0, &error, &[WRONG_STEP]).await? => {
                return Err(refusal("unknown_execution").because(&error));
            }
            settled => settled?,
        };
        if settled.is_some() {
            return Ok(settled);
        }
        let rpc = self
            .0
            .part_of("_resolve_member_transport", (&binding, &task))
            .await?;
        let profile = profile_of(&task);
        let chat: Option<Value> = if let Some(place) = rpc.child("ref").await? {
            Some(place.field("session_id").await?)
        } else {
            // A new way to another program does not know the chat yet.
            let args = (&rpc, &wanted.room, &profile);
            self.0.call("runtime._resume_exact", args).await?
        };
        let Some(chat) = chat else {
            return Ok(None);
        };
        let named = json!({"profile": profile, "source": "bot_room", "session_id": chat});
        let info: Dictionary = rpc.call_named("info", (), named).await?;
        if is_word(&info.value("status"), "unknown") {
            return Err(refusal("unknown_execution"));
        }
        if info.some("active").is_some() {
            return Err(refusal("session_busy"));
        }
        Ok(None)
    }

    /// Asks another gateway again for the same attempt with the same key. It never starts another one.
    async fn again_away(&self, binding: &Live<'a>, task: &Dictionary) -> Done<Option<Live<'a>>> {
        let named = json!({"execution_generation": attempt_of(task)});
        let retry = self.0.make_named(
            "runtime.retry_indeterminate",
            [task.value("identity")],
            named,
        );
        let error = match retry.await {
            Err(error) if error.is(ERROR) => error,
            done => return done,
        };
        if error.field("error_code") != "idempotency_key_conflict" {
            return Err(unreachable(&error));
        }
        // An answer about a drop can get lost. Only a key that is closed for sure ends the turn.
        let closed = self.0.call("close_peer_admission", (binding, task)).await;
        match closed {
            Err(error) if error.is(ERROR) => Err(unreachable(&error)),
            Err(error) => Err(error),
            Ok(false) => Err(unreachable(&error)),
            Ok(true) => {
                self.cancel(task, &format!("discard:{}", attempt_of(task)))
                    .await
            }
        }
    }

    /// The buttons for the turns that did not end. What became of a lost turn of another gateway, only that gateway
    /// can say.
    async fn actions(&self, room: &Value, tasks: &[Dictionary]) -> Done<Vec<Value>> {
        let mut actions = Vec::new();
        for task in tasks {
            let is_lost = status_of(task) == "indeterminate";
            if !is_lost && status_of(task) != "deferred" {
                continue;
            }
            let is_remote = self.is_remote(room, &member_of(task)).await?;
            if is_lost && is_remote {
                continue;
            }
            actions.push(action(if is_lost { "discard" } else { "retry" }, task));
            if is_remote {
                actions.push(action("discard", task));
            }
        }
        Ok(actions)
    }
}
