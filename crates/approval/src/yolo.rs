//! Session `/yolo` toggle, restore, launch seeding, and rotation carry.
//!
//! Ported from Hermes Agent v1.0.8 `approval/yolo.py` (MIT, see `test-kit/HERMES-LICENSE`).

use serde_json::{Map, Value};
use tracing::warn;

use crate::gate::ApprovalState;

/// Flip (`enabled == None`) or set the `/yolo` bypass for `session_key`; returns the new state.
///
/// The `persist` callback runs BEFORE the live flip so a turn restoring in between never revives
/// a bypass that is being switched off.
pub fn toggle_session_yolo<F>(
    state: &ApprovalState,
    session_key: &str,
    enabled: Option<bool>,
    persisted: bool,
    persist: Option<F>,
) -> bool
where
    F: FnOnce(bool) -> Result<(), String>,
{
    let next =
        enabled.unwrap_or_else(|| !(persisted || state.is_session_yolo_enabled(session_key)));
    if let Some(write_fn) = persist
        && let Err(err) = write_fn(next)
    {
        warn!(
            session_key,
            enabled = next,
            error = %err,
            "failed to persist session yolo"
        );
    }
    if next {
        state.enable_session_yolo(session_key);
    } else {
        state.disable_session_yolo(session_key);
    }
    next
}

/// Re-arm a persisted bypass in a fresh process; returns `true` when this call turned it on.
pub fn restore_session_yolo(state: &ApprovalState, session_key: &str, persisted: bool) -> bool {
    if session_key.is_empty()
        || !persisted
        || state.is_process_yolo_frozen()
        || state.is_session_yolo_enabled(session_key)
    {
        return false;
    }
    state.enable_session_yolo(session_key);
    true
}

/// Seed a gateway-owned session's launch `--yolo` policy once per session boundary.
pub fn apply_launch_yolo(state: &ApprovalState, session_key: &str) {
    state.apply_launch_yolo(session_key);
}

/// Restore the authoritative routing value (including `Some(false)`), before frozen launch seeding.
pub fn restore_gateway_yolo(
    state: &ApprovalState,
    session_key: &str,
    persisted: Option<bool>,
    launch: bool,
) {
    state.restore_gateway_yolo(session_key, persisted, launch);
}

/// Move the live bypass when the conversation continues under a new id (compression rotation, `/branch`).
pub fn transfer_session_yolo(state: &ApprovalState, old_key: &str, new_key: &str) {
    if old_key.is_empty()
        || new_key.is_empty()
        || old_key == new_key
        || !state.is_session_yolo_enabled(old_key)
    {
        return;
    }
    state.enable_session_yolo(new_key);
    state.disable_session_yolo(old_key);
}

/// Carry a live bypass into a new session row's `model_config` JSON object.
#[must_use]
pub fn with_session_yolo(
    state: &ApprovalState,
    model_config: Option<Map<String, Value>>,
    session_key: &str,
) -> Option<Map<String, Value>> {
    if !state.is_session_yolo_enabled(session_key) {
        return model_config;
    }
    let mut map = model_config.unwrap_or_default();
    map.insert("yolo_mode".to_owned(), Value::Bool(true));
    Some(map)
}
