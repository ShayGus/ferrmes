//! The way of an update from the library to the functions of Hermes.
//!
//! Telegram can send an update twice, when its last answer did not arrive. So Hermes keeps the numbers of the updates
//! that it served, also in a file. The updates of one chat, or of one topic, keep their order.

use std::{io::ErrorKind, path::PathBuf};

use serde_json::{Map, Value, json};

use super::{
    Done,
    batches::read,
    start::nested,
    tasks::{event_loop, is_running},
};
use crate::gateway::{
    delivery::caught,
    python::{is_exact, repr, str_of},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, for_python, inner, plain},
        values::{Dict, HermesPath, Object, Truth, Tuple, is_true},
    },
};

const MODULE: &str = "plugins.platforms.telegram.update_admission";
const RELEASE: &str = "plugins.platforms.telegram.update_admission:PerChatUpdateProcessor.do_process_update.<locals>.release";
/// The numbers of the updates that Hermes served, with the time of each one.
const SEEN: &str = "_seen_update_ids";
const IN_WORK: &str = "_inflight_update_ids";
/// The bots that have new numbers for their file.
const NEW: &str = "_update_receipts_dirty";
const READ: &str = "_update_receipts_loaded";
const WRITER: &str = "_update_receipt_flush";
const COMPLETIONS: &str = "_claim_completions";
/// The update that is in work in this task.
const NOW: &str = "_current_claim";

/// A name of the module, such as a class of the library.
fn here(name: &str) -> String {
    format!("{MODULE}:{name}")
}

fn module_value(name: &str) -> Object {
    Object::name(&here(name))
}

/// The time before which a number is too old. Telegram keeps an update for one day.
async fn oldest(near: &Live<'_>) -> Done<f64> {
    let now: f64 = near.function(&here("time.time"), ()).await?;
    let life: f64 = near.other(&here("RECEIPT_TTL_SECONDS")).field("").await?;
    Ok(now - life)
}

async fn file_of(adapter: &Live<'_>, bot: &Value) -> Done<PathBuf> {
    let file: HermesPath = adapter
        .function(&here("_receipt_path"), (adapter, bot))
        .await?;
    Ok(file.path)
}

/// Reads the numbers of the last run, once for each bot.
async fn load(adapter: &Live<'_>, bot: &Value) -> Done<()> {
    if adapter
        .call::<bool>(&format!("{READ}.__contains__"), [bot])
        .await?
    {
        return Ok(());
    }
    adapter.call::<()>(&format!("{READ}.add"), [bot]).await?;
    let path = file_of(adapter, bot).await?;
    let content = match tokio::fs::read(&path).await {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        content => content.ok(),
    };
    let content = content.and_then(|content| {
        let content = content
            .strip_prefix("\u{feff}".as_bytes())
            .unwrap_or(&content);
        serde_json::from_slice::<Value>(content).ok()
    });
    let Some(content) = content else {
        tracing::warn!(
            "[Telegram] Ignoring unreadable update receipts at {}",
            path.display()
        );
        return Ok(());
    };
    let Some(ids) = content.get("update_ids").and_then(Value::as_object) else {
        return Ok(());
    };
    let oldest = oldest(adapter).await?;
    let is_number = |id: &str| {
        let id = id.trim_start_matches('-');
        !id.is_empty() && id.chars().all(|sign| sign.is_ascii_digit())
    };
    let mut fresh: Vec<(f64, &String)> = ids
        .iter()
        .filter_map(|(id, time)| Some((time.as_f64()?, id)))
        .filter(|(time, id)| *time > oldest && is_number(id))
        .collect();
    fresh.sort_by(|one, other| one.0.total_cmp(&other.0).then_with(|| one.1.cmp(other.1)));
    let seen = adapter.part(SEEN).await?;
    let known: Vec<String> = adapter.function("builtins:list", [&seen]).await?;
    let known: std::collections::HashSet<String> = known.into_iter().collect();
    let bot = str_of(bot);
    let new = fresh
        .into_iter()
        .map(|(time, id)| (format!("{bot}:{id}"), Value::from(time)));
    let new: Map<String, Value> = new.filter(|(key, _)| !known.contains(key)).collect();
    if new.is_empty() {
        return Ok(());
    }
    seen.call::<()>("update", [new]).await?;
    let most: usize = adapter.other(&here("_SEEN_CAP")).field("").await?;
    let count = seen.length().await?;
    if count > most {
        let keys: Vec<String> = adapter.function("builtins:list", [&seen]).await?;
        for key in keys.into_iter().take(count - most) {
            seen.call::<()>("pop", (key, None::<()>)).await?;
        }
    }
    Ok(())
}

/// Notes that Hermes served an update. One task writes the file, also when many updates come at the same time.
async fn record(adapter: &Live<'_>, key: &str) -> Done<()> {
    let seen = adapter.part(SEEN).await?;
    let now = nested(&here("time.time"), &json!([]));
    let place = (seen, key, now, module_value("_SEEN_CAP"));
    adapter.function::<()>(&here("bounded_put"), place).await?;
    let bot = key.split_once(':').map_or(key, |(bot, _)| bot);
    adapter.call::<()>(&format!("{NEW}.add"), [bot]).await?;
    if is_running(adapter.child(WRITER).await?.as_ref()).await? {
        return Ok(());
    }
    let work = adapter
        .other(&here("_flush_receipts"))
        .later("", [adapter])
        .await?;
    let named = json!({"name": "telegram-update-receipts"});
    let task = event_loop(adapter)
        .await?
        .later_named("create_task", [work], named)
        .await?;
    adapter.set(WRITER, task).await
}

async fn write_all(adapter: &Live<'_>) -> Done<()> {
    let new = adapter.part(NEW).await?;
    while new.length().await? > 0 {
        let bot: Value = new.call("pop", ()).await?;
        let (start, oldest) = (format!("{}:", str_of(&bot)), oldest(adapter).await?);
        let Dict(seen) = adapter
            .function("builtins:dict", [adapter.part(SEEN).await?])
            .await?;
        let ids: Map<String, Value> = seen
            .into_iter()
            .filter(|(_, time)| time.is_f64() && time.as_f64().is_some_and(|time| time > oldest))
            .filter_map(|(key, time)| Some((key.strip_prefix(&start)?.to_owned(), time)))
            .collect();
        let path = file_of(adapter, &bot).await?;
        let work = async {
            let folder = HermesPath {
                path: path.parent().unwrap_or(&path).to_owned(),
            };
            adapter
                .function::<()>("hermes_constants:mkdir_under_hermes_home", [folder])
                .await?;
            let file = HermesPath { path: path.clone() };
            let args = (
                module_value("atomic_json_write"),
                file,
                json!({"update_ids": ids}),
            );
            let thread = adapter.other("asyncio:to_thread");
            thread
                .call_named::<()>("", args, json!({"indent": null}))
                .await
        };
        if caught(work.await)?.is_err() {
            tracing::warn!(
                "[Telegram] Failed to persist update receipts to {}",
                path.display()
            );
        }
    }
    Ok(())
}

/// The names of the fields of an update and of its parts. The values never go into the log.
fn names_of(update: &Map<String, Value>) -> String {
    fn names(fields: &Map<String, Value>) -> Vec<&String> {
        // The library writes a sign that is not set as `false`.
        let mut names: Vec<_> = fields
            .iter()
            .filter(|(_, value)| **value != false)
            .map(|(name, _)| name)
            .collect();
        names.sort();
        names
    }
    let shown = names(update)
        .into_iter()
        .map(|name| match update.get(name) {
            Some(Value::Object(fields)) => {
                let inner: Vec<&str> = names(fields).into_iter().map(String::as_str).collect();
                format!("{name}({})", inner.join(","))
            }
            _ => name.clone(),
        });
    shown.collect::<Vec<_>>().join(", ")
}

/// Ends one share in an update. After the last one, Hermes knows if somebody served the update.
async fn release(near: &Live<'_>, claim: &Live<'_>, task: Option<Live<'_>>) -> Done<()> {
    if let Some(task) = task
        && task.call::<Truth>("cancelled", ()).await?.0
    {
        claim.set("failed", true).await?;
    }
    let owners = claim.field::<i64>("owners").await? - 1;
    claim.set("owners", owners).await?;
    if owners != 0 {
        return Ok(());
    }
    let [key, accepted, completed, failed] =
        read(claim, ["key", "accepted", "completed", "failed"]).await?;
    near.call::<()>(&format!("adapter.{IN_WORK}.__delitem__"), [&key])
        .await?;
    if is_true(&accepted) || is_true(&completed) && !is_true(&failed) {
        return record(&near.given("self.adapter"), &str_of(&key)).await;
    }
    if !is_true(&failed) {
        // Telegram can send it again, because no number goes into the file.
        let id = str_of(&claim.field("update.update_id").await?);
        let Dict(update) = claim.call("update.to_dict", ()).await?;
        let names = names_of(&update);
        tracing::info!(
            "[Telegram] Update {id} matched no core handler; not receipted (fields: {names})"
        );
    }
    Ok(())
}

/// Gives an update to all functions of Hermes and the plugins, but not twice.
async fn serve(call: &Call) -> Done<()> {
    let [near, update, adapter] =
        ["self", "update", "self.adapter"].map(|name| Live::argument(call, name));
    let library = near.other(&here("Application.process_update"));
    if !update.is_one_of(&[&here("Update")]).await? {
        return library.call("", (near, update)).await;
    }
    let [Some(bot), Some(id), Some(count)] = SERVED.map(|name| call.need::<Value>(name)) else {
        return Err(for_python());
    };
    let key = format!("{}:{}", str_of(&bot), str_of(&id));
    load(&adapter, &bot).await?;
    // The watch counts each update that the library gave to Hermes.
    let count = count.as_i64().ok_or_else(for_python)? + 1;
    adapter.set("_updates_dispatched_total", count).await?;
    let is_in = |list: &str| {
        let list = Object::argument(&format!("self.adapter.{list}"));
        nested("operator:contains", &json!([list, key]))
    };
    let is_old = near.function("builtins:any", [[is_in(SEEN), is_in(IN_WORK)]]);
    if is_old.await? {
        return Ok(());
    }
    let task = nested("asyncio:current_task", &json!([]));
    let claim = near
        .other(&here("_Claim"))
        .part_of("", (&key, task, &update))
        .await?;
    adapter.put(IN_WORK, &key, &claim).await?;
    let place = near.given("self._current_claim");
    let before = place.part_of("set", [&claim]).await?;
    let result = library.call::<()>("", (&near, &update)).await;
    if result.is_err() {
        claim.set("failed", true).await?;
    }
    place.call::<()>("reset", [before]).await?;
    release(&near, &claim, None).await?;
    result
}

/// `await work` in this task.
async fn wait_for(near: &Live<'_>, work: &Live<'_>) -> Done<()> {
    near.function("asyncio:wait_for", (work, None::<()>)).await
}

/// Does the work of an update after the updates that came before it in the same chat or topic.
async fn in_order(near: &Live<'_>, update: &Live<'_>, work: &Live<'_>) -> Done<()> {
    let Some(chat) = update.child("effective_chat").await? else {
        return wait_for(near, work).await;
    };
    let lanes = near
        .part_of(
            "_lane_keys",
            (chat, update.child("effective_message").await?),
        )
        .await?;
    let tails = near.part("_tails").await?;
    let mut keys = Vec::new();
    for number in 0..lanes.length().await? {
        keys.extend(lanes.item(number).await?);
    }
    let mut before = Vec::new();
    for key in &keys {
        before.extend(tails.later("get", [key]).await?);
    }
    let done = event_loop(near)
        .await?
        .later("create_future", ())
        .await?
        .ok_or_else(for_python)?;
    for key in &keys {
        tails.call::<()>("__setitem__", (key, &done)).await?;
    }
    let all = async {
        for tail in &before {
            // The end of this wait must not end the update before.
            let shield = near
                .other("asyncio:shield")
                .later("", [tail])
                .await?
                .ok_or_else(for_python)?;
            if let Err(error) = wait_for(near, &shield).await {
                if near.function::<bool>("asyncio:iscoroutine", [work]).await? {
                    work.call::<()>("close", ()).await?;
                }
                return Err(error);
            }
        }
        wait_for(near, work).await
    };
    let result = all.await;
    let mut waiting = Vec::new();
    for tail in &before {
        if is_running(Some(tail)).await? {
            waiting.push(tail);
        }
    }
    let known = json!({"self": near, "done": done, "waiting": waiting, "keys": lanes});
    let next = near
        .callback(RELEASE, known, &["_prev"])
        .await?
        .ok_or_else(for_python)?;
    // An update that ends too early gives its turn away only when the updates before it are done.
    if waiting.is_empty() {
        next.call::<()>("", ()).await?;
    }
    for tail in waiting {
        tail.call::<()>("add_done_callback", [&next]).await?;
    }
    result
}

/// `value is True`.
fn is_yes(value: Option<&Value>) -> bool {
    value == Some(&Value::Bool(true))
}

/// What a new update needs: its bot, its number, and the count of all updates until now.
const SERVED: [&str; 3] = [
    "bot.id",
    ".update.update_id",
    "adapter._updates_dispatched_total",
];

const LANE: &[&str] = &[
    ".message.is_topic_message",
    ".message.forum_topic_created",
    ".message.message_thread_id",
];

pub(super) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.telegram.update_admission:_receipt_path",
        &[".adapter._update_receipt_dir"],
        |call, bot_id: Value| {
            let folder: HermesPath = call.need(".adapter._update_receipt_dir")?;
            let path = folder
                .path
                .join(format!("telegram_update_receipts_{}.json", str_of(&bot_id)));
            HermesPath { path }
        }
    ),
    flow!(
        "plugins.platforms.telegram.update_admission:_load_receipts",
        |call, bot_id: Value| async { load(&Live::argument(call, "adapter"), &bot_id).await }
    ),
    flow!(
        "plugins.platforms.telegram.update_admission:_field_names",
        |call| async {
            let Dict(update) = Live::argument(call, "update").call("to_dict", ()).await?;
            if !is_exact(&Value::Object(update.clone())) {
                return Err(for_python());
            }
            Ok(names_of(&update))
        }
    ),
    flow!(
        "plugins.platforms.telegram.update_admission:_record_receipt",
        |call, key: String| async { record(&Live::argument(call, "adapter"), &key).await }
    ),
    flow!(
        "plugins.platforms.telegram.update_admission:_flush_receipts",
        |call| async { write_all(&Live::argument(call, "adapter")).await }
    ),
    plain!(
        "plugins.platforms.telegram.update_admission:_topic_lane",
        LANE,
        |call| {
            let get = |name: &str| call.need::<Value>(name);
            let is_topic = is_yes(get(".message.is_topic_message").as_ref())
                && !get(".message.forum_topic_created").is_some_and(|made| is_true(&made));
            is_topic
                .then(|| get(".message.message_thread_id"))
                .flatten()
        }
    ),
    flow!(
        "plugins.platforms.telegram.update_admission:PerChatUpdateProcessor._lane_keys",
        &[".chat.id"],
        |call| async {
            let (near, message) = (
                Live::argument(call, "self"),
                Live::optional(call, "message"),
            );
            let lane: Value = near.function(&here("_topic_lane"), [&message]).await?;
            let adopted: Value = match (near.child("_adopt").await?, &message) {
                (Some(adopt), Some(message)) => adopt.call("", [message]).await?,
                _ => Value::Null,
            };
            let chat: Value = call.need(".chat.id").ok_or_else(for_python)?;
            let key = |topic: Value| {
                json!(Tuple {
                    items: (&chat, topic)
                })
            };
            // A message that belongs to a new topic must also wait for its chat.
            let keys = if adopted.is_null() {
                let lane = if lane.is_null() {
                    lane
                } else {
                    str_of(&lane).into()
                };
                vec![key(lane)]
            } else {
                vec![key(Value::Null), key(adopted)]
            };
            Ok::<_, HermesError>(Tuple { items: keys })
        }
    ),
    flow!(
        "plugins.platforms.telegram.update_admission:PerChatUpdateProcessor.do_process_update",
        |call| async {
            let [near, update, work] =
                ["self", "update", "coroutine"].map(|name| Live::argument(call, name));
            in_order(&near, &update, &work).await
        }
    ),
    inner!(RELEASE, |call| async {
        let [near, done, waiting, keys] =
            ["self", "done", "waiting", "keys"].map(|name| Live::argument(call, name));
        if !is_running(Some(&done)).await? {
            return Ok(());
        }
        for number in 0..waiting.length().await? {
            if is_running(waiting.item(number).await?.as_ref()).await? {
                return Ok(());
            }
        }
        done.call::<()>("set_result", [None::<()>]).await?;
        for number in 0..keys.length().await? {
            let key = keys.item(number).await?;
            if let Some(tail) = near.part("_tails").await?.later("get", [&key]).await?
                && tail.same(&done).await?
            {
                near.call::<()>("_tails.__delitem__", [key]).await?;
            }
        }
        Ok::<_, HermesError>(())
    }),
    flow!(
        "plugins.platforms.telegram.update_admission:build_update_processor",
        &[
            ".adapter.name",
            ".adapter.config.extra",
            ":DEFAULT_MAX_CONCURRENT_UPDATES"
        ],
        |call| async {
            let near = Live::argument(call, "adapter");
            let usual: i64 = call
                .need(":DEFAULT_MAX_CONCURRENT_UPDATES")
                .ok_or_else(for_python)?;
            let Dict(extra) = call.need(".adapter.config.extra").ok_or_else(for_python)?;
            let given = extra
                .get("max_concurrent_updates")
                .cloned()
                .unwrap_or_else(|| usual.into());
            let mut most: i64 = near.function(&here("coerce_port"), (&given, 0)).await?;
            if most < 1 {
                let name = str_of(&call.need::<Value>(".adapter.name").unwrap_or_default());
                tracing::warn!(
                    "[{name}] Invalid max_concurrent_updates={}; using {usual}",
                    repr(&given)
                );
                most = usual;
            }
            let adopt = json!({"adopt": Object::argument("adapter._admit_topic_follow")});
            near.other(&here("PerChatUpdateProcessor"))
                .part_of_named("", [most], adopt)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.update_admission:TelegramApplication.settle_fetched_updates",
        |call| async {
            let near = Live::argument(call, "self");
            near.call::<()>("update_queue.join", ()).await?;
            near.call::<()>("_wait_for_claim_completions", ()).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.update_admission:TelegramApplication.stop",
        |call| async {
            let near = Live::argument(call, "self");
            near.function::<()>(&here("Application.stop"), [&near])
                .await?;
            near.call::<()>("_wait_for_claim_completions", ()).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.update_admission:TelegramApplication._wait_for_claim_completions",
        |call| async {
            let near = Live::argument(call, "self");
            loop {
                let all = near
                    .other("builtins:list")
                    .part_of("", [near.part(COMPLETIONS).await?])
                    .await?;
                let mut shields = Vec::new();
                for number in 0..all.length().await? {
                    shields.extend(
                        near.other("asyncio:shield")
                            .later("", [all.item(number).await?])
                            .await?,
                    );
                }
                if shields.is_empty() {
                    return Ok::<_, HermesError>(());
                }
                near.function::<()>("asyncio:gather", shields).await?;
            }
        }
    ),
    flow!(
        "plugins.platforms.telegram.update_admission:TelegramApplication._release_claim",
        |call| async {
            let (near, claim) = (Live::argument(call, "self"), Live::argument(call, "claim"));
            release(&near, &claim, Live::optional(call, "task")).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.update_admission:TelegramApplication.process_error",
        |call| async {
            let near = Live::argument(call, "self");
            let claim = near.make(&format!("{NOW}.get"), ()).await?;
            if let Some(claim) = &claim {
                claim.set("failed", true).await?;
            }
            let args = ["self", "update", "error", "job", "coroutine"].map(Object::argument);
            let stops: Value = near
                .function(&here("Application.process_error"), args)
                .await?;
            // The library catches the errors. A later function must not take an update that failed.
            Ok::<_, HermesError>(match claim {
                _ if is_true(&stops) => stops,
                Some(claim) => (!claim.field::<Truth>("accepted").await?.0).into(),
                None => false.into(),
            })
        }
    ),
    flow!(
        "plugins.platforms.telegram.update_admission:TelegramApplication.process_update",
        &SERVED,
        |call| async { serve(call).await }
    ),
];
