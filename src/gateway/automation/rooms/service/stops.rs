//! Stops the work of a room, tries a turn again, and gives the answer of a person to a member that asks.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::{
    CAN_RETRY, KEPT, LISTS, PLANS, Seat, Service, WRONG_STEP, attempt_of, member_of, name_of,
    runtime_error, seat, stall::RETRY, status_of,
};
use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    automation::{rooms::log::room_id as checked_id, tools::with_all},
    python::str_of,
    rules::{HermesError, Rule, live::Live, macros::flow, values::Items},
    turn::tools::{inside, or_nothing, tell},
};

const CAN_STOP: [&str; 5] = ["queued", "running", "indeterminate", "deferred", "stopping"];
/// The states of a turn that can ask a person.
const CAN_ASK: [&str; 3] = ["running", "indeterminate", "deferred"];
const STILL_STOPS: &str = "persistence.gateway.hosted_rooms:RoomStopPendingError";
const IDENTITY: &str = "persistence.gateway.hosted_rooms:HostedTaskIdentity";
const NOT_OPEN: &str = "room approval is no longer pending";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService._set_pending_action",
        |call, room_id: String, member_id: String, action: Option<Dictionary>| async {
            Service::of(call)
                .set_question(&seat(room_id, member_id), action)
                .await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.stop_room",
        |call, room_id: Value, cancel_id: Value, require_acknowledged: bool| async {
            let service = Service::of(call);
            // One room can come with more than one spelling.
            let room = checked_id(&room_id)?;
            let lock = service.stop_lock(&room).await?;
            lock.hold("", service.stop(&room, &cancel_id, require_acknowledged))
                .await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService._stop_pending_refusal",
        |_call| async { Done::Ok(()) }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.retry_room_task",
        |call,
         room_id: Value,
         task_id: String,
         member_id: Option<String>,
         execution_generation: Option<i64>| async {
            let service = Service::of(call);
            if task_id.starts_with(RETRY) {
                return service.prepare_again(&room_id, &task_id).await;
            }
            service
                .try_again(&room_id, &task_id, member_id, execution_generation)
                .await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.approve_room_task",
        |call,
         room_id: Value,
         member_id: String,
         task_id: String,
         execution_generation: i64,
         choice: Value,
         request_id: Value| async {
            let answer = Answer {
                seat: seat(checked_id(&room_id)?, member_id),
                task: task_id,
                attempt: execution_generation,
                request: or_nothing(&request_id),
                choice,
            };
            Service::of(call).approve(&answer).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService._dispatch_approval",
        |call,
         action: Dictionary,
         task_id: Value,
         execution_generation: Value,
         request_id: Value,
         choice: Value| async {
            let service = Service::of(call);
            let named = json!({"request_id": request_id, "choice": choice});
            let client = Live::optional(call, "client");
            let client = service.hook(client.as_ref(), "approve_receipt").await?;
            let route = Live::optional(call, "route");
            let done = if let (Some(route), Some(client)) = (route, client) {
                let more = json!({
                    "task_id": task_id, "execution_generation": execution_generation,
                    "grant": inside(&route, "grant"),
                });
                let named = with_all(more, named);
                client.make_named("approve_receipt", (), named).await?
            } else {
                let chat = or_nothing(&action.value("session_id"));
                if chat.is_empty() {
                    return Err(runtime_error("local room approval identity is unavailable"));
                }
                let more = json!({"session_id": chat});
                let named = with_all(more, named);
                service.0.make_named("rpc.approve", (), named).await?
            };
            done.map(Some)
                .ok_or_else(|| runtime_error("room approval target is unavailable"))
        }
    )
    .keeps(KEPT),
];

/// The turns that can ask a person now: the member, the turn and the number of the attempt.
/// `tui_gateway.hosted_room_service:_approvable_attempts` of Hermes.
pub(super) fn askers(tasks: &[Dictionary]) -> HashSet<(String, String, i64)> {
    let tasks = tasks
        .iter()
        .filter(|task| CAN_ASK.contains(&status_of(task)));
    tasks
        .map(|task| {
            (
                member_of(task),
                str_of(&name_of(task, "task_id")),
                attempt_of(task),
            )
        })
        .collect()
}

/// The turn that a question belongs to.
pub(super) fn asked_by(member: String, action: &Dictionary) -> (String, String, i64) {
    let attempt = action.value("execution_generation").as_i64();
    (
        member,
        str_of(&action.value("task_id")),
        attempt.unwrap_or_default(),
    )
}

/// The answer of a person to a member.
struct Answer {
    seat: Seat,
    task: String,
    attempt: i64,
    request: String,
    choice: Value,
}

impl Answer {
    /// Whether the member still asks this question.
    fn is_for(&self, action: Option<&Dictionary>) -> bool {
        action.is_some_and(|action| {
            let (_, task, attempt) = asked_by(String::new(), action);
            or_nothing(&action.value("request_id")) == self.request
                && task == self.task
                && attempt == self.attempt
        })
    }
}

impl<'a> Service<'a> {
    async fn set_question(&self, seat: &Seat, action: Option<Dictionary>) -> Done<()> {
        let change = async {
            let Some(mut action) = action else {
                return tell(&self.0, "_pending_actions.pop", (seat, Value::Null)).await;
            };
            action.put("member_id", seat.items.1.clone());
            self.0.put("_pending_actions", seat, action).await
        };
        self.locked(PLANS, self.locked(LISTS, change)).await
    }

    /// The lock of one room for a stop and for the answers of people. An answer can wait for another gateway, so it
    /// must not use the lock of all rooms.
    /// `tui_gateway.hosted_room_service:HostedRoomService._room_approval_stop_lock` of Hermes.
    async fn stop_lock(&self, room: &str) -> Done<Live<'a>> {
        if let Some(lock) = self.0.child("_approval_stop_lock").await? {
            return Ok(lock);
        }
        let find = async {
            if let Some(lock) = self.0.make("_approval_stop_locks.get", [room]).await? {
                return Ok(lock);
            }
            let lock = self.0.other("threading:RLock").part_of("", ()).await?;
            self.0.put("_approval_stop_locks", room, &lock).await?;
            Ok(lock)
        };
        self.locked(PLANS, find).await
    }

    /// Stops all turns of the room. The number does not have those that another gateway perhaps still runs.
    /// `tui_gateway.hosted_room_service:HostedRoomService._stop_room` of Hermes.
    async fn stop(&self, room: &str, cancel: &Value, is_last: bool) -> Done<usize> {
        let id = Value::from(room);
        let (gateway, epoch) = self.owned(&id).await?;
        let named = json!({
            "room_id": id, "cancel_id": cancel, "expected_gateway_id": gateway, "expected_epoch": epoch,
        });
        let fence: Dictionary = self.log("request_room_stop", named).await?;
        let fence = fence.value("seq").as_i64().unwrap_or_default();
        let tasks = self
            .locked(PLANS, self.to_stop(&id, is_last, fence))
            .await?;
        // The stop of a member on another gateway waits for the network, so no lock of all rooms is taken here.
        let (mut stopping, mut unsure) = (0, Vec::new());
        for task in &tasks {
            let own = Some(or_nothing(&task.value("cancel_id")));
            let own = own.filter(|own| status_of(task) == "stopping" && !own.is_empty());
            let named = json!({"cancel_id": own.map_or_else(|| cancel.clone(), Value::from)});
            let identity = [task.value("identity")];
            let done: Dictionary = self.0.call_named("runtime.cancel", identity, named).await?;
            match status_of(&done) {
                "stopping" => stopping += 1,
                "deferred" => unsure.push(done),
                _ => {}
            }
        }
        if is_last && (stopping > 0 || !unsure.is_empty()) {
            let why = self.0.make("_stop_pending_refusal", (&id, &unsure)).await?;
            return Err(match (why, unsure.first()) {
                (Some(why), _) => HermesError::made(STILL_STOPS, &why),
                (None, Some(task)) => {
                    let member = member_of(task);
                    let text = format!(
                        "{member}'s turn is still stopping; press Stop again, then delete."
                    );
                    HermesError::new(STILL_STOPS, text)
                }
                (None, None) => {
                    let text =
                        "Group chat work is still stopping; retry deletion after Stop completes.";
                    HermesError::new(STILL_STOPS, text)
                }
            });
        }
        self.wake().await?;
        Ok(tasks.len() - unsure.len())
    }

    /// The turns that this stop is for. Nobody can answer their questions any more.
    async fn to_stop(&self, room: &Value, is_last: bool, fence: i64) -> Done<Vec<Dictionary>> {
        let mut tasks = self.tasks(room, &CAN_STOP).await?;
        // The same stop can come again. Work after it belongs to the next message of a person.
        let is_before = |task: &Dictionary| {
            let source = task.part("payload").value("source_event_seq").as_i64();
            source.is_some_and(|source| source < fence)
        };
        tasks.retain(|task| is_last || is_before(task));
        // A turn can change its state between two lists. The later one counts.
        let mut found: Vec<Dictionary> = Vec::new();
        for task in tasks {
            let id = name_of(&task, "task_id");
            match found
                .iter_mut()
                .find(|known| name_of(known, "task_id") == id)
            {
                Some(known) => *known = task,
                None => found.push(task),
            }
        }
        let stopped: HashSet<_> = found
            .iter()
            .map(|task| (str_of(&name_of(task, "task_id")), attempt_of(task)))
            .collect();
        let forget = async {
            for (seat, action) in self.questions().await? {
                let (_, task, attempt) = asked_by(String::new(), &action);
                if *room == seat.items.0 && stopped.contains(&(task, attempt)) {
                    tell(&self.0, "_pending_actions.pop", (seat, Value::Null)).await?;
                }
            }
            Ok(())
        };
        self.locked(LISTS, forget).await?;
        Ok(found)
    }

    /// The questions of all members. The caller has the lock of the lists.
    pub(super) async fn questions(&self) -> Done<Vec<(Seat, Dictionary)>> {
        let questions: Dictionary = self.0.call("_pending_actions.copy", ()).await?;
        let row = |(seat, action): (Value, Value)| {
            Some((serde_json::from_value(seat).ok()?, Dictionary::of(&action)?))
        };
        Ok(questions.0.into_iter().filter_map(row).collect())
    }

    async fn try_again(
        &self,
        room: &Value,
        id: &str,
        member: Option<String>,
        attempt: Option<i64>,
    ) -> Done<Option<Live<'a>>> {
        let tasks = self.0.make("_list_tasks", (room, CAN_RETRY)).await?;
        let tasks: Items<Dictionary> = self.0.function("builtins:list", [tasks]).await?;
        let is_it = |task: &&Dictionary| {
            name_of(task, "task_id") == id
                && member
                    .as_ref()
                    .is_none_or(|member| *member == member_of(task))
                && attempt.is_none_or(|attempt| attempt == attempt_of(task))
        };
        let task = tasks.0.iter().find(is_it).ok_or_else(no_task)?;
        let named = json!({"execution_generation": attempt_of(task)});
        let identity = [task.value("identity")];
        self.0
            .make_named("runtime.retry_indeterminate", identity, named)
            .await
    }

    /// Prepares a room again that waits for a person. When it fails, the room waits again, and the person gets the
    /// error. `tui_gateway.hosted_room_service:HostedRoomService._retry_preparation` of Hermes.
    pub(in crate::gateway::automation::rooms) async fn prepare_again(
        &self,
        room: &Value,
        id: &str,
    ) -> Done<Option<Live<'a>>> {
        let binding = self.binding(room).await?;
        let is_it = id.strip_prefix(RETRY).is_some_and(|name| *room == name);
        let Some(binding) = binding.filter(|_| is_it) else {
            return Err(no_task());
        };
        if !self.is_stalled(room).await? {
            return Err(no_task());
        }
        if let Err(error) = except(self.prepare_or_count(&binding, true).await)? {
            tell(&self.0, "_prepare_stalls.stall", (room, &error)).await?;
            return Err(error);
        }
        self.wake().await?;
        let identity = json!({
            "$": IDENTITY,
            "f": {"room_id": room, "task_id": id, "thread_id": id, "turn_id": id},
        });
        let state = json!({
            "identity": identity, "status": "prepared", "execution_generation": 1,
            "cancel_generation": 0,
        });
        self.0.made_by("builtins:dict", [state]).await
    }

    async fn approve(&self, answer: &Answer) -> Done<Option<Live<'a>>> {
        let route = self.0.make("peer_routes.get", [&answer.seat]).await?;
        let client = self.client(&answer.seat).await?;
        // A stop comes first, and then nobody can answer. Or it comes after the member has the answer.
        let lock = self.stop_lock(&answer.seat.items.0).await?;
        let done = lock.hold("", self.answer(answer, route, client)).await?;
        self.wake().await?;
        Ok(done)
    }

    async fn answer(
        &self,
        answer: &Answer,
        route: Option<Live<'a>>,
        client: Option<Live<'a>>,
    ) -> Done<Option<Live<'a>>> {
        let (room, member) = &answer.seat.items;
        let live = askers(&self.all_tasks(&json!(room)).await?);
        let forget = || tell(&self.0, "_pending_actions.pop", (&answer.seat, Value::Null));
        let question = || {
            self.0
                .call::<Option<Dictionary>>("_pending_actions.get", [&answer.seat])
        };
        let find = async {
            let action = question().await?;
            let action =
                action.filter(|action| !answer.request.is_empty() && answer.is_for(Some(action)));
            let action = action.ok_or_else(|| runtime_error(NOT_OPEN))?;
            if !live.contains(&(member.clone(), answer.task.clone(), answer.attempt)) {
                forget().await?;
                return Err(runtime_error(NOT_OPEN));
            }
            Ok(action)
        };
        let action = self.locked(PLANS, self.locked(LISTS, find)).await?;
        if answer.choice != "once" && answer.choice != "deny" {
            return Err(runtime_error("room approval choice must be once or deny"));
        }
        let named = json!({
            "task_id": answer.task, "execution_generation": answer.attempt, "request_id": answer.request,
            "choice": answer.choice,
        });
        let done = self
            .0
            .make_named("_dispatch_approval", (route, client, action), named)
            .await?;
        let end = async {
            if answer.is_for(question().await?.as_ref()) {
                forget().await?;
            }
            Ok(())
        };
        self.locked(PLANS, self.locked(LISTS, end)).await?;
        Ok(done)
    }
}

fn no_task() -> HermesError {
    HermesError::new(WRONG_STEP, "no retryable room task matches task_id")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_only_for_its_own_question() {
        let answer = Answer {
            seat: seat("r", "ada"),
            task: "t".to_owned(),
            attempt: 2,
            request: "q".to_owned(),
            choice: "once".into(),
        };
        let action = |attempt: i64| {
            let action =
                json!({"request_id": "q", "task_id": "t", "execution_generation": attempt});
            Dictionary::of(&action)
        };
        assert!(answer.is_for(action(2).as_ref()));
        assert!(!answer.is_for(action(3).as_ref()));
        assert!(!answer.is_for(None));
    }
}
