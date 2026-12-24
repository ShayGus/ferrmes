//! Sends a text to a chat: all messages of a long answer in their order, each with up to three tries.
//!
//! A message that maybe is in the chat never goes out a second time. When an answer stops in the middle, the result
//! has the messages that did not leave, and a later send takes only those.

use serde_json::{Map, Value, json};

use super::{
    ADAPTER, Done,
    adapter::{Adapter, settings},
    cuts::{formatted, with_safe_number},
    errors::{Kind, Problem, explained, failed_send},
    ids,
    markdown::to_telegram,
    plain::{plain, quotable, shows_nothing},
    rich_send::count,
    routes::{Place, forget_topic, no_anchor, topic},
    sent::{Sent, failed, flooded, sent},
};
use crate::gateway::{
    delivery::{
        caught,
        chunks::{Measure, messages},
    },
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Dict, Object, Truth, Tuple, to_text},
    },
};

/// The words of an error about the signs of a text.
pub(super) const SIGNS: &[&str] = &["parse", "markdown", "html", "entit"];

/// The chat and the topic for a message.
pub(super) struct Target<'m> {
    /// The chat as the caller wrote it.
    pub(super) given: &'m Value,
    pub(super) text: String,
    /// The chat as Telegram takes it.
    pub(super) chat: Value,
    pub(super) place: Place<'m>,
    pub(super) thread: Option<String>,
}

impl<'m> Target<'m> {
    /// It reads the chat and the topic before the first step, because Python must do all of the work for a chat that
    /// Rust cannot hold.
    pub(super) fn new(given: &'m Value, metadata: Option<&'m Dict>) -> Done<Self> {
        let place = Place::new(metadata);
        place.channel_topic()?;
        Ok(Self {
            given,
            text: to_text(given).ok_or_else(for_python)?,
            chat: ids::chat(given).ok_or_else(for_python)?,
            place,
            thread: place.thread()?,
        })
    }

    /// For a question about a text that no chat changes.
    pub(super) fn nowhere(metadata: Option<&'m Dict>) -> Self {
        Self {
            given: &Value::Null,
            text: String::new(),
            chat: Value::Null,
            place: Place::new(metadata),
            thread: None,
        }
    }
}

/// The parts of an answer that goes out as normal messages.
struct Parts<'p> {
    texts: &'p [String],
    /// The numbers of the messages in the chat, also those of an earlier send.
    done: Vec<String>,
    before: usize,
}

impl Parts<'_> {
    fn rest(&self) -> &[String] {
        &self.texts[self.done.len() - self.before..]
    }
}

/// How one message goes to its topic. An error can take a part of it away.
struct Way {
    topic: Map<String, Value>,
    reply_to: Option<i64>,
}

impl Way {
    fn number(&self, name: &str) -> &Value {
        self.topic.get(name).unwrap_or(&Value::Null)
    }

    fn thread(&self) -> &Value {
        self.number("message_thread_id")
    }
}

/// The new form of a failed send: the same try again, or the error of the last one.
enum Next {
    Again,
    Stop(Box<Sent>),
}

impl Adapter<'_> {
    /// Python does the work for a test that has its own function for rich messages.
    pub(super) fn with_own_rich(self) -> Done<Self> {
        let is_own = self.own("_should_attempt_rich") && self.own("_try_send_rich");
        if is_own { Ok(self) } else { Err(for_python()) }
    }

    /// `str(value)`.
    pub(super) async fn shown(&self, value: &Value) -> Done<String> {
        match to_text(value) {
            Some(text) => Ok(text),
            None => self.it.function("builtins:str", [value]).await,
        }
    }

    /// The number of a message that Telegram gave.
    pub(super) async fn number_of(&self, message: Option<Live<'_>>) -> Done<String> {
        let message = message.ok_or_else(|| {
            let text = "'NoneType' object has no attribute 'message_id'";
            HermesError::new("builtins:AttributeError", text)
        })?;
        self.shown(&message.field("message_id").await?).await
    }

    /// The seconds until Telegram takes messages for this chat again.
    pub(super) async fn pause(&self, target: &Target<'_>) -> Done<Option<f64>> {
        self.it
            .call("_send_flood_cooldown_remaining", [target.given])
            .await
    }

    pub(super) async fn sleep(&self, seconds: &Value) -> Done<()> {
        self.it
            .function(&format!("{ADAPTER}:asyncio.sleep"), [seconds])
            .await
    }

    /// Remembers the wait that Telegram wants. No message goes to the chat before its end.
    pub(super) async fn start_pause(&self, target: &Target<'_>, wait: f64) -> Done<Sent> {
        self.it
            .call("_record_send_flood_cooldown", (target.given, wait))
            .await
    }

    /// Whether the error is a wait of Telegram. Then the chat gets its pause.
    pub(super) async fn note_flood(
        &self,
        target: &Target<'_>,
        problem: &Problem<'_>,
    ) -> Done<bool> {
        let Some(wait) = problem.wait().await? else {
            return Ok(false);
        };
        self.start_pause(target, wait).await?;
        Ok(true)
    }

    /// The most seconds that a function waits before it sends again.
    pub(super) async fn most_wait(&self) -> Done<f64> {
        self.it
            .other(&format!("{ADAPTER}:_FLOOD_INLINE_WAIT_CAP_SECS"))
            .field("")
            .await
    }

    /// Shows again that the bot writes, because Telegram stops it with each message.
    async fn show_typing(&self, target: &Target<'_>) -> Done<()> {
        if target.place.is("notify") || target.place.is("job_id") {
            return Ok(());
        }
        self.it
            .call("_retrigger_typing", (target.given, target.place))
            .await
    }

    /// Sends one text, and without its signs if Telegram does not understand them.
    async fn send_message(&self, text: &str, named: &Map<String, Value>) -> Done<String> {
        let send = |text: String, mode: Value| {
            let first = [("text", text.into()), ("parse_mode", mode)];
            let mut all: Map<String, Value> = first
                .into_iter()
                .map(|(name, value)| (name.to_owned(), value))
                .collect();
            all.extend(named.clone());
            self.ask_telegram("send_message", &[], all)
        };
        let error = match caught(send(text.to_owned(), telegram_form()).await)? {
            Ok(message) => return self.number_of(message).await,
            Err(error) => error,
        };
        let problem = Problem::new(&self.it, error).await?;
        if !problem.is_wrong_text(SIGNS).await? {
            return Err(problem.error);
        }
        let (app, shown) = (self.name(), &problem.shown);
        tracing::warn!("[{app}] MarkdownV2 parse failed, falling back to plain text: {shown}");
        self.number_of(send(plain(text), Value::Null).await?).await
    }

    /// Sends one message of an answer. The inner error is a message that surely is not in the chat.
    async fn send_part(
        &self,
        target: &Target<'_>,
        text: &str,
        index: usize,
        reply_to: &Value,
        left_topic: &mut bool,
    ) -> Done<Result<String, Box<Sent>>> {
        let (place, mode) = (&target.place, self.reply_mode());
        let reply = place.reply(target.thread.as_deref(), reply_to, &mode, index)?;
        if reply.is_lost() {
            return Ok(Err(Box::new(failed(no_anchor()))));
        }
        let mut way = Way {
            topic: place.named(target.thread.as_deref(), reply.id, &mode)?,
            reply_to: reply.id,
        };
        if *left_topic && (!way.thread().is_null() || reply.is_to_topic) {
            way.topic = Map::from_iter([("message_thread_id".to_owned(), Value::Null)]);
            way.reply_to = way.reply_to.filter(|_| !reply.is_to_topic);
        }
        let (mut tries, mut was_missing) = (0, false);
        loop {
            let mut named = Map::from_iter([
                ("chat_id".to_owned(), target.chat.clone()),
                ("reply_to_message_id".to_owned(), way.reply_to.into()),
            ]);
            named.extend(way.topic.clone());
            named.extend(self.previews().await?);
            named.extend(self.sound(*place));
            let error = match caught(self.send_message(text, &named).await)? {
                Ok(id) => return Ok(Ok(id)),
                Err(error) => error,
            };
            let problem = Problem::new(&self.it, error).await?;
            let next = if !problem.is_from_the_library().await? {
                self.after_flood(target, &problem, &mut tries).await?
            } else if problem.is_refusal().await {
                self.after_refusal(
                    target,
                    &problem,
                    &mut way,
                    reply.is_to_topic,
                    &mut was_missing,
                    left_topic,
                )
                .await?
            } else {
                self.after_fault(&problem, &mut tries).await?
            };
            match next {
                Some(Next::Again) => {}
                Some(Next::Stop(result)) => return Ok(Err(result)),
                None => return Err(problem.error),
            }
        }
    }

    /// Telegram refused the message. A topic or an answered message that is gone can be the reason.
    async fn after_refusal(
        &self,
        target: &Target<'_>,
        problem: &Problem<'_>,
        way: &mut Way,
        is_to_topic: bool,
        was_missing: &mut bool,
        left_topic: &mut bool,
    ) -> Done<Option<Next>> {
        let app = self.name();
        let is_private = ids::is_private(&target.text);
        let thread = way.thread().clone();
        let has_topic =
            is_true(&thread) || (is_private && is_true(way.number("direct_messages_topic_id")));
        if has_topic && problem.is_topic_gone(&target.text) {
            if target.place.is("telegram_dm_topic_created_for_send") {
                return Ok(Some(Next::Stop(Box::new(failed(problem.shown.as_str())))));
            }
            // Telegram says this sometimes for a topic that is there.
            if is_true(&thread) && !*was_missing {
                *was_missing = true;
                tracing::warn!(
                    "[{app}] Thread {thread} not found, retrying once with same thread_id"
                );
                return Ok(Some(Next::Again));
            }
            *left_topic = true;
            if is_to_topic || is_private {
                let known = target.thread.clone().map_or(Value::Null, Value::from);
                let gone = if is_true(&thread) { &thread } else { &known };
                forget_topic(self, target.given, gone, &target.place).await?;
                *way = Way {
                    topic: Map::new(),
                    reply_to: None,
                };
                return Ok(Some(Next::Again));
            }
            tracing::warn!("[{app}] Thread {thread} not found, retrying without message_thread_id");
            forget_topic(self, target.given, &thread, &target.place).await?;
            way.topic = Map::from_iter([("message_thread_id".to_owned(), Value::Null)]);
            return Ok(Some(Next::Again));
        }
        if problem.is_anchor_missing() && way.reply_to.is_some() {
            let shown = problem.safe_text().await;
            tracing::warn!("[{app}] Reply target deleted, retrying without reply_to: {shown}");
            way.reply_to = None;
            return Ok(Some(Next::Again));
        }
        Ok(None)
    }

    /// The connection had a fault. The message goes out again only if it surely did not leave.
    async fn after_fault(&self, problem: &Problem<'_>, tries: &mut u32) -> Done<Option<Next>> {
        if problem.kind().await? == Kind::Lost {
            return Ok(None);
        }
        if problem.is_pool_timeout().await? {
            self.it
                .call::<()>("_drain_general_connections_after_pool_timeout", ())
                .await?;
        }
        if *tries >= 2 {
            return Ok(None);
        }
        let wait = 1 << *tries;
        *tries += 1;
        let (app, shown) = (self.name(), problem.safe_text().await);
        tracing::warn!(
            "[{app}] Network error on send (attempt {tries}/3), retrying in {wait}s: {shown}"
        );
        self.sleep(&wait.into()).await?;
        Ok(Some(Next::Again))
    }

    /// Telegram wants a wait. A short one is here. A long one goes to the caller, which sends later.
    async fn after_flood(
        &self,
        target: &Target<'_>,
        problem: &Problem<'_>,
        tries: &mut u32,
    ) -> Done<Option<Next>> {
        let Some(wait) = problem.told_wait().await? else {
            return Ok(None);
        };
        let (wait, shown, app) = (
            self.seconds(&wait).await?,
            problem.safe_text().await,
            self.name(),
        );
        let most = self.most_wait().await?;
        if wait > most {
            tracing::warn!(
                "[{app}] Telegram flood control on send (retry_after={wait:.1}s > {most:.0}s); failing closed \
                 instead of sleeping: {shown}"
            );
        } else if *tries < 2 {
            *tries += 1;
            tracing::warn!(
                "[{app}] Telegram flood control on send (attempt {tries}/3), retrying in {wait:.1}s: {shown}"
            );
            self.sleep(&wait.into()).await?;
            return Ok(Some(Next::Again));
        } else {
            tracing::warn!(
                "[{app}] Telegram flood control on send persisted across {} attempts; failing closed so the \
                 delivery ledger owns the wait: {shown}",
                *tries + 1
            );
        }
        let result = self.start_pause(target, wait).await?;
        Ok(Some(Next::Stop(Box::new(result))))
    }

    /// `float(wait)`.
    pub(super) async fn seconds(&self, wait: &Value) -> Done<f64> {
        match wait.as_f64() {
            Some(wait) => Ok(wait),
            None => self.it.function("builtins:float", [wait]).await,
        }
    }

    /// Sends the messages of an answer in their order.
    async fn send_all(
        &self,
        target: &Target<'_>,
        parts: &mut Parts<'_>,
        reply_to: &Value,
    ) -> Done<Sent> {
        let requested = topic(target.thread.as_deref())?;
        let total = parts.before + parts.texts.len();
        let reply_to = target.place.split_reply(self, reply_to.clone(), total)?;
        let mut left_topic = false;
        for text in parts.texts {
            let index = parts.done.len();
            match self
                .send_part(target, text, index, &reply_to, &mut left_topic)
                .await?
            {
                Ok(id) => {
                    self.remember(&target.text, &id, &quotable(text, true))
                        .await?;
                    parts.done.push(id);
                }
                Err(result) => return Ok(partial(*result, parts.rest(), &parts.done, true)),
            }
        }
        self.show_typing(target).await?;
        let first = parts.done.first().cloned().map_or(Value::Null, Value::from);
        Ok(sent(first).with_raw(json!({
            "message_ids": parts.done, "requested_thread_id": requested, "thread_fallback": left_topic,
        })))
    }

    /// The same, with a result also for an error.
    async fn try_all(
        &self,
        target: &Target<'_>,
        mut parts: Parts<'_>,
        reply_to: &Value,
    ) -> Done<Sent> {
        let error = match caught(self.send_all(target, &mut parts, reply_to).await)? {
            Ok(result) => return Ok(result),
            Err(error) => error,
        };
        self.refused(error, parts.rest(), &parts.done).await
    }

    /// The result for an error, with the messages that did not leave.
    async fn refused(&self, error: HermesError, rest: &[String], done: &[String]) -> Done<Sent> {
        let result = failed_send(&Problem::new(&self.it, error).await?, &self.name()).await?;
        let is_certain = result.fields.retryable;
        Ok(partial(result, rest, done, is_certain))
    }

    /// Sends a text, while no other message goes to this chat.
    async fn send_text(&self, target: &Target<'_>, text: &str, reply_to: &Value) -> Done<Value> {
        let (app, chat) = (self.name(), &target.text);
        if let Some(wait) = self.pause(target).await? {
            tracing::warn!(
                "[{app}] Telegram flood control still active for chat {chat} ({wait:.0}s left); refusing locally \
                 without an API call"
            );
            return value(&flooded(&wait.into()));
        }
        let wait: f64 = self
            .it
            .call("_chat_outbound_slot_remaining", [target.given])
            .await?;
        if wait > 0.0 {
            tracing::debug!(
                "[{app}] pacing send for chat {chat} (shared send+edit budget: slot in {wait:.1}s)"
            );
            self.sleep(&wait.into()).await?;
        }
        self.it
            .call::<()>("_hold_chat_outbound_slot", [target.given])
            .await?;
        let parts = match caught(self.start(target, text, reply_to).await)? {
            Ok(Start::Parts(parts)) => parts,
            Ok(Start::Done(result)) => return Ok(result),
            Err(error) => return value(&self.refused(error, &[], &[]).await?),
        };
        let parts = Parts {
            texts: &parts,
            done: Vec::new(),
            before: 0,
        };
        value(&self.try_all(target, parts, reply_to).await?)
    }

    /// Sends the text as a rich message or as a file, or makes the normal messages for it.
    async fn start(&self, target: &Target<'_>, text: &str, reply_to: &Value) -> Done<Start> {
        if let Some(result) = self.send_as_rich(target, text, reply_to).await? {
            if result.fields.success {
                self.show_typing(target).await?;
            }
            return value(&result).map(Start::Done);
        }
        let text_of_telegram = to_telegram(&self.it, text).await?;
        let parts = formatted(&text_of_telegram, self.most(), Measure::Utf16);
        // A short text never needs so many messages that a file is better.
        if text.chars().count() * 8 > usize::try_from(self.most()).unwrap_or(0) {
            let file = self.it.other(&format!("{ADAPTER}:hand_off_split"));
            let named = json!({"reply_to": reply_to, "metadata": target.place});
            let file: Value = file
                .call_named("", (&self.it, target.given, text, parts.len()), named)
                .await?;
            if is_true(&file) {
                return Ok(Start::Done(file));
            }
        }
        Ok(Start::Parts(parts))
    }

    /// Sends a text, also when the bot has no connection at this moment.
    async fn send(&self, target: &Target<'_>, text: &str, reply_to: &Value) -> Done<Value> {
        if !self.is("_bot", false) {
            let other = async |live: Live<'_>| {
                live.call::<Value>("send", (target.given, text, reply_to, target.place))
                    .await
            };
            if let Some(live) = self.it.make("_replacement_telegram_adapter", ()).await? {
                return other(live).await;
            }
            let is_final = || self.it.call::<Truth>("_is_permanent_fatal", ());
            if is_final().await?.0 || !self.it.call::<Truth>("_wait_for_reconnection", ()).await?.0
            {
                let mut result = failed("Not connected");
                result.fields.retryable = !is_final().await?.0;
                return value(&result);
            }
            let live = self.it.make("_replacement_telegram_adapter", ()).await?;
            let has_bot = is_true(&self.it.field("_bot").await?);
            match live {
                Some(live) if !has_bot => return other(live).await,
                _ if !has_bot => return value(&failed("Not connected").retryable()),
                _ => {}
            }
        }
        let is_broken = self.it.known_field::<Truth>("_send_path_degraded").await?;
        if is_broken.is_some_and(|is_broken| is_broken.0) {
            return value(&failed("send_path_degraded").retryable());
        }
        if shows_nothing(text) {
            return value(&sent(Value::Null));
        }
        let work = self.send_text(target, text, reply_to);
        let result = self
            .it
            .within("_chat_send_lock", [target.given], work)
            .await?;
        let Ok(mut known) = serde_json::from_value::<Sent>(result.clone()) else {
            return Ok(result);
        };
        let error = to_text(&known.fields.error).unwrap_or_default();
        match explained(&error, &target.text) {
            Some(error) => {
                known.fields.error = error.into();
                value(&known)
            }
            None => Ok(result),
        }
    }
}

impl<'a> Adapter<'a> {
    /// Sends a message with buttons or a question. When its topic is gone, it goes to the chat.
    pub(super) async fn send_control(&self, named: Map<String, Value>) -> Done<Option<Live<'a>>> {
        if !self.is("_bot", false) {
            return Err(HermesError::new("builtins:RuntimeError", "Not connected"));
        }
        let error = match caught(self.ask_telegram("send_message", &[], named.clone()).await)? {
            Ok(message) => return Ok(message),
            Err(error) => error,
        };
        let problem = Problem::new(&self.it, error).await?;
        let thread = named.get("message_thread_id").unwrap_or(&Value::Null);
        if thread.is_null() || !problem.is_thread_missing() || !problem.is_bad_request().await {
            return Err(problem.error);
        }
        let (app, chat) = (self.name(), named.get("chat_id").unwrap_or(&Value::Null));
        tracing::warn!(
            "[{app}] Thread {thread} not found for control message, retrying without message_thread_id"
        );
        forget_topic(self, chat, thread, &Place::new(None)).await?;
        let mut named = named;
        ids::leave_topic(&mut named);
        self.ask_telegram("send_message", &[], named).await
    }
}

/// What the start of a send made.
enum Start {
    Parts(Vec<String>),
    /// The result, when the text is in the chat or cannot go there.
    Done(Value),
}

/// The name of the form of a text for Telegram.
pub(super) fn telegram_form() -> Value {
    Object::name(&format!("{ADAPTER}:ParseMode.MARKDOWN_V2")).into()
}

pub(super) fn value(result: &Sent) -> Done<Value> {
    serde_json::to_value(result)
        .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))
}

/// Adds to a failed result which messages are in the chat, and which did not leave. If the last one maybe is in the
/// chat, only the messages after it did not leave.
fn partial(mut result: Sent, rest: &[String], done: &[String], is_certain: bool) -> Sent {
    if !is_certain && rest.len() > 1 {
        result.add([("unattempted_chunks", json!(Tuple { items: &rest[1..] }))]);
    }
    let Some(last) = done.last() else {
        return result;
    };
    result.add([
        ("partial_overflow", true.into()),
        ("delivered_chunks", done.len().into()),
        ("total_chunks", (done.len() + rest.len()).into()),
        ("last_message_id", last.as_str().into()),
        (
            "continuation_message_ids",
            json!(Tuple { items: &done[1..] }),
        ),
    ]);
    if is_certain && !rest.is_empty() {
        result.add([
            ("undelivered_chunks", json!(Tuple { items: rest })),
            ("delivered_message_ids", json!(Tuple { items: done })),
        ]);
    }
    result
}

/// Sends the messages that a failed send left. `None` means that it is not sure that they are not in the chat.
pub(super) async fn resume(
    adapter: &Adapter<'_>,
    target: &Target<'_>,
    result: &Sent,
    reply_to: &Value,
) -> Done<Option<Sent>> {
    if is_true(result.detail("undelivered_rich_parts")) && adapter.is("_bot", false) {
        return adapter.resume_rich(target, result).await.map(Some);
    }
    let rest = ["undelivered_chunks", "unattempted_chunks"].map(|name| result.details(name));
    let Some(rest) = rest.into_iter().find(|rest| !rest.is_empty()) else {
        return Ok(None);
    };
    if !adapter.is("_bot", false) {
        return Ok(None);
    }
    let rest = rest
        .into_iter()
        .map(|text| serde_json::from_value(text).map_err(|_| for_python()));
    let rest: Vec<String> = rest.collect::<Done<_>>()?;
    let mut done = Vec::new();
    for id in result.details("delivered_message_ids") {
        done.push(adapter.shown(&id).await?);
    }
    let work = async {
        if let Some(wait) = adapter.pause(target).await? {
            return Ok(partial(flooded(&wait.into()), &rest, &done, true));
        }
        let parts = Parts {
            texts: &rest,
            before: done.len(),
            done: done.clone(),
        };
        adapter.try_all(target, parts, reply_to).await
    };
    adapter
        .it
        .within("_chat_send_lock", [target.given], work)
        .await
        .map(Some)
}

/// A text as the messages that the normal form sends.
pub(super) async fn legacy(adapter: &Adapter<'_>, text: &str) -> Done<Vec<String>> {
    let text = to_telegram(&adapter.it, text).await?;
    let parts = messages(&text, adapter.most(), Measure::Utf16);
    if parts.len() <= 1 {
        return Ok(parts);
    }
    Ok(parts.iter().map(|part| with_safe_number(part)).collect())
}

/// These functions also do the work of the helpers that only they call:
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._send_chunk_markdown_or_plain` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._send_chunk_with_retries` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._send_chunks` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._send_text_locked` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._telegram_error_types` of Hermes
/// - `plugins.platforms.telegram.adapter:_flood_cap_result` of Hermes
pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send",
        settings!("", "truncate_message.__qualname__"),
        |call, chat_id: Value, content: String, reply_to: Value, metadata: Option<Dict>| async {
            let target = Target::new(&chat_id, metadata.as_ref())?;
            let adapter = Adapter::of(call).with_own_rich()?;
            if !adapter.own("truncate_message") {
                return Err(for_python());
            }
            adapter.send(&target, &content, &reply_to).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._resume_partial_send",
        settings!(""),
        |call, chat_id: Value, result: Sent, reply_to: Value, metadata: Option<Dict>| async {
            let target = Target::new(&chat_id, metadata.as_ref())?;
            resume(&Adapter::of(call), &target, &result, &reply_to).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._send_message_with_thread_fallback",
        settings!(""),
        |call, kwargs: Dict| async {
            let adapter = Adapter::of(call);
            adapter.send_control(kwargs.0).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_split:reply_message_count",
        settings!(".adapter."),
        |call, content: String, metadata: Option<Dict>| async {
            let adapter = Adapter::given(call).with_own_rich()?;
            if let Some(count) =
                count(&adapter, &Target::nowhere(metadata.as_ref()), &content).await?
            {
                return Ok(count);
            }
            let text = to_telegram(&adapter.it, &content).await?;
            Ok::<_, HermesError>(messages(&text, adapter.most(), Measure::Utf16).len())
        }
    ),
];
