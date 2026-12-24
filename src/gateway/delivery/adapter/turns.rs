//! The way of one message: the agent answers, and the answer goes to the chat as sound, text and files. After it comes
//! the next message of the same chat.

use serde_json::{Value, json};

use super::{Result, caught, is_cancelled, tag};
use crate::gateway::{
    delivery::{
        objects::{shown, translated},
        sent::Sent,
        values::is_true,
    },
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple},
    },
};

const TURN: &str = "_hermes_run_generation";
const RECORD: &str =
    "gateway.platforms.base:BasePlatformAdapter._process_message_in_task.<locals>._record_delivery";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._get_human_delay",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let range: Option<Value> = this.field("_human_delay_range_ms").await?;
            if !range.is_some_and(|range| is_true(&range)) {
                return Ok(json!(0.0));
            }
            let range = this.part("_human_delay_range_ms").await?;
            let (least, most): (f64, f64) = (range.value(0).await?, range.value(1).await?);
            this.function("random:uniform", (least / 1000.0, most / 1000.0))
                .await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._wants_auto_tts",
        &[],
        |call, session_key: Value, text_content: Value, media_files: Vec<Value>| async {
            let this = Live::argument(call, "self");
            speaks(&this, &session_key, &text_content, &media_files).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._play_tts_file",
        &[],
        |call, text_content: String, first: bool| async {
            let this = Live::argument(call, "self");
            // Telegram shows a text of this size next to the sound, and then no message with the text follows.
            let is_short = !text_content.is_empty() && text_content.chars().count() <= 1024;
            let is_shown = first && is_short && is_telegram(&this).await?;
            let about = json!({
                "chat_id": Object::argument("event.source.chat_id"),
                "audio_path": this.given("tts_path"),
                "caption": is_shown.then_some(text_content),
                "metadata": this.given("metadata"),
            });
            let sent = this.make_named("play_tts", (), about).await?;
            this.given("record_delivery").run("", [&sent]).await?;
            let sent = Sent::of(call, sent).await?;
            Ok(is_shown && sent.is_success())
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._record_delivery_obligation",
        &[],
        |call| async {
            const ARGS: [&str; 7] = [
                "self",
                "event",
                "session_key",
                "text_content",
                "delivery_adapter",
                "is_ephemeral_response",
                "routing_metadata",
            ];
            let record = Live::name(call, "gateway.platforms.base:record_final_obligation");
            record.make("", ARGS.map(Object::argument)).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._finalize_delivery_obligation",
        &[],
        |call| async {
            const ARGS: [&str; 5] = [
                "self",
                "obligation_id",
                "result",
                "event",
                "delivery_adapter",
            ];
            let settle = Live::name(call, "gateway.platforms.base:finalize_final_obligation");
            settle.run("", ARGS.map(Object::argument)).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._final_delivery_metadata",
        &[],
        |call| async { Ok(Live::argument(call, "metadata")) }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.send_final_ledgered",
        &[],
        |call| async {
            const ARGS: [&str; 5] = ["self", "event", "session_key", "text_content", "metadata"];
            let send = Live::name(call, "gateway.platforms.base:send_ledgered_final");
            let about = json!({
                "reply_to": Object::argument("reply_to"),
                "is_ephemeral_response": Object::argument("is_ephemeral_response"),
            });
            send.make_named("", ARGS.map(Object::argument), about).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.ledger_attempted_final",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let [event, chat, answer] = ["event", "session_key", "response"].map(Object::argument);
            let about = json!({"is_ephemeral_response": false});
            let args = (answer, &event, &chat);
            let parts = this.part_of_named("_extract_response_content", args, about);
            let text: Value = parts.await?.field("text_content").await?;
            if !is_true(&text) {
                return Ok(false);
            }
            let keep = this.other("gateway.platforms.base:ledger_attempted");
            let Truth(is_kept) = keep
                .call("", (&this, event, chat, text, this.given("error")))
                .await?;
            Ok(is_kept)
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._release_turn_marker",
        &[],
        |call| async { release(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._send_final_text",
        &[],
        |call, ephemeral_ttl: Option<i64>| async {
            send_text(call, ephemeral_ttl.unwrap_or_default()).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._notify_turn_error",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let mut topic = None;
            if let Err(error) = caught(tell_error(&this, &mut topic).await)? {
                let (tag, error) = (tag(&this).await?, error.text());
                tracing::error!("{tag} Failed to send error notification to user: {error}");
            }
            Ok(topic)
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._process_message_background",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let event = this.given("event");
            let rights = this.other("gateway.profile_scope_prefetch:prefetched_delivery_scopes");
            let work = this.run(
                "_process_message_in_task",
                (&event, this.given("session_key")),
            );
            rights.within("", (&this, &event), work).await
        }
    ),
    inner!(RECORD, &[], |call| async {
        if let Some(sent) = Live::optional(call, "result") {
            let sent: Option<Value> = sent.known_field("success").await?;
            let is_sent = sent.is_some_and(|sent| is_true(&sent));
            Live::argument(call, "sent")
                .run("append", [is_sent])
                .await?;
        }
        Ok(())
    }),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._process_message_in_task",
        &[],
        |call, session_key: Value| async { Turn::begin(call, session_key).await?.run().await }
    ),
];

async fn is_telegram(this: &Live<'_>) -> Result<bool> {
    let app: Option<Value> = this.known_field("platform.value").await?;
    Ok(app.is_some_and(|app| app == "telegram"))
}

/// Whether the answer to a voice message is spoken too. It is not when the person heard it already, or when the agent
/// made a sound file.
async fn speaks(this: &Live<'_>, chat: &Value, text: &Value, files: &[Value]) -> Result<bool> {
    let event = this.given("event");
    let place: Value = event.field("source.chat_id").await?;
    let turn = this
        .given("interrupt_event")
        .known_field::<Value>(TURN)
        .await?;
    if !this.says("_should_auto_tts_for_chat", [place]).await?
        || event.field::<Value>("message_type.value").await? != "voice"
        || !is_true(text)
    {
        return Ok(false);
    }
    let is_sound: Value = this
        .function("gateway.platforms.base:_AUDIO_EXTS.copy", ())
        .await?;
    let is_sound = |path: &str| {
        let ending = crate::gateway::delivery::media::ending(path);
        let known = crate::gateway::rules::values::members(&is_sound);
        known.is_some_and(|known| known.iter().any(|known| *known == ending.as_str()))
    };
    let path = |file: &Value| {
        let file = crate::gateway::rules::values::members(file)?;
        Some(file.first()?.as_str()?.to_owned())
    };
    if files.iter().filter_map(path).any(|path| is_sound(&path))
        || event.is_on("voice_reply_consumed").await?
    {
        return Ok(false);
    }
    let was_spoken = this.call_named(
        "_streaming_tts_turn_completed",
        (chat, turn),
        json!({"event": event}),
    );
    let Truth(was_spoken) = was_spoken.await?;
    Ok(!was_spoken)
}

/// Takes away the mark that says that a message is not answered yet. After a crash the gateway looks for this mark.
async fn release(this: &Live<'_>) -> Result<()> {
    let event = this.given("event");
    let is_on = async |name| {
        let value: Option<Value> = event.known_field(name).await?;
        Result::<_>::Ok(value.is_some_and(|value| is_true(&value)))
    };
    if is_on("_turn_marker_handoff").await?
        && is_on("_gateway_active_turn_token").await?
        && let Some(gateway) = this.child("gateway_runner").await?
    {
        gateway.run("_clear_durable_active_turn", [&event]).await?;
    }
    if let Some(released) = event.child("_gateway_marker_released").await? {
        released.run("set", ()).await?;
    }
    Ok(())
}

async fn send_text(call: &Call, seconds: i64) -> Result<()> {
    let this = Live::argument(call, "self");
    let anchor = "gateway.platforms.base:_reply_anchor_for_event";
    let anchor: Value = this.function(anchor, [this.given("event")]).await?;
    let about = json!({
        "reply_to": anchor, "is_ephemeral_response": this.given("is_ephemeral_response"),
    });
    let args = ["event", "session_key", "text_content", "metadata"].map(Object::argument);
    let done = this
        .part_of_named("send_final_ledgered", args, about)
        .await?;
    let sent = done.item(0).await?;
    this.given("record_delivery").run("", [&sent]).await?;
    if seconds <= 0 {
        return Ok(());
    }
    let sent = Sent::of(call, sent).await?;
    if sent.success()?
        && is_true(sent.message_id())
        && let Some(adapter) = done.item(1).await?
    {
        let place = Object::argument("event.source.chat_id");
        let args = (place, sent.message_id(), seconds);
        adapter.run("_schedule_ephemeral_delete", args).await?;
    }
    Ok(())
}

/// Tells the person that the work failed. The text of the error stays in the log, because it can have a password in it.
async fn tell_error<'a>(this: &Live<'a>, topic: &mut Option<Live<'a>>) -> Result<()> {
    let event = this.given("event");
    let name = "gateway.platforms.base:_thread_metadata_for_event";
    *topic = this.made_by(name, [&event]).await?;
    let source = event.part("source").await?;
    let place: Value = source.field("chat_id").await?;
    let text = async {
        let is_muted = this.other("gateway.platforms.base:diagnostic_wake_muted");
        if is_muted.says("", [&event]).await? {
            return Ok(None);
        }
        let texts = [
            translated(this, "gateway.errors.generic_failed", json!({})).await?,
            translated(this, "gateway.notify.turn_error", json!({})).await?,
        ];
        let about = json!({
            "logical_platform": source.part("platform").await?, "chat_id": place, "metadata": topic,
        });
        this.call_named::<Option<String>>("warning_text", texts, about)
            .await
    };
    let Some(text) = this
        .within("_media_delivery_scope", [&source], text)
        .await?
    else {
        return Ok(());
    };
    // A person who may not use the bot gets no answer, also when it fails early.
    let may_see = this.other("gateway.platforms.base:sender_may_see_activity");
    if !may_see.says("", (this, &event)).await? {
        return Ok(());
    }
    let about = json!({"chat_id": place, "content": text, "metadata": topic});
    this.run_named("send", (), about).await
}

/// The work on one message.
struct Turn<'a> {
    this: Live<'a>,
    event: Live<'a>,
    chat: Value,
    place: Value,
    /// `/stop` sets this one to end the work.
    guard: Live<'a>,
    topic: Option<Live<'a>>,
    typing_topic: Option<Live<'a>>,
    typing: Option<Live<'a>>,
    /// What the chat app said about each message of the answer.
    sent: Live<'a>,
    record: Option<Live<'a>>,
    /// The files that must go away after the answer.
    cleanup: Live<'a>,
    /// The number of this work. A new work in the same chat has another one.
    number: Value,
}

impl<'a> Turn<'a> {
    async fn begin(call: &'a Call, chat: Value) -> Result<Self> {
        let this = Live::argument(call, "self");
        let event = this.given("event");
        let sent = this.other("builtins:list").part_of("", ()).await?;
        let record = this
            .callback(RECORD, json!({"sent": sent}), &["result"])
            .await?;
        let guard = this.make("_active_sessions.get", [&chat]).await?;
        let guard = this.made_by(
            "gateway.platforms.base_session_command:guard_under_commands",
            [guard],
        );
        let guard = match guard.await? {
            Some(guard) => guard,
            None => this.other("asyncio:Event").part_of("", ()).await?,
        };
        // A command that still works keeps its own guard.
        this.run("_active_sessions.setdefault", (&chat, &guard))
            .await?;
        let place: Value = event.field("source.chat_id").await?;
        let base = |name: &str| this.other(&format!("gateway.platforms.base:{name}"));
        let topic = base("_thread_metadata_for_event")
            .make("", [&event])
            .await?;
        let anchor: Value = base("_reply_anchor_for_event").call("", [&event]).await?;
        let typing_topic = base("typing_metadata_for_turn")
            .make("", (&this, &place, anchor, &topic))
            .await?;
        let typing = this
            .later("_start_typing_refresh", (&event, &guard, &typing_topic))
            .await?;
        let cleanup = this.other("contextlib:ExitStack").part_of("", ()).await?;
        Ok(Self {
            this,
            event,
            chat,
            place,
            guard,
            topic,
            typing_topic,
            typing,
            sent,
            record,
            cleanup,
            number: Value::Null,
        })
    }

    async fn run(mut self) -> Result<()> {
        let done = self.work().await;
        let done = self.after(done).await;
        self.end().await?;
        done
    }

    async fn hook(&self, name: &str, outcome: Option<&str>) -> Result<()> {
        let outcome = outcome
            .map(|outcome| format!("gateway.platforms.base:ProcessingOutcome.{outcome}"))
            .map(|outcome| self.this.other(&outcome));
        let args = json!([name, self.event]);
        match outcome {
            Some(outcome) => {
                let args = (name, &self.event, outcome);
                self.this.run("_run_processing_hook", args).await
            }
            None => self.this.run("_run_processing_hook", args).await,
        }
    }

    async fn work(&mut self) -> Result<()> {
        let this = &self.this;
        let Some(handler) = this.child("_message_handler").await? else {
            let problem = "Message handler unavailable";
            return Err(HermesError::new("builtins:RuntimeError", problem));
        };
        self.hook("on_processing_start", None).await?;
        let has_gateway = this.child("gateway_runner").await?.is_some();
        self.event.set("_turn_marker_handoff", has_gateway).await?;
        let answer = handler.make("", [&self.event]).await?;
        self.number = self.guard.known_field(TURN).await?.unwrap_or_default();
        let source = self.event.part("source").await?;
        let is_muted = this.other("gateway.platforms.base:diagnostic_wake_muted");
        let is_muted = is_muted.says("", [&self.event]);
        let is_muted = this
            .within("_media_delivery_scope", [&source], is_muted)
            .await?;
        let answer = answer.filter(|_| !is_muted);
        let is_short_lived = match &answer {
            Some(answer) => {
                let class = "gateway.platforms.base:EphemeralReply";
                answer.is_one_of(&[class]).await?
            }
            None => false,
        };
        let (mut answer, seconds): (Value, Value) = this
            .call::<Tuple<_>>("_unwrap_ephemeral", [answer])
            .await?
            .items;
        let tag = tag(this).await?;
        // The person stopped this work and wrote something new. The old answer would only confuse.
        if is_true(&answer) && self.guard.says("is_set", ()).await? && self.is_next_there().await? {
            let chat = shown(&self.chat);
            tracing::info!("{tag} Suppressing stale response for interrupted session {chat}");
            answer = Value::Null;
        }
        let is_voice_only = self.event.is_on("voice_reply_consumed").await?
            && !self.event.is_on("voice_text_mirror").await?;
        let has_answer = is_true(&answer);
        if has_answer {
            self.deliver(answer, is_short_lived, &seconds, is_voice_only)
                .await?;
        } else {
            let place = shown(&self.place);
            tracing::debug!("{tag} Handler returned empty/None response for {place}");
        }
        this.run("_release_turn_marker", [&self.event]).await?;
        let sent: Vec<bool> = self.sent.field("").await?;
        let is_good = if sent.is_empty() {
            !has_answer || is_voice_only
        } else {
            sent.contains(&true)
        };
        let number: Value = self.guard.known_field(TURN).await?.unwrap_or_default();
        let about = json!({"event": self.event});
        let spoken: Value = this
            .call_named("_streaming_tts_turn_key", (&self.chat, number), about)
            .await?;
        let spoken = if is_true(&spoken) { spoken } else { "".into() };
        this.run("_streaming_tts_completed_turns.discard", [spoken])
            .await?;
        let outcome = if is_good { "SUCCESS" } else { "FAILURE" };
        self.hook("on_processing_complete", Some(outcome)).await?;
        // The next message starts in work of its own.
        this.run("_flush_text_debounce_now", [&self.chat]).await?;
        if self.is_next_there().await? {
            self.start_next(&tag).await?;
        }
        Ok(())
    }

    async fn is_next_there(&self) -> Result<bool> {
        self.this
            .call("_pending_messages.__contains__", [&self.chat])
            .await
    }

    async fn deliver(
        &self,
        answer: Value,
        is_short_lived: bool,
        seconds: &Value,
        is_voice_only: bool,
    ) -> Result<()> {
        let (this, event, record) = (&self.this, &self.event, &self.record);
        let about = json!({"is_ephemeral_response": is_short_lived, "cleanup": self.cleanup});
        let args = (answer, event, &self.chat);
        let parts = this
            .part_of_named("_extract_response_content", args, about)
            .await?;
        let text: Value = parts.field("text_content").await?;
        let files = parts.part("media_files").await?;
        let mark = "gateway.platforms.base:_mark_notify_metadata";
        let topic = this.made_by(mark, [&self.topic]).await?;
        let args = (event, &self.chat, &self.guard, &text, &files);
        let (mut spoken, mut asked) = (Vec::new(), None);
        if this.says("_wants_auto_tts", args).await? {
            let source = event.part("source").await?;
            let made: Tuple<(Vec<String>, Option<String>)> =
                this.call("_synthesize_auto_tts", (&text, source)).await?;
            (spoken, asked) = made.items;
        }
        let mut is_text_shown = false;
        for (index, path) in spoken.iter().enumerate() {
            let args = (event, &text, path, index == 0, &topic, record);
            let played = this.says("_play_tts_file", args).await;
            std::fs::remove_file(path).ok();
            is_text_shown |= played?;
        }
        if let Some(asked) = asked.filter(|_| spoken.is_empty()) {
            std::fs::remove_file(asked).ok();
        }
        let has_text = is_true(&text);
        let has_files = {
            let mut has = false;
            for name in ["images", "media_files", "local_files"] {
                has = has || parts.is_on(name).await?;
            }
            has
        };
        if has_text || has_files || !spoken.is_empty() {
            // The app can take the answer and never say so. Without this line the chat would show "typing" forever.
            this.run("pause_typing_for_chat", [&self.place]).await?;
        }
        if has_text && !is_text_shown && !is_voice_only {
            let args = (
                event,
                &self.chat,
                text,
                &topic,
                is_short_lived,
                seconds,
                record,
            );
            this.run("_send_final_text", args).await?;
        }
        let is_sent = is_text_shown || is_voice_only || self.sent.is_true().await?;
        let about = json!({"anything_sent": is_sent, "record_delivery": record});
        this.run_named("_deliver_attachments", (event, parts, topic), about)
            .await
    }

    /// Starts the message that waited while the agent worked. From here on, its work owns the chat.
    async fn start_next(&self, tag: &str) -> Result<()> {
        let (this, chat) = (&self.this, &self.chat);
        let next = this
            .part_of("_pending_messages.__getitem__", [chat])
            .await?;
        let args = (chat, &next, &self.event);
        let delay: Value = this.call("_requeue_backoff_delay", args).await?;
        if !is_true(&delay) {
            this.run("_pending_messages.pop", [chat]).await?;
        }
        tracing::debug!("{tag} Processing queued follow-up message");
        this.run("_clear_session_guard", [chat]).await?;
        self.stop_typing(self.typing.as_ref(), None).await?;
        this.run("_fire_post_delivery_callback", (chat, &self.number))
            .await?;
        let about = json!({"delay": delay});
        drop(
            this.later_named("_spawn_drain_task", (next, chat), about)
                .await?,
        );
        Ok(())
    }

    async fn stop_typing(&self, task: Option<&Live<'_>>, tries: Option<u32>) -> Result<()> {
        let mut about = json!({"metadata": self.typing_topic, "event": self.event});
        if let Some(tries) = tries {
            about["stop_attempts"] = tries.into();
        }
        let args = (&self.place, task);
        self.this
            .run_named("_stop_typing_refresh", args, about)
            .await
    }

    /// `except` of the work.
    async fn after(&self, done: Result<()>) -> Result<()> {
        let Err(error) = done else {
            return Ok(());
        };
        let this = &self.this;
        if is_cancelled(&error) {
            let task = this.other("asyncio:current_task").later("", ()).await?;
            let expected = this.part("_expected_cancelled_tasks").await?;
            let is_expected = expected.says("__contains__", [task]).await?;
            let outcome = if is_expected { "CANCELLED" } else { "FAILURE" };
            self.hook("on_processing_complete", Some(outcome)).await?;
            return Err(error);
        }
        self.hook("on_processing_complete", Some("FAILURE")).await?;
        let (tag, text) = (tag(this).await?, error.text());
        tracing::error!("{tag} Error handling message: {text}");
        this.run("_notify_turn_error", (&self.event, &error))
            .await?;
        if error.is("builtins:SystemExit") || error.is("builtins:KeyboardInterrupt") {
            return Err(error);
        }
        Ok(())
    }

    /// `finally` of the work.
    async fn end(&self) -> Result<()> {
        let (this, chat) = (&self.this, &self.chat);
        self.cleanup.run("close", ()).await?;
        this.run("_release_turn_marker", [&self.event]).await?;
        self.event.set("_turn_marker_handoff", false).await?;
        self.stop_typing(self.typing.as_ref(), None).await?;
        let mut number = self.number.clone();
        if number.is_null() {
            number = self.guard.known_field(TURN).await?.unwrap_or_default();
        }
        this.run("_fire_post_delivery_callback", (chat, number))
            .await?;
        // The callback can start the sign "typing" again.
        self.stop_typing(None, Some(1)).await?;
        this.run("_flush_text_debounce_now", [chat]).await?;
        this.run("_finish_session_task", (chat, &self.guard)).await
    }
}
