//! A person writes to a helper agent of the chat, or stops it.

use serde_json::{Value, json};

use super::{chat_of, check, is_open, opened, own, read::require_route, stale, stored_id};
use crate::gateway::{
    busy::Step,
    commands::step::refusal,
    rules::{
        Call, Rule,
        live::Live,
        macros::flow,
        values::{Plain, is_true},
    },
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[flow!(
    "gateway.session_ancillary:subagent_control",
    |call, params: Plain, steer: bool| async { control(call, &params.0, steer).await }
)];

/// The agent of the chat, and its helper agent with this number.
async fn find<'a>(
    owner: &Live<'a>,
    near: &Live<'a>,
    target: &Value,
    id: &str,
) -> Step<(Option<Live<'a>>, Option<Live<'a>>)> {
    require_route(owner, near, Some(target)).await?;
    let found = own(owner, "_owner_objects")
        .part_of("", (owner, near))
        .await?;
    let parent = found.item(0).await?;
    let records = found.part_of("__getitem__", [1]).await?;
    for record in records.items().await? {
        if record.call::<Value>("get", ["subagent_id"]).await? == id {
            return Ok((parent, record.make("__getitem__", ["agent"]).await?));
        }
    }
    Ok((parent, None))
}

async fn control(call: &Call, params: &Value, steers: bool) -> Step<Value> {
    let connection = Live::argument(call, "connection");
    chat_of(&connection.given("ref")).await?;
    let known: &[&str] = if steers {
        &["session_id", "subagent_id", "text", "profile"]
    } else {
        &["session_id", "subagent_id", "profile"]
    };
    let needed = known.split_last().map_or(known, |(_, needed)| needed);
    check(params, known, needed)?;
    let chat = opened(&connection, "session:control").await?;
    let (owner, near, live) = (&chat.owner, &chat.near, &chat.live);
    let id = params["subagent_id"].as_str().unwrap_or_default();
    let target = stored_id(owner, near).await?;
    let work = find(owner, near, &target, id);
    let (parent, mut child) = live.hold("event_stream.lock", work).await?;
    if steers {
        let is_queued = match child {
            Some(child) => steer(owner, &child, id, &params["text"]).await?,
            None => false,
        };
        let status = if is_queued { "queued" } else { "rejected" };
        return Ok(json!({"status": status, "subagent_id": id, "text": params["text"]}));
    }
    if child.is_none() {
        // It can wait for its start, and then only its own note stops it.
        let stop = owner.other("agent.subagents.auto_resume:stop_unregistered_continue");
        let known = (stop, &parent, id);
        let noted: Value = own(owner, "asyncio.to_thread").call("", known).await?;
        let work = async {
            if !is_open(owner, near, live).await? {
                return Err(stale());
            }
            let (now, child) = find(owner, near, &target, id).await?;
            let is_same = match (&now, &parent) {
                (Some(now), Some(parent)) => now.same(parent).await?,
                (None, None) => true,
                _ => false,
            };
            if is_same { Ok(child) } else { Err(stale()) }
        };
        child = live.hold("event_stream.lock", work).await?;
        if is_true(&noted) {
            return Ok(json!({"found": true, "subagent_id": id}));
        }
        if child.is_none() && noted.is_null() {
            return Err(refusal("storage_unavailable"));
        }
    }
    let stop = owner.other("agent.subagents.registry:interrupt_child");
    let found: Value = stop
        .call_named("", (child, id), json!({"source": "Desktop"}))
        .await?;
    Ok(json!({"found": found, "subagent_id": id}))
}

/// Gives a text to a helper agent. It takes no text any more when its last step runs.
async fn steer(owner: &Live<'_>, child: &Live<'_>, id: &str, text: &Value) -> Step<bool> {
    let registry = |name: &str| owner.other(&format!("agent.subagents.registry:{name}"));
    let work = async {
        let Some(record) = registry("_active_subagents").make("get", [id]).await? else {
            return Ok(false);
        };
        let is_same = match record.make("get", ["agent"]).await? {
            Some(agent) => agent.same(child).await?,
            None => false,
        };
        Ok(is_same
            && record.says("get", ["accepting_steer"]).await?
            && child.says("steer", [text]).await?)
    };
    registry("_active_subagents_lock").hold("", work).await
}
