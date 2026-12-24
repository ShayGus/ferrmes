//! `/stop` and `/new` end the running turn of a chat.

use serde_json::{Value, json};

use super::super::tools::{in_new_thread, inside, set_in, tell};
use crate::gateway::{
    access::ask::{Done, except, must},
    python::{first_letters, str_of},
    rules::{
        Rule,
        live::Live,
        values::{Object, Truth, is_true},
    },
};

const WAITS: &str = "gateway.run:_AGENT_PENDING_SENTINEL";
const IS_CURRENT: &str =
    "gateway.run_agent_cache:GatewayAgentCacheMixin._interrupt_running_turn.<locals>.<lambda>";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._interrupt_running_turn",
        |call, session_key: Value| async {
            let run = Live::argument(call, "self");
            let reasons = ["interrupt_reason", "tool_reason"].map(Object::argument);
            let programs = match agent_of(&run, &session_key).await? {
                Some(agent) if works(&agent).await? => {
                    interrupt(&agent, &session_key, reasons).await?
                }
                _ => None,
            };
            let named = json!({"reason": Object::argument("invalidation_reason")});
            let next = "_invalidate_session_run_generation";
            let next: Value = run.call_named(next, [&session_key], named).await?;
            // The next turn can start a program before this thread looks. Then the number is another one.
            if let Some((task, before)) = programs {
                let known = json!({"self": run, "session_key": session_key, "generation": next});
                let named = json!({
                    "source": "gateway_turn_interrupt",
                    "is_still_current": run.callback(IS_CURRENT, known, &[]).await?,
                });
                let name = format!("gateway-turn-reaper-{}", first_letters(&str_of(&task), 12));
                let work = Object::name("gateway.run:_reap_gateway_turn_processes");
                let start = in_new_thread(&run, work, vec![task, json!(before)], named, &name);
                start.await?;
            }
            Ok(next)
        }
    ),
    inner!(
        IS_CURRENT,
        |call, session_key: Value, generation: i64| async {
            let run = Live::argument(call, "self");
            let is_current = "_is_session_run_current";
            run.says(is_current, (session_key, generation)).await
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._interrupt_and_clear_session",
        |call, session_key: Value, release_running_state: Truth| async {
            if !is_true(&session_key) {
                return Ok(());
            }
            let stop = Stop {
                run: Live::argument(call, "self"),
                source: Live::argument(call, "source"),
                key: session_key,
            };
            Box::pin(stop.all(release_running_state.0)).await
        }
    ),
];

/// The agent in the running turn of the chat, or the thing that holds its place.
async fn agent_of<'a>(run: &Live<'a>, key: &Value) -> Done<Option<Live<'a>>> {
    match run.make("_peek_session_state", [key]).await? {
        Some(state) => state.child("turn.agent").await,
        None => Ok(None),
    }
}

/// Whether the agent is there already.
async fn works(agent: &Live<'_>) -> Done<bool> {
    Ok(agent.is_true().await? && !agent.same(&agent.other(WAITS)).await?)
}

/// Stops the agent. The answer says which programs belong to the turn, and which ones were there before it.
async fn interrupt<'a>(
    agent: &Live<'a>,
    key: &Value,
    [reason, tool]: [Object; 2],
) -> Done<Option<(Value, Live<'a>)>> {
    let stop = agent.other("gateway.run:request_hard_interrupt");
    let named = json!({"tool_reason": tool});
    let stopped = stop.call_named::<Value>("", (agent, reason), named).await;
    if except(stopped)?.is_err() {
        let key = str_of(key);
        tracing::warn!("Failed to interrupt running agent for {key}; continuing");
    }
    let task: Option<Value> = agent.known_field("_gateway_turn_process_task_id").await?;
    let before = agent.child("_gateway_turn_process_baseline").await?;
    Ok(task.filter(is_true).zip(before))
}

struct Stop<'a> {
    run: Live<'a>,
    source: Live<'a>,
    key: Value,
}

impl Stop<'_> {
    async fn all(&self, releases_place: bool) -> Done<()> {
        let (run, key) = (&self.run, &self.key);
        let state = run.make("_peek_session_state", [key]).await?;
        let agent = match &state {
            Some(state) => state.child("turn.agent").await?,
            None => None,
        };
        let joined = "gateway.run_plugin_injection:person_input_joined_turn";
        run.made_by(joined, (run, key)).await?;
        let reasons = json!({
            "interrupt_reason": Object::argument("interrupt_reason"),
            "invalidation_reason": Object::argument("invalidation_reason"),
        });
        let turn: Value = run
            .call_named("_interrupt_running_turn", [key], reasons)
            .await?;
        let works = match &agent {
            Some(agent) => works(agent).await?,
            None => false,
        };
        if let Some(agent) = &agent
            && agent.same(&run.other(WAITS)).await?
        {
            let cancel = "gateway.run_turn_setup_guard:cancel_preagent_setup";
            run.made_by(cancel, (run, key)).await?;
        }
        self.stop_helpers(agent.as_ref()).await?;
        if works && except(self.tell_plugins().await)?.is_err() {
            tracing::debug!("agent_loop_stopped hook dispatch failed");
        }
        let adapter = run.make("_delivery_adapter_for", [&self.source]).await?;
        if let Some(adapter) = &adapter
            && adapter.is_true().await?
        {
            self.stop_chat(adapter).await?;
            if adapter.child("get_pending_message").await?.is_some() {
                self.keep_wake(adapter).await?;
            }
        }
        if let Some(state) = &state {
            let new = [("pending_command_text", Value::Null)];
            set_in(state, "persistent", &new).await?;
        }
        if releases_place {
            let named = json!({"run_generation": turn});
            run.call_named::<()>("_drop_turn_slot", [key], named)
                .await?;
        }
        Ok(())
    }

    /// Agents that work in the background for this chat stop too.
    async fn stop_helpers(&self, agent: Option<&Live<'_>>) -> Done<()> {
        let parent = match agent {
            Some(agent) => agent.known_field::<Value>("session_id").await?,
            None => None,
        };
        let parent = parent.as_ref().filter(|parent| is_true(parent));
        let named = json!({
            "session_key": self.key,
            "reason": Object::argument("invalidation_reason"),
            "parent_session_id": parent.map_or_else(String::new, str_of),
        });
        let stop = self
            .run
            .other("agent.subagents.background:interrupt_for_session");
        stop.make_named("", (), named).await.map(drop)
    }

    async fn tell_plugins(&self) -> Done<()> {
        let app = match self.source.child("platform").await? {
            Some(app) if app.is_true().await? => app.field("value").await?,
            _ => Value::from(""),
        };
        let named = json!({
            "session_key": self.key,
            "platform": app,
            "reason": Object::argument("interrupt_reason"),
            "invalidation_reason": Object::argument("invalidation_reason"),
        });
        let tell = self.run.other("hermes_cli.plugins:invoke_hook");
        tell.make_named("", ["agent_loop_stopped"], named)
            .await
            .map(drop)
    }

    /// The chat app stops what it shows for the turn.
    async fn stop_chat(&self, adapter: &Live<'_>) -> Done<()> {
        const STOP: &str = "interrupt_session_activity";
        let class = must(self.run.made_by("builtins:type", [adapter]).await?)?;
        let Some(stop) = class.method(STOP).await? else {
            return Ok(());
        };
        let place = self.run.make("_thread_metadata_for_source", [&self.source]);
        let place = place.await?;
        let takes = self.run.other("gateway.run_agent_cache:_accepts_keyword");
        let mut named = json!({});
        if takes.says("", (stop, "metadata")).await? {
            named = json!({"metadata": place});
        }
        let args = (&self.key, inside(&self.source, "chat_id"));
        adapter.make_named(STOP, args, named).await.map(drop)
    }

    /// The old message of the person goes away. A message of Hermes itself, such as the end of a job, must stay.
    async fn keep_wake(&self, adapter: &Live<'_>) -> Done<()> {
        let key = &self.key;
        let mut wake = None;
        if let Some(waiting) = adapter.make("get_pending_message", [key]).await?
            && waiting.is_on("internal").await?
        {
            wake = Some(waiting);
        }
        if wake.is_none()
            && let Some(queue) = self.run.make("_overflow_queue", [key]).await?
        {
            for event in queue.items().await? {
                if event.is_on("internal").await? {
                    tell(&queue, "remove", [&event]).await?;
                    wake = Some(event);
                    break;
                }
            }
        }
        match wake {
            Some(wake) => adapter.put("_pending_messages", key, wake).await,
            None => Ok(()),
        }
    }
}
