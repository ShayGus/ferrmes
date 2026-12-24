//! Cheap looks into the store of a profile: is there work at all? They are `gateway/run_idle_gates.py` and
//! `gateway/run_loop_acceptance.py` of Hermes.
//!
//! The gateway looks after each profile again and again, and to load a profile costs time. A store that cannot be read
//! counts as one with work.

use serde_json::{Value, json};

use super::objects::method;
use crate::gateway::{
    commands::step::{Step, except, log_error},
    python::{is_true, parse, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner, plain},
        values::HermesPath,
    },
};

const MODULE: &str = "gateway.run_idle_gates";
const STORE: &str = "gateway.run_idle_gates:_profile_session_db_probe";
const OWNED: &str = "gateway.run_loop_acceptance:loop_tick_is_current.<locals>.owned";
const METADATA: &str = ".event.metadata";
const MESSAGE: &str = ".event.message_id";

pub(super) const RULES: &[Rule] = &[
    flow!(STORE, |call, profile_home: HermesPath| async {
        let near = Live::name(call, "hermes_cli.goals.manager:_get_session_db");
        let home = profile_home.path.display().to_string();
        let old = near
            .other("hermes_constants:set_hermes_home_override")
            .make("", [&home])
            .await?;
        let store = near.make("", ()).await;
        near.function::<Value>("hermes_constants:reset_hermes_home_override", [old])
            .await?;
        match except(store)? {
            Ok(store) => Ok(store),
            Err(error) => {
                let text = format!("session-db probe failed for {home}");
                log_error(&near, MODULE, "debug", &text, &error).await?;
                Ok::<_, HermesError>(None)
            }
        }
    }),
    flow!(
        "gateway.run_idle_gates:_gate",
        |call, profile_home: HermesPath| async {
            let has_work = Live::argument(call, "store_has_work");
            gate(&has_work, &profile_home, None).await
        }
    ),
    flow!(
        "gateway.run_idle_gates:profile_has_active_heartbeat",
        |call, profile_home: HermesPath| async {
            let has_work = Live::name(call, "hermes_cli.heartbeat:store_has_active_heartbeat");
            gate(&has_work, &profile_home, None).await
        }
    ),
    flow!(
        "gateway.run_idle_gates:profile_active_heartbeat_ids",
        |call, profile_home: HermesPath| async {
            let read = Live::name(call, "hermes_cli.heartbeat:store_active_heartbeat_ids");
            let Some(store) = read.made_by(STORE, [&profile_home]).await? else {
                return Ok(None);
            };
            match except(read.make("", [store]).await)? {
                Ok(ids) => Ok(ids),
                Err(error) => {
                    let home = profile_home.path.display();
                    let text =
                        format!("heartbeat id probe failed for {home}; keeping the full sweep");
                    log_error(&read, MODULE, "debug", &text, &error).await?;
                    Ok::<_, HermesError>(None)
                }
            }
        }
    ),
    flow!(
        "gateway.run_idle_gates:profile_has_active_loop",
        |call, profile_home: HermesPath| async {
            let has_work = Live::name(call, "hermes_cli.loops:store_has_active_loop");
            gate(&has_work, &profile_home, None).await
        }
    ),
    flow!(
        "gateway.run_idle_gates:profile_has_pending_handoff",
        |call, profile_home: HermesPath| async {
            let near = Live::name(call, STORE);
            let look = "coordination.has_pending_handoffs";
            gate(&near, &profile_home, Some(look)).await
        }
    ),
    flow!("gateway.run_idle_gates:off_loop_gate", |call| async {
        let runner = Live::argument(call, "runner");
        let Some(aside) = method(&runner, "_run_in_executor_with_context").await? else {
            return Ok(true);
        };
        let has_work: Value = aside.call("", [runner.given("probe")]).await?;
        Ok::<_, HermesError>(is_true(&has_work))
    }),
    plain!(
        "gateway.run_loop_acceptance:loop_tick_id",
        &[METADATA, MESSAGE],
        |call| {
            let about: Option<Value> = call.maybe(METADATA).ok()?;
            let token = about.as_ref().and_then(|about| about.get("loop_tick_id"));
            let token = token.and_then(Value::as_str);
            match token.filter(|token| !token.is_empty()) {
                Some(token) => Some(token.to_owned()),
                None => claim(&call.maybe::<Value>(MESSAGE).ok()?.unwrap_or_default()),
            }
        }
    ),
    plain!(
        "gateway.run_loop_acceptance:claim_of_identity",
        &[],
        |call, identity: Value| claim(&identity)
    ),
    flow!(
        "gateway.run_loop_acceptance:loop_tick_is_current",
        |call, session_id: Value| async {
            let runner = Live::argument(call, "runner");
            let event = Live::optional(call, "event");
            let tick: Value = runner
                .function("gateway.run_loop_acceptance:loop_tick_id", [&event])
                .await?;
            if tick.is_null() {
                return Ok(true);
            }
            let logger = runner.other("gateway.run_loop_acceptance:logger");
            let is_paused: Value = runner
                .function("agent.estop:check_paused", ("loop", logger))
                .await?;
            let is_paused = is_true(&is_paused);
            let mut ids = vec![session_id];
            if let Some(event) = &event {
                let about: Option<Value> = event.known_field("metadata").await?;
                ids.extend(about.and_then(|about| about.get("gateway_session_id").cloned()));
            }
            ids.retain(is_true);
            ids.dedup();
            let known = json!({"ids": ids, "tick": tick, "paused": is_paused});
            let is_owned = runner.callback(OWNED, known, &[]).await?;
            let is_owned: Value = runner
                .call("_run_in_executor_with_context", [is_owned])
                .await?;
            if is_true(&is_owned) {
                return Ok(true);
            }
            if !is_paused {
                let tick = str_of(&tick);
                tracing::info!(
                    "Dropping a /loop tick whose loop was stopped or replaced before it ran ({tick})"
                );
            }
            Ok::<_, HermesError>(false)
        }
    ),
    inner!(
        OWNED,
        |call, ids: Vec<Value>, tick: Value, paused: bool| async {
            let loops = Live::name(call, "hermes_cli.loops:LoopManager");
            for id in ids {
                let owner = loops
                    .part_of_named("", (), json!({"session_id": id}))
                    .await?;
                if is_true(&owner.call("owns_tick", [&tick]).await?) {
                    if paused {
                        // The tick stays due, and the gateway starts it after the pause.
                        let how = json!({"keep_due": true});
                        owner.call_named::<Value>("abandon_tick", (), how).await?;
                    }
                    return Ok(!paused);
                }
            }
            Ok::<_, HermesError>(false)
        }
    ),
];

/// Whether the store of this profile has work. `has_work` is a function that gets the store, unless the store has a
/// method for it.
async fn gate(has_work: &Live<'_>, home: &HermesPath, method: Option<&str>) -> Step<Value> {
    let Some(store) = has_work.made_by(STORE, [home]).await? else {
        return Ok(true.into());
    };
    let found = match method {
        Some(method) => store.call(method, ()).await,
        None => has_work.call("", [store]).await,
    };
    match except(found)? {
        Ok(found) => Ok(found),
        Err(error) => {
            let home = home.path.display();
            let text = format!("idle probe failed for {home}; keeping the full sweep");
            log_error(has_work, MODULE, "debug", &text, &error).await?;
            Ok(true.into())
        }
    }
}

/// The last part of `["loop-tick", route, token]`.
fn claim(identity: &Value) -> Option<String> {
    let text = identity.as_str()?;
    if !text.starts_with(r#"["loop-tick""#) {
        return None;
    }
    match parse(text).ok()?.as_array()?.as_slice() {
        [_, _, Value::String(token)] => Some(token.clone()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_identity_has_a_claim() {
        let claim = |text: &str| claim(&text.into());
        assert_eq!(
            claim(r#"["loop-tick", "a:b", "t1"]"#).as_deref(),
            Some("t1")
        );
        assert_eq!(claim(r#"["loop-tick", "a:b"]"#), None);
        assert_eq!(claim(r#"["loop-tick", "a:b", 1]"#), None);
        assert_eq!(claim(r#"["loop-tick""#), None);
        assert_eq!(claim(r#"["other", "a", "b"]"#), None);
    }
}
