//! Who may ask for a chat, whether the gateway takes new messages, and which place of a chat app belongs to which chat.

use serde_json::{Value, json};

use super::{REFUSED, near_of, open_chat, rows_of};
use crate::gateway::{
    busy::{Step, fields, made, session_of, storage},
    commands::step::{is_a, refusal},
    python::str_of,
    rules::{
        Call, Rule,
        live::Live,
        macros::flow,
        values::{Items, Tuple, is_true, is_word},
    },
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_authority:SessionAuthority.authorize",
        |call, capability: Value| async { authorize(call, &capability).await }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._require_admission_open",
        |call, queue_only: Value| async {
            let owner = Live::argument(call, "self");
            let is_closed = if owner.is_on("retiring").await? {
                true
            } else if owner.is_on("runner._draining").await? {
                // The end of the gateway can wait for the running turn. Then a message still goes into the queue,
                // and the next gateway runs it.
                let waits = owner.other("gateway.drain_control:restart_wait_open");
                let gateway = owner.part("runner").await?;
                !(is_true(&queue_only) && waits.says("", [gateway]).await?)
            } else {
                false
            };
            if is_closed {
                return Err(refusal("runtime_draining"));
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.gate_refusal",
        |call, queue_only: Value| async {
            let owner = Live::argument(call, "self");
            let named = json!({"queue_only": queue_only});
            let work = async {
                owner
                    .call_named::<()>("_require_admission_open", (), named)
                    .await?;
                match Live::optional(call, "check") {
                    Some(check) => check.call::<Value>("", ()).await.map(drop),
                    None => Ok(()),
                }
            };
            match work.await {
                Ok(()) => Ok(None),
                Err(error) if is_a(&owner, &error, REFUSED).await? => {
                    let named =
                        json!({"field": error.field("field"), "detail": error.field("detail")});
                    let refusal = owner.other("persistence.authority.admissions:GateRefusal");
                    refusal.make_named("", [error.field("reason")], named).await
                }
                Err(error) => Err(error),
            }
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.register",
        |call| async {
            let owner = Live::argument(call, "self");
            let source = Live::argument(call, "source");
            let place: Tuple<(Value, Value)> = owner.call("_reserve_route", [&source]).await?;
            let (session, route) = place.items;
            owner.make("_publish_route", (source, session, route)).await
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._reserve_route",
        |call| async {
            let owner = Live::argument(call, "self");
            let source = Live::argument(call, "source");
            owner.call::<()>("_require_admission_open", ()).await?;
            let find = "runner.session_store.get_or_create_session";
            let entry = owner.part_of(find, [&source]).await?;
            let (session, key): (Value, Value) =
                fields(&entry, &["session_id", "session_key"]).await?;
            let session: Value = owner.call("logical_owner", [session]).await?;
            let store = storage(&owner).await?;
            if store.make("sessions.get", [&session]).await?.is_none() {
                let app: Value = source.field("platform.value").await?;
                let named = json!({"session_id": session, "source": app});
                let row = owner.other("persistence.conversation.sessions:NewSession");
                let row = row.part_of_named("", (), named).await?;
                store.call::<Value>("sessions.create", [row]).await?;
            }
            let items = (session, key);
            Ok(Tuple { items })
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._publish_route",
        |call, sid: Value, route: Value| async {
            let owner = Live::argument(call, "self");
            let source = Live::argument(call, "source");
            owner.call::<()>("_require_admission_open", ()).await?;
            if !owner.call::<bool>("sessions.__contains__", [&sid]).await? {
                let live = owner.other("gateway.session_authority:LiveSession");
                let live = live.part_of("", (&source, &route)).await?;
                owner.put("sessions", &sid, live).await?;
            }
            owner.call::<()>("name_lane", (route, &sid, source)).await?;
            near_of(&owner, &sid).await
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.name_lane",
        |call, route: Value, sid: Value| async {
            let owner = Live::argument(call, "self");
            let source = Live::argument(call, "source");
            let ids: Vec<Value> = {
                let chats = owner.part("sessions").await?;
                owner.function("builtins:list", [chats]).await?
            };
            for id in ids {
                let other = open_chat(&owner, &id).await?;
                if id != sid && other.field::<Value>("route").await? == route {
                    // The person can still use it in the app, but nothing of it goes to the chat app.
                    let detach = "gateway.session_detached:detach";
                    owner.function::<Value>(detach, (&owner, other, id)).await?;
                }
            }
            let Some(live) = owner.make("sessions.get", [&sid]).await? else {
                return Ok(());
            };
            let old: Value = live.field("route").await?;
            if old == route {
                return Ok(());
            }
            let was_apart = live.is_on("detached").await?;
            live.set("source", &source).await?;
            live.set("route", route).await?;
            let release = "gateway.session_authority:release_if_not_local";
            owner
                .function::<Value>(release, (&owner, sid, source))
                .await?;
            if was_apart && !old.is_null() {
                let forget = "gateway.session_detached:forget_detached";
                owner.function::<Value>(forget, (&owner, old)).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.agent",
        |call| async {
            let owner = Live::argument(call, "self");
            let session = session_of(&Live::argument(call, "ref")).await?;
            let live = open_chat(&owner, &session).await?;
            let gateway = owner.part("runner").await?;
            let route: Value = live.field("route").await?;
            let key = "gateway.session_detached:running_key";
            let key: Value = owner.function(key, (&gateway, route, session)).await?;
            let name = if gateway.child("_resident_agent_for").await?.is_some() {
                "_resident_agent_for"
            } else {
                "_cached_agent_for"
            };
            gateway.make(name, [key]).await
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._pending_rows",
        |call| async {
            let owner = Live::argument(call, "self");
            let session = session_of(&Live::argument(call, "ref")).await?;
            let live = owner.make("sessions.get", [&session]).await?;
            // First what the clients saw, then the rows. A turn that ends between the two still has its mark.
            let shown = "gateway.session_authority:shown_before_read";
            let shown = owner.made_by(shown, [&live]).await?;
            let named = json!({"session_id": session});
            let store = storage(&owner).await?;
            let rows = store.part_of_named("admissions.list", (), named).await?;
            let rows = rows_of(&rows).await?;
            match live {
                Some(live) => {
                    let mask = owner.other("gateway.session_authority:masked_pending");
                    mask.part_of("", (live, rows, shown)).await
                }
                None => Ok(rows),
            }
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._handle",
        |call| async {
            let owner = Live::argument(call, "self");
            let near = Live::argument(call, "ref");
            let session = session_of(&near).await?;
            let store = storage(&owner).await?;
            let Some(row) = store.make("sessions.get", [session]).await? else {
                return Err(refusal("not_found"));
            };
            let rows = owner.part_of("_pending_rows", [&near]).await?;
            let status = made("operator:itemgetter", &["status"]);
            let states: Vec<Value> = {
                let states = made("builtins:map", &(status, rows));
                owner.function("builtins:list", [states]).await?
            };
            let state = ["unknown", "started"]
                .into_iter()
                .find(|state| states.iter().any(|status| is_word(status, state)));
            let state = match state {
                Some("started") => "running",
                Some(state) => state,
                None => "idle",
            };
            let (instance, epoch): (Value, Value) =
                fields(&owner, &["instance_id", "epoch"]).await?;
            let (revision, turn): (Value, Value) =
                fields(&row, &["runtime_revision", "runtime_generation"]).await?;
            let handle = owner.other("gateway.session_contract:SessionHandle");
            handle
                .make("", (near, instance, epoch, revision, turn, state))
                .await
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.resolve",
        |call| async {
            let owner = Live::argument(call, "self");
            let near = Live::argument(call, "ref");
            let known = (Live::argument(call, "actor"), &near, "session:read");
            owner.call::<()>("authorize", known).await?;
            owner.make("_handle", [near]).await
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.unless_deleted",
        |call| async {
            let owner = Live::argument(call, "self");
            match Live::argument(call, "read").make("", ()).await {
                Err(error) if is_a(&owner, &error, REFUSED).await? => {
                    let session = session_of(&Live::argument(call, "ref")).await?;
                    let row = storage(&owner)
                        .await?
                        .make("sessions.get", [session])
                        .await?;
                    Err(if row.is_none() {
                        refusal("not_found")
                    } else {
                        error
                    })
                }
                done => done,
            }
        }
    ),
];

/// The first step of each request. After it, the chat is open.
async fn authorize(call: &Call, right: &Value) -> Step<()> {
    let owner = Live::argument(call, "self");
    let (actor, near) = (Live::argument(call, "actor"), Live::argument(call, "ref"));
    let check = "gateway.session_authorities:require_serving";
    owner.function::<Value>(check, [&owner]).await?;
    let (profile, session): (Value, Value) = fields(&near, &["profile_id", "session_id"]).await?;
    let (own, subject): (Value, Value) = fields(&actor, &["profile_id", "subject"]).await?;
    let served: Value = owner.field("profile_id").await?;
    if own != served || profile != served {
        return Err(refusal("profile_mismatch"));
    }
    let rights: Items<Value> = {
        let rights = actor.part("capabilities").await?;
        owner.function("builtins:list", [rights]).await?
    };
    let may = |right: &Value| rights.0.contains(right);
    if !may(right) {
        return Err(refusal("permission_denied"));
    }
    if !owner
        .call::<bool>("sessions.__contains__", [&session])
        .await?
    {
        open(&owner, &actor, &session).await?;
    }
    let live = open_chat(&owner, &session).await?;
    let is_old = "gateway.session_history_mount:is_history_mount";
    if owner.other(is_old).says("", [&live]).await? {
        let may_read = "gateway.session_history_mount:require_history_access";
        owner
            .function::<Value>(may_read, (&owner, &actor, &session, right))
            .await?;
    }
    // The chat could change its object, so this reads it again.
    if let Some(source) = open_chat(&owner, &session).await?.child("source").await? {
        let app: Value = source.field("platform").await?;
        let is_local = app.get("v").is_some_and(|app| app == "local");
        let same = "gateway.owner_identity:same_owner";
        if is_local
            && !may(&json!("session:operator"))
            && !owner
                .other(same)
                .says("", (source.field::<Value>("user_id").await?, subject))
                .await?
        {
            return Err(refusal("permission_denied"));
        }
    }
    let touch = "gateway.session_retirement:touch_restored";
    owner
        .function::<Value>(touch, (&owner, session))
        .await
        .map(drop)
}

/// Opens a chat that is only in the database: a chat of a client, of a chat app, or of the HTTP interface.
async fn open(owner: &Live<'_>, actor: &Live<'_>, session: &Value) -> Step<()> {
    let store = storage(owner).await?;
    let Some(row) = store.make("sessions.get", [session]).await? else {
        return Err(refusal("not_found"));
    };
    let marks = store.part_of("bindings.binding_marks", [session]).await?;
    let chat: Value = row.field("chat_id").await?;
    let chat = Some(chat)
        .filter(is_true)
        .map_or_default(|chat| str_of(&chat));
    if marks.is_on("policy").await? || marks.is_on("legacy").await? || chat.starts_with("local-") {
        let restore = "gateway.session_local_recovery:restore_local_session";
        return owner
            .function::<Value>(restore, (owner, session))
            .await
            .map(drop);
    }
    let restore = "gateway.session_route_recovery:restore_routed_session";
    if owner.made_by(restore, (owner, session)).await?.is_some() {
        return Ok(());
    }
    let mount = "gateway.session_history_mount:mount_history";
    if !owner.other(mount).says("", (owner, actor, session)).await? {
        let restore = "gateway.session_api:restore_api_session";
        owner.function::<Value>(restore, (owner, session)).await?;
    }
    Ok(())
}
