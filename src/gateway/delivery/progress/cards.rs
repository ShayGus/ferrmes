//! The card of Slack that has all tools of a turn, each with its state. When Slack takes no card, a message with the
//! same text comes in its place and changes with each tool. In a chat that cannot have cards, or that the connector
//! refuses, nothing comes.

use serde_json::{Map, Value, json};

use super::{
    Result, caught, is_current, is_interrupted,
    objects::{shown, translated},
    sleep,
    values::{dictionary, is_true},
};
use crate::gateway::{
    delivery::{
        objects::said,
        python_text::{after_letters, len, rstrip},
        sent::Sent,
    },
    python::words,
    rules::{Call, Rule, live::Live, values::Dict},
};

/// So many tools fit on a card.
const MOST_TOOLS: usize = 8;

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._TaskCardState._compact",
        &[],
        |_call, value: Value, limit: usize| short(&value, limit)
    ),
    plain!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._TaskCardState.visible_tasks",
        &["tasks", "task_order"],
        |call| last_tools(
            &call.need("tasks")?,
            &call.need::<Vec<String>>("task_order")?
        )
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._TaskCardState.fallback_text",
        &["tasks", "task_order"],
        |call| async {
            let this = Live::argument(call, "self");
            let tools: Dict = call.need("tasks").unwrap_or_default();
            let order: Vec<String> = call.need("task_order").unwrap_or_default();
            text(&this, &last_tools(&tools, &order)).await
        }
    ),
    Rule::plain(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._TaskCardState._upsert",
        CARD,
        |call| {
            let mut card = Card::of(call)?;
            let id: String = call.get("call_id")?;
            card.start(&id, &call.get("title")?);
            let tool = card.tools.0.get(&id).cloned()?;
            Some(card.save(tool))
        },
    ),
    Rule::plain(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._TaskCardState.apply_event",
        CARD,
        |call| {
            let mut card = Card::of(call)?;
            let has_changed = card.take(&call.get("raw")?);
            Some(card.save(has_changed.into()))
        },
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._task_card_send_or_edit_fallback",
        &[],
        |call| async { show_text(call).await }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._task_card_publish",
        &[],
        |call| async { show(call).await }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._task_card_uncardable_destination",
        &[],
        |call, reason: Value| async {
            let turn = Live::argument(call, "self._ctx");
            no_card(&turn, &Live::argument(call, "st"), &shown(&reason)).await
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._task_card_drain",
        &[],
        |call| async {
            drain(
                &Live::argument(call, "self._ctx"),
                &Live::argument(call, "st"),
            )
            .await
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._send_native_task_card_progress",
        &[],
        |call| async {
            let adapter = Live::argument(call, "adapter");
            let work = watch(&adapter).await;
            stop(&adapter).await?;
            work
        }
    ),
];

const CARD: &[&str] = &["tasks", "task_order", "anonymous_seq"];

/// The tools by the number of their call, and their order.
struct Card {
    tools: Dict,
    order: Vec<String>,
    /// So many tools had no number.
    unknown: i64,
}

impl Card {
    fn of(call: &Call) -> Option<Self> {
        Some(Self {
            tools: call.need(CARD[0])?,
            order: call.need(CARD[1])?,
            unknown: call.need(CARD[2])?,
        })
    }

    fn save(self, answer: Value) -> crate::gateway::rules::Answer {
        crate::gateway::rules::Answer::from(answer)
            .changes("self.tasks", self.tools.0)
            .changes("self.task_order", self.order)
            .changes("self.anonymous_seq", self.unknown)
    }

    fn start(&mut self, id: &str, title: &Value) {
        let tool = json!({"id": id, "title": short(title, 120), "status": "in_progress"});
        if self.tools.0.insert(id.to_owned(), tool).is_none() {
            self.order.push(id.to_owned());
        }
    }

    /// Whether the event is about a tool.
    fn take(&mut self, event: &Value) -> bool {
        let Some(event) = dictionary(event) else {
            return false;
        };
        let is_start = match event.get("type").and_then(Value::as_str) {
            Some("tool.started") => true,
            Some("tool.completed") => false,
            _ => return false,
        };
        let mut id = said(event, "tool_call_id");
        if id.is_empty() {
            self.unknown += 1;
            id = format!("anonymous_{}", self.unknown);
        }
        let mut name = said(event, "tool_name");
        if name.is_empty() {
            name.push_str("tool");
        }
        if is_start {
            let preview = short(event.get("preview").unwrap_or(&Value::Null), 64);
            if !preview.is_empty() {
                name = format!("{name} - {preview}");
            }
            self.start(&id, &name.into());
            return true;
        }
        if !self.tools.0.contains_key(&id) {
            self.start(&id, &name.into());
        }
        let is_error = event.get("is_error").is_some_and(is_true);
        self.tools.0[&id]["status"] = if is_error { "error" } else { "complete" }.into();
        true
    }
}

fn short(value: &Value, most: usize) -> String {
    let text = if is_true(value) {
        shown(value)
    } else {
        String::new()
    };
    let text = words(&text).collect::<Vec<_>>().join(" ");
    if len(&text) <= most {
        return text;
    }
    let end = after_letters(&text, most.saturating_sub(3));
    rstrip(&text[..end]).to_owned() + "..."
}

fn last_tools(tools: &Dict, order: &[String]) -> Vec<Value> {
    let last = &order[order.len().saturating_sub(MOST_TOOLS)..];
    last.iter()
        .filter_map(|id| tools.0.get(id).cloned())
        .collect()
}

/// The card as a text.
async fn text(any: &Live<'_>, tools: &[Value]) -> Result<String> {
    let mut lines = vec![translated(any, "gateway.progress.task_card_title", json!({})).await?];
    let mut words = Map::new();
    for (state, key) in [
        ("in_progress", "task_status_running"),
        ("complete", "task_status_complete"),
        ("error", "task_status_error"),
    ] {
        let word = translated(any, &format!("gateway.progress.{key}"), json!({})).await?;
        words.insert(state.to_owned(), word.into());
    }
    for tool in tools {
        let state = &tool["status"];
        let state = state
            .as_str()
            .and_then(|state| words.get(state))
            .unwrap_or(state);
        let values = json!({"title": tool["title"], "status": state});
        lines.push(translated(any, "gateway.progress.task_line", values).await?);
    }
    // A card without tools has an empty line, as in Hermes.
    if tools.is_empty() {
        lines.push(String::new());
    }
    Ok(lines.join("\n"))
}

/// Shows the text of the card in one message that changes.
async fn show_text(call: &Call) -> Result<()> {
    let (this, turn) = (
        Live::argument(call, "self"),
        Live::argument(call, "self._ctx"),
    );
    let card = Live::argument(call, "st");
    let text: Value = card.call("fallback_text", ()).await?;
    if card.is_on("publication_suppressed").await? {
        return Ok(());
    }
    let message: Value = card.field("fallback_msg_id").await?;
    if is_true(&message) {
        let named = json!({
            "chat_id": turn.field::<Value>("source.chat_id").await?,
            "message_id": message,
            "content": text,
            "metadata": turn.child("_progress_metadata").await?,
        });
        let result: Value = card.call_named("adapter.edit_message", (), named).await?;
        let result = Sent::read(call, result).await?;
        if result.is_success() {
            return Ok(());
        }
        if result.is_refused() {
            tracing::warn!(
                "Task-card fallback edit DECLINED by the connector's egress guard; suppressing progress delivery for \
                 the rest of this turn (the destination is not approved)"
            );
            return card.set("publication_suppressed", true).await;
        }
    }
    let result: Value = this.call("_send_progress_text", (&card, text)).await?;
    let result = Sent::read(call, result).await?;
    if result.is_success() && is_true(result.message_id()) {
        card.set("fallback_msg_id", shown(result.message_id()))
            .await?;
    }
    Ok(())
}

async fn show(call: &Call) -> Result<()> {
    let (this, turn) = (
        Live::argument(call, "self"),
        Live::argument(call, "self._ctx"),
    );
    let card = Live::argument(call, "st");
    if !card.is_on("tasks").await? || card.is_on("publication_suppressed").await? {
        return Ok(());
    }
    let chat: Value = turn.field("source.chat_id").await?;
    let reply_to: Value = turn.field("_progress_reply_to").await?;
    let metadata = turn.child("_progress_metadata").await?;
    let place = json!({"reply_to": reply_to, "metadata": metadata});
    let adapter = card.part("adapter").await?;
    if let Some(can) = adapter
        .method("native_task_card_destination_supported")
        .await?
    {
        // Before the first message: after a time-out, nobody can say whether the chat could have a card.
        let can: Value = can.call_named("", [&chat], place.clone()).await?;
        if can == false {
            no_card(&turn, &card, "no thread anchor").await?;
            if card.is_on("publication_suppressed").await? {
                return Ok(());
            }
        }
    }
    if !card.is_on("native_failed").await? {
        let title = translated(&turn, "gateway.progress.task_card_title", json!({})).await?;
        let mut named = place;
        named["chat_id"] = chat;
        named["tasks"] = card.call("visible_tasks", ()).await?;
        named["title"] = title.into();
        named["fallback_text"] = card.call("fallback_text", ()).await?;
        let send = "send_native_task_card_progress";
        let result = Sent::read(call, adapter.call_named(send, (), named).await?).await?;
        if result.is_success() {
            return Ok(());
        }
        card.set("native_failed", true).await?;
        if result.is_refused() {
            // The same text in a message would go to the chat that the connector refuses.
            tracing::warn!(
                "Slack native task-card progress DECLINED by the connector's egress guard — suppressing the text \
                 fallback for the rest of this turn (the destination is not approved)"
            );
            return card.set("publication_suppressed", true).await;
        }
        let error = result.get("error");
        let known = this.other("gateway.run_turn_runner:_CARD_DESTINATION_REFUSALS");
        if known.says("__contains__", [error]).await? {
            no_card(&turn, &card, &shown(error)).await?;
            if card.is_on("publication_suppressed").await? {
                return Ok(());
            }
        } else {
            let error = result
                .fields
                .get("error")
                .map_or_else(|| "unknown error".to_owned(), shown);
            tracing::warn!(
                "Slack native task-card progress failed; falling back to an editable text update: {error}"
            );
        }
    }
    this.call("_task_card_send_or_edit_fallback", [card]).await
}

/// The chat cannot have a card. Then the text comes only when the person asked for the lines about tools.
async fn no_card(turn: &Live<'_>, card: &Live<'_>, reason: &str) -> Result<()> {
    if turn.is_on("tool_progress_enabled").await? {
        card.set("native_failed", true).await?;
        tracing::info!(
            "Slack native task cards are unsupported for this destination ({reason}); tool progress continues as an \
             editable text update"
        );
        return Ok(());
    }
    card.set("publication_suppressed", true).await?;
    tracing::info!(
        "Slack native task cards are unsupported for this destination ({reason}); tool progress stays off for this turn"
    );
    Ok(())
}

/// Takes all events from the queue. Returns whether the card is another one now.
async fn drain(turn: &Live<'_>, card: &Live<'_>) -> Result<bool> {
    let queue = turn.part("progress_queue").await?;
    let mut has_changed = false;
    loop {
        let work = async {
            let event: Value = queue.call("get_nowait", ()).await?;
            card.says("apply_event", [event]).await
        };
        let result: Result<bool> = work.await;
        match caught(result)? {
            Ok(is_new) => has_changed |= is_new,
            Err(error) => {
                if error.class_name() != "Empty" {
                    let error = error.text();
                    tracing::debug!("Slack native progress queue drain failed: {error}");
                }
                return Ok(has_changed);
            }
        }
    }
}

/// Shows each event on the card until the turn ends.
async fn watch(adapter: &Live<'_>) -> Result<()> {
    let (this, turn) = (adapter.given("self"), adapter.given("self._ctx"));
    let card = this.part_of("_TaskCardState", [adapter]).await?;
    let queue = turn.part("progress_queue").await?;
    let work = async {
        while is_current(&turn).await? {
            let event: Value = match queue.call("get_nowait", ()).await {
                Err(error) if error.class_name() == "Empty" => {
                    sleep(&turn, 0.1).await?;
                    continue;
                }
                event => event?,
            };
            if !is_interrupted(&turn).await? && card.says("apply_event", [event]).await? {
                this.call::<Value>("_task_card_publish", [&card]).await?;
            }
        }
        Result::<()>::Ok(())
    };
    match work.await {
        Err(error) if error.is_cancel() => {}
        result => return result,
    }
    if drain(&turn, &card).await? && is_current(&turn).await? && !is_interrupted(&turn).await? {
        this.call::<Value>("_task_card_publish", [&card]).await?;
    }
    Ok(())
}

/// Ends the card in Slack. An error here must not stop the answer.
async fn stop(adapter: &Live<'_>) -> Result<()> {
    let Some(stop) = adapter.child("stop_native_task_card_progress").await? else {
        return Ok(());
    };
    let turn = adapter.given("self._ctx");
    let work = async {
        let chat: Value = turn.field("source.chat_id").await?;
        let named = json!({
            "reply_to": turn.field::<Value>("_progress_reply_to").await?,
            "metadata": turn.child("_progress_metadata").await?,
        });
        stop.call_named::<Value>("", [chat], named).await
    };
    if let Err(error) = caught(work.await)? {
        tracing::debug!(
            "task-card stop failed during turn cleanup: {}",
            error.text()
        );
    }
    Ok(())
}
