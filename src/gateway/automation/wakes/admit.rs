//! Puts a message of the gateway into the queue of a chat, in order with the messages of people.

use serde_json::{Value, json};

use super::{
    super::tools::{bound, refusal_of, storage, tracked_write},
    identity::{descriptor, origin, principal, wake},
    route::{DETACHED, NATIVE, is_detached, proof_of},
    rows::{active, entry_of, rows_of},
};
use crate::gateway::{
    access::{
        ask::{Done, must},
        dictionary::{Dictionary, field},
    },
    busy::{NONE, made},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Set, is_true, is_word, members},
    },
    turn::tools::{inside, tell},
};

const SNAPSHOT: &str = "gateway.session_automation:snapshot_automation";
const WRITE: &str = "gateway.session_automation:admit_automation.<locals>.admit";
const DONE: &str = "gateway.session_automation:admit_automation.<locals>.admitted";
const REFUSED: &str = "gateway.session_automation:admit_automation.<locals>.refused";
const ROW: &str = "gateway.session_authority:admission_row";
const HOLD: &str = "gateway.session_automation:session_queue_hold";
const EVENT: &str = "gateway.session_automation:MessageEvent";
const OWN: &[&str] = &[
    "authority",
    "adapter",
    "event",
    "replay",
    "coalesce",
    "replaced",
    "then",
    "row",
    "exc",
    "runner",
    "source",
    "metadata",
];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_automation:admit_automation",
        |call, identity: Value, replaces: Value, fold: Value| async {
            let owner = Live::argument(call, "authority");
            let event = Live::argument(call, "event");
            admit(&owner, &event, identity, replaces, fold).await
        }
    )
    .keeps(OWN),
    inner!(WRITE, |call,
                   route: Value,
                   identity: Value,
                   payload: Value,
                   replaces: Value,
                   fold: Value| async {
        let write = Write {
            owner: &Live::argument(call, "authority"),
            replay: Live::optional(call, "replay"),
            route,
            identity,
        };
        write.run(payload, replaces, fold).await
    })
    .keeps(OWN),
    inner!(DONE, |call, identity: Value, replaces: Value| async {
        let owner = Live::argument(call, "authority");
        let place = Object::argument("ref");
        let replaced: Vec<Value> = Live::argument(call, "replaced").field("").await?;
        let hold = owner.other(HOLD);
        let args = (&owner, &place, &identity);
        let named = json!({"committed": !replaced.is_empty()});
        hold.call_named::<Value>("retire", args, named).await?;
        // The chat can hold its queue after a stop. The new row must know it before the next turn starts.
        let is_held = replaced.get(1).is_some_and(is_true);
        tell(&hold, "inherit_stored", (&owner, &place, identity, is_held)).await?;
        if !replaced.is_empty() {
            tell(&owner, "_settle_cancelled", (place, replaces)).await?;
        }
        Live::argument(call, "then")
            .later("", [Object::argument("row")])
            .await
    })
    .keeps(OWN),
    inner!(REFUSED, |call, identity: Value| async {
        let owner = Live::argument(call, "authority");
        let args = (&owner, Object::argument("ref"), identity);
        tell(&owner.other(HOLD), "retire", args).await?;
        Live::argument(call, "then")
            .later("", [Object::argument("exc")])
            .await
    })
    .keeps(OWN),
    flow!(
        "gateway.session_automation:admit_route_wake",
        |call, text: Value, producer: Value, request_id: Value| async {
            let run = Live::argument(call, "runner");
            let source = Live::argument(call, "source");
            wake_route(&run, &source, text, &producer, request_id).await
        }
    )
    .keeps(OWN),
];

/// The write in the thread for the database.
struct Write<'a, 'b> {
    owner: &'b Live<'a>,
    replay: Option<Live<'a>>,
    route: Value,
    identity: Value,
}

impl<'a> Write<'a, '_> {
    async fn run(&self, content: Value, replaces: Value, fold: Value) -> Done<Option<Live<'a>>> {
        let owner = self.owner;
        let event = owner.given("event");
        let chat: Value = owner.given("ref").field("session_id").await?;
        if let Some(epoch) = event.child("_stop_epoch").await? {
            let epoch: Value = epoch.field("").await?;
            // A person stopped the chat after this message came.
            if owner.call::<Value>("route_epoch", [&self.route]).await? != epoch {
                return Err(refusal_of("stale_generation", Some("route")));
            }
        }
        if let Some(same) = owner.given_or_none("coalesce")
            && let Some(row) = self.waiting(&chat, &same).await?
        {
            if let Some(replay) = &self.replay {
                replay.set("created", false).await?;
            }
            return owner.made_by(ROW, [row]).await;
        }
        let mut gate = json!(owner.make("gate_refusal", ()).await?);
        if gate.is_null()
            && let Some(replay) = &self.replay
            && replay.is_on("existing_only").await?
        {
            gate = json!(Object::name("gateway.session_automation:_EXISTING_ONLY"));
        }
        let hold = owner.other("gateway.session_automation:AdmissionHold");
        let hold = hold.part_of("", ()).await?;
        let mut named = json!({
            "epoch": inside(owner, "epoch"),
            "principal_id": principal(&self.route),
            "session_id": chat,
            "request_id": self.identity,
            "payload": content,
            "gate": gate,
            "supersedes": replaces,
            "fold": Value::Null,
            "hold_result": hold,
        });
        if !fold.is_null() {
            let skip = members(&fold).cloned().unwrap_or_default();
            let skip = Set {
                items: skip,
                is_frozen: true,
            };
            let join = "persistence.authority.admissions:QueuedFold";
            named["fold"] = made(join, &(&replaces, skip));
            named["supersedes"] = Value::Null;
        }
        let store = storage(owner).await?;
        let result = store.part_of_named("admissions.admit", (), named).await?;
        let is_new: bool = result.value(1).await?;
        if is_new && !replaces.is_null() {
            let is_held: Value = hold.field("held").await?;
            let row = json!([replaces, is_held]);
            tell(&owner.given("replaced"), "extend", [row]).await?;
        }
        if let Some(replay) = &self.replay {
            replay.set("created", is_new).await?;
        }
        owner.made_by(ROW, [result.item(0).await?]).await
    }

    /// A message in the queue that already does the work of this one.
    async fn waiting(&self, chat: &Value, same: &Live<'a>) -> Done<Option<Live<'a>>> {
        for row in rows_of(self.owner, chat, false).await?.items().await? {
            if is_word(&row.field("status").await?, "queued") && same.says("", [&row]).await? {
                return Ok(Some(row));
            }
        }
        Ok(None)
    }
}

/// Admits one message. `replaces` is a message in the queue that this one takes the place of, in the same write. With
/// `fold` it also takes the text of the other one.
async fn admit<'a>(
    owner: &Live<'a>,
    event: &Live<'a>,
    identity: Value,
    replaces: Value,
    fold: Value,
) -> Done<Option<Live<'a>>> {
    owner.call::<Value>("_require_admission_open", ()).await?;
    let args = (owner, Object::argument("adapter"), event, &identity);
    let shot = owner.other(SNAPSHOT).part_of("", args).await?;
    let content: Value = shot.value(0).await?;
    let entry = must(shot.item(1).await?)?;
    let route: Value = entry.field("session_key").await?;
    let chat = descriptor(&content).value("owner");
    let new = owner.other("gateway.session_automation:SessionRef");
    let place = new
        .part_of("", (inside(owner, "profile_id"), &chat))
        .await?;
    let native = Dictionary::or_empty(field(&content, "native_text_v1"));
    let source = if native.part("provenance").has("relay") {
        // The entry of the chat does not know the relay, so the place comes from the checked row.
        let restore = "gateway.session_envelope:restore_native_source";
        made(restore, &(&content, inside(owner, "runner")))
    } else {
        inside(event, "source")
    };
    let live = made("gateway.session_authority:LiveSession", &(source, &route));
    owner.make("sessions.setdefault", (&chat, live)).await?;
    let mut then = bound(owner, "_admitted", vec![json!(place), json!(event)]);
    let mut refused = bound(owner, "_wake_full_fifo", vec![json!(place)]);
    let gone = owner.other("builtins:list").part_of("", ()).await?;
    if !replaces.is_null() {
        let known = |then: Value| {
            json!({
                "authority": owner,
                "ref": place,
                "identity": identity,
                "replaces": replaces,
                "replaced": gone,
                "then": then,
            })
        };
        then = json!(owner.callback(DONE, known(then), &["row"]).await?);
        refused = json!(owner.callback(REFUSED, known(refused), &["exc"]).await?);
        // A stop at the same time must also stop the new message.
        let args = (owner, &place, &replaces, &identity, principal(&route));
        tell(&owner.other(HOLD), "reserve", args).await?;
    }
    let write = json!({
        "authority": owner,
        "event": event,
        "ref": place,
        "route": route,
        "identity": identity,
        "payload": content,
        "replaces": replaces,
        "fold": fold,
        "replaced": gone,
        "replay": Object::argument("replay"),
        "coalesce": Object::argument("coalesce"),
    });
    let write = owner.callback(WRITE, write, &[]).await?;
    let named = json!({
        "then": then,
        "ordered": true,
        "after": bound(owner, "_schedule_admitted", vec![json!(place)]),
        "refused": refused,
    });
    tracked_write(owner, json!(write), named).await
}

/// Wakes a chat for a part of the gateway, such as a loop or a plugin. The answer is `false` when the chat cannot take
/// it this way, and then nothing is in the queue.
async fn wake_route(
    run: &Live<'_>,
    source: &Live<'_>,
    text: Value,
    producer: &Value,
    request: Value,
) -> Done<bool> {
    let owner = active(run).await?;
    let key: Value = run.call("_session_key_for_source", [source]).await?;
    let restore = "gateway.session_local_recovery:restore_completion_route";
    // A closed local chat has no entry after a start of the gateway.
    run.function::<Value>(restore, (run, &key)).await?;
    let Some(owner) = owner else {
        return Ok(false);
    };
    let Some(entry) = entry_of(&owner, &str_of(&key)).await? else {
        return Ok(false);
    };
    let identity = wake(run, source, producer, request).await?;
    let chat: Value = entry.field("session_id").await?;
    let app: Value = source.field("platform").await?;
    let is_local = is_word(&app, "local") || is_detached(source).await?;
    let place = if is_local {
        let found = owner.made_by(DETACHED, (&owner, &key)).await?;
        let live = if let Some(found) = found {
            found.item(1).await?
        } else {
            let chat: Value = source.field("chat_id").await?;
            owner.make("sessions.get", [chat]).await?
        };
        let Some(live) = live else {
            return Ok(false);
        };
        if live.field::<Value>("route").await? != key {
            return Ok(false);
        }
        live.child("source").await?
    } else {
        let Some(proof) = proof_of(&owner, &chat, false, None).await? else {
            return Ok(false);
        };
        let mut known = Dictionary::or_empty(Some(&proof));
        known.take("media");
        let known = json!({"text": text, "native_text_v1": known});
        let old = run.other(NATIVE).part_of("", (known, run)).await?;
        old.child("source").await?
    };
    let data = json!({"gateway_session_key": key, "gateway_session_id": chat});
    let data = run.other("builtins:dict").part_of("", [data]).await?;
    if let Some(more) = run.given_or_none("metadata") {
        tell(&data, "update", [more]).await?;
    }
    let named = json!({
        "text": text,
        "message_type": Object::name("gateway.session_automation:MessageType.TEXT"),
        "source": place,
        "internal": true,
        "message_id": identity,
        "metadata": data,
    });
    let event = run.other(EVENT).part_of_named("", NONE, named).await?;
    if !is_local && let Some(epoch) = run.given_or_none("stop_epoch") {
        event.set("_stop_epoch", epoch).await?;
    }
    event
        .set(
            "_heartbeat_session_id",
            Object::argument("heartbeat_session_id"),
        )
        .await?;
    let mut row = Dictionary::default();
    row.put("identity", identity.as_str());
    tell(&event, "set_turn_origin", [origin(&row)]).await?;
    let named = json!({
        "replay": Object::argument("replay"),
        "coalesce": Object::argument("coalesce"),
    });
    let args = (Object::argument("adapter"), event, identity);
    owner.make_named("admit_automation", args, named).await?;
    Ok(true)
}
