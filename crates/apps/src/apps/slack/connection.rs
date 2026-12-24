//! The connection to Slack: its start and its end, the watch over it, and who gets which message.

use serde::Serialize;
use serde_json::{Value, json};

use super::{HERE, event::workspace, inbound::installed};
use crate::{
    apps::text::text_of,
    commands::{
        function,
        step::{Step, except, log_error, new},
    },
    python::{is_true, str_of},
    rules::{HermesError, Rule, live::Live, values::Tuple},
};

/// The module, for its log.
const MODULE: &str = "plugins.platforms.slack.adapter";

const PROXY: &str = "plugins.platforms.slack.adapter:_slack_per_request_proxy_middleware.<locals>.pin_per_request_proxy";
const LISTENER: &str = "plugins.platforms.slack.adapter:SlackAdapter._register_bolt_handlers.<locals>._listener_for.<locals>._listener";
const OTHER_EVENT: &str = "plugins.platforms.slack.adapter:SlackAdapter._register_bolt_handlers.<locals>.handle_unhandled_event";
const PLUGIN_BUTTON: &str = "plugins.platforms.slack.adapter:SlackAdapter._register_plugin_action_handlers.<locals>._make_wrapper.<locals>._wrapped";

/// The tasks of the client in the library. Another version of it can have other names.
const SOCKET_TASKS: [&str; 3] = [
    "current_session_monitor",
    "message_processor",
    "message_receiver",
];

/// Seconds. A task that hangs in the network must not hold up the end of the gateway.
const TIME_TO_STOP: f64 = 3.0;

/// What the bot does with an event of Slack.
#[derive(Clone, Copy)]
enum Act {
    /// It only answers that the event came.
    Nothing,
    /// This method gets the event and the message around it.
    Method(&'static str),
    /// Somebody added a reaction, or took it away.
    Reaction { is_gone: bool },
}

const ASSISTANT: Act = Act::Method("_handle_assistant_thread_lifecycle_event");

/// A mention also comes as a message with the same time. The method drops the second one of the two.
const EVENTS: [(&str, Act); 11] = [
    ("message", Act::Method("_handle_slack_message")),
    ("app_mention", Act::Method("_handle_slack_message")),
    ("app_home_opened", Act::Method("_handle_app_home_opened")),
    (
        "app_context_changed",
        Act::Method("_handle_app_context_changed"),
    ),
    ("file_shared", Act::Method("_handle_slack_file_shared")),
    ("file_created", Act::Nothing),
    ("file_change", Act::Nothing),
    ("reaction_added", Act::Reaction { is_gone: false }),
    ("reaction_removed", Act::Reaction { is_gone: true }),
    ("assistant_thread_started", ASSISTANT),
    ("assistant_thread_context_changed", ASSISTANT),
];

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.slack.adapter:_apply_slack_proxy",
        |call| {
            set_proxy(
                &Live::argument(&call, "client"),
                &Live::argument(&call, "proxy_url"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:_slack_per_request_proxy_middleware",
        |call| {
            let proxy = Live::argument(&call, "proxy_url");
            proxy
                .callback(PROXY, json!({"proxy_url": proxy}), &["client", "next_"])
                .await
                .map(|function| json!(function))
        }
    ),
    function!(PROXY, |call| {
        let client = Live::argument(&call, "client");
        async {
            set_proxy(&client, &client.given("proxy_url")).await?;
            let answer = client.given("next_").make("", ()).await?;
            Step::Ok(json!(answer))
        }
        .await
    })
    .in_step(),
    function!(
        "plugins.platforms.slack.adapter:_cancel_socket_tasks",
        |call| { stop_tasks(&Live::argument(&call, "tasks")).await }
    )
    .in_step(),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._close_workspace_clients",
        |call| { close_clients(&Live::argument(&call, "self")).await }
    )
    .in_step(),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._lazy_attr",
        |call| {
            let name: String = call.get("name")?;
            let me = Live::argument(&call, "self");
            async {
                if let Some(value) = me.child(&name).await? {
                    return Ok(json!(value));
                }
                let value = me.given("factory").make("", ()).await?;
                me.set(&name, &value).await?;
                Step::Ok(json!(value))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._start_socket_mode_handler",
        |call| { start(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._stop_socket_mode_handler",
        |call| { stop(&Live::argument(&call, "self")).await }
    )
    .in_step(),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._restart_socket_mode",
        |call| {
            let reason: String = call.get("reason")?;
            restart(&Live::argument(&call, "self"), &reason).await
        }
    )
    .in_step(),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._socket_watchdog_loop",
        |call| { watch(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._on_socket_watchdog_done",
        |call| { watch_ended(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._ensure_socket_watchdog",
        |call| { start_watch(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._on_socket_mode_task_done",
        |call| { connection_ended(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.slack.adapter_socket_lifecycle:SlackSocketLifecycleMixin._cancel_socket_watchdog",
        |call| {
            let text: String = call.get("failure_msg")?;
            stop_watch(&Live::argument(&call, "self"), &text).await
        }
    )
    .in_step(),
    function!(
        "plugins.platforms.slack.adapter_socket_lifecycle:SlackSocketLifecycleMixin.stop_inbound",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                // Slack sends a message again when it gets no answer. After this step the gateway takes no messages,
                // so an answer now would lose the message.
                me.set("_running", false).await?;
                let text = "[Slack] Watchdog task raised during stop_inbound";
                me.run("_cancel_socket_watchdog", [text]).await?;
                // A new connection that is on its way must be there first, or nobody ends it.
                let stop = me.run("_stop_socket_mode_handler", ());
                me.hold("_socket_reconnect_lock", stop).await
            }
            .await
        }
    )
    .in_step(),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._register_bolt_handlers",
        |call| { listen(&Live::argument(&call, "self")).await }
    ),
    function!(LISTENER, |call| {
        let is_gone: Option<bool> = call.get("removed")?;
        let (handler, event) = (
            Live::argument(&call, "handler"),
            Live::argument(&call, "event"),
        );
        match (Live::optional(&call, "method"), is_gone) {
            (None, _) => Ok(()),
            (Some(method), None) => method.run("", (event, method.given("body"))).await,
            (Some(method), is_gone) => {
                method
                    .run_named("", [event], json!({"removed": is_gone}))
                    .await
            }
        }
    })
    .in_step(),
    function!(OTHER_EVENT, |call| {
        let (event, body): (Value, Value) = (call.get("event")?, call.get("body")?);
        let kind = event
            .get("type")
            .or_else(|| body.get("event")?.get("type"))
            .cloned();
        let text = "[Slack] Ignoring unhandled event type=%s (no listener registered; subscribed events not handled \
                    by Hermes can be removed from the Slack app manifest via `hermes slack manifest`)";
        let kind = kind.unwrap_or_else(|| "unknown".into());
        Live::argument(&call, "logger")
            .run("debug", (text, kind))
            .await
    })
    .in_step(),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._register_plugin_action_handlers",
        |call| { listen_for_plugins(&Live::argument(&call, "self")).await }
    ),
    function!(PLUGIN_BUTTON, |call| {
        let (body, plugin): (Value, Value) = (call.get("body")?, call.get("plugin_name")?);
        plugin_pressed(
            &Live::argument(&call, "self"),
            &body,
            &text_of(Some(&plugin)),
        )
        .await
    })
    .in_step(),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.rewire_plugin_handlers",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                if let (Some(app), Some(wired)) = (
                    me.child("_app").await?,
                    me.child("_plugin_actions_app").await?,
                ) && app.same(&wired).await?
                {
                    me.run("_register_plugin_action_handlers", ()).await?;
                }
                me.other("gateway.platforms.base:BasePlatformAdapter.rewire_plugin_handlers")
                    .run("", [&me])
                    .await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._new_web_client",
        |call| {
            let token = Live::argument(&call, "token");
            async {
                let agent = format!("{HERE}hermes_user_agent");
                let agent: Value = token.function(&agent, ["HermesAgent"]).await?;
                let named = json!({"token": token, "user_agent_prefix": agent});
                let class = token.other(&format!("{HERE}AsyncWebClient"));
                let client = class.part_of_named("", (), named).await?;
                token
                    .other(&format!("{HERE}_apply_slack_proxy"))
                    .run("", (&client, token.given("proxy_url")))
                    .await?;
                Step::Ok(json!(client))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._authenticate_workspace",
        |call| { log_in(&Live::argument(&call, "self")).await }
    )
    .in_step(),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.connect",
        |call| { connect(&Live::argument(&call, "self")).await }
    )
    .in_step(),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.disconnect",
        |call| { disconnect(&Live::argument(&call, "self")).await }
    )
    .in_step(),
];

/// Whether somebody cancelled the task that gave this error.
fn is_cancelled(error: &HermesError) -> bool {
    error.class_name() == "CancelledError"
}

/// Sets the way to Slack, or takes it away. `slack_sdk` takes a proxy of the environment when nobody tells it the way.
async fn set_proxy(client: &Live<'_>, proxy: &Live<'_>) -> Step<()> {
    if client
        .function("builtins:hasattr", (client, "proxy"))
        .await?
    {
        client.set("proxy", proxy).await?;
    }
    Ok(())
}

/// Stops the tasks and waits for their end. A task that only got the order can still do something.
async fn stop_tasks(tasks: &Live<'_>) -> Step<()> {
    let mut live = Vec::new();
    for task in tasks.items().await? {
        if task.method("cancel").await?.is_none() {
            continue;
        }
        let is_done = match task.method("done").await? {
            Some(is_done) => is_done.says("", ()).await?,
            None => false,
        };
        if !is_done {
            live.push(task);
        }
    }
    if live.is_empty() {
        return Ok(());
    }
    for task in &live {
        task.run("cancel", ()).await?;
    }
    let all = new("builtins:set", [&live], json!({}));
    let wait = tasks.other(&format!("{HERE}asyncio.wait"));
    let ended = wait
        .part_of_named("", [all], json!({"timeout": TIME_TO_STOP}))
        .await?;
    let (done, still) = (ended.item(0).await?, ended.item(1).await?);
    if let Some(done) = done {
        for task in done.items().await? {
            if !task.says("cancelled", ()).await?
                && let Some(error) = task.make("exception", ()).await?
            {
                let text = "[Slack] Socket Mode task failed while stopping";
                log(tasks, "debug", text, &error).await?;
            }
        }
    }
    let count = match still {
        Some(still) => still.length().await?,
        None => 0,
    };
    if count > 0 {
        tracing::warn!(
            "[Slack] {count} Socket Mode task(s) did not stop within {TIME_TO_STOP:.1}s"
        );
    }
    Ok(())
}

/// Writes a line with an error of a task into the log of the module.
async fn log(any: &Live<'_>, level: &str, text: &str, error: &Live<'_>) -> Step<()> {
    any.other(&format!("{HERE}logger"))
        .run_named(level, ("%s", text), json!({"exc_info": error}))
        .await
}

/// Closes the clients of all workspaces, each one time.
async fn close_clients(me: &Live<'_>) -> Step<()> {
    let mut clients = Vec::new();
    clients.extend(me.child("_app.client").await?);
    let others = me.part_of("_team_clients.values", ()).await?;
    clients.extend(others.items().await?);
    let mut closed: Vec<Live<'_>> = Vec::new();
    'clients: for client in clients {
        for other in &closed {
            if client.same(other).await? {
                continue 'clients;
            }
        }
        let close = match client.method("close").await? {
            Some(close) => Some(close),
            None => client.method("aclose").await?,
        };
        if let Some(close) = close {
            close.run("", ()).await?;
        }
        closed.push(client);
    }
    Ok(())
}

/// Whether the bot has what a connection needs.
async fn is_ready(me: &Live<'_>) -> Step<bool> {
    for field in ["_app", "_app_token"] {
        match me.child(field).await? {
            Some(value) if value.is_true().await? => {}
            _ => return Ok(false),
        }
    }
    Ok(true)
}

async fn is_running(me: &Live<'_>) -> Step<bool> {
    me.is_on("_running").await
}

/// Starts the work in a task and keeps the task in this field.
async fn start_task<'a>(me: &Live<'a>, work: Option<Live<'a>>, field: &str) -> Step<Live<'a>> {
    let create = me.other(&format!("{HERE}asyncio.create_task"));
    let task = create.later("", [work]).await?;
    let task = task.ok_or_else(|| HermesError::new("builtins:TypeError", "there is no task"))?;
    me.set(field, &task).await?;
    Ok(task)
}

/// Calls this method of the bot when the task ends.
async fn tell_end(me: &Live<'_>, task: &Live<'_>, method: &str) -> Step<()> {
    let method = me.part(method).await?;
    task.run("add_done_callback", [method]).await
}

/// Opens the live connection to Slack, in a task.
async fn start(me: &Live<'_>) -> Step<()> {
    if !is_ready(me).await? {
        return Err(HermesError::new(
            "builtins:RuntimeError",
            "Socket Mode requires an initialized app and app token",
        ));
    }
    let proxy = me.child("_proxy_url").await?;
    let args = (me.part("_app").await?, me.part("_app_token").await?);
    let handler = me
        .other(&format!("{HERE}AsyncSocketModeHandler"))
        .part_of_named("", args, json!({"proxy": proxy}))
        .await?;
    me.set("_handler", &handler).await?;
    me.other(&format!("{HERE}_apply_slack_proxy"))
        .run("", (handler.part("client").await?, proxy))
        .await?;
    let work = handler.later("start_async", ()).await?;
    let task = start_task(me, work, "_socket_mode_task").await?;
    let now: f64 = me.function(&format!("{HERE}time.monotonic"), ()).await?;
    me.set("_socket_handler_started_monotonic", now).await?;
    tell_end(me, &task, "_on_socket_mode_task_done").await
}

/// Ends the live connection.
///
/// The client of the library tries to connect again forever and does not look whether somebody closed it. So all its
/// tasks must stop before it closes. See <https://github.com/slackapi/python-slack-sdk/issues/1913>.
async fn stop(me: &Live<'_>) -> Step<()> {
    let handler = me.child("_handler").await?;
    let mut tasks = vec![me.child("_socket_mode_task").await?];
    me.set("_handler", Value::Null).await?;
    me.set("_socket_mode_task", Value::Null).await?;
    if let Some(handler) = &handler {
        for name in SOCKET_TASKS {
            tasks.push(handler.child(&format!("client.{name}")).await?);
        }
    }
    me.other(&format!("{HERE}_cancel_socket_tasks"))
        .run("", [tasks])
        .await?;
    if let Some(handler) = handler
        && let Err(error) = except(handler.run("close_async", ()).await)?
    {
        let text = format!(
            "[Slack] Error while closing Socket Mode handler: {}",
            error.text()
        );
        log_error(me, MODULE, "warning", &text, &error).await?;
    }
    Ok(())
}

/// Makes a new connection for the same bot.
async fn restart(me: &Live<'_>, reason: &str) -> Step<()> {
    if !is_running(me).await? {
        return Ok(());
    }
    let work = async {
        if !is_running(me).await? || !is_ready(me).await? {
            return Ok(());
        }
        tracing::warn!("[Slack] Socket Mode unhealthy ({reason}); reconnecting");
        me.run("_stop_socket_mode_handler", ()).await?;
        if let Err(error) = except(me.run("_start_socket_mode_handler", ()).await)? {
            let text = format!("[Slack] Socket Mode reconnect failed: {}", error.text());
            log_error(me, MODULE, "error", &text, &error).await?;
        }
        Ok(())
    };
    me.hold("_socket_reconnect_lock", work).await
}

/// Looks at the connection from time to time. An error of one look must not end the watch.
async fn watch(me: &Live<'_>) -> Step<()> {
    while is_running(me).await? {
        match except(look(me).await)? {
            Ok(true) => {}
            Ok(false) => break,
            Err(error) => {
                let text = "[Slack] Socket Mode watchdog iteration failed; continuing";
                log_error(me, MODULE, "warning", text, &error).await?;
            }
        }
    }
    Ok(())
}

/// Waits, looks one time, and makes a new connection when the old one is broken. It is `false` when the bot has ended.
async fn look(me: &Live<'_>) -> Step<bool> {
    let pause: Value = me.field("_socket_watchdog_interval_s").await?;
    me.other(&format!("{HERE}asyncio.sleep"))
        .run("", [pause])
        .await?;
    if !is_running(me).await? {
        return Ok(false);
    }
    let reason = match me.child("_socket_mode_task").await? {
        None => Some("socket task missing"),
        Some(task) if task.says("done", ()).await? => Some("socket task stopped"),
        Some(_) => {
            let is_open: Option<bool> = me.call("_socket_transport_connected", ()).await?;
            if is_open == Some(false) {
                Some("transport disconnected")
            } else if me.says("_socket_ping_pong_stale", ()).await? {
                // A client can say that it is connected after its connection broke. Then only the silence shows it.
                Some("ping/pong stale")
            } else {
                None
            }
        }
    };
    if let Some(reason) = reason {
        me.run("_restart_socket_mode", [reason]).await?;
    }
    Ok(true)
}

async fn start_watch(me: &Live<'_>) -> Step<()> {
    if let Some(old) = me.child("_socket_watchdog_task").await?
        && !old.says("done", ()).await?
    {
        return Ok(());
    }
    let work = me.later("_socket_watchdog_loop", ()).await?;
    let task = start_task(me, work, "_socket_watchdog_task").await?;
    tell_end(me, &task, "_on_socket_watchdog_done").await
}

/// Ends the watch and waits for its end.
async fn stop_watch(me: &Live<'_>, text: &str) -> Step<()> {
    let task = me.child("_socket_watchdog_task").await?;
    me.set("_socket_watchdog_task", Value::Null).await?;
    let Some(task) = task else {
        return Ok(());
    };
    if task.says("done", ()).await? {
        return Ok(());
    }
    task.run("cancel", ()).await?;
    let end = me.other("asyncio:wait_for");
    match end.run("", (task, Value::Null)).await {
        Err(error) if error.is_cancel() && !is_cancelled(&error) => Err(error),
        Err(error) if !is_cancelled(&error) => log_error(me, MODULE, "debug", text, &error).await,
        _ => Ok(()),
    }
}

/// Starts the watch again when it ended without an order.
async fn watch_ended(me: &Live<'_>) -> Step<()> {
    let task = me.given("task");
    let is_own = match me.child("_socket_watchdog_task").await? {
        Some(own) => own.same(&task).await?,
        None => false,
    };
    if !is_own || task.says("cancelled", ()).await? || !is_running(me).await? {
        return Ok(());
    }
    match task.make("exception", ()).await {
        Ok(Some(error)) => {
            let text = format!(
                "[Slack] Socket Mode watchdog exited with error; restarting: {}",
                error.function::<String>("builtins:str", [&error]).await?
            );
            log(me, "warning", &text, &error).await?;
        }
        _ => tracing::warn!("[Slack] Socket Mode watchdog exited; restarting"),
    }
    me.set("_socket_watchdog_task", Value::Null).await?;
    me.run("_ensure_socket_watchdog", ()).await
}

/// Makes a new connection when the task of the old one ended without an order.
async fn connection_ended(me: &Live<'_>) -> Step<()> {
    let task = me.given("task");
    let is_own = match me.child("_socket_mode_task").await? {
        Some(own) => own.same(&task).await?,
        None => false,
    };
    if !is_own || task.says("cancelled", ()).await? || !is_running(me).await? {
        return Ok(());
    }
    let error = match task.make("exception", ()).await {
        Err(error) if is_cancelled(&error) => return Ok(()),
        error => except(error)?,
    };
    if let Err(error) = &error {
        let text = "[Slack] Could not inspect Socket Mode task exception";
        log_error(me, MODULE, "debug", text, error).await?;
    }
    if let Ok(Some(error)) = error {
        let text = format!(
            "[Slack] Socket Mode task exited with error: {}",
            error.function::<String>("builtins:str", [&error]).await?
        );
        log(me, "warning", &text, &error).await?;
    } else {
        tracing::warn!("[Slack] Socket Mode task exited unexpectedly");
    }
    let events = me
        .made_by(&format!("{HERE}asyncio.get_running_loop"), ())
        .await;
    let events = match events {
        Err(error) if error.is("builtins:RuntimeError") => return Ok(()),
        events => events?,
    };
    if let Some(events) = events {
        let work = me
            .later("_restart_socket_mode", ["socket task exited"])
            .await?;
        events.later("create_task", [work]).await?;
    }
    Ok(())
}

/// Gives each kind of message of Slack its method. It must be complete before the live connection starts.
async fn listen(me: &Live<'_>) -> Step<()> {
    let app = me.part("_app").await?;
    for (event, act) in EVENTS {
        let known = match act {
            Act::Nothing => json!({}),
            Act::Method(name) => json!({"method": me.part(name).await?}),
            Act::Reaction { is_gone } => {
                json!({"method": me.part("_handle_slack_reaction").await?, "removed": is_gone})
            }
        };
        let names = ["event", "say", "body"];
        let listener = me.callback(LISTENER, known, &names).await?;
        want(&app, "event", event, listener).await?;
    }
    // Slack switches the events of an app off when too many of them get no answer. So all other events get one too. The
    // library takes the first listener that fits, so this one comes last.
    let names = ["event", "body", "logger"];
    let listener = me.callback(OTHER_EVENT, json!({}), &names).await?;
    want(&app, "event", pattern(me, ".*").await?, listener).await?;

    let commands: Vec<Tuple<(String, Value, Value)>> = me
        .function("hermes_cli.commands_platforms:slack_native_slashes", ())
        .await?;
    let commands: Vec<_> = commands
        .iter()
        .map(|command| regex::escape(&command.items.0))
        .collect();
    let commands = if commands.is_empty() {
        "hermes".to_owned()
    } else {
        format!("(?:{})", commands.join("|"))
    };
    let commands = pattern(me, &format!("^/{commands}$")).await?;
    let method = me.child("_handle_hermes_command").await?;
    want(&app, "command", commands, method).await?;

    let button = async |name: Value, method: &str| -> Step<()> {
        want(&app, "action", name, me.child(method).await?).await
    };
    let names =
        async |of: Live<'_>| -> Step<Vec<Value>> { of.function("builtins:list", [&of]).await };
    for name in names(me.part("_APPROVAL_CHOICES").await?).await? {
        button(name, "_handle_approval_action").await?;
    }
    for name in names(me.part("_CONFIRM_CHOICES").await?).await? {
        button(name, "_handle_slash_confirm_action").await?;
    }
    button("hermes_feedback".into(), "_handle_feedback_action").await?;
    // The buttons of one message must have different names, so each answer has its number.
    let answers = pattern(me, r"^hermes_clarify_choice_\d+$").await?;
    button(json!(answers), "_handle_clarify_action").await?;
    button("hermes_clarify_other".into(), "_handle_clarify_action").await?;
    for name in names(me.other(&format!("{HERE}_MODEL_PICKER_ACTION_IDS"))).await? {
        button(name, "_handle_model_picker_action").await?;
    }
    me.run("_register_vault_code_handlers", [&app]).await?;
    me.run("_register_plugin_action_handlers", ()).await?;
    me.run("_wire_plugin_handlers", [&app]).await
}

async fn pattern<'a>(any: &Live<'a>, source: &str) -> Step<Live<'a>> {
    any.other("re:compile").part_of("", [source]).await
}

/// `app.kind(name)(listener)`.
async fn want(
    app: &Live<'_>,
    kind: &str,
    name: impl Serialize,
    listener: Option<Live<'_>>,
) -> Step<()> {
    app.part_of(kind, [name]).await?.run("", [listener]).await
}

/// Gives the buttons of plugins their functions. A plugin that comes later calls it again, and then a button that has
/// its function already must not get it two times.
async fn listen_for_plugins(me: &Live<'_>) -> Step<()> {
    let find = async {
        let plugins = me.other("hermes_cli.plugins:get_plugin_manager");
        let plugins = plugins.part_of("", ()).await?;
        let handlers = plugins.part_of("get_slack_action_handlers", ()).await?;
        handlers.items().await
    };
    let handlers = except(find.await)?.unwrap_or_else(|error| {
        let text = error.text();
        tracing::warn!("[Slack] Could not load plugin action handlers: {text}");
        Vec::new()
    });
    let app = me.child("_app").await?;
    let is_same = match (&app, me.child("_plugin_actions_app").await?) {
        (Some(app), Some(old)) => app.same(&old).await?,
        (app, old) => app.is_none() && old.is_none(),
    };
    if !is_same || me.child("_plugin_actions_wired").await?.is_none() {
        me.set("_plugin_actions_app", &app).await?;
        me.set("_plugin_actions_wired", new("builtins:set", (), json!({})))
            .await?;
    }
    let wired = me.part("_plugin_actions_wired").await?;
    let mut fresh = Vec::new();
    for handler in handlers {
        let button = handler.item(0).await?;
        let name: String = me.function("builtins:repr", [&button]).await?;
        let plugin: Value = handler.value(2).await?;
        let mark = Tuple {
            items: (name, plugin.clone()),
        };
        if !wired.says("__contains__", [&mark]).await? {
            fresh.push((button, handler, plugin, mark));
        }
    }
    let count = fresh.len();
    for (button, handler, plugin, mark) in fresh {
        let known = json!({"self": me, "cb": handler.item(1).await?, "plugin_name": plugin});
        let names = ["ack", "body", "action"];
        let listener = me.callback(PLUGIN_BUTTON, known, &names).await?;
        want(&me.part("_app").await?, "action", &button, listener).await?;
        wired.run("add", [mark]).await?;
        let text = "[Slack] Registered plugin action handler %s (from %s)";
        me.other(&format!("{HERE}logger"))
            .run("debug", (text, button, plugin))
            .await?;
    }
    if count > 0 {
        tracing::info!("[Slack] Wired {count} plugin action handler(s)");
    }
    Ok(())
}

/// A person pressed a button of a plugin. An error of the plugin must not reach the library, because Slack would send
/// the press again.
async fn plugin_pressed(me: &Live<'_>, body: &Value, plugin: &str) -> Step<()> {
    let ack = me.given("ack");
    let part = |of: &str, name: &str| body.get(of).and_then(|of| of.get(name)).cloned();
    let user = part("user", "id");
    let args = [user.clone().unwrap_or_else(|| "".into())];
    let named = json!({
        "channel_id": part("channel", "id").unwrap_or_else(|| "".into()),
        "user_name": part("user", "name").unwrap_or_else(|| "unknown".into()),
        "team_id": workspace(&json!({}), body, &installed(me).await?),
    });
    let is_ready: Value = me
        .function(&format!("{HERE}authorization_ready"), [me])
        .await?;
    let is_allowed = is_true(&is_ready)
        && is_true(
            &me.call_named("_is_interactive_user_authorized", args, named)
                .await?,
        );
    if !is_allowed {
        let user = user.map_or_else(|| "None".to_owned(), |user| str_of(&user));
        tracing::warn!("[Slack] Unauthorized plugin '{plugin}' click by {user} - ignoring");
        return ack.run("", ()).await;
    }
    let args = (&ack, me.given("body"), me.given("action"));
    if let Err(error) = except(me.given("cb").run("", args).await)? {
        let text = error.text();
        let text = format!("[Slack] Plugin '{plugin}' action handler raised: {text}");
        log_error(me, MODULE, "error", &text, &error).await?;
        except(ack.run("", ()).await)?.ok();
    }
    Ok(())
}

/// Asks Slack who the bot is in one workspace, and keeps the client of the workspace. The first one is the bot's main
/// name.
async fn log_in(me: &Live<'_>) -> Step<()> {
    let args = (me.given("token"), me.given("proxy_url"));
    let client = me.part_of("_new_web_client", args).await?;
    let answer = client.part_of("auth_test", ()).await?;
    let get =
        async |key: &str, other: &str| -> Step<Value> { answer.call("get", (key, other)).await };
    let (team, bot) = (get("team_id", "").await?, get("user_id", "").await?);
    let (name, team_name) = (get("user", "unknown").await?, get("team", "unknown").await?);
    me.put("_team_clients", &team, &client).await?;
    me.put("_team_bot_user_ids", &team, &bot).await?;
    me.put("_team_bot_names", &team, &name).await?;
    for (field, value) in [("_bot_user_id", &bot), ("_bot_display_name", &name)] {
        if me.field::<Value>(field).await?.is_null() {
            me.set(field, value).await?;
        }
    }
    let [team, name, shown] = [&team, &name, &team_name].map(str_of);
    tracing::info!("[Slack] Authenticated as @{name} in workspace {shown} (team: {team})");
    let args = (&answer, &team_name);
    me.run("_warn_if_missing_group_dm_scopes", args).await?;
    me.run("_warn_if_not_bot_token", args).await?;
    me.run("_warn_if_inchannel_without_flat_reply", [&team_name])
        .await
}

/// Connects the bot. It is `false` when that does not work, and the log says why.
async fn connect(me: &Live<'_>) -> Step<bool> {
    if !me
        .other(&format!("{HERE}SLACK_AVAILABLE"))
        .is_true()
        .await?
    {
        tracing::error!("[Slack] slack-bolt not installed. Run: pip install slack-bolt");
        let args = ("missing_dependency", "slack-bolt not installed");
        me.run_named("_set_fatal_error", args, json!({"retryable": false}))
            .await?;
        return Ok(false);
    }
    let token = me.child("config.token").await?;
    // The setting of this profile. A second profile without one must not take the one of the main profile.
    let secret = me.other(&format!("{HERE}_get_scoped_secret"));
    let app_token = secret.make("", ["SLACK_APP_TOKEN"]).await?;
    for (name, value) in [("SLACK_BOT_TOKEN", &token), ("SLACK_APP_TOKEN", &app_token)] {
        let is_there = match value {
            Some(value) => value.is_true().await?,
            None => false,
        };
        if !is_there {
            me.run("_fatal_missing_env", [name]).await?;
            return Ok(false);
        }
    }
    let proxy: Option<String> = me
        .function(&format!("{HERE}_resolve_slack_proxy_url"), ())
        .await?;
    if let Some(proxy) = proxy.as_ref().filter(|proxy| !proxy.is_empty()) {
        let shown = format!("{HERE}safe_proxy_url_for_log");
        let shown: String = me.function(&shown, [proxy]).await?;
        tracing::info!("[Slack] Using proxy for Slack transport: {shown}");
    }
    let tokens = me
        .other(&format!("{HERE}_load_slack_bot_tokens"))
        .part_of_named("", [token], json!({"quiet": false}))
        .await?;
    let args = ("slack-app-token", &app_token, "Slack app token");
    // The lock is there or not, also when one of the next steps breaks.
    let mut is_locked = false;
    let work = async {
        if !me.says("_acquire_platform_lock", args).await? {
            return Step::Ok(false);
        }
        is_locked = true;
        open(me, app_token.as_ref(), proxy.as_ref(), &tokens).await?;
        Ok(true)
    };
    let done = match work.await {
        Err(error) if !error.is_cancel() => {
            failed(me, proxy.as_ref(), &error).await.map(|()| false)
        }
        done => done,
    };
    if is_locked && !is_running(me).await? {
        me.run("_release_platform_lock", ()).await?;
    }
    done
}

/// Says in the log why there is no connection. An address of a proxy can hold a password, so an error of the proxy gets
/// its own words.
async fn failed(me: &Live<'_>, proxy: Option<&String>, error: &HermesError) -> Step<()> {
    let describe = format!("{HERE}describe_proxy_error");
    let of_proxy: Option<String> = me.function(&describe, (error, proxy)).await?;
    match of_proxy.filter(|text| !text.is_empty()) {
        Some(text) => {
            tracing::error!("[Slack] Connection failed: {text}");
            Ok(())
        }
        None => {
            let text = format!("[Slack] Connection failed: {}", error.text());
            log_error(me, MODULE, "error", &text, error).await
        }
    }
}

/// Ends what an earlier connection left, and starts a new one.
async fn open(
    me: &Live<'_>,
    app_token: Option<&Live<'_>>,
    proxy: Option<&String>,
    tokens: &Live<'_>,
) -> Step<()> {
    me.set("_running", false).await?;
    let text = "[Slack] Prior watchdog task failed while stopping";
    me.run("_cancel_socket_watchdog", [text]).await?;
    // With two connections the bot would answer each message two times.
    me.run("_stop_socket_mode_handler", ()).await?;
    me.run("_close_workspace_clients", ()).await?;
    me.set("_app", Value::Null).await?;
    me.set("_app_token", app_token).await?;
    me.set("_proxy_url", proxy).await?;
    forget(
        me,
        &["_bot_user_id", "_bot_display_name"],
        &["_team_clients", "_team_bot_user_ids", "_team_bot_names"],
    )
    .await?;

    let first = tokens.item(0).await?;
    let client = me.make("_new_web_client", (&first, proxy)).await?;
    let middleware = format!("{HERE}_slack_per_request_proxy_middleware");
    let middleware = me.made_by(&middleware, [proxy]).await?;
    let named = json!({
        "name": "hermes-slack", "token": first, "client": client, "before_authorize": middleware,
    });
    let app = me
        .other(&format!("{HERE}AsyncApp"))
        .part_of_named("", (), named)
        .await?;
    me.set("_app", &app).await?;
    let client = app.part("client").await?;
    me.other(&format!("{HERE}_apply_slack_proxy"))
        .run("", (client, proxy))
        .await?;
    for token in tokens.items().await? {
        me.run("_authenticate_workspace", (token, proxy)).await?;
    }
    me.run("_register_bolt_handlers", ()).await?;
    let start = async {
        me.run("_start_socket_mode_handler", ()).await?;
        // The watch ends when the bot does not run.
        me.set("_running", true).await?;
        me.run("_ensure_socket_watchdog", ()).await
    };
    if let Err(error) = except(start.await)? {
        me.set("_running", false).await?;
        if let Err(other) = except(me.run("_stop_socket_mode_handler", ()).await)? {
            let text = "[Slack] Cleanup after failed start raised";
            log_error(me, MODULE, "debug", text, &other).await?;
        }
        return Err(error);
    }
    let count = me.part("_team_clients").await?.length().await?;
    tracing::info!("[Slack] Socket Mode connected ({count} workspace(s))");
    me.run("_hint_allow_bots", ()).await
}

/// Sets the first fields to `None` and makes the others empty.
async fn forget(me: &Live<'_>, nothing: &[&str], empty: &[&str]) -> Step<()> {
    for field in nothing {
        me.set(field, Value::Null).await?;
    }
    for field in empty {
        me.set(field, json!({})).await?;
    }
    Ok(())
}

async fn disconnect(me: &Live<'_>) -> Step<()> {
    me.set("_running", false).await?;
    // Each open message ends now. Without that, a person sees forever that the bot writes.
    end_each(me, "_active_streams", "_seal_stream").await?;
    me.run("_active_streams.clear", ()).await?;
    let text = "[Slack] Watchdog task raised during disconnect";
    me.run("_cancel_socket_watchdog", [text]).await?;
    end_each(
        me,
        "_native_task_card_streams",
        "_stop_native_task_card_stream",
    )
    .await?;
    me.run("_stop_socket_mode_handler", ()).await?;
    me.run("_close_workspace_clients", ()).await?;
    forget(
        me,
        &["_app", "_app_token", "_proxy_url", "_bot_user_id"],
        &[
            "_team_clients",
            "_team_bot_user_ids",
            "_channel_team",
            "_dm_conversation_cache",
        ],
    )
    .await?;
    me.run("_release_platform_lock", ()).await?;
    tracing::info!("[Slack] Disconnected");
    Ok(())
}

/// Calls the method with each key and value in the field.
async fn end_each(me: &Live<'_>, field: &str, method: &str) -> Step<()> {
    let streams = me.part_of(&format!("{field}.items"), ()).await?;
    for stream in streams.items().await? {
        me.run(method, (stream.item(0).await?, stream.item(1).await?))
            .await?;
    }
    Ok(())
}
