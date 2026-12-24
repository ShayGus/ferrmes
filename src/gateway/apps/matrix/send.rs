//! Sends, changes and removes messages in Matrix, and does small things such as "is typing" and "has read".

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{
    HERE,
    markdown::{MOST_BYTES, bytes, fits, message, relate, without_pictures},
    settings::is_on,
};
use crate::gateway::{
    apps::things::{failed, result, say},
    commands::{
        function,
        step::{Step, except, new},
    },
    python::{is_true, repr, str_of, strip},
    rules::{Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.send",
        |call| {
            let (chat, text): (Value, Option<String>) =
                (call.get("chat_id")?, call.get("content")?);
            let (answered, metadata): (Value, Value) =
                (call.get("reply_to")?, call.get("metadata")?);
            let text = text.unwrap_or_default();
            send(
                &Live::argument(&call, "self"),
                &chat,
                &text,
                &answered,
                &metadata,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._send_room_message",
        |call| {
            let (chat, content): (Value, Value) = (call.get("chat_id")?, call.get("msg_content")?);
            post(&Live::argument(&call, "self"), &chat, &content).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._send_content_event",
        |call| {
            let (room, content): (Value, Value) = (call.get("room_id")?, call.get("msg_content")?);
            deliver(&Live::argument(&call, "self"), &room, &content).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.edit_message",
        |call| {
            let (chat, id): (Value, Value) = (call.get("chat_id")?, call.get("message_id")?);
            let text: String = call.get("content")?;
            edit(&Live::argument(&call, "self"), &chat, &id, &text).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.create_handoff_thread",
        |call| {
            let (chat, name): (Value, Option<String>) =
                (call.get("parent_chat_id")?, call.get("name")?);
            let name = name.unwrap_or_default();
            new_thread(&Live::argument(&call, "self"), &chat, strip(&name)).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._set_typing",
        |call| {
            let (chat, time): (Value, i64) = (call.get("chat_id")?, call.get("timeout")?);
            show_typing(&Live::argument(&call, "self"), &chat, time).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.send_typing",
        |call| {
            let chat: Value = call.get("chat_id")?;
            show_typing(&Live::argument(&call, "self"), &chat, 30_000).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.stop_typing",
        |call| {
            let chat: Value = call.get("chat_id")?;
            show_typing(&Live::argument(&call, "self"), &chat, 0).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.send_read_receipt",
        |call| {
            let (room, event): (Value, Value) = (call.get("room_id")?, call.get("event_id")?);
            has_read(&Live::argument(&call, "self"), &room, &event).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._client_op",
        |call| {
            let (text, level): (String, String) = (call.get("err_msg")?, call.get("level")?);
            let me = Live::argument(&call, "self");
            async {
                let work = me.given("coro_factory");
                let done: Value = me.given("ok_msg").field("").await?;
                let done = done["$tuple"].as_array().cloned().unwrap_or_default();
                let write = me.other("operator:mod");
                let (first, rest) = done.split_first().unzip();
                let done = async || {
                    let rest = json!({"$tuple": rest.unwrap_or_default()});
                    write.call::<String>("", (first, rest)).await
                };
                let wrong = async |problem: &str| {
                    let problem = json!({"$tuple": [problem]});
                    write.call::<String>("", (&text, problem)).await
                };
                do_it(&me, work.make("", ()), done, wrong, level == "debug").await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.redact_message",
        |call| {
            let (room, event): (Value, Value) = (call.get("room_id")?, call.get("event_id")?);
            let reason: Option<String> = call.get("reason")?;
            remove(
                &Live::argument(&call, "self"),
                &room,
                &event,
                &reason.unwrap_or_default(),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.invite_user",
        |call| {
            let (room, user): (Value, Value) = (call.get("room_id")?, call.get("user_id")?);
            let me = Live::argument(&call, "self");
            let args = (id("RoomID", &room), id("UserID", &user));
            let (person, place) = (str_of(&user), str_of(&room));
            do_it(
                &me,
                me.make("_client.invite_user", args),
                async || Ok(format!("Matrix: invited {person} to {place}")),
                async |problem: &str| Ok(format!("Matrix: invite error: {problem}")),
                false,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.set_presence",
        |call| {
            let (state, text): (String, Option<String>) =
                (call.get("state")?, call.get("status_msg")?);
            show_presence(&Live::argument(&call, "self"), &state, text).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.create_room",
        |call| {
            let (name, topic): (Option<String>, Option<String>) =
                (call.get("name")?, call.get("topic")?);
            let (kind, people): (String, Option<Vec<Value>>) =
                (call.get("preset")?, call.get("invite")?);
            new_room(
                &Live::argument(&call, "self"),
                name.filter(|name| !name.is_empty()),
                topic.filter(|topic| !topic.is_empty()),
                &kind,
                &people.unwrap_or_default(),
            )
            .await
        }
    ),
];

/// An id of the library, such as a `RoomID`.
pub(super) fn id(class: &str, value: &Value) -> Value {
    new(&format!("{HERE}{class}"), [value], json!({}))
}

/// `str(value)`. The library gives an id as a text, and only another object needs Python.
pub(super) async fn text_of(me: &Live<'_>, value: Value) -> Step<String> {
    match value {
        Value::String(text) => Ok(text),
        value => me.function("builtins:str", [value]).await,
    }
}

/// Whether the bot has a client. Without one it is not connected.
pub(super) async fn is_connected(me: &Live<'_>) -> Step<bool> {
    me.function("builtins:bool", [me.given("self._client")])
        .await
}

/// Sends a text in as many messages as it needs.
async fn send(
    me: &Live<'_>,
    chat: &Value,
    text: &str,
    answered: &Value,
    metadata: &Value,
) -> Step<Value> {
    if text.is_empty() {
        return Ok(result(json!({"success": true})));
    }
    let args = (without_pictures(text), me.given("self.max_message_length"));
    let named = json!({"len_fn": me.given("self.message_len_fn")});
    let chunks: Vec<String> = me.call_named("truncate_message", args, named).await?;
    let mut last = None;
    let place = str_of(chat);
    for chunk in chunks {
        let mut content = message(me, &chunk, "m.text").await?;
        relate(&mut content, answered, metadata);
        let content = Value::Object(content);
        let post = async || {
            me.call::<String>("_send_room_message", (chat, &content))
                .await
        };
        let error = match except(post().await)? {
            Ok(event) => {
                tracing::info!("Matrix: sent event {event} to {place}");
                last = Some(event);
                continue;
            }
            Err(error) => error,
        };
        if !has_keys(me).await? {
            let problem = error.text();
            tracing::error!("Matrix: failed to send to {place}: {problem}");
            return Ok(failed(&problem));
        }
        // An encrypted room can need the keys of the bot first.
        let again = async {
            me.call::<IgnoredAny>("_client.crypto.share_keys", ())
                .await?;
            post().await
        };
        match except(again.await)? {
            Ok(event) => {
                tracing::info!("Matrix: sent event {event} to {place} (after key share)");
                last = Some(event);
            }
            Err(error) => {
                let problem = error.text();
                tracing::error!("Matrix: failed to send to {place} after retry: {problem}");
                return Ok(failed(&problem));
            }
        }
    }
    Ok(result(json!({"success": true, "message_id": last})))
}

/// Whether the bot can read and write in encrypted rooms.
pub(super) async fn has_keys(me: &Live<'_>) -> Step<bool> {
    if !me
        .function("builtins:bool", [me.given("self._encryption")])
        .await?
    {
        return Ok(false);
    }
    match me.child("_client.crypto").await? {
        Some(keys) => keys.is_true().await,
        None => Ok(false),
    }
}

/// Sends one message and gives its id. The server has 45 seconds.
async fn post(me: &Live<'_>, chat: &Value, content: &Value) -> Step<String> {
    let args = (
        id("RoomID", chat),
        me.other(&format!("{HERE}EventType.ROOM_MESSAGE")),
        content,
    );
    let sending = me.later("_client.send_message_event", args).await?;
    let event: Value = me
        .other(&format!("{HERE}asyncio.wait_for"))
        .call_named("", [sending], json!({"timeout": 45}))
        .await?;
    text_of(me, event).await
}

/// Sends a message with a content that is ready.
async fn deliver(me: &Live<'_>, room: &Value, content: &Value) -> Step<Value> {
    let kind = me.other(&format!("{HERE}EventType.ROOM_MESSAGE"));
    let sent = async {
        let event: Value = me
            .call(
                "_client.send_message_event",
                (id("RoomID", room), kind, content),
            )
            .await?;
        text_of(me, event).await
    };
    Ok(match except(sent.await)? {
        Ok(event) => result(json!({"success": true, "message_id": event})),
        Err(error) => failed(&error.text()),
    })
}

/// Changes a message. The content has the new text two times: one is for programs that do not know such a change.
async fn edit(me: &Live<'_>, chat: &Value, id: &Value, text: &str) -> Step<Value> {
    let text = without_pictures(text);
    let new = message(me, &text, "m.text").await?;
    let mut content = Map::new();
    content.insert("msgtype".to_owned(), "m.text".into());
    content.insert("body".to_owned(), format!("* {text}").into());
    if let Some(people) = new.get("m.mentions") {
        content.insert("m.mentions".to_owned(), people.clone());
    }
    if let Some(Value::String(html)) = new.get("formatted_body") {
        content.insert("format".to_owned(), "org.matrix.custom.html".into());
        content.insert("formatted_body".to_owned(), format!("* {html}").into());
    }
    content.insert("m.new_content".to_owned(), new.into());
    content.insert(
        "m.relates_to".to_owned(),
        json!({"rel_type": "m.replace", "event_id": id}),
    );
    if !fits(&content) {
        content.remove("format");
        content.remove("formatted_body");
        content.insert("body".to_owned(), "".into());
        if !fits(&content) {
            // The new content still has the list of the people.
            content.remove("m.mentions");
        }
        // One letter can need six bytes in JSON.
        let room = MOST_BYTES.saturating_sub(bytes(&content)) / 6;
        let start = &text[..text.floor_char_boundary(room)];
        content.insert("body".to_owned(), format!("* {start}…").into());
    }
    me.part_of("_send_content_event", (chat, content))
        .await
        .map(|sent| json!(sent))
}

/// A new thread for a chat that moves to Matrix. A thread is there as soon as a message names its first message.
async fn new_thread(me: &Live<'_>, chat: &Value, name: &str) -> Step<Option<String>> {
    if me.child("_client").await?.is_none() {
        return Ok(None);
    }
    let name = match name {
        "" => say(me, "platform.matrix.handoff.default_name", json!({})).await?,
        name => name.to_owned(),
    };
    let sent = me.part_of("send", (chat, name)).await?;
    if !sent.is_true().await? || !sent.field::<bool>("success").await? {
        return Ok(None);
    }
    let first: Value = sent.field("message_id").await?;
    if !is_true(&first) {
        return Ok(None);
    }
    let first = str_of(&first);
    me.call::<IgnoredAny>("_threads.mark_async", [&first])
        .await?;
    Ok(Some(first))
}

async fn show_typing(me: &Live<'_>, chat: &Value, time: i64) -> Step<()> {
    if is_connected(me).await? {
        let named = json!({"timeout": time});
        let shown = me
            .call_named::<IgnoredAny>("_client.set_typing", [id("RoomID", chat)], named)
            .await;
        // It is no loss when the person does not see it.
        except(shown)?.ok();
    }
    Ok(())
}

/// Tells the server that the bot has read a message.
async fn has_read(me: &Live<'_>, room: &Value, event: &Value) -> Step<bool> {
    let Some(client) = me.child("_client").await? else {
        return Ok(false);
    };
    let (room_id, event_id) = (id("RoomID", room), id("EventID", event));
    let work = async {
        // The name of the method depends on the version of the library.
        let (method, args, named) = if client.child("set_fully_read_marker").await?.is_some() {
            let args = vec![room_id, event_id.clone(), event_id];
            ("set_fully_read_marker", args, json!({}))
        } else if client.child("send_receipt").await?.is_some() {
            ("send_receipt", vec![room_id, event_id], json!({}))
        } else if client.child("set_read_markers").await?.is_some() {
            let named = json!({"fully_read_event": event_id, "read_receipt": event_id});
            ("set_read_markers", vec![room_id], named)
        } else {
            tracing::debug!("Matrix: client has no read receipt method");
            return Ok(false);
        };
        client.call_named::<IgnoredAny>(method, args, named).await?;
        tracing::debug!(
            "Matrix: sent read receipt for {} in {}",
            str_of(event),
            str_of(room)
        );
        Step::Ok(true)
    };
    Ok(except(work.await)?.unwrap_or_else(|error| {
        tracing::debug!("Matrix: read receipt failed: {}", error.text());
        false
    }))
}

/// Does one thing with the client, and writes in the log how it went.
async fn do_it<T>(
    me: &Live<'_>,
    work: impl Future<Output = Step<T>>,
    done: impl AsyncFnOnce() -> Step<String>,
    wrong: impl AsyncFnOnce(&str) -> Step<String>,
    is_minor: bool,
) -> Step<bool> {
    if !is_connected(me).await? {
        return Ok(false);
    }
    match except(work.await)? {
        Ok(_) => {
            let done = done().await?;
            if is_minor {
                tracing::debug!("{done}");
            } else {
                tracing::info!("{done}");
            }
            Ok(true)
        }
        Err(error) => {
            let wrong = wrong(&error.text()).await?;
            if is_minor {
                tracing::debug!("{wrong}");
            } else {
                tracing::warn!("{wrong}");
            }
            Ok(false)
        }
    }
}

/// Removes a message or a reaction.
pub(super) async fn remove(me: &Live<'_>, room: &Value, event: &Value, reason: &str) -> Step<bool> {
    let reason = Some(reason).filter(|reason| !reason.is_empty());
    let args = (id("RoomID", room), id("EventID", event));
    let (what, place) = (str_of(event), str_of(room));
    do_it(
        me,
        me.make_named("_client.redact", args, json!({"reason": reason})),
        async || Ok(format!("Matrix: redacted {what} in {place}")),
        async |problem: &str| Ok(format!("Matrix: redact error: {problem}")),
        false,
    )
    .await
}

async fn show_presence(me: &Live<'_>, state: &str, text: Option<String>) -> Step<bool> {
    if !is_connected(me).await? {
        return Ok(false);
    }
    if !["online", "offline", "unavailable"].contains(&state) {
        tracing::warn!("Matrix: invalid presence state {}", repr(&state.into()));
        return Ok(false);
    }
    let kind = me.other(&format!("{HERE}PresenceState.{}", state.to_uppercase()));
    let text = text.filter(|text| !text.is_empty());
    let named = json!({"presence": kind, "status": text});
    do_it(
        me,
        me.make_named("_client.set_presence", (), named),
        async || Ok(format!("Matrix: presence set to {state}")),
        async |problem: &str| Ok(format!("Matrix: set_presence failed: {problem}")),
        true,
    )
    .await
}

/// Makes a room. All people can enter a public one, so the owner has to allow that.
async fn new_room(
    me: &Live<'_>,
    name: Option<String>,
    topic: Option<String>,
    kind: &str,
    people: &[Value],
) -> Step<Option<String>> {
    if !is_connected(me).await? {
        return Ok(None);
    }
    if kind == "public_chat" && !is_on(me, "MATRIX_ALLOW_PUBLIC_ROOMS", "").await? {
        tracing::warn!(
            "Matrix: refusing to create public room without MATRIX_ALLOW_PUBLIC_ROOMS=true"
        );
        return Ok(None);
    }
    let kind = match kind {
        "public_chat" => "PUBLIC",
        "trusted_private_chat" => "TRUSTED_PRIVATE",
        _ => "PRIVATE",
    };
    let people: Vec<Value> = people.iter().map(|person| id("UserID", person)).collect();
    let named = json!({
        "name": name, "topic": topic, "invitees": people, "is_direct": me.given("is_direct"),
        "preset": me.other(&format!("{HERE}RoomCreatePreset.{kind}")),
    });
    let made = async {
        let room: Value = me.call_named("_client.create_room", (), named).await?;
        let room = text_of(me, room).await?;
        me.call::<IgnoredAny>("_joined_rooms.add", [&room]).await?;
        Step::Ok(room)
    };
    Ok(match except(made.await)? {
        Ok(room) => {
            let name = name.as_deref().unwrap_or("unnamed");
            tracing::info!("Matrix: created room {room} ({name})");
            Some(room)
        }
        Err(error) => {
            tracing::warn!("Matrix: create_room error: {}", error.text());
            None
        }
    })
}
