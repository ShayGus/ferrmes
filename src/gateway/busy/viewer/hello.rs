//! The first request of a client that comes back: what it can do, and where it stopped to read each chat. One answer has
//! all that it missed. A chat that cannot answer has its own error, and the others still answer.

use serde_json::{Map, Value, json};

use crate::gateway::{
    busy::{Step, made, partial, session_of},
    commands::step::{is_a, reason, refusal, wrong},
    delivery::{caught, objects::in_thread},
    python::str_of,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, Tuple, is_true},
    },
};

const REFUSED: &[&str] = &["persistence.core.errors:AuthorityRefusal"];
const REFUSAL: &str = "gateway.session_hello:_ClientWireRefusal";
const WRONG_CLIENT: &str = "tui_gateway.connection_capabilities:ClientCapabilitiesRefused";
const SKILLS_OF: &str = "gateway.session_hello:_apply_capabilities_async";

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_hello:_ClientWireRefusal.__init__",
        |call, message: Value| async {
            let refusal = Live::argument(call, "self");
            let named = json!({"field": refusal.given("field"), "detail": &message});
            let parent = refusal.other(REFUSED[0]);
            parent
                .call_named::<()>("__init__", (&refusal, "invalid_params"), named)
                .await?;
            refusal.set("wire_code", refusal.given("code")).await?;
            refusal.set("wire_message", message).await
        }
    ),
    flow!(
        "gateway.session_hello:_check_known_keys",
        |call, method: Value| async {
            let params = Live::argument(call, "params");
            let all = params.other("tui_gateway.contracts.registry:METHODS");
            let Some(contract) = all.make("get", [method]).await? else {
                return Ok(());
            };
            let check = "tui_gateway.contracts.registry:validate_params";
            let checked = params.other(check).part_of("", (contract, &params)).await?;
            let problem: Value = checked.value(1).await?;
            if problem.is_null() {
                Ok(())
            } else {
                Err(refused(&params, 4000, problem).await?)
            }
        }
    ),
    flow!(
        "gateway.session_hello:_require_interactive",
        |call, method: Value| async {
            let door = Live::argument(call, "connection");
            let is_allowed = "tui_gateway.ws_legacy_fallback:legacy_fallback_allowed";
            let known = (door.child("actor").await?, method);
            if !door.other(is_allowed).says("", known).await? {
                return Err(refusal("permission_denied"));
            }
            Ok(())
        }
    ),
    flow!("gateway.session_hello:handlers", |call| async {
        let door = Live::argument(call, "connection");
        let way = async |name: &str| {
            let way = door.other(&format!("gateway.session_hello:{name}"));
            partial(&door, (way, &door), json!({})).await
        };
        Ok(json!({
            "client.hello": way("hello").await?,
            "client.capabilities": way("capabilities").await?,
            "client.activity": way("activity").await?,
        }))
    }),
    flow!(
        "gateway.session_hello:_apply_capabilities_async",
        |call, params: Value| async {
            let door = Live::argument(call, "transport");
            // The desktop program needs more work at its start. That work reads files, so it runs in a thread.
            let is_desktop = door.other("threading:Event").part_of("", ()).await?;
            let named = json!({"on_desktop_boot": is_desktop.part("set").await?});
            let apply = "tui_gateway.connection_capabilities:apply_client_capabilities";
            let apply = door.other(apply);
            let result: Value = apply.call_named("", (&door, params), named).await?;
            if is_desktop.call("is_set", ()).await? {
                let start = "tui_gateway.server:begin_local_desktop_boot";
                in_thread::<Value>(call, start, json!([])).await?;
            }
            Ok(result)
        }
    ),
    flow!("gateway.session_hello:capabilities", |call| async {
        let door = Live::argument(call, "connection");
        let params = allowed(call, &door, "client.capabilities").await?;
        let transport = door.part("transport").await?;
        match door.function::<Value>(SKILLS_OF, (transport, params)).await {
            Err(error) if is_a(&door, &error, &[WRONG_CLIENT]).await? => {
                let text: Value = door.function("builtins:str", [&error]).await?;
                Err(refused(&door, 4001, text).await?)
            }
            done => done,
        }
    }),
    flow!("gateway.session_hello:activity", |call| async {
        let door = Live::argument(call, "connection");
        let params = allowed(call, &door, "client.activity").await?;
        let transport = door.part("transport").await?;
        let report = "gateway.session_presence:report";
        let problem: Value = door.function(report, (transport, params)).await?;
        if is_true(&problem) {
            return Err(refused(&door, 4001, problem).await?);
        }
        Ok(json!({}))
    }),
    flow!("gateway.session_hello:hello", |call, params: Dict| async {
        hello(call, &params.0).await
    }),
    flow!(
        "gateway.session_hello:_validated_map",
        |call, value: Value, field: String, limit: usize| async { map_of(value, &field, limit) }
    ),
    flow!(
        "gateway.session_hello:_session_replay",
        |call, session_id: Value, last_seen: Value, epoch: Value, profile: Value| async {
            let door = Live::argument(call, "connection");
            missed(&door, &session_id, last_seen, epoch, profile).await
        }
    ),
    flow!(
        "gateway.session_hello:_adopt_before_restore",
        |call| async {
            let near = Live::argument(call, "ref");
            let owner = Live::argument(call, "connection")
                .child("authority")
                .await?;
            let Some(owner) = owner else {
                return Ok(());
            };
            let profile: Option<Value> = owner.known_field("profile_id").await?;
            let own: Value = near.field("profile_id").await?;
            if owner.is_on("retiring").await? || Some(own) != profile {
                return Ok(());
            }
            let session = session_of(&near).await?;
            let open = owner.child("sessions").await?;
            let is_open = match open {
                Some(open) => open.call("__contains__", [&session]).await?,
                None => true,
            };
            if !is_open {
                let adopt = "gateway.session_local_adoption:adopt_before_restore";
                owner.function::<Value>(adopt, (&owner, session)).await?;
            }
            Ok(())
        }
    ),
    plain!(
        "gateway.session_hello:_skin_etag",
        &[".connection.transport.skin_etag"],
        |call| {
            let mark: Option<Value> = call.need(".connection.transport.skin_etag");
            mark.filter(is_true).map_or_default(|mark| str_of(&mark))
        }
    ),
    flow!(
        "gateway.session_readiness:readiness",
        |call, params: Value, runtime: Value| async {
            is_ready(call, &params, is_true(&runtime)).await
        }
    ),
];

/// The refusal with the number and the words that the older handlers have.
async fn refused(any: &Live<'_>, code: u32, text: Value) -> Step<HermesError> {
    let error = any.other(REFUSAL).part_of("", (code, text)).await?;
    Ok(HermesError::made(REFUSAL, &error))
}

/// The request, when this client may send it and it has no unknown field.
async fn allowed<'a>(call: &'a Call, door: &Live<'a>, method: &str) -> Step<Live<'a>> {
    let own = |name: &str| door.other(&format!("gateway.session_hello:{name}"));
    let params = Live::argument(call, "params");
    own("_require_interactive")
        .call::<()>("", (door, method))
        .await?;
    own("_check_known_keys")
        .call::<()>("", (method, &params))
        .await?;
    Ok(params)
}

fn map_of(value: Value, field: &str, limit: usize) -> Step<Map<String, Value>> {
    match value {
        Value::Null => Ok(Map::new()),
        Value::Object(map) if map.len() <= limit => Ok(map),
        _ => Err(wrong(field)),
    }
}

async fn hello(call: &Call, params: &Map<String, Value>) -> Step<Value> {
    let door = Live::argument(call, "connection");
    let given = |name| params.get(name).cloned().unwrap_or_default();
    let skills = given("capabilities");
    if !skills.is_null() && !skills.is_object() {
        return Err(wrong("capabilities"));
    }
    let limit = door.other("tui_gateway.contracts.canonical_hello:MAX_HELLO_SESSIONS");
    let limit: usize = limit.call("__int__", ()).await?;
    let map = |name| map_of(given(name), name, limit);
    let read = map("watermarks")?;
    let (epochs, profiles) = (map("session_epochs")?, map("session_profiles")?);
    let skills = if is_true(&skills) { skills } else { json!({}) };
    let transport = door.part("transport").await?;
    let skills: Value = match door.function(SKILLS_OF, (transport, skills)).await {
        Err(error) if is_a(&door, &error, &[WRONG_CLIENT]).await? => {
            // It is refused before it changes anything.
            let detail = door.function::<Value>("builtins:getattr", (&error, "problem"));
            let named = json!({"field": "capabilities.client", "detail": detail.await?});
            let refused = door.other(REFUSED[0]);
            let refused = refused.part_of_named("", ["invalid_params"], named).await?;
            return Err(HermesError::made(REFUSED[0], &refused));
        }
        done => done?,
    };
    let (mut chats, mut questions) = (Vec::new(), Vec::new());
    let mut seen = Vec::new();
    for (session, last) in read {
        let (epoch, profile) = (epochs.get(&session), profiles.get(&session));
        let replay = "gateway.session_hello:_session_replay";
        let known = (&door, &session, last, epoch, profile);
        let found: Tuple<(Value, Vec<Value>)> = door.function(replay, known).await?;
        chats.push(found.items.0);
        for question in found.items.1 {
            let id = question.get("id").map_or_else(|| "None".to_owned(), str_of);
            if !seen.contains(&id) {
                seen.push(id);
                questions.push(question);
            }
        }
    }
    let skin = "gateway.session_hello:_skin_etag";
    Ok(json!({
        "capabilities_result": skills,
        "skin_etag": door.function::<Value>(skin, [&door]).await?,
        "per_session_replay": chats,
        "open_requests": questions,
    }))
}

/// What the client missed in one chat, and the questions that are open there.
async fn missed(
    door: &Live<'_>,
    session: &Value,
    last: Value,
    epoch: Value,
    profile: Value,
) -> Step<Value> {
    let session = str_of(session);
    let refused = |why: &str| {
        let empty = json!({
            "events": [], "latest_seq": 0, "last_sequence": 0, "epoch": "", "replay_epoch": "",
            "truncated": false, "snapshot_required": false, "count": 0, "open_requests": null,
            "session_id": session, "error": why,
        });
        json!({"$tuple": [empty, []]})
    };
    let is_wrong_profile = !profile.is_null() && !profile.is_string();
    if !last.is_u64() || is_wrong_profile {
        return Ok(refused("invalid_params"));
    }
    let mut other = None;
    if is_true(&profile) {
        match door.make("_sibling_for", [&profile]).await {
            Ok(door) => other = door,
            Err(error) if is_a(door, &error, REFUSED).await? => {
                return Ok(refused(reason(&error).unwrap_or_default()));
            }
            Err(error) => return Err(error),
        }
    }
    let target = other.as_ref().unwrap_or(door);
    let is_other = match &other {
        Some(other) => !other.same(door).await?,
        None => false,
    };
    let own: Value = target.field("actor.profile_id").await?;
    let near = door.other("gateway.session_contract:SessionRef");
    let near = near.part_of("", (own, &session)).await?;
    let mut request = json!({"last_seen": last});
    if epoch.is_string() && is_true(&epoch) {
        request["replay_epoch"] = epoch;
    }
    let work = async {
        let adopt = "gateway.session_hello:_adopt_before_restore";
        door.function::<Value>(adopt, (target, &near)).await?;
        target.call::<Dict>("events_since", (&near, request)).await
    };
    let result = if is_other {
        let scope = door.other("gateway.session_authorities:async_owner_scope");
        let owner = target.part("authority").await?;
        scope.within("", [owner], work).await
    } else {
        work.await
    };
    let mut window = match result {
        Ok(window) => window.0,
        Err(error) if is_a(door, &error, REFUSED).await? => {
            return Ok(refused(reason(&error).unwrap_or_default()));
        }
        Err(error) => return Err(error),
    };
    let questions = window.shift_remove("open_requests").filter(is_true);
    let mut chat = Map::from_iter([("session_id".to_owned(), session.into())]);
    chat.extend(window);
    chat.insert("open_requests".to_owned(), Value::Null);
    chat.insert("error".to_owned(), Value::Null);
    Ok(json!({"$tuple": [chat, questions.unwrap_or_else(|| json!([]))]}))
}

/// Whether the profile has a model that the gateway can ask.
async fn is_ready(call: &Call, params: &Value, is_whole: bool) -> Step<Value> {
    let owner = Live::argument(call, "authority");
    let actor = Live::argument(call, "actor");
    let skills = actor.part("capabilities").await?;
    let home: Value = owner.field("profile_id").await?;
    if !skills.call("__contains__", ["session:create"]).await?
        || actor.field::<Value>("profile_id").await? != home
    {
        return Err(refusal("permission_denied"));
    }
    let is_allowed = |params: &Map<String, Value>| {
        params.iter().all(|(name, value)| {
            (name == "profile" || (is_whole && name == "provider")) && value.is_string()
        })
    };
    let Some(params) = params.as_object().filter(|params| is_allowed(params)) else {
        return Err(refusal("invalid_params"));
    };
    let path = made("pathlib:Path", &[&home]);
    if let Some(profile) = params.get("profile").filter(|profile| is_true(profile)) {
        let folder = "hermes_cli.web_server_profiles:_resolve_profile_dir";
        let folder = match owner.other(folder).part_of("", [profile]).await {
            Err(error) if is_a(&owner, &error, &["fastapi:HTTPException"]).await? => {
                return Err(refusal("profile_mismatch"));
            }
            folder => folder?.part_of("resolve", ()).await?,
        };
        if !owner
            .function::<bool>("operator:eq", (folder, &path))
            .await?
        {
            return Err(refusal("profile_mismatch"));
        }
    }
    let known = json!({
        "home": path, "provider": params.get("provider").filter(|name| is_true(name)),
        "is_whole": is_whole,
    });
    let probe = owner.callback(PROBE, known, &[]).await?;
    let in_thread = "gateway.session_readiness:asyncio.to_thread";
    owner.function(in_thread, [probe]).await
}

const PROBE: &str = "gateway.session_readiness:readiness.<locals>.probe";

/// The same question in a thread, with the settings of the profile. It gives the error, and does not raise it.
pub(in crate::gateway::busy) const IN_THREAD: &[Rule] = &[crate::gateway::rules::macros::inner!(
    PROBE,
    |call, provider: Value, is_whole: bool| async {
        let home = Live::argument(call, "home");
        let work = async {
            let named = json!({"strict_profile_scope": true});
            if is_whole {
                let check = home.other("hermes_cli.runtime_readiness:check_runtime_readiness");
                return check.call_named("", [provider], named).await;
            }
            let has = home.other("hermes_cli.main:_has_any_provider_configured");
            let has: Value = has.call_named("", (), named).await?;
            Ok(json!({"provider_configured": is_true(&has)}))
        };
        let ask = async {
            let error = match caught(work.await)? {
                Ok(answer) => return Ok(answer),
                Err(error) => error,
            };
            tracing::debug!("readiness probe failed");
            if is_whole {
                let failure = "hermes_cli.runtime_readiness:readiness_failure";
                return home.function(failure, [&error]).await;
            }
            let text: Value = home.function("builtins:str", [&error]).await?;
            Ok(json!({"ok": false, "error": text}))
        };
        let scope = home.other("gateway.run:_profile_runtime_scope");
        scope.within("", [&home], ask).await
    }
)];
