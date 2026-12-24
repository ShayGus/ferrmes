//! Messages from agents of other people (the A2A protocol). Each of them has a conversation of its own here, and never
//! the one of somebody else.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::KEPT;
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::{
        ask::{Done, must},
        dictionary::Dictionary,
    },
    automation::tools::{has_only, refusal, storage, tracked_write},
    busy::{made, partial},
    python::{json_dumps, json_dumps_compact, sorted, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple, is_true, is_word, members},
    },
    turn::tools::{attributes, inside, is_dict, or_nothing, tell},
};

/// Only [`forward`] sets this variable, so nobody else can make a conversation for another agent.
const IDENTITY: &str = "gateway.session_a2a:_forward_identity";
const STAGE: &str = "gateway.session_a2a:forward.<locals>.stage";
const COMPLETION: &str = "gateway.session_a2a:_completion";
const CLIENT: &str = "hermes_cli.gateway_client";
const WHO: [&str; 4] = ["agent", "tenant", "peer", "context_id"];
/// The most letters in a name, and in a message.
const LETTERS: [usize; 2] = [1024, 1024 * 1024];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_a2a:build_forward_policy",
        |call, params: Dictionary, private_secrets: Value| async {
            let config = Live::argument(call, "config");
            policy(&config, params, private_secrets).await
        }
    )
    .keeps(&["config"]),
    flow!("gateway.session_a2a:is_forward_policy", |call| async {
        let policy = Live::optional(call, "policy");
        Ok(identity_of(policy.as_ref()).await?.is_some())
    })
    .keeps(KEPT),
    flow!("gateway.session_a2a:forward_author", |call| async {
        let policy = Live::optional(call, "policy");
        let Some([_, _, peer, _]) = identity_of(policy.as_ref()).await? else {
            return Ok(Value::Null);
        };
        Ok(json!({"id": peer, "name": peer, "is_bot": true}))
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_a2a:storage_source",
        |call, session_id: Value, fallback: Value| async {
            let store = Live::argument(call, "store");
            let source = Live::argument(call, "source");
            label(&store, &source, &session_id, fallback).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_a2a:forward",
        |call, params: Dictionary| async {
            forward(&Live::argument(call, "connection"), &params).await
        }
    )
    .keeps(KEPT),
    inner!(STAGE, |call, identity: Value, key: Value| async {
        let owner = Live::argument(call, "authority");
        let known = owner.other(IDENTITY);
        let token = known.part_of("set", [identity]).await?;
        let stage = owner.other("gateway.session_local:stage_local_session");
        let params = json!({"source": "a2a", "request_id": key});
        let actor = Live::argument(call, "actor");
        let chat = stage.make("", (&owner, actor, params)).await;
        tell(&known, "reset", [token]).await?;
        chat
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_a2a:forward_to_owner",
        |call,
         agent: Value,
         tenant: Value,
         peer: Value,
         context_id: Value,
         input_id: Value,
         text: Value,
         timeout: Value,
         home: Value| async {
            let near = Live::name(call, COMPLETION);
            let message = json!({
                "agent": agent, "tenant": tenant, "peer": peer, "context_id": context_id,
                "input_id": input_id, "text": text,
            });
            let thread = near.other("asyncio:to_thread");
            let path = made("pathlib:Path", &[home]);
            let resolve = Object::name("pathlib:Path.resolve");
            let home: Value = thread.call("", (resolve, path)).await?;
            let limit = near.other("asyncio:timeout");
            limit
                .within("", [timeout], send(&near, &home, message))
                .await
        }
    ),
    flow!(COMPLETION, |call, admission_id: Value| async {
        let events = Live::argument(call, "client").part("events").await?;
        loop {
            let event: Value = events.call("get", ()).await?;
            // The connection puts its error into the same queue.
            if let Ok(error) = serde_json::from_value::<HermesError>(event.clone()) {
                return Err(error);
            }
            let frame = Dictionary::or_empty(Some(&event)).part("params");
            if frame.value("type") == "message.complete"
                && frame.part("payload").value("admission_id") == admission_id
            {
                return Ok(());
            }
        }
    })
    .keeps(KEPT),
];

fn wrong(error: &serde_json::Error) -> HermesError {
    HermesError::new("builtins:ValueError", error.to_string())
}

/// The policy of a conversation with an agent of somebody else.
async fn policy<'a>(config: &Live<'a>, mut params: Dictionary, secrets: Value) -> Done<Live<'a>> {
    let identity: Value = config.other(IDENTITY).call("get", ()).await?;
    if identity.is_null() || !has_only(&params, &["source", "request_id"]) {
        return Err(refusal("invalid_params"));
    }
    params.put("source", "cli");
    let build = config.other("gateway.session_policy:build_policy");
    let named = json!({"private_secrets": secrets});
    let policy = build.part_of_named("", (params, config), named).await?;
    let request: String = policy.field("request_json").await?;
    let mut request: Value = serde_json::from_str(&request).map_err(|error| wrong(&error))?;
    request["source"] = "a2a".into();
    request["a2a_identity"] = identity;
    let named = json!({
        "source": "a2a",
        "platform": "a2a",
        "request_json": json_dumps(&sorted(request)).map_err(|error| wrong(&error))?,
    });
    let replace = config.other("dataclasses:replace");
    replace.part_of_named("", [policy], named).await
}

/// The agent, its owner, the sender and the conversation that a policy is for.
async fn identity_of(policy: Option<&Live<'_>>) -> Done<Option<[String; 4]>> {
    let Some(policy) = policy else {
        return Ok(None);
    };
    let names = ["source", "platform", "request_json"];
    let [source, app, request] = attributes(policy, names).await?;
    if !is_word(&source, "a2a") || !is_word(&app, "a2a") {
        return Ok(None);
    }
    let request: Option<Value> = request
        .as_str()
        .and_then(|text| serde_json::from_str(text).ok());
    let Some(mut request) = request.filter(|request| request["source"] == "a2a") else {
        return Ok(None);
    };
    Ok(serde_json::from_value(request["a2a_identity"].take()).ok())
}

/// The word in the database for the program that a conversation came from. A conversation of this computer keeps the one
/// that it got first.
async fn label(store: &Live<'_>, source: &Live<'_>, id: &Value, fallback: Value) -> Done<Value> {
    let [platform, place] = attributes(source, ["platform", "chat_id"]).await?;
    if !is_word(&platform, "local") {
        return Ok(fallback);
    }
    let name = str_of(&place);
    if !name.starts_with("local-") {
        let marks = store.part_of("bindings.binding_marks", [&name]).await?;
        if !is_true(&marks.field("legacy").await?) {
            return Ok(fallback);
        }
    }
    let receipt = store.part_of("bindings.receipt", [&place]).await?;
    let [line, old] = attributes(&receipt, ["lineage", "legacy_session_id"]).await?;
    if !members(&line).is_some_and(|line| line.contains(id)) {
        return Err(refusal("admission_conflict"));
    }
    let label: Value = receipt.call("policy.__getitem__", ["source"]).await?;
    if !old.is_null() {
        let first: Value = match store.make("sessions.get", [old]).await? {
            Some(root) => root.field("source").await?,
            None => Value::Null,
        };
        return Ok(if is_true(&first) { first } else { label });
    }
    let stored = store.other("gateway.session_policy:STORED_AS_LOCAL");
    let is_local = stored.says("__contains__", [&label]).await?;
    Ok(if is_local { fallback } else { label })
}

/// Whether each part of a message is a text of the right length.
fn is_message(params: &Dictionary) -> bool {
    let fields = ["agent", "tenant", "peer", "context_id", "input_id", "text"];
    has_only(params, &fields)
        && fields.iter().all(|key| {
            let limit = LETTERS[usize::from(*key == "text")];
            let value = params.value(key);
            value.as_str().is_some_and(|text| {
                (*key == "tenant" || !text.is_empty()) && text.chars().count() <= limit
            })
        })
}

/// Gives a message of another agent to its own conversation, which begins with the first message.
async fn forward(link: &Live<'_>, params: &Dictionary) -> Done<Value> {
    let (owner, actor) = (link.part("authority").await?, link.part("actor").await?);
    let own: Value = owner.field("profile_id").await?;
    if actor.field::<Value>("profile_id").await? != own {
        return Err(refusal("profile_mismatch"));
    }
    let rights: Value = actor.field("capabilities").await?;
    let has = |right: &str| members(&rights).is_some_and(|all| all.contains(&right.into()));
    let needs = ["session:create", "session:submit", "session:read"];
    if !needs.into_iter().all(has) {
        return Err(refusal("permission_denied"));
    }
    if !is_message(params) {
        return Err(refusal("invalid_params"));
    }
    let store = storage(&owner).await?;
    let identity = json!(WHO.map(|key| params.value(key)));
    let (id, key) = pick(&owner, &store, &actor, params, &identity).await?;
    owner.make("_require_admission_open", ()).await?;
    let restore = owner.other("gateway.session_local_recovery:restore_local_session");
    let chat = if store.make("sessions.get", [&id]).await?.is_some() {
        let receipt = store.part_of("bindings.receipt", [&id]).await?;
        let request: String = receipt.call("policy.__getitem__", ["request_json"]).await?;
        let request: Value = serde_json::from_str(&request).map_err(|error| wrong(&error))?;
        if request.get("a2a_identity") != Some(&identity) {
            return Err(refusal("admission_conflict"));
        }
        restore.part_of("", (&owner, id)).await?
    } else {
        warn_of_old(&store, params).await?;
        // Python runs this in one step, so the variable is set for nobody else.
        let known = json!({"authority": owner, "actor": actor, "identity": identity, "key": key});
        let stage = must(owner.callback(STAGE, known, &[]).await?)?;
        let chat = stage.part_of("", ()).await?;
        if is_dict(&chat).await? {
            let commit = Object::name("gateway.session_local:commit_local_session");
            let epoch: Value = owner.field("epoch").await?;
            let named = json!({"epoch": epoch, "receipt": chat});
            let write = partial(&owner, (commit, &store), named).await?;
            tracked_write(&owner, json!(write), json!({})).await?;
            let id = chat.part_of("__getitem__", ["session_id"]).await?;
            restore.part_of("", (&owner, id)).await?
        } else {
            chat
        }
    };
    let id: Value = chat.field("session_id").await?;
    if !link.says("subscriptions.__contains__", [&id]).await? {
        link.make("resume", (&chat, json!({}))).await?;
    }
    let message = json!({"text": params.value("text")});
    let message = json!([params.value("input_id"), chat, message, "queue"]);
    let message = made("gateway.session_contract:Submission", &message);
    let receipt = owner.part_of("submit", (&actor, message)).await?;
    let admission: Value = receipt.field("admission_id").await?;
    let find = "gateway.session_results:admission_result";
    let saved = match owner.made_by(find, (&store, admission)).await? {
        Some(saved) => Some(saved.part_of("__getitem__", ["result"]).await?),
        None => None,
    };
    let mut answer: Dictionary = owner.function("dataclasses:asdict", [receipt]).await?;
    answer.put("session_id", id);
    answer.put("result", json!(saved));
    Ok(answer.into())
}

/// The conversation of this agent. After the person here deleted one, the next message begins a new one. But a message
/// that comes again stays with the conversation that had it first.
async fn pick(
    owner: &Live<'_>,
    store: &Live<'_>,
    actor: &Live<'_>,
    params: &Dictionary,
    identity: &Value,
) -> Done<(Value, Value)> {
    let text = json_dumps_compact(identity).map_err(|error| wrong(&error))?;
    let mark = base16ct::lower::encode_string(&Sha256::digest(text));
    let key = format!("a2a:{mark}");
    let subject: Value = actor.field("subject").await?;
    let new = |class: &str, named: Value| json!({(NEW.as_str()): format!("persistence.authority.runtime:{class}"), "args": [], "named": named});
    let chain = json!({
        "profile_id": inside(owner, "profile_id"),
        "principal_id": subject,
        "base_request_id": key,
    });
    let pinned = json!({"principal_id": subject, "request_id": params.value("input_id")});
    let named = json!({"pinned": new("PinnedIdentity", pinned)});
    let args = [new("LocalGenerations", chain)];
    let pick = store
        .part_of_named("runtime.first_generation", args, named)
        .await?;
    let [id, number] = attributes(&pick, ["session_id", "generation"]).await?;
    let name = "persistence.authority.bindings:generation_request_id";
    let key = owner.function(name, (key, number)).await?;
    Ok((id, key))
}

/// An older Hermes gave a conversation only a title with the name of the agent. Nobody knows who it really belongs to,
/// so it stays as it is.
async fn warn_of_old(store: &Live<'_>, params: &Dictionary) -> Done<()> {
    let slug = "plugins.platforms.a2a.adapter:_safe_context_slug";
    let slug: Value = store.function(slug, [params.value("context_id")]).await?;
    let title = format!(
        "a2a-{}-{}",
        or_nothing(&params.value("agent")),
        str_of(&slug)
    );
    if let Some(old) = store.make("sessions.get_by_title", [&title]).await? {
        let id = str_of(&old.field::<Value>("session_id").await?);
        let title = crate::gateway::python::quoted(&title);
        tracing::warn!(
            "A2A: pre-authority session {id} titled {title} has no peer identity; forwarding into a new session instead \
             of adopting it"
        );
    }
    Ok(())
}

/// Gives a message to the gateway that has the profile, and waits for the answer.
async fn send(near: &Live<'_>, home: &Value, message: Value) -> Done<Value> {
    let failed = |line: String| HermesError::new(&format!("{CLIENT}:GatewayClientError"), line);
    let thread = near.other("asyncio:to_thread");
    let ensure = Object::name("hermes_cli.gateway_runtime:ensure_gateway_runtime");
    let ready = thread.part_of("", (ensure, home)).await?;
    let [state, reason] = attributes(&ready, ["state", "reason_code"]).await?;
    let endpoint = ready.child("endpoint").await?;
    let Some(endpoint) = endpoint.filter(|_| is_word(&state, "ready")) else {
        let reason = or_nothing(&reason);
        let reason = if reason.is_empty() {
            "not_ready"
        } else {
            &reason
        };
        return Err(failed(format!("gateway_{}:{reason}", str_of(&state))));
    };
    let ticket = Object::name(&format!("{CLIENT}:_session_ticket"));
    let ticket: Value = thread.call("", (ticket, home, &endpoint)).await?;
    let find = format!("{CLIENT}:gateway_ws_target");
    let place: Tuple<(Value, Value)> = near.function(&find, (endpoint, ticket)).await?;
    let (url, protocols) = place.items;
    let keep = format!("{CLIENT}:gateway_owner_keepalive");
    let mut named: Dictionary = near.function(&keep, [&url]).await?;
    named.put("subprotocols", protocols);
    named.put("open_timeout", 10);
    named.put("max_size", 8 * 1024 * 1024);
    // The gateway is on this computer, so a proxy never gets the message.
    named.put("proxy", Value::Null);
    let connect = near.other("websockets.asyncio.client:connect");
    let line = connect.open("", [url], named.into()).await?;
    let done = async {
        let socket = line.object()?;
        let protocol: Value = socket.field("subprotocol").await?;
        let known = near.other(&format!("{CLIENT}:GATEWAY_WS_PROTOCOL"));
        if !known.says("__eq__", [protocol]).await? {
            return Err(failed("gateway_protocol_mismatch".to_owned()));
        }
        let client = near.other(&format!("{CLIENT}:GatewayClient"));
        let client = client.open("", [socket], json!({})).await?;
        let work = async { ask(near, &client.object()?, message).await };
        let work = work.await;
        client.leave(work).await
    };
    let done: Done<_> = done.await;
    line.leave(done).await
}

/// Asks until the turn is at its end. An event wakes this step, and it also looks by itself, because an event can be
/// lost.
async fn ask(near: &Live<'_>, client: &Live<'_>, message: Value) -> Done<Value> {
    let mut wait = 0.25;
    loop {
        let receipt: Value = client
            .call_named("rpc", ["a2a.forward"], message.clone())
            .await?;
        if receipt["status"] == "unknown" {
            let class = format!("{CLIENT}:GatewayClientError");
            return Err(HermesError::new(&class, "unknown_execution"));
        }
        if receipt["status"] == "terminal" {
            return Ok(receipt);
        }
        let completion = near.other(COMPLETION);
        let limit = near.other("asyncio:timeout");
        let end = completion.make("", (client, &receipt["admission_id"]));
        match limit.within("", [wait], end).await {
            Err(error) if error.is("builtins:TimeoutError") => wait = f64::min(wait * 2.0, 5.0),
            end => drop(end?),
        }
    }
}
