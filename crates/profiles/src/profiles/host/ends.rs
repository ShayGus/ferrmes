//! The end of the program that has a role on this computer, and the search for other gateways that run beside it.

use serde_json::{Value, json};

use super::{attach, meeting};
use crate::{
    access::ask::{Done, things},
    busy::{NONE, made},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple},
    },
    turn::tools::{give_this, given, is_dict, quiet},
};

const CLEAN: &str = meeting!("_cleanup_role");

pub(in crate::profiles) const RULES: &[Rule] = &[
    flow!(CLEAN, |call| async {
        for step in [meeting!("clear_record"), meeting!("release_host_lock")] {
            quiet(Live::name(call, step).make("", [given("role")]).await)?;
        }
        Ok::<_, HermesError>(())
    }),
    flow!(meeting!("_handle_terminating_signal"), |call| async {
        end(&Live::argument(call, "signum")).await
    })
    .keeps(&["frame"]),
    flow!(attach!("_coexisting_gateways"), |call| others(call)),
];

/// The operating system ends the program. The record and the lock go away first, then the handler from before works.
async fn end(signal: &Live<'_>) -> Done<()> {
    let clean = signal.other(CLEAN);
    let roles = json!(Object::name(meeting!("_cleanup_roles")));
    for role in things(signal, roles).await? {
        clean.make("", [role]).await?;
    }
    let before = signal
        .other(meeting!("_prev_signal_handlers"))
        .make("get", [signal])
        .await?;
    if let Some(before) = &before {
        if signal.function("builtins:callable", [before]).await? {
            return before
                .make("", (signal, given("frame")))
                .await
                .map(drop);
        }
        if before.same(&signal.other("signal:SIG_IGN")).await? {
            return Ok(());
        }
    }
    let usual = async {
        let usual = Object::name("signal:SIG_DFL");
        signal.made_by("signal:signal", (signal, usual)).await?;
        let own = made("os:getpid", &NONE);
        signal.made_by("os:kill", (own, signal)).await
    };
    quiet(usual.await)?;
    let number: i64 = signal.function("builtins:int", [signal]).await?;
    Err(HermesError::new("builtins:SystemExit", 128 + number))
}

/// Each gateway that runs for a profile of this computer. A gateway of one profile can have the lock, and then nobody
/// sees the one beside it that serves all profiles. So each home is asked what its gateway serves.
async fn others(call: &Call) -> Done<()> {
    let near = Live::name(call, attach!("HostGateway"));
    let mut seen: Vec<Value> = vec![near.function("os:getpid", ()).await?];
    if let Some(owner) = Live::optional(call, "owner") {
        seen.push(owner.field("pid").await?);
        give_this(call, owner).await?;
    }
    // Also the homes that a plugin runs in another place: this is only a look for gateways that run.
    let named = json!({
        "include_standalone": true, "include_parked": true, "include_run_elsewhere": true,
    });
    let homes = near.other("hermes_cli.profiles:profiles_to_serve");
    let homes = homes.part_of_named("", [true], named).await?;
    for row in things(&near, json!(homes)).await? {
        let home = made("operator:getitem", &(row, 1));
        let id = "gateway.status:live_gateway_pid_for_home";
        let id: Value = near.function(id, [&home]).await?;
        if id.is_null() || seen.contains(&id) {
            continue;
        }
        seen.push(id.clone());
        let nothing = Tuple { items: [0; 0] };
        let unknown = json!({"served_known": false});
        let mut gateway = near
            .part_of_named("", (&id, &home, nothing), unknown)
            .await?;
        if let Some(says) = near.made_by(attach!("_identify"), [&home]).await?
            && is_dict(&says).await?
            && near
                .function(attach!("_identity_matches"), (&says, &gateway, &home))
                .await?
        {
            let served = made(attach!("_served_from_identity"), &[&says]);
            let is_alone = says.call::<Value>("get", ["multiplex"]).await? == false;
            let alone = json!({"standalone": is_alone});
            gateway = near.part_of_named("", (&id, &home, served), alone).await?;
        }
        give_this(call, gateway).await?;
    }
    Ok(())
}
