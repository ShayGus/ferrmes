//! Turns of a program that ended. Their members can still work on them, or have an answer already.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    KEPT, Rooms, STALE_LEASE, STALE_TASK, Task,
    chat::Chat,
    receipt::{self, Receipt, is_active_for},
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::{
        ask::{Done, except, is_a, must},
        dictionary::Dictionary,
    },
    automation::tools::with_all,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Record, Tuple},
    },
    turn::tools::or_nothing,
};

const CLASS: &str = "tui_gateway.hosted_room_driver:_RecoveryInspection";
const LEASE: &str = "persistence.gateway.hosted_rooms:DriverLease";
const ATTEMPT: &str = "persistence.gateway.hosted_rooms:TaskAttempt";
const HELD: &str = "persistence.gateway.hosted_rooms:LeaseHeldError";
/// The attempts of unknown state that this program asked about already.
const ASKED: &str = "_inspected_indeterminate_attempts";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime._inspect_session",
        |call, session_id: String, read_history: bool| async {
            let task = Task::of(call).await?;
            let chat = Chat {
                transport: Live::argument(call, "transport"),
                profile: task.profile(),
                id: session_id,
            };
            Rooms::of(call).look_at(&chat, &task, read_history).await
        }
    )
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime._inspect_recovery_session",
        |call| async {
            let (rooms, task) = (Rooms::of(call), Task::of(call).await?);
            let found = rooms
                .look_in_chat(&Live::argument(call, "binding"), &task)
                .await;
            if !matches!(found, Ok(Some(_))) {
                // Nobody can say what the member does.
                rooms.show_progress(&task, json!({})).await?;
            }
            Ok(found?.unwrap_or_else(nothing))
        }
    )
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime._inspect_local_recovery_session",
        |call| async { Rooms::of(call).look_here(&Task::of(call).await?).await }
    )
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime._reconcile_indeterminate",
        |call| async {
            let (binding, lease) = (
                Live::argument(call, "binding"),
                Live::argument(call, "lease"),
            );
            Rooms::of(call).settle_unknown(&binding, lease).await
        }
    )
    .keeps(KEPT),
];

/// What the member says about an old attempt.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(super) struct Found {
    pub(super) terminal: Option<Receipt>,
    pub(super) active: bool,
    pub(super) status: Option<String>,
    /// The messages can hold an answer that nobody could read now.
    pub(super) history_error: Option<HermesError>,
}

type Inspection = Record<Found>;

fn nothing() -> Inspection {
    found(Found::default())
}

fn found(fields: Found) -> Inspection {
    Record {
        class: CLASS.to_owned(),
        fields,
    }
}

/// What happens next with a turn of unknown state.
enum Next<'a> {
    /// It ended or waits for the person, and the queue goes on.
    Over,
    /// Its member still works on it, and the queue waits.
    Waits,
    /// Nothing is clear yet. The other parts of the check go on with this lease.
    Open(Live<'a>, Option<String>),
}

/// One turn of unknown state.
struct Unknown<'a, 'b> {
    rooms: &'b Rooms<'a>,
    binding: &'b Live<'a>,
    task: &'b Task<'a>,
    key: Tuple<(Value, String, i64)>,
    is_remote: bool,
    /// After this time the turn waits for the person.
    until: f64,
}

impl<'a> Rooms<'a> {
    async fn look_at(
        &self,
        chat: &Chat<'a>,
        task: &Task<'a>,
        with_messages: bool,
    ) -> Done<Inspection> {
        let (mut terminal, mut history_error) = (None, None);
        if with_messages {
            match except(chat.receipt(task).await)? {
                Ok(receipt) => terminal = receipt,
                Err(error) => {
                    // The text of the error can have words of the person, so the log has only its class.
                    let class = error.class_name();
                    let id = task.id();
                    tracing::debug!("task {id} recovery history read failed: {class}");
                    history_error = Some(error);
                }
            }
        }
        let info = chat.info().await?;
        self.report_by_name(task, &chat.id, &info).await?;
        let status = or_nothing(&info.value("status"));
        Ok(found(Found {
            terminal,
            active: is_active_for(&info, &task.id(), false),
            status: Some(status).filter(|status| !status.is_empty()),
            history_error,
        }))
    }

    async fn look_in_chat(&self, binding: &Live<'a>, task: &Task<'a>) -> Done<Option<Inspection>> {
        let transport = must(self.transport(binding, task).await?)?;
        let profile = task.profile();
        let look = async {
            let id = Chat::resume(&transport, &task.room(), &profile).await?;
            let Some(id) = id else {
                return Ok(None);
            };
            let chat = Chat {
                transport: transport.clone(),
                profile: profile.clone(),
                id,
            };
            self.look_at(&chat, task, true).await.map(Some)
        };
        self.0.within("turn_lock", [&profile], look).await
    }

    /// Looks only at what this program does now. After a restart nobody knows which attempt wrote a message, so a turn
    /// that does not run stays unknown until the person starts it again.
    async fn look_here(&self, task: &Task<'a>) -> Done<Inspection> {
        let profile = task.profile();
        let look = async {
            let transport = self.0.part("rpc").await?;
            let named = json!({
                "profile": profile, "title": receipt::title(&task.room()), "source": super::SOURCE,
            });
            let known: Option<Dictionary> =
                transport.call_named("resolve_exact", (), named).await?;
            let Some(known) = known else {
                return Ok(nothing());
            };
            let chat = Chat {
                transport,
                profile: profile.clone(),
                id: receipt::chat_id(&known)?,
            };
            self.look_at(&chat, task, false).await
        };
        self.0.within("turn_lock", [&profile], look).await
    }

    /// The same as [`Self::look_in_chat`], through its name in Python.
    pub(super) async fn look(&self, binding: &Live<'a>, task: &Task<'a>) -> Done<Found> {
        let args = (binding, &task.object);
        let found = self.0.call::<Inspection>("_inspect_recovery_session", args);
        found.await.map(|found| found.fields)
    }

    async fn look_here_by_name(&self, task: &Task<'a>) -> Done<Found> {
        let args = [&task.object];
        let found = self
            .0
            .call::<Inspection>("_inspect_local_recovery_session", args);
        found.await.map(|found| found.fields)
    }

    /// Whether the member of a turn is in this program.
    async fn is_here(&self, binding: &Live<'a>, task: &Task<'a>) -> Done<bool> {
        let transport = self.transport(binding, task).await?;
        self.is_plain(transport.as_ref()).await
    }

    /// Looks at the turns that another program started and that still run in the storage.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._inspect_abandoned_attempts` of Hermes.
    pub(super) async fn look_at_old(&self, binding: &Live<'a>) -> Done<()> {
        let room: Value = binding.field("room_id").await?;
        let own: Value = self.0.field("process_generation").await?;
        for task in self.tasks(&room, Some("running")).await? {
            if task.value("run_process_generation") == own {
                continue;
            }
            let found = if self.is_here(binding, &task).await? {
                self.look_here_by_name(&task).await?
            } else {
                self.look(binding, &task).await?
            };
            if let Some(receipt) = found.terminal {
                self.take_old_answer(binding, &task, &receipt).await?;
            } else if found.active {
                // The old chat still has the turn. A second start would send the same words again.
                let text = "recovered session turn is still active";
                return Err(HermesError::new(HELD, text));
            }
        }
        Ok(())
    }

    /// Ends a turn with the answer to its old attempt, while the lease of the old program still holds.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._harvest_previous_attempt` of Hermes.
    async fn take_old_answer(
        &self,
        binding: &Live<'a>,
        task: &Task<'a>,
        receipt: &Receipt,
    ) -> Done<()> {
        let of_binding = async |name: &str| binding.field::<Value>(name).await;
        let lease = json!({(NEW.as_str()): LEASE, "args": [], "named": {
            "room_id": of_binding("room_id").await?, "gateway_id": task.value("run_gateway_id"),
            "authority_epoch": of_binding("authority_epoch").await?,
            "process_generation": task.value("run_process_generation"),
            "lease_generation": task.value("run_lease_generation"), "expires_at": 0.0,
        }});
        let attempt = json!({(NEW.as_str()): ATTEMPT, "args": [], "named": {
            "identity": task.lazy("identity"), "lease": lease,
            "execution_generation": task.value("execution_generation"),
            "cancel_generation": task.value("cancel_generation"),
        }});
        let named = with_all(receipt.fields.named(), json!({"clock": self.clock()}));
        match self.quiet_step("settle_task", vec![attempt], named).await {
            Err(error) if is_a(&self.0, &error, &[STALE_LEASE, STALE_TASK]).await? => Ok(()),
            done => done.map(drop),
        }
    }

    /// Finds out what happened to the turns of unknown state. Whether the queue of the room must wait.
    async fn settle_unknown(&self, binding: &Live<'a>, mut lease: Live<'a>) -> Done<bool> {
        let room: Value = binding.field("room_id").await?;
        for task in self.tasks(&room, Some("indeterminate")).await? {
            let is_remote = self.is_remote(&task).await?;
            // The way to a member on another gateway sends the attempt there again, so it is used only one time below.
            let is_here = if is_remote {
                Ok(false)
            } else {
                self.is_here(binding, &task).await
            };
            // A way that is lost must not hold the room for ever.
            let is_here = self.or_note(&problem(&task), is_here).await? == Some(true);
            let times = ["indeterminate_at", "updated_at", "created_at"];
            let since = match times.iter().find_map(|key| task.time(key)) {
                Some(since) => since,
                None => self.now().await?,
            };
            let unknown = Unknown {
                rooms: self,
                binding,
                key: Tuple {
                    items: (room.clone(), task.id(), task.generation()?),
                },
                task: &task,
                is_remote,
                until: since + self.seconds("indeterminate_defer_seconds").await?,
            };
            let mut status = None;
            if is_here && unknown.is_due().await? {
                match unknown.look_here().await? {
                    Next::Over => continue,
                    Next::Waits => {
                        self.block(&room, true).await?;
                        return Ok(true);
                    }
                    Next::Open(next, now) => (lease, status) = (next, now),
                }
            }
            if let Next::Waits = unknown.look_there(&mut lease, status).await? {
                self.block(&room, true).await?;
                return Ok(true);
            }
        }
        self.block(&room, false).await?;
        Ok(false)
    }

    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._past_execution_deadline` of Hermes.
    async fn is_late(&self, started: Option<f64>) -> Done<bool> {
        let Some(started) = started else {
            return Ok(false);
        };
        Ok(self.now().await? >= started + self.seconds("turn_timeout_seconds").await?)
    }
}

fn problem(task: &Task<'_>) -> String {
    format!("task {} recovery probe failed", task.id())
}

impl<'a> Unknown<'a, '_> {
    async fn is_asked(&self) -> Done<bool> {
        let asked = format!("{ASKED}.__contains__");
        self.rooms.0.call(&asked, [&self.key]).await
    }

    async fn mark(&self, is_asked: bool) -> Done<()> {
        let change = if is_asked { "add" } else { "discard" };
        self.rooms
            .0
            .call(&format!("{ASKED}.{change}"), [&self.key])
            .await
    }

    /// Whether the member gets a question now: one time, and again when the time is over.
    async fn is_due(&self) -> Done<bool> {
        Ok(!self.is_asked().await? || self.rooms.now().await? >= self.until)
    }

    /// The turn of a member in this program.
    async fn look_here(&self) -> Done<Next<'a>> {
        let (rooms, binding, task) = (self.rooms, self.binding, self.task);
        let found = rooms.look_here_by_name(task).await?;
        self.mark(true).await?;
        // The wait for the profile can last longer than the lease.
        let lease = rooms.lease(binding).await?;
        if let Some(receipt) = found.terminal {
            rooms.resolve(Some(binding), task, &lease, &receipt).await?;
            self.mark(false).await?;
            return Ok(Next::Over);
        }
        if !found.active {
            return Ok(Next::Open(lease, found.status));
        }
        // A turn that runs must not wait for the person: its answer and its stop would be lost.
        let started = match task.time("started_at") {
            Some(started) => started,
            None => rooms.now().await?,
        };
        if rooms.is_late(Some(started)).await? {
            rooms.end_late(binding, task, &lease).await?;
            self.mark(false).await?;
            return Ok(Next::Over);
        }
        Ok(Next::Waits)
    }

    /// The turn of any other member, and the end of the time for all of them.
    async fn look_there(&self, lease: &mut Live<'a>, here: Option<String>) -> Done<Next<'a>> {
        let (rooms, binding, task) = (self.rooms, self.binding, self.task);
        let mut found = Found::default();
        // A run on another gateway can end at any time, so that one gets a question in each pass.
        if self.is_remote || self.is_due().await? {
            let look = async {
                if self.is_remote || !rooms.is_here(binding, task).await? {
                    return rooms.look(binding, task).await;
                }
                Ok(Found::default())
            };
            let look = look.await;
            found = rooms
                .or_note(&problem(task), look)
                .await?
                .unwrap_or_default();
            self.mark(true).await?;
            *lease = rooms.lease(binding).await?;
        }
        if found.status.as_deref() == Some("cancelled") {
            rooms.resolve_cancelled(task, lease).await?;
            self.mark(false).await?;
            return Ok(Next::Over);
        }
        if let Some(receipt) = found.terminal {
            rooms.resolve(None, task, lease, &receipt).await?;
            self.mark(false).await?;
            return Ok(Next::Over);
        }
        let started = task.value("started_at").as_f64();
        if found.active && rooms.is_late(started).await? {
            rooms.end_late(binding, task, lease).await?;
            self.mark(false).await?;
            return Ok(Next::Over);
        }
        // A run on another gateway that still goes on holds the room, or its answer would be lost.
        if rooms.now().await? < self.until || found.active {
            return Ok(Next::Waits);
        }
        self.mark(false).await?;
        let is_unknown = |status: &Option<String>| status.as_deref() == Some("unknown");
        if !self.is_remote
            && (is_unknown(&here) || is_unknown(&found.status))
            && rooms.ended_lost(binding, task).await?
        {
            return Ok(Next::Over);
        }
        let own = rooms.lease(binding).await?;
        let more = json!({"reason": "member_unavailable"});
        let step = "defer_indeterminate_task";
        rooms.fenced(step, Some(binding), task, &own, more).await?;
        Ok(Next::Over)
    }
}
