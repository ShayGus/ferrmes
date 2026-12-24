//! One gateway for each home. A second one takes the place of the first one or leaves.

use serde_json::{Value, json};

use super::{best, give_up, objects::things, quiet, say};
use crate::gateway::{
    commands::step::{Step, except, is_a},
    python::{is_true, repr, str_of},
    rules::{HermesError, Rule, live::Live, macros::flow},
};

const OWN: &str = "gateway.runtime_ownership:process_ownership";
const HOME: &str = "gateway.run:get_hermes_home";
const PID: &str = "gateway.run:os.getpid";

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_bootstrap:_start_gateway_replace_existing_instance",
        |call, existing_pid: i64, replace: Value| async {
            let near = Live::name(call, HOME);
            replace_old(&near, existing_pid, is_true(&replace)).await
        }
    ),
    flow!(
        "gateway.run_bootstrap:_start_gateway_claim_pid_file",
        |call, force: Value| async { claim(&Live::name(call, HOME), &force).await }
    ),
    flow!(
        "gateway.run_bootstrap:_browse_reconcile_reserve_wait_s",
        |call| async {
            let budget = Live::name(call, "persistence.core.admin:BROWSE_RECONCILE_BUDGET_S");
            let budget: f64 = budget.field("").await?;
            Ok::<_, HermesError>(budget + 2.0)
        }
    ),
    flow!(
        "gateway.run_bootstrap:_reserve_waiting_out_browse_reconcile",
        |call, wait_s: Value| async {
            let near = Live::name(call, OWN);
            let wait = if wait_s.is_null() {
                let wait = "gateway.run_bootstrap:_browse_reconcile_reserve_wait_s";
                near.function(wait, ()).await?
            } else {
                wait_s
            };
            let args = (near.given("ownership"), near.given("homes"));
            near.other("gateway.runtime_ownership:reserve_waiting_out_transient_holders")
                .make_named("", args, json!({"wait_s": wait}))
                .await
        }
    ),
    flow!(
        "gateway.run_bootstrap:_start_gateway_reserve_profiles",
        |call| async {
            let near = Live::name(call, OWN);
            let mut homes: Vec<Value> = vec![near.function(HOME, ()).await?];
            for profile in things(&near.given("profile_homes")).await? {
                homes.push(profile.value(1).await?);
            }
            let reserve = "gateway.run_bootstrap:_reserve_waiting_out_browse_reconcile";
            let reserve = near.made_by(reserve, (&near, homes)).await;
            let Err(error) = reserve else {
                return Ok(true);
            };
            let is_taken = "gateway.runtime_ownership:OwnershipConflict";
            let is_taken = is_a(&near, &error, &[is_taken]).await?;
            if !is_taken && !is_a(&near, &error, &["builtins:OSError"]).await? {
                return Err(error);
            }
            let text: String = near.function("builtins:str", [&error]).await?;
            tracing::error!("Cannot reserve gateway profiles: {text}");
            if !is_taken {
                return Ok(false);
            }
            // The gateway of the main profile serves this one already. A new try would change nothing.
            let is_served = "hermes_cli.gateway:named_profile_served_by_running_multiplexer";
            if !is_true(&near.function(is_served, ()).await?) {
                return Ok(false);
            }
            tracing::error!(
                "The default gateway is running as a profile multiplexer and already serves this profile. Manage it \
                 with `hermes gateway restart` from the default profile instead of starting a second gateway for the \
                 profile."
            );
            Err(give_up(&near, Some(&text)).await?)
        }
    ),
    flow!(
        "gateway.run_bootstrap:_launch_home_may_multiplex",
        |call| async { may_serve_all(&Live::name(call, HOME)).await }
    ),
    flow!(
        "gateway.run_bootstrap:_refuse_profile_run_elsewhere",
        |call| async {
            let near = Live::name(call, HOME);
            let home: Value = near.call("", ()).await?;
            let elsewhere = "hermes_cli.profiles_run_elsewhere:run_elsewhere_for_home";
            let Some(elsewhere) = near.made_by(elsewhere, [home]).await? else {
                return Ok(());
            };
            let text: String = elsewhere.call("message", ()).await?;
            tracing::error!("Refusing to start the gateway: {text}");
            say(&near, &text).await?;
            Err::<(), _>(give_up(&near, None).await?)
        }
    ),
];

async fn wait_for_end(near: &Live<'_>, pid: i64, times: u32, pause: f64) -> Step<bool> {
    let wait = "gateway.run:_wait_for_pid_exit";
    Ok(is_true(&near.function(wait, (pid, times, pause)).await?))
}

async fn clear_marker(near: &Live<'_>) -> Step<()> {
    near.function::<Value>("gateway.run:_clear_takeover_marker_quiet", ())
        .await?;
    Ok(())
}

/// What happened when the gateway tried to stop the old one.
enum Stopped {
    Asked,
    Gone,
    Refused,
}

async fn stop_old(near: &Live<'_>, pid: i64, how: Value) -> Step<Stopped> {
    let stop = near.other("gateway.status:terminate_pid");
    let Err(error) = stop.call_named::<Value>("", [pid], how).await else {
        return Ok(Stopped::Asked);
    };
    if is_a(near, &error, &["builtins:ProcessLookupError"]).await? {
        return Ok(Stopped::Gone);
    }
    if is_a(near, &error, &["builtins:OSError"]).await? {
        return Ok(Stopped::Refused);
    }
    Err(error)
}

/// Takes the place of the old gateway. `false`: this one must leave.
async fn replace_old(near: &Live<'_>, pid: i64, can_replace: bool) -> Step<bool> {
    if !can_replace {
        let home: Value = near.call("", ()).await?;
        let home = str_of(&near.function::<Value>("builtins:str", [home]).await?);
        tracing::error!(
            "Another gateway instance is already running (PID {pid}, HERMES_HOME={home}) and did not publish a host \
             record this process could attach to."
        );
        let text = format!(
            "\n❌ A gateway already owns this host (PID {pid}).\n   One gateway per host serves every profile, so \
             there is nothing to start here.\n   Attach is impossible: PID {pid} published no usable host record\n   \
             (an older build, or an unwritable lock directory).\n   Take the host over:  hermes gateway run \
             --replace\n   Or stop it first:    hermes gateway stop\n"
        );
        say(near, &text).await?;
        return Ok(false);
    }
    // The number can belong to another program now, or to the gateway of another profile.
    let is_other = "gateway.run:_replace_target_belongs_to_other_profile";
    if is_true(&near.function(is_other, [pid]).await?) {
        let home: Value = near
            .function("gateway.status:_get_process_hermes_home", ())
            .await?;
        let home = str_of(&near.function::<Value>("builtins:str", [home]).await?);
        tracing::error!(
            "Refusing --replace: PID {pid} cannot be proven to belong to this profile's gateway (HERMES_HOME {home}). \
             Remove the stale PID record or stop the owning profile explicitly."
        );
        // The file must be on the disk before the end, or the service starts the gateway again and again.
        let state = json!({
            "gateway_state": "startup_failed", "exit_reason": "gateway_replace_ownership_unproven",
            "wait_timeout": 5.0,
        });
        let write = near.other("gateway.status:write_runtime_status");
        let write = write.call_named::<Value>("", (), state);
        let text = "Could not stamp runtime status after the ownership refusal";
        quiet(near, "debug", text, write).await?;
        return Ok(false);
    }
    let start: Value = near
        .function("gateway.status:get_process_start_time", [pid])
        .await?;
    tracing::info!("Replacing existing gateway instance (PID {pid}) with --replace.");
    // The old gateway sees this mark and ends without an error, so its service does not start it again.
    let mark = near.function::<Value>("gateway.status:write_takeover_marker", [pid]);
    best("Could not write takeover marker", mark).await?;
    // After its end nobody can say which programs it started.
    let children = "gateway.status:_snapshot_gateway_children";
    let children = except(near.function::<Value>(children, [pid]).await)?;
    let children = children.unwrap_or_else(|_| json!([]));
    if let Stopped::Refused = stop_old(near, pid, json!({"force": false})).await? {
        tracing::error!("Permission denied killing PID {pid}. Cannot replace.");
        clear_marker(near).await?;
        return Ok(false);
    }
    if !wait_for_end(near, pid, 20, 0.5).await? {
        tracing::warn!("Old gateway (PID {pid}) did not exit after SIGTERM, sending SIGKILL.");
        let how = json!({"force": true, "expected_start_time": start});
        let is_gone = matches!(stop_old(near, pid, how).await?, Stopped::Gone);
        // Two gateways with the login of one bot would take the messages from each other.
        if !is_gone && !wait_for_end(near, pid, 20, 0.25).await? {
            tracing::error!(
                "Old gateway (PID {pid}) still appears alive after SIGKILL; aborting replacement to avoid a \
                 duplicate gateway."
            );
            clear_marker(near).await?;
            return Ok(false);
        }
    }
    let end = near.other("gateway.status:reap_gateway_children");
    let end = end.call_named::<Value>("", [children], json!({"parent_pid": pid}));
    let text = format!("Child reap for replaced gateway PID {pid} failed");
    quiet(near, "debug", &text, end).await?;
    near.function::<Value>("gateway.status:remove_pid_file", ())
        .await?;
    // The step before leaves the file of a gateway that crashed.
    let forget = async {
        let home = near.part_of("", ()).await?;
        let file = home.part_of("__truediv__", ["gateway.pid"]).await?;
        file.call_named::<Value>("unlink", (), json!({"missing_ok": true}))
            .await
    };
    except(forget.await)?.ok();
    clear_marker(near).await?;
    // A program that somebody stopped with Ctrl+Z still has its locks.
    let release = near.other("gateway.status_scoped_locks:release_all_scoped_locks");
    let owner = json!({"owner_pid": pid, "owner_start_time": start});
    let release = release.call_named::<Value>("", (), owner);
    let text = format!("Stale scoped lock release for replaced gateway PID {pid} failed");
    if let Some(count) = quiet(near, "debug", &text, release).await?
        && is_true(&count)
    {
        tracing::info!("Released {count} stale scoped lock(s) from old gateway.");
    }
    Ok(true)
}

/// Makes this program the gateway of its home. Only one of two programs can win.
async fn claim(near: &Live<'_>, force: &Value) -> Step<bool> {
    let running: Value = near.function("gateway.status:get_running_pid", ()).await?;
    let own: Value = near.function(PID, ()).await?;
    if !running.is_null() && running != own {
        tracing::error!(
            "Another gateway instance (PID {running}) started during our startup. Exiting to avoid double-running."
        );
        return Ok(false);
    }
    let lock = "gateway.status:acquire_gateway_runtime_lock";
    if !is_true(&near.function(lock, ()).await?) {
        tracing::error!("Gateway runtime lock is already held by another instance. Exiting.");
        return Ok(false);
    }
    let release = near.other("gateway.status:release_gateway_runtime_lock");
    let write = near.function::<Value>("gateway.status:write_pid_file", ());
    if let Err(error) = write.await {
        if is_a(near, &error, &["builtins:FileExistsError"]).await? {
            release.call::<Value>("", ()).await?;
            tracing::error!("PID file race lost to another gateway instance. Exiting.");
            return Ok(false);
        }
        return Err(error);
    }
    let at_end = near.other("atexit:register");
    let remove = near.other("gateway.status:remove_pid_file");
    at_end.make("", [remove]).await?;
    at_end.make("", [release]).await?;
    let publish = "hermes_cli.gateway_multiplex_mode:publish_pending_multiplex_decision";
    near.function::<Value>(publish, ()).await?;
    near.other("gateway.run:_claim_host_gateway_role")
        .call_named::<Value>("", (), json!({"force": force}))
        .await?;
    near.function::<Value>("gateway.run_bootstrap:bind_restart_record", ())
        .await?;
    Ok(true)
}

/// Whether the gateway of this profile can serve all profiles. Only the main profile can do that.
async fn may_serve_all(near: &Live<'_>) -> Step<bool> {
    let home: Value = near.call("", ()).await?;
    let name = "hermes_constants:profile_name_for_home";
    let name: Value = near.function(name, [&home]).await?;
    if name.is_null() || name == "default" {
        return Ok(true);
    }
    let name = repr(&name);
    let settings = near.given("config").child("").await?;
    if let Some(settings) = settings {
        let is_wanted = "hermes_cli.gateway_multiplex_mode:explicit_multiplex_flag";
        if !is_true(
            &near
                .function(is_wanted, [near.call::<Value>("", ()).await?])
                .await?,
        ) {
            // Nobody asked for it, so this gateway serves only its own profile and says why.
            let why = format!(
                "profile {name} launched the gateway, and only the default profile runs the multiplexer (start it \
                 with `hermes gateway run` from the default profile to serve every profile)"
            );
            let decision = "hermes_cli.gateway_multiplex_mode:MultiplexDecision";
            let decision = near.made_by(decision, (false, "guard", why)).await?;
            settings.set("multiplex_profiles", false).await?;
            // The next steps read the logins of this profile without a scope.
            near.function::<Value>("agent.secret_scope:set_multiplex_active", [false])
                .await?;
            let tell = "hermes_cli.gateway_multiplex_mode:log_multiplex_decision";
            near.function::<Value>(tell, [decision]).await?;
            return Ok(true);
        }
    }
    tracing::error!(
        "gateway.multiplex_profiles is set on profile {name}, but only the default profile can run the multiplexer. \
         Unset the flag in this profile's config.yaml, or start the gateway from the default profile (`hermes gateway \
         run`), which serves this profile too."
    );
    Err(give_up(near, Some("multiplex_requires_default_profile")).await?)
}
