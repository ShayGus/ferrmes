//! Small objects and scopes of the timed jobs, the board, the bots and the rooms: what they set before the work of the
//! caller, and take back after it.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, is_a, things},
    busy::{NONE, made},
    python::str_of,
    rules::{Call, Rule, live::Live, macros::flow, values::Tuple},
    turn::tools::{give, give_this, given, inside, set_all, start_as, tell},
};

macro_rules! admissions {
    ($name:literal) => {
        concat!("gateway.cron_fire:_Admissions.", $name)
    };
}

macro_rules! policy {
    ($name:literal) => {
        concat!("gateway.hosted_room_execution_policy:", $name)
    };
}

const ROOM_POLICY: &str = policy!("_CURRENT_POLICY");
const ROUTED: &str = policy!("_PROFILE_ROUTED");

pub(super) const RULES: &[Rule] = &[
    flow!(admissions!("__init__"), |call| async {
        let rows = [
            ("_lock", made("threading:Lock", &NONE)),
            ("_count", 0.into()),
        ];
        set_all(&Live::argument(call, "self"), &rows).await
    }),
    flow!(admissions!("count"), |call| async {
        let this = Live::argument(call, "self");
        this.hold("_lock", async { this.field::<i64>("_count").await })
            .await
    }),
    flow!(admissions!("release"), |call| async {
        count(&Live::argument(call, "self"), -1).await
    }),
    flow!(admissions!("reserve"), |call| async {
        let this = Live::argument(call, "self");
        count(&this, 1).await?;
        // The thread of the job can take over the end of the count.
        let hand_over = json!({"detached": false});
        let hand_over = this.other("builtins:dict").part_of("", [hand_over]).await?;
        let done = give_this(call, &hand_over).await;
        if !hand_over.call::<bool>("__getitem__", ["detached"]).await? {
            tell(&this, "release", ()).await?;
        }
        done
    }),
    flow!(policy!("bind_room_execution_policy"), |call| async {
        Live::name(call, ROOM_POLICY)
            .part_of("set", [given("policy")])
            .await
    }),
    flow!(policy!("reset_room_execution_policy"), |call| async {
        tell(&Live::name(call, ROOM_POLICY), "reset", [given("token")]).await
    }),
    flow!(policy!("current_room_execution_policy"), |call| async {
        Live::name(call, ROOM_POLICY).make("get", ()).await
    }),
    flow!(policy!("bind_profile_routed"), |call| async {
        Live::name(call, ROUTED).part_of("set", [true]).await
    }),
    flow!(policy!("reset_profile_routed"), |call| async {
        tell(&Live::name(call, ROUTED), "reset", [given("token")]).await
    }),
    flow!(policy!("profile_routed"), |call| async {
        Live::name(call, ROUTED).call::<bool>("get", ()).await
    }),
    flow!("gateway.kanban_watchers_dispatcher:_kbc", |call| {
        module(call, "hermes_cli.kanban_db_connect")
    }),
    flow!("gateway.kanban_watchers_dispatcher:_kbd", |call| {
        module(call, "hermes_cli.kanban_db_dispatch")
    }),
    flow!("gateway.kanban_watchers_notifier:_kbc", |call| {
        module(call, "hermes_cli.kanban_db_connect")
    }),
    flow!("gateway.kanban_watchers_notifier:_kbn", |call| {
        module(call, "hermes_cli.kanban_db_notify")
    }),
    flow!(
        "gateway.kanban_watchers_dispatcher:_default_profile_secret_scope",
        |call| own_secrets(call)
    ),
    flow!("gateway.session_bot:_scan_records", |call| records(call)).keeps(&["pins"]),
    flow!("gateway.session_bot_mailbox:mailbox_lock", |call| mailbox(
        call
    )),
    flow!(
        "gateway.session_hosted_attachments:_room_attachments",
        |call| async {
            let service = Live::argument(call, "service");
            let new = service.other("gateway.session_hosted_attachments:HostedRoomAttachmentStore");
            if let Some(owner) = service.child("authority").await? {
                let find = "gateway.session_hosted_attachments:authority_persistence";
                let store = new.part_of("", [made(find, &[owner])]).await?;
                return give_this(call, store).await;
            }
            let home = json!({"home": inside(&service, "root")});
            let scope = service.other("persistence_assembly:profile_scope");
            let scope = scope.part_of_named("", (), home).await?;
            let handle = service.other("persistence_assembly:open_persistence");
            let handle = handle.part_of("", [scope]).await?;
            let work = async {
                let store = new
                    .part_of("", (&handle, inside(&service, "placement")))
                    .await?;
                give_this(call, store).await
            };
            let done = work.await;
            tell(&handle, "close", ()).await?;
            done
        }
    ),
    flow!(
        "gateway.session_hosted_member_homes:MemberHomeUnknownError.__init__",
        |call, profile: Value| async {
            let text = format!(
                "Group chat work for '{}' may still be running, but that profile is no longer configured here. Add \
                 it back to hosted_rooms.profiles so its Stop can be confirmed, then retry deletion.",
                str_of(&profile)
            );
            let class = "persistence.gateway.hosted_rooms:RoomStopPendingError";
            start_as(&Live::argument(call, "self"), class, vec![text.into()]).await
        }
    ),
    flow!(
        "gateway.session_hosted_service:CanonicalHostedRoomService.__init__",
        |call| async {
            let this = Live::argument(call, "self");
            let rows = [
                ("authority", given("authority")),
                ("loop", given("loop")),
                ("member_rpcs", json!({})),
                ("_transport_installed", false.into()),
            ];
            set_all(&this, &rows).await?;
            let store = "gateway.session_hosted_service:authority_persistence";
            let store = made(store, &[given("authority")]);
            let start = this.other("tui_gateway.hosted_room_service:HostedRoomService.__init__");
            let named = json!({"store": store, "placement": "profile"});
            start
                .call_named::<()>("", (&this, Value::Null), named)
                .await
        }
    ),
    flow!("gateway.wake:WakeNotAccepted.__init__", |call| async {
        let this = Live::argument(call, "self");
        start_as(&this, "builtins:RuntimeError", vec![given("message")]).await?;
        let rows = [("reason", given("reason")), ("permanent", false.into())];
        set_all(&this, &rows).await
    }),
];

async fn count(this: &Live<'_>, more: i64) -> Done<()> {
    let change = async {
        let now: i64 = this.field("_count").await?;
        this.set("_count", now + more).await
    };
    this.hold("_lock", change).await
}

async fn module<'a>(call: &'a Call, name: &str) -> Done<Live<'a>> {
    Live::name(call, "importlib:import_module")
        .part_of("", [name])
        .await
}

/// The secrets of the profile that the gateway started with, for the work of the board. When the gateway serves only
/// one profile, the variables of the program have them.
async fn own_secrets(call: &Call) -> Done<()> {
    let near = Live::name(call, "agent.secret_scope:is_multiplex_active");
    if !near.call::<bool>("", ()).await? {
        let body = near.other("tui_gateway.launch_profile_policy:launch_body");
        return body.within("", (), give(call)).await;
    }
    let home = made("hermes_constants:get_hermes_home", &NONE);
    let secrets = near.other("tui_gateway.launch_profile_policy:owner_secret_scope");
    let secrets = secrets
        .part_of("", [made("pathlib:Path", &[&home])])
        .await?;
    let named = json!({"profile_home": made("builtins:str", &[home])});
    let set = near.other("agent.secret_scope:set_secret_scope");
    let token = set.part_of_named("", [secrets], named).await?;
    let done = give(call).await;
    near.function::<()>("agent.secret_scope:reset_secret_scope", [token])
        .await?;
    done
}

/// All records of the bots in a folder. A file that is not right gives only a line in the log. With `pins`, a record
/// that has no answer of the queue yet goes there, because only the owner knows if the queue took it.
async fn records(call: &Call) -> Done<()> {
    let root = Live::argument(call, "root");
    let find = made("operator:call", &(inside(&root, "glob"), "*.json"));
    for path in things(&root, find).await? {
        let look = async {
            let read = root.other("gateway.session_bot:_read");
            let Some(record) = read.make("", [&path]).await? else {
                return Ok(None);
            };
            let check = "gateway.session_bot:_record_shape_error";
            let problem: Option<Value> = root.function(check, (&path, &record)).await?;
            if problem.is_some()
                && let Some(pins) = Live::optional(call, "pins")
                && root
                    .function::<bool>(
                        "gateway.session_bot:_is_pre_admission_pin",
                        (&path, &record),
                    )
                    .await?
            {
                let time: f64 = path.part_of("stat", ()).await?.field("st_mtime").await?;
                tell(
                    &pins,
                    "append",
                    [Tuple {
                        items: (&path, &record, time),
                    }],
                )
                .await?;
                return Ok(None);
            }
            Ok(Some((record, problem)))
        };
        let problem = match look.await {
            Ok(None) => continue,
            Ok(Some((record, None))) => {
                give_this(
                    call,
                    Tuple {
                        items: (path, record),
                    },
                )
                .await?;
                continue;
            }
            Ok(Some((_, Some(problem)))) => problem,
            Err(error)
                if is_a(&root, &error, &["builtins:OSError", "builtins:ValueError"]).await? =>
            {
                error.text().into()
            }
            Err(error) => return Err(error),
        };
        let warn = "gateway.session_bot:_warn_malformed";
        root.function::<()>(warn, (path, problem)).await?;
    }
    Ok(())
}

/// One task at a time works with the mailbox of the bots. A gateway that stops waits for this work.
async fn mailbox(call: &Call) -> Done<()> {
    let owner = Live::argument(call, "authority");
    let kept =
        async |name: &str, class: &str| super::tools::kept(&owner, name, made(class, &NONE)).await;
    let work = async {
        let active = kept("_bot_mailbox_operations", "builtins:set").await?;
        let task = owner.other("asyncio:current_task").later("", ()).await?;
        tell(&active, "add", [&task]).await?;
        let done = give(call).await;
        tell(&active, "discard", [&task]).await?;
        let count = "gateway.session_runtime_workers:persist_work_count";
        owner.function::<()>(count, [&owner]).await?;
        done
    };
    kept("_bot_mailbox_lock", "asyncio:Lock")
        .await?
        .hold("", work)
        .await
}
