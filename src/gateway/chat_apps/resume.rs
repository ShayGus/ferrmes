//! Interrupted-turn recovery (`active_turn_token`, `.clean_shutdown`, crash-left reply adoption,
//! `resume_pending` auto-resume, restart-loop guard, and resume recovery / tool-tail notes).
//!
//! Ported from `gateway/restart_loop_guard.py`, `gateway/run_resume_evidence.py`,
//! `gateway/run_startup.py`, `gateway/run_restored_delivery.py`, `gateway/run_turn_runner.py`,
//! `gateway/run_shutdown.py`, `gateway/session_lifecycle.py`, and `gateway/run.py` of Hermes Agent
//! v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use ferrmes_channels::{MessageEvent, MessageKind, Platform, RawMessage};
use ferrmes_redact::Redactor;
use ferrmes_storage::{AdmissionStatus, deliveries::CrashLeftReply, parse_iso_epoch};
use ferrmes_types::{Content, Message, SessionId as SavedId, StoredMessage};
use ferrmes_yaml::Yaml;
use serde_json::{Value, json};
use tokio::task::JoinHandle;
use tracing::{debug, info, warn};

use super::{
    chats::{self, Place},
    connection::Connection,
    ledger,
    runner::Bot,
    turn::Turns,
    wording,
};
use crate::gateway::{
    Gateway,
    config::Environment,
    media_extract::{MediaPolicy, strip_media_directives_for_display},
    plugins::live_settings,
    root_of,
    session::{EndOfTurn, scope_in},
    storage::Storage,
    stream_consumer::{is_intentional_silence_response, strip_trailing_silence_marker},
    thoughts::without_thoughts,
};

const RUN: &str = "gateway.run";
const DEFAULT_PROFILE: &str = "default";

pub(super) const DEFAULT_MAX_RESTARTS: i64 = 3;
pub(super) const DEFAULT_WINDOW_SECONDS: i64 = 60;
pub(super) const DEFAULT_MAX_GAP_SECONDS: i64 = 300;
const MAX_STORED_BOOTS: usize = 50;
/// Consecutive restart interruptions before a single session is auto-suspended (`_STUCK_LOOP_THRESHOLD`).
const STUCK_LOOP_THRESHOLD: i64 = 3;
const STRIKES_KEY: &str = "_strikes";

static COUNTS_LOCK: LazyLock<Mutex<()>> = LazyLock::new(Mutex::default);

const AUTO_CONTINUE_FRESHNESS_DEFAULT_SECS: f64 = 3600.0;
const STARTUP_RESTORE_DRAIN_TIMEOUT_DEFAULT_SECS: f64 = 30.0;

const ARGS_CHARS: usize = 300;
const MAX_UNANSWERED_CALLS: usize = 8;
const UNREAD_RECORD: &str = "\n\nWhether the interrupted turn made tool calls could not be read back; any action requested after the last user message may have run. Inspect state before repeating it.";
const FRESH_TOOL_TAIL_NOTE: &str = "[System note: A new message has arrived. The conversation history contains pending tool outputs from an interrupted turn. IGNORE those pending results. Address the user's NEW message below FIRST. Do NOT re-execute old tool calls from the history.]";

const AUTO_RESUME_REASONS: [&str; 3] =
    ["restart_timeout", "shutdown_timeout", "restart_interrupted"];

fn now_epoch() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

/// Path to `<home>/.clean_shutdown`.
pub(in crate::gateway) fn clean_shutdown_marker_path(home: &Path) -> PathBuf {
    home.join(".clean_shutdown")
}

/// Path to `<home>/gateway/restart_loop.json`.
pub(super) fn restart_loop_state_path(home: &Path) -> PathBuf {
    home.join("gateway").join("restart_loop.json")
}

/// Path to `<home>/.restart_failure_counts` (`_stuck_loop_counts_path` in Hermes).
pub(super) fn stuck_loop_counts_path(home: &Path) -> PathBuf {
    home.join(".restart_failure_counts")
}

type Strike = (String, Option<String>);

fn load_stuck_counts(path: &Path) -> (HashMap<String, i64>, HashMap<String, Strike>) {
    let Ok(raw) = fs::read_to_string(path) else {
        return (HashMap::new(), HashMap::new());
    };
    let trimmed = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(trimmed) else {
        return (HashMap::new(), HashMap::new());
    };
    let mut counts = HashMap::new();
    for (key, val) in &map {
        if key != STRIKES_KEY
            && !val.is_boolean()
            && let Some(n) = val.as_i64()
        {
            counts.insert(key.clone(), n);
        }
    }
    let mut strikes = HashMap::new();
    if let Some(Value::Object(marks)) = map.get(STRIKES_KEY) {
        for (key, val) in marks {
            if counts.contains_key(key)
                && let Some(arr) = val.as_array()
                && arr.len() == 2
                && let Some(conv) = arr[0].as_str()
            {
                let tok = arr[1].as_str().map(str::to_owned);
                strikes.insert(key.clone(), (conv.to_owned(), tok));
            }
        }
    }
    (counts, strikes)
}

fn write_stuck_counts(
    path: &Path,
    counts: &HashMap<String, i64>,
    strikes: &HashMap<String, Strike>,
) {
    if counts.is_empty() {
        fs::remove_file(path).ok();
        return;
    }
    let mut obj = serde_json::Map::new();
    for (k, v) in counts {
        obj.insert(k.clone(), (*v).into());
    }
    let mut marks = serde_json::Map::new();
    for (k, (conv, tok)) in strikes {
        if counts.contains_key(k) {
            marks.insert(k.clone(), json!([conv, tok]));
        }
    }
    if !marks.is_empty() {
        obj.insert(STRIKES_KEY.to_owned(), Value::Object(marks));
    }
    let tmp = path.with_extension("tmp");
    if fs::write(&tmp, Value::Object(obj).to_string()).is_ok() && fs::rename(&tmp, path).is_err() {
        fs::remove_file(&tmp).ok();
    }
}

fn apply_strike(
    counts: &mut HashMap<String, i64>,
    strikes: &mut HashMap<String, Strike>,
    key: &str,
    strike: Option<&Strike>,
) {
    if let (Some(cur), Some(last)) = (strike, strikes.get(key)) {
        if last.0 != cur.0 {
            counts.remove(key);
        } else if cur.1.is_some() && last.1 == cur.1 {
            return;
        }
    }
    *counts.entry(key.to_owned()).or_insert(0) += 1;
    if let Some(cur) = strike {
        strikes.insert(key.to_owned(), cur.clone());
    } else {
        strikes.remove(key);
    }
}

/// Graceful shutdown: count each timed-out session in `strikes` and drop every other counter
/// (`increment_restart_failure_counts` in Hermes `stuck_loop_counts.py`).
pub(super) fn increment_restart_failure_counts(
    home: &Path,
    strikes: &HashMap<String, Option<Strike>>,
) {
    let path = stuck_loop_counts_path(home);
    if strikes.is_empty() && !path.exists() {
        return;
    }
    let _guard = COUNTS_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let (old_counts, old_strikes) = load_stuck_counts(&path);
    let mut counts = HashMap::new();
    let mut kept = HashMap::new();
    for (key, strike) in strikes {
        if let Some(&old) = old_counts.get(key) {
            counts.insert(key.clone(), old);
            if let Some(prev) = old_strikes.get(key) {
                kept.insert(key.clone(), prev.clone());
            }
        }
        apply_strike(&mut counts, &mut kept, key, strike.as_ref());
    }
    write_stuck_counts(&path, &counts, &kept);
}

/// Unclean startup: count each crash-left turn while keeping all other counters
/// (`add_restart_failure_counts` in Hermes `stuck_loop_counts.py`).
pub(super) fn add_restart_failure_counts(home: &Path, strikes: &HashMap<String, Strike>) {
    if strikes.is_empty() {
        return;
    }
    let path = stuck_loop_counts_path(home);
    let _guard = COUNTS_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut counts, mut marks) = load_stuck_counts(&path);
    for (key, strike) in strikes {
        apply_strike(&mut counts, &mut marks, key, Some(strike));
    }
    write_stuck_counts(&path, &counts, &marks);
}

/// Clears one completed session's restart-failure counter (`clear_restart_failure_count`).
pub(in crate::gateway) fn clear_restart_failure_count(home: &Path, session_key: &str) {
    let path = stuck_loop_counts_path(home);
    if !path.exists() {
        return;
    }
    let _guard = COUNTS_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut counts, mut marks) = load_stuck_counts(&path);
    if counts.remove(session_key).is_some() {
        marks.remove(session_key);
        write_stuck_counts(&path, &counts, &marks);
    }
}

fn drop_restart_failure_counts(home: &Path, keys: &[String]) {
    let path = stuck_loop_counts_path(home);
    let _guard = COUNTS_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut counts, mut marks) = load_stuck_counts(&path);
    let mut changed = false;
    for key in keys {
        if counts.remove(key).is_some() {
            marks.remove(key);
            changed = true;
        }
    }
    if changed {
        write_stuck_counts(&path, &counts, &marks);
    }
}

async fn suspend_stuck_loop_sessions(storage: &Storage, home: &Path, scope: &str, now: f64) {
    let path = stuck_loop_counts_path(home);
    if !path.exists() {
        return;
    }
    let counts = {
        let _guard = COUNTS_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        load_stuck_counts(&path).0
    };
    let stuck_keys: Vec<String> = counts
        .iter()
        .filter(|&(_, &v)| v >= STUCK_LOOP_THRESHOLD)
        .map(|(k, _)| k.clone())
        .collect();
    if stuck_keys.is_empty() {
        return;
    }
    let scope_c = scope.to_owned();
    let keys_c = stuck_keys.clone();
    match storage
        .write(move |store| store.suspend_sessions(&scope_c, &keys_c, now))
        .await
    {
        Ok(suspended) => {
            for key in &suspended {
                let count = counts.get(key).copied().unwrap_or(STUCK_LOOP_THRESHOLD);
                warn!(
                    target: "gateway.stuck_loop_counts",
                    "Auto-suspended stuck session {key} (active across {count} consecutive restarts — likely a stuck loop)"
                );
            }
            drop_restart_failure_counts(home, &stuck_keys);
            if !suspended.is_empty() {
                let count = suspended.len();
                warn!(target: RUN, "Auto-suspended {count} stuck-loop session(s)");
            }
        }
        Err(problem) => {
            debug!(target: RUN, "Suspending stuck-loop sessions failed: {problem}");
        }
    }
}

/// Records shutdown stuck-loop strikes for active routes (or clears stale counters on clean stop).
pub(in crate::gateway) async fn record_shutdown_stuck_strikes(
    gateway: &Gateway,
    routes: &[String],
) {
    let mut strikes: HashMap<String, Option<Strike>> = HashMap::new();
    if !routes.is_empty() {
        let scope = scope_in(gateway.home.path());
        for route in routes {
            let key = route.clone();
            let scope_c = scope.clone();
            let strike = gateway
                .storage
                .read(move |reader| reader.routing_entry(&key, &scope_c))
                .await
                .ok()
                .flatten()
                .and_then(|row| serde_json::from_str::<Value>(&row.entry_json).ok())
                .map(|entry| {
                    let conv = entry["created_at"]
                        .as_str()
                        .or_else(|| entry["session_id"].as_str())
                        .unwrap_or_default()
                        .to_owned();
                    let tok = entry["active_turn_token"]
                        .as_str()
                        .filter(|t| !t.is_empty())
                        .map(str::to_owned);
                    (conv, tok)
                });
            strikes.insert(route.clone(), strike);
        }
    }
    increment_restart_failure_counts(gateway.home.path(), &strikes);
}

#[cfg(test)]
fn clear_restart_loop_guard(home: &Path) {
    fs::remove_file(restart_loop_state_path(home)).ok();
}

/// Reads `(max_restarts, window_seconds, max_gap_seconds)` from `gateway.restart_loop_guard`.
pub(super) fn restart_loop_guard_config(yaml: &Yaml) -> (i64, i64, i64) {
    let section = yaml
        .get("gateway")
        .and_then(|gw| gw.get("restart_loop_guard"));
    let read = |key: &str, default: i64, positive: bool| -> i64 {
        let Some(val) = section.and_then(|s| s.get(key)) else {
            return default;
        };
        if matches!(val, Yaml::Bool(_)) {
            return default;
        }
        let Some(num) = val.to_integer() else {
            return default;
        };
        if num > 0 || !positive { num } else { default }
    };
    (
        read("max_restarts", DEFAULT_MAX_RESTARTS, false),
        read("window_seconds", DEFAULT_WINDOW_SECONDS, true),
        read("max_gap_seconds", DEFAULT_MAX_GAP_SECONDS, true),
    )
}

fn load_boots(path: &Path) -> Vec<f64> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let trimmed = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let Ok(data) = serde_json::from_str::<Value>(trimmed) else {
        return Vec::new();
    };
    data.get("boots")
        .and_then(Value::as_array)
        .map_or_default(|items| {
            items
                .iter()
                .filter_map(|v| (!v.is_boolean()).then(|| v.as_f64()).flatten())
                .collect()
        })
}

fn save_boots(path: &Path, boots: &[f64]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).ok();
    }
    let payload = json!({ "boots": boots }).to_string();
    fs::write(path, payload).ok();
}

#[expect(
    clippy::cast_precision_loss,
    reason = "window and gap seconds are small integer bounds"
)]
fn chain_gap(window_seconds: i64, max_gap_seconds: i64) -> f64 {
    window_seconds.max(max_gap_seconds).max(1) as f64
}

fn chain_ending_at(mut boots: Vec<f64>, ts: f64, gap: f64) -> Vec<f64> {
    boots.sort_by(|a, b| b.total_cmp(a));
    let mut chain = Vec::new();
    let mut prev = ts;
    for t in boots {
        if t > ts {
            chain.push(t);
            continue;
        }
        if prev - t > gap {
            break;
        }
        chain.push(t);
        prev = t;
    }
    chain.reverse();
    chain
}

/// Records one restart-interrupted boot and returns `true` when the chain reached `max_restarts`.
pub(super) fn check_and_record_restart_loop(
    home: &Path,
    max_restarts: i64,
    window_seconds: i64,
    max_gap_seconds: i64,
    now: f64,
) -> bool {
    let path = restart_loop_state_path(home);
    let gap = chain_gap(window_seconds, max_gap_seconds);
    let mut boots = chain_ending_at(load_boots(&path), now, gap);
    boots.push(now);
    let start = boots.len().saturating_sub(MAX_STORED_BOOTS);
    save_boots(&path, &boots[start..]);
    let tripped =
        max_restarts > 0 && i64::try_from(boots.len()).unwrap_or(i64::MAX) >= max_restarts;
    if tripped {
        warn!(
            target: RUN,
            "Restart-loop breaker TRIPPED: {} chained restart-interrupted gateway boots (no gap wider than {}s; \
             threshold {}). Skipping auto-resume to break a suspected SIGTERM-respawn loop (#30719, #81642). \
             Restart-interrupted sessions stay resume-pending and will continue on the next real user message. \
             If this is a false positive, delete {}.",
            boots.len(),
            window_seconds.max(max_gap_seconds).max(1),
            max_restarts,
            path.display()
        );
    }
    tripped
}

/// Oldest crash-left turn marker recovery still re-arms (`crash_turn_max_age` in Hermes).
pub(super) fn crash_turn_max_age(home: &Path, env: &Environment) -> i64 {
    let yaml = live_settings().all(home);
    let from_yaml = yaml
        .get("agent")
        .and_then(|a| a.get("gateway_timeout"))
        .and_then(Yaml::to_float);
    let from_env = env
        .get("HERMES_AGENT_TIMEOUT")
        .and_then(|s| s.trim().parse::<f64>().ok());
    let timeout = from_env.or(from_yaml).unwrap_or(1800.0);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded timeout seconds safely fit in i64"
    )]
    let doubled = (timeout.max(1.0) * 2.0).clamp(1.0, 1e12) as i64;
    doubled.max(3600)
}

/// Auto-continue freshness window in seconds (`auto_continue_freshness_window` in Hermes).
pub(super) fn auto_continue_freshness_window(
    yaml: &Yaml,
    variable: impl Fn(&str) -> Option<String>,
) -> f64 {
    if let Some(raw) = variable("HERMES_AUTO_CONTINUE_FRESHNESS")
        && !raw.trim().is_empty()
        && let Ok(val) = raw.trim().parse::<f64>()
    {
        return val;
    }
    if let Some(val) = yaml
        .get("agent")
        .and_then(|a| a.get("gateway_auto_continue_freshness"))
        .and_then(Yaml::to_float)
    {
        return val;
    }
    AUTO_CONTINUE_FRESHNESS_DEFAULT_SECS
}

/// Bounded startup-restore gate timeout (`_startup_restore_drain_timeout_secs` in Hermes).
/// `None` means wait without a timeout.
pub(super) fn startup_restore_drain_timeout(
    yaml: &Yaml,
    variable: impl Fn(&str) -> Option<String>,
) -> Option<Duration> {
    let secs = variable("HERMES_STARTUP_RESTORE_DRAIN_TIMEOUT")
        .and_then(|s| s.trim().parse::<f64>().ok())
        .or_else(|| {
            yaml.get("agent")
                .and_then(|a| a.get("gateway_startup_restore_drain_timeout"))
                .and_then(Yaml::to_float)
        })
        .unwrap_or(STARTUP_RESTORE_DRAIN_TIMEOUT_DEFAULT_SECS);
    if !secs.is_finite() || secs <= 0.0 {
        return None;
    }
    Duration::try_from_secs_f64(secs).ok()
}

/// Coerces a stored gateway timestamp JSON value (epoch seconds/ms or ISO string) to epoch seconds.
pub(super) fn coerce_timestamp(value: Option<&Value>) -> Option<f64> {
    let val = value?;
    if val.is_boolean() || val.is_null() {
        return None;
    }
    if let Some(num) = val.as_f64() {
        return Some(if num > 10_000_000_000.0 {
            num / 1000.0
        } else {
            num
        });
    }
    let text = val.as_str()?.trim();
    if text.is_empty() {
        return None;
    }
    if let Ok(num) = text.parse::<f64>() {
        return Some(if num > 10_000_000_000.0 {
            num / 1000.0
        } else {
            num
        });
    }
    parse_iso_epoch(text)
}

/// True when an interruption marker is fresh enough to auto-continue (`_is_fresh_gateway_interruption`).
pub(super) fn is_fresh_interruption(value: Option<&Value>, now: f64, window_secs: f64) -> bool {
    if window_secs <= 0.0 {
        return true;
    }
    let Some(ts) = coerce_timestamp(value) else {
        return true;
    };
    now - ts <= window_secs
}

/// True only when a turn completed cleanly without interruption, failure, or partial output
/// (`_should_clear_resume_pending_after_turn` in Hermes).
pub(in crate::gateway) const fn should_clear_resume_pending(end: &EndOfTurn) -> bool {
    !end.is_interrupted && !end.is_failed && !end.is_partial && end.error.is_none()
}

/// Builds the unanswered tool calls suffix for the resume recovery note (`unanswered_tool_calls_record`).
pub(super) fn unanswered_tool_calls_record(
    raw_messages: Option<&[StoredMessage]>,
    separates_overheard: bool,
) -> String {
    let Some(messages) = raw_messages else {
        return UNREAD_RECORD.to_owned();
    };
    let filtered: Vec<&StoredMessage> = messages
        .iter()
        .filter(|msg| {
            !(is_bookkeeping(msg)
                || separates_overheard
                    && matches!(msg.body, Message::User(_))
                    && msg.details.observed)
        })
        .collect();
    let start = filtered
        .iter()
        .rposition(|msg| matches!(msg.body, Message::User(_)))
        .map_or(0, |idx| idx + 1);
    let last_turn = &filtered[start..];

    let mut lines = Vec::new();
    // Collect all tool result IDs after each assistant call across consecutive assistant tool rows
    // (matching Hermes `run_resume_evidence.py`, which repairs/merges consecutive assistant rows).
    let mut result_pool: Vec<(usize, HashSet<String>)> = Vec::new();
    for (idx, msg) in last_turn.iter().enumerate() {
        if let Message::Tool(tool) = &msg.body
            && let Some(id) = &tool.call_id
        {
            let raw = id.as_wtf8().to_string_lossy().into_owned();
            if !raw.is_empty() {
                result_pool.push((idx, tool_id_variants(&raw)));
            }
        }
    }
    for (idx, msg) in last_turn.iter().enumerate() {
        let Message::Assistant(assistant) = &msg.body else {
            continue;
        };
        if assistant.tool_calls.is_empty() {
            continue;
        }
        for call in &assistant.tool_calls {
            let Ok(val) = serde_json::from_str::<Value>(call.as_json().as_str()) else {
                continue;
            };
            let call_ids = call_id_variants(&val);
            let display_id = coalesce_tool_call_id(&val).unwrap_or("unknown");
            if let Some(pos) = result_pool
                .iter()
                .position(|(res_idx, ids)| *res_idx > idx && !ids.is_disjoint(&call_ids))
            {
                result_pool.remove(pos);
                continue;
            }
            lines.push(format_unanswered_call(&val, display_id));
        }
    }
    if lines.is_empty() {
        return String::new();
    }
    let shown: Vec<&str> = lines
        .iter()
        .take(MAX_UNANSWERED_CALLS)
        .map(String::as_str)
        .collect();
    let more = if lines.len() > MAX_UNANSWERED_CALLS {
        format!("\n- … and {} more", lines.len() - MAX_UNANSWERED_CALLS)
    } else {
        String::new()
    };
    format!(
        "\n\nThese tool calls of the interrupted turn have no result in the history (outcome UNKNOWN; they may have run):\n{}{more}",
        shown.join("\n")
    )
}

fn coalesce_tool_call_id(val: &Value) -> Option<&str> {
    val.get("call_id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            val.get("id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
        })
}

fn tool_id_variants(raw: &str) -> HashSet<String> {
    let mut set = HashSet::from([raw.to_owned()]);
    if let Some((left, right)) = raw.split_once('|') {
        if !left.is_empty() {
            set.insert(left.to_owned());
        }
        if !right.is_empty() {
            set.insert(right.to_owned());
        }
    }
    set
}

fn call_id_variants(val: &Value) -> HashSet<String> {
    let mut set = HashSet::new();
    for key in ["call_id", "id"] {
        if let Some(s) = val
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            set.extend(tool_id_variants(s));
        }
    }
    set
}

fn format_unanswered_call(val: &Value, call_id: &str) -> String {
    let func = val.get("function").and_then(Value::as_object);
    let name = func
        .and_then(|f| f.get("name"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("(unnamed tool)");
    let raw_args = func.and_then(|f| f.get("arguments")).map_or_else(
        || "null".to_owned(),
        |v| v.as_str().map_or_else(|| v.to_string(), str::to_owned),
    );
    let args = if raw_args.chars().count() > ARGS_CHARS {
        let prefix: String = raw_args.chars().take(ARGS_CHARS).collect();
        format!("{prefix}…")
    } else {
        raw_args
    };
    format!("- {name} {args} (call id {call_id})")
}

/// Builds the Hermes `build_resume_recovery_note` text.
pub(super) fn build_resume_recovery_note(
    reason: Option<&str>,
    message: &str,
    interactive: bool,
    unanswered_record: &str,
) -> String {
    let reason_phrase = match reason {
        Some("restart_timeout") => "a gateway restart",
        Some("shutdown_timeout") => "a gateway shutdown",
        _ => "a gateway interruption",
    };
    let resume_guidance = if !message.is_empty() {
        "The user's NEW message below comes first. If it asks to continue, or steers or corrects the interrupted task, carry on with that task from the preserved conversation history. If it cancels the task or asks about something else, follow the new message instead and do not resume the old task unasked."
    } else if interactive {
        "Review the conversation history and CONTINUE the interrupted task, answering the latest unanswered user request to completion. You may briefly mention that the session was restored, but do not stop at a restore-only acknowledgement or ask a generic question about what to do next."
    } else {
        "No user is present on this non-interactive platform, so do NOT emit a 'session restored' acknowledgement or ask questions. Review the conversation history and CONTINUE the interrupted task to completion."
    };
    let unverifiable = if interactive {
        "stop and ask the user one specific question about that step."
    } else {
        "do not retry it; report that step as unverified."
    };
    let tail_guidance = format!(
        "Do NOT re-run tool calls whose results already appear in the history — resume from the first step that has no recorded result. A tool call with no recorded result has an UNKNOWN effect: inspect current state before retrying it. If the effect cannot be verified and retrying could duplicate an external or irreversible action, {unverifiable}"
    );
    let suffix = if message.is_empty() {
        String::new()
    } else {
        format!("\n\n{message}")
    };
    format!(
        "[System note: The previous turn was interrupted by {reason_phrase}; the gateway is now back online. Any restart/shutdown command in the history has already run — do NOT re-execute or verify it. {resume_guidance} {tail_guidance}{unanswered_record}]{suffix}"
    )
}

/// Returns `(for_model, for_history)` for a `resume_pending` turn (`_prepare_resume_pending_message`).
pub(super) fn prepare_resume_pending_message(
    reason: Option<&str>,
    message: &str,
    interactive: bool,
    unanswered_record: &str,
) -> (String, String) {
    let note = build_resume_recovery_note(reason, message, interactive, unanswered_record);
    if message.trim().is_empty() {
        (note.clone(), note)
    } else {
        (note, message.to_owned())
    }
}

/// The same for a program without a chat app of its own.
pub(in crate::gateway) fn freshness_window(home: &Path) -> f64 {
    let live = live_settings();
    let variables = live.variables(home);
    auto_continue_freshness_window(&live.all(home), |name| variables.value(name))
}

/// A turn that a stop of the gateway may have cut off, when the next message of its chat comes.
pub(in crate::gateway) struct Interruption<'a> {
    /// What `state.db` has of the route.
    pub(in crate::gateway) entry: &'a Value,
    /// The messages of the chat. Their last one says when the turn stopped.
    pub(in crate::gateway) last: Option<&'a [StoredMessage]>,
    /// The messages with the calls of tools that have no result. `None`: nobody can read them.
    pub(in crate::gateway) unanswered_in: Option<&'a [StoredMessage]>,
    pub(in crate::gateway) separates_overheard: bool,
    /// How long the model still gets a note, in seconds.
    pub(in crate::gateway) window: f64,
    /// A person is there, who can answer a question.
    pub(in crate::gateway) is_interactive: bool,
}

impl Interruption<'_> {
    pub(in crate::gateway) fn is_marked(&self) -> bool {
        self.entry["resume_pending"] == true
    }

    /// Whether the last message is not too old. Without a time, it counts as new.
    pub(in crate::gateway) fn is_recent(&self) -> bool {
        let last = self.last.and_then(|messages| last_message_info(messages).0);
        last.is_none_or(|last| self.window <= 0.0 || now_epoch() - last <= self.window)
    }

    /// `message` with the note for the model, and the text that the chat keeps if it is another one
    /// (`_prepare_turn_message`).
    pub(in crate::gateway) fn note(&self, message: &str) -> Option<(String, Option<String>)> {
        if !self.is_marked() {
            return None;
        }
        let marked_at = self.entry.get("last_resume_marked_at");
        let is_new = self.is_recent() || is_fresh_interruption(marked_at, now_epoch(), self.window);
        if !is_new && !message.trim().is_empty() {
            return None;
        }
        let record = unanswered_tool_calls_record(self.unanswered_in, self.separates_overheard);
        let reason = self.entry["resume_reason"].as_str();
        if is_new {
            let (for_model, for_history) =
                prepare_resume_pending_message(reason, message, self.is_interactive, &record);
            return Some((for_model, Some(for_history)));
        }
        let note = build_resume_recovery_note(reason, "", self.is_interactive, &record);
        Some((note, None))
    }
}

/// Wraps a real user message when the transcript ends with a fresh `tool` message and the session
/// is NOT marked `resume_pending`.
pub(in crate::gateway) fn wrap_fresh_tool_tail(message: &str) -> String {
    format!("{FRESH_TOOL_TAIL_NOTE}\n\n{message}")
}

/// A row that is no part of the talk, as `chats::mark_first_turn` writes one.
fn is_bookkeeping(message: &StoredMessage) -> bool {
    match &message.body {
        Message::System(_) => true,
        Message::Other(note) => note.role.as_str() == "session_meta",
        _ => false,
    }
}

/// Returns the timestamp of the last non-system message and whether it is a `tool` message.
pub(in crate::gateway) fn last_message_info(messages: &[StoredMessage]) -> (Option<f64>, bool) {
    let Some(last) = messages.iter().rev().find(|m| !is_bookkeeping(m)) else {
        return (None, false);
    };
    let ts = last.timestamp.map(ferrmes_types::Timestamp::as_secs_f64);
    (ts, matches!(last.body, Message::Tool(_)))
}

/// Startup recovery called right after `begin_epoch`, before the chat app connects:
/// 1. Release `active_turn_token` on routes whose logical owner has an `'unknown'` admission.
/// 2. If `<home>/.clean_shutdown` exists, discard orphan active markers and unlink it (fail closed).
/// 3. Else adopt crash-left persisted replies into `delivery_obligations` and promote remaining live
///    active turn markers to `resume_pending = true` (`"restart_interrupted"`).
pub(in crate::gateway) async fn startup_recovery(
    storage: &Storage,
    home: &Path,
    env: &Environment,
) -> Result<(), String> {
    let scope = scope_in(home);
    let now = now_epoch();
    release_unknown_turn_markers(storage, &scope, now).await;

    let marker = clean_shutdown_marker_path(home);
    if marker.exists() {
        info!(
            target: RUN,
            "Previous gateway exited cleanly — skipping session suspension"
        );
        let scope_c = scope.clone();
        let discarded = storage
            .write(move |store| store.discard_active_turn_markers(&scope_c, now))
            .await
            .map_err(|err| {
                let msg = format!(
                    "Clean-start marker cleanup failed; refusing startup so the clean-exit receipt cannot mask a later unclean exit: {err}"
                );
                tracing::error!(target: RUN, "{msg}");
                msg
            })?;
        fs::remove_file(&marker).map_err(|err| {
            let msg = format!(
                "Clean-start marker cleanup failed; refusing startup so the clean-exit receipt cannot mask a later unclean exit: {err}"
            );
            tracing::error!(target: RUN, "{msg}");
            msg
        })?;
        if discarded > 0 {
            info!(
                target: RUN,
                "Discarded {discarded} orphan active-turn marker(s) after clean shutdown"
            );
        }
        return Ok(());
    }

    let max_age = crash_turn_max_age(home, env);
    let ledgered = ledger_crash_left_replies(storage, home, &scope, max_age, now).await;
    let scope_s = scope.clone();
    match storage
        .read(move |reader| reader.turn_strikes(&scope_s, max_age, now))
        .await
    {
        Ok(strikes) => add_restart_failure_counts(home, &strikes),
        Err(problem) => {
            warn!(
                target: RUN,
                "Crash-left strike counting on startup failed: {problem}"
            );
        }
    }
    let scope_r = scope.clone();
    let resumed = match storage
        .write(move |store| store.recover_interrupted_turns(&scope_r, max_age, now))
        .await
    {
        Ok(count) => count,
        Err(problem) => {
            warn!(
                target: RUN,
                "Exact active-turn recovery on startup failed: {problem}"
            );
            0
        }
    };
    suspend_stuck_loop_sessions(storage, home, &scope, now).await;
    if resumed + ledgered > 0 {
        info!(
            target: RUN,
            "Recovered {} interrupted turn(s) from previous run ({resumed} to resume, {ledgered} reply(ies) owed delivery)",
            resumed + ledgered
        );
    }
    Ok(())
}

/// Clears `active_turn_token` on routes whose logical owner has an `'unknown'` admission so crash
/// recovery never adopts an uncommitted reply or marks a canonical-admission session `resume_pending`.
async fn release_unknown_turn_markers(storage: &Storage, scope: &str, now: f64) {
    let unknown_targets: HashSet<String> = match storage
        .read(|reader| reader.pending_admission_targets(&[AdmissionStatus::Unknown], None))
        .await
    {
        Ok(targets) => targets.into_iter().collect(),
        Err(problem) => {
            debug!(target: RUN, "Could not scan unknown admissions before recovery: {problem}");
            return;
        }
    };
    if unknown_targets.is_empty() {
        return;
    }
    let scope_q = scope.to_owned();
    let Ok(entries) = storage
        .read(move |reader| reader.routing_entries(&scope_q))
        .await
    else {
        return;
    };
    for row in entries {
        let Ok(entry) = serde_json::from_str::<Value>(&row.entry_json) else {
            continue;
        };
        let Some(token) = entry["active_turn_token"]
            .as_str()
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let Some(sid) = entry["session_id"]
            .as_str()
            .and_then(|id| SavedId::new(id).ok())
        else {
            continue;
        };
        let Ok(owner) = storage.read(move |reader| reader.logical_owner(&sid)).await else {
            continue;
        };
        if !unknown_targets.contains(owner.as_str()) {
            continue;
        }
        let key = row.session_key.clone();
        let scope_c = scope.to_owned();
        let token_owned = token.to_owned();
        if let Err(problem) = storage
            .write(move |store| store.clear_turn_active(&key, &scope_c, &token_owned, now))
            .await
        {
            debug!(target: RUN, "Clearing unknown-turn marker failed: {problem}");
        }
    }
}

/// Adopts crash-left persisted final replies into `delivery_obligations` and clears their
/// `active_turn_token` so auto-resume does not regenerate them (`_ledger_crash_left_replies`).
async fn ledger_crash_left_replies(
    storage: &Storage,
    home: &Path,
    scope: &str,
    max_age_seconds: i64,
    now: f64,
) -> usize {
    let yaml = live_settings().all(home);
    let ledger_on = ledger::ledger_enabled(&yaml);
    #[expect(
        clippy::cast_precision_loss,
        reason = "max_age_seconds is a small positive duration"
    )]
    let cutoff = now - (max_age_seconds as f64);
    let scope_q = scope.to_owned();
    let Ok(entries) = storage
        .read(move |reader| reader.routing_entries(&scope_q))
        .await
    else {
        return 0;
    };
    let policy = MediaPolicy::from_config_and_env(
        yaml.get("gateway"),
        |_| None,
        home.to_owned(),
        root_of(home),
        std::env::home_dir(),
    );
    let mut ledgered = 0;
    for row in entries {
        if adopt_one_crash_left_reply(storage, &row, scope, cutoff, now, ledger_on, &policy).await {
            ledgered += 1;
        }
    }
    ledgered
}

async fn adopt_one_crash_left_reply(
    storage: &Storage,
    row: &ferrmes_storage::RoutingEntry,
    scope: &str,
    cutoff: f64,
    now: f64,
    ledger_on: bool,
    policy: &MediaPolicy,
) -> bool {
    let Ok(entry) = serde_json::from_str::<Value>(&row.entry_json) else {
        return false;
    };
    if entry["suspended"].as_bool() == Some(true) {
        return false;
    }
    let Some(token) = entry["active_turn_token"]
        .as_str()
        .filter(|s| !s.is_empty())
    else {
        return false;
    };
    let Some(started) = coerce_timestamp(entry.get("active_turn_started_at")) else {
        return false;
    };
    if started < cutoff {
        return false;
    }
    let Some(origin) = entry.get("origin").and_then(Value::as_object) else {
        return false;
    };
    let of_origin = |name: &str| {
        let text = origin.get(name).and_then(Value::as_str);
        text.filter(|text| !text.is_empty()).map(str::to_owned)
    };
    let (Some(platform), Some(chat_id)) = (of_origin("platform"), of_origin("chat_id")) else {
        return false;
    };
    let thread_id = of_origin("thread_id");
    let Some(sid) = entry["session_id"]
        .as_str()
        .and_then(|id| SavedId::new(id).ok())
    else {
        return false;
    };
    let Ok(Some(messages)) = storage
        .read(move |reader| reader.active_messages(&sid))
        .await
    else {
        return false;
    };
    let silence_decision = entry
        .get("metadata")
        .and_then(|meta| meta.get("room_silence_decision"));
    // Another program reads what a webhook sends, so nothing in it is hidden.
    let keeps_all = platform == Platform::Webhook.as_str();
    let token_of_turn = Some(token);
    let Some(text) = crash_left_reply(
        &messages,
        started,
        policy,
        silence_decision,
        token_of_turn,
        keeps_all,
    ) else {
        return false;
    };
    if !text.is_empty() && !ledger_on {
        return false;
    }
    let key = row.session_key.clone();
    let token_owned = token.to_owned();
    let scope_owned = scope.to_owned();
    if !text.is_empty() {
        let obligation_id =
            ledger::compute_obligation_id(&key, &format!("crash:{token_owned}"), &text);
        let key_w = key.clone();
        let text_w = text.clone();
        let thread_w = thread_id.clone();
        let write = storage
            .write(move |store| {
                store.record_crash_left_reply(&CrashLeftReply {
                    obligation_id: &obligation_id,
                    session_key: &key_w,
                    platform: &platform,
                    chat_id: &chat_id,
                    thread_id: thread_w.as_deref(),
                    content: &text_w,
                    since: started,
                    adapter_profile: Some(DEFAULT_PROFILE),
                    now,
                })
            })
            .await;
        if let Err(problem) = write {
            warn!(target: RUN, "Crash-left reply ledger write failed for {key}: {problem}");
            return false;
        }
    }
    let cleared = storage
        .write(move |store| store.clear_turn_active(&key, &scope_owned, &token_owned, now))
        .await
        .unwrap_or(false);
    cleared && !text.is_empty()
}

/// Evaluates whether a crashed turn already persisted a final assistant reply (`_crash_left_reply`).
/// Returns `None` if no reply was persisted after `started` (so the turn should resume), `Some("")`
/// if intentional silence was allowed (clear marker without ledgering), or `Some(text)` to ledger.
pub(super) fn crash_left_reply(
    messages: &[StoredMessage],
    started: f64,
    policy: &MediaPolicy,
    silence_decision: Option<&Value>,
    active_token: Option<&str>,
    keeps_all: bool,
) -> Option<String> {
    let visible: Vec<&StoredMessage> = messages.iter().filter(|m| !is_bookkeeping(m)).collect();
    let last = *visible.last()?;
    let Message::Assistant(assistant) = &last.body else {
        return None;
    };
    if !assistant.tool_calls.is_empty() {
        return None;
    }
    let Content::Text(raw_text) = &assistant.content else {
        return None;
    };
    if is_interrupted_fragment(last) {
        return None;
    }
    let msg_ts = last
        .timestamp
        .map_or(0.0, ferrmes_types::Timestamp::as_secs_f64);
    if msg_ts < started {
        return None;
    }
    if is_intentional_silence_response(raw_text) {
        let last_user = visible
            .iter()
            .rev()
            .find(|m| matches!(m.body, Message::User(_)));
        let proven_silent = active_token.is_some()
            && silence_decision.is_some_and(|decision| {
                decision.get("token").and_then(Value::as_str) == active_token
                    && decision.get("silent").and_then(Value::as_bool) == Some(true)
            });
        let reply_expected = last_user.and_then(|u| {
            u.details
                .display_metadata
                .get("reply_expected")
                .and_then(|v| (v == &ferrmes_types::Json::from(false)).then_some(false))
        });
        if proven_silent || reply_expected == Some(false) {
            return Some(String::new());
        }
        return Some(wording::UNEXPECTED_SILENCE.to_owned());
    }
    let stripped = strip_trailing_silence_marker(raw_text);
    let no_think = without_thoughts(&stripped);
    let hidden = if keeps_all {
        stripped.clone()
    } else {
        Redactor::new(true).redact(&no_think, ferrmes_redact::Options::default())
    };
    let cleaned = strip_media_directives_for_display(&hidden, policy);
    let trimmed = cleaned.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// An answer that the program cut short. A text about a turn that failed is a whole answer.
fn is_interrupted_fragment(msg: &StoredMessage) -> bool {
    let note = msg.details.display_metadata.get("interrupted");
    note == Some(&ferrmes_types::Json::from(true))
        || matches!(&msg.body, Message::Assistant(answer) if answer.finish_reason.as_deref() == Some("interrupted"))
}

/// Schedules synthetic empty-text auto-resume turns for fresh authorized `resume_pending`
/// sessions of this chat app (`_schedule_resume_pending_sessions` in Hermes).
/// Returns join handles for the spawned resume tasks so the startup restore gate can bound-wait them.
pub(super) async fn schedule_resume_pending_sessions(
    gateway: &Arc<Gateway>,
    bot: &Arc<Bot>,
) -> Vec<JoinHandle<()>> {
    let Some(channel) = bot.channel() else {
        return Vec::new();
    };
    let yaml = live_settings().all(gateway.home.path());
    let owed = if ledger::ledger_enabled(&yaml) {
        match ledger::pending_resume_sessions(gateway).await {
            Ok(set) => set,
            Err(problem) => {
                warn!(
                    target: RUN,
                    "Failed to enumerate resume-pending sessions: {problem}"
                );
                return Vec::new();
            }
        }
    } else {
        HashSet::new()
    };
    let scope = scope_in(gateway.home.path());
    let scope_q = scope.clone();
    let routes = match gateway
        .storage
        .read(move |reader| reader.routing_entries(&scope_q))
        .await
    {
        Ok(rows) => rows,
        Err(problem) => {
            warn!(target: RUN, "Failed to enumerate resume-pending sessions: {problem}");
            return Vec::new();
        }
    };
    let mut candidates = Vec::new();
    for row in routes {
        let Ok(entry) = serde_json::from_str::<Value>(&row.entry_json) else {
            continue;
        };
        let reason = entry["resume_reason"].as_str().unwrap_or_default();
        if entry["resume_pending"].as_bool() == Some(true)
            && entry["suspended"].as_bool() != Some(true)
            && bot.serves(gateway, entry["platform"].as_str().unwrap_or_default())
            && !entry["origin"].is_null()
            && AUTO_RESUME_REASONS.contains(&reason)
            && !owed.contains(&row.session_key)
        {
            candidates.push((row.session_key, entry));
        }
    }
    if candidates.is_empty() {
        return Vec::new();
    }
    if bot.check_restart_loop_tripped(gateway.home.path(), &yaml) {
        return Vec::new();
    }

    let now_moment = bot.live.now();
    let window =
        auto_continue_freshness_window(&yaml, |name| now_moment.variable(name).map(str::to_owned));
    let now = now_epoch();
    let mut tasks = Vec::new();

    for (session_key, entry) in candidates {
        if let Some(handle) = try_schedule_one_resume(
            gateway,
            bot,
            &channel,
            &scope,
            &session_key,
            &entry,
            now,
            window,
        )
        .await
        {
            tasks.push(handle);
        }
    }
    tasks
}

/// Says how many sessions go on, one time for all chat apps.
pub(super) fn tell_of_resumed(count: usize) {
    if count > 0 {
        info!(target: RUN, "Scheduled auto-resume for {count} restart-interrupted session(s)");
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "cohesive helper for one resume-pending candidate"
)]
async fn try_schedule_one_resume(
    gateway: &Arc<Gateway>,
    bot: &Arc<Bot>,
    channel: &Arc<Connection>,
    scope: &str,
    session_key: &str,
    entry: &Value,
    now: f64,
    window: f64,
) -> Option<JoinHandle<()>> {
    let sid = entry["session_id"]
        .as_str()
        .and_then(|id| SavedId::new(id).ok())?;
    if session_holds_admissions_fail_closed(gateway, &sid, session_key).await {
        return None;
    }
    let mark_val = entry
        .get("last_resume_marked_at")
        .filter(|v| !v.is_null())
        .or_else(|| entry.get("updated_at"));
    if !is_fresh_interruption(mark_val, now, window) {
        return None;
    }
    let mut source = chats::source_of(entry["origin"].as_object()?)?;
    let routing = source.relay.take();
    // No connector vouches for a saved sender, so the lists of the chat app decide here also behind a relay.
    if !bot.access.may_use(&source) {
        warn!(
            target: RUN,
            "Skipping auto-resume for {session_key}: session owner is no longer authorized under the current allowlist"
        );
        return None;
    }
    if bot.desk.has_queued_inbound_for_route(session_key) {
        info!(
            target: RUN,
            "Skipping superseded startup resume for {session_key} (human_waiting=True)"
        );
        return None;
    }
    if channel.relay().is_some() {
        source.relay = routing;
        channel.prime(&source);
    }
    let mut event = MessageEvent::new(source, "", MessageKind::Text, RawMessage::None);
    event.allow_gateway_control = false;
    let talk = bot.desk.talks.of(session_key);
    let run = talk.begin(&event)?;
    let token = resume_interruption_token(entry);
    if !bot.claim_resume_interruption(session_key, &token) {
        let _ = talk.end_internal_or_drain(run, false);
        return None;
    }
    let turns = Turns {
        gateway: Arc::clone(gateway),
        bot: Arc::clone(bot),
        place: Place {
            route: session_key.to_owned(),
            scope: scope.to_owned(),
        },
        talk: Arc::clone(&talk),
    };
    let channel = Arc::clone(channel);
    let gw_check = Arc::clone(gateway);
    let bot_check = Arc::clone(bot);
    let key_check = session_key.to_owned();
    let scope_check = scope.to_owned();
    let expected_sid = sid.as_str().to_owned();
    let handle = tokio::spawn(async move {
        if startup_resume_superseded(
            &gw_check,
            &bot_check,
            &key_check,
            &scope_check,
            &expected_sid,
            &token,
        )
        .await
        {
            if talk.end_internal_or_drain(run, false) {
                talk.finish_drain_aborted(run);
            }
            return;
        }
        Box::pin(turns.run_internal(channel, run, event)).await;
    });
    Some(handle)
}

/// Whether the chat has an admission, also a settled one: then the queue decides what a restart does with its turn
/// (`holds_admission`).
async fn session_holds_admissions_fail_closed(
    gateway: &Gateway,
    sid: &SavedId,
    session_key: &str,
) -> bool {
    let sid = sid.clone();
    let held = gateway.storage.read(move |reader| {
        let owner = reader.logical_owner(&sid)?;
        reader.has_pending_admissions(&[sid.as_str(), owner.as_str()], None)
    });
    match held.await {
        Ok(flag) => flag,
        Err(problem) => {
            warn!(
                target: RUN,
                "Deferring auto-resume for {session_key}: admission check failed ({problem})"
            );
            true
        }
    }
}

async fn startup_resume_superseded(
    gateway: &Gateway,
    bot: &Bot,
    session_key: &str,
    scope: &str,
    expected_sid: &str,
    expected_token: &str,
) -> bool {
    let human_waiting = bot.desk.has_queued_inbound_for_route(session_key);
    let key_q = session_key.to_owned();
    let scope_q = scope.to_owned();
    let live_entry = gateway
        .storage
        .read(move |reader| reader.routing_entry(&key_q, &scope_q))
        .await
        .ok()
        .flatten()
        .and_then(|row| serde_json::from_str::<Value>(&row.entry_json).ok());
    let valid = live_entry.as_ref().is_some_and(|entry| {
        entry["resume_pending"].as_bool() == Some(true)
            && entry["suspended"].as_bool() != Some(true)
            && entry["session_id"].as_str() == Some(expected_sid)
    });
    let same_interruption = live_entry
        .as_ref()
        .is_some_and(|entry| resume_interruption_token(entry) == expected_token);
    let admitted = match SavedId::new(expected_sid) {
        Ok(sid) => session_holds_admissions_fail_closed(gateway, &sid, session_key).await,
        Err(_) => true,
    };
    if valid && same_interruption && !admitted && !human_waiting {
        return false;
    }
    info!(
        target: RUN,
        "Skipping superseded startup resume for {session_key} (valid={valid} same_interruption={same_interruption} \
         admitted={admitted} human_waiting={human_waiting})"
    );
    true
}

fn resume_interruption_token(entry: &Value) -> String {
    let field = |key: &str| {
        let val = entry.get(key)?;
        if val.is_null() {
            return None;
        }
        val.as_str()
            .map(str::to_owned)
            .or_else(|| Some(val.to_string()))
    };
    let conv = field("created_at")
        .or_else(|| field("session_id"))
        .unwrap_or_default();
    let mark = field("last_resume_marked_at")
        .or_else(|| field("updated_at"))
        .unwrap_or_default();
    format!("{conv}|{mark}")
}

/// Pre-marks active sessions as `resume_pending` before shutdown drain wait.
pub(in crate::gateway) async fn mark_active_sessions_resume_pending(
    gateway: &Gateway,
    routes: &[String],
    reason: &str,
) -> Vec<String> {
    if routes.is_empty() {
        return Vec::new();
    }
    let scope = scope_in(gateway.home.path());
    let now = now_epoch();
    let mut marked = Vec::new();
    for route in routes {
        let key = route.clone();
        let scope_c = scope.clone();
        let reason_c = reason.to_owned();
        match gateway
            .storage
            .write(move |store| store.mark_resume_pending(&key, &scope_c, &reason_c, now))
            .await
        {
            Ok(true) => marked.push(route.clone()),
            Ok(false) => {}
            Err(problem) => {
                debug!(target: RUN, "mark_resume_pending failed for {route}: {problem}");
            }
        }
    }
    marked
}

/// Clears pre-drain `resume_pending` flags on sessions that finished cleanly during drain.
pub(in crate::gateway) async fn clear_pre_drain_resume_pending(
    gateway: &Gateway,
    routes: &[String],
) {
    if routes.is_empty() {
        return;
    }
    let scope = scope_in(gateway.home.path());
    let now = now_epoch();
    for route in routes {
        let key = route.clone();
        let scope_c = scope.clone();
        if let Err(problem) = gateway
            .storage
            .write(move |store| store.clear_resume_pending(&key, &scope_c, now))
            .await
        {
            debug!(target: RUN, "clear_resume_pending failed for {route}: {problem}");
        }
    }
}

/// Tracks per-process `resume_interruption_claims` (one claim per interruption per process) so
/// reconnects never replay an already-attempted resume.
#[derive(Default)]
pub(super) struct ResumeClaims {
    claims: HashMap<String, String>,
    restart_loop_tripped: Option<bool>,
}

impl ResumeClaims {
    pub(super) fn claim(&mut self, session_key: &str, token: &str) -> bool {
        if self.claims.get(session_key).map(String::as_str) == Some(token) {
            return false;
        }
        self.claims.insert(session_key.to_owned(), token.to_owned());
        true
    }

    pub(super) fn check_restart_loop(&mut self, home: &Path, yaml: &Yaml) -> bool {
        if let Some(tripped) = self.restart_loop_tripped {
            return tripped;
        }
        let (max_restarts, window, max_gap) = restart_loop_guard_config(yaml);
        let tripped =
            check_and_record_restart_loop(home, max_restarts, window, max_gap, now_epoch());
        self.restart_loop_tripped = Some(tripped);
        tripped
    }
}

#[cfg(test)]
mod tests {
    use ferrmes_types::{
        AssistantMessage, MessageDetails, MessageLinks, StoredMessageId, Timestamp, ToolCall,
        ToolCallId, ToolMessage, UnusualValues, UserMessage,
    };

    use super::*;

    fn stored_msg(body: Message, ts: f64) -> StoredMessage {
        StoredMessage {
            id: StoredMessageId::from_decimal("1").unwrap(),
            body,
            timestamp: Some(Timestamp::from_secs_f64(ts)),
            uid: None,
            details: MessageDetails::default(),
            links: MessageLinks::default(),
            unusual: UnusualValues::default(),
        }
    }

    #[test]
    fn restart_loop_guard_chains_within_gap_and_resets_after_quiet() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!check_and_record_restart_loop(
            dir.path(),
            3,
            60,
            300,
            1000.0
        ));
        assert!(!check_and_record_restart_loop(
            dir.path(),
            3,
            60,
            300,
            1150.0
        ));
        // Third chained boot within 300s trips the breaker.
        assert!(check_and_record_restart_loop(
            dir.path(),
            3,
            60,
            300,
            1300.0
        ));
        // A quiet stretch (> 300s) starts a fresh chain.
        assert!(!check_and_record_restart_loop(
            dir.path(),
            3,
            60,
            300,
            2000.0
        ));
        clear_restart_loop_guard(dir.path());
        assert!(!restart_loop_state_path(dir.path()).exists());
    }

    #[test]
    fn unanswered_tool_calls_record_lists_only_calls_without_results() {
        let mut assistant = AssistantMessage::new("");
        assistant.tool_calls = vec![
            ToolCall::from(ferrmes_types::Json::from(json!({
                "id": "call_done",
                "type": "function",
                "function": { "name": "read_file", "arguments": "{\"path\":\"a.txt\"}" }
            }))),
            ToolCall::from(ferrmes_types::Json::from(json!({
                "id": "call_open",
                "type": "function",
                "function": { "name": "terminal", "arguments": "{\"command\":\"ls\"}" }
            }))),
        ];
        let messages = vec![
            stored_msg(Message::from(UserMessage::new("do stuff")), 100.0),
            stored_msg(Message::from(assistant), 101.0),
            stored_msg(
                Message::from(ToolMessage {
                    content: Content::from("ok"),
                    call_id: Some(ToolCallId::from("call_done")),
                    tool_name: Some("read_file".to_owned()),
                    effect: None,
                }),
                102.0,
            ),
        ];
        let rec = unanswered_tool_calls_record(Some(&messages), false);
        assert!(rec.contains("call_open"), "{rec}");
        assert!(rec.contains("terminal"), "{rec}");
        assert!(!rec.contains("call_done"), "{rec}");
    }

    #[test]
    fn prepare_resume_pending_message_persists_note_only_when_empty() {
        let (model_empty, persist_empty) =
            prepare_resume_pending_message(Some("restart_timeout"), "", true, "");
        assert!(model_empty.contains("a gateway restart"), "{model_empty}");
        assert_eq!(model_empty, persist_empty);

        let (model_real, persist_real) =
            prepare_resume_pending_message(Some("shutdown_timeout"), "continue please", true, "");
        assert!(model_real.contains("a gateway shutdown"), "{model_real}");
        assert!(model_real.ends_with("\n\ncontinue please"), "{model_real}");
        assert_eq!(persist_real, "continue please");
    }

    #[test]
    fn crash_left_reply_adopts_final_text_and_rejects_interrupted_or_old() {
        let policy = MediaPolicy::from_config_and_env(
            None,
            |_| None,
            PathBuf::from("/tmp"),
            PathBuf::from("/tmp"),
            None,
        );
        let good = vec![
            stored_msg(Message::from(UserMessage::new("hi")), 100.0),
            stored_msg(Message::from(AssistantMessage::new("Final answer")), 105.0),
        ];
        assert_eq!(
            crash_left_reply(&good, 100.0, &policy, None, None, false).as_deref(),
            Some("Final answer")
        );
        // Strips <think> blocks and redacts API keys.
        let leaky = vec![
            stored_msg(Message::from(UserMessage::new("hi")), 100.0),
            stored_msg(
                Message::from(AssistantMessage::new(
                    "<think>internal</think>Visible sk-proj-abcdefghijklmnopqr1234567890",
                )),
                105.0,
            ),
        ];
        let cleaned = crash_left_reply(&leaky, 100.0, &policy, None, None, false).unwrap();
        assert!(!cleaned.contains("internal"), "{cleaned}");
        assert!(!cleaned.contains("abcdefghijklmnopqr"), "{cleaned}");
        assert!(cleaned.starts_with("Visible "), "{cleaned}");

        // Older than active_turn_started_at -> None.
        assert_eq!(
            crash_left_reply(&good, 110.0, &policy, None, None, false),
            None
        );
        // Interrupted fragment -> None.
        let mut half = AssistantMessage::new("half");
        half.finish_reason = Some("interrupted".to_owned());
        let interrupted = stored_msg(Message::from(half), 105.0);
        assert_eq!(
            crash_left_reply(&[interrupted], 100.0, &policy, None, None, false),
            None
        );
        // What the chat says about a failed turn is a whole answer.
        let mut failed = stored_msg(Message::from(AssistantMessage::new("It failed")), 105.0);
        failed.details.display_kind = Some("failed_turn".to_owned());
        assert_eq!(
            crash_left_reply(&[failed], 100.0, &policy, None, None, false).as_deref(),
            Some("It failed")
        );
    }

    #[test]
    fn unanswered_tool_calls_handles_consecutive_assistants_and_responses_call_id() {
        let mut a1 = AssistantMessage::new("");
        a1.tool_calls = vec![ToolCall::from(ferrmes_types::Json::from(json!({
            "id": "fc_item_1",
            "call_id": "call_write_1",
            "type": "function",
            "function": { "name": "write_file", "arguments": "{\"path\":\"a\"}" }
        })))];
        let mut a2 = AssistantMessage::new("");
        a2.tool_calls = vec![ToolCall::from(ferrmes_types::Json::from(json!({
            "id": "fc_item_2",
            "call_id": "call_open_2",
            "type": "function",
            "function": { "name": "terminal", "arguments": "{\"command\":\"echo hi\"}" }
        })))];
        let messages = vec![
            stored_msg(Message::from(UserMessage::new("go")), 100.0),
            stored_msg(Message::from(a1), 101.0),
            stored_msg(Message::from(a2), 102.0),
            stored_msg(
                Message::from(ToolMessage {
                    content: Content::from("wrote"),
                    call_id: Some(ToolCallId::from("call_write_1")),
                    tool_name: Some("write_file".to_owned()),
                    effect: None,
                }),
                103.0,
            ),
        ];
        let rec = unanswered_tool_calls_record(Some(&messages), false);
        assert!(!rec.contains("call_write_1"), "{rec}");
        assert!(rec.contains("call_open_2"), "{rec}");
    }

    #[test]
    fn stuck_loop_counts_dedupe_same_token_and_clear_on_success() {
        let dir = tempfile::tempdir().unwrap();
        let mut s1 = HashMap::new();
        s1.insert(
            "route-a".to_owned(),
            ("conv1".to_owned(), Some("tok1".to_owned())),
        );
        add_restart_failure_counts(dir.path(), &s1);
        // Same token is counted only once.
        add_restart_failure_counts(dir.path(), &s1);
        let (counts, _) = load_stuck_counts(&stuck_loop_counts_path(dir.path()));
        assert_eq!(counts.get("route-a"), Some(&1));

        let mut s2 = HashMap::new();
        s2.insert(
            "route-a".to_owned(),
            ("conv1".to_owned(), Some("tok2".to_owned())),
        );
        add_restart_failure_counts(dir.path(), &s2);
        let (counts, _) = load_stuck_counts(&stuck_loop_counts_path(dir.path()));
        assert_eq!(counts.get("route-a"), Some(&2));

        clear_restart_failure_count(dir.path(), "route-a");
        assert!(!stuck_loop_counts_path(dir.path()).exists());
    }
}
