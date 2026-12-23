//! One turn: from the first word to the last edit. It is the class of `gateway/stream_consumer.py` of Hermes.

use serde_json::{Value, json};

use super::{
    CANCELLED, LiveText, NEEDS, NO_EDIT, PARTIAL, Result, TURN_CLOCK, caught, method, queue::Tick,
    text_of,
};
use crate::gateway::{
    delivery::{
        directives::may_become_file,
        filters::{is_mark, may_become_mark, may_end_with_mark, without_last_mark},
        python_text::{is_blank, len, strip, without_end},
        values::is_true,
    },
    rules::{
        Rule,
        values::{Object, Record, Tuple},
    },
};

/// A method that gets a [`Tick`] and changes it.
macro_rules! tick_method {
    ($name:literal, $method:ident) => {
        Rule::flow($name, NEEDS, |call| {
            Box::pin(async move {
                let mut tick = call.get::<Record<Tick>>("tick")?.fields;
                let mut live = LiveText::of(&call).await?;
                let result = live.$method(&mut tick).await;
                let answer = live.answer(result.map(|()| Value::Null));
                let answer = answer.changes("tick.update_visible", tick.is_shown);
                Some(answer.changes("tick.draft_final_fresh_send", tick.ends_draft))
            })
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.stream_consumer:GatewayStreamConsumer.run",
        NEEDS,
        |call| {
            Box::pin(async move {
                let mut live = LiveText::of(&call).await?;
                let result = live.run().await.transpose()?;
                Some(live.answer(result.map(|()| Value::Null)))
            })
        },
    )
    .with_end(),
    tick_method!(
        "gateway.stream_consumer:GatewayStreamConsumer._push_update",
        show_tick
    ),
    tick_method!(
        "gateway.stream_consumer:GatewayStreamConsumer._finalize_turn",
        end_turn
    ),
    method!(
        "gateway.stream_consumer:GatewayStreamConsumer._drain_queue",
        |live| {
            let tick = live.take_queue().await?;
            json!(tick.as_python())
        }
    ),
    method!(
        "gateway.stream_consumer:GatewayStreamConsumer._should_edit",
        |live, tick: Record<Tick>| { live.is_time_to_show(&tick.fields).await? }
    ),
    method!(
        "gateway.stream_consumer:GatewayStreamConsumer._start_transports",
        |live| live.start().await?
    ),
    method!(
        "gateway.stream_consumer:GatewayStreamConsumer._record_turn_final_payload",
        |live, text: String| live.record(&text).await?
    ),
    method!(
        "gateway.stream_consumer:GatewayStreamConsumer._mark_skip_redundant_finalize",
        |live| live.mark_last_edit().await?
    ),
    method!(
        "gateway.stream_consumer:GatewayStreamConsumer._reset_segment_state",
        |live, preserve_no_edit: bool| live.new_message_state(preserve_no_edit).await?
    ),
    method!(
        "gateway.stream_consumer:GatewayStreamConsumer.delivered_final_matches",
        |live, final_text: String| live.has_answer(&final_text).await?
    ),
    method!(
        "gateway.stream_consumer:GatewayStreamConsumer.has_delivered_text",
        |live, text: String| live.has_shown(&text).await?
    ),
    method!(
        "gateway.stream_consumer:GatewayStreamConsumer.has_durably_delivered_text",
        |live, text: String| live.has_sent(&text).await?
    ),
];

impl LiveText<'_> {
    /// Finds out how long a message can be. `None` means that only Python can count its length.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._resolve_length_budget` of Hermes.
    pub(super) async fn set_length(&mut self) -> Result<Option<()>> {
        let Some((measure, function, _)) = self.app_limit().await? else {
            return Ok(None);
        };
        let most = self.longest_message().await?;
        self.measure = measure;
        self.state.len_fn = function;
        self.state.safe_limit = (most - measure.size(&self.state.cursor) - 100).max(500);
        Ok(Some(()))
    }

    /// Shows the answer until it is complete. `None` means that Python must do it.
    async fn run(&mut self) -> Result<Option<()>> {
        let scope = self.reply_file_off();
        // Here the consumer counts the messages of the answer, and not the adapter.
        let work = Box::pin(async {
            if self.set_length().await?.is_none() {
                return Ok(None);
            }
            self.show_all().await.map(Some)
        });
        scope.within("", [true], work).await
    }

    /// It is `gateway.stream_consumer:GatewayStreamConsumer._run_loop` of Hermes.
    async fn show_all(&mut self) -> Result<()> {
        self.start().await?;
        let result = match self.work().await {
            Err(error) if error.is(CANCELLED) => self.end_after_cancel().await,
            result => caught(result).map(|result| {
                if let Err(error) = result {
                    tracing::error!("Stream consumer error: {}", error.text());
                }
            }),
        };
        self.wake_all().await;
        result
    }

    /// Takes the text from the queue and shows it, until the answer is complete.
    async fn work(&mut self) -> Result<()> {
        loop {
            if self.is_over().await? {
                return self.abandon().await;
            }
            let mut tick = self.drain().await?;
            if let Some(Tuple { items: (waiter, _) }) = &tick.boundary {
                self.end_before_question(waiter).await?;
                continue;
            }
            if tick.has_reopen_seed {
                self.reopen_stream().await?;
                continue;
            }
            if tick.is_done {
                self.end_thoughts();
                let text = self.clean(&self.state.accumulated.clone()).await?;
                if is_mark(&text) {
                    return self.be_silent().await;
                }
                let text = without_last_mark(&self.state.accumulated).to_owned();
                self.state.accumulated = text;
            }
            let is_time = if self.has_own("_should_edit") {
                let args = json!([tick.as_python()]);
                self.python(&Object::argument("self"), "_should_edit", args, json!({}))
                    .await?
            } else {
                self.is_time_to_show(&tick).await?
            };
            if is_time && self.has_something_to_show() {
                let is_end = self.ends_message(&tick).await?;
                let mut is_any_sent = self.end_full_messages(tick.is_done, is_end).await?;
                if is_any_sent && self.is_over().await? {
                    return self.abandon().await;
                }
                if !self.state.use_native_streaming && self.is_first_too_long() {
                    if self.split_first(&mut tick).await? {
                        return Ok(());
                    }
                    is_any_sent = true;
                }
                if is_any_sent && self.is_over().await? {
                    return self.abandon().await;
                }
                if !self.state.use_native_streaming && self.is_first_too_long() {
                    // A message failed. The whole text stays for the last message.
                    self.wake(tick.waiter.as_ref()).await;
                    self.sleep(0.05).await?;
                    continue;
                }
                self.show_tick(&mut tick).await?;
                if self.is_over().await? {
                    return self.abandon().await;
                }
            }
            if tick.is_done {
                return self.end_turn(&mut tick).await;
            }
            if let Some(text) = &tick.commentary {
                self.show_comment(text).await?;
            }
            if tick.is_segment_end {
                self.end_part(&mut tick).await?;
            }
            self.wake(tick.waiter.as_ref()).await;
            self.sleep(0.05).await?;
        }
    }

    fn has_something_to_show(&self) -> bool {
        let state = &self.state;
        !state.accumulated.is_empty() || (state.use_native_streaming && state.tool_progress_active)
    }

    /// The gateway does not wait any more. A last edit gives the message its final form.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._on_cancelled` of Hermes.
    async fn end_after_cancel(&mut self) -> Result<()> {
        self.is_shielded = true;
        if self.is_cancel_done().await? {
            return Ok(());
        }
        let text = self.state.accumulated.clone();
        if !text.is_empty() && is_true(&self.state.message_id) {
            let is_shown = caught(self.show_and_stop_clock(&text, true, false, false).await)?;
            if is_shown.unwrap_or(false) && !self.state.final_response_sent {
                self.mark_delivered(Some(&self.state.accumulated.clone()))
                    .await?;
            }
        } else if self.state.message_id.is_null() {
            self.abandon().await?;
        }
        Ok(())
    }

    /// Whether the text of this tick goes out now.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._should_edit` of Hermes.
    async fn is_time_to_show(&mut self, tick: &Tick) -> Result<bool> {
        if !tick.is_interim() {
            return Ok(true);
        }
        let state = &self.state;
        if state.buffer_only || !self.has_something_to_show() {
            return Ok(false);
        }
        let is_time = if state.use_native_streaming {
            true
        } else if state.use_draft_streaming {
            self.is_time_for_draft().await?
        } else {
            let wait = self.now(TURN_CLOCK).await? - self.state.last_edit_time;
            let state = &self.state;
            // Much new text does not wait, but only while the chat app takes all edits.
            let is_much = i64::try_from(len(&state.accumulated))
                .is_ok_and(|size| size >= state.buffer_threshold);
            wait >= state.current_edit_interval || (is_much && state.flood_strikes == 0)
        };
        if !is_time {
            return Ok(false);
        }
        // "NO" can become "NO_REPLY", and "MEDIA:/a" the name of a file. Both must not be in the chat.
        let text = self.shown_text(&self.state.accumulated.clone()).await?;
        let end = self.hide_finished(false).await?;
        let finished = self.state.accumulated[..end].to_owned();
        let finished = self.shown_text(&finished).await?;
        Ok(!may_become_mark(&text)
            && !may_end_with_mark(&self.state.accumulated)
            && !may_become_file(&text)
            && !may_become_file(&finished))
    }

    /// The first message is too long. Its first parts go out, and the last one stays as the live message. The result
    /// says whether the turn is complete.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._split_first_send` of Hermes.
    pub(super) async fn split_first(&mut self, tick: &mut Tick) -> Result<bool> {
        if let Some(is_complete) = self.is_start_too_long(tick).await? {
            return Ok(is_complete);
        }
        let is_end = self.ends_message(tick).await?;
        let end = self.hide_finished(is_end).await?;
        let head = self.state.accumulated[..end].to_owned();
        let rest = self.state.accumulated[end..].to_owned();
        if is_blank(&head) {
            return Ok(false); // the text can still become a secret
        }
        let mut parts = vec![head.clone(), String::new()];
        if self.measure.size(&head) > self.state.safe_limit {
            parts = self.cut_for_app(&head).await?;
            if parts.len() <= 1 {
                parts = super::fallback::split_text(&head, self.state.safe_limit, self.measure);
            }
        }
        let count = parts.len();
        let last = parts.pop().unwrap_or_default();
        let mut reply_to = self.state.initial_reply_to_id.clone();
        let mut is_complete = count > 1;
        for (number, part) in parts.iter().enumerate() {
            if number > 0 && self.is_over().await? {
                return Ok(false);
            }
            let id = self
                .send_part(part, reply_to.clone(), tick.is_done, number == 0)
                .await?;
            if id == PARTIAL {
                if tick.is_done {
                    self.send_rest(&self.state.accumulated.clone()).await?;
                }
                return Ok(tick.is_done);
            }
            if id.is_null() || id == reply_to {
                is_complete = false;
                break;
            }
            reply_to = if id == NO_EDIT { Value::Null } else { id };
        }
        if is_complete {
            // The live message has no "(3/3)", because it still grows.
            self.state.accumulated =
                without_end(&last, &format!(" ({count}/{count})")).to_owned() + &rest;
            self.state.turn_split_delivery = true;
        }
        self.state.message_id = Value::Null;
        self.state.message_created_ts = None;
        self.state.last_sent_text.clear();
        self.state.last_edit_time = self.now(TURN_CLOCK).await?;
        if count > 1 && self.is_over().await? {
            return Ok(false);
        }
        if tick.is_done {
            let text = self.state.accumulated.clone();
            let is_shown =
                text.is_empty() || self.show_and_stop_clock(&text, true, true, false).await?;
            self.state.final_response_sent = is_complete && is_shown;
            if self.state.final_response_sent {
                self.state.turn_split_delivery = true;
                self.mark_delivered(Some(&self.state.accumulated.clone()))
                    .await?;
            }
            return Ok(true);
        }
        if tick.is_segment_end {
            self.state.fallback_final_send = false;
            self.state.fallback_prefix.clear();
        }
        Ok(false)
    }

    /// Whether this message gets no more text.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._tick_ends_text` of Hermes.
    async fn ends_message(&mut self, tick: &Tick) -> Result<bool> {
        Ok(tick.is_done
            || tick.is_segment_end
            || (tick.commentary.is_some() && !self.is_one_stream().await?))
    }

    /// Hides the secrets in the text that cannot become another secret any more. The result is the end of this text.
    /// Nothing after it goes out before the message ends.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._redact_settled_text` of Hermes.
    async fn hide_finished(&mut self, is_done: bool) -> Result<usize> {
        let state = &self.state;
        if !is_done && state.accumulated == state.settled_for {
            return Ok(state.redacted_prefix.len());
        }
        let (text, end) = self
            .secrets
            .hide(state.accumulated.clone(), &state.redacted_prefix, is_done)
            .await?;
        text[..end].clone_into(&mut self.state.redacted_prefix);
        self.state.settled_for = if is_done { String::new() } else { text.clone() };
        self.state.accumulated = text;
        Ok(end)
    }

    /// It is `gateway.stream_consumer:GatewayStreamConsumer._overflows` of Hermes.
    pub(super) fn is_too_long(&self) -> bool {
        self.measure.size(&self.state.accumulated) > self.state.safe_limit
    }

    /// It is `gateway.stream_consumer:GatewayStreamConsumer._first_send_overflows` of Hermes.
    pub(super) fn is_first_too_long(&self) -> bool {
        self.state.message_id.is_null() && self.is_too_long()
    }

    /// The live message is too long. It gets its last text, and the rest starts a new message. The result says
    /// whether something went out.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._seal_overflow_heads` of Hermes.
    pub(super) async fn end_full_messages(&mut self, is_final: bool, is_end: bool) -> Result<bool> {
        if is_final && self.is_end_too_long().await? {
            return Ok(false);
        }
        let mut is_sent = false;
        while self.is_too_long() && !self.state.message_id.is_null() && self.state.edit_supported {
            if is_sent && self.is_over().await? {
                break;
            }
            let finished = self.hide_finished(is_end || is_final).await?;
            let text = self.state.accumulated.clone();
            let start = self.measure.start(&text, self.state.safe_limit);
            let line = start
                .rfind('\n')
                .filter(|line| len(&start[..*line]) >= len(start) / 2);
            let (head, rest) = text.split_at(line.unwrap_or(start.len()).min(finished));
            if is_blank(head) || self.is_cut_too_long(head, rest, is_final).await? {
                break;
            }
            let is_shown = self.show_and_stop_clock(head, true, false, false).await?;
            is_sent = true;
            if self.state.fallback_final_send || !is_shown {
                break;
            }
            rest.trim_start_matches('\n')
                .clone_into(&mut self.state.accumulated);
            self.state.message_id = Value::Null;
            self.state.last_sent_text.clear();
            self.state.turn_split_delivery = true;
        }
        Ok(is_sent)
    }

    /// Shows the text of this tick.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._push_update` of Hermes.
    async fn show_tick(&mut self, tick: &mut Tick) -> Result<()> {
        let is_end = self.ends_message(tick).await?;
        let end = self.hide_finished(is_end).await?;
        let mut text = self.state.accumulated[..end].to_owned();
        if tick.is_interim() {
            if self.state.use_native_streaming {
                text = self.with_tools(text).await?;
            }
            if !self.state.use_native_streaming || !text.is_empty() {
                text += &self.state.cursor;
            }
        }
        tick.ends_draft =
            tick.is_done && self.state.use_draft_streaming && self.state.message_id.is_null();
        let is_end = tick.is_done || tick.is_segment_end;
        tick.is_shown = self
            .show_and_stop_clock(&text, is_end, tick.is_done, true)
            .await?;
        self.state.last_edit_time = self.now(TURN_CLOCK).await?;
        self.state.tool_progress_active = false;
        Ok(())
    }

    /// Adds the lines about tools below the text.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._compose_frame_content` of Hermes.
    async fn with_tools(&mut self, text: String) -> Result<String> {
        let tools = self
            .secrets
            .hide_once(&self.state.tool_progress_lines.join("\n"))
            .await?;
        let mut parts = vec![text, tools];
        parts.retain(|part| !part.is_empty());
        Ok(parts.join("\n\n---\n"))
    }

    /// The last step of a turn.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._finalize_turn` of Hermes.
    pub(super) async fn end_turn(&mut self, tick: &mut Tick) -> Result<()> {
        if self.end_as_file(tick).await? {
            return Ok(());
        }
        let state = &self.state;
        let has_text = !state.accumulated.is_empty();
        if has_text || !state.message_id.is_null() || state.already_sent {
            self.before_end().await?;
        }
        let state = &self.state;
        if state.may_reopen() && !has_text {
            tracing::debug!(
                "Clarify reopen boundary with no post-prompt content — skipping lone-placeholder finalize (turn={})",
                text_of(&state.turn_id)
            );
        } else if state.reopen_seeded_eagerly
            && state.native_stream_opened
            && !has_text
            && !tick.is_shown
        {
            self.close_empty_stream("Eager-seed empty finalize failed")
                .await?;
            tracing::debug!(
                "Eager reopen seed but no post-answer content — closed empty typing bubble (turn={})",
                text_of(&self.state.turn_id)
            );
        } else if state.use_native_streaming {
            if tick.is_shown {
                self.mark_delivered(None).await?;
            } else {
                // The stream must end, also without a text.
                let text = if has_text {
                    state.accumulated.clone()
                } else {
                    "✅".to_owned()
                };
                self.last_edit(&text, false).await?;
            }
        } else if has_text {
            self.end_message(tick).await?;
        }
        if self.state.final_content_delivered && !self.state.superseded_reply_ids.items.is_empty() {
            let old = std::mem::take(&mut self.state.superseded_reply_ids.items);
            self.delete(
                &old,
                &self.state.message_id.clone(),
                "Recovered reply",
                false,
            )
            .await?;
        }
        Ok(())
    }

    /// It is `gateway.stream_consumer:GatewayStreamConsumer._finalize_edit_path` of Hermes.
    async fn end_message(&mut self, tick: &Tick) -> Result<()> {
        let state = &self.state;
        let text = state.accumulated.clone();
        if state.fallback_final_send {
            self.send_rest(&text).await
        } else if state.final_response_sent {
            self.mark_delivered(Some(&text)).await
        } else if tick.is_shown
            && (!state.adapter_requires_finalize || state.last_edit_overflowed || tick.ends_draft)
        {
            // Another edit would change or cut the message again.
            self.mark_last_edit().await
        } else if is_true(&state.message_id) {
            if !self.last_edit(&text, true).await? && self.state.fallback_final_send {
                self.send_rest(&self.state.accumulated.clone()).await?;
            }
            Ok(())
        } else {
            if !state.already_sent {
                self.last_edit(&text, true).await?;
            }
            Ok(())
        }
    }

    /// It is `gateway.stream_consumer:GatewayStreamConsumer._finalize_edit` of Hermes.
    async fn last_edit(&mut self, text: &str, is_recorded: bool) -> Result<bool> {
        let is_shown = self.show_and_stop_clock(text, true, true, false).await?;
        self.state.final_response_sent = is_shown;
        if is_shown {
            self.mark_delivered(is_recorded.then_some(text)).await?;
        }
        Ok(is_shown)
    }

    /// Shows a complete message of the agent that is not the answer.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._deliver_commentary` of Hermes.
    async fn show_comment(&mut self, text: &str) -> Result<()> {
        let is_one_stream = self.is_one_stream().await?;
        if !is_one_stream {
            let mut tick = Tick {
                is_segment_end: true,
                ..Tick::default()
            };
            self.end_part_as_file(&mut tick).await?;
            self.new_message_state(false).await?;
        }
        self.send_comment(text).await?;
        self.state.last_edit_time = self.now(TURN_CLOCK).await?;
        if !is_one_stream {
            self.new_message_state(false).await?;
        }
        Ok(())
    }

    /// The agent uses a tool now, so the next text gets a new message.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._end_segment` of Hermes.
    async fn end_part(&mut self, tick: &mut Tick) -> Result<()> {
        if self.is_one_stream().await? {
            return Ok(());
        }
        self.end_part_as_file(tick).await?;
        if !self.state.accumulated.is_empty() && !tick.is_shown && self.state.message_id != NO_EDIT
        {
            self.send_missing_text().await?;
        }
        self.new_message_state(true).await
    }

    /// The next text gets a new message. With `keeps_no_edit`, a message without a number stays, because each tool
    /// would open a new one.
    async fn new_message_state(&mut self, keeps_no_edit: bool) -> Result<()> {
        // The text before a tool is not the answer.
        self.state.delivery_uncertain = false;
        if keeps_no_edit && self.state.message_id == NO_EDIT {
            return Ok(());
        }
        let shown = self.clean(&self.state.last_sent_text.clone()).await?;
        let state = &mut self.state;
        if !is_blank(&shown) {
            state.delivered_segments.push(strip(&shown).to_owned());
            state.last_segment = super::is_real_id(&state.message_id).then(|| Tuple {
                items: (
                    state.message_id.clone(),
                    state.message_created_ts,
                    state.last_sent_text.clone(),
                    state.old_messages(true),
                ),
            });
        }
        state.reset_message();
        self.file = None;
        if self.state.use_draft_streaming && !self.is_draft_the_message().await? {
            self.next_draft().await?;
        }
        Ok(())
    }

    /// A question for the person comes next, so the stream ends here. The thread that asks waits for it.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._handle_approval_boundary` of Hermes.
    async fn end_before_question(&mut self, waiter: &Value) -> Result<()> {
        let reason = self
            .state
            .boundary_reason
            .clone()
            .filter(|reason| !reason.is_empty());
        let reason = reason.unwrap_or_else(|| "Approval".to_owned());
        let result = caught(self.try_end_before_question(&reason).await);
        let is_shown = match &result {
            Ok(Ok(is_shown)) => *is_shown,
            Ok(Err(error)) => {
                tracing::warn!("{reason} boundary processing failed: {}", error.text());
                false
            }
            Err(_) => true, // a cancel
        };
        if let Ok(waiter) = serde_json::from_value::<Object>(waiter.clone()) {
            let is_done = self
                .python::<Value>(&waiter, "done", json!([]), json!({}))
                .await;
            if is_done.is_ok_and(|is_done| is_done == false) {
                self.python::<Value>(&waiter, "set_result", json!([is_shown]), json!({}))
                    .await
                    .ok();
            }
        }
        result.map(drop)
    }

    async fn try_end_before_question(&mut self, reason: &str) -> Result<bool> {
        let mut is_shown = true;
        if self.state.native_stream_opened {
            is_shown = self.end_stream_before_question(reason).await?;
        }
        if self.state.boundary_reopen {
            self.state.close_native();
            self.state.awaiting_reopen = true;
        } else {
            self.state.leave_native();
        }
        self.new_message_state(false).await?;
        if self.state.boundary_reopen {
            tracing::info!(
                "[latency] Clarify boundary finalized, awaiting first post-answer delta to re-seed (chat={}, turn={})",
                text_of(&self.state.chat_id),
                text_of(&self.state.turn_id)
            );
        }
        Ok(is_shown)
    }

    /// `false` means that the text before the question is not in the chat.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._finalize_boundary_stream` of Hermes.
    async fn end_stream_before_question(&mut self, reason: &str) -> Result<bool> {
        let mut text = self.clean(&self.state.accumulated.clone()).await?;
        if text.is_empty() {
            text = self.state.boundary_placeholder.clone().unwrap_or_default();
        }
        let chat = text_of(&self.state.chat_id);
        match caught(self.send_frame(&text, true).await)? {
            Ok(true) => {
                let turn = text_of(&self.state.turn_id);
                tracing::debug!("{reason} boundary: finalized stream (chat={chat}, turn={turn})");
                return Ok(true);
            }
            Ok(false) => {}
            Err(error) => tracing::warn!("{reason} boundary: finalize failed: {}", error.text()),
        }
        tracing::warn!(
            "{reason} boundary: finalize not confirmed, falling back to send() for pre-prompt text (chat={chat})"
        );
        let args = json!([self.state.chat_id, text]);
        let result = match self.chat::<Value>("send", args, json!({})).await {
            Ok(result) => self.read(result).await,
            Err(error) => Err(error),
        };
        match caught(result)? {
            Ok(result) if result.is_success() => return Ok(true),
            Ok(_) => {}
            Err(error) => tracing::warn!(
                "{reason} boundary: fallback send also failed: {}",
                error.text()
            ),
        }
        tracing::error!(
            "{reason} boundary: both finalize and fallback send failed (chat={chat}) — pre-prompt text may not have \
             been delivered"
        );
        Ok(false)
    }

    /// The person answered a question, so the chat shows again that somebody writes.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._eager_reopen_seed` of Hermes.
    async fn reopen_stream(&mut self) -> Result<()> {
        if !self.state.may_reopen() {
            return Ok(());
        }
        let is_open = self.open_stream().await?.unwrap_or_else(|error| {
            tracing::debug!(
                "Eager reopen seed raised, disabling native: {}",
                error.text()
            );
            false
        });
        if !is_open {
            self.state.leave_native();
            return Ok(());
        }
        self.state.native_stream_opened = true;
        self.state.native_last_pushed_len = 0;
        self.state.awaiting_reopen = false;
        self.state.reopen_seeded_eagerly = true;
        tracing::info!(
            "[latency] Eager re-seed after clarify answer (typing bubble reopened immediately, turn={})",
            text_of(&self.state.turn_id)
        );
        Ok(())
    }

    /// Tells the gateway one time that the last text comes now.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._notify_before_finalize` of Hermes.
    pub(super) async fn before_end(&mut self) -> Result<()> {
        if !self.state.before_finalize_notified {
            self.state.before_finalize_notified = true;
            if !self.state.on_before_finalize.is_null() {
                let this = Object::argument("self");
                let result =
                    self.wait_for::<Value>(&this, "_on_before_finalize", json!([]), json!({}));
                caught(result.await)?.ok();
            }
        }
        Ok(())
    }

    /// The answer is in the chat. `text` is what the person sees.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._mark_final_delivered` of Hermes.
    pub(super) async fn mark_delivered(&mut self, text: Option<&str>) -> Result<()> {
        self.state.final_response_sent = true;
        self.state.final_content_delivered = true;
        match text {
            Some(text) => self.record(text).await,
            None => Ok(()),
        }
    }

    /// An earlier edit already showed the answer. It counts as it was sent, which can be an older text.
    async fn mark_last_edit(&mut self) -> Result<()> {
        let state = &self.state;
        let shown = if state.last_sent_text.is_empty() {
            &state.accumulated
        } else {
            &state.last_sent_text
        };
        let shown = self.without_cursor(shown).to_owned();
        self.mark_delivered(Some(&shown)).await
    }

    /// Keeps what the person sees as the answer. The gateway compares it with the complete answer.
    pub(super) async fn record(&mut self, text: &str) -> Result<()> {
        let state = &self.state;
        // After a cut, `text` is only the last part.
        let is_part = state.turn_split_delivery && !state.stream_ledger.is_empty();
        let whole = if is_part {
            state.stream_ledger.clone()
        } else {
            text.to_owned()
        };
        self.state.delivered_final_text = Some(self.as_seen(&whole).await?);
        Ok(())
    }

    /// Whether the person sees this answer. `None` means that nobody knows, so the gateway trusts the other marks.
    async fn has_answer(&mut self, text: &str) -> Result<Option<bool>> {
        let answer = self.as_seen(text).await?;
        if answer.is_empty() {
            return Ok(None);
        }
        if let Some(shown) = self.state.delivered_final_text.clone() {
            return Ok(Some(strip(&shown) == answer || self.has_shown(text).await?));
        }
        if self.state.turn_split_delivery {
            return Ok(Some(false));
        }
        if self.state.already_sent && self.has_shown(text).await? {
            return Ok(Some(true));
        }
        Ok(if self.state.delivery_ambiguous {
            None
        } else {
            Some(false)
        })
    }

    async fn has_shown(&mut self, text: &str) -> Result<bool> {
        let live = self.visible().await?;
        Ok(self.is_shown_as(text, &[live]).await? || self.has_kept(text).await?)
    }

    /// The same without a draft, because a draft goes away.
    async fn has_sent(&mut self, text: &str) -> Result<bool> {
        if self.state.already_sent {
            self.has_shown(text).await
        } else {
            self.has_kept(text).await
        }
    }

    async fn has_kept(&mut self, text: &str) -> Result<bool> {
        let seen = [
            &self.state.delivered_commentary[..],
            &self.state.delivered_segments,
        ]
        .concat();
        self.is_shown_as(text, &seen).await
    }

    /// Whether one of the messages looks like this text.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._shown_as` of Hermes.
    pub(super) async fn is_shown_as(&mut self, text: &str, seen: &[String]) -> Result<bool> {
        let text = self.as_seen(text).await?;
        if !text.is_empty() {
            for shown in seen {
                if self.as_seen(shown).await? == text {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}
