//! What a client does with its run: it reads the state, answers questions, gives a hint, or stops the run.

use serde_json::{Map, Value, json};

use super::{
    chat::REFUSED,
    completions::has_authority,
    content::flat,
    options::as_bool,
    reply::{refused, store_refused},
    requests::{AUTHORITY, read_json},
    results::fields,
    run_admissions::{Admission, accept_loss, stop},
    run_state::{ENDS, has_grant},
    run_table::event as event_of,
    sessions::body,
};
use crate::gateway::{
    profiles::http::{Halt, Made, Reply, ask, finish, is_a, or_python, part_of, readable, text_of},
    python::{is_true, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, PlainRef, Truth, Tuple},
    },
};

pub(super) const PLACE: &str = ".request.match_info";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.api_server_runs:_handle_get_run",
        &[PLACE],
        |call| {
            Box::pin(async move {
                let run = Run::load(&call, Some("status"), true).await;
                finish(run.map(|run| Reply::new(200, run.state)))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_runs:_handle_run_approval",
        &[PLACE, AUTHORITY],
        |call| Box::pin(async move { finish(approve(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_runs:_handle_run_clarify",
        &[PLACE],
        |call| {
            Box::pin(async move {
                let answer = async {
                    let run = Run::load(&call, Some("approve"), false).await?;
                    let body = body(&call).await?;
                    respond(&call, &run.id, &body, "clarify").await
                };
                finish(answer.await)
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_runs:_handle_steer_run",
        &[PLACE, AUTHORITY],
        |call| Box::pin(async move { finish(steer(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_runs:_handle_stop_run",
        &[PLACE, AUTHORITY],
        |call| Box::pin(async move { finish(end(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_runs:_handle_resolve_unknown_run",
        &[PLACE],
        |call| Box::pin(async move { finish(resolve(&call).await) }),
    ),
];

/// `gateway.platforms.api_server_runs:_run_not_found` of Hermes.
pub(super) fn not_found(id: &str) -> Value {
    let text = format!("Run not found: {id}");
    refused(404, &text, json!({"code": "run_not_found"}))
}

/// The id of the run in the address.
pub(super) fn id(call: &Call) -> Result<String, Halt> {
    let place: Map<String, Value> = or_python(call.need(PLACE))?;
    let id = place.get("run_id").and_then(Value::as_str);
    Ok(or_python(id)?.to_owned())
}

/// Refuses a client that has no right to the run in the address. A run of another client looks like no run.
pub(super) async fn allowed(call: &Call, right: Option<&str>) -> Result<String, Halt> {
    let own = Live::argument(call, "self");
    let request = Object::argument("request");
    let refusal = match right {
        Some(right) => {
            let right = json!({"permission": right});
            own.call_named("_check_run_auth", json!([request]), right)
                .await
        }
        // A room member cannot do it.
        None => own.call("_check_auth", json!([request])).await,
    };
    let refusal: Value = refusal?;
    if !refusal.is_null() {
        return Err(refusal.into());
    }
    let id = id(call)?;
    let args = json!([request, id]);
    let Truth(is_own) = own.call("_request_owns_run", args).await?;
    if is_own {
        Ok(id)
    } else {
        Err(not_found(&id).into())
    }
}

/// A run that the client may use.
struct Run<'a> {
    id: String,
    state: Value,
    /// They are only in the process that runs the turn itself.
    agent: Option<Live<'a>>,
    task: Option<Live<'a>>,
}

impl<'a> Run<'a> {
    /// `or_alive` takes a run that works but has no state.
    /// `gateway.platforms.api_server_runs:_load_owned_run` of Hermes.
    async fn load(call: &'a Call, right: Option<&str>, or_alive: bool) -> Result<Self, Halt> {
        let id = allowed(call, right).await?;
        let own = Live::argument(call, "self");
        let agent = own.later("_active_run_agents.get", json!([id])).await?;
        let task = own.later("_active_run_tasks.get", json!([id])).await?;
        let read = json!([Object::argument("request"), id]);
        let Plain(state) = readable(own.call("_durable_run_status", read).await)?;
        let mut state = Some(state).filter(|state| !state.is_null());
        if state.is_none() && or_alive && (agent.is_some() || task.is_some()) {
            let new = own.call("_set_run_status", json!([id, "running"]));
            state = Some(new.await?);
        }
        let state = state.ok_or_else(|| not_found(&id))?;
        Ok(Self {
            id,
            state,
            agent,
            task,
        })
    }

    fn is(&self, state: &str) -> bool {
        self.state.get("status").is_some_and(|now| now == state)
    }
}

/// Tells all who watch the run what its client did.
/// `gateway.platforms.api_server_runs:_mark_run_event` of Hermes.
async fn mark(call: &Call, id: &str, event: &str, more: Value) -> Result<(), HermesError> {
    let own = Live::argument(call, "self");
    let state = own.call_named::<Value>(
        "_set_run_status",
        json!([id, "running"]),
        json!({"last_event": event}),
    );
    state.await?;
    let events = own.make("_run_streams.get", json!([id]));
    if let Some(events) = events.await? {
        let event = event_of(id, event, fields(more));
        let put = events.call::<Value>("put_nowait", [event]);
        if let Err(error) = put.await {
            tracing::debug!("a run did not take an event: {}", error.class_name());
        }
    }
    Ok(())
}

/// Gives the answer of the client to the owner of the chat.
/// `gateway.platforms.api_server_runs:_respond_authority_run` of Hermes.
async fn respond(call: &Call, id: &str, body: &Value, kind: &str) -> Result<Value, Halt> {
    let respond = Live::name(
        call,
        "gateway.platforms.api_server_authority_runs:respond_run",
    );
    let args = json!([Object::argument("self"), id, PlainRef(body)]);
    let given = respond.call_named("", args, json!({"kind": kind})).await;
    let given = or_refusal(call, given.map_err(Into::into)).await?;
    Ok(with_id(id, given))
}

/// What the owner of the chat did, or its refusal in the form for a client.
async fn or_refusal(call: &Call, done: Result<Value, Halt>) -> Result<Value, Halt> {
    let Err(Halt::Done(end)) = done else {
        return done;
    };
    match end.into_result() {
        Ok(answer) => Err(answer.into()),
        Err(error) if is_a(call, &error, Object::name(REFUSED)).await => {
            Err(store_refused(call, &error).await.into())
        }
        Err(error) => Err(error.into()),
    }
}

/// The answer with the id of the run. `more` is as Python wrote it, for example with a word from a list of words.
fn with_id(id: &str, more: Value) -> Value {
    let mut body = fields(json!({"run_id": id}));
    body.extend(fields(more));
    json!(Made::by("aiohttp.web:json_response", [body], json!({})))
}

async fn approve(call: &Call) -> Result<Answer, Halt> {
    let run = Run::load(call, Some("approve"), false).await?;
    let id = &run.id;
    let Ok(body) = read_json(call).await? else {
        return Err(refused(400, "Invalid JSON", json!({})).into());
    };
    let is_room = has_grant(call).await?;
    let choice = body.get("choice");
    if has_authority(call) {
        let choice = choice.unwrap_or_default();
        or_python((!choice.is_array() && !choice.is_object()).then_some(()))?;
        if is_room && choice != "once" && choice != "deny" {
            let text = "Room approvals require once or deny";
            return Err(refused(400, text, json!({})).into());
        }
        return Ok(respond(call, id, &body, "approval").await?.into());
    }
    let choice = choice.cloned().unwrap_or_else(|| "".into());
    let read = "approval.gate:canonical_approval_choice";
    let choice: String = ask(call, read, json!([Plain(choice)])).await?;
    let request = body.get("request_id").unwrap_or_default();
    let is_wrong = |request: &str| request.is_empty() || request.chars().count() > 256;
    let request = strip(request.as_str().unwrap_or_default());
    // A room member answers one question, and its answer is for no other question.
    let choices: &[&str] = if is_room {
        &["deny", "once"]
    } else {
        &["always", "deny", "once", "session"]
    };
    let is_all = ["all", "resolve_all"]
        .iter()
        .any(|name| as_bool(body.get(*name).unwrap_or_default(), false));
    let own = Live::argument(call, "self");
    let chat: Value = own.call("_run_approval_sessions.get", json!([id])).await?;
    let no =
        |status, text: &str, code: &str| Halt::from(refused(status, text, json!({"code": code})));
    if body.get("request_id").is_some_and(|id| !id.is_null()) && is_wrong(request) {
        let text = "Approval request_id is invalid.";
        return Err(no(400, text, "invalid_approval_request"));
    }
    if !choices.contains(&choice.as_str()) {
        let choices = choices.join(", ");
        let text = format!("Invalid approval choice; expected one of: {choices}");
        return Err(no(400, &text, "invalid_approval_choice"));
    }
    if is_room && is_all {
        let text = "Room approvals can resolve only one exact request";
        return Err(no(400, text, "invalid_approval_scope"));
    }
    if is_room && request.is_empty() {
        let text = "Room approvals require the exact request_id.";
        return Err(no(400, text, "approval_request_required"));
    }
    if !is_true(&chat) {
        let text = format!("Run has no active approval session: {id}");
        return Err(no(409, &text, "approval_not_active"));
    }
    let named =
        json!({"resolve_all": is_all, "request_id": Some(request).filter(|id| !id.is_empty())});
    let answer = Live::name(call, "approval.gate:resolve_gateway_approval");
    let count: i64 = match answer.call_named("", json!([chat, choice]), named).await {
        Ok(count) => count,
        Err(error) => {
            let kind = error.class_name();
            tracing::error!("[api_server] approval resolution failed for run {id}: {kind}");
            return Err(refused(500, &text_of(call, &error).await, json!({})).into());
        }
    };
    if count <= 0 {
        let text = format!("Run has no pending approval: {id}");
        return Err(no(409, &text, "approval_not_pending"));
    }
    let mut more = fields(json!({"choice": choice}));
    if !request.is_empty() {
        more.insert("request_id".to_owned(), request.into());
    }
    more.insert("resolved".to_owned(), count.into());
    mark(call, id, "approval.responded", more.clone().into()).await?;
    let mut body = fields(json!({"object": "hermes.run.approval_response", "run_id": id}));
    body.extend(more);
    Ok(Reply::new(200, body.into()).into())
}

/// Gives a hint to the agent while it works.
async fn steer(call: &Call) -> Result<Reply, Halt> {
    let Run {
        id,
        state,
        mut agent,
        ..
    } = Run::load(call, None, false).await?;
    let own = Live::argument(call, "self");
    let late = || {
        let text = format!("Run is not currently accepting steer input: {id}");
        Halt::from(refused(
            409,
            &text,
            json!({"code": "run_not_accepting_steer"}),
        ))
    };
    let mut admitted = None;
    if has_authority(call) {
        admitted = Admission::of(call, &own, &id).await?;
        let stops = own.call("_stopping_run_ids.__contains__", json!([id]));
        if stops.await? {
            admitted = None;
        }
        agent = None;
    }
    // A run that stops still has its agent, so the state decides.
    let is_running = state.get("status").is_some_and(|now| now == "running");
    if !is_running || (admitted.is_none() && !can_steer(call, agent.as_ref()).await?) {
        return Err(late());
    }
    let body = body(call).await?;
    let text = ["input", "message", "text"].map(|name| body.get(name));
    let text = text.into_iter().flatten().find(|text| is_true(text));
    let text = flat(text.unwrap_or(&"".into()));
    let text = strip(&text);
    if text.is_empty() {
        let text = "Missing non-empty steer text; expected 'input', 'message', or 'text'.";
        return Err(refused(400, text, json!({"code": "invalid_steer_input"})).into());
    }
    if let Some(admitted) = &admitted {
        let (now, is_kept) = admitted.steer(call, text).await?;
        if is_kept {
            return accepted(call, &id, Some(admitted)).await;
        }
        agent = now;
        if !can_steer(call, agent.as_ref()).await? {
            return Err(late());
        }
    }
    let steer = json!([Made::by(
        "operator:call",
        json!([part_of(&agent, "steer"), text]),
        json!({})
    )]);
    match ask(call, "builtins:bool", steer).await {
        Ok(true) => accepted(call, &id, admitted.as_ref()).await,
        Ok(false) => {
            let text = format!("Run did not accept steer text: {id}");
            Err(refused(409, &text, json!({"code": "steer_not_accepted"})).into())
        }
        Err(error) => {
            let kind = error.class_name();
            tracing::error!("[api_server] steer failed for run {id}: {kind}");
            let text = text_of(call, &error).await;
            Err(refused(500, &text, json!({"code": "steer_failed"})).into())
        }
    }
}

async fn can_steer(call: &Call, agent: Option<&Live<'_>>) -> Result<bool, HermesError> {
    match agent {
        Some(agent) => ask(call, "builtins:hasattr", json!([agent, "steer"])).await,
        None => Ok(false),
    }
}

async fn accepted(call: &Call, id: &str, admitted: Option<&Admission<'_>>) -> Result<Reply, Halt> {
    if let Some(admitted) = admitted {
        admitted.has_person(call).await?;
    }
    mark(call, id, "run.steered", json!({"accepted": true})).await?;
    let body = json!({"object": "hermes.run.steer", "run_id": id, "accepted": true});
    Ok(Reply::new(200, body))
}

async fn end(call: &Call) -> Result<Reply, Halt> {
    let run = Run::load(call, Some("stop"), true).await?;
    let id = &run.id;
    let own = Live::argument(call, "self");
    // Another program can have the chat open and run the turn there. Then only the task here can stop.
    let is_elsewhere = run.task.is_some() && run.state.get("delivery_id").is_some_and(is_true);
    if has_authority(call) && !is_elsewhere {
        let state = or_refusal(call, stop(call, &own, id).await).await?;
        return Ok(Reply::new(200, state));
    }
    if ENDS.iter().any(|end| run.is(end)) {
        return Ok(Reply::new(200, run.state));
    }
    if run.agent.is_none() && run.task.is_none() {
        let text = format!("Run is not active in this gateway process: {id}");
        return Err(refused(409, &text, json!({"code": "run_not_active"})).into());
    }
    let named = json!({"last_event": "run.stopping"});
    own.call_named::<Value>("_set_run_status", json!([id, "stopping"]), named)
        .await?;
    own.call::<Value>("_stopping_run_ids.add", json!([id]))
        .await?;
    if let Some(agent) = &run.agent {
        let stop = "gateway.platforms.api_server:request_hard_interrupt";
        let args = json!([agent, "Stop requested via API"]);
        if let Err(error) = ask::<Value>(call, stop, args).await {
            tracing::debug!("the agent of a run did not stop: {}", error.class_name());
        }
        // Only the programs that this run started.
        let end = "gateway.platforms.api_server:_reap_disconnected_agent_processes";
        let named = json!({"source": "api_server_run_stop"});
        Live::name(call, end)
            .call_named::<Value>("", json!([agent]), named)
            .await?;
    }
    Ok(Reply::new(200, json!({"run_id": id, "status": "stopping"})))
}

/// The client accepts that nobody knows how the run ended.
async fn resolve(call: &Call) -> Result<Value, Halt> {
    let id = Run::load(call, Some("stop"), false).await?.id;
    let request = Live::argument(call, "request");
    let body = match request.call("json", json!([])).await {
        Ok(Plain(body)) => body,
        // Python can read a text that Rust cannot hold.
        Err(error) if error.is("builtins:RuntimeError") => return Err(Halt::ForPython),
        Err(error) => {
            // The text is no JSON.
            let known = ["builtins:ValueError", "builtins:LookupError"].map(Object::name);
            let items = known.to_vec();
            if !is_a(call, &error, Tuple { items }).await {
                return Err(error.into());
            }
            Value::Null
        }
    };
    let own = Live::argument(call, "self");
    let receipt = or_refusal(call, accept_loss(call, &own, &id, &body).await).await?;
    Ok(with_id(&id, receipt))
}
