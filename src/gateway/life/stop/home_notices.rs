//! The goodbye in the home channels. Nobody asked for this message, so it stays away when the gateway does not really
//! go: another gateway takes over, or the gateway stops again and again. It is `gateway/run_shutdown_home_notice.py`.

use serde_json::{Value, json};

use super::{
    TARGET,
    notices::home_key,
    objects::{is_on, text_of, things},
};
use crate::gateway::{
    commands::step::{Step, except, is_a, log_error},
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{HermesPath, Items},
    },
};

const MARKER: &str = "gateway.restart_notice:planned_restart_marker_path";
const SEND: &str = "gateway.run_shutdown_home_notice:GatewayHomeShutdownNoticeMixin._notify_home_channels_of_shutdown.<locals>._send_home";
/// What happened to the goodbye. The next start says "Gateway online" only after a goodbye that a chat got.
const SENT: &str = "sent";
const MUTED: &str = "muted";

/// A method of the gateway. The work gets the gateway itself.
macro_rules! method {
    ($name:literal, |$runner:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        flow!(concat!("gateway.run_shutdown_home_notice:", $name), |call $(, $param: $type)*| async {
            let $runner = &Live::argument(call, "self");
            $work.await
        })
    };
}

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_shutdown_home_notice:settle_home_online_notice_debt",
        |call| async { settle(&Live::argument(call, "runner")).await }
    ),
    method!(
        "GatewayHomeShutdownNoticeMixin._home_shutdown_notice_muted_by_loop",
        |runner| async {
            let Items(limits): Items<Value> = runner.call("_restart_loop_guard_config", ()).await?;
            let (Some(most), Some(window), Some(gap)) =
                (limits.first(), limits.get(1), limits.get(2))
            else {
                return Ok(false);
            };
            runner.set("_home_notice_loop_checked", true).await?;
            runner
                .other("gateway.restart_loop_guard:notice_loop_tripped")
                .call_named::<bool>("", (most, window), json!({"max_gap_seconds": gap}))
                .await
        }
    ),
    method!(
        "GatewayHomeShutdownNoticeMixin._home_shutdown_broadcast_skip_reason",
        |runner| async { reason_to_be_quiet(runner).await }
    ),
    method!(
        "GatewayHomeShutdownNoticeMixin._home_got_active_session_notice",
        |runner| async {
            let delivered = runner.given("delivered");
            for home in homes(runner).await? {
                if let Some(key) = home_key(&home).await?
                    && delivered.call("__contains__", [key]).await?
                {
                    return Ok(true);
                }
            }
            Ok::<_, HermesError>(false)
        }
    ),
    method!(
        "GatewayHomeShutdownNoticeMixin._notify_home_channels_of_shutdown",
        |runner, skip_reason: Option<String>| async { tell_homes(runner, skip_reason).await }
    ),
    flow!(SEND, |call| async {
        let runner = Live::argument(call, "self");
        let given = |name: &str| runner.given(name);
        let args = (
            given("adapter"),
            given("chat_id"),
            given("msg"),
            "home channel",
            given("app"),
        );
        let named = json!({"metadata": given("metadata")});
        let is_sent: Value = runner
            .call_named("_send_shutdown_notice", args, named)
            .await?;
        if is_true(&is_sent) {
            given("notified")
                .call::<Value>("add", [given("dedup_key")])
                .await?;
            runner.set("_home_shutdown_notice", SENT).await?;
        }
        Ok::<_, HermesError>(())
    }),
];

/// Each home channel of each profile: the profile, the app and its settings.
async fn homes<'a>(runner: &Live<'a>) -> Step<Vec<Live<'a>>> {
    things(&runner.part_of("_served_home_channel_configs", ()).await?).await
}

/// A chat that got a goodbye gets "Gateway online" from the next start too, and a quiet end gives a quiet start.
async fn settle(runner: &Live<'_>) -> Step<()> {
    let outcome: Option<Value> = runner.known_field("_home_shutdown_notice").await?;
    let outcome = outcome.unwrap_or_default();
    if outcome == MUTED {
        let marker = runner.other(MARKER).part_of("", ()).await?;
        let gone = marker.call_named::<Value>("unlink", (), json!({"missing_ok": true}));
        if let Err(error) = gone.await {
            if !is_a(runner, &error, &["builtins:OSError"]).await? {
                return Err(error);
            }
            let text = "Could not drop the planned-restart marker after a loop-muted stop";
            log_error(
                runner,
                "gateway.run_shutdown_home_notice",
                "debug",
                text,
                &error,
            )
            .await?;
        }
    } else if outcome == SENT && !is_on(runner, "_restart_requested").await? {
        runner
            .function::<Value>("gateway.restart_notice:write_planned_restart_marker", ())
            .await?;
    }
    if outcome == SENT && is_on(runner, "_home_notice_loop_checked").await? {
        // Only a goodbye that a user saw counts for the limit.
        runner
            .function::<Value>("gateway.restart_loop_guard:record_notice_delivered", ())
            .await?;
    }
    runner.set("_home_notice_loop_checked", false).await
}

/// Why the home channels hear nothing. A check that fails is no reason, because a message too many is better than an
/// end that nobody hears about.
async fn reason_to_be_quiet(runner: &Live<'_>) -> Step<Option<&'static str>> {
    if is_on(runner, "_restart_requested").await?
        && runner.child("_restart_command_source").await?.is_some()
    {
        return Ok(Some("in-chat restart"));
    }
    if is_on(runner, "_planned_takeover_shutdown").await? {
        return Ok(Some("planned --replace takeover"));
    }
    let is_quiet =
        runner.function::<Value>("gateway.drain_control:drain_notification_suppressed", ());
    match except(is_quiet.await)? {
        Ok(is_quiet) if is_true(&is_quiet) => {
            return Ok(Some("drain marker (suppress_notification=true)"));
        }
        Ok(_) => {}
        Err(error) => {
            let error = error.text();
            tracing::debug!("drain_notification_suppressed check failed: {error}");
        }
    }
    let is_loop = async {
        let is_loop: Value = runner
            .call("_home_shutdown_notice_muted_by_loop", ())
            .await?;
        if is_true(&is_loop) {
            runner.set("_home_shutdown_notice", MUTED).await?;
        }
        Ok(is_true(&is_loop))
    };
    match except(is_loop.await)? {
        Ok(true) => return Ok(Some("restart loop (gateway.restart_loop_guard)")),
        Ok(false) => {}
        Err(error) => {
            let error = error.text();
            tracing::debug!("Lifecycle notice loop check failed: {error}");
        }
    }
    Ok(None)
}

/// Tells each home channel through the bot of its own profile.
async fn tell_homes(runner: &Live<'_>, skip_reason: Option<String>) -> Step<()> {
    let (notified, text) = (runner.given("notified"), runner.given("msg"));
    let was_told: Value = runner
        .call(
            "_home_got_active_session_notice",
            [runner.given("delivered")],
        )
        .await?;
    if is_true(&was_told) {
        runner.set("_home_shutdown_notice", SENT).await?;
    }
    if let Some(reason) = skip_reason {
        tracing::info!("Home-channel shutdown broadcast suppressed: {reason}");
        return Ok(());
    }
    let others = runner.child("_profile_adapters").await?;
    for home in homes(runner).await? {
        let profile: Value = home.value(0).await?;
        let (platform, settings) = (
            home.part_of("__getitem__", [1]).await?,
            home.part_of("__getitem__", [2]).await?,
        );
        let Some(channel) = settings.child("home_channel").await? else {
            continue;
        };
        let chat: Value = channel.field("chat_id").await?;
        if !is_true(&chat) {
            continue;
        }
        let adapters = match (&others, &profile) {
            (_, Value::Null) => Some(runner.part("adapters").await?),
            (Some(others), profile) => others.make("get", [profile]).await?,
            (None, _) => None,
        };
        let adapter = match adapters {
            Some(adapters) => adapters.make("get", [&platform]).await?,
            None => None,
        };
        let Some(adapter) = adapter else {
            continue;
        };
        let is_allowed: Value = runner
            .call("_notice_allowed", (&platform, "home channel", &settings))
            .await?;
        if !is_true(&is_allowed) {
            continue;
        }
        let app: Value = platform.field("value").await?;
        let thread: Value = channel.field("thread_id").await?;
        let key: Value = runner
            .other(TARGET)
            .call_named("", (&app, &chat, &thread), json!({"profile": profile}))
            .await?;
        if notified.call("__contains__", [&key]).await? {
            continue;
        }
        let about = runner.make_named(
            "_thread_metadata_for_target",
            (&platform, &chat, &thread),
            json!({"adapter": adapter}),
        );
        let chat_text = text_of(runner, &chat).await?;
        let about = match except(about.await)? {
            Ok(about) => about,
            Err(error) => {
                // One bad home channel must not stop the end of the gateway.
                let (app, error) = (text_of(runner, &app).await?, error.text());
                tracing::debug!(
                    "Failed to send shutdown notification to home channel {app}:{chat_text}: {error}"
                );
                continue;
            }
        };
        let known = json!({
            "self": runner, "msg": text, "notified": notified, "adapter": adapter, "chat_id": chat_text, "app": app,
            "metadata": about, "dedup_key": key,
        });
        let send = runner.callback(SEND, known, &[]).await?;
        let present = runner.other("gateway.warning_notifications:present_notification");
        let present = present.call_named::<Value>("", [send], json!({"platform": platform}));
        // The settings of the profile say if its chats want such messages.
        match home_of(runner, &profile).await? {
            Some(home) => {
                let scope = runner.other("gateway.run:_async_profile_runtime_scope");
                scope.within("", [home], present).await?
            }
            None => present.await?,
        };
    }
    Ok(())
}

async fn home_of(runner: &Live<'_>, profile: &Value) -> Step<Option<HermesPath>> {
    if !is_true(profile) {
        return Ok(None);
    }
    match runner.child("_served_profile_homes").await? {
        Some(homes) => homes.call("get", [profile]).await,
        None => Ok(None),
    }
}
