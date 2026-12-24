//! The events of one chat for its clients: the text of an answer, the tools, the questions. They have a number and are
//! kept for a time, so a client that comes back gets what it missed.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use super::{NONE, Step, fields, made};
use crate::gateway::{
    commands::step::except,
    delivery::objects::shown,
    python::str_of,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Dict, Items, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_events:SessionEvents.__init__",
        |call| async { begin(&Live::argument(call, "self")).await }
    ),
    Rule::plain(
        "gateway.session_events:SessionEvents.note_progress",
        &["_progress", "time:time()"],
        |call| {
            let progress = progress(call)?;
            Some(Answer::from(Value::Null).changes("self._progress", progress))
        },
    ),
    flow!(
        "gateway.session_events:SessionEvents.progress_for",
        |call, generation: Value| async {
            let events = Live::argument(call, "self");
            let known = events.hold("lock", progress_of(&events, &generation));
            let mut found = Map::new();
            if let Some(progress) = known.await? {
                let at = progress.get("at").cloned().unwrap_or_default();
                found.insert("progress_at".to_owned(), at);
                let tools = progress.get("tools").and_then(Value::as_object);
                if let Some(tool) = tools.and_then(|tools| tools.values().next_back()) {
                    found.insert("tool".to_owned(), tool.clone());
                }
            }
            Ok(found)
        }
    ),
    flow!(
        "gateway.session_events:SessionEvents.tool_records_for",
        |call, generation: Value| async {
            let events = Live::argument(call, "self");
            let known = events.hold("lock", progress_of(&events, &generation));
            let progress = known.await?.unwrap_or_default();
            let part = |name, or| progress.get(name).cloned().unwrap_or(or);
            Ok(Tuple {
                items: (part("done", json!([])), part("omitted", json!(0))),
            })
        }
    ),
    flow!(
        "gateway.session_events:SessionEvents.release",
        |call| async {
            let events = Live::argument(call, "self");
            let release = async {
                let key: Value = events.field("_key").await?;
                let release = "tui_gateway.event_replay:release_key";
                events.function::<()>(release, [key]).await
            };
            events.hold("lock", release).await
        }
    ),
    flow!(
        "gateway.session_events:SessionEvents.watermark",
        |call| async {
            let events = Live::argument(call, "self");
            let mark = events.hold("lock", mark(&events)).await?;
            Ok(Tuple { items: mark })
        }
    ),
    flow!(
        "gateway.session_events:SessionEvents.durable_watermark",
        |call| async { fence(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.session_events:SessionEvents._apply_if_fresh",
        |call, fence: Value| async {
            let events = Live::argument(call, "self");
            let facts = Live::optional(call, "facts");
            let apply = Live::argument(call, "apply");
            let done = apply_if_fresh(&events, &fence, facts, &apply).await?;
            Ok(match done {
                Read::Fresh(done) => done,
                Read::Old => Some(events.other(RETRY)),
            })
        }
    ),
    flow!(
        "gateway.session_events:SessionEvents.read_then_lock",
        |call, reads: i64| async { read_then_lock(call, reads, false).await }
    ),
    flow!(
        "gateway.session_events:SessionEvents.read_then_lock_async",
        |call, reads: i64| async { read_then_lock(call, reads, true).await }
    ),
    flow!(
        "gateway.session_events:SessionEvents.publish",
        |call| async {
            let events = Live::argument(call, "self");
            events.hold("lock", publish(call, &events)).await
        }
    )
    .keeps(&["payload"]),
    inner!(OVERFLOW, |call| async {
        let events = Live::argument(call, "events");
        if let Some(tell) = events.child("on_overflow").await? {
            tell.call::<()>("", [Live::argument(call, "transport")])
                .await?;
        }
        let (epoch, sequence): (Value, Value) = fields(&events, &["epoch", "sequence"]).await?;
        let session: Value = call.get("session_id").unwrap_or_default();
        Ok(event(&json!({
            "type": "session.replay_gap", "session_id": session,
            "payload": {"replay_epoch": epoch, "latest_seq": sequence},
        })))
    }),
    flow!(
        "gateway.session_events:SessionEvents.catch_up",
        |call, epoch: Value, sequence: i64| async {
            let events = Live::argument(call, "self");
            let client = Live::argument(call, "transport");
            let missed = events
                .hold("lock", since(&events, &epoch, sequence))
                .await?;
            if !missed.is_broken {
                for frame in missed.events {
                    client
                        .call::<Value>("write", [event(&json!(frame))])
                        .await?;
                }
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_events:SessionEvents.since",
        |call, epoch: Value, sequence: i64| async {
            let events = Live::argument(call, "self");
            let missed = events
                .hold("lock", since(&events, &epoch, sequence))
                .await?;
            Ok(missed.for_client())
        }
    ),
];

const OVERFLOW: &str = "gateway.session_events:SessionEvents.publish.<locals>.overflow";
const RETRY: &str = "gateway.session_events:RETRY";

/// The finished tools that are kept for each run.
const MOST_RECORDS: usize = 32;

/// Events of one part of a text. They change nothing that a client reads again later.
const PARTS_OF_TEXT: [&str; 3] = ["message.delta", "reasoning.delta", "thinking.delta"];

fn new_name() -> Value {
    made("builtins:getattr", &(made("uuid:uuid4", &NONE), "hex"))
}

fn event(params: &Value) -> Value {
    json!({"jsonrpc": "2.0", "method": "event", "params": params})
}

/// No other object knows the name of the kept events, so they go away with this one.
async fn begin(events: &Live<'_>) -> Step<()> {
    let lock = made("threading:RLock", &NONE);
    let lock = made(
        "gateway.session_events:MemoryLock",
        &("session_events", lock),
    );
    let content = json!({
        "lock": lock,
        "fanout": made("gateway.session_events:FanoutTransport", &NONE),
        "_key": new_name(),
        "epoch": new_name(),
        "sequence": 0,
        "durable_sequence": 0,
        "_public_id": null,
        "execution": {},
        "turn_segments": null,
        "settled_turn": null,
        "observers": made("builtins:set", &NONE),
        "on_overflow": null,
        "_progress": null,
    });
    events.call::<()>("__dict__.update", [content]).await?;
    let key: Value = events.field("_key").await?;
    let release = events.other("tui_gateway.event_replay:release_key");
    let at_end = events.other("weakref:finalize");
    let at_end = at_end.part_of_named("", (events, release, key), json!({"blocking": false}));
    at_end.await?.set("atexit", false).await
}

/// The tools of the run after one more event. `None` is an event that only Python can read.
fn progress(call: &Call) -> Option<Map<String, Value>> {
    let generation: Value = call.get("generation")?;
    let kind: String = call.get("event_type")?;
    let payload: Value = call.get("payload")?;
    let now: f64 = call.need("time:time()")?;
    let known: Option<Dict> = call.need("_progress")?;
    let known = known.map(|known| known.0);
    let known = known.filter(|known| known.get("generation") == Some(&generation));
    let mut progress = known.unwrap_or_else(|| {
        let empty = json!({"generation": generation, "tools": {}, "started": {}, "done": []});
        empty.as_object().cloned().unwrap_or_default()
    });
    let said = |name| payload.get(name).filter(|value| is_true(value)).map(str_of);
    let id = said("tool_id").unwrap_or_default();
    let name = said("name").unwrap_or_else(|| "tool".to_owned());
    if kind == "tool.start" {
        let mut note = |part, value| {
            let part = progress.get_mut(part).and_then(Value::as_object_mut)?;
            part.insert(id.clone(), value);
            Some(())
        };
        note("tools", name.into())?;
        note("started", now.into())?;
    } else if kind == "tool.complete" {
        let mut take = |part| {
            let part = progress.get_mut(part).and_then(Value::as_object_mut)?;
            Some(part.shift_remove(&id))
        };
        take("tools")?;
        let started = take("started")?;
        let done = progress.get_mut("done")?.as_array_mut()?;
        if done.len() < MOST_RECORDS {
            let is_error = said("is_error").is_some();
            let status = if is_error { "error" } else { "ok" };
            let mut record = json!({"name": public_name(&name), "status": status});
            if let Some(started) = started {
                let seconds = (now - started.as_f64()?).max(0.0);
                let seconds: f64 = format!("{seconds:.3}").parse().ok()?;
                record
                    .as_object_mut()?
                    .insert("duration_s".to_owned(), seconds.into());
            }
            done.push(record);
        } else {
            let count = progress.get("omitted").and_then(Value::as_i64).unwrap_or(0);
            progress.insert("omitted".to_owned(), (count + 1).into());
        }
    }
    progress.insert("at".to_owned(), now.into());
    Some(progress)
}

/// A cut name ends with a check sum and has 64 characters.
#[expect(clippy::expect_used, reason = "the pattern is a constant")]
static CUT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("_[0-9a-f]{8}\n?$").expect("a correct pattern"));

/// The name of a tool without the name of its MCP server, because the server is a private setting of the member.
fn public_name(name: &str) -> String {
    let Some(rest) = name.strip_prefix("mcp__") else {
        return name.to_owned();
    };
    if name.chars().count() == 64 && CUT.is_match(name) {
        return "mcp__tool".to_owned();
    }
    let tool = rest.rsplit_once("__").map_or(rest, |(_, tool)| tool);
    format!("mcp__{tool}")
}

/// What is known about the tools of this run. The caller has the lock.
async fn progress_of(events: &Live<'_>, generation: &Value) -> Step<Option<Map<String, Value>>> {
    let progress: Option<Dict> = events.field("_progress").await?;
    let progress = progress.map(|progress| progress.0);
    Ok(progress.filter(|progress| progress.get("generation") == Some(generation)))
}

/// The period and the number of the last event. When the shared store dropped the events of this chat, a new period
/// begins, so that no number comes two times in one period. The caller has the lock.
async fn mark(events: &Live<'_>) -> Step<(Value, i64)> {
    let (epoch, sequence, key): (Value, i64, Value) =
        fields(events, &["epoch", "sequence", "_key"]).await?;
    if sequence == 0 || latest(events, &key).await? != 0 {
        return Ok((epoch, sequence));
    }
    let content = json!({"epoch": new_name(), "sequence": 0, "durable_sequence": 0});
    events.call::<()>("__dict__.update", [content]).await?;
    Ok((events.field("epoch").await?, 0))
}

async fn latest(events: &Live<'_>, key: &Value) -> Step<i64> {
    let latest = "tui_gateway.event_replay:latest_seq";
    events.function(latest, [key]).await
}

/// The place after the last event that changed something. When it is the same after a read of the database, the read
/// is still correct.
async fn fence(events: &Live<'_>) -> Step<Tuple<(Value, Value)>> {
    let read = fields(events, &["epoch", "durable_sequence"]);
    let items = events.hold("lock", read).await?;
    Ok(Tuple { items })
}

/// What came out of one read of the database.
enum Read<'a> {
    Fresh(Option<Live<'a>>),
    Old,
}

/// Calls `apply` with what was read, when nothing changed since then.
async fn apply_if_fresh<'a>(
    events: &Live<'a>,
    before: &Value,
    facts: Option<Live<'a>>,
    apply: &Live<'a>,
) -> Step<Read<'a>> {
    let work = async {
        let now: Value = events.call("durable_watermark", ()).await?;
        if now != *before {
            return Ok(Read::Old);
        }
        let done = apply.make("", [facts]).await?;
        if let Some(done) = &done
            && done.same(&events.other(RETRY)).await?
        {
            return Ok(Read::Old);
        }
        Ok(Read::Fresh(done))
    };
    events.hold("lock", work).await
}

/// Reads the database without the lock, and then works with the lock. An event in between makes the read old, so it
/// happens again.
async fn read_then_lock(call: &Call, reads: i64, in_thread: bool) -> Step<Option<Live<'_>>> {
    let events = Live::argument(call, "self");
    let (read, apply) = (Live::argument(call, "read"), Live::argument(call, "apply"));
    for _ in 0..reads {
        let before: Value = events.call("durable_watermark", ()).await?;
        let facts = if in_thread {
            events.made_by("asyncio:to_thread", [&read]).await?
        } else {
            read.make("", ()).await?
        };
        if let Read::Fresh(done) = apply_if_fresh(&events, &before, facts, &apply).await? {
            return Ok(done);
        }
    }
    let text = format!("{reads} reads overtaken by durable frames");
    Err(HermesError::new("gateway.session_events:Overtaken", text))
}

/// Gives an event a number and sends it to the clients. The answer says whether somebody got it. The caller has the
/// lock.
async fn publish(call: &Call, events: &Live<'_>) -> Step<bool> {
    let session: Value = call.get("session_id").unwrap_or_default();
    let kind: Value = call.get("event_type").unwrap_or_default();
    let given: Option<Dict> = call.get("execution").flatten();
    let (epoch, last) = mark(events).await?;
    let (run, key): (Dict, Value) = fields(events, &["execution", "_key"]).await?;
    let has_observers = events.is_on("observers").await?;
    let mut params = given.unwrap_or(run).0;
    let payload = Live::optional(call, "payload");
    let payload = if has_observers {
        made("copy:deepcopy", &[payload])
    } else {
        json!(payload)
    };
    for (name, value) in [
        ("type", kind.clone()),
        ("session_id", session.clone()),
        ("payload", payload),
        ("replay_epoch", epoch),
    ] {
        params.insert(name.to_owned(), value);
    }
    let dict = events.other("builtins:dict");
    let frame = dict.part_of("", [event(&json!(params))]).await?;
    let params = frame.part_of("__getitem__", ["params"]).await?;
    let stamp = events.other("tui_gateway.event_replay:_stamp_event");
    let mut line: Value = stamp
        .call_named("", [&frame], json!({"replay_key": key}))
        .await?;
    let number: i64 = params.call("__getitem__", ["seq"]).await?;
    let mut content = json!({"_public_id": session, "sequence": number});
    if number <= last {
        // Somebody dropped the events of this chat a moment ago.
        content["epoch"] = new_name();
        line = Value::Null;
    }
    if !PARTS_OF_TEXT.iter().any(|name| kind == *name) {
        content["durable_sequence"] = number.into();
    }
    events.call::<()>("__dict__.update", [content]).await?;
    if number <= last {
        let epoch: Value = events.field("epoch").await?;
        params.put("", "replay_epoch", epoch).await?;
    }
    let known = json!({"events": events, "session_id": session});
    let overflow = events.callback(OVERFLOW, known, &["transport"]).await?;
    let named = json!({"overflow": overflow, "encoded": line});
    let is_sent: Value = events.call_named("fanout.write", [&frame], named).await?;
    let mut is_sent = is_true(&is_sent);
    if has_observers {
        for observer in events.part("observers").await?.items().await? {
            if except(observer.call::<()>("", [&frame]).await)?.is_ok() {
                is_sent = true;
            } else {
                let session = shown(&session);
                tracing::warn!("Session event observer failed for {session}");
            }
        }
    }
    Ok(is_sent)
}

/// The events that a client missed.
struct Missed {
    epoch: Value,
    latest: i64,
    /// Some of the events are gone, so the client must read the whole chat again.
    is_broken: bool,
    events: Vec<Map<String, Value>>,
}

impl Missed {
    fn for_client(self) -> Value {
        json!({
            "events": self.events, "latest_seq": self.latest, "last_sequence": self.latest,
            "epoch": self.epoch, "replay_epoch": self.epoch,
            "truncated": self.is_broken, "snapshot_required": self.is_broken,
            "count": self.events.len(),
        })
    }
}

/// The caller has the lock.
async fn since(events: &Live<'_>, epoch: &Value, sequence: i64) -> Step<Missed> {
    let (current, last) = mark(events).await?;
    let (key, public): (Value, Value) = fields(events, &["_key", "_public_id"]).await?;
    let known = (&key, sequence);
    let find = "tui_gateway.event_replay:events_since";
    let frames: Items<Dict> = events.function(find, known).await?;
    let is_cut = "tui_gateway.event_replay:is_truncated";
    let is_broken = *epoch != current
        || sequence > last
        || events.function(is_cut, known).await?
        || latest(events, &key).await? != last;
    let mut kept = Vec::new();
    if !is_broken {
        for Dict(mut frame) in frames.0 {
            if frame.get("session_id") != Some(&public) {
                frame.insert("session_id".to_owned(), public.clone());
            }
            kept.push(frame);
        }
    }
    Ok(Missed {
        epoch: current,
        latest: last,
        is_broken,
        events: kept,
    })
}
