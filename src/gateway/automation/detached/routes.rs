//! A chat goes to another conversation, and a result comes back for the old one.

use serde_json::{Value, json};

use super::{
    super::{
        tools::{REFUSAL, storage},
        wakes::rows::rows_of,
    },
    KEPT,
    chats::{chat_in, key_of},
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::ask::{Done, is_a},
    busy::{made, values},
    delivery::objects::fields_of,
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple, is_true, is_word},
    },
    turn::tools::{inside, some},
};

const OWNER: &str = "gateway.session_detached:_route_authority";
const NAMED: &str = "gateway.session_detached:watch_routes.<locals>.route_named";
const NAME: &str = "gateway.session_detached:watch_routes.<locals>.route_named.<locals>.name";
const FOLLOW: &str = "gateway.session_detached:follow_detached_pin";
const FOLLOW_KEY: &str = "gateway.session_detached:_follow_detached_key";
const MOUNTED: &str = "gateway.session_detached:_mounted";
const RESTORE: &str = "gateway.session_route_recovery:restore_routed_session";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(OWNER, |call, route: Value| async {
        let run = Live::argument(call, "runner");
        owner_of(&run, &Live::argument(call, "store"), &route).await
    })
    .keeps(KEPT),
    flow!("gateway.session_detached:watch_routes", |call| async {
        let store = Live::argument(call, "store");
        let now = store
            .other("asyncio:get_running_loop")
            .part_of("", ())
            .await?;
        let known = json!({"runner": Object::argument("runner"), "store": store, "loop": now});
        let parameters = ["route", "session_id", "origin"];
        let named = store.callback(NAMED, known, &parameters).await?;
        store.set("route_named", named).await
    })
    .keeps(KEPT),
    inner!(NAMED, |call, route: Value, session_id: Value| async {
        let run = Live::argument(call, "runner");
        let store = Object::argument("store");
        let owner = run.made_by(OWNER, (&run, &store, &route)).await?;
        let (Some(owner), Some(origin)) = (owner, Live::optional(call, "origin")) else {
            return Ok(());
        };
        let known = json!({
            "authority": owner,
            "store": store,
            "origin": origin,
            "route": route,
            "session_id": session_id,
        });
        let name = run.callback(NAME, known, &[]).await?;
        let Some(name) = name else {
            return Ok(());
        };
        let main = Live::argument(call, "loop");
        let now = run.other("asyncio:get_running_loop").part_of("", ()).await;
        let is_main = match now {
            Err(error) if is_a(&run, &error, &["builtins:RuntimeError"]).await? => false,
            now => now?.same(&main).await?,
        };
        if is_main {
            name.make("", ()).await?;
        } else if !main.says("is_closed", ()).await? {
            main.make("call_soon_threadsafe", [name]).await?;
        }
        Ok(())
    })
    .keeps(KEPT),
    inner!(NAME, |call, route: Value, session_id: Value| async {
        let owner = Live::argument(call, "authority");
        // The news can come in the wrong order, so the store says which conversation the chat has now.
        let now = Live::argument(call, "store")
            .make("lookup_by_session_key", [&route])
            .await?;
        let chat: Value = owner.call("logical_owner", [session_id]).await?;
        let Some(now) = now else {
            return Ok(());
        };
        let now = inside(&now, "session_id");
        if owner.call::<Value>("logical_owner", [now]).await? == chat {
            let args = (route, chat, Object::argument("origin"));
            owner.make("name_lane", args).await?;
        }
        Ok(())
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_detached:recover_detached_sessions",
        |call| async {
            let owner = Live::argument(call, "authority");
            let chats = Object::argument("pending");
            let chats: Vec<Value> = owner.function("builtins:sorted", [chats]).await?;
            let mut started = Vec::new();
            for chat in chats {
                if recover(&owner, &chat).await? {
                    started.push(chat);
                }
            }
            Ok(started)
        }
    )
    .keeps(&["authority", "pending"]),
    flow!(
        "gateway.session_detached:batch_admission_route",
        |call, size: i64| async {
            let run = Live::argument(call, "runner");
            let first = Live::argument(call, "first");
            let [key, origin] = parts_of(&first, ["session_key", "origin_session_id"]).await?;
            let key = some(&key).map_or_default(str_of);
            let restore = "gateway.session_local_recovery:restore_completion_route";
            run.made_by(restore, (&run, &key)).await?;
            if size == 1 || is_true(&origin) {
                return Ok(key);
            }
            let first = run.other(FOLLOW).part_of("", (&run, first)).await?;
            let [key] = parts_of(&first, ["session_key"]).await?;
            Ok(some(&key).map_or_default(str_of))
        }
    )
    .keeps(KEPT),
    flow!(FOLLOW, |call| async {
        follow(
            &Live::argument(call, "runner"),
            &Live::argument(call, "evt"),
        )
        .await
    })
    .keeps(KEPT),
    flow!(FOLLOW_KEY, |call, key: Value, session_id: Value| async {
        let run = Live::argument(call, "runner");
        let args = (&run, inside(&run, "session_store"), &key);
        let mut route = None;
        if let Some(owner) = run.made_by(OWNER, args).await?
            && let Some(live) = run.made_by(MOUNTED, (owner, session_id)).await?
        {
            route = Some(live.field::<Value>("route").await?);
        }
        let route = route.filter(|route| *route != key);
        Ok(moved(route))
    })
    .keeps(KEPT),
    flow!(MOUNTED, |call, session_id: Value| async {
        let owner = Live::argument(call, "authority");
        if !owner.says("sessions.__contains__", [&session_id]).await? {
            let scope = owner.other("gateway.session_authorities:owner_scope");
            let restore = owner.made_by(RESTORE, (&owner, &session_id));
            match scope.within("", [&owner], restore).await {
                // The gateway stops now. The result waits in the database.
                Err(error) if is_a(&owner, &error, &[REFUSAL]).await? => return Ok(None),
                restored => restored?,
            };
        }
        owner.make("sessions.get", [session_id]).await
    })
    .keeps(KEPT),
];

/// The authority of the profile that a key names.
async fn owner_of<'a>(run: &Live<'a>, store: &Live<'a>, route: &Value) -> Done<Option<Live<'a>>> {
    let profile: Value = store.call("_named_profile_for_key", [route]).await?;
    if !profile.is_null() {
        let home = store.make("_profile_home_for_key", [route]).await?;
        let Some(home) = home else {
            return Ok(None);
        };
        let find = "gateway.session_authorities:authority_for_home";
        return run.made_by(find, (run, home)).await;
    }
    // It is the profile that the gateway started with.
    let Some(all) = run.child("session_authorities").await? else {
        return run.child("session_authority").await;
    };
    let first: Value = all.field("launch_key").await?;
    for owner in all.part_of("serving", ()).await?.items().await? {
        let home = inside(&owner, "profile_id");
        let key: Value = run
            .function("hermes_constants:hermes_home_key", [home])
            .await?;
        if key == first {
            return Ok(Some(owner));
        }
    }
    Ok(None)
}

/// Starts the messages that wait in an old conversation. No message of the chat would start them.
async fn recover(owner: &Live<'_>, chat: &Value) -> Done<bool> {
    if owner.says("sessions.__contains__", [chat]).await? {
        return Ok(false);
    }
    let rows = rows_of(owner, chat, false).await?;
    let rows: Vec<(Value, Value)> = fields_of(&rows, &["status", "admission_id"]).await?;
    if !rows.iter().any(|row| is_word(&row.0, "queued")) {
        return Ok(false);
    }
    if owner.made_by(RESTORE, (owner, chat)).await?.is_none() {
        return Ok(false);
    }
    let live = owner.part_of("sessions.__getitem__", [chat]).await?;
    if !live.is_on("detached").await? {
        return Ok(false);
    }
    let place = (inside(owner, "profile_id"), chat);
    let place = made("gateway.session_contract:SessionRef", &place);
    owner.make("_schedule", [place]).await?;
    Ok(true)
}

/// Some values of an event of Hermes.
async fn parts_of<const N: usize>(event: &Live<'_>, keys: [&str; N]) -> Done<[Value; N]> {
    let all: Vec<Value> = values(event, &keys).await?;
    let mut all = all.into_iter();
    Ok(std::array::from_fn(|_| all.next().unwrap_or_default()))
}

/// The event with another chat, or the event itself.
fn moved(route: Option<Value>) -> Value {
    let event = json!(Object::argument("evt"));
    match route {
        Some(route) => {
            json!({(NEW.as_str()): "builtins:dict", "args": [event], "named": {"session_key": route}})
        }
        None => event,
    }
}

/// A background result goes to the conversation that asked for it, also when the chat has another one now.
async fn follow(run: &Live<'_>, event: &Live<'_>) -> Done<Value> {
    let same = moved(None);
    let [key, pinned] = parts_of(event, ["session_key", "parent_session_id"]).await?;
    let key = some(&key).map_or_default(str_of);
    let pinned = some(&pinned).map_or_default(|pinned| strip(&str_of(pinned)).to_owned());
    let all = run.other("gateway.session_authorities:all_authorities");
    if key.is_empty() || !all.says("", [run]).await? {
        return Ok(same);
    }
    if let Some(chat) = chat_in(&key) {
        let found = run.made_by(FOLLOW_KEY, (run, event, &key, chat)).await?;
        return Ok(json!(found));
    }
    if pinned.is_empty() {
        return Ok(same);
    }
    let store = run.part("session_store").await?;
    let Some(owner) = run.made_by(OWNER, (run, &store, &key)).await? else {
        return Ok(same);
    };
    let Some(entry) = store.make("lookup_by_session_key", [&key]).await? else {
        return Ok(same);
    };
    let found: Tuple<(Value, Value, Value)> = run
        .call("_classify_completion_owner", (&pinned, &key))
        .await?;
    let (verdict, _, target) = found.items;
    if verdict != "deliver" {
        return Ok(same);
    }
    let chat: Value = owner.call("logical_owner", [&target]).await?;
    let now = inside(&entry, "session_id");
    if chat.is_null() || owner.call::<Value>("logical_owner", [now]).await? == chat {
        return Ok(same);
    }
    let row = storage(&owner)
        .await?
        .make("sessions.get", [&target])
        .await?;
    let is_open = match row {
        Some(row) => !row.is_on("ended_at").await?,
        None => false,
    };
    if !is_open {
        // `/new` ended this conversation, so its result stops here.
        return Ok(same);
    }
    let Some(live) = run.made_by(MOUNTED, (&owner, &chat)).await? else {
        return Ok(same);
    };
    let route: Value = live.field("route").await?;
    if route != key_of(&key, &str_of(&chat)).as_str() {
        return Ok(same);
    }
    Ok(moved(Some(route)))
}
