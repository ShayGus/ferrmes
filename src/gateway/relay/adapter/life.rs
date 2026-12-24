//! The start and the end of the relay, its sleep, and the way of a message into the gateway.

use std::time::Instant;

use serde_json::{Value, json};

use super::{
    FILE, bot,
    chats::{fields_of, name_of, own},
    drafts::{drop_oldest, has_line},
};
use crate::gateway::{
    apps::kit::text_of,
    commands::step::{Step, except, is_a, log_error},
    python::{is_true, str_of},
    rules::{HermesError, Rule, live::Live, values::Truth},
};

const NO_SECRET: &[&str] = &["gateway.relay.transport:RelayCredentialsMissing"];
const SEEN: &str = "_seen_inbound";

pub(in crate::gateway) const RULES: &[Rule] = &[
    bot!("connect", |bot| async { connect(bot).await }),
    bot!("_apply_descriptor", |bot| async {
        apply(bot, &bot.given("descriptor")).await
    }),
    bot!("_on_inbound", |bot| async {
        take(bot, &bot.given("event")).await
    }),
    bot!("_inbound_dedupe_key", |bot| async {
        key_of(&bot.given("event")).await
    }),
    bot!("_localize_inbound_media", |bot| async {
        let fetch = "gateway.relay.adapter_inbound_media:localize_inbound_media";
        let client = bot.part("_get_media_client").await?;
        bot.function::<Value>(fetch, (bot.given("event"), client))
            .await?;
        Ok(())
    }),
    bot!(
        "on_interrupt",
        |bot, session_key: Value, chat_id: Value| async {
            bot.call::<Value>("interrupt_session_activity", (session_key, chat_id))
                .await?;
            Ok(())
        }
    ),
    bot!("disconnect", |bot| async { disconnect(bot).await }),
    bot!("go_dormant", |bot| async {
        if bot.child("_transport.go_dormant").await?.is_none() {
            return Ok(false);
        }
        match except(bot.call::<Truth>("_transport.go_dormant", ()).await)? {
            Ok(is_asleep) => Ok(is_asleep.0),
            Err(error) => {
                log_error(bot, FILE, "debug", "relay go_dormant failed", &error).await?;
                Ok(false)
            }
        }
    }),
    bot!("hold_redial", |bot| async {
        switch(bot, "hold_redial").await
    }),
    bot!("release_redial", |bot| async {
        switch(bot, "release_redial").await
    }),
    bot!(
        "_toggle_transport_redial",
        |bot, method_name: String| async { switch(bot, &method_name).await }
    ),
];

async fn connect(bot: &Live<'_>) -> Step<bool> {
    if !has_line(bot).await? {
        let why = "RelayAdapter has no transport configured";
        return Err(HermesError::new("builtins:RuntimeError", why));
    }
    let line = bot.part("_transport").await?;
    let take = bot.part("_on_inbound").await?;
    line.call::<Value>("set_inbound_handler", [take]).await?;
    for (set, method) in [
        ("set_interrupt_inbound_handler", "on_interrupt"),
        ("set_passthrough_handler", "_on_passthrough"),
    ] {
        if line.child(set).await?.is_some() {
            let method = bot.part(method).await?;
            line.call::<Value>(set, [method]).await?;
        }
    }
    match line.call::<Truth>("connect", ()).await {
        Ok(Truth(true)) => {}
        Ok(_) => return Ok(false),
        Err(error) if is_a(bot, &error, NO_SECRET).await? => {
            return wait_for_secret(bot, &error).await;
        }
        Err(error) => return Err(error),
    }
    let known = match except(line.part_of("handshake", ()).await)? {
        Ok(known) => known,
        Err(error) if is_a(bot, &error, NO_SECRET).await? => {
            return wait_for_secret(bot, &error).await;
        }
        Err(error) => {
            tracing::warn!("relay handshake failed: {}", error.text());
            return Ok(false);
        }
    };
    apply(bot, &known).await?;
    if line.known_field::<Value>("auth_revoked").await?.is_some() {
        bot.call::<Value>("_start_revocation_monitor", ()).await?;
    }
    Ok(true)
}

async fn wait_for_secret(bot: &Live<'_>, error: &HermesError) -> Step<bool> {
    bot.call("_await_relay_credentials", [error]).await
}

/// The adapter shows the gateway what the connector can do.
async fn apply(bot: &Live<'_>, known: &Live<'_>) -> Step<()> {
    let names = [
        "max_message_length",
        "markdown_dialect",
        "supports_inchannel_continuable",
    ];
    let fields = fields_of(known, &names).await?;
    let [most, marks, stays] = fields.as_slice() else {
        return Ok(());
    };
    bot.set("descriptor", known).await?;
    bot.set("MAX_MESSAGE_LENGTH", most).await?;
    bot.set("supports_code_blocks", *marks != "" && *marks != "plain")
        .await?;
    bot.set("supports_inchannel_continuable", is_true(stays))
        .await
}

/// Takes a message from the connector. The result is a task when the gateway still works on it, and the connector gets
/// its sign at the end of the task.
async fn take<'a>(bot: &Live<'a>, event: &Live<'a>) -> Step<Option<Live<'a>>> {
    let runner = bot.child("_message_handler.__self__").await?;
    let mut has_authority = false;
    if let Some(runner) = &runner
        && runner.child("session_authority").await?.is_some()
    {
        let order: Value = event.call("get_command", ()).await?;
        has_authority = !is_true(&order);
    }
    // The gateway itself finds a message that comes two times. An order goes another way, so this list finds it.
    let key = if has_authority {
        None
    } else {
        key_of(event).await?
    };
    if let Some(key) = &key {
        if bot
            .call::<bool>(&format!("{SEEN}.__contains__"), [key])
            .await?
        {
            tracing::info!("relay inbound dropped as replay (dedupe key={key})");
            return Ok(None);
        }
        bot.put(SEEN, key, Value::Null).await?;
        let most: usize = bot.field("_SEEN_INBOUND_MAX").await?;
        drop_oldest(&bot.part(SEEN).await?, most).await?;
    }
    match prepare(bot, event).await {
        Ok(true) => return Ok(None),
        Ok(false) => {}
        Err(error) => {
            if let Some(key) = key.filter(|_| error.class_name() == "CancelledError") {
                // Nobody has this message now, so the connector may send it again.
                bot.call::<Value>(&format!("{SEEN}.pop"), (key, Value::Null))
                    .await?;
            }
            return Err(error);
        }
    }
    if has_authority {
        no_time(event).await?;
        let admit = bot.other("gateway.relay.inbound_admission:admit_relay_delivery");
        return admit.make("", (bot, runner, event)).await;
    }
    bot.call::<Value>("handle_message", [event]).await?;
    Ok(None)
}

/// A second try of a message must be the same as the first, so it gets no time of this computer.
pub(super) async fn no_time(event: &Live<'_>) -> Step<()> {
    let zone = event.other("datetime:UTC");
    let start = event.other("datetime:datetime.fromtimestamp");
    let start = start.part_of("", (0, zone)).await?;
    event.set("timestamp", start).await
}

/// Makes a message ready. The result is whether it was only a press of a button.
async fn prepare(bot: &Live<'_>, event: &Live<'_>) -> Step<bool> {
    bot.call::<Value>("_capture_ingress_scope", [event]).await?;
    let source = event.part("source").await?;
    own(bot, "note_delivered")
        .call::<Value>("", [&source])
        .await?;
    bot.call::<Value>("_remember_discord_labels", [source])
        .await?;
    bot.call::<Value>("_stamp_slack_session_thread", [event])
        .await?;
    if bot
        .call::<Truth>("_consume_prompt_response", [event])
        .await?
        .0
    {
        return Ok(true);
    }
    bot.call::<Value>("_localize_inbound_media", [event])
        .await?;
    Ok(false)
}

/// The name of a message: its chat app, its chat and its number.
async fn key_of(event: &Live<'_>) -> Step<Option<String>> {
    let mut known = Vec::new();
    for name in ["message_id", "source.chat_id", "source.platform"] {
        known.push(event.known_field::<Value>(name).await?.unwrap_or_default());
    }
    let [message, chat, app] = known.as_slice() else {
        return Ok(None);
    };
    if !is_true(message) || !is_true(chat) {
        return Ok(None);
    }
    let app = text_of(Some(&name_of(app)));
    Ok(Some(format!("{app}:{}:{}", str_of(chat), str_of(message))))
}

/// Ends the relay. The connector first hears that this gateway goes, so that it keeps the next messages.
async fn disconnect(bot: &Live<'_>) -> Step<()> {
    let start = Instant::now();
    let budget = "gateway.relay.ws_transport:_env_disconnect_budget_s";
    let budget: f64 = bot.function(budget, ()).await?;
    if let Some(task) = bot.child("_revocation_monitor").await? {
        task.call::<Value>("cancel", ()).await?;
        let limit = own(bot, "_RELAY_REVOCATION_MONITOR_TEARDOWN_TIMEOUT_S");
        let limit: Value = limit.field("").await?;
        let wait = own(bot, "asyncio.wait_for");
        // Its cancel comes back here, and that is right.
        wait.call_named::<Value>("", [task], json!({"timeout": limit}))
            .await
            .ok();
        bot.set("_revocation_monitor", Value::Null).await?;
    }
    if !has_line(bot).await? {
        return Ok(());
    }
    let line = bot.part("_transport").await?;
    let asleep = tell_end(bot, &line).await;
    let rest = (budget - start.elapsed().as_secs_f64()).max(0.0);
    let work = async {
        let named = json!({"budget_s": rest});
        let work = match line.later_named("disconnect", (), named).await {
            // The line of a test takes no time limit.
            Err(error) if error.is("builtins:TypeError") => line.later("disconnect", ()).await?,
            work => work?,
        };
        own(bot, "asyncio.shield").call::<Value>("", [work]).await
    };
    if let Err(error) = except(work.await)? {
        let text = "relay transport disconnect failed during drain";
        log_error(bot, FILE, "debug", text, &error).await?;
    }
    asleep
}

async fn tell_end(bot: &Live<'_>, line: &Live<'_>) -> Step<()> {
    if line.child("go_idle").await?.is_none() {
        return Ok(());
    }
    let limit = own(bot, "_RELAY_GO_IDLE_ON_DISCONNECT_TIMEOUT_S");
    let limit: Value = limit.field("").await?;
    let work = line.call_named::<Value>("go_idle", (), json!({"timeout_s": limit}));
    if let Err(error) = except(work.await)? {
        let text = "relay going_idle failed during drain";
        log_error(bot, FILE, "debug", text, &error).await?;
    }
    Ok(())
}

/// Stops or allows new calls to the connector. The result is whether it worked.
async fn switch(bot: &Live<'_>, method: &str) -> Step<bool> {
    let path = format!("_transport.{method}");
    if bot.child(&path).await?.is_none() {
        return Ok(false);
    }
    if let Err(error) = except(bot.call::<Value>(&path, ()).await)? {
        let text = format!("relay {method} failed");
        log_error(bot, FILE, "debug", &text, &error).await?;
        return Ok(false);
    }
    Ok(true)
}
