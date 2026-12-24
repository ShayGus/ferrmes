//! What the status file of a gateway says. It is a part of `gateway/status.py` of Hermes.

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Map, Value, json};

use super::ledger;
use crate::{
    python::{is_true, strip, whole_number},
    rules::{
        Answer, Rule,
        live::Live,
        macros::{flow, plain},
    },
    time::{Moment, iso, now, seconds},
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain("gateway.status:_utc_now_iso", &[], |_| Some(now().into())),
    Rule::plain("gateway.status:normalize_updated_at", &[], |call| {
        Some(Answer::from(moment_of(&call.get("value")?)))
    }),
    Rule::plain("gateway.status:retained_gateway_state", &[], |call| {
        Some(end_of(&call.get("runtime")?).into())
    }),
    Rule::plain("gateway.status:_marker_is_stale", &[], |call| {
        Some(is_old(&call.get("written_at")?, call.get("ttl_s")?).into())
    }),
    Rule::plain("gateway.status:runtime_status_is_stale", &[], |call| {
        let record: Value = call.get("record")?;
        let written = record.get("updated_at").unwrap_or(&Value::Null);
        Some((!record.is_object() || is_old(written, call.get("ttl_s")?)).into())
    })
    .alone(),
    Rule::plain(
        "gateway.status:runtime_status_heartbeat_age_s",
        &[],
        |call| {
            let record: Value = call.get("record")?;
            let written = moment_of(record.get("updated_at").unwrap_or(&Value::Null));
            let written = written.and_then(|text| Moment::from_iso(&text));
            let age = written.map(|written| (Utc::now() - written.utc()).num_seconds().max(0));
            Some(Answer::from(age))
        },
    )
    .alone(),
    Rule::plain("gateway.status:parse_active_agents", &[], |call| {
        Some(turns(&call.get("raw")?)?.into())
    }),
    Rule::plain("gateway.status:derive_gateway_drainable", &[], |call| {
        Some(is_open(&call.get("gateway_running")?, &call.get("gateway_state")?).into())
    }),
    Rule::plain("gateway.status:derive_gateway_busy", &[], |call| {
        let is_open = is_open(&call.get("gateway_running")?, &call.get("gateway_state")?);
        Some((is_open && turns(&call.get("active_agents")?)? > 0).into())
    })
    .alone(),
    Rule::plain("gateway.status:_coerce_session_store", &[], |call| {
        Some(store(&call.get("session_store")?).into())
    }),
    plain!(
        "gateway.status_report.public:public_platform_entry",
        &[],
        |call, value: Value| public_app(&value)
    )
    .alone(),
    flow!(
        "gateway.status_report.public:public_exit_reason",
        |call, reason: Value, state: Value| async {
            let is_known = reason.is_null() || reason.as_str().is_some_and(is_code);
            if is_known {
                return Ok(reason);
            }
            let find = "agent.monitoring.gateway_health:classify_exit_reason";
            let about = json!({"state": state, "restart_requested": false});
            Live::name(call, find)
                .call_named::<Value>("", [reason], about)
                .await
        }
    ),
];

/// A code of an error or of an end, such as `telegram_polling_conflict`. Other text can have an address or a login.
pub(super) fn is_code(text: &str) -> bool {
    let is_small = |letter: char| letter.is_ascii_lowercase();
    text.len() <= 64
        && text.starts_with(is_small)
        && text
            .chars()
            .all(|letter| is_small(letter) || letter.is_ascii_digit() || letter == '_')
}

/// What anybody can read about one chat app. A field that is not here can have a secret in it.
pub(super) fn public_app(app: &Value) -> Map<String, Value> {
    const STATES: [&str; 9] = [
        "connected",
        "connecting",
        "disabled",
        "disconnected",
        "fatal",
        "paused",
        "retrying",
        "running",
        "ok",
    ];
    let mut entry = Map::new();
    let mut tell = |name: &str, value: Value| entry.insert(name.to_owned(), value);
    if let Some(state) = app.get("state").filter(|state| !state.is_null()) {
        let is_known = state.as_str().is_some_and(|state| STATES.contains(&state));
        tell(
            "state",
            if is_known {
                state.clone()
            } else {
                "unknown".into()
            },
        );
    }
    if let Some(code) = app["error_code"].as_str().filter(|code| is_code(code)) {
        tell("error_code", code.into());
    }
    if app["needs_attention"].is_boolean() {
        tell("needs_attention", app["needs_attention"].clone());
    }
    for name in ["retrying_since", "updated_at"] {
        if let Some(time) = Some(&app[name])
            .filter(|time| time.is_string())
            .and_then(moment_of)
        {
            tell(name, time.into());
        }
    }
    entry
}

/// The time in a file, as RFC 3339. Older versions wrote the seconds since 1970, and a user can change the file.
pub(super) fn moment_of(value: &Value) -> Option<String> {
    /// 2000-01-01. A time before it is a broken file, for example a zero.
    const FIRST: f64 = 946_684_800.0;
    if let Some(text) = value.as_str() {
        let text = strip(text);
        let text = match text.strip_suffix(['Z', 'z']) {
            Some(text) => &format!("{text}+00:00"),
            None => text,
        };
        return Moment::from_iso(text).map(Moment::iso_with_zone);
    }
    let written = value.as_f64().filter(|_| value.is_number())?;
    if !(FIRST..=seconds() + 86400.0).contains(&written) {
        return None;
    }
    Some(iso(DateTime::from_timestamp_micros(micros(written)?)?))
}

/// The seconds as microseconds. Python rounds a half to the even number.
fn micros(seconds: f64) -> Option<i64> {
    // The text of a whole number has no point, so Rust can read it back without a loss.
    let part = (seconds.fract() * 1e6).round_ties_even();
    let whole = format!("{:.0}", seconds.trunc()).parse::<i64>().ok()?;
    Some(whole * 1_000_000 + format!("{part:.0}").parse::<i64>().ok()?)
}

/// How a gateway that does not run any more ended. An old problem does not count when the user stopped it.
fn end_of(record: &Value) -> &'static str {
    let field = |name| record.get(name).unwrap_or(&Value::Null);
    if field("desired_state") == "stopped" {
        "stopped"
    } else if field("gateway_state") == "startup_failed" {
        "startup_failed"
    } else if field("gateway_state") == "degraded" && ledger::is_watchdog(field("exit_reason")) {
        "degraded"
    } else {
        "stopped"
    }
}

/// Whether a time in a file is older than that. A broken one is always too old.
pub(super) fn is_old(written: &Value, seconds: i64) -> bool {
    // Python cannot compare a time without a zone with one that has a zone, and it takes that for a broken file.
    let written = written.as_str().and_then(Moment::from_iso);
    written
        .filter(|written| written.has_zone())
        .is_none_or(|written| Utc::now() - written.utc() > TimeDelta::seconds(seconds))
}

/// The number of turns that work now. A broken value is none. `None` is a value that only Python can read, for example
/// a number that is too large for Rust.
pub(super) fn turns(value: &Value) -> Option<i64> {
    let is_wrong = match value {
        Value::Null | Value::Array(_) => true,
        Value::Object(content) => !content.contains_key("$float"),
        Value::String(text) => !text.contains(char::is_numeric),
        Value::Bool(_) | Value::Number(_) => false,
    };
    whole_number(value)
        .or(is_wrong.then_some(0))
        .map(|number| number.max(0))
}

/// Whether the gateway answers messages, so that it can also end its work well.
fn is_open(is_running: &Value, state: &Value) -> bool {
    is_true(is_running) && (state == "running" || state == "degraded")
}

pub(super) fn store(value: &Value) -> Value {
    let state = value.get("status").and_then(Value::as_str);
    let state = state.filter(|state| ["ok", "unavailable", "retrying"].contains(state));
    json!({"status": state.unwrap_or("unknown")})
}
