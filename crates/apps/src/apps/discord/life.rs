//! The tasks of the bot while it is connected, the check of its connection, and its stop.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    HERE,
    tasks::{inner, is_done, log, start_method, wait, without_cancel},
};
use crate::{
    commands::{
        function,
        step::{Step, except, is_a},
    },
    python::is_true,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Object, Truth},
    },
};

const TELL: &str =
    "plugins.platforms.discord.adapter:DiscordAdapter._handle_bot_task_done.<locals>._notify";
const FORGET: &str = "plugins.platforms.discord.adapter:_consume_background_task_result";

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._handle_bot_task_done",
        |call| {
            let me = Live::argument(&call, "self");
            bot_ended(&me, &me.given("task")).await
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter._handle_bot_task_done.<locals>._notify",
        |call| async {
            let me = Live::argument(call, "self");
            let told = me.call::<IgnoredAny>("_notify_fatal_error", ()).await;
            if let Err(error) = except(told)? {
                let name: String = me.field("name").await?;
                let text = format!(
                    "[{name}] Failed to notify gateway supervisor about Discord task exit: {}",
                    error.text()
                );
                log(&me, "warning", &text, &error).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter._cancel_bot_task",
        |call, timeout: f64| async {
            let me = Live::argument(call, "self");
            let task = me.child("_bot_task").await?;
            me.set("_bot_task", Value::Null).await?;
            let cancel = me.other(&format!("{HERE}cancel_task"));
            let named = json!({"timeout": timeout});
            if !cancel.call_named::<Truth>("", [task], named).await?.0 {
                let name: String = me.field("name").await?;
                tracing::warn!(
                    "[{name}] client.start() task ignored cancel for {timeout:.1}s; detached it"
                );
            }
            Ok(())
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._start_liveness_probe",
        |call| start_check(&Live::argument(&call, "self")).await
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter._liveness_loop",
        |call| async { check_again_and_again(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter._notify_liveness_fatal_error",
        |call| async {
            let me = Live::argument(call, "self");
            if let Err(error) = except(give_up(&me, &me.given("client")).await)? {
                let name: String = me.field("name").await?;
                let text = format!("[{name}] Fatal-error handler raised");
                log(&me, "debug", &text, &error).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter._cancel_liveness_task",
        |call| async { stop_check(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter.cancel_background_tasks",
        |call| async { send_the_last_texts(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter.disconnect",
        |call| async { disconnect(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter._close_client_and_release",
        |call| async { let_go(&Live::argument(call, "self")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:_abort_discord_websocket_transport",
        |call| cut(&Live::argument(&call, "websocket")).await
    ),
];

/// The library ended. The gateway starts the bot again, unless somebody stopped it.
async fn bot_ended(me: &Live<'_>, task: &Live<'_>) -> Step<()> {
    let is_known = async || {
        let Some(own) = me.child("_bot_task").await? else {
            return Ok(true);
        };
        task.same(&own).await
    };
    let is_stopping: Option<Value> = me.known_field("_disconnecting").await?;
    let is_old = is_stopping.as_ref().is_some_and(is_true)
        || !is_known().await?
        || !me.part("_running").await?.is_true().await?;
    let error = task.make("exception", ()).await;
    if is_old {
        // The event loop complains about an error that nobody read.
        return Ok(());
    }
    let error = match error {
        Err(error) if error.class_name() == "CancelledError" => return Ok(()),
        Err(error) => Some(json!(error)),
        Ok(error) => error.map(|error| json!(error)),
    };
    let name: String = me.field("name").await?;
    let text = match &error {
        None => {
            let text = "Discord gateway task exited without an exception".to_owned();
            tracing::error!("[{name}] {text}");
            text
        }
        Some(error) => {
            let base = |name: &str| me.other(&format!("gateway.platforms.base:{name}"));
            let proxy: Value = base("resolve_proxy_url")
                .call("", ["DISCORD_PROXY"])
                .await?;
            let shown: Option<String> = base("describe_proxy_error")
                .call("", (error, proxy))
                .await?;
            match shown.filter(|shown| !shown.is_empty()) {
                // The text of the library can have the password of the proxy.
                Some(shown) => {
                    let text = format!("Discord gateway task exited: {shown}");
                    tracing::error!("[{name}] {text}");
                    text
                }
                None => {
                    let why: String = me.function("builtins:str", [error]).await?;
                    let text = format!("Discord gateway task exited: {why}");
                    log(me, "error", &format!("[{name}] {text}"), error).await?;
                    text
                }
            }
        }
    };
    let named = json!({"retryable": true});
    me.call_named::<IgnoredAny>(
        "_set_fatal_error",
        ("discord_gateway_task_exited", text),
        named,
    )
    .await?;
    let tell = inner(me, TELL, json!({"self": me}), &[]).await?;
    start_method(&tell, "", ()).await.map(drop)
}

async fn start_check(me: &Live<'_>) -> Step<()> {
    for limit in [
        "_liveness_interval_seconds",
        "_liveness_failure_threshold",
        "_heartbeat_ack_max_age_seconds",
        "_max_latency_seconds",
    ] {
        if me.field::<f64>(limit).await? <= 0.0 {
            return Ok(());
        }
    }
    if let Some(task) = me.child("_liveness_task").await?
        && !is_done(&task).await?
    {
        return Ok(());
    }
    let task = start_method(me, "_liveness_loop", ()).await?;
    me.set("_liveness_task", task).await
}

/// Looks at the connection from time to time. After some bad looks the gateway starts the bot again.
async fn check_again_and_again(me: &Live<'_>) -> Step<()> {
    let pause: Value = me.field("_liveness_interval_seconds").await?;
    let most: i64 = me.field("_liveness_failure_threshold").await?;
    let mut bad = 0;
    while me.part("_running").await?.is_true().await? {
        let sleep = me.other(&format!("{HERE}asyncio.sleep"));
        match sleep.call::<IgnoredAny>("", [&pause]).await {
            Err(error) if error.class_name() == "CancelledError" => return Ok(()),
            slept => slept?,
        };
        let name: String = me.field("name").await?;
        let client = me.child("_client").await?;
        let [runs, stops] = [
            me.field::<Value>("_running").await?,
            me.field::<Value>("_disconnecting").await?,
        ];
        let client = match client {
            Some(client) if is_true(&runs) && !is_true(&stops) => client,
            client => {
                let words = [is_true(&runs), client.is_some(), is_true(&stops)]
                    .map(|word| if word { "True" } else { "False" });
                let [runs, client, stops] = words;
                tracing::info!(
                    "[{name}] Discord liveness probe exiting (running={runs}, client={client}, disconnecting={stops})"
                );
                return Ok(());
            }
        };
        let health = async {
            let health = me.part_of("_read_websocket_health", [&client]).await?;
            Step::Ok((
                health.value::<Truth>(0).await?.0,
                health.value::<String>(1).await?,
            ))
        };
        let (is_healthy, reason) =
            except(health.await)?.unwrap_or_else(|_| (false, "health_check_error".to_owned()));
        if is_healthy {
            if bad > 0 {
                tracing::info!(
                    "[{name}] Discord Gateway WebSocket healthy again after {bad} unhealthy sample(s)"
                );
            }
            bad = 0;
            continue;
        }
        bad += 1;
        tracing::warn!("[{name}] Discord Gateway WebSocket unhealthy ({reason}, {bad}/{most})");
        let is_over: bool = me
            .call("_TERMINAL_HEALTH_REASONS.__contains__", [&reason])
            .await?;
        if bad < most && !is_over {
            continue;
        }
        // The end of the client is no fault of its own from here on.
        me.set("_disconnecting", true).await?;
        let what = if is_over {
            "transport closed"
        } else {
            "remained unhealthy"
        };
        tracing::error!(
            "[{name}] Discord Gateway WebSocket {what} ({reason}, {bad}/{most}); forcing reconnect"
        );
        me.call_named::<IgnoredAny>(
            "_set_fatal_error",
            (
                "discord_websocket_health_stale",
                format!("Discord Gateway WebSocket health check failed: {reason}"),
            ),
            json!({"retryable": true}),
        )
        .await?;
        let task = start_method(me, "_notify_liveness_fatal_error", [client]).await?;
        return me.set("_liveness_notification_task", task).await;
    }
    Ok(())
}

/// Closes a client that does not work any more, and tells the gateway. The close itself can wait without an end.
async fn give_up(me: &Live<'_>, client: &Live<'_>) -> Step<()> {
    let socket = client.child("ws").await?;
    let name: String = me.field("name").await?;
    let close = start_method(client, "close", ()).await?;
    let closed = async {
        let named = json!({"timeout": 1.0});
        me.other(&format!("{HERE}asyncio.wait"))
            .make_named("", [[&close]], named)
            .await?;
        if is_done(&close).await? {
            wait(&close).await.map(|()| true)
        } else {
            Ok(false)
        }
    };
    let is_closed = match closed.await {
        Err(error) if error.is_cancel() => return Err(error),
        Err(error) if !is_a(me, &error, &["builtins:TimeoutError"]).await? => {
            let text = format!("[{name}] Error closing unhealthy Discord client");
            log(me, "debug", &text, &error).await?;
            true
        }
        closed => closed.unwrap_or(false),
    };
    if !is_closed {
        tracing::warn!("[{name}] Timed out closing unhealthy Discord client");
        cancel_and_forget(&close).await?;
        // discord.py keeps its own task for the close.
        if let Some(own) = client.child("_closing_task").await?
            && own.is_one_of(&["asyncio:Task"]).await?
        {
            cancel_and_forget(&own).await?;
            client.set("_closing_task", Value::Null).await?;
        }
        let cut = me.other(&format!("{HERE}_abort_discord_websocket_transport"));
        match except(cut.call::<Truth>("", [socket]).await)? {
            Ok(Truth(true)) => {
                tracing::warn!("[{name}] Aborted unresponsive Discord WebSocket transport");
            }
            Ok(Truth(false)) => {}
            Err(error) => {
                let text = format!("[{name}] Error aborting unhealthy Discord WebSocket transport");
                log(me, "debug", &text, &error).await?;
            }
        }
    }
    let this = me.other("asyncio:current_task").later("", ()).await?;
    if let (Some(own), Some(this)) = (me.child("_liveness_notification_task").await?, this)
        && own.same(&this).await?
    {
        me.set("_liveness_notification_task", Value::Null).await?;
    }
    me.call::<IgnoredAny>("_notify_fatal_error", ())
        .await
        .map(drop)
}

async fn cancel_and_forget(task: &Live<'_>) -> Step<()> {
    task.call::<IgnoredAny>("cancel", ()).await?;
    task.call::<IgnoredAny>("add_done_callback", [Object::name(FORGET)])
        .await
        .map(drop)
}

/// Drops the connection without a goodbye. The parts of `aiohttp` have different names in its versions.
async fn cut(socket: &Live<'_>) -> Step<bool> {
    let Some(socket) = socket.child("socket").await? else {
        return Ok(false);
    };
    let mut transport = socket.child("_writer.transport").await?;
    if transport.is_none() {
        let mut connection = socket.child("_conn").await?;
        if connection.is_none() {
            connection = socket.child("_response.connection").await?;
        }
        if let Some(connection) = connection {
            transport = connection.child("protocol.transport").await?;
        }
    }
    let Some(transport) = transport else {
        return Ok(false);
    };
    let Some(abort) = transport.child("abort").await? else {
        return Ok(false);
    };
    if !abort.function("builtins:callable", [&abort]).await? {
        return Ok(false);
    }
    abort.call::<IgnoredAny>("", ()).await?;
    Ok(true)
}

async fn stop_check(me: &Live<'_>) -> Step<()> {
    let this = me.other("asyncio:current_task").later("", ()).await?;
    for field in ["_liveness_task", "_liveness_notification_task"] {
        let Some(task) = me.child(field).await? else {
            continue;
        };
        if let Some(this) = &this
            && task.same(this).await?
        {
            continue;
        }
        if !is_done(&task).await? {
            task.call::<IgnoredAny>("cancel", ()).await?;
        }
        if let Err(error) = except(without_cancel(wait(&task).await))? {
            let name: String = me.field("name").await?;
            let text = format!("[{name}] Liveness task shutdown failed");
            log(me, "debug", &text, &error).await?;
        }
        me.set(field, Value::Null).await?;
    }
    Ok(())
}

/// Texts that still wait for more go to the agent before the stop.
async fn send_the_last_texts(me: &Live<'_>) -> Step<()> {
    let texts = me.part_of("_pending_text_batch_tasks.values", ()).await?;
    let texts = me.other("builtins:list").part_of("", [texts]).await?;
    let count = texts.length().await?;
    if count > 0 {
        let name: String = me.field("name").await?;
        tracing::info!("[{name}] Flushing {count} pending text-batch task(s) before shutdown");
        let mut tasks = Vec::new();
        for number in 0..count {
            tasks.extend(texts.item(number).await?);
        }
        let all = me
            .other("asyncio:gather")
            .later_named("", &tasks, json!({"return_exceptions": true}))
            .await?;
        let limit: f64 = me.call("_text_batch_flush_deadline_seconds", ()).await?;
        let sent = me
            .other(&format!("{HERE}asyncio.wait_for"))
            .call_named::<IgnoredAny>("", [all], json!({"timeout": limit}))
            .await;
        match sent {
            Err(error) if is_a(me, &error, &["builtins:TimeoutError"]).await? => {
                tracing::warn!("[{name}] Text-batch flush timed out; cancelling remaining tasks");
                for task in &tasks {
                    if !is_done(task).await? {
                        task.call::<IgnoredAny>("cancel", ()).await?;
                    }
                }
            }
            sent => drop(sent?),
        }
    }
    for list in ["_pending_text_batch_tasks", "_pending_text_batches"] {
        me.call::<IgnoredAny>(&format!("{list}.clear"), ()).await?;
    }
    let base = "gateway.platforms.base:BasePlatformAdapter.cancel_background_tasks";
    me.function::<IgnoredAny>(base, [me]).await.map(drop)
}

async fn disconnect(me: &Live<'_>) -> Step<()> {
    me.set("_disconnecting", true).await?;
    me.call::<IgnoredAny>("_cancel_liveness_task", ()).await?;
    let servers: Vec<Value> = me
        .function("builtins:list", [me.given("self._voice_clients")])
        .await?;
    for server in servers {
        let left = me
            .call::<IgnoredAny>("leave_voice_channel", [&server])
            .await;
        if let Err(error) = except(left)? {
            let name: String = me.field("name").await?;
            tracing::debug!(
                "[{name}] Error leaving voice channel {server}: {}",
                error.text()
            );
        }
    }
    let stopped = me.call::<IgnoredAny>("_cancel_bot_task", ()).await;
    me.call::<IgnoredAny>("_close_client_and_release", ())
        .await?;
    stopped.map(drop)
}

async fn let_go(me: &Live<'_>) -> Step<()> {
    let name: String = me.field("name").await?;
    if let Some(client) = me.child("_client").await? {
        let closed = client.call::<IgnoredAny>("close", ()).await;
        if let Err(error) = except(closed)? {
            let text = format!("[{name}] Error during disconnect: {}", error.text());
            log(me, "warning", &text, &error).await?;
        }
    }
    let tasks = [
        me.child("_post_connect_task").await?,
        me.child("_missed_message_backfill_task").await?,
    ];
    for task in tasks.into_iter().flatten() {
        if !is_done(&task).await? {
            task.call::<IgnoredAny>("cancel", ()).await?;
            without_cancel(wait(&task).await)?;
        }
    }
    me.set("_running", false).await?;
    me.set("_client", Value::Null).await?;
    me.set("_app_info", Value::Null).await?;
    me.call::<IgnoredAny>("_ready_event.clear", ()).await?;
    for field in [
        "_post_connect_task",
        "_liveness_task",
        "_missed_message_backfill_task",
    ] {
        me.set(field, Value::Null).await?;
    }
    me.call::<IgnoredAny>("_release_platform_lock", ()).await?;
    tracing::info!("[{name}] Disconnected");
    Ok(())
}
