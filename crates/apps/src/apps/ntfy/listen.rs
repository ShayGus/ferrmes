//! The stream of new messages: its start, its end, and a new try after a problem.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{HERE, name_of};
use crate::{
    commands::step::{Step, except, is_a},
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Truth, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.ntfy.adapter:NtfyAdapter.connect",
        |call| async { connect(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.ntfy.adapter:NtfyAdapter._run_stream",
        |call| async {
            match listen(&Live::argument(call, "self")).await {
                // The end of the bot ends this task without an error.
                Err(error) if error.is_cancel() => Ok(()),
                done => done,
            }
        }
    ),
    flow!(
        "plugins.platforms.ntfy.adapter:NtfyAdapter._consume_stream",
        |call| async { read(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.ntfy.adapter:NtfyAdapter.disconnect",
        |call| async { disconnect(&Live::argument(call, "self")).await }
    ),
];

/// The seconds before a new try. The last one stays.
const WAITS: [u32; 5] = [2, 5, 10, 30, 60];
/// After this time the connection was good, and the next problem starts with the first wait again.
const GOOD: Duration = Duration::from_mins(1);

async fn is_running(me: &Live<'_>) -> Step<bool> {
    Ok(me.field::<Truth>("_running").await?.0)
}

async fn connect(me: &Live<'_>) -> Step<bool> {
    let topic: Value = me.field("_topic").await?;
    let name = name_of(me).await?;
    if !is_true(&topic) {
        tracing::warn!("[{name}] NTFY_TOPIC not configured");
        return Ok(false);
    }
    let work = async {
        let client = me.other(&format!("{HERE}httpx.AsyncClient"));
        let client = client.part_of_named("", (), json!({"timeout": null}));
        me.set("_http_client", client.await?).await?;
        let work = me.later("_run_stream", ()).await?;
        let start = me.other(&format!("{HERE}asyncio.create_task"));
        me.set("_stream_task", start.later("", [work]).await?)
            .await?;
        me.call::<Value>("_mark_connected", ()).await?;
        let server: Value = me.field("_server").await?;
        let (server, topic) = (str_of(&server), str_of(&topic));
        tracing::info!("[{name}] Connected — subscribing to {server}/{topic}");
        me.call::<Value>("_wire_plugin_handlers", [Value::Null])
            .await
    };
    if let Err(error) = except(work.await)? {
        tracing::error!("[{name}] Failed to connect: {}", error.text());
        return Ok(false);
    }
    Ok(true)
}

/// Keeps the stream open until the bot stops.
async fn listen(me: &Live<'_>) -> Step<()> {
    let (server, topic): (Value, Value) = (me.field("_server").await?, me.field("_topic").await?);
    let url = format!("{}/{}/json", str_of(&server), str_of(&topic));
    let headers = me.part_of("_auth_headers", ()).await?;
    let name = name_of(me).await?;
    let mut waits = WAITS.iter();
    while is_running(me).await? {
        tracing::debug!("[{name}] Opening stream to {url}");
        let start = Instant::now();
        let done = me.call::<Value>("_consume_stream", (&url, &headers)).await;
        if let Err(error) = except(done)? {
            let last = format!("{HERE}_FatalStreamError");
            if is_a(me, &error, &[&last]).await? {
                return me.set("_running", false).await;
            }
            if !is_running(me).await? {
                return Ok(());
            }
            tracing::warn!("[{name}] Stream error: {}", error.text());
        }
        if !is_running(me).await? {
            return Ok(());
        }
        if start.elapsed() >= GOOD {
            waits = WAITS.iter();
        }
        let wait = waits.next().unwrap_or(&WAITS[WAITS.len() - 1]);
        tracing::info!("[{name}] Reconnecting in {wait}s...");
        me.function::<Value>(&format!("{HERE}asyncio.sleep"), [wait])
            .await?;
    }
    Ok(())
}

/// Reads one stream until its end.
async fn read(me: &Live<'_>) -> Step<()> {
    let limits = json!({"connect": 15.0, "read": 90, "write": 15.0, "pool": 15.0});
    let limits = me
        .other(&format!("{HERE}httpx.Timeout"))
        .part_of_named("", (), limits)
        .await?;
    // The server sends a sign of life, so the connection stays open.
    let named = json!({
        "headers": me.given("headers"), "params": {"poll": "false"}, "timeout": limits,
    });
    let client = me.part("_http_client").await?;
    let scope = client
        .open("stream", ("GET", me.given("url")), named)
        .await?;
    let work = async {
        let answer = scope.object()?;
        let status = answer.part("status_code").await?;
        me.call::<Value>("_fatal_status", [status]).await?;
        answer.make("raise_for_status", ()).await?;
        let lines = answer.part_of("aiter_lines", ()).await?;
        let lines = lines.part_of("__aiter__", ()).await?;
        loop {
            let line = match lines.call::<String>("__anext__", ()).await {
                Err(error) if error.is("builtins:StopAsyncIteration") => return Ok(()),
                line => line?,
            };
            if !is_running(me).await? {
                return Ok(());
            }
            let line = strip(&line);
            if line.is_empty() {
                continue;
            }
            // The text comes from outside, so its value stays an object.
            let event = me.other(&format!("{HERE}json.loads"));
            let event = match except(event.part_of("", [line]).await)? {
                Err(error) if is_a(me, &error, &["json:JSONDecodeError"]).await? => continue,
                event => event?,
            };
            if event.call::<Value>("get", ["event"]).await? == "message" {
                me.call::<Value>("_on_message", [event]).await?;
            }
        }
    };
    let done = work.await;
    scope.leave(done).await
}

async fn disconnect(me: &Live<'_>) -> Step<()> {
    me.set("_running", false).await?;
    me.call::<Value>("_mark_disconnected", ()).await?;
    if let Some(task) = me.child("_stream_task").await?
        && task.is_true().await?
    {
        task.call::<Value>("cancel", ()).await?;
        let end = me.function::<Value>("asyncio:wait_for", (task, Value::Null));
        match end.await {
            Err(error) if !error.is_cancel() => return Err(error),
            _ => me.set("_stream_task", Value::Null).await?,
        }
    }
    if let Some(client) = me.child("_http_client").await?
        && client.is_true().await?
    {
        client.call::<Value>("aclose", ()).await?;
        me.set("_http_client", Value::Null).await?;
    }
    me.call::<Value>("_dedup.clear", ()).await?;
    tracing::info!("[{}] Disconnected", name_of(me).await?);
    Ok(())
}
