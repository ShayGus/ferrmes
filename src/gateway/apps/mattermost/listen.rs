//! The connection on which Mattermost tells the bot about new posts (WebSocket).

use serde_json::{Value, json};

use super::{app, own, seconds};
use crate::gateway::{
    commands::step::{Step, is_a},
    python::{NoValue, is_true, parse, str_of},
    rules::{HermesError, Rule, live::Live, values::Truth},
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    app!("connect", |bot| start(bot)),
    app!("disconnect", |bot| stop(bot)),
    app!("_ws_loop", |bot| keep(bot)),
    app!("_ws_connect_and_listen", |bot| listen(bot)),
];

const FIRST_WAIT: f64 = 2.0;
const LONGEST_WAIT: f64 = 60.0;
/// A part of each wait is random, so that not all bots come back at the same time.
const RANDOM_PART: f64 = 0.2;

async fn start(bot: &Live<'_>) -> Step<bool> {
    let (server, token): (Value, Value) =
        (bot.field("_base_url").await?, bot.field("_token").await?);
    if !is_true(&server) || !is_true(&token) {
        tracing::error!("Mattermost: URL or token not configured");
        return Ok(false);
    }
    let trust: Value = own(bot, "gateway_trust_env").call("", ()).await?;
    let named = json!({"timeout": seconds(30), "trust_env": trust});
    let session = bot
        .other("aiohttp:ClientSession")
        .part_of_named("", (), named)
        .await?;
    bot.set("_session", session).await?;
    bot.set("_closing", false).await?;
    let me: Value = bot.call("_api_get", ["users/me"]).await?;
    let Some(id) = me.get("id") else {
        tracing::error!(
            "Mattermost: failed to authenticate — check MATTERMOST_TOKEN and MATTERMOST_URL"
        );
        bot.call::<Value>("_session.close", ()).await?;
        return Ok(false);
    };
    let name = me.get("username").cloned().unwrap_or_else(|| json!(""));
    bot.set("_bot_user_id", id.clone()).await?;
    bot.set("_bot_username", name.clone()).await?;
    let (name, id, server) = (str_of(&name), str_of(id), str_of(&server));
    tracing::info!("Mattermost: authenticated as @{name} ({id}) on {server}");
    let work = bot.later("_ws_loop", ()).await?;
    let task = own(bot, "asyncio.create_task").later("", [work]).await?;
    bot.set("_ws_task", task).await?;
    bot.call::<Value>("_mark_connected", ()).await?;
    bot.call::<Value>("_wire_plugin_handlers", [Value::Null])
        .await?;
    Ok(true)
}

async fn stop(bot: &Live<'_>) -> Step<()> {
    bot.set("_closing", true).await?;
    let task = bot.child("_ws_task").await?;
    own(bot, "cancel_task").call::<Value>("", [task]).await?;
    if let Some(task) = bot.child("_reconnect_task").await?
        && !task.call::<Truth>("done", ()).await?.0
    {
        task.call::<Value>("cancel", ()).await?;
    }
    if let Some(connection) = bot.child("_ws").await? {
        connection.call::<Value>("close", ()).await?;
        bot.set("_ws", Value::Null).await?;
    }
    if let Some(session) = bot.child("_session").await?
        && !session.field::<Truth>("closed").await?.0
    {
        session.call::<Value>("close", ()).await?;
    }
    tracing::info!("Mattermost: disconnected");
    Ok(())
}

async fn is_closing(bot: &Live<'_>) -> Step<bool> {
    Ok(bot.field::<Truth>("_closing").await?.0)
}

/// Keeps the connection. After a problem it waits longer each time.
async fn keep(bot: &Live<'_>) -> Step<()> {
    let mut wait = FIRST_WAIT;
    while !is_closing(bot).await? {
        match bot.call::<Value>("_ws_connect_and_listen", ()).await {
            Ok(_) => wait = FIRST_WAIT,
            Err(error) if error.class_name() == "CancelledError" => return Ok(()),
            Err(error) if error.is_cancel() => return Err(error),
            Err(error) => {
                if is_closing(bot).await? || is_refused(bot, &error).await? {
                    return Ok(());
                }
                let error = error.text();
                tracing::warn!("Mattermost WS error: {error} — reconnecting in {wait:.0}s");
            }
        }
        if is_closing(bot).await? {
            return Ok(());
        }
        let random: f64 = bot.function("random:random", ()).await?;
        let time = wait + wait * RANDOM_PART * random;
        own(bot, "asyncio.sleep").call::<Value>("", [time]).await?;
        wait = LONGEST_WAIT.min(wait * 2.0);
    }
    Ok(())
}

/// Whether the server does not take the token. The gateway must know that, because a new try does not help.
async fn is_refused(bot: &Live<'_>, error: &HermesError) -> Step<bool> {
    if !is_a(bot, error, &["aiohttp:WSServerHandshakeError"]).await? {
        return Ok(false);
    }
    let Some(status @ (401 | 403)) = error.field("status").as_i64() else {
        return Ok(false);
    };
    tracing::error!("Mattermost WS auth failed (HTTP {status}) — stopping reconnect");
    let text = format!(
        "Mattermost WebSocket authentication rejected (HTTP {status}). The bot token is invalid, revoked, or lacks \
         permission — check MATTERMOST_TOKEN and the bot account in the System Console."
    );
    let named = json!({"retryable": false});
    bot.call_named::<Value>("_set_fatal_error", ("mattermost_auth_error", text), named)
        .await?;
    bot.call::<Value>("_notify_fatal_error", ()).await?;
    Ok(true)
}

/// The kind of a message on the connection, as `aiohttp` numbers them.
enum Kind {
    Text,
    End,
    Other,
}

impl Kind {
    fn of(kind: &Value) -> Self {
        let number = kind.get("v").unwrap_or(kind);
        match number.as_i64() {
            // Text and bytes.
            Some(1 | 2) => Self::Text,
            // The other side closes the connection, it is closed, or it is broken.
            Some(8 | 256..=258) => Self::End,
            _ => Self::Other,
        }
    }
}

/// One connection, from its start to its end.
async fn listen(bot: &Live<'_>) -> Step<()> {
    let (server, token): (String, Value) =
        (bot.field("_base_url").await?, bot.field("_token").await?);
    let server = server
        .strip_prefix("http")
        .map_or(server.clone(), |rest| format!("ws{rest}"));
    let url = format!("{server}/api/v4/websocket");
    tracing::info!("Mattermost: connecting to {url}");
    let named = json!({"heartbeat": 30.0});
    let connection = bot
        .part_of_named("_session.ws_connect", [url], named)
        .await?;
    bot.set("_ws", &connection).await?;
    let login = json!({"seq": 1, "action": "authentication_challenge", "data": {"token": token}});
    connection.call::<Value>("send_json", [login]).await?;
    tracing::info!("Mattermost: WebSocket connected and authenticated");
    let messages = connection.part_of("__aiter__", ()).await?;
    loop {
        let message = match messages.part_of("__anext__", ()).await {
            Err(error) if error.is("builtins:StopAsyncIteration") => return Ok(()),
            message => message?,
        };
        if is_closing(bot).await? {
            return Ok(());
        }
        let kind: Value = message.field("type").await?;
        match Kind::of(&kind) {
            Kind::Text => {
                let Some(event) = event_of(&message).await? else {
                    continue;
                };
                // Most messages say who types or who is there.
                let is_post = event.get("event").is_some_and(|name| name == "posted");
                if is_post || !event.is_object() {
                    bot.call::<Value>("_handle_ws_event", [event]).await?;
                }
            }
            Kind::End => {
                let name: Value = bot.function("builtins:str", [kind]).await?;
                tracing::info!("Mattermost: WebSocket closed ({})", str_of(&name));
                return Ok(());
            }
            Kind::Other => {}
        }
    }
}

/// The JSON of a message. `None` means that it is broken.
async fn event_of(message: &Live<'_>) -> Step<Option<Value>> {
    let data: Value = message.field("data").await?;
    if let Value::String(text) = &data {
        match parse(text) {
            Ok(event) => return Ok(Some(event)),
            Err(NoValue::Broken) => return Ok(None),
            Err(NoValue::OnlyPython) => {}
        }
    }
    let read: Step<Value> = message.function("json:loads", [data]).await;
    match read {
        Ok(event) => Ok(Some(event)),
        Err(error)
            if is_a(
                message,
                &error,
                &["json:JSONDecodeError", "builtins:TypeError"],
            )
            .await? =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_ends_the_connection_or_brings_a_text() {
        let kind = |number| json!({"$enum": "aiohttp._websocket.models:WSMsgType", "v": number});
        assert!(matches!(Kind::of(&kind(1)), Kind::Text));
        assert!(matches!(Kind::of(&kind(257)), Kind::End));
        assert!(matches!(Kind::of(&kind(9)), Kind::Other));
    }
}
