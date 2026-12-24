//! The rooms of the old Desktop server go to the gateway. First that server loses the right to write a room, and then
//! the gateway copies the room. Each step can run again, so a crash between them loses nothing.

use std::path::Path;

use serde_json::{Value, json};

use super::{KEPT, ROOM_ERROR, checks::clock, log::actor_id};
use crate::gateway::{
    access::{
        ask::{Done, is_a},
        dictionary::Dictionary,
    },
    automation::{bots::door::text_of, tools::storage},
    python::{str_of, whole_number},
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner, plain},
        values::{HermesPath, Items, is_true},
    },
    turn::tools::{attributes, in_new_thread, tell},
};

const SOURCE: &str = "gateway.hosted_rooms_gateway_import:source_for";
const STORE: &str = "gateway.hosted_rooms_gateway_import:_store";
const HANDOFF: &str = "gateway.hosted_rooms_gateway_import:handoff_gateway_id";
const OWN: &str = "gateway.hosted_rooms:local_authority_gateway_id";
const IMPORT: &str = "gateway.hosted_rooms_gateway_import:import_standalone_rooms";
const RUN: &str = "gateway.hosted_rooms_gateway_import:import_after_ready.<locals>.run";
/// The rooms on one page.
const PAGE: usize = 500;

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(HANDOFF, |call| async {
        let own: String = Live::name(call, OWN).call("", ()).await?;
        Ok(format!("{own}:gateway-store"))
    }),
    plain!(SOURCE, &[], |_call, target_db: Value| {
        let target = text_of(&target_db);
        let target = Path::new(&target);
        let source = target.with_file_name("shared-state.db");
        let is_there =
            target.file_name().is_some_and(|name| name == "state.db") && source.is_file();
        is_there.then_some(HermesPath { path: source })
    }),
    flow!(STORE, |call, db_path: Value| async {
        let near = Live::name(call, "persistence_assembly:open_persistence");
        let file = text_of(&db_path);
        let home = HermesPath {
            path: Path::new(&file).parent().unwrap_or(Path::new("")).into(),
        };
        let scope = near.other("persistence_assembly:profile_scope");
        let scope = scope.make_named("", (), json!({"home": home})).await?;
        near.part_of("", [scope]).await
    }),
    flow!(
        "gateway.hosted_rooms_gateway_import:_fence_source",
        |call, local_id: Value, handoff_id: Value| async {
            fence(&Live::argument(call, "store"), &local_id, &handoff_id).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_rooms_gateway_import:handed_room_ids",
        |call, source: Value| async {
            let near = Live::name(call, STORE);
            let scope = near.open("", [source], json!({})).await?;
            let store = scope.object()?;
            let ids = async {
                let to: Value = near.function(HANDOFF, ()).await?;
                let named = json!({"handoff_gateway_id": to});
                let ids = store
                    .make_named("hosted_rooms.handed_room_ids", (), named)
                    .await?;
                near.other("builtins:set").part_of("", [ids]).await
            };
            scope.leave(ids.await).await
        }
    ),
    flow!(
        IMPORT,
        |call, target_db: Value, runtime_epoch: Value| async {
            import(&Live::name(call, SOURCE), &target_db, &runtime_epoch).await
        }
    ),
    flow!(
        "gateway.hosted_rooms_gateway_import:import_after_ready",
        |call| async {
            for owner in Live::argument(call, "authorities").items().await? {
                start_again(&owner).await?;
            }
            Ok(())
        }
    )
    .keeps(KEPT),
    inner!(RUN, |call, target: Value, epoch: Value| async {
        let owner = Live::argument(call, "authority");
        let work = async {
            let import = owner.other(IMPORT);
            let named = json!({"runtime_epoch": epoch});
            let count: Value = import.call_named("", [&target], named).await?;
            if is_true(&count) {
                tell(&Live::argument(call, "service"), "wakeup", ()).await?;
            }
            Ok(())
        };
        // A new thread has the settings of the profile that started the gateway.
        let scope = owner.other("gateway.session_authorities:owner_scope");
        scope.within("", [&owner], work).await
    })
    .keeps(KEPT),
];

/// The old server cannot write its rooms any more. The answer is the number of the rooms that it had until now.
async fn fence(store: &Live<'_>, own: &Value, handoff: &Value) -> Done<usize> {
    let (mut count, mut offset) = (0, 0);
    loop {
        let named = json!({"placement": "shared", "limit": PAGE, "offset": offset});
        let list = "hosted_rooms.list_rooms";
        let page: Items<Dictionary> = store.call_named(list, (), named).await?;
        for room in &page.0 {
            if room.value("authority_gateway_id") != *own {
                continue;
            }
            let epoch = whole_number(&room.value("authority_epoch")).unwrap_or_default();
            let named = json!({
                "placement": "shared",
                "room_id": room.value("room_id"),
                "observed_gateway_id": actor_id(handoff, "observed_gateway_id")?,
                "observed_epoch": epoch + 1,
                "local_gateway_id": own,
            });
            store
                .make_named("hosted_room_replicas.demote_room", (), named)
                .await?;
            count += 1;
        }
        if page.0.len() < PAGE {
            return Ok(count);
        }
        offset += page.0.len();
    }
}

/// The number of the rooms that the gateway has now for itself. An error leaves all rooms where they are, and the next
/// start of the gateway tries again.
async fn import(near: &Live<'_>, target: &Value, epoch: &Value) -> Done<Value> {
    if target.is_null() {
        return Ok(0.into());
    }
    let source: Option<HermesPath> = near.call("", [target]).await?;
    let Some(source) = source else {
        return Ok(0.into());
    };
    let source = source.path.display();
    let done = async {
        let scope = near.other(STORE).open("", [target], json!({})).await?;
        let store = scope.object()?;
        scope.leave(copy(&store, epoch).await).await
    };
    let count = match done.await {
        Err(error) => {
            let classes = [
                "builtins:OSError",
                "persistence:PersistenceError",
                ROOM_ERROR,
            ];
            if !is_a(near, &error, &classes).await? {
                return Err(error);
            }
            tracing::warn!(
                "hosted rooms: could not import the standalone Group Chats from {source} ({}); will retry on the next \
                 start",
                error.text()
            );
            return Ok(0.into());
        }
        Ok(count) => count,
    };
    if is_true(&count) {
        let number = str_of(&count);
        tracing::info!("hosted rooms: imported {number} standalone Group Chat(s) from {source}");
    }
    Ok(count)
}

async fn copy(store: &Live<'_>, epoch: &Value) -> Done<Value> {
    let own: Value = store.function(OWN, ()).await?;
    let handoff: Value = store.function(HANDOFF, ()).await?;
    let fence = "gateway.hosted_rooms_gateway_import:_fence_source";
    store
        .function::<Value>(fence, (store, &own, &handoff))
        .await?;
    let named = json!({"handoff_gateway_id": handoff});
    let find = "hosted_rooms.fenced_room_ids";
    let Some(rooms) = store.make_named(find, (), named).await? else {
        return Ok(0.into());
    };
    if !rooms.is_true().await? {
        return Ok(0.into());
    }
    let person = "gateway.owner_identity:host_owner_subject";
    let person: Value = store.function(person, ()).await?;
    let now = clock(store, &Value::Null).await?;
    let named = json!({
        "epoch": epoch, "room_ids": rooms, "owner": person, "local_gateway_id": own,
        "handoff_gateway_id": handoff, "now": now,
    });
    let count: Value = store
        .call_named("hosted_rooms.import_fenced_rooms", (), named)
        .await?;
    let named = json!({"room_ids": rooms, "now": now});
    store
        .make_named("hosted_rooms.record_room_handoff", (), named)
        .await?;
    Ok(count)
}

/// The old server can write a room until it sees that the gateway is ready. So the gateway looks one more time then.
async fn start_again(owner: &Live<'_>) -> Done<()> {
    let Some(service) = owner.child("hosted_room_service").await? else {
        return Ok(());
    };
    let [is_started] = attributes(&service, ["_ready_import_started"]).await?;
    if is_true(&is_started) {
        return Ok(());
    }
    service.set("_ready_import_started", true).await?;
    let scope = storage(owner).await?.child("scope").await?;
    let target = "persistence_assembly:store_location";
    let target: Value = owner.function(target, [scope]).await?;
    let epoch: Value = owner.field("epoch").await?;
    let known = json!({
        "target": target, "epoch": epoch, "service": service, "authority": owner,
    });
    let run = owner.callback(RUN, known, &[]).await?;
    let name = "hosted-rooms-ready-import";
    in_new_thread(owner, run, Vec::new(), json!({}), name).await
}
