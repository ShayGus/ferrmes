//! Closes one profile: its turns end first, and only then another gateway can take it.

use serde_json::{Value, json};

use super::{
    super::tools::tell,
    REFUSAL,
    homes::{folder, path},
    known_items, own, result_of, start,
};
use crate::gateway::{
    access::ask::{Done, is_a, must},
    busy::made,
    files::resolve,
    python::str_of,
    rules::{Rule, live::Live},
};

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!("gateway.run_runtime:_authority_tasks", |call| async {
        let owner = Live::argument(call, "authority");
        let mut tasks = Vec::new();
        for live in owner.part_of("sessions.values", ()).await?.items().await? {
            tasks.extend(live.child("task").await?);
        }
        for name in ["_pending_retry_tasks", "_bot_receipt_tasks"] {
            tasks.extend(known_items(&owner, name).await?);
        }
        let more = "gateway.session_runtime_workers:mutation_tasks";
        let more = must(owner.made_by(more, [&owner]).await?)?;
        tasks.extend(more.items().await?);
        let once = made("builtins:dict.fromkeys", &[tasks]);
        owner.made_by("builtins:list", [once]).await
    }),
    turn!(
        "gateway.run_runtime:_retire_profile_authority",
        |call, timeout: Option<Value>, hand_off: bool| async {
            let owner = Live::argument(call, "authority");
            Box::pin(retire(&owner, timeout, hand_off)).await
        }
    ),
    turn!(
        "gateway.run_runtime:unserve_profile_runtime",
        |call, home: Value| async {
            let run = Live::argument(call, "runner");
            let home = path(&resolve(&folder(&home)));
            let all = run.part("session_authorities").await?;
            let Some(owner) = all.make("for_home", [&home]).await? else {
                return Ok(true);
            };
            let retire = own(&run, "_retire_profile_authority");
            if !retire.says("", [owner]).await? {
                return Ok(false);
            }
            all.call::<Value>("remove", [home]).await?;
            own(&run, "_publish_served_set")
                .call::<()>("", [&run])
                .await?;
            Ok(true)
        }
    ),
];

/// Nobody answers the clients of this profile from now on. Their messages stay in the queue for the next gateway.
async fn send_away(owner: &Live<'_>) -> Done<()> {
    tell(owner, "native_waiters.clear", ()).await?;
    tell(owner, "admission_raw.clear", ()).await?;
    for waiter in owner.part_of("waiters.values", ()).await?.items().await? {
        if !waiter.says("done", ()).await? {
            let refusal = made(REFUSAL, &["runtime_draining"]);
            tell(&waiter, "set_exception", [refusal]).await?;
        }
    }
    tell(owner, "waiters.clear", ()).await
}

async fn retire(owner: &Live<'_>, timeout: Option<Value>, hand_off: bool) -> Done<bool> {
    let limit = match timeout {
        Some(limit) => limit,
        None => own(owner, "TURN_SETTLE_SECONDS").field("").await?,
    };
    owner.set("retiring", true).await?;
    owner.set("_stop_hands_off", hand_off).await?;
    let run = owner.part("runner").await?;
    if run.child("session_ticket_store").await?.is_some() {
        own(owner, "_publish_served_set")
            .call::<()>("", [&run])
            .await?;
    }
    for stop in [
        "gateway.session_runtime_workers:stop_authority_work",
        "gateway.session_llm_oneshot:stop",
    ] {
        owner.function::<Value>(stop, [owner]).await?;
    }
    // The threads of a room wait for the turns of its members, so both stop at the same time.
    let rooms = match owner.child("hosted_room_service").await? {
        Some(rooms) => {
            let stop = rooms.part("stop").await?;
            let thread = owner.other("asyncio:to_thread");
            let stop = thread.later_named("", [stop], json!({"timeout": limit}));
            Some(start(stop.await?).await?)
        }
        None => None,
    };
    let profile = str_of(&owner.field("profile_id").await?);
    let join = "gateway.session_runtime_workers:join_authority_work";
    let joined = owner.function::<Value>(join, (owner, limit)).await;
    let mut is_closed = match joined {
        Err(error) if !is_a(owner, &error, &["builtins:TimeoutError"]).await? => return Err(error),
        joined => joined.is_ok(),
    };
    if !is_closed {
        tracing::error!("Profile {profile} workers did not stop; ownership retained");
    }
    if let Some(rooms) = rooms
        && result_of(&rooms).await? == false
    {
        tracing::error!("Profile {profile} hosted rooms did not stop; ownership retained");
        is_closed = false;
    }
    if !is_closed {
        return Ok(false);
    }
    let notices = "gateway.session_unattended_unknown:drain_lost_turn_notices";
    owner.function::<Value>(notices, [owner]).await?;
    let rest = own(owner, "_authority_tasks").part_of("", [owner]).await?;
    let rest = rest.items().await?;
    for task in &rest {
        tell(task, "cancel", ()).await?;
    }
    if !rest.is_empty() {
        let wait = owner.other("asyncio:gather");
        let named = json!({"return_exceptions": true});
        wait.make_named("", rest, named).await?;
    }
    let unbind = "gateway.session_cron:unbind_owner";
    owner.function::<Value>(unbind, [owner]).await?;
    // An old connection must find that this queue is closed.
    owner.set("retired", true).await?;
    send_away(owner).await?;
    let store = owner.child("store_reference").await?;
    owner.set("store_reference", Value::Null).await?;
    if let Some(store) = store {
        store.call::<Value>("close", ()).await?;
    }
    Ok(true)
}
