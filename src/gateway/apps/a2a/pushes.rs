//! The callback address of a task. The bot tells it the end of the task.

use serde_json::{Value, json};

use super::{
    app, count,
    messages::{ERR_INVALID_PARAMS, ERR_TASK_NOT_FOUND, status_update},
    queries::{Ask, rpc},
    security,
    security::Context,
};
use crate::gateway::{
    apps::kit::text_of,
    commands::step::{Step, except},
    python::{first_letters, json_dumps},
    rules::{
        Rule,
        live::Live,
        macros::for_python,
        values::{Bytes, Plain, is_true},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    app!(
        "_register_inline_push",
        |bot, task_id: String, params: Plain, agent: Option<Value>, peer: String| async {
            let ask = Ask::new(bot, Value::Null, params.0, agent, &peer).await?;
            let config = &ask.params["configuration"]["taskPushNotificationConfig"];
            let url = Some(text_of(config.get("url"))).filter(|url| !url.is_empty());
            let url = url.unwrap_or_else(|| text_of(config["pushNotificationConfig"].get("url")));
            if !url.is_empty() {
                set(&ask, &task_id, &url).await?;
            }
            Ok(())
        }
    ),
    rpc!(
        "plugins.platforms.a2a.adapter:A2AAdapter._rpc_push_config_create",
        |ask| async {
            let id = ask.word("taskId");
            let part = |name: &str| ask.params.get(name).filter(|part| is_true(part));
            let config = part("pushNotificationConfig").or_else(|| part("config"));
            let url = text_of(config.and_then(|config| config.get("url")));
            if id.is_empty() || url.is_empty() {
                return Ok(ask.error(
                    ERR_INVALID_PARAMS,
                    "taskId and pushNotificationConfig.url required",
                ));
            }
            let saved = set(ask, &id, &url).await?;
            Ok(match saved {
                Value::Null => ask.error(ERR_TASK_NOT_FOUND, &format!("task not found: {id}")),
                saved => ask.answer(&saved),
            })
        }
    ),
    app!(
        "_push_config_op",
        |bot, req_id: Plain, params: Plain, agent: Option<Value>, peer: String| async {
            let ask = Ask::new(bot, req_id.0, params.0, agent, &peer).await?;
            let found = match ask_for(&ask, &bot.given("op"), "").await? {
                Ok(found) => found,
                Err(error) => return Ok(error),
            };
            let Plain(shown) = bot.given("render").call("", [found]).await?;
            Ok(ask.answer(&shown))
        }
    ),
    rpc!(
        "plugins.platforms.a2a.adapter:A2AAdapter._rpc_push_config_get",
        |ask| async {
            let found = ask_for(ask, &ask.bot, "tasks.get_push_config").await?;
            Ok(found.map_or_else(|error| error, |found| ask.answer(&found)))
        }
    ),
    rpc!(
        "plugins.platforms.a2a.adapter:A2AAdapter._rpc_push_config_list",
        |ask| async {
            let id = ask.word("taskId");
            if id.is_empty() {
                return Ok(ask.error(ERR_INVALID_PARAMS, "taskId required"));
            }
            let (slug, tenant, owner) = &ask.scope;
            let args = (id, slug, tenant, owner);
            let configs: Value = ask.bot.call("tasks.list_push_configs", args).await?;
            Ok(ask.answer(&json!({"configs": configs, "nextPageToken": ""})))
        }
    ),
    rpc!(
        "plugins.platforms.a2a.adapter:A2AAdapter._rpc_push_config_delete",
        |ask| async {
            let found = ask_for(ask, &ask.bot, "tasks.delete_push_config").await?;
            Ok(found.map_or_else(|error| error, |_| ask.answer(&json!({"deleted": true}))))
        }
    ),
    app!(
        "_send_push_notification",
        |bot, task_id: String, context_id: String, reply: Option<String>, state: String| async {
            let url: String = bot.call("tasks.pop_push_url", [&task_id]).await?;
            if url.is_empty() {
                return Ok(());
            }
            let reply = reply.unwrap_or_default();
            let payload = status_update(&task_id, &context_id, &state, first_letters(&reply, 2000));
            if let Some(problem) = send(bot, &url, &payload).await? {
                count(bot, "push_failed", 1).await?;
                tracing::warn!("A2A: push notification for task {task_id} {problem}");
            } else {
                count(bot, "push_sent", 1).await?;
                tracing::debug!("A2A: push notification sent for task {task_id}");
            }
            Ok(())
        }
    ),
];

async fn set(ask: &Ask<'_>, id: &str, url: &str) -> Step<Value> {
    let (slug, tenant, owner) = &ask.scope;
    ask.bot
        .call("tasks.set_push_config", (id, url, slug, tenant, owner))
        .await
}

/// Calls a method of the store for one callback address. The inner error is the answer for the other agent.
async fn ask_for(ask: &Ask<'_>, on: &Live<'_>, method: &str) -> Step<Result<Value, Plain>> {
    let id = ask.word("taskId");
    if id.is_empty() {
        return Ok(Err(ask.error(ERR_INVALID_PARAMS, "taskId required")));
    }
    let config = Some(ask.word("id")).filter(|config| !config.is_empty());
    let config = config.unwrap_or_else(|| ask.word("configId"));
    let (slug, tenant, owner) = &ask.scope;
    let found: Value = on.call(method, (&id, config, slug, tenant, owner)).await?;
    Ok(if is_true(&found) {
        Ok(found)
    } else {
        Err(ask.error(
            ERR_TASK_NOT_FOUND,
            &format!("push config not found for task: {id}"),
        ))
    })
}

/// Sends the end of a task to the callback address. It gives the problem, if there was one.
async fn send(bot: &Live<'_>, url: &str, payload: &Value) -> Step<Option<String>> {
    // The rules for addresses are in the settings of the profile, and this thread does not know the profile.
    let scope = bot.part_of("_scope_ctx.copy", ()).await?;
    let rules = Context::of_bot(bot).await?;
    let named = json!({"localhost_mode": rules.is_local()});
    let check = (security(bot, "is_safe_callback_url"), url);
    if !scope.call_named("run", check, named.clone()).await? {
        return Ok(Some(format!("blocked — unsafe callback URL: {url}")));
    }
    let mut headers = json!({"Content-Type": "application/json"});
    let signature = rules.sign(payload.clone()).ok_or_else(for_python)?;
    if !signature.is_empty() {
        headers["X-A2A-Signature"] = signature.into();
    }
    let body = json_dumps(payload).map_err(|_| for_python())?;
    let post = (
        security(bot, "post_callback"),
        url,
        Bytes(body.into_bytes()),
        headers,
    );
    Ok(
        match except(scope.call_named::<u16>("run", post, named).await)? {
            Ok(200..300) => None,
            Ok(status) => Some(format!("got HTTP {status}")),
            Err(error) => {
                let error: String = bot.function("builtins:str", [error]).await?;
                Some(format!("failed: {error}"))
            }
        },
    )
}
