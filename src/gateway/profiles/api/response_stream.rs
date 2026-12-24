//! `/v1/responses` as events: the client sees the thoughts, the tools and the text of the agent while it works.

use std::{mem, time::Duration};

use serde::Serialize;
use serde_json::{Map, Value, json};
use tokio::time::{Instant, sleep_until};

use super::{
    completion_stream::{TOOL_ENDS, TOOL_STARTS, end_of},
    content::answer_tokens,
    database::without_tuples,
    events::{Events, Exact, Named, PAUSE, Part, Parts},
    identity::{Kind, Seen, item_id, with_ids},
    results::{
        Change, capped_tools, change, chat, fields, items, message_item, short_items, status,
        without_secrets, without_sounds,
    },
    turn::turn_start,
};
use crate::gateway::{
    profiles::http::{Halt, ask, finish, is_a, log_error, or_python, part_of, text_of},
    python::{is_true, json_dumps, str_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, Tuple},
    },
    text::WireText,
};

/// A client draws the whole answer again for each piece, so small pieces go out together.
const BATCH: Duration = Duration::from_millis(50);
/// The most signs of the answer of a tool in a saved chat.
pub(super) const MOST_IN_TOOL: &str = "_history_tool_output_max_chars";
/// What the agent calls with a text between two tools.
pub(super) const COMMENT: &str = "comment";
const CANCELLED: &str = "asyncio.exceptions:CancelledError";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[Rule::flow(
    "gateway.platforms.api_server_openai_routes:OpenAICompatRoutesMixin._write_sse_responses",
    &[PAUSE, MOST_IN_TOOL],
    |call| Box::pin(async move { finish(write(&call).await) }),
)
.with_end()];

fn cancelled() -> HermesError {
    HermesError::new(CANCELLED, "")
}

async fn write(call: &Call) -> Result<Answer, Halt> {
    let get = |name| or_python(call.get::<Value>(name));
    let turn = Turn::of(call)?;
    let id = turn.id.clone();
    let [session, key] = [get("session_id")?, get("gateway_session_key")?];
    let events = tokio::select! {
        events = Events::open(call, &session, &key, true) => events?,
        () = call.cancelled() => return Err(cancelled().into()),
    };
    let mut stream = tokio::select! {
        stream = Stream::new(call, &events, turn) => stream?,
        () = call.cancelled() => return Err(cancelled().into()),
    };
    let end = tokio::select! {
        end = stream.talk() => end,
        () = call.cancelled() => {
            // The agent comes first, because a second cancel ends this work.
            let named = json!({"reap_source": "api_server_sse_cancelled", "await_cancel": false});
            abandon(call, "SSE task cancelled", named).await?;
            stream.save_unfinished().await?;
            tracing::info!("SSE task cancelled; persisted incomplete snapshot for {id}");
            return Err(cancelled().into());
        }
    };
    if let Err(error) = end {
        stream.save_unfinished().await?;
        if error.is(CANCELLED) {
            return Err(error.into());
        }
        if is_a(call, &error, Object::name("builtins:OSError")).await {
            abandon(call, "SSE client disconnected", json!({})).await?;
            tracing::info!("SSE client disconnected; interrupted agent task {id}");
        } else {
            let kind = error.class_name();
            tracing::error!("Agent crashed mid-stream for {id}: {kind}");
            if stream.send_crash(&error).await.is_err() {
                tracing::debug!("the client of {id} is gone");
            }
        }
    }
    Ok(json!(events.response()).into())
}

/// Stops the agent, because nobody waits for its answer.
async fn abandon(call: &Call, reason: &str, named: Value) -> Result<(), HermesError> {
    let stop = Object::name("gateway.platforms.api_server:_abandon_agent_task");
    let [agent, task] = ["agent_ref", "agent_task"].map(Object::argument);
    call.python::<Value>(&stop, "", json!([agent, task, reason]), named)
        .await?;
    Ok(())
}

/// The request.
struct Turn {
    id: String,
    model: Value,
    created: Value,
    /// The chat before this turn.
    before: Vec<Value>,
    message: Value,
    /// The client can ask for the answer again later.
    is_saved: bool,
    /// The name and the check sum of a request that never runs two times.
    key: Option<(String, String)>,
    /// The turn is over, and the client gets its saved end.
    is_replay: bool,
    most_in_tool: i64,
}

impl Turn {
    fn of(call: &Call) -> Result<Self, Halt> {
        let get = |name| or_python(call.get::<Value>(name).and_then(without_tuples));
        let is = |name| or_python(call.get::<bool>(name));
        let Value::Array(before) = get("conversation_history")? else {
            return Err(Halt::ForPython);
        };
        let key: Option<Tuple<(String, String)>> = or_python(call.get("durable_key"))?;
        Ok(Self {
            id: or_python(call.get("response_id"))?,
            model: get("model")?,
            created: get("created_at")?,
            before,
            message: get("user_message")?,
            is_saved: is("store")?,
            key: key.map(|key| key.items),
            is_replay: is("terminal_replay")?,
            most_in_tool: or_python(call.need(MOST_IN_TOOL))?,
        })
    }

    /// The chat with the message of this turn.
    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream._history_with_user` of Hermes.
    fn chat(&self) -> Vec<Value> {
        let mut chat = self.before.clone();
        chat.push(json!({"role": "user", "content": self.message}));
        without_sounds(chat)
    }
}

/// A call of a tool that has no result yet.
struct OpenTool {
    call_id: String,
    name: Value,
    wishes: String,
    item: String,
    place: i64,
}

/// What the model thinks now.
struct Thoughts {
    item: String,
    place: i64,
    text: String,
}

struct Stream<'a> {
    call: &'a Call,
    events: &'a Events<'a>,
    turn: Turn,
    /// It saves the answer in Python, with the lock of the database. Rust saves in there.
    saver: Live<'a>,
    /// Text that waits for more text, and the time when it goes out.
    batch: Option<(WireText, Instant)>,
    text: WireText,
    tools: Vec<OpenTool>,
    thoughts: Option<Thoughts>,
    /// The items of the answer until now.
    items: Vec<Value>,
    place: i64,
    /// The tools until now. A tool without a name gets this number.
    calls: u32,
    seen: Seen,
    message: String,
    /// The place of the message, when the client knows of it.
    message_place: Option<i64>,
    /// The number of the next event.
    number: u64,
    /// For a request with a name: the items that the client knows, and all events for the next time.
    published: Vec<String>,
    frames: Vec<(String, Value)>,
    /// The client missed an item that another client got, so it gets only the end.
    is_quiet: bool,
    /// The whole answer.
    answer: String,
    /// A plugin wrote another answer.
    other_answer: String,
    error: Option<String>,
    usage: Value,
    result: Value,
}

impl<'a> Stream<'a> {
    async fn new(call: &'a Call, events: &'a Events<'a>, turn: Turn) -> Result<Self, HermesError> {
        const GIVEN: [&str; 11] = [
            "response_id",
            "model",
            "created_at",
            "conversation_history",
            "user_message",
            "instructions",
            "conversation",
            "store",
            "session_id",
            "durable_key",
            "terminal_replay",
        ];
        let named = GIVEN.map(|name| (name.to_owned(), json!(Object::argument(name))));
        let class = "gateway.platforms.api_server_openai_routes:_ResponsesStream";
        let args = json!([Object::argument("self"), events.response()]);
        let saver = Live::name(call, class)
            .make_named("", args, Map::from_iter(named).into())
            .await?;
        let wrong = || HermesError::new("builtins:TypeError", "there is no store");
        let mut stream = Self {
            call,
            events,
            turn,
            saver: saver.ok_or_else(wrong)?,
            batch: None,
            text: WireText::default(),
            tools: Vec::new(),
            thoughts: None,
            items: Vec::new(),
            place: 0,
            calls: 0,
            seen: Seen::new(),
            message: String::new(),
            message_place: None,
            number: 0,
            published: Vec::new(),
            frames: Vec::new(),
            is_quiet: false,
            answer: String::new(),
            other_answer: String::new(),
            error: None,
            usage: json!({"input_tokens": 0, "output_tokens": 0, "total_tokens": 0}),
            result: Value::Null,
        };
        stream.message = stream.new_id("message", None, false);
        Ok(stream)
    }

    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream._item_id` of Hermes.
    fn new_id(&mut self, kind: &str, call_id: Option<&str>, is_comment: bool) -> String {
        let items = (kind.to_owned(), call_id.map(str::to_owned), is_comment);
        // Each kind that this file uses has an id.
        item_id(&self.turn.id, &mut self.seen, Kind { items }).unwrap_or_default()
    }

    /// The place of a new item. All clients of one request get the same places.
    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream._output_index` of Hermes.
    async fn next_place(&mut self, item: &str) -> Result<i64, HermesError> {
        let place = match &self.turn.key {
            Some((key, _)) => {
                let find = part_of(&self.saver, "response_store.output_index");
                let args = json!([find, key, item]);
                self.saver.call("response_store.off_loop", args).await?
            }
            None => self.place,
        };
        self.place = self.place.max(place + 1);
        Ok(place)
    }

    /// Whether the client can use this event. It must know each item before the next one.
    fn is_in_order(&mut self, event: &str, data: &Map<String, Value>) -> bool {
        let Some(place) = data.get("output_index").filter(|_| self.turn.key.is_some()) else {
            return true;
        };
        if self.is_quiet {
            return false;
        }
        let place = place.as_u64().and_then(|place| usize::try_from(place).ok());
        let item = data.get("item").and_then(|item| item.get("id"));
        let item = data.get("item_id").or(item).and_then(Value::as_str);
        let is_right = if event == "response.output_item.added" {
            let is_next = place == Some(self.published.len());
            if is_next {
                self.published.extend(item.map(str::to_owned));
            }
            is_next
        } else {
            let known = place.and_then(|place| self.published.get(place));
            known.is_some_and(|known| item.is_none_or(|item| item == known))
        };
        self.is_quiet = !is_right;
        is_right
    }

    async fn send(&mut self, event: &str, data: Value) -> Result<(), HermesError> {
        self.send_with(event, data, None).await
    }

    /// Sends an event with its name and its number. A new piece of text goes out as it came.
    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream.write_event` of Hermes.
    async fn send_with(
        &mut self,
        event: &str,
        data: Value,
        piece: Option<&WireText>,
    ) -> Result<(), HermesError> {
        #[derive(Serialize)]
        struct Event<'a> {
            r#type: &'a str,
            #[serde(flatten)]
            data: &'a Map<String, Value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            delta: Option<Exact<'a>>,
            #[serde(skip_serializing_if = "Option::is_none")]
            logprobs: Option<[(); 0]>,
            sequence_number: u64,
        }
        let data = fields(data);
        if !self.is_in_order(event, &data) {
            return Ok(());
        }
        let sent = Event {
            r#type: event,
            data: &data,
            delta: piece.map(Exact),
            logprobs: piece.map(|_| []),
            sequence_number: self.number,
        };
        self.number += 1;
        if self.turn.key.is_some() {
            let kept = Event {
                delta: None,
                logprobs: None,
                ..sent
            };
            let mut kept = serde_json::to_value(kept).unwrap_or_default();
            if let Some(piece) = piece {
                kept["delta"] = piece.readable().into();
                kept["logprobs"] = json!([]);
            }
            self.frames.push((event.to_owned(), kept));
        }
        self.events.send(event, &sent).await
    }

    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream.envelope` of Hermes.
    fn envelope(&self, status: &str) -> Map<String, Value> {
        fields(json!({
            "id": self.turn.id, "object": "response", "status": status, "created_at": self.turn.created,
            "model": self.turn.model,
        }))
    }

    /// The whole answer at the end of the turn.
    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream.terminal_envelope` of Hermes.
    fn last_envelope(&self, status: &str, items: Vec<Value>, error: Option<&str>) -> Value {
        let mut envelope = self.envelope(status);
        envelope.insert("output".to_owned(), items.into());
        if let Some(error) = error {
            let error = if self.turn.key.is_some() {
                json!({"code": "agent_error", "message": error})
            } else {
                json!({"message": error, "type": "server_error"})
            };
            envelope.insert("error".to_owned(), error);
        }
        envelope.insert("usage".to_owned(), answer_tokens(&self.usage));
        envelope.into()
    }

    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream.persist_snapshot` of Hermes.
    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream._persist_snapshot` of Hermes.
    async fn save(&self, envelope: &Value, chat: Vec<Value>) -> Result<(), HermesError> {
        if !self.turn.is_saved {
            return Ok(());
        }
        let named = json!({"history": Plain(chat.into())});
        let args = json!([Plain(envelope.clone())]);
        self.saver.call_named("persist_snapshot", args, named).await
    }

    /// Saves what is there when the client went away, so that it can continue the chat later.
    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream.persist_incomplete_if_needed` of Hermes.
    async fn save_unfinished(&self) -> Result<(), HermesError> {
        if !self.turn.is_saved || self.saver.field("terminal_snapshot_persisted").await? {
            return Ok(());
        }
        let mut items = self.items.clone();
        let mut chat = self.turn.chat();
        let text = self.text.readable();
        let text = if text.is_empty() { &self.answer } else { text };
        if !text.is_empty() {
            items.push(message_item(text).into());
            chat.push(json!({"role": "assistant", "content": text}));
        }
        self.save(&self.last_envelope("incomplete", items, None), chat)
            .await
    }

    async fn talk(&mut self) -> Result<(), HermesError> {
        let mut envelope = self.envelope("in_progress");
        envelope.insert("output".to_owned(), json!([]));
        let envelope = Value::from(envelope);
        if !self.turn.is_replay {
            // The client can ask for the answer as soon as it knows the id.
            self.save(&envelope, self.turn.chat()).await?;
        }
        let created = json!({"response": envelope});
        self.send("response.created", created).await?;
        self.read_all().await?;
        self.collect().await?;
        self.close_message().await?;
        match self.error.clone() {
            Some(error) if self.turn.key.is_none() || !is_true(&self.result) => {
                self.send_failed(&error).await
            }
            _ => self.send_completed().await,
        }
    }

    /// Sends all parts of the agent until its end.
    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream._batch_flush_after` of Hermes.
    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream.cancel_batch_timer` of Hermes.
    async fn read_all(&mut self) -> Result<(), HermesError> {
        let queue = ["stream_q", "agent_task"].map(|name| Live::argument(self.call, name));
        let wrong = || HermesError::new("builtins:TypeError", "the pause is no number");
        let mut parts = Parts::new(self.call, self.events, queue).ok_or_else(wrong)?;
        loop {
            let part = {
                // A part must not get lost, so the wait for it goes on while the batch goes out.
                let mut next = std::pin::pin!(parts.next());
                loop {
                    let end = self.batch.as_ref().map(|(_, end)| *end);
                    tokio::select! {
                        part = &mut next => break part?,
                        () = sleep_until(end.unwrap_or_else(Instant::now)), if end.is_some() => {
                            self.send_batch().await?;
                        }
                    }
                }
            };
            match part {
                None => return self.send_batch().await,
                Some(_) if self.turn.is_replay => {}
                Some(Part::Text(text)) => {
                    let new = || (WireText::default(), Instant::now() + BATCH);
                    let (batch, _) = self.batch.get_or_insert_with(new);
                    batch.push(&text).map_err(|error| no_json(&error))?;
                }
                Some(Part::Named(name, value)) if name == COMMENT => {
                    if let Some(comment) = value.comment() {
                        self.send_batch().await?;
                        self.send_comment(&comment).await?;
                    }
                }
                Some(Part::Named(name, value)) => {
                    self.send_batch().await?;
                    self.dispatch(&name, &value).await?;
                }
            }
        }
    }

    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream.dispatch` of Hermes.
    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream.emit_status` of Hermes.
    async fn dispatch(&mut self, name: &str, given: &Named) -> Result<(), HermesError> {
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        match name {
            TOOL_STARTS => {
                let [id, name, wishes] = given.arguments()?;
                let wishes = Some(wishes).filter(is_true).unwrap_or_else(|| json!({}));
                self.start_tool(id.as_str(), name, wishes).await
            }
            TOOL_ENDS => {
                let [id, _, _, result] = given.arguments()?;
                self.end_tool(&text(&id), &result).await
            }
            "__tool_started__" => {
                let tool = given.value()?;
                let get = |name| tool.get(name).cloned();
                let id = get("tool_call_id").unwrap_or_default();
                let name = get("name").unwrap_or_else(|| "".into());
                let wishes = get("arguments").unwrap_or_else(|| json!({}));
                self.start_tool(id.as_str(), name, wishes).await
            }
            "__tool_completed__" => {
                let tool = given.value()?;
                let id = tool.get("tool_call_id").map_or_default(text);
                let result = tool.get("result").cloned();
                self.end_tool(&id, &result.unwrap_or_else(|| "".into()))
                    .await
            }
            "__commentary__" => {
                let comment = given.value()?.get("text").map_or_default(text);
                self.send_comment(&comment).await
            }
            "__reasoning__" => self.think(&text(&given.value()?)).await,
            "__status__" => {
                // It is no part of the answer, so it has no number.
                self.events.send("hermes.status", &given.value()?).await
            }
            _ => Ok(()),
        }
    }

    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream.flush_batch` of Hermes.
    async fn send_batch(&mut self) -> Result<(), HermesError> {
        match self.batch.take() {
            Some((text, _)) => self.send_text(&text).await,
            None => Ok(()),
        }
    }

    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream._open_message_item` of Hermes.
    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream.emit_text_delta` of Hermes.
    async fn send_text(&mut self, text: &WireText) -> Result<(), HermesError> {
        self.close_thoughts().await?;
        let place = if let Some(place) = self.message_place {
            place
        } else {
            let id = self.message.clone();
            let place = self.next_place(&id).await?;
            self.message_place = Some(place);
            let item = json!({
                "id": id, "type": "message", "status": "in_progress", "role": "assistant", "content": [],
            });
            let added = json!({"output_index": place, "item": item});
            self.send("response.output_item.added", added).await?;
            place
        };
        self.text.push(text).map_err(|error| no_json(&error))?;
        let data = json!({"item_id": self.message, "output_index": place, "content_index": 0});
        self.send_with("response.output_text.delta", data, Some(text))
            .await
    }

    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream.emit_reasoning_delta` of Hermes.
    async fn think(&mut self, text: &str) -> Result<(), HermesError> {
        if self.thoughts.is_none() {
            let id = self.new_id("reasoning", None, false);
            let place = self.next_place(&id).await?;
            let item =
                json!({"id": id, "type": "reasoning", "status": "in_progress", "summary": []});
            self.thoughts = Some(Thoughts {
                item: id.clone(),
                place,
                text: String::new(),
            });
            let added = json!({"output_index": place, "item": item});
            self.send("response.output_item.added", added).await?;
            let part = json!({
                "item_id": id, "output_index": place, "summary_index": 0,
                "part": {"type": "summary_text", "text": ""},
            });
            self.send("response.reasoning_summary_part.added", part)
                .await?;
        }
        let Some(thoughts) = &mut self.thoughts else {
            return Ok(());
        };
        thoughts.text += text;
        let delta = json!({
            "item_id": thoughts.item, "output_index": thoughts.place, "summary_index": 0, "delta": text,
        });
        self.send("response.reasoning_summary_text.delta", delta)
            .await
    }

    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream.close_reasoning_item` of Hermes.
    async fn close_thoughts(&mut self) -> Result<(), HermesError> {
        let Some(Thoughts { item, place, text }) = self.thoughts.take() else {
            return Ok(());
        };
        let done =
            json!({"item_id": item, "output_index": place, "summary_index": 0, "text": text});
        self.send("response.reasoning_summary_text.done", done)
            .await?;
        let part = json!({"type": "summary_text", "text": text});
        let done =
            json!({"item_id": item, "output_index": place, "summary_index": 0, "part": part});
        self.send("response.reasoning_summary_part.done", done)
            .await?;
        let item =
            json!({"id": item, "type": "reasoning", "status": "completed", "summary": [part]});
        self.items.push(item.clone());
        let done = json!({"output_index": place, "item": item});
        self.send("response.output_item.done", done).await
    }

    /// A text between two tools is its own item, so that the last message has only the answer.
    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream.emit_commentary` of Hermes.
    async fn send_comment(&mut self, text: &str) -> Result<(), HermesError> {
        self.close_thoughts().await?;
        let id = self.new_id("message", None, true);
        let mut item = fields(json!({"id": id, "status": "completed", "phase": "commentary"}));
        item.extend(message_item(text));
        let place = self.next_place(&id).await?;
        let mut kept = fields(json!({"phase": "commentary"}));
        kept.extend(message_item(text));
        self.items.push(kept.into());
        self.send_whole(place, &item.into()).await
    }

    /// An item that is complete at its start.
    async fn send_whole(&mut self, place: i64, item: &Value) -> Result<(), HermesError> {
        for event in ["response.output_item.added", "response.output_item.done"] {
            self.send(event, json!({"output_index": place, "item": item}))
                .await?;
        }
        Ok(())
    }

    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream.emit_tool_started` of Hermes.
    async fn start_tool(
        &mut self,
        id: Option<&str>,
        name: Value,
        wishes: Value,
    ) -> Result<(), HermesError> {
        self.close_thoughts().await?;
        self.calls += 1;
        let new = || {
            let answer: String = self.turn.id.chars().skip(5).collect();
            format!("call_{answer}_{}", self.calls)
        };
        let call_id = id.filter(|id| !id.is_empty());
        let call_id = call_id.map_or_else(new, str::to_owned);
        let wishes = match wishes {
            wishes @ Value::Object(_) => json_dumps(&wishes).map_err(|error| no_json(&error))?,
            other => str_of(&other),
        };
        let item = self.new_id("function_call", Some(&call_id), false);
        let place = self.next_place(&item).await?;
        self.items.push(json!({
            "type": "function_call", "name": name, "arguments": wishes, "call_id": call_id,
        }));
        let shown = json!({
            "id": item, "type": "function_call", "status": "in_progress", "name": name, "call_id": call_id,
            "arguments": wishes,
        });
        self.tools.push(OpenTool {
            call_id,
            name,
            wishes,
            item,
            place,
        });
        let added = json!({"output_index": place, "item": shown});
        self.send("response.output_item.added", added).await
    }

    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream.emit_tool_completed` of Hermes.
    async fn end_tool(&mut self, id: &str, result: &Value) -> Result<(), HermesError> {
        let place = self.tools.iter().position(|tool| tool.call_id == id);
        // The client does not know a tool that never started.
        let Some(tool) = place.map(|place| self.tools.remove(place)) else {
            return Ok(());
        };
        let OpenTool { call_id, name, .. } = &tool;
        let item = json!({
            "id": tool.item, "type": "function_call", "status": "completed", "name": name, "call_id": call_id,
            "arguments": tool.wishes,
        });
        let done = json!({"output_index": tool.place, "item": item});
        self.send("response.output_item.done", done).await?;
        let text = match result {
            Value::String(text) => text.clone(),
            other => json_dumps(other).map_err(|error| no_json(&error))?,
        };
        let output = json!([{"type": "input_text", "text": text}]);
        let id = self.new_id("function_call_output", Some(call_id), false);
        let item = json!({
            "id": id, "type": "function_call_output", "call_id": call_id, "output": output, "status": "completed",
        });
        let place = self.next_place(&id).await?;
        self.items.push(json!({
            "type": "function_call_output", "call_id": call_id, "output": output,
        }));
        self.send_whole(place, &item).await
    }

    /// Waits for the end of the agent. Some models send the whole text only then.
    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream.collect_result` of Hermes.
    async fn collect(&mut self) -> Result<(), HermesError> {
        let call = self.call;
        let task = Live::argument(call, "agent_task");
        let (result, usage) = match end_of(call, &task).await? {
            Ok(end) => end,
            Err(error) => {
                let form = "Error running agent for streaming responses: %s";
                log_error(call, (form, &error), &error).await?;
                let text = text_of(call, &error).await;
                let text = text.into();
                self.error = Some(without_secrets(call, &text, None).await?);
                return Ok(());
            }
        };
        if is_true(&usage) {
            self.usage = usage;
        }
        let answer = result.get("final_response").and_then(Value::as_str);
        let answer = answer.unwrap_or_default().to_owned();
        if self.turn.is_replay {
            // The saved end has all changes in it already.
            self.answer = if answer.is_empty() {
                let nothing = || "(No response generated)".into();
                let error = result.get("error").cloned().unwrap_or_else(nothing);
                without_secrets(call, &error, None).await?
            } else {
                answer
            };
            self.text = WireText::from(self.answer.clone());
            self.result = result;
            return Ok(());
        }
        if !self.text.readable().is_empty() {
            match change(&result) {
                Change::Nothing => {}
                Change::More(text) => {
                    let text = WireText::from(text.to_owned());
                    self.send_text(&text).await?;
                }
                Change::Other(_) => self.other_answer.clone_from(&answer),
            }
        } else if !answer.is_empty() {
            self.send_text(&WireText::from(answer.clone())).await?;
        }
        self.answer = answer;
        if let Some(error) = result.get("error").filter(|error| is_true(error))
            && self.answer.is_empty()
        {
            self.error = Some(without_secrets(call, error, None).await?);
        }
        self.result = result;
        Ok(())
    }

    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream.close_message_item` of Hermes.
    async fn close_message(&mut self) -> Result<(), HermesError> {
        self.close_thoughts().await?;
        let texts = [&self.other_answer, self.text.readable()];
        if let Some(text) = texts.into_iter().find(|text| !text.is_empty()) {
            text.clone_into(&mut self.answer);
        }
        let Some(place) = self.message_place else {
            return Ok(());
        };
        let done = json!({
            "item_id": self.message, "output_index": place, "content_index": 0, "text": self.answer, "logprobs": [],
        });
        self.send("response.output_text.done", done).await?;
        let item = json!({
            "id": self.message, "type": "message", "status": "completed", "role": "assistant",
            "content": [{"type": "output_text", "text": self.answer}],
        });
        let done = json!({"output_index": place, "item": item});
        self.send("response.output_item.done", done).await
    }

    /// The items for the last event. A client that reads only this event sees the answer too.
    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream._final_items` of Hermes.
    fn last_items(&self) -> Vec<Value> {
        let mut items = short_items(self.items.clone());
        let error = self.error.as_deref().unwrap_or_default();
        let text = if self.answer.is_empty() {
            error
        } else {
            &self.answer
        };
        items.push(message_item(text).into());
        items
    }

    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream.emit_failed` of Hermes.
    async fn send_failed(&mut self, error: &str) -> Result<(), HermesError> {
        let envelope = self.last_envelope("failed", self.last_items(), Some(error));
        let mut chat = self.turn.chat();
        let text = if self.answer.is_empty() {
            error
        } else {
            &self.answer
        };
        chat.push(json!({"role": "assistant", "content": text}));
        self.save(&envelope, chat).await?;
        self.send("response.failed", json!({"response": envelope}))
            .await
    }

    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream.emit_completed` of Hermes.
    async fn send_completed(&mut self) -> Result<(), HermesError> {
        let call = self.call;
        let result = mem::take(&mut self.result);
        let Turn {
            before, message, ..
        } = &self.turn;
        let whole = json!(Plain(result.clone()));
        let start = turn_start(call, &result, &whole, message, before).await?;
        let mut status = status(&result).to_owned();
        let mut output = self.last_items();
        if let Some((key, _)) = &self.turn.key {
            let wrong = || HermesError::new("builtins:KeyError", "an item has no id");
            let items = items(call, &result, start).await?;
            let items = with_ids(items, &self.turn.id).ok_or_else(wrong)?;
            let sort = part_of(&self.saver, "response_store.order_output");
            let items: Vec<_> = items.into_iter().map(Plain).collect();
            let args = json!([sort, key, items]);
            let sorted: Value = self.saver.call("response_store.off_loop", args).await?;
            if let Some(Value::Array(sorted)) = without_tuples(sorted) {
                output = sorted;
            }
        }
        let error = if status == "failed" {
            let error = result.get("error").filter(|error| is_true(error));
            let nothing = || "The admitted turn failed.".into();
            let error = error.cloned().unwrap_or_else(nothing);
            Some(without_secrets(call, &error, None).await?)
        } else {
            None
        };
        let mut envelope = self.last_envelope(&status, output, error.as_deref());
        let answer = self.answer.clone().into();
        let chat = chat(before, message, &result, start, &answer);
        let chat = capped_tools(chat, self.turn.most_in_tool);
        // The agent can continue in another chat after it made this one shorter.
        let session = result.get("session_id").and_then(Value::as_str);
        let session = session.filter(|id| !id.is_empty());
        let record = self.record(&status, &envelope).await?;
        let commit = part_of(&self.saver, "_commit_terminal");
        let args = json!([
            commit,
            Plain(envelope.clone()),
            Plain(chat.into()),
            session,
            record.map(Plain)
        ]);
        let stored: Value = self.saver.call("response_store.off_loop", args).await?;
        if self.turn.key.is_some() {
            // Another client of this request can have saved its end before.
            let stored = without_tuples(stored).unwrap_or_default();
            if let Some(first) = stored.get("response").filter(|first| !first.is_null()) {
                envelope = first.clone();
            }
            status = envelope["status"].as_str().unwrap_or_default().to_owned();
        }
        let event = format!("response.{status}");
        self.send(&event, json!({"response": envelope})).await
    }

    /// What the same request gets the next time. Only the client that saw the turn has all of its events.
    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream._commit_terminal` of Hermes.
    async fn record(&self, status: &str, envelope: &Value) -> Result<Option<Value>, HermesError> {
        let Some((_, sum)) = self.turn.key.as_ref().filter(|_| !self.turn.is_replay) else {
            return Ok(None);
        };
        let headers = self.events.response().child("headers").await?;
        let headers: Value = ask(self.call, "builtins:dict", json!([headers])).await?;
        let mut headers = fields(headers);
        headers.retain(|name, _| name.starts_with("X-Hermes-"));
        let event = format!("response.{status}");
        let last = json!({"type": event, "response": envelope, "sequence_number": self.number});
        let mut events = self.frames.clone();
        events.push((event, last));
        Ok(Some(json!({
            "fingerprint": sum, "response": envelope, "headers": headers, "events": events,
        })))
    }

    /// `gateway.platforms.api_server_openai_routes:_ResponsesStream.emit_crash` of Hermes.
    async fn send_crash(&mut self, error: &HermesError) -> Result<(), HermesError> {
        let text = text_of(self.call, error).await.into();
        let error = without_secrets(self.call, &text, Some(500)).await?;
        let envelope = self.last_envelope("failed", self.items.clone(), Some(&error));
        self.send("response.failed", json!({"response": envelope}))
            .await
    }
}

fn no_json(error: &serde_json::Error) -> HermesError {
    HermesError::new("builtins:TypeError", error.to_string())
}
