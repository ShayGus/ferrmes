//! Sends a text to Discord, and changes a text that the bot sent before.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{
    HERE, id, result, say,
    words::{is_status, title_of_a_post},
};
use crate::gateway::{
    commands::{
        function,
        loose::dict,
        step::{Step, except, is_a},
    },
    python::{is_true, repr, str_of, strip, whole_number},
    rules::{HermesError, Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:_is_discord_transport_error",
        |call| { is_a_lost_connection(&Live::argument(&call, "exc")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._message_reference_from_ids",
        |call| {
            let number: Value = call.get("message_id")?;
            anchor(&Live::argument(&call, "channel"), &number)
                .await
                .map(|anchor| json!(anchor))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._reply_reference_for_send",
        |call| {
            let (me, message): (_, Value) = (Live::argument(&call, "self"), call.get("reply_to")?);
            async {
                if !is_true(&message) || me.field::<Value>("_reply_to_mode").await? == "off" {
                    return Ok(None);
                }
                match me
                    .make(
                        "_message_reference_from_ids",
                        (&message, me.given("channel")),
                    )
                    .await
                {
                    Err(error)
                        if is_a(&me, &error, &["builtins:ValueError", "builtins:TypeError"])
                            .await? =>
                    {
                        tracing::debug!("Could not build reply-to reference: {}", error.text());
                        Ok(None)
                    }
                    anchor => anchor,
                }
            }
            .await
            .map(|anchor| json!(anchor))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter.send",
        |call| {
            send(
                &Live::argument(&call, "self"),
                &call.get::<String>("content")?,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._forum_thread_parts",
        |call| {
            let post = Post::of(Live::argument(&call, "thread")).await;
            post.map(
                |post| json!({"$tuple": [post.channel, post.thread, post.first, post.message]}),
            )
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._send_to_forum",
        |call| {
            new_post(
                &Live::argument(&call, "self"),
                &call.get::<String>("content")?,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._forum_post_file",
        |call| {
            let (title, text): (Option<String>, Option<String>) =
                (call.get("thread_name")?, call.get("content")?);
            new_post_with_files(
                &Live::argument(&call, "self"),
                title,
                &text.unwrap_or_default(),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter.edit_message",
        |call| {
            let (text, is_last): (String, bool) = (call.get("content")?, call.get("finalize")?);
            let me = Live::argument(&call, "self");
            async {
                if me.child("_client").await?.is_none() {
                    return Ok(result(json!({"success": false, "error": "Not connected"})));
                }
                match except(edit(&me, &text, is_last).await)? {
                    Ok(result) => Ok(result),
                    Err(error) => {
                        let (name, message): (String, Value) = (
                            me.field("name").await?,
                            me.given("message_id").field("").await?,
                        );
                        let text = error.text();
                        tracing::error!(
                            "[{name}] Failed to edit Discord message {}: {text}",
                            str_of(&message)
                        );
                        Step::Ok(result(json!({"success": false, "error": text})))
                    }
                }
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._is_reply_reference_rejected",
        |call| {
            let error = Live::argument(&call, "err");
            error
                .function::<String>("builtins:str", [&error])
                .await
                .map(|text| is_a_bad_anchor(&text))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._is_length_overflow_error",
        |call| {
            let error = Live::argument(&call, "err");
            error
                .function::<String>("builtins:str", [&error])
                .await
                .map(|text| is_too_long(&text))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._edit_overflow_split",
        |call| {
            edit_and_go_on(
                &Live::argument(&call, "self"),
                &call.get::<String>("content")?,
            )
            .await
        }
    ),
];

/// Whether a message did not reach Discord, because the connection was gone. Then the gateway can send it again. After
/// a time limit the message can be there, so that does not count.
async fn is_a_lost_connection(error: &Live<'_>) -> Step<bool> {
    if error.is_one_of(&["builtins:TimeoutError"]).await? {
        return Ok(false);
    }
    if error
        .is_one_of(&["builtins:ConnectionError", "builtins:OSError"])
        .await?
    {
        return Ok(true);
    }
    if error
        .other(&format!("{HERE}DISCORD_AVAILABLE"))
        .is_true()
        .await?
    {
        for class in ["ConnectionClosed", "GatewayNotFound", "DiscordServerError"] {
            // The tests of Hermes have a `discord` without the real classes.
            let class = error.other(&format!("{HERE}discord")).child(class).await?;
            if let Some(class) = class
                && class.is_one_of(&["builtins:type"]).await?
                && error
                    .function("builtins:isinstance", (error, class))
                    .await?
            {
                return Ok(true);
            }
        }
    }
    const SIGNS: [&str; 6] = [
        "websocket closed",
        "connection reset",
        "connection closed",
        "session is closed",
        "cannot write to closing transport",
        "not connected",
    ];
    let text: String = error.function("builtins:str", [error]).await?;
    let text = text.to_lowercase();
    Ok(SIGNS.iter().any(|sign| text.contains(sign)))
}

/// The message that an answer belongs to. Discord sends the answer also when that message is gone.
async fn anchor<'a>(channel: &Live<'a>, message: &Value) -> Step<Live<'a>> {
    let number: Value = channel.function("builtins:int", [message]).await?;
    let named = json!({
        "message_id": number, "channel_id": channel.known_field::<Value>("id").await?,
        "guild_id": channel.known_field::<Value>("guild.id").await?, "fail_if_not_exists": false,
    });
    channel
        .other(&format!("{HERE}discord.MessageReference"))
        .part_of_named("", (), named)
        .await
}

fn is_a_bad_anchor(text: &str) -> bool {
    text.contains("error code: 50035") && text.contains("Cannot reply to a system message")
        || text.contains("error code: 10008")
}

fn is_too_long(text: &str) -> bool {
    let text = text.to_lowercase();
    text.contains("error code: 50035")
        && (text.contains("2000 or fewer") || text.contains("fewer in length"))
}

/// The text in the form of Discord, in parts that Discord takes.
async fn parts(me: &Live<'_>, text: &str) -> Step<(String, Vec<String>)> {
    let text: String = me.call("format_message", [text]).await?;
    let most = me.given("self.MAX_MESSAGE_LENGTH");
    let parts = me.call("truncate_message", (&text, most)).await?;
    Ok((text, parts))
}

/// Keeps for each answer whether it reached Discord. After a restart the bot answers what is open.
async fn keep(me: &Live<'_>, result: Value, text: &str, is_last: bool) -> Step<Value> {
    let args = (
        me.given("reply_to"),
        result,
        text,
        is_last,
        me.given("metadata"),
    );
    me.part_of("_record_response_async", args)
        .await
        .map(|result| json!(result))
}

async fn send(me: &Live<'_>, text: &str) -> Step<Value> {
    let lost = json!({"success": false, "error": "send_path_degraded", "retryable": true});
    if me.child("_client").await?.is_none() {
        return Ok(result(lost));
    }
    let name: String = me.field("name").await?;
    let metadata: Value = me.given("metadata").field("").await?;
    let metadata = dict(&metadata).cloned().unwrap_or_default();
    let is_last = metadata.get("notify").is_some_and(is_true);
    if strip(text).is_empty() {
        let chat: Value = me.given("chat_id").field("").await?;
        tracing::warn!(
            "[{name}] Dropped empty message to chat={} (caller bug)",
            str_of(&chat)
        );
        let refused = result(json!({"success": false, "error": "Refusing to send empty message"}));
        return keep(me, refused, text, is_last).await;
    }
    match except(send_parts(me, text, &metadata, &name).await)? {
        // `Err` is a result that Hermes does not keep.
        Ok(Err(refused)) => Ok(refused),
        Ok(Ok(done)) => keep(me, done, text, is_last).await,
        Err(error) => {
            let problem = error.text();
            tracing::error!("[{name}] Failed to send Discord message: {problem}");
            let is_lost = me
                .function(&format!("{HERE}_is_discord_transport_error"), [&error])
                .await?;
            let failed = if is_lost {
                lost
            } else {
                json!({"success": false, "error": problem})
            };
            keep(me, result(failed), text, is_last).await
        }
    }
}

async fn send_parts(
    me: &Live<'_>,
    text: &str,
    metadata: &Map<String, Value>,
    name: &str,
) -> Step<Result<Value, Value>> {
    let thread = metadata.get("thread_id").filter(|thread| is_true(thread));
    let chat: Value = me.given("chat_id").field("").await?;
    let place = thread.unwrap_or(&chat);
    let Some(channel) = me.make("_resolve_channel", [place]).await? else {
        let kind = if thread.is_some() {
            "Thread"
        } else {
            "Channel"
        };
        let problem = format!("{kind} {} not found", str_of(place));
        return Ok(Err(result(json!({"success": false, "error": problem}))));
    };
    if me.call("_is_forum_parent", [&channel]).await? {
        return me
            .part_of("_send_to_forum", (&channel, text))
            .await
            .map(|done| Ok(json!(done)));
    }
    let (_, chunks) = parts(me, text).await?;
    let mut ids = Vec::new();
    let mut anchor = me
        .make(
            "_reply_reference_for_send",
            (me.given("reply_to"), &channel),
        )
        .await?;
    let is_on_all = me.field::<Value>("_reply_to_mode").await? == "all";
    for (index, chunk) in chunks.iter().enumerate() {
        let own = anchor.as_ref().filter(|_| is_on_all || index == 0);
        let named = json!({"content": chunk, "reference": own});
        let message = match except(channel.part_of_named("send", (), named).await)? {
            Ok(message) => message,
            Err(error) => {
                if own.is_none()
                    || !me
                        .call::<bool>("_is_reply_reference_rejected", [&error])
                        .await?
                {
                    return Err(error);
                }
                let to: Value = me.given("reply_to").field("").await?;
                tracing::warn!(
                    "[{name}] Reply target {} rejected the reply reference; retrying send without reply reference",
                    str_of(&to)
                );
                anchor = None;
                channel
                    .part_of_named("send", (), json!({"content": chunk, "reference": null}))
                    .await?
            }
        };
        ids.push(str_of(&message.field("id").await?));
    }
    if let Some(last) = ids.last() {
        if is_a_status(metadata) {
            me.call::<IgnoredAny>("_nonconversational_messages.mark_many", [&ids])
                .await?;
        } else if !is_status(text) {
            me.put("_last_self_message_id", place, last).await?;
        }
    }
    Ok(Ok(result(
        json!({"success": true, "message_id": ids.first(), "raw_response": {"message_ids": ids}}),
    )))
}

/// Whether the gateway says that a message is only about its own state.
fn is_a_status(metadata: &Map<String, Value>) -> bool {
    ["non_conversational", "non_conversational_history"]
        .iter()
        .any(|name| metadata.get(*name).is_some_and(is_true))
}

/// A new thread in a forum, with its first message.
struct Post<'a> {
    channel: Option<Live<'a>>,
    thread: String,
    first: Option<Live<'a>>,
    message: String,
}

impl<'a> Post<'a> {
    /// Discord gives a thread, or a thread together with its first message.
    async fn of(thread: Live<'a>) -> Step<Self> {
        let first = thread.child("message").await?;
        let own: Option<Value> = thread.known_field("id").await?;
        let channel = if thread.child("send").await?.is_some() {
            Some(thread)
        } else {
            thread.child("thread").await?
        };
        let inner: Option<Value> = match &channel {
            Some(channel) => channel.known_field("id").await?,
            None => None,
        };
        let thread = inner.or(own).map_or_default(|id| str_of(&id));
        let message = match &first {
            Some(first) => first
                .known_field::<Value>("id")
                .await?
                .map(|id| str_of(&id)),
            None => None,
        };
        let message = message.unwrap_or_else(|| thread.clone());
        Ok(Self {
            channel,
            thread,
            first,
            message,
        })
    }
}

/// Starts a thread in a forum with a text. A forum takes no message outside a thread.
async fn new_post(me: &Live<'_>, text: &str) -> Step<Value> {
    let (_, chunks) = parts(me, text).await?;
    let title = title_of_a_post(me, text).await?;
    let (name, forum): (String, _) = (me.field("name").await?, me.given("forum_channel"));
    let named = json!({"name": title, "content": chunks.first().unwrap_or(&title)});
    let post = match except(forum.part_of_named("create_thread", (), named).await)? {
        Ok(thread) => Post::of(thread).await?,
        Err(error) => {
            let id: Value = forum.field("id").await?;
            let problem = error.text();
            tracing::error!(
                "[{name}] Failed to create forum thread in {}: {problem}",
                str_of(&id)
            );
            return Ok(result(
                json!({"success": false, "error": format!("Forum thread creation failed: {problem}")}),
            ));
        }
    };
    let (mut ids, mut warnings) = (vec![post.message.clone()], Vec::new());
    for chunk in chunks.iter().skip(1) {
        let next = async {
            let channel = post.channel.as_ref().ok_or_else(|| {
                HermesError::new(
                    "builtins:AttributeError",
                    "'NoneType' object has no attribute 'send'",
                )
            })?;
            let message = channel
                .part_of_named("send", (), json!({"content": chunk}))
                .await?;
            message.field::<Value>("id").await
        };
        match except(next.await)? {
            Ok(id) => ids.push(str_of(&id)),
            Err(error) => {
                let warning = format!(
                    "Failed to send follow-up chunk to forum thread {}: {}",
                    post.thread,
                    error.text()
                );
                tracing::warn!("[{name}] {warning}");
                warnings.push(warning);
            }
        }
    }
    let mut about = json!({"message_ids": ids, "thread_id": post.thread});
    if !warnings.is_empty() {
        about["warnings"] = warnings.into();
    }
    Ok(result(
        json!({"success": true, "message_id": post.message, "raw_response": about}),
    ))
}

/// Starts a thread in a forum with files.
async fn new_post_with_files(me: &Live<'_>, title: Option<String>, text: &str) -> Step<Value> {
    let (file, files) = (me.given_or_none("file"), me.given_or_none("files"));
    let first = match (&file, &files) {
        (Some(file), _) => file.known_field::<Value>("filename").await?,
        (None, Some(files)) if files.is_true().await? => match files.item(0).await? {
            Some(file) => file.known_field("filename").await?,
            None => None,
        },
        (None, _) => None,
    };
    let filename = id(first.as_ref());
    let title = match title.filter(|title| !title.is_empty()) {
        Some(title) => title,
        None => {
            let hint = if strip(text).is_empty() {
                &filename
            } else {
                text
            };
            if strip(hint).is_empty() {
                say(me, "platform.discord.forum.default_title", json!({})).await?
            } else {
                title_of_a_post(me, hint).await?
            }
        }
    };
    let mut named = json!({"name": title});
    if !text.is_empty() {
        named["content"] = text.into();
    }
    for (key, value) in [("file", &file), ("files", &files)] {
        if let Some(value) = value {
            named[key] = json!(value);
        }
    }
    let (name, forum): (String, _) = (me.field("name").await?, me.given("forum_channel"));
    let post = match except(forum.part_of_named("create_thread", (), named).await)? {
        Ok(thread) => Post::of(thread).await?,
        Err(error) => {
            let id: Value = forum.known_field("id").await?.unwrap_or_else(|| "?".into());
            let problem = error.text();
            tracing::error!(
                "[{name}] Failed to create forum thread with file in {}: {problem}",
                str_of(&id)
            );
            return Ok(result(
                json!({"success": false, "error": format!("Forum thread creation failed: {problem}")}),
            ));
        }
    };
    let about = json!({"thread_id": post.thread});
    let has_files = match &post.first {
        Some(first) => match first.child("attachments").await? {
            Some(files) => files.is_true().await?,
            None => false,
        },
        None => false,
    };
    if (file.is_some() || files.is_some()) && !has_files {
        let shown = if filename.is_empty() {
            "file"
        } else {
            &filename
        };
        tracing::warn!(
            "[{name}] Forum thread {} starter has no attachments for {shown}",
            post.thread
        );
        let end = if filename.is_empty() {
            String::new()
        } else {
            format!(" ({filename})")
        };
        let problem = format!("Discord created the forum thread but attached no files{end}");
        let message = Some(post.message).filter(|message| !message.is_empty());
        return Ok(result(
            json!({"success": false, "error": problem, "message_id": message, "raw_response": about}),
        ));
    }
    Ok(result(
        json!({"success": true, "message_id": post.message, "raw_response": about}),
    ))
}

/// Changes a message. While the answer grows, a text that is too long is cut. The last change sends the rest in new
/// messages.
async fn edit(me: &Live<'_>, content: &str, is_last: bool) -> Step<Value> {
    let (chat, message): (Value, Value) = (
        me.given("chat_id").field("").await?,
        me.given("message_id").field("").await?,
    );
    let channel = me.part_of("_resolve_channel", [&chat]).await?;
    let number = whole_number(&message).ok_or_else(|| {
        HermesError::new(
            "builtins:ValueError",
            format!("invalid literal for int() with base 10: {}", repr(&message)),
        )
    })?;
    let place = channel.part_of("get_partial_message", [number]).await?;
    let mut text: String = me.call("format_message", [content]).await?;
    let key = json!({"$tuple": [str_of(&chat), str_of(&message)]});
    let forget = async || {
        me.call::<IgnoredAny>("_last_overflow_preview.pop", (&key, Value::Null))
            .await
    };
    let done = || result(json!({"success": true, "message_id": message}));
    let most: usize = me.field("MAX_MESSAGE_LENGTH").await?;
    let cut = async |text: &str| {
        let parts: Vec<String> = me.call("truncate_message", (text, most)).await?;
        Step::Ok(parts.into_iter().next().unwrap_or_default())
    };
    let is_shown = async |text: &str| {
        let last: Value = me.call("_last_overflow_preview.get", [&key]).await?;
        Step::Ok(last == text)
    };
    let the_rest = async || {
        let args = (&channel, &place, &message, content);
        me.part_of("_edit_overflow_split", args)
            .await
            .map(|result| json!(result))
    };
    let is_long = text.chars().count() > most;
    if is_last || !is_long {
        forget().await?;
    }
    if is_long {
        if is_last {
            return the_rest().await;
        }
        text = cut(&text).await?;
        // Each next change would write the same text, and Discord counts it.
        if is_shown(&text).await? {
            return Ok(done());
        }
    }
    let change = async |text: &str| {
        place
            .call_named::<IgnoredAny>("edit", (), json!({"content": text}))
            .await
    };
    match except(change(&text).await)? {
        Ok(_) if is_long => me.put("_last_overflow_preview", &key, text).await?,
        Ok(_) => {}
        Err(error) if me.call("_is_length_overflow_error", [&error]).await? => {
            if is_last {
                return the_rest().await;
            }
            let text = cut(&text).await?;
            if is_shown(&text).await? {
                return Ok(done());
            }
            change(&text).await?;
            me.put("_last_overflow_preview", &key, text).await?;
        }
        Err(error) => return Err(error),
    }
    if is_last {
        let metadata: Value = me.given("metadata").field("").await?;
        let to = dict(&metadata).and_then(|metadata| metadata.get("reply_to_message_id"));
        let kept = me
            .part_of("_record_response_async", (to, done(), content, true))
            .await?;
        return Ok(json!(kept));
    }
    Ok(done())
}

/// Writes the first part of a long answer over the message, and sends the other parts as answers to it.
async fn edit_and_go_on(me: &Live<'_>, content: &str) -> Step<Value> {
    let (channel, place) = (me.given("channel"), me.given("msg"));
    let message: Value = me.given("message_id").field("").await?;
    let (text, chunks) = parts(me, content).await?;
    let name: String = me.field("name").await?;
    let first = place
        .call_named::<IgnoredAny>(
            "edit",
            (),
            json!({"content": chunks.first().unwrap_or(&text)}),
        )
        .await;
    if chunks.len() <= 1 {
        first?;
        return Ok(result(json!({"success": true, "message_id": message})));
    }
    if let Err(error) = except(first)? {
        let problem = error.text();
        tracing::error!("[{name}] Overflow split: first-chunk edit failed: {problem}");
        return Ok(result(json!({"success": false, "error": problem})));
    }
    let mut ids: Vec<String> = Vec::new();
    let last_of = |ids: &[String]| {
        ids.last()
            .map_or_else(|| message.clone(), |id| id.as_str().into())
    };
    let mut before = place;
    for chunk in &chunks[1..] {
        let anchor = anchor_of(me, &before, &channel).await?;
        let write = async |anchor: Option<&Live<'_>>| {
            channel
                .part_of_named("send", (), json!({"content": chunk, "reference": anchor}))
                .await
        };
        let sent = match except(write(anchor.as_ref()).await)? {
            Ok(sent) => sent,
            Err(error) => {
                tracing::warn!(
                    "[{name}] Overflow continuation send failed ({}); retrying without reply reference",
                    error.text()
                );
                match except(write(None).await)? {
                    Ok(sent) => sent,
                    Err(error) => {
                        let (count, all) = (ids.len() + 1, chunks.len());
                        tracing::warn!(
                            "[{name}] Overflow split: stopped at {count}/{all} chunks delivered: {}",
                            error.text()
                        );
                        let last = last_of(&ids);
                        let ids = json!({"$tuple": ids});
                        return Ok(result(json!({
                            "success": true, "message_id": last, "continuation_message_ids": ids,
                            "raw_response": {
                                "partial_overflow": true, "delivered_chunks": count, "total_chunks": all,
                                "last_message_id": last, "continuation_message_ids": ids,
                            },
                        })));
                    }
                }
            }
        };
        ids.push(str_of(&sent.field("id").await?));
        before = sent;
    }
    let last = last_of(&ids);
    if !is_status(content) {
        me.put(
            "_last_self_message_id",
            str_of(&channel.field("id").await?),
            &last,
        )
        .await?;
    }
    tracing::debug!(
        "[{name}] Overflow split delivered {} chunks; last_id={}",
        ids.len() + 1,
        str_of(&last)
    );
    Ok(result(
        json!({"success": true, "message_id": last, "continuation_message_ids": {"$tuple": ids}}),
    ))
}

async fn anchor_of<'a>(
    me: &Live<'a>,
    before: &Live<'a>,
    channel: &Live<'a>,
) -> Step<Option<Live<'a>>> {
    if before.child("to_reference").await?.is_some() {
        let made = before
            .make_named("to_reference", (), json!({"fail_if_not_exists": false}))
            .await;
        return except(made).map(|made| made.ok().flatten());
    }
    match before.known_field::<Value>("id").await?.filter(is_true) {
        Some(id) => me.make("_message_reference_from_ids", (id, channel)).await,
        None => Ok(None),
    }
}
