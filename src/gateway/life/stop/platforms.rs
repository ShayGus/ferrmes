//! The state of each chat app in the status file, and the pause of an app that does not connect (`/platforms`).

use serde_json::{Value, json};

use super::objects::text_of;
use crate::gateway::{
    commands::step::Step,
    python::is_true,
    rules::{HermesError, Rule, live::Live, macros::flow, values::to_text},
};

/// Stands for "no value given", because `None` is a value here.
const UNSET: &str = "gateway.run_shutdown:_UNSET";

/// A method of the gateway. The work gets the gateway itself.
macro_rules! method {
    ($name:literal, |$runner:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        flow!(concat!("gateway.run_shutdown:", $name), |call $(, $param: $type)*| async {
            let $runner = &Live::argument(call, "self");
            $work.await
        })
    };
}

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    method!(
        "GatewayShutdownMixin._update_platform_runtime_status",
        |runner,
         platform: Value,
         platform_state: Value,
         error_code: Value,
         error_message: Value,
         needs_attention: Value| async {
            let mut state = json!({
                "platform": platform, "platform_state": platform_state, "error_code": error_code,
                "error_message": error_message,
            });
            if !needs_attention.is_null() {
                state["needs_attention"] = needs_attention;
            }
            let since = runner.given("retrying_since");
            if !since.same(&runner.other(UNSET)).await? {
                state["retrying_since"] = json!(since);
            }
            runner
                .other("gateway.run:_write_runtime_status_quiet")
                .call_named::<Value>("", (), state)
                .await?;
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "GatewayShutdownMixin._pause_failed_platform",
        |runner, reason: Value| async {
            let Some((platform, about)) = failed(runner).await? else {
                return Ok(());
            };
            if is_paused(&about).await? {
                return Ok(());
            }
            let reason = if is_true(&reason) {
                reason
            } else {
                "auto-paused after repeated failures".into()
            };
            about.put("", "paused", true).await?;
            about.put("", "pause_reason", &reason).await?;
            // No look at the time can start another try before `/platforms resume`.
            about
                .put("", "next_retry", json!({"$float": "inf"}))
                .await?;
            let state =
                json!({"platform_state": "paused", "error_code": null, "error_message": reason});
            update(runner, &platform, state).await?;
            let count: Value = about.call("get", ("attempts", 0)).await?;
            let (count, reason) = (
                to_text(&count).unwrap_or_default(),
                text_of(runner, &reason).await?,
            );
            tracing::warn!(
                "{platform} paused after {count} consecutive failures ({reason}) — fix the underlying issue then run \
                 `/platforms resume {platform}` to retry, or `hermes gateway restart` to restart the gateway."
            );
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "GatewayShutdownMixin._resume_paused_platform",
        |runner| async {
            let Some((platform, about)) = failed(runner).await? else {
                return Ok(false);
            };
            if !is_paused(&about).await? {
                return Ok(false);
            }
            about.put("", "paused", false).await?;
            about.call::<Value>("pop", ("pause_reason", ())).await?;
            about.put("", "attempts", 0).await?;
            let now: f64 = runner
                .function("gateway.run_shutdown:time.monotonic", ())
                .await?;
            about.put("", "next_retry", now).await?;
            update(runner, &platform, json!({"platform_state": "retrying"})).await?;
            tracing::info!("{platform} resumed — retrying on next watcher tick");
            Ok::<_, HermesError>(true)
        }
    ),
];

/// The app of the call, with what the gateway knows about its failures. `None` is an app without one.
async fn failed<'a>(runner: &Live<'a>) -> Step<Option<(String, Live<'a>)>> {
    let Some(all) = runner.child("_failed_platforms").await? else {
        return Ok(None);
    };
    let platform = runner.given("platform");
    let Some(about) = all.make("get", [&platform]).await? else {
        return Ok(None);
    };
    Ok(Some((platform.field("value").await?, about)))
}

async fn is_paused(about: &Live<'_>) -> Step<bool> {
    Ok(is_true(&about.call("get", ["paused"]).await?))
}

async fn update(runner: &Live<'_>, platform: &str, state: Value) -> Step<()> {
    runner
        .call_named::<Value>("_update_platform_runtime_status", [platform], state)
        .await?;
    Ok(())
}
