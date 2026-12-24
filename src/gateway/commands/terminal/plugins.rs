//! The requests `plugin.<id>.<name>` of a client, and what a plugin sends to the clients of a chat.

use std::time::Instant;

use serde::Serialize;
use serde_json::{Value, json};

use super::{
    super::{
        local::parse,
        loose::text,
        picker::has,
        step::{Explain, Step, except, is_a, new, refusal, wrong},
    },
    Params, authorize,
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Plain, Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_plugin_rpc:_off_loop", |call| {
        let client = Live::argument(&call, "connection");
        apart(&client, Live::argument(&call, "func")).await
    })
    .in_step(),
    function!("gateway.session_plugin_rpc:resolve_plugin_rpc", |call| {
        let client = Live::argument(&call, "connection");
        find(&client, call.get("method")?).await
    })
    .in_step(),
    function!("gateway.session_plugin_rpc:call_plugin_rpc", |call| {
        let client = Live::argument(&call, "connection");
        let method: Value = call.get("method")?;
        run(&client, method, call.get("params")?).await
    })
    .in_step(),
    function!(CALL, |call| {
        let plugin = Live::argument(&call, "handler");
        let (params, chat): (Value, Value) = (call.get("params")?, call.get("chat")?);
        let work = async {
            // What an `async` plugin gives is work that has not started. It must run in this thread too.
            let named = json!({"session_id": chat});
            let work = plugin.later_named("", [params], named).await?;
            let end = "hermes_cli.plugins_dispatch:resolve_plugin_command_result";
            plugin.made_by(end, [work]).await.map(|found| json!(found))
        };
        work.await
    }),
    function!("gateway.session_plugin_rpc:publish_session_event", |call| {
        let any = Live::name(&call, FIND);
        let (chat, kind): (Value, Value) = (call.get("session_id")?, call.get("event_type")?);
        let send = async {
            let Some((id, live)) = open_chat(&any, chat).await? else {
                return Ok(json!(false));
            };
            let args = (id, any.given("payload"));
            let named = json!({"event_type": kind});
            live.call_named("event_stream.publish", args, named).await
        };
        send.await
    }),
    function!("gateway.session_plugin_rpc:ask_session_client", |call| {
        let any = Live::name(&call, FIND);
        let (chat, params): (Value, Value) = (call.get("session_id")?, call.get("params")?);
        ask(&any, chat, params, call.get("timeout")?).await
    }),
    function!(FIND, |call| {
        let any = Live::name(&call, "gateway.session_authorities:active_authority");
        let find = async {
            let module = any.other("gateway.run_api:__dict__");
            let Some(runner) = module.make("get", ["_ACTIVE_RUNNER"]).await? else {
                return Ok(Value::Null);
            };
            let Some(authority) = any.make("", [runner]).await? else {
                return Ok(Value::Null);
            };
            let chat = any.given("session_id");
            any.function("gateway.session_plugin_rpc:_live", (authority, chat))
                .await
        };
        find.await
    }),
    function!("gateway.session_plugin_rpc:_live", |call| {
        let authority = Live::argument(&call, "authority");
        of_agent(&authority, call.get("session_id")?).await
    }),
];

const CALL: &str = "gateway.session_plugin_rpc:call_plugin_rpc.<locals>.<lambda>";
const FIND: &str = "gateway.session_plugin_rpc:_find_live";

/// Runs the work in the threads for answers. A slow plugin must not stop the other clients.
async fn apart(client: &Live<'_>, work: impl Serialize) -> Step<Value> {
    let threads = "authority.runner._run_in_executor_with_context";
    match client.child(threads).await? {
        Some(threads) => threads.call("", [work]).await,
        None => client.function("asyncio:to_thread", [work]).await,
    }
}

/// The function of the plugin for this request. A reload of the plugins can hold it up.
async fn find(client: &Live<'_>, method: Value) -> Step<Value> {
    let start = client.other("hermes_cli.plugin_events:PLUGIN_EVENT_PREFIX");
    let start: String = start.field("").await?;
    let is_of_plugin = |name: &str| name.starts_with(&start);
    if !method.as_str().is_some_and(is_of_plugin) {
        return Ok(Value::Null);
    }
    let find = client.other("hermes_cli.plugin_rpc:plugin_rpc_handler");
    let find = new("functools:partial", (find, method), json!({}));
    apart(client, find).await
}

async fn run(client: &Live<'_>, method: Value, params: Params) -> Step<Value> {
    let chat = client.given("ref");
    let id: Value = chat.field("session_id").await?;
    if !id.is_null() && !id.is_string() {
        return Err(wrong("session_id"));
    }
    if is_true(&id) {
        authorize(client, &chat, &params, "session:control").await?;
    } else {
        let authority = client.part("authority").await?;
        let is_open = "gateway.session_authorities:require_serving";
        client.function::<Value>(is_open, [authority]).await?;
        if !has(&client.part("actor").await?, "session:control").await? {
            return Err(refusal("permission_denied"));
        }
    }
    let work = async {
        let known = json!({
            "handler": client.given("handler"), "params": params, "chat": Some(id).filter(is_true),
        });
        let work = client.callback(CALL, known, &[]).await?;
        let found = apart(client, work).await?;
        // Only what a client can read, so no NaN.
        let named = json!({"allow_nan": false});
        let dump = client.other("json:dumps");
        let found: String = dump.call_named("", [found], named).await?;
        parse(&found).map(|found| Plain(found).into())
    };
    let error = match except(work.await)? {
        Ok(found) => return Ok(found),
        Err(error) => error,
    };
    let why = error.text();
    tracing::warn!("plugin RPC {} failed: {why}", text(&method));
    let why = format!("{}: {why}", error.class_name());
    let refused = refusal("plugin_rpc_failed").at(method);
    Err(refused.explain(why).because(&error))
}

/// The id and the state of the open chat with this id, in the profile of the caller.
async fn open_chat<'a>(any: &Live<'a>, chat: Value) -> Step<Option<(Value, Live<'a>)>> {
    let Some(found) = any.make("", [chat]).await? else {
        return Ok(None);
    };
    let id = found.value(0).await?;
    Ok(found.item(1).await?.map(|live| (id, live)))
}

/// Asks the clients of the chat, one after the other, because each one could change something. The next one is asked
/// only when a client says that it does not show the chat.
async fn ask(any: &Live<'_>, chat: Value, params: Value, seconds: f64) -> Step<Value> {
    let Some((id, live)) = open_chat(any, chat).await? else {
        return Ok(Value::Null);
    };
    let start = Instant::now();
    let is_stopped = any.other("tools.context:is_interrupted");
    let declines = any.other("gateway.session_server_requests:_DECLINE_CODES");
    let events = live.part("event_stream").await?;
    let clients = events.part_of("fanout.transports", ()).await?;
    let clients = any.other("builtins:list").part_of("", [clients]).await?;
    for at in 0..clients.length().await? {
        let left = seconds - start.elapsed().as_secs_f64();
        if left <= 0.0 || is_true(&is_stopped.call("", ()).await?) {
            return Ok(Value::Null);
        }
        let Some(client) = clients.item(at).await? else {
            continue;
        };
        let is_gone: Option<Value> = client.known_field("closed").await?;
        if is_gone.is_some_and(|is_gone| is_true(&is_gone)) {
            continue;
        }
        let args = (&events, &id, "plugin.request", &params);
        let named = json!({"target": client, "cancelled": is_stopped, "timeout": left});
        let ask = any.other("gateway.session_server_requests:ask_transport");
        let answer: Tuple<(Value, Value)> = ask.call_named("", args, named).await?;
        let (found, error) = answer.items;
        if !found.is_null() {
            return Ok(found);
        }
        if error.is_null() {
            // It got the request, so it can still be at work.
            return Ok(Value::Null);
        }
        if !is_true(&declines.call("__contains__", [&error["code"]]).await?) {
            let why = Some(&error["message"]).filter(|why| is_true(why));
            let why = why.map_or_else(|| "the window refused the request".to_owned(), text);
            return Ok(json!({"ok": false, "error": why}));
        }
    }
    Ok(Value::Null)
}

/// The agent of a chat can have another id than the chat, after the chat became shorter.
async fn of_agent(authority: &Live<'_>, id: Value) -> Step<Value> {
    if let Some(live) = authority.make("sessions.get", [&id]).await? {
        let items = (id, live);
        return Ok(json!(Tuple { items }));
    }
    let chats = authority.part("sessions").await?;
    let keys: Vec<Value> = authority.function("builtins:list", [chats]).await?;
    let profile: Value = authority.field("profile_id").await?;
    for key in keys {
        let find = async {
            let class = "gateway.session_contract:SessionRef";
            let chat = new(class, (&profile, &key), json!({}));
            let agent = authority.make("agent", [chat]).await?;
            let now: Option<Value> = match agent {
                Some(agent) => agent.known_field("session_id").await?,
                None => None,
            };
            if now.unwrap_or_default() != id {
                return Ok(None);
            }
            authority.make("sessions.__getitem__", [&key]).await
        };
        match find.await {
            // The chat was closed at this moment.
            Err(error) if is_a(authority, &error, &["builtins:KeyError"]).await? => {}
            found => {
                if let Some(live) = found? {
                    let items = (key, live);
                    return Ok(json!(Tuple { items }));
                }
            }
        }
    }
    Ok(Value::Null)
}
