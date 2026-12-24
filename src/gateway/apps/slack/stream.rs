//! Live text and live progress in Slack. The live text is the answer itself, so the bot does not send it again at the
//! end.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{
    HERE, RESULT, broken, event,
    message::without_cursor,
    not_sent,
    send::is_connected,
    values::{first, is_on, previews},
};
use crate::gateway::{
    apps::text::{length, text_of},
    commands::{
        function,
        loose::{dict, to_text},
        step::{Step, except, new, read},
    },
    pattern::Pattern,
    python::{first_letters, is_space, is_true, str_of, strip, words},
    rules::{HermesError, Rule, live::Live, values::Tuple},
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter.native_task_cards_enabled",
        &[".self.config.extra"],
        |call| Some(has_cards(&call.need(".self.config.extra")?).into()),
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._native_task_card_key",
        |call| {
            let me = Live::argument(&call, "self");
            let metadata = me.given("metadata");
            async {
                let args = (me.given("reply_to"), &metadata);
                let thread: Value = me.call("_resolve_thread_ts", args).await?;
                if !is_true(&thread) {
                    return Ok(Value::Null);
                }
                let team = me.call("_metadata_team_id", [&metadata]).await?;
                Step::Ok(event::thread_key(&[
                    team,
                    me.given("chat_id").field("").await?,
                    to_text(&thread).into(),
                ]))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.native_task_card_destination_supported",
        |call| {
            let me = Live::argument(&call, "self");
            card_key(&me).await.map(|key| !key.is_null())
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.send_native_task_card_progress",
        |call| {
            let tasks: Vec<Value> = call.get("tasks")?;
            show_tasks(&Live::argument(&call, "self"), &tasks).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._start_native_task_card_stream",
        |call| {
            let metadata: Option<Map<String, Value>> = call.get("metadata")?;
            let stream = Live::argument(&call, "stream");
            start_card(
                &stream.given("client"),
                &stream,
                &metadata.unwrap_or_default(),
            )
            .await
        }
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._task_update_chunk",
        &[],
        |call| {
            let task: Value = call.get("task")?;
            Some(line_of(dict(&task)?).into())
        },
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._stop_native_task_card_stream",
        |call| {
            let me = Live::argument(&call, "self");
            end_card(&me, &call.get("key")?, &me.given("stream")).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.stop_native_task_card_progress",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let key = card_key(&me).await?;
                if !key.is_null()
                    && let Some(stream) = me.make("_native_task_card_streams.get", [&key]).await?
                {
                    me.call::<()>("_stop_native_task_card_stream", (key, stream))
                        .await?;
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.supports_draft_streaming",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                // The live text has no settings for link previews.
                if is_true(&me.field("_native_stream_unsupported").await?)
                    || !previews(&me.field("config.extra").await?).is_empty()
                {
                    return Ok(false);
                }
                Step::Ok(me.child("_app").await?.is_some())
            }
            .await
        }
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._strip_stream_cursor",
        &[],
        |call| Some(without_cursor(&call.get::<String>("text")?).into()),
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.send_draft",
        |call| {
            draft(
                &Live::argument(&call, "self"),
                &call.get::<String>("content")?,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._start_stream",
        |call| {
            let me = Live::argument(&call, "self");
            let (text, base): (String, usize) = (call.get("text")?, call.get("base")?);
            let metadata: Option<Map<String, Value>> = call.get("metadata")?;
            start(
                &me,
                &call.get("stream_key")?,
                &text,
                base,
                &metadata.unwrap_or_default(),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._seal_stale_streams",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let (now, most): (f64, f64) =
                    (time(&me).await?, me.field("_STREAM_MAX_AGE_S").await?);
                let keys: Vec<Value> = me
                    .function("builtins:list", [me.part("_active_streams").await?])
                    .await?;
                for key in keys {
                    let Some(stream) = me.make("_active_streams.get", [&key]).await? else {
                        continue;
                    };
                    let started: f64 = stream.call("get", ("started", 0)).await?;
                    if started < now - most {
                        forget(&me, &key).await?;
                        me.call::<IgnoredAny>("_seal_stream", (key, stream)).await?;
                    }
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._stream_key",
        |call| {
            let chat: Value = call.get("chat_id")?;
            let me = Live::argument(&call, "self");
            let metadata = me.given_or_none("metadata");
            async {
                let mut team: Value = me.call("_metadata_team_id", [&metadata]).await?;
                if !is_true(&team) {
                    team = me.call("scope_id_for_chat", [&chat]).await?;
                }
                let thread: Value = me
                    .call("_resolve_thread_ts", (Value::Null, &metadata))
                    .await?;
                Step::Ok(event::thread_key(&[
                    text_of(Some(&team)).into(),
                    chat,
                    text_of(Some(&thread)).into(),
                ]))
            }
            .await
        }
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._mrkdwn_insensitive",
        &[],
        |call| Some(plain(&call.get::<String>("text")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._stream_relation",
        &[],
        |call| {
            let (sent, text): (String, String) = (call.get("sent")?, call.get("text")?);
            let (kind, rest) = match relation(&sent, &text) {
                Relation::Same(rest) => ("equal", rest),
                Relation::Longer(rest) => ("extends", rest),
                Relation::Other => ("unrelated", ""),
            };
            Some(json!({"$tuple": [kind, rest]}).into())
        },
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._seal_stream",
        |call| {
            let (key, rest): (Tuple<(Value, Value, Value)>, Option<String>) =
                (call.get("key")?, call.get("delta")?);
            let (team, chat, _) = key.items;
            let me = Live::argument(&call, "self");
            seal(
                &me,
                &team,
                &chat,
                &me.given("stream"),
                &rest.unwrap_or_default(),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._try_finalize_stream",
        |call| {
            let metadata: Option<Map<String, Value>> = call.get("metadata")?;
            let me = Live::argument(&call, "self");
            end(
                &me,
                &call.get::<String>("content")?,
                &metadata.unwrap_or_default(),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._commit_stream",
        |call| {
            let (text, rest): (String, String) = (call.get("text")?, call.get("delta")?);
            let me = Live::argument(&call, "self");
            commit(&me, &call.get("key")?, &text, &rest, call.get("replace")?).await
        }
    ),
];

/// Whether the owner switched live progress on.
fn has_cards(settings: &Value) -> bool {
    let of = |from: Option<&Value>| {
        let from = from.and_then(dict)?;
        let old = from.get("nativeTaskCards");
        from.get("native_task_cards")
            .or(old)
            .filter(|value| !value.is_null())
            .cloned()
    };
    let progress = settings
        .get("streaming")
        .and_then(|streaming| streaming.get("progress"));
    of(Some(settings))
        .or_else(|| of(progress))
        .is_some_and(|value| is_on(&value))
}

/// The thread of the live progress. `None` is a place that is no thread.
async fn card_key(me: &Live<'_>) -> Step<Value> {
    me.call(
        "_native_task_card_key",
        (
            me.given("chat_id"),
            me.given("reply_to"),
            me.given("metadata"),
        ),
    )
    .await
}

/// Slack takes no longer title.
const MOST_IN_A_TITLE: usize = 256;

/// A step of the work for the live progress.
fn line_of(task: &Map<String, Value>) -> Value {
    let of = |names: &[&str]| first(task, names).map(str_of);
    let status = of(&["status"])
        .filter(|status| ["in_progress", "complete", "error"].contains(&status.as_str()));
    let id = of(&["id", "task_id"]).unwrap_or_else(|| "task".to_owned());
    let title = of(&["title"]).unwrap_or_else(|| id.clone());
    json!({
        "type": "task_update", "id": id, "title": first_letters(&title, MOST_IN_A_TITLE),
        "status": status.as_deref().unwrap_or("in_progress"),
    })
}

/// Whether Slack ended the live text by itself. It does that after some minutes.
async fn has_ended(me: &Live<'_>, error: &HermesError) -> Step<bool> {
    me.function(
        &format!("{HERE}_slack_error_is"),
        (error, "message_not_in_streaming_state"),
    )
    .await
}

async fn show_tasks(me: &Live<'_>, tasks: &[Value]) -> Step<Value> {
    let title: Value = me.given("title").field("").await?;
    let title = if is_true(&title) {
        to_text(&title)
    } else {
        super::cards::say(me, "platform.slack.task_card.title", json!({})).await?
    };
    if !is_connected(me).await? {
        return Ok(not_sent("Not connected"));
    }
    if tasks.is_empty() {
        return Ok(not_sent("No tasks"));
    }
    let key = card_key(me).await?;
    let Some([team, _, thread]) = key["$tuple"].as_array().map(Vec::as_slice) else {
        return Ok(not_sent("No Slack thread target"));
    };
    let chat: Value = me.given("chat_id").field("").await?;
    let known = me.make("_native_task_card_streams.get", [&key]).await?;
    let is_new = known.is_none();
    let stream = match known {
        Some(stream) if !stream.field::<bool>("stopped").await? => stream,
        _ => {
            let named = json!({"team_id": team, "channel": chat, "thread_ts": thread});
            let stream = me
                .other(&format!("{HERE}_NativeTaskCardStream"))
                .part_of_named("", (), named)
                .await?;
            if is_new {
                // Two updates can come at the same time. The second one takes the card of the first.
                let streams = me.part("_native_task_card_streams").await?;
                streams.part_of("setdefault", (&key, stream)).await?
            } else {
                me.put("_native_task_card_streams", &key, &stream).await?;
                stream
            }
        }
    };
    let mut lines =
        vec![json!({"type": "plan_update", "title": first_letters(&title, MOST_IN_A_TITLE)})];
    lines.extend(tasks.iter().filter_map(dict).map(line_of));
    let work = async {
        if stream.field("stopped").await? {
            return Ok(not_sent("Progress stream already stopped"));
        }
        match except(update_card(me, &stream, team, &chat, &lines).await)? {
            Ok(time) => Ok(new(
                RESULT,
                (),
                json!({"success": true, "message_id": time}),
            )),
            Err(error) => {
                let text = error.text();
                tracing::error!("[Slack] Native task-card progress error: {text}");
                Ok(new(
                    RESULT,
                    (),
                    json!({"success": false, "error": text, "retryable": true}),
                ))
            }
        }
    };
    stream.hold("lock", work).await
}

/// Shows the steps. When Slack has ended the card, a new one in the same thread goes on.
async fn update_card(
    me: &Live<'_>,
    stream: &Live<'_>,
    team: &Value,
    chat: &Value,
    lines: &[Value],
) -> Step<Value> {
    let client = me
        .part_of_named("_get_client", [chat], json!({"team_id": team}))
        .await?;
    let start = async || {
        let args = (&client, stream, me.given("metadata"));
        me.call::<()>("_start_native_task_card_stream", args).await
    };
    let append = async || {
        let time: Value = stream.field("stream_ts").await?;
        let named = json!({"json": {"channel": chat, "ts": time, "chunks": lines}});
        client
            .call_named::<IgnoredAny>("api_call", ["chat.appendStream"], named)
            .await?;
        Step::Ok(time)
    };
    if !is_true(&stream.field("stream_ts").await?) {
        start().await?;
    }
    match except(append().await)? {
        Ok(time) => Ok(time),
        Err(error) if has_ended(me, &error).await? => {
            let Tuple {
                items: (time, thread),
            } = read::<Tuple<(Value, Value)>>(stream, &["stream_ts", "thread_ts"]).await?;
            tracing::info!(
                "[Slack] Native task-card stream {} expired (message_not_in_streaming_state); reopening a fresh card \
                 in thread {}",
                str_of(&time),
                str_of(&thread)
            );
            stream.set("stream_ts", "").await?;
            start().await?;
            append().await
        }
        Err(error) => Err(error),
    }
}

async fn start_card(
    client: &Live<'_>,
    stream: &Live<'_>,
    metadata: &Map<String, Value>,
) -> Step<()> {
    let Tuple {
        items: (channel, thread),
    } = read::<Tuple<(Value, Value)>>(stream, &["channel", "thread_ts"]).await?;
    let mut body = json!({"channel": channel, "thread_ts": thread, "task_display_mode": "plan"});
    for (name, places) in [
        (
            "recipient_team_id",
            &["recipient_team_id", "team_id", "slack_team_id"][..],
        ),
        ("recipient_user_id", &["recipient_user_id", "user_id"]),
    ] {
        if let Some(value) = first(metadata, places) {
            body[name] = value.clone();
        }
    }
    let answer = client
        .make_named("api_call", ["chat.startStream"], json!({"json": body}))
        .await?;
    let mut time = Value::Null;
    if let Some(answer) = answer
        && answer
            .function("builtins:hasattr", (&answer, "get"))
            .await?
    {
        time = answer.call("get", ["ts"]).await?;
        if !is_true(&time) {
            time = answer.call("get", ["message_ts"]).await?;
        }
        stream.set("stream_ts", text_of(Some(&time))).await?;
    }
    if is_true(&time) || is_true(&stream.field("stream_ts").await?) {
        return Ok(());
    }
    Err(HermesError::new(
        "builtins:RuntimeError",
        "Slack startStream returned no stream timestamp",
    ))
}

async fn end_card(me: &Live<'_>, key: &Value, stream: &Live<'_>) -> Step<()> {
    let work = async {
        if stream.field("stopped").await? {
            return Ok(());
        }
        stream.set("stopped", true).await?;
        let stop = async {
            let names = ["channel", "team_id", "stream_ts"];
            let Tuple {
                items: (chat, team, time),
            } = read::<Tuple<(Value, Value, Value)>>(stream, &names).await?;
            if is_true(&time) && is_connected(me).await? {
                let slack = me
                    .part_of_named("_get_client", [&chat], json!({"team_id": team}))
                    .await?;
                let named = json!({"json": {"channel": chat, "ts": time}});
                slack
                    .call_named::<IgnoredAny>("api_call", ["chat.stopStream"], named)
                    .await?;
            }
            Step::Ok(())
        };
        let done = except(stop.await);
        if let Ok(Err(error)) = &done {
            tracing::debug!(
                "[Slack] Native task-card stopStream failed: {}",
                error.text()
            );
        }
        if let Some(known) = me.make("_native_task_card_streams.get", [key]).await?
            && known.same(stream).await?
        {
            me.call::<IgnoredAny>("_native_task_card_streams.pop", (key, Value::Null))
                .await?;
        }
        done.map(|_| ())
    };
    stream.hold("lock", work).await
}

/// The clock of Python. A test of Hermes can change it.
async fn time(me: &Live<'_>) -> Step<f64> {
    me.function(&format!("{HERE}time.time"), ()).await
}

async fn forget(me: &Live<'_>, key: &Value) -> Step<()> {
    me.call::<IgnoredAny>("_active_streams.pop", (key, Value::Null))
        .await
        .map(|_| ())
}

fn sent_as(time: &Value) -> Value {
    new(RESULT, (), json!({"success": true, "message_id": time}))
}

/// The errors that say that this Slack app may not send a live text.
const NEVER: [&str; 8] = [
    "not_allowed",
    "missing_scope",
    "feature_not_enabled",
    "invalid_method",
    "unknown_method",
    "method_deprecated",
    "not_authed",
    "streaming_not_allowed",
];

/// Shows the next part of an answer. `content` is the whole text until now.
async fn draft(me: &Live<'_>, content: &str) -> Step<Value> {
    if !is_connected(me).await? {
        return Ok(not_sent("Not connected"));
    }
    if is_true(&me.field("_native_stream_unsupported").await?) {
        return Ok(not_sent("native streaming unsupported"));
    }
    let (chat, metadata) = (me.given("chat_id"), me.given("metadata"));
    let key: Value = me.call("_stream_key", (&chat, &metadata)).await?;
    if key.is_null() {
        return Ok(not_sent("no thread_ts for native stream"));
    }
    let client = me.part_of("_client_for", (&chat, &metadata)).await?;
    match except(next_part(me, &client, &key, without_cursor(content)).await)? {
        Ok(result) => Ok(result),
        Err(error) => {
            forget(me, &key).await?;
            let text = error.text();
            if NEVER.iter().any(|reason| text.contains(reason)) {
                // This Slack app may not do it, so the bot does not try again.
                me.set("_native_stream_unsupported", true).await?;
                tracing::warn!(
                    "[Slack] Native streaming unavailable ({text}). Falling back to edit-based streaming. To enable \
                     native streaming, turn on the Agents & AI Apps feature for this Slack app (and ensure the \
                     assistant:write scope)."
                );
            } else {
                tracing::debug!("[Slack] Native stream frame failed: {text}");
            }
            Ok(not_sent(&text))
        }
    }
}

async fn next_part(me: &Live<'_>, client: &Live<'_>, key: &Value, text: &str) -> Step<Value> {
    let (id, metadata) = (me.given("draft_id"), me.given("metadata"));
    let mut stream = me.make("_active_streams.get", [key]).await?;
    if let Some(old) = &stream
        && old.call::<Value>("get", ["draft_id"]).await? != id.field::<Value>("").await?
    {
        me.call::<IgnoredAny>("_seal_stream", (key, old)).await?;
        forget(me, key).await?;
        stream = None;
    }
    let start = async |base: usize| {
        let named = json!({"base": base});
        let started = me
            .part_of_named("_start_stream", (client, key, &id, text, &metadata), named)
            .await?;
        Step::Ok(json!(started))
    };
    let Some(stream) = stream else {
        return start(0).await;
    };
    let sent: String = stream.call("get", ("sent", "")).await?;
    let time: Value = stream.call("__getitem__", ["ts"]).await?;
    let Some(rest) = text.strip_prefix(&sent) else {
        me.call::<IgnoredAny>("_seal_stream", (key, stream)).await?;
        forget(me, key).await?;
        return Ok(not_sent("stream prefix mismatch"));
    };
    if rest.is_empty() {
        return Ok(sent_as(&time));
    }
    let chat: Value = me.given("chat_id").field("").await?;
    let named = json!({"channel": chat, "ts": time, "markdown_text": rest});
    if let Err(error) = client
        .call_named::<IgnoredAny>("chat_appendStream", (), named)
        .await
    {
        if error.is_cancel() || !has_ended(me, &error).await? {
            return Err(error);
        }
        tracing::info!(
            "[Slack] Native draft stream {} expired (message_not_in_streaming_state); reopening a fresh stream for \
             chat {}",
            str_of(&time),
            str_of(&chat)
        );
        // The person sees the old part already.
        return start(length(&sent)).await;
    }
    stream.put("", "sent", text).await?;
    Ok(sent_as(&time))
}

/// The text after so many letters.
fn after(text: &str, count: usize) -> &str {
    &text[first_letters(text, count).len()..]
}

/// Starts a live text. `base` is the number of letters that the person sees in an older message.
async fn start(
    me: &Live<'_>,
    key: &Tuple<(Value, Value, Value)>,
    text: &str,
    base: usize,
    metadata: &Map<String, Value>,
) -> Step<Value> {
    let (team, chat, thread) = &key.items;
    me.call::<()>("_seal_stale_streams", ()).await?;
    let mut named = json!({"channel": chat, "thread_ts": thread});
    if let Some(user) = first(metadata, &["user_id", "sender_id"]) {
        named["recipient_user_id"] = to_text(user).into();
    }
    if is_true(team) {
        named["recipient_team_id"] = to_text(team).into();
    }
    let rest = after(text, base);
    if !strip(rest).is_empty() {
        named["markdown_text"] = rest.into();
    }
    let answer = me
        .given("client")
        .make_named("chat_startStream", (), named)
        .await?;
    let id: Value = match answer {
        Some(answer) if answer.is_true().await? => answer.call("get", ["ts"]).await?,
        _ => Value::Null,
    };
    if !is_true(&id) {
        return Err(HermesError::new(
            "builtins:RuntimeError",
            "chat.startStream returned no ts",
        ));
    }
    let id = Value::from(to_text(&id));
    let stream = json!({
        "ts": id, "draft_id": me.given("draft_id"), "sent": text, "started": time(me).await?, "base": base,
    });
    me.put("_active_streams", key, stream).await?;
    me.call::<()>("_bot_message_ts.add", [&id]).await?;
    Ok(sent_as(&id))
}

/// Ends a live text, with the last part of the answer.
async fn seal(
    me: &Live<'_>,
    team: &Value,
    chat: &Value,
    stream: &Live<'_>,
    rest: &str,
) -> Step<bool> {
    let mut time = Value::Null;
    let stop = async {
        time = stream.call("__getitem__", ["ts"]).await?;
        let mut named = json!({"channel": chat, "ts": time});
        if !strip(rest).is_empty() {
            named["markdown_text"] = rest.into();
        }
        let team = if is_true(team) { team } else { &Value::Null };
        let client = me
            .part_of_named("_get_client", [chat], json!({"team_id": team}))
            .await?;
        client
            .call_named::<IgnoredAny>("chat_stopStream", (), named)
            .await
    };
    let done = except(stop.await)?;
    if let Err(error) = &done {
        let (chat, time) = (str_of(chat), str_of(&time));
        tracing::debug!(
            "[Slack] chat.stopStream failed for {chat}/{time}: {}",
            error.text()
        );
    }
    Ok(done.is_ok())
}

static STYLE: Pattern = Pattern::new("[*_~]", "");

/// The text without its style, for the check whether two texts say the same.
fn plain(text: &str) -> String {
    words(&STYLE.remove(text)).collect::<Vec<_>>().join(" ")
}

/// How the last text of an answer stands to the live text.
enum Relation<'t> {
    /// The person sees all of it. The rest is only space.
    Same(&'t str),
    /// The person sees its start, and this part is new.
    Longer(&'t str),
    /// Another message.
    Other,
}

fn relation<'t>(sent: &str, text: &'t str) -> Relation<'t> {
    let core = strip(sent);
    if core.is_empty() {
        return Relation::Other;
    }
    if let Some(rest) = text.strip_prefix(sent) {
        return if rest.is_empty() {
            Relation::Same(rest)
        } else {
            Relation::Longer(rest)
        };
    }
    // The agent takes the space at both ends away from its last text.
    match text.trim_start_matches(is_space).strip_prefix(core) {
        Some(rest) if strip(rest).is_empty() => Relation::Same(rest),
        Some(rest) => Relation::Longer(rest),
        None => Relation::Other,
    }
}

/// Ends the live text when this text is its last form. `None` is another message, which goes out by itself.
async fn end(me: &Live<'_>, content: &str, metadata: &Map<String, Value>) -> Step<Option<Value>> {
    if first(metadata, &["_interim_send"]).is_some() || first(metadata, &["expect_edits"]).is_some()
    {
        return Ok(None);
    }
    let given = me.given("metadata");
    let key: Value = me
        .call("_stream_key", (me.given("chat_id"), &given))
        .await?;
    if key.is_null() {
        return Ok(None);
    }
    let Some(stream) = me.make("_active_streams.get", [&key]).await? else {
        return Ok(None);
    };
    let text = without_cursor(content);
    let sent: String = stream.call("get", ("sent", "")).await?;
    let mut named = json!({"replace": false});
    match relation(&sent, text) {
        Relation::Other => {
            // The same words in another style take the place of the live text.
            let is_same = metadata.get("notify").is_some_and(is_true)
                && !strip(text).is_empty()
                && !strip(&sent).is_empty()
                && plain(text) == plain(&sent);
            if !is_same {
                return Ok(None);
            }
            named = json!({"replace": true});
        }
        Relation::Longer(rest)
            if length(rest) > me.field::<usize>("MAX_MESSAGE_LENGTH").await? =>
        {
            forget(me, &key).await?;
            me.call::<IgnoredAny>("_seal_stream", (key, stream)).await?;
            return Ok(None);
        }
        Relation::Same(rest) | Relation::Longer(rest) => named = json!({"delta": rest}),
    }
    let done = me
        .make_named("_commit_stream", (key, stream, text, given), named)
        .await?;
    Ok(done.map(|done| json!(done)))
}

/// Makes the live text the answer. `None` is an answer that must go out as a new message, because the old one could not
/// change.
async fn commit(
    me: &Live<'_>,
    key: &Value,
    text: &str,
    rest: &str,
    is_new: bool,
) -> Step<Option<Value>> {
    let (stream, metadata) = (me.given("stream"), me.given("metadata"));
    let chat = key["$tuple"].get(1).ok_or_else(broken)?;
    let time: Value = stream.call("__getitem__", ["ts"]).await?;
    forget(me, key).await?;
    let mut is_sealed: bool = me
        .call_named("_seal_stream", (key, &stream), json!({"delta": rest}))
        .await?;
    if !is_sealed && strip(rest).is_empty() {
        // Only when nothing goes with it: Slack can have added the rest already.
        is_sealed = me.call("_seal_stream", (key, &stream)).await?;
    }
    let mut is_done = is_sealed && !is_new && !is_true(&me.call("_maybe_blocks", [text]).await?);
    if !is_done {
        let base: usize = stream.call("get", ("base", 0)).await?;
        let shown = if is_new { text } else { after(text, base) };
        let named = json!({"finalize": true, "metadata": metadata});
        let result = me
            .part_of_named("edit_message", (chat, &time, shown), named)
            .await?;
        is_done = is_true(&result.field("success").await?) || is_sealed && !is_new;
        if !is_sealed {
            tracing::warn!(
                "[Slack] chat.stopStream failed for {}/{}; {}",
                str_of(chat),
                str_of(&time),
                if is_done {
                    "final committed via chat.update instead (no duplicate post)"
                } else {
                    "in-place update failed too, delivering the final as a fresh post"
                }
            );
        }
    }
    if !is_done {
        return Ok(None);
    }
    me.call::<IgnoredAny>("stop_typing", (chat, metadata))
        .await?;
    Ok(Some(sent_as(&time)))
}
