//! Starts and stops the bot.

use serde_json::{Map, Value, json};

use super::{
    answers::{json_or, objects, problem},
    app,
    channels::named,
    names::npub,
    orders::{find_key, order},
    own,
};
use crate::gateway::{
    apps::kit::text_of,
    commands::step::{Step, except, is_a},
    python::{first_letters, is_true, str_of, strip},
    rules::{
        Rule,
        live::Live,
        values::{Plain, Set, Truth, Tuple},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    app!(
        "_connect_failed",
        |bot,
         code: String,
         detail: Value,
         log: Value,
         log_args: Tuple<Vec<Value>>,
         retryable: bool| async {
            let mut line = vec![log];
            line.extend(log_args.items);
            own(bot, "logger").call::<Value>("error", line).await?;
            refuse(bot, &code, detail, retryable).await
        }
    ),
    app!("connect", |bot| async {
        match start(bot).await? {
            Ok(is_open) => Ok(is_open),
            Err(Stop {
                code,
                detail,
                line,
                may_try_again,
            }) => {
                tracing::error!("{line}");
                refuse(bot, code, detail.into(), may_try_again).await
            }
        }
    }),
    app!("disconnect", |bot| async {
        bot.call::<Value>("_mark_disconnected", ()).await?;
        except(bot.call::<Value>("_release_platform_lock", ()).await)?.ok();
        for field in ["_ws_task", "_poll_task"] {
            let task = bot.child(field).await?;
            own(bot, "cancel_task").call::<Value>("", [task]).await?;
            bot.set(field, Value::Null).await?;
        }
        bot.set("_channel_state", json!({})).await?;
        bot.set("_poll_count", 0).await
    }),
];

/// Why the bot cannot start.
struct Stop {
    code: &'static str,
    detail: String,
    /// The line for the log.
    line: String,
    may_try_again: bool,
}

/// A wrong setting.
fn setting(code: &'static str, detail: impl Into<String>, line: impl Into<String>) -> Stop {
    Stop {
        code,
        detail: detail.into(),
        line: line.into(),
        may_try_again: false,
    }
}

/// Tells the gateway about a problem. The answer is that there is no connection.
async fn refuse(bot: &Live<'_>, code: &str, detail: Value, may_try_again: bool) -> Step<bool> {
    let named = json!({"retryable": may_try_again});
    bot.call_named::<Value>("_set_fatal_error", (code, detail), named)
        .await?;
    Ok(false)
}

/// Whether the bot could start, or why not.
type Started<T> = Step<Result<T, Stop>>;

/// Runs an order that the start needs. The answer is a list.
async fn need(bot: &Live<'_>, args: Value, line: impl Fn(&str) -> String) -> Started<Value> {
    let done = order(bot, args).await?;
    if done.code == 0 {
        return Ok(Ok(json_or(bot, &done.text, json!([])).await?));
    }
    let detail = problem(bot, &done.errors, done.code, None).await?;
    let line = line(&detail);
    Ok(Err(Stop {
        code: "connect_failed",
        detail,
        line,
        may_try_again: done.code == 2,
    }))
}

async fn start(bot: &Live<'_>) -> Started<bool> {
    let server: String = bot.field("relay_url").await?;
    if server.is_empty() {
        let line = "Buzz: relay URL must be configured";
        return Ok(Err(setting(
            "config_missing",
            "BUZZ_RELAY_URL must be set",
            line,
        )));
    }
    if !bot.is_on("cli_path").await? {
        let line = "Buzz: buzz CLI binary not found (set BUZZ_CLI_PATH or put 'buzz' on PATH)";
        return Ok(Err(setting(
            "cli_missing",
            "buzz CLI binary not found",
            line,
        )));
    }
    match find_key(bot).await {
        Err(error) if is_a(bot, &error, &["builtins:ValueError"]).await? => {
            let detail = error.text();
            let line = format!("Buzz: invalid owner-auth configuration — {detail}");
            return Ok(Err(setting("config_invalid", detail, line)));
        }
        found => found?,
    }
    if !bot.is_on("_private_key").await? {
        let line = "Buzz: no private key (set BUZZ_PRIVATE_KEY or a credentials file)";
        return Ok(Err(setting(
            "config_missing",
            "BUZZ_PRIVATE_KEY must be set",
            line,
        )));
    }
    let failed =
        |detail: &str| format!("Buzz: failed to fetch own profile from {server} — {detail}");
    let people = match need(bot, json!(["users", "get"]), failed).await? {
        Ok(people) => people,
        Err(stop) => return Ok(Err(stop)),
    };
    let me = objects(&people).next();
    let id = text_of(me.and_then(|me| me.get("pubkey"))).to_lowercase();
    if id.is_empty() {
        return Ok(Err(Stop {
            code: "connect_failed",
            detail: "buzz users get returned no profile".to_owned(),
            line: "Buzz: 'users get' returned no profile — is the key a member of this community?"
                .to_owned(),
            may_try_again: true,
        }));
    }
    let name = strip(&text_of(me.and_then(|me| me.get("display_name")))).to_owned();
    bot.set("_self_pubkey", &id).await?;
    bot.set("_display_name", &name).await?;
    let npub = npub(&id).unwrap_or_default();
    bot.set("_self_npub", &npub).await?;
    // With two bots of one identity, each message would get two answers.
    let place = format!("Buzz identity {}… on {server}", first_letters(&id, 8));
    let lock = ("buzz", format!("{server}:{id}"), place);
    if !bot.call::<Truth>("_acquire_platform_lock", lock).await?.0 {
        return Ok(Ok(false));
    }
    if let Err(stop) = read_channels(bot).await? {
        return Ok(Err(stop));
    }
    let Some(way) = open(bot).await? else {
        return Ok(Ok(false));
    };
    bot.call::<Value>("_mark_connected", ()).await?;
    let name = if name.is_empty() {
        first_letters(&npub, 16)
    } else {
        &name
    };
    let count = bot.part("_channel_state").await?.length().await?;
    let wait = if way == "websocket" {
        String::new()
    } else {
        format!(
            ", poll interval {:.1}s",
            bot.field::<f64>("poll_interval").await?
        )
    };
    tracing::info!(
        "Buzz: connected to {server} as {name}, watching {count} channel(s) via {way}{wait}"
    );
    bot.call::<Value>("_wire_plugin_handlers", [Value::Null])
        .await?;
    Ok(Ok(true))
}

/// Finds the channels and begins to read those that the settings name, or all of them.
async fn read_channels(bot: &Live<'_>) -> Started<()> {
    let failed = |detail: &str| format!("Buzz: failed to list channels — {detail}");
    let channels = match need(bot, json!(["channels", "list"]), failed).await? {
        Ok(channels) => channels,
        Err(stop) => return Ok(Err(stop)),
    };
    let (names, about) = named(&channels);
    let mut wanted: Vec<Value> = bot.field("channels").await?;
    if wanted.is_empty() {
        wanted = names.keys().cloned().map(Value::from).collect();
    }
    let plain = |map: Map<String, Value>| Plain(map.into());
    bot.set("_channel_names", plain(names)).await?;
    bot.call::<Value>("_channel_meta.update", [plain(about)])
        .await?;
    if wanted.is_empty() {
        let line = "Buzz: no channels to watch (configure BUZZ_CHANNELS or join a channel)";
        return Ok(Err(setting(
            "config_missing",
            "no Buzz channels to watch",
            line,
        )));
    }
    bot.call::<Value>("_load_cursors", ()).await?;
    let Set { items: closed, .. }: Set<Value> = bot.field("_restricted_channels").await?;
    for channel in wanted {
        if closed.contains(&channel) {
            let channel = str_of(&channel);
            tracing::debug!(
                "Buzz: skipping restricted channel {channel} (relay rejected subscription)"
            );
            continue;
        }
        bot.call_named::<Value>("_seed_channel", [channel], json!({"chat_type": "group"}))
            .await?;
    }
    bot.call_named::<Value>("_discover_dms", (), json!({"seed": true}))
        .await?;
    bot.call::<Value>("_save_cursors", ()).await?;
    Ok(Ok(()))
}

/// Opens the way for news: the connection to the server, or else the bot asks again and again. `None` means that the
/// settings want only the connection, and that it did not open.
async fn open(bot: &Live<'_>) -> Step<Option<&'static str>> {
    let way: String = bot.field("transport").await?;
    if way == "auto" || way == "websocket" {
        if is_true(&bot.call("_start_websocket", ()).await?) {
            return Ok(Some("websocket"));
        }
        if way == "websocket" {
            let detail = "Buzz WebSocket transport did not authenticate (transport=websocket)";
            refuse(bot, "ws_auth_failed", detail.into(), true).await?;
            bot.call::<Value>("disconnect", ()).await?;
            return Ok(None);
        }
    }
    let work = bot.later("_poll_loop", ()).await?;
    let task = own(bot, "asyncio.create_task").later("", [work]).await?;
    bot.set("_poll_task", task).await?;
    Ok(Some("poll"))
}
