//! The result of a program in the background, when nobody looks at the chat. It becomes a note in the conversation, and
//! the next turn reads it. A result that the agent waits for gets a turn all the same, except in a chat that the
//! person closed.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use super::batch::{NOTED, producer_of};
use crate::gateway::{
    busy::{Step, live_chat, partial, session_of, storage, tracked_write, values},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, Tuple, is_true},
    },
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    plain!(
        "gateway.session_completion_notes:_producer",
        &[],
        |call, identity: Value| producer_of(Some(&identity))
    ),
    plain!(
        "gateway.session_completion_notes:_noted_descriptor",
        &[],
        |call, row: Option<Dict>| note_of_row(row.as_ref()).ok()?.cloned()
    ),
    plain!(
        "gateway.session_completion_notes:noted_completion",
        &[],
        |call, row: Option<Dict>| note_of_row(row.as_ref()).ok()?.is_some()
    ),
    flow!(
        "gateway.session_completion_notes:_closed_by_user",
        |call, session_id: Value| async {
            is_closed_by_person(&Live::argument(call, "authority"), &session_id).await
        }
    ),
    flow!(
        "gateway.session_completion_notes:_wakes_unviewed_parent",
        |call, session_id: Value, descriptor: Dict| async {
            let owner = Live::argument(call, "authority");
            let live = Live::argument(call, "live");
            wakes_agent(&owner, &session_id, &live, &descriptor.0).await
        }
    ),
    flow!(
        "gateway.session_completion_notes:reopen_for_turn",
        |call| async {
            let owner = Live::argument(call, "authority");
            reopen(&owner, &Live::argument(call, "ref")).await
        }
    ),
    flow!(
        "gateway.session_completion_notes:note_if_unviewed",
        |call| async { note(call).await }
    )
    .keeps(&["row"]),
];

/// These are notes with a viewer too, because their text is complete: the result of a timed job, the card of a plugin.
const ALWAYS_NOTED: [&str; 2] = ["cron", "plugin-card"];

/// How many failed results may wake the agent one after the other while nobody looks. The agent could start the same
/// failing work again and again.
const MOST_WAKES: i64 = 3;

/// The chat lost its viewer, but the person did not close it.
const LOST_VIEWER: [&str; 2] = ["ws_orphan_reap", "startup_orphan_reap"];

/// The ends of a conversation that the gateway takes back.
const NOT_FINAL: [&str; 4] = [
    "agent_close",
    "ws_orphan_reap",
    "superseded_by_resume",
    "startup_orphan_reap",
];

fn note_of_row(row: Option<&Dict>) -> Step<Option<&Map<String, Value>>> {
    let payload = row.and_then(|row| row.0.get("payload"));
    match payload.and_then(Value::as_object) {
        Some(payload) => note_of(payload),
        None => Ok(None),
    }
}

/// The notes of the program, when its result can be a note.
fn note_of(payload: &Map<String, Value>) -> Step<Option<&Map<String, Value>>> {
    let is_there = |note: &&Value| !note.is_null();
    let local = payload.get("local_automation_v1").filter(is_there);
    let native = payload.get("native_text_v1");
    let native = native.and_then(|native| native.get("automation"));
    let Some(note) = local.or(native.filter(is_there)) else {
        return Ok(None);
    };
    let Some(identity) = note.get("identity") else {
        return Err(HermesError::new("builtins:KeyError", "identity"));
    };
    let producer = producer_of(Some(identity)).unwrap_or_default();
    let is_noted = if local.is_some() {
        NOTED
            .iter()
            .chain(&ALWAYS_NOTED)
            .any(|name| producer == *name)
    } else {
        producer == "plugin-card"
    };
    Ok(note.as_object().filter(|_| is_noted))
}

/// Where the conversation of this chat is now.
pub(in crate::gateway::busy) async fn target_of(owner: &Live<'_>, session: &Value) -> Step<Value> {
    let target = "gateway.session_viewer_close:_physical_target";
    owner.function(target, (owner, session)).await
}

/// Whether the person ended the work of this chat. A lost connection is not such an end.
pub(super) async fn is_closed_by_person(owner: &Live<'_>, session: &Value) -> Step<bool> {
    let profile: Value = owner.field("profile_id").await?;
    let refused = "agent.subagents.background:refused_for_session";
    let place = Tuple {
        items: (profile, session),
    };
    let refused: Value = owner.function(refused, [place]).await?;
    if is_true(&refused) {
        return Ok(true);
    }
    if let Some(close) = owner.make("pending_closes.get", [session]).await? {
        let why: Value = close.field("reason").await?;
        if !LOST_VIEWER.iter().any(|name| why == *name) {
            return Ok(true);
        }
    }
    let target = target_of(owner, session).await?;
    let Some(row) = storage(owner).await?.make("sessions.get", [target]).await? else {
        return Ok(false);
    };
    let ended: Value = row.field("ended_at").await?;
    if !is_true(&ended) {
        return Ok(false);
    }
    let why: Value = row.field("end_reason").await?;
    Ok(!NOT_FINAL.iter().any(|name| why == *name))
}

/// Whether the agent waits for this result, so that it gets a turn although nobody looks.
async fn wakes_agent(
    owner: &Live<'_>,
    session: &Value,
    live: &Live<'_>,
    note: &Map<String, Value>,
) -> Step<bool> {
    let says = |name| note.get(name).is_some_and(is_true);
    let is_failed = says("wakes_parent");
    let is_waiting = is_failed || says("resumes_parent");
    if !is_waiting || is_closed_by_person(owner, session).await? {
        return Ok(false);
    }
    if !is_failed {
        return Ok(true);
    }
    let wakes: i64 = live.field("unattended_wakes").await?;
    if wakes >= MOST_WAKES {
        return Ok(false);
    }
    live.set("unattended_wakes", wakes + 1).await?;
    Ok(true)
}

/// Opens a conversation again that had an end. Only a turn does this, and a note does not.
async fn reopen(owner: &Live<'_>, near: &Live<'_>) -> Step<()> {
    let is_past = match live_chat(owner, near).await? {
        Some(live) => live.field::<Value>("detached").await?,
        None => Value::Null,
    };
    let reopen = if is_true(&is_past) {
        "gateway.session_api:reopen_api_session"
    } else {
        "gateway.session_local_recovery:reopen_local_session"
    };
    let write = partial(owner, (owner.other(reopen), owner, near), json!({})).await?;
    tracked_write(owner, write, json!({})).await
}

/// Writes the result as a note, and gives an empty answer. `None` means that the message gets a turn. The message is
/// the first one of the queue, so the note has the right place between the other messages.
async fn note(call: &Call) -> Step<Option<&'static str>> {
    let (owner, near) = (
        Live::argument(call, "authority"),
        Live::argument(call, "ref"),
    );
    let row = Live::argument(call, "row");
    let (id, payload): (Value, Dict) = values(&row, &["admission_id", "payload"]).await?;
    let payload = payload.0;
    let note = note_of(&payload)?;
    let live = live_chat(&owner, &near).await?;
    let mut is_viewed = false;
    if let Some(live) = &live {
        is_viewed = live.is_on("subscribers").await?;
        if is_viewed || (note.is_none() && !payload.contains_key("local_automation_v1")) {
            // Somebody is there, so the count of the failed results begins again.
            live.set("unattended_wakes", 0).await?;
        }
    }
    let Some(note) = note else {
        return Ok(None);
    };
    let session = session_of(&near).await?;
    let producer = producer_of(note.get("identity")).unwrap_or_default();
    let is_always_note = ALWAYS_NOTED.iter().any(|name| producer == *name);
    let live = match live {
        Some(live)
            if (!is_viewed || is_always_note)
                && !wakes_agent(&owner, &session, &live, note).await? =>
        {
            live
        }
        _ => {
            reopen(&owner, &near).await?;
            return Ok(None);
        }
    };
    let target = target_of(&owner, &session).await?;
    let store = storage(&owner).await?;
    let known = (
        store.part("messages.append_completion_note").await?,
        &target,
        &id,
        payload.get("text"),
        note.get("display_kind")
            .cloned()
            .unwrap_or_else(|| "internal_notification".into()),
        labels(note),
    );
    let write = partial(&owner, known, json!({})).await?;
    tracked_write::<()>(&owner, write, json!({})).await?;
    let gateway = owner.part("runner").await?;
    if let Some(refresh) = gateway.child("_refresh_agent_cache_message_count").await? {
        let route: Value = live.field("route").await?;
        refresh.call::<Value>("", (route, &target)).await?;
    }
    if let Some(card) = note.get("plugin_card") {
        let mut card = card.as_object().cloned().unwrap_or_default();
        let text = note.get("display_text").cloned().unwrap_or_default();
        card.insert("text".to_owned(), text);
        let named = json!({"event_type": "plugin.card"});
        live.call_named::<Value>("event_stream.publish", (&session, card), named)
            .await?;
    }
    let answer = json!({"result": {"final_response": "", "messages": []}, "usage": {}});
    owner.put("pending_results", id, answer).await?;
    Ok(Some(""))
}

/// What the row of the note has next to its text: the results that it covers, and how a client shows it.
fn labels(note: &Map<String, Value>) -> Map<String, Value> {
    let others = note.get("identities").and_then(Value::as_array);
    let all = others.into_iter().flatten().chain(note.get("identity"));
    let all: BTreeSet<_> = all.filter_map(Value::as_str).collect();
    let mut labels = Map::new();
    labels.insert("completion_note".to_owned(), json!(all));
    for name in ["display_text", "notification_category", "plugin_card"] {
        if let Some(value) = note.get(name) {
            labels.insert(name.to_owned(), value.clone());
        }
    }
    labels
}
