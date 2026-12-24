//! The chat app Raft. A program of Raft on this computer tells the bot that new messages wait, and the agent reads and
//! answers them with the commands of Raft. The process, the token and the lists of what the agent does stay in Python.

use chrono::{SecondsFormat, Utc};
use serde::de::IgnoredAny;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::gateway::{
    apps::things::result,
    commands::{
        function,
        step::{Step, except, is_a},
    },
    python::{NoValue, first_letters, is_true, parse, sorted, str_of, strip, write_json_line},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Bytes, Plain, PlainRef},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.raft.adapter:_has_content_field",
        &[],
        |call| {
            let Plain(value) = call.get("value")?;
            Some(has_content(&value).into())
        },
    ),
    Rule::plain("plugins.platforms.raft.adapter:_safe_scalar", &[], |call| {
        let (value, default): (Value, Value) = (call.get("value")?, call.get("default")?);
        Some(safe(&value).map_or(default, Value::from).into())
    }),
    Rule::plain(
        "plugins.platforms.raft.adapter:_content_string",
        &[],
        |call| {
            let Plain(value) = call.get("value")?;
            let shown = shown(&value);
            let shown = shown.map(|(text, is_cut)| json!({"$tuple": [text, is_cut]}));
            Some(shown.unwrap_or_default().into())
        },
    ),
    Rule::plain("plugins.platforms.raft.adapter:_duration_ms", &[], |call| {
        let time: Value = call.get("value")?;
        (!is_for_python(&time)).then(|| json!(milliseconds(&time)).into())
    }),
    Rule::plain(
        "plugins.platforms.raft.adapter:_make_activity_event",
        &[],
        |call| Some(Plain(made(call)?).into()),
    ),
    Rule::plain(
        "plugins.platforms.raft.adapter:_validate_activity_event",
        &[],
        |call| {
            let Plain(event) = call.get("value")?;
            if ["durationMs", "status"]
                .iter()
                .any(|name| is_for_python(&event[name]))
            {
                return None;
            }
            Some(Answer::result(checked(event).map(Plain)))
        },
    ),
    function!("plugins.platforms.raft.adapter:_error_response", |call| {
        let (problem, status): (String, u16) = (call.get("error")?, call.get("status")?);
        let content = json!({"ok": false, "error": problem});
        answer(&Live::name(&call, HERE), content, status).await
    }),
    Rule::plain(
        "plugins.platforms.raft.adapter:RaftAdapter.send",
        &[],
        |_call| {
            tracing::debug!("[raft] adapter send is a no-op; agent delivers via raft CLI");
            Some(result(json!({"success": true})).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.raft.adapter:RaftAdapter.get_chat_info",
        &[],
        |call| {
            let chat: Value = call.get("chat_id")?;
            Some(json!({"name": format!("raft/{}", str_of(&chat)), "type": "raft"}).into())
        },
    ),
    function!(
        "plugins.platforms.raft.adapter:RaftAdapter._handle_health",
        |call| {
            let me = Live::argument(&call, "self");
            async {
            let size: Value = me.field("_activity_queue.size").await?;
            let content = json!({
                "status": "ok", "platform": "raft", "runtimeSession": me.given("self._runtime_session"),
                "activity": {
                    "queueSize": size, "endpoint": "/activity", "drainEndpoint": "/activity/drain",
                },
            });
            answer(&me, content, 200).await
        }
        .await
        }
    ),
    function!(
        "plugins.platforms.raft.adapter:RaftAdapter._read_bridge_body",
        |call| {
            let is_text: bool = call.get("text")?;
            let me = Live::argument(&call, "self");
            async {
                let read = if is_text {
                    read_text(&me).await?.map(Value::from)
                } else {
                    read(&me).await?.map(|content| json!(Bytes(content)))
                };
                Step::Ok(match read {
                    Ok(content) => json!({"$tuple": [content, null]}),
                    Err((status, problem)) => {
                        json!({"$tuple": [null, refused(&me, status, &problem).await?]})
                    }
                })
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.raft.adapter:RaftAdapter._handle_wake",
        |call| { wake(&Live::argument(&call, "self")).await.transpose()? }
    ),
    function!(
        "plugins.platforms.raft.adapter:RaftAdapter._handle_activity",
        |call| {
            keep_activity(&Live::argument(&call, "self"))
                .await
                .transpose()?
        }
    ),
    function!(
        "plugins.platforms.raft.adapter:RaftAdapter._handle_activity_drain",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let request = me.given("request");
                if !me.call::<bool>("_authorized", [&request]).await? {
                    return refused(&me, 401, "unauthorized").await;
                }
                let most: Value = request.call("query.get", ("max", "200")).await?;
                let most: Value = me
                    .function(&format!("{HERE}coerce_port"), (most, 200))
                    .await?;
                let events: Value = me.call("_activity_queue.drain", [most]).await?;
                answer(&me, events, 200).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.raft.adapter:RaftAdapter.handle_message",
        |call| {
            let me = Live::argument(&call, "self");
            take(&me, &me.given("event")).await
        }
    ),
    function!(
        "plugins.platforms.raft.adapter:RaftAdapter.report_activity",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let done = me
                    .call::<IgnoredAny>("_activity_queue.push", [me.given("event")])
                    .await;
                if let Err(error) = except(done)? {
                    tracing::debug!(
                        "[raft] activity event dropped during validation: {}",
                        error.text()
                    );
                }
                Step::Ok(())
            }
            .await
        }
    ),
];

/// The module with the adapter. In a running gateway it has another name, see `rules/rules.py`.
const HERE: &str = "plugins.platforms.raft.adapter:";
/// The name of the form of an event about the work of the agent.
const FORM: &str = "raft-activity.v1";
/// The most letters of what goes into a tool or comes out of it.
const MOST: usize = 4096;
/// The most letters of a name.
const MOST_IN_A_NAME: usize = 120;
/// Raft must not send the messages themselves. A field with one of these names could have them.
const CONTENT: [&str; 7] = [
    "body", "content", "message", "messages", "preview", "snippet", "text",
];
/// The number of a call is in one of these fields.
const NUMBERS: [&str; 6] = [
    "eventId",
    "attemptId",
    "messageId",
    "delivery_id",
    "wake_id",
    "id",
];
/// The fields of an event about the work of the agent.
const FIELDS: [&str; 14] = [
    "schema",
    "eventId",
    "sessionId",
    "hookEventName",
    "status",
    "occurredAt",
    "toolName",
    "toolInput",
    "toolOutput",
    "toolInputTruncated",
    "toolOutputTruncated",
    "truncated",
    "errorClass",
    "durationMs",
];

fn has_content(value: &Value) -> bool {
    match value {
        Value::Object(map) => map.iter().any(|(name, value)| {
            CONTENT.contains(&&*strip(name).to_lowercase()) || has_content(value)
        }),
        Value::Array(items) => items.iter().any(has_content),
        _ => false,
    }
}

/// A short name without special signs. `$` of the pattern in Hermes also fits before a line end at the end.
fn safe(value: &Value) -> Option<&str> {
    let text = value.as_str()?;
    let name = text.strip_suffix('\n').unwrap_or(text);
    let fits = |sign: u8| sign.is_ascii_alphanumeric() || b"._:@/ -".contains(&sign);
    let is_safe = !name.is_empty() && text.len() <= MOST_IN_A_NAME && name.bytes().all(fits);
    is_safe.then_some(text)
}

/// The start of a text or of the JSON of a value, and whether something is missing.
fn shown(value: &Value) -> Option<(String, bool)> {
    let text = match value {
        Value::Null => return None,
        Value::String(text) => text.clone(),
        value => {
            let mut line = Vec::new();
            write_json_line(&mut line, &sorted(value.clone())).ok()?;
            String::from_utf8(line).ok()?
        }
    };
    let start = first_letters(&text, MOST);
    let is_cut = start.len() < text.len();
    (!text.is_empty()).then(|| (start.to_owned(), is_cut))
}

/// Whether a time or a status is so odd that only Python has the right answer or the right error for it.
fn is_for_python(value: &Value) -> bool {
    const MOST: f64 = 9e15;
    match value {
        Value::Number(number) => number.as_f64().is_none_or(|number| number.abs() > MOST),
        Value::Array(_) | Value::Object(_) => true,
        _ => false,
    }
}

fn milliseconds(value: &Value) -> Option<i64> {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "Python cuts the number in the same way, and `is_for_python` sorts out the large ones"
    )]
    let number = value.as_f64()?.trunc() as i64;
    (number >= 0).then_some(number)
}

/// An event about the work of the agent. `None` is for values that only Python can write as JSON.
fn made(call: &Call) -> Option<Value> {
    let plain = |name: &str| call.get::<Plain>(name).map(|Plain(value)| value);
    let status = plain("status")?;
    let status = if status == "error" { "error" } else { "ok" };
    let chat = plain("session_id")?;
    let mut event = json!({
        "schema": FORM,
        "eventId": format!("hermes-{}", Uuid::new_v4()),
        "sessionId": safe(&chat).unwrap_or("unknown"),
        "hookEventName": plain("hook_event_name")?,
        "status": status,
        "occurredAt": Utc::now().to_rfc3339_opts(SecondsFormat::Micros, true),
    });
    for (name, given) in [("toolName", "tool_name"), ("errorClass", "error_class")] {
        if let Some(text) = safe(&plain(given)?) {
            event[name] = text.into();
        }
    }
    let time = plain("duration_ms")?;
    if is_for_python(&time) {
        return None;
    }
    if let Some(time) = milliseconds(&time) {
        event["durationMs"] = time.into();
    }
    for (name, given) in [("toolInput", "tool_input"), ("toolOutput", "tool_output")] {
        if let Some((text, is_cut)) = shown(&plain(given)?) {
            event[name] = text.into();
            if is_cut {
                event[format!("{name}Truncated")] = true.into();
                event["truncated"] = true.into();
            }
        }
    }
    Some(event)
}

/// Fields of an event, what a value of them must be, and the words for it.
type Right<'a> = (&'a [&'a str], fn(&Value) -> bool, &'a str);

/// An event with only the fields that Raft may see, and with short texts.
fn checked(event: Value) -> Step<Value> {
    let bad = |problem: String| HermesError::new("builtins:ValueError", problem);
    let Value::Object(mut event) = event else {
        return Err(bad("activity event must be an object".to_owned()));
    };
    if event.get("schema").is_none_or(|form| form != FORM) {
        return Err(bad("unsupported activity event schema".to_owned()));
    }
    let unknown = event.keys().filter(|name| !FIELDS.contains(&&***name));
    if let Some(name) = unknown.min() {
        return Err(bad(format!("activity event field {name} is not allowed")));
    }
    for name in ["eventId", "sessionId", "hookEventName", "occurredAt"] {
        if event.get(name).and_then(safe).is_none() {
            let problem = format!("activity event {name} must be a safe non-empty string");
            return Err(bad(problem));
        }
    }
    let status = event.get("status").and_then(Value::as_str);
    if !matches!(status, Some("ok" | "error")) {
        return Err(bad("activity event status must be ok|error".to_owned()));
    }
    let rules: [Right<'_>; 3] = [
        (
            &["toolName", "errorClass"],
            |value| safe(value).is_some(),
            "a safe string",
        ),
        (
            &["durationMs"],
            |value| milliseconds(value).is_some(),
            "a non-negative number",
        ),
        (
            &["truncated", "toolInputTruncated", "toolOutputTruncated"],
            Value::is_boolean,
            "a boolean",
        ),
    ];
    for (names, is_right, what) in rules {
        for name in names {
            if event
                .get(*name)
                .is_some_and(|value| !value.is_null() && !is_right(value))
            {
                return Err(bad(format!("activity event {name} must be {what}")));
            }
        }
    }
    if let Some(time) = event.get("durationMs").and_then(milliseconds) {
        event.insert("durationMs".to_owned(), time.into());
    }
    for name in ["toolInput", "toolOutput"] {
        let text = match event.get(name) {
            None | Some(Value::Null) => continue,
            Some(Value::String(text)) => text,
            Some(_) => return Err(bad(format!("activity event {name} must be a string"))),
        };
        let start = first_letters(text, MOST);
        if start.len() < text.len() {
            let start = start.into();
            event.insert(name.to_owned(), start);
            event.insert("truncated".to_owned(), true.into());
            event.insert(format!("{name}Truncated"), true.into());
        }
    }
    Ok(event.into())
}

async fn answer(any: &Live<'_>, content: Value, status: u16) -> Step<Value> {
    let named = if status == 200 {
        json!({})
    } else {
        json!({"status": status})
    };
    any.other(&format!("{HERE}web.json_response"))
        .part_of_named("", [content], named)
        .await
        .map(|answer| json!(answer))
}

async fn refused(any: &Live<'_>, status: u16, problem: &str) -> Step<Value> {
    answer(any, json!({"ok": false, "error": problem}), status).await
}

/// Why the bot does not take a call: the number for HTTP and a text.
type Refusal = (u16, String);

const TOO_LARGE: &str = "payload_too_large";

/// The most bytes in a call, or why the bot does not even read it.
async fn may_read(me: &Live<'_>) -> Step<Result<usize, Refusal>> {
    let request = me.given("request");
    if !me.call::<bool>("_authorized", [&request]).await? {
        return Ok(Err((401, "unauthorized".to_owned())));
    }
    let most: usize = me.field("_max_body_bytes").await?;
    let size: Option<usize> = request.field("content_length").await?;
    Ok(if size.unwrap_or(0) > most {
        Err((413, TOO_LARGE.to_owned()))
    } else {
        Ok(most)
    })
}

/// The server stops a call that is larger than it said.
async fn is_too_large(me: &Live<'_>, error: &HermesError) -> Step<bool> {
    is_a(me, error, &["aiohttp.web:HTTPRequestEntityTooLarge"]).await
}

async fn read(me: &Live<'_>) -> Step<Result<Vec<u8>, Refusal>> {
    let most = match may_read(me).await? {
        Ok(most) => most,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let content = me.given("request").call::<Bytes>("read", ()).await;
    Ok(match except(content)? {
        Ok(Bytes(content)) if content.len() > most => Err((413, TOO_LARGE.to_owned())),
        Ok(Bytes(content)) => Ok(content),
        Err(error) if is_too_large(me, &error).await? => Err((413, TOO_LARGE.to_owned())),
        Err(_) => Err((400, "bad_request".to_owned())),
    })
}

async fn read_text(me: &Live<'_>) -> Step<Result<String, Refusal>> {
    let most = match may_read(me).await? {
        Ok(most) => most,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let content = me.given("request").call::<String>("text", ()).await;
    Ok(match except(content)? {
        Ok(content) if content.len() > most => Err((413, TOO_LARGE.to_owned())),
        Ok(content) => Ok(content),
        Err(error) if is_too_large(me, &error).await? => Err((413, TOO_LARGE.to_owned())),
        Err(error) => Err((400, error.text())),
    })
}

/// The hint that new messages wait. `None` is for a call that only Python can read. The server keeps what it read, so
/// Python can start again.
async fn wake(me: &Live<'_>) -> Step<Option<Value>> {
    let content = match read(me).await? {
        Ok(content) => content,
        Err((status, problem)) => return refused(me, status, &problem).await.map(Some),
    };
    let is_empty = content
        .iter()
        .all(|sign| sign.is_ascii_whitespace() || *sign == 0x0b);
    let content = if is_empty {
        json!({})
    } else {
        // Python also takes JSON in UTF-16, which has a zero in each ASCII letter.
        let Ok(text) = String::from_utf8(content) else {
            return Ok(None);
        };
        match parse(&text) {
            Ok(content) => content,
            Err(NoValue::Broken) if !text.contains('\0') => {
                return refused(me, 400, "invalid_json").await.map(Some);
            }
            Err(_) => return Ok(None),
        }
    };
    let Value::Object(content) = content else {
        return refused(me, 400, "invalid_payload").await.map(Some);
    };
    let content = Value::Object(content);
    if has_content(&content) {
        return refused(me, 400, "content_not_allowed").await.map(Some);
    }
    let chat = me.given("self._runtime_session");
    let not_ready = json!({"ok": false, "error": "not_ready", "runtimeSession": chat});
    let handler = me.child("_message_handler").await?;
    if handler.is_none() {
        tracing::warn!("[raft] Wake received before gateway message handler was attached");
        return answer(me, not_ready, 503).await.map(Some);
    }
    let number = NUMBERS
        .iter()
        .find_map(|name| content.get(*name).filter(|id| is_true(id)));
    let number = number.map_or_else(
        || format!("raft-wake-{}", Utc::now().timestamp_millis()),
        str_of,
    );
    let named = json!({
        "chat_id": chat, "chat_name": "Raft channel", "chat_type": "dm", "user_id": "raft-bridge",
        "user_name": "Raft Bridge",
    });
    let source = me.part_of_named("build_source", (), named).await?;
    let named = json!({
        "text": me.other(&format!("{HERE}_WAKE_PROMPT")),
        "message_type": me.other(&format!("{HERE}MessageType.TEXT")), "source": source,
        "raw_message": PlainRef(&content), "message_id": number, "internal": true,
    });
    let event = me
        .other(&format!("{HERE}MessageEvent"))
        .part_of_named("", (), named)
        .await?;
    if let Err(error) = except(me.call::<IgnoredAny>("handle_message", [event]).await)? {
        tracing::error!("[raft] Failed to inject wake event: {}", error.text());
        return answer(me, not_ready, 503).await.map(Some);
    }
    answer(me, json!({"ok": true, "runtimeSession": chat}), 202)
        .await
        .map(Some)
}

/// An event about the work of the agent, for the program of Raft. `None` is for a call that only Python can read.
async fn keep_activity(me: &Live<'_>) -> Step<Option<Value>> {
    let text = match read_text(me).await? {
        Ok(text) => text,
        Err((status, problem)) => return refused(me, status, &problem).await.map(Some),
    };
    let event = match parse(&text) {
        Ok(event) if !text.starts_with('\u{feff}') => event,
        Err(NoValue::OnlyPython) => return Ok(None),
        _ => return refused(me, 400, "invalid_json").await.map(Some),
    };
    let done = me
        .call::<IgnoredAny>("_activity_queue.push", [PlainRef(&event)])
        .await;
    match except(done)? {
        Ok(_) => answer(me, json!({"ok": true}), 202).await,
        Err(error) => refused(me, 400, &error.text()).await,
    }
    .map(Some)
}

/// Gives a hint to the gateway. A hint never stops the agent: it waits until the agent is ready.
async fn take(me: &Live<'_>, event: &Live<'_>) -> Step<()> {
    let is_own: Value = event.field("internal").await?;
    if !is_true(&is_own) {
        if me.child("_message_handler").await?.is_none() {
            return Ok(());
        }
        let key: Value = me.call("_event_session_key", [event]).await?;
        if me
            .call::<bool>("_active_sessions.__contains__", [&key])
            .await?
        {
            tracing::debug!("[raft] Wake queued for busy session {}", str_of(&key));
            let args = (me.given("self._pending_messages"), key, event);
            let merge = format!("{HERE}merge_pending_message_event");
            return me.function::<IgnoredAny>(&merge, args).await.map(|_| ());
        }
    }
    let take = format!("{HERE}BasePlatformAdapter.handle_message");
    me.function::<IgnoredAny>(&take, (me, event))
        .await
        .map(|_| ())
}
