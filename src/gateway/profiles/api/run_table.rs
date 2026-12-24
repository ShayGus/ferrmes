//! The runs of this process. Each run has a state that its client can read, a stream of events, and an owner. All
//! these are in tables of the listener, and the key is the id of the run.

use serde_json::{Map, Value, json};

use super::run_state::{ENDS, has_grant};
use crate::gateway::{
    profiles::http::{Halt, Made, all_of, ask, finish, later, or_python, part_of, tell, together},
    python::{is_true, str_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Set, Truth, Tuple},
    },
};

const ENDS_AT: &str = "_run_shutdown_requested_at";
const LONGEST_EVENTS: &str = "_RUN_STREAM_TTL";
const LONGEST_STATE: &str = "_RUN_STATUS_TTL";
/// With one of these changes, the state also goes to the disk.
const KEPT: [&str; 6] = [
    "output",
    "error",
    "usage",
    "pending_steer",
    "session_id",
    "shutdown_requested_at",
];
/// The places of the events of a run.
const EVENTS: [&str; 2] = ["_run_streams", "_run_streams_created"];

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.api_server_runs:_run_event",
        &[],
        |call| {
            let (id, name): (String, String) = (call.get("run_id")?, call.get("name")?);
            Some(event(&id, &name, call.get("fields")?).into())
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_runs:_initialize_run_state",
        &[],
        |call| Box::pin(async move { Some(new(&call).await.unwrap_or_else(Answer::raises)) }),
    ),
    Rule::plain(
        "gateway.platforms.api_server_runs:_http_routes",
        &[],
        |_| {
            let route = |method: &str, path: &str, work: &str| {
                let work = part_of(Object::argument("self"), work);
                json!(Tuple {
                    items: (method, format!("/v1/runs{path}"), work)
                })
            };
            Some(Answer::from(json!([
                route("POST", "", "_handle_runs"),
                route("GET", "/{run_id}", "_handle_get_run"),
                route("GET", "/{run_id}/events", "_handle_run_events"),
                route("POST", "/{run_id}/approval", "_handle_run_approval"),
                route("POST", "/{run_id}/clarify", "_handle_run_clarify"),
                route("POST", "/{run_id}/steer", "_handle_steer_run"),
                route(
                    "POST",
                    "/{run_id}/resolve-unknown",
                    "_handle_resolve_unknown_run"
                ),
                route("POST", "/{run_id}/stop", "_handle_stop_run"),
            ])))
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_runs:_uses_room_run_auth",
        &[".request.path"],
        |call| {
            Box::pin(async move {
                let path: String = call.need(".request.path")?;
                if !path.ends_with("/v1/runs") {
                    return Some(false.into());
                }
                Some(Answer::result(has_grant(&call).await))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_runs:_remember_room_retention",
        &[],
        |call| Box::pin(async move { finish(keep_until(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_runs:_room_retention_until",
        &[],
        |call| Box::pin(async move { Some(Answer::result(kept_until(&call).await)) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_runs:_close_run_idempotency_store",
        &["name"],
        |call| {
            Box::pin(async move {
                let close = async {
                    let own = Live::argument(&call, "self");
                    match own.child("_run_idempotency_store").await? {
                        Some(store) => store.call::<Value>("close", ()).await,
                        None => Ok(Value::Null),
                    }
                };
                match close.await {
                    Err(error) if error.is_cancel() => return Some(Answer::raises(error)),
                    Err(error) => {
                        let name: String = call.need("name").unwrap_or_default();
                        let kind = error.class_name();
                        tracing::debug!("Failed to close run idempotency store for {name}: {kind}");
                    }
                    Ok(_) => {}
                }
                Some(Value::Null.into())
            })
        },
    ),
    // `gateway.platforms.api_server:APIServerAdapter._set_run_status` of Hermes is only a call of this one.
    Rule::flow(
        "gateway.platforms.api_server_runs:_set_run_status",
        &[ENDS_AT],
        |call| Box::pin(async move { finish(set_state(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_runs:_mark_shutdown_interrupted_runs",
        &[],
        |call| {
            Box::pin(
                async move { Some(Answer::result(interrupt(&call).await.map(|()| Value::Null))) },
            )
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_runs:_mark_shutdown_requested",
        &[ENDS_AT],
        |call| Box::pin(async move { Some(Answer::result(gateway_ends(&call).await)) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_runs:_retire_live_run",
        &[],
        |call| {
            Box::pin(async move {
                let id: String = call.get("run_id")?;
                Some(Answer::result(
                    retire(&call, &id).await.map(|()| Value::Null),
                ))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_runs:_drop_run_transport",
        &[],
        |call| {
            Box::pin(async move {
                let id: String = call.get("run_id")?;
                let done = forget(&call, &id, &EVENTS).await;
                Some(Answer::result(done.map(|()| Value::Null)))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_runs:_unregister_approval_notify",
        &[],
        |call| {
            Box::pin(async move {
                let key: Value = call.get("approval_session_key")?;
                let done = without_questions(&call, &key).await;
                Some(Answer::result(done.map(|()| Value::Null)))
            })
        },
    ),
    // `gateway.platforms.api_server:APIServerAdapter._release_run_owner_if_forgotten` of Hermes is only a call of this one.
    Rule::flow(
        "gateway.platforms.api_server_runs:_release_run_owner_if_forgotten",
        &[],
        |call| {
            Box::pin(async move {
                let id: String = call.get("run_id")?;
                let done = release_owner(&call, &id).await;
                Some(Answer::result(done.map(|()| Value::Null)))
            })
        },
    ),
    // `gateway.platforms.api_server:APIServerAdapter._sweep_orphaned_runs` of Hermes is only a call of this one.
    Rule::flow(
        "gateway.platforms.api_server_runs:_sweep_orphaned_runs",
        &[],
        |call| {
            Box::pin(async move {
                let Err(error) = clean_each_minute(&call).await;
                Some(Answer::raises(error))
            })
        },
    )
    .in_step(),
    // `gateway.platforms.api_server:APIServerAdapter._sweep_orphaned_runs_once` of Hermes is only a call of this one.
    Rule::flow(
        "gateway.platforms.api_server_runs:_sweep_orphaned_runs_once",
        &[LONGEST_EVENTS, LONGEST_STATE],
        |call| Box::pin(async move { finish(clean(&call).await.map(|()| Value::Null)) }),
    ),
    Rule::plain(
        "gateway.platforms.api_server:_approval_event_choices",
        &[],
        |call| {
            let given = |name| call.get::<Value>(name).is_some_and(|value| is_true(&value));
            let names = ["smart_denied", "allow_session", "allow_permanent"];
            Some(json!(choices(names.map(given))).into())
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:_approval_request_event",
        &[],
        |call| Box::pin(async move { finish(question(&call).await) }),
    ),
];

fn own(method: &str, args: Value) -> Value {
    later(Object::argument("self"), method, args, json!({}))
}

/// An event for all who watch the run. Python reads the clock when it takes the event.
pub(super) fn event(id: &str, name: &str, more: Map<String, Value>) -> Value {
    let now = Made::by("time:time", json!([]), json!({}));
    let mut event = json!({"event": name, "run_id": id, "timestamp": now});
    if let Value::Object(event) = &mut event {
        event.extend(more);
    }
    event
}

/// The answers that a person can give to a question of the agent.
fn choices([is_denied, for_chat, for_all]: [bool; 3]) -> &'static [&'static str] {
    if is_denied || !for_chat {
        &["once", "deny"]
    } else if for_all {
        &["once", "session", "always", "deny"]
    } else {
        &["once", "session", "deny"]
    }
}

/// A question of the agent as an event. The secrets in the command and in its text do not go out.
async fn question(call: &Call) -> Result<Value, Halt> {
    let id: String = or_python(call.get("run_id"))?;
    let data: Value = call.get("approval_data").unwrap_or_default();
    let mut data = match data {
        Value::Object(data) => data,
        data if !is_true(&data) => Map::new(),
        _ => return Err(Halt::ForPython),
    };
    for name in ["command", "description"] {
        if let Some(text) = data.get_mut(name) {
            let hide = "gateway.run:_redact_approval_command";
            *text = ask(call, hide, json!([text])).await?;
        }
    }
    let is_not = |name| data.get(name) != Some(&Value::Bool(false));
    let is_denied = data.get("smart_denied").is_some_and(is_true);
    let choices = choices([
        is_denied,
        is_not("allow_session"),
        is_not("allow_permanent"),
    ]);
    let mut more: Map<String, Value> = or_python(call.get("fields"))?;
    more.insert("choices".to_owned(), json!(choices));
    if let Value::Object(event) = event(&id, "approval.request", more) {
        data.extend(event);
    }
    Ok(data.into())
}

/// The empty tables of a new listener.
async fn new(call: &Call) -> Result<Answer, HermesError> {
    let store = tell::<Value>(call, "store_factory", "", json!([])).await?;
    let pid: i64 = ask(call, "os:getpid", json!([])).await?;
    // With the time, another process that gets the same number later is not taken for this one.
    let started = "gateway.status:get_process_start_time";
    let started: Result<Option<i64>, _> = ask(call, started, json!([pid])).await;
    let mut answer = Answer::from(Value::Null)
        .changes("self._run_idempotency_store", store)
        .changes("self._run_owner_pid", pid)
        .changes(
            "self._run_owner_started",
            started.ok().flatten().unwrap_or_default(),
        )
        .changes("self._run_shutdown_requested_at", Value::Null);
    let sets = [
        "_run_idempotency_ids",
        "_stopping_run_ids",
        "_shutdown_interrupted_run_ids",
    ];
    for name in sets {
        let empty: Set<String> = Set {
            items: Vec::new(),
            is_frozen: false,
        };
        answer = answer.changes(&format!("self.{name}"), json!(empty));
    }
    let tables = [
        // A streaming run has another id at the owner of all chats while its request waits for the turn.
        "_run_admission_aliases",
        "_run_owners",
        "_run_streams",
        "_run_streams_created",
        "_active_run_agents",
        "_active_run_tasks",
        "_run_statuses",
        "_run_approval_sessions",
    ];
    for name in tables {
        answer = answer.changes(&format!("self.{name}"), json!({}));
    }
    Ok(answer)
}

/// The time when the grant of a room member ends. Its runs stay in the storage until then.
async fn keep_until(call: &Call) -> Result<Value, Halt> {
    let claims: Map<String, Value> = or_python(call.get("claims"))?;
    let ends = ["status_expires_at", "expires_at"].map(|name| claims.get(name));
    let end = ends.into_iter().flatten().find(|end| is_true(end));
    let end = or_python(end.map_or(Some(0.0), Value::as_f64))?;
    let key = Object::name("gateway.platforms.api_server_runs:_ROOM_RETENTION_REQUEST_KEY");
    let kept = tell::<Value>(call, "request", "__setitem__", json!([key, end])).await;
    let Err(error) = kept else {
        return Ok(Value::Null);
    };
    // The request of a test is no dictionary.
    if !["AttributeError", "TypeError"].contains(&error.class_name()) {
        return Err(error.into());
    }
    let request = Live::argument(call, "request");
    request.set("_hermes_room_run_retention_until", end).await?;
    Ok(Value::Null)
}

async fn kept_until(call: &Call) -> Result<f64, HermesError> {
    let request = Live::argument(call, "request");
    let key = Object::name("gateway.platforms.api_server_runs:_ROOM_RETENTION_REQUEST_KEY");
    let end: Option<Value> = match request.call("get", json!([key, 0])).await {
        Err(error) if error.is("builtins:AttributeError") => {
            let end = request.known_field("_hermes_room_run_retention_until");
            end.await?
        }
        end => end?,
    };
    let end = match end.filter(is_true) {
        Some(end) => match end.as_f64() {
            Some(end) => end,
            None => ask(call, "builtins:float", json!([end])).await?,
        },
        None => 0.0,
    };
    Ok(end.max(0.0))
}

/// Changes the state of a run. The result is the same dictionary that all others see.
async fn set_state(call: &Call) -> Result<Value, Halt> {
    let (id, status): (String, String) = (
        or_python(call.get("run_id"))?,
        or_python(call.get("status"))?,
    );
    let mut more: Map<String, Value> = or_python(call.get("fields"))?;
    let is_end = ENDS.contains(&status.as_str());
    let has_news = is_end || KEPT.iter().any(|name| more.contains_key(*name));
    let own_part = Live::argument(call, "self");
    let state = own_part
        .part_of("_run_statuses.get", json!([id, {}]))
        .await?;
    let change = |method: &str, args: Value| later(&state, method, args, json!({}));
    let [now, before, is_kept] = all_of(
        call,
        [
            json!(Made::by("time:time", json!([]), json!({}))),
            change("get", json!(["status"])),
            own("_run_idempotency_ids.__contains__", json!([id])),
        ],
    )
    .await?;
    let created = more.shift_remove("created_at");
    let mut changes = vec![
        change(
            "update",
            json!([{"object": "hermes.run", "run_id": id, "status": status, "updated_at": now}]),
        ),
        change("setdefault", json!(["created_at", created.unwrap_or(now)])),
        change("update", json!([more])),
    ];
    let ends_at: Option<Value> = call.need(ENDS_AT);
    if let Some(ends_at) = ends_at.filter(|at| !at.is_null() && !is_end) {
        changes.push(change(
            "setdefault",
            json!(["shutdown_requested_at", ends_at]),
        ));
    }
    if status != "waiting_for_approval" {
        changes.push(change("pop", json!(["approval", null])));
    }
    changes.push(own("_run_statuses.__setitem__", json!([id, state])));
    together(call, changes).await?;
    let before = Some(before).filter(is_true);
    let is_new = before.is_none_or(|before| str_of(&before) != status);
    if is_true(&is_kept) && (is_new || has_news) {
        let keep = "_run_idempotency_store.update_status";
        match own_part.call::<Value>(keep, json!([id, state])).await {
            Err(error) if error.is_cancel() => return Err(error.into()),
            Err(error) => {
                let kind = error.class_name();
                tracing::error!(
                    "[api_server] failed to persist idempotent run status {id}: {kind}"
                );
            }
            Ok(_) => {}
        }
    }
    Ok(json!(state))
}

/// Tells the end of the gateway to the clients, before the work of the runs ends.
async fn interrupt(call: &Call) -> Result<(), HermesError> {
    let ids: Vec<String> = ask(call, "builtins:list", json!([Object::argument("run_ids")])).await?;
    for id in ids {
        let state = json!({
            "error": "Gateway shutdown interrupted the run.", "last_event": "run.interrupted",
        });
        let own_part = Object::argument("self");
        let calls = vec![
            own("_shutdown_interrupted_run_ids.add", json!([id])),
            later(
                own_part,
                "_set_run_status",
                json!([id, "interrupted"]),
                state,
            ),
        ];
        together(call, calls).await?;
    }
    Ok(())
}

/// Notes in each run that works when the gateway began to end. The result is the number of these runs.
async fn gateway_ends(call: &Call) -> Result<usize, HermesError> {
    let own_part = Live::argument(call, "self");
    let known: Option<Value> = call.need(ENDS_AT);
    let at = if let Some(at) = known.filter(|at| !at.is_null()) {
        at
    } else {
        let now: Value = ask(call, "time:time", json!([])).await?;
        own_part.set(ENDS_AT, &now).await?;
        now
    };
    let all: Map<String, Value> = own_part.call("_run_statuses.copy", ()).await?;
    let mut count = 0;
    for (id, state) in all {
        let status = state.get("status").filter(|status| is_true(status));
        let status = status.map_or_else(|| "running".to_owned(), str_of);
        let has_time = state.get("shutdown_requested_at").is_some();
        if ENDS.contains(&status.as_str()) || has_time {
            continue;
        }
        let named = json!({"shutdown_requested_at": at});
        own_part
            .call_named::<Value>("_set_run_status", (id, status), named)
            .await?;
        count += 1;
    }
    Ok(count)
}

/// Takes the run out of these tables. When it is in no table, it has no owner any more.
/// `gateway.platforms.api_server_runs:_forget_run` of Hermes.
pub(super) async fn forget(call: &Call, id: &str, tables: &[&str]) -> Result<(), HermesError> {
    let remove = |table: &&str| {
        if table.ends_with("_ids") {
            own(&format!("{table}.discard"), json!([id]))
        } else {
            own(&format!("{table}.pop"), json!([id, null]))
        }
    };
    let mut calls: Vec<_> = tables.iter().map(remove).collect();
    calls.push(own("_release_run_owner_if_forgotten", json!([id])));
    together(call, calls).await
}

/// The work of the run is over, so nobody can stop it or answer its questions.
pub(super) async fn retire(call: &Call, id: &str) -> Result<(), HermesError> {
    let tables = [
        "_active_run_agents",
        "_active_run_tasks",
        "_run_approval_sessions",
        "_stopping_run_ids",
        "_shutdown_interrupted_run_ids",
    ];
    forget(call, id, &tables).await
}

/// A run without an owner is for nobody, so the owner stays as long as anything of the run.
async fn release_owner(call: &Call, id: &str) -> Result<(), HermesError> {
    let tables = [
        "_run_statuses",
        "_active_run_agents",
        "_active_run_tasks",
        "_run_streams",
        "_run_approval_sessions",
    ];
    let known = tables.map(|table| own(&format!("{table}.__contains__"), json!([id])));
    let known = all_of(call, known).await?;
    if !known.iter().any(is_true) {
        tell::<Value>(call, "self", "_run_owners.pop", json!([id, null])).await?;
    }
    Ok(())
}

/// Ends all questions of the run, so that no thread waits for an answer.
pub(super) async fn without_questions(call: &Call, key: &Value) -> Result<(), HermesError> {
    if !is_true(key) {
        return Ok(());
    }
    let end = "approval.gate:unregister_gateway_notify";
    match ask::<Value>(call, end, json!([key])).await {
        Err(error) if error.is_cancel() => Err(error),
        _ => Ok(()),
    }
}

async fn clean_each_minute(call: &Call) -> Result<std::convert::Infallible, HermesError> {
    loop {
        ask::<Value>(call, "asyncio:sleep", json!([60])).await?;
        let now = Made::by("time:time", json!([]), json!({}));
        tell::<Value>(call, "self", "_sweep_orphaned_runs_once", json!([now])).await?;
    }
}

/// Forgets old events that nobody reads, and the state of old runs. A run that works stays.
async fn clean(call: &Call) -> Result<(), Halt> {
    let now = match call.get::<Option<f64>>("now").flatten() {
        Some(now) => now,
        None => ask(call, "time:time", json!([])).await?,
    };
    let own_part = Live::argument(call, "self");
    let longest: f64 = or_python(call.need(LONGEST_EVENTS))?;
    let created: Map<String, Value> = own_part.call("_run_streams_created.copy", ()).await?;
    for (id, created) in created {
        let created = created.as_f64().unwrap_or_default();
        if now - created <= longest {
            continue;
        }
        if let Some(events) = own_part.make("_run_streams.get", [&id]).await? {
            let Truth(has_readers) = ask(
                call,
                "builtins:bool",
                json!([part_of(events, "subscribers")]),
            )
            .await?;
            if has_readers {
                continue;
            }
        }
        tracing::debug!("[api_server] sweeping expired run transport {id}");
        let task = own_part.later("_active_run_tasks.get", [&id]).await?;
        forget(call, &id, &EVENTS).await?;
        let is_over = match task {
            Some(task) => task.call("done", ()).await?,
            None => true,
        };
        if is_over {
            let key: Value = own_part.call("_run_approval_sessions.get", [&id]).await?;
            without_questions(call, &key).await?;
            retire(call, &id).await?;
        }
    }
    let longest: f64 = or_python(call.need(LONGEST_STATE))?;
    let all: Map<String, Value> = own_part.call("_run_statuses.copy", ()).await?;
    for (id, state) in all {
        let is_over = state.get("status").is_some_and(|status| {
            ["completed", "failed", "cancelled"].contains(&status.as_str().unwrap_or_default())
        });
        let changed = state.get("updated_at").and_then(Value::as_f64);
        if is_over && now - changed.unwrap_or_default() > longest {
            forget(call, &id, &["_run_statuses", "_run_idempotency_ids"]).await?;
        }
    }
    Ok(())
}
