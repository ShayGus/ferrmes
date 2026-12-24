//! One request with a file, and what comes after a failed one.
//!
//! A failure that surely left nothing in the chat goes out again, up to three times. When Telegram wants a wait, a
//! short one is here, and after a long one the file goes out by itself. An upload that is maybe in the chat never goes
//! out a second time.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::{
    ADAPTER, Done,
    adapter::{Adapter, settings},
    errors::{Kind, Problem, log},
    ids,
    message::needs,
    routes::{Place, forget_topic, goes_without_reply},
    send::{Target, value},
    sent::{Sent, failed, flooded, sent},
};
use crate::{
    access::ask::is_a,
    delivery::caught,
    python::{is_true, repr},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python, inner},
        values::{Dict, to_text},
    },
};

/// How often a request goes out when nothing gets into the chat.
const TRIES: u32 = 3;
/// How often an upload waits for a pause that other messages make longer.
const MOST_WAITS: u32 = 3;
const KNOWN_PAUSE: &str = "plugins.platforms.telegram.telegram_media_flood:_KnownFloodWindow";
const STAGE: &str = "plugins.platforms.telegram.telegram_media_flood:_FLOOD_STAGE";
const LATER: &str = "plugins.platforms.telegram.telegram_media_flood:TelegramMediaFloodMixin._defer_media_upload.\
                     <locals>._later";
const FORGET_COPY: &str = "plugins.platforms.telegram.telegram_media_flood:TelegramMediaFloodMixin.\
                           _defer_media_upload.<locals>.<lambda>";

/// Copies a file into a folder of its own, because the caller deletes the file after the send.
async fn own_copy(near: &Live<'_>, path: &str) -> Done<Option<String>> {
    let name = &path[path.rfind('/').map_or(0, |slash| slash + 1)..];
    let make = near.other("tempfile:mkdtemp");
    let mut folder = None;
    let work = async {
        let new: String = make
            .call_named("", (), json!({"prefix": "hermes-tg-flood-"}))
            .await?;
        let kept = format!("{new}/{name}");
        folder = Some(new);
        near.function::<Value>("shutil:copy2", (path, &kept))
            .await?;
        Ok(kept)
    };
    let error = match work.await {
        Ok(kept) => return Ok(Some(kept)),
        Err(error) => error,
    };
    if !is_a(near, &error, &["builtins:OSError"]).await? {
        return Err(error);
    }
    let error: String = near.function("builtins:str", [error]).await?;
    tracing::warn!("Could not keep a copy of {name} for the deferred upload: {error}");
    if let Some(folder) = folder {
        std::fs::remove_dir_all(folder).ok();
    }
    Ok(None)
}

/// The needs of a function that sends files.
macro_rules! uploads {
    ($on:literal $(, $more:literal)* $(,)?) => {
        settings!(
            $on,
            "_caption_1024.__qualname__",
            "_media_flood_recover.__qualname__",
            "_media_send_kwargs.__qualname__",
            "_metadata_thread_id.__qualname__",
            "_notification_kwargs.__qualname__",
            "_reply_to_message_id_for_send.__qualname__",
            "_send_local_file.__qualname__",
            "_send_media.__qualname__",
            "_send_with_dm_topic_reply_anchor_retry.__qualname__",
            "_thread_kwargs_for_send.__qualname__",
            $($more,)*
        )
    };
}
/// The other needs of such a function.
macro_rules! limits {
    () => {
        &[
            "gateway.platforms.helpers:MEDIA_UPLOAD_DEADLINE_MAX",
            "plugins.platforms.telegram.adapter:_FLOOD_INLINE_WAIT_CAP_SECS",
            "plugins.platforms.telegram.adapter:_MEDIA_SEND_DEADLINE",
            "plugins.platforms.telegram.adapter:_MEDIA_SEND_READ_TIMEOUT",
            "plugins.platforms.telegram.telegram_media_budget:MEDIA_WRITE_TIMEOUT",
            "plugins.platforms.telegram.telegram_media_flood:_FLOOD_STAGE.get()",
        ]
    };
}
pub(super) use {limits, uploads};

/// How the files of a request go back to their start for the next try.
pub(super) enum Rewind<'a> {
    /// There is no open file.
    Nothing,
    Files(Vec<Live<'a>>),
    /// A function of the caller.
    By(Live<'a>),
}

/// A request to Telegram with a file.
pub(super) struct Upload<'u, 'a> {
    /// The method of the bot: an object and the path to its method.
    pub(super) method: (Live<'a>, &'u str),
    /// Its name in the log.
    pub(super) what: &'u str,
    pub(super) named: Map<String, Value>,
    pub(super) rewind: Rewind<'a>,
}

impl Upload<'_, '_> {
    pub(super) async fn rewind(&self) -> Done<()> {
        match &self.rewind {
            Rewind::Nothing => Ok(()),
            Rewind::By(rewind) => rewind.call("", ()).await,
            Rewind::Files(files) => {
                for file in files {
                    file.call::<Value>("seek", [0]).await?;
                }
                Ok(())
            }
        }
    }
}

/// How to send the same file again from the start.
pub(super) struct Again {
    /// The method of the adapter with its arguments.
    pub(super) method: &'static str,
    pub(super) named: Value,
    /// The argument with the path of the file, and this path. The later send can use a copy of the file.
    pub(super) file: Option<(&'static str, String)>,
}

impl Again {
    async fn send(&self, adapter: &Live<'_>, path: Option<&str>) -> Done<Value> {
        let mut named = self.named.clone();
        if let (Some((name, _)), Some(path)) = (&self.file, path) {
            named[*name] = path.into();
        }
        adapter.call_named(self.method, (), named).await
    }

    fn path(&self) -> Option<&str> {
        self.file.as_ref().map(|(_, path)| path.as_str())
    }
}

/// The last part of a path.
pub(super) fn base(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// The error for a chat with an open pause. There was no request.
pub(super) fn known_pause(wait: f64) -> HermesError {
    let text = format!("Telegram flood window open; retry in {wait:.1} seconds");
    HermesError::new(KNOWN_PAUSE, text).with("retry_after", wait)
}

fn names<const N: usize>(names: [(&str, Value); N]) -> Map<String, Value> {
    let names = names.into_iter();
    names
        .map(|(name, value)| (name.to_owned(), value))
        .collect()
}

impl<'a> Adapter<'a> {
    /// Whether all functions around an upload are the ones of Hermes.
    pub(super) fn with_own_uploads(self) -> Done<Self> {
        const INSIDE: [&str; 10] = [
            "_caption_1024",
            "_media_flood_recover",
            "_media_send_kwargs",
            "_metadata_thread_id",
            "_notification_kwargs",
            "_reply_to_message_id_for_send",
            "_send_local_file",
            "_send_media",
            "_send_with_dm_topic_reply_anchor_retry",
            "_thread_kwargs_for_send",
        ];
        let is_own = INSIDE.iter().all(|method| self.own(method));
        if is_own { Ok(self) } else { Err(for_python()) }
    }

    fn limit(&self, name: &str) -> Value {
        self.outside(name).unwrap_or_default()
    }

    /// How far the upload is on its way through a pause: 0 is new, 1 is the second try here, and 2 is the later send.
    pub(super) fn stage(&self) -> i64 {
        self.outside(&format!("{STAGE}.get()")).unwrap_or(0)
    }

    /// The names that each request with a file has.
    pub(super) fn upload_names(
        &self,
        target: &Target<'_>,
        reply_to: &Value,
    ) -> Done<Map<String, Value>> {
        let mode = self.reply_mode();
        let reply_to = target.place.reply_to(reply_to, &mode);
        let read = self.limit(&format!("{ADAPTER}:_MEDIA_SEND_READ_TIMEOUT"));
        let mut named = names([
            ("chat_id", target.chat.clone()),
            ("reply_to_message_id", reply_to.into()),
            ("read_timeout", read),
        ]);
        named.extend(
            target
                .place
                .named(target.thread.as_deref(), reply_to, &mode)?,
        );
        named.extend(self.sound(target.place));
        Ok(named)
    }

    /// The limits of time for these files. A large file on a slow line gets more time.
    pub(super) async fn upload_limits(
        &self,
        files: &[&Value],
    ) -> Done<(Map<String, Value>, Value)> {
        let read = self.limit(&format!("{ADAPTER}:_MEDIA_SEND_READ_TIMEOUT"));
        let most = self.limit(&format!("{ADAPTER}:_MEDIA_SEND_DEADLINE"));
        let count = "gateway.platforms.helpers:media_upload_seconds";
        let more: f64 = self.it.function(count, [files]).await?;
        if more <= 0.0 {
            return Ok((names([("read_timeout", read)]), most));
        }
        let number = |limit: &Value| limit.as_f64().ok_or_else(for_python);
        let write = number(
            &self.limit("plugins.platforms.telegram.telegram_media_budget:MEDIA_WRITE_TIMEOUT"),
        )?;
        let end = number(&self.limit("gateway.platforms.helpers:MEDIA_UPLOAD_DEADLINE_MAX"))?;
        let most = number(&most)?;
        let limits = names([
            ("read_timeout", (number(&read)? + more).into()),
            ("write_timeout", (write + more).into()),
        ]);
        Ok((limits, most.max(end.min(1.5f64.mul_add(more, most))).into()))
    }

    /// Does the work in the turn of the chat, and only while the chat has no pause. No other message can come between
    /// the parts of an answer.
    async fn in_turn<T>(&self, chat: &Value, work: impl AsyncFnOnce() -> Done<T>) -> Done<T> {
        let stage = self.stage();
        let mut work = Some(work);
        for waits in 0.. {
            let turn = async {
                let wait = self
                    .it
                    .call::<Option<f64>>("_send_flood_cooldown_remaining", [chat])
                    .await?;
                let Some(wait) = wait else {
                    let work = work.take().ok_or_else(for_python)?;
                    return work().await.map(Ok);
                };
                let is_long = stage == 1 && wait > self.most_wait().await?;
                if stage == 0 || waits >= MOST_WAITS || is_long {
                    Err(known_pause(wait))
                } else {
                    Ok(Err(wait))
                }
            };
            match self.it.within("_chat_send_lock", [chat], turn).await? {
                Ok(done) => return Ok(done),
                Err(wait) => self.sleep(&wait.into()).await?,
            }
        }
        Err(for_python())
    }

    async fn ask_with_file(
        &self,
        upload: &Upload<'_, 'a>,
        named: Map<String, Value>,
        limit: &Value,
    ) -> Done<Option<Live<'a>>> {
        let (bot, method) = &upload.method;
        let work = bot.later_named(method, (), named.into()).await?;
        let limit = json!({"timeout": limit, "label": "telegram-media-send", "dump_on_blocked_loop": false});
        let wait = self
            .it
            .other(&format!("{ADAPTER}:_await_with_thread_deadline"));
        wait.make_named("", [work], limit).await
    }

    /// Sends one request in the turn of its chat. When the answered message or the topic is gone, it goes out without
    /// it.
    pub(super) async fn send_to_topic(
        &self,
        place: &Place<'_>,
        upload: &Upload<'_, 'a>,
        limit: &Value,
        was_again: bool,
    ) -> Done<Option<Live<'a>>> {
        let chat = upload.named.get("chat_id").unwrap_or(&Value::Null);
        let shown = to_text(chat).ok_or_else(for_python)?;
        let work = async || {
            let (mut named, mut was_again) = (upload.named.clone(), was_again);
            loop {
                let error = match caught(self.ask_with_file(upload, named.clone(), limit).await)? {
                    Ok(message) => return Ok(message),
                    Err(error) => error,
                };
                let problem = Problem::new(&self.it, error).await?;
                let is_gone = place.may_leave_topic(&shown) && problem.is_topic_gone(&shown);
                let has = |name: &str| named.get(name).is_some_and(is_true);
                let has_thread = has("message_thread_id");
                let reply_to = named.get("reply_to_message_id").unwrap_or(&Value::Null);
                if goes_without_reply(place, reply_to, &problem).await {
                    named.insert("reply_to_message_id".to_owned(), Value::Null);
                } else if is_gone && has_thread && !was_again {
                    was_again = true;
                } else if is_gone && (has_thread || has("direct_messages_topic_id")) {
                    ids::leave_topic(&mut named);
                    forget_topic(self, chat, &place.thread()?.into(), place).await?;
                } else {
                    return Err(problem.error);
                }
                let route = [
                    "message_thread_id",
                    "direct_messages_topic_id",
                    "reply_to_message_id",
                ];
                let route = route.map(|name| (name, named.get(name).cloned().unwrap_or_default()));
                let (app, what, route) = (self.name(), upload.what, repr(&names(route).into()));
                let shown = problem.safe_text().await;
                tracing::warn!(
                    "[{app}] Telegram {what} rejected ({shown}), retrying with routing {route}"
                );
                upload.rewind().await?;
            }
        };
        self.in_turn(chat, work).await
    }

    /// Sends one file. The inner error is one of the request, and only then the file can be in the chat.
    pub(super) async fn upload(
        &self,
        target: &Target<'_>,
        reply_to: &Value,
        mut upload: Upload<'_, 'a>,
    ) -> Done<Result<Option<Live<'a>>, Problem<'a>>> {
        const FILES: [&str; 9] = [
            "animation",
            "audio",
            "document",
            "photo",
            "sticker",
            "video",
            "video_note",
            "voice",
            "thumbnail",
        ];
        let files = FILES.map(|name| upload.named.get(name).unwrap_or(&Value::Null));
        let (limits, most) = self.upload_limits(&files).await?;
        let mut named = self.upload_names(target, reply_to)?;
        named.extend(limits);
        named.append(&mut upload.named);
        upload.named = named;
        for tries in 1.. {
            let error = match caught(
                self.send_to_topic(&target.place, &upload, &most, false)
                    .await,
            )? {
                Ok(message) => return Ok(Ok(message)),
                Err(error) => error,
            };
            let problem = Problem::new(&self.it, error).await?;
            if tries == TRIES || !matches!(problem.kind().await?, Kind::Unsent | Kind::ServerError)
            {
                return Ok(Err(problem));
            }
            let (what, wait, shown) = (upload.what, 1 << (tries - 1), problem.safe_text().await);
            tracing::warn!(
                "[Telegram] {what} not sent (attempt {tries}/{TRIES}), retrying in {wait}s: {shown}"
            );
            self.sleep(&f64::from(wait).into()).await?;
            upload.rewind().await?;
        }
        Err(for_python())
    }

    /// Sends the file again after the pause that Telegram wants. `None` means that this was no pause, or that all tries
    /// are used.
    pub(super) async fn after_pause(
        &self,
        target: &Target<'_>,
        problem: &Problem<'_>,
        again: &Again,
        what: &str,
    ) -> Done<Option<Value>> {
        let Some(wait) = problem.wait().await? else {
            return Ok(None);
        };
        let (stage, is_known) = (self.stage(), problem.error.is(KNOWN_PAUSE));
        if stage >= 2 {
            if !is_known {
                self.start_pause(target, wait).await?;
            }
            self.sleep(&wait.into()).await?;
            return Ok(None);
        }
        if is_known {
            let refused = flooded(&wait.into());
            return self
                .send_later(target, again, wait, refused, what)
                .await
                .map(Some);
        }
        if stage == 0 && wait <= self.most_wait().await? {
            let app = self.name();
            tracing::warn!("[{app}] Telegram flood control on {what}, retrying in {wait:.1}s");
            if wait > 0.0 {
                self.start_pause(target, wait).await?;
            }
            self.sleep(&wait.into()).await?;
            let stage = self.it.other(STAGE);
            let old = stage.make("set", [1]).await?;
            let result = again.send(&self.it, again.path()).await;
            stage.call::<()>("reset", [old]).await?;
            return result.map(Some);
        }
        let refused = self.start_pause(target, wait).await?;
        self.send_later(target, again, wait, refused, what)
            .await
            .map(Some)
    }

    /// Starts the send after a long pause. The callers delete their files, so it takes a copy. The result says that this
    /// send tells the person about a failure.
    async fn send_later(
        &self,
        target: &Target<'_>,
        again: &Again,
        wait: f64,
        mut refused: Sent,
        what: &str,
    ) -> Done<Value> {
        let app = self.name();
        tracing::warn!(
            "[{app}] Telegram flood control on {what}; re-uploading natively in {wait:.0}s"
        );
        let copy = match again.path() {
            Some(path) => {
                let copy = "plugins.platforms.telegram.telegram_media_flood:_owned_private_copy";
                self.it.function::<Option<String>>(copy, [path]).await?
            }
            None => None,
        };
        let known = json!({
            "self": self.it, "method": again.method, "named": again.named, "what": what, "wait": wait,
            "name": again.file.as_ref().map(|(name, _)| name), "source": again.path(), "kept": copy,
            "chat_id": target.given, "metadata": self.it.given("metadata"),
        });
        let missing = || HermesError::new("builtins:RuntimeError", "there is no event loop");
        let work = self
            .it
            .callback(LATER, known, &[])
            .await?
            .ok_or_else(missing)?;
        let work = work.later("", ()).await?;
        let clock = self
            .it
            .other("asyncio:get_running_loop")
            .part_of("", ())
            .await?;
        let task = clock
            .later("create_task", [work])
            .await?
            .ok_or_else(missing)?;
        if let Some(copy) = &copy {
            let forget = self
                .it
                .callback(FORGET_COPY, json!({"kept": copy}), &["_t"])
                .await?;
            task.call::<()>("add_done_callback", [forget]).await?;
        }
        if let Some(running) = self.it.child("_background_tasks").await?
            && running.is_one_of(&["builtins:set"]).await?
        {
            running.call::<()>("add", [&task]).await?;
            task.call::<()>("add_done_callback", [running.part("discard").await?])
                .await?;
        }
        refused.add([
            ("failure_notice_sent", true.into()),
            ("deferred_upload", true.into()),
        ]);
        value(&refused)
    }

    /// The end of [`Self::send_later`], in its own task.
    async fn send_now(
        &self,
        target: &Target<'_>,
        again: &Again,
        wait: f64,
        copy: Option<&str>,
        what: &str,
    ) -> Done<()> {
        self.sleep(&wait.into()).await?;
        self.it.other(STAGE).make("set", [2]).await?;
        let (app, path) = (self.name(), copy.or_else(|| again.path()));
        let result = match caught(again.send(&self.it, path).await)? {
            Ok(result) => serde_json::from_value::<Sent>(result).ok(),
            Err(error) => {
                let error = Problem::new(&self.it, error).await?.safe_text().await;
                tracing::error!("[{app}] Deferred upload of {what} failed: {error}");
                None
            }
        };
        if result.as_ref().is_some_and(|result| result.fields.success) {
            tracing::info!("[{app}] Deferred upload of {what}: delivered");
            return Ok(());
        }
        let error = match &result {
            Some(result) => self.shown(&result.fields.error).await?,
            None => "raised".to_owned(),
        };
        let is_told = match (&result, path) {
            (Some(result), Some(path)) if !path.is_empty() => {
                result.fields.retry_after.is_null()
                    && tokio::fs::try_exists(path).await.unwrap_or(false)
            }
            (Some(result), _) => result.fields.retry_after.is_null(),
            (None, _) => false,
        };
        if is_told {
            tracing::error!("[{app}] Deferred upload of {what}: {error}");
            return Ok(());
        }
        log(
            &self.it,
            "error",
            format!("[{app}] Deferred upload of {what} lost: {error}"),
        )
        .await?;
        for waits in 0..=MOST_WAITS + 1 {
            let tell = async {
                let wait = self.pause(target).await?;
                if wait.is_none() {
                    let named = json!({
                        "is_voice": what.starts_with("voice "), "metadata": self.it.given("metadata"),
                    });
                    let args = (target.given, again.path().unwrap_or_default());
                    self.it
                        .call_named::<Value>("_notify_media_delivery_failure", args, named)
                        .await?;
                }
                Ok(wait)
            };
            let Some(wait) = self
                .it
                .within("_chat_send_lock", [target.given], tell)
                .await?
            else {
                return Ok(());
            };
            if waits <= MOST_WAITS {
                self.sleep(&wait.into()).await?;
            }
        }
        tracing::error!("[{app}] Failure notice for {what} not sent: flood window kept re-arming");
        Ok(())
    }

    /// The result of an upload that is maybe in the chat, else `None`.
    pub(super) async fn unconfirmed(
        &self,
        problem: &Problem<'_>,
        what: &str,
        is_failure: bool,
    ) -> Done<Option<Sent>> {
        if problem.kind().await? != Kind::Lost {
            return Ok(None);
        }
        let shown = problem.safe_text().await;
        tracing::warn!(
            "[Telegram] {what} unconfirmed (it may already be in the chat, not resending): {shown}"
        );
        Ok(Some(if is_failure {
            failed(shown).with_raw(json!({"delivery_uncertain": true, "failure_notice_sent": true}))
        } else {
            let result = sent(Value::Null);
            result.with_raw(json!({"ambiguous": true, "error": shown}))
        }))
    }

    /// What is known about a failed upload, or `None` when the file must go another way.
    pub(super) async fn after_upload(
        &self,
        target: &Target<'_>,
        problem: &Problem<'_>,
        is_from_request: bool,
        again: &Again,
        what: &str,
        is_failure: bool,
    ) -> Done<Option<Value>> {
        if let Some(result) = self.after_pause(target, problem, again, what).await? {
            return Ok(Some(result));
        }
        if !is_from_request {
            return Ok(None);
        }
        let result = self.unconfirmed(problem, what, is_failure).await?;
        result.as_ref().map(value).transpose()
    }

    /// Sends a file of this computer. The inner error is for a file that must go another way.
    ///
    /// `key` is the name of the file in the request, `path` its place, and `more` has the other names. `source` is the file that the next
    /// try starts with.
    pub(super) async fn send_file(
        &self,
        target: &Target<'_>,
        reply_to: &Value,
        label: &str,
        (key, path): (&'static str, &str),
        more: Map<String, Value>,
        again: &Again,
    ) -> Done<Result<Value, Problem<'a>>> {
        if !self.is("_bot", false) {
            return value(&failed("Not connected")).map(Ok);
        }
        if !tokio::fs::try_exists(path).await.unwrap_or(false) {
            return value(&failed(missing(label, path))).map(Ok);
        }
        let what = format!("{key} {}", base(path));
        let send = async {
            let open = self.it.other("asyncio:to_thread");
            let file = open
                .part_of("", (open.other("builtins:open"), path, "rb"))
                .await?;
            let work = async {
                let mut named = names([(key, json!(file))]);
                named.extend(more);
                let upload = Upload {
                    method: (self.it.clone(), &format!("_bot.send_{key}")),
                    what: key,
                    named,
                    rewind: Rewind::Files(vec![file.clone()]),
                };
                Ok(match self.upload(target, reply_to, upload).await? {
                    Ok(message) => Ok(value(&sent(self.number_of(message).await?))?),
                    Err(problem) => Err(problem),
                })
            };
            file.hold("", work).await
        };
        let (problem, is_from_request) = match caught(send.await)? {
            Ok(Ok(result)) => return Ok(Ok(result)),
            Ok(Err(problem)) => (problem, true),
            Err(error) => (Problem::new(&self.it, error).await?, false),
        };
        let result = self
            .after_upload(target, &problem, is_from_request, again, &what, false)
            .await?;
        Ok(result.ok_or(problem))
    }
}

/// The error for a file that is not there. The paths of a box for programs exist only in it.
pub(super) fn missing(label: &str, path: &str) -> String {
    let mut error = format!("{label} file not found: {path}");
    if ["/workspace/", "/output/", "/outputs/"]
        .iter()
        .any(|start| path.starts_with(start))
    {
        error += " (path may only exist inside the Docker sandbox. Bind-mount a host directory and emit the \
                  host-visible path in MEDIA: for gateway file delivery.)";
    }
    error
}

/// These functions also do the work of the helpers that only they call:
/// - `plugins.platforms.telegram.telegram_media_flood:TelegramMediaFloodMixin._defer_media_upload` of Hermes
/// - `plugins.platforms.telegram.telegram_media_flood:TelegramMediaFloodMixin._media_flood_recover` of Hermes
/// - `plugins.platforms.telegram.telegram_media_flood:TelegramMediaFloodMixin._send_local_file` of Hermes
pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.telegram_media_flood:TelegramMediaFloodMixin._send_media",
        needs!(uploads!(""), limits!()),
        |call,
         chat_id: Value,
         reply_to: Value,
         metadata: Option<Dict>,
         media_label: String,
         media_kwargs: Dict| async {
            let target = Target::new(&chat_id, metadata.as_ref())?;
            let adapter = Adapter::of(call).with_own_uploads()?;
            let upload = Upload {
                method: (Live::argument(call, "send_fn"), ""),
                what: &media_label,
                named: media_kwargs.0,
                rewind: Live::optional(call, "reset_media").map_or(Rewind::Nothing, Rewind::By),
            };
            match adapter.upload(&target, &reply_to, upload).await? {
                Ok(message) => Ok(message),
                Err(problem) => {
                    let mark = "_hermes_telegram_media_request_error";
                    let set = adapter.it.other("builtins:setattr");
                    set.call::<()>("", (&problem.error, mark, true)).await?;
                    Err(problem.error)
                }
            }
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._send_with_dm_topic_reply_anchor_retry",
        needs!(uploads!(""), limits!()),
        |call,
         send_kwargs: Dict,
         metadata: Option<Dict>,
         media_label: String,
         deadline: Value,
         same_thread_retried: bool| async {
            let adapter = Adapter::of(call);
            let upload = Upload {
                method: (Live::argument(call, "send_fn"), ""),
                what: &media_label,
                named: send_kwargs.0,
                rewind: Live::optional(call, "reset_media").map_or(Rewind::Nothing, Rewind::By),
            };
            let place = Place::new(metadata.as_ref());
            place.thread()?;
            let limit = if is_true(&deadline) {
                deadline
            } else {
                adapter.limit(&format!("{ADAPTER}:_MEDIA_SEND_DEADLINE"))
            };
            adapter
                .send_to_topic(&place, &upload, &limit, same_thread_retried)
                .await
        }
    ),
    flow!(
        LATER,
        needs!(uploads!(""), limits!()),
        |call,
         method: String,
         named: Value,
         name: Option<String>,
         source: Option<String>,
         kept: Option<String>,
         wait: f64,
         what: String,
         chat_id: Value| async {
            let method = super::media::METHODS
                .into_iter()
                .find(|known| *known == method);
            let name = super::media::PATHS
                .into_iter()
                .find(|known| Some(*known) == name.as_deref());
            let again = Again {
                method: method.ok_or_else(for_python)?,
                named,
                file: name.zip(source),
            };
            let target = Target::new(&chat_id, None)?;
            Adapter::of(call)
                .send_now(&target, &again, wait, kept.as_deref(), &what)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_media_flood:_keep_private_copy",
        |call, path: String| async { own_copy(&Live::argument(call, "path"), &path).await }
    ),
    inner!(
        "plugins.platforms.telegram.telegram_media_flood:_discard_finished_copy",
        |call| async {
            let copying = Live::argument(call, "copying");
            if !copying.call::<bool>("cancelled", ()).await?
                && copying
                    .call::<Option<HermesError>>("exception", ())
                    .await?
                    .is_none()
                && let Some(kept) = copying.call::<Option<String>>("result", ()).await?
                && let Some(folder) = Path::new(&kept).parent()
            {
                tokio::fs::remove_dir_all(folder).await.ok();
            }
            Ok(())
        }
    ),
    inner!(FORGET_COPY, |_call, kept: String| async {
        if let Some((folder, _)) = kept.rsplit_once('/') {
            // The copy is only for this send, so a folder that stays is no fault of it.
            tokio::fs::remove_dir_all(folder).await.ok();
        }
        Ok::<_, HermesError>(())
    }),
];
