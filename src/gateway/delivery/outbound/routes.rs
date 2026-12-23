//! The way of one message to its app. A long text goes in parts, and the files go with the last part.

use std::{fs, path::Path};

use serde_json::{Map, Value, json};

use super::{
    NOTHING_LEFT, Outcome, Result, caught, entry, found_entry, is_true,
    parts::{bounded, caption, way},
    refused,
};
use crate::gateway::{
    delivery::{
        adapter::class_name,
        address::platform_name,
        media::{AUDIO, ending},
        python_text::strip,
        sent::Sent,
    },
    python::repr,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Dict, Tuple},
    },
};

/// The longest caption, when the app does not say it.
const CAPTION: usize = 4096;
const WITH_FILES: &str = "telegram, discord, matrix, weixin, signal, feishu, whatsapp and slack";
const REFUSED: &str = "gateway.outbound.senders:SharedBotTargetRefused";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.outbound.send:_send_live_adapter_media",
        &[],
        |call,
         chat_id: Value,
         message: Option<String>,
         media_files: Vec<Value>,
         force_document: Value| async {
            let files = Files {
                call,
                adapter: Live::argument(call, "adapter"),
                chat: chat_id,
                is_document: is_true(&force_document),
            };
            let done = files.send(message.as_deref(), &media_files).await;
            done.map(Outcome::value)
        }
    ),
    flow!(
        "gateway.outbound.send:_dispatch_on_gateway_loop",
        &[],
        |call, log_message: String| async {
            let make = Live::argument(call, "make_coro");
            let on = make.given("runner").child("_gateway_loop").await?;
            let here = make.other("gateway.outbound.send:asyncio.get_running_loop");
            let on = match on {
                Some(on) if !on.same(&here.part_of("", ()).await?).await? => on,
                _ => return Ok(json!(make.make("", ()).await?)),
            };
            if !on.says("is_running", ()).await? {
                let text = "Gateway loop is not running; cannot dispatch adapter send";
                return Ok(refused(text).value());
            }
            // The queues of the adapter belong to the loop of the gateway. In another loop the send would wait for ever.
            let work = make.later("", ()).await?;
            let start = make.other("agent.async_utils:safe_schedule_threadsafe");
            let log = make.other("gateway.outbound.send:logger");
            let named = json!({"logger": log, "log_message": log_message});
            let Some(work) = start.make_named("", (work, on), named).await? else {
                return Ok(refused("Gateway loop unavailable for send dispatch").value());
            };
            let wrap = make.other("gateway.outbound.send:asyncio.wrap_future");
            let work = wrap.later("", [work]).await?;
            // When the caller stops, the send goes on. A second try would send it two times.
            let shield = make.other("gateway.outbound.send:asyncio.shield");
            Ok(json!(shield.make("", [work]).await?))
        }
    ),
    flow!(
        "gateway.outbound.send:_send_via_adapter",
        &[],
        |call, chat_id: Value, chunk: Value, thread_id: Value, force_document: Value| async {
            let platform = Live::argument(call, "platform");
            let files = Live::optional(call, "media_files");
            let part = Part {
                call,
                app: platform_name(platform.clone()).await?,
                platform,
                chat: chat_id,
                text: chunk,
                topic: thread_id,
                files: json!(files),
                has_files: match &files {
                    Some(files) => files.is_true().await?,
                    None => false,
                },
                is_document: force_document,
            };
            part.send().await.map(Outcome::value)
        }
    ),
    flow!("gateway.outbound.send:_send_chunks", &[], |call,
                                                      chunks: Vec<
        Value,
    >| async {
        let send = Live::argument(call, "send_one");
        let count = chunks.len();
        let calls = chunks.into_iter().enumerate();
        let calls = calls.map(|(index, text)| (json!([text, index + 1 == count]), json!({})));
        let done = send_parts(&send, calls.collect()).await;
        done.map(Outcome::value)
    }),
    flow!(
        "gateway.outbound.send:_platform_max_length",
        &[],
        |call| async { most_letters(&Live::argument(call, "platform")).await }
    ),
    flow!(
        "gateway.outbound.send:_standalone_send_policy",
        &[],
        |call, platform_name: String| async {
            policy(&Live::argument(call, "platform_name"), &platform_name).await
        }
    ),
    flow!(
        "gateway.outbound.send:_send_plugin_standalone",
        &[],
        |call,
         platform_name: String,
         message: String,
         chunks: Vec<Value>,
         media_files: Vec<Value>,
         thread_id: Value,
         max_len: Option<usize>,
         force_document: Value,
         mentions: Value| async {
            let message = Alone {
                any: Live::argument(call, "platform_name"),
                text: message,
                files: media_files,
                topic: thread_id,
                most: max_len.filter(|most| *most > 0).unwrap_or(CAPTION),
            };
            let more = (force_document, mentions);
            message
                .send(&platform_name, chunks, more)
                .await
                .map(Outcome::value)
        }
    ),
    flow!(
        "gateway.outbound.send:_send_reply_file_standalone",
        &[],
        |call, message: String, thread_id: Value, extra: Dict| async {
            let send = Live::argument(call, "sender");
            let items = as_file(&send, &message, thread_id, extra.0).await?;
            Ok(Tuple { items })
        }
    ),
    flow!(
        "gateway.outbound.send:_via_adapter_route",
        &[],
        |call| async {
            let any = Live::argument(call, "p");
            let args = ["p", "pc", "cid", "chunk"].map(|name| any.given(name));
            let named = json!({
                "thread_id": any.given("tid"), "media_files": any.given("media"), "force_document": any.given("fd"),
            });
            let send = any.other("gateway.outbound.send:_send_via_adapter");
            send.later_named("", args, named).await
        }
    ),
    flow!(
        "gateway.outbound.send:_send_to_platform",
        &[],
        |call, message: String, media_files: Option<Vec<Value>>, mentions: Value| async {
            let platform = Live::argument(call, "platform");
            let sending = Sending {
                app: platform_name(platform.clone()).await?,
                platform,
                text: message,
                files: media_files.unwrap_or_default(),
                mentions,
            };
            sending.send().await.map(Outcome::value)
        }
    ),
];

/// A message with files for the adapter of the gateway.
struct Files<'a> {
    call: &'a Call,
    adapter: Live<'a>,
    chat: Value,
    is_document: bool,
}

impl<'a> Files<'a> {
    async fn send(&self, text: Option<&str>, files: &[Value]) -> Result<Outcome<'a>> {
        let Self {
            call,
            adapter,
            chat,
            is_document,
        } = self;
        let caption = caption(text, files, CAPTION);
        let about = json!(adapter.given("metadata"));
        let mut last = None;
        if caption.is_none()
            && let Some(text) = text.filter(|text| !strip(text).is_empty())
        {
            let named = json!({"chat_id": chat, "content": text, "metadata": about});
            let result = adapter.make_named("send", (), named).await?;
            let result = Sent::of(call, result).await?;
            if !result.is_success() {
                let error = bounded(result.get("error"), 900);
                return Ok(refused(format!("Adapter send failed: {error}")));
            }
            last = Some(result);
        }
        let count = files.len();
        let mut unsure = Vec::new();
        for (index, file) in files.iter().enumerate() {
            let place = format!("{}/{count}", index + 1);
            let file = file.get("$tuple").unwrap_or(file).as_array();
            let path = file.and_then(|file| file.first()?.as_str());
            let Some(path) = path.filter(|path| !path.is_empty()) else {
                return Ok(refused(format!(
                    "Adapter media send failed: invalid media descriptor {place}"
                )));
            };
            let is_voice = file.is_some_and(|file| file.get(1).is_some_and(is_true));
            if !adapter.function::<bool>("os.path:exists", [path]).await? {
                return Ok(refused(format!(
                    "Adapter media send failed: media file {place} was not found"
                )));
            }
            let ending = ending(path);
            let is_voice = is_voice || AUDIO.contains(&ending.as_str());
            let (method, kind) = way(&ending, is_voice, *is_document);
            if !has_own(adapter, method).await? {
                return Ok(refused(format!(
                    "Live adapter does not implement native {kind} delivery; media file {place} was not sent"
                )));
            }
            let named = json!({
                "caption": caption.as_ref().filter(|_| index == 0), "reply_to": adapter.given("thread_id"),
                "metadata": about,
            });
            let result = adapter.make_named(method, (chat, path), named).await;
            let error = match caught(result)? {
                Ok(result) => {
                    let result = Sent::of(call, result).await?;
                    if result.is_success() {
                        let raw = result.raw();
                        if raw.is_some_and(|raw| raw.get("ambiguous").is_some_and(is_true)) {
                            unsure.push(index + 1);
                        }
                        last = Some(result);
                        continue;
                    }
                    let error = result.get("error");
                    if is_true(error) {
                        bounded(error, 900)
                    } else {
                        "media send failed".to_owned()
                    }
                }
                Err(error) => bounded(&error.text().into(), 900),
            };
            return Ok(refused(format!(
                "Adapter media send failed after {index}/{count} files: {error}"
            )));
        }
        let Some(last) = last else {
            return Ok(refused(NOTHING_LEFT));
        };
        let mut done = Map::new();
        done.insert("success".to_owned(), true.into());
        done.insert("message_id".to_owned(), last.get("message_id").clone());
        done.insert("media_delivered".to_owned(), true.into());
        if !unsure.is_empty() {
            // The app got the file, but its answer did not come. A second try could send it two times.
            let unsure = repr(&json!(unsure));
            let text = format!(
                "media file(s) {unsure} of {count} were sent but the platform never confirmed receipt; they may \
                 already be in the chat, so do not resend them"
            );
            done.insert("delivery_unconfirmed".to_owned(), text.into());
        }
        Ok(Outcome::Fields(done))
    }
}

/// Whether the adapter has a function of its own for this kind of file. The common one only sends the path as text.
async fn has_own(adapter: &Live<'_>, method: &str) -> Result<bool> {
    let class = adapter
        .other("builtins:type")
        .part_of("", [adapter])
        .await?;
    let Some(own) = class.child(method).await? else {
        return Ok(false);
    };
    let common = format!("gateway.platforms.base:BasePlatformAdapter.{method}");
    Ok(!own.same(&adapter.other(&common)).await?)
}

/// One part of a message.
struct Part<'a> {
    call: &'a Call,
    platform: Live<'a>,
    app: String,
    chat: Value,
    text: Value,
    topic: Value,
    files: Value,
    has_files: bool,
    is_document: Value,
}

impl<'a> Part<'a> {
    async fn send(&self) -> Result<Outcome<'a>> {
        let Self { platform, app, .. } = self;
        let live = platform.other("gateway.outbound.send:_live_adapter");
        let live = match live.part_of("", (platform, &self.chat, &self.topic)).await {
            // Another way would only go around this refusal.
            Err(error) if error.is(REFUSED) => return Ok(refused(error.text())),
            live => live?,
        };
        if let Some(adapter) = live.item(1).await? {
            let result = caught(self.by_adapter(live.item(0).await?, &adapter).await)?;
            return match result {
                Ok(Outcome::Other(result)) => {
                    let result = Sent::of(self.call, result).await?;
                    if result.is_success() {
                        let mut done = Map::new();
                        done.insert("success".to_owned(), true.into());
                        done.insert("message_id".to_owned(), result.get("message_id").clone());
                        return Ok(Outcome::Fields(done));
                    }
                    let error = bounded(result.get("error"), 900);
                    Ok(refused(format!("Adapter send failed: {error}")))
                }
                Ok(done) => Ok(done),
                Err(error) => {
                    let error = bounded(&error.text().into(), 900);
                    Ok(refused(format!("Plugin platform send failed: {error}")))
                }
            };
        }
        let find = platform.other("gateway.outbound.send:_plugin_standalone_sender");
        let send = caught(find.make("", [app]).await)?.ok().flatten();
        let send = match send {
            Some(found) => found.item(0).await?,
            None => None,
        };
        let Some(send) = send else {
            return Ok(refused(format!(
                "No live adapter for platform '{app}'. Is the gateway running with this platform connected? For \
                 out-of-process delivery (e.g. cron in a separate process), the platform plugin must register a \
                 standalone_sender_fn on its PlatformEntry."
            )));
        };
        let named = json!({
            "thread_id": self.topic, "media_files": self.files, "force_document": self.is_document,
        });
        let args = (platform.given("pconfig"), &self.chat, &self.text);
        let result = match caught(send.make_named("", args, named).await)? {
            Ok(result) => result,
            Err(error) => {
                tracing::debug!("Plugin standalone send for {app} raised");
                let error = bounded(&error.text().into(), 900);
                return Ok(refused(format!("Plugin standalone send failed: {error}")));
            }
        };
        let class = json!(result);
        match Outcome::of(result).await? {
            Outcome::Fields(mut fields) if fields.get("error").is_some_and(is_true) => {
                let error = bounded(&fields["error"], 900);
                fields.insert("error".to_owned(), error.into());
                Ok(Outcome::Fields(fields))
            }
            done if done.get("success").is_some() => Ok(done),
            _ => {
                let class = class_name(platform, &class).await?;
                Ok(refused(format!(
                    "Plugin standalone send for '{app}' returned an invalid result: expected a dict with 'success' or \
                     'error' keys, got {class}"
                )))
            }
        }
    }

    /// Sends it with the adapter of the running gateway, in the loop of the gateway.
    async fn by_adapter(
        &self,
        gateway: Option<Live<'a>>,
        adapter: &Live<'a>,
    ) -> Result<Outcome<'a>> {
        let any = &self.platform;
        let mut about = Map::new();
        if is_true(&self.topic) {
            about.insert("thread_id".to_owned(), self.topic.clone());
        }
        if self.app == "ntfy" && is_true(&self.chat) {
            about.insert("publish_topic".to_owned(), self.chat.clone());
        }
        let about = Some(about).filter(|about| !about.is_empty());
        let later = any.other("functools:partial");
        let (work, what) = if self.has_files {
            let send = any.other("gateway.outbound.send:_send_live_adapter_media");
            let named = json!({
                "thread_id": self.topic, "metadata": about, "force_document": self.is_document,
            });
            let args = (send, adapter, &self.chat, &self.text, &self.files);
            (later.part_of_named("", args, named).await?, " media send")
        } else {
            let named = json!({"chat_id": self.chat, "content": self.text, "metadata": about});
            let send = adapter.part("send").await?;
            (later.part_of_named("", [send], named).await?, "")
        };
        let text = format!("send_message: failed to schedule{what} on gateway loop");
        let start = any.other("gateway.outbound.send:_dispatch_on_gateway_loop");
        Outcome::of(start.make("", (gateway, work, text)).await?).await
    }
}

/// Calls the sender for each part, one after the other. It stops at the first error. If a part is already in the chat, the error says
/// so, because a second try with the whole text would send that part two times.
async fn send_parts<'a>(send: &Live<'a>, calls: Vec<(Value, Value)>) -> Result<Outcome<'a>> {
    let record = send.other("gateway.platforms._shared:DeliveryOutcome");
    let record = record.part_of("", ()).await?;
    let mut last = Outcome::Other(None);
    for (args, named) in calls {
        last = Outcome::of(send.make_named("", args, named).await?).await?;
        if last.has_error() {
            if record.is_on("has_landed").await? {
                let failure = record.make("failure", [last.value()]).await?;
                return Outcome::of(failure).await;
            }
            return Ok(last);
        }
        let number = match &last {
            Outcome::Fields(fields) => fields.get("message_id").cloned(),
            Outcome::Other(_) => None,
        };
        record.run("landed", [number]).await?;
    }
    if let Outcome::Fields(fields) = &mut last {
        let Dict(more) = record.call("split_fields", ()).await?;
        fields.extend(more);
    }
    Ok(last)
}

/// The most letters of one message. `None` means that nobody cuts the text here.
async fn most_letters(platform: &Live<'_>) -> Result<Option<Value>> {
    let work = async {
        let app: String = platform.field("value").await?;
        let Some(entry) = entry(platform, &app).await? else {
            return Ok(None);
        };
        let most: Value = entry.field("max_message_length").await?;
        Ok(Some(most).filter(|most| most.as_f64().is_some_and(|most| most > 0.0)))
    };
    Ok(caught(work.await)?.ok().flatten())
}

/// What the plugin says about messages without a running gateway.
async fn policy<'a>(any: &Live<'a>, app: &str) -> Result<Option<Live<'a>>> {
    match found_entry(any, app).await? {
        Some(entry) => entry.child("standalone_send").await,
        None => Ok(None),
    }
}

/// A message that goes out with the function of the plugin, without the adapter of the gateway.
struct Alone<'a> {
    any: Live<'a>,
    text: String,
    files: Vec<Value>,
    topic: Value,
    most: usize,
}

impl<'a> Alone<'a> {
    async fn send(
        &self,
        app: &str,
        parts: Vec<Value>,
        (is_document, mentions): (Value, Value),
    ) -> Result<Outcome<'a>> {
        let Self { any, files, .. } = self;
        let given = any.other("gateway.outbound.send:_standalone_send_policy");
        let policy = match given.make("", [app]).await? {
            Some(policy) if policy.is_true().await? => policy,
            _ => {
                let new = any.other("gateway.platforms.send_targets:StandaloneSendPolicy");
                new.part_of("", ()).await?
            }
        };
        let label: Option<Value> = policy.field("label").await?;
        let label = json!({"label": label.filter(is_true)});
        let find = any.other("gateway.outbound.send:_plugin_standalone_sender");
        let found = find.part_of_named("", [app], label).await?;
        if let Some(error) = found.item(1).await? {
            return Outcome::of(Some(error)).await;
        }
        let send = found.part_of("__getitem__", [0]).await?;
        let mut more = Map::new();
        if policy.is_on("forward_force_document").await? {
            more.insert("force_document".to_owned(), is_document);
        }
        // Each message with these names makes the phones ring again, so only the first one has them.
        let mut first = more.clone();
        if is_true(&mentions) {
            first.insert("mentions".to_owned(), mentions);
        }
        let place = (any.given("pconfig"), any.given("chat_id"));
        let (settings, chat) = &place;
        if policy.is_on("captionable").await?
            && let Some(caption) = caption(Some(&self.text), files, self.most)
        {
            first.insert("thread_id".to_owned(), self.topic.clone());
            first.insert("media_files".to_owned(), json!(files));
            first.insert("caption".to_owned(), caption.into());
            let done = send.make_named("", (settings, chat, ""), first.into());
            let done = done.await?;
            return Outcome::of(done).await;
        }
        let mut topic = self.topic.clone();
        let most: i64 = policy.field("reply_file_over").await?;
        let is_long = most != 0 && i64::try_from(parts.len()).is_ok_and(|count| count > most);
        if is_long && files.is_empty() {
            let file = any.other("gateway.outbound.send:_send_reply_file_standalone");
            let args = (&send, settings, chat, &self.text, &topic, &more);
            let done = file.part_of("", args).await?;
            if let Some(done) = done.item(0).await? {
                return Outcome::of(Some(done)).await;
            }
            topic = json!(done.item(1).await?);
        }
        let no_files = if policy.is_on("empty_list_between_chunks").await? {
            json!([])
        } else {
            Value::Null
        };
        let last = parts.len().saturating_sub(1);
        let mut calls = Vec::new();
        for (index, part) in parts.into_iter().enumerate() {
            let about = if index == 0 { &first } else { &more };
            let mut named = about.clone();
            named.insert("thread_id".to_owned(), topic.clone());
            let files = if index == last {
                json!(files)
            } else {
                no_files.clone()
            };
            named.insert("media_files".to_owned(), files);
            calls.push((json!([settings, chat, part]), named.into()));
        }
        send_parts(&send, calls).await
    }
}

/// Sends a very long text as one file with a short caption. It gives the answer, or `None` when the text must go in
/// parts, and the topic for these parts.
async fn as_file(
    send: &Live<'_>,
    text: &str,
    topic: Value,
    more: Map<String, Value>,
) -> Result<(Option<Value>, Value)> {
    let threads = send.other("gateway.outbound.send:asyncio.to_thread");
    let make = send.other("tempfile:mkdtemp");
    let named = json!({"prefix": "hermes-reply-"});
    let folder: String = threads.call_named("", [make], named).await?;
    let work = async {
        let letters: String = send.function("secrets:token_hex", [4]).await?;
        let path = Path::new(&folder).join(format!("reply-{letters}.md"));
        fs::write(&path, text).map_err(|error| HermesError::os(&error))?;
        let caption = "platform.shared.response_as_file";
        let caption: String = send.function("agent.i18n:t", [caption]).await?;
        let file = Tuple {
            items: (path.to_string_lossy(), false),
        };
        let mut named = more;
        named.insert("thread_id".to_owned(), topic.clone());
        named.insert("media_files".to_owned(), json!([file]));
        named.insert("caption".to_owned(), caption.into());
        let args = (send.given("pconfig"), send.given("chat_id"), "");
        let done = send.make_named("", args, named.into()).await?;
        Outcome::of(done).await
    };
    let done = work.await;
    let remove = send.other("shutil:rmtree");
    threads.run("", (remove, &folder, true)).await?;
    let done = done?;
    if let Outcome::Fields(fields) = &done
        && !done.has_error()
        && done.get("warnings").is_none()
    {
        let mut fields = fields.clone();
        let warnings = json!(["Message was longer than the split cap; sent it as a file"]);
        fields.insert("warnings".to_owned(), warnings);
        return Ok((Some(fields.into()), topic));
    }
    tracing::warn!("Long message could not be sent as a file; sending it as messages");
    // In a forum the caption can already be there, with a new topic. The parts go to the same topic.
    if done.get("success").is_some() && !is_true(&topic) {
        let topic = done.get("thread_id").cloned();
        return Ok((None, topic.unwrap_or_default()));
    }
    Ok((None, topic))
}

/// A whole message.
struct Sending<'a> {
    platform: Live<'a>,
    app: String,
    text: String,
    files: Vec<Value>,
    mentions: Value,
}

/// How the parts of a message go out.
enum Way {
    Matrix,
    Adapter,
    /// The function of the plugin, without files.
    Alone,
}

impl<'a> Sending<'a> {
    fn given(&self, name: &str) -> Live<'a> {
        self.platform.given(name)
    }

    async fn send(&self) -> Result<Outcome<'a>> {
        let Self {
            platform,
            app,
            text,
            files,
            mentions,
        } = self;
        let telegram = platform.other("gateway.config:Platform.TELEGRAM");
        if platform
            .function("operator:eq", (platform, telegram))
            .await?
        {
            return self.to_telegram().await;
        }
        let most = platform.other("gateway.outbound.send:_platform_max_length");
        let most: Option<Value> = most.call("", [platform]).await?;
        let parts = match most.as_ref().filter(|most| is_true(most)) {
            Some(most) => {
                let split = "gateway.platforms.base:BasePlatformAdapter.truncate_message";
                platform.function(split, (text, most)).await?
            }
            None => vec![text.as_str().into()],
        };
        let policy = platform.other("gateway.outbound.send:_standalone_send_policy");
        let policy = policy.make("", [app]).await?;
        let mut is = [false; 5];
        if let Some(policy) = &policy {
            let names = [
                "all_sends",
                "mentions",
                "media",
                "media_via_adapter",
                "text_direct",
            ];
            for (is, name) in is.iter_mut().zip(names) {
                *is = policy.is_on(name).await?;
            }
        }
        let [is_all, has_mentions, has_files, by_adapter, is_direct] = is;
        if is_all || (has_mentions && is_true(mentions)) || (!files.is_empty() && has_files) {
            let send = platform.other("gateway.outbound.send:_send_plugin_standalone");
            let place = [self.given("pconfig"), self.given("chat_id")];
            let [settings, chat] = &place;
            let named = json!({
                "thread_id": self.given("thread_id"), "max_len": most, "force_document": self.given("force_document"),
                "mentions": mentions,
            });
            let args = (app, settings, chat, text, parts, files);
            return Outcome::of(send.make_named("", args, named).await?).await;
        }
        match app.as_str() {
            "matrix" => return self.parts(parts, &Way::Matrix, &json!([])).await,
            "slack" => return self.parts(parts, &Way::Adapter, &json!([])).await,
            _ if by_adapter && !files.is_empty() => {
                return self.parts(parts, &Way::Adapter, &Value::Null).await;
            }
            _ => {}
        }
        let mut warning = None;
        if !files.is_empty() && app != "buzz" {
            if strip(text).is_empty() {
                return Ok(refused(format!(
                    "send_message MEDIA delivery is currently only supported for {WITH_FILES}; target {app} had only \
                     media attachments"
                )));
            }
            warning = Some(format!(
                "MEDIA attachments were omitted for {app}; native send_message media delivery is currently only \
                 supported for {WITH_FILES}"
            ));
        }
        let mut done = if is_direct {
            self.parts(parts, &Way::Alone, &Value::Null).await?
        } else if let Some(done) = self.by_plugin().await? {
            return Ok(done);
        } else {
            self.parts(parts, &Way::Adapter, &json!([])).await?
        };
        if done.get("success").is_some()
            && done.get("media_delivered").is_none()
            && let (Outcome::Fields(fields), Some(warning)) = (&mut done, warning)
        {
            let warnings = fields.entry("warnings").or_insert_with(|| json!([]));
            if let Value::Array(warnings) = warnings {
                warnings.push(warning.into());
            }
        }
        Ok(done)
    }

    /// The function for Telegram splits the text itself, because its marks make the text longer.
    async fn to_telegram(&self) -> Result<Outcome<'a>> {
        let any = &self.platform;
        let find = any.other("gateway.outbound.send:_plugin_standalone_sender");
        let found = find.part_of("", [&self.app]).await?;
        if let Some(error) = found.item(1).await? {
            return Outcome::of(Some(error)).await;
        }
        let send = found.part_of("__getitem__", [0]).await?;
        let more = any.other("gateway.outbound.send:_optional_sender_kwargs");
        let about = json!({"notify": self.given("notify")});
        let Dict(mut named) = more.call_named("", [&send], about).await?;
        named.insert("thread_id".to_owned(), json!(self.given("thread_id")));
        named.insert("media_files".to_owned(), json!(self.files));
        let is_document = json!(self.given("force_document"));
        named.insert("force_document".to_owned(), is_document);
        let args = (self.given("pconfig"), self.given("chat_id"), &self.text);
        Outcome::of(send.make_named("", args, named.into()).await?).await
    }

    /// A plugin can have a function that takes the whole message.
    async fn by_plugin(&self) -> Result<Option<Outcome<'a>>> {
        let send = match entry(&self.platform, &self.app).await? {
            Some(entry) => entry.child("send_message_handler").await?,
            None => None,
        };
        let Some(send) = send else {
            return Ok(None);
        };
        let args = self.given("args");
        let args = if args.is_true().await? {
            json!(args)
        } else {
            json!({})
        };
        let args = (
            args,
            self.given("chat_id"),
            &self.app,
            self.given("pconfig"),
        );
        match caught(send.make("", args).await)? {
            Ok(done) => Outcome::of(done).await.map(Some),
            Err(error) => {
                let error = error.text();
                let text = format!("Plugin send_message handler failed: {error}");
                Ok(Some(refused(text)))
            }
        }
    }

    /// `none` stands for the files in each part but the last one.
    async fn parts(&self, parts: Vec<Value>, way: &Way, none: &Value) -> Result<Outcome<'a>> {
        let any = &self.platform;
        let settings = self.given("pconfig");
        let chat = self.given("chat_id");
        let topic = self.given("thread_id");
        let send = any.other(match way {
            Way::Matrix => "gateway.outbound.send:_send_matrix_via_adapter",
            Way::Adapter => "gateway.outbound.send:_send_via_adapter",
            Way::Alone => "gateway.outbound.send:_registry_standalone_send",
        });
        let last = parts.len().saturating_sub(1);
        let calls = parts.into_iter().enumerate().map(|(index, part)| {
            let files = if index == last {
                json!(self.files)
            } else {
                none.clone()
            };
            let mut named = json!({"media_files": files, "thread_id": topic});
            match way {
                Way::Matrix => (json!([settings, chat, part]), named),
                Way::Adapter => {
                    named["force_document"] = json!(self.given("force_document"));
                    (json!([any, settings, chat, part]), named)
                }
                Way::Alone => (json!([self.app, settings, chat, part, topic]), json!({})),
            }
        });
        send_parts(&send, calls.collect()).await
    }
}
