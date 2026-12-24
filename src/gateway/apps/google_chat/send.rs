//! Messages that the bot sends to Google Chat. The library of Google waits with a whole thread, so each call to it has
//! one.

use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use super::{
    HERE, cards,
    problems::{is_an_answer, note, problem},
    typing::CONSUMED,
};
use crate::gateway::{
    apps::{
        text::{length, strip_start, text_of},
        things::{failed, result, say},
    },
    commands::{
        function,
        step::{Step, except, new},
    },
    python::{is_true, str_of, strip},
    rules::{HermesError, Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.google_chat.adapter:_thread_body",
        &[],
        |call| {
            let (text, thread): (Value, Value) = (call.get("text")?, call.get("thread_id")?);
            Some(body(text, &thread).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.google_chat.adapter:_create_kwargs",
        &[],
        |call| Some(request(&call.get("chat_id")?, &call.get("body")?).into()),
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._note_rate_limit",
        |call| {
            let chat: Value = call.get("chat_id")?;
            let me = Live::argument(&call, "self");
            async {
                let count: i64 = me.call("_rate_limit_hits.get", (&chat, 0)).await?;
                me.put("_rate_limit_hits", chat, count + 1).await?;
                Step::Ok(count + 1)
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.send",
        |call| {
            let content: Value = call.get("content")?;
            let me = Live::argument(&call, "self");
            async {
                let named = json!({"chat_id": me.given("chat_id")});
                let args = (me.given("reply_to"), me.given("metadata"));
                let thread: Value = me.call_named("_resolve_thread_id", args, named).await?;
                let chat = me.given("chat_id");
                me.call::<Value>("pause_typing_for_chat", [&chat]).await?;
                let done = send(&me, &content, &thread).await;
                me.call::<Value>("resume_typing_for_chat", [chat]).await?;
                done
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.send_card",
        |call| {
            let card: Value = call.get("card")?;
            send_card(&Live::argument(&call, "self"), card).await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.send_clarify",
        |call| {
            let (question, id): (Value, Value) = (call.get("question")?, call.get("clarify_id")?);
            let choices: Option<Vec<Value>> = call.get("choices")?;
            let choices = choices.unwrap_or_default();
            ask(&Live::argument(&call, "self"), &question, &id, &choices).await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.edit_message",
        |call| {
            let (message, content): (Value, String) =
                (call.get("message_id")?, call.get("content")?);
            edit(&Live::argument(&call, "self"), &message, content).await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.delete_message",
        |call| {
            let message: Value = call.get("message_id")?;
            delete(&Live::argument(&call, "self"), &message).await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._patch_message",
        |call| {
            let (name, body): (Value, Map<String, Value>) =
                (call.get("message_name")?, call.get("body")?);
            patch(&Live::argument(&call, "self"), &name, body).await
        }
    ),
    Rule::plain(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._chunk_text",
        &[],
        |call| Some(json!(parts(&call.get::<String>("text")?)).into()),
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._resolve_thread_id",
        |call| {
            let answered: Option<String> = call.get("reply_to")?;
            let metadata: Value = call.get("metadata")?;
            let chat: Value = call.get("chat_id")?;
            thread_for(
                &Live::argument(&call, "self"),
                answered.as_deref(),
                &metadata,
                &chat,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._track_outbound_thread",
        |call| {
            let (chat, answer): (Value, Value) = (call.get("chat_id")?, call.get("resp")?);
            let me = Live::argument(&call, "self");
            async {
                let thread = text_of(answer["thread"].get("name"));
                if !is_true(&chat) || thread.is_empty() {
                    return Ok(());
                }
                let counted = me
                    .call::<Value>("_thread_count_store.incr", (chat, thread))
                    .await;
                if let Err(error) = except(counted)? {
                    tracing::debug!(
                        "[GoogleChat] outbound thread-count incr failed: {}",
                        error.text()
                    );
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._create_message",
        |call| {
            let (chat, body): (Value, Value) = (call.get("chat_id")?, call.get("body")?);
            create(&Live::argument(&call, "self"), &chat, &body).await
        }
    ),
    function!(CREATE, |call| {
        let me = Live::argument(&call, "self");
        let arguments: Value = call.get("kwargs")?;
        async {
            let request = messages(&me)
                .await?
                .part_of_named("create", (), arguments)
                .await?;
            let named = json!({"http": me.part_of("_new_authed_http", ()).await?});
            request
                .part_of_named("execute", (), named)
                .await
                .map(|answer| json!(answer))
        }
        .await
    }),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.get_chat_info",
        |call| {
            let chat: Value = call.get("chat_id")?;
            about(&Live::argument(&call, "self"), &chat).await
        }
    ),
];

/// Calls the service. `_call_with_retry` can do it more than one time.
const CREATE: &str =
    "plugins.platforms.google_chat.adapter:GoogleChatAdapter._create_message.<locals>.<lambda>";
/// The most letters in one message.
const MOST: usize = 4000;
/// How many refusals make a line in the log.
const MANY_REFUSALS: i64 = 5;

/// A message with a text, and its thread.
pub(super) fn body(text: impl Into<Value>, thread: &Value) -> Value {
    let mut body = json!({"text": text.into()});
    if is_true(thread) {
        body["thread"] = json!({"name": thread});
    }
    body
}

/// What the service needs for a new message. Without the option it ignores the thread, and with this one a message for a
/// thread that is gone still comes.
pub(super) fn request(chat: &Value, body: &Value) -> Value {
    let mut request = json!({"parent": chat, "body": body});
    if body["thread"].get("name").is_some_and(is_true) {
        request["messageReplyOption"] = "REPLY_MESSAGE_FALLBACK_TO_NEW_THREAD".into();
    }
    request
}

/// `chat_api.spaces().messages()`.
async fn messages<'a>(me: &Live<'a>) -> Step<Live<'a>> {
    me.part_of("_chat_api.spaces", ())
        .await?
        .part_of("messages", ())
        .await
}

/// Runs a request in a thread, with a connection of its own.
pub(super) async fn execute<T: DeserializeOwned>(me: &Live<'_>, request: &Live<'_>) -> Step<T> {
    let run = request.part("execute").await?;
    let named = json!({"http": me.part_of("_new_authed_http", ()).await?});
    me.other(&format!("{HERE}asyncio.to_thread"))
        .call_named("", [run], named)
        .await
}

async fn create(me: &Live<'_>, chat: &Value, body: &Value) -> Step<Value> {
    let known = json!({"self": me, "kwargs": request(chat, body)});
    let work = me.callback(CREATE, known, &[]).await?;
    let named = json!({"op_name": "messages.create"});
    let answer = me.part_of_named("_call_with_retry", [work], named).await?;
    me.call::<Value>("_track_outbound_thread", (chat, &answer))
        .await?;
    let id: Value = answer.call("get", ["name"]).await?;
    Ok(result(json!({"success": true, "message_id": id})))
}

async fn send(me: &Live<'_>, content: &Value, thread: &Value) -> Step<Value> {
    let chat = me.given("chat_id");
    let content: Value = me.call("format_message", [content]).await?;
    let parts: Vec<String> = me.call("_chunk_text", [content]).await?;
    if parts.is_empty() {
        return Ok(failed("empty message"));
    }
    let card: Option<String> = me
        .call("_typing_messages.pop", (&chat, Value::Null))
        .await?;
    let mut card = card.filter(|card| !card.is_empty() && card != CONSUMED);
    let mut last = None;
    let mut is_in_card = false;
    for (index, part) in parts.iter().enumerate() {
        let mine = card.clone().filter(|_| index == 0);
        // The card of the bot is already in the thread.
        let thread = if mine.is_some() { &Value::Null } else { thread };
        let body = body(part.as_str(), thread);
        let sent = match &mine {
            Some(card) => me.part_of("_patch_message", (card, &body)).await,
            None => me.part_of("_create_message", (&chat, &body)).await,
        };
        let error = match sent {
            Ok(sent) => {
                is_in_card |= mine.is_some();
                last = Some(sent);
                continue;
            }
            Err(error) if is_an_answer(me, &error).await? => error,
            Err(error) => return Err(error),
        };
        let status: Value = me
            .function(&format!("{HERE}_http_status"), [&error])
            .await?;
        match status.as_i64() {
            Some(403) => {
                let named = json!({
                    "code": "chat_forbidden", "message": "Bot lacks access (removed from space or perms revoked)",
                    "retryable": false,
                });
                me.call_named::<Value>("_set_fatal_error", (), named)
                    .await?;
                let text: String = me.function("builtins:str", [&error]).await?;
                return Ok(failed(&text));
            }
            Some(404) if mine.is_some() => {
                tracing::info!("[GoogleChat] Typing card disappeared; creating new message");
                card = None;
                last = Some(me.part_of("_create_message", (&chat, &body)).await?);
                continue;
            }
            Some(404) => {
                tracing::info!("[GoogleChat] send target 404; skipping");
                return Ok(failed("target not found"));
            }
            Some(429) => {
                let count: i64 = me.call("_note_rate_limit", [&chat]).await?;
                if count >= MANY_REFUSALS {
                    tracing::warn!("[GoogleChat] Rate limit hit {count} times on chat; throttling");
                }
            }
            _ => {}
        }
        return Err(error);
    }
    if is_in_card {
        // Else the next sign "is thinking" makes a new card, and its removal leaves a line in the chat.
        me.put("_typing_messages", chat, CONSUMED).await?;
    }
    Ok(json!(last))
}

/// The result after an error of the service. The text can have the address of the proxy with a password in it.
async fn result_after(me: &Live<'_>, error: &HermesError, what: &str) -> Step<Value> {
    let problem = problem(me, error).await?;
    if !problem.is_answer {
        let line = format!("[GoogleChat] {what} failed");
        note(me, error, vec![line.into()]).await?;
    }
    Ok(result(
        json!({"success": false, "error": problem.text, "retryable": problem.can_pass}),
    ))
}

async fn send_card(me: &Live<'_>, card: Value) -> Step<Value> {
    let chat = me.given("chat_id");
    let named = json!({"chat_id": chat});
    let args = (Value::Null, me.given("metadata"));
    let thread: Value = me.call_named("_resolve_thread_id", args, named).await?;
    let mut body = json!({"cardsV2": [card]});
    if is_true(&thread) {
        body["thread"] = json!({"name": thread});
    }
    let work = async {
        let sent = me.part_of("_create_message", (chat, &body)).await?;
        let raw: Value = sent.field("raw_response").await?;
        if !is_true(&raw) {
            sent.set("raw_response", json!({"cardsV2": body["cardsV2"]}))
                .await?;
        }
        Step::Ok(json!(sent))
    };
    match except(work.await)? {
        Ok(sent) => Ok(sent),
        Err(error) => result_after(me, &error, "send_card").await,
    }
}

/// Asks a question with buttons. When the card does not go, the question comes as a text.
async fn ask(me: &Live<'_>, question: &Value, id: &Value, choices: &[Value]) -> Step<Value> {
    const TEXTS: &str = "platform.google_chat.clarify.";
    let as_text = async || {
        let args = (
            me,
            me.given("chat_id"),
            question,
            me.given("choices"),
            id,
            me.given("session_key"),
            me.given("metadata"),
        );
        me.other(&format!("{HERE}BasePlatformAdapter.send_clarify"))
            .part_of("", args)
            .await
            .map(|sent| json!(sent))
    };
    if choices.is_empty() {
        return as_text().await;
    }
    let choices: Vec<String> = choices
        .iter()
        .map(|choice| strip(&str_of(choice)).to_owned())
        .filter(|choice| !choice.is_empty())
        .collect();
    // A button cuts a long text, so then the text of the card has the choices, and the buttons have numbers. The card
    // reads HTML, and a choice must stay as it is.
    let escape = new(
        "functools:partial",
        [me.other("html:escape")],
        json!({"quote": false}),
    );
    let numbered: Value = me
        .other(&format!("{HERE}numbered_clarify_choices"))
        .call_named(
            "",
            [&choices],
            json!({"max_label_cols": 48, "escape": escape}),
        )
        .await?;
    let button = |text: String, choice: &str| json!({"text": text, "action": "hermes_clarify", "parameters": {"clarify_id": id, "choice": choice}});
    let mut buttons: Vec<Value> = choices
        .iter()
        .enumerate()
        .map(|(index, choice)| {
            let text = if is_true(&numbered) {
                (index + 1).to_string()
            } else {
                choice.clone()
            };
            button(text, choice)
        })
        .collect();
    let other = say(me, &format!("{TEXTS}other_button"), json!({})).await?;
    buttons.push(button(other, "__other__"));
    let title = say(me, &format!("{TEXTS}header"), json!({})).await?;
    let named = json!({"question": question});
    let text = say(me, &format!("{TEXTS}question"), named).await?;
    let mut card = cards::card(&json!({
        "card_id": format!("clarify-{}", str_of(id)), "header": {"title": title},
        "sections": [{"widgets": [{"type": "text", "text": text}, {"type": "buttons", "buttons": buttons}]}],
    }))?;
    if is_true(&numbered) {
        let text = &mut card["card"]["sections"][0]["widgets"][0]["textParagraph"]["text"];
        *text = format!("{}\n\n{}", str_of(text), str_of(&numbered)).into();
    }
    let named = json!({"metadata": me.given("metadata")});
    let sent = me
        .part_of_named("send_card", (me.given("chat_id"), card), named)
        .await?;
    if sent.field("success").await? {
        me.put("_clarify_state", id, me.given("session_key"))
            .await?;
        return Ok(json!(sent));
    }
    as_text().await
}

async fn edit(me: &Live<'_>, message: &Value, mut content: String) -> Step<Value> {
    if !is_true(message) {
        return Ok(failed("missing message_id"));
    }
    if length(&content) > MOST {
        content = content.chars().take(MOST - 1).chain(['…']).collect();
    }
    let sent = me
        .part_of("_patch_message", (message, json!({"text": content})))
        .await;
    let error = match except(sent)? {
        Ok(sent) => return Ok(json!(sent)),
        Err(error) => error,
    };
    let problem = problem(me, &error).await?;
    if !problem.is_answer {
        note(me, &error, vec!["[GoogleChat] edit_message failed".into()]).await?;
    } else if problem.status == 429 {
        me.call::<Value>("_note_rate_limit", [me.given("chat_id")])
            .await?;
    }
    Ok(failed(&problem.text))
}

async fn delete(me: &Live<'_>, message: &Value) -> Step<bool> {
    if !is_true(message) {
        return Ok(false);
    }
    let work = async {
        let request = messages(me)
            .await?
            .part_of_named("delete", (), json!({"name": message}))
            .await?;
        execute::<Value>(me, &request).await
    };
    if let Err(error) = except(work.await)? {
        let problem = problem(me, &error).await?;
        // The message is gone, or it is of another person.
        let is_usual = problem.is_answer && [403, 404].iter().any(|usual| problem.status == *usual);
        if !is_usual {
            note(
                me,
                &error,
                vec!["[GoogleChat] delete_message failed".into()],
            )
            .await?;
        }
        return Ok(false);
    }
    Ok(true)
}

/// Changes a message. Its thread cannot change.
async fn patch(me: &Live<'_>, name: &Value, mut body: Map<String, Value>) -> Step<Value> {
    let known = ["text", "cardsV2"].into_iter();
    let known: Vec<_> = known.filter(|key| body.contains_key(*key)).collect();
    let mask = if known.is_empty() {
        "text".to_owned()
    } else {
        known.join(",")
    };
    body.shift_remove("thread");
    let named = json!({"name": name, "updateMask": mask, "body": body});
    let request = messages(me)
        .await?
        .part_of_named("patch", (), named)
        .await?;
    let answer: Value = execute(me, &request).await?;
    let id = answer.get("name").unwrap_or(name);
    Ok(result(json!({"success": true, "message_id": id})))
}

/// Cuts a long text, when possible at the end of a line.
fn parts(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let Some((most, _)) = rest.char_indices().nth(MOST) else {
            parts.push(rest.to_owned());
            break;
        };
        let line = rest[..most].rfind('\n');
        let at = line
            .filter(|at| length(&rest[..*at]) >= MOST / 2)
            .unwrap_or(most);
        parts.push(rest[..at].to_owned());
        rest = strip_start(&rest[at..]);
    }
    parts
}

/// The thread for an answer. A timed job writes a new message, not an answer in an old thread.
async fn thread_for(
    me: &Live<'_>,
    answered: Option<&str>,
    metadata: &Value,
    chat: &Value,
) -> Step<Value> {
    let known = |key: &&str| metadata.get(*key).is_some_and(is_true);
    if let Some(key) = ["thread_id", "thread_name", "thread_ts"]
        .iter()
        .find(|key| known(key))
    {
        return Ok(str_of(&metadata[*key]).into());
    }
    let answered =
        answered.filter(|name| name.contains("/threads/") && !name.contains("/messages/"));
    if let Some(answered) = answered {
        return Ok(answered.into());
    }
    if known(&"job_id") || !is_true(chat) {
        return Ok(Value::Null);
    }
    let thread: Value = me.call("_last_inbound_thread.get", [chat]).await?;
    Ok(if is_true(&thread) {
        thread
    } else {
        Value::Null
    })
}

async fn about(me: &Live<'_>, chat: &Value) -> Step<Value> {
    let request = me
        .part_of("_chat_api.spaces", ())
        .await?
        .part_of_named("get", (), json!({"name": chat}))
        .await?;
    let known: Map<String, Value> = match execute(me, &request).await {
        Ok(known) => known,
        Err(error) if is_an_answer(me, &error).await? => {
            let text = problem(me, &error).await?.text;
            tracing::debug!("[GoogleChat] get_chat_info failed: {text}");
            return Ok(json!({"name": chat, "type": "group", "chat_id": chat}));
        }
        Err(error) => return Err(error),
    };
    let either = |one: &str, other: &str| match text_of(known.get(one)) {
        value if value.is_empty() => text_of(known.get(other)),
        value => value,
    };
    let kind = kind_of(&either("spaceType", "type"));
    let name = known.get("displayName").filter(|name| is_true(name));
    Ok(json!({"name": name.unwrap_or(chat), "type": kind, "chat_id": chat}))
}

/// The kind of a chat for the gateway.
pub(super) fn kind_of(kind: &str) -> &'static str {
    if ["DIRECT_MESSAGE", "DM"].contains(&kind.to_uppercase().as_str()) {
        "dm"
    } else {
        "group"
    }
}
