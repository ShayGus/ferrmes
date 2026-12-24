//! Keeps the lease of a room alive while a turn waits for its profile and runs. A profile can be busy with another turn
//! much longer than a lease lasts, and nobody can renew a lease that ended.

use serde_json::{Value, json};

use super::{NO_ROOM, STALE_LEASE, text_of};
use crate::gateway::{
    access::ask::{Done, is_a},
    python::str_of,
    rules::{HermesError, Rule, live::Live, macros::flow},
    turn::tools::{set_all, tell},
};

/// The letters of the name of a room that the name of a thread has.
pub(super) const LETTERS: usize = 24;

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.hosted_room_lease_keeper:LeaseKeeper.__init__",
        |call| async {
            let keeper = Live::argument(call, "self");
            let lease = Live::argument(call, "lease");
            let new = keeper.made_by("threading:Event", ()).await?;
            let rows = [
                ("lease", json!(lease)),
                ("_renew", json!(Live::argument(call, "renew"))),
                ("_interval", json!(Live::argument(call, "interval"))),
                ("_stop", json!(new)),
                ("_lost", Value::Null),
            ];
            set_all(&keeper, &rows).await?;
            let room: Value = lease.field("room_id").await?;
            let room: String = str_of(&room).chars().take(LETTERS).collect();
            let named = json!({"name": format!("hosted-room-lease-{room}")});
            let work = keeper.part("_run").await?;
            let spawn = keeper.other("tui_gateway.hosted_room_lease_keeper:spawn_context_thread");
            let thread = spawn.make_named("", [work], named).await?;
            keeper.set("_thread", thread).await
        }
    )
    .keeps(&["self", "lease", "renew"]),
    flow!(
        "tui_gateway.hosted_room_lease_keeper:LeaseKeeper.__enter__",
        |call| async {
            let keeper = Live::argument(call, "self");
            tell(&keeper, "_thread.start", ()).await?;
            Ok(keeper)
        }
    ),
    flow!(
        "tui_gateway.hosted_room_lease_keeper:LeaseKeeper.__exit__",
        |call| async {
            let keeper = Live::argument(call, "self");
            tell(&keeper, "_stop.set", ()).await?;
            tell(&keeper, "_thread.join", ()).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_lease_keeper:LeaseKeeper.renew_now",
        |call| async {
            let keeper = Live::argument(call, "self");
            // The thread found that the lease is lost.
            if let Some(error) = keeper.child("_lost").await? {
                return Err(HermesError::made(STALE_LEASE, &error));
            }
            renew(&keeper).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_lease_keeper:LeaseKeeper._run",
        |call| async { keep(&Live::argument(call, "self")).await }
    ),
];

async fn renew(keeper: &Live<'_>) -> Done<()> {
    let lease = keeper.make("_renew", [keeper.part("lease").await?]).await?;
    keeper.set("lease", lease).await
}

async fn keep(keeper: &Live<'_>) -> Done<()> {
    let seconds: Value = keeper.field("_interval").await?;
    while !keeper.call::<bool>("_stop.wait", [&seconds]).await? {
        let Err(error) = renew(keeper).await else {
            continue;
        };
        if is_a(keeper, &error, &[STALE_LEASE, NO_ROOM]).await? {
            return keeper.set("_lost", error).await;
        }
        if !is_a(keeper, &error, &["builtins:Exception"]).await? {
            return Err(error);
        }
        // A busy database, for example. The next pass tries it again.
        let room: Value = keeper.field("lease.room_id").await?;
        let text = text_of(keeper, &error).await?;
        tracing::warn!("room {} lease renewal failed: {text}", str_of(&room));
    }
    Ok(())
}
