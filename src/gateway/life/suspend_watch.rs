//! The watch that sends an idle gateway to sleep. It is the part "scale to zero" of `gateway/run_shutdown.py`.
//!
//! First the relay must know that this gateway sleeps, because then it keeps the messages. Only after its answer the
//! machine may stop. Each step that fails wakes the gateway again.

use serde_json::{Value, json};

use super::objects::{is_on, method as method_of, pairs, things};
use crate::gateway::{
    access::settings::as_float,
    commands::step::{Step, except, log_error},
    python::{is_true, known_repr, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Tuple, to_text},
    },
};

const MODULE: &str = "gateway.run_shutdown";
const NOW: &str = "gateway.run_shutdown:time.time";
const SLEEP: &str = "gateway.run_shutdown:asyncio.sleep";
const RELAY: &str = "gateway.run_shutdown:Platform.RELAY";
const ENABLED: &str = "gateway.scale_to_zero:scale_to_zero_enabled";
const ONLY_RELAY: &str = "gateway.scale_to_zero:messaging_is_relay_only_or_absent";
const NO_TAKE_BACK: &str = "scale-to-zero: status restore failed";
/// Until this time, the gateway does not try to sleep again.
const UNTIL: &str = "_scale_to_zero_cooldown_until";
const REFUSALS: &str = "_scale_to_zero_refusals";
/// The seconds before the next try after a step that failed.
const PAUSE: f64 = 60.0;

/// A method of the gateway. The work gets the gateway itself.
macro_rules! method {
    ($name:literal, |$runner:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        flow!(concat!("gateway.run_shutdown:", $name), |call $(, $param: $type)*| async {
            let $runner = &Live::argument(call, "self");
            $work.await
        })
    };
}
const GOODBYE: &str = "_suspend_after_status_goodbye";

pub(super) const RULES: &[Rule] = &[
    method!(
        "GatewayShutdownMixin._scale_to_zero_idle_timeout_seconds",
        |runner| async {
            let settings: Value = runner
                .call("_gateway_cfg_section", ["scale_to_zero"])
                .await?;
            let minutes = settings.get("idle_timeout_minutes").cloned();
            runner
                .function::<Value>(
                    "gateway.scale_to_zero:parse_idle_timeout_seconds",
                    [minutes],
                )
                .await
        }
    ),
    method!(
        "GatewayShutdownMixin._scale_to_zero_active_messaging_platforms",
        |runner| async {
            match except(apps(runner).await)? {
                Ok(apps) => Ok(json!(apps)),
                Err(error) => {
                    let text =
                        "scale-to-zero: active messaging platforms unreadable — staying awake";
                    log_error(runner, MODULE, "debug", text, &error).await?;
                    Ok::<_, HermesError>(json!(["<unavailable>"]))
                }
            }
        }
    ),
    flow!(
        "gateway.run_shutdown:GatewayShutdownMixin._relay_wake_url_or_none",
        |call| async {
            let url = Live::name(call, "gateway.relay:relay_wake_url");
            Ok::<_, HermesError>(except(url.call::<Value>("", ()).await)?.unwrap_or_default())
        }
    ),
    method!(
        "GatewayShutdownMixin._scale_to_zero_should_arm",
        |runner| async {
            let is_enabled: Value = runner.function(ENABLED, ()).await?;
            let apps: Value = runner
                .call("_scale_to_zero_active_messaging_platforms", ())
                .await?;
            let is_only_relay: Value = runner.function(ONLY_RELAY, [apps]).await?;
            let url: Value = runner.call("_relay_wake_url_or_none", ()).await?;
            let about = json!({"enabled": is_enabled, "relay_only_or_absent": is_only_relay, "wake_url": url});
            runner
                .other("gateway.scale_to_zero:should_arm")
                .call_named::<Value>("", (), about)
                .await
        }
    ),
    method!(
        "GatewayShutdownMixin._log_scale_to_zero_not_armed_reason",
        |runner| async {
            let tell = async {
                if !is_true(&runner.function(ENABLED, ()).await?) {
                    return Ok(());
                }
                let names = names(runner).await?;
                let is_only_relay: Value = runner.function(ONLY_RELAY, [&names]).await?;
                let url: Value = runner.call("_relay_wake_url_or_none", ()).await?;
                let url = if is_true(&url) { "set" } else { "MISSING" };
                let names = if names.is_empty() {
                    "none".to_owned()
                } else {
                    known_repr(&names.into()).unwrap_or_default()
                };
                let is_only_relay = str_of(&is_only_relay);
                tracing::info!(
                    "scale-to-zero: NOT armed despite opt-in — relay_only_or_absent={is_only_relay} (enabled \
                     platforms={names}), wake_url={url}. Need relay-only messaging + a registered wake URL."
                );
                Ok(())
            };
            if let Err(error) = except(tell.await)? {
                let text = "scale-to-zero: not-armed reason logging failed";
                log_error(runner, MODULE, "debug", text, &error).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "GatewayShutdownMixin._scale_to_zero_is_idle",
        |runner| async {
            let is_idle = "gateway.scale_to_zero:gateway_is_idle";
            runner.function::<Value>(is_idle, [runner]).await
        }
    ),
    method!(
        "GatewayShutdownMixin._scale_to_zero_note_real_inbound",
        |runner| async {
            runner.set("_last_inbound_at", time(runner).await?).await?;
            let until: Option<Value> = runner.known_field(UNTIL).await?;
            if until
                .as_ref()
                .and_then(as_float)
                .is_some_and(|until| until > 0.0)
            {
                show_serving(runner).await?;
                runner.set(UNTIL, 0.0).await?;
                runner.set(REFUSALS, 0).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "GatewayShutdownMixin._scale_to_zero_status",
        |runner, state: Value, fail_msg: String| async {
            let write = runner.call::<Value>("_update_runtime_status", [state]);
            if let Err(error) = except(write.await)? {
                log_error(runner, MODULE, "debug", &fail_msg, &error).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "GatewayShutdownMixin._relay_adapter_for_dormancy",
        |runner| async { runner.make("adapters.get", [runner.other(RELAY)]).await }
    ),
    method!(
        "GatewayShutdownMixin._scale_to_zero_watcher",
        |runner, interval: f64| async { watch(runner, interval).await }
    ),
    method!(
        "GatewayShutdownMixin._scale_to_zero_self_suspend",
        |runner| async {
            if let Err(error) = except(suspend(runner).await)? {
                let text = "scale-to-zero: self-suspend failed";
                log_error(runner, MODULE, "debug", text, &error).await?;
                wake(runner).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "gateway.run_shutdown:GatewayShutdownMixin._scale_to_zero_await_freeze_gap",
        |call| async {
            // The usual clock stops while the machine sleeps, so only the time of the day says that this wait is over.
            let sleep = Live::name(call, SLEEP);
            let seconds = async |name: &str| {
                let seconds: f64 = sleep
                    .other(&format!("gateway.scale_to_zero:{name}"))
                    .field("")
                    .await?;
                Ok::<_, HermesError>(seconds)
            };
            let end = time(&sleep).await? + seconds("FLY_FREEZE_GRACE_S").await?;
            while time(&sleep).await? < end {
                let pause = seconds("FLY_FREEZE_GRACE_TICK_S").await?;
                sleep.call::<Value>("", [pause]).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "GatewayShutdownMixin._scale_to_zero_abandon_suspend",
        |runner, wait: f64| async {
            hold(runner, false).await?;
            // A gateway that stops must not look as if it runs.
            if !is_on(runner, "_draining").await? && is_on(runner, "_running").await? {
                show_serving(runner).await?;
            }
            let until: f64 = runner.field(UNTIL).await?;
            runner
                .set(UNTIL, until.max(time(runner).await? + wait))
                .await
        }
    ),
    method!(
        "GatewayShutdownMixin._scale_to_zero_hold_redial",
        |runner, held: Value| async {
            let toggle = async {
                let relay = runner.make("_relay_adapter_for_dormancy", ()).await?;
                let Some(relay) = relay else {
                    return Ok(false);
                };
                let name = if is_true(&held) {
                    "hold_redial"
                } else {
                    "release_redial"
                };
                let Some(toggle) = method_of(&relay, name).await? else {
                    return Ok(false);
                };
                // The relay never raises an error here, so only its answer says that it did it.
                Ok(toggle.call::<Value>("", ()).await? == true)
            };
            match except(toggle.await)? {
                Ok(is_done) => Ok(is_done),
                Err(error) => {
                    let text = "scale-to-zero: redial hold toggle failed";
                    log_error(runner, MODULE, "debug", text, &error).await?;
                    Ok::<_, HermesError>(false)
                }
            }
        }
    ),
];

async fn time(any: &Live<'_>) -> Step<f64> {
    any.function(NOW, ()).await
}

/// Writes the usual status again.
async fn show_serving(runner: &Live<'_>) -> Step<()> {
    let state: Value = runner.call("_serving_state", ()).await?;
    runner
        .call::<Value>("_scale_to_zero_status", (state, NO_TAKE_BACK))
        .await?;
    Ok(())
}

/// Stops or starts the tries of the relay to connect again. Returns whether the relay did it.
async fn hold(runner: &Live<'_>, is_held: bool) -> Step<bool> {
    let is_done: Value = runner.call("_scale_to_zero_hold_redial", [is_held]).await?;
    Ok(is_true(&is_done))
}

/// The machine does not sleep, so the gateway serves again.
async fn wake(runner: &Live<'_>) -> Step<()> {
    runner
        .call::<Value>("_scale_to_zero_abandon_suspend", ())
        .await?;
    Ok(())
}

/// The apps that can bring a message: those in the settings, the connected ones and those that connect again.
async fn apps<'a>(runner: &Live<'a>) -> Step<Vec<Live<'a>>> {
    let silent: Vec<String> = runner
        .function(
            "builtins:list",
            [runner.other("gateway.run_shutdown:PLATFORMS_WITHOUT_MESSAGING_INGRESS")],
        )
        .await?;
    let mut all = Vec::new();
    if let Some(settings) = runner.child("config").await?
        && settings.is_true().await?
    {
        let apps = settings.part_of("platforms.items", ()).await?;
        for pair in things(&apps).await? {
            let is_enabled = match pair.item(1).await? {
                Some(about) => is_on(&about, "enabled").await?,
                None => false,
            };
            if is_enabled {
                all.extend(pair.item(0).await?);
            }
        }
    }
    if let Some(adapters) = runner.child("adapters").await? {
        all.extend(things(&adapters).await?);
    }
    for groups in ["_profile_adapters", "_profile_failed_platforms"] {
        let Some(groups) = runner.child(groups).await? else {
            continue;
        };
        for (_, group) in pairs(&groups).await? {
            if let Some(group) = group {
                all.extend(things(&group).await?);
            }
        }
    }
    let mut active: Vec<(Value, Live<'_>)> = Vec::new();
    for app in all {
        let name: Value = app.field("value").await?;
        let is_silent = name
            .as_str()
            .is_some_and(|name| silent.iter().any(|one| one == name));
        if !is_silent && !active.iter().any(|(known, _)| *known == name) {
            active.push((name, app));
        }
    }
    Ok(active.into_iter().map(|(_, app)| app).collect())
}

/// The names of these apps.
async fn names(runner: &Live<'_>) -> Step<Vec<Value>> {
    let apps = runner
        .part_of("_scale_to_zero_active_messaging_platforms", ())
        .await?;
    let mut names = Vec::new();
    for app in things(&apps).await? {
        names.push(match app.known_field::<Value>("value").await? {
            Some(name) => name,
            None => app.field("").await?,
        });
    }
    Ok(names)
}

async fn watch(runner: &Live<'_>, interval: f64) -> Step<()> {
    let sleep = runner.other(SLEEP);
    sleep.call::<Value>("", [interval.min(30.0)]).await?;
    while is_on(runner, "_running").await? {
        let look = async {
            sleep.call::<Value>("", [interval]).await?;
            if is_on(runner, "_running").await? {
                look(runner, interval).await?;
            }
            Ok(())
        };
        if let Err(error) = except(look.await)? {
            let text = "scale-to-zero watcher iteration error";
            log_error(runner, MODULE, "debug", text, &error).await?;
        }
    }
    Ok(())
}

/// Whether nothing is open and the last try is long ago.
async fn can_sleep(runner: &Live<'_>) -> Step<bool> {
    is_true_of(runner, "_scale_to_zero_is_idle").await
}

async fn is_true_of(runner: &Live<'_>, method: &str) -> Step<bool> {
    Ok(is_true(&runner.call(method, ()).await?))
}

/// Writes a line only the first time, until something changes.
async fn is_first(runner: &Live<'_>, latch: &str) -> Step<bool> {
    if is_on(runner, latch).await? {
        return Ok(false);
    }
    runner.set(latch, true).await?;
    Ok(true)
}

/// One look: is the gateway idle, and can it sleep without losing a message?
async fn look(runner: &Live<'_>, interval: f64) -> Step<()> {
    let until: f64 = runner.field(UNTIL).await?;
    if time(runner).await? < until || !can_sleep(runner).await? {
        return Ok(());
    }
    // An app that connects itself can come after the start. It cannot wake a machine that sleeps.
    let names = names(runner).await?;
    let direct = "_scale_to_zero_direct_platform_logged";
    if !is_true(&runner.function(ONLY_RELAY, [&names]).await?) {
        if is_first(runner, direct).await? {
            let names: Vec<_> = names
                .iter()
                .map(|name| to_text(name).unwrap_or_default())
                .collect();
            let names = names.join(", ");
            tracing::info!(
                "scale-to-zero: idle, but directly connected messaging platform(s) {names} hold a live socket that a \
                 suspended instance cannot wake from — staying awake. Route them through the relay connector or \
                 disable them to allow suspend."
            );
        }
        return Ok(());
    }
    runner.set(direct, false).await?;
    let relay = runner.make("_relay_adapter_for_dormancy", ()).await?;
    let go = match &relay {
        Some(relay) => method_of(relay, "go_dormant").await?,
        None => None,
    };
    let Some(go) = go else {
        return Ok(());
    };
    let can_stop: Value = runner
        .function("gateway.scale_to_zero:suspend_available", ())
        .await?;
    if !is_true(&can_stop) {
        if is_first(runner, "_scale_to_zero_no_suspend_logged").await? {
            tracing::info!(
                "scale-to-zero: idle, but this platform offers no suspend lever (no in-machine API and no brokered \
                 sleep URL); staying connected rather than quiescing"
            );
        }
        return Ok(());
    }
    let limit: Value = runner
        .call("_scale_to_zero_idle_timeout_seconds", ())
        .await?;
    let limit = as_float(&limit).unwrap_or_default();
    tracing::info!(
        "scale-to-zero: gateway idle for >= {limit:.0}s — going dormant (relay buffered, socket closed) then \
         self-suspending"
    );
    let failed = "scale-to-zero: status mark failed";
    runner
        .call::<Value>("_scale_to_zero_status", ("draining", failed))
        .await?;
    // The relay connects again one second after its end, and then it would send messages to a machine that sleeps.
    if !hold(runner, true).await? {
        tracing::warn!(
            "scale-to-zero: could not hold the relay re-dial — staying awake rather than suspending unprotected"
        );
        return wake(runner).await;
    }
    let is_dormant = match except(go.call::<Value>("", ()).await)? {
        Ok(is_dormant) if is_dormant == true => true,
        Ok(_) => {
            tracing::warn!(
                "scale-to-zero: connector did not ack going_idle — staying awake rather than freezing a live \
                 destination"
            );
            false
        }
        Err(error) => {
            let text = "scale-to-zero: go_dormant failed";
            log_error(runner, MODULE, "debug", text, &error).await?;
            false
        }
    };
    // After a wake, the messages that the relay kept need a moment to arrive.
    let until = time(runner).await? + interval.max(PAUSE);
    runner.set(UNTIL, until).await?;
    if !is_dormant {
        return wake(runner).await;
    }
    if !can_sleep(runner).await? {
        tracing::info!("scale-to-zero: inbound arrived during quiesce — skipping suspend");
        return wake(runner).await;
    }
    runner
        .call::<Value>("_scale_to_zero_self_suspend", ())
        .await?;
    Ok(())
}

/// Stops the machine: the machine itself does it, or its owner. Without a yes, the gateway serves again.
async fn suspend(runner: &Live<'_>) -> Step<()> {
    let can_itself: Value = runner
        .function("gateway.scale_to_zero:self_suspend_available", ())
        .await?;
    let (answer, how) = if is_true(&can_itself) {
        let stop = runner.other("gateway.scale_to_zero:suspend_self");
        let answer = runner.make(GOODBYE, [stop]).await?;
        if is_yes(answer.as_ref()).await? {
            // The machine sleeps some seconds after its yes. Until then the relay must not connect.
            runner
                .call::<Value>("_scale_to_zero_await_freeze_gap", ())
                .await?;
            hold(runner, false).await?;
        }
        (answer, "self-suspend")
    } else {
        let url: Option<String> = runner
            .function("gateway.scale_to_zero:brokered_sleep_url", ())
            .await?;
        let Some(url) = url else {
            wake(runner).await?;
            tracing::debug!(
                "scale-to-zero: no suspend lever available — dormant without platform suspend"
            );
            return Ok(());
        };
        let stop = runner.other("gateway.scale_to_zero:request_brokered_suspend");
        (runner.make(GOODBYE, (stop, url)).await?, "brokered suspend")
    };
    let refusals: Option<Value> = runner.known_field(REFUSALS).await?;
    let next: Tuple<(Value, Value)> = runner
        .function(
            "gateway.scale_to_zero:next_suspend_wait",
            (refusals.unwrap_or(0.into()), &answer),
        )
        .await?;
    let (refusals, wait) = next.items;
    runner.set(REFUSALS, refusals).await?;
    if !is_yes(answer.as_ref()).await? {
        runner
            .call::<Value>("_scale_to_zero_abandon_suspend", [wait])
            .await?;
        tracing::warn!(
            "scale-to-zero: {how} not accepted — machine stays awake (fail-awake); will retry on the next idle window"
        );
    }
    Ok(())
}

/// Whether the answer is a yes. A refusal is an object that Python takes for a no.
async fn is_yes(answer: Option<&Live<'_>>) -> Step<bool> {
    match answer {
        Some(answer) => answer.is_true().await,
        None => Ok(false),
    }
}
