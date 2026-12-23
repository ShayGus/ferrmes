//! A very long answer goes out as one file. It is `gateway/stream_consumer_ceiling.py` of Hermes.
//!
//! Telegram and Discord stop a bot that sends hundreds of messages. So their adapters have a limit for the messages of
//! one answer. When an answer needs more, no new message opens. At the end, the whole answer goes out as a file, and
//! only after that the messages of this answer go away. When the file fails, the rest goes out as messages.

use serde_json::{Value, json};

use super::{LiveText, NO_EDIT, Result, Sent, queue::Tick, text_of, transport::cancel};
use crate::gateway::{
    delivery::{
        python_text::{after_letters, len, strip},
        values::is_true,
    },
    rules::values::{Object, Tuple},
};

/// How the file of an answer ended.
#[derive(Clone, Copy, Debug)]
pub(super) struct FileEnd {
    /// The turn has nothing more to do.
    is_complete: bool,
    /// The chat shows the rest as a message.
    is_shown: bool,
}

impl LiveText<'_> {
    /// The most messages for one answer. `None` means that there is no limit, or that a file is not possible.
    /// It is `gateway.stream_consumer_ceiling:StreamCeilingMixin._reply_cap` of Hermes.
    async fn most_messages(&mut self) -> Result<Option<usize>> {
        if self.state.handoff_failed {
            return Ok(None);
        }
        let most = self
            .adapter_field("MAX_SPLIT_MESSAGES")
            .await?
            .and_then(|most| most.as_u64());
        let Some(most) = most
            .and_then(|most| usize::try_from(most).ok())
            .filter(|most| *most > 1)
        else {
            return Ok(None);
        };
        let can_send = self.can_call_class("send_reply_document").await?
            // The one of the base class only says that it cannot send files.
            || self.has_own_method("send_document").await?;
        Ok(can_send.then_some(most))
    }

    /// The messages of this answer so far.
    /// It is `gateway.stream_consumer_ceiling:StreamCeilingMixin._ceiling_opened` of Hermes.
    fn opened(&self) -> usize {
        self.state
            .ceiling_ids
            .as_ref()
            .map_or(0, |ids| ids.items.len())
            + self.state.ceiling_unknown
    }

    /// Counts a message without a number.
    /// It is `gateway.stream_consumer_ceiling:StreamCeilingMixin._ceiling_note_unknown` of Hermes.
    pub(super) fn count_unknown(&mut self) {
        if self.state.ceiling_ids.is_some() {
            self.state.ceiling_unknown += 1;
        }
    }

    /// Counts the messages of a send or an edit.
    /// It is `gateway.stream_consumer_ceiling:StreamCeilingMixin._ceiling_observe` of Hermes.
    pub(super) fn count_messages(&mut self, result: &Sent) {
        let Some(known) = self
            .state
            .ceiling_ids
            .as_mut()
            .filter(|_| result.is_success())
        else {
            return;
        };
        let mut has_id = false;
        for id in result.all_ids().filter(|id| is_true(id) && **id != NO_EDIT) {
            known.add(text_of(id).into());
            has_id = true;
        }
        if !has_id {
            self.state.ceiling_unknown += 1;
        }
    }

    /// How many messages the adapter makes from one part. Its marks for bold text and links can make it too long.
    /// It is `gateway.stream_consumer_ceiling:StreamCeilingMixin._ceiling_msgs` of Hermes.
    async fn messages_of_part(&mut self, part: &str) -> Result<usize> {
        if self.can_call_class("reply_message_count").await? {
            let args = json!([part, self.state.metadata]);
            let count: usize = self.adapter("reply_message_count", args, json!({})).await?;
            return Ok(count.max(1));
        }
        let limit = self
            .adapter_field("MAX_MESSAGE_LENGTH")
            .await?
            .and_then(|limit| limit.as_i64());
        let Some(limit) = limit.filter(|limit| *limit > 0 && self.state.safe_limit <= *limit)
        else {
            return Ok(1); // a long message with rich text is one message
        };
        if !super::is_callable(self.adapter_field("format_message").await?.as_ref()) {
            return Ok(1);
        }
        let text: String = self
            .adapter("format_message", json!([part]), json!({}))
            .await?;
        let size = self.measure.size(&text);
        if size <= limit {
            return Ok(1);
        }
        let room = limit - 200;
        // Python rounds up here, also for a limit below 200.
        let count = (-size).checked_div_euclid(room).unwrap_or(-1);
        Ok(usize::try_from(-count).unwrap_or_default())
    }

    /// How many messages a text needs.
    /// It is `gateway.stream_consumer_ceiling:StreamCeilingMixin._ceiling_need` of Hermes.
    async fn messages_of(&mut self, text: &str) -> Result<usize> {
        let mut count = 0;
        if !text.is_empty() {
            for part in self.cut_for_app(text).await? {
                count += self.messages_of_part(&part).await?;
            }
        }
        Ok(count)
    }

    /// Opens no message any more for this answer. `is_final` means that the answer is complete.
    /// It is `gateway.stream_consumer_ceiling:StreamCeilingMixin._begin_handoff` of Hermes.
    fn begin_file(&mut self, most: usize, is_final: bool) {
        tracing::warn!("Reply needs more than {most} messages: it will be sent as a file");
        let has_message = self.has_message();
        let state = &mut self.state;
        state.ceiling_hit = true;
        state.handoff_due = is_final;
        // A hidden secret changes the text, and then no place in the ledger fits. -1 stands for that.
        let before = state.stream_ledger.strip_suffix(state.accumulated.as_str());
        state.handoff_consumed =
            before.map_or(-1, |before| i64::try_from(len(before)).unwrap_or(-1));
        let (id, shown) = (
            state.message_id.take(),
            std::mem::take(&mut state.last_sent_text),
        );
        state.handoff_live = Some(Tuple {
            items: if has_message {
                (id, shown)
            } else {
                (Value::Null, String::new())
            },
        });
        state.accumulated.clear();
    }

    /// Before the last edit: `true` when the answer goes out as a file.
    /// It is `gateway.stream_consumer_ceiling:StreamCeilingMixin._ceiling_final_cut` of Hermes.
    pub(super) async fn is_end_too_long(&mut self) -> Result<bool> {
        let most = self.most_messages().await?;
        let is_hit = self.state.ceiling_hit;
        let Some(most) =
            most.filter(|_| !is_hit && !self.state.accumulated.is_empty() && !self.is_too_long())
        else {
            return Ok(is_hit);
        };
        let new = self
            .messages_of_part(&self.state.accumulated.clone())
            .await?;
        let old = usize::from(!self.state.message_id.is_null());
        if self.opened() + new <= most + old {
            return Ok(false);
        }
        self.begin_file(most, true);
        Ok(true)
    }

    /// Before a message ends with `head`: `true` when the answer goes out as a file.
    /// It is `gateway.stream_consumer_ceiling:StreamCeilingMixin._ceiling_seal_cut` of Hermes.
    pub(super) async fn is_cut_too_long(
        &mut self,
        head: &str,
        rest: &str,
        is_final: bool,
    ) -> Result<bool> {
        let most = self.most_messages().await?;
        let is_hit = self.state.ceiling_hit;
        let Some(most) = most.filter(|_| !is_hit) else {
            return Ok(is_hit);
        };
        // The live message takes the first part.
        let more = self.messages_of_part(head).await?;
        let after = if is_final {
            self.messages_of(rest.trim_start_matches('\n')).await?
        } else {
            1
        };
        if self.opened() + more + after <= most + 1 {
            return Ok(false);
        }
        self.begin_file(most, is_final);
        Ok(true)
    }

    /// Before a first message that is too long. `None` means that the text goes out as messages. Another value says
    /// whether the turn is complete.
    /// It is `gateway.stream_consumer_ceiling:StreamCeilingMixin._ceiling_split_first_send` of Hermes.
    pub(super) async fn is_start_too_long(&mut self, tick: &mut Tick) -> Result<Option<bool>> {
        let Some(most) = self.most_messages().await? else {
            return Ok(None);
        };
        let new = self.messages_of(&self.state.accumulated.clone()).await?;
        if self.opened() + new <= most {
            return Ok(None);
        }
        self.begin_file(most, tick.is_done);
        if tick.is_done && !self.finish_file(tick).await? {
            self.end_turn(tick).await?;
        }
        Ok(Some(tick.is_done))
    }

    /// Sends the text as a file. After that, it deletes the messages of this answer.
    /// It is `gateway.stream_consumer_ceiling:StreamCeilingMixin._deliver_reply_file` of Hermes.
    async fn send_file(&mut self, text: &str) -> Result<bool> {
        if strip(text).is_empty() {
            return Ok(false);
        }
        // An agent can write the same answer again after a tool. Then only the live messages go away.
        let is_known = self
            .is_shown_as(text, &self.state.delivered_segments.clone())
            .await?;
        let ids: Vec<String> = if is_known {
            Vec::new()
        } else {
            let send = Object::need("gateway.stream_consumer_ceiling:send_reply_as_file");
            let adapter = Object::argument("self.adapter");
            let metadata = Some(self.state.metadata.clone())
                .filter(is_true)
                .unwrap_or_else(|| json!({}));
            let named = json!({"reply_to": self.state.initial_reply_to_id, "metadata": metadata});
            let args = json!([adapter, self.state.chat_id, text]);
            match self
                .wait_for::<Option<Vec<String>>>(&send, "", args, named)
                .await?
            {
                Some(ids) => ids,
                None => return Ok(false),
            }
        };
        let known = self.state.ceiling_ids.clone().unwrap_or_default().items;
        let is_old = |id: &Value| !ids.iter().any(|new| id == new);
        let mut old: Vec<Value> = known.into_iter().filter(is_old).collect();
        old.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
        self.delete(&old, &Value::Null, "Long reply", false).await?;
        let (files, count) = (ids.len(), old.len());
        tracing::info!(
            "Long reply delivered as {files} file(s); removed up to {count} earlier message(s)"
        );
        self.state.preview_message_ids.remove(&old);
        self.state.accumulated.clear();
        self.state.message_id = Value::Null;
        self.state.last_sent_text.clear();
        self.state.already_sent = true;
        self.mark_delivered(None).await?;
        let shown = self.as_seen(text).await?;
        self.state.delivered_final_text = Some(shown.clone());
        if !is_known {
            self.state.delivered_segments.push(shown);
        }
        Ok(true)
    }

    /// The answer is complete, so its file goes out now. The result says whether the turn is complete. A cancel waits
    /// for the end of the file, because half an answer is worse.
    /// It is `gateway.stream_consumer_ceiling:StreamCeilingMixin._handoff_at_final` of Hermes.
    async fn finish_file(&mut self, tick: &mut Tick) -> Result<bool> {
        self.is_shielded = true;
        let result = self.send_file_or_rest(tick).await;
        self.is_shielded = false;
        let is_complete = result?;
        self.file = Some(FileEnd {
            is_complete,
            is_shown: tick.is_shown,
        });
        if self.call.is_cancelled() {
            Err(cancel())
        } else {
            Ok(is_complete)
        }
    }

    /// It is `gateway.stream_consumer_ceiling:StreamCeilingMixin._run_handoff` of Hermes.
    async fn send_file_or_rest(&mut self, tick: &mut Tick) -> Result<bool> {
        self.before_end().await?;
        let text = self.state.handoff_final.clone();
        let text = text.unwrap_or_else(|| self.state.stream_ledger.clone());
        let clean = self.clean(&text).await?;
        Ok(self.send_file(&clean).await? || self.send_rest_of_file(text, tick, true).await?)
    }

    /// The file failed. The live message comes back, and the rest goes out as messages.
    /// It is `gateway.stream_consumer_ceiling:StreamCeilingMixin._resume_as_messages` of Hermes.
    async fn send_rest_of_file(
        &mut self,
        text: String,
        tick: &mut Tick,
        is_final: bool,
    ) -> Result<bool> {
        tracing::warn!("Long reply file failed; delivering the rest as messages");
        self.state.ceiling_hit = false;
        self.state.handoff_failed = true;
        let ledger = &self.state.stream_ledger;
        let before = usize::try_from(self.state.handoff_consumed).ok();
        let before = before.map(|count| &ledger[..after_letters(ledger, count)]);
        let (rest, live) = match before.and_then(|before| text.strip_prefix(before)) {
            Some(rest) => (rest, self.state.handoff_live.clone()),
            None => (text.as_str(), None),
        };
        rest.trim_start_matches('\n')
            .clone_into(&mut self.state.accumulated);
        self.state.stream_ledger.clone_from(&text);
        (self.state.message_id, self.state.last_sent_text) =
            live.map_or_else(Default::default, |live| live.items);
        self.end_full_messages(true, false).await?;
        if self.is_first_too_long() && Box::pin(self.split_first(tick)).await? {
            return Ok(true);
        }
        if self.state.accumulated.is_empty() {
            if is_final {
                self.mark_delivered(Some(&text)).await?;
            }
            return Ok(is_final);
        }
        let rest = self.state.accumulated.clone();
        tick.is_shown = self
            .show_and_stop_clock(&rest, true, is_final, false)
            .await?;
        Ok(false)
    }

    /// A tool or a comment comes next, so the text before it is complete.
    /// It is `gateway.stream_consumer_ceiling:StreamCeilingMixin._ceiling_segment_end` of Hermes.
    pub(super) async fn end_part_as_file(&mut self, tick: &mut Tick) -> Result<()> {
        if self.state.ceiling_hit {
            let text = self.state.stream_ledger.clone();
            let clean = self.clean(&text).await?;
            if !self.send_file(&clean).await? {
                self.send_rest_of_file(text, tick, false).await?;
            }
        }
        Ok(())
    }

    /// The end of the turn. `true` means that the turn is complete.
    /// It is `gateway.stream_consumer_ceiling:StreamCeilingMixin._ceiling_finish` of Hermes.
    pub(super) async fn end_as_file(&mut self, tick: &mut Tick) -> Result<bool> {
        Ok(self.state.ceiling_hit && self.finish_file(tick).await?)
    }

    /// The gateway does not wait any more. `true` means that nothing is left to do.
    /// It is `gateway.stream_consumer_ceiling:StreamCeilingMixin._ceiling_cancelled` of Hermes.
    pub(super) async fn is_cancel_done(&mut self) -> Result<bool> {
        let end = if let Some(end) = self.file {
            end
        } else {
            let Some(most) = self.most_messages().await? else {
                return Ok(false);
            };
            if !self.state.ceiling_hit {
                if self.state.accumulated.is_empty() || !is_true(&self.state.message_id) {
                    return Ok(false);
                }
                let new = self
                    .messages_of_part(&self.state.accumulated.clone())
                    .await?;
                if self.opened() + new <= most + 1 {
                    return Ok(false);
                }
            }
            // The complete answer can still be in the queue.
            let mut tick = self.drain().await?;
            if !tick.is_done && !self.state.handoff_due && self.state.handoff_final.is_none() {
                return Ok(true); // the gateway sends the answer itself
            }
            if !self.state.ceiling_hit {
                self.begin_file(most, true);
            }
            FileEnd {
                is_complete: self.send_file_or_rest(&mut tick).await?,
                is_shown: tick.is_shown,
            }
        };
        if !end.is_complete && end.is_shown {
            self.mark_delivered(Some(&self.state.accumulated.clone()))
                .await?;
        }
        Ok(true)
    }

    /// Edits do not work any more, and the rest needs too many messages. So the whole answer goes out as a file.
    /// It is `gateway.stream_consumer_ceiling:StreamCeilingMixin._ceiling_fallback_file` of Hermes.
    pub(super) async fn sent_as_file(&mut self, text: &str, messages: usize) -> Result<bool> {
        let Some(most) = self.most_messages().await? else {
            return Ok(false);
        };
        if self.opened() + messages <= most {
            return Ok(false);
        }
        let whole = if self.state.turn_split_delivery && !self.state.stream_ledger.is_empty() {
            self.state.stream_ledger.clone()
        } else {
            text.to_owned()
        };
        let clean = self.clean(&whole).await?;
        if !self.send_file(&clean).await? {
            return Ok(false);
        }
        self.state.fallback_final_send = false;
        self.state.fallback_prefix.clear();
        Ok(true)
    }
}
