//! Opens the database and the queue of each profile, at the start and later for a new profile.

use serde_json::{Value, json};

use super::{
    OWNERSHIP,
    homes::{folder, path},
    in_scope, own, owners,
};
use crate::gateway::{
    access::ask::{Done, except, is_a, must},
    busy::{NONE, made},
    delivery::objects::fields_of,
    files::resolve,
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{HermesPath, Object, Set, Tuple, is_true},
    },
};

const LOCAL: &str = "gateway.config:Platform.LOCAL";
const API: &str = "gateway.config:Platform.API_SERVER";
const OPEN: &str = "persistence_assembly:open_persistence";
const REGISTRY: &str = "session_authorities";
const DESCRIPTOR: &str = "session_runtime_descriptor";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_runtime:_build_profile_authority",
        |call, name: Value, home: Value, register: bool| async {
            let run = Live::argument(call, "runner");
            Box::pin(build(&run, &name, &home, register)).await
        }
    ),
    turn!(
        "gateway.run_runtime:_warn_unreadable_saved_state",
        |call, name: Value, home: Value| async {
            let verdict = Live::argument(call, "exc.verdict");
            let blocks: Value = verdict.field("blocking_features").await?;
            let back = if is_true(&blocks) {
                "Go back to the release that wrote this saved state to finish or cancel that work, or restore"
            } else {
                "Restore"
            };
            let reason = str_of(&verdict.field("reason").await?);
            let help = verdict.other("gateway.run_runtime:ROLLBACK_DOCS_URL");
            let help = str_of(&help.field("").await?);
            tracing::warn!(
                "Profile '{}' ({}) not started: {reason}. {back} the state from before the update: {help}",
                str_of(&name),
                folder(&home).display()
            );
            Ok(())
        }
    ),
    turn!(
        "gateway.run_runtime:open_profile_store",
        |call, home: Value| async {
            let run = Live::argument(call, "runner");
            in_profile(&run, &home, run.child("persistence")).await
        }
    ),
    turn!(
        "gateway.run_runtime:_prewarm_profile_stores",
        |call, homes: Vec<Tuple<(Value, Value)>>| async {
            let run = Live::argument(call, "runner");
            let open = Object::name("gateway.run_runtime:open_profile_store");
            let open = |row: &Tuple<(Value, Value)>| {
                made("asyncio:to_thread", &(&open, &run, &row.items.1))
            };
            let all: Vec<_> = homes.iter().map(open).collect();
            let wait = run.other("asyncio:gather");
            let named = json!({"return_exceptions": true});
            wait.make_named("", all, named).await.map(drop)
        }
    ),
    turn!("gateway.run_runtime:pin_launch_store", |call| async {
        let open = Live::name(call, OPEN);
        let profile = made("persistence_assembly:profile_scope", &NONE);
        let store = open.make_named("", [profile], json!({"eager": true}));
        Ok(except(store.await)?.unwrap_or_else(|_| {
            tracing::debug!("launch state.db prewarm failed; the store open reports it");
            None
        }))
    }),
    turn!("gateway.run_runtime:unpin_launch_store", |call| async {
        match Live::optional(call, "handle") {
            Some(store) => store.call::<Value>("close", ()).await.map(drop),
            None => Ok(()),
        }
    }),
    turn!(
        "gateway.run_runtime:initialize_gateway_runtime",
        |call| async { Box::pin(start_all(&Live::argument(call, "runner"))).await }
    ),
    turn!(
        "gateway.run_runtime:release_unknown_turn_markers",
        |call| async { Box::pin(release_markers(&Live::argument(call, "runner"))).await }
    ),
    turn!(
        "gateway.run_runtime:serve_profile_runtime",
        |call, name: Value, home: Value| async {
            let run = Live::argument(call, "runner");
            let home = resolve(&folder(&home));
            Box::pin(serve(&run, &name, &path(&home))).await
        }
    ),
    turn!(
        "gateway.run_runtime:_withdraw_failed_serve",
        |call, home: Value| async {
            let owner = Live::argument(call, "authority");
            let retire = own(&owner, "_retire_profile_authority");
            if retire.says("", [&owner]).await? {
                let all = owner.given("registry");
                all.call::<Value>("remove", [home]).await?;
            }
            Ok(())
        }
    ),
    turn!(
        "gateway.run_runtime:_drop_retired_local_adapter",
        |call| async {
            let owner = Live::argument(call, "authority");
            let adapters = "gateway.session_local_recovery:local_adapter_map";
            let adapters = must(owner.made_by(adapters, [&owner]).await?)?;
            let local = Object::name(LOCAL);
            let Some(adapter) = adapters.make("get", [&local]).await? else {
                return Ok(());
            };
            if let Some(before) = adapter.child("authority").await?
                && !before.same(&owner).await?
                && before.is_on("retired").await?
            {
                adapters.call::<()>("__delitem__", [local]).await?;
            }
            Ok(())
        }
    ),
    turn!(
        "gateway.run_runtime:_recover_published_api_turns",
        |call| async {
            let run = Live::argument(call, "runner");
            let Some(apps) = run.child("adapters").await? else {
                return Ok(());
            };
            if !apps.is_true().await? {
                return Ok(());
            }
            let Some(api) = apps.make("get", [Object::name(API)]).await? else {
                return Ok(());
            };
            let again = "gateway.session_api_turn:recover_authority_api_turns";
            let owner = Object::argument("authority");
            run.function::<Value>(again, (api, owner)).await.map(drop)
        }
    ),
    turn!(
        "gateway.run_runtime:_start_detached_resumes",
        |call| async {
            let run = Live::argument(call, "runner");
            go_on(&run, &run.given("authority")).await
        }
    ),
    turn!(
        "gateway.run_runtime:publish_gateway_runtime_ready",
        |call| async {
            let run = Live::argument(call, "runner");
            let is_over = run.says("session_api.task.done", ()).await?
                || !run.is_on("_running").await?
                || run.is_on("_draining").await?;
            if is_over {
                let error = "gateway stopped before session API readiness";
                return Err(HermesError::new("builtins:RuntimeError", error));
            }
            let can = [
                "session-authority-v1",
                "durable-admission-v1",
                "event-replay-v1",
            ];
            let state = json!({"state": "ready", "capabilities": can});
            run.call::<()>(&format!("{DESCRIPTOR}.update"), [state])
                .await?;
            start_rooms(&run).await?;
            for owner in owners(&run).await? {
                own(&run, "_start_detached_resumes")
                    .call::<()>("", (&run, owner))
                    .await?;
            }
            Ok(())
        }
    ),
];

/// Does the work with the settings of a profile. The keys of the profile are not needed for its database.
async fn in_profile<T>(
    run: &Live<'_>,
    home: &Value,
    work: impl Future<Output = Done<T>>,
) -> Done<T> {
    let scope = run.other("gateway.run:_profile_runtime_scope");
    let named = json!({"hydrate_secrets": false});
    scope.within_named("", [home], named, work).await
}

fn runtime_error(text: impl Into<Value>) -> HermesError {
    HermesError::new("builtins:RuntimeError", text)
}

async fn build<'a>(run: &Live<'a>, name: &Value, home: &Value, is_first: bool) -> Done<Live<'a>> {
    let all = run.part(REGISTRY).await?;
    let instance: Value = run
        .call(&format!("{DESCRIPTOR}.__getitem__"), ["instance_id"])
        .await?;
    // The first look at a database can take a second, so it does not run in the loop of the gateway.
    let open = Object::name("gateway.run_runtime:open_profile_store");
    let store = run.made_by("asyncio:to_thread", (open, run, home)).await?;
    let work = async {
        let Some(store) = store else {
            let why = own(run, "_store_open_failure");
            let why: Value = why.call("", (run, home)).await?;
            return Err(runtime_error(why));
        };
        let profile = store.part("scope").await?;
        let place = "persistence_assembly:store_location";
        let place: Value = run.function(place, [&profile]).await?;
        let owner = if place.is_null() {
            folder(&profile.field("profile_dir").await?)
        } else {
            let file = resolve(&folder(&place));
            file.parent().unwrap_or(&file).to_owned()
        };
        if owner != folder(home) {
            let home = folder(home);
            return Err(runtime_error(format!(
                "session authority database does not belong to the reserved profile {}",
                home.display()
            )));
        }
        let named = json!({"name": name});
        all.call_named::<Value>("add", (home, Value::Null), named)
            .await?;
        // The queue keeps a way of its own to the database until it ends. The gateway closes its ways earlier.
        let own_store = must(run.made_by(OPEN, [profile]).await?)?;
        let start = run.other("gateway.session_authority:initialize_session_authority");
        let named = json!({
            "profile_id": folder(home).display().to_string(),
            "instance_id": instance,
            "persistence": own_store,
            "register": is_first,
        });
        let error = match start.part_of_named("", [run], named).await {
            Ok(authority) => {
                authority.set("store_reference", own_store).await?;
                return Ok(authority);
            }
            Err(error) => error,
        };
        own_store.call::<Value>("close", ()).await?;
        let too_new = "session_rules.state_compat:IncompatibleSavedState";
        if !is_first {
            all.call::<Value>("remove", [home]).await?;
        } else if is_a(run, &error, &[too_new]).await? {
            own(run, "_warn_unreadable_saved_state")
                .call::<()>("", (name, home, &error))
                .await?;
        }
        Err(error)
    };
    let authority = in_profile(run, home, work).await?;
    all.call::<Value>("replace", (home, &authority)).await?;
    Ok(authority)
}

async fn start_all(run: &Live<'_>) -> Done<()> {
    let homes = own(run, "reserved_profile_homes");
    let homes: Vec<Tuple<(Value, Value)>> = homes.call("", [run]).await?;
    let ownership = run.other(OWNERSHIP);
    for Tuple { items: (_, home) } in &homes {
        if !ownership.says("owns", [home]).await? {
            return Err(runtime_error(format!(
                "session authority requires reserved profile ownership: {}",
                folder(home).display()
            )));
        }
    }
    let instance = run.made_by("uuid:uuid4", ()).await?;
    let instance: String = must(instance)?.field("hex").await?;
    let descriptor = json!({
        "instance_id": instance, "runtime_protocol": 1, "state": "starting", "capabilities": [], "served_profiles": [],
    });
    run.set(DESCRIPTOR, descriptor).await?;
    let descriptor = run.part(DESCRIPTOR).await?;
    let many: Option<Value> = run.known_field("config.multiplex_profiles").await?;
    let launch = homes.first().map(|row| &row.items.1);
    let new = run.other("gateway.session_authorities:SessionAuthorities");
    let named = json!({"multiplexed": many.unwrap_or_else(|| false.into())});
    let all = new.part_of_named("", [launch], named).await?;
    run.set(REGISTRY, &all).await?;
    let others = homes.get(1..).unwrap_or_default();
    own(run, "_prewarm_profile_stores")
        .call::<Value>("", (run, others))
        .await?;
    for (index, row) in homes.iter().enumerate() {
        let (name, home) = &row.items;
        let build = own(run, "_build_profile_authority");
        let named = json!({"register": index == 0});
        let done = build.make_named("", (run, name, home), named).await;
        if let Err(error) = except(done)? {
            // Without the profile that started this program there is no gateway.
            if index == 0 {
                return Err(error);
            }
            own(run, "_park_reserved_profile")
                .call::<()>("", (run, name, home, error))
                .await?;
        }
    }
    let epoch: Value = all.field("launch.epoch").await?;
    descriptor.put("", "authority_epoch", epoch).await?;
    let served: Value = all.call("served_profiles", ()).await?;
    descriptor.put("", "served_profiles", served).await?;
    let parked = own(run, "parked_profile_map").part_of("", [run]).await?;
    own(run, "_record_parked_profiles")
        .call::<()>("", [parked])
        .await?;
    let ids = made("builtins:getattr", &(&all, "profile_ids"));
    let ids = made("operator:call", &[ids]);
    let tickets = "gateway.runtime_bootstrap:TicketStore";
    let tickets = run.made_by(tickets, (instance, ids)).await?;
    run.set("session_ticket_store", tickets).await?;
    own(run, "release_unknown_turn_markers")
        .call::<()>("", [run])
        .await
}

/// A turn that the last run lost before its end owes no answer, so its mark goes away. A turn that ended keeps its
/// mark, and its answer goes out one time.
async fn release_markers(run: &Live<'_>) -> Done<()> {
    let Some(store) = run.child("session_store").await? else {
        return Ok(());
    };
    for owner in owners(run).await? {
        let work = async {
            let db = "gateway.session_persistence:authority_persistence";
            let Some(db) = run.made_by(db, [&owner]).await? else {
                let profile = str_of(&owner.field("profile_id").await?);
                let class = "persistence.core.errors:StoreUnavailable";
                let error = format!("no storage handle for {profile}");
                return Err(HermesError::new(class, error));
            };
            let lost = Set {
                items: vec!["unknown"],
                is_frozen: true,
            };
            let named = json!({"statuses": lost});
            let lost = db.part_of_named("admissions.pending_targets", (), named);
            let lost = lost.await?;
            if !lost.is_true().await? {
                return Ok(());
            }
            let entries = store.part_of("list_sessions", ()).await?;
            let fields = ["active_turn_token", "session_id", "session_key"];
            for [token, session, key] in fields_of::<[Value; 3]>(&entries, &fields).await? {
                if !is_true(&token) {
                    continue;
                }
                let find = "gateway.session_authorities:admission_owner";
                let session: Value = run.function(find, (&owner, session)).await?;
                if lost.says("__contains__", [session]).await? {
                    store
                        .call::<Value>("clear_turn_active", (key, token))
                        .await?;
                }
            }
            Ok(())
        };
        in_scope(&owner, work).await?;
    }
    Ok(())
}

async fn start_rooms(run: &Live<'_>) -> Done<()> {
    let start = "gateway.session_hosted_service:start_ready_hosted_services";
    run.function::<Value>(start, [run]).await.map(drop)
}

/// Removes a profile that started only a part. The error of the start goes on.
async fn undo<T>(
    done: Done<T>,
    all: &Live<'_>,
    home: &HermesPath,
    authority: &Live<'_>,
) -> Done<T> {
    if done.is_err() {
        own(all, "_withdraw_failed_serve")
            .call::<()>("", (all, home, authority))
            .await?;
    }
    done
}

async fn serve<'a>(run: &Live<'a>, name: &Value, home: &HermesPath) -> Done<Live<'a>> {
    let all = run.part(REGISTRY).await?;
    if let Some(old) = all.make("for_home", [home]).await? {
        if !old.is_on("retiring").await? {
            return Ok(old);
        }
        // An earlier start failed while something still wrote. It must end now, or the profile stays closed.
        let retire = own(run, "_retire_profile_authority");
        let named = json!({"timeout": 0, "hand_off": true});
        if !is_true(&retire.call_named("", [&old], named).await?) {
            let class = "gateway.run_runtime:ProfileOwnershipRetained";
            let home = home.path.display();
            return Err(HermesError::new(
                class,
                format!("an earlier serve of {home} is still stopping"),
            ));
        }
        all.call::<Value>("remove", [home]).await?;
    }
    let build = own(run, "_build_profile_authority");
    let named = json!({"register": false});
    let owner = build.part_of_named("", (run, name, home), named).await?;
    let work = async {
        let load = async {
            own(run, "_drop_retired_local_adapter")
                .call::<()>("", [&owner])
                .await?;
            own(run, "recover_bot_mailbox")
                .call::<()>("", [&owner])
                .await?;
            super::recover::local_chats(&owner).await?;
            own(run, "_recover_published_api_turns")
                .call::<()>("", (run, &owner))
                .await
        };
        in_scope(&owner, load).await?;
        if run.child("session_control_server").await?.is_some() {
            let rooms = "gateway.session_hosted_service:_ensure_hosted_service";
            run.function::<Value>(rooms, (run, &owner)).await?;
        }
        Ok(())
    };
    undo(work.await, &all, home, &owner).await?;
    own(run, "_publish_served_set")
        .call::<()>("", [run])
        .await?;
    // A client can find the profile now, so its old work can go on.
    let resume = own(run, "_start_detached_resumes");
    let resume = resume.call::<()>("", (run, &owner)).await;
    undo(resume, &all, home, &owner).await?;
    start_rooms(run).await?;
    Ok(owner)
}

/// Starts the work that runs in programs of its own, when the gateway is ready and serves this profile.
async fn go_on(run: &Live<'_>, owner: &Live<'_>) -> Done<()> {
    let resumes = owner.is_on("detached_resume_slots").await?;
    let holds = owner.is_on("detached_hold_slots").await?;
    if !resumes && !holds {
        return Ok(());
    }
    let state = format!("{DESCRIPTOR}.__getitem__");
    let state: Value = run.call(&state, ["state"]).await?;
    if state != "ready"
        || !run.is_on("_running").await?
        || run.is_on("_draining").await?
        || run.says("session_api.task.done", ()).await?
        || owner.is_on("retiring").await?
    {
        return Ok(());
    }
    let mut is_served = false;
    for other in owners(run).await? {
        is_served = is_served || other.same(owner).await?;
    }
    let profile: Value = owner.field("profile_id").await?;
    let tickets = "session_ticket_store.profile_ids.__contains__";
    if !is_served || !run.says(tickets, [profile]).await? {
        return Ok(());
    }
    let work = async {
        for (is_due, start) in [
            (resumes, "start_reserved_resume_slots"),
            (holds, "schedule_unverified_checks"),
        ] {
            if is_due {
                let start = format!("gateway.session_detached_workers:{start}");
                run.function::<Value>(&start, [owner]).await?;
            }
        }
        Ok(())
    };
    in_scope(owner, work).await
}
