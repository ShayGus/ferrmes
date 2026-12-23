//! The way of a new message into the queue, and the way of a message out of the queue before it runs.

use serde_json::{Value, json};

use super::{admitted_row, bring_back, row_of, written};
use crate::gateway::{
    busy::{NONE, Step, add_to, fields, made, partial, session_of, storage, values},
    commands::step::{except, reason, refusal},
    delivery::objects::shown,
    python::{json_dumps_compact, str_of},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Items, Tuple, is_true, is_word},
    },
};

const NATIVE_DONE: &str =
    "gateway.session_authority:SessionAuthority._admit_native.<locals>.admitted";
const NATIVE_AFTER: &str =
    "gateway.session_authority:SessionAuthority._admit_native.<locals>.<lambda>";
const NATIVE_REFUSED: &str =
    "gateway.session_authority:SessionAuthority._admit_native.<locals>.refused";
const FIND: &str = "gateway.session_authority:SessionAuthority._submit.<locals>.find";
const ADMIT: &str = "gateway.session_authority:SessionAuthority._submit.<locals>.admit";
const DONE: &str = "gateway.session_authority:SessionAuthority._submit.<locals>.admitted";
const TURNED_AWAY: &str = "gateway.session_authority:SessionAuthority._submit.<locals>.refused";
const RETIRE: &str = "gateway.session_authority:session_queue_hold.retire";

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_authority:SessionAuthority.admit_automation",
        |call| async {
            let owner = Live::argument(call, "self");
            let names = ["adapter", "event", "identity", "replaces", "fold"];
            let mut known = vec![json!(owner)];
            known.extend(names.map(|name| json!(owner.given(name))));
            let named =
                json!({"replay": owner.given("replay"), "coalesce": owner.given("coalesce")});
            let admit = owner.other("gateway.session_automation:admit_automation");
            admit.make_named("", known, named).await
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.admit_native",
        |call| async { admit_native(call).await }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._admit_native",
        |call| async { put_native(call).await }
    ),
    flow!(NATIVE_DONE, |call| async {
        let owner = Live::argument(call, "self");
        let row = Live::argument(call, "row");
        let mut target: Value = row.call("get", ["target_session_id"]).await?;
        if !is_true(&target) {
            target = session_of(&Live::argument(call, "ref")).await?;
        }
        let near = super::near_of(&owner, &target).await?;
        Live::argument(call, "committed").put("", 0, &near).await?;
        if let Some(rewrite) = Live::optional(call, "rewrite")
            && rewrite.is_on("applied").await?
        {
            rewrite.call::<Value>("on_commit", ()).await?;
        }
        owner
            .make("_admitted", (near, owner.given("event"), row))
            .await
    })
    .keeps(&["committed", "row"]),
    inner!(NATIVE_AFTER, |call| async {
        let owner = Live::argument(call, "self");
        let near = Live::argument(call, "committed")
            .part_of("__getitem__", [0])
            .await?;
        owner.call::<Value>("_schedule_admitted", [near]).await
    })
    .keeps(&["committed"]),
    flow!(NATIVE_REFUSED, |call| async {
        let error = Live::argument(call, "exc")
            .known_field::<Value>("reason")
            .await?;
        if error.is_none_or(|error| error != "queue_full") {
            return Ok(());
        }
        let owner = Live::argument(call, "self");
        let mut session = session_of(&Live::argument(call, "ref")).await?;
        if owner
            .call("rotated_owners.__contains__", [&session])
            .await?
        {
            let find = owner.part("_current_owner").await?;
            session = storage(&owner)
                .await?
                .call("aio.call", (find, session))
                .await?;
        }
        let near = super::near_of(&owner, &session).await?;
        owner
            .call::<Value>("_wake_full_fifo", [near])
            .await
            .map(drop)
    }),
    flow!(
        "gateway.session_authority:SessionAuthority._admit_native_write",
        |call| async { write_native(call).await }
    )
    .keeps(&["payload"]),
    flow!(
        "gateway.session_authority:SessionAuthority._admitted",
        |call| async {
            let owner = Live::argument(call, "self");
            let row = Live::argument(call, "row");
            if let Some(event) = Live::optional(call, "event") {
                event.set("_gateway_accepted", true).await?;
                let [status]: [Value; 1] = values(&row, &["status"]).await?;
                if is_word(&status, "queued")
                    && let Some(committed) = event.child("_on_commit").await?
                {
                    committed.call::<Value>("", ()).await?;
                }
                let mark = "gateway.session_authority:mark_producer_admission";
                owner.function::<Value>(mark, (&owner, event, &row)).await?;
            }
            owner
                .call::<Value>("_publish_pending", [owner.given("ref")])
                .await?;
            owner.make("_receipt", [row]).await
        }
    )
    .keeps(&["row"]),
    flow!(
        "gateway.session_authority:SessionAuthority._schedule_admitted",
        |call| async {
            let near = Live::argument(call, "ref");
            Live::argument(call, "self")
                .call::<Value>("_schedule", [near])
                .await
                .map(drop)
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._wake_full_fifo",
        |call| async {
            if let Some(error) = Live::optional(call, "exc") {
                let why = error.known_field::<Value>("reason").await?;
                if why.is_none_or(|why| why != "queue_full") {
                    return Ok(());
                }
            }
            let owner = Live::argument(call, "self");
            let near = Live::argument(call, "ref");
            let session = session_of(&near).await?;
            if owner.is_on("retiring").await?
                || owner.is_on("runner._draining").await?
                || !owner
                    .call::<bool>("sessions.__contains__", [session])
                    .await?
            {
                return Ok(());
            }
            owner.call::<Value>("_schedule", [near]).await.map(drop)
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.submit",
        |call| async { submit(call).await }
    )
    .keeps(&[
        "_kanban_card",
        "replaces",
        "supersedes",
        "api_target",
        "hosted",
    ]),
    flow!(
        "gateway.session_authority:SessionAuthority._submit",
        |call, queue_only: Value| async { put(call, queue_only).await }
    )
    .keeps(&[
        "_kanban_card",
        "replaces",
        "supersedes",
        "api_target",
        "hosted",
    ]),
    inner!(FIND, |call| async {
        let owner = Live::argument(call, "self");
        let request = Live::argument(call, "request");
        let (session, id): (Value, Value) =
            fields(&request, &["ref.session_id", "request_id"]).await?;
        let who: Value = Live::argument(call, "actor").field("subject").await?;
        let named = json!({"principal_id": who, "session_id": session, "request_id": id});
        let store = storage(&owner).await?;
        match store.make_named("admissions.find", (), named).await? {
            Some(row) => row_of(&row).await.map(Some),
            None => Ok(None),
        }
    }),
    inner!(ADMIT, |call| async { write(call).await }).keeps(&[
        "payload",
        "replaces",
        "supersedes",
        "api_target",
        "hosted",
    ]),
    flow!(DONE, |call, resumes_hold: Value| async {
        let owner = Live::argument(call, "self");
        let (near, request) = (Live::argument(call, "ref"), Live::argument(call, "request"));
        let result = Live::argument(call, "result");
        let row = result.make("__getitem__", [0]).await?;
        let is_new: Value = result.value(1).await?;
        let kept: Value = result.value(2).await?;
        let id: Value = request.field("request_id").await?;
        let named = json!({"committed": is_new});
        owner
            .other(RETIRE)
            .call_named::<Value>("", (&owner, &near, id), named)
            .await?;
        if is_true(&is_new) {
            if let (Some(trace), Some(row)) = (Live::optional(call, "_trace"), &row) {
                let [id]: [Value; 1] = values(row, &["admission_id"]).await?;
                let trace = trace.part_of("mark", ["admitted"]).await?;
                let park = "gateway.session_authority:park_turn_trace";
                owner.function::<Value>(park, (id, trace)).await?;
            }
            if is_true(&resumes_hold) {
                let accept = owner.other("gateway.session_authority:accept_person_input");
                let named = json!({"stops": owner.given("stops"), "kept": kept});
                let known = (&owner, owner.given("actor"), request);
                accept.call_named::<Value>("", known, named).await?;
            }
        }
        owner.make("_admitted", (near, Value::Null, row)).await
    })
    .keeps(&["result"]),
    inner!(TURNED_AWAY, |call| async {
        let owner = Live::argument(call, "self");
        let near = Live::argument(call, "ref");
        let id: Value = Live::argument(call, "request").field("request_id").await?;
        owner.function::<Value>(RETIRE, (&owner, &near, id)).await?;
        owner
            .call::<Value>("_wake_full_fifo", (near, owner.given("exc")))
            .await
    }),
    flow!(
        "gateway.session_authority:SessionAuthority._release_refused_capture",
        |call| async { drop_files(call).await }
    )
    .keeps(&["payload"]),
    flow!(
        "gateway.session_authority:SessionAuthority.receipt",
        |call, admission_id: Value| async { receipt(call, &admission_id).await }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.cancel_queued",
        |call, admission_id: Value| async {
            let owner = Live::argument(call, "self");
            let near = Live::argument(call, "ref");
            let known = (owner.given("actor"), &near, &admission_id);
            let before = owner.part_of("receipt", known).await?;
            // The write and what the others see of it are one task, and the caller cannot stop between them.
            let work = owner
                .later("_commit_cancel", (near, &admission_id, before))
                .await?;
            let track = "gateway.session_authority:track_mutation";
            let task = owner.other(track).later("", (&owner, work)).await?;
            let shield = owner.other("gateway.session_authority:asyncio.shield");
            let row = shield.part_of("", [task]).await?;
            // The files go in a write of their own. An error there goes to the caller, who can ask again.
            let clean = owner.other("gateway.session_ingress_media:release_admission_media");
            let known = (clean, storage(&owner).await?, admission_id);
            owner.function::<Value>("asyncio:to_thread", known).await?;
            owner.make("_receipt", [row]).await
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.cancel_or_claimed",
        |call, admission_id: Value| async {
            let owner = Live::argument(call, "self");
            let known = (owner.given("actor"), owner.given("ref"), &admission_id);
            match owner.call::<Value>("cancel_queued", known).await {
                Ok(_) => return Ok(None),
                Err(error) if reason(&error) == Some("stale_generation") => {}
                Err(error) => return Err(error),
            }
            // The turn started between the look of the caller and the cancel. The caller must stop it.
            let store = storage(&owner).await?;
            if let Some(row) = admitted_row(&store, &admission_id).await? {
                let [status]: [Value; 1] = values(&row, &["status"]).await?;
                if is_word(&status, "started") {
                    return Ok(Some(row));
                }
            }
            Err(refusal("stale_generation"))
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._commit_cancel",
        |call, admission_id: Value| async { commit_cancel(call, &admission_id).await }
    ),
];

/// A message of a chat app. It is in the queue before the app gets an answer.
async fn admit_native(call: &Call) -> Step<Option<Live<'_>>> {
    let owner = Live::argument(call, "self");
    let event = Live::argument(call, "event");
    let turn = owner.open("_route_turn", [&event], json!({})).await?;
    let fence = turn.object().ok();
    turn.leave(hold_files(&owner, &event, fence).await).await
}

/// No other end of a turn can delete the files of this message before it is in the queue.
async fn hold_files<'a>(
    owner: &Live<'a>,
    event: &Live<'a>,
    fence: Option<Live<'a>>,
) -> Step<Option<Live<'a>>> {
    let hold = owner.other("gateway.session_ingress_media:capture_lease");
    let files = hold.open("", [owner], json!({})).await?;
    let paths = files.object()?;
    let known = (event, fence, owner.given("after_prepare"));
    let mut done = owner.make("_admit_native", known).await;
    if done.is_err() {
        let clean = async {
            if !paths.is_on("write_started").await? {
                let drop_files = "gateway.session_ingress_media:abandon_capture";
                owner.function::<Value>(drop_files, [paths]).await?;
            }
            Ok(())
        };
        if let Err(error) = clean.await {
            done = Err(error);
        }
    }
    files.leave(done).await
}

async fn put_native(call: &Call) -> Step<Option<Live<'_>>> {
    let owner = Live::argument(call, "self");
    let event = Live::argument(call, "event");
    owner.call::<()>("_require_admission_open", ()).await?;
    let gateway = owner.part("runner").await?;
    let prepare = owner.other("gateway.session_envelope:prepare_native");
    let payload = prepare.part_of("", (&gateway, &event)).await?;
    if let Some(after) = Live::optional(call, "after_prepare") {
        after.call::<Value>("", (&gateway, &event)).await?;
    }
    let own = payload.part_of("__getitem__", ["native_text_v1"]).await?;
    let first = event.known_field::<Value>("_ingress_sha256").await?;
    if let Some(first) = first.filter(is_true) {
        own.put("", "ingress_sha256", first).await?;
    }
    let stamp = "gateway.session_moa_turn:stamp_moa_turn";
    owner.function::<Value>(stamp, (&event, &own)).await?;
    owner.call::<()>("_require_admission_open", ()).await?;
    let restore = owner.other("gateway.session_envelope:restore_native_source");
    let source = restore.part_of("", [&payload]).await?;
    let near = reserve(&owner, &source).await?;
    let session = session_of(&near).await?;
    let who = [
        "profile",
        "platform.value",
        "chat_id",
        "thread_id",
        "user_id",
    ];
    let who: Vec<Value> = fields(&source, &who).await?;
    let who = json_dumps_compact(&who)
        .map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))?;
    let id = request_id(&own).await?;
    let committed = owner.other("builtins:list").part_of("", [[&near]]).await?;
    // A /retry changes the conversation, in the same write that puts the message into the queue.
    let take = owner.other("gateway.session_retry_admission:take");
    let rewrite = take.make("", (&event, storage(&owner).await?)).await?;
    let scope = "gateway.session_ingress_media:_lease_scope.get";
    if let Some(scope) = owner.made_by(scope, ()).await? {
        scope.set("write_started", true).await?;
    }
    // From here a caller that goes away does not stop the write.
    let is_written = "gateway.session_authority:native_write_started.set";
    owner.made_by(is_written, [true]).await?;
    let known = json!({
        "self": owner, "event": event, "ref": near, "committed": committed, "rewrite": rewrite,
    });
    let then = owner.callback(NATIVE_DONE, known, &["row"]).await?;
    let known = json!({"self": owner, "committed": committed});
    let after = owner.callback(NATIVE_AFTER, known, &["_receipt"]).await?;
    let known = json!({"self": owner, "ref": near});
    let refused = owner.callback(NATIVE_REFUSED, known, &["exc"]).await?;
    let raw = event.child("raw_message").await?;
    // Some chat apps take their message back when its turn starts.
    let app = gateway.make("_adapter_for_source", [&source]).await?;
    let class = made("builtins:type", &[app]);
    let takes = made(
        "builtins:getattr",
        &(class, "claim_admission_turn", Value::Null),
    );
    let takes: bool = owner.function("builtins:callable", [takes]).await?;
    let named = json!({
        "principal_id": format!("messaging:{who}"), "session_id": session, "request_id": id,
        "payload": payload, "fence": Live::optional(call, "fence"), "rewrite": rewrite, "raw": raw,
        "owner_raw": if takes { json!(raw) } else { Value::Null },
        "relay_arrival": event.known_field::<Value>("_relay_arrival").await?,
    });
    let write = partial(&owner, [owner.part("_admit_native_write").await?], named).await?;
    let named = json!({"then": then, "ordered": true, "after": after, "refused": refused});
    written(&owner, write, named).await
}

/// The chat for this place of a chat app.
async fn reserve<'a>(owner: &Live<'a>, source: &Live<'a>) -> Step<Live<'a>> {
    let find = partial(
        owner,
        (owner.part("_reserve_route").await?, source),
        json!({}),
    )
    .await?;
    let place = written(owner, find, json!({})).await?;
    let place: Tuple<(Value, Value)> = owner.function("builtins:tuple", [place]).await?;
    let (session, route) = place.items;
    owner
        .part_of("_publish_route", (source, session, route))
        .await
}

/// The id of a message of a chat app. An edit of a message is a message of its own.
async fn request_id(own: &Live<'_>) -> Step<String> {
    let event = own.part_of("__getitem__", ["event"]).await?;
    let [id, edit]: [Value; 2] = values(&event, &["message_id", "edit_revision"]).await?;
    let mut text = if is_true(&id) {
        str_of(&id)
    } else {
        uuid::Uuid::new_v4().simple().to_string()
    };
    if is_true(&edit) {
        text = format!("{text}:edit:{}", str_of(&edit));
    }
    Ok(text)
}

/// The write of a message of a chat app, in the thread of the database and in the order of the messages.
async fn write_native(call: &Call) -> Step<Option<Live<'_>>> {
    let owner = Live::argument(call, "self");
    let payload = Live::argument(call, "payload");
    let own = payload
        .part_of("get", ("native_text_v1", json!({})))
        .await?;
    let fresh = own.part_of("get", ("media", NONE)).await?;
    let session: Value = owner
        .call("_current_owner", [owner.given("session_id")])
        .await?;
    let store = storage(&owner).await?;
    let raw = Live::optional(call, "owner_raw");
    let arrival = Live::optional(call, "relay_arrival");
    let publishes = raw.is_some() || arrival.is_some();
    if publishes {
        owner
            .hold("_raw_lock", add_to(&owner, "_raw_publishing"))
            .await?;
    }
    let work = async {
        let named = json!({
            "principal_id": owner.given("principal_id"), "session_id": session,
            "request_id": owner.given("request_id"), "payload": payload, "raw": owner.given("raw"),
        });
        let again = owner.other("gateway.session_ingress_media:reconcile_native_retry");
        let payload = again.part_of_named("", [&store], named).await?;
        let rewrite = Live::optional(call, "rewrite");
        let change = match &rewrite {
            Some(rewrite) => rewrite.child("rewrite").await?,
            None => None,
        };
        let named = json!({
            "epoch": owner.field::<Value>("epoch").await?, "principal_id": owner.given("principal_id"),
            "session_id": session, "request_id": owner.given("request_id"), "payload": payload,
            "gate": owner.make("gate_refusal", [owner.given("fence")]).await?, "rewrite": change,
        });
        let done = store.part_of_named("admissions.admit", (), named).await?;
        let row = done.part_of("__getitem__", [0]).await?;
        let is_new: Value = done.value(1).await?;
        if let Some(rewrite) = rewrite {
            rewrite.set("applied", &is_new).await?;
        }
        if is_true(&is_new) && publishes {
            // A running turn can take the row as soon as it is there, so these come before the end of the write.
            let id: Value = row.field("admission_id").await?;
            let work = async {
                if owner.call("_raw_taken.__contains__", [&id]).await? {
                    return Ok(());
                }
                if let Some(raw) = &raw {
                    owner.put("admission_raw", &id, raw).await?;
                }
                if let Some(arrival) = &arrival {
                    owner.put("_queued_relay_arrivals", &id, arrival).await?;
                }
                Ok(())
            };
            owner.hold("_raw_lock", work).await?;
        }
        row_of(&row).await.map(Some)
    };
    let mut done = except(work.await)?;
    if done.is_err() {
        let clean = async {
            let drop_lease = "gateway.session_ingress_media:drop_capture_lease";
            owner.function::<Value>(drop_lease, ()).await?;
            let named = json!({"retain_history": false});
            let release = owner.other("gateway.session_ingress_media:release_unheld_media");
            release
                .call_named::<Value>("", (&store, fresh), named)
                .await
        };
        if let Err(error) = clean.await {
            done = Err(error);
        }
    }
    if publishes {
        let work = async {
            let number = owner.field::<i64>("_raw_publishing").await? - 1;
            owner.set("_raw_publishing", number).await?;
            if number == 0 {
                owner.call::<()>("_raw_taken.clear", ()).await?;
            }
            Ok(())
        };
        owner.hold("_raw_lock", work).await?;
    }
    done
}

/// A message of a client.
async fn submit(call: &Call) -> Step<Option<Live<'_>>> {
    let owner = Live::argument(call, "self");
    let (actor, request) = (
        Live::argument(call, "actor"),
        Live::argument(call, "request"),
    );
    let near = request.part("ref").await?;
    let session = session_of(&near).await?;
    let named = json!({"session_id": session});
    let trace = owner.other("gateway.session_authority:TurnTrace");
    let trace = trace.part_of_named("", (), named).await?;
    owner
        .call::<()>("authorize", (&actor, &near, "session:submit"))
        .await?;
    if request.is_on("interrupt_admission_id").await? {
        owner
            .call::<()>("authorize", (&actor, &near, "session:control"))
            .await?;
    }
    let transport: Value = actor.field("transport_id").await?;
    if let Some(transport) = owner.make("events.get", [transport]).await? {
        let note = "gateway.session_authority:note_device_connection";
        owner
            .function::<Value>(note, (&owner, &session, transport))
            .await?;
    }
    let queue_only = call.get::<Value>("queue_while_restarting") == Some(Value::Bool(true));
    let work = async {
        // Another client can delete the chat while this one waits.
        owner
            .call::<()>("authorize", (&actor, &near, "session:submit"))
            .await?;
        let mut named = json!({"queue_only": queue_only, "_trace": trace});
        for name in [
            "_kanban_card",
            "replaces",
            "supersedes",
            "api_target",
            "hosted",
            "resumes_hold",
        ] {
            named[name] = json!(owner.given(name));
        }
        let work = owner.make_named("_submit", (&actor, &request), named);
        let hold = owner.other("gateway.session_ingress_media:capture_lease");
        hold.within("", NONE, work).await
    };
    let live = super::open_chat(&owner, &session).await?;
    live.hold("mutation_lock", work).await
}

/// The fields that a client can send with a message.
const KNOWN: [&str; 19] = [
    "text",
    "attachments",
    "finite",
    "unattended",
    "hermes_launched",
    "surface",
    "voice_context",
    "interrupted",
    "voice_turn",
    "voice_aside",
    "display_kind",
    "title_preview",
    "reply_to",
    "turn_author",
    "api_text",
    "goal_resume",
    "model_override",
    "clarify_batch",
    "client",
];

async fn put(call: &Call, queue_only: Value) -> Step<Option<Live<'_>>> {
    let owner = Live::argument(call, "self");
    let (actor, request) = (
        Live::argument(call, "actor"),
        Live::argument(call, "request"),
    );
    let way = json!({"queue_only": queue_only});
    owner
        .call_named::<()>("_require_admission_open", (), way)
        .await?;
    let given = request.part("payload").await?;
    let parts: Items<Value> = owner.function("builtins:list", [&given]).await?;
    let is_known = |name: &Value| name.as_str().is_some_and(|name| KNOWN.contains(&name));
    let is_good = request.field::<Value>("intent").await? == "queue"
        && parts.0.iter().any(|name| name == "text")
        && parts.0.iter().all(is_known);
    if !is_good {
        return Err(refusal("invalid_params"));
    }
    let text = given.make("get", ["text"]).await?;
    let text = text.ok_or_else(|| refusal("invalid_params"))?;
    if !text.is_one_of(&["builtins:str"]).await? {
        return Err(refusal("invalid_params"));
    }
    let near = request.part("ref").await?;
    let session = session_of(&near).await?;
    let payload = payload_of(&owner, &actor, &request, &given, text).await?;
    let live = super::open_chat(&owner, &session).await?;
    let source = live.child("source").await?;
    if let Some(source) = source {
        let who: Value = actor.field("subject").await?;
        let user: Value = source.field("user_id").await?;
        let same = "gateway.owner_identity:same_owner";
        if !owner.function::<bool>(same, (user, &who)).await? {
            // The right comes from this check, and not from the client.
            let right = json!({
                "profile_id": owner.field::<Value>("profile_id").await?,
                "session_id": session, "principal_id": who,
            });
            payload.put("", "local_operator_v1", right).await?;
        }
    }
    let mut known = json!({
        "self": owner, "actor": actor, "request": request, "payload": payload, "queue_only": queue_only,
    });
    for name in [
        "replaces",
        "supersedes",
        "api_target",
        "hosted",
        "resumes_hold",
    ] {
        known[name] = json!(owner.given(name));
    }
    let admit = owner.callback(ADMIT, known, &[]).await?;
    let known = json!({
        "self": owner, "actor": actor, "ref": near, "request": request, "_trace": owner.given("_trace"),
        "resumes_hold": owner.given("resumes_hold"), "stops": live.field::<Value>("hold_stops").await?,
    });
    let then = owner.callback(DONE, known, &["result"]).await?;
    let known = json!({"self": owner, "ref": near, "request": request});
    let refused = owner.callback(TURNED_AWAY, known, &["exc"]).await?;
    let after = (owner.part("_schedule_admitted").await?, &near);
    let after = partial(&owner, after, json!({})).await?;
    let named = json!({"then": then, "ordered": true, "after": after, "refused": refused});
    written(&owner, admit, named).await
}

/// What the queue keeps of a message of a client.
async fn payload_of<'a>(
    owner: &Live<'a>,
    actor: &Live<'a>,
    request: &Live<'a>,
    given: &Live<'a>,
    text: Live<'a>,
) -> Step<Live<'a>> {
    let finite = owner.other("gateway.session_finite:admit_finite");
    let finite = finite.part_of("", [given]).await?;
    let payload = owner.other("builtins:dict").part_of("", ()).await?;
    payload.put("", "text", text).await?;
    payload.call::<()>("update", [finite]).await?;
    for part in [
        "gateway.session_surface:admit_surface",
        "gateway.session_display:admit_display",
        "gateway.session_cli_turn:admit_cli_turn",
    ] {
        let part = owner.other(part).part_of("", [given]).await?;
        payload.call::<()>("update", [part]).await?;
    }
    let known = json!({"self": owner, "actor": actor, "request": request});
    let find = owner.callback(FIND, known, &[]).await?;
    let files = given.make("get", ["attachments"]).await?;
    let admit = owner.other("gateway.session_ingress_media:admit_attachments");
    let files = admit
        .part_of_named("", [files], json!({"admitted": find}))
        .await?;
    payload.call::<()>("update", [files]).await?;
    if let Some(card) = owner.given_or_none("_kanban_card") {
        payload.put("", "kanban_card_v1", card).await?;
    }
    Ok(payload)
}

/// The write of a message of a client, in the thread of the database.
async fn write(call: &Call) -> Step<Value> {
    let owner = Live::argument(call, "self");
    let (request, payload) = (
        Live::argument(call, "request"),
        Live::argument(call, "payload"),
    );
    let hold = owner
        .other("gateway.session_authority:AdmissionHold")
        .part_of("", ())
        .await?;
    let work = async {
        let (session, id, redirects, intent): (Value, Value, Value, Value) = {
            let names = [
                "ref.session_id",
                "request_id",
                "interrupt_admission_id",
                "intent",
            ];
            fields(&request, &names).await?
        };
        let store = storage(&owner).await?;
        let gate = json!({"queue_only": owner.given("queue_only")});
        let resumes: Value = call.get("resumes_hold").unwrap_or_default();
        let named = json!({
            "epoch": owner.field::<Value>("epoch").await?,
            "principal_id": Live::argument(call, "actor").field::<Value>("subject").await?,
            "session_id": session, "request_id": id, "payload": payload,
            "intent": if is_true(&redirects) { json!("redirect") } else { intent },
            "gate": owner.make_named("gate_refusal", (), gate).await?,
            "replaces": owner.given("replaces"), "supersedes": owner.given("supersedes"),
            "api_target": owner.given("api_target"), "hosted": owner.given("hosted"),
            "resumes_hold": is_true(&resumes), "hold_result": hold,
        });
        let done = store.part_of_named("admissions.admit", (), named).await?;
        let row = row_of(&done.part_of("__getitem__", [0]).await?).await?;
        let items = (row, done.item(1).await?, hold.field::<Value>("kept").await?);
        Ok(json!(Tuple { items }))
    };
    let done = except(work.await)?;
    if done.is_err() {
        owner
            .call::<Value>("_release_refused_capture", (request, payload))
            .await?;
    }
    done
}

/// The files of a message that did not come into the queue. When this does not work, a later clean-up takes them.
async fn drop_files(call: &Call) -> Step<()> {
    let owner = Live::argument(call, "self");
    let payload = Live::argument(call, "payload");
    let files = payload
        .part_of("get", ("attachments_v1", json!({})))
        .await?;
    let files = files.part_of("get", ("media", NONE)).await?;
    if !files.is_true().await? {
        return Ok(());
    }
    let drop_lease = "gateway.session_ingress_media:drop_capture_lease";
    owner.function::<Value>(drop_lease, ()).await?;
    let work = async {
        let store = storage(&owner).await?;
        let names = owner.other("session_rules.media:admission_media_references");
        let names = names
            .part_of("", [json!({"attachments_v1": {"media": files}})])
            .await?;
        store
            .call::<Value>("admissions.record_retired_media", [names])
            .await?;
        let place = store.part("scope.profile_dir").await?;
        let collect = "session_retention:collect_retired_media";
        owner.function::<Value>(collect, (&store, place)).await
    };
    if let Err(error) = except(work.await)? {
        let id: Value = Live::argument(call, "request").field("request_id").await?;
        let (id, error) = (shown(&id), error.text());
        tracing::error!("Releasing refused attachments of request {id} failed: {error}");
    }
    Ok(())
}

/// The state of a message, for the client that sent it.
async fn receipt<'a>(call: &'a Call, id: &Value) -> Step<Option<Live<'a>>> {
    let owner = Live::argument(call, "self");
    let (actor, near) = (Live::argument(call, "actor"), Live::argument(call, "ref"));
    owner
        .call::<()>("authorize", (&actor, &near, "session:submit"))
        .await?;
    let store = storage(&owner).await?;
    let session = session_of(&near).await?;
    // A full disk ends a turn for its viewers before the end is saved. A client must not see it as still running.
    let mut end = None;
    if let Some(live) = owner.make("sessions.get", [&session]).await? {
        end = live
            .hold("event_stream.lock", live.make("shown.get", [id]))
            .await?;
    }
    let Some(mut row) = admitted_row(&store, id).await? else {
        return Err(refusal("not_found"));
    };
    let names = ["target_session_id", "principal_id", "status"];
    let [target, sender, status]: [Value; 3] = values(&row, &names).await?;
    if target != session {
        return Err(refusal("not_found"));
    }
    let who: Value = actor.field("subject").await?;
    let same = "gateway.owner_identity:same_owner";
    if !owner.function::<bool>(same, (sender, who)).await? {
        let rights = actor.part("capabilities").await?;
        if !owner
            .function::<bool>("operator:contains", (rights, "session:control"))
            .await?
        {
            return Err(refusal("permission_denied"));
        }
    }
    bring_back(&owner, &session).await?;
    let Some(live) = owner.make("sessions.get", [&session]).await? else {
        return Err(refusal("not_found"));
    };
    let work = async {
        if end.is_none() {
            end = live.make("shown.get", [id]).await?;
        }
        match &end {
            // The end of the turn can be saved, and the viewers do not have it yet.
            None => {
                if let Some(claim) = live.make("settling.get", [id]).await? {
                    row = claim;
                }
            }
            Some(end) if !is_word(&status, "terminal") => {
                row = end.part_of("__getitem__", [0]).await?;
            }
            Some(_) => {}
        }
        Ok(())
    };
    live.hold("event_stream.lock", work).await?;
    owner.make("_receipt", [row]).await
}

async fn commit_cancel<'a>(call: &'a Call, id: &Value) -> Step<Live<'a>> {
    let owner = Live::argument(call, "self");
    let near = Live::argument(call, "ref");
    let before: Value = Live::argument(call, "before").field("status").await?;
    if is_word(&before, "queued") {
        // The others must hear of the end also when this stops after the write. The next try pays it then.
        owner.call::<()>("cancel_obligations.add", [id]).await?;
    }
    let store = storage(&owner).await?;
    let epoch: Value = owner.field("epoch").await?;
    let named = json!({"epoch": epoch, "admission_id": id});
    let record = store
        .part_of_named("aio.admissions.cancel", (), named)
        .await;
    let record = match record {
        Err(error) if reason(&error).is_some() => {
            owner.call::<()>("cancel_obligations.discard", [id]).await?;
            return Err(error);
        }
        record => record?,
    };
    let row = row_of(&record).await?;
    let [status, outcome]: [Value; 2] = values(&row, &["status", "outcome"]).await?;
    if is_word(&status, "terminal")
        && is_word(&outcome, "cancelled")
        && owner.call("cancel_obligations.__contains__", [id]).await?
    {
        owner.call::<Value>("_settle_cancelled", (near, id)).await?;
    } else {
        if !is_word(&status, "queued") {
            owner.call::<()>("cancel_obligations.discard", [id]).await?;
        }
        owner.call::<Value>("_publish_pending", [near]).await?;
    }
    Ok(row)
}
