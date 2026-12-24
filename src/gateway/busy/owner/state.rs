//! What the owner remembers between the messages. The queue itself is in the database.

use serde_json::{Value, json};

use super::setting;
use crate::gateway::{
    busy::{NONE, Step, made, storage},
    commands::step::refusal,
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple, is_true},
    },
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_authority:LiveSession.__post_init__",
        |call| async {
            let live = Live::argument(call, "self");
            let controls = "gateway.session_authority:PendingControls";
            let events = live.part("event_stream").await?;
            let controls = live.other(controls).part_of("", [events]).await?;
            live.set("controls", controls).await
        }
    ),
    flow!(
        "gateway.session_authority:LiveSession.detached",
        |call| async {
            let source = Live::argument(call, "self").child("source").await?;
            let place = Live::name(call, "gateway.session_detached:detached_route_of");
            Ok(!place.call::<Value>("", [source]).await?.is_null())
        }
    ),
    flow!(
        "gateway.session_authority:_log_drain_failure",
        |call| async {
            let task = Live::argument(call, "task");
            if !task.call::<bool>("cancelled", ()).await?
                && let Some(error) = task.make("exception", ()).await?
            {
                let error: String = task.function("builtins:repr", [error]).await?;
                tracing::error!("Session drain task died: {error}");
            }
            Ok(())
        }
    ),
    Rule::plain(
        "gateway.session_authority:SessionAuthority.__init__",
        &[],
        |_| {
            let mut answer = Answer::from(Value::Null);
            for name in [
                "runner",
                "profile_id",
                "instance_id",
                "persistence",
                "epoch",
            ] {
                answer = answer.changes(&format!("self.{name}"), Object::argument(name));
            }
            for name in EMPTY {
                answer = answer.changes(&format!("self.{name}"), json!({}));
            }
            for name in SETS {
                let set = made("builtins:set", &NONE);
                answer = answer.changes(&format!("self.{name}"), set);
            }
            for name in ["retiring", "retired", "_stopping", "_stop_hands_off"] {
                answer = answer.changes(&format!("self.{name}"), false);
            }
            Some(
                answer
                    .changes("self._raw_lock", made("threading:Lock", &NONE))
                    .changes("self._raw_publishing", 0)
                    .changes("self._loop", Value::Null)
                    .changes("self.queued_closes", made("collections:deque", &NONE))
                    .changes("self.close_worker", Value::Null)
                    .changes(
                        "self._inventory_cache",
                        made("collections:OrderedDict", &NONE),
                    ),
            )
        },
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.route_epoch",
        |call, route: Value| async {
            let (count, _) = stops_of(&Live::argument(call, "self"), &route).await?;
            Ok(count)
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.check_relay_arrival",
        |call, route: Value, arrival: i64| async {
            let (_, last) = stops_of(&Live::argument(call, "self"), &route).await?;
            if last > arrival {
                Err(too_old())
            } else {
                Ok(())
            }
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.fence_route",
        |call, route: Value, arrival: Option<i64>| async {
            let owner = Live::argument(call, "self");
            // An older command that ends late must not move the limit back.
            let (count, last) = stops_of(&owner, &route).await?;
            let stop = if let Some(arrival) = arrival {
                arrival
            } else {
                let order = owner.other("gateway.session_authority:route_order");
                order.call("__next__", ()).await?
            };
            let items = (count + 1, last.max(stop));
            owner.put("_route_epochs", route, Tuple { items }).await
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.queued_after_relay_command",
        |call, admission_id: Value, arrival: i64| async {
            let owner = Live::argument(call, "self");
            let known = (admission_id, 0);
            let time = owner.call::<i64>("_queued_relay_arrivals.get", known);
            Ok(owner.hold("_raw_lock", time).await? > arrival)
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.take_admission_raw",
        |call, admission_id: Value| async {
            let owner = Live::argument(call, "self");
            let known = (&admission_id, Value::Null);
            let work = async {
                owner
                    .call::<Value>("_queued_relay_arrivals.pop", &known)
                    .await?;
                let raw = owner.make("admission_raw.pop", &known).await?;
                if raw.is_none() && owner.is_on("_raw_publishing").await? {
                    // The write that puts the message into the queue did not give it yet.
                    owner.call::<()>("_raw_taken.add", [&admission_id]).await?;
                }
                Ok(raw)
            };
            owner.hold("_raw_lock", work).await
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._current_owner",
        |call, session_id: Value| async {
            let owner = Live::argument(call, "self");
            let route: Value = owner.call("rotated_owners.get", [&session_id]).await?;
            if route.is_null() {
                return Ok(session_id);
            }
            let find = "runner.session_store.lookup_by_session_key";
            let Some(entry) = owner.make(find, [route]).await? else {
                return Ok(session_id);
            };
            let now: Value = entry.field("session_id").await?;
            let now: Value = owner.call("logical_owner", [now]).await?;
            let is_open: bool = owner.call("sessions.__contains__", [&now]).await?;
            Ok(if is_open { now } else { session_id })
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.logical_owner",
        |call, session_id: Value| async {
            if !is_true(&session_id) {
                return Ok(session_id);
            }
            let store = storage(&Live::argument(call, "self")).await?;
            let parts = store.part_of("lineage.lineage", [&session_id]).await?;
            let parts: Vec<Value> = store.function("builtins:list", [parts]).await?;
            Ok(parts.into_iter().next().unwrap_or(session_id))
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.physical_target",
        |call| async {
            let store = storage(&Live::argument(call, "self")).await?;
            let own: Value = Live::argument(call, "ref").field("session_id").await?;
            let last: Value = store.call("lineage.tip", [&own]).await?;
            Ok(if is_true(&last) { last } else { own })
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._resolve_settled_waiter",
        |call, admission_id: Value| async {
            let owner = Live::argument(call, "self");
            let response = Live::argument(call, "response");
            let mut released = None;
            let adopters = owner.child("marker_adopters").await?;
            if let Some(adopters) = adopters
                && let Some(adopter) = adopters.make("get", [&admission_id]).await?
                && adopter.is_on("_gateway_active_turn_token").await?
            {
                let event = owner.other("asyncio:Event").part_of("", ()).await?;
                adopter.set("_gateway_marker_released", &event).await?;
                released = Some(event);
            }
            let known = (&admission_id, Value::Null);
            let Some(waiter) = owner.later("waiters.pop", known).await? else {
                return Ok(());
            };
            if waiter.call("done", ()).await? {
                return Ok(());
            }
            waiter.call::<()>("set_result", [response]).await?;
            // A kill before the answer is in the list of deliveries must find the mark of this turn, not of the next.
            if let Some(released) = released
                && !owner.is_on("runner._draining").await?
                && !owner.is_on("retiring").await?
            {
                let limit = setting(&owner, "_MARKER_RELEASE_WAIT_S").await?;
                let wait = released.later("wait", ()).await?;
                let wait_for = "gateway.session_authority:asyncio.wait_for";
                match owner.function::<Value>(wait_for, (wait, limit)).await {
                    Err(error) if !error.is("builtins:TimeoutError") => return Err(error),
                    _ => {}
                }
            }
            Ok(())
        }
    ),
];

const EMPTY: [&str; 29] = [
    "sessions",
    "detached_resume_slots",
    "detached_hold_slots",
    "_detached_hold_checks",
    "_managed_reattaching",
    "waiters",
    "events",
    "admission_raw",
    "_queued_relay_arrivals",
    "pending_results",
    "pending_deliveries",
    "pending_stops",
    "pending_stop_causes",
    "pending_steers",
    "steer_transfers",
    "launch_sources",
    "_pending_branch_policies",
    "retired_routes",
    "delivered_stops",
    "adopted",
    "_classic_evict_at",
    "executing",
    "pending_closes",
    "orphan_closes",
    "rotated_owners",
    "_route_turns",
    "_route_epochs",
    "deferred_resets",
    "_inventory_inflight",
];

const SETS: [&str; 5] = [
    "native_waiters",
    "_raw_taken",
    "retired_local",
    "cancel_obligations",
    "_pending_retry_tasks",
];

/// How many times `/stop` or `/new` came for a chat app, and the place of the last one in the order of the messages.
async fn stops_of(owner: &Live<'_>, route: &Value) -> Step<(i64, i64)> {
    let none = Tuple { items: (0, 0) };
    let stops: Tuple<(i64, i64)> = owner.call("_route_epochs.get", (route, none)).await?;
    Ok(stops.items)
}

/// The refusal of a message that came before a `/stop` or a `/new`.
fn too_old() -> HermesError {
    refusal("stale_generation").with("field", "route").with(
        "detail",
        "a /stop or /new of this chat came after this message",
    )
}
