//! The end of a chat that nobody looks at, and the note to a person when a turn does nothing for a long time.

use serde_json::{Value, json};

use super::{NONE, Step, storage};
use crate::gateway::{
    commands::step::is_a,
    delivery::objects::shown,
    python::number,
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, is_true},
    },
};

const REFUSED: &[&str] = &["persistence.core.errors:AuthorityRefusal"];
const END: &str = "gateway.session_acp_lifecycle:end_idle_acp_session";
const NOW: &str = ":time.time()";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_acp_lifecycle:end_idle_acp_session",
        |call, session_id: Value| async {
            end(&Live::argument(call, "authority"), &session_id, None).await
        }
    ),
    flow!(
        "gateway.session_acp_lifecycle:end_idle_viewer_session",
        |call, session_id: Value, reason: Value| async {
            end(
                &Live::argument(call, "authority"),
                &session_id,
                Some(reason),
            )
            .await
        }
    ),
    flow!(
        "gateway.session_acp_lifecycle:reopen_if_reattached",
        |call, session_id: Value, ended: Value| async {
            let owner = Live::argument(call, "authority");
            let live = owner.make("sessions.get", [&session_id]).await?;
            if is_true(&ended)
                && let Some(live) = live
                && live.is_on("subscribers").await?
            {
                let store = storage(&owner).await?;
                let receipt = store.part_of("bindings.receipt", [&session_id]).await?;
                let target: Value = receipt.call("entry.__getitem__", ["session_id"]).await?;
                let reopen = store.part("sessions.reopen").await?;
                owner
                    .function::<Value>("asyncio:to_thread", (reopen, target))
                    .await?;
            }
            Ok(ended)
        }
    ),
    flow!(
        "gateway.session_acp_lifecycle:end_idle_acp_sessions",
        |call| async {
            let owner = Live::argument(call, "authority");
            let ids = storage(&owner)
                .await?
                .part_of("bindings.acp_session_ids", NONE)
                .await?;
            let ids: Vec<Value> = owner.function("builtins:list", [ids]).await?;
            let mut count = 0;
            for id in ids {
                count += u32::from(owner.function::<bool>(END, (&owner, id)).await?);
            }
            Ok(count)
        }
    ),
    plain!(
        "gateway.session_stall:should_emit_session_stall_notification",
        &[],
        |call,
         timeout_seconds: f64,
         idle_seconds: Option<f64>,
         has_pending_inbound: Value,
         already_notified: Value| timeout_seconds > 0.0
            && is_true(&has_pending_inbound)
            && !is_true(&already_notified)
            && idle_seconds.is_some_and(|idle| idle >= timeout_seconds)
    ),
    plain!(
        "gateway.session_stall:should_clear_session_stall_notification",
        &[],
        // When nobody knows how long the turn did nothing, the note stays.
        |call, timeout_seconds: f64, idle_seconds: Option<f64>, has_pending_inbound: Value| !is_true(
            &has_pending_inbound
        )
            || timeout_seconds <= 0.0
            || idle_seconds.is_some_and(|idle| idle < timeout_seconds)
    ),
    plain!(
        "gateway.session_stall:format_session_stall_notification",
        &[],
        |call, idle_seconds: f64| {
            let minutes = (idle_seconds / 60.0).floor().max(1.0);
            format!(
                "⚠️ I seem to be stuck (no activity for {minutes} min). Send /stop to cancel the current task, or \
                 /new to start a fresh conversation."
            )
        }
    ),
    plain!(
        "gateway.session_stall:_finite_float",
        &[],
        |call, value: Value| finite(&value)
    ),
    plain!(
        "gateway.session_stall:resolve_session_idle_seconds_from_activity",
        &[NOW],
        |call, activity: Option<Dict>, now: Option<f64>| {
            let activity = activity.unwrap_or_default().0;
            let time = |name| activity.get(name).filter(|time| !time.is_null());
            let idle = time("seconds_since_activity").and_then(finite);
            let last = time("last_activity_at").or_else(|| time("last_activity_ts"));
            let last = last.and_then(finite);
            match (idle, last) {
                (Some(idle), _) => Some(idle.max(0.0)),
                (None, Some(last)) => {
                    let now = now.or_else(|| call.need(NOW))?;
                    Some((now - last).max(0.0))
                }
                (None, None) => None,
            }
        }
    ),
];

/// A number that is not infinite. Python also reads one from a text.
fn finite(value: &Value) -> Option<f64> {
    let number = match value {
        Value::Bool(_) => None,
        value => number(value),
    };
    number.filter(|number| number.is_finite())
}

/// Ends the chat of a client at this computer, when nobody looks at it and no message waits. An editor gives no reason,
/// so its chats always have the same one.
async fn end(owner: &Live<'_>, id: &Value, reason: Option<Value>) -> Step<bool> {
    if let Some(live) = owner.make("sessions.get", [id]).await?
        && live.is_on("subscribers").await?
    {
        return Ok(false);
    }
    let store = storage(owner).await?;
    let receipt = match store.part_of("bindings.receipt", [id]).await {
        // It is not a chat of a client at this computer.
        Err(error) if is_a(owner, &error, REFUSED).await? => return Ok(false),
        receipt => receipt?,
    };
    let kind: Value = receipt.call("policy.get", ["source"]).await?;
    let is_editor = kind == "acp";
    let (kind, reason) = match reason {
        None if !is_editor => return Ok(false),
        Some(_) if is_editor => return owner.function(END, (owner, id)).await,
        None => ("ACP", json!("acp_disconnect")),
        Some(reason) => ("local", reason),
    };
    let done: Step<Value> = async {
        let named = json!({
            "epoch": owner.field::<Value>("epoch").await?, "session_id": id,
            "target_id": receipt.call::<Value>("entry.__getitem__", ["session_id"]).await?,
            "reason": reason,
        });
        store.call_named("bindings.end_idle", (), named).await
    }
    .await;
    let failed = [REFUSED[0], "builtins:KeyError", "builtins:TypeError"];
    match done {
        Ok(done) => Ok(is_true(&done)),
        Err(error) if is_a(owner, &error, &failed).await? => {
            tracing::warn!("{kind} session {} not ended", shown(id));
            Ok(false)
        }
        Err(error) => Err(error),
    }
}
