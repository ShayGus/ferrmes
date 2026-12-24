//! The connection of the bot: its start, its end, and the tasks that watch it.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    HERE,
    program::{forget, no_program, sleep},
    record::own,
};
use crate::{
    commands::step::{Step, except, lock, log_error},
    python::{is_true, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Plain, Truth},
    },
};

/// A method of the chat app.
macro_rules! app {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.photon.adapter:PhotonAdapter.", $name),
            |call $(, $param: $type)*| async move {
                let $bot = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

const MODULE: &str = "plugins.platforms.photon.adapter";

pub(super) const RULES: &[Rule] = &[
    // Each line ends with this one letter, and other line ends stay in the text.
    flow!(
        "plugins.platforms.photon.adapter:_aiter_ndjson_lines",
        |call| async {
            let chunks = Live::argument(call, "response")
                .part_of("aiter_text", ())
                .await?;
            let mut rest = String::new();
            loop {
                let chunk = match chunks.call::<String>("__anext__", ()).await {
                    Err(error) if error.is("builtins:StopAsyncIteration") => break,
                    chunk => chunk?,
                };
                rest.push_str(&chunk);
                while let Some((line, more)) = rest.split_once('\n') {
                    let (line, more) = (line.to_owned(), more.to_owned());
                    rest = more;
                    call.give::<IgnoredAny>(line).await?;
                }
            }
            if !rest.is_empty() {
                call.give::<IgnoredAny>(rest).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "plugins.platforms.photon.adapter:_is_timeout_error",
        |call| async {
            let error = Live::argument(call, "exc");
            let mut classes = vec!["builtins:TimeoutError"];
            if own(&error, "HTTPX_AVAILABLE").is_true().await? {
                classes.push("httpx:TimeoutException");
            }
            if error.is_one_of(&classes).await? {
                return Ok(true);
            }
            let class: String = error.field("__class__.__name__").await?;
            Ok(class.to_lowercase().contains("timeout"))
        }
    ),
    plain!(
        "plugins.platforms.photon.adapter:PhotonAdapter._sidecar_url",
        &["self._sidecar_bind", "self._sidecar_port"],
        |call, path: String| {
            let read = |name| call.need::<Value>(name).map(|value| str_of(&value));
            let (host, port) = (read("self._sidecar_bind")?, read("self._sidecar_port")?);
            format!("http://{host}:{port}{path}")
        }
    ),
    app!("_sidecar_headers", |bot| async {
        Ok(json!({"X-Hermes-Sidecar-Token": bot.part("_sidecar_token").await?}))
    }),
    app!("connect", |bot| async { connect(bot).await }),
    app!("disconnect", |bot| async { disconnect(bot).await }),
    // The gateway answers with `disconnect`, and that cancels the task that saw the problem. So this is a new task.
    app!("_dispatch_fatal_notification", |bot| async {
        let work = bot.later("_notify_fatal_error_logged", ()).await?;
        let task = own(bot, "asyncio.create_task").later("", [work]).await?;
        drop(task);
        Ok(())
    }),
    app!("_notify_fatal_error_logged", |bot| async {
        let tell = bot.call::<IgnoredAny>("_notify_fatal_error", ()).await;
        if let Err(error) = except(tell)? {
            tracing::warn!("[photon] fatal-error notification failed: {}", error.text());
        }
        Ok(())
    }),
    app!("_inbound_loop", |bot| async { read(bot).await }),
    app!("_monitor_sidecar_health", |bot| async {
        look_after(bot).await
    }),
    app!("_note_upstream_activity", |bot| async { alive(bot).await }),
    app!("_probe_once", |bot| async { probe(bot).await }),
    app!("_respawn_sidecar", |bot, reason: Value| async {
        start_again(bot, &str_of(&reason)).await
    }),
    app!("_presence_watchdog", |bot| async { watch(bot).await }),
    app!("_stop_watchdog", |bot| async {
        bot.set("_watchdog_running", false).await?;
        end_task(bot, "_watchdog_task").await
    }),
    app!("_sidecar_call", |bot, path: Value| async {
        call(bot, &path).await
    }),
];

async fn now(bot: &Live<'_>) -> Step<f64> {
    own(bot, "time.monotonic").call("", ()).await
}

async fn is_set(bot: &Live<'_>, name: &str) -> Step<bool> {
    Ok(bot.field::<Truth>(name).await?.0)
}

async fn refuse(bot: &Live<'_>, code: &str, why: &str, can_help: bool) -> Step<()> {
    let named = json!({"retryable": can_help});
    bot.call_named("_set_fatal_error", (code, why), named).await
}

async fn start_task(bot: &Live<'_>, events: &Live<'_>, field: &str, work: &str) -> Step<()> {
    let work = bot.later(work, ()).await?;
    let task = events.later("create_task", [work]).await?;
    bot.set(field, task).await
}

async fn connect(bot: &Live<'_>) -> Step<bool> {
    if !own(bot, "HTTPX_AVAILABLE").is_true().await? {
        refuse(bot, "MISSING_DEP", "httpx not installed", false).await?;
        return Ok(false);
    }
    if !is_set(bot, "_project_id").await? || !is_set(bot, "_project_secret").await? {
        let why =
            "PHOTON_PROJECT_ID and PHOTON_PROJECT_SECRET are required. Run: hermes photon setup";
        refuse(bot, "MISSING_CREDENTIALS", why, false).await?;
        return Ok(false);
    }
    let named = json!({"timeout": 30.0, "trust_env": false});
    let client = own(bot, "httpx.AsyncClient")
        .part_of_named("", (), named)
        .await?;
    bot.set("_http_client", &client).await?;
    let has_program = is_set(bot, "_autostart_sidecar").await?;
    if has_program {
        // Both directions go through this program.
        let start = bot.call::<IgnoredAny>("_start_sidecar", ()).await;
        if let Err(error) = except(start)? {
            no_program(bot, &error).await?;
            forget(bot).await?;
            client.call::<IgnoredAny>("aclose", ()).await?;
            bot.set("_http_client", ()).await?;
            return Ok(false);
        }
    } else {
        tracing::warn!("[photon] sidecar autostart disabled — inbound + outbound will fail");
    }
    let events = own(bot, "asyncio.get_event_loop").part_of("", ()).await?;
    bot.set("_inbound_running", true).await?;
    start_task(bot, &events, "_inbound_task", "_inbound_loop").await?;
    let field = "_sidecar_health_task";
    start_task(bot, &events, field, "_monitor_sidecar_health").await?;
    bot.set("_last_upstream_activity", now(bot).await?).await?;
    if has_program && is_set(bot, "_probe_enabled").await? {
        let lock = own(bot, "asyncio.Lock").part_of("", ()).await?;
        bot.set("_respawn_lock", lock).await?;
        bot.set("_watchdog_running", true).await?;
        start_task(bot, &events, "_watchdog_task", "_presence_watchdog").await?;
    }
    bot.call::<IgnoredAny>("_mark_connected", ()).await?;
    let host: String = bot.field("_sidecar_bind").await?;
    let port: Value = bot.field("_sidecar_port").await?;
    tracing::info!("[photon] connected — sidecar on {host}:{port}, streaming inbound over gRPC");
    bot.call::<IgnoredAny>("_wire_plugin_handlers", [Value::Null])
        .await?;
    Ok(true)
}

/// Ends a task of the bot, and forgets it first.
async fn end_task(bot: &Live<'_>, field: &str) -> Step<()> {
    let task = bot.child(field).await?;
    bot.set(field, ()).await?;
    let end = own(bot, "cancel_task");
    end.call::<IgnoredAny>("", [task]).await.map(drop)
}

async fn disconnect(bot: &Live<'_>) -> Step<()> {
    bot.set("_inbound_running", false).await?;
    // This one comes first, because it could start the helper program again.
    bot.call::<IgnoredAny>("_stop_watchdog", ()).await?;
    end_task(bot, "_sidecar_health_task").await?;
    end_task(bot, "_inbound_task").await?;
    let waiting = bot.part_of("_pending_fffc.values", ()).await?;
    let waiting = bot.other("builtins:list").part_of("", [waiting]).await?;
    for pair in waiting.items().await? {
        if let Some(task) = pair.item(1).await?
            && !task.call::<Truth>("done", ()).await?.0
        {
            task.call::<IgnoredAny>("cancel", ()).await?;
        }
    }
    bot.call::<IgnoredAny>("_pending_fffc.clear", ()).await?;
    bot.call::<IgnoredAny>("_stop_sidecar", ()).await?;
    if let Some(client) = bot.child("_http_client").await? {
        except(client.call::<IgnoredAny>("aclose", ()).await)?.ok();
        bot.set("_http_client", ()).await?;
    }
    bot.call::<IgnoredAny>("_mark_disconnected", ())
        .await
        .map(drop)
}

/// Reads the messages from the helper program, and opens the connection to it again when it breaks.
async fn read(bot: &Live<'_>) -> Step<()> {
    let Some(client) = bot.child("_http_client").await? else {
        return Ok(());
    };
    let address: Value = bot.call("_sidecar_url", ["/inbound"]).await?;
    let head = bot.part_of("_sidecar_headers", ()).await?;
    let mut pause = 1.0_f64;
    while is_set(bot, "_inbound_running").await? {
        let named = json!({"headers": head, "timeout": null});
        let work = async {
            let scope = client.open("stream", ("GET", &address), named).await?;
            let done = match scope.object() {
                Ok(answer) => read_all(bot, &answer, &mut pause).await,
                Err(error) => Err(error),
            };
            scope.leave(done).await
        };
        let Err(error) = except(work.await)? else {
            continue;
        };
        if !is_set(bot, "_inbound_running").await? {
            break;
        }
        tracing::warn!(
            "[photon] inbound stream dropped ({}); reconnecting in {pause:.1}s",
            error.text()
        );
        sleep(bot, pause).await?;
        pause = (pause * 2.0).min(30.0);
    }
    Ok(())
}

async fn read_all(bot: &Live<'_>, answer: &Live<'_>, pause: &mut f64) -> Step<()> {
    let number: i64 = answer.field("status_code").await?;
    if number != 200 {
        let text = format!("/inbound returned {number}");
        return Err(HermesError::new("builtins:RuntimeError", text));
    }
    *pause = 1.0;
    let lines = own(bot, "_aiter_ndjson_lines")
        .part_of("", [answer])
        .await?;
    loop {
        let line = match lines.call::<String>("__anext__", ()).await {
            Err(error) if error.is("builtins:StopAsyncIteration") => return Ok(()),
            line => line?,
        };
        if !is_set(bot, "_inbound_running").await? {
            return Ok(());
        }
        let line = strip(&line);
        // An empty line only shows that the program is there.
        if !line.is_empty() {
            bot.call::<IgnoredAny>("_on_inbound_line", [line]).await?;
        }
    }
}

/// Asks the helper program for its state. It can run well without its connection to Photon, and then the gateway must
/// connect again.
async fn look_after(bot: &Live<'_>) -> Step<()> {
    while is_set(bot, "_inbound_running").await? {
        let pause: f64 = bot.field("_sidecar_health_interval").await?;
        sleep(bot, pause).await?;
        if !is_set(bot, "_inbound_running").await? {
            break;
        }
        let state = bot.call::<Plain>("_sidecar_call", ("/healthz", json!({})));
        let state = match except(state.await)? {
            Ok(Plain(state)) => state,
            Err(error) => {
                tracing::debug!("[photon] sidecar health check failed: {}", error.text());
                continue;
            }
        };
        let Some(stream) = state.get("stream").and_then(Value::as_object) else {
            continue;
        };
        let read = |key: &str| stream.get(key).cloned().unwrap_or_default();
        let age = read("staleness");
        if age["zombieSuspected"] == true {
            tracing::warn!(
                "[photon] sidecar reports suspected zombie stream (silentForMs={}, lastProbeOutcome={})",
                str_of(&age["silentForMs"]),
                str_of(&age["lastProbeOutcome"])
            );
        }
        if read("ok") != false {
            continue;
        }
        let or = |key: &str, usual: &str| match read(key) {
            value if is_true(&value) => str_of(&value),
            _ => usual.to_owned(),
        };
        let why = format!(
            "Photon upstream stream degraded (state={}, degradedForMs={}): {}",
            or("state", "unknown"),
            str_of(&read("degradedForMs")),
            or("lastIssue", "unknown stream issue")
        );
        tracing::error!("[photon] {why}");
        refuse(bot, "UPSTREAM_STREAM_DEGRADED", &why, true).await?;
        bot.call::<IgnoredAny>("_dispatch_fatal_notification", ())
            .await?;
        break;
    }
    Ok(())
}

/// Notes that the connection to Photon works.
async fn alive(bot: &Live<'_>) -> Step<()> {
    bot.set("_last_upstream_activity", now(bot).await?).await?;
    bot.set("_probe_failures", 0).await
}

/// Asks Photon through the helper program. Only a question without an answer counts as `hung`: with an error, the
/// network can be down, and a new start would not help.
async fn probe(bot: &Live<'_>) -> Step<&'static str> {
    let Some(client) = bot.child("_http_client").await? else {
        return Ok("inconclusive");
    };
    let address: Value = bot.call("_sidecar_url", ["/probe"]).await?;
    let named = json!({
        "headers": bot.part_of("_sidecar_headers", ()).await?, "timeout": bot.part("_probe_timeout").await?,
    });
    let work = async {
        let answer = client.part_of_named("post", [address], named).await?;
        answer.field::<i64>("status_code").await
    };
    Ok(match except(work.await)? {
        Ok(200) => "alive",
        Ok(_) => "inconclusive",
        Err(error) => {
            let ask = own(bot, "_is_timeout_error");
            let text = error.text();
            if ask.call::<Truth>("", [&error]).await?.0 {
                tracing::debug!("[photon] probe HTTP call hung: {text}");
                "hung"
            } else {
                tracing::debug!("[photon] probe transport error (inconclusive): {text}");
                "inconclusive"
            }
        }
    })
}

/// Starts the helper program again. Only one task does this at a time.
async fn start_again(bot: &Live<'_>, why: &str) -> Step<()> {
    let lock = lock(bot, "_respawn_lock").await?;
    if lock.call::<Truth>("locked", ()).await?.0 {
        tracing::info!("[photon] respawn already in progress; skipping");
        return Ok(());
    }
    let work = async {
        tracing::warn!("[photon] presence watchdog: {why} — respawning sidecar");
        let end = bot.call::<IgnoredAny>("_stop_sidecar", ()).await;
        if let Err(error) = except(end)? {
            let text = "[photon] error stopping sidecar during respawn";
            log_error(bot, MODULE, "error", text, &error).await?;
        }
        let start = bot.call::<IgnoredAny>("_start_sidecar", ()).await;
        if let Err(error) = except(start)? {
            let text = "[photon] failed to respawn sidecar; watchdog will retry";
            return log_error(bot, MODULE, "error", text, &error).await;
        }
        bot.call::<IgnoredAny>("_note_upstream_activity", ())
            .await?;
        tracing::info!("[photon] presence watchdog: sidecar respawned, gRPC stream renewed");
        Ok(())
    };
    lock.hold("", work).await
}

/// Looks from time to time whether the connection still works. A message shows it too, and then there is no question.
async fn watch(bot: &Live<'_>) -> Step<()> {
    let pause: f64 = bot.field("_probe_interval").await?;
    // Many gateways can start at the same time, so the first question comes later.
    sleep(bot, pause).await?;
    while is_set(bot, "_watchdog_running").await? {
        let pause: f64 = bot.field("_probe_interval").await?;
        match except(check(bot, pause).await)? {
            Ok(Some(rest)) => {
                sleep(bot, rest).await?;
                continue;
            }
            Ok(None) => {}
            Err(error) => {
                let text = "[photon] presence watchdog iteration failed";
                log_error(bot, MODULE, "error", text, &error).await?;
            }
        }
        sleep(bot, pause).await?;
    }
    Ok(())
}

/// Asks one time. The result is the time to wait when a message came a short time ago.
async fn check(bot: &Live<'_>, pause: f64) -> Step<Option<f64>> {
    let last: f64 = bot.field("_last_upstream_activity").await?;
    let quiet = now(bot).await? - last;
    if quiet < pause {
        return Ok(Some(pause - quiet));
    }
    let answer: String = bot.call("_probe_once", ()).await?;
    match &*answer {
        "alive" => {
            bot.call::<IgnoredAny>("_note_upstream_activity", ())
                .await?;
        }
        "hung" => {
            let count = bot.field::<i64>("_probe_failures").await? + 1;
            bot.set("_probe_failures", count).await?;
            let most: i64 = bot.field("_probe_max_failures").await?;
            tracing::warn!("[photon] presence probe hung ({count}/{most})");
            if count >= most {
                let why = format!("{count} consecutive hung probes");
                bot.call::<IgnoredAny>("_respawn_sidecar", [why]).await?;
            }
        }
        _ => tracing::debug!("[photon] presence probe inconclusive; taking no action"),
    }
    Ok(None)
}

/// Gives the helper program an order, with an own client: a tool of the agent can call this on another thread.
async fn call<'a>(bot: &Live<'a>, path: &Value) -> Step<Live<'a>> {
    if bot.child("_http_client").await?.is_none() {
        let text = "Photon adapter not connected";
        return Err(HermesError::new("builtins:RuntimeError", text));
    }
    let named = json!({"timeout": 30.0, "trust_env": false});
    let client = own(bot, "httpx.AsyncClient");
    let scope = client.open("", (), named).await?;
    let ask = async {
        let address: Value = bot.call("_sidecar_url", [path]).await?;
        let named = json!({"json": bot.given("body"), "headers": bot.part_of("_sidecar_headers", ()).await?});
        scope
            .object()?
            .part_of_named("post", [address], named)
            .await
    };
    let done = ask.await;
    let answer = scope.leave(done).await?;
    let number: i64 = answer.field("status_code").await?;
    let wrong = async |data: Option<&Live<'a>>| {
        let text: Value = answer.field("text").await?;
        let error = own(bot, "_sidecar_error_from_response");
        let error = match data {
            Some(data) => error.part_of("", (path, number, text, data)).await?,
            None => error.part_of("", (path, number, text)).await?,
        };
        let class = format!("{HERE}PhotonSidecarError");
        Ok::<_, HermesError>(HermesError::made(&class, &error))
    };
    if number != 200 {
        return Err(wrong(None).await?);
    }
    let data = match answer.make("json", ()).await? {
        Some(data) if data.is_true().await? => data,
        _ => bot.other("builtins:dict").part_of("", ()).await?,
    };
    if data.call::<Truth>("get", ["ok"]).await?.0 {
        return Ok(data);
    }
    Err(wrong(Some(&data)).await?)
}
