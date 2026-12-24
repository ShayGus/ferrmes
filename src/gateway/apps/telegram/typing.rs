//! The sign that the bot writes: when it shows again after a message, and how long it rests after a fault.

use serde_json::{Map, Value, json};

use super::{
    Done,
    errors::{Problem, given},
    tasks::{event_loop, is_running, keep, start},
};
use crate::gateway::{
    access::ask::is_a,
    delivery::caught,
    python::is_true,
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python, inner},
        values::{Dict, Truth, to_text},
    },
};

const PAUSES: &str = "_telegram_typing_cooldown_until";
const PAUSE: &str = "_telegram_typing_cooldown_seconds";
const TASKS: &str = "_telegram_typing_retrigger_tasks";
const TIMES: &str = "_telegram_typing_retrigger_at";
const LEAST: &str = "_telegram_typing_retrigger_interval";
const LONGEST: f64 = 300.0;
const SHOW: &str =
    "plugins.platforms.telegram.adapter:TelegramAdapter._retrigger_typing.<locals>._quiet";
const FORGET: &str =
    "plugins.platforms.telegram.adapter:TelegramAdapter._retrigger_typing.<locals>.<lambda>";

/// Whether the fault can pass, so that the sign must rest.
pub(super) async fn can_pass(problem: &Problem<'_>) -> Done<bool> {
    const WORDS: [&str; 5] = [
        "too many requests",
        "rate limit",
        "timed out",
        "timeout",
        "temporar",
    ];
    if !problem.field("retry_after").await?.is_null() {
        return Ok(true);
    }
    let mut code = problem.field("status_code").await?;
    if !is_true(&code) {
        code = problem.field("code").await?;
    }
    if code.as_i64().is_some_and(|code| code == 429 || code >= 500)
        || WORDS.iter().any(|words| problem.text.contains(words))
    {
        return Ok(true);
    }
    is_a(problem.near(), &problem.error, &["builtins:OSError"]).await
}

/// Gives the sign a rest in one chat.
pub(super) async fn rest(adapter: &Live<'_>, chat: &str, problem: &Problem<'_>) -> Done<()> {
    let told = problem.field("retry_after").await?;
    let mut wait = None;
    if !told.is_null() {
        wait = adapter.function("builtins:float", [told]).await.ok();
    }
    let wait: f64 = match wait {
        Some(wait) => wait,
        None => adapter.field(PAUSE).await?,
    };
    let now: f64 = event_loop(adapter).await?.call("time", ()).await?;
    adapter
        .call::<()>("__dict__.setdefault", (PAUSES, json!({})))
        .await?;
    adapter
        .put(PAUSES, chat, now + wait.clamp(1.0, LONGEST))
        .await
}

/// Telegram takes the sign away when a message comes. So it shows again after each part of an answer, but not after the
/// last one. Nothing waits for it, because it is only a sign. There is one at a time for a chat.
async fn show_again(
    adapter: &Live<'_>,
    chat: &str,
    metadata: Option<&Map<String, Value>>,
) -> Done<()> {
    let is_last = |name: &&str| metadata.and_then(|all| all.get(*name)).is_some_and(is_true);
    if ["notify", "job_id"].iter().any(is_last) {
        return Ok(());
    }
    if adapter
        .known_field::<Truth>("config.typing_indicator")
        .await?
        .is_some_and(|is| !is.0)
    {
        return Ok(());
    }
    for name in [TASKS, TIMES] {
        adapter
            .call::<Value>("__dict__.setdefault", (name, json!({})))
            .await?;
    }
    let tasks = adapter.part(TASKS).await?;
    if is_running(tasks.later("get", [chat]).await?.as_ref()).await? {
        return Ok(());
    }
    let now: f64 = event_loop(adapter).await?.call("time", ()).await?;
    let last: Option<f64> = adapter.call(&format!("{TIMES}.get"), [chat]).await?;
    let pause: f64 = adapter.known_field(LEAST).await?.unwrap_or(2.0);
    if last.is_some_and(|last| now - last < pause) {
        return Ok(());
    }
    adapter.put(TIMES, chat, now).await?;
    let known = json!({"self": adapter, "chat_id": adapter.given("chat_id"), "metadata": metadata});
    let show = adapter
        .callback(SHOW, known, &[])
        .await?
        .ok_or_else(for_python)?;
    let task = start(adapter, show.later("", ()).await?).await?;
    tasks.put("", chat, &task).await?;
    let known = json!({"tasks": tasks, "key": chat});
    let forget = adapter.callback(FORGET, known, &["done"]).await?;
    task.call::<()>("add_done_callback", [forget]).await?;
    // The stop of the adapter cancels these tasks.
    if let Some(running) = adapter.child("_background_tasks").await?
        && running.is_one_of(&["builtins:set"]).await?
    {
        keep(adapter, &task).await?;
    }
    Ok(())
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._is_transient_typing_error",
        |call| async { can_pass(&given(call, "exc").await?).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._record_typing_cooldown",
        |call, chat_id: Value| async {
            let chat = to_text(&chat_id).ok_or_else(for_python)?;
            rest(
                &Live::argument(call, "self"),
                &chat,
                &given(call, "exc").await?,
            )
            .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._retrigger_typing",
        |call, chat_id: Value, metadata: Option<Dict>| async {
            let chat = to_text(&chat_id).ok_or_else(for_python)?;
            let metadata = metadata.as_ref().map(|all| &all.0);
            show_again(&Live::argument(call, "self"), &chat, metadata).await
        }
    ),
    flow!(SHOW, |call, metadata: Value| async {
        let adapter = Live::argument(call, "self");
        let named = json!({"metadata": metadata});
        let chat = adapter.given("chat_id");
        caught(
            adapter
                .call_named::<Value>("send_typing", [chat], named)
                .await,
        )?
        .ok();
        Ok(())
    }),
    inner!(FORGET, |call, key: String| async {
        let [tasks, done] = ["tasks", "done"].map(|name| Live::argument(call, name));
        if let Some(task) = tasks.later("get", [&key]).await?
            && task.same(&done).await?
        {
            tasks.call::<()>("__delitem__", [&key]).await?;
        }
        Ok(())
    }),
];
