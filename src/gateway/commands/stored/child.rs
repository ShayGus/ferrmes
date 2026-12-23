//! The messages of a helper agent, for a client of the chat that started the agent.

use serde_json::{Value, json};

use super::{
    super::{
        discard::storage,
        step::{Step, each, refusal},
    },
    answer,
    cursor::Reader,
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.session_transcript_subagent:subagent_transcript",
        |call| { of_helper(&Live::argument(&call, "connection")).await }
    )
    .in_step(),
    function!("gateway.session_transcript_subagent:_read", |call| {
        let authority = Live::argument(&call, "authority");
        let reader: Reader = call.get("binding")?;
        let owner = "gateway.session_authorities:owner_scope";
        let read = read(&authority, reader.items.1);
        authority.other(owner).within("", [&authority], read).await
    }),
    function!(READ_ROSTER, |call| {
        read_roster(&Live::argument(&call, "authority")).await
    }),
    function!(ROSTER, |call| {
        roster(&Live::argument(&call, "authority")).await
    }),
];

const READ_ROSTER: &str = "gateway.session_transcript_subagent:_child.<locals>.read_roster";
const ROSTER: &str =
    "gateway.session_transcript_subagent:_child.<locals>.read_roster.<locals>.roster";

/// Checks the client and reads in another thread.
async fn of_helper(client: &Live<'_>) -> Step<Value> {
    let (chat, params) = (client.given("ref"), client.given("params"));
    let authority = client.part("authority").await?;
    let id: Value = chat.field("session_id").await?;
    // Only `session.resume` opens a chat. A read of its helper never does.
    let open = authority.part("sessions").await?;
    if !open.call::<bool>("__contains__", [&id]).await? {
        return Err(refusal("not_found"));
    }
    let check = "gateway.session_busy_controls:authorize";
    let args = (client, &chat, params, "session:read");
    client.function::<Value>(check, args).await?;
    let live = open.make("__getitem__", [&id]).await?;
    let read = client.other("gateway.session_transcript_subagent:_read");
    let args = (
        read,
        &authority,
        live,
        chat,
        client.given("binding"),
        client.given("held"),
        client.given("limit"),
        client.given("inline_images"),
    );
    let page = client.made_by("asyncio:to_thread", args).await?;
    Ok(json!(page))
}

/// The page of the helper. All reads go through the database of the profile that owns the chat.
async fn read(authority: &Live<'_>, helper: Option<String>) -> Step<Value> {
    let id: Value = authority.given("ref").field("session_id").await?;
    let (child, is_running) = child(authority, helper.as_deref()).await?;
    let mut reply = json!({
        "session_id": id, "rows": [], "next_cursor": null, "reset": true, "subagent_id": helper,
        "available": false, "running": is_running, "child_session_id": child,
    });
    if child.is_null() {
        return Ok(reply);
    }
    let store = storage(authority).await?;
    let parts = "lineage.delegated_child_lineage_ids";
    let parts = store.make(parts, [&child]).await?;
    let args = (
        &store,
        child,
        parts,
        authority.given("binding"),
        authority.given("held"),
        authority.given("limit"),
    );
    let named = json!({
        "profile_home": authority.field::<Value>("profile_id").await?,
        "inline_images": authority.given("inline_images"),
    });
    let read = authority.other("gateway.session_stored_reads:read_transcript");
    let page = read.part_of_named("", args, named).await?;
    reply["available"] = true.into();
    answer(reply, &page).await
}

/// The chat of the helper, and whether the helper still works. The chat that started it names a helper that works.
/// One that is done is found by its id in the database.
async fn child(authority: &Live<'_>, helper: Option<&str>) -> Step<(Value, bool)> {
    let (live, chat) = (authority.given("live"), authority.given("ref"));
    let known = json!({"authority": authority, "live": live, "ref": chat});
    let read = authority.callback(READ_ROSTER, known, &[]).await?;
    let while_live = "gateway.session_ancillary:_while_live";
    let while_live = authority.other(while_live);
    let found = while_live
        .part_of("", (authority, live, chat, read))
        .await?;
    let helpers = found.part_of("__getitem__", [0]).await?;
    let get_id = authority.other("operator:methodcaller");
    let get_id = get_id.part_of("", ["get", "subagent_id"]).await?;
    let ids = each(&get_id, &helpers).await?;
    let ids: Vec<Value> = ids.field("").await?;
    let index = ids.iter().position(|id| json!(helper) == *id);
    if let Some(index) = index {
        let record = helpers.part_of("__getitem__", [index]).await?;
        if let Some(agent) = record.make("get", ["agent"]).await? {
            let id: Option<Value> = agent.known_field("session_id").await?;
            if let Some(id) = id.filter(|id| id.is_string() && is_true(id)) {
                return Ok((id, true));
            }
        }
    }
    let store = storage(authority).await?;
    let target: Value = found.value(1).await?;
    let parts = "gateway.session_ancillary:_compression_lineage";
    let parts = authority.made_by(parts, (&store, target)).await?;
    let find = "agent.subagents.sessions:stored_child_session";
    let id = authority.function(find, (store, helper, parts)).await?;
    Ok((id, index.is_some()))
}

/// The helpers that the chat knows, and the newest part of the chat.
async fn read_roster(authority: &Live<'_>) -> Step<Value> {
    let (live, chat) = (authority.given("live"), authority.given("ref"));
    let target = "gateway.session_ancillary:physical_target";
    let target: Value = authority.function(target, (authority, &chat)).await?;
    let store = authority.child("persistence").await?;
    let parts = "gateway.session_ancillary:_compression_lineage";
    let parts = authority.made_by(parts, (store, &target)).await?;
    let known = json!({
        "authority": authority, "ref": chat, "target": target, "stored": parts,
    });
    let roster = authority.callback(ROSTER, known, &[]).await?;
    let read = "gateway.session_ancillary:locked_projection";
    let helpers = authority
        .made_by(read, (authority, live, chat, roster))
        .await?;
    let items = (helpers, target);
    Ok(json!(Tuple { items }))
}

/// Reads the helpers while nobody changes the chat.
async fn roster(authority: &Live<'_>) -> Step<Value> {
    let chat = authority.given("ref");
    let check = authority.other("gateway.session_ancillary:_require_current_route");
    let target = authority.given("target");
    check
        .call_named::<Value>("", (authority, &chat), json!({"target": target}))
        .await?;
    let owners = authority.other("gateway.session_ancillary:_owner_objects");
    let named = json!({"include_fallback_evicted": true, "stored": authority.given("stored")});
    let owners = owners.part_of_named("", (authority, chat), named).await?;
    Ok(json!(owners.make("__getitem__", [1]).await?))
}
