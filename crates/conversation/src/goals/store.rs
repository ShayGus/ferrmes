//! Where goals, loops and heartbeats are kept: the database of the profile, one connection for all of them.

use ferrmes_commands::function;
use serde_json::{Value, json};

use super::{Goal, MANAGER};
use crate::{
    held::Held,
    rules::{Rule, live::Live, macros::plain, values::HermesPath},
    step::{Step, except},
};

pub const RULES: &[Rule] = &[
    plain!(
        "hermes_cli.goals.manager:_meta_key",
        &[],
        |call, session_id: String| key(&session_id)
    ),
    function!("hermes_cli.goals.manager:_bootstrap_session_db", |call| {
        let (home, done): (String, _) = (call.get("home")?, Live::argument(&call, "done"));
        open_beside(&done, &home).await
    }),
    function!("hermes_cli.goals.manager:_get_session_db", |call| {
        connection(&Live::name(&call, "hermes_cli.goals.manager:_DB_CACHE")).await
    }),
    function!("hermes_cli.goals.manager:_acquire_session_db", |call| {
        let home: String = call.get("home")?;
        let near = Live::name(&call, "persistence_assembly:open_persistence");
        async {
            let home = HermesPath { path: home.into() };
            let scope = near.other("persistence_assembly:profile_scope");
            let scope = scope.part_of_named("", (), json!({"home": home})).await?;
            near.make_named("", [scope], json!({"eager": true})).await
        }
        .await
    }),
    function!("hermes_cli.goals.manager:_release_session_db", |call| {
        let store = Live::argument(&call, "db");
        except(store.call::<Value>("close", ()).await).map(drop)
    }),
    function!("hermes_cli.goals.manager:_warn_dropped_write", |call| {
        let (manager, kind, id): (String, String, String) = (
            call.get("manager")?,
            call.get("kind")?,
            call.get("session_id")?,
        );
        let log = Live::name(&call, "hermes_cli.goals.manager:logger");
        let text = "%s: %s for %s not persisted — session DB unavailable (bootstrap window exceeded, in-memory state \
                    still active)";
        log.call::<()>("warning", (text, manager, kind, id)).await
    }),
    function!("hermes_cli.goals.manager:load_goal", |call| {
        let id: Option<String> = call.get("session_id")?;
        load(
            &Live::name(&call, "hermes_cli.goals.manager:GoalState"),
            &id.unwrap_or_default(),
        )
        .await
    }),
    function!("hermes_cli.goals.manager:_write_goal", |call| {
        let (key, is_new, expected): (String, bool, Option<String>) = (
            call.get("key")?,
            call.get("new_blocker")?,
            call.get("expected")?,
        );
        let (store, goal) = (Live::argument(&call, "db"), Live::argument(&call, "state"));
        write(&store, &key, &goal, is_new, expected).await
    }),
    function!(
        "hermes_cli.goals.manager:_write_goal.<locals>.encode",
        |call| {
            let (number, goal): (i64, _) = (call.get("seq")?, Live::argument(&call, "state"));
            async {
                let now: Value = goal
                    .function("hermes_cli.goals.manager:time.time", ())
                    .await?;
                goal.set("blocker_since", now).await?;
                goal.set("blocker_seq", number).await?;
                goal.call::<String>("to_json", ()).await
            }
            .await
        }
    ),
    function!("hermes_cli.goals.manager:save_goal", |call| {
        let (id, is_new): (Option<String>, bool) =
            (call.get("session_id")?, call.get("new_blocker")?);
        save(
            &Live::argument(&call, "state"),
            &id.unwrap_or_default(),
            is_new,
        )
        .await
    }),
    function!("hermes_cli.goals.manager:clear_goal", |call| {
        let id: String = call.get("session_id")?;
        clear(
            &Live::name(&call, "hermes_cli.goals.manager:GoalState"),
            &id,
        )
        .await
    }),
    function!("hermes_cli.goals.manager:migrate_goal_to_session", |call| {
        let (old, new, reason): (Option<String>, Option<String>, String) = (
            call.get("old_session_id")?,
            call.get("new_session_id")?,
            call.get("reason")?,
        );
        let near = Live::name(&call, "hermes_cli.goals.manager:GoalState");
        move_goal(
            &near,
            &old.unwrap_or_default(),
            &new.unwrap_or_default(),
            &reason,
        )
        .await
    }),
];

pub(super) fn key(id: &str) -> String {
    format!("goal:{id}")
}

fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("{MANAGER}:{name}"))
}

async fn debug(near: &Live<'_>, text: &str, values: impl serde::Serialize) -> Step<()> {
    let mut line = vec![Value::from(text)];
    match json!(values) {
        Value::Array(values) => line.extend(values),
        value => line.push(value),
    }
    own(near, "logger").call("debug", line).await
}

async fn known<'a>(near: &Live<'a>, home: &str) -> Step<Option<Live<'a>>> {
    own(near, "_DB_CACHE").make("get", [home]).await
}

/// The connection of this profile. On the thread of the event loop it opens in a thread of its own, and this waits
/// only for a short time.
async fn connection<'a>(near: &Live<'a>) -> Step<Option<Live<'a>>> {
    let home = near
        .function::<HermesPath>("hermes_constants:get_hermes_home", ())
        .await;
    let home = match except(home)? {
        Ok(home) => home.path.to_string_lossy().into_owned(),
        Err(error) => {
            debug(
                near,
                "GoalManager: store bootstrap failed (%s)",
                [error.text()],
            )
            .await?;
            return Ok(None);
        }
    };
    if let Some(store) = known(near, &home).await? {
        return Ok(Some(store));
    }
    let is_loop = except(own(near, "asyncio.get_running_loop").make("", ()).await)?.is_ok();
    let lock = own(near, "_DB_BOOTSTRAP_LOCK");
    if is_loop {
        let open = async {
            if let Some(store) = known(near, &home).await? {
                return Ok(Err(store));
            }
            let running = own(near, "_DB_BOOTSTRAP_INFLIGHT");
            if let Some(done) = running.make("get", [&home]).await? {
                return Ok(Ok((done, "_DB_BOOTSTRAP_LOOP_WAIT_S")));
            }
            let done = own(near, "threading.Event").part_of("", ()).await?;
            running.put("", &home, &done).await?;
            let named = json!({
                "target": own(near, "_bootstrap_session_db"),
                "args": [json!(home), json!(done)],
                "name": "goals-sessiondb-bootstrap",
                "daemon": true,
            });
            own(near, "threading.Thread")
                .part_of_named("", (), named)
                .await?
                .call::<()>("start", ())
                .await?;
            Ok(Ok((done, "_DB_BOOTSTRAP_INIT_WAIT_S")))
        };
        let (done, limit) = match lock.hold("", open).await? {
            Ok(open) => open,
            Err(store) => return Ok(Some(store)),
        };
        let limit: Value = own(near, limit).field("").await?;
        done.call::<Value>("wait", [limit]).await?;
        return known(near, &home).await;
    }
    let store = match except(own(near, "_acquire_session_db").part_of("", [&home]).await)? {
        Ok(store) => store,
        Err(error) => {
            debug(near, "GoalManager: store open raised (%s)", [error.text()]).await?;
            return Ok(None);
        }
    };
    let keep = async {
        let other = known(near, &home).await?;
        if other.is_none() {
            own(near, "_DB_CACHE").put("", &home, &store).await?;
        }
        Ok(other)
    };
    let Some(other) = lock.hold("", keep).await? else {
        return Ok(Some(store));
    };
    own(near, "_release_session_db")
        .call::<Value>("", [store])
        .await?;
    Ok(Some(other))
}

async fn open_beside(done: &Live<'_>, home: &str) -> Step<()> {
    let store = match except(own(done, "_acquire_session_db").part_of("", [home]).await)? {
        Ok(store) => Some(store),
        Err(error) => {
            debug(
                done,
                "GoalManager: background store open raised (%s)",
                [error.text()],
            )
            .await?;
            None
        }
    };
    let keep = async {
        let is_kept = store.is_some() && known(done, home).await?.is_none();
        if is_kept {
            own(done, "_DB_CACHE").put("", home, &store).await?;
        }
        let running = own(done, "_DB_BOOTSTRAP_INFLIGHT");
        running.call::<Value>("pop", (home, Value::Null)).await?;
        Ok(is_kept)
    };
    let is_kept = own(done, "_DB_BOOTSTRAP_LOCK").hold("", keep).await?;
    if let Some(store) = store.as_ref().filter(|_| !is_kept) {
        own(done, "_release_session_db")
            .call::<Value>("", [store])
            .await?;
    }
    done.call("set", ()).await
}

/// The connection for goals, loops and heartbeats.
pub async fn shared<'a>(near: &Live<'a>) -> Step<Option<Live<'a>>> {
    own(near, "_get_session_db").make("", ()).await
}

pub(super) async fn load<'a>(near: &Live<'a>, id: &str) -> Step<Option<Live<'a>>> {
    if id.is_empty() {
        return Ok(None);
    }
    let Some(store) = shared(near).await? else {
        return Ok(None);
    };
    let raw = match except(
        store
            .call::<Option<String>>("state_meta.get", [key(id)])
            .await,
    )? {
        Ok(raw) => raw.filter(|raw| !raw.is_empty()),
        Err(error) => {
            debug(near, "GoalManager: get_meta failed: %s", [error.text()]).await?;
            None
        }
    };
    let Some(raw) = raw else {
        return Ok(None);
    };
    match except(own(near, "GoalState").part_of("from_json", [raw]).await)? {
        Ok(goal) => Ok(Some(goal)),
        Err(error) => {
            let text = "GoalManager: could not parse stored goal for %s: %s";
            own(near, "logger")
                .call::<()>("warning", (text, id, error.text()))
                .await?;
            Ok(None)
        }
    }
}

async fn write(
    store: &Live<'_>,
    key: &str,
    goal: &Live<'_>,
    is_new_blocker: bool,
    expected: Option<String>,
) -> Step<bool> {
    if is_new_blocker {
        let name = "hermes_cli.goals.manager:_write_goal.<locals>.encode";
        let encode = store
            .callback(name, json!({"state": goal}), &["seq"])
            .await?;
        let named = json!({"expected": expected});
        return store
            .call_named("state_meta.set_at_admission_boundary", (key, encode), named)
            .await;
    }
    let text: String = goal.call("to_json", ()).await?;
    if let Some(expected) = expected {
        return store
            .call("state_meta.replace", (key, expected, text))
            .await;
    }
    store.call::<Value>("state_meta.set", (key, text)).await?;
    Ok(true)
}

pub(super) async fn save(goal: &Live<'_>, id: &str, is_new_blocker: bool) -> Step<()> {
    if id.is_empty() {
        return Ok(());
    }
    let Some(store) = shared(goal).await? else {
        return own(goal, "_warn_dropped_write")
            .call("", ("GoalManager", "goal", id))
            .await;
    };
    let write = own(goal, "_write_goal").call::<Value>("", (store, key(id), goal, is_new_blocker));
    if let Err(error) = except(write.await)? {
        debug(goal, "GoalManager: set_meta failed: %s", [error.text()]).await?;
    }
    Ok(())
}

async fn clear(near: &Live<'_>, id: &str) -> Step<()> {
    let Some(goal) = own(near, "load_goal").make("", [id]).await? else {
        return Ok(());
    };
    goal.set("status", "cleared").await?;
    own(near, "save_goal").call("", (id, goal)).await
}

/// Gives a goal to the chat that goes on for another one, and ends it in the old one.
async fn move_goal(near: &Live<'_>, old: &str, new: &str, reason: &str) -> Step<bool> {
    if old.is_empty() || new.is_empty() || old == new {
        return Ok(false);
    }
    let work = async {
        let load = own(near, "load_goal");
        let Some(goal) = load.make("", [old]).await? else {
            return Ok(false);
        };
        if goal.field::<String>("status").await? == "cleared"
            || load.make("", [new]).await?.is_some()
        {
            return Ok(false);
        }
        own(near, "save_goal")
            .call::<Value>("", (new, goal))
            .await?;
        own(near, "clear_goal").call::<Value>("", [old]).await?;
        let reason = if reason.is_empty() {
            "rotation"
        } else {
            reason
        };
        debug(
            near,
            "GoalManager: migrated goal %s -> %s (%s)",
            [old, new, reason],
        )
        .await?;
        Ok(true)
    };
    match except(work.await)? {
        Ok(is_moved) => Ok(is_moved),
        Err(error) => {
            debug(
                near,
                "GoalManager: goal migration failed: %s",
                [error.text()],
            )
            .await?;
            Ok(false)
        }
    }
}

/// Writes the goal of a manager. Inside of `unless_replaced` it writes only if no one else changed the goal.
pub(super) async fn save_checked(
    manager: &Live<'_>,
    goal: &mut Held<'_, Goal>,
    is_new_blocker: bool,
) -> Step<()> {
    goal.write().await?;
    let id: String = manager.field("session_id").await?;
    let judged: Value = manager.field("_judged").await?;
    if judged.is_null() {
        let named = json!({"new_blocker": is_new_blocker});
        return own(manager, "save_goal")
            .call_named("", (id, &goal.live), named)
            .await;
    }
    let store = shared(manager).await?;
    let raw: Option<String> = match &store {
        Some(store) => store.call("state_meta.get", [key(&id)]).await?,
        None => None,
    };
    let raw = raw.filter(|raw| !raw.is_empty());
    let current = match &raw {
        Some(raw) => Some(
            own(manager, "GoalState")
                .part_of("from_json", [raw])
                .await?,
        ),
        None => None,
    };
    let is_same = match &current {
        Some(current) => crate::python::equal(&super::judged_dict(current).await?, &judged),
        None => false,
    };
    let (Some(store), true) = (store, is_same) else {
        return manager.set("superseded", true).await;
    };
    let named = json!({"expected": raw});
    let args = (store, key(&id), &goal.live, is_new_blocker);
    let is_written: bool = own(manager, "_write_goal")
        .call_named("", args, named)
        .await?;
    manager.set("superseded", !is_written).await?;
    if is_written {
        manager
            .set("_judged", super::judged_dict(&goal.live).await?)
            .await?;
    }
    Ok(())
}
