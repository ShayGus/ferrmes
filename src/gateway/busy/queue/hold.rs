//! A Stop of a person also holds the messages that wait in the queue. They stay there until the person goes on, writes
//! something new, or changes them. The hold is in the database, so it also holds after a restart.

use std::collections::HashSet;

use serde_json::{Map, Value, json};

use super::{batch::REFUSED, input::field_is};
use crate::gateway::{
    busy::{Step, add_to, live_chat, session_of, storage},
    commands::step::is_a,
    delivery::owner::is_store_failure,
    rules::{
        Call, Rule,
        live::Live,
        macros::{answer, flow, plain},
        values::{Dict, Set, Tuple, is_true, is_word},
    },
};

const HELD: &[&str] = &[".live.held_requests", ".live.hold_successors"];

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    plain!(
        "gateway.session_queue_hold:is_held",
        HELD,
        |call, request_id: Value| Held::known(call)?.has(Some(&request_id))
    ),
    plain!(
        "gateway.session_queue_hold:holds_head",
        HELD,
        |call, first: Option<Dict>| match first {
            Some(row) => Held::known(call)?.has(row.0.get("request_id")),
            None => false,
        }
    ),
    plain!(
        "gateway.session_queue_hold:queue_held",
        HELD,
        |call, pending: Vec<Dict>| {
            let held = Held::known(call)?;
            pending
                .iter()
                .any(|Dict(row)| field_is(row, "status", "queued") && held.has(row.get("input_id")))
        }
    ),
    flow!(
        "gateway.session_queue_hold:hold",
        |call, generation: i64| async { hold(call, generation).await }
    ),
    flow!("gateway.session_queue_hold:store_hold", |call,
                                                    queued: Option<
        Dict,
    >| async {
        store_hold(call, queued.unwrap_or_default()).await
    }),
    Rule::flow(WRITE, &[], |call| {
        Box::pin(async move { answer(write_hold(&call).await) })
    }),
    flow!("gateway.session_queue_hold:restore", |call| async {
        restore(call).await
    }),
    flow!(
        "gateway.session_queue_hold:drain_holds_head",
        |call| async {
            let (owner, near) = (
                Live::argument(call, "authority"),
                Live::argument(call, "ref"),
            );
            let live = Live::argument(call, "live");
            let first = Live::optional(call, "first");
            if first.is_some() && !live.is_on("hold_version").await? {
                owner
                    .function::<Value>("gateway.session_queue_hold:restore", (&owner, near, &live))
                    .await?;
            }
            owner
                .function::<Value>("gateway.session_queue_hold:holds_head", (live, first))
                .await
        }
    ),
    flow!(
        "gateway.session_queue_hold:reserve",
        |call,
         old_admission_id: Value,
         new_request_id: Value,
         principal_id: Value,
         old_request_id: Value| async {
            let (owner, near) = (
                Live::argument(call, "authority"),
                Live::argument(call, "ref"),
            );
            let Some(live) = live_chat(&owner, &near).await? else {
                return Ok(());
            };
            let mut old = old_request_id;
            if old.is_null() {
                let rows: Vec<Dict> = owner.call("_pending_rows", [near]).await?;
                let row = rows
                    .into_iter()
                    .find(|row| row.0.get("admission_id") == Some(&old_admission_id));
                old = row
                    .and_then(|row| row.0.get("request_id").cloned())
                    .unwrap_or_default();
            }
            let items = (old, principal_id);
            live.put("hold_successors", new_request_id, Tuple { items })
                .await
        }
    ),
    flow!(
        "gateway.session_queue_hold:retire",
        |call, new_request_id: Value, committed: Value| async {
            let (owner, near) = (
                Live::argument(call, "authority"),
                Live::argument(call, "ref"),
            );
            let Some(live) = live_chat(&owner, &near).await? else {
                return Ok(());
            };
            let reserved: Option<Tuple<(Value, Value)>> = live
                .call("hold_successors.pop", (&new_request_id, Value::Null))
                .await?;
            if is_true(&committed)
                && let Some(reserved) = reserved
                && live
                    .says("held_requests.__contains__", [reserved.items.0])
                    .await?
            {
                live.call::<()>("held_requests.add", [new_request_id])
                    .await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_queue_hold:inherit_stored",
        |call, request_id: Value, held: Value| async {
            let (owner, near) = (
                Live::argument(call, "authority"),
                Live::argument(call, "ref"),
            );
            if let Some(live) = live_chat(&owner, &near).await?
                && is_true(&held)
            {
                live.call::<()>("held_requests.add", [request_id]).await?;
            }
            Ok(())
        }
    ),
    flow!("gateway.session_queue_hold:lift", |call| async {
        lift(&Live::argument(call, "live")).await
    }),
    flow!(
        "gateway.session_queue_hold:release",
        |call, stops: i64, stored: Value| async {
            let (owner, near) = (
                Live::argument(call, "authority"),
                Live::argument(call, "ref"),
            );
            release(&owner, &near, stops, is_true(&stored)).await
        }
    ),
    flow!("gateway.session_queue_hold:resume_queue", |call| async {
        resume(call).await
    }),
    flow!(RELEASE, |call, stops: i64, stored: Value| async {
        let (owner, near) = (
            Live::argument(call, "authority"),
            Live::argument(call, "ref"),
        );
        let named = json!({"stops": stops, "stored": stored});
        owner
            .other("gateway.session_queue_hold:release")
            .call_named::<Value>("", (&owner, near), named)
            .await
    }),
];

const WRITE: &str = "gateway.session_queue_hold:store_hold.<locals>.write";
const RELEASE: &str = "gateway.session_queue_hold:resume_queue.<locals>.<lambda>";

/// The messages that a Stop holds, by the id that the client gave them.
pub(super) struct Held {
    requests: HashSet<Value>,
    /// New versions of messages that are not saved yet: the new id, the old id and the sender.
    replacements: Map<String, Value>,
}

impl Held {
    fn known(call: &Call) -> Option<Self> {
        let requests: Set<Value> = call.need(".live.held_requests")?;
        let replacements: Dict = call.need(".live.hold_successors")?;
        Some(Self {
            requests: requests.items.into_iter().collect(),
            replacements: replacements.0,
        })
    }

    pub(super) async fn of(live: &Live<'_>) -> Step<Self> {
        let (requests, replacements): (Set<Value>, Dict) =
            crate::gateway::busy::fields(live, &["held_requests", "hold_successors"]).await?;
        Ok(Self {
            requests: requests.items.into_iter().collect(),
            replacements: replacements.0,
        })
    }

    /// The new version of a held message is held too.
    pub(super) fn has(&self, id: Option<&Value>) -> bool {
        let Some(id) = id else {
            return false;
        };
        let old = id.as_str().and_then(|id| self.replacements.get(id));
        let old = old.and_then(|items| items.get("$tuple")?.get(0));
        self.requests.contains(id) || old.is_some_and(|old| self.requests.contains(old))
    }
}

/// Holds all messages that wait now. The caller stopped the run `generation` in the same step. Returns their rows and
/// ids. When nothing waits, there is no hold, because it would only stop later messages.
async fn hold(call: &Call, generation: i64) -> Step<Map<String, Value>> {
    let (owner, near) = (
        Live::argument(call, "authority"),
        Live::argument(call, "ref"),
    );
    let session = session_of(&near).await?;
    let live = owner.part_of("sessions.__getitem__", [&session]).await?;
    let rows: Vec<Dict> = owner.call("_pending_rows", [&near]).await?;
    let mut queued = Map::new();
    for Dict(row) in rows {
        let run = row.get("generation").and_then(Value::as_i64).unwrap_or(0);
        // A row that began after that run is not marked yet. It goes back to the queue.
        if (field_is(&row, "status", "queued")
            || (field_is(&row, "status", "started") && run > generation))
            && let Some(id) = row.get("admission_id").and_then(Value::as_str)
        {
            let request = row.get("request_id").cloned().unwrap_or_default();
            queued.insert(id.to_owned(), request);
        }
    }
    // A message that went into the turn comes back to the queue, if the agent did not read it.
    let handed: Option<Tuple<(Value, Dict)>> =
        owner.call("steer_transfers.get", [&session]).await?;
    if let Some((run, handed)) = handed.map(|handed| handed.items)
        && run == generation
    {
        let store = storage(&owner).await?;
        for (id, _) in handed.0 {
            let named = json!({"admission_id": id});
            if let Some(row) = store.make_named("admissions.get", (), named).await? {
                queued.insert(id, row.field("request_id").await?);
            }
        }
    }
    if queued.is_empty() {
        return Ok(queued);
    }
    let requests: Vec<_> = queued.values().collect();
    live.call::<()>("held_requests.update", [requests]).await?;
    add_to(&live, "hold_stops").await?;
    owner.call::<Value>("_publish_pending", [near]).await?;
    Ok(queued)
}

/// Saves the hold after the writes that began before it. `false` means that a write failed, so a restart ends the hold.
async fn store_hold(call: &Call, queued: Dict) -> Step<bool> {
    let (owner, near) = (
        Live::argument(call, "authority"),
        Live::argument(call, "ref"),
    );
    let session = session_of(&near).await?;
    let live = owner.part_of("sessions.__getitem__", [&session]).await?;
    let store = storage(&owner).await?;
    let (held, replacements): (Set<Value>, Dict) =
        crate::gateway::busy::fields(&live, &["held_requests", "hold_successors"]).await?;
    let mut waiting = Map::new();
    for (new, old) in replacements.0 {
        let parts = old.get("$tuple").and_then(Value::as_array);
        if let Some([old, sender]) = parts.map(Vec::as_slice)
            && held.items.contains(old)
        {
            waiting.insert(new, sender.clone());
        }
    }
    let known = json!({
        "authority": owner, "admissions": store.part("admissions").await?, "session": session,
        "waiting": waiting, "held": held.items, "queued": queued.0,
    });
    let write = owner.callback(WRITE, known, &[]).await?;
    let done: Step<Value> = owner
        .other("gateway.session_runtime_workers:tracked_write")
        .call_named("", (&owner, write), json!({"ordered": true}))
        .await;
    match done {
        Ok(_) => Ok(true),
        Err(error) if is_store_failure(&error) || is_a(&owner, &error, REFUSED).await? => {
            let session = crate::gateway::delivery::objects::shown(&session);
            tracing::warn!(
                "Session {session}: the Stop's queue hold was not stored; a restart releases it"
            );
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

/// The write itself. A new version of a message is held only when it is saved. A row that moved to another chat in the
/// meantime is held there.
async fn write_hold(call: &Call) -> Step<()> {
    let owner = Live::argument(call, "authority");
    let admissions = Live::argument(call, "admissions");
    let session: Value = call.get("session").unwrap_or_default();
    let mut requests: Vec<Value> = call.get("held").unwrap_or_default();
    let waiting: Dict = call.get("waiting").unwrap_or_default();
    for (new, sender) in waiting.0 {
        let named = json!({"principal_id": sender, "session_id": session, "request_id": new});
        let row = admissions.make_named("find", (), named).await?;
        if row.is_some() && !requests.contains(&json!(new)) {
            requests.push(new.into());
        }
    }
    let epoch: Value = owner.field("epoch").await?;
    let hold = async |target: &Value, items: Vec<Value>, is_frozen| {
        let items = Set { items, is_frozen };
        let named = json!({"epoch": epoch, "session_id": target, "request_ids": items});
        admissions
            .call_named::<Value>("hold_queue", (), named)
            .await
    };
    hold(&session, requests, true).await?;
    let queued: Dict = call.get("queued").unwrap_or_default();
    let mut moved: Vec<(Value, Vec<Value>)> = Vec::new();
    for (id, request) in queued.0 {
        let named = json!({"admission_id": id});
        let Some(row) = admissions.make_named("get", (), named).await? else {
            continue;
        };
        let (status, target): (Value, Value) =
            crate::gateway::busy::fields(&row, &["status", "target_session_id"]).await?;
        if !is_word(&status, "queued") || target == session {
            continue;
        }
        match moved.iter_mut().find(|(known, _)| *known == target) {
            Some((_, requests)) if requests.contains(&request) => {}
            Some((_, requests)) => requests.push(request),
            None => moved.push((target, vec![request])),
        }
    }
    for (target, requests) in moved {
        hold(&target, requests, false).await?;
    }
    Ok(())
}

/// Reads the saved hold, unless the person ended it while it was read.
async fn restore(call: &Call) -> Step<()> {
    let (owner, near) = (
        Live::argument(call, "authority"),
        Live::argument(call, "ref"),
    );
    let live = Live::argument(call, "live");
    let version: Value = live.field("hold_version").await?;
    let store = storage(&owner).await?;
    let named = json!({"session_id": session_of(&near).await?});
    let held: Set<Value> = store
        .call_named("aio.admissions.queue_hold", (), named)
        .await?;
    if live.field::<Value>("hold_version").await? != version {
        return Ok(());
    }
    add_to(&live, "hold_version").await?;
    let known: Set<Value> = live.field("held_requests").await?;
    if held.items.iter().any(|id| !known.items.contains(id)) {
        live.call::<()>("held_requests.update", [held.items])
            .await?;
        owner.call::<Value>("_publish_pending", [near]).await?;
    }
    Ok(())
}

/// Ends the hold in the memory. The new number means that a hold that was read before this is too old.
pub(super) async fn lift(live: &Live<'_>) -> Step<()> {
    live.call::<()>("held_requests.clear", ()).await?;
    add_to(live, "hold_version").await
}

/// Ends the hold and lets the queue run. When a Stop came after the start of the release, the hold stays.
async fn release(owner: &Live<'_>, near: &Live<'_>, stops: i64, is_stored: bool) -> Step<bool> {
    let Some(live) = live_chat(owner, near).await? else {
        return Ok(false);
    };
    let is_held = is_stored || live.is_on("held_requests").await?;
    if !is_held || live.field::<i64>("hold_stops").await? != stops {
        return Ok(false);
    }
    owner
        .function::<Value>("gateway.session_queue_hold:lift", [live])
        .await?;
    owner.call::<Value>("_publish_pending", [near]).await?;
    owner.call::<Value>("_schedule", [near]).await?;
    Ok(true)
}

/// The person goes on with the queue. The database comes first, and the memory follows in the same task, also when the
/// client goes away.
async fn resume(call: &Call) -> Step<Value> {
    let connection = Live::argument(call, "connection");
    let near = Live::argument(call, "ref");
    let owner = connection.part("authority").await?;
    let actor = connection.child("actor").await?;
    owner
        .call::<Value>("authorize", (actor, &near, "session:control"))
        .await?;
    let session = session_of(&near).await?;
    let live = owner.part_of("sessions.__getitem__", [&session]).await?;
    let stops: i64 = live.field("hold_stops").await?;
    let store = storage(&owner).await?;
    let named = json!({"epoch": owner.field::<Value>("epoch").await?, "session_id": session});
    let write = owner
        .other("functools:partial")
        .part_of_named(
            "",
            [store.part("admissions.release_queue_hold").await?],
            named,
        )
        .await?;
    let known = json!({"authority": owner, "ref": near, "stops": stops});
    let then = owner.callback(RELEASE, known, &["stored"]).await?;
    owner
        .other("gateway.session_runtime_workers:tracked_write")
        .call_named::<Value>("", (&owner, write, then), json!({"ordered": true}))
        .await?;
    let handle = owner.part_of("_handle", [near]).await?;
    owner.function("dataclasses:asdict", [handle]).await
}
