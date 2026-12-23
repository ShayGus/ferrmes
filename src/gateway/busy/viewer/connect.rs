//! The card that connects the chat with another service, such as a calendar. The work itself belongs to the tools; this
//! part checks who asks, and takes the answer to the open work of the chat.

use serde_json::{Map, Value, json};

use crate::gateway::{
    busy::{Step, partial},
    commands::step::{is_a, refusal},
    delivery::caught,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Tuple, is_true},
    },
};

const REFUSAL: &str = "gateway.session_connections:ConnectorRefusal";
const REFUSED: &[&str] = &["persistence.core.errors:AuthorityRefusal"];
const INVALID: &[&str] = &["pydantic:ValidationError"];
const WAY: &str = "gateway.session_connections:_handle";

const METHODS: [&str; 4] = [
    "connection.respond",
    "connectors.operation.status",
    "connectors.operation.wake",
    "connectors.connect",
];

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_connections:ConnectorRefusal.__init__",
        |call| async {
            let refusal = Live::argument(call, "self");
            let (code, text) = (
                Live::argument(call, "code"),
                Live::argument(call, "message"),
            );
            let reason = Live::argument(call, "reason");
            let reason: Value = refusal.function("builtins:str", [reason]).await?;
            let parent = refusal.other(REFUSED[0]);
            let named = json!({"detail": text});
            parent
                .call_named::<()>("__init__", (&refusal, reason), named)
                .await?;
            refusal.set("wire_code", code).await?;
            refusal.set("wire_message", text).await
        }
    ),
    plain!(
        "gateway.session_connections:session_owned",
        &[],
        |call, params: Value| {
            let kind = params.get("owner").and_then(|owner| owner.get("type"));
            kind.is_some_and(|kind| kind == "session")
        }
    ),
    flow!("gateway.session_connections:handlers", |call| async {
        let door = Live::argument(call, "connection");
        let mut ways = Map::new();
        for method in METHODS {
            let way = partial(&door, (door.other(WAY), &door, method), json!({})).await?;
            ways.insert(method.to_owned(), json!(way));
        }
        Ok(ways)
    }),
    flow!(
        "gateway.session_connections:pending_connection",
        |call, session_id: Value| async {
            let owner = Live::argument(call, "authority");
            let live = owner.part_of("sessions.__getitem__", [session_id]).await?;
            match work_of(&owner, &live, None).await? {
                Some(work) => work.make("request_payload", ()).await,
                None => Ok(None),
            }
        }
    ),
    flow!(
        "gateway.session_connections:_request",
        |call, method: String| async {
            let items = checked(&Live::argument(call, "params"), &method).await?;
            Ok(Tuple { items })
        }
    ),
    flow!("gateway.session_connections:_view", |call| async {
        let work = Live::argument(call, "operation");
        let state = work.part_of("snapshot", ()).await?;
        let settled: Value = state.call("get", ["settled_at"]).await?;
        let state = work.other("builtins:dict").part_of("", [state]).await?;
        state.put("", "settled", !settled.is_null()).await?;
        let shown = "tui_gateway.connector_payload:connector_ui_payload";
        work.made_by(shown, [state]).await
    }),
    flow!(
        "gateway.session_connections:_handle",
        |call, method: String| async { handle(call, &method).await }
    ),
    flow!("gateway.session_connections:_respond", |call| async {
        let work = Live::argument(call, "operation");
        let named = json!({"exclude_none": true});
        let answer = Live::argument(call, "answer");
        let answer: Value = answer.call_named("model_dump_json", (), named).await?;
        let respond = "tools.connectors.run:respond";
        let settled: Step<Value> = work.function(respond, (&work, answer)).await;
        let wrong = ["tools.connectors.operation:IllegalTransition"];
        match settled {
            Ok(settled) => Ok(json!({"status": "ok", "settled": settled})),
            Err(error) if is_a(&work, &error, &wrong).await? => {
                Err(refused(&work, "INVALID_ANSWER").await?)
            }
            Err(error) => Err(error),
        }
    }),
    flow!("gateway.session_connections:_retry", |call| async {
        retry(call).await
    }),
    flow!(
        "gateway.session_connections:_require_connectors",
        |call, require_hosted: Value| async {
            let owner = Live::argument(call, "authority");
            let tools = "gateway.session_connections:_session_toolsets";
            let known = (&owner, Live::argument(call, "ref"));
            let tools: Tuple<(Value, Value)> = owner.function(tools, known).await?;
            let names = owner.other("tools.toolsets:_select_tool_names");
            let named = json!({"quiet_mode": true});
            let names = names.part_of_named("", tools.items, named).await?;
            let has_tool: bool = {
                let has = (names, "manage_connections");
                owner.function("operator:contains", has).await?
            };
            let has = "tools.connectors:connectors_available";
            if !has_tool || (is_true(&require_hosted) && !owner.other(has).says("", ()).await?) {
                return Err(refused(&owner, "CONNECTORS_UNAVAILABLE").await?);
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_connections:_session_toolsets",
        |call| async { toolsets(call).await }
    ),
    flow!(
        "gateway.session_connections:_session_context",
        |call| async {
            let owner = Live::argument(call, "authority");
            let near = Live::argument(call, "ref");
            let session: Value = near.field("session_id").await?;
            let live = owner.part_of("sessions.__getitem__", [session]).await?;
            let target = "gateway.session_ancillary:physical_target";
            let target: Value = owner.function(target, (&owner, &near)).await?;
            let named = json!({
                "source": live.part("source").await?, "connected_platforms": [],
                "home_channels": {}, "session_key": live.field::<Value>("route").await?,
                "session_id": target,
            });
            let context = owner.other("gateway.session:SessionContext");
            let context = context.part_of_named("", (), named).await?;
            owner.make("runner._session_env_scope", [context]).await
        }
    ),
];

/// The refusal with this name. Its code and its words are those of the older handlers.
async fn refused(any: &Live<'_>, name: &str) -> Step<HermesError> {
    let parts = any.other(&format!("tui_gateway.connector_refusals:{name}"));
    refused_with(any, &parts).await
}

async fn refused_with(any: &Live<'_>, parts: &Live<'_>) -> Step<HermesError> {
    let error = any.other(REFUSAL).part_of("", parts.items().await?).await?;
    Ok(HermesError::made(REFUSAL, &error))
}

/// The open work of a chat, or the work with this id.
async fn work_of<'a>(
    owner: &Live<'a>,
    live: &Live<'_>,
    id: Option<Value>,
) -> Step<Option<Live<'a>>> {
    let route: Value = live.field("route").await?;
    let named = json!({"profile_home": owner.field::<Value>("profile_id").await?});
    match id {
        None => {
            let current = owner.other("tools.connectors.live:current");
            current.make_named("", [route], named).await
        }
        Some(id) => {
            let get = owner.other("tools.connectors.live:get");
            get.make_named("", (route, id), named).await
        }
    }
}

/// The request in the form that its contract says. The answer of a person has its own check and its own refusal.
async fn checked<'a>(params: &Live<'a>, method: &str) -> Step<(Live<'a>, Option<Live<'a>>)> {
    let is_answer = method == "connection.respond";
    let sent = params.other("builtins:dict").part_of("", [params]).await?;
    let answer = params.make("get", ["result"]).await?;
    let contract = if is_answer {
        sent.call::<Value>("pop", ("result", Value::Null)).await?;
        params.other("tui_gateway.contracts.connectors_operation:ConnectionOperationParams")
    } else {
        let all = params.other("tui_gateway.contracts.registry:METHODS");
        all.part_of("__getitem__", [method])
            .await?
            .part("params")
            .await?
    };
    let or_refuse = async |found: Step<Live<'a>>, name| match found {
        Err(error) if is_a(params, &error, INVALID).await? => Err(refused(params, name).await?),
        found => found,
    };
    let request = contract.part_of("model_validate", [sent]).await;
    let request = or_refuse(request, "INVALID_PARAMS").await?;
    if !is_answer {
        return Ok((request, None));
    }
    let contract = "tui_gateway.contracts.connectors_operation:ConnectionAnswer";
    let answer = params
        .other(contract)
        .part_of("model_validate", [answer])
        .await;
    Ok((request, Some(or_refuse(answer, "INVALID_ANSWER").await?)))
}

async fn handle<'a>(call: &'a Call, method: &str) -> Step<Option<Live<'a>>> {
    let door = Live::argument(call, "connection");
    let params = Live::argument(call, "params");
    let check = "gateway.session_connections:_request";
    let checked = door.other(check).part_of("", (method, &params)).await?;
    let request = checked.part_of("__getitem__", [0]).await?;
    let answer = checked.make("__getitem__", [1]).await?;
    let owner = door.part("authority").await?;
    let session: Value = request.field("owner.session_id").await?;
    let near = (owner.field::<Value>("profile_id").await?, &session);
    let near = owner
        .other("gateway.session_contract:SessionRef")
        .part_of("", near)
        .await?;
    // First the right to ask, then whether the chat is there. So a refused caller learns nothing about the id.
    let right = if method == "connectors.operation.status" {
        "session:read"
    } else {
        "session:control"
    };
    let authorize = "gateway.session_busy_controls:authorize";
    owner
        .function::<Value>(authorize, (&door, &near, &params, right))
        .await?;
    let Some(live) = owner.make("sessions.get", [&session]).await? else {
        return Err(refusal("not_found"));
    };
    let id = if method == "connectors.connect" {
        None
    } else {
        Some(request.field("op_id").await?)
    };
    let Some(work) = work_of(&owner, &live, id).await? else {
        return Err(refused(&owner, "UNKNOWN_OPERATION").await?);
    };
    let own = |name: &str| owner.other(&format!("gateway.session_connections:{name}"));
    let to_thread = owner.other("gateway.session_connections:asyncio.to_thread");
    match method {
        "connectors.operation.status" => own("_view").make("", [work]).await,
        "connectors.operation.wake" => {
            work.call::<()>("wake.set", ()).await?;
            owner
                .made_by("builtins:dict", json!([{"status": "ok"}]))
                .await
        }
        "connection.respond" => to_thread.make("", (own("_respond"), work, answer)).await,
        _ => {
            to_thread
                .make("", (own("_retry"), &owner, near, work, request))
                .await
        }
    }
}

/// "Try again" on the card, in the name of the chat.
async fn retry(call: &Call) -> Step<Option<Live<'_>>> {
    let (owner, near) = (
        Live::argument(call, "authority"),
        Live::argument(call, "ref"),
    );
    let (work, request) = (
        Live::argument(call, "operation"),
        Live::argument(call, "request"),
    );
    if !request.is_on("reconnect").await? {
        return Err(refused(&owner, "INVALID_PARAMS").await?);
    }
    let names: Vec<Value> = {
        let names = request.part("connectors").await?;
        owner.function("builtins:list", [names]).await?
    };
    let (alias, connection): (Value, Value) =
        crate::gateway::busy::fields(&request, &["alias", "connection_id"]).await?;
    let mut is_own_service = !names.is_empty();
    for name in &names {
        let Some(target) = work.make("target", [name]).await? else {
            is_own_service = false;
            continue;
        };
        let (own_alias, repair, own_connection, kind): (Value, Value, Value, Value) =
            crate::gateway::busy::fields(&target, &["alias", "repair_id", "connection_id", "kind"])
                .await?;
        // "Try again" for another account must not start this one.
        let is_same = connection.is_null() || connection == repair || connection == own_connection;
        if (!alias.is_null() && alias != own_alias) || !is_same {
            return Err(refused(&owner, "UNKNOWN_TARGET_REFUSAL").await?);
        }
        is_own_service &= kind != "connector";
    }
    let scope = "gateway.session_connections:_session_context";
    let scope = owner.other(scope).part_of("", (&owner, &near)).await?;
    let work_in_name = async {
        let require = owner.other("gateway.session_connections:_require_connectors");
        let rule = json!({"require_hosted": !is_own_service});
        require.call_named::<()>("", (&owner, &near), rule).await?;
        let connectors = request.part("connectors").await?;
        let again = "tools.connectors.run:reissue";
        match caught(owner.made_by(again, (&work, connectors)).await)? {
            Ok(reason) => Ok(reason),
            Err(error) if is_a(&owner, &error, REFUSED).await? => Err(error),
            Err(error) => {
                let sign_in = ["tools.connectors.gateway.errors:GatewayAuthError"];
                if is_a(&owner, &error, &sign_in).await? {
                    let words = "tui_gateway.connector_refusals:auth_refusal";
                    let words = owner.other(words).part_of("", [&error]).await?;
                    return Err(refused_with(&owner, &words).await?);
                }
                Err(refused(&owner, "REQUEST_FAILED").await?)
            }
        }
    };
    let reason = scope.hold("", work_in_name).await?;
    if let Some(reason) = reason {
        let all = owner.other("tui_gateway.connector_refusals:REISSUE_REFUSALS");
        let other = owner.other("tui_gateway.connector_refusals:REISSUE_REFUSED");
        let words = all.part_of("get", (reason, other)).await?;
        return Err(refused_with(&owner, &words).await?);
    }
    let view = "gateway.session_connections:_view";
    owner.made_by(view, [work]).await
}

/// The tools that the next turn of the chat has and does not have.
async fn toolsets(call: &Call) -> Step<Value> {
    let owner = Live::argument(call, "authority");
    let near = Live::argument(call, "ref");
    if let Some(agent) = owner.make("agent", [&near]).await? {
        let enabled: Option<Value> = agent.known_field("enabled_toolsets").await?;
        let disabled: Option<Value> = agent.known_field("disabled_toolsets").await?;
        let items = (enabled, disabled);
        return Ok(json!(Tuple { items }));
    }
    let session: Value = near.field("session_id").await?;
    let live = owner.part_of("sessions.__getitem__", [session]).await?;
    let policy = "gateway.session_policy:policy_for_source";
    let known = (owner.part("runner").await?, live.part("source").await?);
    let policy = owner.made_by(policy, known).await?;
    let mut config = json!({});
    let (mut enabled, mut app, mut is_one) = (Value::Null, json!("cli"), false);
    if let Some(policy) = &policy {
        let named = json!({"secrets": false});
        let settings = policy.part_of_named("config", [&owner], named).await?;
        let tools = policy.part_of("current_toolsets", [&settings]).await?;
        enabled = owner.function("builtins:list", [tools]).await?;
        config = settings.call("copy", ()).await?;
        app = policy.field("platform").await?;
        is_one = policy.field::<Value>("source").await? == "oneshot";
    }
    let off = config
        .get("agent")
        .and_then(|agent| agent.get("disabled_toolsets"));
    let read = "agent.skill_utils:parse_config_string_list";
    let off: Value = owner.function(read, [off]).await?;
    let off = Some(off).filter(is_true);
    let disabled = owner.other("tools.toolsets:session_disabled_toolsets");
    let named = json!({"oneshot": is_one});
    let disabled: Value = disabled.call_named("", (off, app), named).await?;
    let items = (enabled, disabled);
    Ok(json!(Tuple { items }))
}
