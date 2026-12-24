//! What the gateway learns from the bridge while both run: new messages, whether the bridge can read them, and the end
//! of the bridge.

use serde_json::{Map, Value, json};

use crate::gateway::{
    access::adapters::text,
    apps::{
        kit::{is_set, say, text_of},
        whatsapp::incoming::may_listen,
    },
    commands::step::{Step, except},
    python::str_of,
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Dict, Object, Truth, is_true},
    },
};

/// A function of the chat app.
macro_rules! app {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.whatsapp.adapter:WhatsAppAdapter.", $name),
            |call $(, $param: $type)*| async move {
                let $bot = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

const PROBLEM: &str = "_session_desync_message";

pub(in crate::gateway) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.whatsapp.adapter:WhatsAppAdapter.send_path_degraded",
        &[PROBLEM],
        |call| Some((!call.need(PROBLEM).unwrap_or(Value::Null).is_null()).into()),
    ),
    Rule::plain(
        "plugins.platforms.whatsapp.adapter:WhatsAppAdapter.DEGRADED_STATUS_MESSAGE",
        &[PROBLEM],
        |call| {
            let problem = call.need(PROBLEM).unwrap_or(Value::Null);
            let normal = "gateway.platforms.base:BasePlatformAdapter.DEGRADED_STATUS_MESSAGE";
            Some(if is_true(&problem) {
                problem.into()
            } else {
                Answer::of(&Object::name(normal))?
            })
        },
    ),
    app!("_apply_session_health", |bot, health: Value| {
        apply_health(bot, health)
    }),
    app!("_log_delivery_status", |bot, data: Dict| async {
        let name: String = bot.field("name").await?;
        let part = |key| str_of(data.0.get(key).unwrap_or(&Value::Null));
        let extra = |word: &str, key| {
            if is_set(&data.0, key) {
                format!(" {word}={}", part(key))
            } else {
                String::new()
            }
        };
        tracing::info!(
            "[{name}] WhatsApp delivery status: message={} chat={} status={}{} at={}{}",
            part("messageId"),
            part("chatId"),
            part("status"),
            extra("recipient", "recipientId"),
            part("timestamp"),
            extra("error", "error")
        );
        Ok(())
    }),
    app!("_check_managed_bridge_exit", |bot| problem(bot)),
    app!("_report_bridge_exit", |bot| has_ended(bot)),
    app!("_bridge_died", |bot, detail: String, code: String| async {
        died(bot, &detail, &code).await?;
        Ok(false)
    }),
    app!("_close_bridge_log", |bot| close_log(bot)),
    app!("_poll_messages", |bot| async {
        while bot.field::<Truth>("_running").await?.0 {
            let session = bot.child("_http_session").await?;
            if session.is_none() || has_ended(bot).await? {
                break;
            }
            match poll(bot).await {
                Err(error) if error.class_name() == "CancelledError" => break,
                Err(error) if error.is_cancel() => return Err(error),
                Err(error) => {
                    if has_ended(bot).await? {
                        break;
                    }
                    let name: String = bot.field("name").await?;
                    say(bot, &format!("[{name}] Poll error: {}", error.text())).await?;
                    sleep(bot, 5).await?;
                }
                Ok(()) => {}
            }
            sleep(bot, 1).await?;
        }
        Ok(())
    }),
];

/// `bridge.js` ends with this number when WhatsApp wants a passkey and there is nobody who can sign with it.
const NEEDS_PASSKEY: i64 = 78;
/// The ends of a program that somebody stopped on purpose.
const STOPPED: &[i64] = &[0, -2, -15];

async fn sleep(bot: &Live<'_>, seconds: u8) -> Step<()> {
    bot.function(
        "plugins.platforms.whatsapp.adapter:asyncio.sleep",
        [seconds],
    )
    .await
}

/// Notes whether the bridge can read what comes in. After a problem with its keys the connection stays open, but each
/// message is lost, so the status of the app must say it.
async fn apply_health(bot: &Live<'_>, health: Value) -> Step<()> {
    let state = health.get("state").and_then(Value::as_str);
    let Some(state @ ("failing" | "ok")) = state else {
        return Ok(());
    };
    let was = bot.known_field::<Value>(PROBLEM).await?.unwrap_or_default();
    let is_running = async || Ok::<_, HermesError>(bot.field::<Truth>("_running").await?.0);
    let name = async || bot.field::<String>("name").await;
    if state == "ok" {
        bot.set(PROBLEM, Value::Null).await?;
        if !was.is_null() && is_running().await? {
            tracing::info!(
                "[{}] WhatsApp bridge decrypts incoming messages again.",
                name().await?
            );
            bot.call::<()>("_mark_connected", ()).await?;
        }
        return Ok(());
    }
    let count = str_of(health.get("failedMessages").unwrap_or(&Value::Null));
    let last = Some(text_of(health.get("lastError"))).filter(|last| !last.is_empty());
    let message = format!(
        "WhatsApp is connected but cannot decrypt incoming messages ({count} failed, last: {}); the paired session is \
         out of sync. Re-pair from the dashboard or run `hermes whatsapp`.",
        last.as_deref().unwrap_or("unknown")
    );
    if was == message.as_str() {
        return Ok(());
    }
    bot.set(PROBLEM, &message).await?;
    if was.is_null() {
        tracing::error!("[{}] {message}", name().await?);
    }
    if is_running().await? {
        bot.call::<()>("_mark_degraded", ()).await?;
    }
    Ok(())
}

/// Why the bridge does not work any more, or nothing while it runs. The bridge of another program has no number here.
async fn problem(bot: &Live<'_>) -> Step<Value> {
    let Some(program) = bot.child("_bridge_process").await? else {
        return Ok(Value::Null);
    };
    let code: Value = program.call("poll", ()).await?;
    if code.is_null() {
        return Ok(Value::Null);
    }
    let name: String = bot.field("name").await?;
    if code.as_i64().is_some_and(|code| STOPPED.contains(&code)) && is_stopping(bot).await? {
        tracing::info!("[{name}] Bridge exited during shutdown (code {code}).");
        return Ok(Value::Null);
    }
    let message = format!(
        "WhatsApp bridge process exited unexpectedly (code {}).",
        str_of(&code)
    );
    if !bot.field::<Truth>("has_fatal_error").await?.0 {
        tracing::error!("[{name}] {message}");
        died(bot, &message, "whatsapp_bridge_exited").await?;
        bot.call::<Value>("_notify_fatal_error", ()).await?;
    }
    let known: Value = bot.field("fatal_error_message").await?;
    Ok(if is_true(&known) {
        known
    } else {
        message.into()
    })
}

/// Whether the gateway stops. When a container stops, the bridge hears it before the gateway tells the chat app.
async fn is_stopping(bot: &Live<'_>) -> Step<bool> {
    for field in ["_shutting_down", "gateway_runner._stop_requested_by_signal"] {
        if bot.known_field::<Truth>(field).await?.unwrap_or_default().0 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether the bridge ended. It says why on the screen.
async fn has_ended(bot: &Live<'_>) -> Step<bool> {
    let problem: Value = bot.call("_check_managed_bridge_exit", ()).await?;
    if !is_true(&problem) {
        return Ok(false);
    }
    let name: String = bot.field("name").await?;
    say(bot, &format!("[{name}] {}", str_of(&problem))).await?;
    Ok(true)
}

/// Notes that the bridge does not work, and why. The gateway tries it again later, but not when the owner must sign.
pub(super) async fn died(bot: &Live<'_>, detail: &str, code: &str) -> Step<()> {
    let ended: Value = match bot.child("_bridge_process").await? {
        Some(program) => program.call("poll", ()).await?,
        None => Value::Null,
    };
    let (mut detail, mut code) = (detail, code);
    let needs_passkey = ended == NEEDS_PASSKEY;
    if needs_passkey {
        code = "whatsapp_passkey_required";
        detail = "WhatsApp requires passkey verification. Run `hermes whatsapp --passkey-browser EXECUTABLE` in a \
                  local interactive terminal, then restart the gateway.";
    }
    let name: String = bot.field("name").await?;
    let log = text(bot, &bot.field("_bridge_log").await?).await?;
    say(bot, &format!("[{name}] {detail}")).await?;
    say(bot, &format!("[{name}] Check log: {log}")).await?;
    bot.call::<()>("_close_bridge_log", ()).await?;
    let named = json!({"retryable": !needs_passkey});
    bot.call_named(
        "_set_fatal_error",
        (code, format!("{detail} (see {log})")),
        named,
    )
    .await
}

pub(super) async fn close_log(bot: &Live<'_>) -> Step<()> {
    let Some(log) = bot.child("_bridge_log_fh").await? else {
        return Ok(());
    };
    if log.is_true().await? {
        except(log.call::<Value>("close", ()).await)?.ok();
        bot.set("_bridge_log_fh", Value::Null).await?;
    }
    Ok(())
}

/// Takes the messages that wait in the bridge.
async fn poll(bot: &Live<'_>) -> Step<()> {
    let scope = bot
        .open("_bridge_req", ("get", "messages", 30), json!({}))
        .await?;
    let work = async {
        let answer = scope.object()?;
        if answer.field::<Value>("status").await? != 200 {
            return Ok(());
        }
        let batch = answer.part_of("json", ()).await?;
        let messages: Vec<Dict> = batch.field("").await.map_err(|_| for_python())?;
        let is_about =
            |message: &Dict, event: &str| message.0.get("event").is_some_and(|is| is == event);
        // This comes first, because the work on a message can break.
        for health in messages
            .iter()
            .filter(|message| is_about(message, "session_health"))
        {
            bot.call::<()>("_apply_session_health", [json!(health.0)])
                .await?;
        }
        for (index, message) in messages.iter().enumerate() {
            if is_about(message, "session_health") {
                continue;
            }
            let Some(data) = batch.item(index).await? else {
                continue;
            };
            if is_about(message, "delivery_status") {
                bot.call::<()>("_log_delivery_status", [data]).await?;
            } else {
                take(bot, &message.0, data).await?;
            }
        }
        Ok(())
    };
    let done = work.await;
    scope.leave(done).await
}

/// Gives a message to the gateway. Somebody may have to listen to a voice message first. Then the later messages of
/// the same chat wait for it, and all other chats go on.
async fn take(bot: &Live<'_>, message: &Map<String, Value>, data: Live<'_>) -> Step<()> {
    let chat = text_of(message.get("chatId"));
    let work = "plugins.platforms.whatsapp.adapter:chat_ordered_work";
    let work = bot.other(work).part_of("", [bot]).await?;
    let is_voice = may_listen(bot, message).await?;
    let must_wait = async || {
        if chat.is_empty() || !work.call::<Truth>("busy", [&chat]).await?.0 {
            return Ok::<_, HermesError>(false);
        }
        let is_urgent = "plugins.platforms.whatsapp.adapter:bypasses_chat_order";
        let words = message.get("body").unwrap_or(&Value::Null);
        Ok(!bot.function::<Truth>(is_urgent, [words]).await?.0)
    };
    if is_voice || must_wait().await? {
        let process = bot.part("_process_inbound").await?;
        let process = bot
            .other("functools:partial")
            .part_of("", (process, data))
            .await?;
        let named = json!({"transcribes": is_voice});
        return work
            .later_named("submit", (chat, process), named)
            .await
            .map(drop);
    }
    bot.call("_process_inbound", [data]).await
}
