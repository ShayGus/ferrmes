//! After each failure of the summary, Hermes waits longer before it tries again.

use serde_json::{Value, json};

use super::super::tools::{set_all, tell};
use super::main_file;
use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    python::{strip, whole_number},
    rules::{
        Rule,
        live::Live,
        values::{Object, Truth},
    },
};

/// The pause grows with the number of failures, up to the third one.
const STEPS: [f64; 3] = [1.0, 3.0, 9.0];
const LONGEST: f64 = 3600.0;
const STREAK: &str = "hygiene_failure_streak";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run:_hygiene_cooldown_for_failure",
        |call, session_key: Value, base_cooldown_seconds: f64| async {
            let gateway = Live::argument(call, "gateway");
            let count = count_failure(&gateway, &session_key).await?;
            let step = usize::try_from(count).unwrap_or(1).clamp(1, STEPS.len()) - 1;
            Ok((base_cooldown_seconds * STEPS[step]).min(LONGEST))
        }
    )
    .keeps(&["gateway"]),
    turn!(
        "gateway.run:_reset_hygiene_failure_streak",
        |call, session_key: Value| async {
            let gateway = Live::argument(call, "gateway");
            let clear = async {
                // A chat without a state stays without one.
                let state = gateway.make("_peek_session_state", [&session_key]).await?;
                match state {
                    Some(state) => state.part("persistent").await?.set(STREAK, 0).await,
                    None => Ok(()),
                }
            };
            log(clear.await, "hygiene failure streak reset failed")?;
            if let Some(store) = gateway.child("persistence").await? {
                let clear = "coordination.reset_hygiene_failure_streak";
                let named = json!({"session_key": session_key});
                let clear = store.call_named::<()>(clear, (), named).await;
                log(clear, "hygiene failure streak persistent reset failed")?;
            }
            Ok(())
        }
    )
    .keeps(&["gateway"]),
    turn!(
        "gateway.run:hygiene_compaction_recovered",
        |call,
         aborted: Truth,
         rotated: Truth,
         in_place: Truth,
         msg_count: Value,
         new_count: Value,
         approx_tokens: Value,
         new_tokens: Value| async {
            if aborted.0 || !(rotated.0 || in_place.0) {
                return Ok(Value::from(false));
            }
            let is_shorter = Live::name(call, main_file!("compression_made_progress"));
            let args = (msg_count, new_count, approx_tokens, new_tokens);
            is_shorter.call("", args).await
        }
    ),
    turn!(
        "gateway.run:_hygiene_compression_timeout_message",
        |call, total_exhausted: Truth| async {
            let say = Live::name(call, main_file!("t"));
            let text = "gateway.compress.hygiene_timeout";
            let mut text: String = say.call("", [text]).await?;
            if !total_exhausted.0 {
                let more = "gateway.compress.hygiene_timeout_doctor_hint";
                text += &say.call::<String>("", [more]).await?;
            }
            Ok(text)
        }
    ),
    turn!(
        "gateway.run:_cached_agent_for_hygiene",
        |call, session_key: Value| async {
            let gateway = Live::argument(call, "gateway");
            let Some(cache) = gateway.child("_agent_cache").await? else {
                return Ok(None);
            };
            let look = async { cache.make("get", [session_key]).await };
            let entry = match gateway.child("_agent_cache_lock").await? {
                Some(lock) if lock.is_true().await? => lock.hold("", look).await,
                _ => look.await,
            };
            let Some(entry) = except(entry)?.ok().flatten() else {
                return Ok(None);
            };
            if entry.is_one_of(&["builtins:tuple"]).await? && entry.length().await? > 0 {
                return entry.item(0).await;
            }
            Ok(Some(entry))
        }
    )
    .keeps(&["gateway"]),
    turn!(
        "gateway.run:_record_hygiene_cooldown",
        |call, session_id: Value, cooldown_seconds: f64, error: Value| async {
            let gateway = Live::argument(call, "gateway");
            let Some(store) = gateway.child("persistence").await? else {
                return Ok(());
            };
            let save = async {
                let now: f64 = gateway.function(main_file!("time.time"), NONE).await?;
                let args = (session_id, now + cooldown_seconds, error);
                tell(&store, "messages.record_compression_cooldown", args).await
            };
            log(save.await, "session hygiene cooldown persist failed")
        }
    )
    .keeps(&["gateway"]),
    turn!(
        "gateway.run:_stamp_hygiene_compression_provenance",
        |call, desc: Value, debug_label: String| async {
            let agent = Live::argument(call, "agent");
            let reason = json!({"provenance": Object::argument("provenance")});
            let stamp = agent.call_named::<()>("_touch_activity", [desc], reason);
            if except(stamp.await)?.is_err() {
                tracing::debug!("{debug_label}");
            }
            Ok(())
        }
    ),
    turn!(
        "gateway.run:_seed_hygiene_system_prompt",
        |call, session_row: Value| async {
            let row = Dictionary::or_empty(Some(&session_row));
            let prompt = row.named("system_prompt").and_then(Value::as_str);
            let is_there = prompt.is_some_and(|prompt| !strip(prompt).is_empty());
            let agent = Live::argument(call, "agent");
            let prompt = if is_there {
                let row = Object::argument("session_row");
                made("operator:getitem", &(row, "system_prompt"))
            } else {
                "".into()
            };
            let new = [
                ("_cached_system_prompt", prompt),
                // The agent for the summary has few tools, so it must not write a new prompt.
                ("_retain_seeded_system_prompt", true.into()),
            ];
            set_all(&agent, &new).await?;
            Ok(is_there)
        }
    ),
];

fn log<T>(done: Done<T>, line: &str) -> Done<()> {
    if let Err(error) = except(done)? {
        tracing::debug!("{line}: {}", error.text());
    }
    Ok(())
}

/// Counts one more failure of this chat, in the database and in the memory.
async fn count_failure(gateway: &Live<'_>, key: &Value) -> Done<i64> {
    let state = async {
        let state = gateway.part_of("_session_state", [key]).await?;
        state.part("persistent").await
    };
    let state = match except(state.await)? {
        Ok(state) => Some(state),
        Err(error) => {
            tracing::debug!("hygiene failure streak update failed: {}", error.text());
            None
        }
    };
    if let Some(store) = gateway.child("persistence").await? {
        let count = "coordination.increment_hygiene_failure_streak";
        let named = json!({"session_key": key});
        let count = async {
            let count: Value = store.call_named(count, (), named).await?;
            let count = whole_number(&count).unwrap_or(1).max(1);
            if let Some(state) = &state {
                state.set(STREAK, count).await?;
            }
            Ok(count)
        };
        match except(count.await)? {
            Ok(count) => return Ok(count),
            Err(error) => {
                tracing::debug!("hygiene failure streak persist failed: {}", error.text());
            }
        }
    }
    let Some(state) = state else {
        return Ok(1);
    };
    let count = state.field::<i64>(STREAK).await? + 1;
    state.set(STREAK, count).await?;
    Ok(count)
}
