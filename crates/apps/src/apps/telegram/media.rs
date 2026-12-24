//! Sends photos, films, sounds and documents, each in the form that Telegram shows best.
//!
//! When Telegram does not take a file in one form, it goes out in the next one: a photo as a document, a moving picture
//! as a photo, and at last a text with the name of the file.

use serde_json::{Map, Value, json};

use super::{
    ADAPTER, Done,
    adapter::{Adapter, settings},
    errors::Problem,
    files::{Again, Rewind, Upload, base, limits, missing, uploads},
    message::needs,
    send::{SIGNS, Target, telegram_form, value},
    sent::{failed, sent},
};
use crate::{
    delivery::caught,
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Dict, Object},
    },
};

/// The methods that can send a file again after a pause.
pub(super) const METHODS: [&str; 8] = [
    "send_voice",
    "send_image_file",
    "send_document",
    "send_video",
    "send_image",
    "send_animation",
    "_send_local_file",
    "send_reply_document",
];
/// Their arguments with the path of the file.
pub(super) const PATHS: [&str; 4] = ["audio_path", "image_path", "file_path", "video_path"];
/// The most letters in the text of a file.
const MOST_CAPTION: usize = 1024;

fn names<const N: usize>(names: [(&str, Value); N]) -> Map<String, Value> {
    let names = names.into_iter();
    names
        .map(|(name, value)| (name.to_owned(), value))
        .collect()
}

/// The text of a file, not longer than Telegram takes it.
pub(super) fn caption(text: Option<&str>) -> Value {
    let text = text.filter(|text| !text.is_empty());
    text.map(|text| text.chars().take(MOST_CAPTION).collect::<String>())
        .into()
}

/// The end of a file name with its point, in small letters.
fn ending(path: &str) -> String {
    let name = base(path);
    let start = name.len() - name.trim_start_matches('.').len();
    name[start..]
        .rfind('.')
        .map_or_else(String::new, |at| name[start + at..].to_lowercase())
}

/// The arguments of a public send, as the caller gave them.
struct Send<'s> {
    target: Target<'s>,
    /// The path of a file, or the address of a picture.
    file: &'s str,
    text: Option<&'s str>,
    reply_to: &'s Value,
    others: Map<String, Value>,
}

impl<'a> Adapter<'a> {
    /// The same function of the class for all apps. It sends a text in place of the file.
    async fn as_text(&self, method: &str, args: Value) -> Done<Value> {
        let send = self.it.other(&format!(
            "gateway.platforms.base:BasePlatformAdapter.{method}"
        ));
        let mut all = vec![json!(self.it)];
        all.extend(args.as_array().into_iter().flatten().cloned());
        send.call_named("", all, json!({"metadata": self.it.given("metadata")}))
            .await
    }

    /// How to send this file again from the start.
    fn again(&self, method: &'static str, name: &'static str, send: &Send<'_>) -> Again {
        let mut named = send.others.clone();
        named.append(&mut names([
            ("chat_id", send.target.given.clone()),
            (name, send.file.into()),
            ("caption", send.text.into()),
            ("reply_to", send.reply_to.clone()),
            ("metadata", json!(self.it.given("metadata"))),
        ]));
        let file = PATHS.contains(&name).then(|| (name, send.file.to_owned()));
        Again {
            method,
            named: named.into(),
            file,
        }
    }

    async fn log_failure(&self, what: &str, problem: &Problem<'_>) {
        let (app, shown) = (self.name(), problem.safe_text().await);
        tracing::warn!("[{app}] Failed to send {what}: {shown}");
    }

    async fn send_document(&self, send: &Send<'_>, name: Option<&str>) -> Done<Value> {
        let again = self.again("send_document", "file_path", send);
        let shown = name
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| base(send.file));
        let more = names([("filename", shown.into()), ("caption", caption(send.text))]);
        let work = self.send_file(
            &send.target,
            send.reply_to,
            "File",
            ("document", send.file),
            more,
            &again,
        );
        let problem = match work.await? {
            Ok(result) => return Ok(result),
            Err(problem) => problem,
        };
        self.log_failure("document", &problem).await;
        let args = json!([send.target.given, send.file, send.text, name, send.reply_to]);
        self.as_text("send_document", args).await
    }

    /// Sends a long answer as a file. A failure is the result here, because the caller then sends the answer as
    /// messages. So a later try after a pause must not send the file too.
    async fn send_reply_document(&self, send: &Send<'_>, name: Option<&str>) -> Done<Value> {
        if self.stage() >= 2 {
            return value(&failed("long reply file superseded by messages"));
        }
        let again = self.again("send_reply_document", "file_path", send);
        let name = name.filter(|name| !name.is_empty());
        let name = name.unwrap_or_else(|| base(send.file));
        let more = names([("filename", name.into()), ("caption", caption(send.text))]);
        let file = ("document", send.file);
        let work = self.send_file(&send.target, send.reply_to, "File", file, more, &again);
        match work.await? {
            Ok(result) => Ok(result),
            Err(problem) => value(&failed(problem.error.text())),
        }
    }

    async fn send_video(&self, send: &Send<'_>) -> Done<Value> {
        let thread = self.it.other("asyncio:to_thread");
        let tool = |name: &str| Object::name(&format!("{ADAPTER}:{name}"));
        let shape: Dict = thread
            .call("", (tool("_probe_video_geometry"), send.file))
            .await?;
        let thumbnail: Option<String> = if shape.0.is_empty() {
            None
        } else {
            let length = shape.0.get("duration");
            thread
                .call("", (tool("_video_thumbnail_jpeg"), send.file, length))
                .await?
        };
        let thumbnail = thumbnail.filter(|path| !path.is_empty());
        let mut more = names([("caption", caption(send.text))]);
        more.extend(shape.0);
        if let Some(path) = &thumbnail {
            more.insert("thumbnail".to_owned(), path.as_str().into());
        }
        let again = self.again("send_video", "video_path", send);
        let result = async {
            let work = self.send_file(
                &send.target,
                send.reply_to,
                "Video",
                ("video", send.file),
                more,
                &again,
            );
            let problem = match work.await? {
                Ok(result) => return Ok(result),
                Err(problem) => problem,
            };
            self.log_failure("video", &problem).await;
            let args = json!([send.target.given, send.file, send.text, send.reply_to]);
            self.as_text("send_video", args).await
        }
        .await;
        remove(thumbnail).await;
        result
    }

    async fn send_photo_file(&self, send: &Send<'_>) -> Done<Value> {
        let small: Option<String> = self.it.call("_compress_image_to_jpeg", [send.file]).await?;
        let small = small.filter(|path| !path.is_empty());
        let path = small.as_deref().unwrap_or(send.file);
        let again = self.again("send_image_file", "image_path", send);
        let more = names([("caption", caption(send.text))]);
        let result = async {
            let work = self.send_file(
                &send.target,
                send.reply_to,
                "Image",
                ("photo", path),
                more,
                &again,
            );
            match work.await? {
                Ok(result) => Ok(result),
                Err(problem) => {
                    self.photo_as_document(send, path, small.is_some(), &problem)
                        .await
                }
            }
        }
        .await;
        remove(small).await;
        result
    }

    async fn photo_as_document(
        &self,
        send: &Send<'_>,
        path: &str,
        is_small: bool,
        problem: &Problem<'_>,
    ) -> Done<Value> {
        let (app, file) = (self.name(), send.file);
        let words = ["Photo_invalid_dimensions", "PHOTO_INVALID_DIMENSIONS"];
        if words.iter().any(|words| problem.shown.contains(words)) {
            tracing::info!(
                "[{app}] Image dimensions exceed Telegram photo limits, sending as document: {file}"
            );
        } else {
            let shown = problem.safe_text().await;
            tracing::warn!(
                "[{app}] Failed to send Telegram local image as photo, trying document fallback: {shown}"
            );
        }
        let name = if is_small {
            let ending = ending(file);
            format!("{}.jpg", &base(file)[..base(file).len() - ending.len()])
        } else {
            base(file).to_owned()
        };
        let named = json!({
            "chat_id": send.target.given, "file_path": path, "caption": send.text, "file_name": name,
            "reply_to": send.reply_to, "metadata": self.it.given("metadata"),
        });
        let error = match caught(self.it.call_named("send_document", (), named).await)? {
            Ok(result) => return Ok(result),
            Err(error) => Problem::new(&self.it, error).await?.shown,
        };
        tracing::error!(
            "[{app}] Failed to send Telegram local image as document, falling back to base adapter: {error}"
        );
        let args = json!([send.target.given, file, send.text, send.reply_to]);
        self.as_text("send_image_file", args).await
    }

    /// Sends a file of the internet or a picture in the memory, without a second way.
    async fn send_direct(
        &self,
        send: &Send<'_>,
        method: &str,
        what: &str,
        key: &str,
        file: Value,
    ) -> Done<Result<Value, Problem<'a>>> {
        let upload = Upload {
            method: (self.it.clone(), method),
            what,
            named: names([(key, file), ("caption", caption(send.text))]),
            rewind: Rewind::Nothing,
        };
        Ok(
            match self.upload(&send.target, send.reply_to, upload).await? {
                Ok(message) => Ok(value(&sent(self.number_of(message).await?))?),
                Err(problem) => Err(problem),
            },
        )
    }

    /// The same, and the pause that Telegram can want.
    async fn direct_or_later(
        &self,
        send: &Send<'_>,
        request: impl Future<Output = Done<Result<Value, Problem<'a>>>>,
        again: &Again,
        what: &str,
    ) -> Done<Result<Value, Problem<'a>>> {
        let (problem, is_from_request) = match caught(request.await)? {
            Ok(Ok(result)) => return Ok(Ok(result)),
            Ok(Err(problem)) => (problem, true),
            Err(error) => (Problem::new(&self.it, error).await?, false),
        };
        let result = self
            .after_upload(&send.target, &problem, is_from_request, again, what, true)
            .await?;
        Ok(result.ok_or(problem))
    }

    async fn send_photo_of_internet(&self, send: &Send<'_>) -> Done<Value> {
        let app = self.name();
        let args = || json!([send.target.given, send.file, send.text, send.reply_to]);
        let is_safe: bool = self
            .it
            .function("utils.url_safety:is_safe_url", [send.file])
            .await?;
        if !is_safe {
            tracing::warn!("[{app}] Blocked unsafe image URL (SSRF protection)");
            return self.as_text("send_image", args()).await;
        }
        let again = self.again("send_image", "image_url", send);
        let request = self.send_direct(
            send,
            "_bot.send_photo",
            "URL photo",
            "photo",
            send.file.into(),
        );
        let problem = match self
            .direct_or_later(send, request, &again, "URL photo")
            .await?
        {
            Ok(result) => return Ok(result),
            Err(problem) => problem,
        };
        let shown = problem.safe_text().await;
        tracing::warn!("[{app}] URL-based send_photo failed, trying file upload: {shown}");
        let request = async {
            let photo = self.fetch(send.file).await?;
            self.send_direct(
                send,
                "_bot.send_photo",
                "uploaded photo",
                "photo",
                json!(photo),
            )
            .await
        };
        let problem = match self
            .direct_or_later(send, request, &again, "uploaded photo")
            .await?
        {
            Ok(result) => return Ok(result),
            Err(problem) => problem,
        };
        let shown = problem.safe_text().await;
        tracing::error!("[{app}] File upload send_photo also failed: {shown}");
        self.as_text("send_image", args()).await
    }

    /// Gets a picture of the internet. The client of Hermes checks each address on the way, so that no picture can come
    /// from the own network.
    async fn fetch(&self, address: &str) -> Done<Option<Live<'a>>> {
        let guard = Object::name("gateway.platforms.base:ssrf_redirect_guard");
        let named = json!({"timeout": 30.0, "event_hooks": {"response": [guard]}});
        let make = self
            .it
            .other("utils.url_safety:create_ssrf_safe_async_client");
        let client = make.open("", (), named).await?;
        let content = async {
            let answer = client
                .object()?
                .open("stream", ("GET", address), json!({}))
                .await?;
            let content = async {
                let body = answer.object()?;
                body.call::<Value>("raise_for_status", ()).await?;
                let read = self
                    .it
                    .other("gateway.platforms.base:read_httpx_body_with_limit");
                read.make_named("", [body], json!({"media_type": "image"}))
                    .await
            }
            .await;
            answer.leave(content).await
        }
        .await;
        client.leave(content).await
    }

    async fn send_moving_picture(&self, send: &Send<'_>) -> Done<Value> {
        let again = self.again("send_animation", "animation_url", send);
        let method = "_bot.send_animation";
        let request = self.send_direct(send, method, "animation", "animation", send.file.into());
        let problem = match self
            .direct_or_later(send, request, &again, "animation")
            .await?
        {
            Ok(result) => return Ok(result),
            Err(problem) => problem,
        };
        let (app, shown) = (self.name(), problem.safe_text().await);
        tracing::error!(
            "[{app}] Failed to send Telegram animation, falling back to photo: {shown}"
        );
        let args = json!([send.target.given, send.file, send.text, send.reply_to]);
        let named = json!({"metadata": self.it.given("metadata")});
        self.it.call_named("send_image", args, named).await
    }

    /// Sends a sound with its text. When Telegram does not understand the signs of the text, it goes out without them.
    async fn send_sound(
        &self,
        send: &Send<'_>,
        file: &Live<'a>,
        key: &'static str,
        more: Map<String, Value>,
    ) -> Done<Result<Value, Problem<'a>>> {
        let app = self.name();
        let mut texts = Vec::new();
        if let Some(text) = send.text.filter(|text| !text.is_empty()) {
            match caught(self.it.call::<String>("format_message", [text]).await)? {
                Ok(text) if text.encode_utf16().count() <= MOST_CAPTION => {
                    texts.push((text.into(), telegram_form()));
                }
                Ok(_) => {}
                Err(error) => tracing::debug!(
                    "[{app}] voice caption MarkdownV2 formatting failed; sending plain caption: {}",
                    error.text()
                ),
            }
        }
        texts.push((caption(send.text), Value::Null));
        for (text, form) in texts {
            let has_form = !form.is_null();
            let mut named = names([(key, json!(file)), ("caption", text), ("parse_mode", form)]);
            named.extend(more.clone());
            let upload = Upload {
                method: (self.it.clone(), &format!("_bot.send_{key}")),
                what: key,
                named,
                rewind: Rewind::Files(vec![file.clone()]),
            };
            let problem = match self.upload(&send.target, send.reply_to, upload).await? {
                Ok(message) => return Ok(Ok(value(&sent(self.number_of(message).await?))?)),
                Err(problem) => problem,
            };
            if !has_form || !problem.is_wrong_text(SIGNS).await? {
                return Ok(Err(problem));
            }
            let shown = problem.safe_text().await;
            tracing::warn!("[{app}] voice caption MarkdownV2 rejected, retrying plain: {shown}");
            file.call::<Value>("seek", [0]).await?;
        }
        Err(HermesError::new(
            "builtins:RuntimeError",
            "Telegram send_voice failed for all caption variants",
        ))
    }

    /// Sends the file as the kind of sound that Telegram has for its ending.
    async fn send_as_sound(&self, send: &Send<'_>, path: &str) -> Done<Result<Value, Problem<'a>>> {
        let thread = self.it.other("asyncio:to_thread");
        let tool = |name: &str| Object::name(&format!("{ADAPTER}:{name}"));
        // Telegram does not find the length of a long sound itself.
        let length: Value = thread
            .call("", (tool("_probe_voice_duration_seconds"), path))
            .await?;
        let mut more = names([("duration", length)]);
        let file = self
            .it
            .other("builtins:open")
            .part_of("", (path, "rb"))
            .await?;
        let work = async {
            match ending(path).as_str() {
                ".ogg" | ".opus" => self.send_sound(send, &file, "voice", more).await,
                ".mp3" | ".m4a" => {
                    let known: Dict = thread.call("", (tool("audio_player_fields"), path)).await?;
                    more.extend(known.0);
                    let cover = more.remove("thumbnail_path").filter(is_true);
                    if let Some(cover) = &cover {
                        more.insert("thumbnail".to_owned(), cover.clone());
                    }
                    let result = self.send_sound(send, &file, "audio", more).await;
                    remove(cover.as_ref().and_then(Value::as_str).map(str::to_owned)).await;
                    result
                }
                _ => {
                    let named = json!({
                        "chat_id": send.target.given, "file_path": path, "caption": send.text,
                        "reply_to": send.reply_to, "metadata": self.it.given("metadata"),
                    });
                    self.it.call_named("send_document", (), named).await.map(Ok)
                }
            }
        };
        file.hold("", work).await
    }

    async fn send_voice(&self, send: &Send<'_>) -> Done<Value> {
        let (app, source) = (self.name(), send.file);
        let mut made = None;
        let work = async {
            if !tokio::fs::try_exists(source).await.unwrap_or(false) {
                return value(&failed(missing("Audio", source))).map(Ok);
            }
            let is_bubble = send.others.get("is_voice").is_some_and(is_true);
            if is_bubble && !matches!(ending(source).as_str(), ".ogg" | ".opus") {
                let change = Object::name("gateway.platforms.base:transcode_to_ogg_opus");
                let changed: Option<String> = self.it.function("asyncio:to_thread", (change, source)).await?;
                made = changed.filter(|path| !path.is_empty());
                if made.is_none() {
                    let name = base(source);
                    tracing::warn!(
                        "[{app}] voice transcode unavailable for {name} — sending original format (install ffmpeg \
                         for voice bubbles)"
                    );
                }
            }
            self.send_as_sound(send, made.as_deref().unwrap_or(source)).await
        }
        .await;
        let path = made.as_deref().unwrap_or(source);
        let result = async {
            let (problem, is_from_request) = match caught(work)? {
                Ok(Ok(result)) => return Ok(result),
                Ok(Err(problem)) => (problem, true),
                Err(error) => (Problem::new(&self.it, error).await?, false),
            };
            let (again, what) = (
                self.again("send_voice", "audio_path", send),
                format!("voice {}", base(source)),
            );
            let known = self.after_upload(
                &send.target,
                &problem,
                is_from_request,
                &again,
                &what,
                false,
            );
            if let Some(result) = known.await? {
                return Ok(result);
            }
            let shown = problem.safe_text().await;
            tracing::error!(
                "[{app}] Failed to send Telegram voice/audio, falling back to base adapter: {shown}"
            );
            let args = json!([send.target.given, path, send.text, send.reply_to]);
            self.as_text("send_voice", args).await
        }
        .await;
        remove(made).await;
        result
    }
}

/// Deletes a file that was only for this send.
pub(super) async fn remove(path: Option<String>) {
    if let Some(path) = path {
        // It is not important when somebody else deleted it.
        tokio::fs::remove_file(path).await.ok();
    }
}

/// A rule that sends one file. `$file` is the name of the argument with the path or the address.
macro_rules! send {
    ($name:literal, $file:ident, [$($more:ident),*], |$adapter:ident, $send:ident| $work:expr) => {
        flow!(
            concat!("plugins.platforms.telegram.adapter:TelegramAdapter.", $name),
            needs!(uploads!(""), limits!()),
            |call, chat_id: Value, $file: String, caption: Option<String>, reply_to: Value, metadata: Option<Dict>| async {
                let $adapter = Adapter::of(call).with_own_uploads()?;
                let others: Map<String, Value> = [$(stringify!($more)),*].into_iter()
                    .filter_map(|name: &str| call.get::<Dict>(name)).flat_map(|others| others.0).collect();
                let $send = Send {
                    target: Target::new(&chat_id, metadata.as_ref())?,
                    file: &$file,
                    text: caption.as_deref(),
                    reply_to: &reply_to,
                    others,
                };
                $work.await
            }
        )
    };
}

/// The answer without a bot.
fn not_connected() -> Done<Value> {
    value(&failed("Not connected"))
}

/// These functions also do the work of the helpers that only they call:
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._caption_1024` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._media_send_kwargs` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._missing_media_path_error` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._send_voice_bubble` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._warn_then` of Hermes
pub(super) const RULES: &[Rule] = &[
    send!("send_voice", audio_path, [kwargs], |adapter, send| async {
        if adapter.is("_bot", false) {
            adapter.send_voice(&send).await
        } else {
            not_connected()
        }
    }),
    send!("send_image_file", image_path, [kwargs], |adapter, send| {
        adapter.send_photo_file(&send)
    }),
    send!("send_video", video_path, [kwargs], |adapter, send| adapter
        .send_video(&send)),
    send!("send_image", image_url, [], |adapter, send| async {
        if adapter.is("_bot", false) {
            adapter.send_photo_of_internet(&send).await
        } else {
            not_connected()
        }
    }),
    send!("send_animation", animation_url, [], |adapter, send| async {
        if adapter.is("_bot", false) {
            adapter.send_moving_picture(&send).await
        } else {
            not_connected()
        }
    }),
    flow!(
        "plugins.platforms.telegram.telegram_split:send_reply_document",
        needs!(uploads!(".adapter."), limits!()),
        |call,
         chat_id: Value,
         file_path: String,
         caption: Option<String>,
         file_name: Option<String>,
         reply_to: Value,
         metadata: Option<Dict>| async {
            let adapter = Adapter::given(call).with_own_uploads()?;
            let send = Send {
                target: Target::new(&chat_id, metadata.as_ref())?,
                file: &file_path,
                text: caption.as_deref(),
                reply_to: &reply_to,
                others: names([("file_name", file_name.as_deref().into())]),
            };
            adapter
                .send_reply_document(&send, file_name.as_deref())
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_document",
        needs!(uploads!(""), limits!()),
        |call,
         chat_id: Value,
         file_path: String,
         caption: Option<String>,
         file_name: Option<String>,
         reply_to: Value,
         metadata: Option<Dict>,
         kwargs: Dict| async {
            let adapter = Adapter::of(call).with_own_uploads()?;
            let mut others = kwargs.0;
            others.insert("file_name".to_owned(), file_name.as_deref().into());
            let send = Send {
                target: Target::new(&chat_id, metadata.as_ref())?,
                file: &file_path,
                text: caption.as_deref(),
                reply_to: &reply_to,
                others,
            };
            adapter.send_document(&send, file_name.as_deref()).await
        }
    ),
];
