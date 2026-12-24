//! Small parts of the relay: the state without a secret, the files in a message, the numbers that the connector needs
//! to find a chat, and what a chat app can do.

use serde_json::{Map, Value, json};

use crate::gateway::{
    commands::step::{Step, except, log_error},
    python::{is_true, number, str_of},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Truth, Tuple},
    },
};

const ADAPTER: &str = "gateway.relay.adapter";
const NOT_FOUND: &str = "[The user sent an attachment (file) that could not be retrieved.]";
/// The most letters of a message when the connector does not say it.
const LETTERS: i64 = 4096;
/// What each connector can do, also an old one that sends no list.
const OLD_ORDERS: [&str; 4] = ["send", "edit", "typing", "follow_up"];

macro_rules! login {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("gateway.relay.adapter_auth:RelayAuthLifecycleMixin.", $name),
            |call $(, $param: $type)*| async move {
                let $bot = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    login!("_await_relay_credentials", |bot| async {
        let why: String = bot.function("builtins:str", [bot.given("exc")]).await?;
        let args = ("relay_credentials_missing", why);
        bot.call_named::<Value>("_set_fatal_error", args, json!({"retryable": true}))
            .await?;
        Ok(false)
    }),
    login!("_start_revocation_monitor", |bot| async {
        if let Some(task) = bot.child("_revocation_monitor").await?
            && !task.call::<Truth>("done", ()).await?.0
        {
            return Ok(());
        }
        let work = bot.later("_watch_for_revocation", ()).await?;
        let named = json!({"name": "relay-revocation-monitor"});
        let start = bot.other("gateway.relay.adapter_auth:asyncio");
        let task = match start.later_named("create_task", [work], named).await {
            // Without a loop there is nothing to watch.
            Err(error) if error.is("builtins:RuntimeError") => None,
            task => task?,
        };
        bot.set("_revocation_monitor", task).await
    }),
    login!(
        "_watch_for_revocation",
        |bot, poll_interval_s: Value| async {
            let Some(line) = bot.child("_transport").await? else {
                return Ok(());
            };
            loop {
                let is_refused = line.known_field::<Truth>("auth_revoked").await?;
                if is_refused.is_some_and(|is_refused| is_refused.0) {
                    break;
                }
                let sleep = "gateway.relay.adapter_auth:asyncio.sleep";
                bot.function::<Value>(sleep, [&poll_interval_s]).await?;
            }
            tracing::warn!(
                "relay credential revoked (opt-out) — marking the relay adapter disabled"
            );
            let why = "Relay disabled (opted out — recreate the instance to re-enable)";
            let named = json!({"retryable": false});
            bot.call_named::<Value>("_set_fatal_error", ("relay_disabled", why), named)
                .await?;
            if let Err(error) = except(bot.call::<Value>("_notify_fatal_error", ()).await)? {
                let text = "relay revocation fatal-error notify failed";
                log_error(bot, ADAPTER, "debug", text, &error).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.relay.adapter_inbound_media:localize_inbound_media",
        |call| async {
            let event = Live::argument(call, "event");
            if let Err(error) = except(fetch(&event).await)? {
                let text = "relay inbound media localization failed";
                let module = "gateway.relay.adapter_inbound_media";
                log_error(&event, module, "debug", text, &error).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.relay.adapter_routing:with_cached_scope",
        |call, chat_id: Value, metadata: Option<Map<String, Value>>, platform: Option<String>| async move {
            let bot = Live::argument(call, "adapter");
            let known = metadata.unwrap_or_default();
            with_scope(&bot, &str_of(&chat_id), known, platform.as_deref()).await
        }
    ),
    plain!(
        "gateway.relay.descriptor:CapabilityDescriptor.supports_op",
        &["supported_ops"],
        |call, op: String| {
            let orders: Tuple<Vec<String>> = call.need("supported_ops")?;
            if orders.items.is_empty() {
                OLD_ORDERS.contains(&op.as_str())
            } else {
                orders.items.contains(&op)
            }
        }
    ),
    flow!(
        "gateway.relay.descriptor:CapabilityDescriptor.from_json",
        |call, data: Value| async {
            let class = Live::argument(call, "cls");
            let raw: Map<String, Value> = class.function("json:loads", [data]).await?;
            let names: Vec<String> = class
                .function("builtins:list", [class.part("__dataclass_fields__").await?])
                .await?;
            let known = raw.into_iter().filter(|(name, _)| names.contains(name));
            let mut known: Map<String, Value> = known.collect();
            if let Some(count) = known.get_mut("max_message_length")
                && !limit_of(count).is_some_and(|count| count >= 1.0)
            {
                *count = json!(LETTERS);
            }
            if let Some(orders) = known.get_mut("supported_ops") {
                let all = orders.as_array().into_iter().flatten();
                let all = all.filter(|order| order.as_str().is_some_and(|order| !order.is_empty()));
                *orders = json!(Tuple {
                    items: all.cloned().collect::<Vec<_>>(),
                });
            }
            class.part_of_named("", (), Value::Object(known)).await
        }
    ),
];

/// Adds what the connector needs to find the owner of the chat: the server, the person and the profile.
pub(super) async fn with_scope(
    bot: &Live<'_>,
    chat: &str,
    mut known: Map<String, Value>,
    app: Option<&str>,
) -> Step<Map<String, Value>> {
    let is_missing = |known: &Map<String, Value>, key: &str| !known.get(key).is_some_and(is_true);
    for (key, chats) in [
        ("scope_id", "_scope_by_chat"),
        ("user_id", "_dm_user_by_chat"),
        ("profile", "_profile_by_chat"),
    ] {
        if !is_missing(&known, key) {
            continue;
        }
        let value: Value = match bot.call(&format!("{chats}.get"), [chat]).await {
            // A test makes an adapter without this field.
            Err(error) if key == "profile" && error.is("builtins:AttributeError") => continue,
            value => value?,
        };
        if is_true(&value) {
            known.insert(key.to_owned(), value);
        }
    }
    if is_missing(&known, "user_id") && app == Some("telegram") {
        // The number of a private chat in Telegram is the number of the person.
        let ask = "gateway.relay.adapter_routing:looks_like_telegram_private_chat_id";
        if bot.function::<Truth>(ask, [chat]).await?.0 {
            known.insert("user_id".to_owned(), json!(chat));
        }
    }
    Ok(known)
}

/// `int(value)` for a value of JSON.
fn limit_of(value: &Value) -> Option<f64> {
    match value {
        Value::String(text) => {
            let text = crate::gateway::python::strip(text);
            text.replace('_', "").parse::<i64>().ok()?;
            text.replace('_', "").parse().ok()
        }
        value => number(value).map(f64::trunc),
    }
}

/// The values in a list of the message. It can be missing.
async fn list(event: &Live<'_>, name: &str) -> Step<Vec<Value>> {
    match event.child(name).await? {
        Some(list) => event.function("builtins:list", [list]).await,
        None => Ok(Vec::new()),
    }
}

/// Gets the files of a message from the connector. The other parts of Hermes want them on this computer.
async fn fetch(event: &Live<'_>) -> Step<()> {
    let urls = list(event, "media_urls").await?;
    if urls.is_empty() {
        return Ok(());
    }
    let types = list(event, "media_types").await?;
    let names = list(event, "media_filenames").await?;
    let flags = "gateway.relay.adapter_inbound_media:pad_inline_flags";
    let flags: Vec<Value> = event.function(flags, [event]).await?;
    let client = event.given("get_media_client").make("", ()).await?;
    let mut files: [Vec<Value>; 4] = Default::default();
    let of = |list: &[Value], index: usize| list.get(index).cloned().unwrap_or_else(|| json!(""));
    for (index, (url, flag)) in urls.iter().zip(flags).enumerate() {
        let Some(address) = url.as_str().filter(|url| !url.is_empty()) else {
            continue;
        };
        let (kind, mut name) = (of(&types, index), of(&names, index));
        let mut place = url.clone();
        if let Some(client) = &client {
            let asked = json!({"suggested_name": Some(&name).filter(|name| is_true(name))});
            let file: Option<Tuple<(Value, Value)>> = client
                .call_named("download_with_name", [address], asked)
                .await?;
            match file {
                Some(file) => (place, name) = file.items,
                // An address in the internet is still good. One of the connector is not.
                None if client
                    .call::<Truth>("is_relay_media_url", [address])
                    .await?
                    .0 =>
                {
                    continue;
                }
                None => {}
            }
        } else if address.contains("/relay/media/") {
            continue;
        }
        for (list, value) in files.iter_mut().zip([place, kind, name, flag]) {
            list.push(value);
        }
    }
    let had_flags = match event.child("media_text_inlined").await? {
        Some(flags) => flags.is_true().await?,
        None => false,
    };
    let missing = urls.len() - files[0].len();
    let [places, kinds, names, flags] = files;
    event.set("media_urls", places).await?;
    event.set("media_types", kinds).await?;
    event.set("media_filenames", names).await?;
    // The saved message has this list, so a second try of an old message must give the same one.
    let flags = if had_flags { flags } else { Vec::new() };
    event.set("media_text_inlined", flags).await?;
    if missing > 0 {
        let text: Option<String> = event.field("text").await?;
        let text = text.filter(|text| !text.is_empty());
        let lines = text.as_deref().into_iter();
        let lines: Vec<_> = lines
            .chain(std::iter::repeat_n(NOT_FOUND, missing))
            .collect();
        event.set("text", lines.join("\n")).await?;
    }
    Ok(())
}
