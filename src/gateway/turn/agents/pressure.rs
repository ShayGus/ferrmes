//! Agents that nobody uses leave the memory: the oldest ones when there are too many, when the memory is full, or
//! after a long time without a message.

use serde_json::{Value, json};

use super::{
    super::tools::{quiet, tell},
    evict::is_at_work,
    signature::agent_of,
};
use crate::gateway::{
    access::ask::{Done, except},
    busy::{NONE, fields, made},
    python::{first_letters, str_of},
    rules::{
        Rule,
        live::Live,
        values::{Object, Tuple},
    },
};

const WAITS: &str = "gateway.run:_AGENT_PENDING_SENTINEL";
const IS_SAVED: &str = "gateway.agent_cache_pressure:transcript_persistence_caught_up";
const MAY_GO: &str = "gateway.run_agent_cache:GatewayAgentCacheMixin._sweep_agent_cache_under_pressure.<locals>.\
                      _is_evictable";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.agent_cache_pressure:transcript_persistence_caught_up",
        |call| async {
            let agent = Live::argument(call, "agent");
            let count: Option<Value> = agent.known_field("_last_flushed_db_idx").await?;
            let count = count.filter(|count| !count.is_boolean());
            let messages = agent.child("_session_messages").await?;
            let (Some(count), Some(messages)) = (count.and_then(|count| count.as_i64()), messages)
            else {
                return Ok(false);
            };
            if !messages.is_one_of(&["builtins:list"]).await? {
                return Ok(false);
            }
            Ok(i64::try_from(messages.length().await?).is_ok_and(|all| count >= all))
        }
    ),
    turn!(
        "gateway.agent_cache_pressure:plan_pressure_evictions",
        |call, max_evictions: i64, protect_recent: i64| async {
            let may_go = Live::argument(call, "is_evictable");
            let all = Live::argument(call, "ordered_entries").items().await?;
            let mut plan = Vec::new();
            // One very long chat can fill the memory alone, so half of the chats can always go.
            let kept = usize::try_from(protect_recent).unwrap_or(0);
            let end = all.len() - kept.min(all.len() / 2);
            for entry in &all[..end] {
                if i64::try_from(plan.len()).is_ok_and(|count| count >= max_evictions) {
                    break;
                }
                let key: Value = entry.value(0).await?;
                if may_go.says("", (&key, entry.item(1).await?)).await? {
                    plan.push(entry.clone());
                }
            }
            Ok(plan)
        }
    )
    .keeps(&["ordered_entries", "is_evictable"]),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._sweep_agent_cache_under_pressure",
        |call| async { Box::pin(sweep_for_memory(&Live::argument(call, "self"))).await }
    ),
    inner!(MAY_GO, |call| async {
        let Some(agent) = Live::optional(call, "agent") else {
            return Ok(false);
        };
        let run = Live::argument(call, "self");
        Ok(is_free(&run, &agent).await? && run.other(IS_SAVED).says("", [&agent]).await?)
    }),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._release_pressure_batch",
        |call| async {
            let run = Live::argument(call, "self");
            let plan = Live::argument(call, "plan");
            while plan.length().await? > 0 {
                let row = made("operator:getitem", &(&plan, 0));
                let key: Value = run.function("operator:getitem", (row, 0)).await?;
                let work = Object::argument("self._commit_then_release_soft");
                // Rust must not get the agent, or its memory stays full until the end of this function.
                let row = made("operator:call", &(Object::argument("plan.pop"), 0));
                let args = made("builtins:tuple", &[made("builtins:reversed", &[row])]);
                let release = "_run_release_in_profile_scope";
                let released = tell(&run, release, (work, args, &key)).await;
                if let Err(error) = except(released)? {
                    let key = str_of(&key);
                    tracing::debug!("Pressure release failed for {key}: {}", error.text());
                }
            }
            let trim = run.other("hermes_cli.mem_trim:trim_memory");
            let why = json!({"force": true, "reason": "agent_cache_pressure"});
            quiet(trim.call_named::<Value>("", (), why).await).map(drop)
        }
    )
    .keeps(&["plan"]),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._enforce_agent_cache_cap",
        |call| async { Box::pin(keep_count(&Live::argument(call, "self"))).await }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._sweep_idle_cached_agents",
        |call| async { Box::pin(sweep_old(&Live::argument(call, "self"))).await }
    ),
];

/// Whether the agent is there and does nothing.
async fn is_free(run: &Live<'_>, agent: &Live<'_>) -> Done<bool> {
    Ok(!agent.same(&run.other(WAITS)).await? && !is_at_work(run, agent).await?)
}

/// The chats with their agents, from the oldest one to the newest one.
async fn rows<'a>(cache: &Live<'a>) -> Done<Vec<(Value, Option<Live<'a>>)>> {
    let entries = cache.part_of("items", ()).await?.items().await?;
    let mut all = Vec::new();
    for row in entries {
        all.push((row.value(0).await?, row.item(1).await?));
    }
    Ok(all)
}

async fn sweep_for_memory(run: &Live<'_>) -> Done<usize> {
    let bounds = run.part_of("_agent_cache_bounds", ()).await?;
    let limits = ["memory_high_mb", "max_evictions_per_pass", "protect_recent"];
    let (most, count, kept): (Option<i64>, Value, Value) = fields(&bounds, &limits).await?;
    let cache = run.child("_agent_cache").await?;
    let lock = run.child("_agent_cache_lock").await?;
    let (Some(most), Some(cache), Some(lock)) = (most.filter(|most| *most != 0), cache, lock)
    else {
        return Ok(0);
    };
    if !cache.is_true().await? {
        return Ok(0);
    }
    let used = "gateway.agent_cache_pressure:read_anon_rss_mb";
    let used: Option<i64> = run.function(used, NONE).await?;
    let Some(used) = used.filter(|used| *used >= most) else {
        return Ok(0);
    };
    let choose = async {
        let mut all = Vec::new();
        for (key, entry) in rows(&cache).await? {
            let agent = match entry {
                Some(entry) => agent_of(&entry).await?.or(Some(entry)),
                None => None,
            };
            all.push((key, agent));
        }
        let may_go = run
            .callback(MAY_GO, json!({"self": run}), &["key", "agent"])
            .await?;
        let entries: Vec<_> = all.iter().map(|items| Tuple { items }).collect();
        let named = json!({
            "is_evictable": may_go,
            "max_evictions": count,
            "protect_recent": kept,
        });
        let plan = run.other("gateway.agent_cache_pressure:plan_pressure_evictions");
        let plan = plan.part_of_named("", [entries], named).await?;
        let mut keys = Vec::new();
        for row in plan.items().await? {
            let key: Value = row.value(0).await?;
            cache.make("pop", (&key, Value::Null)).await?;
            keys.push(str_of(&key));
        }
        Ok((all, plan, keys))
    };
    let (all, plan, keys) = lock.hold("", choose).await?;
    if keys.is_empty() {
        let (mut busy, mut unsaved) = (0, 0);
        for agent in all.iter().filter_map(|(_, agent)| agent.as_ref()) {
            if is_at_work(run, agent).await? {
                busy += 1;
            } else if is_free(run, agent).await? && !run.other(IS_SAVED).says("", [agent]).await? {
                unsaved += 1;
            }
        }
        let why = if unsaved > 0 && busy == 0 {
            " — transcripts are not reaching the session DB (session persistence disabled or failing?); the memory \
             valve cannot shed sessions until they persist."
        } else {
            " — memory will keep climbing until those turns finish."
        };
        tracing::warn!(
            "Agent cache pressure: anon RSS {used}MB over budget {most}MB but no evictable session ({} cached, \
             {busy} mid-turn, {unsaved} blocked on un-flushed persistence){why}",
            all.len()
        );
        return Ok(0);
    }
    let count = keys.len();
    tracing::warn!(
        "Agent cache pressure: anon RSS {used}MB over budget {most}MB — evicting {count} LRU session(s): {}",
        keys.join(", ")
    );
    let thread = json!({
        "target": Object::argument("self._release_pressure_batch"),
        "args": Tuple { items: [&plan] },
        "daemon": true,
        "name": "agent-cache-pressure",
    });
    let start = async {
        let new = run.other("threading:Thread");
        let thread = new.part_of_named("", (), thread).await?;
        tell(&thread, "start", ()).await
    };
    if except(start.await)?.is_err() {
        tell(run, "_release_pressure_batch", [plan]).await?;
    }
    Ok(count)
}

/// The agent saves its memory and closes its connections, in another thread.
async fn release(run: &Live<'_>, kind: &str, key: &Value, agent: &Live<'_>) -> Done<()> {
    let name = str_of(key);
    let name = format!("agent-cache-{kind}-{}", first_letters(&name, 24));
    let work = Object::argument("self._commit_then_release_soft");
    let args = Tuple {
        items: (agent, key),
    };
    let named = json!({"inline_fallback": false, "session_key": key});
    run.call_named("_spawn_release_thread", (work, args, name), named)
        .await
}

/// The oldest agents go when there are more than the limit. An agent in a turn stays.
async fn keep_count(run: &Live<'_>) -> Done<()> {
    let Some(cache) = run.child("_agent_cache").await? else {
        return Ok(());
    };
    if cache.child("move_to_end").await?.is_none() {
        return Ok(());
    }
    let most: usize = run.call("_agent_cache_cap", ()).await?;
    let extra = cache.length().await?.saturating_sub(most);
    let keys = made("itertools:islice", &(&cache, extra));
    let keys: Vec<Value> = run.function("builtins:list", [keys]).await?;
    let mut plan = Vec::new();
    for key in keys {
        let agent = match cache.make("get", [&key]).await? {
            Some(entry) => agent_of(&entry).await?,
            None => None,
        };
        if let Some(agent) = &agent
            && is_at_work(run, agent).await?
        {
            continue;
        }
        plan.push((key, agent));
    }
    for (key, _) in &plan {
        cache.make("pop", (key, Value::Null)).await?;
    }
    let count = cache.length().await?;
    if count > most {
        tracing::warn!(
            "Agent cache over cap ({count} > {most}); {} excess slot(s) held by mid-turn agents — will re-check on \
             next insert.",
            count - most
        );
    }
    for (key, agent) in plan {
        tracing::info!(
            "Agent cache at cap; evicting LRU session={} (cache_size={count})",
            str_of(&key)
        );
        if let Some(agent) = agent
            && !run.says("_compact_then_release", (&key, &agent)).await?
        {
            release(run, "evict", &key, &agent).await?;
        }
    }
    Ok(())
}

async fn sweep_old(run: &Live<'_>) -> Done<usize> {
    let cache = run.child("_agent_cache").await?;
    let lock = run.child("_agent_cache_lock").await?;
    let (Some(cache), Some(lock)) = (cache, lock) else {
        return Ok(0);
    };
    let now: f64 = run
        .function("gateway.run_agent_cache:time.time", NONE)
        .await?;
    let most: f64 = run.call("_agent_cache_idle_ttl", ()).await?;
    let choose = async {
        let mut old = Vec::new();
        for (key, entry) in rows(&cache).await? {
            let Some(entry) = entry else { continue };
            let Some(agent) = agent_of(&entry).await? else {
                continue;
            };
            if is_at_work(run, &agent).await? {
                continue;
            }
            let last: Option<Value> = agent.known_field("_last_activity_ts").await?;
            let last = last.and_then(|last| last.as_f64());
            if let Some(last) = last.filter(|last| now - last > most) {
                old.push((key, agent, now - last));
            }
        }
        for (key, ..) in &old {
            cache.make("pop", (key, Value::Null)).await?;
        }
        Ok(old)
    };
    let old = lock.hold("", choose).await?;
    for (key, agent, idle) in &old {
        tracing::info!(
            "Agent cache idle-TTL evict: session={} (idle={idle:.0}s)",
            str_of(key)
        );
        if !run.says("_compact_then_release", (key, agent)).await? {
            release(run, "idle", key, agent).await?;
        }
    }
    Ok(old.len())
}
