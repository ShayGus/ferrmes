//! The start of the owner of the chats, and the chats that the last gateway left open.

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use super::{REFUSED, near_of, rows_of};
use crate::gateway::{
    busy::{Step, storage, values},
    commands::step::{except, is_a, refusal},
    delivery::objects::{quoted, shown},
    rules::{
        Call, Rule,
        live::Live,
        macros::flow,
        values::{is_true, is_word},
    },
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_authority:SessionAuthority.recover_native_sessions",
        |call| async { recover(call).await }
    ),
    flow!(
        "gateway.session_authority:backfill_legacy_session_owners",
        |call| async {
            // A chat from before this rule has no owner. The profile of the database becomes its owner.
            let store = Live::argument(call, "store");
            let owner: Value = store.call("sessions.store_owner", ()).await?;
            if !is_true(&owner) {
                return Ok(json!(0));
            }
            let named = json!({"stamp": owner});
            let done = store.call_named::<Value>("sessions.backfill_session_owners", (), named);
            let count = match except(done.await)? {
                Ok(count) => count,
                Err(error) => {
                    let (place, error) = (place_of(&store).await?, error.text());
                    tracing::warn!("Legacy session owner backfill failed for {place}: {error}");
                    return Ok(json!(0));
                }
            };
            if is_true(&count) {
                let (number, owner) = (shown(&count), quoted(&store, owner).await?);
                tracing::info!("Stamped {number} legacy session row(s) with owner profile {owner}");
            }
            Ok(count)
        }
    ),
    flow!(
        "gateway.session_authority:backfill_compression_created_sources",
        |call| async {
            // A long conversation goes on in a new row. An old first row does not say where the chat came from.
            let store = Live::argument(call, "store");
            let done = store
                .call::<Value>("lineage.stamp_legacy_compression_chains", ())
                .await;
            let count = match except(done)? {
                Ok(count) => count,
                Err(error) => {
                    let (place, error) = (place_of(&store).await?, error.text());
                    tracing::warn!("Compression created_source repair failed for {place}: {error}");
                    return Ok(json!(0));
                }
            };
            if is_true(&count) {
                let number = shown(&count);
                tracing::info!("Stamped created_source on {number} compressed session row(s)");
            }
            Ok(count)
        }
    ),
    flow!(
        "gateway.session_authority:initialize_session_authority",
        |call, register: Value| async { start(call, is_true(&register)).await }
    ),
];

/// The place of a database, for the log.
async fn place_of(store: &Live<'_>) -> Step<String> {
    let scope = store.part("scope").await?;
    let place = store.other("persistence_assembly:store_location");
    let place = place.make("", [scope]).await?;
    store.function("builtins:str", [place]).await
}

/// Opens the chats of the chat apps again. The answer says for each one if it is ready.
async fn recover(call: &Call) -> Step<Map<String, Value>> {
    let owner = Live::argument(call, "self");
    let chats = owner
        .other("builtins:list")
        .part_of("", [owner.given("bindings")])
        .await?;
    let chats = chats.items().await?;
    let mut counts = HashMap::new();
    let mut names = Vec::new();
    for chat in &chats {
        let name: String = chat.value(0).await?;
        *counts.entry(name.clone()).or_insert(0) += 1;
        names.push(name);
    }
    let mut states = Map::new();
    for (chat, name) in chats.iter().zip(names) {
        let is_single = counts.get(&name) == Some(&1);
        let state = match recover_one(&owner, chat, &json!(name), is_single).await {
            Ok(()) => json!("ready"),
            Err(error) if is_a(&owner, &error, REFUSED).await? => error.field("reason").clone(),
            Err(error) => return Err(error),
        };
        states.insert(name, state);
    }
    Ok(states)
}

async fn recover_one(owner: &Live<'_>, chat: &Live<'_>, id: &Value, is_single: bool) -> Step<()> {
    if !is_single {
        return Err(refusal("admission_conflict"));
    }
    let named = json!({"session_id": id, "pending_only": false});
    let records = storage(owner)
        .await?
        .part_of_named("admissions.list", (), named)
        .await?;
    let mut rows = Vec::new();
    for row in rows_of(&records).await?.items().await? {
        let payload = row.part_of("__getitem__", ["payload"]).await?;
        let [state]: [Value; 1] = values(&row, &["status"]).await?;
        let is_native: bool = payload.call("__contains__", ["native_text_v1"]).await?;
        rows.push((row, payload, state, is_native));
    }
    let Some((_, last, ..)) = rows.iter().rfind(|(.., is_native)| *is_native) else {
        return Err(refusal("not_found"));
    };
    let near = near_of(owner, id).await?;
    let place: Value = owner.call("physical_target", [&near]).await?;
    let gateway = owner.part("runner").await?;
    let (source, app) = (chat.item(1).await?, chat.item(2).await?);
    let check = owner.other("gateway.session_envelope:check_native_route");
    let found = check
        .part_of("", (&gateway, last, &place, &source, &app))
        .await?;
    let (own, route) = (found.item(0).await?, found.item(1).await?);
    for (row, payload, state, is_native) in &rows {
        if !is_word(state, "queued") {
            continue;
        }
        if *is_native {
            check
                .make("", (&gateway, payload, &place, &source, &app))
                .await?;
        } else if payload
            .call("__contains__", ["local_automation_v1"])
            .await?
        {
            let check = owner.other("gateway.session_automation:check_local_automation");
            check
                .make_named("", (owner, &near, row), json!({"route": route}))
                .await?;
        } else {
            let check = owner.other("gateway.session_operator:check_local_input");
            check
                .make_named("", (owner, &near, row), json!({"source": own}))
                .await?;
        }
    }
    owner.call::<()>("_require_admission_open", ()).await?;
    let live = owner.other("gateway.session_authority:LiveSession");
    let live = live.part_of("", (own, route)).await?;
    owner.make("sessions.setdefault", (id, live)).await?;
    if rows
        .iter()
        .any(|(_, _, state, _)| is_word(state, "unknown"))
    {
        // The chat hears of the lost message now, and the messages after it get their turn.
        let settle = owner.other("gateway.session_unattended_unknown:settle_unattended_unknown");
        if !settle.says("", (owner, &near)).await? {
            return Err(refusal("unknown_execution"));
        }
    }
    owner.call::<Value>("_schedule", [near]).await.map(drop)
}

/// The start, when this gateway alone has the profile and before the chat apps connect.
async fn start(call: &Call, registers: bool) -> Step<Live<'_>> {
    let gateway = Live::argument(call, "runner");
    let store = match Live::optional(call, "persistence") {
        Some(store) => Some(store),
        None => {
            gateway
                .make("session_store._scoped_persistence", ())
                .await?
        }
    };
    let Some(store) = store else {
        let why = "the session store has no storage interface handle";
        return Err(crate::gateway::rules::HermesError::new(
            "persistence:StoreUnavailable",
            why,
        ));
    };
    let key: Value = store.field("scope.hermes_home_key").await?;
    let instance = gateway.given("instance_id");
    let named = json!({"instance_id": instance});
    let epoch: Value = store
        .call_named("aio.runtime.begin_epoch", (), named)
        .await?;
    let to_thread = gateway.other("gateway.session_authority:asyncio.to_thread");
    // A yes that a person gave to the last gateway does not count any more.
    let prompts = gateway.other("gateway.session_prompt_restore:reconcile_owner_prompts");
    to_thread
        .call::<Value>("", (prompts, &store, &epoch))
        .await?;
    store
        .call_named::<Value>("aio.admissions.recover", (), json!({"epoch": epoch}))
        .await?;
    let settle = "gateway.session_unattended_unknown:settle_recovered_unattended";
    to_thread
        .call::<Value>("", (gateway.other(settle), &store, &epoch))
        .await?;
    for fill in [
        "backfill_legacy_session_owners",
        "backfill_compression_created_sources",
    ] {
        let fill = gateway.other(&format!("gateway.session_authority:{fill}"));
        store.call::<Value>("aio.call", (fill, &store)).await?;
    }
    let receipts = gateway.other("gateway.session_local_recovery:release_handed_off_receipts");
    receipts
        .call_named::<Value>("", [&store], json!({"epoch": epoch}))
        .await?;
    let sessions = gateway.part("session_store").await?;
    let bots = gateway.other("gateway.session_bot:release_superseded_bot_chat_at_boot");
    to_thread
        .call::<Value>("", (bots, &store, &sessions))
        .await?;
    let named = json!({
        "profile_id": gateway.given("profile_id"), "instance_id": instance, "epoch": epoch,
        "persistence": store,
    });
    let owner = gateway.other("gateway.session_authority:SessionAuthority");
    let owner = owner.part_of_named("", [&gateway], named).await?;
    let now = "gateway.session_authority:asyncio.get_running_loop";
    owner.set("_loop", gateway.made_by(now, ()).await?).await?;
    let recover = gateway.other("gateway.session_local_startup:recover_local_sessions_async");
    recover
        .call_named::<Value>("", [&owner], json!({"initial": true}))
        .await?;
    if registers {
        gateway.set("session_authority", &owner).await?;
    }
    gateway
        .function::<Value>("gateway.session_cron:bind_owner", [&owner])
        .await?;
    if registers {
        sessions.set("_local_authority_epoch", &epoch).await?;
    }
    if sessions.child("_local_authority_epochs").await?.is_none() {
        sessions.set("_local_authority_epochs", json!({})).await?;
    }
    sessions.put("_local_authority_epochs", key, epoch).await?;
    let watch = "gateway.session_detached:watch_routes";
    gateway
        .function::<Value>(watch, (&gateway, sessions))
        .await?;
    Ok(owner)
}
