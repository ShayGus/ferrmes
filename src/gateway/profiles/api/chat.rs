//! One turn in a saved chat over HTTP: the checks of the request, the turn and the answer. The agent runs in Python.

use serde_json::{Map, Value, json};

use super::{
    content::{author, message},
    options::wishes,
    reply::refused,
    sessions::{body, existing, headers, keep, refuse_lock},
};
use crate::gateway::{
    profiles::http::{Halt, Made, ask, finish, is_a, or_python, tell, text_of},
    python::{is_true, str_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, Tuple},
    },
};

const PLACE: &str = ".request.match_info";
const OWN_NAME: &str = "_model_name";
const NO_RETRY: &str = "bots.failure_reasons:RETRY_NONE";
const REFUSED: &str = "persistence.core.errors:AuthorityRefusal";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._prepare_session_chat",
        &[PLACE, OWN_NAME],
        |call| {
            Box::pin(async move {
                let items = match prepare(&call).await {
                    Ok(turn) => (turn, Value::Null),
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
        "gateway.platforms.api_server:APIServerAdapter._handle_session_chat",
        &[NO_RETRY],
        |call| Box::pin(async move { finish(turn(&call).await) }),
    ),
];

/// What the agent needs for the turn.
async fn prepare(call: &Call) -> Result<Value, Halt> {
    let request = json!([Object::argument("request")]);
    let read = "_parse_session_key_header";
    let Tuple {
        items: (key, refusal),
    } = tell::<Tuple<(Value, Value)>>(call, "self", read, request).await?;
    if !refusal.is_null() {
        return Err(Halt::Done(Box::new(refusal.into())));
    }
    let (id, session) = existing(call).await?;
    let body = body(call).await?;
    let wrong = |refusal: Value| Halt::Done(Box::new(refusal.into()));
    let content = message(&body, "message").map_err(wrong)?;
    let author = match author(call, &body).await {
        Ok(author) => author,
        Err(error) if is_a(call, &error, Object::name("builtins:ValueError")).await => {
            let text = text_of(call, &error).await;
            return Err(wrong(refused(
                400,
                &text,
                json!({"code": "invalid_author"}),
            )));
        }
        Err(error) => return Err(error.into()),
    };
    let get = |name| body.get(name).filter(|value| is_true(value));
    let prompt = get("system_message").or_else(|| body.get("instructions"));
    let prompt = prompt.cloned().unwrap_or_default();
    if !prompt.is_null() && !prompt.is_string() {
        let code = json!({"code": "invalid_system_message"});
        return Err(wrong(refused(400, "system_message must be a string", code)));
    }
    let own = Object::argument("self");
    let both = json!({"session": Plain(session.clone()), "body": Plain(body.clone())});
    let Plain(choice) = call
        .python(&own, "_effective_session_runtime_request", json!([]), both)
        .await?;
    refuse_lock(call, &choice).await?;
    keep(call, &id, &choice).await?;
    let get = |name| choice.get(name).filter(|value| is_true(value));
    let is_locked = get("require_model_lock").is_some();
    let wish = get("requested").cloned().unwrap_or_else(|| json!({}));
    let mut turn = if is_locked {
        locked(&choice, &wish)
    } else {
        free(call, &session, &body, &id, &key).await?
    };
    let mut add = |name: &str, value: Value| turn.insert(name.to_owned(), value);
    add("user_message", content.clone());
    add("ephemeral_system_prompt", prompt);
    add("session_id", id.clone().into());
    add("gateway_session_key", key.clone());
    add("requested_runtime", wish);
    let source = get("route_source").cloned();
    add("route_source", source.unwrap_or_else(|| "global".into()));
    add("confirmed_runtime_lock", is_locked.into());
    add("turn_author", author);
    // The client reads this chat by its id, so work in the background can put its result there.
    add("session_history_delivery", "1".into());
    Ok(json!({
        "gateway_session_key": key, "session_id": id, "body": Plain(body), "user_message": Plain(content),
        "runtime_request": Plain(choice), "lock_active": is_locked, "run_kwargs": Plain(turn.into()),
    }))
}

/// The model of a chat that must keep it.
fn locked(choice: &Value, wish: &Value) -> Map<String, Value> {
    let mut turn = Map::new();
    let route = choice.get("route").cloned().unwrap_or_default();
    turn.insert("route".to_owned(), route);
    turn.insert("session_model".to_owned(), Value::Null);
    let parts = [
        ("requested_model", wish.get("model")),
        ("requested_provider", wish.get("provider")),
        ("model_options", choice.get("model_options")),
    ];
    for (name, value) in parts {
        if let Some(value) = value.filter(|value| is_true(value)) {
            turn.insert(name.to_owned(), value.clone());
        }
    }
    turn
}

/// The model for one turn: the one of the chat, or else the one of the request.
async fn free(
    call: &Call,
    session: &Value,
    body: &Value,
    id: &str,
    key: &Value,
) -> Result<Map<String, Value>, Halt> {
    let own = Object::argument("self");
    let find =
        async |model: Value| tell::<Plain>(call, "self", "_resolve_route", json!([model])).await;
    let session = json!([Plain(session.clone())]);
    let stored: Value = tell(call, "self", "_stored_session_model", session).await?;
    let Plain(mut route) = find(stored.clone()).await?;
    let is_raw = is_true(&stored) && route.is_null();
    if !is_true(&route) {
        Plain(route) = find(json!(Plain(body.get("model").cloned().unwrap_or_default()))).await?;
    }
    let default: Value = or_python(call.need(OWN_NAME))?;
    let mut turn = wishes(body, default.as_str(), false);
    let named = json!({
        "session_id": id, "gateway_session_key": key, "requested_model": turn.get("requested_model"),
        "requested_provider": turn.get("requested_provider"), "route": Plain(route.clone()),
    });
    let problem: Value = call
        .python(&own, "_request_route_conflict_error", json!([]), named)
        .await?;
    if is_true(&problem) {
        let text = problem.as_str().unwrap_or_default();
        return Err(Halt::Done(Box::new(refused(400, text, json!({})).into())));
    }
    turn.insert("route".to_owned(), route);
    let model = if is_raw { stored } else { Value::Null };
    turn.insert("session_model".to_owned(), model);
    Ok(turn)
}

/// One turn of the agent: its result, and the tokens.
async fn run<'a>(
    call: &'a Call,
    id: &str,
    turn: &Map<String, Value>,
    is_again: bool,
) -> Result<(Live<'a>, Live<'a>), HermesError> {
    let own = Live::argument(call, "self");
    let read = "_conversation_history_for_session";
    let history = own.make(read, json!([id]), json!({})).await?;
    let named = turn
        .iter()
        .map(|(name, value)| (name.clone(), json!(Plain(value.clone()))));
    let mut named: Map<_, _> = named.collect();
    named.insert("conversation_history".to_owned(), json!(history));
    if is_again {
        named.insert("resume_unanswered_turn".to_owned(), true.into());
    }
    let end = own.make("_run_agent", json!([]), named.into()).await?;
    let nothing = || HermesError::new("builtins:TypeError", "the agent gave no result");
    let end = end.ok_or_else(nothing)?;
    let [result, usage] = [end.item(0).await?, end.item(1).await?];
    Ok((result.ok_or_else(nothing)?, usage.ok_or_else(nothing)?))
}

/// The turn. A short trouble of the model gets one more try in the same chat.
async fn run_twice<'a>(
    call: &'a Call,
    id: &str,
    turn: &Map<String, Value>,
) -> Result<(Live<'a>, Live<'a>), HermesError> {
    let (result, usage) = run(call, id, turn, false).await?;
    let action = Live::name(call, "bots.failure_reasons:result_retry_action");
    let action: Value = action.call("", json!([result]), json!({})).await?;
    if Some(action) == call.need(NO_RETRY) {
        return Ok((result, usage));
    }
    run(call, id, turn, true).await
}

async fn turn(call: &Call) -> Result<Answer, Halt> {
    let limit: Value = tell(call, "self", "_concurrency_limited_response", json!([])).await?;
    if !limit.is_null() {
        return Ok(limit.into());
    }
    let request = json!([Object::argument("request")]);
    let Tuple {
        items: (Plain(turn), refusal),
    } = tell::<Tuple<(Plain, Value)>>(call, "self", "_prepare_session_chat", request).await?;
    if !refusal.is_null() {
        return Ok(refusal.into());
    }
    let whole = json!([Plain(turn.clone())]);
    let answer: Value = tell(call, "self", "_answer_through_live_bot_chat", whole).await?;
    if !answer.is_null() {
        return Ok(answer.into());
    }
    let get = |name| turn.get(name).cloned().unwrap_or_default();
    let id = str_of(&get("session_id"));
    let run_with = turn.get("run_kwargs").and_then(Value::as_object);
    let run_with = or_python(run_with)?;
    let (result, usage) = match run_twice(call, &id, run_with).await {
        Ok(end) => end,
        Err(error) if is_a(call, &error, Object::name(REFUSED)).await => {
            let answer = "gateway.platforms.api_server_authority_runs:store_error_response";
            let envelope = Object::name("gateway.platforms.api_server:_openai_error");
            return Ok(ask::<Value>(call, answer, json!([envelope, error]))
                .await?
                .into());
        }
        Err(error) => return Err(error.into()),
    };
    let field = async |name: &str| {
        result
            .call::<Value>("get", json!([name, ""]), json!({}))
            .await
    };
    let newest = Some(field("session_id").await?).filter(is_true);
    let newest = newest.unwrap_or_else(|| id.into());
    let text = "gateway.platforms.api_server:_resolve_media_to_data_urls";
    let text: Value = ask(call, text, json!([field("final_response").await?])).await?;
    let choice = json!([Plain(get("runtime_request")), result, usage]);
    let runtime: Plain = tell(call, "self", "_effective_turn_runtime", choice).await?;
    let status = "gateway.platforms.api_server_openai_routes:_response_status";
    let status: Value = ask(call, status, json!([result])).await?;
    let body = json!({
        "object": "hermes.session.chat.completion", "status": status, "session_id": newest,
        "message": {"role": "assistant", "content": text}, "usage": usage, "runtime": runtime,
    });
    let headers = headers(&newest, &get("gateway_session_key"));
    let answer = Made::by(
        "aiohttp.web:json_response",
        [body],
        json!({"headers": headers}),
    );
    Ok(json!(answer).into())
}
