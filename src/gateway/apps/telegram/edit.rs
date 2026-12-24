//! Changes a message of the bot while the agent writes, and one last time when the answer is complete.
//!
//! A message takes 4,096 units. While the agent writes, a longer text shows its start. The last text goes on in new
//! messages, and each one answers the one before it (`telegram_overflow_edit.py` of Hermes).

use serde_json::{Map, Value, json};

use super::{
    ADAPTER, Done,
    adapter::{Adapter, settings},
    cuts::{FormSize, raw, with_free_number, without_number},
    errors::Problem,
    markdown::to_telegram,
    plain::{plain, quotable},
    routes::{number, topic},
    send::{Target, telegram_form, value},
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
        values::{Dict, Object, Tuple},
    },
};

/// The words of an error that can pass, so that the next change can get through.
const PASSING: &[&str] = &[
    "connecterror",
    "connect error",
    "connection error",
    "networkerror",
    "network error",
    "timed out",
    "readtimeout",
    "writetimeout",
    "server disconnected",
    "temporarily unavailable",
    "temporary failure",
    "httpx",
];

/// A message to change.
struct Bubble<'b> {
    target: &'b Target<'b>,
    id: &'b Value,
    is_last: bool,
}

impl Bubble<'_> {
    /// The name of the message in the list of the texts that were too long.
    fn key(&self) -> Value {
        json!(Tuple {
            items: (&self.target.text, crate::gateway::python::str_of(self.id))
        })
    }

    fn done(&self) -> Sent {
        sent(self.id.clone())
    }
}

/// A new message after a cut.
pub(super) enum Tail<'a> {
    Sent(Live<'a>),
    /// Telegram wants a wait.
    Refused(Box<Sent>),
}

impl<'a> Adapter<'a> {
    async fn edit_text(&self, bubble: &Bubble<'_>, text: &str, form: Option<Value>) -> Done<()> {
        let id = number(&self.shown(bubble.id).await?)?;
        let mut named = Map::from_iter([
            ("chat_id".to_owned(), bubble.target.chat.clone()),
            ("message_id".to_owned(), id.into()),
            ("text".to_owned(), text.into()),
        ]);
        named.extend(self.previews().await?);
        if let Some(form) = form {
            named.insert("parse_mode".to_owned(), form);
        }
        self.ask_telegram("edit_message_text", &[], named)
            .await
            .map(drop)
    }

    /// Changes a message. When Telegram does not understand the signs, the text goes out without them.
    async fn edit_form(
        &self,
        bubble: &Bubble<'_>,
        formed: &str,
        plain: &str,
        what: &str,
    ) -> Done<()> {
        let error = match caught(self.edit_text(bubble, formed, Some(telegram_form())).await)? {
            Ok(()) => return Ok(()),
            Err(error) => error,
        };
        let problem = Problem::new(&self.it, error).await?;
        if problem.is_not_modified() {
            return Ok(());
        }
        if problem.told_wait().await?.is_some() {
            return Err(problem.error); // one more call would make the wait longer
        }
        let (app, shown) = (self.name(), problem.safe_text().await);
        tracing::warn!("[{app}] {what} failed, falling back to plain text: {shown}");
        self.edit_text(bubble, plain, None).await
    }

    /// The start of a text that is too long for one message.
    fn start_of(&self, text: &str) -> String {
        messages(text, self.most(), Measure::Utf16)
            .into_iter()
            .next()
            .unwrap_or_default()
    }

    async fn known_start(&self, bubble: &Bubble<'_>) -> Done<Value> {
        self.it
            .call("_last_overflow_preview.get", [bubble.key()])
            .await
    }

    async fn forget_start(&self, bubble: &Bubble<'_>) -> Done<()> {
        self.it
            .call("_last_overflow_preview.pop", (bubble.key(), None::<()>))
            .await
    }

    async fn edit(&self, bubble: &Bubble<'_>, text: &str) -> Done<Value> {
        let (target, is_last) = (bubble.target, bubble.is_last);
        let (app, chat) = (self.name(), &target.text);
        if !self.is("_bot", false) {
            let named = json!({"finalize": is_last, "metadata": target.place});
            let args = (target.given, bubble.id, text);
            return self
                .it
                .call_named("_edit_via_replacement", args, named)
                .await;
        }
        let is_long = Measure::Utf16.size(text) > self.most();
        if !is_last
            && !is_long
            && self
                .it
                .call::<f64>("_chat_outbound_slot_remaining", [target.given])
                .await?
                > 0.0
        {
            tracing::debug!(
                "[{app}] skipping interim edit for chat {chat} (shared send+edit budget: slot busy)"
            );
            return value(&bubble.done().with_raw(json!({"skipped": true})));
        }
        self.it
            .call::<()>("_hold_chat_outbound_slot", [target.given])
            .await?;
        if is_last {
            if let Some(result) = self.edit_as_rich(target, bubble.id, text).await? {
                return value(&result);
            }
            self.forget_start(bubble).await?;
            if is_long {
                return value(&self.split(bubble, text).await?);
            }
        }
        let start;
        let text = if is_long {
            start = self.start_of(text);
            // Past the limit each change shows the same start.
            if self.known_start(bubble).await? == *start {
                return value(&bubble.done());
            }
            &start
        } else {
            if !is_last {
                self.forget_start(bubble).await?;
            }
            text
        };
        let formed = to_telegram(&self.it, text).await?;
        let without_form = if is_last {
            plain(text)
        } else {
            text.to_owned()
        };
        let change = || self.change(bubble, text, &formed, &without_form, is_long);
        let Err(error) = caught(change().await)? else {
            return value(&bubble.done());
        };
        let problem = Problem::new(&self.it, error).await?;
        if problem.is_not_modified() {
            return value(&bubble.done());
        }
        if problem.is_too_long() {
            // The form of Telegram needs more signs than the text.
            let (size, most) = (Measure::Utf16.size(text), self.most());
            tracing::debug!("[{app}] edit_message overflow ({size} UTF-16 > {most}), splitting");
            if is_last {
                return value(&self.split(bubble, text).await?);
            }
            let start = self.start_of(text);
            if self.known_start(bubble).await? != *start {
                self.edit_text(bubble, &start, None).await?;
                self.it
                    .put("_last_overflow_preview", bubble.key(), &start)
                    .await?;
            }
            return value(&bubble.done());
        }
        if let Some(told) = problem.told_wait().await? {
            return self.change_later(bubble, told, change()).await;
        }
        let (shown, id) = (
            problem.safe_text().await,
            crate::gateway::python::str_of(bubble.id),
        );
        let result = failed(shown.as_str());
        if PASSING.iter().any(|words| problem.text.contains(words)) {
            tracing::warn!(
                "[{app}] Transient network error editing message {id} (will retry): {shown}"
            );
            return value(&result.retryable());
        }
        tracing::error!("[{app}] Failed to edit Telegram message {id}: {shown}");
        value(&result)
    }

    /// The same change after the wait that Telegram asked for. A long wait ends the work.
    async fn change_later(
        &self,
        bubble: &Bubble<'_>,
        told: Value,
        change: impl Future<Output = Done<()>>,
    ) -> Done<Value> {
        let app = self.name();
        let told = if is_true(&told) { told } else { 1.0.into() };
        let (wait, most) = (self.seconds(&told).await?, self.most_wait().await?);
        if wait > most {
            tracing::warn!(
                "[{app}] Telegram flood control, refusing edit (retry_after {wait:.1}s > {most:.0}s inline cap)"
            );
            return value(&flooded(&told));
        }
        tracing::warn!("[{app}] Telegram flood control, waiting {wait:.1}s");
        self.sleep(&told).await?;
        let Err(error) = caught(change.await)? else {
            return value(&bubble.done());
        };
        let problem = Problem::new(&self.it, error).await?;
        let shown = problem.safe_text().await;
        tracing::error!("[{app}] Edit retry failed after flood wait: {shown}");
        let has_words = problem.text.contains("retry after");
        let next = problem.field("retry_after").await?;
        value(&if !next.is_null() {
            flooded(&self.seconds(&next).await?.into())
        } else if has_words {
            flooded(&told)
        } else {
            failed(shown)
        })
    }

    /// One change with its notes: the start of a long text, and the last text for a later quote.
    async fn change(
        &self,
        bubble: &Bubble<'_>,
        text: &str,
        formed: &str,
        without_form: &str,
        is_start: bool,
    ) -> Done<()> {
        self.edit_form(bubble, formed, without_form, "MarkdownV2 edit")
            .await?;
        if is_start {
            self.it
                .put("_last_overflow_preview", bubble.key(), text)
                .await?;
        }
        if bubble.is_last {
            let id = self.shown(bubble.id).await?;
            self.remember(&bubble.target.text, &id, &quotable(text, false))
                .await?;
        }
        Ok(())
    }

    /// Puts the first part of a long text into the message. The result is for a failure.
    async fn change_first(&self, bubble: &Bubble<'_>, first: &str) -> Done<Option<Sent>> {
        let change = async {
            if bubble.is_last {
                let formed = with_free_number(&to_telegram(&self.it, first).await?);
                let what = "Overflow split: MarkdownV2 first-chunk edit";
                self.edit_form(bubble, &formed, &plain(first), what).await
            } else {
                self.edit_text(bubble, first, None).await
            }
        };
        if let Err(error) = caught(change.await)? {
            let problem = Problem::new(&self.it, error).await?;
            if !problem.is_not_modified() {
                let shown = problem.safe_text().await;
                let app = self.name();
                tracing::error!("[{app}] Overflow split: first-chunk edit failed: {shown}");
                return Ok(Some(failed(shown)));
            }
        }
        Ok(None)
    }

    /// Puts a long text into the message and into new ones after it.
    async fn split(&self, bubble: &Bubble<'_>, text: &str) -> Done<Sent> {
        let (target, is_last, app) = (bubble.target, bubble.is_last, self.name());
        let size = if is_last {
            FormSize::Telegram(&self.it)
        } else {
            FormSize::Unknown
        };
        let (cut, mut parts) = raw(text, self.most(), Measure::Utf16, size).await?;
        if parts.len() <= 1 {
            parts = vec![text.to_owned()];
        }
        let first = &parts[0];
        if let Some(result) = self.change_first(bubble, first).await? {
            return Ok(result);
        }
        let first_id = self.shown(bubble.id).await?;
        if is_last {
            self.remember(&target.text, &first_id, &quotable(first, false))
                .await?;
        }
        let (mut ids, mut last) = (Vec::<String>::new(), bubble.id.clone());
        for part in &parts[1..] {
            let reply_to = if is_true(&last) {
                Some(number(&self.shown(&last).await?)?)
            } else {
                None
            };
            let way = target
                .place
                .named(target.thread.as_deref(), reply_to, &Value::Null)?;
            let tail = self.send_tail(target, part, reply_to, way, is_last).await?;
            let flood = match tail {
                Some(Tail::Sent(message)) => {
                    let id = message.known_field::<Value>("message_id").await?;
                    let id = match id {
                        Some(id) => self.shown(&id).await?,
                        None => String::new(),
                    };
                    let before = self.shown(&last).await?;
                    let id = if id.is_empty() { before.clone() } else { id };
                    if is_last && id != before {
                        self.remember(&target.text, &id, &quotable(part, false))
                            .await?;
                    }
                    last = id.as_str().into();
                    ids.push(id);
                    continue;
                }
                Some(Tail::Refused(flood)) => Some(flood),
                None => None,
            };
            let shown = 1 + ids.len();
            let total = parts.len();
            tracing::warn!("[{app}] Overflow split: stopped at {shown}/{total} chunks delivered");
            let start: String = cut
                .iter()
                .take(shown)
                .map(|part| without_number(part))
                .collect();
            let more = json!(Tuple { items: &ids });
            let mut result = failed("overflow_continuation_failed").retryable().with_raw(json!({
                "partial_overflow": true, "delivered_chunks": shown, "total_chunks": total,
                "last_message_id": last, "delivered_prefix": start, "continuation_message_ids": more,
            }));
            result.fields.message_id = last;
            result.fields.continuation_message_ids = more;
            if let Some(flood) = flood {
                result.fields.error = flood.fields.error;
                result.fields.retry_after = flood.fields.retry_after;
                if is_last {
                    // Telegram took none of the rest, so a later send takes it.
                    let mut rest = Vec::new();
                    for part in &parts[shown..] {
                        rest.push(with_free_number(&to_telegram(&self.it, part).await?));
                    }
                    let all: Vec<&String> = std::iter::once(&first_id).chain(&ids).collect();
                    result.add([
                        ("undelivered_chunks", json!(Tuple { items: rest })),
                        ("delivered_message_ids", json!(Tuple { items: all })),
                    ]);
                }
            }
            return Ok(result);
        }
        let shown = 1 + ids.len();
        let last_id = self.shown(&last).await?;
        tracing::debug!("[{app}] Overflow split delivered {shown} chunks; last_id={last_id}");
        Ok(sent(last).with_more_ids(&ids))
    }

    /// Sends a part of a long text as a new message. When its topic or the answered message is gone, it goes out
    /// without that. `None` means that it did not get through.
    async fn send_tail(
        &self,
        target: &Target<'_>,
        text: &str,
        reply_to: Option<i64>,
        way: Map<String, Value>,
        is_last: bool,
    ) -> Done<Option<Tail<'a>>> {
        let app = self.name();
        let mut base = self.previews().await?;
        base.extend(self.sound(target.place));
        let without_form = if is_last {
            plain(text)
        } else {
            text.to_owned()
        };
        for has_form in [true, false]
            .into_iter()
            .filter(|has_form| is_last || !has_form)
        {
            let send = async {
                let (text, form) = if has_form {
                    (
                        with_free_number(&to_telegram(&self.it, text).await?),
                        telegram_form(),
                    )
                } else {
                    (without_form.clone(), Value::Null)
                };
                let mut named = Map::from_iter([
                    ("chat_id".to_owned(), target.chat.clone()),
                    ("text".to_owned(), text.into()),
                    ("parse_mode".to_owned(), form),
                    ("reply_to_message_id".to_owned(), reply_to.into()),
                ]);
                named.extend(way.clone());
                named.extend(base.clone());
                self.ask_telegram("send_message", &[], named).await
            };
            let error = match caught(send.await)? {
                Ok(message) => return Ok(message.map(Tail::Sent)),
                Err(error) => error,
            };
            let problem = Problem::new(&self.it, error).await?;
            let is_gone = target
                .thread
                .as_deref()
                .is_some_and(|thread| !thread.is_empty())
                && target.place.may_leave_topic(&target.text)
                && problem.is_topic_gone(&target.text);
            if is_gone || problem.is_anchor_missing() {
                let mut named = Map::from_iter([
                    ("chat_id".to_owned(), target.chat.clone()),
                    ("text".to_owned(), without_form.into()),
                ]);
                if is_gone {
                    named.extend(way);
                    named.insert("reply_to_message_id".to_owned(), reply_to.into());
                } else {
                    let thread = target.thread.as_deref();
                    named.extend(target.place.named(thread, None, &Value::Null)?);
                }
                named.extend(base);
                return self.send_tail_again(target, named, is_gone).await;
            }
            if problem.told_wait().await?.is_some() {
                return Ok(Some(Tail::Refused(flooded(&after(&problem).await?).into())));
            }
            if !has_form {
                let shown = problem.safe_text().await;
                tracing::warn!("[{app}] Overflow continuation send failed: {shown}");
            }
        }
        Ok(None)
    }

    async fn send_tail_again(
        &self,
        target: &Target<'_>,
        named: Map<String, Value>,
        is_gone: bool,
    ) -> Done<Option<Tail<'a>>> {
        let mut metadata = target.place.all();
        if is_gone {
            metadata.insert("telegram_dm_topic_reply_fallback".to_owned(), true.into());
        }
        let metadata = if metadata.is_empty() {
            Value::Null
        } else {
            metadata.into()
        };
        let send = self.it.part("_bot.send_message").await?;
        let limit = json!({
            "deadline": Object::name(&format!("{ADAPTER}:_TEXT_SEND_DEADLINE")),
            "same_thread_retried": is_gone,
        });
        let args = (send, named, metadata, "overflow");
        let again = "_send_with_dm_topic_reply_anchor_retry";
        let error = match caught(self.it.make_named(again, args, limit).await)? {
            Ok(message) => return Ok(message.map(Tail::Sent)),
            Err(error) => error,
        };
        let problem = Problem::new(&self.it, error).await?;
        if problem.told_wait().await?.is_some() {
            return Ok(Some(Tail::Refused(flooded(&after(&problem).await?).into())));
        }
        let (app, shown) = (self.name(), problem.safe_text().await);
        tracing::warn!("[{app}] Overflow continuation retry failed: {shown}");
        Ok(None)
    }
}

/// The wait of an error, or 30 seconds.
async fn after(problem: &Problem<'_>) -> Done<Value> {
    let wait = problem.wait().await?.filter(|wait| *wait != 0.0);
    Ok(wait.unwrap_or(30.0).into())
}

/// These functions also do the work of the helpers that only they call:
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._after_legacy_edit` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._edit_markdown_or_plain` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._edit_text` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._truncate_stream_overflow_preview` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._with_partial_send` of Hermes
pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.edit_message",
        settings!(""),
        |call,
         chat_id: Value,
         message_id: Value,
         content: String,
         finalize: bool,
         metadata: Option<Dict>| async {
            let target = Target::new(&chat_id, metadata.as_ref())?;
            let bubble = Bubble {
                target: &target,
                id: &message_id,
                is_last: finalize,
            };
            Adapter::of(call).edit(&bubble, &content).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._edit_overflow_split",
        settings!(""),
        |call,
         chat_id: Value,
         message_id: Value,
         content: String,
         finalize: bool,
         metadata: Option<Dict>| async {
            let target = Target::new(&chat_id, metadata.as_ref())?;
            let bubble = Bubble {
                target: &target,
                id: &message_id,
                is_last: finalize,
            };
            Adapter::of(call).split(&bubble, &content).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_overflow_edit:edit_overflow_split",
        settings!(".adapter."),
        |call,
         chat_id: Value,
         message_id: Value,
         content: String,
         finalize: bool,
         metadata: Option<Dict>| async {
            let target = Target::new(&chat_id, metadata.as_ref())?;
            let bubble = Bubble {
                target: &target,
                id: &message_id,
                is_last: finalize,
            };
            Adapter::given(call).split(&bubble, &content).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._send_overflow_continuation",
        settings!(""),
        |call,
         chat_id: Value,
         chunk: String,
         reply_to_id: Option<i64>,
         thread_kwargs: Dict,
         thread_id: Option<String>,
         metadata: Option<Dict>,
         finalize: bool| async {
            let mut target = Target::new(&chat_id, metadata.as_ref())?;
            topic(thread_id.as_deref()).map_err(|_| for_python())?;
            target.thread = thread_id;
            let adapter = Adapter::of(call);
            let way = thread_kwargs.0;
            let tail = adapter
                .send_tail(&target, &chunk, reply_to_id, way, finalize)
                .await?;
            match tail {
                Some(Tail::Sent(message)) => Ok(json!(message)),
                Some(Tail::Refused(result)) => value(&result),
                None => Ok::<_, HermesError>(Value::Null),
            }
        }
    ),
];
