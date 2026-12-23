//! Stop, and a correction of a running turn. Both can come before the turn has its agent. Then the owner keeps them for
//! exactly this turn.

use serde_json::{Value, json};

use super::open_chat;
use crate::gateway::{
    busy::{NONE, Step, fields, session_of},
    commands::step::refusal,
    rules::{
        Call, Rule,
        live::Live,
        macros::flow,
        values::{Tuple, is_true},
    },
};

const WAKE: &str = "gateway.run_plugin_injection:wake_background_wait";

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_authority:SessionAuthority.interrupt",
        |call, generation: Value| async { interrupt(call, &generation).await }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._classic_turn_holds",
        |call, route: Value| async {
            let owner = Live::argument(call, "self");
            let gateway = owner.part("runner").await?;
            let Some(runs) = gateway.child("_is_session_running").await? else {
                return Ok(false);
            };
            let route = [route];
            if !is_true(&runs.call("", &route).await?) {
                return Ok(false);
            }
            let now: f64 = owner.function("time:monotonic", ()).await?;
            let known = (&route[0], 0.0);
            let last: f64 = owner.call("_classic_evict_at.get", known).await?;
            if now - last >= 1.0 {
                owner.put("_classic_evict_at", &route[0], now).await?;
                gateway
                    .call::<Value>("_hm_evict_idle_stale_agent", &route)
                    .await?;
                if is_true(&runs.call("", &route).await?) {
                    let evict = "gateway.session_authority:evict_reaped_agent_off_loop";
                    owner
                        .function::<Value>(evict, (&gateway, &route[0]))
                        .await?;
                }
            }
            Ok(is_true(&runs.call("", &route).await?))
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._runs_own_agent",
        |call| async {
            let owner = Live::argument(call, "self");
            let session = session_of(&Live::argument(call, "ref")).await?;
            let live = open_chat(&owner, &session).await?;
            let gateway = owner.part("runner").await?;
            let Some(agents) = gateway.child("_running_agents").await? else {
                return Ok(false);
            };
            let route: Value = live.field("route").await?;
            let key = "gateway.session_detached:running_key";
            let key: Value = owner.function(key, (&gateway, route, session)).await?;
            if !agents.is_true().await? {
                return Ok(false);
            }
            match agents.make("get", [key]).await? {
                // The mark of a turn that does not have its agent yet.
                Some(agent) => {
                    let mark = owner.other("gateway.run:_AGENT_PENDING_SENTINEL");
                    Ok(!agent.same(&mark).await?)
                }
                None => Ok(false),
            }
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.steer_agent",
        |call, generation: Value, text: Value, voice: Value| async {
            steer(call, generation, text, voice).await
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.adopt_agent",
        |call, session_id: Value, generation: Value| async {
            let owner = Live::argument(call, "self");
            let live = owner.make("sessions.get", [&session_id]).await?;
            let work = adopt(&owner, &session_id, &generation);
            match live {
                Some(live) => live.hold("event_stream.lock", work).await,
                None => work.await,
            }
        }
    ),
];

/// The turn that has its own agent, and that agent.
async fn adopted<'a>(owner: &Live<'a>, session: &Value) -> Step<(Value, Option<Live<'a>>)> {
    let Some(own) = owner.make("adopted.get", [session]).await? else {
        return Ok((Value::Null, None));
    };
    Ok((own.value(0).await?, own.make("__getitem__", [1]).await?))
}

async fn interrupt<'a>(call: &'a Call, turn: &Value) -> Step<Option<Live<'a>>> {
    let owner = Live::argument(call, "self");
    let near = Live::argument(call, "ref");
    let actor = Live::argument(call, "actor");
    owner
        .call::<()>("authorize", (actor, &near, "session:control"))
        .await?;
    let handle = owner.part_of("_handle", [&near]).await?;
    let (now, state): (Value, Value) =
        fields(&handle, &["execution_generation", "execution_state"]).await?;
    if now != *turn {
        return Err(refusal("stale_generation"));
    }
    let session = session_of(&near).await?;
    let live = open_chat(&owner, &session).await?;
    let mut agent = None;
    if state == "running" {
        if live.field::<Value>("handed_off_generation").await? == *turn {
            return Err(refusal("runtime_draining"));
        }
        // The turn takes its agent under the same lock, so it sees the Stop, or the Stop sees the agent.
        let work = async {
            let (own, mut agent) = adopted(&owner, &session).await?;
            if own != *turn {
                // The work ended, and only its result is not saved yet. The agent could already have the next turn.
                let stamp: Value = {
                    let stamp = ["execution_generation"];
                    live.call("event_stream.execution.get", stamp).await?
                };
                let runs: Value = owner.call("executing.get", [&session]).await?;
                let is_over = stamp == *turn && runs != *turn;
                agent = if is_over {
                    None
                } else {
                    owner.make("agent", [&near]).await?
                };
                if !is_over && !owner.says("_runs_own_agent", [&near]).await? {
                    owner.put("pending_stops", &session, turn).await?;
                }
            }
            if agent.is_some() {
                owner.put("delivered_stops", &session, turn).await?;
            }
            Ok(agent)
        };
        agent = live.hold("event_stream.lock", work).await?;
        let wait = "gateway.session_managed_worker:wait_for_hold_stop";
        owner
            .function::<Value>(wait, (&owner, &session, turn))
            .await?;
    }
    // Stop ends this turn and not the background work of the chat.
    let named = json!({"person_input": true});
    owner
        .other(WAKE)
        .call_named::<Value>("", (&owner, &near), named)
        .await?;
    if let Some(agent) = agent {
        let stop = "agent.interrupt_compat:request_hard_interrupt";
        owner.function::<Value>(stop, [agent]).await?;
    }
    owner.make("_handle", [near]).await
}

/// The agent that gets a correction now. When the turn has no agent yet, the correction waits for it.
async fn steer(call: &Call, turn: Value, text: Value, voice: Value) -> Step<Value> {
    let owner = Live::argument(call, "self");
    let near = Live::argument(call, "ref");
    let named = json!({"person_input": true});
    owner
        .other(WAKE)
        .call_named::<Value>("", (&owner, &near), named)
        .await?;
    let session = session_of(&near).await?;
    let (own, mut agent) = adopted(&owner, &session).await?;
    if own != turn {
        agent = None;
        if owner.says("_runs_own_agent", [&near]).await? {
            agent = owner.make("agent", [&near]).await?;
        }
    }
    let takes = "gateway.session_busy_controls:adopts_owner_agent";
    if agent.is_some() || text.is_null() || !owner.other(takes).says("", (&owner, &near)).await? {
        let items = (agent, false);
        return Ok(json!(Tuple { items }));
    }
    let client: Value = call.get("client").unwrap_or_default();
    let items = (text, voice, client);
    let new = Tuple { items };
    let mut waiting = Vec::new();
    if let Some(old) = owner.make("pending_steers.get", [&session]).await?
        && old.value::<Value>(0).await? == turn
    {
        let old = old.part_of("__getitem__", [1]).await?;
        waiting = old.items().await?.iter().map(|old| json!(old)).collect();
    }
    waiting.push(json!(new));
    let items = (turn, waiting);
    owner
        .put("pending_steers", session, Tuple { items })
        .await?;
    let items = (Value::Null, true);
    Ok(json!(Tuple { items }))
}

/// The turn has its agent now. It gets the Stop and the corrections that came before. A Stop for an older turn that is
/// still in the agent does not count.
async fn adopt(owner: &Live<'_>, session: &Value, turn: &Value) -> Step<()> {
    let agent = owner.given("agent");
    let items = (turn, &agent);
    owner.put("adopted", session, Tuple { items }).await?;
    let clear = agent.child("clear_interrupt").await?;
    let last: Value = owner.call("delivered_stops.pop", (session, turn)).await?;
    if last != *turn
        && let Some(clear) = clear
    {
        clear.call::<Value>("", NONE).await?;
    }
    if owner.call::<Value>("pending_stops.get", [session]).await? == *turn {
        owner
            .call::<()>("pending_stops.__delitem__", [session])
            .await?;
        let fire = "gateway.run_runtime:fire_latched_stop";
        owner
            .function::<Value>(fire, (owner, session, turn, &agent))
            .await?;
    }
    let known = (session, Value::Null);
    if let Some(waiting) = owner.make("pending_steers.pop", known).await?
        && waiting.value::<Value>(0).await? == *turn
    {
        let texts = waiting.part_of("__getitem__", [1]).await?;
        if texts.is_true().await? {
            let deliver = "gateway.session_busy_controls:deliver_latched_steers";
            owner
                .function::<Value>(deliver, (owner, session, agent, texts))
                .await?;
        }
    }
    Ok(())
}
