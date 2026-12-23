//! `/v1/chat/completions` as events: the client sees the text of the agent while it grows.

use std::collections::HashSet;

use serde::{Serialize, Serializer};
use serde_json::{Map, Value, json, value::RawValue};

use super::{
    database::without_tuples,
    events::{Arguments, Events, PAUSE, Part, Parts, without_halves},
    results::{Change, End, change, is_out_of_steps, without_secrets},
};
use crate::gateway::{
    profiles::http::{Halt, ask, finish, is_a, or_python, text_of},
    python::is_true,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, Truth, Tuple},
    },
    text::WireText,
};

/// Some clients take only the events of `OpenAI`, so a person can switch off the ones for tools.
const WITH_TOOLS: &str = "_tool_progress_events";
/// What the agent calls when a tool starts, and when it ends.
pub(super) const TOOL_STARTS: &str = "tool_starts";
pub(super) const TOOL_ENDS: &str = "tool_ends";
const MUTE: &str = "_notification_presentation_suppressed";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[Rule::flow(
    "gateway.platforms.api_server_openai_routes:OpenAICompatRoutesMixin._write_sse_chat_completion",
    &[PAUSE, WITH_TOOLS],
    |call| Box::pin(async move { finish(write(&call).await) }),
)];

/// A piece of the answer.
#[derive(Default, Serialize)]
struct Delta<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<Exact<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning_content: Option<&'a Value>,
}

/// The text as the agent sent it. A letter can come in two halves.
struct Exact<'a>(&'a WireText);

impl Serialize for Exact<'_> {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        self.0.serialize_exactly(to)
    }
}

struct Writer<'a> {
    call: &'a Call,
    events: &'a Events<'a>,
    id: String,
    model: Value,
    created: Value,
}

impl Writer<'_> {
    fn chunk(&self, delta: &impl Serialize, reason: Option<&str>) -> Map<String, Value> {
        let chunk = json!({
            "id": self.id, "object": "chat.completion.chunk", "created": self.created, "model": self.model,
            "choices": [{"index": 0, "delta": delta, "finish_reason": reason}],
        });
        match chunk {
            Value::Object(chunk) => chunk,
            _ => Map::new(),
        }
    }

    async fn delta(&self, delta: &Delta<'_>) -> Result<(), HermesError> {
        #[derive(Serialize)]
        struct Choice<'a> {
            index: u8,
            delta: &'a Delta<'a>,
            finish_reason: Option<&'a str>,
        }
        #[derive(Serialize)]
        struct Chunk<'a> {
            id: &'a str,
            object: &'a str,
            created: &'a Value,
            model: &'a Value,
            choices: [Choice<'a>; 1],
        }
        let choice = Choice {
            index: 0,
            delta,
            finish_reason: None,
        };
        let chunk = Chunk {
            id: &self.id,
            object: "chat.completion.chunk",
            created: &self.created,
            model: &self.model,
            choices: [choice],
        };
        self.events.send("", &chunk).await
    }

    async fn text(&self, text: &str) -> Result<(), HermesError> {
        self.events
            .send("", &self.chunk(&json!({"content": text}), None))
            .await
    }

    async fn done(&self) -> Result<(), HermesError> {
        self.events.write(b"data: [DONE]\n\n".to_vec()).await
    }
}

/// The tools that run now. The client hears of the end of a tool only when it heard of its start.
#[derive(Default)]
struct Tools(HashSet<String>);

impl Tools {
    /// The event for the client. A tool with `_` before its name is only for Hermes.
    async fn event(
        &mut self,
        call: &Call,
        name: &str,
        value: Value,
    ) -> Result<Option<Value>, HermesError> {
        let Ok(Tuple { items: (args, _) }) = serde_json::from_value::<Arguments>(value) else {
            return Ok(None);
        };
        let [Value::String(id), Value::String(tool), wishes, ..] = args.items.as_slice() else {
            return Ok(None);
        };
        if name == TOOL_ENDS {
            let end = json!({"tool": tool, "toolCallId": id, "status": "completed"});
            return Ok(self.0.remove(id).then_some(end));
        }
        if id.is_empty() || tool.starts_with('_') {
            return Ok(None);
        }
        self.0.insert(id.clone());
        let label = json!([tool, wishes]);
        let label: Value = ask(call, "agent.display:build_tool_preview", label).await?;
        let label = if is_true(&label) {
            label
        } else {
            tool.as_str().into()
        };
        let sign: Value = ask(call, "agent.display:get_tool_emoji", json!([tool])).await?;
        Ok(Some(json!({
            "tool": tool, "emoji": sign, "label": label, "toolCallId": id, "status": "running",
        })))
    }
}

/// The result of the agent and the tokens, or the error that ended its work.
pub(super) async fn end_of(
    call: &Call,
    task: &Live<'_>,
) -> Result<Result<(Value, Value), HermesError>, HermesError> {
    // A task is its own end for the one who waits for it.
    let end = Live::name(call, "asyncio:ensure_future");
    let end = match end.make("", json!([task]), json!({})).await {
        Ok(end) => end,
        Err(error) if error.is("asyncio.exceptions:CancelledError") => return Err(error),
        Err(error) => return Ok(Err(error)),
    };
    let wrong = || HermesError::new("builtins:TypeError", "the agent gave no result");
    let end = end.ok_or_else(wrong)?;
    let mut parts = [Value::Null, Value::Null];
    for (place, part) in parts.iter_mut().enumerate() {
        let raw: Box<RawValue> = end.value(place).await?;
        let value = serde_json::from_str(&without_halves(raw.get())).ok();
        *part = match value.and_then(without_tuples) {
            Some(value) => value,
            None => as_json(call, end.item(place).await?).await?,
        };
    }
    let [result, usage] = parts;
    Ok(Ok((result, usage)))
}

/// A result with objects of Python in it. Each of them becomes a text.
async fn as_json(call: &Call, item: Option<Live<'_>>) -> Result<Value, HermesError> {
    let write = Object::name("json:dumps");
    let named = json!({"default": Object::name("builtins:str")});
    let text: String = call.python(&write, "", json!([item]), named).await?;
    let text = without_halves(&text);
    let wrong = |error| HermesError::new("builtins:ValueError", format!("{error}"));
    serde_json::from_str(&text).map_err(wrong)
}

async fn write(call: &Call) -> Result<Answer, Halt> {
    let get = |name| or_python(call.get::<Value>(name));
    let events = Events::open(
        call,
        &get("session_id")?,
        &get("gateway_session_key")?,
        true,
    )
    .await?;
    let writer = Writer {
        call,
        events: &events,
        id: or_python(call.get("completion_id"))?,
        model: get("model")?,
        created: get("created")?,
    };
    let id = &writer.id;
    if let Err(error) = talk(&writer).await {
        if error.is("asyncio.exceptions:CancelledError") {
            return Err(error.into());
        }
        if is_a(call, &error, Object::name("builtins:OSError")).await {
            abandon(call, "SSE client disconnected").await?;
            tracing::info!("SSE client disconnected; interrupted agent task {id}");
        } else {
            let kind = error.class_name();
            tracing::error!("Agent crashed mid-stream for {id}: {kind}");
            // An answer without an end looks like a broken connection.
            let last = writer.chunk(&json!({}), Some("error"));
            if events.send("", &last).await.is_ok() && writer.done().await.is_err() {
                tracing::debug!("the client of {id} is gone");
            }
        }
    }
    Ok(json!(events.response()).into())
}

/// Stops the agent, because nobody waits for its answer.
async fn abandon(call: &Call, reason: &str) -> Result<(), HermesError> {
    let [agent, task] = ["agent_ref", "agent_task"].map(Object::argument);
    let stop = "gateway.platforms.api_server:_abandon_agent_task";
    ask::<Value>(call, stop, json!([agent, task, reason])).await?;
    Ok(())
}

async fn talk(writer: &Writer<'_>) -> Result<(), HermesError> {
    let Writer { call, events, .. } = *writer;
    let start = Delta {
        role: Some("assistant"),
        ..Delta::default()
    };
    writer.delta(&start).await?;
    let [queue, task] = ["stream_q", "agent_task"].map(|name| Live::argument(call, name));
    let parts = Parts::new(call, events, [queue, Live::argument(call, "agent_task")]);
    let wrong = || HermesError::new("builtins:TypeError", "the pause is no number");
    let mut parts = parts.ok_or_else(wrong)?;
    let with_tools = call.need::<Truth>(WITH_TOOLS).is_some_and(|Truth(is)| is);
    let mut tools = Tools::default();
    let mut has_text = false;
    while let Some(part) = parts.next().await? {
        match part {
            Part::Text(text) => {
                has_text |= !text.readable().is_empty();
                let delta = Delta {
                    content: Some(Exact(&text)),
                    ..Delta::default()
                };
                writer.delta(&delta).await?;
            }
            Part::Named(name, value) => match name.as_str() {
                TOOL_STARTS | TOOL_ENDS if with_tools => {
                    if let Some(event) = tools.event(call, &name, value).await? {
                        events.send("hermes.tool.progress", &event).await?;
                    }
                }
                "__tool_progress__" if with_tools => {
                    events.send("hermes.tool.progress", &value).await?;
                }
                "__reasoning__" => {
                    let delta = Delta {
                        reasoning_content: Some(&value),
                        ..Delta::default()
                    };
                    writer.delta(&delta).await?;
                }
                "__status__" => events.send("hermes.status", &value).await?,
                "__approval__" => events.send("approval.request", &value).await?,
                _ => {}
            },
        }
    }
    let mut usage = json!({"input_tokens": 0, "output_tokens": 0, "total_tokens": 0});
    let (result, broken) = match end_of(call, &task).await? {
        Ok((result, tokens)) => {
            if is_true(&tokens) {
                usage = tokens;
            }
            (result, None)
        }
        Err(error) => {
            let kind = error.class_name();
            tracing::error!(
                "Agent task {} failed during SSE streaming: {kind}",
                writer.id
            );
            (Value::Null, Some(error))
        }
    };
    last_words(writer, &result, broken.as_ref(), &usage, has_text).await
}

/// The end of the answer: the text that the client did not get, the reason and the tokens.
async fn last_words(
    writer: &Writer<'_>,
    result: &Value,
    broken: Option<&HermesError>,
    usage: &Value,
    has_text: bool,
) -> Result<(), HermesError> {
    let Writer { call, events, .. } = *writer;
    let mut end = End::of(result);
    if let Some(error) = broken {
        end.is_failed = true;
        if !is_true(&end.error) {
            end.error = text_of(call, error).await.into();
        }
    }
    if is_true(&end.error) {
        end.error = without_secrets(call, &end.error, None).await?.into();
    }
    let is_out = is_out_of_steps(result);
    let reason = end.reason(broken.is_some(), is_out);
    let is_mute = result.get(MUTE) == Some(&Value::Bool(true))
        || broken.is_some_and(|error| *error.field(MUTE) == Value::Bool(true));
    if !is_mute {
        if !has_text && result.is_object() {
            // Some ways to an answer send no text before the end.
            let text = result.get("final_response").filter(|text| is_true(text));
            let text = json!([text.cloned().unwrap_or_else(|| "".into())]);
            let show = "gateway.platforms.api_server:_resolve_media_to_data_urls";
            let text: String = ask(call, show, text).await?;
            if !text.is_empty() {
                writer.text(&text).await?;
            }
        } else {
            match change(result) {
                Change::Nothing => {}
                Change::More(text) => writer.text(text).await?,
                Change::Other(text) => {
                    // A client can only add text, so the new text comes after the old one.
                    let notice = "gateway.platforms.api_server_openai_routes:_transformed_notice";
                    let notice: String = ask(call, notice, json!([])).await?;
                    writer.text(&(notice + text)).await?;
                }
            }
        }
    }
    let count = "gateway.platforms.api_server:_chat_usage_payload";
    let usage: Value = ask(call, count, json!([Plain(usage.clone())])).await?;
    let mut last = writer.chunk(&json!({}), Some(reason));
    last.insert("usage".to_owned(), usage);
    if reason != "stop" {
        let has_error = is_true(&end.error);
        if has_error && !is_mute {
            let kind = broken.map_or("agent_error", HermesError::class_name);
            let error = json!({"message": end.error, "type": kind});
            last.insert("error".to_owned(), error);
        }
        let error = if is_mute {
            "".into()
        } else {
            end.error.clone()
        };
        last.insert("hermes".to_owned(), end.details(&error, reason, is_out));
    }
    events.send("", &last).await?;
    writer.done().await
}
