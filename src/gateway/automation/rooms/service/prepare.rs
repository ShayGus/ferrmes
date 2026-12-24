//! Prepares the next turn of a room. First the log gets the end of each finished turn. Then the log says who speaks
//! next, and the storage gets that turn.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    KEPT, LIVE, LOG_MOVED, PLANS, Service, activity, attempt_of, member_of, name_of,
    routes::owner_of, stall, status_of,
};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a},
        dictionary::Dictionary,
    },
    automation::{
        rooms::plan::{self, Decision, NewEvent, Plan, router},
        tools::with_all,
    },
    busy::made,
    python::{equal, str_of},
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Items, Object, Record, Tuple},
    },
    turn::tools::{inside, tell},
};

const ENDED: [&str; 4] = ["deferred", "settled", "failed", "cancelled"];
/// Another writer can come first. Then the log is read again, but not more often than this.
pub(super) const TRIES: usize = 3;
const ASK: &str = "tui_gateway.hosted_room_service:HostedRoomService._start_router.<locals>.ask";
const PICKED: &str =
    "tui_gateway.hosted_room_service:HostedRoomService._start_router.<locals>.picked";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService._events",
        |call, room_id: Value| async { Service::of(call).events(&room_id).await }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService._policy_snapshot",
        |call, room: Dictionary| async {
            let named = json!({
                "room_id": str_of(&room.value("room_id")), "latest_seq": room.value("latest_seq"),
            });
            let own = Live::argument(call, "self");
            own.make_named("policy_checkpoint.snapshot", (), named)
                .await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService._publish_terminal_tasks",
        |call, room: Dictionary| async { Service::of(call).publish(&room).await }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService._append_room_status",
        |call, room: Dictionary, decision: Record<Decision>| async {
            Service::of(call).write_state(&room, &decision.fields).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.prepare_room",
        |call| async {
            let service = Service::of(call);
            let binding = Live::argument(call, "binding");
            service.locked(PLANS, service.prepare(&binding)).await
        }
    )
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService._prepare_tracked",
        |call, retry_stalled: bool| async {
            let binding = Live::argument(call, "binding");
            Service::of(call)
                .prepare_or_count(&binding, retry_stalled)
                .await
        }
    )
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.publish_terminal",
        |call, task: Dictionary| async {
            let binding = Live::argument(call, "binding");
            Service::of(call).finish(&binding, &task).await
        }
    )
    .keeps(KEPT),
    inner!(ASK, |call,
                 room: Dictionary,
                 message: Value,
                 context: Value| async {
        let service = Service(Live::argument(call, "service"));
        let homes: Value = service.0.call("profile_homes", ()).await?;
        let named = json!({
            "root": inside(&service.0, "root"), "store": inside(&service.0, "store"),
            "placement": inside(&service.0, "placement"), "room": room, "discussion": message,
            "context": context, "homes": homes,
        });
        let ask = service
            .0
            .other("tui_gateway.hosted_room_router_call:ask_router");
        ask.make_named("", (), named).await
    })
    .keeps(KEPT),
    inner!(PICKED, |call,
                    asked: Record<Decision>,
                    picked: Option<Items<String>>| async {
        let service = Service(Live::argument(call, "service"));
        let picked = picked.map(|picked| picked.0);
        service
            .record(&Live::argument(call, "binding"), &asked.fields, picked)
            .await
    })
    .keeps(KEPT),
];

/// What a room needs for its next turn. `persistence.gateway.hosted_rooms:PolicySnapshot` of Hermes.
#[derive(Deserialize)]
pub(super) struct Snapshot {
    /// Everything before this number was stopped.
    stopped_through_seq: i64,
    pub(super) events: Items<Value>,
    watermarks: Dictionary,
}

impl<'a> Service<'a> {
    async fn events(&self, room: &Value) -> Done<Vec<Value>> {
        let most: Value = self
            .0
            .other("gateway.hosted_rooms:MAX_LOG_LIMIT")
            .field("")
            .await?;
        let (mut events, mut last) = (Vec::new(), 0);
        loop {
            let named = json!({"room_id": room, "since_seq": last, "limit": most});
            let page: Dictionary = self.log("read_events", named).await?;
            let rows = page.value("events");
            let rows = rows.as_array().map_or_default(Vec::as_slice);
            events.extend(
                rows.iter()
                    .filter(|row| Dictionary::of(row).is_some())
                    .cloned(),
            );
            let next = page.some("cursor").and_then(Value::as_i64).unwrap_or(last);
            if page.some("has_more").is_none() {
                return Ok(events);
            }
            if next <= last {
                let text = "hosted room replay cursor did not advance";
                return Err(super::runtime_error(text));
            }
            last = next;
        }
    }

    pub(super) async fn snapshot(&self, room: &Dictionary) -> Done<Snapshot> {
        let snapshot: Record<Snapshot> = self.0.call("_policy_snapshot", [room]).await?;
        Ok(snapshot.fields)
    }

    /// The names of the profiles that a member of this room can have.
    async fn names(&self, room: &Dictionary) -> Done<Vec<String>> {
        let names: Items<String> = self.0.call("room_profiles", [room]).await?;
        Ok(names.0)
    }

    /// Whether the log has the end of the turn.
    pub(super) async fn is_published(&self, room: &Value, task: &Dictionary) -> Done<bool> {
        let named = json!({
            "room_id": room, "task_id": name_of(task, "task_id"), "status": task.value("status"),
            "execution_generation": attempt_of(task),
        });
        self.0
            .call_named("policy_checkpoint.publication_exists", (), named)
            .await
    }

    /// The events that a turn was made from.
    async fn events_of(&self, room: &Value, task: &Dictionary) -> Done<Vec<Value>> {
        let payload = task.part("payload");
        let named = json!({
            "room_id": room, "source_event_seq": payload.value("source_event_seq"),
            "input_context": payload.value("input_context"), "task_id": name_of(task, "task_id"),
        });
        let find = "policy_checkpoint.events_for_task";
        let events: Items<Value> = self.0.call_named(find, (), named).await?;
        Ok(events.0)
    }

    /// Writes the end of each finished turn into the log. Whether there was one.
    async fn publish(&self, room: &Dictionary) -> Done<bool> {
        let id: Value = str_of(&room.value("room_id")).into();
        let profiles = self.names(room).await?;
        let mut newest = room.value("latest_seq").as_i64().unwrap_or_default();
        let mut is_new = false;
        for status in ENDED {
            // The list can be long and all of it can be old, so Rust gets only the names of the turns.
            let named = json!({
                "placement": inside(&self.0, "placement"), "room_id": id, "status": status,
            });
            let list = self.0.other("gateway.hosted_room_driver:list_tasks");
            let store = inside(&self.0, "store");
            let list = list.part_of_named("", [store], named).await?;
            let keys = ["status", "execution_generation", "identity"];
            let rows = made("operator:itemgetter", &keys);
            let rows = made("builtins:map", &(rows, &list));
            let rows: Vec<Tuple<Vec<Value>>> = self.0.function("builtins:list", [rows]).await?;
            for (index, row) in rows.into_iter().enumerate() {
                let row = keys.iter().map(|key| Value::from(*key)).zip(row.items);
                if self.is_published(&id, &Dictionary(row.collect())).await? {
                    continue;
                }
                let task: Dictionary = list.value(index).await?;
                newest = self
                    .publish_one(room, &id, &profiles, &task, newest)
                    .await?;
                is_new = true;
            }
        }
        Ok(is_new)
    }

    async fn publish_one(
        &self,
        room: &Dictionary,
        id: &Value,
        profiles: &[String],
        task: &Dictionary,
        mut last: i64,
    ) -> Done<i64> {
        let room = room.clone().into();
        let mut events = self.events_of(id, task).await?;
        let known = Plan::of(&room, &events, profiles)?;
        let turn = known.again(task)?;
        let message = plan::message_of(&str_of(&name_of(task, "task_id")));
        let is_shown = |event: &Value| {
            event["event_id"] == message.as_str() && event["kind"] == "message.member"
        };
        let known = if events.iter().any(is_shown) {
            // The room shows the answer already, so a newer message of a person changes nothing.
            let source = task.part("payload").value("source_event_seq").as_i64();
            events
                .retain(|event| event["kind"] != "message.user" || event["seq"].as_i64() <= source);
            Plan::of(&room, &events, profiles)?
        } else {
            known
        };
        let status = task.value("status");
        let attempt = match status == "deferred" {
            true => attempt_of(task).into(),
            false => Value::Null,
        };
        let end = known
            .end(&self.0, &turn, (&status, task.value("result")), attempt)
            .await?;
        for event in &end.events.items {
            let named = json!({"expected_latest_seq": last});
            last = last.max(self.append(id, event, named).await?);
        }
        let Some(tools) = end.record else {
            return Ok(last);
        };
        // The room can have no place for this line. The turn is good without it.
        // `tui_gateway.hosted_room_service:HostedRoomService._append_tool_record` of Hermes.
        match except(self.append(id, &tools, json!({})).await)? {
            Ok(seq) => Ok(last.max(seq)),
            Err(error) => {
                let (room, id) = (str_of(id), &tools.fields.event_id);
                tracing::debug!("room {room}: tool record {id} not appended: {error}");
                Ok(last)
            }
        }
    }

    /// Writes an event into the log, and gives its number.
    async fn append(&self, room: &Value, event: &NewEvent, more: Value) -> Done<i64> {
        let named = with_all(event.fields.named(room).into(), more);
        self.append_named(named).await
    }

    async fn append_named(&self, named: Value) -> Done<i64> {
        let event: Dictionary = self.log("append_event", named).await?;
        Ok(event.value("seq").as_i64().unwrap_or_default())
    }

    /// Writes that the talk about a message is over, or that it came to its limit.
    async fn write_state(&self, room: &Dictionary, decision: &Decision) -> Done<()> {
        let Some(id) = &decision.discussion_event_id else {
            return Ok(());
        };
        let (gateway, epoch) = owner_of(room);
        let (status, reason) = (&decision.status, &decision.reason);
        // A talk that a person let go on ends again, so the id says how often. The first end has the old form.
        let times = match decision.continues {
            0 => String::new(),
            times => format!(":c{times}"),
        };
        self.write(
            "append_event",
            json!({
                "room_id": str_of(&room.value("room_id")),
                "event_id": format!("dactivity:{id}:{reason}{times}"),
                "kind": "room.activity", "actor": {"kind": "gateway", "id": gateway},
                "payload": {
                    "status": status, "reason_code": reason, "thread_id": decision.thread_id,
                    "discussion_event_id": id,
                },
                "authority_gateway_id": gateway, "authority_epoch": epoch,
            }),
        )
        .await
    }

    /// The most rounds and messages of one talk.
    async fn limits(&self) -> Done<(i64, i64)> {
        let get = |name: &str| inside(&self.0, &format!("discussion_limits.{name}"));
        let limits = [get("max_rounds"), get("max_messages")];
        let limits: [i64; 2] = self.0.function("builtins:list", [limits]).await?;
        Ok(limits.into())
    }

    /// What the person set for the room, before this event.
    async fn context(&self, room: &Value, before: Option<i64>) -> Done<Dictionary> {
        let named = json!({"room_id": room, "before_seq": before});
        let read = "gateway.hosted_room_context:room_context";
        self.in_store(read, Vec::new(), named).await
    }

    async fn prepare(&self, binding: &Live<'a>) -> Done<()> {
        let id: Value = binding.field("room_id").await?;
        let mut room = self.room(&id).await?;
        // The snapshot also brings the list of the finished turns up to date.
        let mut snapshot = self.snapshot(&room).await?;
        let is_new = match self.0.call("_publish_terminal_tasks", [&room]).await {
            // Another writer came first. The next look at the room does it.
            Err(error) if is_a(&self.0, &error, &[LOG_MOVED]).await? => return Ok(()),
            is_new => is_new?,
        };
        if is_new {
            room = self.room(&id).await?;
            snapshot = self.snapshot(&room).await?;
        }
        let compact = "policy_checkpoint.compact_completed";
        self.0
            .make_named(compact, (), json!({"room_id": id}))
            .await?;
        let prune = "gateway.hosted_room_driver:prune_published_terminal_tasks";
        let named = json!({"room_id": id, "clock": inside(&self.0, "runtime.clock")});
        self.in_store::<()>(prune, Vec::new(), named).await?;
        if !self.tasks(&id, &LIVE).await?.is_empty() {
            return Ok(());
        }
        let Snapshot {
            events: Items(events),
            watermarks,
            ..
        } = snapshot;
        // The snapshot has one talk, and its last message of a person began it.
        let messages = events
            .iter()
            .filter(|event| event["kind"] == "message.user");
        let source = messages.filter_map(|event| event["seq"].as_i64()).max();
        let context = match source {
            Some(source) => Some(self.context(&id, Some(source)).await?),
            None => None,
        };
        let profiles = self.names(&room).await?;
        let known = Plan::of(&room.clone().into(), &events, &profiles)?;
        let decision = known.next(watermarks, self.limits().await?, context.as_ref())?;
        match decision.status.as_str() {
            "task" => self.admit(&id, &room, &profiles, &known, &decision).await,
            "settled" | "bounded" => {
                let args = (&room, decision.in_python());
                tell(&self.0, "_append_room_status", args).await
            }
            "route" => self.ask_model(binding, &room, &events, decision).await,
            _ => Ok(()),
        }
    }

    /// Gives the turn to the storage. After a restart it can be there already, and then it stays as it is.
    async fn admit(
        &self,
        id: &Value,
        room: &Dictionary,
        profiles: &[String],
        known: &Plan,
        decision: &Decision,
    ) -> Done<()> {
        let Some(task) = &decision.task else {
            return Ok(());
        };
        let (identity, payload) = (json!(task.fields.identity), &task.fields.payload);
        let find = "gateway.hosted_room_driver:get_task_for_turn";
        let existing: Option<Dictionary> = self
            .in_store(find, vec![identity.clone()], json!({}))
            .await?;
        let mut old = payload.clone();
        old.remove(&"input_context".into());
        let admitted = match existing {
            Some(existing) if existing.part("payload").has("input_context") => {
                // The log can give more old messages now. The turn keeps those that it had at its start.
                let events = self.events_of(id, &existing).await?;
                Plan::of(&room.clone().into(), &events, profiles)?.again(&existing)?;
                existing
            }
            Some(existing) if equal(&existing.value("payload"), &old.into()) => {
                known.again(&existing)?;
                existing
            }
            _ => {
                let named = json!({"payload": payload, "clock": Object::name("time:time")});
                let admit = "gateway.hosted_room_driver:admit_task";
                self.in_store(admit, vec![identity], named).await?
            }
        };
        // Another program can stop the room between the plan and the turn.
        let now = self.snapshot(&self.room(id).await?).await?;
        let fence = now.stopped_through_seq;
        if decision
            .source_event_seq
            .is_some_and(|source| source < fence)
        {
            let named = json!({"cancel_id": format!("stop-fence:{fence}"), "acknowledge": false});
            let cancel = [admitted.value("identity")];
            self.0.make_named("runtime.cancel", cancel, named).await?;
        }
        Ok(())
    }

    /// Asks a small model who should answer. It has its own thread, so nobody waits for it here.
    /// `tui_gateway.hosted_room_service:HostedRoomService._start_router` of Hermes.
    async fn ask_model(
        &self,
        binding: &Live<'a>,
        room: &Dictionary,
        events: &[Value],
        decision: Decision,
    ) -> Done<()> {
        let id = decision.discussion_event_id.clone().unwrap_or_default();
        let message = events.iter().find(|event| event["event_id"] == id.as_str());
        let message = message.cloned().unwrap_or_default();
        let room_id = room.value("room_id");
        let context = self.context(&room_id, message["seq"].as_i64()).await?;
        let asked = decision.in_python();
        let known = json!({
            "service": self.0, "room": room, "message": message, "context": context,
        });
        let ask = self.0.callback(ASK, known, &[]).await?;
        let known = json!({"service": self.0, "binding": binding, "asked": asked});
        let picked = self.0.callback(PICKED, known, &["picked"]).await?;
        let key = Tuple {
            items: (room_id, id),
        };
        tell(&self.0, "_router_calls.start", (key, ask, picked)).await
    }

    /// Writes the answer of the model, if the room still waits for it. After a stop or a newer message it does not.
    /// `tui_gateway.hosted_room_service:HostedRoomService._record_route` of Hermes.
    async fn record(
        &self,
        binding: &Live<'a>,
        asked: &Decision,
        picked: Option<Vec<String>>,
    ) -> Done<()> {
        let id: Value = binding.field("room_id").await?;
        for _ in 0..TRIES {
            let write = self.record_once(&id, asked, picked.clone());
            match self.locked(PLANS, write).await {
                Err(error) if is_a(&self.0, &error, &[LOG_MOVED]).await? => {}
                Ok(false) => return Ok(()),
                Ok(true) => break,
                Err(error) => return Err(error),
            }
        }
        self.wake().await
    }

    async fn record_once(
        &self,
        id: &Value,
        asked: &Decision,
        picked: Option<Vec<String>>,
    ) -> Done<bool> {
        let room = self.room(id).await?;
        let Snapshot {
            events, watermarks, ..
        } = self.snapshot(&room).await?;
        let names = self.names(&room).await?;
        let context = self.context(id, asked.source_event_seq).await?;
        let known = Plan::of(&room.clone().into(), &events.0, &names)?;
        let now = known.next(watermarks, self.limits().await?, Some(&context))?;
        if now.status != "route" || now.discussion_event_id != asked.discussion_event_id {
            return Ok(false);
        }
        let (gateway, epoch) = owner_of(&room);
        let discussion = asked.discussion_event_id.as_deref().unwrap_or("None");
        let thread = asked.thread_id.as_deref().unwrap_or("None");
        self.write(
            "append_event",
            json!({
                "room_id": id, "event_id": format!("droute:{discussion}"), "kind": router::ROUTED,
                "actor": {"kind": "gateway", "id": gateway},
                "payload": router::routed(discussion, thread, picked),
                "authority_gateway_id": gateway, "authority_epoch": epoch,
                "expected_latest_seq": room.value("latest_seq"),
            }),
        )
        .await?;
        Ok(true)
    }

    /// Prepares the room and counts the failures. After some of them the room waits for a person.
    pub(super) async fn prepare_or_count(&self, binding: &Live<'a>, is_retry: bool) -> Done<()> {
        let id: Value = binding.field("room_id").await?;
        if !is_retry && self.is_stalled(&id).await? {
            return Ok(());
        }
        let Err(error) = except(tell(&self.0, "prepare_room", [binding]).await)? else {
            return self.start_again(&id).await;
        };
        if self.0.call("_prepare_stalls.failed", (&id, &error)).await? {
            let named = json!({"placement": inside(&self.0, "placement")});
            let store = inside(&self.0, "store");
            let report = self.0.other(stall::REPORT);
            report.make_named("", (store, &id, &error), named).await?;
        }
        Err(error)
    }

    pub(super) async fn is_stalled(&self, room: &Value) -> Done<bool> {
        self.0.call("_prepare_stalls.stalled", [room]).await
    }

    /// Forgets the failures of a room.
    pub(super) async fn start_again(&self, room: &Value) -> Done<()> {
        tell(&self.0, "_prepare_stalls.clear", [room]).await
    }

    /// A turn is over. The log gets its end, and the room its next turn.
    async fn finish(&self, binding: &Live<'a>, task: &Dictionary) -> Done<()> {
        let id: Value = binding.field("room_id").await?;
        let member = member_of(task);
        // The other gateway can still work on a turn that waits, and a new try goes on with it.
        let can_go_on =
            status_of(task) == "deferred" && self.0.call("_member_is_peer", (&id, member)).await?;
        if !can_go_on {
            let named = json!({"owner": inside(&self.0, "progress_owner")});
            let args = (&id, name_of(task, "task_id"), attempt_of(task));
            let forget = self.0.other(activity::FORGET);
            forget.make_named("", args, named).await?;
        }
        tell(&self.0, "_prepare_tracked", [binding]).await?;
        self.wake().await
    }
}
