//! The helper agents of a worker. The gateway makes their chats, and it keeps the list of their work.

use serde_json::{Value, json};

use super::{
    super::tools::{REFUSAL, refusal},
    KEPT,
    request::{Worker, given_params, has_scope, must_serve},
};
use crate::gateway::{
    access::{
        ask::{Done, is_a},
        dictionary::Dictionary,
    },
    busy::made,
    python::whole_number,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple, is_true},
    },
    turn::tools::{attributes, inside, tell},
};

const SAVES: [&str; 4] = ["epoch", "sequence", "operation", "payload"];
const STORE: &str = "gateway.session_persistence:authority_persistence";
const CHILD_STORE: &str = "gateway.session_worker_child:authority_persistence";
const LIMITS: &str = "gateway.session_worker_child:delegation_limits";
const READ: &str = "gateway.session_worker_child:worker_child_request.<locals>.read_limits";
const RESERVE: &str = "gateway.session_worker_child:worker_child_request.<locals>.reserve";
const PROBE: &str = "gateway.session_worker_delegation:_probe";
const SAVE: &str = "gateway.session_worker_delegation:persist_worker_delegation";
const PUBLISH: &str =
    "gateway.session_worker_delegation:worker_delegation_request.<locals>.persist_and_publish";
const PAYLOAD: &str = "persistence.workers.delegations:WorkerDelegationPayload";
const CHILD_PAYLOAD: &str = "gateway.session_worker_child:WorkerDelegationPayload";

/// Why a helper cannot start, and how many can run and how deep.
type Limits = (Value, (i64, i64));

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_worker_child:_limit",
        |_call, section: Value, key: String| async {
            Ok(limit(&Dictionary::or_empty(Some(&section)), &key))
        }
    ),
    flow!(
        LIMITS,
        |call, execution_id: String, session_id: Value| async {
            let owner = Live::argument(call, "authority");
            limits(&owner, &execution_id, session_id).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_worker_child:worker_child_request",
        |call| async {
            let link = Live::argument(call, "connection");
            let worker = Worker::of(&link).await?;
            let store = checked(&worker, &link, CHILD_STORE).await?;
            let known = json!({"authority": worker.owner, "params": given_params()});
            let read = link.callback(READ, known, &[]).await?;
            // The limits come from the settings file, so they are read in another thread.
            let found: Value = link.function("asyncio:to_thread", [read]).await?;
            let known = json!({
                "authority": worker.owner,
                "connection": link,
                "params": given_params(),
                "store": store,
                "found": found,
            });
            let reserve = link.callback(RESERVE, known, &[]).await?;
            store.call::<Value>("aio.call", [reserve]).await
        }
    )
    .keeps(KEPT),
    inner!(READ, |call| async {
        let owner = Live::argument(call, "authority");
        let params: Dictionary = owner.given("params").field("").await?;
        let read = async {
            tell(&owner, "_require_admission_open", ()).await?;
            let args = (
                &owner,
                params.value("execution_id"),
                params.value("session_id"),
            );
            owner.function::<Tuple<(i64, i64)>>(LIMITS, args).await
        };
        match read.await {
            Ok(limits) => Ok((Value::Null, limits.items)),
            Err(error) if is_a(&owner, &error, &[REFUSAL]).await? => {
                Ok((error.field("reason").clone(), (0, 0)))
            }
            Err(error) => Err(error),
        }
    })
    .keeps(KEPT),
    inner!(RESERVE, |call, found: Limits| async {
        reserve(&Live::argument(call, "authority"), found).await
    })
    .keeps(KEPT),
    flow!(
        PROBE,
        |call, worker_pid: Value, worker_birth: Value| async {
            let near = Live::name(call, "psutil:Process");
            let read = async {
                let program = near.part_of("", [&worker_pid]).await?;
                let born = "hermes_cli.process_identity:worker_birth";
                let born: Value = near.function(born, [program]).await?;
                if born.as_f64() != worker_birth.as_f64() {
                    return Ok((Value::Null, Some("permission_denied")));
                }
                let start = "gateway.status:get_process_start_time";
                Ok((near.function(start, [&worker_pid]).await?, None))
            };
            let items = match read.await {
                Err(error) if is_a(&near, &error, &["psutil:Error"]).await? => {
                    (Value::Null, Some("worker_not_live"))
                }
                found => found?,
            };
            Ok(Tuple { items })
        }
    ),
    flow!(SAVE, |call,
                 epoch: Value,
                 execution_id: Value,
                 session_id: Value,
                 generation: Value,
                 sequence: Value,
                 operation: Value,
                 worker_pid: Value,
                 worker_birth: Value| async {
        let store = Live::argument(call, "store");
        let named = json!({
            "epoch": epoch,
            "execution_id": execution_id,
            "session_id": session_id,
            "generation": generation,
            "sequence": sequence,
            "worker_pid": worker_pid,
            "worker_birth": worker_birth,
        });
        save(&store, &operation, named).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_worker_delegation:worker_delegation_request",
        |call| async {
            let link = Live::argument(call, "connection");
            let worker = Worker::of(&link).await?;
            let store = checked(&worker, &link, STORE).await?;
            let known = json!({
                "ref": Object::argument("ref"), "params": given_params(), "store": store,
            });
            let publish = link.callback(PUBLISH, known, &[]).await?;
            store.make("aio.call", [publish]).await
        }
    )
    .keeps(KEPT),
    inner!(PUBLISH, |call| async {
        publish(&Live::argument(call, "store")).await
    })
    .keeps(KEPT),
];

/// The limit of the settings, and at least 1.
fn limit(section: &Dictionary, key: &str) -> i64 {
    let usual = if key == "max_concurrent_children" {
        10
    } else {
        1
    };
    match section.named(key) {
        Some(value) => whole_number(value).map_or(usual, |number| number.max(1)),
        None => usual,
    }
}

/// The limits of the first chat. They come from its own settings, and never from the worker that asks.
async fn limits(owner: &Live<'_>, run: &str, mut chat: Value) -> Done<Tuple<(i64, i64)>> {
    let sign: String = owner
        .other("gateway.session_worker_child:CHILD_SEPARATOR")
        .field("")
        .await?;
    if let Some((root, _)) = run.split_once(&sign) {
        let store = owner.other(CHILD_STORE).part_of("", [owner]).await?;
        let find = "worker_executions.execution_session";
        let named = json!({"execution_id": root});
        let found: Value = store.call_named(find, (), named).await?;
        if !found.is_null() {
            chat = found;
        }
    }
    let chat: Value = owner.call("logical_owner", [chat]).await?;
    let policy = match owner.make("sessions.get", [chat]).await? {
        Some(live) => {
            let args = (inside(owner, "runner"), inside(&live, "source"));
            let find = "gateway.session_policy:policy_for_source";
            owner.made_by(find, args).await?
        }
        None => None,
    };
    let config: Value = if let Some(policy) = policy {
        policy.call("config", [owner]).await?
    } else {
        let find = "gateway.session_policy:profile_config";
        owner.function(find, [owner]).await?
    };
    let config = Dictionary::or_empty(Some(&config));
    let section = Dictionary::or_empty(config.some("delegation"));
    Ok(Tuple {
        items: (
            limit(&section, "max_concurrent_children"),
            limit(&section, "max_spawn_depth"),
        ),
    })
}

/// Checks the worker as for each other row, and gives the storage.
async fn checked<'a>(worker: &Worker<'a>, link: &Live<'a>, store: &str) -> Done<Live<'a>> {
    if !has_scope(&worker.params, &SAVES) {
        return Err(refusal("invalid_params"));
    }
    let store = link.other(store).part_of("", [&worker.owner]).await?;
    let mark = worker.mark(&store).await?;
    worker.may_adopt().await?;
    worker.verify(&store, given_params(), &mark).await?;
    must_serve(&worker.owner).await?;
    Ok(store)
}

/// Makes the chat of a helper. A no is an answer too, because an error would stop all later writes of the turn.
async fn reserve(owner: &Live<'_>, (mut refused, mut limits): Limits) -> Done<Value> {
    if refused.is_null()
        && let Err(error) = tell(owner, "_require_admission_open", ()).await
    {
        if !is_a(owner, &error, &[REFUSAL]).await? {
            return Err(error);
        }
        (refused, limits) = (error.field("reason").clone(), (0, 0));
    }
    let params: Dictionary = owner.given("params").field("").await?;
    let mut named = Dictionary::default();
    for key in [
        "epoch",
        "execution_id",
        "session_id",
        "generation",
        "sequence",
        "profile_id",
        "pid",
        "birth",
    ] {
        named.put(key, params.value(key));
    }
    let payload = made("operator:getitem", &(given_params(), "payload"));
    named.put("secret", made(CHILD_PAYLOAD, &[payload]));
    named.put(
        "principal",
        inside(&owner.given("connection"), "actor.subject"),
    );
    named.put("max_concurrent_children", limits.0);
    named.put("max_spawn_depth", limits.1);
    named.put("refused", refused);
    let row = owner
        .given("store")
        .part_of_named("worker_executions.reserve_child", (), named.into())
        .await?;
    let Some(child) = row.child("child").await? else {
        return Ok(json!({"refused": row.field::<Value>("refused").await?}));
    };
    let parts = ["session_id", "execution_id", "generation"];
    let [chat, run, count] = attributes(&child, parts).await?;
    Ok(json!({"child": {"session_id": chat, "execution_id": run, "generation": count}}))
}

/// Writes one row about a helper. Each row has a number, so the same row can come two times.
async fn save(store: &Live<'_>, operation: &Value, mut named: Value) -> Done<Value> {
    let name = operation
        .as_str()
        .and_then(|it| it.strip_prefix("delegation."));
    let sent = made(PAYLOAD, &[Object::argument("payload")]);
    let workers = store.part("worker_executions").await?;
    let (method, key) = match name.unwrap_or_default() {
        "dispatch" => {
            let args = (&named["worker_pid"], &named["worker_birth"]);
            let found: Tuple<(Value, Value)> = store.function(PROBE, args).await?;
            let (start, refused) = found.items;
            named["dispatch"] = sent;
            named["owner_started_at"] = start;
            named["probe_refused"] = refused;
            let no: Value = workers.call_named("dispatch_delegation", (), named).await?;
            return Ok(if is_true(&no) {
                json!({"refused": no})
            } else {
                json!({"value": null})
            });
        }
        "read" => {
            named["delegation_id"] = sent;
            let row = workers.part_of_named("read_delegation", (), named).await?;
            let as_dict = "gateway.session_worker_delegation:asdict";
            let row: Value = store.function(as_dict, [row]).await?;
            return Ok(json!({"value": row}));
        }
        "claim" => ("claim_delegation_delivery", "claim"),
        "ack" => ("ack_delegation_delivery", "claim"),
        "drop" => ("drop_delegation_delivery", "claim"),
        "defer" => ("defer_delegation_delivery", "claim"),
        "release" => ("release_delegation_delivery", "claim"),
        "complete" => ("complete_delegation", "completion"),
        "child" => ("record_delegation_child", "child"),
        "unscheduled" => ("withdraw_delegation", "delegation_id"),
        _ => return Err(refusal("invalid_params")),
    };
    named[key] = sent;
    let value: Value = workers.call_named(method, (), named).await?;
    Ok(json!({"value": if key == "claim" { value } else { Value::Null }}))
}

/// Writes the row, and tells the gateway about a helper that ended.
async fn publish<'a>(store: &Live<'a>) -> Done<Option<Live<'a>>> {
    let params: Dictionary = store.given("params").field("").await?;
    let mut named = Dictionary::default();
    for key in [
        "epoch",
        "execution_id",
        "session_id",
        "generation",
        "sequence",
        "operation",
    ] {
        named.put(key, params.value(key));
    }
    named.put(
        "payload",
        made("operator:getitem", &(given_params(), "payload")),
    );
    named.put("worker_pid", params.value("pid"));
    named.put("worker_birth", params.value("birth"));
    let result = store
        .other(SAVE)
        .make_named("", [store], named.into())
        .await?;
    if params.value("operation") == "delegation.complete" {
        let payload = params.value("payload");
        let named = json!({
            "execution_id": params.value("execution_id"),
            "session_id": inside(&store.given("ref"), "session_id"),
            "delegation_id": payload["event"]["delegation_id"],
        });
        let find = "worker_executions.pending_delegation_event";
        if let Some(event) = store.make_named(find, (), named).await? {
            // The event can come two times. The part that sends it takes it only one time.
            let event = made("builtins:dict", &[event]);
            let event = made("operator:or_", &(event, json!({"restored": true})));
            let events = "terminal_backends.process_registry:process_registry.completion_queue";
            store.other(events).make("put", [event]).await?;
        }
    }
    Ok(result)
}
