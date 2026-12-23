//! `/v1/chat/completions`: a client sends its whole chat, and the agent answers. The agent runs in Python.

use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{
    chat::REFUSED,
    completion_stream::{MUTE, TOOL_ENDS, TOOL_STARTS, values_of},
    content::{chat_tokens, fingerprint, is_visible, session_of},
    events::callback,
    media::have_sound,
    options::as_bool,
    reply::{invalid, refused, store_refused},
    requests::{
        AUTHORITY, Choice, HEADERS, LONGEST_NAME, OWN_NAME, WITH_ANY_MODEL, chat_key,
        chat_messages, has_line_break, header, read_json, refuse_when_full,
    },
    results::{End, all_thoughts, is_out_of_steps, without_secrets},
    sessions::{each, headers, store},
    turn::turn_start,
};
use crate::gateway::{
    profiles::{
        headers::Headers,
        http::{Halt, Made, ask, finish, is_a, or_python, part_of, tell, text_of},
    },
    python::is_true,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, PlainRef, Truth, Tuple},
    },
};

const OWN_KEY: &str = "_api_key";
pub(super) const PROFILE: &str = "gateway.platforms.api_server:_api_request_profile.get()";
const NOW: &str = ":time.time()";
const CANCELLED: &str = "asyncio.exceptions:CancelledError";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.api_server_openai_routes:OpenAICompatRoutesMixin._handle_chat_completions",
        &[
            HEADERS,
            OWN_NAME,
            WITH_ANY_MODEL,
            LONGEST_NAME,
            OWN_KEY,
            AUTHORITY,
            PROFILE,
            NOW,
        ],
        |call| Box::pin(async move { finish(answer(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_openai_routes:OpenAICompatRoutesMixin._chat_session_header_error",
        &[OWN_KEY, LONGEST_NAME],
        |call| {
            Box::pin(async move {
                let id: String = call.get("provided_session_id")?;
                finish(check_session(&call, &id).await.map(|()| Value::Null))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_openai_routes:OpenAICompatRoutesMixin._chat_request_id",
        &[HEADERS],
        |call| Box::pin(async move { finish(request_id(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_openai_routes:OpenAICompatRoutesMixin._authority_chat_kwargs",
        &[HEADERS, AUTHORITY],
        |call| {
            Box::pin(async move {
                let Truth(is_named) = call.get("provided_session_id")?;
                finish(owner(&call, is_named).await)
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_openai_routes:OpenAICompatRoutesMixin._implicit_chat_session",
        &[HEADERS, AUTHORITY],
        |call| {
            Box::pin(async move {
                let id: String = call.get("session_id")?;
                let items = match unnamed_session(&call, &id).await {
                    Ok(id) => (id, Value::Null),
                    Err(Halt::Done(refusal)) => match refusal.into_result() {
                        Ok(refusal) => (id, refusal),
                        Err(error) => return Some(Answer::raises(error)),
                    },
                    Err(Halt::ForPython) => return None,
                };
                Answer::of(&Tuple { items })
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_openai_routes:OpenAICompatRoutesMixin._run_idempotent",
        &[HEADERS, AUTHORITY],
        |call| {
            Box::pin(async move {
                let end = async {
                    let Plain(body) = or_python(call.get("body"))?;
                    let names: Vec<String> = or_python(call.get("fingerprint_keys"))?;
                    let names: Vec<_> = names.iter().map(String::as_str).collect();
                    let once = Once {
                        body: &body,
                        names: &names,
                        route: &or_python(call.get::<String>("route"))?,
                        label: &or_python(call.get::<String>("log_label"))?,
                    };
                    once.run(&call, json!(Object::argument("compute"))).await
                };
                let items = match end.await {
                    Ok(end) => (json!(end), Value::Null),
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
    Rule::flow(
        "gateway.platforms.api_server_openai_routes:_turn_reasoning_text",
        &[],
        |call| {
            Box::pin(async move {
                let Plain(result) = call.get("result")?;
                let Plain(Value::Array(before)) = call.get("conversation_history")? else {
                    return None;
                };
                let Plain(message) = call.get("user_message")?;
                let whole = json!(Object::argument("result"));
                let start = turn_start(&call, &result, &whole, &message, &before).await;
                Some(Answer::result(
                    start.map(|start| all_thoughts(&result, start)),
                ))
            })
        },
    ),
];

pub(super) fn has_authority(call: &Call) -> bool {
    let authority = call.maybe::<Value>(AUTHORITY);
    authority.is_ok_and(|authority| authority.is_some_and(|value| !value.is_null()))
}

/// Checks the id of a chat that the client wants to continue.
async fn check_session(call: &Call, id: &str) -> Result<(), Halt> {
    let Truth(has_key) = or_python(call.need(OWN_KEY))?;
    if !has_key {
        // Without a key, each client could read each chat.
        tracing::warn!(
            "Session continuation via X-Hermes-Session-Id rejected: no API key configured.  Set API_SERVER_KEY to \
             enable session continuity."
        );
        let text = "Session continuation requires API key authentication. Configure API_SERVER_KEY to enable this \
                    feature.";
        return Err(refused(403, text, json!({})).into());
    }
    // The names of some files have the id in them.
    let is_unsafe = "gateway.session:_is_path_unsafe";
    if has_line_break(id) || ask::<Truth>(call, is_unsafe, json!([id])).await?.0 {
        return Err(invalid("Invalid session ID").into());
    }
    if id.chars().count() > or_python(call.need(LONGEST_NAME))? {
        return Err(invalid("Session ID too long").into());
    }
    Ok(())
}

/// The chat before this turn.
pub(super) enum History<'a> {
    Given(Vec<Value>),
    /// The saved chat stays in Python, because only the agent needs it.
    Saved(Live<'a>),
}

impl History<'_> {
    pub(super) fn for_python(&self) -> Value {
        match self {
            Self::Given(messages) => json!(Plain(messages.clone().into())),
            Self::Saved(messages) => json!(messages),
        }
    }

    async fn values(self) -> Result<Vec<Value>, HermesError> {
        match self {
            Self::Given(messages) => Ok(messages),
            Self::Saved(messages) => {
                let Plain(messages) = messages.field("").await?;
                Ok(messages.as_array().cloned().unwrap_or_default())
            }
        }
    }
}

/// The saved chat with this id. When Hermes made a chat shorter, it continued it with another id.
async fn continued<'a>(call: &'a Call, id: &mut String) -> Result<Option<Live<'a>>, HermesError> {
    let Some(store) = store(call).await? else {
        return Ok(None);
    };
    let newest = "gateway.platforms.api_server_runs:_resolve_live_session_id";
    *id = ask(call, newest, json!([Object::argument("self"), id])).await?;
    let messages = store
        .make("aio.messages.read_conversation", json!([id]), json!({}))
        .await?;
    let list = json!([each("as_openai_message", &json!(messages))]);
    Live::name(call, "builtins:list")
        .make("", list, json!({}))
        .await
}

/// The name of a request with an `Idempotency-Key`. It has the client in it, because another client can send the same
/// key.
async fn request_id(call: &Call) -> Result<Value, Halt> {
    let headers: Headers = or_python(call.need(HEADERS))?;
    let Some(key) = headers.filled("Idempotency-Key") else {
        return Ok(Value::Null);
    };
    let key = or_python(key.text())?;
    Ok(format!("chat:{}:{key}", client(call).await?).into())
}

/// The profile and the key of the client, as a check sum.
pub(super) async fn client(call: &Call) -> Result<String, HermesError> {
    let request = json!([Object::argument("request")]);
    tell(call, "self", "_run_idempotency_scope", request).await
}

/// What the owner of all chats needs to know about the turn.
async fn owner(call: &Call, is_named: bool) -> Result<Map<String, Value>, Halt> {
    if !has_authority(call) {
        return Ok(Map::new());
    }
    Ok(Map::from_iter([
        ("request_id".to_owned(), request_id(call).await?),
        ("history_from_session".to_owned(), is_named.into()),
        ("run_owner_scope".to_owned(), client(call).await?.into()),
    ]))
}

/// The id of a chat without a name. A person can have deleted the chat with this start, and then this is a new one.
async fn unnamed_session(call: &Call, id: &str) -> Result<String, Halt> {
    if !has_authority(call) {
        return Ok(id.to_owned());
    }
    let runner = json!([Object::argument("self.gateway_runner")]);
    let find = "gateway.session_authorities:active_authority";
    let authority = Live::name(call, find).make("", runner, json!({})).await?;
    // The admission refuses a profile that this gateway does not serve.
    let Some(authority) = authority else {
        return Ok(id.to_owned());
    };
    let find = Object::name("gateway.session_api:implicit_api_session");
    let args = json!([
        find,
        part_of(&authority, "persistence"),
        id,
        request_id(call).await?
    ]);
    let error = match ask::<String>(call, "asyncio:to_thread", args).await {
        Ok(id) => return Ok(id),
        Err(error) if error.is(CANCELLED) => return Err(error.into()),
        Err(error) => error,
    };
    let known = [
        REFUSED,
        "sqlite3:Error",
        "builtins:OSError",
        "persistence:STORE_FAILURES",
    ];
    let items = known.map(Object::name).to_vec();
    if is_a(call, &error, Tuple { items }).await {
        return Err(store_refused(call, &error).await.into());
    }
    let kind = error.class_name();
    tracing::error!("Error resolving the chat completions session: {kind}");
    Err(broken(&text_of(call, &error).await).into())
}

/// The answer after an error that nobody expected.
fn broken(text: &str) -> Value {
    let text = format!("Internal server error: {text}");
    refused(500, &text, json!({"err_type": "server_error"}))
}

/// A request that runs one time, also if the client sends it again.
pub(super) struct Once<'a> {
    pub(super) body: &'a Value,
    /// The fields that make the request the same one.
    pub(super) names: &'a [&'a str],
    pub(super) route: &'a str,
    pub(super) label: &'a str,
}

impl Once<'_> {
    /// The end of the turn. `work` is a function of Python that runs it.
    pub(super) async fn run<'a>(&self, call: &'a Call, work: Value) -> Result<Live<'a>, Halt> {
        let headers: Headers = or_python(call.need(HEADERS))?;
        let key = headers.filled("Idempotency-Key").map(|key| key.text());
        let key = match key {
            Some(key) => Some(or_python(key)?),
            None => None,
        };
        let end = async {
            match key {
                // The owner of all chats knows a request by itself.
                Some(key) if !has_authority(call) => {
                    let key = format!("{}\0{}\0{key}", client(call).await?, self.route);
                    let sum = fingerprint(self.body, self.names);
                    Live::name(call, "gateway.platforms.api_server:_idem_cache")
                        .make("get_or_set", json!([key, sum, work]), json!({}))
                        .await
                }
                _ => {
                    Live::name(call, "operator:call")
                        .make("", json!([work]), json!({}))
                        .await
                }
            }
        };
        let error = match end.await {
            Ok(Some(end)) => return Ok(end),
            Ok(None) => HermesError::new("builtins:TypeError", "the agent gave no result"),
            Err(error) if error.is(CANCELLED) => return Err(error.into()),
            Err(error) => error,
        };
        if is_a(call, &error, Object::name(REFUSED)).await {
            return Err(store_refused(call, &error).await.into());
        }
        let kind = error.class_name();
        tracing::error!("Error running agent for {}: {kind}", self.label);
        if *error.field(MUTE) == Value::Bool(true) {
            let named = json!({"err_type": "server_error"});
            return Err(refused(500, "", named).into());
        }
        Err(broken(&text_of(call, &error).await).into())
    }
}

/// The id of the chat, and what the agent knows of it. `given` is the id that the client sent.
async fn find_chat<'a>(
    call: &'a Call,
    given: &str,
    system: Option<&str>,
    chat: &[Value],
) -> Result<(String, History<'a>), Halt> {
    let (_, before) = chat.split_last().unwrap_or_default();
    let history = History::Given(before.to_vec());
    if given.is_empty() {
        let first = chat.iter().find(|message| message["role"] == "user");
        let first = first.map_or_else(|| "".into(), |first| first["content"].clone());
        let profile = or_python(call.need(PROFILE))?;
        let id = session_of(call, system.unwrap_or_default(), &first, profile).await?;
        return Ok((unnamed_session(call, &id).await?, history));
    }
    check_session(call, given).await?;
    let mut id = given.to_owned();
    match continued(call, &mut id).await {
        Ok(Some(saved)) => Ok((id, History::Saved(saved))),
        Ok(None) => Ok((id, history)),
        Err(error) if error.is(CANCELLED) => Err(error.into()),
        Err(error) => {
            let kind = error.class_name();
            tracing::warn!("Failed to load session history for {id}: {kind}");
            Ok((id, History::Given(Vec::new())))
        }
    }
}

async fn answer(call: &Call) -> Result<Value, Halt> {
    refuse_when_full(call).await?;
    let Ok(body) = read_json(call).await? else {
        return Err(refused(400, "Invalid JSON in request body", json!({})).into());
    };
    let messages = match body.get("messages") {
        Some(Value::Array(messages)) if !messages.is_empty() => messages,
        _ => return Err(invalid("Missing or invalid 'messages' field").into()),
    };
    let (system, chat) = chat_messages(messages, true)?;
    let message = chat.last().map(|message| message["content"].clone());
    let message = message.unwrap_or_else(|| "".into());
    if !is_visible(&message) {
        return Err(invalid("No user message found in messages").into());
    }
    let key = json!(chat_key(call).await?);
    let given = header(&or_python(call.need(HEADERS))?, "X-Hermes-Session-Id")?;
    let (session, history) = find_chat(call, &given, system.as_deref(), &chat).await?;
    let own: Value = or_python(call.need(OWN_NAME))?;
    let model = body.get("model").cloned().unwrap_or(own);
    let choice = Choice::read(call, &body, &[session.as_str().into(), key.clone()], &model).await?;
    let own_key = if is_true(&key) {
        key.clone()
    } else {
        session.as_str().into()
    };
    let thread = Live::name(call, "asyncio:to_thread");
    if have_sound(&chat) && !choice.hears(&own_key, &thread).await? {
        chat_messages(messages, false)?;
    }
    // Work in the background can put its result only into a chat that the client can find again.
    let delivery = if given.is_empty() { "" } else { "1" };
    let named = json!({
        "user_message": PlainRef(&message), "conversation_history": history.for_python(),
        "ephemeral_system_prompt": system, "session_id": session, "gateway_session_key": key,
        "session_history_delivery": delivery,
    });
    let mut turn = choice.turn(&body, named);
    turn.extend(owner(call, !given.is_empty()).await?);
    let category = "hermes_notification_category";
    if !given.is_empty() && body.get(category).is_some_and(|name| name == "diagnostic") {
        turn.insert("notification_category".to_owned(), "diagnostic".into());
    }
    let id = Uuid::new_v4().simple().to_string();
    let sent = Sent {
        id: format!("chatcmpl-{}", &id[..29]),
        model,
        created: whole_seconds(or_python(call.need(NOW))?),
        // A client uses the id that it sent, also when the chat goes on with another one.
        session: if given.is_empty() {
            session
        } else {
            given.clone()
        },
        key,
    };
    if as_bool(body.get("stream").unwrap_or_default(), false) {
        return Ok(sent.stream(call, turn).await?);
    }
    let work = part_of(Object::argument("self"), "_run_agent");
    let once = Once {
        body: &body,
        names: &[
            "model",
            "provider",
            "model_options",
            "messages",
            "tools",
            "tool_choice",
            "stream",
            category,
        ],
        route: "chat_completions",
        label: "chat completions",
    };
    let work = json!(Made::by("functools:partial", [work], turn));
    let end = once.run(call, work).await?;
    let (result, usage) = values_of(call, &end).await?;
    let whole = json!(PlainRef(&result));
    let before = history.values().await?;
    let start = turn_start(call, &result, &whole, &message, &before).await?;
    Ok(sent
        .show(call, &result, &usage, !given.is_empty(), start)
        .await?)
}

/// Python counts the time in seconds with a point, and `int` cuts it.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the time has far fewer digits"
)]
pub(super) fn whole_seconds(time: f64) -> i64 {
    time as i64
}

/// What the answer to a request has in it.
struct Sent {
    id: String,
    model: Value,
    created: i64,
    session: String,
    key: Value,
}

impl Sent {
    /// Starts the agent and gives its parts to the client.
    async fn stream(
        &self,
        call: &Call,
        mut turn: Map<String, Value>,
    ) -> Result<Value, HermesError> {
        let own = Live::argument(call, "self");
        let wrong = || HermesError::new("builtins:TypeError", "the agent did not start");
        let queue = Live::name(call, "gateway.platforms.api_server:ThreadSafeAsyncQueue");
        let queue = queue.make("", json!([]), json!({})).await?;
        let queue = queue.ok_or_else(wrong)?;
        let request = Object::argument("request");
        // The client can answer a question of the agent under the id of this answer.
        let args = json!([request, self.id, queue, turn.get("session_id")]);
        let ask = own.make("_register_stream_approval", args, json!({}));
        let ask = ask.await?.ok_or_else(wrong)?;
        let more = json!({
            "on_done": ask.item(1).await?, "tool_start_callback": callback(&queue, TOOL_STARTS),
            "tool_complete_callback": callback(&queue, TOOL_ENDS), "approval_notify_callback": ask.item(0).await?,
            "approval_session_key": self.id, "stop_on_cancel": true,
        });
        turn.extend(more.as_object().cloned().unwrap_or_default());
        let agent = own.make("_spawn_stream_agent", json!([queue]), turn.into());
        let agent = agent.await?.ok_or_else(wrong)?;
        // Not `Live::item`, because that waits for the end of the task.
        let part = |place: u8| {
            json!(Made::by(
                "operator:getitem",
                json!([agent, place]),
                json!({})
            ))
        };
        let args = json!([
            request,
            self.id,
            self.model,
            self.created,
            queue,
            part(0),
            part(1)
        ]);
        let named = json!({"session_id": self.session, "gateway_session_key": self.key});
        own.call("_write_sse_chat_completion", args, named).await
    }

    /// The whole answer. `start` is the place of this turn in the messages of the agent.
    async fn show(
        &self,
        call: &Call,
        result: &Value,
        usage: &Value,
        is_named: bool,
        start: usize,
    ) -> Result<Value, HermesError> {
        let is_mute = result.get(MUTE) == Some(&Value::Bool(true));
        let text = result.get("final_response").filter(|text| is_true(text));
        let text = json!([text.cloned().unwrap_or_else(|| "".into())]);
        let show = "gateway.platforms.api_server:_resolve_media_to_data_urls";
        let text: String = ask(call, show, text).await?;
        let mut end = End::of(result);
        if is_true(&end.error) {
            end.error = without_secrets(call, &end.error, None).await?.into();
        }
        let session = result.get("session_id").filter(|_| !is_named);
        let session = session
            .cloned()
            .unwrap_or_else(|| self.session.as_str().into());
        let mut headers = headers(&session, &self.key);
        let is_well = end.is_complete && !end.is_partial && !end.is_failed;
        if !is_well {
            headers["X-Hermes-Completed"] = "false".into();
            headers["X-Hermes-Partial"] = if end.is_partial { "true" } else { "false" }.into();
        }
        if text.is_empty() && (end.is_failed || end.is_partial) {
            // The program of the client can handle an error. A text about an error looks like an answer.
            let message = if is_mute {
                "".into()
            } else if is_true(&end.error) {
                end.error
            } else {
                "Agent run did not produce a response.".into()
            };
            let message = without_secrets(call, &message, None).await?;
            let state = json!({"completed": end.is_complete, "partial": end.is_partial, "failed": end.is_failed});
            let body = json!({"error": {
                "message": message, "type": "server_error", "param": null, "code": "agent_incomplete", "hermes": state,
            }});
            return Ok(with_headers(&body, 502, &headers));
        }
        let is_out = is_out_of_steps(result);
        let reason = end.reason(false, is_out);
        let mut message = json!({"role": "assistant", "content": if is_mute { "" } else { &text }});
        let thoughts = all_thoughts(result, start);
        if !thoughts.is_empty() && !is_mute {
            message["reasoning_content"] = thoughts.into();
        }
        let mut body = json!({
            "id": self.id, "object": "chat.completion", "created": self.created, "model": self.model,
            "choices": [{"index": 0, "message": message, "finish_reason": reason}], "usage": chat_tokens(usage),
        });
        if !is_well {
            let error = if is_mute {
                "".into()
            } else {
                end.error.clone()
            };
            body["hermes"] = end.details(&error, reason, is_out);
            if is_true(&error) {
                let short = without_secrets(call, &error, Some(200)).await?;
                headers["X-Hermes-Error"] = short.into();
            }
        }
        Ok(with_headers(&body, 200, &headers))
    }
}

/// An answer with a JSON body and headers.
pub(super) fn with_headers(body: &Value, status: u16, headers: &Value) -> Value {
    let named = json!({"status": status, "headers": headers});
    json!(Made::by(
        "aiohttp.web:json_response",
        (PlainRef(body),),
        named
    ))
}
