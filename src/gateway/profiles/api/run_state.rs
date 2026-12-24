//! The state of a run: what its client reads, and who the client is.

use base16ct::lower;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{completions::PROFILE, results::fields, run_admissions::show};
use crate::gateway::{
    profiles::http::{Halt, ask, finish, or_python, readable, tell},
    python::{is_true, str_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, PlainRef, Truth, Tuple},
    },
};

const PATH: &str = ".request.path";
const METHOD: &str = ".request.method";
/// The states of a run that is over.
pub(super) const ENDS: [&str; 4] = ["completed", "failed", "cancelled", "interrupted"];

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.api_server_runs:terminal_run_status",
        &[],
        |call| {
            let Plain(result) = call.get("result")?;
            let (status, fields) = status_of(&result);
            Answer::of(&Tuple {
                items: (status, Plain(fields.into())),
            })
        },
    ),
    // `gateway.platforms.api_server:APIServerAdapter._run_idempotency_scope` of Hermes is only a call of this one.
    Rule::flow(
        "gateway.platforms.api_server_runs:_run_idempotency_scope",
        &[PROFILE, PATH, METHOD],
        |call| Box::pin(async move { finish(scope(&call).await) }),
    ),
    Rule::plain(
        "gateway.platforms.api_server_runs:room_run_scope",
        &[],
        |call| {
            let Plain(claims) = call.get("claims")?;
            Some(room_scope(&claims)?.into())
        },
    ),
    // `gateway.platforms.api_server:APIServerAdapter._check_run_auth` of Hermes is only a call of this one.
    Rule::flow(
        "gateway.platforms.api_server_runs:_check_run_auth",
        &[],
        |call| {
            Box::pin(async move {
                let right: String = call.get("permission")?;
                Some(Answer::result(check(&call, &right).await))
            })
        },
    ),
    // `gateway.platforms.api_server:APIServerAdapter._request_owns_run` of Hermes is only a call of this one.
    Rule::flow(
        "gateway.platforms.api_server_runs:_request_owns_run",
        &[],
        |call| {
            Box::pin(async move {
                let id: String = call.get("run_id")?;
                finish(is_own(&call, &id).await)
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_runs:_owner_alive",
        &[],
        |call| {
            Box::pin(async move {
                let (owner, started) = (call.get("owner_pid")?, call.get("owner_started")?);
                Some(
                    is_alive(&call, owner, started)
                        .await
                        .unwrap_or_default()
                        .into(),
                )
            })
        },
    ),
    // `gateway.platforms.api_server:APIServerAdapter._durable_run_status` of Hermes is only a call of this one.
    Rule::flow(
        "gateway.platforms.api_server_runs:_durable_run_status",
        &[],
        |call| {
            Box::pin(async move {
                let id: String = call.get("run_id")?;
                let state = read(&call, &id).await;
                finish(state.map(|state| json!(state.map(Plain))))
            })
        },
    ),
];

fn sum(text: &str) -> String {
    lower::encode_string(&Sha256::digest(text))
}

/// The state of a run after its turn, and the fields that each last event of a run has.
pub(super) fn status_of(result: &Value) -> (&'static str, Map<String, Value>) {
    let is = |name| result.get(name).is_some_and(is_true);
    let is_stopped = is("interrupted");
    let is_whole = result.get("completed") != Some(&false.into());
    let is_done = !is_stopped && !is("failed") && !is("partial") && is_whole;
    let status = match (is_stopped, is_done) {
        (true, _) => "cancelled",
        (false, true) => "completed",
        (false, false) => "failed",
    };
    let mut more =
        fields(json!({"completed": is_done, "partial": is("partial"), "interrupted": is_stopped}));
    let get = |name| result.get(name).filter(|value| is_true(value));
    if let Some(reason) = get("turn_exit_reason").filter(|_| !is_done) {
        more.insert("turn_exit_reason".to_owned(), str_of(reason).into());
    }
    if let Some(text) = get("pending_steer") {
        // The client sends a text again that came too late for the turn.
        more.insert("pending_steer".to_owned(), text.clone());
    }
    (status, more)
}

/// Who the client is, as a check sum. A run belongs to this name. The key of the client is only in the sum.
async fn scope(call: &Call) -> Result<String, Halt> {
    if has_grant(call).await? {
        let path: String = or_python(call.need(PATH))?;
        let method: String = or_python(call.need(METHOD))?;
        let own = Object::argument("self");
        let request = Object::argument("request");
        let read = Live::name(call, "gateway.platforms.api_server_runs:room_run_claims");
        let named = json!({"permission": right_for(&path, &method)});
        let Plain(claims) = read.call_named("", json!([own, request]), named).await?;
        let keep = "gateway.platforms.api_server_runs:_remember_room_retention";
        ask::<Value>(call, keep, json!([request, PlainRef(&claims)])).await?;
        return or_python(room_scope(&claims));
    }
    let profile: Option<String> = or_python(call.need(PROFILE))?;
    let profile = profile.filter(|name| !name.is_empty());
    let key: Option<String> = tell(call, "self", "_expected_api_key", json!([])).await?;
    let key = key.filter(|key| !key.is_empty());
    Ok(sum(&format!(
        "{}\0{}",
        profile.as_deref().unwrap_or("default"),
        key.as_deref().unwrap_or("unauthenticated-test-listener"),
    )))
}

/// Whether the request has the grant of a room in place of the key.
pub(super) async fn has_grant(call: &Call) -> Result<bool, HermesError> {
    let request = json!([Object::argument("request")]);
    let Truth(has_grant) = tell(call, "self", "_room_grant_token", request).await?;
    Ok(has_grant)
}

/// The right that a room member needs for a request. To accept the loss of a run ends it, as a stop does.
/// `gateway.platforms.api_server_runs:_room_permission_for` of Hermes.
fn right_for(path: &str, method: &str) -> &'static str {
    let is = |end| path.ends_with(end);
    if is("/stop") || is("/resolve-unknown") {
        "stop"
    } else if is("/approval") || is("/clarify") {
        "approve"
    } else if method == "GET" {
        "status"
    } else {
        "dispatch"
    }
}

/// The name of a room member as the owner of its runs.
pub(super) fn room_scope(claims: &Value) -> Option<String> {
    Some(sum(&member(claims)?))
}

/// The name of a room member, which is the same with each of its rights.
fn member(claims: &Value) -> Option<String> {
    let parts = [
        "room_id",
        "home_install_id",
        "authority_gateway_id",
        "authority_epoch",
        "member_id",
        "target_install_id",
        "target_profile",
    ];
    let parts = parts.map(|name| claims.get(name).map(str_of));
    let parts: Option<Vec<_>> = parts.into_iter().collect();
    Some(parts?.join("\0"))
}

/// Refuses a client without the key, or a room member without the right.
async fn check(call: &Call, right: &str) -> Result<Value, HermesError> {
    let request = Object::argument("request");
    if !has_grant(call).await? {
        return tell(call, "self", "_check_auth", json!([request])).await;
    }
    let read = Live::name(call, "gateway.platforms.api_server_runs:room_run_claims");
    let args = json!([Object::argument("self"), request]);
    let claims = read
        .make_named("", args, json!({"permission": right}))
        .await;
    let Err(error) = claims else {
        return Ok(Value::Null);
    };
    let refuse = "gateway.platforms.api_server_runs:_room_grant_error_response";
    let named =
        json!({"_openai_error": Object::name("gateway.platforms.api_server:_openai_error")});
    let refuse = Live::name(call, refuse);
    refuse.call_named("", json!([error]), named).await
}

/// Whether the run belongs to the client. A run without an owner belongs to nobody, because each profile of the
/// gateway has its own key.
async fn is_own(call: &Call, id: &str) -> Result<bool, Halt> {
    let request = json!([Object::argument("request")]);
    let scope: String = tell(call, "self", "_run_idempotency_scope", request).await?;
    let own = Live::argument(call, "self");
    let owner: Value = own.call("_run_owners.get", json!([id])).await?;
    if !owner.is_null() {
        return Ok(owner == scope);
    }
    let args = json!([scope, id]);
    let Truth(is_own) = tell(call, "self", "_run_idempotency_store.owns_run", args).await?;
    if is_own {
        return Ok(true);
    }
    let args = json!([own, id, scope]);
    let Truth(is_own) = ask(call, "gateway.session_api_turn:owns_api_run", args).await?;
    Ok(is_own)
}

/// Whether the process that started a run still works. Another process can have the same number later.
async fn is_alive(call: &Call, owner: i64, started: i64) -> Result<bool, HermesError> {
    if owner <= 0 {
        return Ok(false);
    }
    let Truth(is_there) = ask(call, "gateway.status:_pid_exists", json!([owner])).await?;
    if !is_there || started == 0 {
        return Ok(is_there);
    }
    let now: Option<i64> = ask(
        call,
        "gateway.status:get_process_start_time",
        json!([owner]),
    )
    .await?;
    let args = json!([started, now.unwrap_or_default()]);
    let Truth(is_same) = ask(call, "gateway.status:start_time_fingerprints_match", args).await?;
    Ok(is_same)
}

/// The state of a run for its client. A run whose process ended without a result is interrupted.
async fn read(call: &Call, id: &str) -> Result<Option<Value>, Halt> {
    let own = Live::argument(call, "self");
    let shown = show(call, &own, id).await?;
    let Plain(known) = readable(own.call("_run_statuses.get", json!([id])).await)?;
    if !shown.is_null() {
        // The owner of the chat does not know what the client asked for.
        let mut state = fields(json!({"object": "hermes.run"}));
        for name in ["model", "runtime", "created_at"] {
            if let Some(value) = known.get(name) {
                state.insert(name.to_owned(), value.clone());
            }
        }
        state.extend(fields(shown));
        return Ok(Some(state.into()));
    }
    let request = json!([Object::argument("request")]);
    let scope = tell::<String>(call, "self", "_run_idempotency_scope", request.clone());
    let until = "gateway.platforms.api_server_runs:_room_retention_until";
    if !known.is_null() {
        if own
            .call("_run_idempotency_ids.__contains__", json!([id]))
            .await?
        {
            let args = json!([scope.await?, id, ask::<f64>(call, until, request).await?]);
            tell::<Value>(
                call,
                "self",
                "_run_idempotency_store.extend_retention",
                args,
            )
            .await?;
        }
        return Ok(Some(known));
    }
    let scope = scope.await?;
    let named = json!({"retention_until": ask::<f64>(call, until, request).await?});
    let find = "_run_idempotency_store.status_for_run";
    let Plain(saved) = readable(own.call_named(find, json!([scope, id]), named).await)?;
    if saved.is_null() {
        return Ok(None);
    }
    let mut state = or_python(saved.get("status").and_then(Value::as_object))?.clone();
    let is_over = state.get("status").and_then(Value::as_str);
    let number = |name| saved.get(name).and_then(Value::as_i64).unwrap_or_default();
    if !is_over.is_some_and(|state| ENDS.contains(&state))
        && !is_alive(call, number("owner_pid"), number("owner_started"))
            .await
            .unwrap_or_default()
    {
        let now: f64 = ask(call, "time:time", json!([])).await?;
        state.extend(fields(json!({
            "status": "interrupted", "error": "The gateway restarted before this run settled.",
            "last_event": "run.interrupted", "updated_at": now,
        })));
        let args = json!([id, state]);
        tell::<Value>(call, "self", "_run_idempotency_store.update_status", args).await?;
    }
    for (table, value) in [
        ("_run_statuses", json!(state)),
        ("_run_owners", scope.into()),
    ] {
        let set = format!("{table}.__setitem__");
        own.call::<Value>(&set, json!([id, value])).await?;
    }
    own.call::<Value>("_run_idempotency_ids.add", json!([id]))
        .await?;
    Ok(Some(state.into()))
}
