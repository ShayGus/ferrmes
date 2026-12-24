//! One message to Discord over HTTP. Discord allows only some messages in a short time, so each one waits for its turn.

use std::path::Path;

use serde::{Deserialize, de::IgnoredAny};
use serde_json::{Map, Value, json};

use super::App;
use crate::gateway::{
    commands::step::{Step, except, is_a},
    python::{is_true, number, str_of, strip},
    rules::{
        HermesError, Rule,
        live::{Live, Scope},
        macros::{flow, plain},
        values::{Bytes, Tuple, members},
    },
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.discord.adapter:_standalone_send",
        |call,
         chat_id: Value,
         message: String,
         thread_id: Value,
         media_files: Option<Vec<Value>>,
         caption: Value| {
            let files = media_files.unwrap_or_default();
            let send = Send {
                chat: chat_id,
                thread: thread_id,
                message,
                files: files.iter().map(path_of).collect(),
                caption,
            };
            send.go(App::of(call, HERE))
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:_standalone_is_forum",
        |call, chat_id: Value| async move { is_forum(&Live::argument(call, "aiohttp"), &chat_id).await }
    ),
    flow!(
        "plugins.platforms.discord.adapter:_standalone_warn_missing_media",
        |_call, media_path: Value| async move { Step::Ok(missing(&str_of(&media_path))) }
    ),
    flow!(
        "plugins.platforms.discord.adapter:_probe_is_forum_cached",
        |call, chat_id: Value| async move {
            let known = Live::name(call, &format!("{HERE}{KNOWN}"));
            known.call::<Value>("get", [str_of(&chat_id)]).await
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:_remember_channel_is_forum",
        |call, chat_id: Value, is_forum: Value| async move {
            let known = Live::name(call, &format!("{HERE}{KNOWN}"));
            known
                .call::<()>("__setitem__", (str_of(&chat_id), is_true(&is_forum)))
                .await
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:_standalone_response_json_or_error",
        |call, error_prefix: String| async move {
            data_or_problem(&Live::argument(call, "resp"), &error_prefix).await
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:_standalone_read_json_limited",
        |call, limit_bytes: usize| async move {
            json_in(&Live::argument(call, "resp"), limit_bytes).await
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:_standalone_read_text_limited",
        |call, limit_bytes: usize| async move {
            let answer = Live::argument(call, "resp");
            match read(&answer, limit_bytes).await? {
                Body::Unknown => answer.call::<Value>("text", ()).await,
                Body::Cut(bytes) | Body::Whole(bytes) => Ok(json!(decode(&answer, bytes).await?)),
            }
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:_standalone_response_encoding",
        |call| async { encoding(&Live::argument(call, "resp")).await }
    ),
    plain!(
        "plugins.platforms.discord.standalone_rest:attachment_warnings",
        &[],
        |call, message: Map<String, Value>, expected: usize| unconfirmed(&message, expected)
    ),
    plain!(
        "plugins.platforms.discord.standalone_rest:forum_result",
        &[],
        |call, data: Map<String, Value>, chat_id: Value, expected: usize, warnings: Vec<Value>| {
            posted(&data, &chat_id, expected, warnings)
        }
    ),
    plain!(
        "plugins.platforms.discord.standalone_rest:_seconds",
        &[],
        |call, value: Value| seconds(&value)
    ),
    flow!(
        "plugins.platforms.discord.standalone_rest:api_url",
        |call, path: String| async move {
            let base = Live::name(call, "discord.http:Route.BASE");
            let base = match base.field::<String>("").await {
                Ok(base) => base,
                Err(error) if is_a(&base, &error, &["builtins:ImportError"]).await? => {
                    "https://discord.com/api/v10".to_owned()
                }
                Err(error) => return Err(error),
            };
            let (base, path) = (base.trim_end_matches('/'), path.trim_start_matches('/'));
            Ok(format!("{base}/{path}"))
        }
    ),
    flow!(
        "plugins.platforms.discord.standalone_rest:close_response",
        |call| async { close(&Live::argument(call, "resp")).await }
    ),
    flow!(
        "plugins.platforms.discord.standalone_rest:read_bytes_limited",
        |call, limit_bytes: usize| async move {
            let items = match read(&Live::argument(call, "resp"), limit_bytes).await? {
                Body::Unknown => (Value::Null, false),
                Body::Cut(bytes) => (json!(bytes), true),
                Body::Whole(bytes) => (json!(bytes), false),
            };
            Step::Ok(Tuple { items })
        }
    ),
    flow!(
        "plugins.platforms.discord.standalone_rest:_retry_after",
        |call| async {
            retry_after(
                &Live::argument(call, "resp"),
                &Live::argument(call, "headers"),
            )
            .await
        }
    ),
    flow!(
        "plugins.platforms.discord.standalone_rest:post_paced",
        |call, url: String, error_prefix: String, kwargs: Value| async move {
            let post = Post {
                session: Live::argument(call, "session"),
                form: Live::optional(call, "form"),
                address: &url,
                named: kwargs,
            };
            for attempt in 0..=MOST_TRIES {
                if let Some(answer) = post.one(attempt == MOST_TRIES, &error_prefix).await? {
                    return Ok(answer);
                }
            }
            Err(HermesError::new("builtins:AssertionError", "unreachable"))
        }
    ),
];

const HERE: &str = "plugins.platforms.discord.adapter:";
const REST: &str = "plugins.platforms.discord.standalone_rest:";
/// Which chats are a forum. The program remembers it.
const KNOWN: &str = "_DISCORD_CHANNEL_TYPE_PROBE_CACHE";
/// How often the bot asks again when Discord says that it wrote too much.
const MOST_TRIES: usize = 5;
/// The most bytes of a refusal that the bot reads.
const MOST_OF_REFUSAL: usize = 8 * 1024;
/// The number of Discord for a forum.
const FORUM: i64 = 15;

fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("{HERE}{name}"))
}

/// The path in `(path, is_voice)`.
fn path_of(file: &Value) -> String {
    let path = members(file).and_then(|file| file.first());
    path.map_or_else(String::new, str_of)
}

fn missing(path: &str) -> String {
    let warning = format!("Media file not found, skipping: {path}");
    tracing::warn!("{warning}");
    warning
}

/// The start of an answer.
enum Body {
    /// Not a stream. Then the answer reads itself.
    Unknown,
    Cut(Bytes),
    Whole(Bytes),
}

/// Reads at most this many bytes of an answer.
async fn read(answer: &Live<'_>, most: usize) -> Step<Body> {
    let get = answer.other("builtins:getattr");
    let content = get.make("", (answer, "content", Value::Null)).await?;
    let Some(content) = content else {
        return Ok(Body::Unknown);
    };
    let reader = get.make("", (content, "read", Value::Null)).await?;
    let is_stream = answer.other("inspect:iscoroutinefunction");
    let (Some(reader), true) = (&reader, is_stream.call("", [&reader]).await?) else {
        return Ok(Body::Unknown);
    };
    let mut bytes = Vec::new();
    while bytes.len() <= most {
        let next: Value = match reader.call("", [most + 1 - bytes.len()]).await {
            Ok(next) => next,
            Err(error) if is_a(answer, &error, &NO_STREAM).await? => return Ok(Body::Unknown),
            Err(error) => return Err(error),
        };
        if !is_true(&next) {
            break;
        }
        match (next.as_str(), Bytes::deserialize(&next)) {
            (Some(text), _) => bytes.extend_from_slice(text.as_bytes()),
            (None, Ok(next)) => bytes.extend(next.0),
            (None, Err(_)) => return Ok(Body::Unknown),
        }
    }
    if bytes.len() <= most {
        return Ok(Body::Whole(Bytes(bytes)));
    }
    let close = answer.other(&format!("{REST}close_response"));
    close.call::<IgnoredAny>("", [answer]).await?;
    bytes.truncate(most);
    Ok(Body::Cut(Bytes(bytes)))
}

/// These errors say that it only looked like a stream.
const NO_STREAM: [&str; 2] = ["builtins:TypeError", "builtins:AttributeError"];

async fn close(answer: &Live<'_>) -> Step<()> {
    let get = answer.other("builtins:getattr");
    for name in ["close", "release"] {
        let end: Value = json!(get.make("", (answer, name, Value::Null)).await?);
        if answer.function("builtins:callable", [end]).await? {
            return answer.call::<IgnoredAny>(name, ()).await.map(|_| ());
        }
    }
    Ok(())
}

/// The name of the code of the letters, such as `utf-8`.
async fn encoding(answer: &Live<'_>) -> Step<String> {
    let usual = "utf-8".to_owned();
    let get = answer.other("builtins:getattr");
    let name: Value = json!(get.make("", (answer, "get_encoding", Value::Null)).await?);
    if !answer.function::<bool>("builtins:callable", [name]).await? {
        return Ok(usual);
    }
    let name = except(answer.call::<Option<String>>("get_encoding", ()).await)?;
    Ok(name
        .ok()
        .flatten()
        .filter(|name| !name.is_empty())
        .unwrap_or(usual))
}

async fn decode(answer: &Live<'_>, bytes: Bytes) -> Step<String> {
    let name: String = own(answer, "_standalone_response_encoding")
        .call("", [answer])
        .await?;
    answer
        .function("builtins:bytes.decode", (bytes, name, "replace"))
        .await
}

/// The data of an answer. A list or a text counts as empty.
async fn json_in(answer: &Live<'_>, most: usize) -> Step<Value> {
    let bytes = match read(answer, most).await? {
        Body::Unknown => return Ok(json!(answer.make("json", ()).await?)),
        Body::Cut(_) => {
            let text = format!("Discord API JSON response exceeds {most} bytes");
            return Err(HermesError::new("builtins:ValueError", text));
        }
        Body::Whole(bytes) if bytes.0.is_empty() => return Ok(json!({})),
        Body::Whole(bytes) => bytes,
    };
    let text = decode(answer, bytes).await?;
    // The data stays in Python, so nothing in it has a meaning for Rust.
    let data = answer.made_by("json:loads", [text]).await?;
    match data {
        Some(data) if data.is_one_of(&["builtins:dict"]).await? => Ok(json!(data)),
        _ => Ok(json!({})),
    }
}

/// `(data, None)`, or `(None, problem)`.
async fn data_or_problem(answer: &Live<'_>, start: &str) -> Step<Tuple<(Value, Value)>> {
    let status: i64 = answer.field("status").await?;
    if matches!(status, 200 | 201) {
        let most = own(answer, "_DISCORD_STANDALONE_JSON_BODY_LIMIT_BYTES");
        let read = own(answer, "_standalone_read_json_limited");
        let data = json!(read.make("", (answer, most)).await?);
        return Ok(Tuple {
            items: (data, Value::Null),
        });
    }
    let most = own(answer, "_DISCORD_STANDALONE_ERROR_BODY_LIMIT_BYTES");
    let read = own(answer, "_standalone_read_text_limited");
    let body: String = read.call("", (answer, most)).await?;
    // With such a number Discord says no, so nothing is in the chat.
    let named = json!({"nothing_sent": (400..500).contains(&status)});
    let text = format!("{start} ({status}): {body}");
    let problem = own(answer, "send_error")
        .call_named("", [text], named)
        .await?;
    Ok(Tuple {
        items: (Value::Null, problem),
    })
}

/// Discord can take a text without its files.
fn unconfirmed(message: &Map<String, Value>, expected: usize) -> Vec<&'static str> {
    let has_id = |file: &Value| file.get("id").is_some_and(is_true);
    let files = message.get("attachments").and_then(Value::as_array);
    let is_sure = files.is_some_and(|files| files.len() >= expected && files.iter().all(has_id));
    if expected == 0 || is_sure {
        Vec::new()
    } else {
        vec!["Discord did not confirm all attachments"]
    }
}

/// The result of a new post in a forum. The answer has the first message of the post inside.
fn posted(
    data: &Map<String, Value>,
    chat: &Value,
    files: usize,
    mut warnings: Vec<Value>,
) -> Value {
    let thread = data.get("id").cloned().unwrap_or_default();
    let first = data
        .get("message")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    warnings.extend(unconfirmed(&first, files).into_iter().map(Value::from));
    let id = first.get("id").unwrap_or(&thread);
    let mut result = json!({
        "success": true, "platform": "discord", "chat_id": chat, "thread_id": thread, "message_id": id,
    });
    if !warnings.is_empty() {
        result["warnings"] = warnings.into();
    }
    result
}

/// A time to wait: at most a minute, and a second when Discord did not say a number.
fn seconds(value: &Value) -> f64 {
    let number = match value {
        Value::String(text) => strip(text).parse().ok(),
        value => number(value),
    };
    match number {
        Some(number) if f64::is_nan(number) => 0.0,
        Some(number) => number.clamp(0.0, 60.0),
        None => 1.0,
    }
}

/// How long Discord wants the bot to wait.
async fn retry_after(answer: &Live<'_>, headers: &Live<'_>) -> Step<Value> {
    let in_headers: Value = headers.call("get", ["Retry-After"]).await?;
    let known = match read(answer, MOST_OF_REFUSAL).await? {
        Body::Cut(_) => return Ok(in_headers),
        Body::Whole(bytes) => Some(json!(bytes)),
        Body::Unknown => None,
    };
    let work = async {
        let bytes = match known {
            Some(bytes) => bytes,
            None => json!(answer.make("read", ()).await?),
        };
        let has_text = answer.function("builtins:bool", [&bytes]).await?;
        let text = if has_text { bytes } else { "{}".into() };
        let data = answer.other("json:loads").part_of("", [text]).await?;
        data.call::<Value>("get", ("retry_after", &in_headers))
            .await
    };
    match work.await {
        Ok(wait) => Ok(wait),
        Err(error) if is_a(answer, &error, &NO_JSON).await? => {
            let wait = str_of(&in_headers);
            tracing::debug!("Discord 429 body unreadable; waiting Retry-After {wait}");
            Ok(in_headers)
        }
        Err(error) => Err(error),
    }
}

const NO_JSON: [&str; 2] = ["builtins:ValueError", "builtins:AttributeError"];

/// Something that goes to Discord. Discord can want to have it again.
struct Post<'a, 'b> {
    session: Live<'a>,
    /// Makes a body with files. Such a body is empty after one request.
    form: Option<Live<'a>>,
    address: &'b str,
    named: Value,
}

impl Post<'_, '_> {
    /// Sends it once. There is no result when the bot must wait and try again.
    async fn one(&self, is_last: bool, start: &str) -> Step<Option<Value>> {
        let own = |name: &str| self.session.other(&format!("{REST}{name}"));
        let now = own("time.monotonic");
        let free: f64 = own("_bucket_open_at")
            .call("get", (self.address, 0.0))
            .await?;
        let wait = free - now.call::<f64>("", ()).await?;
        if wait > 0.0 {
            own("asyncio.sleep").call::<IgnoredAny>("", [wait]).await?;
        }
        let wait_for = async |value: Value| {
            let free = now.call::<f64>("", ()).await? + seconds(&value);
            own("_bucket_open_at")
                .call::<IgnoredAny>("__setitem__", (self.address, free))
                .await
        };
        let send = async |body: Option<Live<'_>>| {
            let mut named = self.named.clone();
            if let Some(body) = body {
                named["data"] = json!(body);
            }
            let scope = self.session.open("post", [self.address], named).await?;
            let read = async {
                let answer = scope.object()?;
                let get = answer.other("builtins:getattr");
                let headers = get.make("", (&answer, "headers", Value::Null)).await?;
                let none = json!({});
                let headers = match super::filled(headers).await? {
                    Some(headers) => headers,
                    None => answer.other("builtins:dict").part_of("", [none]).await?,
                };
                let left: Value = headers.call("get", ("X-RateLimit-Remaining", "")).await?;
                if str_of(&left) == "0" {
                    wait_for(headers.call("get", ["X-RateLimit-Reset-After"]).await?).await?;
                }
                if answer.field::<i64>("status").await? == 429 && !is_last {
                    let wait = own("_retry_after").call("", (&answer, headers)).await?;
                    wait_for(wait).await?;
                    return Ok(None);
                }
                let read = self.session.given("read");
                Ok(Some(json!(read.make("", (answer, start)).await?)))
            };
            let done = read.await;
            scope.leave(done).await
        };
        let Some(form) = &self.form else {
            return send(None).await;
        };
        let scope = form.open("", (), json!({})).await?;
        let done = match scope.object() {
            Ok(body) => send(Some(body)).await,
            Err(error) => Err(error),
        };
        scope.leave(done).await
    }
}

/// Whether the chat is a forum. A forum takes no message, only a new post.
async fn is_forum(library: &Live<'_>, chat: &Value) -> Step<bool> {
    let look = library.other("gateway.channel_directory:lookup_channel_type");
    let kind = except(look.call::<Option<String>>("", ("discord", chat)).await)?;
    if let Ok(Some(kind)) = kind {
        return Ok(kind == "forum");
    }
    let known: Option<bool> = own(library, "_probe_is_forum_cached")
        .call("", [chat])
        .await?;
    if let Some(known) = known {
        return Ok(known);
    }
    let mut is_forum = false;
    let ask = async {
        let address = format!("channels/{}", str_of(chat));
        let address: String = own(library, "_rest_url").call("", [address]).await?;
        let all: Value = library.given("sess_kw").field("").await?;
        let session = super::session(library, 15.0, all).await?;
        let talk = async {
            let mut named: Value = library.given("req_kw").field("").await?;
            named["headers"] = json!(library.given("json_headers"));
            let scope = session.object()?.open("get", [address], named).await?;
            let read = async {
                let answer = scope.object()?;
                if answer.field::<i64>("status").await? == 200 {
                    let most = own(library, "_DISCORD_STANDALONE_JSON_BODY_LIMIT_BYTES");
                    let read = own(library, "_standalone_read_json_limited");
                    let about = read.part_of("", (answer, most)).await?;
                    is_forum = about.call::<Value>("get", ["type"]).await? == json!(FORUM);
                    let keep = own(library, "_remember_channel_is_forum");
                    keep.call::<IgnoredAny>("", (chat, is_forum)).await?;
                }
                Ok(())
            };
            let done = read.await;
            scope.leave(done).await
        };
        let done = talk.await;
        session.leave(done).await
    };
    if let Err(error) = except(ask.await)? {
        let text = error.text();
        tracing::debug!("Failed to probe channel type for {}: {text}", str_of(chat));
    }
    Ok(is_forum)
}

struct Send {
    chat: Value,
    thread: Value,
    message: String,
    files: Vec<String>,
    caption: Value,
}

impl Send {
    async fn go(self, app: App<'_>) -> Step<Value> {
        let Some(library) = super::aiohttp(&app).await? else {
            return app.problem(super::NO_AIOHTTP).await;
        };
        let mut key = without_spaces(app.field("token").await?).await?;
        if key.is_none() {
            let read = library.other("agent.secret_scope:get_secret");
            let found = read.make("", ("DISCORD_BOT_TOKEN", "")).await?;
            key = without_spaces(super::filled(found).await?).await?;
        }
        let Some(key) = key else {
            return app
                .not_sent("Discord standalone send: DISCORD_BOT_TOKEN is not set")
                .await;
        };
        let find = json!({"platform_env_var": "DISCORD_PROXY"});
        let proxy: Value = app
            .base("resolve_proxy_url")
            .call_named("", (), find)
            .await?;
        let mut last = None;
        let work = async {
            let (all, one) = app.with_proxy(&proxy).await?;
            let head = app
                .settings
                .other("builtins:str.format")
                .part_of("", ("Bot {}", key));
            let head = json!({"Authorization": head.await?});
            let paths = self.files.clone();
            let to = Connection {
                app: &app,
                library,
                proxy: &proxy,
                all,
                one,
                head,
            };
            self.all(&to, &paths, &mut last).await
        };
        let error = match except(work.await)? {
            Ok(answer) => return Ok(answer),
            Err(error) => error,
        };
        let shown: Option<String> = app
            .base("describe_proxy_error")
            .call("", (&error, &proxy))
            .await?;
        let shown = shown.filter(|text| !text.is_empty());
        tracing::error!(
            "Discord standalone send failed{}",
            shown
                .as_ref()
                .map_or_else(String::new, |text| format!(": {text}"))
        );
        let text = shown.unwrap_or_else(|| format!("{}: {}", error.class_name(), error.text()));
        let left = library_check(&app, &error).await?;
        let named = json!({"nothing_sent": last.is_none() && left});
        let text = format!("Discord send failed: {text}");
        app.own("send_error").call_named("", [text], named).await
    }

    async fn all(
        &self,
        to: &Connection<'_, '_>,
        paths: &[String],
        last: &mut Option<Value>,
    ) -> Step<Value> {
        let place = if is_true(&self.thread) {
            &self.thread
        } else {
            let head = to.head_of_json();
            let args = (&to.library, &self.chat, head, &to.all, &to.one);
            if to.app.own("_standalone_is_forum").call("", args).await? {
                return self.as_post(to, paths).await;
            }
            &self.chat
        };
        let address = to
            .address(format!("channels/{}/messages", str_of(place)))
            .await?;
        let mut warnings = Vec::new();
        let session = to.open(30.0).await?;
        let talk = async {
            let to = Place {
                to,
                session: session.object()?,
                address,
                start: "Discord API error",
            };
            if !strip(&self.message).is_empty() || paths.is_empty() {
                match to.text(json!({"content": self.message})).await? {
                    Ok(answer) => *last = Some(answer.id().await?),
                    Err(problem) => return Ok(Some(problem)),
                }
            }
            // The text of a file goes with the first file, or alone when that file is not there.
            let mut caption = Some(&self.caption).filter(|caption| is_true(caption));
            for path in paths {
                if !Path::new(path).exists() {
                    warnings.push(to.missing(path).await?);
                    if let Some(text) = caption {
                        match except(to.text(json!({"content": text})).await)? {
                            Ok(Ok(answer)) => {
                                *last = Some(answer.id().await?);
                                caption = None;
                            }
                            Ok(Err(_)) => {}
                            Err(_) => tracing::warn!(
                                "Discord caption-fallback send failed for missing media"
                            ),
                        }
                    }
                    continue;
                }
                let text = caption.take().map(|text| json!({"content": text}));
                let problem = match except(self.file(&to, path, text).await)? {
                    Ok(Ok((id, more))) => {
                        *last = Some(id);
                        warnings.extend(more);
                        continue;
                    }
                    Ok(Err(problem)) => str_of(&problem["error"]),
                    Err(error) => to.text_of(&error).await?,
                };
                let warning = to
                    .problem(&format!("Failed to send media {path}: {problem}"))
                    .await?;
                let warning = str_of(&warning["error"]);
                tracing::error!("{warning}");
                warnings.push(warning);
            }
            Ok(None)
        };
        let done = talk.await;
        if let Some(problem) = session.leave(done).await? {
            return Ok(problem);
        }
        let mut result = match last {
            Some(id) => json!({
                "success": true, "platform": "discord", "chat_id": self.chat, "message_id": id,
            }),
            None => {
                let text = "No deliverable text or media remained after processing";
                to.app.problem(text).await?
            }
        };
        if !warnings.is_empty() {
            result["warnings"] = json!(warnings);
        }
        Ok(result)
    }

    /// Sends one file. The result is the id of the message, and what Discord did not confirm.
    async fn file(
        &self,
        to: &Place<'_, '_, '_>,
        path: &str,
        text: Option<Value>,
    ) -> Step<Result<(Value, Vec<String>), Value>> {
        let answer = match to
            .files(text, json!([("files[0]", path, name_of(path))]))
            .await?
        {
            Ok(answer) => answer,
            Err(problem) => return Ok(Err(problem)),
        };
        let check = to.to.app.own("attachment_warnings");
        let warnings = check.call("", (&answer.data, 1)).await?;
        Ok(Ok((answer.id().await?, warnings)))
    }

    /// Makes a new post in a forum, with the text and all files.
    async fn as_post(&self, to: &Connection<'_, '_>, paths: &[String]) -> Step<Value> {
        let name = to.app.own("_derive_forum_thread_name");
        let name: String = name.call("", [&self.message]).await?;
        let address = to
            .address(format!("channels/{}/threads", str_of(&self.chat)))
            .await?;
        let mut warnings = Vec::new();
        let mut files = Vec::new();
        for path in paths {
            if Path::new(path).exists() {
                files.push(path);
            } else {
                let warn = to.app.own("_standalone_warn_missing_media");
                warnings.push(warn.call::<String>("", [path]).await?);
            }
        }
        let session = to.open(60.0).await?;
        let talk = async {
            let start = "Discord forum thread creation error";
            let to = Place {
                to,
                session: session.object()?,
                address,
                start,
            };
            if files.is_empty() {
                return to
                    .text(json!({"name": name, "message": {"content": self.message}}))
                    .await;
            }
            let about = |(place, path): (usize, &&String)| json!({"id": place.to_string(), "filename": name_of(path)});
            let about: Vec<Value> = files.iter().enumerate().map(about).collect();
            let text = if is_true(&self.caption) {
                &self.caption
            } else {
                &json!(self.message)
            };
            let first = json!({"content": text, "attachments": about});
            let bodies = files.iter().enumerate();
            let bodies =
                bodies.map(|(place, path)| (format!("files[{place}]"), path, name_of(path)));
            let bodies = json!(bodies.collect::<Vec<_>>());
            match except(
                to.files(Some(json!({"name": name, "message": first})), bodies)
                    .await,
            )? {
                Ok(answer) => Ok(answer),
                Err(error) => {
                    let text = to.text_of(&error).await?;
                    let text = format!("Discord forum thread upload failed: {text}");
                    Ok(Err(to.problem(&text).await?))
                }
            }
        };
        let done = talk.await;
        match session.leave(done).await? {
            Ok(answer) => {
                let args = (answer.data, &self.chat, files.len(), warnings);
                to.app.own("forum_result").call("", args).await
            }
            Err(problem) => Ok(problem),
        }
    }
}

/// The last part of a path, as `os.path.basename` gives it.
fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Whether the request did not leave this computer.
async fn library_check(app: &App<'_>, error: &HermesError) -> Step<bool> {
    let left = app
        .settings
        .other("gateway.platforms._shared:request_never_left");
    left.call("", [error]).await
}

async fn without_spaces(key: Option<Live<'_>>) -> Step<Option<Live<'_>>> {
    match key {
        Some(key) => super::filled(key.make("strip", ()).await?).await,
        None => Ok(None),
    }
}

/// How the bot reaches Discord.
struct Connection<'a, 'b> {
    app: &'b App<'a>,
    library: Live<'a>,
    proxy: &'b Value,
    /// The proxy for a session of `aiohttp`, and for one request.
    all: Value,
    one: Value,
    /// It has the key, which stays in Python.
    head: Value,
}

impl<'a> Connection<'a, '_> {
    fn head_of_json(&self) -> Value {
        let mut head = self.head.clone();
        head["Content-Type"] = "application/json".into();
        head
    }

    async fn address(&self, path: String) -> Step<String> {
        self.app.own("_rest_url").call("", [path]).await
    }

    async fn open(&self, seconds: f64) -> Step<Scope<'a>> {
        super::session(&self.library, seconds, self.all.clone()).await
    }
}

/// One address of Discord.
struct Place<'a, 'b, 'c> {
    to: &'c Connection<'a, 'b>,
    session: Live<'a>,
    address: String,
    /// The start of the text of a problem.
    start: &'static str,
}

/// What Discord made.
struct Made<'a> {
    data: Live<'a>,
}

impl Made<'_> {
    async fn id(&self) -> Step<Value> {
        self.data.call("get", ["id"]).await
    }
}

impl<'a> Place<'a, '_, '_> {
    async fn text(&self, body: Value) -> Step<Result<Made<'a>, Value>> {
        self.send(json!({"json": body}), self.to.head_of_json())
            .await
    }

    async fn files(&self, body: Option<Value>, files: Value) -> Step<Result<Made<'a>, Value>> {
        let make = self.to.app.own("_multipart");
        let form = make.part_of("", (&self.to.library, body, files)).await?;
        self.send(json!({"form": form}), self.to.head.clone()).await
    }

    async fn send(&self, mut named: Value, head: Value) -> Step<Result<Made<'a>, Value>> {
        if let (Some(named), Some(one)) = (named.as_object_mut(), self.to.one.as_object()) {
            named.insert("headers".to_owned(), head);
            named.extend(one.clone());
        }
        let read = self.to.app.own("_standalone_response_json_or_error");
        let post = self.to.app.own("_post_paced");
        let args = (&self.session, &self.address, read, self.start);
        let both = post.part_of_named("", args, named).await?;
        let problem: Value = both.value(1).await?;
        if is_true(&problem) {
            return Ok(Err(problem));
        }
        Ok(Ok(Made {
            data: both.part_of("__getitem__", [0]).await?,
        }))
    }

    async fn missing(&self, path: &str) -> Step<String> {
        self.to
            .app
            .own("_standalone_warn_missing_media")
            .call("", [path])
            .await
    }

    async fn text_of(&self, error: &HermesError) -> Step<String> {
        self.to.app.text_of(error, self.to.proxy.clone()).await
    }

    async fn problem(&self, text: &str) -> Step<Value> {
        self.to.app.problem(text).await
    }
}
