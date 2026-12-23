//! The short text that says what happens to a message of a busy chat.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::{Step, fifo::shown, running::Agent};
use crate::gateway::{
    delivery::{caught, objects::translated},
    python,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{HermesPath, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._busy_steer_ack_enabled",
        |call, session_key: Value| async {
            let gateway = Live::argument(call, "self");
            let name = ["HERMES_GATEWAY_BUSY_STEER_ACK_ENABLED"];
            let variable: Option<String> = gateway.function("os:environ.get", name).await?;
            let is_on = match variable {
                Some(value) => {
                    let value = python::strip(&value).to_lowercase();
                    ["1", "true", "yes", "on"].contains(&value.as_str())
                }
                None => shows(&Live::argument(call, "event"), "busy_steer_ack_enabled").await?,
            };
            if !is_on {
                let key = shown(&session_key);
                tracing::debug!("Busy steer ack suppressed for session {key}");
            }
            Ok(is_on)
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._BUSY_DEMOTED_TAIL",
        |call| async {
            translated(
                &Live::argument(call, "self"),
                "gateway.busy.demoted_tail",
                json!({}),
            )
            .await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._compose_busy_ack_message",
        |call,
         now: f64,
         is_steer_mode: Value,
         is_queue_mode: Value,
         is_redirect_mode: Value,
         demoted_for_subagents: Value,
         demoted_for_compression: Value| async {
            let ack = Ack {
                gateway: Live::argument(call, "self"),
                event: Live::argument(call, "event"),
                state: Live::optional(call, "_busy_state"),
                agent: Live::optional(call, "running_agent"),
                now,
            };
            let mode = if is_true(&is_steer_mode) {
                Mode::Steer
            } else if is_true(&is_queue_mode) {
                Mode::Queue
            } else if is_true(&is_redirect_mode) {
                Mode::Redirect
            } else {
                Mode::Interrupt
            };
            let because_of_helpers = is_true(&demoted_for_subagents);
            let why = match mode {
                Mode::Queue if because_of_helpers => Some("subagent_working"),
                Mode::Queue if is_true(&demoted_for_compression) => Some("compressing"),
                _ => None,
            };
            ack.text(mode, why).await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._send_busy_ack_reply",
        |call, message: Value| async {
            let gateway = Live::argument(call, "self");
            let [event, adapter] = ["event", "adapter"].map(|name| Live::argument(call, name));
            let sent = gateway
                .call::<Value>("_send_busy_reply", (event, adapter, message))
                .await;
            if let Err(error) = caught(sent)? {
                tracing::debug!("Failed to send busy-ack: {}", error.text());
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._busy_interrupt_and_ack",
        |call, session_key: Value| async {
            let gateway = Live::argument(call, "self");
            let [event, adapter, end] =
                ["event", "adapter", "_steer"].map(|name| Live::argument(call, name));
            let state = Live::optional(call, "_busy_state");
            let agent = Live::optional(call, "running_agent");
            interrupt_and_tell(&gateway, &session_key, event, adapter, state, agent, &end).await
        }
    ),
];

/// What the gateway does with the message.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// The agent reads it with its next step.
    Steer,
    /// It waits for the end of the turn.
    Queue,
    /// The agent begins again with it.
    Redirect,
    /// The turn ends, and the message is the next one.
    Interrupt,
}

impl Mode {
    /// The name for the hint in the first answer of this kind.
    fn name(self) -> &'static str {
        match self {
            Self::Steer => "steer",
            Self::Queue => "queue",
            Self::Redirect => "redirect",
            Self::Interrupt => "interrupt",
        }
    }

    /// The start of the names of its texts.
    fn texts(self) -> &'static str {
        match self {
            Self::Steer => "steered",
            Self::Queue => "queued",
            Self::Redirect => "redirected",
            Self::Interrupt => "interrupting",
        }
    }
}

/// A setting of what the app of the message shows. Without it the thing is on.
async fn shows(event: &Live<'_>, setting: &str) -> Step<bool> {
    let config = event
        .made_by("gateway.run:_load_gateway_config", ())
        .await?;
    let app = event.part("source.platform").await?;
    let app: Value = event
        .function("gateway.run:_platform_config_key", [app])
        .await?;
    let value: Value = event
        .function(
            "gateway.display_config:resolve_display_setting",
            (config, app, setting, true),
        )
        .await?;
    Ok(is_true(&value))
}

/// The answer to a message of a busy chat.
struct Ack<'a> {
    gateway: Live<'a>,
    event: Live<'a>,
    state: Option<Live<'a>>,
    agent: Option<Live<'a>>,
    now: f64,
}

impl Ack<'_> {
    async fn t(&self, name: &str, values: Value) -> Step<String> {
        translated(&self.gateway, &format!("gateway.busy.{name}"), values).await
    }

    /// `why` is the reason when a message waits that the settings let interrupt the turn.
    async fn text(&self, mode: Mode, why: Option<&str>) -> Step<String> {
        let none = json!({});
        let details = self.details().await?;
        let detail = if details.is_empty() {
            String::new()
        } else {
            let comma = self.t("ack_detail_joiner", none.clone()).await?;
            let detail = json!({"detail": details.join(&comma)});
            self.t("ack_detail_wrap", detail).await?
        };
        let (mut head, mut tail) = (
            format!("{}_head", mode.texts()),
            format!("{}_tail", mode.texts()),
        );
        if let Some(why) = why {
            head = format!("{why}_head");
            "demoted_tail".clone_into(&mut tail);
        }
        if mode == Mode::Steer {
            let has_helpers: Value = self
                .gateway
                .call("_agent_has_active_subagents", [&self.agent])
                .await?;
            if is_true(&has_helpers) {
                "steered_subagents_head".clone_into(&mut head);
                "steered_subagents_tail".clone_into(&mut tail);
            }
        }
        let parts = json!({
            "head": self.t(&head, none.clone()).await?, "detail": detail, "tail": self.t(&tail, none).await?,
        });
        let text = self.t("ack", parts).await?;
        match caught(self.with_hint(mode).await)? {
            Ok(Some(hint)) => Ok(format!("{text}\n\n{hint}")),
            Ok(None) => Ok(text),
            Err(error) => {
                let error = error.text();
                tracing::debug!("Failed to apply busy-input onboarding hint: {error}");
                Ok(text)
            }
        }
    }

    /// How long the agent works, how many steps it took, and which tool it uses.
    async fn details(&self) -> Step<Vec<String>> {
        let mut details = Vec::new();
        if shows(&self.event, "busy_ack_detail").await?
            && let Some(Agent(agent)) = Agent::at_work(self.agent.clone()).await?
        {
            // A part that is ready stays when the next one fails.
            caught(self.add_details(&agent, &mut details).await)?.ok();
        }
        Ok(details)
    }

    async fn add_details(&self, agent: &Live<'_>, details: &mut Vec<String>) -> Step<()> {
        let work: Map<String, Value> = agent.call("get_activity_summary", ()).await?;
        let get = |name: &str| work.get(name).filter(|value| is_true(value));
        let start: Option<Value> = match &self.state {
            Some(state) => state.field("turn.started_ts").await?,
            None => None,
        };
        let start = start.as_ref().and_then(python::number);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the minutes since the start are a small number"
        )]
        let minutes = start
            .filter(|start| *start != 0.0)
            .map_or(0, |start| ((self.now - start) / 60.0) as i64);
        if minutes > 0 {
            details.push(self.t("elapsed_min", json!({"minutes": minutes})).await?);
        }
        if let Some(limit) = get("max_iterations") {
            let steps = work.get("api_call_count").cloned().unwrap_or(json!(0));
            let progress = agent
                .function(
                    "agent.session_activity:format_iteration_progress",
                    (steps, limit),
                )
                .await?;
            details.push(progress);
        }
        if let Some(tool) = get("current_tool") {
            details.push(self.t("running_tool", json!({"tool": tool})).await?);
        }
        Ok(())
    }

    /// Tells the person one time that there is a setting for this. `None` means that the person knows it.
    async fn with_hint(&self, mode: Mode) -> Step<Option<String>> {
        let gateway = &self.gateway;
        let config = gateway
            .made_by("gateway.run:_load_gateway_config", ())
            .await?;
        let flag: Value = gateway
            .other("agent.onboarding:BUSY_INPUT_FLAG")
            .field("")
            .await?;
        let is_known: Value = gateway
            .function("agent.onboarding:is_seen", (config, &flag))
            .await?;
        if is_true(&is_known) {
            return Ok(None);
        }
        let hint: String = gateway
            .function("agent.onboarding:busy_input_hint_gateway", [mode.name()])
            .await?;
        let home: HermesPath = gateway.other("gateway.run:_hermes_home").field("").await?;
        let path = home.path.join(Path::new("config.yaml"));
        gateway
            .function::<Value>("agent.onboarding:mark_seen", (HermesPath { path }, flag))
            .await?;
        Ok(Some(hint))
    }
}

/// The person gets such an answer at most one time in this many seconds.
const PAUSE: f64 = 30.0;

/// Ends the turn, if the message must interrupt it, and tells the person what happens.
async fn interrupt_and_tell(
    gateway: &Live<'_>,
    key: &Value,
    event: Live<'_>,
    adapter: Live<'_>,
    state: Option<Live<'_>>,
    agent: Option<Live<'_>>,
    end: &Live<'_>,
) -> Step<()> {
    let mode: String = end.field("effective_mode").await?;
    let is_redirected = is_true(&end.field("redirected").await?);
    if mode == "interrupt"
        && !is_redirected
        && let Some(Agent(agent)) = Agent::at_work(agent.clone()).await?
    {
        gateway
            .call::<Value>(
                "_interrupt_running_agent_for_busy_event",
                (&event, &adapter, agent),
            )
            .await?;
    }
    let is_on: String = gateway
        .function(
            "os:environ.get",
            ("HERMES_GATEWAY_BUSY_ACK_ENABLED", "true"),
        )
        .await?;
    if is_on.to_lowercase() != "true" {
        tracing::debug!("Busy ack suppressed for session {}", shown(key));
        return Ok(());
    }
    // Before the look at the settings, which costs more.
    let now: f64 = gateway.function("time:time", ()).await?;
    let last: f64 = match &state {
        Some(state) => state.field("turn.busy_ack_ts").await?,
        None => 0.0,
    };
    if now - last < PAUSE {
        return Ok(());
    }
    if mode == "steer" {
        let is_on: Value = gateway
            .call("_busy_steer_ack_enabled", (&event, key))
            .await?;
        if !is_true(&is_on) {
            return Ok(());
        }
    }
    let chat = gateway.part_of("_session_state", [key]).await?;
    chat.part("turn").await?.set("busy_ack_ts", now).await?;
    let because_of_helpers: Value = end.field("demoted_for_subagents").await?;
    let because_of_length: Value = end.field("demoted_for_compression").await?;
    let named = json!({
        "is_steer_mode": mode == "steer", "is_queue_mode": mode == "queue",
        "is_redirect_mode": mode == "interrupt" && is_redirected,
        "demoted_for_subagents": because_of_helpers, "demoted_for_compression": because_of_length,
    });
    let text: Value = gateway
        .call_named(
            "_compose_busy_ack_message",
            (&event, now, state, agent),
            named,
        )
        .await?;
    gateway
        .call("_send_busy_ack_reply", (event, adapter, text))
        .await
}
