//! The connection to the server, over which the news comes.
//!
//! The bot signs a word of the server and then asks for the events of each channel. Every some minutes it looks for new
//! private chats too, because not every server tells about them. When the connection ends, it opens a new one.

use chrono::Utc;
use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{
    MODULE, app,
    channels::{MOST_EVENTS, channels, memory_of, time_of},
    incoming::KINDS,
    own, task,
};
use crate::gateway::{
    address::Address,
    commands::step::{Step, except, is_a, log_error, new},
    python::{is_true, json_dumps_compact, parse, str_of, strip},
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        values::{Object, Plain, Set, Tuple},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.buzz.adapter:BuzzAdapter._websocket_url",
        &["relay_url"],
        |call| address_of(&call.need::<String>("relay_url")?).map(Answer::result),
    ),
    task!("_consume_ws_read_task", |any| async {
        let task = any.given("task");
        if !task.says("cancelled", ()).await? {
            except(task.make("exception", ()).await)?.ok();
        }
        Ok(())
    }),
    app!("_start_websocket", |bot| async { start(bot).await }),
    app!("_authenticate_websocket", |bot| async {
        log_in(bot, &bot.given("websocket")).await
    }),
    app!("_send_req", |any,
                       subscription_id: String,
                       request_filter: Plain| async {
        send(
            &any.given("websocket"),
            &json!(["REQ", subscription_id, request_filter.0]),
        )
        .await
    }),
    app!(
        "_send_channel_subscription",
        |bot, subscription_id: String, channel_id: String| async {
            let state = memory_of(bot, &channel_id).await?;
            let mut last = Value::Null;
            if let Some(state) = state {
                last = state.call("get", ["last_ts"]).await?;
            }
            let last = last.as_i64().unwrap_or_default();
            let mut wish = json!({"kinds": KINDS, "#h": [channel_id]});
            if last == 0 {
                // The bot found this chat a moment ago, so all of it is new. The first message made the chat.
                wish["limit"] = json!(MOST_EVENTS);
            } else {
                // The bot knows the ids of the events of this second.
                wish["since"] = json!((last - 1).max(0));
            }
            bot.call::<Value>(
                "_send_req",
                (bot.given("websocket"), subscription_id, Plain(wish)),
            )
            .await
        }
    ),
    app!("_subscribe_websocket", |bot| async {
        subscribe(bot, &bot.given("websocket")).await
    }),
    app!("_rediscover_and_subscribe", |bot| async {
        let (socket, subscriptions) = (bot.given("websocket"), bot.given("subscriptions"));
        let before = channels(bot).await?;
        bot.call_named::<Value>("_discover_dms", (), json!({"seed": false}))
            .await?;
        for channel in channels(bot).await? {
            if before.contains(&channel) {
                continue;
            }
            let name = format!("hermes-buzz-dm-{}", subscriptions.length().await?);
            subscriptions.put("", &name, &channel).await?;
            bot.call::<Value>("_send_channel_subscription", (&socket, name, &channel))
                .await?;
            tracing::info!("Buzz: subscribed to new conversation {channel}");
        }
        Ok(())
    }),
    app!("_ws_discovery_loop", |bot| async {
        look_for_chats(bot).await
    }),
    app!("_websocket_loop", |bot| async { stay(bot).await }),
    app!("_ws_read_loop", |bot| async { read_all(bot).await }),
    app!("_handle_ws_message", |bot, message: Plain| async {
        let Plain(Value::Array(message)) = message else {
            return Ok(());
        };
        take(bot, &message).await
    }),
];

/// The address of the connection. `None` is an address that Python refuses.
fn address_of(server: &str) -> Option<Result<String, HermesError>> {
    let url = Address::parse(strip(server))?;
    let scheme = match url.scheme.as_str() {
        "http" | "ws" => "ws",
        "https" | "wss" => "wss",
        _ => "",
    };
    if scheme.is_empty() || url.place.is_empty() {
        let text = "Buzz relay URL must use http(s) or ws(s)";
        return Some(Err(HermesError::new("builtins:ValueError", text)));
    }
    let query = if url.query.is_empty() {
        String::new()
    } else {
        format!("?{}", url.query)
    };
    Some(Ok(format!("{scheme}://{}{}{query}", url.place, url.path)))
}

/// The kind of an event that says that somebody is in a chat now.
const MEMBERSHIP: i64 = 44100;
/// The name of the subscription to these events.
const MEMBERSHIPS: &str = "hermes-buzz-membership";
/// The longest time between two attempts to connect, in seconds.
const LONGEST_WAIT: f64 = 30.0;

/// Something is wrong with the connection. The bot opens a new one.
fn broken(text: impl Into<String>) -> HermesError {
    HermesError::new("builtins:ConnectionError", text.into())
}

async fn send(socket: &Live<'_>, message: &Value) -> Step<()> {
    socket
        .call("send", [json_dumps_compact(message).unwrap_or_default()])
        .await
}

/// Opens the connection. `false` means that it did not work in time.
async fn start(bot: &Live<'_>) -> Step<bool> {
    let ready = async {
        bot.other("importlib:import_module")
            .part_of("", ["websockets"])
            .await?;
        bot.call::<Value>("_websocket_url", ()).await
    };
    if let Err(error) = except(ready.await)? {
        tracing::info!(
            "Buzz: WebSocket transport unavailable ({}); falling back to polling",
            error.text()
        );
        return Ok(false);
    }
    bot.set("_ws_ready", new("asyncio:Event", json!([]), json!({})))
        .await?;
    bot.set("_membership_since", Utc::now().timestamp()).await?;
    let work = bot.later("_websocket_loop", ()).await?;
    let task = own(bot, "asyncio.create_task").later("", [work]).await?;
    bot.set("_ws_task", &task).await?;
    let limit: f64 = own(bot, "_WS_AUTH_TIMEOUT").field("").await?;
    let is_open = bot.later("_ws_ready.wait", ()).await?;
    let wait = own(bot, "asyncio.wait_for");
    match wait
        .call_named::<Value>("", [is_open], json!({"timeout": limit + 5.0}))
        .await
    {
        Err(error) if error.is("builtins:TimeoutError") => {
            tracing::warn!("Buzz: WebSocket did not authenticate in time");
            own(bot, "cancel_task").call::<Value>("", [task]).await?;
            bot.set("_ws_task", Value::Null).await?;
            Ok(false)
        }
        opened => opened.map(|_| true),
    }
}

/// The next message of the server during the login.
async fn answer(bot: &Live<'_>, socket: &Live<'_>) -> Step<Vec<Value>> {
    let frame = socket.later("recv", ()).await?;
    let limit = json!({"timeout": Object::name("plugins.platforms.buzz.adapter:_WS_AUTH_TIMEOUT")});
    let frame: Value = own(bot, "asyncio.wait_for")
        .call_named("", [frame], limit)
        .await?;
    let known = frame.as_str().and_then(|text| parse(text).ok());
    let message = match known {
        Some(message) => message,
        None => bot.other("json:loads").call::<Plain>("", [frame]).await?.0,
    };
    Ok(match message {
        Value::Array(message) => message,
        _ => Vec::new(),
    })
}

/// Signs the word of the server with the key of the bot (NIP-42). The answer has the mark of the owner too, if there is
/// one.
async fn log_in(bot: &Live<'_>, socket: &Live<'_>) -> Step<()> {
    let message = answer(bot, socket).await?;
    let challenge = match message.as_slice() {
        [kind, challenge, ..] if kind == "AUTH" => str_of(challenge),
        _ => return Err(broken("Buzz relay did not send a NIP-42 AUTH challenge")),
    };
    let mut owner: Option<Value> = bot.known_field("_auth_tag").await?;
    owner = owner.filter(is_true);
    if owner.is_none() {
        let extra: Option<Value> = bot.known_field("_extra").await?;
        owner = match own(bot, "_resolve_auth_tag")
            .call::<Value>("", [extra])
            .await
        {
            Err(error) if is_a(bot, &error, &["builtins:ValueError"]).await? => None,
            tag => Some(tag?),
        };
    }
    let named = json!({
        "private_key": bot.field::<Value>("_private_key").await?,
        "challenge": challenge,
        "relay_url": bot.call::<Value>("_websocket_url", ()).await?,
        "auth_tag_json": owner.unwrap_or_else(|| json!("")),
    });
    let Plain(event) = own(bot, "_nostr_auth.build_auth_event")
        .call_named("", (), named)
        .await?;
    send(socket, &json!(["AUTH", event])).await?;
    loop {
        let message = answer(bot, socket).await?;
        let Some(kind) = message.first() else {
            continue;
        };
        if kind == "OK" && message.len() >= 4 && message[1] == event["id"] {
            if message[2] == true {
                return Ok(());
            }
            return Err(broken(format!(
                "Buzz WebSocket AUTH rejected: {}",
                str_of(&message[3])
            )));
        }
        if kind == "NOTICE" || kind == "CLOSED" {
            let reason = message[1..]
                .last()
                .map_or_else(|| "authentication failed".to_owned(), str_of);
            return Err(broken(format!("Buzz WebSocket AUTH failed: {reason}")));
        }
    }
}

/// Asks for the events of each channel, and for the news that the bot is in a new chat. The answer has the channel of each
/// subscription.
async fn subscribe(bot: &Live<'_>, socket: &Live<'_>) -> Step<Map<String, Value>> {
    let mut all = Map::new();
    let Set { items: closed, .. }: Set<Value> = bot.field("_restricted_channels").await?;
    for (index, channel) in channels(bot).await?.into_iter().enumerate() {
        if closed.iter().any(|closed| *closed == channel) {
            continue;
        }
        let name = format!("hermes-buzz-{index}");
        all.insert(name.clone(), json!(channel));
        bot.call::<Value>("_send_channel_subscription", (socket, name, channel))
            .await?;
    }
    let me: Value = bot.field("_self_pubkey").await?;
    if is_true(&me) {
        let since = (bot.field::<i64>("_membership_since").await? - 1).max(0);
        let wish = json!({"kinds": [MEMBERSHIP], "#p": [me], "since": since});
        bot.call::<Value>("_send_req", (socket, MEMBERSHIPS, Plain(wish)))
            .await?;
        all.insert(MEMBERSHIPS.to_owned(), Value::Null);
    }
    Ok(all)
}

/// Looks for new chats, again and again. A problem waits for the next time. But a connection that is closed must end.
async fn look_for_chats(bot: &Live<'_>) -> Step<()> {
    let (socket, subscriptions) = (bot.given("websocket"), bot.given("subscriptions"));
    let rounds: f64 = own(bot, "_DM_DISCOVERY_EVERY").field("").await?;
    let shortest: f64 = own(bot, "_MIN_POLL_INTERVAL").field("").await?;
    let wait = (bot.field::<f64>("poll_interval").await? * rounds).max(shortest);
    loop {
        own(bot, "asyncio.sleep").call::<Value>("", [wait]).await?;
        let done = bot
            .call::<Value>("_rediscover_and_subscribe", (&socket, &subscriptions))
            .await;
        if let Err(error) = except(done)? {
            if is_a(bot, &error, &["websockets.exceptions:ConnectionClosed"]).await? {
                return Err(error);
            }
            log_error(
                bot,
                MODULE,
                "warning",
                "Buzz: WebSocket discovery sweep failed",
                &error,
            )
            .await?;
        }
    }
}

/// How the last connections went.
struct Luck {
    /// The time before the next attempt, in seconds.
    wait: f64,
    /// Whether the health check of the gateway knows that there is no connection.
    is_lost: bool,
}

/// Holds a connection. When it ends, the bot opens a new one.
async fn stay(bot: &Live<'_>) -> Step<()> {
    let mut luck = Luck {
        wait: 1.0,
        is_lost: false,
    };
    loop {
        let Err(error) = except(connect(bot, &mut luck).await)? else {
            continue;
        };
        if !luck.is_lost {
            luck.is_lost = true;
            bot.call::<Value>("_mark_degraded", ()).await?;
        }
        tracing::warn!(
            "Buzz: WebSocket disconnected; retrying in {:.1}s: {}",
            luck.wait,
            error.text()
        );
        own(bot, "asyncio.sleep")
            .call::<Value>("", [luck.wait])
            .await?;
        luck.wait = (luck.wait * 2.0).min(LONGEST_WAIT);
    }
}

/// One connection, from its start to its end.
async fn connect(bot: &Live<'_>, luck: &mut Luck) -> Step<()> {
    let url: Value = bot.call("_websocket_url", ()).await?;
    let named = json!({
        "open_timeout": Object::name("plugins.platforms.buzz.adapter:_WS_AUTH_TIMEOUT"),
        "close_timeout": 5, "ping_interval": 20, "ping_timeout": 20, "max_size": 2_000_000,
        // The new and the old kind of addresses run a race.
        "happy_eyeballs_delay": 0.25,
    });
    let scope = bot
        .other("websockets:connect")
        .open("", [url], named)
        .await?;
    let work = async {
        let socket = scope.object()?;
        bot.call::<Value>("_authenticate_websocket", [&socket])
            .await?;
        let subscriptions = bot.part_of("_subscribe_websocket", [&socket]).await?;
        if let Some(ready) = bot.child("_ws_ready").await? {
            ready.call::<Value>("set", ()).await?;
        }
        if luck.is_lost {
            luck.is_lost = false;
            bot.call::<Value>("_mark_connected", ()).await?;
        }
        luck.wait = 1.0;
        listen(bot, &socket, &subscriptions).await
    };
    let done = work.await;
    scope.leave(done).await
}

/// Reads the news and looks for new chats at the same time. The first one that sees the end of the connection ends both.
async fn listen(bot: &Live<'_>, socket: &Live<'_>, subscriptions: &Live<'_>) -> Step<()> {
    let start = own(bot, "asyncio.create_task");
    let mut tasks = Vec::new();
    for method in ["_ws_read_loop", "_ws_discovery_loop"] {
        let work = bot.later(method, (socket, subscriptions)).await?;
        tasks.extend(start.later("", [work]).await?);
    }
    let work = async {
        let first = json!({"return_when": Object::name("asyncio:FIRST_COMPLETED")});
        let both = Set {
            items: tasks.iter().collect(),
            is_frozen: false,
        };
        let done = own(bot, "asyncio.wait")
            .part_of_named("", [both], first)
            .await?;
        let Some(done) = done.item(0).await? else {
            return Ok(());
        };
        for task in done.items().await? {
            task.call::<Value>("result", ()).await?;
        }
        Ok(())
    };
    let done = work.await;
    for task in &tasks {
        task.call::<Value>("cancel", ()).await?;
    }
    own(bot, "asyncio.gather")
        .call_named::<IgnoredAny>("", &tasks, json!({"return_exceptions": true}))
        .await?;
    done
}

/// Reads what the server sends. It ends only with an error.
async fn read_all(bot: &Live<'_>) -> Step<()> {
    let (socket, subscriptions) = (bot.given("websocket"), bot.given("subscriptions"));
    let frames = socket.part_of("__aiter__", ()).await?;
    loop {
        let frame = match next(bot, &frames).await {
            Err(error) if error.is("builtins:StopAsyncIteration") => {
                return Err(broken("relay closed the WebSocket"));
            }
            frame => frame?,
        };
        let message = match frame.as_str().map(parse) {
            Some(Ok(Value::Array(message))) if !message.is_empty() => json!(Plain(message.into())),
            Some(Ok(_)) => continue,
            // Python knows more kinds of text than JSON has, and it can say what is wrong.
            _ => match bot.other("json:loads").make("", [frame]).await {
                Err(error)
                    if is_a(bot, &error, &["builtins:ValueError", "builtins:TypeError"])
                        .await? =>
                {
                    tracing::warn!("Buzz: ignoring malformed WebSocket frame");
                    continue;
                }
                Err(error) => return Err(error),
                Ok(Some(message))
                    if message.is_one_of(&["builtins:list"]).await?
                        && message.is_true().await? =>
                {
                    json!(message)
                }
                Ok(_) => continue,
            },
        };
        bot.call::<Value>("_handle_ws_message", (&socket, &subscriptions, message))
            .await?;
    }
}

/// The next text of the server. A connection can die without a word, and then this ends with an error. The wait cannot
/// always stop at that moment, so the bot leaves it alone.
async fn next(bot: &Live<'_>, frames: &Live<'_>) -> Step<Value> {
    let frame = frames.later("__anext__", ()).await?;
    let task = own(bot, "asyncio.ensure_future").later("", [frame]).await?;
    let task = task.ok_or_else(|| broken("the read did not start"))?;
    let work = async {
        let longest: f64 = own(bot, "_WS_READ_IDLE_TIMEOUT").field("").await?;
        let limit =
            json!({"timeout": longest, "return_when": Object::name("asyncio:FIRST_COMPLETED")});
        let both = Set {
            items: vec![&task],
            is_frozen: false,
        };
        let done = own(bot, "asyncio.wait")
            .call_named("", [both], limit)
            .await?;
        let Tuple { items: (done, _) }: Tuple<(Set<Value>, IgnoredAny)> = done;
        if done.items.is_empty() {
            let text = format!(
                "no WebSocket frame for {longest:.0}s; assuming the connection went silent"
            );
            return Err(broken(text));
        }
        task.call("result", ()).await
    };
    let frame = work.await;
    if frame.is_err() && !task.says("done", ()).await? {
        task.call::<Value>("cancel", ()).await?;
        task.call::<Value>("add_done_callback", [own(bot, "_consume_ws_read_task")])
            .await?;
    }
    frame
}

/// Does what a message of the server asks for.
async fn take(bot: &Live<'_>, message: &[Value]) -> Step<()> {
    let subscriptions = bot.given("subscriptions");
    match message {
        [kind, name, event, ..] if kind == "EVENT" => {
            if !event.is_object() {
                return Ok(());
            }
            let name = str_of(name);
            if name == MEMBERSHIPS {
                let since: i64 = bot.field("_membership_since").await?;
                bot.set("_membership_since", since.max(time_of(event)?))
                    .await?;
                let args = (bot.given("websocket"), subscriptions);
                return bot.call("_rediscover_and_subscribe", args).await;
            }
            let channel: Value = subscriptions.call("get", [name]).await?;
            let Some(channel) = channel.as_str().filter(|channel| !channel.is_empty()) else {
                return Ok(());
            };
            if let Some(state) = memory_of(bot, channel).await? {
                bot.call::<Value>("_handle_events", (channel, state, [Plain(event.clone())]))
                    .await?;
            }
        }
        [kind, rest @ ..] if kind == "CLOSED" => {
            let reason = match rest {
                [_, .., reason] => str_of(reason),
                _ => "subscription closed".to_owned(),
            };
            let name = rest.first().map_or_default(str_of);
            let channel: Value = subscriptions.call("get", [&name]).await?;
            let is_refused = ["restricted", "not a channel member", "auth-required"];
            let is_refused = is_refused
                .iter()
                .any(|word| reason.to_lowercase().contains(word));
            let Some(channel) = channel
                .as_str()
                .filter(|channel| is_refused && !channel.is_empty())
            else {
                return Err(broken(reason));
            };
            // The server will not change its mind, and a new connection would end the same way.
            tracing::warn!(
                "Buzz: relay permanently rejected channel {channel} ({reason}) — removing from watch list"
            );
            bot.call::<Value>("_restricted_channels.add", [channel])
                .await?;
            subscriptions.call::<Value>("__delitem__", [&name]).await?;
            bot.call::<IgnoredAny>("_channel_state.pop", (channel, Value::Null))
                .await?;
        }
        [kind, .., text] if kind == "NOTICE" => {
            tracing::warn!("Buzz: relay notice: {}", str_of(text));
        }
        [kind] if kind == "NOTICE" => tracing::warn!("Buzz: relay notice: NOTICE"),
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_connection_has_its_own_kind_of_address() {
        let url = |text| address_of(text).and_then(Result::ok);
        assert_eq!(
            url(" https://a.b/c?d=1#e ").as_deref(),
            Some("wss://a.b/c?d=1")
        );
        assert_eq!(url("ws://a.b:3").as_deref(), Some("ws://a.b:3"));
        assert_eq!(url("ftp://a.b"), None);
        assert_eq!(url("https:///c"), None);
        assert!(address_of("ftp://a.b").is_some_and(|url| url.is_err()));
    }
}
