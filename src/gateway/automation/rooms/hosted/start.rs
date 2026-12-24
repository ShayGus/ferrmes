//! The start and the stop of the services of the rooms, one for each profile of the gateway. No service starts before
//! all of them are ready, because a room can have members of other profiles.

use serde_json::{Value, json};
use tokio::time::Instant;

use crate::gateway::{
    access::ask::{Done, must, things},
    automation::tools::{off_loop, refusal, storage},
    busy::made,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Object, is_true, is_word},
    },
    turn::tools::{in_worker_named, inside, tell},
};

const ENSURE: &str = "gateway.session_hosted_service:_ensure_hosted_service";
const SERVING: &str = "gateway.session_hosted_service:serving_authorities";
const SERVICE: &str = "hosted_room_service";
const IS_READY: &str = "_transport_installed";
/// These arguments stay in Python.
const KEPT: &[&str] = &["authority", "runner"];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_hosted_service:ensure_hosted_service",
        |call| async {
            let run = Live::argument(call, "runner");
            let find = "gateway.session_hosted_service:active_authority";
            let own = run.made_by(find, [&run]).await?;
            let own = own.ok_or_else(|| refusal("profile_mismatch"))?;
            for owner in all(&run, SERVING).await? {
                run.other(ENSURE).make("", (&run, owner)).await?;
            }
            let start = run.other("gateway.session_hosted_service:start_ready_hosted_services");
            tell(&start, "", [&run]).await?;
            own.child(SERVICE).await
        }
    )
    .keeps(KEPT),
    flow!(ENSURE, |call| async {
        ensure(&Live::argument(call, "authority")).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_service:start_ready_hosted_services",
        |call| async { start(&Live::argument(call, "runner")).await }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_service:stop_hosted_service",
        |call, timeout: f64| async {
            let run = Live::argument(call, "runner");
            let end = Instant::now() + std::time::Duration::from_secs_f64(timeout.max(0.0));
            let mut is_stopped = true;
            for owner in all(&run, "gateway.session_hosted_service:all_authorities").await? {
                if let Some(service) = owner.child(SERVICE).await? {
                    let rest = end.saturating_duration_since(Instant::now());
                    let named = json!({"timeout": rest.as_secs_f64()});
                    let done: Value = in_worker_named(&service, "stop", (), named).await?;
                    is_stopped &= is_true(&done);
                }
            }
            Ok(is_stopped)
        }
    )
    .keeps(KEPT),
];

/// The authorities that a function gives for the gateway.
async fn all<'a>(run: &Live<'a>, name: &str) -> Done<Vec<Live<'a>>> {
    let list = run.made_by(name, [run]).await?;
    things(run, json!(list)).await
}

/// Whether the service of an authority has its ways to other programs. The gateway asks this each second for each
/// profile, so it takes only one message.
async fn is_ready(owner: &Live<'_>) -> Done<bool> {
    let service = made("builtins:getattr", &(owner, SERVICE, Value::Null));
    let is_ready = made("builtins:getattr", &(service, IS_READY, false));
    owner.function("builtins:bool", [is_ready]).await
}

async fn ensure(owner: &Live<'_>) -> Done<()> {
    if is_ready(owner).await? {
        return Ok(());
    }
    // The first time needs the settings of the profile, and to read them takes long.
    let scope = owner.other("gateway.session_hosted_service:async_owner_scope");
    scope.within("", [owner], install(owner)).await
}

async fn install(owner: &Live<'_>) -> Done<()> {
    let run = must(
        owner
            .other("asyncio:get_running_loop")
            .later("", ())
            .await?,
    )?;
    let service = if let Some(service) = owner.child(SERVICE).await? {
        service
    } else {
        let store = storage(owner).await?;
        let place = "persistence_assembly:store_location";
        let place = owner
            .other(place)
            .part_of("", [inside(&store, "scope")])
            .await?;
        let import = Object::name("gateway.hosted_rooms_gateway_import:import_standalone_rooms");
        let named = json!({"runtime_epoch": inside(owner, "epoch")});
        let worker = owner.other("asyncio:to_thread");
        worker.make_named("", (import, place), named).await?;
        let new = "gateway.session_hosted_service:CanonicalHostedRoomService";
        let service = off_loop(owner, new, vec![json!(owner), json!(run)]).await?;
        let service = must(service)?;
        owner.set(SERVICE, &service).await?;
        service
    };
    if !is_ready(owner).await? {
        let install = owner.other("gateway.session_hosted_transport:install_hosted_transport");
        let server = inside(&owner.given("runner"), "session_control_server");
        let named = json!({"attest": inside(&service, "attest")});
        install.make_named("", (server, owner, run), named).await?;
        service.set(IS_READY, true).await?;
    }
    Ok(())
}

async fn start(run: &Live<'_>) -> Done<()> {
    let state = run.child("session_runtime_descriptor").await?;
    let state: Value = match state {
        Some(state) => state.call("get", ["state"]).await?,
        None => Value::Null,
    };
    let is_leaving = run.known_field::<Value>("_draining").await?;
    if !is_word(&state, "ready") || is_leaving.is_some_and(|value| is_true(&value)) {
        return Ok(());
    }
    let owners = all(run, SERVING).await?;
    for owner in &owners {
        if !is_ready(owner).await? {
            return Ok(());
        }
    }
    for owner in &owners {
        // This only lets its thread go. All slow steps are done.
        tell(owner, "hosted_room_service.start", ()).await?;
    }
    let import = run.other("gateway.hosted_rooms_gateway_import:import_after_ready");
    let owners = run.made_by(SERVING, [run]).await?;
    tell(&import, "", [owners]).await
}
