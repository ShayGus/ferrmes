//! Sends an answer to the chat, and tries it again when the connection fails or the app says "too many messages".

use serde_json::{Value, json};

use super::{Result, caught, is_true, shown, tag};
use crate::gateway::{
    delivery::{
        failures::{Kind, never_arrived},
        objects::translated,
        python_text::{after_letters, len},
        sent::Sent,
    },
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Object, Tuple},
    },
};

const BASE: &str = "gateway.platforms.base:BasePlatformAdapter";
const SHORT_LIVED: &str = "gateway.platforms.base:EphemeralReply";
/// The longest time that the gateway waits when an app says how long. After a longer one, the list of owed answers
/// sends it.
const LONGEST_WAIT: f64 = 60.0;
/// The most letters of an answer that goes out without its layout.
const PLAIN_LETTERS: usize = 3500;

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.platforms.base:BasePlatformAdapter._is_retryable_error",
        &[],
        |_call, error: Option<String>| never_arrived(&error.unwrap_or_default().to_lowercase())
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter._is_rate_limited_error",
        &[],
        |_call, error: Option<String>| is_flood(&error.unwrap_or_default())
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter._is_timeout_error",
        &[],
        |_call, error: Option<String>| is_timeout(&error.unwrap_or_default())
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter._send_retry_is_final",
        &[],
        |_call| false
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter._resume_partial_send",
        &[],
        |_call| Value::Null
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._is_partial_delivery",
        &[],
        |call, result: Value| async { Ok(Sent::read(call, result).await?.has("partial_overflow")) }
    ),
    flow!(
        "gateway.platforms.base:EphemeralReply.__new__",
        &[],
        |call, ttl_seconds: Value| async {
            let class = Live::argument(call, "cls");
            let make = class.other("builtins:str.__new__");
            let reply = make.part_of("", (&class, class.given("text"))).await?;
            reply.set("ttl_seconds", ttl_seconds).await?;
            Ok(reply)
        }
    ),
    Rule::plain("gateway.platforms.base:EphemeralReply.text", &[], |call| {
        Some(call.get::<Value>("self")?.into())
    }),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._unwrap_ephemeral",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let (text, seconds) = unwrap(&this, Live::optional(call, "response")).await?;
            Ok(Tuple {
                items: (text, seconds),
            })
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._dispatch_inline_reply",
        &[],
        |call, log_cmd: Option<String>| async {
            answer_now(&Live::argument(call, "self"), log_cmd).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._media_delivery_scope",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let nothing = this.made_by("contextlib:nullcontext", ());
            let runner = this.child("gateway_runner").await?;
            let resolve = match &runner {
                Some(runner) => runner.method("_media_delivery_scope_for_source").await?,
                None => None,
            };
            let (Some(resolve), Some(source)) = (resolve, Live::optional(call, "source")) else {
                return nothing.await;
            };
            if let Ok(scope) = caught(resolve.make("", [source]).await)? {
                return Ok(scope);
            }
            let tag = tag(&this).await?;
            tracing::debug!("{tag} Failed to resolve media delivery scope");
            nothing.await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._final_delivery_adapter",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            Ok(current(&this).await?.unwrap_or(this))
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._send_with_retry",
        &[],
        |call, content: String, max_retries: i64, base_delay: f64| async {
            let this = Live::argument(call, "self");
            let answer = Answer {
                call,
                this,
                content,
            };
            answer.send(max_retries, base_delay).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._send_plain_fallback",
        &[],
        |call, content: String| async {
            let this = Live::argument(call, "self");
            let short = &content[..after_letters(&content, PLAIN_LETTERS)];
            let text = "gateway.notify.plain_fallback_prefix";
            let text = translated(&this, text, json!({"content": short})).await?;
            let [chat, reply, metadata] = ["chat_id", "reply_to", "metadata"].map(Object::argument);
            let about = json!({"chat_id": chat, "metadata": metadata});
            let text = this.call_named::<Value>("warning_text", (text, short), about);
            let about = json!({
                "chat_id": chat, "content": text.await?, "reply_to": reply, "metadata": metadata,
            });
            this.make_named("send", (), about).await
        }
    ),
];

fn is_flood(error: &str) -> bool {
    Kind::of(&error.to_lowercase()) == Kind::RateLimited
}

/// After this error, the chat can have the message already.
fn is_timeout(error: &str) -> bool {
    let error = error.to_lowercase();
    ["timed out", "readtimeout", "writetimeout"]
        .iter()
        .any(|part| error.contains(part))
}

/// The text of an answer, and after how many seconds the gateway deletes it. 0 is never.
async fn unwrap<'a>(this: &Live<'a>, answer: Option<Live<'a>>) -> Result<(Option<Live<'a>>, i64)> {
    let Some(answer) = answer else {
        return Ok((None, 0));
    };
    if !answer.is_one_of(&[SHORT_LIVED]).await? {
        return Ok((Some(answer), 0));
    }
    let mut seconds: Value = answer.field("ttl_seconds").await?;
    if seconds.is_null() {
        let default: Result<Value> = this.call("_get_ephemeral_system_ttl_default", ()).await;
        seconds = caught(default)?.unwrap_or_else(|_| 0.into());
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "Python cuts the part after the point too"
    )]
    let mut seconds = seconds.as_f64().unwrap_or_default() as i64;
    if seconds > 0 {
        let own = this.part("__class__.delete_message").await?;
        let common = this.other("gateway.platforms.base:BasePlatformAdapter.delete_message");
        if own.same(&common).await? {
            seconds = 0; // This app cannot delete a message.
        }
    }
    Ok((answer.child("text").await?, seconds))
}

/// Answers a command while the agent works on another message.
async fn answer_now(this: &Live<'_>, command: Option<String>) -> Result<()> {
    let Some(handler) = this.child("_message_handler").await? else {
        let problem = "Message handler unavailable";
        return Err(HermesError::new("builtins:RuntimeError", problem));
    };
    let event = this.given("event");
    let topic = "gateway.platforms.base:_thread_metadata_for_event";
    let topic: Value = this.function(topic, [&event]).await?;
    let answer = handler.make("", [&event]).await?;
    let (text, seconds): (Value, i64) = this
        .call::<Tuple<_>>("_unwrap_ephemeral", [answer])
        .await?
        .items;
    if !is_true(&text) {
        return Ok(());
    }
    let chat: Value = event.field("source.chat_id").await?;
    if let Some(command) = command {
        let (tag, size) = (tag(this).await?, len(text.as_str().unwrap_or_default()));
        let chat = shown(&chat);
        tracing::info!("{tag} Sending command '/{command}' response ({size} chars) to {chat}");
    }
    let anchor = "gateway.platforms.base:_reply_anchor_for_event";
    let anchor: Value = this.function(anchor, [&event]).await?;
    let mark = "gateway.platforms.base:_mark_notify_metadata";
    let topic: Value = this.function(mark, [topic]).await?;
    let about = json!({"chat_id": chat, "content": text, "reply_to": anchor, "metadata": topic});
    let sent = this.make_named("_send_with_retry", (), about).await?;
    if seconds > 0
        && let Some(sent) = sent
        && sent.is_on("success").await?
    {
        let message: Value = sent.field("message_id").await?;
        if is_true(&message) {
            this.run("_schedule_ephemeral_delete", (chat, message, seconds))
                .await?;
        }
    }
    Ok(())
}

/// The adapter that the gateway has now for this app. After a new connection it can be another one.
async fn current<'a>(this: &Live<'a>) -> Result<Option<Live<'a>>> {
    let Some(runner) = this.child("gateway_runner").await? else {
        return Ok(None);
    };
    let Some(resolve) = runner.method("_delivery_adapter_for").await? else {
        return Ok(None);
    };
    let Ok(now) = caught(resolve.make("", [this.given("source")]).await)? else {
        let tag = tag(this).await?;
        tracing::debug!("{tag} Failed to resolve live adapter for final delivery");
        return Ok(None);
    };
    let Some(now) = now else {
        return Ok(None);
    };
    if now.is_one_of(&[BASE]).await?
        && now.field::<Value>("platform").await? == this.field::<Value>("platform").await?
    {
        return Ok(Some(now));
    }
    Ok(None)
}

/// One answer on its way to the chat.
struct Answer<'a> {
    call: &'a Call,
    this: Live<'a>,
    content: String,
}

impl Answer<'_> {
    async fn send(&self, tries: i64, first_wait: f64) -> Result<Value> {
        let this = &self.this;
        let [chat, content, reply, metadata] =
            ["chat_id", "content", "reply_to", "metadata"].map(Object::argument);
        let about = json!({"reply_to": reply, "metadata": metadata});
        let file = this.other("gateway.platforms.base:try_reply_file");
        let file = file.part_of_named("", (this, &chat, &content), about);
        let file = file.await?;
        let mut as_file = None;
        if let Some(file) = file.item(1).await?
            && file.is_true().await?
        {
            as_file = Some(file);
        }
        if as_file.is_some() || is_true(&file.value::<Value>(0).await?) {
            // A very long answer goes out as one file. When that did not work, nobody tries the file again.
            let off = this.other("gateway.platforms.base:reply_file_off");
            let rest = async {
                if let Some(file) = as_file {
                    return Ok(json!(file));
                }
                let args = (chat, content, reply, metadata, tries, first_wait);
                this.call("_send_with_retry", args).await
            };
            return off.within("", (), rest).await;
        }
        self.send_text(tries, first_wait).await
    }

    async fn put(&self, text: &str) -> Result<Sent> {
        let [chat, reply, metadata] = ["chat_id", "reply_to", "metadata"].map(Object::argument);
        let about = json!({
            "chat_id": chat, "content": text, "reply_to": reply, "metadata": metadata,
        });
        Sent::of(self.call, self.this.make_named("send", (), about).await?).await
    }

    /// Whether a second try makes no sense.
    async fn is_final(&self, sent: &Sent) -> Result<bool> {
        self.this.says("_send_retry_is_final", [&sent.object]).await
    }

    async fn is_partial(&self, sent: &Sent) -> Result<bool> {
        self.this.says("_is_partial_delivery", [&sent.object]).await
    }

    /// Whether the app or the connection had a problem that ends alone.
    async fn is_transient(&self, sent: &Sent) -> Result<bool> {
        let error = sent.error();
        Ok(is_true(sent.get("retryable"))
            || self.says_flood(&error).await?
            || !sent.get("retry_after").is_null()
            || self.this.says("_is_retryable_error", [error]).await?)
    }

    async fn says_flood(&self, error: &str) -> Result<bool> {
        self.this.says("_is_rate_limited_error", [error]).await
    }

    /// Sends it again. A part of a long answer can be in the chat already, and then only the rest goes out. `None` says
    /// that this app cannot send only the rest.
    async fn again(&self, sent: &Sent) -> Result<Option<Sent>> {
        if !self.is_partial(sent).await? {
            return self.put(&self.content).await.map(Some);
        }
        let about = ["reply_to", "metadata"].map(|name| (name.to_owned(), Object::argument(name)));
        let about = json!(std::collections::BTreeMap::from(about));
        let args = (Object::argument("chat_id"), &sent.object);
        let this = &self.this;
        let sent = this.make_named("_resume_partial_send", args, about).await?;
        if sent.is_none() {
            return Ok(None);
        }
        Sent::of(self.call, sent).await.map(Some)
    }

    async fn send_text(&self, tries: i64, first_wait: f64) -> Result<Value> {
        let this = &self.this;
        let mut sent = self.put(&self.content).await?;
        if sent.success()? || self.is_final(&sent).await? {
            return Ok(sent.object);
        }
        let tag = tag(this).await?;
        if self.is_transient(&sent).await? {
            let mut wait = sent.get("retry_after").as_f64();
            let mut backoff = first_wait;
            let mut is_over = true;
            for attempt in 1..=tries {
                let error = sent.error();
                let seconds = wait.take().unwrap_or(backoff);
                let is_long = seconds > LONGEST_WAIT && !sent.get("retry_after").is_null();
                if is_long {
                    tracing::error!(
                        "{tag} Server asked to retry after {seconds:.0}s (> {LONGEST_WAIT:.0}s inline cap); returning \
                         typed failure for redelivery instead of sleeping: {error}"
                    );
                    return Ok(sent.object);
                }
                backoff *= 2.0;
                let more: f64 = this.function("random:uniform", (0, 1)).await?;
                let delay = seconds + more;
                tracing::warn!(
                    "{tag} Send failed (attempt {attempt}/{tries}, retrying in {delay:.1}s): {error}"
                );
                this.other("asyncio:sleep").run("", [delay]).await?;
                let Some(next) = self.again(&sent).await? else {
                    tracing::warn!(
                        "{tag} Split send partly delivered and the remainder cannot be resumed safely; not \
                         re-sending the whole payload (would duplicate the visible head): {error}"
                    );
                    return Ok(sent.object);
                };
                sent = next;
                if sent.success()? {
                    tracing::info!("{tag} Send succeeded on retry {attempt}");
                    return Ok(sent.object);
                }
                if self.is_final(&sent).await? {
                    return Ok(sent.object);
                }
                wait = sent.get("retry_after").as_f64();
                if !self.is_transient(&sent).await? {
                    is_over = false;
                    break;
                }
            }
            if is_over {
                return self.give_up(sent, &tag, tries).await;
            }
        } else if this.says("_is_timeout_error", [sent.error()]).await? {
            return Ok(sent.object);
        }
        let error = sent.error();
        if self.is_partial(&sent).await? {
            tracing::warn!(
                "{tag} Send failed after partial delivery: {error} — not re-sending as plain text"
            );
            return Ok(sent.object);
        }
        tracing::warn!("{tag} Send failed: {error} — trying plain-text fallback");
        let [chat, content, reply, metadata] =
            ["chat_id", "content", "reply_to", "metadata"].map(Object::argument);
        let about = json!({"reply_to": reply, "metadata": metadata});
        let plain = this.make_named("_send_plain_fallback", (chat, content), about);
        let plain = Sent::of(self.call, plain.await?).await?;
        if !plain.success()? {
            let error = shown(plain.get("error"));
            tracing::error!("{tag} Fallback send also failed: {error}");
        }
        Ok(plain.object)
    }

    /// Tells the chat that the answer is lost. While the app says "too many messages", this text would make it worse.
    async fn give_up(&self, sent: Sent, tag: &str, tries: i64) -> Result<Value> {
        let error = sent.error();
        if self.says_flood(&error).await? || !sent.get("retry_after").is_null() {
            tracing::error!(
                "{tag} Rate-limited send exhausted retries; returning typed failure for redelivery (no notice sent \
                 inside active flood penalty): {error}"
            );
            return Ok(sent.object);
        }
        tracing::error!("{tag} Failed to deliver response after {tries} retries: {error}");
        let text = "gateway.notify.delivery_failed_retry";
        let text = translated(&self.this, text, json!({})).await?;
        if let Err(error) = caught(self.put(&text).await)? {
            let error = error.text();
            tracing::debug!("{tag} Could not send delivery-failure notice: {error}");
        }
        Ok(sent.object)
    }
}
