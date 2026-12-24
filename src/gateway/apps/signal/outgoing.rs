//! What the bot sends through `signal-cli`: texts, files, reactions, and that it is typing.

use serde_json::{Map, Value, json};

use super::{
    files::{self, Picture},
    limits::{is_limit, longest, wait_of, words},
    people, text,
};
use crate::gateway::{
    apps::kit::{failed, is_set, sent},
    commands::step::{Step, except},
    python::{first_letters, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, Items, Set, Truth, Tuple, is_true, is_word},
    },
};

/// A function of the chat app.
macro_rules! app {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.signal.adapter:SignalAdapter.", $name),
            |call $(, $param: $type)*| async move {
                let $bot = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    app!("_rpc", |bot,
                  method: String,
                  params: Value,
                  rpc_id: Option<Value>,
                  log_failures: Value,
                  raise_on_rate_limit: Value,
                  timeout: Value| async {
        let ask = Ask {
            method: &method,
            params,
            id: rpc_id,
            is_quiet: !is_true(&log_failures),
            tells_limits: is_true(&raise_on_rate_limit),
            timeout,
        };
        ask.send(bot).await
    }),
    plain!(
        "plugins.platforms.signal.adapter:SignalAdapter.format_message",
        &[],
        |call, content: Value| content
    ),
    plain!(
        "plugins.platforms.signal.adapter:SignalAdapter._validate_send_result",
        &[],
        |call, result: Value| {
            let problem = problem(&result);
            Tuple {
                items: (problem.is_none(), problem),
            }
        }
    ),
    app!(
        "_rpc_send",
        |bot, params: Value, fail_error: String| async {
            Ok(Tuple {
                items: match deliver(bot, params, &fail_error).await? {
                    Ok(result) => (result, Value::Null),
                    Err(refused) => (Value::Null, refused),
                },
            })
        }
    ),
    app!("send", |bot, chat_id: String, content: Option<String>| {
        send(bot, chat_id, content)
    }),
    app!("send_typing", |bot, chat_id: String| typing(bot, &chat_id)),
    app!("send_multiple_images", |bot,
                                  chat_id: String,
                                  images: Option<
        Items<Items<Value>>,
    >| {
        send_images(bot, chat_id, images)
    }),
    app!(
        "_send_attachment_batch",
        |bot, params: Value, n: i32, label: String| {
            send_batch(bot, bot.given("scheduler"), params, n, label)
        }
    ),
    app!(
        "_notify_batch_pacing",
        |bot, chat_id: String, next_batch_idx: usize, total_batches: usize, wait_s: f64| {
            tell_wait(bot, chat_id, next_batch_idx, total_batches, wait_s)
        }
    ),
    app!(
        "send_image",
        |bot, chat_id: String, image_url: String, caption: Option<String>| async {
            bot.call::<Value>("_stop_typing_indicator", [&chat_id])
                .await?;
            Ok(match files::picture(bot, &image_url).await? {
                Picture::File(path) => {
                    let problem = "RPC send with attachment failed";
                    send_file(bot, &chat_id, &path, caption, problem).await?
                }
                Picture::NotLoaded(error) => {
                    let error = error.text();
                    tracing::warn!("Signal: failed to download image: {error}");
                    failed(error)
                }
                Picture::Missing => failed("Image file not found"),
                Picture::TooLarge(size) => failed(format!("Image too large ({size} bytes)")),
            })
        }
    ),
    app!("_send_file", |bot,
                        chat_id: String,
                        file_path: String,
                        caption: Option<String>,
                        fail_error: String| async {
        send_file(bot, &chat_id, &file_path, caption, &fail_error).await
    }),
    app!(
        "_send_attachment",
        |bot, chat_id: String, file_path: String, media_label: String, caption: Option<String>| {
            attach(bot, chat_id, file_path, media_label, caption)
        }
    ),
    app!(
        "send_document",
        |bot, chat_id: String, file_path: String, caption: Option<String>| {
            attach(bot, chat_id, file_path, "File".to_owned(), caption)
        }
    ),
    app!(
        "send_image_file",
        |bot, chat_id: String, image_path: String, caption: Option<String>| {
            attach(bot, chat_id, image_path, "Image".to_owned(), caption)
        }
    ),
    app!(
        "send_voice",
        |bot, chat_id: String, audio_path: String, caption: Option<String>| {
            attach(bot, chat_id, audio_path, "Audio".to_owned(), caption)
        }
    ),
    app!(
        "send_video",
        |bot, chat_id: String, video_path: String, caption: Option<String>| {
            attach(bot, chat_id, video_path, "Video".to_owned(), caption)
        }
    ),
    app!("_stop_typing_indicator", |bot, chat_id: String| {
        stop_typing(bot, chat_id)
    }),
    app!("stop_typing", |bot, chat_id: String| async {
        bot.call::<Value>("_stop_typing_indicator", [chat_id])
            .await?;
        Ok(())
    }),
    app!(
        "_send_reaction_rpc",
        |bot, chat_id: String, params: Dict| async { react(bot, &chat_id, params.0).await }
    ),
    app!(
        "send_reaction",
        |bot, chat_id: String, emoji: String, target_author: Value, target_timestamp: Value| async {
            let reaction = json!({
                "account": bot.field::<Value>("account").await?, "emoji": emoji, "targetAuthor": target_author,
                "targetTimestamp": target_timestamp,
            });
            let is_sent = react(bot, &chat_id, map(reaction)).await?;
            if !is_sent {
                let chat = first_letters(&chat_id, 20);
                tracing::debug!("Signal: sendReaction failed (chat={chat}, emoji={emoji})");
            }
            Ok(is_sent)
        }
    ),
    app!(
        "remove_reaction",
        |bot, chat_id: String, target_author: Value, target_timestamp: Value| async {
            let reaction = json!({
                "account": bot.field::<Value>("account").await?, "emoji": "", "targetAuthor": target_author,
                "targetTimestamp": target_timestamp, "remove": true,
            });
            react(bot, &chat_id, map(reaction)).await
        }
    ),
    app!("_extract_reaction_target", |bot| async {
        target_of(&bot.given("event")).await
    }),
    app!("_reactions_enabled", |bot| async {
        reacts(bot, bot.given_or_none("event").as_ref()).await
    }),
    app!("on_processing_start", |bot| async {
        let event = bot.given("event");
        if reacts(bot, Some(&event)).await?
            && let Some(Tuple { items: (who, time) }) = target_of(&event).await?
        {
            let chat: Value = event.field("source.chat_id").await?;
            let eyes: Value = bot.call("send_reaction", (chat, "👀", who, time)).await?;
            event.set(EYES, eyes).await?;
        }
        Ok(())
    }),
    app!("on_processing_complete", |bot, outcome: Value| async {
        let event = bot.given("event");
        // The eyes stay when somebody stopped the work.
        if is_word(&outcome, "cancelled") || !event.is_on(EYES).await? {
            return Ok(());
        }
        let Some(Tuple { items: (who, time) }) = target_of(&event).await? else {
            return Ok(());
        };
        let chat: Value = event.field("source.chat_id").await?;
        bot.call::<Value>("remove_reaction", (&chat, &who, &time))
            .await?;
        let sign = [("success", "✅"), ("failure", "❌")]
            .into_iter()
            .find(|(word, _)| is_word(&outcome, word));
        if reacts(bot, Some(&event)).await?
            && let Some((_, sign)) = sign
        {
            bot.call::<Value>("send_reaction", (chat, sign, who, time))
                .await?;
        }
        Ok(())
    }),
    app!("get_chat_info", |bot, chat_id: String| async {
        if chat_id.starts_with("group:") {
            return Ok(json!({"name": chat_id, "type": "group", "chat_id": chat_id}));
        }
        let account: Value = bot.field("account").await?;
        let ask = json!({"account": account, "contactAddress": chat_id});
        let person: Value = bot.call("_rpc", ("getContact", ask)).await?;
        let mut names = ["name", "profileName"].iter();
        let name = names.find_map(|name| person.get(*name).filter(|name| is_true(name)));
        let name = name.cloned().unwrap_or_else(|| json!(chat_id));
        Ok(json!({"name": name, "type": "dm", "chat_id": chat_id}))
    }),
];

const SLEEP: &str = "plugins.platforms.signal.adapter:asyncio.sleep";
const TIMER: &str = "plugins.platforms.signal.adapter:time.monotonic";
const LIMIT: &str = "plugins.platforms.signal.signal_rate_limit:SignalRateLimitError";
/// The first try and one more.
const TRIES: i32 = 2;
/// The most files of one message.
const FILES: usize = 32;
/// A longer wait is worth a message to the person.
const LONG_WAIT: f64 = 10.0;
/// After so many problems in a row the bot does not say any more that it is typing, for some time.
const MOST_PROBLEMS: i32 = 3;
const PROBLEMS: &str = "_typing_failures";
const PAUSES: &str = "_typing_skip_until";
/// Whether the bot put its eyes on a message.
const EYES: &str = "_signal_eyes_sent";

fn map(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

async fn timer(bot: &Live<'_>) -> Step<f64> {
    bot.function(TIMER, ()).await
}

/// One order for `signal-cli`.
struct Ask<'a> {
    method: &'a str,
    params: Value,
    id: Option<Value>,
    /// The log has a problem only at its lowest level.
    is_quiet: bool,
    /// The caller wants an error when the server has a limit.
    tells_limits: bool,
    timeout: Value,
}

impl Ask<'_> {
    /// The answer, or `None` after a problem.
    async fn send(self, bot: &Live<'_>) -> Step<Value> {
        if !bot.is_on("client").await? {
            tracing::warn!("Signal: RPC called but client not connected");
            return Ok(Value::Null);
        }
        match except(self.exchange(bot).await)? {
            Err(error) if error.is(LIMIT) => Err(error),
            Err(error) => {
                let error = error.text();
                self.log(&format!("Signal RPC {} failed: {error}", self.method));
                Ok(Value::Null)
            }
            done => done,
        }
    }

    fn log(&self, text: &str) {
        if self.is_quiet {
            tracing::debug!("{text}");
        } else {
            tracing::warn!("{text}");
        }
    }

    async fn exchange(&self, bot: &Live<'_>) -> Step<Value> {
        let id = match &self.id {
            Some(id) => id.clone(),
            None => new_id(bot, self.method).await?,
        };
        let order =
            json!({"jsonrpc": "2.0", "method": self.method, "params": self.params, "id": id});
        let url = format!("{}/api/v1/rpc", bot.field::<String>("http_url").await?);
        let named = json!({"json": order, "timeout": self.timeout});
        let answer = bot.part_of_named("client.post", [url], named).await?;
        answer.call::<Value>("raise_for_status", ()).await?;
        // The answer can be a large file, so it stays in Python.
        let data = answer.part_of("json", ()).await?;
        if data.call::<bool>("__contains__", ["error"]).await? {
            let error: Value = data.call("__getitem__", ["error"]).await?;
            if self.tells_limits && is_limit(&error) {
                let wait = wait_of(bot, &error).await?;
                return Err(HermesError::new(LIMIT, words(&error)).with("retry_after", wait));
            }
            let error = str_of(&error);
            self.log(&format!("Signal RPC error ({}): {error}", self.method));
            return Ok(Value::Null);
        }
        if self.method == "getAttachment" {
            return Ok(json!(data.make("get", ["result"]).await?));
        }
        let result: Value = data.call("get", ["result"]).await?;
        if self.tells_limits {
            let results = result.get("results").and_then(Value::as_array);
            let is_refused = |one: &&Value| one.get("type") == Some(&json!("RATE_LIMIT_FAILURE"));
            if let Some(one) = results.and_then(|results| results.iter().find(is_refused)) {
                let error = HermesError::new(LIMIT, "Rate limit exceeded for recipient");
                let wait = one.get("retryAfterSeconds").cloned().unwrap_or_default();
                return Err(error.with("retry_after", wait));
            }
        }
        Ok(result)
    }
}

/// A name for an order, such as `send_1700000000000`.
pub(super) async fn new_id(near: &Live<'_>, start: &str) -> Step<Value> {
    let now: f64 = near.function("time:time", ()).await?;
    Ok(json!(format!("{start}_{:.0}", (now * 1000.0).trunc())))
}

/// What went wrong for one of the receivers.
fn problem(result: &Value) -> Option<String> {
    let results = result.get("results").and_then(Value::as_array)?;
    results.iter().filter_map(Value::as_object).find_map(|one| {
        let kind = one.get("type").filter(|kind| is_true(kind));
        if let Some(kind) = kind.filter(|kind| *kind != "SUCCESS") {
            return Some(str_of(kind));
        }
        let failure = one.get("failure").filter(|failure| is_true(failure));
        let is_refused = one.contains_key("success") && !is_set(one, "success");
        let usual = || "Recipient delivery failed".to_owned();
        is_refused.then(|| failure.map_or_else(usual, str_of))
    })
}

/// Sends a message and keeps its time. The error is a `SendResult`.
async fn deliver(bot: &Live<'_>, message: Value, usual: &str) -> Step<Result<Value, Value>> {
    let result: Value = bot.call("_rpc", ("send", message)).await?;
    if result.is_null() {
        return Ok(Err(failed(usual)));
    }
    if let Some(problem) = problem(&result) {
        let fields = json!({"success": false, "error": problem, "raw_response": result});
        return Ok(Err(sent(&fields)));
    }
    people::track(bot, result.get("timestamp")).await?;
    Ok(Ok(result))
}

/// A message for a chat with its first fields.
async fn message_to(bot: &Live<'_>, chat: &str, fields: Value) -> Step<Map<String, Value>> {
    let mut message = map(fields);
    message.insert("account".to_owned(), bot.field("account").await?);
    message.extend(people::target(bot, chat, true).await?);
    Ok(message)
}

async fn send(bot: &Live<'_>, chat: String, content: Option<String>) -> Step<Value> {
    bot.call::<Value>("_stop_typing_indicator", [&chat]).await?;
    let content = content.filter(|content| !strip(content).is_empty());
    let Some(content) = content else {
        return Ok(sent(&json!({"success": true, "message_id": null})));
    };
    let base = message_to(bot, &chat, json!({})).await?;
    let (plain, styles) = text::for_signal(bot, &content).await?;
    let parts = text::split(plain, styles, bot.field("MAX_MESSAGE_LENGTH").await?);
    let count = parts.len();
    let mut last = Value::Null;
    for (index, Tuple { items }) in parts.into_iter().enumerate() {
        let (part, styles) = items;
        tracing::info!(
            "[Signal] Sending response chunk {}/{count} ({} chars) to {chat}",
            index + 1,
            part.chars().count()
        );
        let mut message = base.clone();
        message.insert("message".to_owned(), json!(part));
        message.extend(styles_field(&styles));
        last = match deliver(bot, message.into(), "RPC send failed").await? {
            Ok(result) => result,
            Err(refused) => return Ok(refused),
        };
    }
    // A message without an id tells the live text that it cannot change this one.
    Ok(sent(
        &json!({"success": true, "message_id": null, "raw_response": last}),
    ))
}

/// The styles of a message. One of them has another name than many of them.
pub(super) fn styles_field(styles: &[String]) -> Option<(String, Value)> {
    match styles {
        [] => None,
        [style] => Some(("textStyle".to_owned(), json!(style))),
        styles => Some(("textStyles".to_owned(), json!(styles))),
    }
}

/// Says that the bot is typing. The gateway asks for it each two seconds.
async fn typing(bot: &Live<'_>, chat: &str) -> Step<()> {
    let now = timer(bot).await?;
    let get = |map: &str| format!("{map}.get");
    let pause: f64 = bot.call(&get(PAUSES), (chat, 0.0)).await?;
    if now < pause {
        return Ok(());
    }
    let message = message_to(bot, chat, json!({})).await?;
    let problems: i32 = bot.call(&get(PROBLEMS), (chat, 0)).await?;
    let named = json!({"rpc_id": "typing", "log_failures": problems == 0});
    let done: Value = bot
        .call_named("_rpc", ("sendTyping", message), named)
        .await?;
    if !done.is_null() {
        return forget_problems(bot, chat).await;
    }
    let problems = problems + 1;
    bot.put(PROBLEMS, chat, problems).await?;
    if problems >= MOST_PROBLEMS {
        let pause = (16.0 * 2_f64.powi(problems - MOST_PROBLEMS)).min(60.0);
        bot.put(PAUSES, chat, now + pause).await?;
    }
    Ok(())
}

async fn forget_problems(bot: &Live<'_>, chat: &str) -> Step<()> {
    for map in [PROBLEMS, PAUSES] {
        let forget = format!("{map}.pop");
        bot.call::<Value>(&forget, (chat, Value::Null)).await?;
    }
    Ok(())
}

async fn stop_typing(bot: &Live<'_>, chat: String) -> Step<()> {
    let task = bot.later("_typing_tasks.pop", (&chat, Value::Null)).await?;
    let cancel = "plugins.platforms.signal.adapter:cancel_task";
    bot.function::<Value>(cancel, [task]).await?;
    // Without this order the sign stays for about five seconds.
    let stop = async {
        let mut message = message_to(bot, &chat, json!({})).await?;
        message.insert("stop".to_owned(), json!(true));
        let named = json!({"rpc_id": "typing-stop", "log_failures": false});
        bot.call_named::<Value>("_rpc", ("sendTyping", message), named)
            .await
    };
    except(stop.await)?.ok();
    forget_problems(bot, &chat).await
}

async fn send_file(
    bot: &Live<'_>,
    chat: &str,
    path: &str,
    caption: Option<String>,
    problem: &str,
) -> Step<Value> {
    let fields = json!({"message": caption.unwrap_or_default(), "attachments": [path]});
    let message = message_to(bot, chat, fields).await?;
    let done = deliver(bot, message.into(), problem).await?;
    Ok(done.map_or_else(|refused| refused, |_| sent(&json!({"success": true}))))
}

async fn attach(
    bot: &Live<'_>,
    chat: String,
    path: String,
    what: String,
    caption: Option<String>,
) -> Step<Value> {
    bot.call::<Value>("_stop_typing_indicator", [&chat]).await?;
    let size = match files::size_of(bot, &path).await {
        Err(error) if error.is("builtins:FileNotFoundError") => {
            return Ok(failed(format!("{what} file not found: {path}")));
        }
        size => size?,
    };
    if files::is_too_large(bot, size).await? {
        return Ok(failed(format!("{what} too large ({size} bytes)")));
    }
    let problem = format!("RPC send {} failed", what.to_lowercase());
    send_file(bot, &chat, &path, caption, &problem).await
}

/// Sends many images in as few messages as possible.
async fn send_images(
    bot: &Live<'_>,
    chat: String,
    images: Option<Items<Items<Value>>>,
) -> Step<Value> {
    let images = images.map_or_default(|images| images.0);
    if images.is_empty() {
        return Ok(failed("no images to send"));
    }
    let places = bot
        .other("plugins.platforms.signal.adapter:get_scheduler")
        .part_of("", ())
        .await?;
    let state: Value = places.call("state", ()).await?;
    let count = images.len();
    tracing::info!(
        "Signal send_multiple_images: received {count} image(s) for {} — scheduler state: {}",
        first_letters(&chat, 30),
        str_of(&state)
    );
    bot.call::<Value>("_stop_typing_indicator", [&chat]).await?;
    let mut paths = Vec::new();
    let (mut not_loaded, mut missing, mut too_large) = (0, 0, 0);
    for image in &images {
        let address = image.0.first().map_or_default(str_of);
        match files::picture(bot, &address).await? {
            Picture::File(path) => paths.push(path),
            Picture::NotLoaded(error) => {
                not_loaded += 1;
                let error = error.text();
                tracing::warn!("Signal: failed to download image {address}: {error}");
            }
            Picture::Missing => {
                missing += 1;
                tracing::warn!("Signal: image file not found for {address}");
            }
            Picture::TooLarge(size) => {
                too_large += 1;
                tracing::warn!("Signal: image too large ({size} bytes), skipping {address}");
            }
        }
    }
    if paths.is_empty() {
        tracing::error!(
            "Signal: no valid images in batch of {count} (download={not_loaded} missing={missing} oversize={too_large})"
        );
        return Ok(failed("no valid images in batch"));
    }
    tracing::info!(
        "Signal send_multiple_images: {}/{count} images valid, sending in chunks",
        paths.len()
    );
    let base = message_to(bot, &chat, json!({"message": ""})).await?;
    let batches = paths.chunks(FILES);
    let (all, mut is_sent) = (batches.len(), false);
    for (index, batch) in batches.enumerate() {
        let (index, size) = (index + 1, batch.len());
        let wait: f64 = places.call("estimate_wait", [size]).await?;
        tracing::debug!(
            "Signal batch {index}/{all}: {size} attachments, estimated wait={wait:.1}s"
        );
        if wait >= LONG_WAIT {
            bot.call::<Value>("_notify_batch_pacing", (&chat, index, all, wait))
                .await?;
        }
        let mut message = base.clone();
        message.insert("attachments".to_owned(), json!(batch));
        let label = format!("{index}/{all}");
        let batch = (&places, message, size, label);
        is_sent |= bot.call::<Truth>("_send_attachment_batch", batch).await?.0;
    }
    let problem = (!is_sent).then_some("all Signal attachment batches failed");
    Ok(sent(&json!({"success": is_sent, "error": problem})))
}

/// Sends one message with files. It waits before the server refuses it, and it tries a second time.
async fn send_batch(
    bot: &Live<'_>,
    places: Live<'_>,
    message: Value,
    size: i32,
    label: String,
) -> Step<bool> {
    for attempt in 1..=TRIES {
        places.call::<Value>("acquire", [size]).await?;
        let start = timer(bot).await?;
        let named = json!({"raise_on_rate_limit": true, "timeout": longest(size)});
        let result = bot
            .call_named::<Value>("_rpc", ("send", &message), named)
            .await;
        let result = match result {
            Err(error) if error.is(LIMIT) => {
                let wait = error.field("retry_after").clone();
                places.call::<Value>("feedback", (&wait, size)).await?;
                let wait = wait_text(&wait);
                if attempt == TRIES {
                    tracing::error!(
                        "Signal: rate-limit retries exhausted on batch {label} ({size} attachments lost, server \
                         retry_after={wait})"
                    );
                    return Ok(false);
                }
                tracing::warn!(
                    "Signal: rate-limited on batch {label} (attempt {attempt}/{TRIES}, server retry_after={wait}); \
                     scheduler will pace the retry"
                );
                continue;
            }
            result => result?,
        };
        let time = timer(bot).await? - start;
        let problem = (!result.is_null()).then(|| problem(&result));
        if matches!(problem, Some(None)) {
            people::track(bot, result.get("timestamp")).await?;
            places
                .call::<Value>("report_rpc_duration", (time, size))
                .await?;
            tracing::info!(
                "Signal batch {label}: {size} attachments sent in {time:.1}s (attempt {attempt}/{TRIES})"
            );
            return Ok(true);
        }
        let problem = problem.flatten().map(|problem| format!(": {problem}"));
        tracing::error!(
            "Signal: RPC send failed for batch {label} ({size} attachments, attempt {attempt}/{TRIES}, \
             rpc_duration={time:.1}s){}",
            problem.unwrap_or_default()
        );
        if attempt < TRIES {
            let pause = 2_f64.powi(attempt);
            tracing::info!("Signal: retrying batch {label} after {pause:.1}s backoff");
            bot.function::<Value>(SLEEP, [pause]).await?;
        }
    }
    Ok(false)
}

/// The seconds of a limit for the log.
pub(super) fn wait_text(wait: &Value) -> String {
    let wait = wait.as_f64().filter(|wait| *wait != 0.0);
    wait.map_or_else(|| "unknown".to_owned(), |wait| format!("{wait:.0}s"))
}

/// Tells the person that the next images come later.
async fn tell_wait(
    bot: &Live<'_>,
    chat: String,
    next: usize,
    all: usize,
    seconds: f64,
) -> Step<()> {
    let tell = async {
        let form = "plugins.platforms.signal.adapter:_format_wait";
        let wait: Value = bot.function(form, [seconds]).await?;
        let translate = bot.other("plugins.platforms.signal.adapter:t");
        let named = json!({"wait": wait, "batch": next, "total": all});
        let text = "platform.signal.batch_pacing_notice";
        let text: Value = translate.call_named("", [text], named).await?;
        bot.call::<Value>("emit_warning", (chat, text)).await
    };
    if let Err(error) = except(tell.await)? {
        tracing::warn!("Signal: failed to send pacing notice: {}", error.text());
    }
    Ok(())
}

/// Puts an emoji on a message or takes it away. The author comes from the message, so nobody looks for another name.
async fn react(bot: &Live<'_>, chat: &str, mut reaction: Map<String, Value>) -> Step<bool> {
    reaction.extend(people::target(bot, chat, false).await?);
    let done: Value = bot.call("_rpc", ("sendReaction", reaction)).await?;
    Ok(!done.is_null())
}

/// Who sent the message and when. Both together name the message.
async fn target_of(event: &Live<'_>) -> Step<Option<Tuple<(Value, Value)>>> {
    let raw: Value = event.field("raw_message").await?;
    let get = |name| raw.get(name).filter(|value| is_true(value)).cloned();
    Ok(get("sender")
        .zip(get("timestamp_ms"))
        .map(|items| Tuple { items }))
}

/// Whether the bot puts emojis on this message. A person who may not write to the bot must not see that it is there.
async fn reacts(bot: &Live<'_>, event: Option<&Live<'_>>) -> Step<bool> {
    let read = "plugins.platforms.signal.adapter:_sig_secret";
    let setting: Value = bot.function(read, ("SIGNAL_REACTIONS", "true")).await?;
    if ["false", "0", "no"].contains(&str_of(&setting).to_lowercase().as_str()) {
        return Ok(false);
    }
    let source = match event {
        Some(event) => event.child("source").await?,
        None => None,
    };
    let Some(source) = source else {
        return Ok(true);
    };
    let sender: Option<Value> = source.known_field("user_id").await?;
    let Some(sender) = sender.filter(is_true) else {
        return Ok(true);
    };
    let people: Set<Value> = bot.field("dm_allow_from").await?;
    if !people
        .items
        .iter()
        .any(|person| person == "*" || *person == sender)
    {
        return Ok(false);
    }
    let (kind, chat): (Value, Value) = (
        source.field("chat_type").await?,
        source.field("chat_id").await?,
    );
    let named = json!({"is_bot": source.is_on("is_bot").await?});
    let may = bot.call_named::<Value>("_is_sender_authorized", (sender, kind, chat), named);
    Ok(may.await? != false)
}
