//! The last events of each chat, for a client whose connection broke. Each event has a number. A client that comes back
//! says the last number that it saw, and gets the later ones. A chat keeps a limited number of events, so for a longer
//! break the client must read the chat again.
//!
//! The lists stay in Python, because the original functions that Python still runs use the same ones.

use serde_json::{Map, Value, json};

use super::module;
use crate::{
    busy::{NONE, made},
    commands::step::Step,
    python::json_compact_line,
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Bytes, Plain, Tuple, dumped},
    },
};

const HOME: &str = "tui_gateway.event_replay";
const LOCK: &str = "_replay_lock";

pub(super) const RULES: &[Rule] = &[
    plain!(
        "tui_gateway.event_replay:replay_epoch",
        &[":_REPLAY_EPOCH"],
        |call| call.need::<Value>(":_REPLAY_EPOCH")?
    ),
    plain!(
        "tui_gateway.event_replay:_thaw_params",
        &[],
        |call, payload: Bytes, seq: i64| thaw(&payload.0, seq)?
    ),
    flow!("tui_gateway.event_replay:_stamp_event", |call| async {
        stamp(&Live::argument(call, "obj"), call.get("obj")).await
    }),
    flow!(
        "tui_gateway.event_replay:_record_event",
        |call, payload: Bytes| async {
            let params = Live::argument(call, "params");
            record(&params.given("sid"), &params, &payload)
                .await
                .map(drop)
        }
    ),
    flow!("tui_gateway.event_replay:_drop_ring_locked", |call| async {
        let sid = Live::argument(call, "sid");
        Ring::of(&sid).await?.drop(&sid).await
    }),
    flow!("tui_gateway.event_replay:forget_session", |call| async {
        let sid = Live::argument(call, "sid");
        if !sid.is_true().await? {
            return Ok(());
        }
        let ring = Ring::of(&sid).await?;
        let forget = async {
            ring.0
                .call::<Value>("_replay_forgotten.add", [&sid])
                .await?;
            ring.drop(&sid).await
        };
        ring.0.hold(LOCK, forget).await
    }),
    flow!("tui_gateway.event_replay:_purge_key_locked", |call| async {
        let key = Live::argument(call, "key");
        Ring::of(&key).await?.purge(&key).await
    }),
    flow!(
        "tui_gateway.event_replay:_drain_released_locked",
        |call| async {
            let any = Live::name(call, "builtins:len");
            Ring::of(&any).await?.drain().await
        }
    ),
    flow!(
        "tui_gateway.event_replay:release_key",
        |call, blocking: bool| async {
            let key = Live::argument(call, "key");
            if !key.is_true().await? {
                return Ok(());
            }
            let ring = Ring::of(&key).await?;
            ring.0
                .call::<Value>("_released_keys.append", [&key])
                .await?;
            let named = json!({"blocking": blocking});
            let take = "_replay_lock.acquire";
            if ring.0.call_named(take, NONE, named).await? {
                let done = ring.drain().await;
                ring.0.call::<Value>("_replay_lock.release", NONE).await?;
                done?;
            }
            Ok(())
        }
    ),
    flow!(
        "tui_gateway.event_replay:events_since",
        |call, last_seen: i64| async {
            let sid = Live::argument(call, "sid");
            let ring = Ring::of(&sid).await?;
            let find = ring.0.make("_replay_buffers.get", [&sid]);
            let kept: Vec<Tuple<(i64, Bytes, i64)>> = ring
                .0
                .hold(LOCK, async {
                    match find.await? {
                        Some(kept) => kept.function("builtins:list", [&kept]).await,
                        None => Ok(Vec::new()),
                    }
                })
                .await?;
            let kept = kept.into_iter().map(|event| event.items);
            let missed = kept.filter(|(number, ..)| *number > last_seen);
            let events = missed.map(|(number, event, _)| thaw(&event.0, number));
            events.collect::<Option<Vec<_>>>().ok_or_else(for_python)
        }
    ),
    flow!(
        "tui_gateway.event_replay:is_truncated",
        |call, last_seen: i64| async {
            let cut: i64 =
                number_of(&Live::argument(call, "sid"), "_replay_evicted_through").await?;
            Ok(last_seen < cut)
        }
    ),
    flow!("tui_gateway.event_replay:latest_seq", |call| async {
        number_of(&Live::argument(call, "sid"), "_replay_next_seq").await
    }),
    flow!("tui_gateway.event_replay:replay_stats", |call| async {
        let ring = Ring::of(&Live::name(call, "builtins:len")).await?;
        ring.0.hold(LOCK, ring.numbers()).await
    }),
];

/// A number of a chat. It is 0 for a chat that nobody knows.
async fn number_of(sid: &Live<'_>, numbers: &str) -> Step<i64> {
    let ring = Ring::of(sid).await?;
    let find = format!("{numbers}.get");
    ring.0.hold(LOCK, ring.0.call(&find, (sid, 0))).await
}

/// The event as the client gets it.
fn thaw(event: &[u8], number: i64) -> Option<Plain> {
    let mut event: Map<String, Value> = serde_json::from_slice(event).ok()?;
    event.insert("seq".to_owned(), number.into());
    Some(Plain(Value::Object(event)))
}

/// Gives an event its number and keeps it. The result is the line for the client, if the message has only the usual
/// parts. A message that is no event of a chat gets no number.
async fn stamp(frame: &Live<'_>, content: Option<Value>) -> Step<Option<String>> {
    let Some(content) = content else {
        return Err(for_python());
    };
    let (method, params) = (content.get("method"), content.get("params"));
    let (Some("event"), Some(Value::Object(params))) = (method.and_then(Value::as_str), params)
    else {
        return Ok(None);
    };
    let key = frame.given_or_none("replay_key");
    let live = frame.part_of("__getitem__", ["params"]).await?;
    let key = match key {
        Some(key) if key.is_true().await? => key,
        _ => match live.make("get", ["session_id"]).await? {
            Some(session) if session.is_true().await? => session,
            // An event for all chats. The client can ask for it again.
            _ => return Ok(None),
        },
    };
    let mut params = params.clone();
    params.shift_remove("seq");
    // Only an event becomes a text here. The writer of any other message has its own answer for a value that is no JSON.
    let params = dumped(params.into())?;
    let event = json_compact_line(&params).map_err(|_| for_python())?;
    let text = String::from_utf8_lossy(&event).into_owned();
    live.call::<Value>("pop", ("seq", ())).await?;
    let number = record(&key, &live, &Bytes(event)).await?;
    let is_usual = content
        .as_object()
        .is_some_and(|content| content.len() == 3)
        && content.get("jsonrpc").and_then(Value::as_str) == Some("2.0");
    let start = text.strip_suffix('}').filter(|_| is_usual);
    Ok(start.map(|start| {
        format!(r#"{{"jsonrpc":"2.0","method":"event","params":{start},"seq":{number}}}}}"#)
    }))
}

/// Gives an event the next number of its chat and keeps it. The oldest events go when there are too many.
async fn record(key: &Live<'_>, params: &Live<'_>, event: &Bytes) -> Step<i64> {
    let ring = Ring::of(key).await?;
    let work = async {
        ring.drain().await?;
        let number = 1 + ring.number(NUMBERS, key).await?;
        ring.0.put(NUMBERS, key, number).await?;
        params.put("", "seq", number).await?;
        if ring.0.call("_replay_forgotten.__contains__", [key]).await? {
            ring.0.put(GONE, key, number).await?;
            return Ok(number);
        }
        let kept = ring.kept(key).await?;
        let size = i64::try_from(event.0.len()).unwrap_or(i64::MAX);
        let (of_chat, of_all) = (
            ring.limit("BUFFER_BYTES_MAX").await?,
            ring.limit("PROCESS_BYTES_MAX").await?,
        );
        if size > of_chat || size > of_all {
            ring.0.put(GONE, key, number).await?;
            return Ok(number);
        }
        let items = (number, event, size);
        kept.call::<()>("append", [Tuple { items }]).await?;
        ring.grow(key, size).await?;
        let most = ring.limit("BUFFER_MAX").await?;
        while kept.call::<i64>("__len__", NONE).await? > most
            || ring.number(BYTES, key).await? > of_chat
        {
            ring.forget_oldest(key, &kept).await?;
        }
        while ring.0.field::<i64>(TOTAL).await? > of_all && ring.forget_any().await? {}
        Ok(number)
    };
    ring.0.hold(LOCK, work).await
}

/// The last number of each chat.
const NUMBERS: &str = "_replay_next_seq";
/// The last event of each chat that is gone.
const GONE: &str = "_replay_evicted_through";
/// The size of the events that each chat keeps, and of all of them.
const BYTES: &str = "_replay_buffer_bytes";
const TOTAL: &str = "_replay_total_bytes";
/// The events of each chat.
const EVENTS: &str = "_replay_buffers";

/// The module with the events of all chats. All of these functions need its lock.
struct Ring<'a>(Live<'a>);

impl<'a> Ring<'a> {
    async fn of(any: &Live<'a>) -> Step<Self> {
        module(any, HOME).await.map(Self)
    }

    async fn limit(&self, name: &str) -> Step<i64> {
        self.0.field(&format!("_REPLAY_{name}")).await
    }

    async fn number(&self, numbers: &str, key: &Live<'_>) -> Step<i64> {
        self.0.call(&format!("{numbers}.get"), (key, 0)).await
    }

    /// The events of this chat. A new chat takes the place of the oldest one when there are too many.
    async fn kept(&self, key: &Live<'a>) -> Step<Live<'a>> {
        if let Some(kept) = self.0.make("_replay_buffers.get", [key]).await? {
            return Ok(kept);
        }
        let kept = self.0.other("collections:deque").part_of("", NONE).await?;
        self.0.put(EVENTS, key, &kept).await?;
        self.0.put(BYTES, key, 0).await?;
        let most = self.limit("SESSIONS_MAX").await?;
        while self.0.call::<i64>("_replay_buffers.__len__", NONE).await? > most {
            let chats = self.0.part("_replay_buffers").await?;
            let first = made("builtins:iter", &[&chats]);
            let oldest = chats.other("builtins:next").part_of("", [first]).await?;
            self.drop(&oldest).await?;
        }
        Ok(kept)
    }

    async fn grow(&self, key: &Live<'_>, size: i64) -> Step<()> {
        let now = size + self.number(BYTES, key).await?;
        self.0.put(BYTES, key, now).await?;
        let total = size + self.0.field::<i64>(TOTAL).await?;
        self.0.set(TOTAL, total).await
    }

    async fn forget_oldest(&self, key: &Live<'_>, kept: &Live<'_>) -> Step<()> {
        let oldest: Tuple<(i64, Value, i64)> = kept.call("popleft", NONE).await?;
        let (number, _, size) = oldest.items;
        self.grow(key, -size).await?;
        self.gone(key, number).await
    }

    /// The oldest event of the first chat that has one.
    async fn forget_any(&self) -> Step<bool> {
        let chats: Live<'_> = self.0.part(EVENTS).await?;
        let pairs = made("operator:methodcaller", &["items"]);
        let pairs = made("operator:call", &(pairs, &chats));
        let pairs = chats.other("builtins:list").part_of("", [pairs]).await?;
        for index in 0..pairs.length().await? {
            let Some(pair) = pairs.item(index).await? else {
                continue;
            };
            let (key, kept) = (pair.item(0).await?, pair.item(1).await?);
            if let (Some(key), Some(kept)) = (key, kept)
                && kept.is_true().await?
            {
                self.forget_oldest(&key, &kept).await?;
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The events of this chat to this number are gone.
    async fn gone(&self, key: &Live<'_>, number: i64) -> Step<()> {
        let number = number.max(self.number(GONE, key).await?);
        self.0.put(GONE, key, number).await
    }

    /// Takes the events of a chat away. Their size goes from the size of all.
    async fn take(&self, key: &Live<'_>) -> Step<bool> {
        let kept = self.0.make("_replay_buffers.pop", (key, ())).await?;
        if kept.is_none() {
            return Ok(false);
        }
        let size: i64 = self.0.call("_replay_buffer_bytes.pop", (key, 0)).await?;
        let total: i64 = self.0.field(TOTAL).await?;
        self.0.set(TOTAL, total - size).await?;
        Ok(true)
    }

    /// Takes the events of a chat away and keeps its numbers. A client can still have a high number, and with a new
    /// start at 1 it would not see that events are missing.
    async fn drop(&self, key: &Live<'_>) -> Step<()> {
        if self.take(key).await? {
            let last = self.number(NUMBERS, key).await?;
            self.gone(key, last).await?;
        }
        Ok(())
    }

    /// Takes everything of a chat away.
    async fn purge(&self, key: &Live<'_>) -> Step<()> {
        self.take(key).await?;
        for numbers in [GONE, NUMBERS] {
            let pop = format!("{numbers}.pop");
            self.0.call::<Value>(&pop, (key, ())).await?;
        }
        self.0
            .call::<Value>("_replay_forgotten.discard", [key])
            .await
            .map(drop)
    }

    /// Does [`Self::purge`] for the chats that ended while another thread had the lock.
    async fn drain(&self) -> Step<()> {
        while self.0.part("_released_keys").await?.is_true().await? {
            let key = self.0.part_of("_released_keys.pop", NONE).await?;
            self.purge(&key).await?;
        }
        Ok(())
    }

    async fn numbers(&self) -> Step<Value> {
        self.drain().await?;
        let kept = made("operator:methodcaller", &["values"]);
        let kept = made("operator:call", &(kept, self.0.part(EVENTS).await?));
        let count = self.0.other("builtins:len");
        let kept = made("builtins:map", &(count, kept));
        let of_chats: Vec<i64> = self.0.function("builtins:list", [kept]).await?;
        Ok(json!({
            "sessions": of_chats.len(),
            "events": of_chats.iter().sum::<i64>(),
            "bytes": self.0.field::<Value>(TOTAL).await?,
            "max_per_session": self.limit("BUFFER_MAX").await?,
            "max_bytes_per_session": self.limit("BUFFER_BYTES_MAX").await?,
            "max_bytes_process": self.limit("PROCESS_BYTES_MAX").await?,
        }))
    }
}
