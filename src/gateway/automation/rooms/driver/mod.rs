//! The program that runs the turns of the members of all rooms of one gateway. It goes on without any window of a
//! person. The storage has the state of each turn, and a lease says which program may work on a room, so after a
//! restart no turn runs two times and no answer gets lost.
//!
//! The state is in the object of Python, because the service of the rooms and the tests read it there.

pub(in crate::gateway::automation) mod attempt;
pub(in crate::gateway::automation) mod chat;
pub(in crate::gateway::automation) mod keeper;
pub(in crate::gateway::automation) mod leases;
pub(in crate::gateway::automation) mod life;
mod lost;
pub(in crate::gateway::automation) mod receipt;
pub(in crate::gateway::automation) mod recover;
pub(in crate::gateway::automation) mod retry;
pub(in crate::gateway::automation) mod start;
pub(in crate::gateway::automation) mod stop;
pub(in crate::gateway::automation) mod wait;

use serde::Serialize;
use serde_json::{Value, json};

use crate::gateway::{
    access::{
        ask::{Done, except, must},
        dictionary::Dictionary,
    },
    automation::tools::with_all,
    busy::made,
    python::str_of,
    rules::{
        Call, HermesError,
        live::Live,
        values::{Tuple, is_true},
    },
    turn::tools::inside,
};

/// The source of the chats that belong to a room.
const SOURCE: &str = "bot_room";
const STALE_LEASE: &str = "persistence.gateway.hosted_rooms:StaleLeaseError";
const STALE_TASK: &str = "persistence.gateway.hosted_rooms:StaleTaskError";
const NO_ROOM: &str = "persistence.gateway.hosted_rooms:RoomUnavailableError";
const WRONG_STATE: &str = "persistence.gateway.hosted_rooms:DriverStateError";
const WRONG_STEP: &str = "persistence.gateway.hosted_rooms:InvalidTaskTransitionError";

/// The errors of a member that gives no good answer.
const NO_ANSWER: [&str; 3] = [
    "builtins:RuntimeError",
    "builtins:ValueError",
    "builtins:OSError",
];

/// These arguments stay in Python.
const KEPT: &[&str] = &[
    "attempt",
    "binding",
    "exc",
    "identity",
    "lease",
    "op",
    "requeue",
    "self",
    "task",
    "transport",
];

/// The work of all rooms of one gateway.
#[derive(Clone)]
pub(in crate::gateway::automation::rooms) struct Rooms<'a>(Live<'a>);

impl<'a> Rooms<'a> {
    fn of(call: &'a Call) -> Self {
        Self(Live::argument(call, "self"))
    }

    /// Calls a step of the storage. All of them take the storage first, and the part of the database.
    async fn step(&self, name: &str, args: Vec<Value>, named: Value) -> Done<Live<'a>> {
        must(self.quiet_step(name, args, named).await?)
    }

    /// The same for a step that gives nothing.
    async fn quiet_step(
        &self,
        name: &str,
        args: Vec<Value>,
        named: Value,
    ) -> Done<Option<Live<'a>>> {
        let args: Vec<_> = [inside(&self.0, "store")].into_iter().chain(args).collect();
        let named = with_all(json!({"placement": inside(&self.0, "placement")}), named);
        let step = self.0.other(&format!("gateway.hosted_room_driver:{name}"));
        step.make_named("", args, named).await
    }

    /// The function that gives the time to the storage.
    fn clock(&self) -> Value {
        inside(&self.0, "clock")
    }

    async fn now(&self) -> Done<f64> {
        self.0.call("clock", ()).await
    }

    async fn seconds(&self, name: &str) -> Done<f64> {
        self.0.field(name).await
    }

    /// Does the work while no other thread changes the lists of this object.
    async fn locked<T>(&self, work: impl Future<Output = Done<T>>) -> Done<T> {
        self.0.hold("_status_lock", work).await
    }

    async fn is_stopping(&self) -> Done<bool> {
        self.0.call("_stop.is_set", ()).await
    }

    async fn wake(&self) -> Done<()> {
        self.0.call("wakeup", ()).await
    }

    /// Keeps the text of a problem. The status of the gateway shows the last one.
    async fn note(&self, text: &str) -> Done<()> {
        self.locked(self.0.set("_last_error", text)).await
    }

    /// Keeps the text of an error, as the end of a sentence.
    async fn note_error(&self, start: &str, error: &HermesError) -> Done<()> {
        let text = text_of(&self.0, error).await?;
        self.note(&format!("{start}: {text}")).await
    }

    /// The result, or a note about its error.
    async fn or_note<T>(&self, start: &str, done: Done<T>) -> Done<Option<T>> {
        match except(done)? {
            Ok(done) => Ok(Some(done)),
            Err(error) => self.note_error(start, &error).await.map(|()| None),
        }
    }

    async fn block(&self, room: &Value, is_blocked: bool) -> Done<()> {
        let change = if is_blocked { "add" } else { "discard" };
        let change = format!("_blocked_rooms.{change}");
        self.locked(self.0.call(&change, [room])).await
    }

    /// The turns of a room in one state, or all of them.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._tasks` of Hermes.
    async fn tasks(&self, room: &Value, status: Option<&str>) -> Done<Vec<Task<'a>>> {
        let named = json!({"room_id": room, "status": status});
        let list = self.step("list_tasks", Vec::new(), named).await?;
        let mut tasks = Vec::new();
        for task in list.items().await? {
            tasks.push(Task::read(task).await?);
        }
        Ok(tasks)
    }

    async fn task(&self, identity: impl Serialize) -> Done<Task<'a>> {
        let task = self.step("get_task", vec![json!(identity)], json!({}));
        Task::read(task.await?).await
    }

    /// The room that this gateway owns now, if it is still one of them.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._binding_for_room` of Hermes.
    async fn binding(&self, room: &Value) -> Done<Option<Live<'a>>> {
        let rooms = self.0.part_of("_rooms_provider", ()).await?;
        for binding in rooms.items().await? {
            if binding.field::<Value>("room_id").await? == *room {
                return Ok(Some(binding));
            }
        }
        Ok(None)
    }

    /// Tells the service of the rooms about the end of a turn.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._publish` of Hermes.
    async fn publish(&self, binding: &Live<'a>, task: &Live<'a>) -> Done<()> {
        if self.0.child("publish_terminal").await?.is_some() {
            let args = (binding, task);
            self.0.make("publish_terminal", args).await?;
        }
        Ok(())
    }

    /// A step on a turn that only the owner of the lease can do, and only on the attempt that it saw.
    /// `more` can replace the numbers of the attempt.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._fenced` of Hermes.
    async fn fenced(
        &self,
        step: &str,
        binding: Option<&Live<'a>>,
        task: &Task<'a>,
        lease: &Live<'a>,
        more: Value,
    ) -> Done<Task<'a>> {
        // `tui_gateway.hosted_room_driver:_fences` of Hermes.
        let named = json!({
            "expected_execution_generation": task.generation()?,
            "expected_cancel_generation": whole(&task.row, "cancel_generation")?,
            "clock": self.clock(),
        });
        let args = vec![task.lazy("identity"), json!(lease)];
        let done = self.quiet_step(step, args, with_all(named, more)).await?;
        let done = Task::read(must(done)?).await?;
        if let Some(binding) = binding {
            self.publish(binding, &done.object).await?;
        }
        Ok(done)
    }

    /// Whether a member is on another gateway. That gateway can have a turn that this one does not know any more.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._remote` of Hermes.
    async fn is_remote(&self, task: &Task<'a>) -> Done<bool> {
        if self.0.child("remote_member").await?.is_none() {
            return Ok(false);
        }
        let args = (task.room(), task.member());
        let remote: Value = self.0.call("remote_member", args).await?;
        Ok(is_true(&remote))
    }

    /// Calls the function that shows what a member does now.
    async fn show_progress(&self, task: &Task<'a>, info: impl Serialize) -> Done<()> {
        if self.0.child("task_progress").await?.is_some() {
            let args = (task.room(), task.id(), task.generation()?, info);
            self.0.make("task_progress", args).await?;
        }
        Ok(())
    }
}

/// A turn of a member as the storage gives it. It is read one time, and `object` is the same turn in Python.
#[derive(Clone)]
struct Task<'a> {
    object: Live<'a>,
    row: Dictionary,
}

impl<'a> Task<'a> {
    async fn of(call: &'a Call) -> Done<Self> {
        Self::read(Live::argument(call, "task")).await
    }

    async fn read(object: Live<'a>) -> Done<Self> {
        let row = object.function("builtins:dict", [&object]).await?;
        Ok(Self { object, row })
    }

    /// The part of the turn, for a call of Python.
    fn lazy(&self, key: &str) -> Value {
        made("operator:getitem", &(&self.object, key))
    }

    fn value(&self, key: &str) -> Value {
        self.row.value(key)
    }

    fn status(&self) -> &str {
        let status = self.row.named("status").and_then(Value::as_str);
        status.unwrap_or_default()
    }

    fn is(&self, statuses: &[&str]) -> bool {
        statuses.contains(&self.status())
    }

    fn has_ended(&self) -> bool {
        self.is(&["settled", "failed", "cancelled"])
    }

    /// A part of the identity of the turn.
    fn name(&self, key: &str) -> Value {
        self.value("identity")["f"][key].clone()
    }

    fn id(&self) -> String {
        str_of(&self.name("task_id"))
    }

    fn room(&self) -> Value {
        self.name("room_id")
    }

    /// The number of the attempt.
    fn generation(&self) -> Done<i64> {
        whole(&self.row, "execution_generation")
    }

    /// The profile that answers.
    fn profile(&self) -> Value {
        self.row.part("payload").value("target_profile")
    }

    fn member(&self) -> String {
        receipt::member_of(&self.value("payload"))
    }

    fn time(&self, key: &str) -> Option<f64> {
        self.row.some(key).and_then(Value::as_f64)
    }

    /// The key of the route to the member, for the pauses after a refusal.
    fn route(&self) -> Tuple<(Value, String)> {
        Tuple {
            items: (self.room(), self.member()),
        }
    }
}

/// `int(row[key])`.
fn whole(row: &Dictionary, key: &str) -> Done<i64> {
    let value = row.named(key);
    let wrong = || HermesError::new("builtins:KeyError", key);
    value.and_then(Value::as_i64).ok_or_else(wrong)
}

/// Whether a member can do this. The members in this program cannot do everything.
pub(super) async fn can(of: &Live<'_>, name: &str) -> Done<bool> {
    let method = made("builtins:getattr", &(of, name, Value::Null));
    of.function("builtins:callable", [method]).await
}

/// `bool(getattr(object, name, False))`.
async fn says(near: &Live<'_>, object: impl Serialize, name: &str) -> Done<bool> {
    let value = made("builtins:getattr", &(object, name, false));
    near.function("builtins:bool", [value]).await
}

fn wrong_step(text: impl Into<String>) -> HermesError {
    HermesError::new(WRONG_STEP, text.into())
}

/// The time that Python uses for limits.
async fn monotonic(near: &Live<'_>) -> Done<f64> {
    near.function("tui_gateway.hosted_room_driver:time.monotonic", ())
        .await
}

/// `str(error)`.
async fn text_of(near: &Live<'_>, error: &HermesError) -> Done<String> {
    near.function("builtins:str", [error]).await
}
