//! The events of a run, for a client that watches it.

use std::{collections::HashMap, time::Duration};

use serde_json::{Value, json, value::RawValue};
use tokio::time::{sleep, timeout};

use super::{
    database::without_tuples,
    events::{PAUSE, frame},
    requests::HEADERS,
    run_control::{PLACE, allowed, not_found},
};
use crate::gateway::{
    profiles::{
        headers::Headers,
        http::{Halt, ask, finish, or_python},
    },
    python::{integer, json_dumps},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Bytes, Object, Tuple},
    },
};

const QUERY: &str = ".request.query";
const LONGEST_WRITE: &str = ":_RUN_STREAM_WRITE_TIMEOUT";
const CANCELLED: &str = "asyncio.exceptions:CancelledError";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[Rule::flow(
    "gateway.platforms.api_server_runs:_handle_run_events",
    &[PLACE, HEADERS, QUERY, PAUSE, LONGEST_WRITE],
    |call| Box::pin(async move { finish(watch(&call).await) }),
)
.with_end()];

/// An event with its number. `null` is the end of the run.
type Numbered = Tuple<(i64, Box<RawValue>)>;

/// The number of the last event that the client has already. The first event has the number 0.
struct Start {
    /// The client sent a number, also a wrong one.
    is_given: bool,
    last: i64,
}

impl Start {
    fn of(headers: &Headers, query: &HashMap<String, String>) -> Option<Self> {
        let header = headers.filled("Last-Event-ID").map(|last| last.text());
        let given = match header {
            Some(header) => Some(header?),
            None => query.get("last_seq").map(String::as_str),
        };
        let last = given.and_then(integer);
        Some(Self {
            is_given: given.is_some(),
            last: last.unwrap_or(-1).max(-1),
        })
    }
}

/// The connection of one client.
struct Client<'a> {
    response: Live<'a>,
    /// A client that takes longer for one event is gone.
    longest: Duration,
}

impl Client<'_> {
    async fn write(&self, bytes: Vec<u8>) -> Result<(), HermesError> {
        let write = self
            .response
            .call::<Value>("write", json!([Bytes(bytes)]), json!({}));
        let slow = |_| Err(HermesError::new("builtins:TimeoutError", ""));
        let written = timeout(self.longest, write).await.unwrap_or_else(slow);
        if let Err(error) = &written
            && error.is("builtins:TimeoutError")
        {
            let close = self
                .response
                .call::<Value>("force_close", json!([]), json!({}));
            if close.await.is_err() {
                tracing::debug!("a slow connection did not close");
            }
        }
        written.map(drop)
    }

    async fn send(&self, number: i64, event: &RawValue) -> Result<(), HermesError> {
        let wrong = || HermesError::new("builtins:TypeError", "an event is no JSON");
        let event = numbered(event.get(), number).ok_or_else(wrong)?;
        let frame = format!("id: {number}\ndata: {event}\n\n");
        self.write(frame.into_bytes()).await
    }

    async fn close(&self) -> Result<(), HermesError> {
        self.write(b": stream closed\n\n".to_vec()).await
    }
}

/// The JSON of an event with its number, as Python writes it.
fn numbered(event: &str, number: i64) -> Option<String> {
    let event = match with_spaces(event) {
        Some(event) => event,
        // It has something in it that JSON does not know, such as a tuple.
        None => json_dumps(&without_tuples(serde_json::from_str(event).ok()?)?).ok()?,
    };
    let start = event.strip_suffix('}')?;
    let comma = if start == "{" { "" } else { ", " };
    Some(format!("{start}{comma}\"seq\": {number}}}"))
}

/// The same JSON with the spaces that Python writes. So a letter in two halves and each number stay as they are. The
/// values with a `$` name are no JSON of the event, and then there is no text.
fn with_spaces(json: &str) -> Option<String> {
    let mut text = String::with_capacity(json.len() + json.len() / 8);
    let (mut is_text, mut is_escape) = (false, false);
    for (place, letter) in json.char_indices() {
        if is_text {
            is_text = letter != '"' || is_escape;
            is_escape = letter == '\\' && !is_escape;
        } else {
            match letter {
                '"' => is_text = true,
                '{' if json[place..].starts_with("{\"$") => return None,
                ' ' => continue,
                _ => {}
            }
        }
        text.push(letter);
        if !is_text && matches!(letter, ',' | ':') {
            text.push(' ');
        }
    }
    Some(text)
}

async fn watch(call: &Call) -> Result<Value, Halt> {
    let id = allowed(call, Some("status")).await?;
    let own = Live::argument(call, "self");
    // A client can be a little faster than the start of the run.
    let mut events = None;
    for _ in 0..20 {
        events = own.make("_run_streams.get", json!([id]), json!({})).await?;
        if events.is_some() {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    let events = events.ok_or_else(|| not_found(&id))?;
    let start = Start::of(
        &or_python(call.need(HEADERS))?,
        &or_python(call.need(QUERY))?,
    );
    let start = or_python(start)?;
    let pause = |name| Duration::try_from_secs_f64(call.need(name)?).ok();
    let (pause, longest) = (or_python(pause(PAUSE))?, or_python(pause(LONGEST_WRITE))?);
    let wrong = || HermesError::new("builtins:TypeError", "there are no events");
    let both = events.make("attach", json!([start.last]), json!({}));
    let both = both.await?.ok_or_else(wrong)?;
    let queue = both.item(0).await?.ok_or_else(wrong)?;
    let old: Vec<Numbered> = both.value(1).await?;
    let request = json!([Object::argument("request")]);
    let headers: Value = own.call("_sse_headers", request.clone(), json!({})).await?;
    let response = Live::name(call, "aiohttp.web:StreamResponse");
    let named = json!({"status": 200, "headers": headers});
    let response = response.make("", json!([]), named).await?;
    let client = Client {
        response: response.ok_or_else(wrong)?,
        longest,
    };
    let send = async {
        client
            .response
            .call::<Value>("prepare", request, json!({}))
            .await?;
        // The run goes on without this client.
        if let Err(error) = follow(call, &id, &client, [&events, &queue], &old, &start, pause).await
        {
            let kind = error.class_name();
            tracing::debug!("[api_server] SSE stream error for run {id}: {kind}");
        }
        Ok(())
    };
    let end = tokio::select! {
        end = send => end,
        () = call.cancelled() => Err(HermesError::new(CANCELLED, "")),
    };
    events
        .call::<Value>("detach", json!([queue]), json!({}))
        .await?;
    own.call::<Value>("_release_run_owner_if_forgotten", json!([id]), json!({}))
        .await?;
    end?;
    Ok(json!(client.response))
}

/// Sends the events that the client does not have, and then each new one.
async fn follow(
    call: &Call,
    id: &str,
    client: &Client<'_>,
    [events, queue]: [&Live<'_>; 2],
    old: &[Numbered],
    start: &Start,
    pause: Duration,
) -> Result<(), HermesError> {
    // The headers go out with the first bytes, and a client waits for them.
    client.write(b": open\n\n".to_vec()).await?;
    if let Some(Tuple { items: (first, _) }) = old.first()
        && *first > start.last + 1
    {
        let now: f64 = ask(call, "time:time", json!([])).await?;
        let mut lost = json!({
            "event": "replay.truncated", "run_id": id, "timestamp": now, "oldest_retained_seq": first,
        });
        if start.is_given {
            lost["requested_seq"] = start.last.into();
        }
        let wrong = || HermesError::new("builtins:TypeError", "an event is no JSON");
        client
            .write(frame("", &lost, true).ok_or_else(wrong)?)
            .await?;
    }
    for Tuple {
        items: (number, event),
    } in old
    {
        if event.get() == "null" {
            return client.close().await;
        }
        client.send(*number, event).await?;
    }
    if events.field("terminal").await? && queue.call("empty", json!([]), json!({})).await? {
        return client.close().await;
    }
    loop {
        let next = queue.call::<Numbered>("get", json!([]), json!({}));
        tokio::pin!(next);
        let Tuple {
            items: (number, event),
        } = loop {
            match timeout(pause, &mut next).await {
                Ok(next) => break next?,
                Err(_) => client.write(b": keepalive\n\n".to_vec()).await?,
            }
        };
        match event.get() {
            "null" => return client.close().await,
            // No event, but the sign that the client is too slow.
            event if event.starts_with("{\"$ref\"") => {
                tracing::debug!("[api_server] closing slow SSE subscriber for run {id}");
                return Ok(());
            }
            _ => client.send(number, &event).await?,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_keeps_its_text_and_gets_its_number() {
        let event = r#"{"event": "message.delta","delta":"a, b: \"c\\\" \ud83d","timestamp":1.0}"#;
        let sent = r#"{"event": "message.delta", "delta": "a, b: \"c\\\" \ud83d", "timestamp": 1.0, "seq": 7}"#;
        assert_eq!(numbered(event, 7).as_deref(), Some(sent));
        assert_eq!(numbered("{}", 0).as_deref(), Some(r#"{"seq": 0}"#));
        let event = r#"{"list": {"$tuple": [1, 2]}, "text": "{\"$"}"#;
        let sent = r#"{"list": [1, 2], "text": "{\"$", "seq": 1}"#;
        assert_eq!(numbered(event, 1).as_deref(), Some(sent));
        assert_eq!(numbered(r#"{"$ref": 5}"#, 1), None);
    }

    #[test]
    fn a_client_says_which_event_it_has() {
        let headers = |json: &str| serde_json::from_str::<Headers>(json).unwrap();
        let query = HashMap::from([("last_seq".to_owned(), " 4 ".to_owned())]);
        let start = Start::of(&headers("{}"), &query).unwrap();
        assert!(start.is_given && start.last == 4);
        let start = Start::of(&headers("{}"), &HashMap::new()).unwrap();
        assert!(!start.is_given && start.last == -1);
        let wrong = HashMap::from([("last_seq".to_owned(), "x".to_owned())]);
        let start = Start::of(&headers("{}"), &wrong).unwrap();
        assert!(start.is_given && start.last == -1);
    }
}
