//! Pictures, sounds and other files of the agent on their way to Slack.

use std::path::Path;

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{
    HERE, RESULT, broken, cards::say, message, not_sent, send::is_connected, state::marker,
    values::first,
};
use crate::gateway::{
    apps::text::text_of,
    commands::{
        function,
        loose::dict,
        step::{Step, except, new, read},
    },
    python::{is_true, str_of},
    rules::{Answer, HermesError, Rule, live::Live, values::Tuple},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.slack.adapter_image_batch:collect_image_uploads",
        |call| {
            let any = Live::name(
                &call,
                "plugins.platforms.slack.adapter_image_batch:read_httpx_body_with_limit",
            );
            batch(&any, call.get("chunk")?).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._upload_with_retry",
        |call| {
            let most: usize = call.get("attempts")?;
            upload(&Live::argument(&call, "self"), most).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._upload_file",
        |call| {
            upload_at(
                &Live::argument(&call, "self"),
                &call.get::<String>("file_path")?,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._send_local_file",
        |call| {
            let (path, kind): (String, String) = (call.get("file_path")?, call.get("kind")?);
            local_file(&Live::argument(&call, "self"), &path, &kind).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.send_multiple_images",
        |call| {
            let images: Option<Vec<Picture>> = call.get("images")?;
            let pause: f64 = call.get("human_delay")?;
            pictures(
                &Live::argument(&call, "self"),
                images.unwrap_or_default(),
                pause,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._record_uploaded_file_thread",
        |call| {
            let thread: Value = call.get("thread_ts")?;
            let me = Live::argument(&call, "self");
            async {
                if is_true(&thread) {
                    let team: Value = me.call("_metadata_team_id", [me.given("metadata")]).await?;
                    me.call::<()>("_bot_message_ts.add", [marker(&team, &thread)])
                        .await?;
                    me.call::<()>("_trim_bot_message_timestamps", ()).await?;
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._is_retryable_upload_error",
        |call| {
            is_short(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "exc"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.send_image_file",
        |call| {
            let path: String = call.get("image_path")?;
            let me = Live::argument(&call, "self");
            async {
                let error = match upload_file(&me, "image_path").await? {
                    Ok(result) => return Ok(result),
                    Err(error) if error.is("builtins:FileNotFoundError") => {
                        return Ok(not_sent(&format!("Image file not found: {path}")));
                    }
                    Err(error) => error,
                };
                let name: Value = me.field("name").await?;
                tracing::error!(
                    "[{}] Failed to send local Slack image {path}: {}",
                    str_of(&name),
                    error.text()
                );
                let note = say(&me, "platform.shared.media.image_failed", json!({})).await?;
                let args = (
                    me.given("chat_id"),
                    me.given("caption"),
                    note,
                    me.given("reply_to"),
                    me.given("metadata"),
                );
                Step::Ok(json!(me.part_of("_send_failure_notice", args).await?))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._send_failure_notice",
        |call| {
            let me = Live::argument(&call, "self");
            let named = json!({
                "caption": me.given("caption"), "reply_to": me.given("reply_to"), "metadata": me.given("metadata"),
                "shown_metadata": me.given("metadata"),
            });
            let sent = me
                .part_of_named(
                    "emit_media_warning",
                    (me.given("chat_id"), me.given("notice")),
                    named,
                )
                .await;
            sent.map(|sent| json!(sent))
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.send_voice",
        |call| {
            let path: String = call.get("audio_path")?;
            let me = Live::argument(&call, "self");
            async {
                Step::Ok(match upload_file(&me, "audio_path").await? {
                    Ok(result) => result,
                    Err(error) if error.is("builtins:FileNotFoundError") => {
                        not_sent(&format!("Audio file not found: {path}"))
                    }
                    Err(error) => {
                        let text = error.text();
                        tracing::error!("[Slack] Failed to send audio file {path}: {text}");
                        not_sent(&text)
                    }
                })
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.send_video",
        |call| {
            let path: String = call.get("video_path")?;
            let me = Live::argument(&call, "self");
            async {
                let failed = say(&me, "platform.shared.media.video_failed", json!({})).await?;
                let missing = format!("Video file not found: {path}");
                send_as(&me, &path, "video", name_of(&path), &missing, &failed).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.send_document",
        |call| {
            let (path, name): (String, Option<String>) =
                (call.get("file_path")?, call.get("file_name")?);
            let me = Live::argument(&call, "self");
            async {
                let name = name
                    .as_deref()
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| name_of(&path));
                // The person sees only the name, never the place on this computer.
                let failed = say(
                    &me,
                    "platform.shared.media.file_failed",
                    json!({"name": name}),
                )
                .await?;
                send_as(
                    &me,
                    &path,
                    "document",
                    name,
                    &format!("File not found: {path}"),
                    &failed,
                )
                .await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.get_chat_info",
        |call| { about_chat(&Live::argument(&call, "self"), &call.get("chat_id")?).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.create_handoff_thread",
        |call| { new_thread(&Live::argument(&call, "self"), &call.get("parent_chat_id")?).await }
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_standalone_post_kwargs",
        &[],
        |call| {
            let (chat, text, thread): (Value, Value, Value) = (
                call.get("chat_id")?,
                call.get("text")?,
                call.get("thread_id")?,
            );
            let mut named = json!({"channel": chat, "text": text, "mrkdwn": true});
            named
                .as_object_mut()?
                .extend(call.get::<Map<String, Value>>("unfurl_kwargs")?);
            if is_true(&thread) {
                named["thread_ts"] = thread;
            }
            Some(named.into())
        },
    ),
    function!(
        "plugins.platforms.slack.adapter:_standalone_post_text",
        |call| {
            let client = Live::argument(&call, "client");
            let args =
                ["chat_id", "text", "unfurl_kwargs", "thread_id"].map(|name| client.given(name));
            async {
                let named: Value = client
                    .function(&format!("{HERE}_standalone_post_kwargs"), args)
                    .await?;
                let answer = client.make_named("chat_postMessage", (), named).await?;
                client
                    .function::<Value>(&format!("{HERE}_slack_response_payload"), [answer])
                    .await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:_standalone_upload_file",
        |call| {
            let path: String = call.get("media_path")?;
            let (comment, thread): (Option<String>, Value) =
                (call.get("initial_comment")?, call.get("thread_id")?);
            upload_alone(
                &Live::argument(&call, "client"),
                &path,
                &comment.unwrap_or_default(),
                &thread,
            )
            .await
        }
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_standalone_format_mrkdwn",
        &[],
        |call| {
            let text: Option<String> = call.get("text")?;
            Some(text.map(|text| message::format(&text)).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_trim_slack_dm_cache",
        &[":_slack_dm_cache"],
        |call| {
            let known: Map<String, Value> = call.need(":_slack_dm_cache")?;
            // Python shortens the table itself when it is too long. That happens after 5000 persons.
            (known.len() <= 5000).then(|| Answer::from(Value::Null))
        },
    ),
];

/// `os.path.basename(path)`
fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}

/// Whether the file is there. Another program can answer slowly for a folder in the network.
async fn is_there(path: &str) -> bool {
    tokio::fs::metadata(Path::new(path)).await.is_ok()
}

/// Gives a file to Slack. When Slack is busy, the bot tries again after a short time.
async fn upload(me: &Live<'_>, most: usize) -> Step<Value> {
    let (chat, metadata, thread) = (
        me.given("chat_id"),
        me.given("metadata"),
        me.given("thread_ts"),
    );
    let content = me.given_or_none("content");
    let caption = text_of(Some(&me.given("caption").field("").await?));
    for number in 1..=most {
        let mut named = json!({
            "channel": chat, "filename": me.given("filename"), "initial_comment": caption, "thread_ts": thread,
        });
        match &content {
            Some(content) => named["content"] = json!(content),
            None => named["file"] = json!(me.given("file_path")),
        }
        let send = async {
            let client = me.part_of("_client_for", (&chat, &metadata)).await?;
            let answer = client.make_named("files_upload_v2", (), named).await?;
            me.call::<()>("_record_uploaded_file_thread", (&chat, &thread, &metadata))
                .await?;
            Step::Ok(new(
                RESULT,
                (),
                json!({"success": true, "raw_response": answer}),
            ))
        };
        let error = match except(send.await)? {
            Ok(result) => return Ok(result),
            Err(error) => error,
        };
        if number == most || !is_true(&me.call("_is_retryable_upload_error", [&error]).await?) {
            return Err(error);
        }
        let label: String = me.given("label").field("").await?;
        let path: Value = me.given("file_path").field("").await?;
        tracing::debug!(
            "[Slack] {label} retry {number}/2 for {}: {}",
            str_of(&path),
            error.text()
        );
        #[expect(clippy::cast_precision_loss, reason = "the number of a try is small")]
        let pause = 1.5 * number as f64;
        me.function::<()>(&format!("{HERE}asyncio.sleep"), [pause])
            .await?;
    }
    Ok(Value::Null)
}

async fn upload_at(me: &Live<'_>, path: &str) -> Step<Value> {
    let (chat, metadata) = (me.given("chat_id"), me.given("metadata"));
    if let Some(refusal) = me
        .make("_outbound_blocked", (&chat, "file upload in"))
        .await?
    {
        return Ok(json!(refusal));
    }
    if !is_there(path).await {
        let text = format!("File not found: {path}");
        return Err(HermesError::new("builtins:FileNotFoundError", text));
    }
    let chat: Value = me.call("_dm_target", (chat, &metadata)).await?;
    let thread: Value = me
        .call("_resolve_thread_ts", (me.given("reply_to"), &metadata))
        .await?;
    let args = (
        chat,
        path,
        name_of(path),
        me.given("caption"),
        thread,
        metadata,
    );
    Ok(json!(me.part_of("_upload_with_retry", args).await?))
}

/// Calls [`upload_at`] through Python. The inner error is one that the caller answers.
async fn upload_file(me: &Live<'_>, path: &str) -> Step<Step<Value>> {
    let args = ["chat_id", path, "caption", "reply_to", "metadata"].map(|name| me.given(name));
    let done = me.part_of("_upload_file", args).await;
    except(done.map(|done| json!(done)))
}

async fn send_as(
    me: &Live<'_>,
    path: &str,
    kind: &str,
    name: &str,
    missing: &str,
    failed: &str,
) -> Step<Value> {
    let (chat, caption) = (me.given("chat_id"), me.given("caption"));
    let args = (
        chat,
        path,
        caption,
        me.given("reply_to"),
        me.given("metadata"),
        kind,
        name,
        missing,
        failed,
    );
    Ok(json!(me.part_of("_send_local_file", args).await?))
}

async fn local_file(me: &Live<'_>, path: &str, kind: &str) -> Step<Value> {
    if !is_connected(me).await? {
        return Ok(not_sent("Not connected"));
    }
    if !is_there(path).await {
        return Ok(not_sent(
            &me.given("not_found_error").field::<String>("").await?,
        ));
    }
    let (caption, metadata, answered) = (
        me.given("caption"),
        me.given("metadata"),
        me.given("reply_to"),
    );
    let chat: Value = me
        .call("_dm_target", (me.given("chat_id"), &metadata))
        .await?;
    let send = async {
        let thread: Value = me
            .call("_resolve_thread_ts", (&answered, &metadata))
            .await?;
        let mut label = kind.to_owned();
        if let Some(first) = label.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        let label = format!("{label} upload");
        let args = (
            &chat,
            path,
            me.given("filename"),
            &caption,
            thread,
            &metadata,
            label,
        );
        me.part_of("_upload_with_retry", args)
            .await
            .map(|sent| json!(sent))
    };
    match except(send.await)? {
        Ok(result) => Ok(result),
        Err(error) => {
            let name: Value = me.field("name").await?;
            tracing::error!(
                "[{}] Failed to send {kind} {path}: {}",
                str_of(&name),
                error.text()
            );
            let args = (
                chat,
                &caption,
                me.given("failure_notice"),
                &answered,
                &metadata,
            );
            Ok(json!(me.part_of("_send_failure_notice", args).await?))
        }
    }
}

/// An address and the text that goes with it.
type Picture = Tuple<(String, Option<String>)>;

/// What became of many pictures.
#[derive(Default)]
struct Sent {
    /// Slack has a picture.
    is_delivered: bool,
    /// The address of a picture went out as a text, because the bot may not load it.
    is_linked: bool,
}

/// Sends many pictures with as few messages as Slack allows.
async fn pictures(me: &Live<'_>, images: Vec<Picture>, pause: f64) -> Step<Value> {
    let (given, metadata) = (me.given("chat_id"), me.given("metadata"));
    if is_true(
        &me.call("_suppressed_ignored", (&given, "multi-image upload in"))
            .await?,
    ) {
        return Ok(not_sent("ignored_channel"));
    }
    if !is_connected(me).await? {
        return Ok(not_sent("Not connected"));
    }
    if images.is_empty() {
        return Ok(not_sent("no images to send"));
    }
    let chat: Value = me.call("_dm_target", (given, &metadata)).await?;
    let thread: Value = me
        .call("_resolve_thread_ts", (Value::Null, &metadata))
        .await?;
    let count = images.len().div_ceil(MOST);
    let mut done = Sent::default();
    for (index, part) in images.chunks(MOST).enumerate() {
        if pause > 0.0 && index > 0 {
            me.function::<()>(&format!("{HERE}asyncio.sleep"), [pause])
                .await?;
        }
        // What goes out one by one after an error. A picture that went out as an address is not in it.
        let mut rest: Vec<_> = part.iter().map(|picture| json!(picture)).collect();
        let number = format!("(chunk {}/{count})", index + 1);
        let send = some_pictures(me, &chat, &thread, &mut rest, &mut done, &number);
        if let Err(error) = except(send.await)? {
            tracing::warn!(
                "[Slack] Multi-image files_upload_v2 failed {number}, falling back to per-image: {}",
                error.text()
            );
            let base = me.other("gateway.platforms.base:BasePlatformAdapter.send_multiple_images");
            let args = (me, &chat, rest, &metadata);
            let result = base
                .part_of_named("", args, json!({"human_delay": pause}))
                .await?;
            let Tuple {
                items: (is_delivered, is_linked),
            } = read::<Tuple<(bool, bool)>>(&result, &["success", "link_fallback"]).await?;
            done.is_delivered |= is_delivered;
            done.is_linked |= is_linked;
        }
    }
    let error = (!done.is_delivered).then_some("all images failed to send");
    let is_linked = done.is_linked && !done.is_delivered;
    Ok(new(
        RESULT,
        (),
        json!({"success": done.is_delivered, "error": error, "link_fallback": is_linked}),
    ))
}

/// The files for one message, their texts, and the pictures that the bot did not get. Those go out as addresses.
async fn batch(read: &Live<'_>, pictures: Vec<Picture>) -> Step<Value> {
    let guard = read.other("gateway.platforms.base:ssrf_redirect_guard");
    let named =
        json!({"timeout": 30.0, "follow_redirects": true, "event_hooks": {"response": [guard]}});
    let scope = read.given("client_factory").open("", (), named).await?;
    let work = async {
        let web = scope.object()?;
        let (mut files, mut texts, mut refused) = (Vec::new(), Vec::new(), Vec::new());
        for picture in pictures {
            let Tuple {
                items: (address, text),
            } = &picture;
            let text = text.clone().filter(|text| !text.is_empty());
            if let Some(path) = address.strip_prefix("file://") {
                texts.extend(text);
                let path: String = read.given("unquote_fn").call("", [path]).await?;
                if is_there(&path).await {
                    files.push(json!({"file": path, "filename": name_of(&path)}));
                } else {
                    tracing::warn!("[Slack] Skipping missing image: {path}");
                }
                continue;
            }
            if !read
                .given("is_safe_url_fn")
                .part_of("", [address])
                .await?
                .is_true()
                .await?
            {
                tracing::warn!("[Slack] Blocked unsafe image URL in batch");
                refused.push(json!(picture));
                continue;
            }
            match except(load(read, &web, address).await)? {
                Ok((content, ending)) => {
                    texts.extend(text);
                    files.push(json!({"content": content, "filename": format!("image_{}.{ending}", files.len())}));
                }
                Err(error) => {
                    let shown: Value = read.given("safe_url_for_log").call("", [address]).await?;
                    tracing::warn!(
                        "[Slack] Download failed for {}: {}",
                        str_of(&shown),
                        error.text()
                    );
                    refused.push(json!(picture));
                }
            }
        }
        Ok(json!({"$tuple": [files, texts, refused]}))
    };
    let done = work.await;
    scope.leave(done).await
}

/// A picture from an address, and the end of its file name.
async fn load<'a>(
    read: &Live<'a>,
    web: &Live<'a>,
    address: &str,
) -> Step<(Live<'a>, &'static str)> {
    let scope = web.open("stream", ["GET", address], json!({})).await?;
    let work = async {
        let answer = scope.object()?;
        answer.call::<IgnoredAny>("raise_for_status", ()).await?;
        let kind: String = answer.call("headers.get", ("content-type", "")).await?;
        let content = read
            .part_of_named("", [&answer], json!({"media_type": "image"}))
            .await?;
        let endings = [
            ("jpeg", "jpg"),
            ("jpg", "jpg"),
            ("gif", "gif"),
            ("webp", "webp"),
        ];
        let ending = endings.into_iter().find(|(part, _)| kind.contains(part));
        Ok((content, ending.map_or("png", |(_, ending)| ending)))
    };
    let done = work.await;
    scope.leave(done).await
}

async fn some_pictures(
    me: &Live<'_>,
    chat: &Value,
    thread: &Value,
    rest: &mut Vec<Value>,
    done: &mut Sent,
    number: &str,
) -> Step<()> {
    let metadata = me.given("metadata");
    let args = (
        &rest,
        me.other("urllib.parse:unquote"),
        me.other("utils.url_safety:is_safe_url"),
        me.other("utils.url_safety:create_ssrf_safe_async_client"),
        me.other(&format!("{HERE}safe_url_for_log")),
    );
    let loaded = me
        .other(&format!("{HERE}collect_image_uploads"))
        .part_of("", args)
        .await?;
    let files = loaded.item(0).await?.ok_or_else(broken)?;
    let (texts, refused): (Vec<String>, Vec<Picture>) =
        (loaded.value(1).await?, loaded.value(2).await?);
    for picture in refused {
        let whole = json!(picture);
        let (address, about) = picture.items;
        let text = match about.filter(|about| !about.is_empty()) {
            Some(about) => format!("{about}\n{address}"),
            None => address,
        };
        let result = me
            .part_of_named("send", (chat, text), json!({"metadata": metadata}))
            .await?;
        if let Some(at) = rest.iter().position(|other| *other == whole) {
            rest.remove(at);
        }
        done.is_linked = done.is_linked || result.field("success").await?;
    }
    let count = files.length().await?;
    if count == 0 {
        return Ok(());
    }
    tracing::info!("[Slack] Sending {count} image(s) in single files_upload_v2 {number}");
    let named = json!({
        "channel": chat, "file_uploads": files, "initial_comment": texts.join("\n"), "thread_ts": thread,
    });
    let client = me.part_of("_client_for", (chat, &metadata)).await?;
    client
        .call_named::<IgnoredAny>("files_upload_v2", (), named)
        .await?;
    me.call::<()>("_record_uploaded_file_thread", (chat, thread, metadata))
        .await?;
    done.is_delivered = true;
    Ok(())
}

/// Whether Slack is busy only for a short time.
async fn is_short(me: &Live<'_>, error: &Live<'_>) -> Step<bool> {
    let answer = error.child("response").await?;
    if let Some(answer) = &answer
        && let Some(code) = answer.child("status_code").await?
    {
        let code: i64 = code.field("").await?;
        return Ok(code == 429 || code >= 500);
    }
    let mut parts = vec![me.function::<String>("builtins:str", [error]).await?];
    for part in [error.child("message").await?, answer]
        .into_iter()
        .flatten()
    {
        if part.is_true().await? {
            parts.push(me.function("builtins:str", [part]).await?);
        }
    }
    let text = parts.join(" ").to_lowercase();
    if SHORT.iter().any(|sign| text.contains(sign)) {
        return Ok(true);
    }
    me.call("_is_retryable_error", [text]).await
}

/// Slack takes this number of pictures in one message.
const MOST: usize = 10;
/// Signs of an error that goes away.
const SHORT: [&str; 6] = [
    "rate_limited",
    "ratelimited",
    "429",
    "connection reset",
    "service unavailable",
    "temporarily unavailable",
];

async fn about_chat(me: &Live<'_>, chat: &Value) -> Step<Value> {
    let unknown = json!({"name": chat, "type": "unknown"});
    if !is_connected(me).await? {
        return Ok(unknown);
    }
    let ask = async {
        let client = me.part_of("_get_client", [chat]).await?;
        let answer = client
            .part_of_named("conversations_info", (), json!({"channel": chat}))
            .await?;
        let channel: Map<String, Value> = answer.call("get", ("channel", json!({}))).await?;
        let kind = if channel.get("is_im").is_some_and(is_true) {
            "dm"
        } else {
            "group"
        };
        Step::Ok(json!({"name": channel.get("name").unwrap_or(chat), "type": kind}))
    };
    Ok(except(ask.await)?.unwrap_or_else(|error| {
        tracing::error!(
            "[Slack] Failed to fetch chat info for {}: {}",
            str_of(chat),
            error.text()
        );
        unknown
    }))
}

/// A new thread for a chat that a person takes from another app. Its first message is from the bot.
async fn new_thread(me: &Live<'_>, chat: &Value) -> Step<Option<String>> {
    if !is_connected(me).await? {
        return Ok(None);
    }
    let post = async {
        let Some(client) = me.make("_get_client", [chat]).await? else {
            return Ok(None);
        };
        let mut name = text_of(Some(&me.given("name").field("").await?));
        if name.is_empty() {
            name = say(me, "platform.shared.handoff.default_name", json!({})).await?;
        }
        let name = crate::gateway::python::first_letters(crate::gateway::python::strip(&name), 80);
        let text = say(me, "platform.slack.handoff.seed", json!({"name": name})).await?;
        let answer = client
            .make_named(
                "chat_postMessage",
                (),
                json!({"channel": chat, "text": text}),
            )
            .await?;
        let answer: Map<String, Value> = me
            .function(&format!("{HERE}_slack_response_payload"), [answer])
            .await?;
        Step::Ok(answer.get("ts").filter(|time| is_true(time)).map(str_of))
    };
    match except(post.await)? {
        Ok(thread) => Ok(thread),
        Err(error) => {
            let name: Value = me.field("name").await?;
            tracing::warn!(
                "[{}] Handoff thread: seed-post failed for channel {}: {}",
                str_of(&name),
                str_of(chat),
                error.text()
            );
            Ok(None)
        }
    }
}

/// Gives a file to Slack without a running bot.
async fn upload_alone(client: &Live<'_>, path: &str, comment: &str, thread: &Value) -> Step<Value> {
    let mut named = json!({
        "channel": client.given("chat_id"), "file": path, "filename": name_of(path), "initial_comment": comment,
    });
    if is_true(thread) {
        named["thread_ts"] = thread.clone();
    }
    let answer = client.make_named("files_upload_v2", (), named).await?;
    let payload: Map<String, Value> = client
        .function(&format!("{HERE}_slack_response_payload"), [&answer])
        .await?;
    if payload.get("ok").is_some_and(|ok| *ok == false) {
        let why = payload
            .get("error")
            .map_or_else(|| "unknown".to_owned(), str_of);
        return client
            .function(
                &format!("{HERE}send_error"),
                [format!("Slack API error: {why}")],
            )
            .await;
    }
    let nothing = Map::new();
    let file = first(&payload, &["file"])
        .and_then(dict)
        .unwrap_or(&nothing);
    let time = time_of(file)
        .or_else(|| first(file, &["timestamp"]))
        .or_else(|| payload.get("ts"));
    Ok(json!({"success": true, "message_id": time, "raw": answer}))
}

/// The number of the message that has the file.
fn time_of(file: &Map<String, Value>) -> Option<&Value> {
    let places = first(file, &["shares"]).and_then(dict)?;
    places.values().filter_map(dict).find_map(|channels| {
        let shares = channels
            .values()
            .filter_map(Value::as_array)
            .find(|shares| !shares.is_empty())?;
        shares.first()?.get("ts").filter(|time| is_true(time))
    })
}
