//! The connection to `signal-cli`, a program that has the account of the bot. It sends each event as a line over HTTP,
//! and a second task looks whether the connection still lives.

use serde_json::{Value, json};

use crate::gateway::{
    apps::kit::quote,
    commands::step::{Step, except, is_a, log_error},
    python::{NoValue, first_letters, parse, strip},
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Truth, is_true},
    },
};

/// A function of the chat app.
macro_rules! app {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        flow!(
            concat!("plugins.platforms.signal.adapter:SignalAdapter.", $name),
            |call $(, $param: $type)*| async move {
                let $bot = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    app!("connect", |bot| connect(bot)),
    app!("_close_client", |bot| async {
        if let Some(client) = bot.child("client").await?
            && client.is_true().await?
        {
            client.call::<Value>("aclose", ()).await?;
            bot.set("client", Value::Null).await?;
        }
        Ok(())
    }),
    app!("disconnect", |bot| async {
        bot.set("_running", false).await?;
        let cancel = bot.other("plugins.platforms.signal.adapter:cancel_task");
        for field in ["_sse_task", "_health_monitor_task"] {
            let task = bot.later("__getattribute__", [field]).await?;
            cancel.call::<Value>("", [task]).await?;
        }
        let typing = bot.part("_typing_tasks").await?;
        for task in typing.part_of("values", ()).await?.items().await? {
            task.call::<Value>("cancel", ()).await?;
        }
        typing.call::<Value>("clear", ()).await?;
        bot.call::<Value>("_close_client", ()).await?;
        bot.call::<Value>("_release_platform_lock", ()).await?;
        tracing::info!("Signal: disconnected");
        Ok(())
    }),
    app!("_handle_sse_line", |bot, line: String| read(bot, &line)),
    app!("_sse_listener", |bot| async {
        let (server, account): (String, String) =
            (bot.field("http_url").await?, bot.field("account").await?);
        let account = quote(&account);
        let url = format!("{server}/api/v1/events?account={account}");
        let mut wait = FIRST_WAIT;
        while is_running(bot).await? {
            let heard = listen(bot, &url, &mut wait).await;
            if !after(bot, heard, wait).await? {
                break;
            }
            if is_running(bot).await? {
                // All bots of a server that comes back must not come at the same moment.
                let chance: f64 = bot.function(CHANCE, ()).await?;
                bot.function::<Value>(SLEEP, [wait + wait * 0.2 * chance])
                    .await?;
                wait = (wait * 2.0).min(LONGEST_WAIT);
            }
        }
        bot.set("_sse_response", Value::Null).await
    }),
    app!("_health_monitor", |bot| async {
        while is_running(bot).await? {
            let pause: Value = bot.other(PAUSE).field("").await?;
            bot.function::<Value>(SLEEP, [pause]).await?;
            if !is_running(bot).await? {
                break;
            }
            look(bot).await?;
        }
        Ok(())
    }),
    app!("_force_reconnect", |bot| async {
        let Some(answer) = bot.child("_sse_response").await? else {
            return Ok(());
        };
        if !answer.is_true().await? || answer.field::<Truth>("is_stream_consumed").await?.0 {
            return Ok(());
        }
        let close = async {
            let work = answer.later("aclose", ()).await?;
            let Some(task) = bot.other(CREATE_TASK).later("", [work]).await? else {
                return Ok(());
            };
            let tasks = bot.part("_background_tasks").await?;
            tasks.call::<Value>("add", [&task]).await?;
            let forget = bot.field::<Value>("_background_tasks.discard").await?;
            task.call("add_done_callback", [forget]).await
        };
        except(close.await)?.ok();
        bot.set("_sse_response", Value::Null).await
    }),
];

const CREATE_TASK: &str = "plugins.platforms.signal.adapter:asyncio.create_task";
const SLEEP: &str = "plugins.platforms.signal.adapter:asyncio.sleep";
const CHANCE: &str = "plugins.platforms.signal.adapter:random.random";
const PAUSE: &str = "plugins.platforms.signal.adapter:HEALTH_CHECK_INTERVAL";
/// The seconds before a new connection. Each try without an answer doubles them.
const FIRST_WAIT: f64 = 2.0;
const LONGEST_WAIT: f64 = 60.0;
/// After so many quiet seconds the bot asks the server whether it still lives.
const QUIET: &str = "plugins.platforms.signal.adapter:HEALTH_CHECK_STALE_THRESHOLD";
const LAST: &str = "_last_sse_activity";
async fn is_running(bot: &Live<'_>) -> Step<bool> {
    Ok(bot.field::<Truth>("_running").await?.0)
}

async fn now(bot: &Live<'_>) -> Step<f64> {
    let time = "plugins.platforms.signal.adapter:time.time";
    bot.function(time, ()).await
}

async fn heard_now(bot: &Live<'_>) -> Step<()> {
    bot.set(LAST, now(bot).await?).await
}

async fn connect(bot: &Live<'_>) -> Step<bool> {
    let (server, account): (Value, Value) =
        (bot.field("http_url").await?, bot.field("account").await?);
    if !is_true(&server) || !is_true(&account) {
        tracing::error!("Signal: SIGNAL_HTTP_URL and SIGNAL_ACCOUNT are required");
        return Ok(false);
    }
    let lock = ("signal-phone", &account, "Signal account");
    let lock = bot.call::<Truth>("_acquire_platform_lock", lock).await;
    let has_lock = match except(lock)? {
        Ok(Truth(false)) => return Ok(false),
        Ok(_) => true,
        Err(error) => {
            tracing::warn!(
                "Signal: Could not acquire phone lock (non-fatal): {}",
                error.text()
            );
            false
        }
    };
    let limits = "gateway.platforms._http_client_limits:platform_httpx_limits";
    let limits = bot.made_by(limits, ()).await?;
    let client = bot
        .other("plugins.platforms.signal.adapter:httpx.AsyncClient")
        .make_named("", (), json!({"timeout": 30.0, "limits": limits}))
        .await?;
    bot.set("client", client).await?;
    let is_open = start(bot).await;
    if !is_running(bot).await? {
        bot.call::<Value>("_close_client", ()).await?;
        if has_lock {
            bot.call::<Value>("_release_platform_lock", ()).await?;
        }
    }
    is_open
}

/// What the server says about itself: the number of its answer.
async fn health(bot: &Live<'_>) -> Step<i64> {
    let url = format!("{}/api/v1/check", bot.field::<String>("http_url").await?);
    let answer = bot
        .part_of_named("client.get", [url], json!({"timeout": 10.0}))
        .await?;
    answer.field("status_code").await
}

async fn start(bot: &Live<'_>) -> Step<bool> {
    let server: String = bot.field("http_url").await?;
    match except(health(bot).await)? {
        Err(error) => {
            tracing::error!(
                "Signal: cannot reach signal-cli at {server}: {}",
                error.text()
            );
            return Ok(false);
        }
        Ok(200) => {}
        Ok(status) => {
            tracing::error!("Signal: health check failed (status {status})");
            return Ok(false);
        }
    }
    bot.set("_running", true).await?;
    heard_now(bot).await?;
    for (field, work) in [
        ("_sse_task", "_sse_listener"),
        ("_health_monitor_task", "_health_monitor"),
    ] {
        let work = bot.later(work, ()).await?;
        let task = bot.other(CREATE_TASK).later("", [work]).await?;
        bot.set(field, task).await?;
    }
    tracing::info!("Signal: connected to {server}");
    bot.call::<Value>("_wire_plugin_handlers", [Value::Null])
        .await?;
    Ok(true)
}

/// Reads one line of the server. A line that begins with `:` only says that the server is there.
async fn read(bot: &Live<'_>, line: &str) -> Step<()> {
    if line.starts_with(':') {
        return heard_now(bot).await;
    }
    let data = line.strip_prefix("data:").map(strip);
    let Some(data) = data.filter(|data| !data.is_empty()) else {
        return Ok(());
    };
    heard_now(bot).await?;
    let event = match parse(data) {
        Ok(event) => event,
        Err(NoValue::Broken) => {
            tracing::debug!("Signal SSE: invalid JSON: {}", first_letters(data, 100));
            return Ok(());
        }
        // For example half of an emoji.
        Err(NoValue::OnlyPython) => json!(bot.other("json:loads").part_of("", [data]).await?),
    };
    let done = bot.call::<Value>("_handle_envelope", [event]).await;
    if let Err(error) = except(done)? {
        let text = "Signal SSE: error handling event";
        log_error(
            bot,
            "plugins.platforms.signal.adapter",
            "error",
            text,
            &error,
        )
        .await?;
    }
    Ok(())
}

/// Opens the connection and reads it until its end.
async fn listen(bot: &Live<'_>, url: &str, wait: &mut f64) -> Step<()> {
    tracing::debug!("Signal SSE: connecting to {url}");
    let named = json!({"headers": {"Accept": "text/event-stream"}, "timeout": null});
    let client = bot.part("client").await?;
    let scope = client.open("stream", ("GET", url), named).await?;
    let lines = async {
        let answer = scope.object()?;
        bot.set("_sse_response", &answer).await?;
        *wait = FIRST_WAIT;
        heard_now(bot).await?;
        tracing::info!("Signal SSE: connected");
        let texts = answer.part_of("aiter_text", ()).await?;
        let texts = texts.part_of("__aiter__", ()).await?;
        let mut open = String::new();
        loop {
            let text = match texts.call::<String>("__anext__", ()).await {
                Err(error) if error.is("builtins:StopAsyncIteration") => return Ok(()),
                text => text?,
            };
            if !is_running(bot).await? {
                return Ok(());
            }
            open += &text;
            while let Some((line, rest)) = open.split_once('\n') {
                let line = strip(line).to_owned();
                open = rest.to_owned();
                if !line.is_empty() {
                    bot.call::<Value>("_handle_sse_line", [line]).await?;
                }
            }
        }
    };
    let done = lines.await;
    scope.leave(done).await
}

/// Tells the log why the connection ended. `false` means that the task must end too.
async fn after(bot: &Live<'_>, heard: Step<()>, wait: f64) -> Step<bool> {
    let error = match heard {
        Ok(()) => return Ok(true),
        Err(error) if error.class_name() == "CancelledError" => return Ok(false),
        Err(error) if error.is_cancel() => return Err(error),
        Err(error) => error,
    };
    if is_running(bot).await? {
        let class = "plugins.platforms.signal.adapter:httpx.HTTPError";
        let is_http = is_a(bot, &error, &[class]).await?;
        let kind = if is_http { "HTTP error" } else { "error" };
        tracing::warn!(
            "Signal SSE: {kind}: {} (reconnecting in {wait:.0}s)",
            error.text()
        );
    }
    Ok(true)
}

/// Asks the server whether it lives when nothing came for a long time, and closes a dead connection.
async fn look(bot: &Live<'_>) -> Step<()> {
    let quiet = now(bot).await? - bot.field::<f64>(LAST).await?;
    let most: f64 = bot.other(QUIET).field("").await?;
    if quiet <= most {
        return Ok(());
    }
    tracing::warn!("Signal: SSE idle for {quiet:.0}s, checking daemon health");
    match except(health(bot).await)? {
        Ok(200) => {
            heard_now(bot).await?;
            tracing::debug!("Signal: daemon healthy, SSE idle");
            return Ok(());
        }
        Ok(status) => {
            tracing::warn!("Signal: health check failed ({status}), forcing reconnect");
        }
        Err(error) => {
            let error = error.text();
            tracing::warn!("Signal: health check error: {error}, forcing reconnect");
        }
    }
    bot.call("_force_reconnect", ()).await
}
