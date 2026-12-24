//! The object of the service, and the small scopes around it.

use serde_json::{Value, json};

use super::{ROUTES, SERVICE};
use crate::{
    access::ask::{Done, except, things},
    busy::{NONE, made},
    rules::{
        Call, Rule,
        live::Live,
        macros::flow,
        values::{Items, Object},
    },
    turn::tools::{error_of, give, give_this, given, inside, made_with, set_all, start_as, tell},
};

macro_rules! service {
    ($name:literal) => {
        concat!("tui_gateway.hosted_room_service:", $name)
    };
}

pub(in crate::automation) const RULES: &[Rule] = &[
    flow!(service!("RoomDisbandRefusedError.__init__"), |call| async {
        let this = Live::argument(call, "self");
        this.set("reason", given("reason")).await?;
        start_as(&this, "builtins:Exception", vec![given("message")]).await
    }),
    flow!(service!("disband_fence"), |call| async {
        let service = Live::argument(call, "service");
        match service.child("disbanding").await? {
            Some(fence) => fence.part_of("", [given("room_id")]).await,
            None => {
                service
                    .other("contextlib:nullcontext")
                    .part_of("", ())
                    .await
            }
        }
    })
    .keeps(super::KEPT),
    flow!(service!("route_publication_lock"), |call| async {
        let service = Live::argument(call, "service");
        match service.child(ROUTES).await? {
            Some(lock) => Ok(lock),
            None => {
                service
                    .other("contextlib:nullcontext")
                    .part_of("", ())
                    .await
            }
        }
    })
    .keeps(super::KEPT),
    flow!(
        service!("HostedRoomService.__init__"),
        |call, placement: String| { start(call, placement) }
    ),
    flow!(service!("HostedRoomService.root"), |call| async {
        Live::argument(call, "self").part("_root").await
    }),
    flow!(service!("HostedRoomService._turn_lock"), |call| async {
        let this = Live::argument(call, "self");
        let take = this.other("bots.relay:acquire_turn_lock");
        take.part_of("", (inside(&this, "root"), given("profile")))
            .await
    }),
    flow!(
        service!("HostedRoomService._list_tasks"),
        |call, statuses: Items<Value>| async {
            let this = Live::argument(call, "self");
            for status in statuses.0 {
                let named = json!({
                    "placement": inside(&this, "placement"), "room_id": given("room_id"), "status": status,
                });
                let list = service!("driver.list_tasks");
                let tasks = made_with(list, &[inside(&this, "store")], named);
                for task in things(&this, tasks).await? {
                    give_this(call, task).await?;
                }
            }
            Ok(())
        }
    ),
    flow!(service!("HostedRoomService.disbanding"), |call| async {
        let this = Live::argument(call, "self");
        let start = async {
            if this
                .call("_disbanding_rooms.__contains__", [given("room_id")])
                .await?
            {
                let text = "The group chat is already disbanding; retry deletion.";
                let class = service!("RoomDisbandRefusedError");
                return Err(error_of(&this, class, ("room_disbanding_retry", text)).await?);
            }
            tell(&this, "_disbanding_rooms.add", [given("room_id")]).await
        };
        this.hold(ROUTES, start).await?;
        let done = give(call).await;
        let end = async { tell(&this, "_disbanding_rooms.remove", [given("room_id")]).await };
        this.hold(ROUTES, end).await?;
        done
    }),
];

/// What the rooms remember about the rules of a discussion. It has a limit for the number of open events.
async fn checkpoint(this: &Live<'_>, placement: &str) -> Done<Value> {
    let of = |name: &str| format!("{SERVICE}:{name}");
    let [members, rounds, more]: [i64; 3] = [
        this.other(&of("discussion.MAX_DISCUSSION_MEMBERS"))
            .field("")
            .await?,
        this.field("discussion_limits.max_rounds").await?,
        this.other(&of("router.MAX_DISCUSSION_CONTINUES"))
            .field("")
            .await?,
    ];
    // Each `Continue` of a person gives one more budget.
    let most = (1 + 2 * members * rounds + 2) * (more + 1);
    let checkpoint = json!({"placement": placement, "max_active_events": most});
    Ok(made_with(
        &of("HostedRoomPolicyCheckpoint"),
        &[inside(this, "store")],
        checkpoint,
    ))
}

/// The constructor. The locks have an order: [`ROUTES`] before [`super::PLANS`], and the lock of a stop before both.
async fn start(call: &Call, placement: String) -> Done<()> {
    let this = Live::argument(call, "self");
    let of = |name: &str| format!("{SERVICE}:{name}");
    let own = |name: &str| inside(&this, name);
    let first = [
        ("server", given("server")),
        ("store", given("store")),
        ("placement", json!(placement)),
    ];
    set_all(&this, &first).await?;
    let home = own("store.scope.profile_dir");
    // A storage that is not a file has no folder for the files of a room.
    let file = if placement == "profile" {
        made(&of("store_location"), &[own("store.scope")])
    } else {
        made(&of("hosted_rooms.default_db_path"), &[&home])
    };
    this.set("db_path", file).await?;
    let (root, name) = if this.child("db_path").await?.is_some() {
        (
            own("db_path.parent"),
            made("builtins:str", &[own("db_path")]),
        )
    } else {
        let id: Value = this.function("builtins:id", [&this]).await?;
        (home, format!("store:{id}").into())
    };
    set_all(&this, &[("_root", root), ("progress_owner", name)]).await?;
    this.set(
        "discussion_limits",
        made(&of("_discussion_limits"), &[own("root")]),
    )
    .await?;
    let placed = json!({"placement": placement});
    let prune = this.other(&of("hosted_rooms.prune_disbanded_rooms"));
    prune.make_named("", [own("store")], placed).await?;
    let checkpoint = checkpoint(&this, &placement).await?;
    let lock = made("threading:Lock", &NONE);
    let rows = [
        ("_policy_lock", made("threading:RLock", &NONE)),
        // One lock for each room, as long as somebody holds it or waits for it.
        (
            "_approval_stop_locks",
            made("weakref:WeakValueDictionary", &NONE),
        ),
        ("_approval_stop_lock", Value::Null),
        ("_pending_actions", json!({})),
        ("_state_lock", lock.clone()),
        ("policy_checkpoint", checkpoint),
    ];
    set_all(&this, &rows).await?;
    let rpc = this.make("_make_rpc", [given("server")]).await?;
    let rows = [
        ("rpc", json!(rpc)),
        ("_link_load_error", Value::Null),
        ("_peer_route_status", json!({})),
        ("peer_routes", json!({})),
        ("peer_clients", json!({})),
        ("_revoke_clients", json!({})),
        (ROUTES, lock),
        ("_disbanding_rooms", made("builtins:set", &NONE)),
        (
            "_prepare_stalls",
            made(&of("prepare_stall.PrepareStallTracker"), &NONE),
        ),
        (
            "_router_calls",
            made(
                &of("router_call.RouterCalls"),
                &(own("store"), own("placement")),
            ),
        ),
    ];
    set_all(&this, &rows).await?;
    if let Err(error) = except(this.make("_load_stored_links", ()).await)? {
        this.set("_link_load_error", error.text()).await?;
    }
    // An older program can have left permits that must end.
    this.set("_may_owe_revokes", true).await?;
    add_peers(&this).await?;
    let time = |name: &str| json!(Object::name(&of(name)));
    let progress = |name: &str| {
        let named = json!({"owner": own("progress_owner")});
        made_with("functools:partial", &[Object::name(&of(name))], named)
    };
    let runtime = json!({
        "store": own("store"), "placement": own("placement"), "rooms": own("bindings"), "rpc": own("rpc"),
        "transport_resolver": own("_resolve_member_transport"), "turn_lock": own("_turn_lock"),
        "prepare_room": own("_prepare_tracked"), "publish_terminal": own("publish_terminal"),
        "pending_action": own("_set_pending_action"), "task_progress": progress("record_task_progress"),
        "retire_task_progress": progress("forget_task_progress"), "remote_member": own("_member_is_peer"),
        "confirm_deferred_stop": own("_stop_deferred_peer"), "maintain": own("_maintain"),
        "poll_interval_seconds": time("_HOSTED_ROOM_IDLE_FALLBACK_SECONDS"),
        "active_poll_interval_seconds": time("_HOSTED_ROOM_ACTIVE_POLL_SECONDS"),
        "turn_timeout_seconds": made(&of("_hosted_room_turn_timeout_seconds"), &NONE),
    });
    let runtime = made_with(&of("HostedRoomRuntime"), &NONE, runtime);
    this.set("runtime", runtime).await?;
    let all = this.other(&of("_live_services"));
    let add = async { tell(&all, "add", [&this]).await };
    this.other(&of("_live_services_lock")).hold("", add).await
}

/// The ways to other gateways that the caller gives, each with its client.
async fn add_peers(this: &Live<'_>) -> Done<()> {
    let Some(routes) = this.given_or_none("peer_routes") else {
        return Ok(());
    };
    let clients = this.given_or_none("peer_clients");
    for key in this
        .function::<Vec<Value>>("builtins:list", [&routes])
        .await?
    {
        let route = routes.part_of("__getitem__", [&key]).await?;
        this.put("peer_routes", &key, &route).await?;
        let Some(clients) = &clients else { continue };
        let of_gateway = made(
            "operator:call",
            &(inside(clients, "get"), inside(&route, "target_install_id")),
        );
        if let Some(client) = clients.make("get", (&key, of_gateway)).await? {
            this.put("peer_clients", key, client).await?;
        }
    }
    Ok(())
}
