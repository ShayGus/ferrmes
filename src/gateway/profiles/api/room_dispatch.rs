//! A room on another computer gives a task to its member here. The task is a run in a hidden chat of the member.

use base16ct::lower;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    results::fields,
    room_grants::{error_by, own_catalog, own_install, profile, secret},
};
use crate::gateway::{
    profiles::{
        http::{Halt, Made, ask, finish, is_a, later, or_python, part_of, text_of},
        secrets::is_same,
    },
    python::{is_true, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, PlainRef, Set, Tuple},
    },
};

/// What makes the hidden chat: the same room and member always get the same one.
const PLACE: [&str; 4] = [
    ".dispatch.home_install_id",
    ".dispatch.room_id",
    ".dispatch.member_id",
    ".dispatch.target_profile",
];
/// Only the gateway itself writes these fields, after it checked a grant.
const OWN_FIELDS: [&str; 2] = ["hosted_room_dispatch", "_room_execution_policy"];

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    // `gateway.platforms.api_server:APIServerAdapter._ensure_hosted_member_session` of Hermes is only a call of this one.
    Rule::flow(
        "gateway.platforms.api_server_room_dispatch:_ensure_hosted_member_session",
        &PLACE,
        |call| Box::pin(async move { finish(chat(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_room_dispatch:_room_dispatch_error",
        &[],
        |call| {
            Box::pin(async move {
                let text = ask(&call, "builtins:str", json!([Object::argument("exc")])).await;
                let maker = Object::argument("_openai_error").into();
                Some(Answer::result(
                    text.map(|text: String| refusal(&maker, &text)),
                ))
            })
        },
    ),
    // `gateway.platforms.api_server:APIServerAdapter._normalize_room_dispatch` of Hermes is only a call of this one.
    Rule::flow(
        "gateway.platforms.api_server_room_dispatch:_normalize_room_dispatch",
        &[],
        |call| {
            Box::pin(async move {
                let (body, refusal) = match normalize(&call).await {
                    Ok(Some(body)) => (body, Value::Null),
                    Ok(None) => (Object::argument("body").into(), Value::Null),
                    Err(Halt::Done(refusal)) => match refusal.into_result() {
                        Ok(refusal) => (Object::argument("body").into(), refusal),
                        Err(error) => return Some(Answer::raises(error)),
                    },
                    Err(Halt::ForPython) => return None,
                };
                Answer::of(&Tuple {
                    items: (body, refusal),
                })
            })
        },
    ),
];

fn stopped(text: &str) -> HermesError {
    HermesError::new("builtins:RuntimeError", text)
}

fn wrong(text: &str) -> HermesError {
    HermesError::new("builtins:ValueError", text)
}

/// The chat of a room member. It is only for the room, and its title shows that.
async fn chat(call: &Call) -> Result<Value, Halt> {
    let mut place = Vec::new();
    for name in PLACE {
        place.push(or_python(call.need::<String>(name))?);
    }
    let own = Live::argument(call, "self");
    let store = own.make("_ensure_store_async", json!([]));
    let store = store
        .await?
        .ok_or_else(|| stopped("session database unavailable"))?;
    let runner = json!([part_of(&own, "gateway_runner")]);
    let owner = Live::name(call, "gateway.session_authorities:active_authority");
    if let Some(owner) = owner.make("", runner).await? {
        let own_store = part_of(&owner, "persistence");
        if !ask::<bool>(call, "operator:is_", json!([store, own_store])).await? {
            return Err(stopped("profile_mismatch").into());
        }
        // The user can delete the chat. It stays deleted, and the room gets the next one.
        let find = Object::name("gateway.session_api:hosted_member_session");
        let args = json!([find, own_store, place]);
        let found: Tuple<(Value, String)> = ask(call, "asyncio:to_thread", args).await?;
        let dispatch = Object::argument("dispatch");
        let dispatch = later(dispatch, "as_mapping", json!([]), json!({}));
        let steps = Made::by(
            "gateway.session_api:bind_api_steps",
            json!([owner, found.items.1]),
            json!({"hosted_dispatch": dispatch}),
        );
        let run = Live::name(call, "gateway.session_api:run_steps_off_loop");
        let chat = run.make("", json!([owner, steps])).await?;
        let chat = chat.ok_or_else(|| stopped("there is no chat"))?;
        return Ok(chat.field("session_id").await?);
    }
    let sum = lower::encode_string(&Sha256::digest(place.join("\0")));
    let named = json!({
        "session_id": format!("room_{}", &sum[..32]), "title": format!("Group: {}", place[1]),
    });
    let store = own.make("_store_beside", json!([store])).await?;
    let store = store.ok_or_else(|| stopped("there is no storage"))?;
    let keep = "aio.hosted_rooms.ensure_room_member_session";
    Ok(store.call_named(keep, json!([]), named).await?)
}

/// The room can do something about a changed policy: it asks for a new grant.
fn refusal(maker: &Value, text: &str) -> Value {
    let lower = text.to_lowercase();
    let has = |part| lower.contains(part);
    let (text, code) = if has("execution policy") || has("remote room execution requires") {
        let text = "Room execution policy changed; reauthorization is required.";
        (text, "room_execution_policy_changed")
    } else if has("capability catalog changed") {
        let text = "Room capability catalog changed; reauthorization is required.";
        (text, "room_capability_catalog_changed")
    } else {
        (text, "invalid_room_dispatch")
    };
    error_by(maker, 403, &text.into(), json!({"code": code}))
}

/// Checks a task of a room, and makes the body of a run from it. `None` means that the request is not from a room.
async fn normalize(call: &Call) -> Result<Option<Value>, Halt> {
    let own = Live::argument(call, "self");
    let maker = part_of(Object::argument("_api_server"), "_openai_error");
    let refuse = |status, text: &str, code: &str| {
        Halt::from(error_by(
            &maker,
            status,
            &text.into(),
            json!({"code": code}),
        ))
    };
    let request = json!([Object::argument("request")]);
    let token: Value = own.call("_room_grant_token", request).await?;
    let Plain(body) = or_python(call.get("body"))?;
    let is_map = body.is_object();
    let given = fields(body);
    if !is_true(&token) {
        // With these fields, a client could choose the tools and the rights of the agent.
        if OWN_FIELDS.iter().any(|name| given.contains_key(*name)) {
            let text = "hosted_room_dispatch and _room_execution_policy require a room grant.";
            return Err(refuse(403, text, "room_grant_required"));
        }
        return Ok(None);
    }
    let is_known = |name: &String| ["input", "hosted_room_dispatch"].contains(&&**name);
    if !is_map || !given.keys().all(is_known) {
        let text = "Room dispatch accepts only input and hosted_room_dispatch.";
        return Err(refuse(400, text, "invalid_room_dispatch"));
    }
    let task = given.get("hosted_room_dispatch").unwrap_or_default();
    let input = given.get("input").unwrap_or_default();
    match checked(call, &token, task, input).await {
        Ok(run) => Ok(Some(run)),
        Err(error) if is_a(call, &error, Object::name("builtins:Exception")).await => {
            Err(refusal(&maker, &text_of(call, &error).await).into())
        }
        Err(error) => Err(error.into()),
    }
}

async fn checked(
    call: &Call,
    token: &Value,
    task: &Value,
    input: &Value,
) -> Result<Value, HermesError> {
    let own = Live::argument(call, "self");
    let peer = |name| Live::name(call, &format!("gateway.hosted_room_peer:{name}"));
    let nothing = || wrong("room dispatch is empty");
    let from = "from_mapping";
    let read = peer("HostedMemberDispatch");
    let dispatch = read.make(from, json!([PlainRef(task)])).await?;
    let dispatch = dispatch.ok_or_else(nothing)?;
    let args = json!([secret(), token, dispatch]);
    let named = json!({"permission": "dispatch"});
    peer("verify_room_grant")
        .call_named::<Value>("", args, named)
        .await?;
    let Plain(task) = dispatch.call("as_mapping", json!([])).await?;
    let get = |name| task.get(name).and_then(Value::as_str).unwrap_or_default();
    let variable = part_of(Object::argument("_api_server"), "_api_request_profile");
    let profile = profile(call, &variable).await?;
    let install = own_install(call).await?;
    if get("target_profile") != profile || get("target_install_id") != install {
        let text = "room dispatch target does not match this profile";
        return Err(wrong(text));
    }
    let [_, catalog] = own_catalog(call, &profile, &install).await?;
    let read = peer("GatewayRoomCatalog");
    let catalog = read.make(from, json!([catalog])).await?;
    let catalog = catalog.ok_or_else(nothing)?;
    let policy = part_of(&catalog, "execution_policy");
    let policy = later(policy, "as_mapping", json!([]), json!({}));
    let read = "gateway.hosted_room_execution_policy:RoomExecutionPolicy";
    let policy = Live::name(call, read).make(from, json!([policy])).await?;
    let policy = policy.ok_or_else(nothing)?;
    let policy: Value = policy.call("as_mapping", json!([])).await?;
    let sum = policy.get("policy_digest").and_then(Value::as_str);
    let is_known =
        |sum: &str, name| !sum.is_empty() && is_same(sum.as_bytes(), get(name).as_bytes());
    if !is_known(sum.unwrap_or_default(), "execution_policy_digest") {
        return Err(wrong("room execution policy changed"));
    }
    let sum: String = catalog.field("catalog_digest").await?;
    if !is_known(&sum, "capability_digest") {
        return Err(wrong("room capability catalog changed"));
    }
    let prompt = get("prompt");
    let known = Set {
        items: vec![None, Some(prompt)],
        is_frozen: false,
    };
    if !ask::<bool>(call, "operator:contains", json!([known, PlainRef(input)])).await? {
        return Err(wrong("room dispatch input does not match its prompt"));
    }
    let count = task.get("execution_generation").unwrap_or_default();
    let expected = format!("room:{}:{count}", get("task_id"));
    let headers = Live::argument(call, "request");
    let key = json!(["Idempotency-Key", ""]);
    let key: String = headers.call("headers.get", key).await?;
    if strip(&key) != expected {
        return Err(wrong("room dispatch idempotency key is invalid"));
    }
    let chat = own.call::<Value>("_ensure_hosted_member_session", json!([dispatch]));
    Ok(json!({
        "input": prompt, "session_id": chat.await?, "hosted_room_dispatch": PlainRef(&task),
        "_room_execution_policy": policy,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_room_sees_why_it_must_ask_for_a_new_grant() {
        let code = |text| {
            let refusal = refusal(&Value::Null, text).to_string();
            let codes = [
                "room_execution_policy_changed",
                "room_capability_catalog_changed",
                "invalid_room_dispatch",
            ];
            codes.into_iter().find(|code| refusal.contains(code))
        };
        let changed = Some("room_execution_policy_changed");
        assert_eq!(code("room Execution Policy changed"), changed);
        assert_eq!(
            code("remote room execution requires manual or smart approvals"),
            changed
        );
        assert_eq!(
            code("room capability catalog changed"),
            Some("room_capability_catalog_changed")
        );
        assert_eq!(code("room grant is missing"), Some("invalid_room_dispatch"));
    }
}
