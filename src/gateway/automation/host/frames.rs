//! The lines between the gateway and the program beside it. A request waits for the answer with its name. When the
//! answer comes too late for the one who asked, somebody else can take it.

use serde_json::{Value, json};
use uuid::Uuid;

use super::{KEPT, call_or_log, here, loads, runtime_error};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a},
        dictionary::Dictionary,
    },
    busy::{NONE, made, partial},
    python::quoted,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Items, Object, Tuple, is_true},
    },
    turn::tools::{inside, or_nothing, tell},
};

/// Such a line is the answer to a request.
const ANSWERS: [&str; 7] = [
    "control.ack",
    "control.error",
    "respond.ack",
    "respond.error",
    "interrupt.ack",
    "reload_mcp.ack",
    "shutdown.ack",
];
const TURNS: &str = "_pending_turns";
const WAITING: &str = "_pending_controls";
const LATE: &str = "_late_control_handlers";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(here!("HostSupervisor.submit_turn"), |call| async {
        Host::of(call).submit(&Live::argument(call, "frame")).await
    })
    .keeps(FRAME),
    flow!(
        here!("HostSupervisor.interrupt"),
        |call, sid: Value, request_id: Value| async {
            let host = Host::of(call);
            tell(&host.0, "start", ()).await?;
            let frame = json!({"type": "interrupt", "sid": sid, "request_id": or_new(&request_id)});
            tell(&host.0, "_send_frame", [frame]).await
        }
    ),
    flow!(
        here!("HostSupervisor.has_pending_turn"),
        |call, sid: Value| async {
            let host = Host::of(call);
            let turns = host.0.field::<Dictionary>(TURNS);
            let turns = host.0.hold("_lock", turns).await?;
            Ok(turns.0.iter().any(|(_, turn)| turn["$tuple"][0] == sid))
        }
    ),
    flow!(
        here!("HostSupervisor._await_reply"),
        |call, request_id: String, timeout: f64| async {
            let frame = Live::argument(call, "frame");
            Host::of(call).answer(&frame, &request_id, timeout).await
        }
    )
    .keeps(FRAME),
    flow!(
        here!("HostSupervisor.respond"),
        |call, sid: Value, timeout: f64| async {
            let host = Host::of(call).0;
            tell(&host, "start", ()).await?;
            let id = new_id();
            let params = made("builtins:dict", &[Live::argument(call, "params")]);
            let frame = json!({"type": "respond", "sid": sid, "request_id": id, "params": params});
            host.make("_await_reply", (frame, id, timeout)).await
        }
    )
    .keeps(FRAME),
    flow!(
        here!("HostSupervisor.reload_mcp"),
        |call, sid: Value, request_id: Value| async {
            let frame = json!({
                "type": "reload_mcp", "sid": sid, "request_id": or_new(&request_id),
            });
            let named = json!({"route_name": "reload.mcp", "wait": true, "payload": frame});
            Host::of(call).0.make_named("control", [sid], named).await
        }
    ),
    flow!(
        here!("HostSupervisor.control"),
        |call, sid: Value, route_name: String, wait: Value, timeout: f64| async {
            let host = Host::of(call).0;
            let routes = Object::name(here!("MUTATOR_ROUTE_TABLE"));
            if !host
                .function("operator:contains", (routes, &route_name))
                .await?
            {
                let text = format!("unclassified host mutator route: {route_name}");
                return Err(HermesError::new("builtins:ValueError", text));
            }
            tell(&host, "start", ()).await?;
            let more = Live::optional(call, "payload");
            let id = match &more {
                Some(more) => more.call("get", ["request_id"]).await?,
                None => Value::Null,
            };
            let id = or_new(&id);
            let more = more.map_or_else(|| json!({}), |more| json!(more));
            let own = json!({"sid": sid, "route_name": route_name, "request_id": id});
            let frame = joined(joined(json!({"type": "control"}), more), own);
            if !is_true(&wait) {
                tell(&host, "_send_frame", [frame]).await?;
                let sent = json!({"status": "sent", "request_id": id});
                return Ok(Some(sent));
            }
            let late = Live::argument(call, "on_late_ack");
            let answer = host
                .make("_await_reply", (frame, id, timeout, late))
                .await?;
            Ok(answer.map(|answer| json!(answer)))
        }
    )
    .keeps(FRAME),
    flow!(
        here!("HostSupervisor._register_late_control_handler"),
        |call, request_id: String| async {
            let host = Host::of(call);
            let args = (request_id, Live::argument(call, "handler"));
            let add = "_register_late_control_handler_locked";
            let dropped = host.0.make(add, args);
            let dropped = host.0.hold("_lock", dropped).await?;
            tell(&host.0, "_fire_dropped_late_handlers", [dropped]).await
        }
    )
    .keeps(KEPT),
    flow!(
        here!("HostSupervisor._register_late_control_handler_locked"),
        |call, request_id: String| async {
            let handler = Live::argument(call, "handler");
            Host::of(call).add_late(&request_id, &handler).await
        }
    )
    .keeps(KEPT),
    flow!(
        here!("HostSupervisor._fire_dropped_late_handlers"),
        |call| async {
            // Such a waiter can still hold a chat, so it always gets an end.
            let dropped = Live::argument(call, "dropped");
            for row in dropped.items().await? {
                let id: String = row.value(0).await?;
                let frame = json!({
                    "type": "control.error", "request_id": id,
                    "message": "compute host reply abandoned: no answer within the late-ack window",
                });
                let line =
                    format!("compute host late control drop handler failed (request_id={id})");
                call_or_log(&row.part_of("__getitem__", [1]).await?, frame, &line).await?;
            }
            Done::Ok(())
        }
    )
    .keeps(&["dropped"]),
    flow!(
        here!("HostSupervisor._deliver_control_frame"),
        |call, request_id: String| async {
            let frame = Live::argument(call, "frame");
            Host::of(call).deliver(&request_id, &frame).await
        }
    )
    .keeps(FRAME),
    flow!(here!("HostSupervisor._send_frame"), |call| async {
        let host = Host::of(call);
        host.0
            .hold("_lock", host.send(&Live::argument(call, "frame")))
            .await
    })
    .keeps(FRAME),
    flow!(here!("HostSupervisor._drain_stdout"), |call| async {
        Host::of(call).read(&Live::argument(call, "proc")).await
    })
    .keeps(KEPT),
    flow!(here!("HostSupervisor._drain_stderr"), |call| async {
        let host = Host::of(call).0;
        let lines = Live::argument(call, "proc").part("stderr").await?;
        loop {
            let line: String = lines.call("readline", ()).await?;
            if line.is_empty() {
                return Done::Ok(());
            }
            let line = line.trim_end_matches('\n');
            if !line.is_empty() {
                let mut last: Vec<Value> = host.field("_stderr_tail").await?;
                last.push(line.into());
                let old = last.len().saturating_sub(80);
                host.set("_stderr_tail", &last[old..]).await?;
                tracing::warn!("compute host stderr: {line}");
            }
        }
    })
    .keeps(KEPT),
    flow!(here!("HostSupervisor._handle_host_frame"), |call| async {
        Host::of(call).take(&Live::argument(call, "frame")).await
    })
    .keeps(FRAME),
    flow!(
        here!("HostSupervisor._fail_pending_turns"),
        |call, reason: String, message: String| async {
            Host::of(call).fail_all(&reason, &message).await
        }
    ),
];

/// A line can hold a whole conversation, so it stays in Python.
const FRAME: &[&str] = &["frame", "on_complete", "on_late_ack", "params", "payload"];

/// `tui_gateway.host_supervisor:HostSupervisor` of Hermes.
pub(super) struct Host<'a>(pub(super) Live<'a>);

fn new_id() -> String {
    Uuid::new_v4().simple().to_string()
}

/// The name that a request has already, or a new one.
fn or_new(id: &Value) -> String {
    let id = or_nothing(id);
    if id.is_empty() { new_id() } else { id }
}

/// `{**first, **second}`.
fn joined(first: Value, second: Value) -> Value {
    made("operator:or_", &(first, second))
}

impl<'a> Host<'a> {
    pub(super) fn of(call: &'a Call) -> Self {
        Self(Live::argument(call, "self"))
    }

    /// `self.table.pop(key, None)`, while no other thread uses the table.
    async fn pop(&self, table: &str, id: &str) -> Done<Option<Live<'a>>> {
        let method = format!("{table}.pop");
        let pop = self.0.make(&method, (id, Value::Null));
        self.0.hold("_lock", pop).await
    }

    async fn submit(&self, frame: &Live<'a>) -> Done<String> {
        tell(&self.0, "start", ()).await?;
        let [id, sid] = ["request_id", "sid"].map(|key| frame.call::<Value>("get", [key]));
        let (id, sid) = (or_new(&id.await?), or_nothing(&sid.await?));
        let own = json!({"type": "turn.start", "request_id": id});
        let done = frame.given_or_none("on_complete");
        let turn = Tuple {
            items: (&sid, &done),
        };
        let add = self.0.put(TURNS, &id, turn);
        self.0.hold("_lock", add).await?;
        let sent = tell(&self.0, "_send_frame", [joined(json!(frame), own)]).await;
        let Err(error) = except(sent)? else {
            return Ok(id);
        };
        self.pop(TURNS, &id).await?;
        if let Some(done) = done {
            let frame = json!({
                "type": "turn.error", "sid": sid, "request_id": id, "reason": "send_failed",
                "message": made("builtins:str", &[&error]),
            });
            tell(&done, "", [frame]).await?;
        }
        Err(error)
    }

    /// Sends a request and waits for its answer. When the time is over, the late one takes the request over in the same
    /// step, so exactly one of the two gets the answer.
    async fn answer(&self, frame: &Live<'a>, id: &str, seconds: f64) -> Done<Option<Live<'a>>> {
        let new = self.0.other(here!("queue.Queue"));
        let queue = new.part_of_named("", (), json!({"maxsize": 1})).await?;
        let add = self.0.put(WAITING, id, &queue);
        self.0.hold("_lock", add).await?;
        let answer = async {
            tell(&self.0, "_send_frame", [frame]).await?;
            queue
                .make_named("get", (), json!({"timeout": seconds}))
                .await
        };
        let answer = match answer.await {
            Err(error) if is_a(&self.0, &error, &[here!("queue.Empty")]).await? => {
                self.is_late(&queue, id, error).await
            }
            answer => answer,
        };
        self.pop(WAITING, id).await?;
        answer
    }

    async fn is_late(
        &self,
        queue: &Live<'a>,
        id: &str,
        error: HermesError,
    ) -> Done<Option<Live<'a>>> {
        let hand_over = async {
            tell(&self.0, &format!("{WAITING}.pop"), (id, Value::Null)).await?;
            if !queue.call::<bool>("empty", ()).await? {
                let answer = queue.make("get_nowait", ()).await?;
                return Ok(Ok(answer));
            }
            let Some(late) = self.0.given_or_none("on_late_ack") else {
                return Ok(Err(None));
            };
            let add = "_register_late_control_handler_locked";
            self.0.make(add, (id, late)).await.map(Err)
        };
        match self.0.hold("_lock", hand_over).await? {
            Ok(answer) => Ok(answer),
            Err(dropped) => {
                if let Some(dropped) = dropped {
                    tell(&self.0, "_fire_dropped_late_handlers", [dropped]).await?;
                }
                Err(error)
            }
        }
    }

    /// Keeps the one who takes a late answer. Gives those that had to go, because they are old or too many.
    async fn add_late(&self, id: &str, handler: &Live<'a>) -> Done<Vec<Tuple<(Value, Value)>>> {
        let limits = ["_LATE_CONTROL_TTL_SECS", "_LATE_CONTROL_MAX"];
        let limits =
            limits.map(|name| Object::name(&format!("tui_gateway.host_supervisor:{name}")));
        let args = made("time:monotonic", &NONE);
        let args = [json!([args, limits[0], limits[1]])];
        let (now, seconds, most): (f64, f64, usize) =
            self.0.function("builtins:list", args).await?;
        let late: Dictionary = self.0.field(LATE).await?;
        let since = |row: &Value| row["$tuple"][0].as_f64().unwrap_or_default();
        let (mut out, mut rest): (Vec<_>, Vec<_>) = late
            .0
            .into_iter()
            .partition(|(_, row)| now - since(row) > seconds);
        while rest.len() >= most.max(1) {
            let first = (0..rest.len())
                .min_by(|one, other| since(&rest[*one].1).total_cmp(&since(&rest[*other].1)));
            let Some(first) = first else { break };
            out.push(rest.remove(first));
        }
        for (id, _) in &out {
            tell(&self.0, &format!("{LATE}.pop"), [id]).await?;
        }
        let row = Tuple {
            items: (now, handler),
        };
        self.0.put(LATE, id, row).await?;
        let row = |(id, row): (Value, Value)| Tuple {
            items: (id, row["$tuple"][1].clone()),
        };
        Ok(out.into_iter().map(row).collect())
    }

    async fn deliver(&self, id: &str, frame: &Live<'a>) -> Done<()> {
        let find = async {
            let queue = self.0.make(&format!("{WAITING}.get"), [id]).await?;
            let Some(queue) = queue else {
                return self.0.make(&format!("{LATE}.pop"), (id, Value::Null)).await;
            };
            match tell(&queue, "put_nowait", [frame]).await {
                Err(error) if is_a(&self.0, &error, &[here!("queue.Full")]).await? => Ok(None),
                done => done.map(|()| None),
            }
        };
        let late = self.0.hold("_lock", find).await?;
        let Some(late) = late else {
            return Ok(());
        };
        let line = format!("compute host late control ack handler failed (request_id={id})");
        let handler = late.part_of("__getitem__", [1]).await?;
        call_or_log(&handler, json!(frame), &line).await
    }

    async fn send(&self, frame: &Live<'a>) -> Done<()> {
        let missing = || runtime_error("compute host is not running");
        let host = self.0.child("_proc").await?.ok_or_else(missing)?;
        let code: Value = host.call("poll", ()).await?;
        let input = host.child("stdin").await?;
        let input = input.filter(|_| code.is_null()).ok_or_else(missing)?;
        let dump = json!({"separators": [",", ":"], "ensure_ascii": false});
        let dump = partial(&self.0, [Object::name("json:dumps")], dump).await?;
        let line = made("operator:call", &(dump, frame));
        tell(&input, "write", [made("operator:add", &(line, "\n"))]).await?;
        tell(&input, "flush", ()).await
    }

    /// Takes the lines of the program until it ends.
    async fn read(&self, host: &Live<'a>) -> Done<()> {
        let lines = host.part("stdout").await?;
        loop {
            let line: String = lines.call("readline", ()).await?;
            if line.is_empty() {
                return Ok(());
            }
            match loads(&self.0, &line).await {
                Err(error) if is_a(&self.0, &error, &["json:JSONDecodeError"]).await? => {
                    let start: String = line.chars().take(200).collect();
                    tracing::warn!("compute host emitted invalid json: {}", quoted(&start));
                }
                Err(error) => return Err(error),
                Ok(frame) if Dictionary::of(&frame).is_some() => {
                    tell(&self.0, "_handle_host_frame", [frame]).await?;
                }
                Ok(_) => {}
            }
        }
    }

    async fn take(&self, frame: &Live<'a>) -> Done<()> {
        let get = |key| made("builtins:dict.get", &(frame, key));
        let head = [get("type"), get("request_id")];
        let Items(head): Items<Value> = self.0.function("builtins:list", [head]).await?;
        let [kind, id] = [0, 1].map(|place| head.get(place).map_or_default(or_nothing));
        match kind.as_str() {
            kind if ANSWERS.contains(&kind) || (kind == "error" && !id.is_empty()) => {
                tell(&self.0, "_deliver_control_frame", (id, frame)).await
            }
            "hello" => {
                self.0
                    .set("_hello", made("builtins:dict", &[frame]))
                    .await?;
                tell(&self.0, "_hello_event.set", ()).await
            }
            "hb" => {
                let count: Value = frame.call("get", ["progress_counter"]).await?;
                if is_true(&count) {
                    let count = made("builtins:int", &[count]);
                    self.0.set("_last_progress_counter", count).await?;
                }
                tracing::debug!("compute host heartbeat");
                Ok(())
            }
            "rpc" => {
                let message = frame.make("get", ["message"]).await?;
                if let Some(message) = message
                    && message.is_one_of(&["builtins:dict"]).await?
                {
                    tell(&self.0, "rpc_sink", [message]).await?;
                }
                Ok(())
            }
            "turn.end" | "turn.error" => {
                if let Some(turn) = self.pop(TURNS, &id).await?
                    && let Some(done) = turn.make("__getitem__", [1]).await?
                {
                    let line = "compute host turn completion callback failed";
                    call_or_log(&done, json!(frame), line).await?;
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// The old table, with a new empty one in its place.
    async fn cleared(&self, table: &str) -> Done<Dictionary> {
        let clear = async {
            let rows = self.0.field(table).await?;
            self.0.set(table, json!({})).await?;
            Ok(rows)
        };
        self.0.hold("_lock", clear).await
    }

    /// Tells everybody who still waits that the program is gone.
    async fn fail_all(&self, reason: &str, message: &str) -> Done<()> {
        let failure = json!({"reason": reason, "message": message});
        for (id, turn) in self.cleared(TURNS).await?.0 {
            let [sid, done] = [0, 1].map(|place| turn["$tuple"][place].clone());
            let event = json!({"jsonrpc": "2.0", "method": "event", "params": {
                "type": "error", "session_id": sid, "payload": failure,
            }});
            tell(&self.0, "rpc_sink", [event]).await?;
            if !done.is_null() {
                let frame = json!({
                    "type": "turn.error", "sid": sid, "request_id": id, "reason": reason,
                    "message": message,
                });
                self.give(&done, frame, "compute host error callback failed")
                    .await?;
            }
        }
        for (id, row) in self.cleared(LATE).await?.0 {
            let frame = json!({
                "type": "control.error", "request_id": id, "reason": reason, "message": message,
            });
            let line = "compute host late control error handler failed";
            self.give(&row["$tuple"][1], frame, line).await?;
        }
        Ok(())
    }

    /// Calls a function of Python that came as a value.
    async fn give(&self, work: &Value, frame: Value, line: &str) -> Done<()> {
        let call = self.0.other("operator:call");
        match except(tell(&call, "", (work, frame)).await)? {
            Ok(()) => Ok(()),
            Err(error) => super::log_error(&self.0, line, &error).await,
        }
    }

    /// A part of the object, without a look at it now.
    pub(super) fn later(&self, path: &str) -> Value {
        inside(&self.0, path)
    }
}
