//! The place of a piece of text in the answer of a turn. A client can get the same piece twice, for example after a break
//! of its connection. With the place it does not show the piece again.
//!
//! The place counts the units of UTF-16, because the programs of the clients are in JavaScript.

use serde_json::{Map, Value, json};

use crate::gateway::{
    busy::made,
    rules::{
        Answer, Call, Rule,
        live::Live,
        macros::{flow, plain},
    },
};

pub(super) const RULES: &[Rule] = &[
    plain!(
        "tui_gateway.stream_segments:_utf16_len",
        &[],
        |call, text: String| length(&text)
    ),
    Rule::plain(
        "tui_gateway.stream_segments:TurnSegments.__init__",
        &[],
        |_| {
            let name = made("uuid:uuid4", &json!([]));
            let name = made("builtins:getattr", &(name, "hex"));
            let answer = Answer::from(Value::Null).changes("self.turn_id", name);
            Some(answer.changes("self.segment", 0).changes("self.offset", 0))
        },
    ),
    plain!(
        "tui_gateway.stream_segments:TurnSegments.start",
        &["turn_id"],
        |call| json!({"turn_id": call.need::<Value>("turn_id")?})
    ),
    Rule::plain(
        "tui_gateway.stream_segments:TurnSegments.delta",
        &["turn_id", "segment", "offset"],
        |call| {
            let place = Place::of(call, "")?;
            let text: Value = call.get("text")?;
            let answer = Answer::of(&place.stamp())?;
            Some(match text.as_str() {
                Some(text) => answer.changes("self.offset", place.offset + length(text)),
                None if text.is_object() => return None,
                None => answer,
            })
        },
    ),
    Rule::plain(
        "tui_gateway.stream_segments:TurnSegments.seal",
        &["turn_id", "segment", "offset"],
        |call| {
            let place = Place::of(call, "")?;
            let answer = Answer::of(&place.seal())?;
            Some(place.next(answer, "self"))
        },
    ),
    Rule::plain(
        "tui_gateway.stream_segments:stamp_reply_frame",
        &[".segments.turn_id", ".segments.segment", ".segments.offset"],
        stamp,
    ),
    flow!(
        "tui_gateway.stream_segments:stamp_session_frame",
        |call| async {
            let payload = Live::optional(call, "payload");
            let Some(session) = Live::optional(call, "session") else {
                return Ok(payload);
            };
            let Some(segments) = session.make("get", ["_turn_segments"]).await? else {
                return Ok(payload);
            };
            let stamp = session.other("tui_gateway.stream_segments:stamp_reply_frame");
            stamp
                .make("", (segments, session.given("event"), payload))
                .await
        }
    )
    .keeps(&["session", "payload"]),
];

/// The number of the units of UTF-16.
fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Where the next piece of text of a turn goes.
struct Place {
    turn: Value,
    /// The number of the finished parts before it.
    segment: i64,
    /// The length of the text before it in the same part.
    offset: usize,
}

impl Place {
    fn of(call: &Call, owner: &str) -> Option<Self> {
        Some(Self {
            turn: call.need(&format!("{owner}turn_id"))?,
            segment: call.need(&format!("{owner}segment"))?,
            offset: call.need(&format!("{owner}offset"))?,
        })
    }

    fn stamp(&self) -> Value {
        json!({"turn_id": self.turn, "segment": self.segment, "offset": self.offset})
    }

    fn seal(&self) -> Value {
        json!({"turn_id": self.turn, "segment": self.segment})
    }

    /// Begins the next part.
    fn next(&self, answer: Answer, owner: &str) -> Answer {
        answer
            .changes(&format!("{owner}.segment"), self.segment + 1)
            .changes(&format!("{owner}.offset"), 0)
    }
}

fn stamp(call: &Call) -> Option<Answer> {
    let same = || Answer::of(&Live::optional(call, "payload"));
    if call.get::<Value>("segments")?.is_null() {
        return same();
    }
    let event: String = call.get("event")?;
    let payload: Option<Map<String, Value>> = call.get("payload")?;
    let place = Place::of(call, ".segments.")?;
    let with = |payload: Map<String, Value>, stamp: Value| {
        let stamp = stamp.as_object().cloned().unwrap_or_default();
        Answer::of(&payload.into_iter().chain(stamp).collect::<Map<_, _>>())
    };
    match (event.as_str(), payload) {
        ("message.start", payload) => {
            with(payload.unwrap_or_default(), json!({"turn_id": place.turn}))
        }
        ("message.interim", Some(payload)) => {
            Some(place.next(with(payload, place.seal())?, "segments"))
        }
        ("message.delta", Some(payload)) => {
            let text = payload.get("text").and_then(Value::as_str).map(length);
            let Some(text) = text else {
                return same();
            };
            let answer = with(payload, place.stamp())?;
            Some(answer.changes("segments.offset", place.offset + text))
        }
        _ => same(),
    }
}
