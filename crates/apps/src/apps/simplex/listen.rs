//! The connection to the program that has the account: its start, its end, and a new try after a problem.

use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::{HERE, setup::is_on};
use crate::{
    commands::step::{Step, except, is_a, log_error},
    python::{first_letters, str_of},
    rules::{HermesError, Rule, live::Live, macros::flow, values::is_true},
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.simplex.adapter:SimplexAdapter.connect",
        |call| async { connect(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.simplex.adapter:SimplexAdapter.disconnect",
        |call| async { disconnect(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._ws_listener",
        |call| async { listen(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._health_monitor",
        |call| async { watch(&Live::argument(call, "self")).await }
    ),
    // The app cannot show that somebody writes.
    flow!(
        "plugins.platforms.simplex.adapter:SimplexAdapter.send_typing",
        |_call| async { Ok(()) }
    ),
];

const CONNECT: &str = "websockets:connect";
/// The seconds before a new try. Each next wait is two times as long.
const FIRST_WAIT: f64 = 2.0;
const LONGEST_WAIT: f64 = 60.0;

fn now() -> f64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.unwrap_or_default().as_secs_f64()
}

async fn connect(me: &Live<'_>) -> Step<bool> {
    let address: Value = me.field("ws_url").await?;
    if !is_true(&address) {
        tracing::error!("SimpleX: SIMPLEX_WS_URL is required");
        return Ok(false);
    }
    me.function::<Value>(&format!("{HERE}_warn_name_allowlist_entries"), ())
        .await?;
    // A first connection shows whether the program runs.
    let shown = str_of(&address);
    let probe = async {
        let connect = me.other(CONNECT);
        let scope = connect.open("", [&address], json!({"open_timeout": 10}));
        scope.await?.leave(Ok(())).await
    };
    if let Err(error) = except(probe.await)? {
        let why = error.text();
        tracing::error!("SimpleX: cannot reach daemon at {shown}: {why}");
        return Ok(false);
    }
    me.set("_running", true).await?;
    me.set("_last_ws_activity", now()).await?;
    let start = me.other(&format!("{HERE}asyncio.create_task"));
    for (field, method) in [
        ("_ws_task", "_ws_listener"),
        ("_health_task", "_health_monitor"),
    ] {
        let work = me.later(method, ()).await?;
        me.set(field, start.later("", [work]).await?).await?;
    }
    me.call::<Value>("_mark_connected", ()).await?;
    tracing::info!("SimpleX: connected to {shown}");
    me.call::<Value>("_wire_plugin_handlers", [Value::Null])
        .await?;
    Ok(true)
}

async fn disconnect(me: &Live<'_>) -> Step<()> {
    me.set("_running", false).await?;
    let end = me.other(&format!("{HERE}cancel_task"));
    for field in ["_ws_task", "_health_task"] {
        end.call::<Value>("", [me.given(&format!("self.{field}"))])
            .await?;
    }
    if let Some(line) = me.child("_ws").await? {
        except(line.call::<Value>("close", ()).await)?.ok();
        me.set("_ws", Value::Null).await?;
    }
    for field in [
        "_pending_text_batch_tasks",
        "_pending_responses",
        "_pending_file_timeouts",
    ] {
        let waiting = me.part_of(&format!("{field}.values"), ()).await?;
        let waiting = me.other("builtins:list").part_of("", [waiting]).await?;
        for number in 0..waiting.length().await? {
            if let Some(task) = waiting.item(number).await?
                && !task.call::<bool>("done", ()).await?
            {
                task.call::<Value>("cancel", ()).await?;
            }
        }
    }
    for field in [
        "_pending_text_batch_tasks",
        "_pending_text_batches",
        "_pending_responses",
        "_pending_file_timeouts",
        "_pending_file_transfers",
        "_requested_files",
        "_timed_out_file_ids",
    ] {
        me.call::<Value>(&format!("{field}.clear"), ()).await?;
    }
    me.call::<Value>("_mark_disconnected", ()).await?;
    tracing::info!("SimpleX: disconnected");
    Ok(())
}

/// Keeps the connection until the bot stops.
async fn listen(me: &Live<'_>) -> Step<()> {
    let mut wait = FIRST_WAIT;
    while is_on(me, "_running").await? {
        let done = read(me, &mut wait).await;
        me.set("_ws", Value::Null).await?;
        if let Err(error) = done {
            if error.is_cancel() {
                return Ok(());
            }
            if is_on(me, "_running").await? {
                let closed = "websockets.exceptions:ConnectionClosed";
                let what = if is_a(me, &error, &[closed]).await? {
                    "connection closed"
                } else {
                    "unexpected error"
                };
                let why = error.text();
                tracing::warn!("SimpleX WS: {what}: {why} (reconnecting in {wait:.0}s)");
            }
        }
        if is_on(me, "_running").await? {
            // Two bots that lost the same program do not come back at the same moment.
            let more: f64 = me.function(&format!("{HERE}random.random"), ()).await?;
            let pause = wait.mul_add(0.2 * more, wait);
            me.function::<Value>(&format!("{HERE}asyncio.sleep"), [pause])
                .await?;
            wait = (wait * 2.0).min(LONGEST_WAIT);
        }
    }
    Ok(())
}

/// Opens one connection and reads it until its end.
async fn read(me: &Live<'_>, wait: &mut f64) -> Step<()> {
    let address: Value = me.field("ws_url").await?;
    tracing::debug!("SimpleX WS: connecting to {}", str_of(&address));
    let named = json!({"ping_interval": 20, "ping_timeout": 20, "close_timeout": 10});
    let scope = me.other(CONNECT).open("", [&address], named).await?;
    let work = async {
        let line = scope.object()?;
        me.set("_ws", &line).await?;
        *wait = FIRST_WAIT;
        me.set("_last_ws_activity", now()).await?;
        tracing::info!("SimpleX WS: connected");
        let texts = line.part_of("__aiter__", ()).await?;
        loop {
            let text = match texts.part_of("__anext__", ()).await {
                Err(error) if error.is("builtins:StopAsyncIteration") => return Ok(()),
                text => text?,
            };
            if !is_on(me, "_running").await? {
                return Ok(());
            }
            me.set("_last_ws_activity", now()).await?;
            take(me, &text).await?;
        }
    };
    let done = work.await;
    scope.leave(done).await
}

/// Gives one event to the bot. A problem with it does not end the connection.
async fn take(me: &Live<'_>, text: &Live<'_>) -> Step<()> {
    let work = async {
        // The text comes from outside, so its value stays an object.
        let event = me.other(&format!("{HERE}json.loads"));
        let event = event.part_of("", [text]).await?;
        me.call::<Value>("_handle_event", [event]).await
    };
    let Err(error) = except(work.await)? else {
        return Ok(());
    };
    if is_a(me, &error, &["json:JSONDecodeError"]).await? {
        let text: String = me.function("builtins:str", [text]).await?;
        let start = first_letters(&text, 100);
        tracing::debug!("SimpleX WS: invalid JSON: {start}");
        return Ok(());
    }
    let what = "SimpleX WS: error handling event";
    log_error(me, HERE.trim_end_matches(':'), "error", what, &error).await
}

/// Writes into the log that the program is quiet. That can be normal, so the connection stays.
async fn watch(me: &Live<'_>) -> Step<()> {
    let setting = async |name: &str| me.other(&format!("{HERE}{name}")).field::<f64>("").await;
    while is_on(me, "_running").await? {
        let pause = setting("HEALTH_CHECK_INTERVAL").await?;
        me.function::<Value>(&format!("{HERE}asyncio.sleep"), [pause])
            .await?;
        if !is_on(me, "_running").await? {
            break;
        }
        let quiet = now() - me.field::<f64>("_last_ws_activity").await?;
        if quiet > setting("HEALTH_CHECK_STALE_THRESHOLD").await? {
            tracing::debug!("SimpleX: WS application-idle for {quiet:.0}s");
        }
    }
    Ok::<_, HermesError>(())
}
