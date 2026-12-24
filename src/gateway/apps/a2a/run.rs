//! The start and the end of the server of A2A, and the watch over tasks that nobody finishes.

use serde_json::{Value, json};

use super::{
    agents::orphan_timeout,
    app, count,
    messages::{COMPLETED, FAILED},
    security::Context,
    waiting,
};
use crate::gateway::{
    apps::kit::{is_set, sent},
    commands::step::{Step, except, is_a},
    python::{quoted, str_of},
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Object, Set, Tuple, is_word},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.a2a.adapter:_ThreadingHTTPServerV6.server_bind",
        |call| async { bind(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.a2a.adapter:_http_server_class",
        |call, host: String| async move {
            // The usual class knows only addresses of version 4.
            let class = if host.contains(':') {
                "_ThreadingHTTPServerV6"
            } else {
                "ThreadingHTTPServer"
            };
            Ok(Object::name(&format!(
                "plugins.platforms.a2a.adapter:{class}"
            )))
        }
    ),
    flow!(
        "plugins.platforms.a2a.adapter:_daemon_thread",
        |call, name: String| async {
            let any = Live::argument(call, "target");
            thread(&any, &any, &name).await
        }
    ),
    plain!(
        "plugins.platforms.a2a.adapter:A2AAdapter.name",
        &[],
        |_call| "A2A"
    ),
    // The server checks the token of each request. So the list of users of the gateway does not count.
    plain!(
        "plugins.platforms.a2a.adapter:A2AAdapter.authorization_is_upstream",
        &[],
        |_call| true
    ),
    app!("connect", |bot| connect(bot)),
    app!("disconnect", |bot| disconnect(bot)),
    app!("_fail_orphans_once", |bot| fail_old(bot)),
    app!("send", |bot,
                  chat_id: String,
                  content: Option<String>,
                  metadata: Option<Value>| async {
        let is_last = metadata.and_then(|parts| Some(is_set(parts.as_object()?, "notify")));
        let text = content.unwrap_or_default().into();
        if !is_last.unwrap_or(false) {
            tracing::debug!("A2A: ignoring non-final send for context {chat_id}");
        } else if !waiting::end_oldest(bot, &chat_id, COMPLETED, &text).await? {
            tracing::debug!("A2A: send() for context {chat_id} had no pending waiter");
        }
        let time: f64 = bot.function("time:time", ()).await?;
        let id = format!("{:.0}", (time * 1000.0).trunc());
        Ok(sent(&json!({"success": true, "message_id": id})))
    }),
    plain!(
        "plugins.platforms.a2a.adapter:A2AAdapter.send_typing",
        &[],
        |_call| Value::Null
    ),
    plain!(
        "plugins.platforms.a2a.adapter:A2AAdapter.get_chat_info",
        &[],
        |call, chat_id: String| json!({"name": format!("a2a:{chat_id}"), "type": "dm"})
    ),
    app!("on_processing_complete", |bot, outcome: Value| async {
        let event = bot.given("event");
        let task = event.known_field::<Value>("message_id").await?;
        let task = task
            .filter(crate::gateway::rules::values::is_true)
            .as_ref()
            .map(str_of);
        let Some(task) = task else {
            return Ok(());
        };
        let (state, text) = if is_word(&outcome, "failure") {
            (FAILED, "[agent processing failed]".into())
        } else if is_word(&outcome, "cancelled") {
            (super::messages::CANCELED, String::new())
        } else {
            // The gateway does not send an answer that it already showed as live text. This field has it then.
            let shown = event
                .known_field::<Value>("_streamed_final_response")
                .await?;
            let shown = shown.as_ref().and_then(Value::as_str).unwrap_or_default();
            (COMPLETED, shown.to_owned())
        };
        waiting::end_task(bot, &task, state, &text.into()).await?;
        Ok(())
    }),
];

/// With this setting, the address `::` takes connections of version 4 too.
async fn bind(server: &Live<'_>) -> Step<()> {
    let set = async {
        let (level, name): (i64, i64) = (
            server.other("socket:IPPROTO_IPV6").field("").await?,
            server.other("socket:IPV6_V6ONLY").field("").await?,
        );
        server
            .call::<Value>("socket.setsockopt", (level, name, 0))
            .await
    };
    if let Err(error) = except(set.await)? {
        // Such a system takes only connections of version 6.
        if !is_a(
            server,
            &error,
            &["builtins:OSError", "builtins:AttributeError"],
        )
        .await?
        {
            return Err(error);
        }
    }
    server
        .function("http.server:ThreadingHTTPServer.server_bind", [server])
        .await
}

async fn thread<'a>(any: &Live<'a>, target: &Live<'a>, name: &str) -> Step<Live<'a>> {
    let named = json!({"target": target, "name": name, "daemon": true});
    let thread = any
        .other("threading:Thread")
        .part_of_named("", (), named)
        .await?;
    thread.call::<()>("start", ()).await?;
    Ok(thread)
}

async fn connect(bot: &Live<'_>) -> Step<bool> {
    let own = |name: &str| bot.other(&format!("plugins.platforms.a2a.adapter:{name}"));
    // The threads of the server give the messages to this loop.
    let event_loop = bot
        .other("asyncio:get_running_loop")
        .part_of("", ())
        .await?;
    bot.set("_loop", event_loop).await?;
    let (host, port): (String, Value) = (bot.field("host").await?, bot.field("port").await?);
    let items = (&host, &port);
    let class = own("_http_server_class").part_of("", [&host]).await?;
    let start = class
        .part_of("", (Tuple { items }, own("A2ARequestHandler")))
        .await;
    let server = match start {
        Ok(server) => server,
        Err(error) if is_a(bot, &error, &["builtins:OSError"]).await? => {
            let error: String = bot.function("builtins:str", [&error]).await?;
            tracing::error!("A2A: could not bind {host}:{port} — {error}");
            let args = ("bind_failed", format!("A2A bind failed: {error}"));
            bot.call_named::<Value>("_set_fatal_error", args, json!({"retryable": true}))
                .await?;
            return Ok(false);
        }
        Err(error) => return Err(error),
    };
    bot.set("_httpd", &server).await?;
    server.set("daemon_threads", true).await?;
    server.set("adapter", bot).await?;
    let serve = server.part("serve_forever").await?;
    bot.set("_server_thread", thread(bot, &serve, "a2a-http").await?)
        .await?;
    bot.call::<()>("_watchdog_stop.clear", ()).await?;
    let watch = bot.part("_watchdog_loop").await?;
    bot.set(
        "_watchdog_thread",
        thread(bot, &watch, "a2a-watchdog").await?,
    )
    .await?;
    bot.call::<Value>("_mark_connected", ()).await?;
    let context = Context::of_bot(bot).await?;
    let way = if context.is_local() {
        "localhost-only"
    } else {
        "REMOTE (bearer auth)"
    };
    let name = quoted(&bot.field::<String>("agent_name").await?);
    let count = bot.part("_agents").await?.length().await?;
    tracing::info!(
        "A2A: serving Agent Card + JSON-RPC on http://{host}:{port} ({way}) as {name}; {count} routed agent(s)"
    );
    if let Some(way) = context.what_works_without_names() {
        tracing::error!(
            "A2A: A2A_PEER_TOKENS is set but has no name:token pair (expected \"alice:tok1,bob:tok2\"); {way}"
        );
    }
    if bot
        .call("_security_context.dispatch_fails_closed", ())
        .await?
    {
        tracing::error!(
            "A2A: exposed on non-loopback bind {host} with no A2A_TRUSTED_PEERS; every dispatch will be refused \
             (403). Set A2A_TRUSTED_PEERS, or A2A_ALLOW_ALL_USERS=true for a trusted network."
        );
    }
    bot.call::<Value>("_wire_plugin_handlers", [Value::Null])
        .await?;
    Ok(true)
}

async fn disconnect(bot: &Live<'_>) -> Step<()> {
    bot.call::<Value>("_mark_disconnected", ()).await?;
    bot.call::<()>("_watchdog_stop.set", ()).await?;
    if let Some(server) = bot.child("_httpd").await? {
        let stop = async {
            server.call::<Value>("shutdown", ()).await?;
            server.call::<Value>("server_close", ()).await
        };
        except(stop.await)?.ok();
        bot.set("_httpd", Value::Null).await?;
    }
    // The threads that still wait for an answer get this one.
    let work = async {
        let tasks = bot.part("_pending").await?;
        let tasks: Vec<String> = bot.function("builtins:list", [tasks]).await?;
        for task in tasks {
            waiting::end(bot, &task, FAILED, &"[agent shutting down]".into()).await?;
        }
        for field in ["_pending", "_pending_order", "_active_tasks"] {
            bot.call::<()>(&format!("{field}.clear"), ()).await?;
        }
        Ok(())
    };
    bot.hold("_pending_lock", work).await
}

/// Ends the old tasks that no request works on. It gives their numbers.
async fn fail_old(bot: &Live<'_>) -> Step<Vec<String>> {
    let work = async {
        let active = bot.part("_active_tasks").await?;
        bot.function::<Vec<String>>("builtins:list", [active]).await
    };
    let items = bot.hold("_pending_lock", work).await?;
    let longest = orphan_timeout(bot).await?;
    let named = json!({"exclude": Set { items, is_frozen: false }});
    let failed: Vec<String> = bot
        .call_named("tasks.fail_orphans", [longest], named)
        .await?;
    if !failed.is_empty() {
        let longest: String = bot.function("builtins:format", (longest, "g")).await?;
        for task in &failed {
            tracing::warn!("A2A: orphaned task {task} marked failed (timeout {longest}s)");
        }
        count(
            bot,
            "tasks_failed",
            i64::try_from(failed.len()).map_err(|_| for_python())?,
        )
        .await?;
    }
    Ok(failed)
}
