//! Answers that come in parts (server-sent events), and what the agent sends while it works.

use std::time::Duration;

use serde::{Deserialize, Serialize, Serializer, de::IgnoredAny};
use serde_json::{
    Value, json,
    value::{RawValue, to_raw_value},
};
use tokio::time::Instant;

use super::database::without_tuples;
use crate::gateway::{
    profiles::http::{Halt, Made, ask, finish, or_python, tell},
    python::{json_dumps, strip, write_json_line},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Bytes, Object, Tuple},
    },
    text::WireText,
};

pub(super) const PAUSE: &str =
    "gateway.platforms.api_server:CHAT_COMPLETIONS_SSE_KEEPALIVE_SECONDS";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[Rule::flow(
    "gateway.platforms.api_server_openai_routes:OpenAICompatRoutesMixin._prepare_sse_response",
    &[],
    |call| Box::pin(async move { finish(open(&call).await) }),
)];

/// Starts an answer with events. The headers go out first, so all of them must be there now.
async fn open(call: &Call) -> Result<Answer, Halt> {
    let request = Object::argument("request");
    let headers: Value = tell(call, "self", "_sse_headers", json!([request])).await?;
    let Value::Object(mut headers) = headers else {
        return Err(Halt::ForPython);
    };
    for (name, value) in [
        ("X-Hermes-Session-Id", "session_id"),
        ("X-Hermes-Session-Key", "gateway_session_key"),
    ] {
        let value: Option<String> = or_python(call.get(value))?;
        if let Some(value) = value.filter(|value| !value.is_empty()) {
            headers.insert(name.to_owned(), value.into());
        }
    }
    let answer = Live::name(call, "aiohttp.web:StreamResponse");
    let named = json!({"status": 200, "headers": headers});
    let answer = or_python(answer.make_named("", json!([]), named).await?)?;
    let request = json!([Object::argument("request")]);
    answer.call::<Value>("prepare", request).await?;
    Ok(json!(answer).into())
}

/// One event. An empty name is the usual kind. `is_ascii` writes other letters as escapes.
pub(super) fn frame(name: &str, data: &impl Serialize, is_ascii: bool) -> Option<Vec<u8>> {
    let mut frame = Vec::new();
    if !name.is_empty() {
        frame.extend(format!("event: {name}\n").into_bytes());
    }
    frame.extend(b"data: ");
    if is_ascii {
        frame.extend(json_dumps(data).ok()?.into_bytes());
    } else {
        write_json_line(&mut frame, data).ok()?;
    }
    frame.extend(b"\n\n");
    Some(frame)
}

/// The open connection to a client that reads events.
pub(super) struct Events<'a> {
    response: Live<'a>,
    is_ascii: bool,
}

impl<'a> Events<'a> {
    pub(super) async fn open(
        call: &'a Call,
        session: &Value,
        key: &Value,
        is_ascii: bool,
    ) -> Result<Self, HermesError> {
        let own = Live::argument(call, "self");
        let args = json!([Object::argument("request"), session, key]);
        let response = own
            .make("_prepare_sse_response", args)
            .await?
            .ok_or_else(|| HermesError::new("builtins:TypeError", "there is no answer"))?;
        Ok(Self { response, is_ascii })
    }

    pub(super) fn response(&self) -> &Live<'a> {
        &self.response
    }

    pub(super) async fn write(&self, bytes: Vec<u8>) -> Result<(), HermesError> {
        let bytes = json!([Bytes(bytes)]);
        self.response.call::<Value>("write", bytes).await?;
        Ok(())
    }

    pub(super) async fn send(&self, name: &str, data: &impl Serialize) -> Result<(), HermesError> {
        let frame = frame(name, data, self.is_ascii);
        let wrong = || HermesError::new("builtins:TypeError", "an event is no JSON");
        self.write(frame.ok_or_else(wrong)?).await
    }

    /// A proxy closes a connection that says nothing for some time.
    pub(super) async fn keep_alive(&self) -> Result<(), HermesError> {
        self.write(b": keepalive\n\n".to_vec()).await
    }
}

/// A text as the agent sent it. A letter can come in two halves.
pub(super) struct Exact<'a>(pub(super) &'a WireText);

impl Serialize for Exact<'_> {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        self.0.serialize_exactly(to)
    }
}

/// Something that the agent sent.
#[derive(Debug)]
pub(super) enum Part {
    Text(WireText),
    Named(String, Named),
}

/// Something with a name, as Python wrote it.
#[derive(Debug)]
pub(super) struct Named(Box<RawValue>);

impl Named {
    pub(super) fn of(value: Box<RawValue>) -> Self {
        Self(value)
    }

    pub(super) fn value(&self) -> Result<Value, HermesError> {
        plain(&self.0)
    }

    /// The first arguments of a function that the agent called.
    pub(super) fn arguments<const N: usize>(&self) -> Result<[Value; N], HermesError> {
        type All = Tuple<(Tuple<Vec<Box<RawValue>>>, IgnoredAny)>;
        let wrong = || HermesError::new("builtins:TypeError", "the agent gave other arguments");
        let all: All = serde_json::from_str(self.0.get()).map_err(|_| wrong())?;
        let first = all.items.0.items.first_chunk::<N>().ok_or_else(wrong)?;
        let mut values = [const { Value::Null }; N];
        for (value, given) in values.iter_mut().zip(first) {
            *value = plain(given)?;
        }
        Ok(values)
    }

    /// The text that the agent says between two tools. There is none if the client has it already.
    pub(super) fn comment(&self) -> Option<String> {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct Flags {
            already_streamed: bool,
        }
        type All = Tuple<(Tuple<(Value,)>, Flags)>;
        let all: All = serde_json::from_str(self.0.get()).ok()?;
        let (Tuple { items: (text,) }, flags) = all.items;
        let text = text.as_str().filter(|text| !strip(text).is_empty())?;
        (!flags.already_streamed).then(|| text.to_owned())
    }
}

/// The value as JSON has it.
fn plain(json: &RawValue) -> Result<Value, HermesError> {
    let value = serde_json::from_str(json.get())
        .ok()
        .and_then(without_tuples);
    value.ok_or_else(|| HermesError::new("builtins:TypeError", "a value is no JSON"))
}

/// A function for the agent. It puts its arguments into the queue.
pub(super) fn callback(queue: &Live<'_>, name: &str) -> Value {
    json!(Made::by(
        "ferrmes_rules:Callback",
        json!([queue, name]),
        json!({})
    ))
}

/// The queue in which the agent puts the parts of its answer.
pub(super) struct Parts<'a> {
    call: &'a Call,
    events: &'a Events<'a>,
    queue: Live<'a>,
    /// The work of the agent.
    task: Live<'a>,
    /// The longest time in which the client hears nothing.
    pause: Duration,
    last: Instant,
    is_over: bool,
}

impl<'a> Parts<'a> {
    pub(super) fn new(
        call: &'a Call,
        events: &'a Events<'a>,
        [queue, task]: [Live<'a>; 2],
    ) -> Option<Self> {
        Some(Self {
            call,
            events,
            queue,
            task,
            pause: Duration::try_from_secs_f64(call.need(PAUSE)?).ok()?,
            last: Instant::now(),
            is_over: false,
        })
    }

    /// The next part. `None` is the end of the turn.
    /// `gateway.platforms.api_server_openai_routes:_iter_stream_items` of Hermes.
    pub(super) async fn next(&mut self) -> Result<Option<Part>, HermesError> {
        const TICK: f64 = 0.5;
        loop {
            let item = if self.is_over {
                let get = json!([]);
                match self.queue.call("get_nowait", get).await {
                    Err(error) if error.is("asyncio.queues:QueueEmpty") => return Ok(None),
                    item => item?,
                }
            } else {
                let get = Made::by("operator:methodcaller", ["get"], json!({}));
                let get = Made::by("operator:call", json!([get, self.queue]), json!({}));
                match ask::<Box<RawValue>>(self.call, "asyncio:wait_for", json!([get, TICK])).await
                {
                    Err(error) if error.is("builtins:TimeoutError") => {
                        // The agent can end without a last word.
                        self.is_over = self.task.call("done", json!([])).await?;
                        if self.last.elapsed() >= self.pause {
                            self.events.keep_alive().await?;
                            self.last = Instant::now();
                        }
                        continue;
                    }
                    item => item?,
                }
            };
            self.last = Instant::now();
            match read(item.get()) {
                Item::End => return Ok(None),
                Item::Part(part) => return Ok(Some(part)),
                Item::Unknown => {}
            }
        }
    }
}

enum Item {
    End,
    Part(Part),
    Unknown,
}

fn read(json: &str) -> Item {
    if json == "null" {
        return Item::End;
    }
    if let Ok(text) = serde_json::from_str(json) {
        return Item::Part(Part::Text(text));
    }
    let clean = without_halves(json);
    let two = serde_json::from_str::<Tuple<(String, Box<RawValue>)>>(&clean);
    if let Ok(Tuple {
        items: (name, value),
    }) = two
    {
        return Item::Part(Part::Named(name, Named(value)));
    }
    let three = serde_json::from_str::<Tuple<(String, Box<RawValue>, Box<RawValue>)>>(&clean);
    let arguments = three.and_then(
        |Tuple {
             items: (name, args, named),
         }| {
            let items = (args, named);
            Ok((name, to_raw_value(&Tuple { items })?))
        },
    );
    arguments.map_or(Item::Unknown, |(name, value)| {
        Item::Part(Part::Named(name, Named(value)))
    })
}

/// The JSON text with U+FFFD in place of each half of a surrogate pair, because no text of Rust can hold a half.
pub(super) fn without_halves(json: &str) -> String {
    let unit = |text: &str| {
        let digits = text.strip_prefix("\\u")?.get(..4)?;
        u16::from_str_radix(digits, 16).ok()
    };
    let mut clean = String::with_capacity(json.len());
    let mut rest = json;
    while let Some(place) = rest.find('\\') {
        clean.push_str(&rest[..place]);
        rest = &rest[place..];
        let length = match unit(rest) {
            None => rest.chars().take(2).map(char::len_utf8).sum(),
            Some(0xD800..=0xDBFF) => match rest.get(6..).and_then(unit) {
                Some(0xDC00..=0xDFFF) => 12,
                _ => 0,
            },
            Some(0xDC00..=0xDFFF) => 0,
            Some(_) => 6,
        };
        if length == 0 {
            clean.push(char::REPLACEMENT_CHARACTER);
            rest = &rest[6..];
        } else {
            clean.push_str(&rest[..length]);
            rest = &rest[length..];
        }
    }
    clean + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_a_letter_is_replaced_and_a_whole_one_stays() {
        assert_eq!(
            without_halves(r#""a\ud83d\ude00\n""#),
            r#""a\ud83d\ude00\n""#
        );
        assert_eq!(without_halves(r#""a\ud83d b""#), "\"a\u{fffd} b\"");
        assert_eq!(
            without_halves(r#""\ude00\ud83d\\""#),
            "\"\u{fffd}\u{fffd}\\\\\""
        );
        assert_eq!(without_halves(r#""\\ud83d é""#), r#""\\ud83d é""#);
    }

    #[test]
    fn a_text_between_two_tools_goes_out_one_time() {
        let comment = |text: &str, named: &str| {
            let json = format!(r#"{{"$tuple": [{{"$tuple": [{text}]}}, {named}]}}"#);
            Named(RawValue::from_string(json).unwrap()).comment()
        };
        assert_eq!(comment(r#""I look""#, "{}").as_deref(), Some("I look"));
        let fresh = r#"{"already_streamed": false}"#;
        assert_eq!(comment(r#""I look""#, fresh).as_deref(), Some("I look"));
        let sent = r#"{"already_streamed": true}"#;
        assert_eq!(comment(r#""I look""#, sent), None);
        assert_eq!(comment(r#"" \n""#, "{}"), None);
        assert_eq!(comment("null", "{}"), None);
    }

    #[test]
    fn the_agent_sends_texts_and_named_things() {
        assert!(matches!(read("null"), Item::End));
        assert!(matches!(read("\"a\""), Item::Part(Part::Text(text)) if text.readable() == "a"));
        let named = r#"{"$tuple": ["__status__", {"text": "a\ud83d"}]}"#;
        let Item::Part(Part::Named(name, value)) = read(named) else {
            panic!("it has a name");
        };
        assert_eq!(name, "__status__");
        assert_eq!(value.value().unwrap(), json!({"text": "a\u{fffd}"}));
        assert!(matches!(read("[1]"), Item::Unknown));
    }

    #[test]
    fn a_function_of_the_agent_gives_its_first_arguments() {
        let ended =
            r#"{"$tuple": ["ends", {"$tuple": ["c1", {"a": {"$tuple": [1]}}, {"$ref": 7}]}, {}]}"#;
        let Item::Part(Part::Named(name, value)) = read(ended) else {
            panic!("it has a name");
        };
        assert_eq!(name, "ends");
        // An object of Python does no harm when nobody reads it.
        assert_eq!(value.arguments().unwrap(), [json!("c1"), json!({"a": [1]})]);
        assert!(value.arguments::<3>().is_err());
    }

    #[test]
    fn an_event_can_have_a_name() {
        let event = |name, is_ascii| {
            String::from_utf8(frame(name, &json!({"a": "é"}), is_ascii).unwrap()).unwrap()
        };
        assert_eq!(event("", true), "data: {\"a\": \"\\u00e9\"}\n\n");
        assert_eq!(event("x", false), "event: x\ndata: {\"a\": \"é\"}\n\n");
    }
}
