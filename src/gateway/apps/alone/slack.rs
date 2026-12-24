//! One message to Slack. The library of Slack is only needed for files.

use std::path::Path;

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{App, NO_AIOHTTP, aiohttp, filled};
use crate::gateway::{
    commands::step::{Step, except, is_a},
    python::{is_true, str_of, strip},
    rules::{HermesError, Rule, live::Live, macros::flow, values::members},
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.slack.adapter:_standalone_send",
        |call,
         chat_id: Value,
         message: Option<String>,
         thread_id: Value,
         media_files: Option<Vec<Value>>,
         caption: Option<String>| {
            let send = Send {
                thread: thread_id,
                files: media_files.unwrap_or_default(),
                message,
                caption,
            };
            send.go(
                App::of(call, HERE),
                if is_true(&chat_id) {
                    str_of(&chat_id)
                } else {
                    String::new()
                },
            )
        }
    ),
    flow!(
        "plugins.platforms.slack.adapter:_standalone_send_media",
        |call,
         chat_id: String,
         media_files: Vec<Value>,
         formatted: Option<String>,
         formatted_caption: Option<String>,
         unfurl_kwargs: Map<String, Value>| {
            let files = media_files.iter().map(path_of).collect();
            with_files(
                Live::argument(call, "token"),
                chat_id,
                files,
                formatted,
                formatted_caption,
                unfurl_kwargs,
            )
        }
    ),
    flow!(
        "plugins.platforms.slack.adapter:_resolve_slack_user_dm",
        |call, user_id: String| async move { chat_with(&Live::argument(call, "token"), &user_id).await }
    ),
    flow!(
        "plugins.platforms.slack.adapter:_slack_json_post",
        |call, method: String, payload: Value, req_kw: Value| async move {
            let session = Live::argument(call, "session");
            let mut named = req_kw;
            let key = session.other("builtins:str.format");
            let key = key
                .part_of("", ("Bearer {}", session.given("token")))
                .await?;
            named["headers"] = json!({"Authorization": key, "Content-Type": "application/json"});
            named["json"] = payload;
            let address = [format!("https://slack.com/api/{method}")];
            let scope = session.open("post", address, named).await?;
            let read = async { scope.object()?.call::<Value>("json", ()).await };
            let done = read.await;
            scope.leave(done).await
        }
    ),
];

const HERE: &str = "plugins.platforms.slack.adapter:";

fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("{HERE}{name}"))
}

/// `slack` does not say what the problem is when the answer has no error.
fn error_in(answer: &Map<String, Value>) -> String {
    answer
        .get("error")
        .map_or_else(|| "unknown".to_owned(), str_of)
}

fn is_ok(answer: &Map<String, Value>, other: bool) -> bool {
    answer.get("ok").map_or(other, is_true)
}

/// The path in `(path, is_voice)`.
fn path_of(file: &Value) -> String {
    let path = members(file).and_then(|file| file.first());
    path.map_or_else(String::new, str_of)
}

struct Send {
    message: Option<String>,
    caption: Option<String>,
    files: Vec<Value>,
    thread: Value,
}

/// One key for each company. Nothing says which one is right, so the bot tries each.
async fn keys_of<'a>(app: &App<'a>) -> Step<Live<'a>> {
    let mut key = app.field("token").await?;
    if key.is_none() {
        let read = app.own("get_secret");
        key = filled(read.make("", ("SLACK_BOT_TOKEN", "")).await?).await?;
    }
    let key = match key {
        Some(key) => {
            let text = app.settings.other("builtins:str");
            json!(text.part_of("", [key]).await?)
        }
        None => "".into(),
    };
    let load = app.own("_load_slack_bot_tokens");
    load.part_of_named("", [key], json!({"quiet": true})).await
}

/// The chat with a person, and the key that can open it.
async fn chat_and_key<'a>(
    app: &App<'a>,
    keys: &Live<'a>,
    person: &str,
) -> Step<Option<(String, Live<'a>)>> {
    for place in 0..keys.length().await? {
        let key = keys.part_of("__getitem__", [place]).await?;
        let find = app.own("_resolve_slack_user_dm");
        let chat: Option<String> = find.call("", (&key, person)).await?;
        if let Some(chat) = chat {
            return Ok(Some((chat, key)));
        }
    }
    Ok(None)
}

impl Send {
    async fn go(self, app: App<'_>, mut chat: String) -> Step<Value> {
        let near = &app.settings;
        let keys = keys_of(&app).await?;
        let count = keys.length().await?;
        if count == 0 {
            let text = "Slack send failed: SLACK_BOT_TOKEN not configured";
            return app.not_sent(text).await;
        }
        let mut first = keys.part_of("__getitem__", [0]).await?;
        // Slack takes no person as a place for a message, so the bot opens the chat with the person first.
        if chat.starts_with(['U', 'W']) {
            let Some(found) = chat_and_key(&app, &keys, &chat).await? else {
                return Ok(json!({"error": format!(
                    "Slack user ID resolution failed for {chat} (conversations.open — check the bot's im:write scope)"
                )}));
            };
            (chat, first) = found;
        }
        let form = async |text: Option<String>| match text {
            Some(text) if !text.is_empty() => {
                app.own("_standalone_format_mrkdwn")
                    .call::<Option<String>>("", [text])
                    .await
            }
            text => Ok(text),
        };
        let text = form(self.message).await?;
        let caption = form(self.caption).await?;
        let extra = app.settings.other("builtins:getattr");
        let extra = extra.make("", (near, "extra", Value::Null)).await?;
        let previews: Value = app.own("_slack_unfurl_kwargs").call("", [extra]).await?;
        if !self.files.is_empty() {
            let files = near.given("media_files");
            let args = (first, &chat, files, self.thread, text, caption, previews);
            return app.own("_standalone_send_media").call("", args).await;
        }
        let Some(text) = text.filter(|text| !strip(text).is_empty()) else {
            tracing::debug!("[Slack] _standalone_send: skipping empty/whitespace message");
            return Ok(json!({"success": true, "platform": "slack", "skipped": "empty_text"}));
        };
        let Some(library) = aiohttp(&app).await? else {
            return app.problem(NO_AIOHTTP).await;
        };
        let work = async {
            let (all, one) = settings(near).await?;
            let session = super::session(&library, 30.0, all).await?;
            let talk = async {
                let make = app.own("_standalone_post_kwargs");
                let words: Value = make.call("", (&chat, text, previews, self.thread)).await?;
                let post = app.own("_slack_json_post");
                let mut problem = "unknown".to_owned();
                for place in 0..count {
                    let key = keys.part_of("__getitem__", [place]).await?;
                    let args = (session.object()?, key, "chat.postMessage", &words, &one);
                    let answer: Map<String, Value> = post.call("", args).await?;
                    if is_ok(&answer, false) {
                        return Ok(Ok(answer.get("ts").cloned().unwrap_or_default()));
                    }
                    problem = error_in(&answer);
                    if !OF_ANOTHER_COMPANY.contains(&problem.as_str()) {
                        break;
                    }
                }
                Ok(Err(problem))
            };
            let done = talk.await;
            session.leave(done).await
        };
        match except(work.await)? {
            Ok(Ok(id)) => Ok(json!({
                "success": true, "platform": "slack", "chat_id": chat, "message_id": id,
            })),
            Ok(Err(problem)) => app.problem(&format!("Slack API error: {problem}")).await,
            Err(error) => {
                let proxy = app.own("resolve_proxy_url").call("", ()).await?;
                let text = app.text_of(&error, proxy).await?;
                let left = near.other("gateway.platforms._shared:request_never_left");
                let named = json!({"nothing_sent": left.call::<bool>("", [&error]).await?});
                let text = format!("Slack send failed: {text}");
                app.own("send_error").call_named("", [text], named).await
            }
        }
    }
}

/// With one of these problems another key can be the right one.
const OF_ANOTHER_COMPANY: [&str; 6] = [
    "invalid_auth",
    "not_authed",
    "token_revoked",
    "account_inactive",
    "not_in_channel",
    "channel_not_found",
];

/// How a session of `aiohttp` uses the proxy, and how one request does.
async fn settings(near: &Live<'_>) -> Step<(Value, Value)> {
    let both = own(near, "_standalone_proxy_kwargs")
        .part_of("", ())
        .await?;
    Ok((both.value(0).await?, both.value(1).await?))
}

/// The text of an error without the password of the proxy.
async fn text_of(near: &Live<'_>, error: &HermesError, proxy: &Value) -> Step<String> {
    let text: Option<String> = own(near, "describe_proxy_error")
        .call("", (error, proxy))
        .await?;
    let text = text.filter(|text| !text.is_empty());
    Ok(text.unwrap_or_else(|| error.text()))
}

/// The chat of the bot with a person. The bot remembers it.
async fn chat_with(key: &Live<'_>, person: &str) -> Step<Value> {
    let known = own(key, "_slack_dm_cache");
    let name = key.other("builtins:str.format");
    let name = name.part_of("", ("{}:{}", key, person)).await?;
    if known.call("__contains__", [&name]).await? {
        return known.call("__getitem__", [name]).await;
    }
    let load = key.other("importlib:import_module");
    let library = match load.part_of("", ["aiohttp"]).await {
        Ok(library) => library,
        Err(error) if is_a(key, &error, &["builtins:ImportError"]).await? => {
            return Ok(Value::Null);
        }
        Err(error) => return Err(error),
    };
    let work = async {
        let (all, one) = settings(key).await?;
        let session = super::session(&library, 15.0, all).await?;
        let talk = async {
            let args = (
                session.object()?,
                key,
                "conversations.open",
                json!({"users": person}),
                one,
            );
            let answer: Map<String, Value> = own(key, "_slack_json_post").call("", args).await?;
            let id = answer.get("channel").and_then(|chat| chat.get("id"));
            if let Some(id) = id.filter(|id| is_ok(&answer, false) && is_true(id)) {
                known.call::<IgnoredAny>("__setitem__", (&name, id)).await?;
                own(key, "_trim_slack_dm_cache")
                    .call::<IgnoredAny>("", ())
                    .await?;
                return Ok(id.clone());
            }
            let problem = error_in(&answer);
            tracing::warn!("[Slack] conversations.open failed for {person}: {problem}");
            Ok(Value::Null)
        };
        let done = talk.await;
        session.leave(done).await
    };
    match except(work.await)? {
        Ok(chat) => Ok(chat),
        Err(error) => {
            let proxy = own(key, "resolve_proxy_url").call("", ()).await?;
            let text = text_of(key, &error, &proxy).await?;
            tracing::warn!("[Slack] conversations.open exception for {person}: {text}");
            Ok(Value::Null)
        }
    }
}

/// The client of the library of Slack and its proxy, or nothing when the library is not there.
async fn client_with<'a>(key: &Live<'a>) -> Step<Option<(Live<'a>, Value)>> {
    let load = key.other("importlib:import_module");
    let library = match load.part_of("", ["slack_sdk.web.async_client"]).await {
        Ok(library) => library,
        Err(error) if is_a(key, &error, &["builtins:ImportError"]).await? => return Ok(None),
        Err(error) => return Err(error),
    };
    let client = library
        .part_of_named("AsyncWebClient", (), json!({"token": key}))
        .await?;
    let proxy: Value = own(key, "resolve_proxy_url").call("", ()).await?;
    own(key, "_apply_slack_proxy")
        .call::<IgnoredAny>("", (&client, &proxy))
        .await?;
    Ok(Some((client, proxy)))
}

/// Sends one file. The result is the problem or the id of the message.
async fn upload(
    client: &Live<'_>,
    chat: &str,
    file: &str,
    text: &str,
    thread: &Live<'_>,
) -> Step<Result<Value, Value>> {
    let named = json!({"initial_comment": text, "thread_id": thread});
    let give = own(client, "_standalone_upload_file");
    // The answer has also the object of the library.
    let given = give.part_of_named("", (client, chat, file), named).await?;
    let problem: Value = given.call("get", ["error"]).await?;
    if is_true(&problem) {
        return Ok(Err(problem));
    }
    given.call("get", ["message_id"]).await.map(Ok)
}

/// Sends the text and each file. The text goes with the first file when Slack can do that.
async fn with_files(
    key: Live<'_>,
    chat: String,
    files: Vec<String>,
    text: Option<String>,
    caption: Option<String>,
    previews: Map<String, Value>,
) -> Step<Value> {
    let Some((client, proxy)) = client_with(&key).await? else {
        return Ok(json!({"error": concat!(
            "slack_sdk not installed. Run: pip install 'slack-sdk' ",
            "(required for Slack MEDIA delivery via send_message)"
        )}));
    };
    let thread = key.given("thread_id");
    let caption = caption.filter(|caption| !caption.is_empty());
    let post = async |text: &str| {
        let post = own(&key, "_standalone_post_text");
        let args = (&client, &chat, text, &previews, &thread);
        except(post.call::<Map<String, Value>>("", args).await)
    };
    // A text with a file cannot say how Slack shows a link, so such a text goes alone.
    let mut waits = caption.as_ref().filter(|_| previews.is_empty());
    let alone = if waits.is_some() {
        None
    } else {
        caption.as_ref().or(text.as_ref())
    };
    let alone = alone.filter(|text| !strip(text).is_empty());
    let send_error = own(&key, "send_error");
    let mut last = Value::Null;
    if let Some(text) = alone {
        match post(text).await? {
            Ok(answer) if is_ok(&answer, true) => {
                last = answer.get("ts").cloned().unwrap_or_default();
            }
            Ok(answer) => {
                let text = format!("Slack API error: {}", error_in(&answer));
                return send_error.call("", [text]).await;
            }
            Err(error) => {
                let text = format!(
                    "Slack send failed: {}",
                    text_of(&key, &error, &proxy).await?
                );
                return send_error.call("", [text]).await;
            }
        }
    }
    let mut warnings = Vec::new();
    let mut has_file = false;
    let mut keep = |id: Option<&Value>| {
        if let Some(id) = id.filter(|id| is_true(id)) {
            last = id.clone();
        }
    };
    for file in files {
        if !Path::new(&file).exists() {
            let warning = format!("Media file not found, skipping: {file}");
            tracing::warn!("[Slack] {warning}");
            warnings.push(warning);
            if let Some(text) = waits {
                match post(text).await? {
                    Ok(answer) if is_ok(&answer, true) => {
                        keep(answer.get("ts"));
                        waits = None;
                    }
                    Ok(_) => {}
                    Err(_) => {
                        tracing::warn!("[Slack] Caption-fallback send failed for missing media");
                    }
                }
            }
            continue;
        }
        let words = waits.map_or("", String::as_str);
        match except(upload(&client, &chat, &file, words, &thread).await)? {
            Ok(Err(problem)) => {
                warnings.push(format!("Failed to send media {file}: {}", str_of(&problem)));
            }
            Ok(Ok(id)) => {
                has_file = true;
                waits = None;
                keep(Some(&id));
            }
            Err(error) => {
                let text = text_of(&key, &error, &proxy).await?;
                let warning = format!("Failed to send media {file}: {text}");
                tracing::error!("[Slack] {warning}");
                warnings.push(warning);
            }
        }
    }
    let mut result = if last.is_null() && !has_file && alone.is_none() {
        json!({"error": "No deliverable text or media remained after processing"})
    } else {
        json!({"success": true, "platform": "slack", "chat_id": chat, "message_id": last})
    };
    if !warnings.is_empty() {
        result["warnings"] = json!(warnings);
    }
    Ok(result)
}
