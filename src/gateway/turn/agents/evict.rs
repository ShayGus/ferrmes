//! An agent leaves the memory. The chat itself stays on the disk, and its programs go on.

use serde_json::{Value, json};

use super::{
    super::tools::{in_new_thread, quiet, set_in, tell},
    signature::agent_of,
};
use crate::gateway::{
    access::ask::{Done, except},
    busy::{NONE, made},
    python::{first_letters, str_of},
    rules::{
        Rule,
        live::Live,
        values::{Object, Truth, Tuple, is_true, members},
    },
};

pub(super) const WAITS: &str = "gateway.run:_AGENT_PENDING_SENTINEL";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._evict_cached_agent",
        |call, session_key: Value, commit_memory: Truth, release_after_turn: Truth| async {
            let run = Live::argument(call, "self");
            let after_turn = release_after_turn.0;
            Box::pin(evict(&run, &session_key, commit_memory.0, after_turn)).await
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._evict_cached_agent_at_boundary",
        |call, session_key: Value| async {
            let run = Live::argument(call, "self");
            let named = json!({"commit_memory": true});
            run.call_named::<()>("_evict_cached_agent", [session_key], named)
                .await
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._spawn_release_thread",
        |call, name: String, inline_fallback: Truth, session_key: Value| async {
            let run = Live::argument(call, "self");
            let work = Object::argument("self._run_release_in_profile_scope");
            let args = ["target", "args"].map(Object::argument);
            let mut args: Vec<_> = args.iter().map(|arg| json!(arg)).collect();
            args.push(session_key);
            let start = in_new_thread(&run, work, args.clone(), json!({}), &name);
            let Err(error) = except(start.await)? else {
                return Ok(());
            };
            if !inline_fallback.0 {
                return Err(error);
            }
            // Python cannot start a thread while it ends.
            let work = run.call::<()>("_run_release_in_profile_scope", args);
            quiet(work.await).map(drop)
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._run_release_in_profile_scope",
        |call, args: Value, session_key: Value| async {
            let run = Live::argument(call, "self");
            let work = Live::argument(call, "target");
            let work = work.make("", members(&args));
            match owner_of(&run, &session_key).await? {
                Some(home) => {
                    let scope = run.other("gateway.run:_profile_runtime_scope");
                    scope.within("", [home], work).await?;
                }
                None => {
                    work.await?;
                }
            }
            Ok(())
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._commit_memory_before_soft_evict",
        |call, key: Value, boundary: Truth| async {
            const SAVE: &str = "commit_memory_session";
            let Some(agent) = Live::optional(call, "agent") else {
                return Ok(());
            };
            if agent.child(SAVE).await?.is_none() {
                return Ok(());
            }
            let has_memory = agent.child("_memory_manager").await?.is_some()
                || (boundary.0 && agent.child("context_compressor").await?.is_some());
            if !has_memory {
                return Ok(());
            }
            let key = str_of(&key);
            let save = async {
                let messages = agent.child("_session_messages").await?;
                let messages = match messages {
                    Some(list) if list.is_one_of(&["builtins:list"]).await? => Some(list),
                    _ => None,
                };
                tell(&agent, SAVE, [messages]).await
            };
            match except(save.await)? {
                Ok(()) => tracing::debug!(
                    "Committed on_session_end extraction before soft-evicting session={key} (resource eviction)"
                ),
                Err(error) => {
                    let error = error.text();
                    tracing::debug!("Pre-evict memory commit failed for {key}: {error}");
                }
            }
            Ok(())
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._commit_then_release_soft",
        |call, key: Value, boundary: Value| async {
            let run = Live::argument(call, "self");
            let agent = Live::optional(call, "agent");
            // The memory needs the clients of the agent, so it comes first.
            let save = "_commit_memory_before_soft_evict";
            tell(&run, save, (&agent, key, boundary)).await?;
            tell(&run, "_release_evicted_agent_soft", [agent]).await
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._release_evicted_agent_soft",
        |call| async {
            let Some(agent) = Live::optional(call, "agent") else {
                return Ok(());
            };
            let run = Live::argument(call, "self");
            let release = async {
                if agent.child("release_clients").await?.is_some() {
                    return tell(&agent, "release_clients", ()).await;
                }
                tell(&run, "_cleanup_agent_resources", [&agent]).await
            };
            quiet(release.await)?;
            // The messages of a long chat can take a lot of memory. The disk has them.
            let has = run.other("builtins:hasattr");
            if has.says("", (&agent, "_session_messages")).await? {
                agent.set("_session_messages", NONE).await?;
            }
            if has.says("", (&agent, "_db_flush_scan_prefix")).await? {
                agent.set("_db_flush_scan_prefix", Value::Null).await?;
            }
            Ok(())
        }
    ),
];

async fn evict(run: &Live<'_>, key: &Value, saves_memory: bool, after_turn: bool) -> Done<()> {
    let state = run.make("_peek_session_state", [key]).await?;
    if let Some(state) = &state {
        let new = [("ephemeral_pin", Value::Null), ("vc_last", Value::Null)];
        set_in(state, "conversation", &new).await?;
    }
    let args = (key, Value::Null);
    let lock = run.child("_agent_cache_lock").await?;
    let old = match lock {
        Some(lock) if lock.is_true().await? => {
            let take = run.make("_agent_cache.pop", args);
            lock.hold("", take).await?
        }
        _ => match run.child("_agent_cache").await? {
            Some(cache) => cache.make("pop", args).await?,
            None => None,
        },
    };
    let Some(old) = old else {
        return Ok(());
    };
    let agent = agent_of(&old).await?.unwrap_or(old);
    if agent.same(&run.other(WAITS)).await? {
        return Ok(());
    }
    if is_at_work(run, &agent).await? {
        if let Some(state) = state.filter(|_| after_turn) {
            tell(&state, "turn.retired_agents.append", [agent]).await?;
        }
        return Ok(());
    }
    let (work, args) = if saves_memory {
        let args = json!(Tuple {
            items: (agent, key, true),
        });
        ("self._commit_then_release_soft", args)
    } else {
        let args = json!(Tuple { items: [agent] });
        ("self._release_evicted_agent_soft", args)
    };
    let name = str_of(key);
    let name = format!("agent-evict-{}", first_letters(&name, 24));
    let named = json!({"inline_fallback": true, "session_key": key});
    let args = (Object::argument(work), args, name);
    run.call_named("_spawn_release_thread", args, named).await
}

/// Whether the agent is in the middle of a turn.
pub(super) async fn is_at_work(run: &Live<'_>, agent: &Live<'_>) -> Done<bool> {
    let busy = run.part_of("_running_agent_ids", ()).await?;
    let id = made("builtins:id", &[agent]);
    busy.says("__contains__", [id]).await
}

/// The folder of the profile that has the chat. `None` means that the work has the right profile already.
async fn owner_of(run: &Live<'_>, key: &Value) -> Done<Option<Value>> {
    let has_profiles = "agent.secret_scope:is_multiplex_active";
    if !run.other(has_profiles).says("", NONE).await? {
        return Ok(None);
    }
    let mut home = None;
    let store = run.child("session_store").await?;
    if let Some(store) = store.filter(|_| is_true(key)) {
        let find = store.make("_profile_home_for_key", [key]).await;
        match except(find)? {
            Ok(Some(found)) => home = Some(found),
            Ok(None) => {
                let named = match store.child("_named_profile_for_key").await? {
                    Some(find) => find.call("", [key]).await?,
                    None => Value::Null,
                };
                if is_true(&named) {
                    tracing::warn!(
                        "Profile {} owning {} has no home; releasing under the default profile, so its \
                         end-of-session memory is not saved",
                        crate::gateway::python::repr(&named),
                        str_of(key)
                    );
                }
            }
            Err(_) => {
                let key = str_of(key);
                tracing::warn!(
                    "Could not resolve the owning profile for {key}; releasing under the default profile"
                );
            }
        }
    }
    let home = match home {
        Some(home) if home.is_true().await? => made("pathlib:Path", &[home]),
        _ => made("hermes_constants:get_default_hermes_root", &NONE),
    };
    let scope = "agent.secret_scope:current_secret_scope";
    if run.made_by(scope, NONE).await?.is_none() {
        return Ok(Some(home));
    }
    if !is_true(key) {
        return Ok(None);
    }
    let name = "hermes_constants:hermes_home_key";
    let now = made("hermes_constants:get_hermes_home", &NONE);
    let names = (made(name, &[now]), made(name, &[&home]));
    let is_same: bool = run.function("operator:eq", names).await?;
    Ok((!is_same).then_some(home))
}
