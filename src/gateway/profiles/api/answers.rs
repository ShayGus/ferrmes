//! `/v1/responses`: a client sends one message, and Hermes keeps the chat. The agent runs in Python.

use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{
    answer_turn::Turn,
    chat::REFUSED,
    completion_stream::{TOOL_ENDS, TOOL_STARTS, values_of},
    completions::{Once, whole_seconds, with_headers},
    content::answer_tokens,
    database::without_tuples,
    events::callback,
    identity::{durable_response_id, with_ids},
    options::as_bool,
    repeats::{Named, Store, answer_again, identity, is_settled, part, with_chat_name},
    reply::{invalid, refused, store_refused},
    requests::{
        AUTHORITY, HEADERS, LONGEST_NAME, OWN_NAME, WITH_ANY_MODEL, chat_key, read_json,
        refuse_when_full,
    },
    response_stream::{COMMENT, MOST_IN_TOOL},
    results::{capped_tools, chat, items, status, without_secrets},
    sessions::headers,
    turn::turn_start,
};
use crate::gateway::{
    profiles::http::{Halt, Made, ask, finish, is_a, or_python, part_of, tell},
    python::is_true,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, PlainRef, Tuple},
    },
};

const PLACE: &str = ".request.match_info";
const NOW: &str = ":time.time()";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.api_server_openai_routes:OpenAICompatRoutesMixin._handle_responses",
        &[
            HEADERS,
            OWN_NAME,
            WITH_ANY_MODEL,
            LONGEST_NAME,
            AUTHORITY,
            MOST_IN_TOOL,
            NOW,
        ],
        |call| Box::pin(async move { finish(answer(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_openai_routes:OpenAICompatRoutesMixin._handle_get_response",
        &[PLACE],
        |call| Box::pin(async move { finish(saved(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_openai_routes:OpenAICompatRoutesMixin._handle_delete_response",
        &[PLACE],
        |call| Box::pin(async move { finish(delete(&call).await) }),
    ),
    Rule::plain(
        "gateway.platforms.api_server_openai_routes:_responses_fingerprint_keys",
        &[],
        |call| {
            let Plain(body) = call.get("body")?;
            Answer::of(&Tuple {
                items: identity(&body),
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_response_admissions:request_binding",
        &[],
        |call| {
            Box::pin(async move {
                let Tuple { items: (_, sum) } =
                    call.get::<Tuple<(String, String)>>("durable_key")?;
                let request = json!([Object::argument("request")]);
                let read = "_parse_session_key_header";
                let key = tell::<Tuple<(Value, Value)>>(&call, "adapter", read, request).await;
                Some(Answer::result(
                    key.map(|key| with_chat_name(&sum, &key.items.0)),
                ))
            })
        },
    ),
];

/// The id in the address, after the check of the key.
async fn id(call: &Call) -> Result<String, Halt> {
    let request = json!([Object::argument("request")]);
    let refusal: Value = tell(call, "self", "_check_auth", request).await?;
    if !refusal.is_null() {
        return Err(refusal.into());
    }
    let place: Map<String, Value> = or_python(call.need(PLACE))?;
    let id = place.get("response_id").and_then(Value::as_str);
    Ok(or_python(id)?.to_owned())
}

fn not_found(id: &str) -> Halt {
    refused(404, &format!("Response not found: {id}"), json!({})).into()
}

async fn saved(call: &Call) -> Result<Value, Halt> {
    let id = id(call).await?;
    let store = Store::of(call).await?;
    let get = part_of(&store.0, "get");
    let saved = store.run(get, vec![json!(id)]).await?;
    let saved = saved.ok_or_else(|| not_found(&id))?;
    // It stays in Python, because nobody here reads it.
    let body = json!([part(&saved, "response")]);
    Ok(json!(Made::by(
        "aiohttp.web:json_response",
        body,
        json!({})
    )))
}

async fn delete(call: &Call) -> Result<Value, Halt> {
    let id = id(call).await?;
    let store = Store::of(call).await?;
    if !is_true(&store.call("delete", vec![json!(id)]).await?) {
        return Err(not_found(&id));
    }
    let body = json!({"id": id, "object": "response", "deleted": true});
    Ok(json!(Made::by(
        "aiohttp.web:json_response",
        [body],
        json!({})
    )))
}

async fn answer(call: &Call) -> Result<Value, Halt> {
    refuse_when_full(call).await?;
    let key = json!(chat_key(call).await?);
    let Ok(body) = read_json(call).await? else {
        return Err(invalid("Invalid JSON in request body").into());
    };
    let refused = |text: &str| Halt::from(refused(400, text, json!({})));
    if body.get("input").is_none_or(Value::is_null) {
        return Err(refused("Missing 'input' field"));
    }
    let is = |name| body.get(name).is_some_and(is_true);
    let as_bool = |name, default| as_bool(body.get(name).unwrap_or_default(), default);
    if is("conversation") && is("previous_response_id") {
        let text = "Cannot use both 'conversation' and 'previous_response_id'";
        return Err(refused(text));
    }
    let is_stream = as_bool("stream", false);
    let named = Named::of(call, &body).await?;
    if let Some(named) = &named
        && let Some(answer) = named.answered(call, &key, is_stream).await?
    {
        return Ok(answer);
    }
    let turn = match Turn::of(call, &body, &key, named.as_ref()).await {
        Ok(turn) => turn,
        Err(Halt::Done(end)) => match end.into_result() {
            Ok(refusal) => return Err(refusal.into()),
            Err(error) if is_a(call, &error, Object::name(REFUSED)).await => {
                return Err(store_refused(call, &error).await.into());
            }
            Err(error) => return Err(error.into()),
        },
        // A message can be in the queue already.
        Err(Halt::ForPython) => return Err(Halt::ForPython),
    };
    let store = Store::of(call).await?;
    let own: Value = or_python(call.need(OWN_NAME))?;
    let mut model = body.get("model").cloned().unwrap_or(own);
    // `gateway.platforms.api_server_openai_routes:_response_identity` of Hermes.
    let (id, created) = if let Some(Named { key, .. }) = &named {
        model = store
            .call("request_model", vec![json!(key), json!(PlainRef(&model))])
            .await?;
        let created = store.call("request_created_at", vec![json!(key)]).await?;
        (durable_response_id(key), created)
    } else {
        let id = Uuid::new_v4().simple().to_string();
        let now = whole_seconds(or_python(call.need(NOW))?);
        (format!("resp_{}", &id[..28]), now.into())
    };
    let sent = Sent {
        id,
        model,
        created,
        key,
        chat: body.get("conversation").cloned().unwrap_or_default(),
        is_saved: as_bool("store", true),
        named,
    };
    if is_stream {
        return Ok(sent.stream(call, turn).await?);
    }
    let work = json!(Made::by("functools:partial", [&turn.work], &turn.named));
    let once = Once {
        body: &body,
        names: &identity(&body),
        route: "responses",
        label: "responses",
    };
    let end = once.run(call, work).await?;
    if let Some(Named { key, .. }) = &sent.named {
        // Another client of the same request can have saved the answer.
        let store = Store::of(call).await?;
        let saved = store.call("get", vec![json!(key)]).await?;
        let saved = without_tuples(saved).unwrap_or_default();
        if is_settled(&saved) {
            return Ok(answer_again(&saved));
        }
    }
    let (result, usage) = values_of(call, &end).await?;
    sent.show(call, &turn, &result, &usage).await
}

/// What the answer to a request has in it.
struct Sent {
    id: String,
    model: Value,
    created: Value,
    /// The name that the client gave to its chat, for the memory of the agent.
    key: Value,
    /// The name of the chat in the store.
    chat: Value,
    is_saved: bool,
    named: Option<Named>,
}

impl Sent {
    /// Starts the agent and gives its parts to the client.
    async fn stream(&self, call: &Call, turn: Turn) -> Result<Value, HermesError> {
        let own = Live::argument(call, "self");
        let wrong = || HermesError::new("builtins:TypeError", "the agent did not start");
        let queue = Live::name(call, "gateway.platforms.api_server:ThreadSafeAsyncQueue");
        let queue = queue.make("", json!([])).await?;
        let queue = queue.ok_or_else(wrong)?;
        let mut named = turn.named;
        let mut add = |name: &str, value: Value| named.insert(name.to_owned(), value);
        add("run_agent", turn.work);
        add("tool_start_callback", callback(&queue, TOOL_STARTS));
        add("tool_complete_callback", callback(&queue, TOOL_ENDS));
        add("interim_assistant_callback", callback(&queue, COMMENT));
        let agent = own.make_named("_spawn_stream_agent", json!([queue]), named.into());
        let agent = agent.await?.ok_or_else(wrong)?;
        // Not `Live::item`, because that waits for the end of the task.
        let part = |place: u8| {
            json!(Made::by(
                "operator:getitem",
                json!([agent, place]),
                json!({})
            ))
        };
        let named = json!({
            "request": Object::argument("request"), "response_id": self.id, "model": PlainRef(&self.model),
            "created_at": self.created, "stream_q": queue, "agent_task": part(0), "agent_ref": part(1),
            "conversation_history": Plain(turn.before.into()), "user_message": Plain(turn.message),
            "instructions": Plain(turn.instructions), "conversation": PlainRef(&self.chat), "store": self.is_saved,
            "session_id": turn.session, "gateway_session_key": self.key,
            "durable_key": self.named.as_ref().map(Named::for_python), "terminal_replay": turn.is_replay,
        });
        own.call_named("_write_sse_responses", json!([]), named)
            .await
    }

    /// The whole answer. It is saved before the client gets its id.
    async fn show(
        &self,
        call: &Call,
        turn: &Turn,
        result: &Value,
        usage: &Value,
    ) -> Result<Value, Halt> {
        let show = "gateway.platforms.api_server:_resolve_media_to_data_urls";
        let text = result.get("final_response").cloned();
        let text = json!([text.unwrap_or_else(|| "".into())]);
        let mut text: Value = ask(call, show, text).await?;
        if !is_true(&text) {
            let nothing = || "(No response generated)".into();
            let error = result.get("error").cloned().unwrap_or_else(nothing);
            text = without_secrets(call, &error, None).await?.into();
        }
        let whole = json!(PlainRef(result));
        let start = turn_start(call, result, &whole, &turn.message, &turn.before).await?;
        let most: i64 = or_python(call.need(MOST_IN_TOOL))?;
        let chat = capped_tools(
            chat(&turn.before, &turn.message, result, start, &text),
            most,
        );
        let session = result
            .get("session_id")
            .filter(|id| id.is_string() && is_true(id));
        // The agent can continue in another chat after it made this one shorter.
        let session = session.unwrap_or(&turn.session).clone();
        let store = Store::of(call).await?;
        let mut output = items(call, result, start).await?;
        if let Some(Named { key, .. }) = &self.named {
            let ids = with_ids(output, &self.id);
            let ids = ids.ok_or_else(|| HermesError::new("builtins:KeyError", "id"))?;
            let ids: Vec<_> = ids.into_iter().map(Plain).collect();
            let sorted = store
                .call("order_output", vec![json!(key), json!(ids)])
                .await?;
            let sorted = without_tuples(sorted).unwrap_or_default();
            output = sorted.as_array().cloned().unwrap_or_default();
        }
        let status = status(result);
        let mut body = json!({
            "id": self.id, "object": "response", "status": status, "created_at": self.created, "model": self.model,
            "output": output, "usage": answer_tokens(usage),
        });
        if status == "failed" {
            let error = result.get("error").filter(|error| is_true(error));
            let nothing = || "The admitted turn failed.".into();
            let error = error.cloned().unwrap_or_else(nothing);
            let message = without_secrets(call, &error, None).await?;
            body["error"] = json!({"code": "agent_error", "message": message});
        }
        let headers = headers(&session, &self.key);
        let kept = json!({
            "response": body, "conversation_history": chat, "instructions": turn.instructions, "session_id": session,
        });
        let kept = self.is_saved.then(|| Tuple {
            items: (json!(self.id), Plain(kept)),
        });
        let replay = self.named.as_ref().map(|named| {
            let data = json!({"fingerprint": named.sum, "response": body, "headers": headers});
            Tuple {
                items: (json!(named.key), Plain(data)),
            }
        });
        if kept.is_some() || replay.is_some() {
            let save = "gateway.platforms.api_server_openai_routes:_store_nonstream_response";
            let args = vec![
                json!(store.0),
                json!(kept),
                json!(replay),
                json!(PlainRef(&self.chat)),
                turn.is_replay.into(),
            ];
            store.run(json!(Object::name(save)), args).await?;
        }
        Ok(with_headers(&body, 200, &headers))
    }
}
