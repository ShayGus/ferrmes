//! The connection of the chat apps at the start. All apps connect at the same time, so that a slow one holds no other.

use serde_json::{Value, json};

use super::{
    ENSURE_FUTURE, TO_THREAD, WRITE_STATE, log, method,
    objects::{is_on, pairs, text_of, things, values},
    word_of,
};
use crate::gateway::{
    commands::step::{Step, except, is_a},
    python::{is_true, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Items, Tuple},
    },
};

const CONNECT: &str =
    "gateway.run_startup:GatewayStartupMixin._start_connect_pending.<locals>._connect_one_startup";
const PROCESSES: &str = "terminal_backends.process_registry:process_registry";
/// The seconds between two looks for an order to stop.
const PAUSE: f64 = 0.05;

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    method!(
        "gateway.run_startup:GatewayStartupMixin._startup_should_abort",
        |runner| async {
            let should = "gateway.run_common:startup_should_abort";
            runner.function::<Value>(should, [runner]).await
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._startup_teardown_adapter",
        |runner| async {
            let (adapter, platform) = (runner.given("adapter"), runner.given("platform"));
            let stop = adapter.call::<Value>("cancel_background_tasks", ());
            if let Err(error) = except(stop.await)? {
                let app: Value = platform.field("value").await?;
                let (app, error) = (str_of(&app), error.text());
                tracing::debug!("✗ {app} background-task cancel error: {error}");
            }
            runner
                .call::<Value>("_safe_adapter_disconnect", (adapter, platform))
                .await?;
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._startup_retry_entry",
        |runner, queued: Value| async {
            let args = (
                runner.given("platform"),
                runner.given("adapter"),
                runner.given("platform_config"),
            );
            let named = json!({"attempts": 1, "delay": 30, "queued": queued});
            runner
                .make_named("_reconnect_queue_entry", args, named)
                .await
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._abort_startup_if_shutdown_requested",
        |runner| async {
            let should: Value = runner.call("_startup_should_abort", ()).await?;
            if !is_true(&should) {
                return Ok(Value::from(false));
            }
            let adapter = runner.given("adapter").child("").await?;
            let platform = runner.given("platform").child("").await?;
            if let (Some(adapter), Some(platform)) = (adapter, platform) {
                runner
                    .call::<Value>("_startup_teardown_adapter", (adapter, platform))
                    .await?;
            }
            runner
                .other("gateway.run_common:abort_startup_if_shutdown_requested")
                .call_named("", [runner], json!({"check": false}))
                .await
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_prefilter_platforms",
        |runner| async { prepare(runner).await }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_connect_pending",
        |runner| async {
            let waiting = things(&runner.given("_pending_connects")).await?;
            if waiting.is_empty() {
                return Ok(Some(Vec::new()));
            }
            connect(runner, waiting).await
        }
    ),
    flow!(CONNECT, |call| async {
        let runner = Live::argument(call, "self");
        connect_one(&runner).await
    }),
    method!(
        "gateway.run_startup:GatewayStartupMixin._startup_queue_transient_failure",
        |runner, message: String| async {
            let platform = runner.given("platform");
            let app: Value = platform.field("value").await?;
            let state =
                json!({"platform_state": "retrying", "error_code": null, "error_message": message});
            tell(runner, &app, state).await?;
            let errors = runner.given("startup_retryable_errors");
            let error = format!("{}: {message}", str_of(&app));
            errors.call::<Value>("append", [error]).await?;
            let entry = (
                &platform,
                runner.given("adapter"),
                runner.given("platform_config"),
            );
            let entry = runner.make("_startup_retry_entry", entry).await?;
            runner.put("_failed_platforms", &platform, entry).await
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_aggregate_connect_results",
        |runner| async {
            let mut count = 0;
            for result in things(&runner.given("_raw")).await? {
                if result.is_one_of(&["builtins:Exception"]).await? {
                    let error: String = runner.function("builtins:str", [result]).await?;
                    tracing::error!("Unexpected startup connect error: {error}");
                    continue;
                }
                if settle(runner, &result).await? {
                    count += 1;
                }
            }
            Ok::<_, HermesError>(count)
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._startup_fail_fatal_config",
        |runner, reason: Value| async {
            let state = json!({"gateway_state": "startup_failed", "exit_reason": reason});
            runner
                .other(WRITE_STATE)
                .call_named::<Value>("", (), state)
                .await?;
            // systemd does not start a gateway again that ends with this number.
            let code = runner.other("gateway.run_startup:GATEWAY_FATAL_CONFIG_EXIT_CODE");
            runner.set("_exit_code", code).await?;
            runner
                .call::<Value>("_request_clean_exit", [reason])
                .await?;
            runner.set("_startup_restore_in_progress", false).await
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_secondary_profiles",
        |runner, connected_count: i64| async { connect_profiles(runner, connected_count).await }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_handle_no_connections",
        |runner,
         connected_count: i64,
         enabled_platform_count: i64,
         startup_retryable_errors: Items<String>,
         startup_nonretryable_errors: Items<String>| async {
            let errors = Errors {
                for_now: startup_retryable_errors.0,
                for_ever: startup_nonretryable_errors.0,
            };
            look_at_errors(runner, connected_count, enabled_platform_count, &errors).await
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._park_last_fatal_platform",
        |runner| async {
            let adapter = runner.given("adapter");
            if is_true(&adapter.field("fatal_error_retryable").await?) {
                return Ok(false);
            }
            let code: Value = adapter.field("fatal_error_code").await?;
            let is_taken = "gateway.run_startup:is_global_startup_conflict";
            if is_true(&runner.function(is_taken, [&code]).await?) {
                return Ok(false);
            }
            runner.set("_startup_parked_platforms", true).await?;
            // A gateway at its end keeps its own state.
            let is_busy = is_on(runner, "_external_drain_active").await?
                || is_on(runner, "_draining").await?
                || !is_on(runner, "_running").await?;
            if !is_busy {
                let state: Value = runner.call("_serving_state", ()).await?;
                runner
                    .call::<Value>("_update_runtime_status", [state])
                    .await?;
            }
            let app: Value = adapter.field("platform.value").await?;
            let text: Value = adapter.field("fatal_error_message").await?;
            let or = |value: &Value, usual: &str| {
                if is_true(value) {
                    str_of(value)
                } else {
                    usual.to_owned()
                }
            };
            tracing::error!(
                "{} is parked after a non-retryable error (fix it, then `hermes gateway restart`). The gateway is \
                 DEGRADED — it serves local clients and cron with no messaging platform. {}: {}",
                str_of(&app),
                or(&code, "unknown"),
                or(&text, "unknown error")
            );
            Ok::<_, HermesError>(true)
        }
    ),
    Rule::plain(
        "gateway.run_startup:GatewayStartupMixin._serving_state",
        &["self._startup_parked_platforms"],
        |call| {
            let has_parked: Value = call.need("self._startup_parked_platforms")?;
            let state = if is_true(&has_parked) {
                "degraded"
            } else {
                "running"
            };
            crate::gateway::rules::Answer::of(&state)
        },
    ),
];

/// Writes the state of a chat app into the state file.
async fn tell(runner: &Live<'_>, app: &Value, state: Value) -> Step<()> {
    let tell = "_update_platform_runtime_status";
    runner.call_named::<Value>(tell, [app], state).await?;
    Ok(())
}

async fn must_stop(runner: &Live<'_>) -> Step<bool> {
    let stop: Value = runner
        .call("_abort_startup_if_shutdown_requested", ())
        .await?;
    Ok(is_true(&stop))
}

type Prepared<'a> = Tuple<(
    bool,
    u64,
    Vec<Value>,
    Vec<Tuple<(Value, Live<'a>, Live<'a>)>>,
)>;

/// Makes the adapter for each chat app in the settings. No app connects yet.
async fn prepare<'a>(runner: &Live<'a>) -> Step<Prepared<'a>> {
    let (mut count, mut skipped, mut ready) = (0, Vec::new(), Vec::new());
    let mut is_stopped = false;
    let is_quiet = "gateway.run_sessions_only:runner_sessions_only";
    let is_quiet: Value = runner.function(is_quiet, [runner]).await?;
    let apps = if is_true(&is_quiet) {
        Vec::new()
    } else {
        pairs(&runner.part("config.platforms").await?).await?
    };
    for (app, about) in apps {
        if must_stop(runner).await? {
            is_stopped = true;
            break;
        }
        let Some(about) = about else {
            continue;
        };
        if !is_on(&about, "enabled").await? {
            continue;
        }
        // The settings are for all profiles, but the login can be only in one of the others. That profile connects it.
        let is_wanted: Value = runner
            .call("_primary_platform_wanted", (&app, &about))
            .await?;
        if !is_true(&is_wanted) {
            let word = word_of(runner, &app).await?;
            tracing::info!(
                "Skipping {word} on default profile: no bot credential in this profile's secrets. Secondary \
                 multiplexed profiles that provide the token will still connect."
            );
            skipped.push(app);
            continue;
        }
        count += 1;
        let print = runner.part("_primary_build_print").await?;
        let print = runner.made_by(TO_THREAD, (print, &app, &about)).await?;
        let adapter = runner
            .make_named(
                "_prepare_primary_adapter",
                (&app, &about, print),
                json!({"defer_install": true}),
            )
            .await?;
        if let Some(adapter) = adapter
            && adapter.is_true().await?
        {
            ready.push(Tuple {
                items: (app, about, adapter),
            });
        }
    }
    Ok(Tuple {
        items: (is_stopped, count, skipped, ready),
    })
}

/// A chat app that connects, and the task for it.
struct Attempt<'a> {
    task: Live<'a>,
    platform: Option<Live<'a>>,
    adapter: Option<Live<'a>>,
}

/// Connects all apps at the same time. `None`: somebody stopped the start, and no app is connected any more.
async fn connect<'a>(
    runner: &Live<'a>,
    waiting: Vec<Live<'a>>,
) -> Step<Option<Vec<Option<Live<'a>>>>> {
    let known = json!({"self": runner});
    let connect = runner
        .callback(CONNECT, known, &["p", "p_cfg", "adp"])
        .await?;
    let Some(connect) = connect else {
        return Ok(None);
    };
    let mut all = Vec::new();
    for app in waiting {
        let (platform, about) = (app.item(0).await?, app.item(1).await?);
        let adapter = app.item(2).await?;
        let work = connect.later("", (&platform, about, &adapter)).await?;
        let task = runner.other(ENSURE_FUTURE).later("", [work]).await?;
        all.extend(task.map(|task| Attempt {
            task,
            platform,
            adapter,
        }));
    }
    let wait = runner.other("gateway.run_startup:asyncio.wait");
    let mut open = runner
        .other("builtins:set")
        .part_of("", [all.iter().map(|app| &app.task).collect::<Vec<_>>()])
        .await?;
    loop {
        let both = wait
            .part_of_named("", [&open], json!({"timeout": PAUSE}))
            .await?;
        open = both.part_of("__getitem__", [1]).await?;
        if open.length().await? == 0 {
            break;
        }
        let should: Value = runner.call("_startup_should_abort", ()).await?;
        if is_true(&should) {
            stop_attempts(runner, &all, &open).await?;
            return Ok(None);
        }
    }
    let mut results = Vec::new();
    for app in &all {
        let error = app.task.make("exception", ()).await?;
        results.push(match error {
            Some(error) => Some(error),
            None => app.task.make("result", ()).await?,
        });
    }
    Ok(Some(results))
}

/// Ends the open attempts first, and then disconnects those apps and the ones that are connected already.
async fn stop_attempts<'a>(runner: &Live<'a>, all: &[Attempt<'a>], open: &Live<'a>) -> Step<()> {
    let (mut cut, mut connected) = (Vec::new(), Vec::new());
    for app in all {
        if open.call("__contains__", [&app.task]).await? {
            cut.push(app);
        } else if !app.task.call::<bool>("cancelled", ()).await?
            && app.task.make("exception", ()).await?.is_none()
        {
            let result = app.task.part_of("result", ()).await?;
            if result.value::<Value>(3).await? == "ok" {
                connected.push(app);
            }
        }
    }
    for app in &cut {
        app.task.call::<Value>("cancel", ()).await?;
    }
    let tasks: Vec<_> = cut.iter().map(|app| &app.task).collect();
    runner
        .other("gateway.run_startup:asyncio.gather")
        .make_named("", tasks, json!({"return_exceptions": true}))
        .await?;
    for app in cut.into_iter().chain(connected) {
        let args = (&app.adapter, &app.platform);
        runner
            .call::<Value>("_startup_teardown_adapter", args)
            .await?;
    }
    must_stop(runner).await?;
    Ok(())
}

type Outcome<'a> = Tuple<(
    Live<'a>,
    Live<'a>,
    Live<'a>,
    &'static str,
    Option<HermesError>,
)>;

/// Connects one app. An error is a result, so that it stops no other app.
async fn connect_one<'a>(runner: &Live<'a>) -> Step<Outcome<'a>> {
    let (platform, adapter) = (runner.given("p"), runner.given("adp"));
    let result = |outcome, error| {
        let items = (
            runner.given("p"),
            runner.given("adp"),
            runner.given("p_cfg"),
            outcome,
            error,
        );
        Ok(Tuple { items })
    };
    let stop: Value = runner
        .call(
            "_abort_startup_if_shutdown_requested",
            (&adapter, &platform),
        )
        .await?;
    if is_true(&stop) {
        return result("aborted", None);
    }
    let app: Value = platform.field("value").await?;
    tracing::info!("Connecting to {}...", str_of(&app));
    let state = json!({"platform_state": "connecting", "error_code": null, "error_message": null});
    tell(runner, &app, state).await?;
    let connect = "_connect_initial_adapter_with_timeout";
    let connect = runner.call::<Value>(connect, (&adapter, &platform));
    match except(connect.await)? {
        Ok(done) if is_true(&done) => result("ok", None),
        Ok(_) => result("failed", None),
        Err(error) => result("exception", Some(error)),
    }
}

/// Puts the result of one app into the state of the gateway. Returns whether the app is connected.
async fn settle(runner: &Live<'_>, result: &Live<'_>) -> Step<bool> {
    let (platform, adapter, about) = (
        result.part_of("__getitem__", [0]).await?,
        result.part_of("__getitem__", [1]).await?,
        result.item(2).await?,
    );
    let outcome: String = result.value(3).await?;
    let app: Value = platform.field("value").await?;
    let name = str_of(&app);
    let disconnect = (&adapter, &platform);
    let retryable = runner.given("startup_retryable_errors");
    match outcome.as_str() {
        "aborted" => return Ok(false),
        "exception" => {
            let error: String = match result.item(4).await? {
                Some(error) => runner.function("builtins:str", [error]).await?,
                None => "None".to_owned(),
            };
            tracing::error!("✗ {name} error: {error}");
            // The adapter can have an open connection still. The error can go away, so the app gets a new try.
            runner
                .call::<Value>("_safe_adapter_disconnect", disconnect)
                .await?;
            let failure = (&platform, &adapter, about, error, retryable);
            runner
                .call::<Value>("_startup_queue_transient_failure", failure)
                .await?;
            return Ok(false);
        }
        "ok" => {
            runner
                .call::<Value>("_publish_primary_adapter", (&platform, &adapter))
                .await?;
            // An app can be connected and still not know if messages arrive.
            let is_weak = is_true(&adapter.field("send_path_degraded").await?);
            let state = if is_weak {
                json!({
                    "platform_state": "retrying",
                    "error_code": adapter.field::<Value>("DEGRADED_STATUS_CODE").await?,
                    "error_message": adapter.field::<Value>("DEGRADED_STATUS_MESSAGE").await?,
                })
            } else {
                json!({"platform_state": "connected", "error_code": null, "error_message": null})
            };
            tell(runner, &app, state).await?;
            let how = if is_weak { " (degraded)" } else { "" };
            tracing::info!("✓ {name} connected{how}");
            return Ok(true);
        }
        _ => {}
    }
    tracing::warn!("✗ {name} failed to connect");
    runner
        .call::<Value>("_safe_adapter_disconnect", disconnect)
        .await?;
    if !is_true(&adapter.field("has_fatal_error").await?) {
        let text = "failed to connect";
        let failure = (&platform, &adapter, about, text, retryable);
        runner
            .call::<Value>("_startup_queue_transient_failure", failure)
            .await?;
        return Ok(false);
    }
    // Another gateway has the login of this bot. A new try would make two gateways fight for it.
    let is_taken = "gateway.run_startup:is_foreign_startup_conflict";
    let is_taken = is_true(&runner.function(is_taken, [&adapter]).await?);
    if is_taken {
        runner.set("_startup_ownership_conflict", true).await?;
    }
    let can_retry = is_true(&adapter.field("fatal_error_retryable").await?) && !is_taken;
    let text: Value = adapter.field("fatal_error_message").await?;
    let state = json!({
        "platform_state": if can_retry { "retrying" } else { "fatal" },
        "error_code": adapter.field::<Value>("fatal_error_code").await?, "error_message": text,
    });
    tell(runner, &app, state).await?;
    let errors = if can_retry {
        retryable
    } else {
        runner.given("startup_nonretryable_errors")
    };
    let error = format!("{name}: {}", text_of(runner, &text).await?);
    errors.call::<Value>("append", [error]).await?;
    if can_retry {
        let entry = runner
            .make_named(
                "_startup_retry_entry",
                (&platform, &adapter, about),
                json!({"queued": false}),
            )
            .await?;
        runner.put("_failed_platforms", &platform, entry).await?;
    }
    Ok(false)
}

/// Connects the apps of the other profiles. Returns whether the start must end, and the number of connected apps.
async fn connect_profiles(runner: &Live<'_>, mut count: i64) -> Step<Tuple<(bool, i64)>> {
    let processes = runner.other(PROCESSES);
    processes.call::<Value>("restore_completions", ()).await?;
    let connect = runner.call::<i64>("_start_secondary_profile_adapters", ());
    let connect = except(connect.await);
    let mut is_wrong = false;
    let result = async {
        match connect? {
            Ok(more) => count += more,
            Err(error) if is_a(runner, &error, &["gateway.run:MultiplexConfigError"]).await? => {
                let error = error.text();
                tracing::error!("Gateway multiplexer config error: {error}");
                runner
                    .call::<Value>("_startup_fail_fatal_config", [error])
                    .await?;
                is_wrong = true;
            }
            Err(error) => {
                let text = format!("Secondary-profile adapter startup failed: {}", error.text());
                log(runner, "error", &text, &error).await?;
            }
        }
        Ok(())
    };
    let result: Step<()> = result.await;
    // Only the first try can take a bot from another gateway.
    runner
        .set("_platform_lock_takeover_on_start", false)
        .await?;
    result?;
    if is_wrong {
        return Ok(Tuple {
            items: (true, count),
        });
    }
    let skipped = values(&runner.given("_multiplex_skipped_platforms")).await?;
    let mut served = Vec::new();
    if !skipped.is_empty() {
        let profiles = runner.part_of("_profile_adapters.values", ()).await?;
        for apps in things(&profiles).await? {
            served.extend(values(&apps).await?);
        }
    }
    for app in skipped {
        if !served.contains(&app) {
            let app = word_of(runner, &app).await?;
            tracing::warn!(
                "{app} is enabled but no profile (default or secondary) provided a bot credential for it — the \
                 platform is not being served. Add its token to the profile that should own it, or disable the \
                 platform."
            );
        }
    }
    let lines = runner
        .part_of("_unserved_shared_ingress_warnings", ())
        .await?;
    for line in values(&lines).await? {
        tracing::warn!("{}", str_of(&line));
    }
    Ok(Tuple {
        items: (false, count),
    })
}

/// The errors of the apps that did not connect.
struct Errors {
    /// The apps get a new try.
    for_now: Vec<String>,
    /// Only a person can repair them.
    for_ever: Vec<String>,
}

/// Says in the log which apps do not work. Returns whether the gateway must end.
async fn look_at_errors(
    runner: &Live<'_>,
    connected: i64,
    enabled: i64,
    errors: &Errors,
) -> Step<bool> {
    const PARKED: &str = "_startup_parked_platforms";
    let (count, all) = (errors.for_ever.len(), errors.for_ever.join("; "));
    if connected != 0 {
        if count > 0 {
            runner.set(PARKED, true).await?;
            tracing::error!(
                "{count} configured platform(s) failed to start and are parked (fix the reported error, then `hermes \
                 gateway restart`): {all}. The gateway is DEGRADED — it serves the remaining platform(s) with those \
                 unserved."
            );
        }
        return Ok(false);
    }
    if count > 0 && errors.for_now.is_empty() {
        let has_retry = is_on(runner, "_startup_secondary_retry_queued").await?;
        if is_on(runner, "_startup_ownership_conflict").await? && !has_retry {
            tracing::error!("Gateway hit a non-retryable startup conflict: {all}");
            runner
                .call::<Value>("_startup_fail_fatal_config", [all])
                .await?;
            return Ok(true);
        }
        // Local clients and timed jobs still need the gateway.
        runner.set(PARKED, true).await?;
        let rest = if has_retry {
            "while secondary-profile platforms retry"
        } else {
            "with no messaging platform"
        };
        tracing::error!(
            "{count} configured platform(s) failed to start and are parked (fix the reported error, then `hermes \
             gateway restart`): {all}. The gateway is DEGRADED — it serves local clients and cron {rest}."
        );
        return Ok(false);
    }
    if count > 0 {
        // The end of the gateway would take the new try from the other apps.
        runner.set(PARKED, true).await?;
        tracing::error!(
            "{count} platform(s) fatally misconfigured and parked: {all}. Staying alive so retryable platforms can \
             recover."
        );
    }
    if enabled <= 0 {
        tracing::warn!("No messaging platforms enabled.");
        tracing::info!("Gateway will continue running for cron job execution.");
        return Ok(false);
    }
    if !errors.for_now.is_empty() {
        tracing::warn!(
            "Gateway started with no connected platforms — {} platform(s) queued for retry: {}",
            errors.for_now.len(),
            errors.for_now.join("; ")
        );
        let state = json!({"gateway_state": "degraded", "exit_reason": null});
        runner
            .other(WRITE_STATE)
            .call_named::<Value>("", (), state)
            .await?;
    }
    tracing::warn!(
        "No adapter could be created for any of the {enabled} configured platform(s). Check that required \
         dependencies are installed and credentials are set. Gateway will continue for cron job execution; platforms \
         whose plugin may still register are queued for background retry."
    );
    Ok(false)
}
