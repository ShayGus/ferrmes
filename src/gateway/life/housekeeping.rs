//! The watchers that clean up while the gateway runs. They are the first part of `gateway/run_watchers.py` of Hermes.

use serde_json::Value;

use super::objects::{known_state, things, whole};
use crate::gateway::{
    commands::step::{Step, except, log_error},
    python::{is_true, whole_number},
    rules::{HermesError, Rule, live::Live, macros::flow},
};

const MODULE: &str = "gateway.run_watchers";
const SLEEP: &str = "gateway.run_watchers:asyncio.sleep";
const PAUSE: &str = "gateway.run_watchers:_interruptible_sleep";
const NOW: &str = "gateway.run_watchers:time.time";
const LAST_PRUNE: &str = "_last_session_store_prune_ts";

/// A method of the gateway. The work gets the gateway itself.
macro_rules! method {
    ($name:literal, |$runner:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        flow!(concat!("gateway.run_watchers:", $name), |call $(, $param: $type)*| async {
            let $runner = &Live::argument(call, "self");
            $work.await
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!(PAUSE, |call, seconds: u64| async {
        let runner = Live::argument(call, "runner");
        for _ in 0..seconds {
            if !is_true(&runner.field("_running").await?) {
                break;
            }
            runner.function::<Value>(SLEEP, [1]).await?;
        }
        Ok::<_, HermesError>(())
    }),
    flow!(
        "gateway.run_watchers:drain_pending_cache_releases",
        |call| async {
            let runner = Live::argument(call, "runner");
            let Some(releases) = known_state(&runner, "_pending_cache_releases").await? else {
                return Ok(());
            };
            for release in things(&releases.part_of("values", ()).await?).await? {
                release.call::<Value>("", ()).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "GatewaySessionWatchersMixin._session_housekeeping_watcher",
        |runner, interval: Value| async {
            runner.function::<Value>(SLEEP, [60]).await?;
            while is_true(&runner.field("_running").await?) {
                let work = runner.call::<Value>("_session_housekeeping", ());
                if let Err(error) = except(work.await)? {
                    let error = error.text();
                    tracing::debug!("Session housekeeping error: {error}");
                }
                runner.function::<Value>(PAUSE, (runner, &interval)).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "GatewaySessionWatchersMixin._cache_edge_watcher",
        |runner| async {
            let seconds: f64 = runner
                .other("agent.prompt_cache_lifecycle:CHECK_INTERVAL_SECONDS")
                .field("")
                .await?;
            while is_true(&runner.field("_running").await?) {
                let work = runner.call::<Value>("_compact_idle_sessions_before_cache_expiry", ());
                if let Err(error) = except(work.await)? {
                    let text = "Cache-edge scan failed";
                    log_error(runner, MODULE, "debug", text, &error).await?;
                }
                runner
                    .function::<Value>(PAUSE, (runner, whole(seconds)))
                    .await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "GatewaySessionWatchersMixin._session_housekeeping",
        |runner| async {
            match except(runner.call::<Value>("_sweep_idle_cached_agents", ()).await)? {
                Ok(count) if is_true(&count) => {
                    tracing::info!("Agent cache idle sweep: evicted {count} agent(s)");
                }
                Ok(_) => {}
                Err(error) => tracing::debug!("Idle agent sweep failed: {}", error.text()),
            }
            // Neither the number of the agents nor their age says how much memory their chats need.
            let sweep = runner.call::<Value>("_sweep_agent_cache_under_pressure", ());
            if let Err(error) = except(sweep.await)? {
                let error = error.text();
                tracing::debug!("Agent cache pressure sweep failed: {error}");
            }
            if is_time(runner, LAST_PRUNE, 3600.0).await? {
                if let Err(error) = except(forget_old_chats(runner).await)? {
                    tracing::debug!("SessionStore prune failed: {}", error.text());
                }
                runner.set(LAST_PRUNE, time(runner).await?).await?;
            }
            runner
                .call::<Value>("_warn_expiring_nous_grants", ())
                .await?;
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "GatewaySessionWatchersMixin._warn_expiring_nous_grants",
        |runner| async {
            const LAST: &str = "_last_nous_grant_check_ts";
            let interval: f64 = runner
                .other("gateway.nous_grant_notice:CHECK_INTERVAL_S")
                .field("")
                .await?;
            let last: Option<f64> = runner.known_field(LAST).await?;
            if time(runner).await? - last.unwrap_or_default() < interval {
                return Ok(());
            }
            runner.set(LAST, time(runner).await?).await?;
            let send = "gateway.nous_grant_notice:send_nous_grant_notices";
            if let Err(error) = except(runner.function::<Value>(send, [runner]).await)? {
                let text = "Nous grant expiry notice pass failed";
                log_error(runner, MODULE, "warning", text, &error).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
];

async fn time(runner: &Live<'_>) -> Step<f64> {
    runner.function(NOW, ()).await
}

/// Whether more than these seconds are over since the time in this field.
async fn is_time(runner: &Live<'_>, last: &str, seconds: f64) -> Step<bool> {
    let last: Option<f64> = runner.known_field(last).await?;
    Ok(time(runner).await? - last.unwrap_or_default() > seconds)
}

/// Takes the old chats out of the list of the gateway. Without that, the list only grows.
async fn forget_old_chats(runner: &Live<'_>) -> Step<()> {
    let days: Option<Value> = runner
        .part("config")
        .await?
        .known_field("session_store_max_age_days")
        .await?;
    let days = days.as_ref().and_then(whole_number).unwrap_or_default();
    if days <= 0 {
        return Ok(());
    }
    let count: Value = runner
        .call("async_session_store.prune_old_entries", [days])
        .await?;
    if is_true(&count) {
        tracing::info!("SessionStore prune: dropped {count} stale entries");
    }
    Ok(())
}
