//! The place of a running turn: only one turn works in a chat, and an old one must not touch the place of a new one.

use serde_json::{Value, json};

use super::super::tools::{quiet, set_in, tell};
use crate::gateway::{
    access::ask::{Done, except, must},
    busy::{NONE, made},
    python::{first_letters, str_of},
    rules::{
        Rule,
        live::Live,
        values::{Object, Tuple, is_true, members},
    },
};

const PEEK: &str = "_peek_session_state";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._persist_active_agents",
        |call| async {
            let run = Live::argument(call, "self");
            let count: Value = run.call("_active_work_count", ()).await?;
            let write = run.other("gateway.run:_write_runtime_status_quiet");
            let count = json!({"active_agents": count});
            write.call_named::<()>("", (), count).await?;
            let running = run.make("_running_agent_items", ()).await?;
            let chat = made("operator:itemgetter", &[0]);
            let chats = made("builtins:map", &(chat, running));
            let note = "gateway.run_agent_cache:observe_running_chats";
            run.function::<()>(note, [chats]).await
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._release_running_agent_state",
        |call, session_key: Value, run_generation: Value| async {
            let run = Live::argument(call, "self");
            if !is_true(&session_key) {
                return Ok(false);
            }
            let is_current = "_is_session_run_current";
            if !run_generation.is_null()
                && !run.says(is_current, (&session_key, run_generation)).await?
            {
                return Ok(false);
            }
            if let Some(state) = run.make(PEEK, [&session_key]).await? {
                clear(&run, &state, &session_key).await?;
            }
            tell(&run, "_persist_active_agents", ()).await?;
            Ok(true)
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._drop_turn_slot",
        |call, session_key: Value, run_generation: Value| async {
            let run = Live::argument(call, "self");
            let named = json!({"run_generation": run_generation});
            run.call_named::<()>("_release_running_agent_state", [&session_key], named)
                .await?;
            tell(&run, "_evict_cached_agent", [&session_key]).await?;
            let state = run.make(PEEK, [&session_key]).await?;
            let locks = run.child("_turn_leases").await?;
            let (Some(state), Some(locks)) = (state, locks) else {
                return Ok(());
            };
            // The end of an old turn that hangs may never come, so its lock goes here.
            let now: Option<i64> = state.field("persistent.run_generation").await?;
            let held = state.part("turn.lease_tokens").await?;
            let turns: Vec<i64> = run.function("builtins:list", [&held]).await?;
            for turn in turns.into_iter().filter(|turn| *turn < now.unwrap_or(0)) {
                let lock = held.make("pop", [turn]).await?;
                if except(locks.call::<Value>("release", [lock]).await)?.is_err() {
                    let key = str_of(&session_key);
                    tracing::debug!("Failed to release displaced turn lease gen {turn} for {key}");
                }
            }
            Ok(())
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._held_turn_lease",
        |call, session_key: Value, run_generation: Value| async {
            let run = Live::argument(call, "self");
            let Some(locks) = run.child("_turn_leases").await? else {
                return Ok(None);
            };
            if !is_true(&session_key) {
                return Ok(None);
            }
            let Some(state) = run.make(PEEK, [session_key]).await? else {
                return Ok(None);
            };
            let held = state.part("turn.lease_tokens").await?;
            let has_one = held.says("__contains__", [run_generation]).await?;
            Ok(has_one.then_some(Tuple {
                items: (locks, held),
            }))
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._release_turn_lease",
        |call, session_key: Value, run_generation: Value| async {
            let run = Live::argument(call, "self");
            let Some((locks, held)) = held(&run, &session_key, &run_generation).await? else {
                return Ok(Value::from(false));
            };
            let lock = held.make("pop", [run_generation]).await?;
            let done = except(locks.call("release", [lock]).await)?;
            Ok(done.unwrap_or_else(|_| {
                tracing::debug!("Failed to release turn lease");
                false.into()
            }))
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._rebind_turn_lease",
        |call, session_key: Value, run_generation: Value, new_session_id: Value| async {
            let run = Live::argument(call, "self");
            if !is_true(&new_session_id) {
                return Ok(Value::from(false));
            }
            let Some((locks, held)) = held(&run, &session_key, &run_generation).await? else {
                return Ok(Value::from(false));
            };
            let lock = made("operator:getitem", &(held, run_generation));
            let done = except(locks.call("rebind", (lock, new_session_id)).await)?;
            Ok(done.unwrap_or_else(|_| {
                tracing::debug!("Failed to rebind turn lease");
                false.into()
            }))
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._clear_conversation_scope",
        |call, session_key: Value, reason: Value| async {
            if !is_true(&session_key) {
                return Ok(());
            }
            let run = Live::argument(call, "self");
            if let Some(state) = run.make(PEEK, [&session_key]).await? {
                tell(&state, "conversation.clear", ()).await?;
            }
            let names = run.other("gateway.run:_CONVERSATION_SCOPED_STATE");
            let names: Value = names.field("").await?;
            for name in members(&names).into_iter().flatten() {
                forget(&run, &str_of(name), &session_key).await?;
            }
            let clear = "_clear_session_boundary_security_state";
            tell(&run, clear, [&session_key]).await?;
            let [key, reason] = [&session_key, &reason].map(str_of);
            tracing::debug!("Cleared conversation scope for {key} ({reason})");
            Ok(())
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._clear_session_boundary_security_state",
        |call, session_key: Value| async {
            if !is_true(&session_key) {
                return Ok(());
            }
            let run = Live::argument(call, "self");
            Box::pin(clear_rights(&run, &session_key)).await
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._begin_session_run_generation",
        |call, session_key: Value| async {
            if !is_true(&session_key) {
                return Ok(0);
            }
            let run = Live::argument(call, "self");
            let state = run.part_of("_session_state", [session_key]).await?;
            let next = state.field::<i64>("persistent.run_generation").await? + 1;
            let new = [("run_generation", next.into())];
            set_in(&state, "persistent", &new).await?;
            Ok(next)
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._invalidate_session_run_generation",
        |call, session_key: Value, reason: Value| async {
            let run = Live::argument(call, "self");
            let restore = "_restore_pending_one_turn_model_override";
            tell(&run, restore, [&session_key]).await?;
            let next = "_begin_session_run_generation";
            let next: i64 = run.call(next, [&session_key]).await?;
            if is_true(&reason) {
                let [key, reason] = [&session_key, &reason].map(str_of);
                tracing::info!("Invalidated run generation for {key} → {next} ({reason})");
            }
            Ok(next)
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._current_session_run_generation",
        |call, session_key: Value| async {
            let run = Live::argument(call, "self");
            match run.make(PEEK, [session_key]).await? {
                Some(state) => state.field("persistent.run_generation").await,
                None => Ok(0_i64),
            }
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._is_session_run_current",
        |call, session_key: Value, generation: i64| async {
            if !is_true(&session_key) {
                return Ok(true);
            }
            let run = Live::argument(call, "self");
            let now = "_current_session_run_generation";
            Ok(run.call::<i64>(now, [session_key]).await? == generation)
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._bind_adapter_run_generation",
        |call, session_key: Value, generation: Option<i64>| async {
            let Some(adapter) = Live::optional(call, "adapter") else {
                return Ok(());
            };
            let Some(generation) = generation.filter(|_| is_true(&session_key)) else {
                return Ok(());
            };
            if !adapter.is_true().await? {
                return Ok(());
            }
            let bind = async {
                let Some(active) = adapter.child("_active_sessions").await? else {
                    return Ok(());
                };
                match active.make("get", [session_key]).await? {
                    Some(event) => event.set("_hermes_run_generation", generation).await,
                    None => Ok(()),
                }
            };
            quiet(bind.await).map(drop)
        }
    ),
];

async fn held<'a>(run: &Live<'a>, key: &Value, turn: &Value) -> Done<Option<(Live<'a>, Live<'a>)>> {
    let Some(held) = run.make("_held_turn_lease", (key, turn)).await? else {
        return Ok(None);
    };
    let locks = must(held.item(0).await?)?;
    let held = must(held.item(1).await?)?;
    Ok(Some((locks, held)))
}

/// Ends the turn in the state of the chat.
async fn clear(run: &Live<'_>, state: &Live<'_>, key: &Value) -> Done<()> {
    let turn = state.part("turn").await?;
    if let Some(lease) = turn.child("lease").await? {
        let release = "gateway.active_lease_io:release_soon";
        run.function::<()>(release, [lease]).await?;
    }
    tell(&turn, "clear", ()).await?;
    let old = turn.part("retired_agents").await?;
    let agents = old.items().await?;
    if agents.is_empty() {
        return Ok(());
    }
    turn.set("retired_agents", NONE).await?;
    let name = str_of(key);
    let name = format!("agent-retire-{}", first_letters(&name, 24));
    for agent in agents {
        let release = Object::argument("self._release_evicted_agent_soft");
        let agent = Tuple { items: [agent] };
        let named = json!({"inline_fallback": true, "session_key": key});
        run.call_named::<()>("_spawn_release_thread", (release, agent, &name), named)
            .await?;
    }
    Ok(())
}

/// `self.name.pop(key, None)`, if the field is a plain dictionary.
async fn forget(run: &Live<'_>, name: &str, key: &Value) -> Done<()> {
    let Some(all) = run.child(name).await? else {
        return Ok(());
    };
    if all.is_one_of(&["builtins:dict"]).await? {
        all.make("pop", (key, Value::Null)).await?;
    }
    Ok(())
}

/// A new conversation starts without the permissions of the old one.
async fn clear_rights(run: &Live<'_>, key: &Value) -> Done<()> {
    forget(run, "_pending_skills_reload_notes", key).await?;
    if let Some(state) = run.make(PEEK, [key]).await? {
        let new = [
            ("approvals", Value::Null),
            ("update_prompt_pending", false.into()),
        ];
        set_in(&state, "persistent", &new).await?;
    }
    for (clear, what) in [
        ("approval.slash_confirm:clear", "slash-confirm"),
        ("approval.gate:clear_session", "approval"),
    ] {
        let clear = run.function::<Value>(clear, [key]).await;
        if let Err(error) = except(clear)? {
            tracing::debug!(
                "Failed to clear {what} state for session boundary {}: {}",
                str_of(key),
                error.text()
            );
        }
    }
    // `None` means that the next conversation follows the settings again.
    if let Some(store) = run.child("session_store").await? {
        let clear = store.call::<Value>("set_session_yolo", (key, Value::Null));
        if except(clear.await)?.is_err() {
            let key = str_of(key);
            tracing::warn!("Failed to clear persisted yolo for session boundary {key}");
        }
    }
    Ok(())
}
