//! How a text gets into the chat. It is all of `gateway/stream_consumer_transport.py` of Hermes.
//!
//! There are three ways: a stream of the chat app itself (`WeCom`), a draft that the chat app shows while it grows
//! (Telegram, Slack), and a message that changes. When one way fails, the next one takes the text.

use serde_json::{Map, Value, json};

use super::{
    CANCELLED, Live, NEEDS, NO_EDIT, Result, Sent, TRANSPORT_CLOCK, caught, is_callable, method,
    state::Ids, text_of,
};
use crate::gateway::{
    delivery::{
        fences::with_closed_blocks,
        python_text::{len, strip},
        values::{dictionary, is_true},
    },
    rules::{HermesError, Rule, values::Object},
};

/// The longest wait between two edits when a chat app wants less of them.
const LONGEST_WAIT: f64 = 30.0;

pub(super) const RULES: &[Rule] = &[
    // The function around this one stops the clock for the first reply.
    method!(
        "gateway.stream_consumer_transport:StreamTransportMixin._send_or_edit",
        |live, text: String, finalize: bool, is_turn_final: bool, redacted: bool| live
            .show(&text, finalize, is_turn_final, redacted)
            .await?
    ),
    method!(
        "gateway.stream_consumer_transport:StreamTransportMixin._try_fresh_final",
        |live, text: String, is_turn_final: bool| live.send_fresh(&text, is_turn_final).await?
    ),
    method!(
        "gateway.stream_consumer_transport:StreamTransportMixin._edit_existing",
        |live, text: String, finalize: bool, is_turn_final: bool| live
            .change(&text, finalize, is_turn_final)
            .await?
    ),
    method!(
        "gateway.stream_consumer_transport:StreamTransportMixin._first_send",
        |live, text: String, raw_text: Option<String>, finalize: bool| live
            .send_first(&text, raw_text.as_deref(), finalize)
            .await?
    ),
    method!(
        "gateway.stream_consumer_transport:StreamTransportMixin._send_draft_frame",
        |live, text: String| live.send_draft(&text).await?
    ),
    method!(
        "gateway.stream_consumer_transport:StreamTransportMixin._on_edit_failure",
        |live, result: Value, text: String, finalize: bool, is_turn_final: bool| {
            let result = live.read(result).await?;
            live.edit_failed(&result, &text, finalize, is_turn_final)
                .await?
        }
    ),
    method!(
        "gateway.stream_consumer_transport:StreamTransportMixin._abandon_native_stream",
        |live| live.abandon().await?
    ),
    method!(
        "gateway.stream_consumer_transport:StreamTransportMixin._resolve_draft_streaming",
        |live| live.can_draft().await?
    ),
    method!(
        "gateway.stream_consumer_transport:StreamTransportMixin._resolve_native_streaming",
        |live| live.can_stream().await?
    ),
];

impl Live<'_> {
    /// Whether the edit of the adapter takes the thread of the chat.
    async fn edit_takes_metadata(&mut self) -> Result<bool> {
        if let Some(takes) = self.edit_has_metadata {
            return Ok(takes);
        }
        let inspect = Object::need("gateway.stream_consumer_transport:inspect");
        let edit = Object::argument("self.adapter.edit_message");
        let result = self
            .python::<Object>(&inspect, "signature", json!([edit]), json!({}))
            .await;
        let takes = match caught(result)? {
            Ok(signature) => {
                let parameters: Map<String, Value> = self
                    .call
                    .field(&signature, "parameters")
                    .await?
                    .unwrap_or_default();
                let mut takes = parameters.contains_key("metadata");
                for (_, parameter) in parameters {
                    if takes {
                        break;
                    }
                    if let Ok(parameter) = serde_json::from_value::<Object>(parameter) {
                        // `**kwargs`
                        let kind: Option<Value> = self.call.field(&parameter, "kind").await?;
                        takes = kind.is_some_and(|kind| kind["v"] == 4);
                    }
                }
                takes
            }
            Err(error) if error.is("builtins:TypeError") || error.is("builtins:ValueError") => {
                false
            }
            Err(error) => return Err(error),
        };
        self.edit_has_metadata = Some(takes);
        Ok(takes)
    }

    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._edit_message` of Hermes.
    pub(super) async fn edit(&mut self, text: &str, is_end: bool) -> Result<Sent> {
        let mut named = json!({
            "chat_id": self.state.chat_id,
            "message_id": self.state.message_id,
            "content": text,
            "finalize": is_end,
        });
        if is_true(&self.state.metadata) && self.edit_takes_metadata().await? {
            named["metadata"] = self.state.metadata.clone();
        }
        let result = self.chat("edit_message", json!([]), named).await?;
        self.read(result).await
    }

    /// Opens a stream with an empty text. The chat then shows that somebody writes.
    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._try_seed_frame` of Hermes.
    pub(super) async fn open_stream(&mut self) -> Result<std::result::Result<bool, HermesError>> {
        let named = json!({
            "chat_id": self.state.chat_id,
            "reply_to": self.state.initial_reply_to_id,
            "turn_id": self.state.turn_id,
        });
        let result = self
            .chat::<Value>("send_stream_frame", json!([""]), named)
            .await;
        Ok(caught(result)?.map(|is_open| is_true(&is_open)))
    }

    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._send_frame` of Hermes.
    pub(super) async fn send_frame(&mut self, text: &str, is_end: bool) -> Result<bool> {
        let named = json!({
            "finalize": is_end,
            "chat_id": self.state.chat_id,
            "reply_to": self.state.initial_reply_to_id,
            "turn_id": self.state.turn_id,
        });
        let is_sent = self
            .chat::<Value>("send_stream_frame", json!([text]), named)
            .await?;
        Ok(is_true(&is_sent))
    }

    /// The same, but an error only goes to the log.
    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._try_frame` of Hermes.
    pub(super) async fn try_frame(
        &mut self,
        text: &str,
        is_end: bool,
        problem: &str,
    ) -> Result<bool> {
        Ok(
            caught(self.send_frame(text, is_end).await)?.unwrap_or_else(|error| {
                tracing::debug!("{problem}: {}", error.text());
                false
            }),
        )
    }

    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._close_empty_native_bubble` of Hermes.
    pub(super) async fn close_empty_stream(&mut self, problem: &str) -> Result<()> {
        self.try_frame("", true, problem).await?;
        self.state.close_native();
        self.state.reopen_seeded_eagerly = false;
        Ok(())
    }

    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._draft_metadata` of Hermes.
    fn draft_metadata(&self) -> Value {
        let mut data = dictionary(&self.state.metadata)
            .cloned()
            .unwrap_or_default();
        if self.state.has_reply() {
            let reply_to = data.entry("reply_to_message_id");
            reply_to.or_insert_with(|| self.state.initial_reply_to_id.clone());
        }
        if data.is_empty() {
            Value::Null
        } else {
            Value::Object(data)
        }
    }

    /// Deletes messages as well as it can, but never the one that was just sent.
    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._delete_previews` of Hermes.
    pub(super) async fn delete(
        &mut self,
        ids: &[Value],
        but: &Value,
        label: &str,
        is_twice: bool,
    ) -> Result<()> {
        if ids.is_empty()
            || self
                .adapter_field("delete_message")
                .await?
                .is_none_or(|delete| delete.is_null())
        {
            return Ok(());
        }
        for id in ids.iter().filter(|id| is_true(id) && *id != but) {
            let args = json!([self.state.chat_id, id]);
            let mut result = self
                .chat::<Value>("delete_message", args.clone(), json!({}))
                .await;
            // A chat app that wants less messages says no to the first try.
            if is_twice && matches!(result, Ok(Value::Bool(false))) {
                self.sleep(1.0).await?;
                result = self.chat::<Value>("delete_message", args, json!({})).await;
            }
            if let Err(error) = caught(result)? {
                tracing::debug!(
                    "{label} preview cleanup failed ({}): {}",
                    text_of(id),
                    error.text()
                );
            }
        }
        Ok(())
    }

    async fn can_draft(&mut self) -> Result<bool> {
        let way = match self.state.transport.as_deref() {
            None | Some("") => "edit".to_owned(),
            Some(way) => way.to_lowercase(),
        };
        if way == "edit" || way == "off" || !self.has_real_adapter().await? {
            return Ok(false);
        }
        let chat_type = self.state.chat_type.clone().filter(|kind| !kind.is_empty());
        let old = json!({"chat_type": chat_type, "metadata": self.state.metadata});
        let mut named = old.clone();
        named["chat_id"] = self.state.chat_id.clone();
        let mut result = self
            .adapter::<Value>("supports_draft_streaming", json!([]), named)
            .await;
        // An older adapter does not take the chat.
        if matches!(&result, Err(error) if error.is("builtins:TypeError")) {
            result = self
                .adapter::<Value>("supports_draft_streaming", json!([]), old)
                .await;
        }
        let can = caught(result)?.map_or_else(
            |_| {
                tracing::debug!("supports_draft_streaming probe raised");
                false
            },
            |can| is_true(&can),
        );
        if !can && way == "draft" {
            tracing::debug!(
                "Draft streaming requested but unsupported (chat={}, type='{}') — falling back to edit",
                text_of(&self.state.chat_id),
                self.state.chat_type.as_deref().unwrap_or_default(),
            );
        }
        Ok(can)
    }

    async fn can_stream(&mut self) -> Result<bool> {
        if !self.has_real_adapter().await?
            || !self
                .adapter_class_field("SUPPORTS_NATIVE_STREAMING")
                .await?
                .is_some_and(|can| is_true(&can))
            || self
                .adapter_field("supports_native_streaming")
                .await?
                .is_none_or(|probe| probe.is_null())
        {
            return Ok(false);
        }
        let chat_type = self.state.chat_type.clone().filter(|kind| !kind.is_empty());
        let named = json!({"chat_type": chat_type, "metadata": self.state.metadata});
        let result = self
            .adapter::<Value>("supports_native_streaming", json!([]), named)
            .await;
        Ok(caught(result)?.map_or_else(
            |_| {
                tracing::debug!("supports_native_streaming probe raised");
                false
            },
            |can| is_true(&can),
        ))
    }

    /// It is `gateway.stream_consumer:GatewayStreamConsumer._start_transports` of Hermes.
    pub(super) async fn start(&mut self) -> Result<()> {
        self.state.use_native_streaming = self.can_stream().await?;
        if self.state.use_native_streaming {
            tracing::debug!(
                "Stream consumer using native-stream transport (chat={})",
                text_of(&self.state.chat_id)
            );
            match self.open_stream().await? {
                Ok(true) => {
                    self.state.native_stream_opened = true;
                    self.state.use_draft_streaming = false;
                    return Ok(());
                }
                Ok(false) => {}
                Err(_) => tracing::debug!("Native streaming seed frame raised; disabling native"),
            }
            self.state.use_native_streaming = false;
        }
        self.state.use_draft_streaming = self.can_draft().await?;
        if self.state.use_draft_streaming {
            self.next_draft().await?;
            tracing::debug!(
                "Stream consumer using native-draft transport (chat={} draft_id={})",
                text_of(&self.state.chat_id),
                text_of(&self.state.draft_id),
            );
        }
        Ok(())
    }

    /// The next text is a new draft. The number belongs to the class, because all chats share it.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._bump_draft_id` of Hermes.
    pub(super) async fn next_draft(&mut self) -> Result<()> {
        let id = self.state.draft_id_counter + 1;
        let args = json!([Object::argument("self.__class__"), "_draft_id_counter", id]);
        self.python::<Value>(&Object::need("builtins:setattr"), "", args, json!({}))
            .await?;
        self.state.draft_id = id.into();
        Ok(())
    }

    /// Whether the draft itself becomes the message, and not a later one.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._stream_is_message` of Hermes.
    pub(super) async fn is_draft_the_message(&mut self) -> Result<bool> {
        const PROBE: &str = "stream_is_message_for_chat";
        if !is_callable(self.adapter_class_field(PROBE).await?.as_ref()) {
            return self.adapter_is("draft_stream_is_message").await;
        }
        let class = Object::argument("self.adapter.__class__");
        let args = json!([
            Object::argument("self.adapter"),
            text_of(&self.state.chat_id)
        ]);
        let result = self.python::<Value>(&class, PROBE, args, json!({})).await;
        Ok(matches!(caught(result)?, Ok(Value::Bool(true))))
    }

    /// Whether all text of the turn goes into one stream that only grows.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._cumulative_transport` of Hermes.
    pub(super) async fn is_one_stream(&mut self) -> Result<bool> {
        let is_draft = self.is_draft_the_message().await? && self.state.use_draft_streaming;
        Ok(is_draft || self.state.use_native_streaming)
    }

    async fn send_draft(&mut self, text: &str) -> Result<bool> {
        if self.state.draft_id.is_null() {
            self.state.use_draft_streaming = false;
            return Ok(false);
        }
        let named = json!({
            "chat_id": self.state.chat_id,
            "draft_id": self.state.draft_id,
            "content": text,
            "metadata": self.draft_metadata(),
        });
        let result = self.chat("send_draft", json!([]), named).await;
        match caught(result)? {
            Err(error) => tracing::debug!(
                "send_draft raised, disabling draft transport for this run: {}",
                error.text()
            ),
            Ok(result) => {
                let result = self.read(result).await?;
                if result.is_success() {
                    if result.has("skipped") {
                        self.wait_with_draft(&result).await?;
                    } else {
                        text.clone_into(&mut self.state.last_sent_text);
                        self.state.draft_retry_until = 0.0;
                    }
                    return Ok(true);
                }
                if result.is_refused() {
                    tracing::warn!(
                        "send_draft DECLINED by the connector's egress guard; suppressing every later send for this \
                         run (the destination is not approved for this connection)"
                    );
                    self.state.egress_declined = true;
                } else if self.wait_with_draft(&result).await? {
                    return Ok(true);
                }
                let error = result.error();
                tracing::debug!(
                    "send_draft returned success=False, disabling draft transport: {error}"
                );
            }
        }
        self.state.draft_failures += 1;
        self.state.use_draft_streaming = false;
        Ok(false)
    }

    /// Waits with the next draft as long as the chat app says.
    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._defer_draft_retry` of Hermes.
    async fn wait_with_draft(&mut self, result: &Sent) -> Result<bool> {
        let Some(seconds) = result.retry_after() else {
            return Ok(false);
        };
        let until = self.now(TRANSPORT_CLOCK).await? + seconds;
        self.state.draft_retry_until = self.state.draft_retry_until.max(until);
        Ok(true)
    }

    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._should_push_draft` of Hermes.
    pub(super) async fn is_time_for_draft(&mut self) -> Result<bool> {
        let now = self.now(TRANSPORT_CLOCK).await?;
        let state = &self.state;
        let is_first = state.last_edit_time == 0.0;
        Ok(!state.accumulated.is_empty()
            && now >= state.draft_retry_until
            && (is_first || now - state.last_edit_time >= state.current_edit_interval))
    }

    /// The turn ended without an answer. The chat must not show any more that somebody writes.
    pub(super) async fn abandon(&mut self) -> Result<()> {
        if !self.state.use_draft_streaming {
            if self.has_cursor(&self.state.last_sent_text) {
                self.remove_cursor().await?;
            }
            return Ok(());
        }
        if self
            .adapter_class_field("abandon_open_draft")
            .await?
            .is_none_or(|abandon| abandon.is_null())
        {
            return Ok(());
        }
        let result = async {
            let shown = match self.state.last_sent_text.clone() {
                shown if shown.is_empty() => self.clean(&self.state.accumulated.clone()).await?,
                shown => shown,
            };
            let named = json!({"metadata": self.draft_metadata()});
            let args = json!([self.state.chat_id, shown]);
            self.chat::<Value>("abandon_open_draft", args, named).await
        };
        if let Err(error) = caught(result.await)? {
            tracing::debug!("abandon_open_draft failed (best-effort): {}", error.text());
        }
        Ok(())
    }

    /// Whether the live message is so old that a new one must replace it.
    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._should_send_fresh_final` of Hermes.
    async fn is_message_old(&mut self) -> Result<bool> {
        let limit = self.state.fresh_final_after_seconds.unwrap_or_default();
        match self.state.message_created_ts {
            Some(start) if limit > 0.0 && self.has_message() => {
                Ok(self.now(TRANSPORT_CLOCK).await? - start >= limit)
            }
            _ => Ok(false),
        }
    }

    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._track_preview_ids_from_result` of Hermes.
    pub(super) fn track_all(&mut self, result: &Sent) {
        result.all_ids().for_each(|id| self.state.track(id));
        self.count_messages(result);
    }

    /// Whether the adapter wants a new message for the final text. Telegram can show it better then.
    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._adapter_prefers_fresh_final` of Hermes.
    async fn wants_fresh_final(&mut self, text: &str) -> Result<bool> {
        const PROBE: &str = "prefers_fresh_final_streaming";
        if self
            .adapter_field(PROBE)
            .await?
            .is_none_or(|probe| probe.is_null())
            || !self.has_message()
        {
            return Ok(false);
        }
        let metadata = self.state.metadata.clone();
        // Older adapters, and the objects of some tests, take less.
        let forms = [
            json!({"metadata": metadata, "chat_id": self.state.chat_id}),
            json!({"metadata": metadata}),
            json!({}),
        ];
        let mut result = Ok(Value::Null);
        for named in forms {
            result = self.adapter::<Value>(PROBE, json!([text]), named).await;
            if !matches!(&result, Err(error) if error.is("builtins:TypeError")) {
                break;
            }
        }
        // Only a real `True` counts: the object of a test says yes to all questions.
        Ok(match caught(result)? {
            Ok(answer) => answer == Value::Bool(true),
            Err(error) => {
                tracing::debug!(
                    "prefers_fresh_final_streaming check failed: {}",
                    error.text()
                );
                false
            }
        })
    }

    /// Sends the text as a new message and deletes the live ones. `false` means that an edit must do it.
    async fn send_fresh(&mut self, text: &str, is_final: bool) -> Result<bool> {
        // After a cut, the older messages have a part of the answer.
        if self.state.turn_split_delivery {
            return Ok(false);
        }
        let mut old = self.state.old_messages(false).items;
        let message = json!({
            "chat_id": self.state.chat_id,
            "content": text,
            "metadata": self.metadata(true, false),
        });
        let mut result = match caught(self.send(message).await)? {
            Ok(result) => Some(result),
            Err(error) => {
                tracing::debug!(
                    "Fresh-final send failed, falling back to edit: {}",
                    error.text()
                );
                let result = Sent::failed(&error);
                if !self.is_shown(&result).await? {
                    return Ok(false);
                }
                Some(result)
            }
        };
        if let Some(failed) = result.take_if(|result| !result.is_success()) {
            if !self.is_shown(&failed).await? {
                return Ok(false);
            }
            // The live message stays, because the new one has no number and can be missing.
            tracing::warn!("Fresh-final send may have landed; not re-delivering it by edit");
            self.state.edit_supported = false;
            self.state.delivery_ambiguous = is_final;
            old.clear();
        }
        let id = result
            .as_ref()
            .map_or(Value::Null, |result| result.message_id().clone());
        if let Some(result) = &result {
            self.count_messages(result);
        }
        if !old.is_empty() {
            old.retain(|id| *id != NO_EDIT);
            self.delete(&old, &id, "Fresh-final", false).await?;
            self.state.preview_message_ids = Ids::default();
        }
        self.take_message(id).await?;
        self.state.already_sent = true;
        text.clone_into(&mut self.state.last_sent_text);
        if is_final {
            self.state.final_response_sent = true;
            self.record(text).await?;
        }
        Ok(true)
    }

    /// The next edits change this message.
    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._adopt_message_id` of Hermes.
    async fn take_message(&mut self, id: Value) -> Result<()> {
        if is_true(&id) {
            self.state.message_id = id;
            self.state.message_created_ts = Some(self.now(TRANSPORT_CLOCK).await?);
        } else {
            self.state.message_id = NO_EDIT.into();
            self.state.message_created_ts = None;
        }
        Ok(())
    }

    /// The first text of a turn also stops the clock that measures how long a person waits.
    pub(super) async fn show_and_stop_clock(
        &mut self,
        text: &str,
        is_end: bool,
        is_final: bool,
        is_hidden: bool,
    ) -> Result<bool> {
        let is_shown = self.show(text, is_end, is_final, is_hidden).await?;
        if is_shown && !self.state.last_sent_text.is_empty() {
            let clock =
                Object::need("hermes_cli.observability.shared_metrics_gateway:stop_reply_clock");
            let args = json!([Object::argument("self.adapter"), self.state.chat_id]);
            self.python::<Value>(&clock, "", args, json!({})).await?;
        }
        Ok(is_shown)
    }

    /// Brings the text into the chat. `is_end` means that this message does not change any more, and `is_final` that
    /// it is the answer. `is_hidden` is a live text without secrets.
    async fn show(
        &mut self,
        text: &str,
        is_end: bool,
        is_final: bool,
        is_hidden: bool,
    ) -> Result<bool> {
        // A draft must only grow, so it goes without the end of an open block of code.
        let raw = if is_hidden && !is_end {
            self.shown_text(text).await?
        } else {
            self.clean(text).await?
        };
        let text = with_closed_blocks(&raw);
        let visible = if self.state.cursor.is_empty() {
            text.clone()
        } else {
            text.replace(&self.state.cursor, "")
        };
        let visible = strip(&visible);
        if visible.is_empty() {
            if is_end
                && self.state.use_native_streaming
                && self.state.native_stream_opened
                && self
                    .try_frame("✅", true, "Finalize empty stream failed")
                    .await?
            {
                self.mark_delivered(None).await?;
            }
            return Ok(true);
        }
        // One or two words are not enough for a new message.
        let is_part = is_end && !is_final;
        if self.state.message_id.is_null()
            && len(visible) < self.state.min_new_message
            && (is_part || self.has_cursor(&text))
        {
            return Ok(true);
        }
        if self.state.use_native_streaming
            && let Some(is_shown) = self.show_in_stream(&text, is_end, is_final).await?
        {
            return Ok(is_shown);
        }
        if self.state.use_draft_streaming
            && self.state.message_id.is_null()
            && let Some(is_shown) = self.show_in_draft(&text, &raw, is_end, is_final).await?
        {
            return Ok(is_shown);
        }
        self.state.last_edit_overflowed = false;
        let result = if self.state.message_id.is_null() {
            // Without edits, a live message would stay in the chat next to the final one.
            if !self.state.edit_supported && !is_end {
                return Ok(false);
            }
            self.send_first(&text, Some(&raw), is_end).await
        } else if self.state.edit_supported {
            self.change(&text, is_end, is_final).await
        } else {
            return Ok(false);
        };
        Ok(caught(result)?.unwrap_or_else(|error| {
            tracing::error!("Stream send/edit error: {}", error.text());
            false
        }))
    }

    /// `None` means that the stream does not work any more, and the next way must take the text.
    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._native_push` of Hermes.
    async fn show_in_stream(
        &mut self,
        text: &str,
        is_end: bool,
        is_final: bool,
    ) -> Result<Option<bool>> {
        if !self.state.native_stream_opened && !text.is_empty() {
            let is_open = self.open_stream().await?.unwrap_or_else(|error| {
                tracing::debug!(
                    "Re-seed failed, disabling native streaming: {}",
                    error.text()
                );
                false
            });
            if !is_open {
                self.state.use_native_streaming = false;
                return Ok(None);
            }
            self.state.native_stream_opened = true;
            self.state.awaiting_reopen = false;
            tracing::info!(
                "[latency] Re-opened native stream after boundary (turn={}, waited for first delta)",
                text_of(&self.state.turn_id)
            );
        }
        // Each end is a bubble of its own there, so only the answer ends the stream.
        let is_end = is_end && is_final;
        if !is_end && text == self.state.last_sent_text {
            return Ok(Some(true));
        }
        // WeCom shows the text before it answers. If the gateway ends this wait, it must not send the text again.
        if is_end {
            self.mark_delivered(Some(text)).await?;
        }
        if self
            .try_frame(
                text,
                is_end,
                "send_stream_frame raised, disabling native streaming",
            )
            .await?
        {
            self.state.already_sent = true;
            text.clone_into(&mut self.state.last_sent_text);
            self.state.native_last_pushed_len = len(text);
            if is_end {
                self.mark_delivered(None).await?;
            }
            return Ok(Some(true));
        }
        if is_end {
            self.state.final_response_sent = false;
            self.state.final_content_delivered = false;
            self.state.delivered_final_text = None;
        }
        self.state.use_native_streaming = false;
        if self.state.native_stream_opened {
            match caught(self.send_frame(text, true).await)? {
                Ok(_) => tracing::debug!("Native fallback: finalized stream (best-effort close)"),
                Err(error) => {
                    tracing::debug!(
                        "Native fallback: failed to finalize stream: {}",
                        error.text()
                    );
                }
            }
        }
        Ok(None)
    }

    /// `None` means that a real message must take the text.
    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._draft_push` of Hermes.
    async fn show_in_draft(
        &mut self,
        text: &str,
        raw: &str,
        is_end: bool,
        is_final: bool,
    ) -> Result<Option<bool>> {
        let is_message = self.is_draft_the_message().await?;
        if is_end && (!is_message || is_final) {
            return Ok(None);
        }
        let only_grows = is_message || self.adapter_is("DRAFT_STREAM_PREFIX_STABLE").await?;
        let mut frame = self.without_cursor(raw).to_owned();
        if !only_grows && text != raw {
            frame = with_closed_blocks(&frame);
        }
        if frame == self.state.last_sent_text {
            return Ok(Some(true));
        }
        Ok(self.send_draft(&frame).await?.then_some(true))
    }

    async fn send_first(&mut self, text: &str, raw: Option<&str>, is_end: bool) -> Result<bool> {
        if self.state.egress_declined {
            tracing::warn!(
                "suppressing the plain-send fallback: the connector already declined this destination for this run"
            );
            return Ok(false);
        }
        let message = json!({
            "chat_id": self.state.chat_id,
            "content": text,
            "reply_to": self.state.initial_reply_to_id,
            "metadata": self.metadata(is_end, !is_end),
        });
        let result = match caught(self.send(message).await)? {
            Ok(result) => result,
            Err(error) => {
                tracing::error!("Stream first send error: {}", error.text());
                if self.is_shown(&Sent::failed(&error)).await? {
                    return Ok(self.keep_unsure(text, raw, is_end));
                }
                self.state.edit_supported = false;
                return Ok(false);
            }
        };
        if !result.success()? {
            if self.is_shown(&result).await? {
                return Ok(self.keep_unsure(text, raw, is_end));
            }
            self.state.edit_supported = false;
            return Ok(false);
        }
        self.state.already_sent = true;
        text.clone_into(&mut self.state.last_sent_text);
        if is_true(result.message_id()) {
            self.take_message(result.message_id().clone()).await?;
            self.track_all(&result);
        } else {
            self.count_unknown();
            let shown = self.visible().await?;
            self.state.stop_edits(shown);
            self.state.message_id = NO_EDIT.into();
        }
        self.new_message().await?;
        Ok(true)
    }

    async fn change(&mut self, text: &str, is_end: bool, is_final: bool) -> Result<bool> {
        const PROBE: &str = "prefers_fresh_final_streaming";
        if text == self.state.last_sent_text && !(is_end && self.state.adapter_requires_finalize) {
            return Ok(true);
        }
        let wants_new = self.wants_fresh_final(text).await?;
        if is_end {
            // An adapter with an own opinion decides alone. The age counts only for the others.
            let is_new = wants_new
                || (!self.has_adapter_name(PROBE).await? && self.is_message_old().await?);
            if is_new && self.send_fresh(text, is_final).await? {
                return Ok(true);
            }
        }
        let result = self.edit(text, is_end).await?;
        if !result.success()? {
            return self.edit_failed(&result, text, is_end, is_final).await;
        }
        if result.has("skipped") {
            return Ok(true); // the next edit has the newer text
        }
        self.state.already_sent = true;
        self.track_all(&result);
        let id = result.message_id();
        if !result.more_ids().is_empty() && is_true(id) && *id != self.state.message_id {
            // The text needed more messages. The last one has only its end.
            self.state.last_edit_overflowed = true;
            self.state.turn_split_delivery = true;
            self.take_message(text_of(id).into()).await?;
            self.state.last_sent_text.clear();
            self.new_message().await?;
        } else {
            text.clone_into(&mut self.state.last_sent_text);
        }
        self.state.flood_strikes = 0;
        Ok(true)
    }

    /// Whether the class of the adapter, or the adapter itself, has this name. The object of a test has each name.
    async fn has_adapter_name(&mut self, name: &str) -> Result<bool> {
        if self.adapter_class_field(name).await?.is_some() {
            return Ok(true);
        }
        let list = Object::need("builtins:list");
        let names = Object::argument("self.adapter.__dict__");
        let names = self
            .python::<Vec<String>>(&list, "", json!([names]), json!({}))
            .await;
        Ok(caught(names)?.is_ok_and(|names| names.iter().any(|known| known == name)))
    }

    /// The text can be in the chat, although the send failed. It counts as shown, and only its rest goes out later.
    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._hold_ambiguous_first_send` of Hermes.
    fn keep_unsure(&mut self, text: &str, raw: Option<&str>, is_end: bool) -> bool {
        tracing::warn!(
            "Stream send may have landed (timed out after the request left); treating it as shown instead of sending \
             it again"
        );
        self.count_unknown();
        text.clone_into(&mut self.state.last_sent_text);
        if is_end {
            self.state.delivery_ambiguous = true;
        } else {
            self.state.preview_uncertain = true;
            let shown = self.without_cursor(raw.unwrap_or(text)).to_owned();
            self.state.stop_edits(shown);
        }
        self.state.edit_supported = false;
        self.state.already_sent = true;
        self.state.message_id = NO_EDIT.into();
        true
    }

    async fn edit_failed(
        &mut self,
        result: &Sent,
        text: &str,
        is_end: bool,
        is_final: bool,
    ) -> Result<bool> {
        if result.is_refused() {
            tracing::warn!(
                "edit DECLINED by the connector's egress guard; suppressing every later send for this run (the \
                 destination is not approved for this connection)"
            );
            self.state.egress_declined = true;
            self.state.edit_supported = false;
            return Ok(false);
        }
        let is_answer = is_end && is_final;
        let cursor = &self.state.cursor;
        let has_cursor = !cursor.is_empty() && self.state.last_sent_text.ends_with(cursor);
        if is_answer && has_cursor && self.visible().await? == text {
            // Only the cursor is wrong. The person already sees the answer.
            self.state.final_content_delivered = true;
            self.record(text).await?;
        }
        if result.has("partial_overflow") {
            let ids = [
                result.raw_field("last_message_id"),
                result.message_id(),
                &self.state.message_id,
            ];
            let id = ids
                .into_iter()
                .find(|id| is_true(id))
                .unwrap_or(&Value::Null);
            self.state.message_id = python_text(id).into();
            if result.has("delivery_uncertain") {
                self.state.delivery_uncertain = true;
                self.state.preview_uncertain = true;
            }
            let shown = result.raw_field("delivered_prefix").as_str();
            if let Some(shown) = shown.filter(|shown| !shown.is_empty()) {
                shown.clone_into(&mut self.state.last_sent_text);
                self.state.fallback_preserve_partial = text.starts_with(shown);
                self.state.stop_edits(shown.to_owned());
            } else {
                self.state.fallback_preserve_partial = false;
                let shown = self.visible().await?;
                self.state.stop_edits(shown);
            }
            if !result.more_ids().is_empty() {
                self.new_message().await?;
            }
            return Ok(false);
        }
        let mut is_urgent = false;
        if result.is_flood() {
            self.state.flood_strikes += 1;
            let wait = (self.state.current_edit_interval * 2.0).min(10.0);
            let asked = result
                .retry_after()
                .map_or(wait, |seconds| seconds.min(LONGEST_WAIT));
            self.state.current_edit_interval = wait.max(asked);
            let (strike, most) = (self.state.flood_strikes, self.state.max_flood_strikes);
            tracing::debug!(
                "Flood control on edit (strike {strike}/{most}), backoff interval → {:.1}s",
                self.state.current_edit_interval
            );
            is_urgent = is_answer && self.adapter_is("FALLBACK_ON_FINAL_EDIT_FLOOD").await?;
            if strike < most && !is_urgent {
                self.state.last_edit_time = self.now(TRANSPORT_CLOCK).await?;
                return Ok(false);
            }
            if is_urgent {
                tracing::debug!("Turn-final edit hit flood control; entering fallback immediately");
            }
        }
        tracing::debug!(
            "Edit failed (strikes={}), entering fallback mode",
            self.state.flood_strikes
        );
        let shown = self.visible().await?;
        self.state.stop_edits(shown);
        if !is_urgent {
            self.remove_cursor().await?;
        }
        Ok(false)
    }

    /// A new message is in the chat. The next line about a tool goes below it.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._notify_new_message` of Hermes.
    pub(super) async fn new_message(&mut self) -> Result<()> {
        if !self.state.on_new_message.is_null() {
            let this = Object::argument("self");
            let result = self
                .python::<Value>(&this, "_on_new_message", json!([]), json!({}))
                .await;
            if caught(result)?.is_err() {
                tracing::debug!("on_new_message callback error");
            }
        }
        Ok(())
    }
}

/// `str(value)` with the word for nothing.
fn python_text(value: &Value) -> String {
    if value.is_null() {
        "None".to_owned()
    } else {
        text_of(value)
    }
}

/// A cancel, as Python has it.
pub(super) fn cancel() -> HermesError {
    HermesError::new(CANCELLED, "")
}
