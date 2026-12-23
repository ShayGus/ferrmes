//! The checks of a request that waits for the agent. The gateway makes them when the request comes, and again when the
//! agent takes it, because the settings can change in between. It is a part of `gateway/session_api_turn.py` of Hermes.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::binding::STORE;
use crate::gateway::{
    profiles::{
        http::{Halt, Word, ask, finish, is_a, later, made, or_python, part_of, refusal},
        secrets::secrets_match,
        served::and_then_always,
    },
    python::{equal, is_true, str_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, PlainRef, Truth, Tuple},
    },
};

macro_rules! turns {
    ($name:literal) => {
        concat!("gateway.session_api_turn:", $name)
    };
}

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(turns!("api_settings"), &[], |call| {
        Box::pin(async move { Some(Answer::result(settings(&call).await)) })
    }),
    Rule::flow(turns!("check_api_turn"), &[], |call| {
        Box::pin(async move { finish(check(&call).await) })
    }),
    Rule::plain(turns!("_valid_owner_scope"), &[], |call| {
        // Something that is no value of JSON is no scope either.
        let Plain(scope) = call.get("value").unwrap_or_default();
        Some(owner_scope(&scope).is_some().into())
    }),
    Rule::flow(turns!("api_session_vars"), &[], |call| {
        Box::pin(async move { Some(Answer::result(for_agent(&call).await)) })
    }),
    Rule::flow(turns!("check_api_settings"), &[], |call| {
        Box::pin(async move { finish(check_settings(&call).await) })
    }),
    Rule::flow(turns!("schedule_orphan"), &[], |call| {
        Box::pin(async move { Some(Answer::result(start_without_client(&call).await)) })
    }),
    Rule::flow(turns!("owns_api_run"), &[], |call| {
        Box::pin(async move { Some(Answer::result(is_owner(&call).await)) })
    }),
    Rule::flow(turns!("recover_api_turns"), &[], |call| {
        Box::pin(async move { Some(Answer::result(start_waiting(&call).await)) })
    }),
    Rule::flow(turns!("recover_authority_api_turns"), &[], |call| {
        Box::pin(async move { Some(Answer::result(start_waiting_of(&call).await)) })
    }),
    Rule::flow(turns!("_settled_api_result"), &[], |call| {
        Box::pin(async move { Some(Answer::result(result(&call).await)) })
    }),
    Rule::flow(turns!("prepare_api_execution"), &[], |call| {
        Box::pin(async move { finish(prepare(&call).await) })
    }),
    Rule::flow(turns!("api_runtime_locked"), &[], |call| {
        Box::pin(async move { Some(Answer::result(with_fixed_model(&call).await)) })
    }),
];

const CHECK: &str = turns!("check_api_turn");
const SETTINGS: &str = turns!("api_settings");
const RESTORE: &str = turns!("restore_api_session");
const TURN: &str = "api_turn_v1";
/// The settings that a request can have.
const KNOWN_SETTINGS: [&str; 11] = [
    "ephemeral_system_prompt",
    "requested_model",
    "requested_provider",
    "model_options",
    "route",
    "session_model",
    "confirmed_runtime_lock",
    "requested_runtime",
    "route_source",
    "room_dispatch",
    "room_execution_policy",
];
const FROM_HISTORY: &str = "session_history_delivery";
/// The parts of a request. `browser_control` is from an earlier version, and it does nothing.
const KNOWN_PARTS: [&str; 9] = [
    "history",
    "settings",
    "turn_author",
    "media",
    "run_owner_scope",
    "browser_control",
    "relay_metadata",
    "resume_unanswered",
    "durable_approvals",
];

/// The mark of the client that owns a run: 64 letters of a check sum. It is no password.
fn owner_scope(value: &Value) -> Option<&str> {
    let is_letter = |letter: u8| matches!(letter, b'0'..=b'9' | b'a'..=b'f');
    value
        .as_str()
        .filter(|scope| scope.len() == 64 && scope.bytes().all(is_letter))
}

fn invalid() -> HermesError {
    refusal("invalid_params", None, None)
}

fn denied() -> HermesError {
    refusal("permission_denied", None, None)
}

async fn store<'a>(call: &'a Call, owner: &Live<'a>) -> Result<Live<'a>, HermesError> {
    Live::name(call, STORE).part_of("", [owner]).await
}

/// The settings of the last request in this chat.
async fn settings(call: &Call) -> Result<Value, HermesError> {
    let store = store(call, &Live::argument(call, "authority")).await?;
    let id: Value = Live::argument(call, "ref").field("session_id").await?;
    let name = format!("gateway.api.settings.v1.{}", str_of(&id));
    let saved: Value = store.call("state_meta.get", [name]).await?;
    Ok(if is_true(&saved) {
        made("json:loads", json!([saved]))
    } else {
        json!({})
    })
}

/// Checks the parts of a saved request. The result is its settings, or nothing if it has none.
fn check_parts(payload: &Value) -> Result<Option<&Value>, Halt> {
    let Some(turn) = payload.get(TURN) else {
        return Ok(None);
    };
    let turn = or_python(turn.as_object())?;
    let is_yes = |name: &str| {
        turn.get(name)
            .is_none_or(|value| *value == Value::Bool(true))
    };
    let history = turn.get("history").ok_or_else(invalid)?;
    let settings = turn.get("settings").ok_or_else(invalid)?;
    let is_right = turn.keys().all(|name| KNOWN_PARTS.contains(&name.as_str()))
        && is_yes("resume_unanswered")
        && is_yes("durable_approvals")
        && turn.get("relay_metadata").is_none_or(Value::is_object)
        && (history.is_null() || history.is_array())
        && turn
            .get("run_owner_scope")
            .is_none_or(|scope| owner_scope(scope).is_some());
    if !is_right {
        return Err(invalid().into());
    }
    let is_known = |name: &String| KNOWN_SETTINGS.contains(&name.as_str()) || *name == FROM_HISTORY;
    if !or_python(settings.as_object())?.keys().all(is_known) {
        return Err(invalid().into());
    }
    Ok(Some(settings).filter(|settings| is_true(settings)))
}

/// Checks a request before the agent takes it. The result is the adapter that sends the answer.
async fn check(call: &Call) -> Result<Value, Halt> {
    let Plain(payload) = or_python(call.get("payload"))?;
    let (owner, place) = (
        Live::argument(call, "authority"),
        Live::argument(call, "ref"),
    );
    let id = part_of(&place, "session_id");
    let chat = owner.part_of("sessions.__getitem__", [&id]).await?;
    let app = json!([
        part_of(&chat, "source.platform"),
        Object::name(turns!("Platform.API_SERVER")),
    ]);
    if ask::<Truth>(call, "operator:eq", app).await?.0 {
        ask::<IgnoredAny>(call, RESTORE, json!([owner, id])).await?;
    }
    let runner = owner.part("runner").await?;
    let source = [part_of(&chat, "source")];
    let ending = || refusal("runtime_draining", None, None);
    let adapter = runner.make("_adapter_for_source", source).await?;
    let adapter = adapter.ok_or_else(ending)?;
    match adapter.child("gateway_runner").await? {
        Some(its) if its.same(&runner).await? => {}
        _ => return Err(ending().into()),
    }
    let settings = match check_parts(&payload)? {
        Some(settings) => json!(PlainRef(settings)),
        None => made(SETTINGS, json!([owner, place])),
    };
    let args = json!([adapter, settings]);
    ask::<IgnoredAny>(call, turns!("check_api_settings"), args).await?;
    Ok(json!(adapter))
}

/// Checks the rights of an agent in a room. The rights of today must be the ones that the room got.
async fn check_settings(call: &Call) -> Result<Value, Halt> {
    let Plain(settings) = or_python(call.get("settings"))?;
    let settings = or_python(settings.as_object())?;
    let get = |name: &str| settings.get(name).filter(|value| !value.is_null());
    let adapter = Object::argument("adapter");
    let rights = get("room_execution_policy");
    let Some(room) = get("room_dispatch") else {
        // Rights without a room would give more than the owner of the gateway allows.
        return match rights {
            Some(_) => Err(denied().into()),
            None => Ok(json!(adapter)),
        };
    };
    let read = Live::name(call, "gateway.hosted_room_peer:HostedMemberDispatch");
    let room = read.part_of("from_mapping", [PlainRef(room)]).await?;
    let computer: Value = room.field("target_install_id").await?;
    let own = "gateway.hosted_rooms:local_authority_gateway_id";
    if ask::<Value>(call, own, json!([])).await? != computer {
        return Err(denied().into());
    }
    let list = "gateway.platforms.api_server_room_grants:_local_room_catalog";
    let list = Live::name(call, list)
        .part_of(
            "",
            json!([adapter, part_of(&room, "target_profile"), computer]),
        )
        .await?;
    let list = read
        .other("gateway.hosted_room_peer:GatewayRoomCatalog")
        .part_of("from_mapping", [list.item(1).await?])
        .await?;
    let sum: Value = list.field("catalog_digest").await?;
    let allowed: Plain = list.call("execution_policy.as_mapping", ()).await?;
    if sum != room.field::<Value>("capability_digest").await?
        || !equal(&allowed.0, rights.unwrap_or(&Value::Null))
    {
        return Err(denied().into());
    }
    Ok(json!(adapter))
}

/// The request that the agent works on now, or nothing for a message from another place.
async fn current(call: &Call) -> Result<Option<Live<'_>>, HermesError> {
    let current = Live::name(call, turns!("api_execution"));
    current.make("get", ()).await
}

async fn setting(current: &Live<'_>, name: &str) -> Result<Value, HermesError> {
    let settings = current.part_of("__getitem__", ["settings"]).await?;
    settings.call("get", [name]).await
}

async fn for_agent(call: &Call) -> Result<Value, HermesError> {
    let Some(current) = current(call).await? else {
        return Ok(json!({}));
    };
    let from = setting(&current, FROM_HISTORY).await?;
    let from = Some(from).filter(is_true).unwrap_or_else(|| json!(""));
    Ok(json!({FROM_HISTORY: from}))
}

/// The request that the agent works on now, if its client fixed the model.
async fn with_fixed_model(call: &Call) -> Result<Value, HermesError> {
    match current(call).await? {
        Some(current) if is_true(&setting(&current, "confirmed_runtime_lock").await?) => {
            Ok(json!(current))
        }
        _ => Ok(Value::Null),
    }
}

/// Starts the work of a request whose client went away while the gateway saved it.
async fn start_without_client(call: &Call) -> Result<Value, HermesError> {
    let admitted = Live::argument(call, "admitted");
    let row = admitted.item(2).await?;
    let row = json!([row, "status"]);
    let state: Value = ask(call, "operator:getitem", row).await?;
    if state == "queued" {
        let owner = admitted.item(0).await?;
        let place = json!([admitted.item(1).await?]);
        let start = later(owner, "_schedule", place, json!({}));
        ask::<IgnoredAny>(call, "builtins:bool", json!([start])).await?;
    }
    Ok(Value::Null)
}

/// Whether the client with this mark started the run. When it is not clear, the answer is no.
async fn is_owner(call: &Call) -> Result<bool, HermesError> {
    let Plain(given) = call.get("owner_scope").unwrap_or_default();
    let Some(given) = owner_scope(&given) else {
        return Ok(false);
    };
    let find = "gateway.platforms.api_server_authority_runs:run_admission";
    let run = ["adapter", "run_id"].map(Object::argument);
    let found = match Live::name(call, find).make("", run).await {
        // Two requests for one run leave the question open.
        Err(error) if is_a(call, &error, refused()).await => return Ok(false),
        found => found?,
    };
    let Some(found) = found else {
        return Ok(false);
    };
    let get = "operator:getitem";
    let turn = made(get, json!([found.item(1).await?, "payload"]));
    let turn = made(get, json!([turn, TURN]));
    let saved = match ask::<Value>(call, get, json!([turn, "run_owner_scope"])).await {
        Err(error) if error.is("builtins:KeyError") || error.is("builtins:TypeError") => {
            return Ok(false);
        }
        saved => saved?,
    };
    Ok(owner_scope(&saved).is_some_and(|saved| secrets_match(saved.as_bytes(), given.as_bytes())))
}

fn refused() -> Object {
    Object::name(turns!("AuthorityRefusal"))
}

/// Starts the requests that waited at the end of the last run of the gateway, for each profile that it serves.
async fn start_waiting(call: &Call) -> Result<Value, HermesError> {
    let adapter = Live::argument(call, "adapter");
    let owners = Live::name(call, "gateway.session_authorities:serving_authorities");
    let owners = owners
        .part_of("", [part_of(&adapter, "gateway_runner")])
        .await?;
    for place in 0..owners.length().await? {
        let owner = owners.item(place).await?;
        // The files and the settings must be the ones of the profile, as its storage is.
        let scope = Live::name(call, "gateway.session_authorities:owner_scope");
        let start = json!([adapter, owner]);
        let start = ask::<Value>(call, turns!("recover_authority_api_turns"), start);
        scope.within("", json!([owner]), start).await?;
    }
    Ok(Value::Null)
}

async fn start_waiting_of(call: &Call) -> Result<Value, HermesError> {
    let owner = Live::argument(call, "authority");
    let store = store(call, &owner).await?;
    let work = async {
        let compact = "gateway.session_api_media:compact_settled_api_payloads";
        ask::<Value>(call, compact, json!([store])).await?;
        let queued = made("builtins:frozenset", json!([["queued"]]));
        let named = json!({"statuses": queued, "principal_id": "api"});
        let ids = later(&store, "admissions.pending_targets", json!([]), named);
        let ids: Vec<String> = ask(call, "builtins:sorted", json!([ids])).await?;
        for id in ids {
            match start_chat(call, &owner, &store, &id).await {
                Err(error) if is_a(call, &error, refused()).await => {
                    let why = "gateway.session_local_recovery:_refused_check";
                    let why: Value = ask(call, why, json!([error])).await?;
                    let why = str_of(&why);
                    tracing::warn!("API session {id} paused: {why}");
                }
                done => done?,
            }
        }
        Ok(Value::Null)
    };
    // This reads the whole storage in a thread of its own. The work before it must not wait for that.
    let end = async {
        let collect = turns!("_collect_unheld_api_images_off_loop");
        let args = json!([store, owner]);
        ask::<Value>(call, collect, args).await.map(drop)
    };
    and_then_always(work, end).await
}

/// Starts the requests of one chat. A request with an unknown end stops the others, because their order counts.
async fn start_chat(
    call: &Call,
    owner: &Live<'_>,
    store: &Live<'_>,
    id: &str,
) -> Result<(), HermesError> {
    let place = Live::name(call, RESTORE)
        .part_of("", json!([owner, id]))
        .await?;
    let named = json!({"session_id": id});
    let rows = later(store, "admissions.list", json!([]), named);
    let rows = Live::name(call, "builtins:list")
        .part_of("", [rows])
        .await?;
    let mut waiting = Vec::new();
    for number in 0..rows.length().await? {
        let row = rows.item(number).await?;
        let row = row.ok_or_else(|| refusal("not_found", None, None))?;
        match row.field::<Word>("status").await?.text().as_str() {
            "unknown" => return Ok(()),
            "queued" => waiting.push(row),
            _ => {}
        }
    }
    for row in waiting {
        let args = json!([owner, place, part_of(row, "payload")]);
        ask::<IgnoredAny>(call, CHECK, args).await?;
    }
    owner.call::<IgnoredAny>("_schedule", [place]).await?;
    Ok(())
}

/// The answer of a request whose work is ready, and how much it used.
async fn result(call: &Call) -> Result<Value, HermesError> {
    let id = Object::argument("admission_id");
    let store = store(call, &Live::argument(call, "authority")).await?;
    let find = Live::name(call, turns!("admission_result"));
    if let Some(saved) = find.make("", json!([store, id])).await? {
        let items =
            ["result", "usage"].map(|name| later(&saved, "__getitem__", json!([name]), json!({})));
        return Ok(json!(Tuple { items }));
    }
    let named = json!({"admission_id": id});
    let row = store.part_of_named("admissions.get", (), named).await?;
    if row.field::<Value>("outcome").await? == "cancelled" {
        let result = json!({"final_response": "", "interrupted": true, "completed": false});
        return Ok(json!(Tuple {
            items: (result, json!({}))
        }));
    }
    Err(refusal("unknown_execution", None, None))
}

/// What the agent needs for a request.
async fn prepare(call: &Call) -> Result<Value, Halt> {
    let Plain(payload) = or_python(call.get("payload"))?;
    let none = Map::new();
    let turn = match payload.get(TURN) {
        None | Some(Value::Null) => None,
        Some(turn) => Some(or_python(turn.as_object())?).filter(|turn| !turn.is_empty()),
    };
    let [owner, place, saved] = ["authority", "ref", "payload"].map(Object::argument);
    let adapter = Live::name(call, CHECK)
        .part_of("", json!([owner, place, saved]))
        .await?;
    let there = |object: Value, name: &str| made("operator:getitem", json!([object, name]));
    let turn_there = there(json!(saved), TURN);
    // Large parts, such as the chat before this message, stay in Python.
    let part = |name: &str| {
        let is_there = turn.is_some_and(|turn| turn.contains_key(name));
        is_there.then(|| there(turn_there.clone(), name))
    };
    let mut content = there(json!(saved), "text");
    if turn.is_some() && payload.get("text").is_some_and(Value::is_array) {
        let media = turn.unwrap_or(&none).get("media");
        let media = media.filter(|media| is_true(media));
        let media = media.map_or_else(|| json!([]), |media| json!(PlainRef(media)));
        let restore = "gateway.session_api_media:restore_api_images";
        content = made(restore, json!([content, media]));
    }
    let is_yes = |name: &str| turn.is_some_and(|turn| turn.get(name).is_some_and(is_true));
    let settings = match turn {
        Some(_) => part("settings").ok_or(Halt::ForPython)?,
        None => made(SETTINGS, json!([owner, place])),
    };
    let chat = json!([part_of(&place, "session_id")]);
    let execution = json!({
        "adapter": adapter,
        "settings": settings,
        "history": part("history"),
        "content": content,
        "turn_author": part("turn_author"),
        "relay_metadata": part("relay_metadata"),
        "resume_unanswered": is_yes("resume_unanswered"),
        "durable_approvals": is_yes("durable_approvals"),
        "live": later(&owner, "sessions.__getitem__", chat, json!({})),
    });
    Ok(execution)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_known_parts_of_a_request_pass() {
        let turn = |more: Value| {
            let mut turn = json!({"history": null, "settings": {"requested_model": "a"}});
            if let (Value::Object(turn), Value::Object(more)) = (&mut turn, more) {
                turn.extend(more);
            }
            let payload = json!({"text": "", TURN: turn});
            check_parts(&payload).map(Option::<&Value>::cloned).ok()
        };
        let known = Some(Some(json!({"requested_model": "a"})));
        for right in [
            json!({}),
            json!({"browser_control": 1, "history": [], "resume_unanswered": true}),
            json!({"run_owner_scope": "0a".repeat(32)}),
        ] {
            assert_eq!(turn(right), known);
        }
        for wrong in [
            json!({"other": 1}),
            json!({"history": "text"}),
            json!({"resume_unanswered": false}),
            json!({"relay_metadata": []}),
            json!({"run_owner_scope": "0A".repeat(32)}),
            json!({"run_owner_scope": "0a"}),
            json!({"settings": {"api_key": "a"}}),
        ] {
            assert_eq!(turn(wrong.clone()), None, "{wrong}");
        }
        assert_eq!(turn(json!({"settings": {}})), Some(None));
        assert!(check_parts(&json!({"text": ""})).is_ok_and(|settings| settings.is_none()));
    }
}
