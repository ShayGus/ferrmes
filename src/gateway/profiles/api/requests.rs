//! What a request for the agent says: its chat, its session, its model and its content.

use serde_json::{Map, Value, json, value::RawValue};

use super::{
    content::{checked, flat},
    media::have_sound,
    options::{metadata, wishes},
    reply::{invalid, refused},
    results::fields,
};
use crate::gateway::{
    profiles::{
        headers::{HeaderText, Headers},
        http::{Halt, finish, or_python, tell},
        secrets::secrets_match,
    },
    python::{is_true, str_of, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, PlainRef, Truth, Tuple},
    },
};

pub(super) const HEADERS: &str = ".request.headers";
pub(super) const OWN_NAME: &str = "_model_name";
pub(super) const WITH_ANY_MODEL: &str = "_direct_model_requests";
/// The most signs of the name of a chat.
pub(super) const LONGEST_NAME: &str = "_MAX_SESSION_HEADER_LEN";
/// The part of the gateway that owns all chats. An older setup does not have it.
pub(super) const AUTHORITY: &str = "gateway_runner.session_authority";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._parse_session_key_header",
        &[HEADERS, LONGEST_NAME],
        |call| {
            Box::pin(async move {
                let items = match chat_key(&call).await {
                    Ok(key) => (json!(key), Value::Null),
                    Err(Halt::Done(refusal)) => match refusal.into_result() {
                        Ok(refusal) => (Value::Null, refusal),
                        Err(error) => return Some(Answer::raises(error)),
                    },
                    Err(Halt::ForPython) => return None,
                };
                Answer::of(&Tuple { items })
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_openai_routes:_parse_chat_messages",
        &[],
        |call| {
            let Plain(messages) = call.get("messages")?;
            let read = chat_messages(messages.as_array()?, call.get("allow_audio")?);
            let items = match read {
                Ok((system, chat)) => (json!(system), json!(Plain(chat.into())), Value::Null),
                Err(halt) => (Value::Null, Value::Null, refusal_in(halt)?),
            };
            Answer::of(&Tuple { items })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_openai_routes:_parse_responses_input",
        &[],
        |call| {
            let Plain(input) = call.get("raw_input")?;
            both(input_messages(&input, call.get("allow_audio")?))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_openai_routes:_parse_conversation_history",
        &[],
        |call| both(given_history(&call.get::<Plain>("raw_history")?.0)),
    ),
    Rule::flow(
        "gateway.platforms.api_server_openai_routes:OpenAICompatRoutesMixin._select_request_route",
        &[OWN_NAME, WITH_ANY_MODEL],
        |call| {
            Box::pin(async move {
                let choice = async {
                    let Plain(body) = or_python(call.get("body"))?;
                    let get = |name| or_python(call.get::<Value>(name));
                    let chat = [get("session_id")?, get("gateway_session_key")?];
                    let Truth(with_any) = or_python(call.need(WITH_ANY_MODEL))?;
                    Choice::of(&call, &body, &chat, &get("model_alias")?, with_any).await
                };
                let answer = choice.await.map(|(Choice { route, wishes }, refusal)| {
                    let items = (Plain(route), Plain(wishes.into()), refusal);
                    json!(Tuple { items })
                });
                finish(answer)
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_media_parts:audio_refusal",
        &[],
        |call| {
            Box::pin(async move {
                let refusal = async {
                    let Plain(messages) = or_python(call.get("messages"))?;
                    if !have_sound(or_python(messages.as_array())?) {
                        return Ok(Value::Null);
                    }
                    let named = json!({
                        "route": Object::argument("route"), "overrides": Object::argument("overrides"),
                        "session_key": Object::argument("session_key"),
                    });
                    let is_usual = or_python(call.get::<Value>("to_thread"))?.is_null();
                    let run = if is_usual {
                        Live::name(&call, "asyncio:to_thread")
                    } else {
                        Live::argument(&call, "to_thread")
                    };
                    if hears(&run, "adapter", named).await? {
                        return Ok(Value::Null);
                    }
                    Ok(tell(&call, "refusal", "", json!([])).await?)
                };
                finish(refusal.await)
            })
        },
    ),
];

/// A list and nothing, or nothing and the refusal.
fn both(list: Result<Vec<Value>, Halt>) -> Option<Answer> {
    let items = match list {
        Ok(list) => (json!(Plain(list.into())), Value::Null),
        Err(halt) => (Value::Null, refusal_in(halt)?),
    };
    Answer::of(&Tuple { items })
}

fn refusal_in(halt: Halt) -> Option<Value> {
    match halt {
        Halt::Done(refusal) => refusal.into_result().ok(),
        Halt::ForPython => None,
    }
}

/// The JSON of the request. The inner error is a text that is no JSON.
pub(super) async fn read_json(call: &Call) -> Result<Result<Value, HermesError>, Halt> {
    let request = Live::argument(call, "request");
    let body = request.call::<Box<RawValue>>("json", json!([]));
    match body.await {
        Ok(body) => {
            let body: Option<Plain> = serde_json::from_str(body.get()).ok();
            let Plain(body) = or_python(body.filter(|Plain(body)| body.is_object()))?;
            Ok(Ok(body))
        }
        Err(error) if error.is("asyncio.exceptions:CancelledError") => Err(error.into()),
        Err(error) => Ok(Err(error)),
    }
}

/// Refuses the request when too many turns run already, or when the gateway stops.
pub(super) async fn refuse_when_full(call: &Call) -> Result<(), Halt> {
    let refusal: Value = tell(call, "self", "_concurrency_limited_response", json!([])).await?;
    if refusal.is_null() {
        Ok(())
    } else {
        Err(refusal.into())
    }
}

/// The value of a header without the space around it. Without the header, it is empty.
pub(super) fn header(headers: &Headers, name: &str) -> Result<String, Halt> {
    let value = headers.get(name).map(HeaderText::text);
    Ok(strip(or_python(value.unwrap_or(Some("")))?).to_owned())
}

/// A line break in a header could start another header.
pub(super) fn has_line_break(text: &str) -> bool {
    text.contains(['\r', '\n', '\0'])
}

/// The name that the client gave to its chat. It needs the key of the API server for that, and no smaller right.
pub(super) async fn chat_key(call: &Call) -> Result<Option<String>, Halt> {
    let headers: Headers = or_python(call.need(HEADERS))?;
    let key = header(&headers, "X-Hermes-Session-Key")?;
    if key.is_empty() {
        return Ok(None);
    }
    let given = headers
        .get("Authorization")
        .map_or(&b""[..], HeaderText::bytes);
    let given = given.strip_prefix(b"Bearer ").unwrap_or_default();
    // A key with bytes that are no text is wrong.
    let given = strip(str::from_utf8(given).unwrap_or_default());
    let expected: Value = tell(call, "self", "_expected_api_key", json!([])).await?;
    let expected = expected.as_str().unwrap_or_default();
    if !secrets_match(given.as_bytes(), expected.as_bytes()) {
        tracing::warn!(
            "X-Hermes-Session-Key rejected: request not authenticated with API_SERVER_KEY"
        );
        let text = "X-Hermes-Session-Key requires API key authentication (API_SERVER_KEY).";
        return Err(refused(403, text, json!({})).into());
    }
    if has_line_break(&key) {
        return Err(invalid("Invalid session key").into());
    }
    if key.chars().count() > or_python(call.need(LONGEST_NAME))? {
        return Err(invalid("Session key too long").into());
    }
    Ok(Some(key))
}

/// A field of an object. Python stops at a value that is no object.
fn field<'a>(message: &'a Value, name: &str) -> Result<Option<&'a Value>, Halt> {
    Ok(or_python(message.as_object())?.get(name))
}

fn content_of(message: &Value) -> Result<Value, Halt> {
    let content = field(message, "content")?;
    Ok(content.cloned().unwrap_or_else(|| "".into()))
}

/// The messages of a chat: the texts for the model before the chat, and the chat.
pub(super) fn chat_messages(
    messages: &[Value],
    with_sound: bool,
) -> Result<(Option<String>, Vec<Value>), Halt> {
    let (mut system, mut chat) = (Vec::new(), Vec::new());
    for (place, message) in messages.iter().enumerate() {
        let content = content_of(message)?;
        let role = field(message, "role")?.unwrap_or_default();
        match role.as_str() {
            // A model takes no picture here.
            Some("system") => system.push(flat(&content)),
            Some(name @ ("user" | "assistant")) => {
                let content = checked(&content, with_sound && name == "user")
                    .map_err(|error| error.answer(&format!("messages[{place}].content")))?;
                chat.push(json!({"role": role, "content": content}));
            }
            None if role.is_array() || role.is_object() => return Err(Halt::ForPython),
            _ => {}
        }
    }
    let system = (!system.is_empty()).then(|| system.join("\n"));
    Ok((system, chat))
}

/// A client sends the thoughts of an answer back with the next request. They are no message.
/// `gateway.platforms.api_server_openai_routes:_is_reasoning_input_item` of Hermes.
fn is_thought(item: &Value) -> bool {
    item.get("type").is_some_and(|kind| kind == "reasoning")
}

/// The input of the Responses API: a text, or a list of messages.
pub(super) fn input_messages(input: &Value, with_sound: bool) -> Result<Vec<Value>, Halt> {
    let from_user = |text: &Value| json!({"role": "user", "content": text});
    let items = match input {
        Value::String(_) => return Ok(vec![from_user(input)]),
        Value::Array(items) => items,
        _ => return Err(refused(400, "'input' must be a string or array", json!({})).into()),
    };
    let mut messages = Vec::new();
    for (place, item) in items.iter().enumerate() {
        match item {
            Value::String(_) => messages.push(from_user(item)),
            Value::Object(_) if !is_thought(item) => {
                let role = field(item, "role")?.cloned();
                let role = role.unwrap_or_else(|| "user".into());
                let content = checked(&content_of(item)?, with_sound && role == "user")
                    .map_err(|error| error.answer(&format!("input[{place}].content")))?;
                messages.push(json!({"role": role, "content": content}));
            }
            _ => {}
        }
    }
    Ok(messages)
}

/// The chat before the input, if the client sends it itself.
pub(super) fn given_history(history: &Value) -> Result<Vec<Value>, Halt> {
    let Value::Array(entries) = history else {
        let text = "'conversation_history' must be an array of message objects";
        return Err(refused(400, text, json!({})).into());
    };
    let mut messages = Vec::new();
    for (place, entry) in entries.iter().enumerate() {
        if is_thought(entry) {
            continue;
        }
        let (Some(role), Some(content)) = (entry.get("role"), entry.get("content")) else {
            let text =
                format!("conversation_history[{place}] must have 'role' and 'content' fields");
            return Err(refused(400, &text, json!({})).into());
        };
        let content = checked(content, false)
            .map_err(|error| error.answer(&format!("conversation_history[{place}].content")))?;
        messages.push(json!({"role": str_of(role), "content": content}));
    }
    Ok(messages)
}

/// The model for a turn.
pub(super) struct Choice {
    /// The entry of the settings for the name of the model.
    pub(super) route: Value,
    /// What the request wants instead.
    pub(super) wishes: Map<String, Value>,
}

impl Choice {
    /// The choice, and the refusal if the request wants two different things. `chat` is the id and the name of the
    /// chat. `with_any` takes a model without a provider.
    pub(super) async fn of(
        call: &Call,
        body: &Value,
        chat: &[Value; 2],
        name: &Value,
        with_any: bool,
    ) -> Result<(Self, Option<Value>), Halt> {
        let find = json!([Plain(name.clone())]);
        let Plain(route) = tell(call, "self", "_resolve_route", find).await?;
        let own: Value = or_python(call.need(OWN_NAME))?;
        let wishes = wishes(body, own.as_str(), with_any);
        let [session, key] = chat;
        let named = json!({
            "session_id": session, "gateway_session_key": key, "requested_model": wishes.get("requested_model"),
            "requested_provider": wishes.get("requested_provider"), "route": Plain(route.clone()),
        });
        let own = Object::argument("self");
        let problem: Value = call
            .python(&own, "_request_route_conflict_error", json!([]), named)
            .await?;
        let problem = Some(problem)
            .filter(is_true)
            .map(|problem| str_of(&problem));
        let refusal = problem.map(|problem| refused(400, &problem, json!({})));
        Ok((Self { route, wishes }, refusal))
    }

    pub(super) async fn read(
        call: &Call,
        body: &Value,
        chat: &[Value; 2],
        name: &Value,
    ) -> Result<Self, Halt> {
        let Truth(with_any) = or_python(call.need(WITH_ANY_MODEL))?;
        match Self::of(call, body, chat, name, with_any).await? {
            (_, Some(refusal)) => Err(refusal.into()),
            (choice, None) => Ok(choice),
        }
    }

    /// Whether the model takes sound. `run` runs a function in another thread.
    pub(super) async fn hears(&self, key: &Value, run: &Live<'_>) -> Result<bool, HermesError> {
        let named = json!({
            "route": PlainRef(&self.route), "overrides": Plain(self.wishes.clone().into()), "session_key": key,
        });
        hears(run, "self", named).await
    }

    /// The arguments of the turn for the agent: `named`, and what the request says about the model.
    pub(super) fn turn(&self, body: &Value, named: Value) -> Map<String, Value> {
        let wishes = self.wishes.iter();
        let wishes = wishes.map(|(name, value)| (name.clone(), json!(PlainRef(value))));
        let more = json!({"route": PlainRef(&self.route), "relay_metadata": Plain(metadata(body))});
        [more, named]
            .into_iter()
            .flat_map(fields)
            .chain(wishes)
            .collect()
    }
}

/// Whether the model of the turn takes sound. To find the model can need the network, so it is in another thread.
async fn hears(run: &Live<'_>, own: &str, named: Value) -> Result<bool, HermesError> {
    let hears = "gateway.platforms.api_server_media_parts:audio_input_native";
    let args = json!([Object::name(hears), Object::argument(own)]);
    let Truth(hears) = run.call_named("", args, named).await?;
    Ok(hears)
}
