//! Time limits for the start and the end of a connection. A dead network must not stop the gateway.

use std::time::Instant;

use serde_json::{Value, json};

use super::{HOME_SCOPE, gateway, module, name_of, own, wait_for};
use crate::gateway::{
    profiles::{
        http::{ask, later, made},
        served::{and_then_always, is_set, quiet, says},
    },
    python::{quoted, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth},
    },
};

const END: &str = "HERMES_GATEWAY_ADAPTER_DISCONNECT_TIMEOUT";
const START: &str = "HERMES_GATEWAY_PLATFORM_CONNECT_TIMEOUT";
const USUAL_END: &str = "gateway.run:_ADAPTER_DISCONNECT_TIMEOUT_SECS_DEFAULT";
const USUAL_START: &str = "gateway.run:_PLATFORM_CONNECT_TIMEOUT_SECS_DEFAULT";
const TELEGRAM_START: &str = "gateway.run:_TELEGRAM_CONNECT_TIMEOUT_SECS_DEFAULT";
const TELEGRAM_FIRST_START: &str = "gateway.run:_TELEGRAM_INITIAL_CONNECT_TIMEOUT_SECS_DEFAULT";
/// More time for systemd than one connection needs, for the next step before it.
const STEP: f64 = 30.0;
const IS_FIRST: &str = "_platform_lock_takeover_allowed";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(gateway!("_wait_or_detach"), &[], |call| {
        Box::pin(async move { Some(Answer::result(wait_or_leave(&call).await)) })
    })
    .in_step(),
    Rule::flow(
        gateway!("_await_adapter_cleanup_with_timeout"),
        &[],
        |call| Box::pin(async move { Some(Answer::result(end_in_time(&call).await)) }),
    )
    .in_step(),
    Rule::flow(gateway!("_safe_adapter_disconnect"), &[], |call| {
        Box::pin(async move { Some(Answer::result(disconnect(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_bounded_adapter_teardown"), &[], |call| {
        Box::pin(async move { Some(Answer::result(tear_down(&call).await)) })
    })
    .in_step(),
    Rule::plain(
        gateway!("_env_timeout_override"),
        &[
            "$env:HERMES_GATEWAY_ADAPTER_DISCONNECT_TIMEOUT",
            "$env:HERMES_GATEWAY_PLATFORM_CONNECT_TIMEOUT",
        ],
        |call| {
            let name: String = call.get("name")?;
            if name != END && name != START {
                return None;
            }
            Some(Answer::from(json!(limit(call, &name)?)))
        },
    ),
    Rule::plain(
        gateway!("_adapter_disconnect_timeout_secs"),
        &["$env:HERMES_GATEWAY_ADAPTER_DISCONNECT_TIMEOUT", USUAL_END],
        |call| match limit(call, END)? {
            Some(limit) => Some(Answer::from(json!(limit))),
            None => Some(Answer::from(call.need::<Value>(USUAL_END)?)),
        },
    ),
    Rule::plain(
        gateway!("_platform_connect_timeout_secs"),
        &[
            "$env:HERMES_GATEWAY_PLATFORM_CONNECT_TIMEOUT",
            USUAL_START,
            TELEGRAM_START,
            TELEGRAM_FIRST_START,
        ],
        |call| {
            if let Some(limit) = limit(call, START)? {
                return Some(Answer::from(json!(limit)));
            }
            let Truth(is_first) = call.get("initial")?;
            let usual = match (name_of(&call.get("platform")?), is_first) {
                ("telegram", true) => TELEGRAM_FIRST_START,
                ("telegram", false) => TELEGRAM_START,
                _ => USUAL_START,
            };
            Some(Answer::from(call.need::<Value>(usual)?))
        },
    ),
    Rule::flow(gateway!("_connect_adapter_with_timeout"), &[], |call| {
        Box::pin(async move { Some(Answer::result(connect(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_connect_adapter_bounded"), &[], |call| {
        Box::pin(async move { Some(Answer::result(connect_in_time(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_extend_systemd_boot_for"), &[], |call| {
        Box::pin(async move { Some(Answer::result(ask_for_time(&call).await)) })
    }),
    Rule::flow(
        gateway!("_connect_initial_adapter_with_timeout"),
        &[],
        |call| Box::pin(async move { Some(Answer::result(connect_first(&call).await)) }),
    )
    .in_step(),
];

/// The time limit in the environment, at least 0. The outer `None` is for a number that only Python can read.
#[allow(clippy::option_option, reason = "both have their own meaning")]
fn limit(call: &Call, name: &str) -> Option<Option<f64>> {
    let text: Option<String> = call.need(&format!("$env:{name}"));
    let text = text.unwrap_or_default();
    let text = strip(&text);
    if text.is_empty() {
        return Some(None);
    }
    if !text.is_ascii() || text.contains('_') {
        return None;
    }
    match text.parse::<f64>() {
        Ok(limit) if limit.is_infinite() => None,
        Ok(limit) => Some(Some(0.0_f64.max(limit))),
        Err(_) => {
            tracing::warn!("Ignoring invalid {name}={}", quoted(text));
            Some(None)
        }
    }
}

/// Waits for a task. After the time limit, or after a cancel, the task ends alone and nobody waits for it: a task can
/// ignore its cancel, and then the gateway would wait for ever.
async fn wait_or_leave(call: &Call) -> Result<bool, HermesError> {
    let task = Live::argument(call, "task");
    let wait = Live::name(call, "asyncio:wait");
    let named = json!({"timeout": Object::argument("timeout")});
    let set = made("builtins:set", json!([[task]]));
    let is_done = match wait.call_named::<Value>("", [set], named).await {
        Ok(_) => says(&task, "done").await,
        Err(error) => Err(error),
    };
    if !matches!(is_done, Ok(true)) {
        task.call::<Value>("cancel", ()).await?;
        let read = Object::name(module!("consume_detached_task_result"));
        task.call::<Value>("add_done_callback", [read]).await?;
    }
    is_done
}

async fn end_in_time(call: &Call) -> Result<bool, HermesError> {
    let work = Object::argument("awaitable");
    let timeout: Value = call.get("timeout").unwrap_or_default();
    if timeout.as_f64().is_some_and(|timeout| timeout <= 0.0) {
        wait_for::<Value>(call, work).await?;
        return Ok(true);
    }
    let start = Live::name(call, "asyncio:ensure_future");
    let task = start.later("", [work]).await?;
    let args = json!([task, timeout]);
    let Truth(is_done) = own(call).call("_wait_or_detach", args).await?;
    if is_done {
        wait_for::<Value>(call, task).await?;
    }
    Ok(is_done)
}

/// Ends the connection of a bot that did not start. It can have parts already, such as a connection or a program.
async fn disconnect(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let timeout: Value = own.call("_adapter_disconnect_timeout_secs", ()).await?;
    let app = super::app_of(call);
    let name = if app.is_null() {
        "adapter"
    } else {
        name_of(&app)
    };
    let work = async {
        let end = later(
            Object::argument("adapter"),
            "disconnect",
            json!([]),
            json!({}),
        );
        let args = json!([end, timeout]);
        let Truth(is_done) = own
            .call("_await_adapter_cleanup_with_timeout", args)
            .await?;
        if !is_done {
            let timeout = timeout.as_f64().unwrap_or_default();
            tracing::warn!(
                "Timed out after {timeout:.1}s while disconnecting {name} adapter; continuing shutdown"
            );
        }
        Ok(())
    };
    quiet(work, |error| {
        let kind = error.class_name();
        tracing::debug!("Defensive {name} disconnect after failed connect raised: {kind}");
    })
    .await?;
    Ok(Value::Null)
}

/// Ends a bot when the gateway stops. systemd kills the gateway if this takes too long, and then the file with the
/// process id stays.
async fn tear_down(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let timeout: Value = own.call("_adapter_disconnect_timeout_secs", ()).await?;
    let limit = timeout.as_f64().unwrap_or_default();
    let app = super::app_of(call);
    let name = name_of(&app);
    let profile: Option<String> = call.get("profile").flatten();
    let profile = profile.filter(|profile| !profile.is_empty());
    let whose = profile.map_or_else(String::new, |profile| format!(" (profile: {profile})"));
    let start = Instant::now();
    let end = async |method| {
        let end = later(Object::argument("adapter"), method, json!([]), json!({}));
        let args = json!([end, timeout]);
        let Truth(is_done) = own
            .call("_await_adapter_cleanup_with_timeout", args)
            .await?;
        Ok::<_, HermesError>(is_done)
    };
    let tasks = async {
        if !end("cancel_background_tasks").await? {
            tracing::warn!(
                "✗ {name} background-task cancel timed out after {limit:.1}s - forcing continue{whose}"
            );
        }
        Ok(())
    };
    quiet(tasks, |error| {
        let kind = error.class_name();
        tracing::debug!("✗ {name} background-task cancel error{whose}: {kind}");
    })
    .await?;
    let before = start.elapsed().as_secs_f64();
    let link = async {
        if end("disconnect").await? {
            let time = start.elapsed().as_secs_f64();
            tracing::info!("✓ {name} disconnected ({time:.2}s){whose}");
        } else {
            tracing::warn!(
                "✗ {name} disconnect timed out after {limit:.1}s - forcing continue{whose}"
            );
        }
        Ok(())
    };
    quiet(link, |error| {
        let kind = error.class_name();
        tracing::error!("✗ {name} disconnect error after {before:.2}s{whose}: {kind}");
    })
    .await?;
    Ok(Value::Null)
}

/// Connects a bot. While it connects, it can get messages already, so the gateway must know that it is there.
async fn connect(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let (bot, app) = (Object::argument("adapter"), Object::argument("platform"));
    let field = json!(["_adapters_connecting", made("builtins:set", json!([]))]);
    let connecting = own.part_of("__dict__.setdefault", field).await?;
    connecting.call::<Value>("add", [&bot]).await?;
    let is_again = Object::argument("is_reconnect");
    let note = async |is_done: bool, error: Option<&HermesError>| {
        let note = Live::name(call, module!("record_platform_connect"));
        let mut named = json!({"is_reconnect": is_again, "ok": is_done});
        if let Some(error) = error {
            named["exc"] = json!(error);
        }
        note.call_named::<Value>("", json!([bot, app]), named).await
    };
    let work = async {
        let named = json!({"is_reconnect": is_again, "initial": Object::argument("initial")});
        let done = own.call_named::<Value>("_connect_adapter_bounded", json!([bot, app]), named);
        let done = done.await;
        if let Err(error) = &done
            && !error.is_cancel()
        {
            note(false, Some(error)).await?;
        }
        done
    };
    let done = and_then_always(work, async {
        connecting.call::<Value>("discard", [&bot]).await?;
        Ok(())
    })
    .await?;
    note(crate::gateway::python::is_true(&done), None).await?;
    Ok(done)
}

async fn connect_in_time(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let app = super::app_of(call);
    let first = json!({"initial": Object::argument("initial")});
    let timeout: Value = own
        .call_named("_platform_connect_timeout_secs", [&app], first)
        .await?;
    let bot = Live::argument(call, "adapter");
    let again = json!({"is_reconnect": Object::argument("is_reconnect")});
    if timeout.as_f64().is_some_and(|timeout| timeout <= 0.0) {
        return bot.call_named("connect", (), again).await;
    }
    let start = Live::name(call, "asyncio:ensure_future");
    let connect = later(&bot, "connect", json!([]), again);
    let task = start.later("", [connect]).await?;
    let Truth(is_done) = own.call("_wait_or_detach", json!([task, timeout])).await?;
    if is_done {
        let Truth(is_connected) = wait_for(call, task).await?;
        return Ok(json!(is_connected));
    }
    let timeout: String = ask(call, "builtins:format", json!([timeout, "g"])).await?;
    let text = format!("{} connect timed out after {timeout}s", name_of(&app));
    Err(HermesError::new("builtins:TimeoutError", text))
}

/// Asks systemd for more time before it kills the start of the gateway. Each step gets the time of one connection, so
/// systemd ends only a start that does not go on.
async fn ask_for_time(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let args = [Object::argument("platform")];
    let first = json!({"initial": true});
    let timeout: Value = own
        .call_named("_platform_connect_timeout_secs", args, first)
        .await?;
    let timeout = timeout.as_f64().unwrap_or(f64::INFINITY);
    if is_set(&own, "_running").await? {
        return Ok(Value::Null);
    }
    let watchdog: f64 = own.field("config.systemd_watchdog_seconds").await?;
    if watchdog > 0.0 && timeout > 0.0 {
        let extend = "gateway.systemd_notify:extend_start_timeout";
        ask::<Value>(call, extend, json!([timeout + STEP])).await?;
    }
    Ok(Value::Null)
}

/// Connects a bot at the start. Only here it may take the token from an older gateway. Later a bot must never take it
/// from a healthy one.
async fn connect_first(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let (bot, app) = (Live::argument(call, "adapter"), super::app_of(call));
    let Truth(mut may_take) = call.get("takeover").unwrap_or_default();
    if !may_take {
        Truth(may_take) = own.field("_platform_lock_takeover_on_start").await?;
    }
    if !may_take {
        may_take = super::has(&own, "_deferred_takeover_platforms", &app).await?;
    }
    bot.set(IS_FIRST, may_take).await?;
    let connect = json!([bot, app]);
    let connect = own.call_named(
        "_connect_adapter_with_timeout",
        connect,
        json!({"initial": true}),
    );
    and_then_always(connect, bot.set(IS_FIRST, false)).await
}

/// Does the work with the environment and the secrets of this profile.
pub(super) async fn in_scope<T>(
    call: &Call,
    home: &Value,
    work: impl Future<Output = Result<T, HermesError>>,
) -> Result<T, HermesError> {
    let scope = Live::name(call, HOME_SCOPE);
    scope
        .within_named("", [home], json!({"hydrate_secrets": false}), work)
        .await
}
