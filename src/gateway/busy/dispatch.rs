//! A command that comes while the chat has a turn.

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use super::{Step, fifo::shown};
use crate::gateway::{
    delivery::{caught, objects::translated},
    rules::{
        Answer, Call, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Object, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    flow!("gateway.run_busy:_busy_accepted", |call| async {
        let hook = Live::name(call, "gateway.run_busy:BUSY_ACCEPTED")
            .make("get", ())
            .await?;
        if let Some(hook) = hook {
            hook.call::<Value>("", ()).await?;
        }
        Ok(())
    }),
    plain!(
        "gateway.run_busy:GatewayBusySessionMixin._command_handler_table",
        &["_COMMAND_HANDLER_ALIASES"],
        |call, names: Tuple<Vec<String>>| table(&names.items, call)?
    ),
    Rule::plain(
        "gateway.run_busy:GatewayBusySessionMixin._gateway_plain_command_handlers",
        &["_COMMAND_HANDLER_ALIASES", "_PLAIN_COMMANDS"],
        |call| table_of(call, "_PLAIN_COMMANDS"),
    ),
    Rule::plain(
        "gateway.run_busy:GatewayBusySessionMixin._gateway_idle_command_handlers",
        &["_COMMAND_HANDLER_ALIASES", "_IDLE_COMMANDS"],
        |call| table_of(call, "_IDLE_COMMANDS"),
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._send_command_ack",
        |call, text: Value, label: String| async {
            let gateway = Live::argument(call, "self");
            if let Some(sink) = sink(&gateway).await? {
                // The client of a local chat gets the text with its answer.
                return sink.call("notices.append", [text]).await;
            }
            let source = Live::argument(call, "source");
            let send = async {
                if !gateway
                    .other("gateway.bot_peer_notices:automatic_notices_allowed")
                    .says("", [&source])
                    .await?
                {
                    return Ok(());
                }
                let Some(adapter) = gateway.make("_delivery_adapter_for", [&source]).await? else {
                    return Ok(());
                };
                let chat: Value = source.field("chat_id").await?;
                let place: Value = gateway
                    .call("_thread_metadata_for_source", [&source])
                    .await?;
                let named = json!({"metadata": place});
                adapter
                    .call_named::<Value>("send", (shown(&chat), text), named)
                    .await?;
                Ok(())
            };
            if caught(send.await)?.is_err() {
                tracing::debug!("{label} ack send failed");
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._dispatch_busy_slash_command",
        |call, quick_key: Value| async { run(call, &quick_key).await }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._busy_slash_route",
        |call| async {
            let gateway = Live::argument(call, "self");
            let route = route(&gateway, &Live::argument(call, "cmd_def")).await?;
            Ok(Tuple {
                items: match route {
                    Route::Special(name) => ("special", json!(name)),
                    Route::Plain(work) => ("plain", json!(work)),
                    Route::Reject(text) => ("reject", json!(text)),
                },
            })
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._handle_pause_command",
        |call| async {
            let event = Live::argument(call, "event");
            let args = arguments(&event).await?;
            event.made_by("agent.estop:pause_command", [args]).await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._busy_start_command",
        |call, quick_key: Value| async {
            accept(&Live::argument(call, "self")).await?;
            let key = shown(&quick_key);
            tracing::info!("Ignoring /start platform ping for active session {key}");
            Ok("")
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._busy_stop_command",
        |call, quick_key: Value| async { stop(call, &quick_key).await }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._busy_new_command",
        |call, quick_key: Value| async {
            let gateway = Live::argument(call, "self");
            accept(&gateway).await?;
            let source = Live::argument(call, "source");
            let named = json!({
                "interrupt_reason": Object::name("gateway.run:_INTERRUPT_REASON_RESET"),
                "invalidation_reason": "new_command",
            });
            gateway
                .call_named::<Value>("_interrupt_and_clear_session", (quick_key, source), named)
                .await?;
            let event = Live::argument(call, "event");
            gateway.make("_handle_reset_command", [event]).await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._busy_moa_command",
        |call, quick_key: Value| async {
            let gateway = Live::argument(call, "self");
            let [event, source] = ["event", "source"].map(|name| Live::argument(call, name));
            gateway
                .made_by(
                    "gateway.session_moa_turn:queue_busy_moa",
                    (&gateway, event, quick_key, source),
                )
                .await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._busy_goal_command",
        |call| async {
            let gateway = Live::argument(call, "self");
            let event = Live::argument(call, "event");
            let args = arguments(&event).await?;
            let is_control = gateway.other("hermes_cli.goal_command:is_goal_control");
            if !is_control.says("", [args]).await? && sink(&gateway).await?.is_none() {
                let text = translated(&gateway, "gateway.busy.reject_goal", json!({})).await?;
                return Ok(json!(text));
            }
            accept(&gateway).await?;
            Ok(json!(gateway.make("_handle_goal_command", [event]).await?))
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._busy_loop_command",
        |call| async {
            let gateway = Live::argument(call, "self");
            let event = Live::argument(call, "event");
            let args = arguments(&event).await?.to_lowercase();
            let args = crate::gateway::python::strip(&args);
            if !args.is_empty() && !LOOP_CONTROLS.contains(&args) {
                let text = translated(&gateway, "gateway.busy.reject_loop", json!({})).await?;
                return Ok(json!(text));
            }
            accept(&gateway).await?;
            Ok(json!(gateway.make("_handle_loop_command", [event]).await?))
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._handle_suggestions_command",
        |call| async {
            let shown = shared(
                call,
                "hermes_cli.suggestions_cmd:handle_suggestions_command",
            )
            .await;
            match caught(shown)? {
                Ok(answer) => Ok(json!(answer)),
                Err(error) => {
                    tracing::debug!("suggestions command failed: {}", error.text());
                    let gateway = Live::argument(call, "self");
                    let error = json!({"error": error.text()});
                    let text = translated(&gateway, "gateway.suggestions.failed", error).await?;
                    Ok(json!(text))
                }
            }
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._handle_blueprint_command",
        |call| async {
            let shown = shared(call, "hermes_cli.blueprint_cmd:handle_blueprint_command").await;
            match caught(shown)? {
                Ok(answer) => Ok(answer),
                Err(error) => {
                    tracing::debug!("blueprint command failed: {}", error.text());
                    let gateway = Live::argument(call, "self");
                    let error = json!({"error": error.text()});
                    let text = translated(&gateway, "gateway.blueprint.failed", error).await?;
                    gateway
                        .made_by("hermes_cli.blueprint_cmd:BlueprintCommandResult", [text])
                        .await
                }
            }
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._check_slash_access",
        |call, canonical_cmd: String, alternatives: Tuple<Vec<String>>| async {
            let gateway = Live::argument(call, "self");
            let source = Live::argument(call, "source");
            let mut names = vec![canonical_cmd];
            names.extend(alternatives.items);
            refuse(&gateway, &source, &names).await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._slash_access_reply",
        |call, canonical: Value, args: Value| async {
            let gateway = Live::argument(call, "self");
            let names: Tuple<Vec<Value>> = gateway
                .function("gateway.slash_access:invocation_keys", (canonical, args))
                .await?;
            let mut all = vec![json!(Object::argument("source"))];
            all.extend(names.items);
            gateway.call::<Value>("_check_slash_access", all).await
        }
    ),
];

/// The words after `/loop` that only change its state.
const LOOP_CONTROLS: [&str; 11] = [
    "status", "pause", "resume", "stop", "clear", "cancel", "off", "help", "--help", "-h", "",
];

/// The function of the gateway for each command.
fn table(names: &[String], call: &Call) -> Option<Map<String, Value>> {
    let others: HashMap<String, String> = call.need("_COMMAND_HANDLER_ALIASES")?;
    let work = |name: &String| {
        let work = others.get(name).cloned();
        let work = work.unwrap_or_else(|| format!("_handle_{}_command", name.replace('-', "_")));
        Object::argument(&format!("self.{work}")).into()
    };
    Some(
        names
            .iter()
            .map(|name| (name.clone(), work(name)))
            .collect(),
    )
}

fn table_of(call: &Call, names: &str) -> Option<Answer> {
    let names: Tuple<Vec<String>> = call.need(names)?;
    Answer::of(&table(&names.items, call)?)
}

/// What the person wrote after the command.
pub(super) async fn arguments(event: &Live<'_>) -> Step<String> {
    let args: Option<String> = event.call("get_command_args", ()).await?;
    Ok(args.unwrap_or_default())
}

/// Tells a local client that the command begins now. A command that is refused does not do this.
pub(super) async fn accept(gateway: &Live<'_>) -> Step<()> {
    gateway
        .function("gateway.run_busy:_busy_accepted", ())
        .await
}

/// Where the texts of a command go when a local client sent it.
async fn sink<'a>(gateway: &Live<'a>) -> Step<Option<Live<'a>>> {
    gateway
        .made_by("gateway.session_command_sink:active_sink", ())
        .await
}

/// A command that the `hermes` command has too. It gets the place where its later messages go.
async fn shared<'a>(call: &'a Call, work: &str) -> Step<Option<Live<'a>>> {
    let gateway = Live::argument(call, "self");
    let event = Live::argument(call, "event");
    let args = arguments(&event).await?;
    let source = event.part("source").await?;
    let origin = gateway
        .made_by("gateway.run:_command_origin_for_source", [source])
        .await?;
    let named = json!({"origin": origin, "surface": "gateway"});
    let args = crate::gateway::python::strip(&args);
    gateway.other(work).make_named("", [args], named).await
}

/// What happens to a command that comes during a turn.
enum Route<'a> {
    /// There is another function for it during a turn.
    Special(String),
    /// It does the same as always.
    Plain(Live<'a>),
    /// It is refused, with the text of this key.
    Reject(Option<String>),
}

async fn route<'a>(gateway: &Live<'a>, command: &Live<'_>) -> Step<Route<'a>> {
    let policy: Option<Value> = command.known_field("busy_policy").await?;
    let policy = policy.unwrap_or_else(|| "reject".into());
    let handler: Option<Value> = command.known_field("busy_handler").await?;
    if let Some(handler) = handler.filter(is_true) {
        let handler = shown(&handler);
        let special: HashMap<String, String> = gateway.field("_BUSY_SPECIAL_HANDLERS").await?;
        if let Some(work) = special.get(&handler) {
            return Ok(Route::Special(work.clone()));
        }
        let refusals: HashMap<String, String> = gateway.field("_BUSY_REJECT_TEXT").await?;
        if let Some(text) = refusals.get(&handler) {
            return Ok(Route::Reject(Some(text.clone())));
        }
    }
    if policy == "dispatch" || policy == "interrupt_then_dispatch" {
        let name: Value = command.field("name").await?;
        let work = gateway
            .part_of("_gateway_plain_command_handlers", ())
            .await?
            .make("get", [&name])
            .await?;
        if let Some(work) = work {
            return Ok(Route::Plain(work));
        }
        let (policy, name) = (shown(&policy), shown(&name));
        tracing::warn!(
            "busy_policy={policy} for /{name} has no mid-run handler — falling back to busy-reject"
        );
    }
    Ok(Route::Reject(None))
}

async fn run(call: &Call, key: &Value) -> Step<Value> {
    let gateway = Live::argument(call, "self");
    let command = Live::argument(call, "cmd_def");
    let event = Live::argument(call, "event");
    let source = Live::argument(call, "source");
    let found = gateway.part_of("_busy_slash_route", [&command]).await?;
    let kind: String = found.value(0).await?;
    match kind.as_str() {
        "special" => {
            let work: String = found.value(1).await?;
            let answer = gateway.make(&work, (event, key, source)).await?;
            Ok(json!(answer))
        }
        "plain" => {
            accept(&gateway).await?;
            let Some(work) = found.item(1).await? else {
                return Ok(Value::Null);
            };
            let answer = gateway
                .within(
                    "_async_profile_scope_for_source",
                    [source],
                    work.make("", [event]),
                )
                .await?;
            Ok(json!(answer))
        }
        _ => {
            let mut text: Option<String> = found.value(1).await?;
            let name: Value = command.field("name").await?;
            if name == "model" {
                // `/model --runtime` changes something else, and so it has its own text.
                let args = arguments(&event).await?;
                let runtime: Value = gateway
                    .function("hermes_cli.codex_runtime_switch:runtime_flag_args", [args])
                    .await?;
                if !runtime.is_null() {
                    let refusals: HashMap<String, String> =
                        gateway.field("_BUSY_REJECT_TEXT").await?;
                    text = refusals.get("codex-runtime").cloned();
                }
            }
            let (text, values) = match text.filter(|text| !text.is_empty()) {
                Some(text) => (text, json!({})),
                None => (
                    "gateway.busy.slash_rejected".to_owned(),
                    json!({"command": name}),
                ),
            };
            let text = translated(&gateway, &text, values).await?;
            Ok(text.into())
        }
    }
}

/// `/stop` during a turn: it ends the agent and the programs that it started in this chat.
async fn stop<'a>(call: &'a Call, key: &Value) -> Step<Option<Live<'a>>> {
    let gateway = Live::argument(call, "self");
    let event = Live::argument(call, "event");
    // The person may use the command, so the app can end the answer that it writes now.
    event.call::<Value>("accept_interrupt", ()).await?;
    gateway
        .call::<Value>("_revoke_slash_confirm_for_stop", (&event, key))
        .await?;
    let agent = gateway.make("_running_agents.get", [key]).await?;
    let chat: Option<Value> = match agent {
        Some(agent) => agent.known_field("session_id").await?,
        None => None,
    };
    // Before the end of the turn: a program that the next turn starts goes on.
    let programs = gateway
        .made_by(
            "gateway.stop_processes:chat_process_ids",
            (json!({"$set": [key]}), Tuple { items: [chat] }),
        )
        .await?;
    accept(&gateway).await?;
    let named = json!({
        "interrupt_reason": Object::name("gateway.run:_INTERRUPT_REASON_STOP"),
        "invalidation_reason": "stop_command",
    });
    let source = Live::argument(call, "source");
    gateway
        .call_named::<Value>("_interrupt_and_clear_session", (key, source), named)
        .await?;
    let key = shown(key);
    tracing::info!("STOP for session {key} — agent interrupted, session lock released");
    let stopped = gateway
        .made_by("gateway.stop_processes:stop_chat_processes", [programs])
        .await?;
    gateway
        .made_by(
            "gateway.stop_processes:stopped_reply",
            ("gateway.stop.stopped", stopped),
        )
        .await
}

/// The most commands that the refusal names.
const NAMED: usize = 12;

/// The answer to a person who may not use the command under any of its names. `None` means that the person may.
async fn refuse(gateway: &Live<'_>, source: &Live<'_>, names: &[String]) -> Step<Option<String>> {
    let Some(command) = names.first().filter(|name| !name.is_empty()) else {
        return Ok(None);
    };
    let policy = gateway
        .other("gateway.slash_access:policy_for_runner_source")
        .part_of("", (gateway, source))
        .await?;
    if !policy.is_on("enabled").await? {
        return Ok(None);
    }
    let user: Value = source.field("user_id").await?;
    for name in names {
        if policy.says("can_run", (&user, name)).await? {
            return Ok(None);
        }
    }
    let app = match source.child("platform").await? {
        Some(platform) => platform.field("value").await?,
        None => "?".into(),
    };
    let (app, user) = (shown(&app), shown(&user));
    tracing::info!(
        "Slash command /{command} denied for {app}:{user} (not admin, not in user_allowed_commands)"
    );
    let allowed = policy.child("user_runnable_commands").await?;
    let allowed: Vec<String> = gateway.function("builtins:sorted", [allowed]).await?;
    let t = |name: &'static str, values| async move {
        translated(gateway, &format!("gateway.unauthorized.{name}"), values).await
    };
    let as_written = gateway.other("gateway.slash_access:display_command");
    let rest = if allowed.is_empty() {
        t("admin_only_none", json!({})).await?
    } else {
        let mut shown = Vec::new();
        for name in allowed.iter().take(NAMED) {
            shown.push(as_written.call::<String>("", [name]).await?);
        }
        let mut rest = t("admin_only_can_run", json!({})).await? + &shown.join(", ");
        if allowed.len() > NAMED {
            rest.push('…');
        }
        rest + &t("admin_only_whoami_hint", json!({})).await?
    };
    let command: String = as_written.call("", [command]).await?;
    let command = command.trim_start_matches('/');
    let values = json!({"command": command, "suffix": rest});
    t("admin_only", values).await.map(Some)
}
