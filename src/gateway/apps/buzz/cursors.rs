//! How far the bot has read each channel, on the disk. After a new start it goes on from there, and so no message gets
//! lost that came while the gateway was off. It is `plugins/platforms/buzz/buzz_cursors.py` of Hermes.

use std::path::Path;

use serde_json::{Map, Value, json};

use crate::gateway::{
    apps::kit::{is_set, read_text, text_of},
    commands::step::{Step, except, log_error, read},
    python::{NoValue, parse, str_of, whole_number},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{HermesPath, Plain, Tuple},
    },
};

/// A method of the part of the bot that keeps these places.
macro_rules! cursor {
    ($name:literal, |$bot:ident| $work:expr) => {
        flow!(
            concat!(
                "plugins.platforms.buzz.buzz_cursors:BuzzCursorMixin.",
                $name
            ),
            |call| async move {
                let $bot = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.buzz.buzz_cursors:BuzzCursorMixin._cursor_path",
        |call| async { path(&Live::name(call, "hermes_constants:get_hermes_home")).await }
    ),
    cursor!("_load_cursors", |bot| load(bot)),
    cursor!("_cursor_payload", |bot| async {
        let mut channels = Map::new();
        let all = bot.part("_channel_state").await?;
        let ids: Vec<String> = all.function("builtins:list", [&all]).await?;
        for id in ids {
            let state = all.part_of("get", [&id]).await?;
            let (kind, time, seen) = place(&state).await?;
            let kind = Some(kind)
                .filter(|kind| !kind.is_empty())
                .unwrap_or_else(|| "group".to_owned());
            let list = match &seen {
                Some(seen) => json!(state.other("builtins:list").part_of("", [seen]).await?),
                None => json!([]),
            };
            channels.insert(
                id,
                json!({"chat_type": kind, "last_ts": time, "seen": list}),
            );
        }
        let (me, server) = owner(bot).await?;
        Ok(json!({"identity": me, "relay": server, "channels": channels}))
    }),
    cursor!("_save_cursors", |bot| async {
        let path: Value = bot.call("_cursor_path", ()).await?;
        let places = bot.part_of("_cursor_payload", ()).await?;
        bot.call::<Value>("_write_cursors", (path, places)).await?;
        Ok(())
    }),
    flow!(
        "plugins.platforms.buzz.buzz_cursors:BuzzCursorMixin._write_cursors",
        |call, path: HermesPath| async {
            let places = Live::argument(call, "payload");
            let write = places.other("utils:atomic_json_write");
            if let Err(error) = except(
                write
                    .call_named::<Value>("", (path, &places), json!({"indent": null}))
                    .await,
            )? {
                log_error(
                    &places,
                    MODULE,
                    "debug",
                    "Buzz: could not persist channel cursors",
                    &error,
                )
                .await?;
            }
            Ok(())
        }
    ),
    flow!(
        "plugins.platforms.buzz.buzz_cursors:BuzzCursorMixin._cursor_mark",
        |call| async {
            let (_, time, seen) = place(&Live::argument(call, "state")).await?;
            let (mut count, mut last) = (0, Value::Null);
            if let Some(seen) = seen {
                count = seen.length().await?;
                let back = seen.part_of("__reversed__", ()).await?;
                last = seen.function("builtins:next", (back, Value::Null)).await?;
            }
            Ok(Tuple {
                items: (time, count, last),
            })
        }
    ),
    cursor!("_cursor_writer", |bot| async {
        let places = bot.part_of("_cursor_payload", ()).await?;
        let number = bot.field::<i64>("_cursor_snapshots").await? + 1;
        bot.set("_cursor_snapshots", number).await?;
        let known = json!({"self": bot, "generation": number, "payload": places});
        bot.callback(PERSIST, known, &[]).await
    }),
    // A write can come later than a newer one, and then it does nothing. So the file never goes back.
    flow!(PERSIST, |call, generation: i64| async {
        let bot = Live::argument(call, "self");
        let work = async {
            if generation <= bot.field::<i64>("_cursor_written").await? {
                return Ok(());
            }
            bot.set("_cursor_written", generation).await?;
            let path: Value = bot.call("_cursor_path", ()).await?;
            let write = bot.part("_write_cursors").await?;
            let thread = bot.other("asyncio:to_thread");
            thread
                .call::<Value>("", (write, path, Live::argument(call, "payload")))
                .await?;
            Ok::<_, HermesError>(())
        };
        bot.hold("_cursor_write_lock", work).await
    }),
];

const MODULE: &str = "plugins.platforms.buzz.buzz_cursors";
const PERSIST: &str =
    "plugins.platforms.buzz.buzz_cursors:BuzzCursorMixin._cursor_writer.<locals>.persist";
/// The most events of a channel that the bot remembers.
pub(super) const MOST_SEEN: usize = 500;

async fn path(home: &Live<'_>) -> Step<HermesPath> {
    let home: HermesPath = home.call("", ()).await?;
    Ok(HermesPath {
        path: home.path.join("buzz").join("channel-cursors.json"),
    })
}

/// The bot and the server that the file belongs to. Two servers can have channels with the same id.
async fn owner(bot: &Live<'_>) -> Step<(Value, Value)> {
    let Tuple { items } = read(bot, &["_self_pubkey", "relay_url"]).await?;
    Ok(items)
}

/// The kind of a channel, the time of its last event, and the events that the bot knows. `None` is an empty list.
async fn place<'a>(state: &Live<'a>) -> Step<(String, i64, Option<Live<'a>>)> {
    let kind: Value = state.call("get", ["chat_type"]).await?;
    let time: Value = state.call("get", ["last_ts"]).await?;
    let time = if time.is_null() {
        0
    } else {
        whole_number(&time).unwrap_or_default()
    };
    let seen = state.make("get", ["seen"]).await?;
    let seen = match seen {
        Some(seen) if seen.is_true().await? => Some(seen),
        _ => None,
    };
    Ok((text_of(Some(&kind)), time, seen))
}

async fn load(bot: &Live<'_>) -> Step<()> {
    bot.set("_restored_cursors", json!({})).await?;
    let saved = async {
        let HermesPath { path }: HermesPath = bot.call("_cursor_path", ()).await?;
        saved(&path)
    };
    let saved = match except(saved.await)? {
        Ok(saved) => saved,
        Err(error) => {
            return log_error(
                bot,
                MODULE,
                "debug",
                "Buzz: could not read channel cursors",
                &error,
            )
            .await;
        }
    };
    let (me, server) = owner(bot).await?;
    if saved.get("identity") != Some(&me) || saved.get("relay") != Some(&server) {
        return Ok(());
    }
    let mut places = Map::new();
    for (id, entry) in saved
        .get("channels")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let Some(entry) = entry.as_object() else {
            continue;
        };
        let time = if is_set(entry, "last_ts") {
            whole_number(&entry["last_ts"])
        } else {
            Some(0)
        };
        let Some(time) = time else {
            continue;
        };
        let seen: Vec<_> = entry
            .get("seen")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(str_of)
            .collect();
        let seen = &seen[seen.len().saturating_sub(MOST_SEEN)..];
        let kind = text_of(entry.get("chat_type"));
        places.insert(
            id.clone(),
            json!({"chat_type": kind, "last_ts": time, "seen": seen}),
        );
    }
    bot.set("_restored_cursors", Plain(places.into())).await
}

/// The content of the file. A gateway that starts for the first time has none.
fn saved(path: &Path) -> Step<Value> {
    if !path.exists() {
        return Ok(Value::Null);
    }
    let text = read_text(path).map_err(|error| HermesError::os(&error))?;
    parse(&text).map_err(|problem| {
        let text = match problem {
            NoValue::Broken => "the file is no JSON",
            NoValue::OnlyPython => "the file has a value that is too large",
        };
        HermesError::new("builtins:ValueError", text)
    })
}
