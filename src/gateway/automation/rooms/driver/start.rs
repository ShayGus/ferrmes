//! What the worker of the rooms gets at its start.

use serde_json::{Map, Value, json};

use super::Rooms;
use crate::gateway::{
    access::ask::Done,
    busy::{NONE, made},
    rules::{HermesError, Rule, live::Live, macros::flow, values::Object},
    turn::tools::set_all,
};

const VALUE_ERROR: &str = "builtins:ValueError";
/// These arguments are functions and objects of Python. The object keeps them under the same names, but not the first two.
const KEPT: &[&str] = &[
    "self",
    "rooms",
    "store",
    "placement",
    "rpc",
    "transport_resolver",
    "turn_lock",
    "prepare_room",
    "publish_terminal",
    "pending_action",
    "task_progress",
    "clock",
    "retire_task_progress",
    "remote_member",
    "confirm_deferred_stop",
    "maintain",
];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[flow!(
    "tui_gateway.hosted_room_driver:HostedRoomRuntime.__init__",
    |call,
     lease_ttl_seconds: f64,
     poll_interval_seconds: f64,
     active_poll_interval_seconds: f64,
     turn_timeout_seconds: f64,
     indeterminate_defer_seconds: f64,
     idle_poll_backoff_max_seconds: f64,
     max_concurrent_rooms: Value,
     unavailable_retry_min_seconds: f64,
     unavailable_retry_max_seconds: f64,
     process_generation: Option<String>| async {
        let times = [
            ("lease_ttl_seconds", lease_ttl_seconds),
            ("poll_interval_seconds", poll_interval_seconds),
            ("active_poll_interval_seconds", active_poll_interval_seconds),
            ("turn_timeout_seconds", turn_timeout_seconds),
            ("indeterminate_defer_seconds", indeterminate_defer_seconds),
            (
                "idle_poll_backoff_max_seconds",
                idle_poll_backoff_max_seconds,
            ),
        ];
        let retry = (unavailable_retry_min_seconds, unavailable_retry_max_seconds);
        check(&times, &max_concurrent_rooms, retry)?;
        let is_missing = |name| Live::optional(call, name).is_none();
        if is_missing("rpc") && is_missing("transport_resolver") {
            return Err(wrong("rpc or transport_resolver is required"));
        }
        let rooms = Rooms::of(call);
        let mut rows: Vec<_> = times
            .iter()
            .map(|(name, value)| (*name, json!(value)))
            .collect();
        rows.extend(
            KEPT[2..]
                .iter()
                .map(|name| (*name, json!(Live::optional(call, name)))),
        );
        let own = process_generation.filter(|name| !name.is_empty());
        let own = own.unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string());
        let given = Live::argument(call, "rooms");
        rows.extend([
            ("max_concurrent_rooms", max_concurrent_rooms),
            ("unavailable_retry_min_seconds", json!(retry.0)),
            ("unavailable_retry_max_seconds", json!(retry.1)),
            ("process_generation", own.into()),
            ("_rooms_provider", provider(&given).await?),
        ]);
        rows.extend(empty());
        set_all(&rooms.0, &rows).await
    }
)
.keeps(KEPT)];

fn wrong(text: impl Into<String>) -> HermesError {
    HermesError::new(VALUE_ERROR, text.into())
}

fn check(times: &[(&str, f64); 6], most: &Value, retry: (f64, f64)) -> Done<()> {
    if let Some((name, _)) = times.iter().find(|(_, seconds)| *seconds <= 0.0) {
        return Err(wrong(format!("{name} must be positive")));
    }
    if most.as_i64().is_none_or(|most| most < 1) {
        return Err(wrong("max_concurrent_rooms must be a positive integer"));
    }
    let (least, longest) = retry;
    if !(0.0 < least && least <= longest) {
        return Err(wrong("unavailable retry bounds are invalid"));
    }
    if times[5].1 < times[1].1 {
        let text = "idle_poll_backoff_max_seconds must be at least poll_interval_seconds";
        return Err(wrong(text));
    }
    Ok(())
}

/// A function that gives the rooms. The caller gives such a function, or the rooms.
async fn provider(given: &Live<'_>) -> Done<Value> {
    if given.function("builtins:callable", [given]).await? {
        return Ok(json!(given));
    }
    let args = (
        Object::name("builtins:tuple"),
        made("builtins:tuple", &[given]),
    );
    Ok(made("functools:partial", &args))
}

/// The lists that are empty at the start.
fn empty() -> Vec<(&'static str, Value)> {
    let new = |class: &str| made(class, &NONE);
    let map = || Value::Object(Map::new());
    vec![
        ("_stop", new("threading:Event")),
        ("_wake", new("threading:Event")),
        ("_thread", Value::Null),
        ("_last_error", Value::Null),
        ("_room_threads", map()),
        ("_rooms_needing_reschedule", new("builtins:set")),
        ("_leases", map()),
        ("_recovered_leases", new("builtins:set")),
        ("_inspected_indeterminate_attempts", new("builtins:set")),
        ("_ambiguous_rooms", map()),
        ("_unavailable_route_retries", map()),
        ("_blocked_rooms", new("builtins:set")),
        ("_status_lock", new("threading:Lock")),
        ("_current_tasks", map()),
        ("_room_schedule_cursor", 0.into()),
        ("_cycles", 0.into()),
        ("_idle_tick", false.into()),
    ]
}
