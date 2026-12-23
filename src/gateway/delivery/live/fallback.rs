//! What to do when edits do not work any more. It is `gateway/stream_consumer_fallback.py` of Hermes.
//!
//! The live message then stops, and at the end a new message gets the text that is missing. The rules here decide what
//! the person has already seen, so that no text is lost and none comes twice.

use serde_json::{Value, json};

use super::{
    LiveText, NEEDS, NO_EDIT, PARTIAL, Result, Sent, caught, is_callable, is_real_id, method,
    state::Ids, text_of,
};
use crate::gateway::{
    delivery::{
        chunks::{Measure, split, with_whole_blocks},
        fences::{FENCE, open_block, with_closed_blocks},
        python_text::{is_blank, is_space, lstrip, strip},
        values::{dictionary, is_true},
    },
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        values::{Object, Tuple, members},
    },
};

pub(super) const RULES: &[Rule] = &[
    method!(
        "gateway.stream_consumer_fallback:StreamFallbackMixin._send_fallback_final",
        |live, text: String| live.send_rest(&text).await?
    ),
    method!(
        "gateway.stream_consumer_fallback:StreamFallbackMixin._send_new_chunk",
        |live, text: String, reply_to_id: Value, r#final: bool, first: bool| live
            .send_part(&text, reply_to_id, r#final, first)
            .await?
    ),
    method!(
        "gateway.stream_consumer_fallback:StreamFallbackMixin._visible_prefix",
        |live| live.visible().await?
    ),
    method!(
        "gateway.stream_consumer_fallback:StreamFallbackMixin._continuation_text",
        |live, final_text: String| live.rest_of(&final_text).await?.0
    ),
    method!(
        "gateway.stream_consumer_fallback:StreamFallbackMixin._send_empty_fallback_final",
        |live, final_text: String| live.send_again(&final_text).await?.name()
    ),
    method!(
        "gateway.stream_consumer_fallback:StreamFallbackMixin._uncertain_send_fully_shown",
        |live, result: Value| {
            let result = live.read(result).await?;
            live.is_shown(&result).await?
        }
    ),
    method!(
        "gateway.stream_consumer_fallback:StreamFallbackMixin._send_commentary",
        |live, text: String| live.send_comment(&text).await?
    ),
    Rule::plain(
        "gateway.stream_consumer_fallback:StreamFallbackMixin._split_text_chunks",
        &["builtins:len", "gateway.platforms.base:utf16_len"],
        |call| {
            let (text, most): (String, i64) = (call.get("text")?, call.get("limit")?);
            let measure = Measure::of(call, "len_fn")?;
            Answer::of(&split_text(&text, most, measure))
        },
    ),
];

/// How a last message ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Delivery {
    Delivered,
    /// The gateway sends the answer again.
    Failed,
    /// It can be in the chat.
    Unsure,
    /// The live message has the whole answer.
    Preview,
}

impl Delivery {
    fn name(self) -> &'static str {
        match self {
            Self::Delivered => "delivered",
            Self::Failed => "failed",
            Self::Unsure => "ambiguous",
            Self::Preview => "preview",
        }
    }
}

/// Goes back to the start of a word, so that the next message does not begin in the middle of it. `None` means that
/// the text has only a part of its first word. Hermes writes 0 for it.
/// It is `gateway.stream_consumer_fallback:StreamFallbackMixin._prose_resume_point` of Hermes.
fn start_of_word(text: &str, cut: usize) -> Option<usize> {
    let (before, after) = text.split_at(cut);
    if after.is_empty() || after.starts_with(is_space) || before.ends_with(is_space) {
        return Some(cut);
    }
    match before.rfind([' ', '\n']) {
        Some(space) => Some(space + 1),
        None if after.contains(is_space) => None,
        None => Some(cut),
    }
}

pub(super) fn split_text(text: &str, most: i64, measure: Measure) -> Vec<String> {
    with_whole_blocks(split(text, most, measure, false))
}

impl LiveText<'_> {
    /// Sends one part of a long answer. The result is the number of the message, or the one of `reply_to` when it
    /// failed.
    pub(super) async fn send_part(
        &mut self,
        text: &str,
        reply_to: Value,
        is_final: bool,
        is_first: bool,
    ) -> Result<Value> {
        let text = self.clean(text).await?;
        if is_blank(&text) {
            return Ok(reply_to);
        }
        let message = json!({
            "chat_id": self.state.chat_id,
            "content": text,
            "reply_to": reply_to,
            "metadata": self.metadata(is_final, !is_final),
        });
        let (result, is_error) = match caught(self.send(message).await)? {
            Ok(result) => (result, false),
            Err(error) => {
                tracing::error!("Stream send chunk error: {}", error.text());
                (Sent::failed(&error), true)
            }
        };
        let is_success = !is_error && result.success()?;
        if !is_success && self.is_shown(&result).await? {
            self.count_unknown();
            self.state.already_sent = true;
            self.state.last_sent_text = text;
            return Ok(NO_EDIT.into());
        }
        if is_error {
            return Ok(reply_to);
        }
        if is_first && !is_success && self.keep_part(&result, &text).await? {
            return Ok(PARTIAL.into());
        }
        if !is_success || !is_true(result.message_id()) {
            self.state.edit_supported = false;
            return Ok(reply_to);
        }
        let id = Value::from(text_of(result.message_id()));
        self.state.message_id = id.clone();
        self.track_all(&result);
        self.state.already_sent = true;
        self.state.last_sent_text = text;
        self.new_message().await?;
        Ok(id)
    }

    /// Only the start of the part is in the chat. The rest goes out at the end.
    /// It is `gateway.stream_consumer_fallback:StreamFallbackMixin._adopt_partial_head` of Hermes.
    async fn keep_part(&mut self, result: &Sent, text: &str) -> Result<bool> {
        let shown = result
            .raw_field("delivered_prefix")
            .as_str()
            .filter(|_| result.has("partial_overflow"));
        let Some(shown) = shown.filter(|shown| !is_blank(shown) && text.starts_with(shown)) else {
            return Ok(false);
        };
        let ids = [result.raw_field("last_message_id"), result.message_id()];
        let id = ids
            .into_iter()
            .find(|id| is_true(id))
            .map_or_else(|| NO_EDIT.to_owned(), text_of);
        self.state.message_id = id.into();
        self.track_all(result);
        shown.clone_into(&mut self.state.last_sent_text);
        self.state.fallback_preserve_partial = true;
        self.state.stop_edits(shown.to_owned());
        self.new_message().await?;
        Ok(true)
    }

    /// The text of the live message.
    pub(super) async fn visible(&mut self) -> Result<String> {
        let shown = self.state.last_sent_text.clone();
        let cursor = &self.state.cursor;
        let mut visible = self.without_cursor(&shown).to_owned();
        if visible.len() == shown.len()
            && !cursor.is_empty()
            && let Some(at) = shown.rfind(cursor)
            // The end of a block of code came after the cursor.
            && with_closed_blocks(&shown[..at + cursor.len()]) == shown
        {
            visible = with_closed_blocks(&shown[..at]);
        }
        self.clean(&visible).await
    }

    /// The part of the answer that the person has not seen. With it comes the place of the cut, when the whole answer
    /// must replace a message that has only a part of its first word.
    async fn rest_of(&mut self, answer: &str) -> Result<(String, Option<usize>)> {
        let shown = match self.state.fallback_prefix.clone() {
            shown if shown.is_empty() => self.visible().await?,
            shown => shown,
        };
        let shown = lstrip(&shown);
        let text = lstrip(answer);
        let lead = answer.len() - text.len();
        if shown.is_empty() || !text.starts_with(shown) {
            return Ok((answer.to_owned(), None));
        }
        let mut cut = lead + shown.len();
        let Some(block) = open_block(answer, cut) else {
            let start = start_of_word(answer, cut).filter(|start| *start > lead);
            if start.is_none() && self.can_replace().await? {
                return Ok((answer.to_owned(), Some(cut)));
            }
            return Ok((lstrip(&answer[start.unwrap_or(cut)..]).to_owned(), None));
        };
        // The rest begins in a block of code. It gets the same first line again, and a whole line of code.
        let after = &answer[cut..];
        if cut > block.end
            && !answer[..cut].ends_with('\n')
            && !after.is_empty()
            && !after.starts_with('\n')
        {
            cut = answer[..cut].rfind('\n').map_or(0, |line| line + 1);
        }
        let code = answer[cut.max(block.end)..].trim_start_matches('\n');
        let rest = if strip(&code.replace(FENCE, "")).is_empty() {
            String::new()
        } else {
            format!("{}\n{code}", &answer[block])
        };
        Ok((rest, None))
    }

    /// Deletes a message that has only a part of a word. `true` only when it is really gone.
    /// It is `gateway.stream_consumer_fallback:StreamFallbackMixin._delete_fragment_preview` of Hermes.
    async fn delete_part_of_word(&mut self, id: &Value) -> Result<bool> {
        for number in 0..2 {
            if number > 0 {
                self.sleep(1.0).await?;
            }
            let method = if self
                .adapter_field("delete_message_confirmed")
                .await?
                .is_some()
            {
                "delete_message_confirmed"
            } else {
                "delete_message"
            };
            let args = json!([self.state.chat_id, id]);
            match caught(self.chat::<Value>(method, args, json!({})).await)? {
                Ok(Value::Bool(true)) => {
                    self.state
                        .preview_message_ids
                        .remove(std::slice::from_ref(id));
                    return Ok(true);
                }
                Ok(_) => {}
                Err(_) => tracing::debug!("Fragment preview delete failed ({})", text_of(id)),
            }
        }
        Ok(false)
    }

    /// Whether the live message can go away when a new one has the whole answer.
    /// It is `gateway.stream_consumer_fallback:StreamFallbackMixin._fragment_can_be_replaced` of Hermes.
    async fn can_replace(&mut self) -> Result<bool> {
        let id = &self.state.message_id;
        if id.is_null() || *id == NO_EDIT || self.state.fallback_preserve_partial {
            return Ok(false);
        }
        // The method of the base class deletes nothing.
        self.has_own_method("delete_message").await
    }

    /// Cuts a text as the adapter does it.
    /// It is `gateway.stream_consumer_fallback:StreamFallbackMixin._truncate_for_stream` of Hermes.
    pub(super) async fn cut_for_app(&mut self, text: &str) -> Result<Vec<String>> {
        let most = self.state.safe_limit;
        if !is_callable(self.adapter_field("truncate_message").await?.as_ref()) {
            return Ok(split_text(text, most, self.measure));
        }
        let named = if self.has_real_adapter().await? {
            json!({"len_fn": self.state.len_fn})
        } else {
            json!({})
        };
        let parts: Value = self
            .adapter("truncate_message", json!([text, most]), named)
            .await?;
        let texts = members(&parts).and_then(|parts| {
            let texts = parts.iter().map(|part| part.as_str().map(str::to_owned));
            texts.collect::<Option<Vec<String>>>()
        });
        Ok(texts.unwrap_or_else(|| split_text(text, most, self.measure)))
    }

    /// Sends the rest of the answer as new messages.
    pub(super) async fn send_rest(&mut self, text: &str) -> Result<()> {
        if self.state.egress_declined {
            tracing::warn!(
                "suppressing the fallback continuation: the connector already declined this destination for this run"
            );
            return Ok(());
        }
        if self.is_over().await? {
            return Ok(());
        }
        let answer = with_closed_blocks(&self.clean(text).await?);
        let (mut rest, cut) = self.rest_of(&answer).await?;
        let mut old = self.state.message_id.clone();
        if let Some(cut) = cut.filter(|_| is_true(&old)) {
            if self.delete_part_of_word(&old).await? {
                old = Value::Null;
            } else {
                rest = lstrip(&answer[cut..]).to_owned();
            }
            if self.is_over().await? {
                return Ok(());
            }
        }
        self.state.fallback_final_send = false;
        if is_blank(&rest) {
            match self.all_is_seen(&answer).await? {
                Some(text) => rest = text,
                None => return Ok(()),
            }
        }
        let Some((measure, _, limit)) = self.app_limit().await? else {
            return Err(unknown_measure());
        };
        let parts = split_text(&rest, (limit - 100).max(500), measure);
        if self.sent_as_file(&answer, parts.len()).await? {
            return Ok(());
        }
        self.send_parts(&answer, &parts, old, rest == answer).await
    }

    /// Sends the last messages. When they have the whole answer, the live message `old` goes away.
    async fn send_parts(
        &mut self,
        answer: &str,
        parts: &[String],
        old: Value,
        is_whole: bool,
    ) -> Result<()> {
        let (mut last_id, mut last_text, mut is_any_sent) = (Value::Null, String::new(), false);
        for part in parts {
            if self.is_over().await? {
                return Ok(());
            }
            // Only a whole answer takes the place of the live message under the question.
            let reply_to = if is_whole && !is_any_sent {
                self.state.initial_reply_to_id.clone()
            } else {
                Value::Null
            };
            let result = self
                .send_patiently(
                    part,
                    reply_to,
                    "Flood control on fallback send, retrying in",
                )
                .await;
            let (result, is_unsure) = match caught(result)? {
                Ok(None) => (None, false),
                Ok(Some(result)) => {
                    let is_unsure = !result.success()? && self.is_shown(&result).await?;
                    (Some(result), is_unsure)
                }
                Err(error) => {
                    if !self.is_shown(&Sent::failed(&error)).await? {
                        return Err(error);
                    }
                    (None, true)
                }
            };
            if is_unsure {
                self.count_unknown();
                is_any_sent = true;
                last_text.clone_from(part);
                continue;
            }
            let Some(result) = result.filter(Sent::is_success) else {
                // The gateway sends the whole answer again. A message that stays has its number for that.
                self.state.already_sent = is_any_sent;
                self.state.turn_split_delivery |= is_any_sent;
                if is_any_sent || !is_true(&old) {
                    self.state.message_id = last_id;
                    self.state.last_sent_text = last_text;
                } else {
                    self.state.message_id = old;
                }
                self.state.fallback_prefix.clear();
                return Ok(());
            };
            self.count_messages(&result);
            is_any_sent = true;
            last_text.clone_from(part);
            if is_true(result.message_id()) {
                last_id = result.message_id().clone();
            }
            self.new_message().await?;
        }
        if is_true(&old) && old != last_id && !self.state.fallback_preserve_partial && is_whole {
            self.delete(&[old], &Value::Null, "Fallback partial", true)
                .await?;
        }
        self.state.message_id = last_id;
        self.state.already_sent = true;
        self.mark_delivered(Some(answer)).await?;
        self.state.last_sent_text = parts.last().cloned().unwrap_or_default();
        self.state.fallback_prefix.clear();
        self.state.fallback_preserve_partial = false;
        Ok(())
    }

    /// The live message seems to have the whole answer. The result is a text that must still go out, or `None`.
    /// It is `gateway.stream_consumer_fallback:StreamFallbackMixin._fallback_when_nothing_unseen` of Hermes.
    async fn all_is_seen(&mut self, answer: &str) -> Result<Option<String>> {
        let visible = self.visible().await?;
        let is_shown = !is_blank(answer) && lstrip(answer) == lstrip(&visible);
        if self.state.preview_uncertain && is_shown {
            self.state.already_sent = true;
            self.state.fallback_prefix.clear();
            self.mark_delivered(Some(answer)).await?;
            return Ok(None);
        }
        // Telegram can lose a live message after a failed last edit, so it gets the answer once more.
        if is_shown
            && self
                .adapter_is("RESEND_FINAL_ON_EMPTY_STREAM_FALLBACK")
                .await?
        {
            let delivery = self.send_again(answer).await?;
            if delivery == Delivery::Delivered {
                return Ok(None);
            }
            self.state.already_sent = true;
            self.state.fallback_prefix.clear();
            self.state.fallback_preserve_partial = false;
            self.state.final_content_delivered = delivery != Delivery::Failed;
            match delivery {
                Delivery::Preview => self.record(answer).await?,
                Delivery::Unsure => self.state.delivery_ambiguous = true,
                Delivery::Failed | Delivery::Delivered => self.state.final_response_sent = false,
            }
            return Ok(None);
        }
        if !is_blank(answer) && !is_shown {
            return Ok(Some(answer.to_owned())); // the person saw this text in an older message
        }
        let shown = self.state.last_sent_text.clone();
        let text = self.without_cursor(&shown);
        if is_true(&self.state.message_id) && text.len() < shown.len() {
            let result = self
                .edit(text, false)
                .await
                .and_then(|result| result.success());
            if caught(result)?.unwrap_or(false) {
                text.clone_into(&mut self.state.last_sent_text);
            }
        }
        self.state.already_sent = true;
        self.mark_delivered(Some(answer)).await?;
        Ok(None)
    }

    /// How the app counts a text, with the function of Python, and the longest message. `None` means that only Python
    /// has the function.
    /// It is `gateway.stream_consumer_fallback:StreamFallbackMixin._fallback_len_budget` of Hermes.
    pub(super) async fn app_limit(&mut self) -> Result<Option<(Measure, Value, i64)>> {
        const DEFAULT: i64 = 4096;
        let mut limit = self
            .adapter_field("MAX_MESSAGE_LENGTH")
            .await?
            .map(|limit| limit.as_i64());
        let mut function = json!(Object::need("builtins:len"));
        let mut measure = Some(Measure::Letters);
        if self.has_real_adapter().await? {
            function = self
                .adapter_field("message_len_fn")
                .await?
                .unwrap_or_default();
            let args = json!([self.state.chat_id]);
            let result = self
                .adapter::<Value>("max_message_length_for_chat", args.clone(), json!({}))
                .await;
            let result = match result {
                Ok(most) => {
                    limit = Some(most.as_i64());
                    self.adapter::<Value>("message_len_fn_for_chat", args, json!({}))
                        .await
                }
                Err(error) => Err(error),
            };
            match caught(result)? {
                Ok(own) => function = own,
                Err(error) => tracing::debug!("per-chat limit resolution failed: {}", error.text()),
            }
            let object: Option<Object> = serde_json::from_value(function.clone()).ok();
            measure = object.and_then(|object| Measure::from(self.call, Some(&object)));
        }
        let limit = limit.flatten().unwrap_or(DEFAULT);
        Ok(measure.map(|measure| (measure, function, limit)))
    }

    /// Whether a text of a failed send is in the chat, or can be. Telegram names the parts that it did not send, and
    /// only these go out here.
    pub(super) async fn is_shown(&mut self, result: &Sent) -> Result<bool> {
        let mut next = None::<Sent>;
        let is_shown = loop {
            let result = next.as_ref().unwrap_or(result);
            if !result.may_have_arrived() {
                break false;
            }
            if !result.has("unattempted_chunks") {
                break true;
            }
            let args = json!([self.state.chat_id, result.object]);
            let named = json!({"reply_to": null, "metadata": self.metadata(true, false)});
            let more = self
                .chat::<Value>("_resume_partial_send", args, named)
                .await?;
            if more.is_null() {
                break false;
            }
            let more = self.read(more).await?;
            if more.is_success() {
                break true;
            }
            next = Some(more);
        };
        self.state.delivery_uncertain |= is_shown;
        Ok(is_shown)
    }

    /// Sends a last message, and waits one time when the chat app wants less of them.
    /// It is `gateway.stream_consumer_fallback:StreamFallbackMixin._send_with_flood_retry` of Hermes.
    async fn send_patiently(
        &mut self,
        text: &str,
        reply_to: Value,
        note: &str,
    ) -> Result<Option<Sent>> {
        let mut message = json!({
            "chat_id": self.state.chat_id,
            "content": text,
            "metadata": self.metadata(true, false),
        });
        if !reply_to.is_null() {
            message["reply_to"] = reply_to;
        }
        for is_last in [false, true] {
            let answer: Value = self.chat("send", json!([]), message.clone()).await?;
            if answer.is_null() {
                return Ok(None);
            }
            let result = self.read(answer).await?;
            if result.is_success() {
                return Ok(Some(result));
            }
            let wait = if self.has_own("_fallback_flood_retry_delay") {
                let args = json!([result.object]);
                self.python(
                    &Object::argument("self"),
                    "_fallback_flood_retry_delay",
                    args,
                    json!({}),
                )
                .await?
            } else {
                self.short_wait(&result)
            };
            let Some(seconds) = wait.filter(|_| !is_last && !result.has("partial_overflow")) else {
                return Ok(Some(result));
            };
            tracing::debug!("{note} {seconds:.1}s");
            self.sleep(seconds).await?;
        }
        Ok(None)
    }

    /// How long to wait before the second try, or `None` for no second try.
    /// It is `gateway.stream_consumer_fallback:StreamFallbackMixin._fallback_flood_retry_delay` of Hermes.
    fn short_wait(&self, result: &Sent) -> Option<f64> {
        if !result.is_flood() {
            return None;
        }
        let asked = result
            .get("retry_after")
            .as_f64()
            .filter(|seconds| *seconds != 0.0);
        let seconds = asked.unwrap_or(3.0);
        if seconds > self.state.max_flood_retry_seconds {
            tracing::debug!(
                "Flood control requests {seconds:.1}s; leaving final delivery to the gateway"
            );
            return None;
        }
        Some(seconds.max(0.0))
    }

    /// Sends the whole answer as a new message and deletes the live one.
    async fn send_again(&mut self, answer: &str) -> Result<Delivery> {
        let old = self.state.old_messages(true).items;
        let reply_to = self.state.initial_reply_to_id.clone();
        let note = "Flood control on empty fallback final send; retrying in";
        let result = match caught(self.send_patiently(answer, reply_to, note).await)? {
            Ok(Some(result)) => result,
            Ok(None) => self.read(Value::Null).await?,
            Err(error) => {
                tracing::debug!("Empty fallback final send failed: {}", error.text());
                let is_shown = self.is_shown(&Sent::failed(&error)).await?;
                return Ok(if is_shown {
                    Delivery::Unsure
                } else {
                    Delivery::Failed
                });
            }
        };
        if !result.is_success() {
            return Ok(if result.is_flood() {
                Delivery::Preview
            } else if self.is_shown(&result).await? {
                Delivery::Unsure
            } else {
                Delivery::Failed
            });
        }
        self.count_messages(&result);
        let id = result.message_id().clone();
        let old: Vec<Value> = old.into_iter().filter(|old| *old != NO_EDIT).collect();
        self.delete(&old, &id, "Empty fallback", true).await?;
        self.state.segment_message_ids = Ids::default();
        self.state.message_id = if is_true(&id) { id } else { NO_EDIT.into() };
        self.state.already_sent = true;
        self.mark_delivered(None).await?;
        self.state.delivered_final_text = Some(self.as_seen(answer).await?);
        answer.clone_into(&mut self.state.last_sent_text);
        self.state.fallback_prefix.clear();
        self.state.fallback_preserve_partial = false;
        self.new_message().await?;
        Ok(Delivery::Delivered)
    }

    /// A part of the answer ends here, and the last edit failed. The missing text goes out as a new message.
    /// It is `gateway.stream_consumer_fallback:StreamFallbackMixin._flush_segment_tail_on_edit_failure` of Hermes.
    pub(super) async fn send_missing_text(&mut self) -> Result<()> {
        if self.state.egress_declined {
            return Ok(());
        }
        if !self.state.fallback_final_send {
            self.remove_cursor().await?;
        }
        let visible = match self.state.fallback_prefix.clone() {
            shown if shown.is_empty() => self.visible().await?,
            shown => shown,
        };
        let text = self.clean(&self.state.accumulated.clone()).await?;
        let rest = text
            .strip_prefix(visible.as_str())
            .filter(|_| !visible.is_empty())
            .map_or(&*text, lstrip);
        if is_blank(rest) {
            return Ok(());
        }
        let mut metadata = dictionary(&self.state.metadata)
            .cloned()
            .unwrap_or_default();
        // This text is not the answer, so it must not end a stream.
        metadata.insert("_interim_send".to_owned(), true.into());
        let message = json!({"chat_id": self.state.chat_id, "content": rest, "metadata": metadata});
        let result = self.send(message).await.and_then(|result| result.success());
        match caught(result)? {
            Ok(true) => self.state.already_sent = true,
            Ok(false) => {}
            Err(error) => tracing::error!("Segment-break tail flush error: {}", error.text()),
        }
        Ok(())
    }

    /// Removes the sign for "I still write" from a message that does not change any more.
    /// It is `gateway.stream_consumer_fallback:StreamFallbackMixin._try_strip_cursor` of Hermes.
    pub(super) async fn remove_cursor(&mut self) -> Result<()> {
        let text = self.visible().await?;
        if !is_real_id(&self.state.message_id) || is_blank(&text) {
            return Ok(());
        }
        let result = async {
            let result = self.edit(&text, false).await?;
            // The adapter had no time for it. It always does a last edit.
            let result = if result.has("skipped") {
                self.edit(&text, true).await?
            } else {
                result
            };
            Ok(result.is_success() && !result.has("skipped"))
        };
        if caught(result.await)?.unwrap_or(false) {
            self.state.last_sent_text = text;
        }
        Ok(())
    }

    /// Sends a complete message that is not the answer, such as "I look at the file now". A failure only goes to the
    /// log.
    pub(super) async fn send_comment(&mut self, text: &str) -> Result<bool> {
        let text = self.clean(text).await?;
        if is_blank(&text) {
            return Ok(false);
        }
        Ok(
            caught(self.try_comment(text).await)?.unwrap_or_else(|error| {
                tracing::error!("Commentary send error: {}", error.text());
                false
            }),
        )
    }

    async fn try_comment(&mut self, text: String) -> Result<bool> {
        let mut metadata = dictionary(&self.metadata(false, false))
            .cloned()
            .unwrap_or_default();
        metadata.insert("_interim_send".to_owned(), true.into());
        // Discord notes the new thread of a forum in it, so both ways to send get the same object.
        let dict = Live::name(self.call, "builtins:dict");
        let metadata = dict.make("", json!([metadata]), json!({})).await?;
        let platform = match self.adapter_field("platform.value").await?.filter(is_true) {
            Some(platform) => platform,
            None => self
                .adapter_field("name")
                .await?
                .unwrap_or_else(|| "".into()),
        };
        let platform = text_of(&platform).to_lowercase();
        // In the other apps, a reply to the question for each comment is too much.
        let is_reply = ["buzz", "slack", "mattermost"].contains(&&*platform) || {
            let trait_of = Object::name("gateway.stream_consumer_fallback:registered_trait");
            let args = json!([platform, "thread_reply_anchor", false]);
            is_true(&self.python(&trait_of, "", args, json!({})).await?)
        };
        let reply_to = is_reply.then(|| self.state.initial_reply_to_id.clone());
        let scope = self.count_in_adapter(true).await?;
        let try_file = Object::name("gateway.stream_consumer_fallback:try_reply_file");
        let args = json!([Object::argument("self.adapter"), self.state.chat_id, text]);
        let named = json!({"reply_to": reply_to, "metadata": metadata});
        let result = self.wait_for(&try_file, "", args, named).await;
        scope.leave().await?;
        let Tuple {
            items: (is_tried, mut result),
        }: Tuple<(bool, Value)> = result?;
        if result.is_null() {
            // After a file that failed, the adapter must not try it again.
            let scope = self.count_in_adapter(!is_tried).await?;
            let message = json!({
                "chat_id": self.state.chat_id,
                "content": text,
                "reply_to": reply_to,
                "metadata": metadata,
            });
            let sent = self.chat("send", json!([]), message).await;
            scope.leave().await?;
            result = sent?;
        }
        let is_sent = self.read(result).await?.success()?;
        if is_sent {
            self.new_message().await?;
            self.state.delivered_commentary.push(text);
        }
        Ok(is_sent)
    }

    /// The answer is only the mark for "nothing to say". The live message goes away again.
    /// It is `gateway.stream_consumer_fallback:StreamFallbackMixin._suppress_silence_marker` of Hermes.
    pub(super) async fn be_silent(&mut self) -> Result<()> {
        if self.state.native_stream_opened {
            self.close_empty_stream("Silence-marker native stream close failed")
                .await?;
        }
        let old = self.state.old_messages(false).items;
        self.delete(&old, &Value::Null, "Silence-marker", false)
            .await?;
        self.state.preview_message_ids = Ids::default();
        self.state.message_id = Value::Null;
        self.state.accumulated.clear();
        self.state.stream_ledger.clear();
        self.state.last_sent_text.clear();
        self.state.already_sent = false;
        self.state.clear_final();
        tracing::info!(
            "Suppressed streamed intentional-silence marker (chat={})",
            text_of(&self.state.chat_id)
        );
        Ok(())
    }

    /// The longest message with live edits. An app with rich text can show a longer one.
    /// It is `gateway.stream_consumer_fallback:StreamFallbackMixin._raw_message_limit` of Hermes.
    pub(super) async fn longest_message(&mut self) -> Result<i64> {
        let mut most = self
            .adapter_field("MAX_MESSAGE_LENGTH")
            .await?
            .and_then(|most| most.as_i64())
            .unwrap_or(4096);
        if !self.has_real_adapter().await? {
            return Ok(most);
        }
        let args = json!([self.state.chat_id]);
        match caught(
            self.adapter::<Value>("max_message_length_for_chat", args, json!({}))
                .await,
        )? {
            Ok(own) => most = own.as_i64().unwrap_or(most),
            Err(error) => tracing::debug!("max_message_length_for_chat failed: {}", error.text()),
        }
        match caught(
            self.adapter::<Value>("streaming_overflow_limit", json!([]), json!({}))
                .await,
        )? {
            Ok(rich) => Ok(rich.as_i64().filter(|rich| *rich > most).unwrap_or(most)),
            Err(error) => {
                tracing::debug!("streaming_overflow_limit check failed: {}", error.text());
                Ok(most)
            }
        }
    }
}

fn unknown_measure() -> HermesError {
    HermesError::new(
        "builtins:TypeError",
        "Rust does not know this function for the length of a text",
    )
}
