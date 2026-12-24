//! Which group rooms changed. A room can get a message from another program, for example from a timed job.

use std::collections::{BTreeSet, HashSet};

use serde_json::{Map, Value, json};

use super::{
    files::{all_homes, or_nothing},
    hermes, list_of, number_of_message, resolved, server,
    sessions::{Other, Store},
};
use crate::gateway::{
    commands::step::{Step, new},
    rules::{
        Rule,
        live::Live,
        values::{HermesPath, Items, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.change_watcher:_room_rows_sig", |call| {
        let store = Live::argument(&call, "target");
        let place = Live::argument(&call, "placement");
        let path: Value = call.get("target")?;
        rows(&store, &place, path.get("$path").is_some()).await
    }),
    function!("tui_gateway.change_watcher:_groups_sig", |call| {
        states(&Live::name(&call, SERVICES)).await
    }),
    function!("tui_gateway.change_watcher:_wake_room_drivers", |call| {
        wake(&Live::name(&call, SERVICES)).await
    }),
    function!(
        "tui_gateway.change_watcher:_groups_changed_payload",
        |call| {
            let any = Live::name(&call, "tui_gateway.event_replay:replay_epoch");
            tell(&any, &call.get("before")?, &call.get("after")?).await
        }
    ),
];

const SERVICES: &str = "tui_gateway.hosted_room_service:live_room_services";

/// What the list and the messages of each room read from a store.
async fn rows(store: &Live<'_>, place: &Live<'_>, is_file: bool) -> Step<Value> {
    let named = || json!({"placement": place});
    let of = store.other("gateway.hosted_room_driver:room_change_rows");
    let rows = if is_file {
        let open = store.other("persistence_assembly:open_persistence_reader");
        let store = open.open("", [store], json!({})).await?;
        let rows = match store.object() {
            Ok(store) => of.part_of_named("", [store], named()).await,
            Err(error) => Err(error),
        };
        store.leave(rows).await?
    } else {
        of.part_of_named("", [store], named()).await?
    };
    let items = (rows, false);
    Ok(json!(Tuple { items }))
}

/// The room services of this program.
async fn services<'a>(find: &Live<'a>) -> Step<Vec<Live<'a>>> {
    let all = new(SERVICES, (), json!({}));
    let all = list_of(find, all).await?;
    let mut services = Vec::new();
    for index in 0..all.length().await? {
        services.extend(all.item(index).await?);
    }
    Ok(services)
}

/// Each store of rooms, and how to read it. One file counts one time, and the last way to read it wins.
async fn stores(any: &Live<'_>, services: &[Live<'_>]) -> Step<Vec<(HermesPath, (Value, Value))>> {
    let locate = |named: Value| {
        let scope = new("persistence_assembly:profile_scope", (), named);
        any.function("persistence_assembly:store_location", [scope])
    };
    let mut ways: Vec<(HermesPath, (Value, Value))> = Vec::new();
    for home in all_homes(any).await? {
        let store: Option<HermesPath> = locate(json!({"home": home})).await?;
        ways.extend(store.map(|store| (store.clone(), (json!(store), "profile".into()))));
    }
    let shared: HermesPath = any
        .function("gateway.hosted_rooms:default_db_path", ())
        .await?;
    let own: Option<HermesPath> = locate(json!({})).await?;
    ways.extend(own.map(|own| (shared, (json!(own), "shared".into()))));
    for service in services {
        let path = [service.part("db_path").await?];
        let path = any.function("pathlib:Path", path).await?;
        if let Some(store) = service.child("store").await? {
            let place = service.child("placement").await?;
            ways.push((path, (json!(store), json!(place))));
        }
    }
    let mut stores: Vec<(HermesPath, (Value, Value))> = Vec::new();
    for (path, way) in ways {
        let path = hermes(resolved(any, &path.path).await?);
        match stores.iter_mut().find(|(known, _)| *known == path) {
            Some((_, known)) => *known = way,
            None => stores.push((path, way)),
        }
    }
    Ok(stores)
}

/// What each room looks like now, from all stores, all services and all members that work.
async fn states(any: &Live<'_>) -> Step<Value> {
    let services = services(any).await?;
    let mut rooms: Map<String, Value> = Map::new();
    let mut add = |room: String, part: Vec<Value>| {
        if let Value::Array(parts) = rooms.entry(room).or_insert_with(|| json!([])) {
            parts.push(json!({"$tuple": part}));
        }
    };
    for (path, (store, place)) in stores(any, &services).await? {
        let read = (server(any, "_room_rows_sig"), store, place);
        let found = Store {
            cache: server(any, "_room_store_sig_cache"),
            read: any.other("functools:partial").part_of("", read).await?,
            other: Other::Nothing,
        };
        let found = found.state(&path.path).await?;
        let found: Option<Map<String, Value>> = any.function("copy:copy", [found]).await?;
        for (room, part) in found.into_iter().flatten() {
            add(room, vec![json!(path.path), part]);
        }
    }
    for service in &services {
        // One broken service must not hide the others.
        let live = service.call::<Map<String, Value>>("live_status_sig", ());
        for (room, part) in or_nothing(live).await?.into_iter().flatten() {
            add(room, vec!["live".into(), part]);
        }
    }
    let progress = "tui_gateway.hosted_room_member_activity:live_progress";
    let progress: Vec<Items<Value>> = any
        .function("builtins:list", [new(progress, (), json!({}))])
        .await?;
    for Items(mut row) in progress {
        if let Some(Value::String(room)) = row.first().cloned() {
            row[0] = "progress".into();
            add(room, row);
        }
    }
    let rooms = rooms.into_iter().map(|(room, parts)| {
        let parts = new("builtins:sorted", [parts], json!({}));
        (room, new("builtins:tuple", [parts], json!({})))
    });
    Ok(Value::Object(rooms.collect()))
}

/// Wakes the service of a room that got a message, so that it does not wait for its next look.
async fn wake(any: &Live<'_>) -> Step<Value> {
    let cache = server(any, "_room_store_sig_cache");
    let known = server(any, "_groups_woken_heads");
    let old: Map<String, Value> = known.field("").await?;
    let names: Vec<String> = any.function("builtins:list", [&cache]).await?;
    let mut heads = Map::new();
    for name in names {
        let rows = cache.part_of("__getitem__", [&name]).await?.item(1).await?;
        let mut numbers = Map::new();
        if let Some(rows) = rows {
            let rooms: Vec<String> = any.function("builtins:list", [&rows]).await?;
            for room in rooms {
                let row = rows.part_of("__getitem__", [&room]).await?;
                numbers.insert(room, row.field("next_seq").await?);
            }
        }
        heads.insert(name, Value::Object(numbers));
    }
    let moved: HashSet<_> = heads
        .iter()
        .filter(|(name, rooms)| old.get(*name).is_some_and(|old| old != *rooms))
        .map(|(name, _)| name.clone())
        .collect();
    known.call::<Value>("clear", ()).await?;
    known.call::<Value>("update", [&heads]).await?;
    for service in services(any).await? {
        let look = async {
            let path = [service.part("db_path").await?];
            let path: HermesPath = service.function("pathlib:Path", path).await?;
            let path = resolved(any, &path.path).await?;
            if moved.contains(path.to_string_lossy().as_ref()) {
                service.call::<Value>("wakeup", ()).await?;
            }
            Ok(())
        };
        or_nothing(look).await?;
    }
    Ok(Value::Null)
}

/// The rooms that changed. Without `room_ids`, each client reads all rooms again.
async fn tell(
    any: &Live<'_>,
    before: &Map<String, Value>,
    after: &Map<String, Value>,
) -> Step<Value> {
    let rooms = before.keys().chain(after.keys());
    let moved: BTreeSet<_> = rooms
        .filter(|room| before.get(*room) != after.get(*room))
        .collect();
    let number = number_of_message(any, "_groups_broadcast_count").await?;
    if moved.contains(&String::new()) {
        return Ok(json!({"broadcast_id": number}));
    }
    Ok(json!({"room_ids": moved, "broadcast_id": number}))
}
