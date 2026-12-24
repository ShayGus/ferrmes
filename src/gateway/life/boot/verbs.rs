//! The control socket of the gateway. Other programs of the same user ask there who the gateway is, and an update asks
//! it to make a pause.
//!
//! Python answers a question on another thread. So each answer that changes the gateway runs on the event loop, and the
//! thread waits for it with a limit.

use serde_json::{Value, json};

use super::objects::is_on;
use crate::gateway::{
    access::settings::float,
    commands::step::{Step, except, is_a},
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
    },
};

const IDENTIFY: &str =
    "gateway.run_bootstrap:_start_gateway_start_control_socket.<locals>._identify_runtime";
const PAUSE: &str =
    "gateway.run_bootstrap:_start_gateway_start_control_socket.<locals>._pause_for_update_handler";
const DO_PAUSE: &str = "gateway.run_bootstrap:_start_gateway_start_control_socket.<locals>._pause_for_update_handler.<locals>._request";
const CANCEL: &str = "gateway.run_bootstrap:_start_gateway_start_control_socket.<locals>._cancel_update_pause_handler";
const DO_CANCEL: &str = "gateway.run_bootstrap:_start_gateway_start_control_socket.<locals>._cancel_update_pause_handler.<locals>._cancel";
const RESCAN: &str =
    "gateway.run_bootstrap:_start_gateway_start_control_socket.<locals>._rescan_profiles_handler";
const EVENT: &str = "gateway.run:threading.Event";
const PID: &str = "gateway.run:os.getpid";
const WAIT: &str = "gateway.control_socket:UPDATE_PAUSE_HANDLER_WAIT_SECONDS";
/// The key of the pause that an update of the store asked for, with the task of the restart that belongs to it.
const STORE_PAUSE: &str = "store_pause";
const NOT_DRAINING: &str = "not_draining";
/// What `identify` tells from the description of this gateway.
const TOLD: [&str; 8] = [
    "instance_id",
    "runtime_protocol",
    "authority_epoch",
    "state",
    "api_origin",
    "served_profiles",
    "parked_profiles",
    "capabilities",
];

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    flow!("gateway.run_bootstrap:_current_store_pause", |call| async {
        let near = Live::name(call, "gateway.run_bootstrap:os.getpid");
        let is_current = is_current(&near, &near.given("params")).await;
        match is_current {
            Ok(is_current) => Ok(is_current),
            // Nobody can read the mark any more, so the pause is over.
            Err(error) if is_a(&near, &error, &["builtins:OSError", "psutil:Error"]).await? => {
                Ok(false)
            }
            Err(error) => Err(error),
        }
    }),
    flow!(
        "gateway.run_bootstrap:_start_gateway_start_control_socket",
        |call| async {
            let runner = Live::argument(call, "runner");
            match except(open(&runner).await)? {
                Ok(server) => Ok(server),
                Err(error) => {
                    let error = error.text();
                    tracing::error!(
                        "Control socket startup failed; the gateway cannot start without it: {error}"
                    );
                    Ok::<_, HermesError>(None)
                }
            }
        }
    ),
    inner!(IDENTIFY, |call| async {
        identify(&Live::argument(call, "runner")).await
    }),
    inner!(PAUSE, |call, params: Value| async {
        let runner = Live::argument(call, "runner");
        let is_forced = params["force"] == true;
        let limit = if is_forced {
            0.0
        } else {
            let limit = "hermes_cli.gateway:_get_restart_drain_timeout";
            let limit = runner.function::<f64>(limit, ()).await;
            except(limit)?.unwrap_or(30.0)
        };
        let answer = on_the_loop(&runner, DO_PAUSE, params).await?;
        let pid: Value = runner.function(PID, ()).await?;
        if answer.first().is_some_and(|answer| answer == NOT_DRAINING) {
            return Ok(json!({
                "pausing": false, "already_stopping": false, "pid": pid, "drain_timeout": float(limit),
                "force": false, "not_draining": true, "waiting_on": [],
            }));
        }
        let is_accepted = answer.first().is_some_and(is_true);
        Ok::<_, HermesError>(json!({
            "pausing": is_accepted, "already_stopping": !is_accepted,
            "adopted_existing": answer.get(2).is_some_and(is_true),
            "pid": pid, "drain_timeout": float(limit), "force": is_forced,
            "waiting_on": answer.get(1).cloned().unwrap_or_else(|| json!([])),
        }))
    }),
    inner!(DO_PAUSE, |call, params: Value| async {
        let runner = Live::argument(call, "runner");
        let result = pause(&runner, &params).await;
        runner.given("done").call::<Value>("set", ()).await?;
        result
    }),
    inner!(CANCEL, |call, params: Value| async {
        let runner = Live::argument(call, "runner");
        let answer = on_the_loop(&runner, DO_CANCEL, params).await?;
        let is_so = |name| {
            answer
                .first()
                .and_then(|answer| answer.get(name))
                .is_some_and(is_true)
        };
        let mut told = json!({
            "cancelled": is_so("cancelled"), "plan_restored": is_so("plan_restored"),
        });
        if is_so("not_paused") {
            told["not_paused"] = true.into();
        }
        told["pid"] = runner.function(PID, ()).await?;
        Ok::<_, HermesError>(told)
    }),
    inner!(DO_CANCEL, |call, params: Value| async {
        let runner = Live::argument(call, "runner");
        let result = cancel(&runner, &params).await;
        runner.given("done").call::<Value>("set", ()).await?;
        result
    }),
    inner!(RESCAN, |call| async {
        let runner = Live::argument(call, "runner");
        let work = runner
            .later_named(
                "reconcile_served_profiles",
                (),
                json!({"reason": "control-socket"}),
            )
            .await?;
        let run = runner.other("gateway.run:asyncio.run_coroutine_threadsafe");
        let work = run.part_of("", (work, runner.given("events"))).await?;
        let result = work.call_named("result", (), json!({"timeout": 5.0})).await;
        let result: Value = match result {
            Ok(result) => result,
            // The work goes on. A chat app of the new profile can need more time.
            Err(error) if is_a(&runner, &error, &["builtins:TimeoutError"]).await? => {
                let served: Value = runner.call("served_profile_names", ()).await?;
                json!({"pending": true, "served_profiles": served})
            }
            Err(error) => return Err(error),
        };
        let has_more = is_on(&runner, "config.multiplex_profiles").await?;
        let mut told = json!({"multiplex": has_more});
        if let (Some(told), Value::Object(result)) = (told.as_object_mut(), result) {
            told.extend(result);
        }
        Ok::<_, HermesError>(told)
    }),
];

/// Whether the pause belongs to this program, and the update did not take it back.
async fn is_current(near: &Live<'_>, params: &Live<'_>) -> Step<bool> {
    let about: Value = params.field("").await?;
    let own: Value = near.call("", ()).await?;
    if about["pid"] != own {
        return Ok(false);
    }
    let program = near.other("psutil:Process").part_of("", ()).await?;
    if about["started"] != program.call::<Value>("create_time", ()).await? {
        return Ok(false);
    }
    let mark = near.other("hermes_cli.update_lock:update_marker_path");
    let mark = mark.part_of("", ()).await?;
    let text = mark.part_of("read_bytes", ()).await?;
    let text: Value = text.call("decode", ["latin-1"]).await?;
    Ok(about["store_pause"] == text)
}

/// Runs a function of Rust on the event loop, and waits for what it puts into its box. The list is empty when it takes
/// too long.
async fn on_the_loop(runner: &Live<'_>, name: &str, params: Value) -> Step<Vec<Value>> {
    let found = runner.other("builtins:list").part_of("", ()).await?;
    let done = runner.other(EVENT).part_of("", ()).await?;
    let known = json!({
        "runner": runner, "pauses": runner.given("pauses"), "params": params, "box": found, "done": done,
    });
    let work = runner.callback(name, known, &[]).await?;
    runner
        .given("events")
        .call::<Value>("call_soon_threadsafe", [work])
        .await?;
    let limit = json!({"timeout": runner.other(WAIT)});
    done.call_named::<Value>("wait", (), limit).await?;
    found.field("").await
}

/// The pause that an update asks for: the text of its mark and the task of the restart.
async fn as_pause<'a>(runner: &Live<'a>, params: &Value) -> Step<Live<'a>> {
    let task = runner.child("_restart_task").await?;
    let both = (&params[STORE_PAUSE], task);
    runner.other("builtins:tuple").part_of("", [both]).await
}

/// Asks the gateway for a restart when its work is done, or now with `force`.
async fn pause(runner: &Live<'_>, params: &Value) -> Step<()> {
    let found = runner.given("box");
    let add = async |answer: Value| found.call::<Value>("append", [answer]).await;
    let is_of_store = params.get(STORE_PAUSE).is_some();
    let is_forced = params["force"] == true;
    if is_of_store {
        let is_current = "gateway.run_bootstrap:_current_store_pause";
        if !is_true(&runner.function(is_current, [params]).await?) {
            add(NOT_DRAINING.into()).await?;
            return Ok(());
        }
    }
    let was_waiting = is_on(runner, "_restart_requested").await?;
    if params["only_if_draining"] == true && !was_waiting {
        add(NOT_DRAINING.into()).await?;
        return Ok(());
    }
    let ask = if is_forced {
        "gateway.restart_when_idle:force_restart"
    } else {
        "gateway.restart_when_idle:request_service_restart"
    };
    let is_accepted: Value = runner.function(ask, [runner]).await?;
    let is_yes = is_true(&is_accepted);
    if is_yes {
        let own = if is_of_store {
            Some(as_pause(runner, params).await?)
        } else {
            None
        };
        runner.given("pauses").put("", STORE_PAUSE, own).await?;
    }
    add(is_accepted).await?;
    add(runner.call("_describe_active_work", ()).await?).await?;
    add((is_yes && !is_forced && was_waiting).into()).await?;
    Ok(())
}

/// Takes the pause back, if the gateway did not begin to stop.
async fn cancel(runner: &Live<'_>, params: &Value) -> Step<()> {
    let (found, pauses) = (runner.given("box"), runner.given("pauses"));
    if params.get(STORE_PAUSE).is_some() {
        let own = as_pause(runner, params).await?;
        let last = pauses.make("get", [STORE_PAUSE]).await?;
        let is_own = match last {
            Some(last) => runner.function("operator:eq", (last, own)).await?,
            None => false,
        };
        if !is_own {
            // This update has no pause here. A gateway that stops already still owes it a restart.
            let is_stopping =
                runner.child("_stop_task").await?.is_some() || is_on(runner, "_draining").await?;
            let answer = json!({"not_paused": !is_stopping});
            found.call::<Value>("append", [answer]).await?;
            return Ok(());
        }
    }
    let outcome: Value = runner
        .function("gateway.restart_when_idle:cancel_update_pause", [runner])
        .await?;
    if is_true(&outcome["cancelled"]) || is_true(&outcome["plan_restored"]) {
        pauses.put("", STORE_PAUSE, Value::Null).await?;
    }
    found.call::<Value>("append", [outcome]).await?;
    Ok(())
}

/// Who this gateway is and what it serves.
async fn identify(runner: &Live<'_>) -> Step<Value> {
    let mut told: Value = runner
        .function("gateway.control_socket:build_identify_payload", ())
        .await?;
    let about = runner.given("descriptor");
    let about: Value = runner.function("builtins:dict", [about]).await?;
    for name in TOLD {
        if let Some(value) = about.get(name) {
            told[name] = value.clone();
        }
    }
    let why = &about["drain_reason"];
    if is_on(runner, "_draining").await? {
        told["state"] = "draining".into();
        // A gateway that waits for the end of its turns still takes the answers to open questions.
        let waits = runner.other("gateway.drain_control:RESTART_WAIT_REASON");
        if *why != waits.field::<Value>("").await? {
            told["capabilities"] = json!([]);
        }
    }
    if told["state"] == "draining" && is_true(why) {
        told["drain_reason"] = why.clone();
    }
    let supervisor = match told.get("supervisor") {
        None => "none".into(),
        Some(name) if name == "manual" || name == "desktop" => "none".into(),
        Some(name) => name.clone(),
    };
    told["supervisor"] = supervisor;
    Ok(told)
}

/// Opens the socket. `None`: it does not work, and no local program could use the gateway.
async fn open<'a>(runner: &Live<'a>) -> Step<Option<Live<'a>>> {
    let descriptor = runner.part("session_runtime_descriptor").await?;
    let events = runner
        .other("gateway.run:asyncio.get_running_loop")
        .part_of("", ())
        .await?;
    // Only the event loop changes this dictionary.
    let pauses = runner
        .other("builtins:dict")
        .part_of("", [json!({(STORE_PAUSE): null})])
        .await?;
    let known = json!({
        "runner": runner, "descriptor": descriptor, "events": events, "pauses": pauses,
    });
    let own = async |name: &str, parameters: &[&str]| {
        runner.callback(name, known.clone(), parameters).await
    };
    let of_runner = async |name: &str| runner.made_by(name, [runner]).await;
    let of_loop = async |name: &str| runner.made_by(name, (runner, &events)).await;
    let identify = own(IDENTIFY, &[]).await?;
    let mut verbs = json!({
        "pause-for-update": own(PAUSE, &["params"]).await?,
        "cancel-update-pause": own(CANCEL, &["params"]).await?,
        "identify": identify,
        "rescan-profiles": own(RESCAN, &[]).await?,
        "migrate-profile-identity": of_runner("gateway.run_profile_reconcile:migrate_profile_identity_verb").await?,
        "unserve-profile": of_runner("gateway.run_profile_reconcile:unserve_profile_verb").await?,
        "serve-profile": of_runner("gateway.run_profile_reconcile:serve_profile_verb").await?,
        "purge-profile-identity": of_runner("gateway.run_profile_reconcile:purge_profile_identity_verb").await?,
        "active-work": of_loop("gateway.run_active_work_verb:active_work_verb").await?,
        "reload-plugins": of_loop("gateway.run_plugin_rewire:reload_plugins_verb").await?,
        "reconcile-platforms": of_loop("gateway.run_platform_reconcile:reconcile_platforms_verb").await?,
        "relay-link": runner.other("gateway.relay.link:relay_link_verb"),
    });
    for (name, verb) in [
        ("FIRE_VERB", "cron_fire_verb"),
        ("RUN_NOW_VERB", "cron_run_now_verb"),
    ] {
        let name = runner.other(&format!("gateway.cron_fire:{name}"));
        let name: String = name.field("").await?;
        verbs[name] = json!(of_loop(&format!("gateway.cron_fire:{verb}")).await?);
    }
    let server = runner
        .other("gateway.control_socket:GatewayControlServer")
        .part_of_named("", (), json!({"verb_handlers": verbs}))
        .await?;
    let tickets = runner.child("session_ticket_store").await?;
    server.set("ticket_store", tickets).await?;
    let resolve = "gateway.control_resolve:resolve_profile_handler";
    let resolve = runner.made_by(resolve, [identify]).await?;
    server.set("resolve_handler", resolve).await?;
    // A web app that asks while the gateway starts must not hear that nobody knows its question.
    let home: Value = runner
        .function("hermes_constants:get_hermes_home", ())
        .await?;
    runner
        .other("gateway.webapp_listener:register_control_verbs")
        .call_named::<Value>("", (runner, home), json!({"server": server}))
        .await?;
    if !is_true(&server.call("start", ()).await?) {
        return Ok(None);
    }
    let clean = server.part("cleanup_files").await?;
    runner.made_by("atexit:register", [clean]).await?;
    runner.set("session_control_server", &server).await?;
    Ok(Some(server))
}
