//! What the agent puts into the queue.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{LiveText, Result, state::Ids};
use crate::gateway::{
    delivery::{filters::is_mark, values::is_true},
    rules::values::{Object, Record, Tuple, members},
};

/// The marks in the queue. Each is an object of its own, and some have more things behind them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    Done,
    NewSegment,
    Commentary,
    ToolProgress,
    FinalText,
    Flush,
    Boundary,
    ReopenSeed,
}

const MARKS: [(Mark, &str); 8] = [
    (Mark::Done, "gateway.stream_consumer:_DONE"),
    (Mark::NewSegment, "gateway.stream_consumer:_NEW_SEGMENT"),
    (Mark::Commentary, "gateway.stream_consumer:_COMMENTARY"),
    (Mark::ToolProgress, "gateway.stream_consumer:_TOOL_PROGRESS"),
    (Mark::FinalText, "gateway.stream_consumer:_FINAL_TEXT"),
    (Mark::Flush, "gateway.stream_consumer:_FLUSH"),
    (Mark::Boundary, "gateway.stream_consumer:_APPROVAL_BOUNDARY"),
    (Mark::ReopenSeed, "gateway.stream_consumer:_REOPEN_SEED"),
];

/// What one look into the queue found, and what became of it. It is `_Tick` of Hermes.
#[derive(Debug, Default, Deserialize, Serialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "these are the fields of Hermes"
)]
pub(super) struct Tick {
    /// The answer is complete.
    #[serde(rename = "got_done")]
    pub(super) is_done: bool,
    /// The agent uses a tool now, so the next text gets a new message.
    #[serde(rename = "got_segment_break")]
    pub(super) is_segment_end: bool,
    #[serde(rename = "got_flush")]
    pub(super) has_waiter: bool,
    /// Wakes the thread of the agent that waits for this text.
    #[serde(rename = "flush_event")]
    pub(super) waiter: Option<Object>,
    /// The person answered a question, so a new stream must open.
    #[serde(rename = "got_reopen_seed")]
    pub(super) has_reopen_seed: bool,
    /// A question for the person comes next. The thread that asks waits for the first of these.
    #[serde(rename = "approval_boundary")]
    pub(super) boundary: Option<Tuple<(Value, Value)>>,
    #[serde(rename = "commentary_text")]
    pub(super) commentary: Option<String>,
    /// The text of this tick is in the chat.
    #[serde(rename = "update_visible")]
    pub(super) is_shown: bool,
    /// It is the first message for an answer that was only a draft.
    #[serde(rename = "draft_final_fresh_send")]
    pub(super) ends_draft: bool,
}

impl Tick {
    /// Whether more text comes for this message.
    /// It is `gateway.stream_consumer:_Tick.is_interim` of Hermes.
    pub(super) fn is_interim(&self) -> bool {
        !self.is_done && !self.is_segment_end && self.commentary.is_none()
    }

    pub(super) fn as_python(&self) -> Record<&Self> {
        Record {
            class: "gateway.stream_consumer:_Tick".to_owned(),
            fields: self,
        }
    }
}

impl LiveText<'_> {
    fn mark(&self, item: &Value) -> Option<Mark> {
        item.get("$ref")?;
        let is = |(_, name): &&(Mark, &str)| self.call.need::<Value>(name).as_ref() == Some(item);
        MARKS.iter().find(is).map(|(mark, _)| *mark)
    }

    /// The next thing, or `None` when the queue is empty.
    async fn next_item(&mut self) -> Result<Option<Value>> {
        let queue = Object::argument("self._queue");
        match self
            .python(&queue, "get_nowait", json!([]), json!({}))
            .await
        {
            Ok(item) => Ok(Some(item)),
            Err(error) if error.class_name() == "Empty" => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Takes all that is in the queue up to the first thing that needs an action.
    pub(super) async fn drain(&mut self) -> Result<Tick> {
        if self.has_own("_drain_queue") {
            let this = Object::argument("self");
            let tick = self.python::<Record<Tick>>(&this, "_drain_queue", json!([]), json!({}));
            return Ok(tick.await?.fields);
        }
        self.take_queue().await
    }

    pub(super) async fn take_queue(&mut self) -> Result<Tick> {
        let mut tick = Tick::default();
        while let Some(item) = self.next_item().await? {
            match self.mark(&item) {
                Some(Mark::Done) => tick.is_done = true,
                Some(Mark::NewSegment) => tick.is_segment_end = true,
                Some(Mark::ReopenSeed) => tick.has_reopen_seed = true,
                _ => {
                    let parts = members(&item).map_or(&[][..], Vec::as_slice);
                    let part = |number: usize| parts.get(number).cloned().unwrap_or_default();
                    let text = || part(1).as_str().unwrap_or_default().to_owned();
                    match parts.first().and_then(|mark| self.mark(mark)) {
                        Some(Mark::FinalText) => {
                            self.take_final_text(&text()).await?;
                            continue;
                        }
                        Some(Mark::ToolProgress) => {
                            if self.state.use_native_streaming {
                                self.state.tool_progress_lines.push(text());
                                self.state.tool_progress_active = true;
                            }
                            continue;
                        }
                        Some(Mark::Boundary) => {
                            tick.boundary = Some(Tuple {
                                items: (part(1), part(2)),
                            });
                        }
                        Some(Mark::Commentary) => tick.commentary = Some(text()),
                        Some(Mark::Flush) => {
                            tick.is_segment_end = true;
                            tick.has_waiter = true;
                            tick.waiter = serde_json::from_value(part(1)).ok();
                        }
                        _ => {
                            self.add_without_thoughts(item.as_str().unwrap_or_default());
                            continue;
                        }
                    }
                }
            }
            break;
        }
        Ok(tick)
    }

    /// Wakes a thread of the agent that waits until its text is in the chat.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._signal_flush` of Hermes.
    pub(super) async fn wake(&mut self, waiter: Option<&Object>) {
        if let Some(waiter) = waiter {
            self.python::<Value>(waiter, "set", json!([]), json!({}))
                .await
                .ok();
        }
    }

    /// The same for all that are still in the queue.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._wake_flush_waiters` of Hermes.
    pub(super) async fn wake_all(&mut self) {
        while let Ok(Some(item)) = self.next_item().await {
            let parts = members(&item).map_or(&[][..], Vec::as_slice);
            if let [mark, waiter] = parts
                && self.mark(mark) == Some(Mark::Flush)
            {
                self.wake(serde_json::from_value(waiter.clone()).ok().as_ref())
                    .await;
            }
        }
    }

    /// The final answer came after a finished part of the text and the mark for "nothing to say". It is the same
    /// answer again, or a better form of it that must replace the finished message.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._adopt_recovered_reply` of Hermes.
    async fn take_repeated_answer(&mut self, text: &str) -> Result<bool> {
        if is_true(&self.state.message_id) || self.is_one_stream().await? {
            return Ok(false);
        }
        let Some(last) = self.state.last_segment.clone() else {
            return Ok(false);
        };
        let now = self.clean(&self.state.accumulated.clone()).await?;
        if !is_mark(&now) || is_mark(&self.clean(text).await?) {
            return Ok(false);
        }
        let (id, start, before, ids) = last.items;
        if ids.items.len() == 1 && self.as_seen(&before).await? == self.as_seen(text).await? {
            self.state.accumulated.clear();
            self.state.stream_ledger.clear();
            self.mark_delivered(Some(text)).await?;
            return Ok(true);
        }
        self.state.message_created_ts = start;
        self.state.last_sent_text = before;
        self.state.already_sent = true;
        self.state.segment_message_ids = Ids::from(vec![id.clone()]);
        self.state.preview_message_ids = ids.clone();
        self.state.superseded_reply_ids = ids;
        self.state
            .superseded_reply_ids
            .remove(std::slice::from_ref(&id));
        self.state.message_id = id;
        self.state.delivered_segments.pop();
        self.state.last_segment = None;
        text.clone_into(&mut self.state.accumulated);
        text.clone_into(&mut self.state.stream_ledger);
        Ok(true)
    }

    /// Takes the complete answer of the agent, which can have more than the live text.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._adopt_final_text` of Hermes.
    pub(super) async fn take_final_text(&mut self, text: &str) -> Result<()> {
        // The answer becomes a file.
        // It is `gateway.stream_consumer_ceiling:StreamCeilingMixin._ceiling_adopt_final` of Hermes.
        if self.state.ceiling_hit {
            self.state.handoff_final = Some(text.to_owned());
            return Ok(());
        }
        let state = &self.state;
        let has_text = !state.accumulated.is_empty() || !state.last_sent_text.is_empty();
        if !has_text && !is_true(&state.message_id) {
            return Ok(()); // there was no live text, so the gateway sends the answer
        }
        if self.take_repeated_answer(text).await? {
            return Ok(());
        }
        if self.state.turn_split_delivery {
            // The older messages stay, so only the new end counts.
            let ledger = &self.state.stream_ledger;
            let end = text.strip_prefix(ledger.as_str());
            if let Some(end) = end.filter(|end| !ledger.is_empty() && !end.is_empty()) {
                self.state.accumulated += end;
                text.clone_into(&mut self.state.stream_ledger);
            }
            return Ok(());
        }
        let clean = self.clean(text).await?;
        if !clean.is_empty() && clean != self.clean(&self.state.accumulated.clone()).await? {
            text.clone_into(&mut self.state.accumulated);
            text.clone_into(&mut self.state.stream_ledger);
        }
        Ok(())
    }
}
