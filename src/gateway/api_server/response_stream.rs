//! A response as a stream of events, in the order of the Responses API.
//!
//! Ported from `_ResponsesStream` in `gateway/platforms/api_server_openai_routes.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use std::time::Duration;

use ferrmes_channels::ascii_json;
use ferrmes_tools::json_fmt::json_loads;
use ferrmes_types::Json;
use serde_json::{Map, Value, json};
use tokio::{
    sync::mpsc,
    time::{Instant, timeout_at},
};
use tracing::{error, info};

use super::{
    Api, LOG,
    reply::{Events, Gone, first_characters},
    request::field,
    response_store::{ItemIds, is_settled},
    responses::{Asked, capped, message_item, status_of, usage_of},
    runs::BETWEEN_SIGNS,
    turns::{ApiRefusal, ApiResult, Seen},
};
use crate::gateway::{
    is_python_truthy,
    session::{Observed, ToolCall},
    text::strip,
};

/// How long small parts of the answer wait for more, so that a program does not draw each one.
const BETWEEN_TEXTS: Duration = Duration::from_millis(50);
/// The most characters of an error that broke the stream.
const LONGEST_ERROR: usize = 500;

/// Why a stream has no usual end.
enum Broken {
    Gone,
    Problem(String),
}

impl From<Gone> for Broken {
    fn from(_: Gone) -> Self {
        Self::Gone
    }
}

/// A call that has no result yet.
struct OpenCall {
    call: String,
    name: String,
    arguments: String,
    item: String,
    place: u64,
}

/// What the model thinks now.
struct Thoughts {
    item: Value,
    place: u64,
    text: String,
}

struct ResponseStream<'s> {
    api: &'s Api,
    asked: Asked,
    /// The names of the chat, which the record of the request keeps.
    headers: Value,
    events: &'s Events,
    /// The answer as the stream gave it. `None`: nothing yet.
    streamed: Option<String>,
    answer: String,
    error: Option<String>,
    usage: Map<String, Value>,
    calls: Vec<OpenCall>,
    /// The parts of the response so far.
    items: Vec<Value>,
    next_place: u64,
    call_count: u64,
    event_count: u64,
    ids: ItemIds,
    /// The ids of the parts that the caller knows, in their order.
    published: Vec<String>,
    /// The caller missed a part, so it gets only the whole response at the end.
    is_behind: bool,
    message: String,
    message_place: Option<u64>,
    thoughts: Option<Thoughts>,
    /// The file has the end of the response.
    is_saved: bool,
    recorded: Vec<Value>,
    waiting: Option<String>,
    waits_until: Option<Instant>,
}

impl Api {
    /// Writes the steps of a turn and its end (`_write_sse_responses`).
    pub(super) async fn stream_response(
        &self,
        asked: Asked,
        headers: Value,
        seen: mpsc::UnboundedReceiver<Seen>,
        events: &Events,
    ) {
        let mut stream = ResponseStream::new(self, asked, headers, events);
        let Err(broken) = stream.write(seen).await else {
            return;
        };
        // A later request can go on from what is there.
        stream.save_incomplete().await;
        let id = &stream.asked.id;
        match broken {
            Broken::Gone => {
                info!(target: LOG, "SSE client disconnected; interrupted agent task {id}");
            }
            Broken::Problem(problem) => {
                error!(target: LOG, "Agent crashed mid-stream for {id}: {problem}");
                let problem = self.redact(&problem);
                let items = stream.items.clone();
                let problem = first_characters(&problem, LONGEST_ERROR);
                let response = stream.whole("failed", items, Some(problem));
                // Nothing is left to do for a caller that is gone too.
                drop(
                    stream
                        .tell("response.failed", json!({"response": response}))
                        .await,
                );
            }
        }
    }
}

/// Makes long arguments and results of tools shorter, because the caller has them already (`_trim_tool_items`).
fn trim(items: &mut [Value]) {
    const LONGEST_ARGUMENT: usize = 500;
    const LONGEST_RESULT: usize = 1000;
    for item in items {
        if item["type"] == "function_call" {
            let arguments = item["arguments"].as_str().map(json_loads);
            let Some(Ok(Value::Object(mut arguments))) = arguments else {
                continue;
            };
            for name in ["content", "query", "pattern", "old_string", "new_string"] {
                let length = arguments.get(name).and_then(Value::as_str);
                let length = length.map_or(0, |text| text.chars().count());
                if length > LONGEST_ARGUMENT {
                    let note = format!("[{length} chars — truncated for response.completed]");
                    arguments.insert(name.to_owned(), note.into());
                }
            }
            item["arguments"] = ascii_json(&arguments.into()).into();
        } else if item["type"] == "function_call_output"
            && let Some(text) = item["output"][0]["text"].as_str()
            && let Some(text) = capped(text, LONGEST_RESULT, LONGEST_ARGUMENT)
        {
            item["output"][0]["text"] = text.into();
        }
    }
}

impl<'s> ResponseStream<'s> {
    fn new(api: &'s Api, asked: Asked, headers: Value, events: &'s Events) -> Self {
        let mut ids = ItemIds::default();
        let message = ids.next(&asked.id, "message", None, false);
        Self {
            api,
            asked,
            headers,
            events,
            streamed: None,
            answer: String::new(),
            error: None,
            usage: Map::new(),
            calls: Vec::new(),
            items: Vec::new(),
            next_place: 0,
            call_count: 0,
            event_count: 0,
            ids,
            published: Vec::new(),
            is_behind: false,
            message,
            message_place: None,
            thoughts: None,
            is_saved: false,
            recorded: Vec::new(),
            waiting: None,
            waits_until: None,
        }
    }

    async fn write(&mut self, mut seen: mpsc::UnboundedReceiver<Seen>) -> Result<(), Broken> {
        self.begin().await?;
        let mut next_sign = Instant::now() + BETWEEN_SIGNS;
        let end = loop {
            let until = self
                .waits_until
                .map_or(next_sign, |until| until.min(next_sign));
            let Ok(seen) = timeout_at(until, seen.recv()).await else {
                if self
                    .waits_until
                    .is_some_and(|until| until <= Instant::now())
                {
                    self.flush_late().await;
                } else {
                    self.events.keep_alive().await?;
                    next_sign = Instant::now() + BETWEEN_SIGNS;
                }
                continue;
            };
            next_sign = Instant::now() + BETWEEN_SIGNS;
            match seen {
                Some(Seen::Step(step)) => self.step(step).await?,
                Some(Seen::End(end)) => break end,
                // The task broke.
                None => break Err(ApiRefusal::because(ApiRefusal::UNKNOWN)),
            }
        };
        self.flush_late().await;
        self.take_end(&end).await?;
        self.close_message().await?;
        match (end, self.error.take()) {
            (Ok(turn), problem) if problem.is_none() || self.asked.key.is_some() => {
                self.error = problem;
                self.complete(&turn).await
            }
            (_, problem) => self.fail(&problem.unwrap_or_default()).await,
        }
    }

    /// Writes an event with its number. `data` gets its type at the start.
    async fn tell(&mut self, name: &str, data: Value) -> Result<(), Broken> {
        let mut event = json!({"type": name});
        if let (Some(event), Value::Object(data)) = (event.as_object_mut(), data) {
            event.extend(data);
        }
        if self.asked.key.is_some()
            && let Some(place) = event["output_index"].as_u64()
        {
            if self.is_behind {
                return Ok(());
            }
            let place = usize::try_from(place).unwrap_or(usize::MAX);
            let of_item = event["item"]["id"].as_str();
            let id = event["item_id"].as_str().or(of_item);
            let is_next = if name == "response.output_item.added" {
                let is_next = place == self.published.len();
                if is_next {
                    self.published.push(id.unwrap_or_default().to_owned());
                }
                is_next
            } else {
                let known = self.published.get(place);
                known.is_some_and(|known| id.is_none_or(|id| id == known))
            };
            if !is_next {
                self.is_behind = true;
                return Ok(());
            }
        }
        event["sequence_number"] = self.event_count.into();
        self.event_count += 1;
        if self.asked.key.is_some() {
            self.recorded.push(json!([name, event]));
        }
        Ok(self.events.event(name, &event).await?)
    }

    async fn place_of(&mut self, item: &str) -> Result<u64, Broken> {
        let place = match &self.asked.key {
            None => self.next_place,
            Some(key) => {
                let (key, item) = (key.name.clone(), item.to_owned());
                let place = self.api.unit(move |file| file.output_index(&key, &item));
                place.await.map_err(Broken::Problem)?
            }
        };
        self.next_place = self.next_place.max(place + 1);
        Ok(place)
    }

    fn id_of(&mut self, kind: &str, call: Option<&str>, is_commentary: bool) -> String {
        self.ids.next(&self.asked.id, kind, call, is_commentary)
    }

    /// The whole response as it is now (`terminal_envelope`).
    fn whole(&self, status: &str, output: Vec<Value>, problem: Option<&str>) -> Value {
        let mut response = self.asked.envelope(status);
        response["output"] = output.into();
        if let Some(problem) = problem {
            response["error"] = if self.asked.key.is_some() {
                json!({"code": "agent_error", "message": problem})
            } else {
                json!({"message": problem, "type": "server_error"})
            };
        }
        response["usage"] = usage_of(&self.usage);
        response
    }

    /// Saves the response unless another caller saved its end before (`_persist_snapshot`).
    async fn save(&mut self, response: &Value, history: Vec<Value>) -> Result<(), String> {
        if !self.asked.is_saved {
            return Ok(());
        }
        let snapshot = self.asked.snapshot(response, &history, None);
        let key = self.asked.key.as_ref().map(|key| key.name.clone());
        self.api
            .unit(move |file| {
                if let Some(key) = key
                    && file.has_answer(&key)?
                {
                    return Ok(());
                }
                file.save(&snapshot)
            })
            .await?;
        self.is_saved = response["status"] != "in_progress";
        Ok(())
    }

    /// Saves what the caller got so far (`persist_incomplete_if_needed`).
    async fn save_incomplete(&mut self) {
        if self.is_saved {
            return;
        }
        let text = self.streamed.take().filter(|text| !text.is_empty());
        let text = text.unwrap_or_else(|| self.answer.clone());
        let mut items = self.items.clone();
        let mut history = self.asked.with_question();
        if !text.is_empty() {
            items.push(message_item(&text));
            history.push(json!({"role": "assistant", "content": text}));
        }
        let response = self.whole("incomplete", items, None);
        if let Err(problem) = self.save(&response, history).await {
            error!(target: LOG, "An incomplete response was not saved: {problem}");
        }
    }

    async fn begin(&mut self) -> Result<(), Broken> {
        let mut response = self.asked.envelope("in_progress");
        response["output"] = json!([]);
        if !self.asked.is_replay {
            // A program that reads the response at once finds it.
            let history = self.asked.with_question();
            self.save(&response, history)
                .await
                .map_err(Broken::Problem)?;
        }
        self.tell("response.created", json!({"response": response}))
            .await
    }

    async fn step(&mut self, step: Observed) -> Result<(), Broken> {
        if self.asked.is_replay {
            return Ok(());
        }
        if let Observed::Text(text) = step {
            self.waiting.get_or_insert_default().push_str(&text);
            self.waits_until
                .get_or_insert_with(|| Instant::now() + BETWEEN_TEXTS);
            return Ok(());
        }
        match step {
            Observed::Thoughts(text) if !text.is_empty() => {
                self.flush().await?;
                self.think(&text).await
            }
            Observed::Status { kind, text } => {
                self.flush().await?;
                Ok(self.api.write_status(kind, &text, self.events).await?)
            }
            Observed::Comment {
                text,
                already_streamed: false,
            } if !strip(&text).is_empty() => {
                self.flush().await?;
                self.comment(&text).await
            }
            Observed::ToolStarted { call, .. } => {
                self.flush().await?;
                self.start_call(&call).await
            }
            Observed::ToolEnded { call, result, .. } => {
                self.flush().await?;
                self.end_call(&call.id, &result).await
            }
            _ => Ok(()),
        }
    }

    /// Writes the text that waits.
    async fn flush(&mut self) -> Result<(), Broken> {
        self.waits_until = None;
        match self.waiting.take() {
            Some(text) => self.say(&text).await,
            None => Ok(()),
        }
    }

    /// The same when the text waited long enough. In Hermes a timer of its own does this, so a caller that is gone ends
    /// the stream only at the next event, and the numbers of a turn that ends meanwhile are not lost.
    async fn flush_late(&mut self) {
        self.flush().await.ok();
    }

    /// `emit_text_delta`
    async fn say(&mut self, text: &str) -> Result<(), Broken> {
        self.close_thoughts().await?;
        let id = self.message.clone();
        let place = if let Some(place) = self.message_place {
            place
        } else {
            let place = self.place_of(&id).await?;
            self.message_place = Some(place);
            self.tell(
                "response.output_item.added",
                json!({
                    "output_index": place,
                    "item": {
                        "id": id, "type": "message", "status": "in_progress", "role": "assistant", "content": [],
                    },
                }),
            )
            .await?;
            place
        };
        self.streamed.get_or_insert_default().push_str(text);
        let delta = json!({
            "item_id": id, "output_index": place, "content_index": 0, "delta": text, "logprobs": [],
        });
        self.tell("response.output_text.delta", delta).await
    }

    /// `emit_reasoning_delta`
    async fn think(&mut self, text: &str) -> Result<(), Broken> {
        let mut thoughts = if let Some(thoughts) = self.thoughts.take() {
            thoughts
        } else {
            let id = self.id_of("reasoning", None, false);
            let item = json!({
                "id": id, "type": "reasoning", "status": "in_progress", "summary": [],
            });
            let place = self.place_of(&id).await?;
            let added = json!({"output_index": place, "item": item});
            self.tell("response.output_item.added", added).await?;
            let part = json!({
                "item_id": id, "output_index": place, "summary_index": 0, "part": {"type": "summary_text", "text": ""},
            });
            self.tell("response.reasoning_summary_part.added", part)
                .await?;
            Thoughts {
                item,
                place,
                text: String::new(),
            }
        };
        thoughts.text.push_str(text);
        let delta = json!({
            "item_id": thoughts.item["id"], "output_index": thoughts.place, "summary_index": 0, "delta": text,
        });
        self.thoughts = Some(thoughts);
        self.tell("response.reasoning_summary_text.delta", delta)
            .await
    }

    /// `close_reasoning_item`
    async fn close_thoughts(&mut self) -> Result<(), Broken> {
        let Some(Thoughts {
            mut item,
            place,
            text,
        }) = self.thoughts.take()
        else {
            return Ok(());
        };
        let part = json!({"type": "summary_text", "text": text});
        item["status"] = "completed".into();
        item["summary"] = json!([part]);
        let id = &item["id"];
        let done = json!({"item_id": id, "output_index": place, "summary_index": 0, "text": text});
        self.tell("response.reasoning_summary_text.done", done)
            .await?;
        let done = json!({"item_id": id, "output_index": place, "summary_index": 0, "part": part});
        self.tell("response.reasoning_summary_part.done", done)
            .await?;
        self.items.push(item.clone());
        let done = json!({"output_index": place, "item": item});
        self.tell("response.output_item.done", done).await
    }

    /// Writes a part that is whole at once.
    async fn add_whole(&mut self, place: u64, item: &Value) -> Result<(), Broken> {
        for name in ["response.output_item.added", "response.output_item.done"] {
            self.tell(name, json!({"output_index": place, "item": item}))
                .await?;
        }
        Ok(())
    }

    /// A text of the model beside its calls. It is no part of the answer.
    async fn comment(&mut self, text: &str) -> Result<(), Broken> {
        self.close_thoughts().await?;
        let id = self.id_of("message", None, true);
        let content = json!([{"type": "output_text", "text": text}]);
        let item = json!({
            "id": id, "status": "completed", "phase": "commentary", "type": "message", "role": "assistant",
            "content": content,
        });
        let place = self.place_of(&id).await?;
        self.items.push(json!({
            "phase": "commentary", "type": "message", "role": "assistant", "content": content,
        }));
        self.add_whole(place, &item).await
    }

    async fn start_call(&mut self, started: &ToolCall) -> Result<(), Broken> {
        self.close_thoughts().await?;
        self.call_count += 1;
        let call = if started.id.is_empty() {
            format!("call_{}_{}", &self.asked.id[5..], self.call_count)
        } else {
            started.id.clone()
        };
        let arguments = match &started.exact_args {
            Some(exact) => Json::from(&**exact).as_str().to_owned(),
            None => ascii_json(&Value::Object((*started.args).clone())),
        };
        let name = started.tool.clone();
        let id = self.id_of("function_call", Some(&call), false);
        let place = self.place_of(&id).await?;
        let item = json!({
            "id": id, "type": "function_call", "status": "in_progress", "name": name, "call_id": call,
            "arguments": arguments,
        });
        self.items.push(json!({
            "type": "function_call", "name": name, "arguments": arguments, "call_id": call,
        }));
        self.calls.push(OpenCall {
            call,
            name,
            arguments,
            item: id,
            place,
        });
        let added = json!({"output_index": place, "item": item});
        self.tell("response.output_item.added", added).await
    }

    /// The result of a call. One without a begin would be new to the caller.
    async fn end_call(&mut self, id: &str, result: &str) -> Result<(), Broken> {
        let open = self.calls.iter().position(|open| open.call == id);
        let Some(open) = open.filter(|_| !id.is_empty()) else {
            return Ok(());
        };
        let open = self.calls.remove(open);
        let item = json!({
            "id": open.item, "type": "function_call", "status": "completed", "name": open.name, "call_id": open.call,
            "arguments": open.arguments,
        });
        let done = json!({"output_index": open.place, "item": item});
        self.tell("response.output_item.done", done).await?;
        let output = json!([{"type": "input_text", "text": result}]);
        let id = self.id_of("function_call_output", Some(id), false);
        let item = json!({
            "id": id, "type": "function_call_output", "call_id": open.call, "output": output, "status": "completed",
        });
        let place = self.place_of(&id).await?;
        self.items.push(json!({
            "type": "function_call_output", "call_id": open.call, "output": output,
        }));
        self.add_whole(place, &item).await
    }

    /// `collect_result`
    async fn take_end(&mut self, end: &Result<ApiResult, ApiRefusal>) -> Result<(), Broken> {
        let turn = match end {
            Ok(turn) => turn,
            Err(refusal) => {
                let problem = refusal.log_message();
                error!(target: LOG, "Error running agent for streaming responses: {problem}");
                self.error = Some(self.api.redact(&refusal.to_string()));
                return Ok(());
            }
        };
        self.usage.clone_from(&turn.usage);
        if self.asked.is_replay {
            self.answer = self.api.answer_or_error(&turn.result);
            self.streamed = Some(self.answer.clone());
            return Ok(());
        }
        let answer = turn.response();
        if !answer.is_empty() {
            // Some turns have a text that no step brought.
            if self.streamed.is_none() {
                self.say(answer).await?;
            }
            answer.clone_into(&mut self.answer);
        } else if is_python_truthy(field(&turn.result, "error")) {
            self.error = Some(self.api.error_of(&turn.result));
        }
        Ok(())
    }

    async fn close_message(&mut self) -> Result<(), Broken> {
        self.close_thoughts().await?;
        if let Some(streamed) = self.streamed.as_ref().filter(|text| !text.is_empty()) {
            self.answer.clone_from(streamed);
        }
        let Some(place) = self.message_place else {
            return Ok(());
        };
        let (id, text) = (self.message.clone(), self.answer.clone());
        let done = json!({
            "item_id": id, "output_index": place, "content_index": 0, "text": text, "logprobs": [],
        });
        self.tell("response.output_text.done", done).await?;
        let item = json!({
            "id": id, "type": "message", "status": "completed", "role": "assistant",
            "content": [{"type": "output_text", "text": text}],
        });
        let done = json!({"output_index": place, "item": item});
        self.tell("response.output_item.done", done).await
    }

    /// The parts of the response with the answer as the last one (`_final_items`).
    fn all_items(&mut self, problem: &str) -> Vec<Value> {
        trim(&mut self.items);
        let text = if self.answer.is_empty() {
            problem
        } else {
            &self.answer
        };
        let mut items = self.items.clone();
        items.push(message_item(text));
        items
    }

    async fn fail(&mut self, problem: &str) -> Result<(), Broken> {
        let items = self.all_items(problem);
        let response = self.whole("failed", items, Some(problem));
        let mut history = self.asked.with_question();
        let text = if self.answer.is_empty() {
            problem
        } else {
            &self.answer
        };
        history.push(json!({"role": "assistant", "content": text}));
        self.save(&response, history)
            .await
            .map_err(Broken::Problem)?;
        self.tell("response.failed", json!({"response": response}))
            .await
    }

    async fn complete(&mut self, turn: &ApiResult) -> Result<(), Broken> {
        let result = &turn.result;
        let status = status_of(result);
        let output = match self.asked.key.as_ref().map(|key| key.name.clone()) {
            None => self.all_items(""),
            Some(key) => {
                let output = self.api.output_of(result, Some(&self.asked.id));
                let output = self.api.unit(move |file| file.order_output(&key, output));
                output.await.map_err(Broken::Problem)?
            }
        };
        let problem = (status == "failed").then(|| self.api.error_of(result));
        let mut response = self.whole(status, output, problem.as_deref());
        let most = self.api.settings.longest_saved_tool_output();
        let history = self.asked.with_answer(result, &self.answer, most);
        let snapshot = self.asked.is_saved.then(|| {
            self.asked
                .snapshot(&response, &history, turn.text("session_id"))
        });
        let key = self.asked.key.as_ref().map(|key| key.name.clone());
        // Only the caller that saw the turn has its events.
        let record = self.asked.key.as_ref().filter(|_| !self.asked.is_replay);
        let record = record.map(|key| {
            let name = format!("response.{status}");
            let last = json!({
                "type": name, "response": response, "sequence_number": self.event_count,
            });
            let mut events = self.recorded.clone();
            events.push(json!([name, last]));
            json!({
                "fingerprint": key.fingerprint, "response": response, "headers": self.headers, "events": events,
            })
        });
        let saved = self.api.unit(move |file| {
            let has_answer = match &key {
                Some(key) => file.has_answer(key)?,
                None => false,
            };
            if let Some(snapshot) = snapshot.filter(|_| !has_answer) {
                file.save(&snapshot)?;
            }
            let Some(key) = key else {
                return Ok(None);
            };
            if let Some(record) = record {
                file.put(&key, &record)?;
            }
            file.get(&key)
        });
        let saved = saved.await.map_err(Broken::Problem)?;
        self.is_saved = true;
        // Another caller of the same request can have been faster.
        if let Some(mut saved) = saved.filter(is_settled)
            && let Some(saved) = saved.remove("response")
        {
            response = saved;
        }
        let name = format!("response.{}", response["status"].as_str().unwrap_or(status));
        self.tell(&name, json!({"response": response})).await
    }
}
