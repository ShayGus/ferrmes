//! A chat gets a new conversation. The messages that still wait in the old one move to the new one, in their order.

use serde_json::{Value, json};

use super::{
    super::tools::{REFUSAL, bound, storage, tracked_write},
    identity::{parts_of, principal},
    rows::{Row, active, rows_off_loop},
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::{
        ask::{Done, is_a, must},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    delivery::objects::fields_of,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Set, Tuple, is_true, is_word},
    },
    turn::tools::{CANCELLED, inside, tell},
};

/// The wakes that belong to the chat, and not to one conversation of it.
const OF_CHAT: [&str; 2] = ["kanban-wake", "loop-tick"];
const LIVE: &str = "gateway.session_authority:LiveSession";
const PLACE: &str = "gateway.session_automation:SessionRef";
const ROW: &str = "gateway.session_authority:admission_row";
const PLAIN_SOURCE: &str = "gateway.session_detached:lane_source";
const HOLD: &str = "gateway.session_automation:session_queue_hold";
const READMIT: &str = "gateway.session_automation:move_route_wakes.<locals>.readmit";
const READMITTED: &str = "gateway.session_automation:move_route_wakes.<locals>.readmitted";
const LOCAL: &str = "gateway.session_automation:_reset_and_retarget_local";
const RETARGET: &str =
    "gateway.session_automation:_reset_and_retarget_local.<locals>.rotate_and_retarget";
const NOTHING: &str = "gateway.session_automation:reset_and_rehome_messages.<locals>.<lambda>";
const MOVE: &str = "gateway.session_automation:reset_and_rehome_messages.<locals>.rotate_and_move";
const FENCE: &str = "gateway.session_automation:reset_and_rehome_messages.<locals>.fence";
const LIFT: &str = "gateway.session_automation:reset_and_rehome_messages.<locals>.lift";
const RELEASE: &str = "gateway.session_automation:reset_and_rehome_messages.<locals>.release";
const OWN: &[&str] = &[
    "runner",
    "authority",
    "ref",
    "new",
    "old",
    "row",
    "result",
    "owner",
    "source",
    "moving",
    "held",
    "done",
    "released",
    "fresh",
];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_automation:route_owner_lock",
        |call, session_id: Value| async {
            let run = Live::argument(call, "runner");
            let mut live = None;
            if let Some(owner) = active(&run).await?
                && is_true(&session_id)
            {
                let chat: Value = owner.call("logical_owner", [session_id]).await?;
                live = owner.make("sessions.get", [chat]).await?;
            }
            match live {
                Some(live) => live.child("mutation_lock").await,
                None => run.made_by("contextlib:nullcontext", NONE).await,
            }
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.session_automation:move_route_wakes",
        |call, session_key: Value, old_session_id: Value| async {
            let run = Live::argument(call, "runner");
            match active(&run).await? {
                Some(owner) => move_wakes(&run, &owner, &session_key, &old_session_id).await,
                None => Ok(()),
            }
        }
    )
    .keeps(OWN),
    inner!(READMIT, |call, payload: Value, old: Value| async {
        let owner = Live::argument(call, "authority");
        let row = Live::argument(call, "row");
        let hold = owner.other("gateway.session_automation:AdmissionHold");
        let hold = hold.part_of("", ()).await?;
        let named = json!({
            "epoch": inside(&owner, "epoch"),
            "principal_id": inside(&row, "principal_id"),
            "session_id": Object::argument("new.session_id"),
            "request_id": inside(&row, "request_id"),
            "payload": payload,
            "gate": owner.make("gate_refusal", ()).await?,
            "inherits_hold_from": old,
            "hold_result": hold,
        });
        let store = storage(&owner).await?;
        let result = store.part_of_named("admissions.admit", (), named).await?;
        let row = owner.made_by(ROW, [result.item(0).await?]).await?;
        Ok(Tuple {
            items: (row, hold.field::<Value>("held").await?),
        })
    })
    .keeps(OWN),
    inner!(READMITTED, |call, old: Value| async {
        let owner = Live::argument(call, "authority");
        let result = Live::argument(call, "result");
        let (row, mut is_held) = (must(result.item(0).await?)?, result.value(1).await?);
        let request: Value = row.call("__getitem__", ["request_id"]).await?;
        // The write of a stop can fail, and then only the old chat knows about it.
        if !is_true(&is_held)
            && let Some(live) = owner.make("sessions.get", [old]).await?
        {
            is_held = live.call("held_requests.__contains__", [&request]).await?;
        }
        let place = Object::argument("new");
        let args = (&owner, &place, request, is_held);
        tell(&owner.other(HOLD), "inherit_stored", args).await?;
        owner.later("_admitted", (place, Value::Null, row)).await
    })
    .keeps(OWN),
    flow!(
        "gateway.session_automation:_local_owner",
        |call, session_key: Value| async {
            local_owner(&Live::argument(call, "authority"), &session_key).await
        }
    )
    .keeps(OWN),
    flow!(
        LOCAL,
        |call, session_key: Value, old_session_id: Value| async {
            let owner = Live::argument(call, "authority");
            let chat: Value = Live::argument(call, "owner").field("session_id").await?;
            let live = owner.part_of("sessions.__getitem__", [&chat]).await?;
            let known = json!({
                "authority": owner,
                "runner": Object::argument("runner"),
                "chat": chat,
                "session_key": session_key,
                "old_session_id": old_session_id,
            });
            let write = owner.callback(RETARGET, known, &[]).await?;
            let write = tracked_write(&owner, json!(write), json!({"ordered": true}));
            let result = must(live.hold("mutation_lock", write).await?)?;
            if must(result.item(1).await?)?.is_true().await? {
                tell(&owner, "_publish_pending", [Object::argument("owner")]).await?;
            }
            result.item(0).await
        }
    )
    .keeps(OWN),
    inner!(RETARGET, |call,
                      chat: Value,
                      session_key: Value,
                      old_session_id: Value| async {
        let owner = Live::argument(call, "authority");
        let store = storage(&owner).await?;
        let old: Value = store.call("lineage.lineage", [&old_session_id]).await?;
        let old = if is_true(&old) {
            old
        } else {
            json!([old_session_id])
        };
        let run = Live::argument(call, "runner");
        let nothing = json!([]);
        let entry = run
            .make("session_store.reset_session", [&session_key])
            .await?;
        let Some(entry) = entry else {
            return Ok(json!(Tuple {
                items: (Value::Null, nothing)
            }));
        };
        let new: Value = entry.field("session_id").await?;
        if crate::gateway::rules::values::members(&old).is_some_and(|old| old.contains(&new)) {
            return Ok(json!(Tuple {
                items: (entry, nothing)
            }));
        }
        let named = json!({
            "epoch": inside(&owner, "epoch"),
            "session_id": chat,
            "principal_id": principal(&session_key),
            "old_targets": old,
            "new_target": new,
        });
        let moved = store.make_named("admissions.retarget_local_automation", (), named);
        Ok(json!(Tuple {
            items: (entry, moved.await?)
        }))
    })
    .keeps(OWN),
    flow!(
        "gateway.session_automation:reset_and_rehome_messages",
        |call, session_key: Value, old_session_id: Value| async {
            let run = Live::argument(call, "runner");
            let (entry, release) = rehome(&run, session_key, old_session_id).await?;
            let release = match release {
                Some(release) => Some(release),
                None => run.callback(NOTHING, json!({}), &[]).await?,
            };
            Ok(Tuple {
                items: (entry, release),
            })
        }
    )
    .keeps(OWN),
    inner!(NOTHING, |_call| async { Ok(()) }),
    inner!(MOVE, |call, session_key: Value| async {
        let owner = Live::argument(call, "authority");
        rotate(&owner, &session_key).await
    })
    .keeps(OWN),
    flow!(FENCE, |call, session_key: Value| async {
        let result = Live::argument(call, "result");
        let Some(new) = result.item(1).await? else {
            return Ok(json!(Tuple {
                items: (result, Value::Null)
            }));
        };
        let owner = Live::argument(call, "authority");
        let live = made(LIVE, &(Object::argument("source"), session_key));
        let chat: Value = new.field("session_id").await?;
        let fresh = owner.part_of("sessions.setdefault", (chat, live)).await?;
        let moving: Dictionary = Live::argument(call, "moving").field("").await?;
        let held: Set<Value> = Live::argument(call, "held").field("").await?;
        let moved: Vec<Value> = result.value(2).await?;
        let requests = moved.iter().filter_map(|id| moving.get(id));
        let requests: Vec<_> = requests.filter(|id| held.items.contains(id)).collect();
        tell(&fresh, "held_requests.update", [requests]).await?;
        // No turn starts in the new conversation before the old one is clean.
        fresh.call::<Value>("claim_gate.acquire", ()).await?;
        Ok(json!(Tuple {
            items: (result, fresh)
        }))
    })
    .keeps(OWN),
    inner!(LIFT, |call| async {
        let done = Live::argument(call, "done");
        if done.says("cancelled", ()).await? || done.make("exception", ()).await?.is_some() {
            return Ok(());
        }
        let result = done.part_of("result", ()).await?;
        if let Some(fresh) = result.item(1).await? {
            tell(&fresh, "claim_gate.release", ()).await?;
            let new = must(result.item(0).await?)?.item(1).await?;
            Live::argument(call, "authority")
                .call::<Value>("_schedule", [new])
                .await?;
        }
        Ok(())
    })
    .keeps(OWN),
    inner!(RELEASE, |call| async {
        let released = Live::argument(call, "released");
        if released.is_true().await? {
            // Another turn can have the gate now.
            return Ok(());
        }
        tell(&released, "append", [true]).await?;
        let (owner, fresh) = (
            Live::argument(call, "authority"),
            Live::argument(call, "fresh"),
        );
        tell(&fresh, "claim_gate.release", ()).await?;
        let new = Live::argument(call, "new");
        let chat: Value = new.field("session_id").await?;
        if let Some(now) = owner.make("sessions.get", [chat]).await?
            && now.same(&fresh).await?
        {
            owner.call::<Value>("_schedule", [new]).await?;
        }
        Ok(())
    })
    .keeps(OWN),
];

/// The place of a conversation in the queue of its profile.
async fn place_of<'a>(owner: &Live<'a>, chat: &Value) -> Done<Live<'a>> {
    let chat: Value = owner.call("logical_owner", [chat]).await?;
    owner
        .other(PLACE)
        .part_of("", (inside(owner, "profile_id"), chat))
        .await
}

/// Moves the wakes of a chat after `/new`. The result of a program stays with its old conversation.
async fn move_wakes(run: &Live<'_>, owner: &Live<'_>, key: &Value, old: &Value) -> Done<()> {
    let entry = run
        .make("session_store.lookup_by_session_key", [key])
        .await?;
    let Some(entry) = entry.filter(|_| is_true(old)) else {
        return Ok(());
    };
    let old = place_of(owner, old).await?;
    let new = place_of(owner, &entry.field("session_id").await?).await?;
    let (old_chat, new_chat): (Value, Value) = (
        old.field("session_id").await?,
        new.field("session_id").await?,
    );
    if !owner.says("sessions.__contains__", [&old_chat]).await? || old_chat == new_chat {
        return Ok(());
    }
    let rows = rows_off_loop(owner, &old_chat).await?;
    let columns = [
        "status",
        "principal_id",
        "request_id",
        "payload",
        "admission_id",
    ];
    let all: Vec<(Value, Value, Value, Value, Value)> = fields_of(&rows, &columns).await?;
    if all.iter().any(|row| is_word(&row.0, "unknown")) {
        return Ok(());
    }
    let rights = ["session:submit", "session:control"].to_vec();
    let rights = Set {
        items: rights,
        is_frozen: true,
    };
    let actor = "gateway.session_contract:SessionActor";
    let actor = owner.other(actor);
    let known = (
        "messaging-control",
        inside(owner, "profile_id"),
        rights,
        "reset",
    );
    let actor = actor.part_of("", known).await?;
    for (place, (status, who, request, content, id)) in all.into_iter().enumerate() {
        let row = Row {
            status,
            principal: who,
            request,
        };
        let kind = parts_of(&row.request).map(|mut parts| parts.swap_remove(0));
        let is_wake = kind.is_some_and(|kind| OF_CHAT.iter().any(|own| kind == *own));
        let native = Dictionary::or_empty(Some(&content)).part("native_text_v1");
        let is_mine = is_true(&native.value("automation")) && row.principal == principal(key);
        if !row.is_queued() || !is_wake || !is_mine {
            continue;
        }
        match owner
            .call::<Value>("cancel_queued", (&actor, &old, id))
            .await
        {
            // It started, so it runs where it is.
            Err(error) if is_a(owner, &error, &[REFUSAL]).await? => continue,
            result => drop(result?),
        }
        let mut content = content;
        content["native_text_v1"]["automation"]["owner"] = new_chat.clone();
        let live = owner.part_of("sessions.__getitem__", [&old_chat]).await?;
        let source = made(PLAIN_SOURCE, &[inside(&live, "source")]);
        let live = made(LIVE, &(source, key));
        owner.make("sessions.setdefault", (&new_chat, live)).await?;
        let known = json!({
            "authority": owner,
            "new": new,
            "old": old_chat,
            "row": rows.item(place).await?,
            "payload": content,
        });
        let write = owner.callback(READMIT, known.clone(), &[]).await?;
        let named = json!({
            "then": owner.callback(READMITTED, known, &["result"]).await?,
            "ordered": true,
            "after": bound(owner, "_schedule_admitted", vec![json!(new)]),
        });
        tracked_write(owner, json!(write), named).await?;
    }
    Ok(())
}

/// The local chat with this key. It keeps its queue when it gets a new conversation.
async fn local_owner<'a>(owner: &Live<'a>, key: &Value) -> Done<Option<Live<'a>>> {
    let all = owner.part_of("sessions.items", ()).await?;
    for row in all.items().await? {
        let live = must(row.item(1).await?)?;
        if live.field::<Value>("route").await? != *key {
            continue;
        }
        let app: Option<Value> = live.known_field("source.platform").await?;
        if app.is_some_and(|app| is_word(&app, "local")) {
            let chat: Value = row.value(0).await?;
            let new = owner.other(PLACE);
            return new.make("", (inside(owner, "profile_id"), chat)).await;
        }
    }
    Ok(None)
}

/// Gives the chat a new conversation because the old one was too long, and moves the messages of people. Nothing starts
/// in the new conversation until the caller calls the second result.
async fn rehome<'a>(
    run: &Live<'a>,
    key: Value,
    old_chat: Value,
) -> Done<(Option<Live<'a>>, Option<Live<'a>>)> {
    let owner = active(run).await?;
    if let Some(owner) = &owner
        && let Some(local) = local_owner(owner, &key).await?
    {
        let args = (owner, run, key, old_chat, local);
        return Ok((run.made_by(LOCAL, args).await?, None));
    }
    let mut found = None;
    if let Some(owner) = owner {
        let old = place_of(&owner, &old_chat).await?;
        if is_true(&old_chat) {
            let live = owner
                .make("sessions.get", [inside(&old, "session_id")])
                .await?;
            found = live.map(|live| (owner, old, live));
        }
    }
    let Some((owner, old, live)) = found else {
        let entry = run.make("async_session_store.reset_session", [key]).await?;
        return Ok((entry, None));
    };
    let source = run
        .other(PLAIN_SOURCE)
        .part_of("", [inside(&live, "source")])
        .await?;
    let known = json!({
        "authority": owner,
        "runner": run,
        "old": old,
        "source": source,
        "session_key": key,
        "held": live.part("held_requests").await?,
        "moving": run.other("builtins:dict").part_of("", ()).await?,
    });
    let work = async {
        let write = owner.callback(MOVE, known.clone(), &[]).await?;
        let fence = owner.callback(FENCE, known.clone(), &["result"]).await?;
        let start = owner.other("gateway.session_runtime_workers:tracked_write");
        let named = json!({"ordered": true});
        let write = start.later_named("", (&owner, write, fence), named).await?;
        let write = owner
            .other("asyncio:ensure_future")
            .later("", [write])
            .await?;
        let write = must(write)?;
        match owner.other("asyncio:shield").part_of("", [&write]).await {
            Err(error) if is_a(&owner, &error, &[CANCELLED]).await? => {
                // The write still ends and closes the gate, so somebody must open it again.
                let lift = owner.callback(LIFT, known.clone(), &["done"]).await?;
                tell(&write, "add_done_callback", [lift]).await?;
                Err(error)
            }
            result => result,
        }
    };
    let result = live.hold("mutation_lock", work).await?;
    let moved = must(result.item(0).await?)?;
    let entry = moved.item(0).await?;
    let Some(fresh) = result.item(1).await? else {
        return Ok((entry, None));
    };
    let new = must(moved.item(1).await?)?;
    if must(moved.item(2).await?)?.is_true().await? {
        for place in [&old, &new] {
            tell(&owner, "_publish_pending", [place]).await?;
        }
    }
    let known = json!({
        "authority": owner,
        "new": new,
        "fresh": fresh,
        "released": run.other("builtins:list").part_of("", ()).await?,
    });
    Ok((entry, owner.callback(RELEASE, known, &[]).await?))
}

/// The new conversation and the move of the messages, in one step of the thread for the database.
async fn rotate(owner: &Live<'_>, key: &Value) -> Done<Value> {
    let (run, old, moving) = (
        owner.given("runner"),
        owner.given("old"),
        owner.given("moving"),
    );
    let store = storage(owner).await?;
    let old_chat: Value = old.field("session_id").await?;
    let named = json!({"session_id": old_chat});
    let rows = store.part_of_named("admissions.list", (), named).await?;
    let ids: Vec<(Value, Value)> = fields_of(&rows, &["admission_id", "request_id"]).await?;
    tell(&moving, "update", [ids]).await?;
    let nothing = json!([]);
    let entry = run.make("session_store.reset_session", [key]).await?;
    let Some(entry) = entry else {
        return Ok(json!(Tuple {
            items: (Value::Null, Value::Null, nothing)
        }));
    };
    let new = place_of(owner, &entry.field("session_id").await?).await?;
    let chat: Value = new.field("session_id").await?;
    if chat == old_chat {
        return Ok(json!(Tuple {
            items: (entry, Value::Null, nothing)
        }));
    }
    if store.make("sessions.get", [&chat]).await?.is_none() {
        let app: Value = owner.given("source").field("platform.value").await?;
        let row = json!({
            (NEW.as_str()): "persistence.conversation.sessions:NewSession",
            "args": [],
            "named": {"session_id": chat, "source": app},
        });
        store.make("sessions.create", [row]).await?;
    }
    // A message that already had its place in the old conversation comes after this step.
    owner.put("rotated_owners", &old_chat, key).await?;
    let named = json!({
        "epoch": inside(owner, "epoch"),
        "old_session_id": old_chat,
        "new_session_id": chat,
        "principal_prefix": "messaging:",
    });
    let moved = store
        .make_named("admissions.rehome_queued", (), named)
        .await?;
    Ok(json!(Tuple {
        items: (entry, new, moved)
    }))
}
