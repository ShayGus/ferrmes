//! The goal, the loop and the heartbeat of a chat in the form that a client shows.

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::super::{loose::text, step::Step};
use crate::gateway::{
    python::{json_compact_line, sorted},
    rules::{Rule, live::Live, values::is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "tui_gateway.methods_session_control:_safe_goal_snapshot",
        |call| {
            let any = Live::name(&call, "time:time");
            let state: Value = call.get("state")?;
            goal(&any, &state).await
        }
    ),
    function!(
        "tui_gateway.methods_session_control:_extract_wait_barrier",
        |call| {
            let any = Live::name(&call, "time:time");
            let state: Value = call.get("state")?;
            let state = state["f"].as_object()?;
            barrier(&any, state).await
        }
    ),
    function!(
        "tui_gateway.methods_session_control:_safe_loop_snapshot",
        |call| {
            let state: Value = call.get("state")?;
            let waits_for_goal: Value = call.get("deferred_by_goal")?;
            Step::Ok(repeated(&state, waits_for_goal))
        }
    ),
    function!(
        "tui_gateway.methods_session_control:_safe_heartbeat_snapshot",
        |call| {
            let state: Value = call.get("state")?;
            Step::Ok(heartbeat(&state))
        }
    ),
    function!(
        "tui_gateway.methods_session_control:_snapshot_revision",
        |call| {
            let parts = json!({
                "goal": call.get::<Value>("goal")?,
                "loop": call.get::<Value>("loop")?,
                "heartbeat": call.get::<Value>("heartbeat")?,
            });
            Step::Ok(revision(parts))
        }
    ),
    function!(
        "tui_gateway.methods_session_control:_snapshot_updated_at",
        |call| {
            let states: [(Value, &str); 3] = [
                (call.get("goal_state")?, "last_turn_at"),
                (call.get("loop_state")?, "last_fired_at"),
                (call.get("heartbeat_state")?, "last_fired_at"),
            ];
            Step::Ok(last_change(&states))
        }
    ),
];

type Fields = Map<String, Value>;

/// The fields of a stored state. A state that the person cleared counts as none.
fn fields(state: &Value) -> Option<&Fields> {
    let fields = state.get("f")?.as_object()?;
    (fields.get("status")? != "cleared").then_some(fields)
}

fn pick(fields: &Fields, names: &[&str]) -> Fields {
    let field = |name: &&str| {
        let value = fields.get(*name).cloned().unwrap_or_default();
        ((*name).to_owned(), value)
    };
    names.iter().map(field).collect()
}

/// Adds the fields that have a value.
fn add(shown: &mut Fields, fields: &Fields, names: &[(&str, &str)]) {
    for (name, shown_name) in names {
        if let Some(value) = fields.get(*name).filter(|value| is_true(value)) {
            shown.insert((*shown_name).to_owned(), value.clone());
        }
    }
}

async fn goal(any: &Live<'_>, state: &Value) -> Step<Option<Fields>> {
    let Some(state) = fields(state) else {
        return Ok(None);
    };
    let mut shown = Fields::new();
    let parts = [
        "outcome",
        "verification",
        "constraints",
        "boundaries",
        "stop_when",
    ];
    let contract = state
        .get("contract")
        .and_then(|contract| contract["f"].as_object());
    let gates = state.get("gates").and_then(Value::as_array);
    let gates = gates.into_iter().flatten();
    let names = [
        "command",
        "timeout_seconds",
        "max_retries",
        "attempts",
        "last_exit_code",
    ];
    let gates = gates.filter_map(|gate| Some(pick(gate["f"].as_object()?, &names)));
    shown.insert(
        "title".into(),
        state.get("goal").cloned().unwrap_or_default(),
    );
    shown.append(&mut pick(state, &["status", "turns_used", "max_turns"]));
    shown.insert(
        "contract".into(),
        contract.map(|contract| pick(contract, &parts)).into(),
    );
    shown.insert("subgoals".into(), subgoals(state).into());
    shown.insert("gates".into(), gates.collect());
    let more = [
        ("created_at", "created_at"),
        ("last_turn_at", "updated_at"),
        ("paused_reason", "paused_reason"),
        ("last_verdict", "last_verdict"),
        ("last_reason", "last_reason"),
    ];
    add(&mut shown, state, &more);
    // An older desktop app does not know the other names, and then it shows no goal at all.
    if let Some(verdict) = shown.get_mut("last_verdict")
        && (*verdict == "needs_user" || *verdict == "needs_external")
    {
        *verdict = "blocked".into();
    }
    if let Some(barrier) = barrier(any, state).await? {
        shown.insert("wait_barrier".into(), barrier);
    }
    Ok(Some(shown))
}

/// The parts of the goal. With a mark in front when the agent checks each of them.
fn subgoals(state: &Fields) -> Vec<Value> {
    let parts = state.get("subgoals").and_then(Value::as_array);
    let Some(known) = state.get("evidence").filter(|known| is_true(known)) else {
        return parts.cloned().unwrap_or_default();
    };
    let parts = parts.into_iter().flatten();
    let marked = parts.map(|part| {
        let part = text(part);
        let mark = if known[&part][0] == "done" {
            '✓'
        } else {
            '○'
        };
        format!("{mark} {part}").into()
    });
    marked.collect()
}

/// What a goal waits for: a time, a program in the background, or a process.
async fn barrier(any: &Live<'_>, state: &Fields) -> Step<Option<Value>> {
    let field = |name: &str| state.get(name).filter(|value| !value.is_null());
    let reason = field("waiting_reason").map_or_default(text);
    if let Some(until) = field("waiting_until").and_then(Value::as_f64)
        && until != 0.0
        && any.function::<f64>("time:time", ()).await? < until
    {
        let shown = json!({"type": "until", "until_at": until, "reason": reason});
        return Ok(Some(shown));
    }
    let names = [("session", "waiting_on_session"), ("pid", "waiting_on_pid")];
    let shown = names.into_iter().find_map(|(kind, name)| {
        let target = field(name)?;
        Some(json!({"type": kind, "target": target, "reason": reason}))
    });
    Ok(shown)
}

fn repeated(state: &Value, waits_for_goal: Value) -> Option<Fields> {
    let state = fields(state)?;
    let names = [
        "prompt",
        "status",
        "mode",
        "interval_seconds",
        "current_delay",
        "times",
        "until",
        "max_ticks",
        "ticks_fired",
        "created_at",
        "last_fired_at",
        "next_due_at",
        "awaiting_response",
    ];
    let mut shown = pick(state, &names);
    shown.insert("deferred_by_goal".into(), waits_for_goal);
    let more = [
        ("paused_reason", "paused_reason"),
        ("last_stop_reason", "last_stop_reason"),
    ];
    add(&mut shown, state, &more);
    Some(shown)
}

fn heartbeat(state: &Value) -> Option<Fields> {
    let names = [
        "prompt",
        "status",
        "interval_seconds",
        "created_at",
        "last_fired_at",
        "fire_count",
    ];
    fields(state).map(|state| pick(state, &names))
}

/// A name for what the client sees. The same content has the same name.
fn revision(parts: Value) -> String {
    let is_empty = |parts: &Fields| parts.values().all(Value::is_null);
    if parts.as_object().is_some_and(is_empty) {
        return String::new();
    }
    let line = json_compact_line(&sorted(parts)).unwrap_or_default();
    base16ct::lower::encode_string(&Sha256::digest(line))
}

/// The newest time in the stored states.
fn last_change(states: &[(Value, &str)]) -> Value {
    let times = states.iter().flat_map(|(state, last)| {
        ["created_at", last].map(|name| state.get("f").and_then(|fields| fields.get(name)))
    });
    let times = times.flatten().filter(|time| is_true(time));
    let newest = times.max_by(|one, other| {
        let [one, other] = [one, other].map(|time| time.as_f64().unwrap_or_default());
        one.total_cmp(&other)
    });
    newest.cloned().unwrap_or_else(|| 0.into())
}
