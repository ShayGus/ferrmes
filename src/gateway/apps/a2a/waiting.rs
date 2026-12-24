//! Which requests wait for an answer of the agent, and who owns a conversation.
//!
//! The threads of the server and the event loop use this at the same time, so each step holds a lock.

use serde_json::{Value, json};

use super::{app, protocol, tasks::set_result};
use crate::gateway::{
    commands::step::{Step, is_a, log_error},
    rules::{Rule, live::Live, values::Tuple},
};

const LOCK: &str = "_pending_lock";
const MODULE: &str = "plugins.platforms.a2a.adapter";

pub(in crate::gateway) const RULES: &[Rule] = &[
    app!(
        "_add_pending",
        |bot, task_id: String, context_id: String| add(bot, &task_id, &context_id)
    ),
    app!("_activate_task", |bot, task_id: String| async {
        bot.hold(LOCK, bot.call::<()>("_active_tasks.add", [task_id]))
            .await
    }),
    app!("_note_forwarded_input", |bot, input_id: String| async {
        let work = async {
            let is_known: bool = bot
                .call("_forwarded_inputs.__contains__", [&input_id])
                .await?;
            newest(
                bot,
                "_forwarded_inputs",
                &input_id,
                Value::Null,
                "_MAX_FORWARDED_INPUTS",
            )
            .await?;
            Ok(is_known)
        };
        bot.hold(LOCK, work).await
    }),
    app!("_forget_forwarded_input", |bot, input_id: Value| async {
        let forget = bot.call::<Value>("_forwarded_inputs.pop", (input_id, Value::Null));
        bot.hold(LOCK, forget).await?;
        Ok(())
    }),
    app!("_claim_context", |bot,
                            context_id: String,
                            owner: String,
                            record: bool| async {
        let work = held_by(bot, &context_id, &owner, record);
        let Some(held) = bot.hold("_context_owners_lock", work).await? else {
            return Ok(Some(
                "This conversation is unavailable right now. Omit contextId to start a new one.",
            ));
        };
        let refusal =
            "This contextId belongs to another client. Omit contextId to start a new conversation.";
        Ok((held != owner).then_some(refusal))
    }),
    app!("_pop_pending", |bot, task_id: String| async {
        bot.hold(LOCK, forget(bot, &task_id)).await
    }),
    app!(
        "_resolve_locked",
        |bot, task_id: String, state: String, text: Value| async {
            end(bot, &task_id, &state, &text).await
        }
    ),
    app!("_resolve_task", |bot,
                           task_id: String,
                           state: String,
                           text: Value| async {
        end_task(bot, &task_id, &state, &text).await
    }),
    app!(
        "_resolve_oldest_for_context",
        |bot, context_id: String, state: String, text: Value| async {
            end_oldest(bot, &context_id, &state, &text).await
        }
    ),
];

/// A `Future` for the answer to a task. The answers of one conversation come in the order of its tasks.
async fn add<'a>(bot: &Live<'a>, task: &str, context: &str) -> Step<Live<'a>> {
    let future = bot
        .other("concurrent.futures:Future")
        .part_of("", ())
        .await?;
    let work = async {
        bot.call::<()>("_active_tasks.add", [task]).await?;
        let items = (context, &future);
        bot.put("_pending", task, Tuple { items }).await?;
        let none = json!({"$new": "collections:deque", "args": [], "named": {}});
        let order = bot
            .part_of("_pending_order.setdefault", (context, none))
            .await?;
        order.call::<()>("append", [task]).await
    };
    bot.hold(LOCK, work).await?;
    Ok(future)
}

/// Puts a thing at the end of an ordered dictionary, and takes the oldest ones away when there are too many.
async fn newest(bot: &Live<'_>, field: &str, key: &str, value: Value, most: &str) -> Step<()> {
    bot.put(field, key, value).await?;
    let all = bot.part(field).await?;
    all.call::<()>("move_to_end", [key]).await?;
    let most: usize = bot.field(most).await?;
    for _ in most..all.length().await? {
        all.call_named::<Value>("popitem", (), json!({"last": false}))
            .await?;
    }
    Ok(())
}

/// The owner of a conversation. Without one, it belongs to this agent from now on. `None` means that the file of the
/// conversation does not work. The caller has the lock, so two agents cannot get the same conversation.
async fn held_by(
    bot: &Live<'_>,
    context: &str,
    owner: &str,
    is_saved: bool,
) -> Step<Option<String>> {
    let known: Option<String> = bot.call("_context_owners.get", [context]).await?;
    let find = async {
        let saved: Option<String> = protocol(bot, "context_owner").call("", [context]).await?;
        if let Some(saved) = saved {
            return Ok(saved);
        }
        if is_saved {
            protocol(bot, "stamp_owner")
                .call::<()>("", (context, owner))
                .await?;
        }
        Ok(owner.to_owned())
    };
    let held = match known {
        Some(held) => held,
        None => match find.await {
            Ok(held) => held,
            Err(error)
                if is_a(bot, &error, &["builtins:OSError", "builtins:ValueError"]).await? =>
            {
                let text =
                    format!("A2A: owner of context {context} unreadable or unrecordable; refusing");
                log_error(bot, MODULE, "warning", &text, &error).await?;
                return Ok(None);
            }
            Err(error) => return Err(error),
        },
    };
    newest(
        bot,
        "_context_owners",
        context,
        held.clone().into(),
        "_MAX_CONTEXT_OWNERS",
    )
    .await?;
    Ok(Some(held))
}

/// The caller has the lock.
async fn forget(bot: &Live<'_>, task: &str) -> Step<()> {
    bot.call::<()>("_active_tasks.discard", [task]).await?;
    let Some(entry) = bot.make("_pending.pop", (task, Value::Null)).await? else {
        return Ok(());
    };
    let context: String = entry.value(0).await?;
    let Some(order) = bot.make("_pending_order.get", [&context]).await? else {
        return Ok(());
    };
    if order.call("__contains__", [task]).await? {
        order.call::<()>("remove", [task]).await?;
    }
    if order.length().await? == 0 {
        bot.call::<Value>("_pending_order.pop", (context, Value::Null))
            .await?;
    }
    Ok(())
}

/// Gives the answer to the request of a task. The caller has the lock.
pub(super) async fn end(bot: &Live<'_>, task: &str, state: &str, text: &Value) -> Step<bool> {
    let Some(entry) = bot.make("_pending.get", [task]).await? else {
        return Ok(false);
    };
    let Some(future) = entry.item(1).await? else {
        return Ok(false);
    };
    if future.call("done", ()).await? {
        return Ok(false);
    }
    set_result(&future, state, text).await?;
    Ok(true)
}

pub(super) async fn end_task(bot: &Live<'_>, task: &str, state: &str, text: &Value) -> Step<bool> {
    bot.hold(LOCK, end(bot, task, state, text)).await
}

/// Gives the answer to the oldest request of a conversation that has none.
pub(super) async fn end_oldest(
    bot: &Live<'_>,
    context: &str,
    state: &str,
    text: &Value,
) -> Step<bool> {
    let work = async {
        let Some(order) = bot.make("_pending_order.get", [context]).await? else {
            return Ok(false);
        };
        let tasks: Vec<String> = bot.function("builtins:list", [order]).await?;
        for task in tasks {
            if end(bot, &task, state, text).await? {
                return Ok(true);
            }
        }
        Ok(false)
    };
    bot.hold(LOCK, work).await
}
