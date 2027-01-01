//! Durable delivery-obligation ledger for the final responses of a chat app.
//!
//! Ported from `gateway/delivery_ledger.py`, `gateway/dead_targets.py`,
//! `gateway/platforms/base_delivery_ledger.py`, `gateway/platforms/base.py`, and
//! `gateway/run_startup.py` of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::HashSet,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use ferrmes_channels::{Platform, Recipient, SendResult, TelegramRoute};
use ferrmes_storage::{
    deliveries::{
        ClaimedObligation, FLOOD_RETRY_DEFAULT_SECONDS, NewObligation, OBLIGATION_MAX_ATTEMPTS,
        OBLIGATION_RECOVERED_MARKER, OBLIGATION_STALE_AFTER_SECONDS, OwnerStamp, RecordedOwner,
        RetryDue, flood_not_before, is_flood_error,
    },
    profile_lock::process_stat,
};
use ferrmes_types::Json;
use ferrmes_yaml::Yaml;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use tokio::time::sleep;
use tracing::{debug, info, warn};

use super::{connection::Connection, delivery::LedgerBracket, runner::Bot, strip};
use crate::gateway::{Gateway, plugins::live_settings, storage::StorageError};

const BASE: &str = "gateway.platforms.base";
const RUN: &str = "gateway.run";
const DEFAULT_PROFILE: &str = "default";

/// One tier per in-process retry; the last budgeted attempt is left to the boot sweep.
const RETRY_BACKOFF_SECONDS: [f64; 2] = [30.0, 120.0];
/// Backoff delays when persisting `mark_delivered` after a successful redelivery (`SETTLE_RETRY_DELAYS`).
const DELIVERED_SETTLE_DELAYS: [Duration; 3] = [
    Duration::from_millis(50),
    Duration::from_millis(250),
    Duration::from_secs(1),
];
const FLOOD_RETRY_CAP_SECONDS: f64 = 15.0 * 60.0;
const FLOOD_RETRY_SLACK_SECONDS: f64 = 2.0;
/// Same tolerance as `START_TIME_DRIFT_TOLERANCE` in Hermes `gateway/status.py`.
const START_TIME_DRIFT_TOLERANCE: i64 = 200;

const RUNTIME_RETRYABLE_ERRORS: [&str; 2] =
    ["send_path_degraded", "relay routing metadata unavailable"];
/// What the relay says of a send that it did not try, because its connector was not there.
const RELAY_NOT_CONNECTED: &str = "relay transport not connected";
/// What the relay itself can answer before it writes a frame (`RELAY_LOCAL_REFUSALS`).
const RELAY_LOCAL_REFUSALS: [&str; 2] = [RELAY_NOT_CONNECTED, "relay transport closed"];
/// What the connector needs to find the tenant of a chat (`_routing_snapshot`).
const ROUTING: [&str; 3] = ["scope_id", "user_id", "profile"];
const CHAT_LEVEL_NOT_FOUND: [&str; 1] = ["chat not found"];
const SUBCHAT_NOT_FOUND: [&str; 5] = [
    "message to edit not found",
    "message to reply not found",
    "thread not found",
    "topic_deleted",
    "message_id_invalid",
];
const FORBIDDEN_PATTERNS: [&str; 7] = [
    "forbidden",
    "bot was blocked",
    "blocked by the user",
    "user is deactivated",
    "not enough rights",
    "have no rights",
    "not a member",
];
const TOO_LONG_PATTERNS: [&str; 3] = ["message_too_long", "too long", "message is too long"];
const BAD_FORMAT_PATTERNS: [&str; 4] = [
    "can't parse entities",
    "cant parse entities",
    "can't find end",
    "unsupported start tag",
];
const RATE_LIMIT_PATTERNS: [&str; 4] = ["flood", "too many requests", "retry after", "rate limit"];

/// Current Unix epoch seconds.
pub(super) fn now_epoch() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

/// Stable 24-hex obligation ID (`compute_obligation_id` in Hermes `gateway/delivery_ledger.py`).
pub(super) fn compute_obligation_id(session_key: &str, message_ref: &str, content: &str) -> String {
    let raw = format!("{session_key}|{message_ref}|{content}");
    let hex = base16ct::lower::encode_string(&Sha256::digest(raw.as_bytes()));
    hex[..24].to_owned()
}

/// Reads `gateway.delivery_ledger` (default `true`).
pub(super) fn ledger_enabled(yaml: &Yaml) -> bool {
    let Some(value) = yaml.get("gateway").and_then(|gw| gw.get("delivery_ledger")) else {
        return true;
    };
    match value {
        Yaml::Bool(flag) => *flag,
        Yaml::Text(text) => !matches!(
            text.trim().to_ascii_lowercase().as_str(),
            "false" | "0" | "no" | "off"
        ),
        Yaml::Integer(text) => text.chars().any(|ch| ch.is_ascii_digit() && ch != '0'),
        Yaml::Float(num) => *num != 0.0,
        _ => true,
    }
}

/// True for a row that only an adapter reconnect may retry (no timer, no backoff).
pub(super) fn is_reconnect_only(error: Option<&str>) -> bool {
    let normalized = error.unwrap_or_default().trim().to_ascii_lowercase();
    RUNTIME_RETRYABLE_ERRORS.contains(&normalized.as_str())
}

/// Maps a send error text to its Hermes `classify_send_error` kind.
fn classify_send_error(error_text: &str) -> &'static str {
    let blob = error_text.to_ascii_lowercase();
    if TOO_LONG_PATTERNS.iter().any(|needle| blob.contains(needle)) {
        return "too_long";
    }
    if BAD_FORMAT_PATTERNS
        .iter()
        .any(|needle| blob.contains(needle))
        || (blob.contains("entity") && blob.contains("parse"))
        || (blob.contains("bad request") && blob.contains("entit"))
    {
        return "bad_format";
    }
    if FORBIDDEN_PATTERNS
        .iter()
        .any(|needle| blob.contains(needle))
    {
        return "forbidden";
    }
    if CHAT_LEVEL_NOT_FOUND
        .iter()
        .chain(SUBCHAT_NOT_FOUND.iter())
        .any(|needle| blob.contains(needle))
    {
        return "not_found";
    }
    if RATE_LIMIT_PATTERNS
        .iter()
        .any(|needle| blob.contains(needle))
    {
        return "rate_limited";
    }
    "unknown"
}

/// Whether a `not_found` failure means the whole chat is gone (`is_chat_level_not_found`).
fn is_chat_level_not_found(error_text: &str) -> bool {
    let blob = error_text.to_ascii_lowercase();
    !SUBCHAT_NOT_FOUND.iter().any(|needle| blob.contains(needle))
        && CHAT_LEVEL_NOT_FOUND
            .iter()
            .any(|needle| blob.contains(needle))
}

/// Best-effort whole-chat dead-target error kind, or `None` (`classify_dead_error` in Hermes).
pub(super) fn classify_dead_error(error_text: &str) -> Option<&'static str> {
    if error_text.is_empty() {
        return None;
    }
    match classify_send_error(error_text) {
        "forbidden" => Some("forbidden"),
        "not_found" if is_chat_level_not_found(error_text) => Some("not_found"),
        _ => None,
    }
}

/// Earliest moment a failed row may be resent by the runtime, or `None` when the runtime must leave
/// it alone (`retry_not_before` in Hermes `gateway/delivery_ledger.py`).
pub(super) fn retry_not_before(
    updated_at: f64,
    last_error: Option<&str>,
    attempts: i64,
) -> Option<f64> {
    if is_flood_error(last_error) {
        return Some(flood_not_before(Some(updated_at), last_error));
    }
    if is_reconnect_only(last_error) {
        return Some(updated_at);
    }
    if last_error.is_some_and(|text| classify_dead_error(text).is_some()) {
        return None;
    }
    if attempts >= OBLIGATION_MAX_ATTEMPTS - 1 {
        return None;
    }
    let idx = usize::try_from(attempts.max(0)).ok()?;
    RETRY_BACKOFF_SECONDS
        .get(idx)
        .map(|backoff| updated_at + backoff)
}

/// How long a redelivery timer sleeps for a remaining wait (`flood_retry_delay` in Hermes).
pub(super) fn flood_retry_delay(seconds: f64) -> Duration {
    let wait = if seconds.is_finite() {
        seconds
    } else {
        FLOOD_RETRY_DEFAULT_SECONDS
    };
    let clamped = wait.clamp(0.0, FLOOD_RETRY_CAP_SECONDS) + FLOOD_RETRY_SLACK_SECONDS;
    Duration::try_from_secs_f64(clamped).unwrap_or(Duration::from_secs(62))
}

/// Process identity of this gateway instance (`_owner_stamp` in Hermes).
pub(super) fn owner_stamp() -> OwnerStamp {
    let pid = i64::from(std::process::id());
    let started_at = process_stat("self").and_then(|stat| i64::try_from(stat.start_time).ok());
    OwnerStamp { pid, started_at }
}

/// True when the recorded owning process still exists (`_owner_alive` in Hermes).
pub(super) fn owner_alive(owner: RecordedOwner) -> bool {
    let Some(pid) = owner.pid.filter(|&pid| pid > 0) else {
        return false;
    };
    if let Some(stat) = process_stat(&pid.to_string()) {
        if stat.state == "Z" {
            return false;
        }
        let Ok(current) = i64::try_from(stat.start_time) else {
            return true;
        };
        return owner.started_at.is_none_or(|recorded| {
            current.abs_diff(recorded) <= START_TIME_DRIFT_TOLERANCE.cast_unsigned()
        });
    }
    let Ok(raw_pid) = i32::try_from(pid) else {
        return false;
    };
    let Some(proc_pid) = rustix::process::Pid::from_raw(raw_pid) else {
        return false;
    };
    match rustix::process::test_kill_process(proc_pid) {
        Ok(()) | Err(rustix::io::Errno::PERM) => true,
        Err(_) => false,
    }
}

/// Whether this reply opts out of delivery ledgering (slash commands and ephemeral notices).
pub(super) fn skips_ledger(event_text: &str, is_ephemeral: bool) -> bool {
    is_ephemeral || event_text.trim_start().starts_with(['/', '!'])
}

/// The ids of a place that go with a saved answer: a later send needs them, and the relay may know other ones by then.
fn routing_of(metadata: &Map<String, Value>) -> Map<String, Value> {
    let is_set = |id: &&Value| id.as_str().is_some_and(|id| !strip(id).is_empty());
    let known = ROUTING.iter().filter_map(|name| {
        let id = metadata.get(*name).filter(is_set)?;
        Some(((*name).to_owned(), id.clone()))
    });
    known.collect()
}

/// Records a final response as `'pending'` then `'attempting'` before sending.
/// Best-effort: storage failures never block a send.
pub(super) async fn record_final(
    ctx: &LedgerBracket<'_>,
    to: &Recipient,
    text: &str,
) -> Option<String> {
    let LedgerBracket {
        gateway,
        route,
        event,
        ..
    } = ctx;
    if skips_ledger(&event.text, ctx.is_ephemeral) || !ledger_enabled(ctx.yaml) {
        return None;
    }
    let routing = Json::from(Value::Object(routing_of(&to.metadata)));
    let obligation_id = compute_obligation_id(route, &event.message_id, text);
    let session_key = (*route).to_owned();
    let chat_id = event.source.chat_id.clone();
    let thread_id = event.source.thread_id.clone().filter(|id| !id.is_empty());
    let content = text.to_owned();
    let platform = event.source.platform.as_str();
    let owner = owner_stamp();
    let now = now_epoch();
    let id = obligation_id.clone();
    let recorded = gateway
        .storage
        .write(move |store| {
            store.record_delivery_obligation(&NewObligation {
                obligation_id: &id,
                session_key: &session_key,
                platform,
                chat_id: &chat_id,
                thread_id: thread_id.as_deref(),
                content: &content,
                adapter_profile: Some(DEFAULT_PROFILE),
                routing_metadata: Some(routing.as_str()),
                owner,
                now,
            })?;
            store.mark_obligation_attempting(&id, now)?;
            Ok(())
        })
        .await;
    match recorded {
        Ok(()) => Some(obligation_id),
        Err(problem) => {
            debug!(target: BASE, "delivery ledger record failed: {problem}");
            None
        }
    }
}

/// Marks a recorded final response as delivered or failed and arms follow-up redelivery when needed.
pub(super) async fn finalize_final(
    ctx: &LedgerBracket<'_>,
    obligation_id: &str,
    sent: &SendResult,
    tried_channel: &Arc<Connection>,
) {
    let (gateway, bot) = (ctx.gateway, ctx.bot);
    let now = now_epoch();
    let id = obligation_id.to_owned();
    match sent {
        Ok(_) => {
            if let Err(problem) = gateway
                .storage
                .write(move |store| store.mark_obligation_delivered(&id, now))
                .await
            {
                debug!(target: BASE, "delivery ledger update failed: {problem}");
            }
        }
        Err(problem) => {
            let error_text = problem.text.clone();
            let err_for_db = error_text.clone();
            if let Err(db_err) = gateway
                .storage
                .write(move |store| store.mark_obligation_failed(&id, &err_for_db, now))
                .await
            {
                debug!(target: BASE, "delivery ledger update failed: {db_err}");
                return;
            }
            if is_reconnect_only(Some(&error_text)) {
                let replaced = bot
                    .channel()
                    .is_some_and(|live| !Arc::ptr_eq(&live, tried_channel));
                if replaced {
                    let app = ctx.event.source.platform.as_str();
                    redeliver_failed(gateway, bot, app, false).await;
                }
            } else if classify_dead_error(&error_text).is_none() {
                bot.schedule_redelivery(gateway);
            }
        }
    }
}

/// Ledgers an uncertain streamed final as a failed row instead of resending it immediately
/// (`ledger_attempted_final` in Hermes). Returns `true` when a row was saved.
pub(super) async fn ledger_attempted_final(
    ctx: &LedgerBracket<'_>,
    to: &Recipient,
    text: &str,
    error: &str,
) -> bool {
    let (gateway, bot, route) = (ctx.gateway, ctx.bot, ctx.route);
    let Some(obligation_id) = record_final(ctx, to, text).await else {
        return false;
    };
    warn!(
        target: BASE,
        "Final for session {route} may not have landed; the delivery ledger redelivers it with the duplicate marker"
    );
    let now = now_epoch();
    let id = obligation_id.clone();
    let err = error.to_owned();
    if let Err(problem) = gateway
        .storage
        .write(move |store| store.mark_obligation_failed(&id, &err, now))
        .await
    {
        debug!(target: BASE, "delivery ledger update failed: {problem}");
        return true;
    }
    if classify_dead_error(error).is_none() {
        bot.schedule_redelivery(gateway);
    }
    true
}

/// Claims dead-owner obligations of the chat apps of this bot at boot and clears `resume_pending` for each claimed or
/// adopted session (`_claim_pending_obligations` in Hermes `gateway/run_startup.py`).
pub(super) async fn claim_boot_obligations(gateway: &Gateway, bot: &Bot) -> Vec<ClaimedObligation> {
    let yaml = live_settings().all(gateway.home.path());
    if !ledger_enabled(&yaml) {
        return Vec::new();
    }
    let owners = match gateway
        .storage
        .read(ferrmes_storage::Reader::list_obligation_owners)
        .await
    {
        Ok(owners) => owners,
        Err(problem) => {
            debug!(target: RUN, "delivery ledger sweep failed: {problem}");
            return Vec::new();
        }
    };
    let dead_owners: HashSet<RecordedOwner> = owners
        .into_iter()
        .filter(|owner| !owner_alive(*owner))
        .collect();
    if dead_owners.is_empty() {
        return Vec::new();
    }
    let owner = owner_stamp();
    let now = now_epoch();
    let apps = bot.apps(gateway);
    let claimed = match gateway
        .storage
        .write(move |store| {
            let own = || Some(DEFAULT_PROFILE.to_owned());
            let targets = apps.iter();
            let targets = targets.flat_map(|app| [(app.clone(), own()), (app.clone(), None)]);
            let targets: HashSet<_> = targets.collect();
            let platforms: HashSet<_> = apps.iter().cloned().collect();
            store.sweep_recoverable_obligations(
                now,
                owner,
                &dead_owners,
                Some(&platforms),
                Some(&targets),
            )
        })
        .await
    {
        Ok(rows) => rows,
        Err(problem) => {
            debug!(target: RUN, "delivery ledger sweep failed: {problem}");
            return Vec::new();
        }
    };
    if !claimed.is_empty() {
        let _ = clear_resume_pending_for_claimed(gateway, &claimed, false).await;
    }
    claimed
}

/// Abandons stale/exhausted dead-owner rows when the chat app failed to connect at boot, without
/// spending attempts on disconnected platforms (`_claim_pending_obligations` with empty targets).
pub(super) async fn cleanup_boot_obligations_disconnected(gateway: &Arc<Gateway>, bot: &Arc<Bot>) {
    let yaml = live_settings().all(gateway.home.path());
    if !ledger_enabled(&yaml) {
        return;
    }
    let Ok(owners) = gateway
        .storage
        .read(ferrmes_storage::Reader::list_obligation_owners)
        .await
    else {
        return;
    };
    let dead_owners: HashSet<RecordedOwner> = owners
        .into_iter()
        .filter(|owner| !owner_alive(*owner))
        .collect();
    if !dead_owners.is_empty() {
        let owner = owner_stamp();
        let now = now_epoch();
        if let Err(problem) = gateway
            .storage
            .write(move |store| {
                let empty_platforms = HashSet::new();
                let empty_targets = HashSet::new();
                store.sweep_recoverable_obligations(
                    now,
                    owner,
                    &dead_owners,
                    Some(&empty_platforms),
                    Some(&empty_targets),
                )
            })
            .await
        {
            debug!(target: RUN, "disconnected boot ledger cleanup failed: {problem}");
        }
    }
    arm_redelivery_timers(gateway, bot).await;
}

/// Clears `resume_pending` for claimed obligations. When `require_success` is `true`, rows whose
/// flag clear failed are omitted so the caller can release their claim instead of risking double work.
async fn clear_resume_pending_for_claimed(
    gateway: &Gateway,
    claimed: &[ClaimedObligation],
    require_success: bool,
) -> Vec<ClaimedObligation> {
    let scope = crate::gateway::session::scope_in(gateway.home.path());
    let mut sendable = Vec::with_capacity(claimed.len());
    for row in claimed {
        if row.session_key.is_empty() {
            sendable.push(row.clone());
            continue;
        }
        let key = row.session_key.clone();
        let scope_owned = scope.clone();
        let now = now_epoch();
        match gateway
            .storage
            .write(move |store| store.clear_resume_pending(&key, &scope_owned, now))
            .await
        {
            Ok(_) => sendable.push(row.clone()),
            Err(problem) => {
                debug!(
                    target: RUN,
                    "clear_resume_pending failed for {}: {problem}",
                    row.session_key
                );
                if !require_success {
                    sendable.push(row.clone());
                }
            }
        }
    }
    sendable
}

/// Sends each claimed (non-adopted) obligation and arms the redelivery worker for any remaining
/// waiting rows (`_redeliver_claimed_obligations` in Hermes).
pub(super) async fn redeliver_claimed_obligations(
    gateway: &Arc<Gateway>,
    bot: &Arc<Bot>,
    claimed: Vec<ClaimedObligation>,
) -> usize {
    let mut redelivered = 0;
    for row in claimed {
        if row.adopted {
            continue;
        }
        let Some(channel) = bot.channel() else {
            give_back(gateway, &row, "send_path_degraded").await;
            continue;
        };
        let relay = channel.relay();
        let relay = relay.filter(|_| row.platform != Platform::Relay.as_str());
        if let Some(relay) = relay
            && !relay.is_platform_ready(&row.platform)
        {
            give_back(gateway, &row, RELAY_NOT_CONNECTED).await;
            continue;
        }
        let content = if row.needs_marker {
            let marker = row.marker.as_deref().unwrap_or(OBLIGATION_RECOVERED_MARKER);
            format!("{marker}{}", row.content)
        } else {
            row.content.clone()
        };
        let mut wrote_nothing = false;
        let result = if let Some(relay) = relay {
            let routing = row.routing_metadata.as_deref();
            let routing = routing.and_then(|routing| serde_json::from_str(routing).ok());
            let routing = routing_of(&routing.unwrap_or_default());
            if !routing.contains_key("scope_id") && !routing.contains_key("user_id") {
                let why = "relay routing metadata unavailable";
                release_runtime_claim_quiet(gateway, &row.obligation_id, why).await;
                continue;
            }
            let to = Recipient {
                thread_id: row.thread_id.clone().filter(|id| !id.is_empty()),
                ..Recipient::chat(row.chat_id.as_str())
            };
            let written = relay.write_attempts();
            let sent = relay
                .send_for_platform(&row.platform, &to, &content, routing.into(), true)
                .await;
            wrote_nothing = relay.write_attempts() == written;
            sent
        } else {
            let to = recipient_for_obligation(&row);
            channel.send(&to, &content).await
        };
        let now = now_epoch();
        let id = row.obligation_id.clone();
        match result {
            Ok(_) => {
                if record_delivered_with_retry(gateway, &id).await {
                    redelivered += 1;
                    info!(
                        target: RUN,
                        "Redelivered recovered final response to {}:{} (obligation {}, attempt {})",
                        row.platform,
                        row.chat_id,
                        row.obligation_id,
                        row.attempts,
                    );
                }
            }
            // The send cost nothing, so the row keeps all its tries (`relay_refused_before_sending`).
            Err(problem)
                if wrote_nothing && RELAY_LOCAL_REFUSALS.contains(&problem.text.as_str()) =>
            {
                release_runtime_claim_quiet(gateway, &id, &problem.text).await;
            }
            Err(problem) => {
                let err = if problem.text.is_empty() {
                    "send failed".to_owned()
                } else {
                    problem.text.clone()
                };
                if let Err(db_err) = gateway
                    .storage
                    .write(move |store| store.mark_obligation_failed(&id, &err, now))
                    .await
                {
                    debug!(target: RUN, "delivery ledger update failed: {db_err}");
                }
            }
        }
    }
    arm_redelivery_timers(gateway, bot).await;
    redelivered
}

async fn record_delivered_with_retry(gateway: &Gateway, obligation_id: &str) -> bool {
    for attempt in 0..=DELIVERED_SETTLE_DELAYS.len() {
        if let Some(delay) = attempt
            .checked_sub(1)
            .and_then(|idx| DELIVERED_SETTLE_DELAYS.get(idx))
        {
            sleep(*delay).await;
        }
        let id = obligation_id.to_owned();
        let now = now_epoch();
        match gateway
            .storage
            .write(move |store| store.mark_obligation_delivered(&id, now))
            .await
        {
            Ok(()) => return true,
            Err(problem) => debug!(target: RUN, "delivery ledger update failed: {problem}"),
        }
    }
    warn!(
        target: RUN,
        "obligation {obligation_id} was redelivered but could not be recorded; the next boot may send it \
         again with a recovery marker"
    );
    false
}

/// Sends what the last connection could not. A relay does so for each chat app that its connector has confirmed
/// (`replay_on_relay_replacement`).
pub(super) async fn redeliver_after_reconnect(gateway: &Arc<Gateway>, bot: &Arc<Bot>) {
    redeliver_failed(gateway, bot, bot.name(), false).await;
    for app in bot.apps(gateway) {
        redeliver_through_relay(gateway, bot, &app).await;
    }
}

/// Sends the waiting answers of a chat app behind the relay, now that the connector has confirmed the app.
pub(super) async fn redeliver_through_relay(gateway: &Arc<Gateway>, bot: &Arc<Bot>, app: &str) {
    let is_ready = bot.channel().is_some_and(|channel| {
        let relay = channel.relay();
        relay.is_some_and(|relay| relay.is_platform_ready(app))
    });
    if is_ready && bot.apps(gateway).iter().any(|own| own == app) {
        redeliver_failed(gateway, bot, app, true).await;
    }
}

/// Replays this process's due failed obligations (`_redeliver_failed_obligations_for_platform`). `after_handshake` says
/// that the connector of a relay came back, so an answer that waited only for that goes out now.
async fn redeliver_failed(
    gateway: &Arc<Gateway>,
    bot: &Arc<Bot>,
    app: &str,
    after_handshake: bool,
) -> usize {
    let yaml = live_settings().all(gateway.home.path());
    if !ledger_enabled(&yaml) {
        return 0;
    }
    let owner = owner_stamp();
    if owner.started_at.is_none() {
        return 0;
    }
    let wanted = app.to_owned();
    let candidates = match gateway
        .storage
        .read(move |reader| {
            reader.list_runtime_retry_candidates(&wanted, Some(DEFAULT_PROFILE), owner)
        })
        .await
    {
        Ok(rows) => rows,
        Err(problem) => {
            debug!(
                target: RUN,
                "runtime delivery ledger sweep failed after {app} reconnect: {problem}"
            );
            return 0;
        }
    };
    if candidates.is_empty() {
        return 0;
    }
    let now = now_epoch();
    let due: Vec<RetryDue> = candidates
        .into_iter()
        .filter_map(|row| {
            let error = row.last_error.as_deref();
            let not_before = if after_handshake && error == Some(RELAY_NOT_CONNECTED) {
                now
            } else {
                retry_not_before(row.updated_at, error, row.attempts)?
            };
            Some(RetryDue {
                obligation_id: row.obligation_id,
                updated_at: row.updated_at,
                last_error: row.last_error,
                attempts: row.attempts,
                not_before,
            })
        })
        .collect();
    if due.is_empty() {
        return 0;
    }
    let wanted = app.to_owned();
    let claimed = match gateway
        .storage
        .write(move |store| {
            let profile = Some(DEFAULT_PROFILE);
            store.sweep_failed_obligations_for_runtime(&wanted, profile, now, owner, &due)
        })
        .await
    {
        Ok(rows) => rows,
        Err(problem) => {
            debug!(
                target: RUN,
                "runtime delivery ledger sweep failed after {app} reconnect: {problem}"
            );
            return 0;
        }
    };
    if claimed.is_empty() {
        return 0;
    }
    let sendable = clear_resume_pending_for_claimed(gateway, &claimed, true).await;
    let sendable_ids: HashSet<&str> = sendable
        .iter()
        .map(|row| row.obligation_id.as_str())
        .collect();
    for row in &claimed {
        if !sendable_ids.contains(row.obligation_id.as_str()) {
            give_back(gateway, row, "send_path_degraded").await;
        }
    }
    if gateway.drain.is_cancelled() {
        for row in &sendable {
            give_back(gateway, row, "send_path_degraded").await;
        }
        return 0;
    }
    redeliver_claimed_obligations(gateway, bot, sendable).await
}

/// Earliest `not_before` timestamp among this process's waiting failed rows of these chat apps.
pub(super) async fn next_retry_deadline(gateway: &Gateway, apps: &[String]) -> Option<f64> {
    let owner = owner_stamp();
    owner.started_at?;
    let rows = gateway
        .storage
        .read(move |reader| reader.list_owned_failed_obligations(owner))
        .await
        .ok()?;
    let now = now_epoch();
    let mut earliest: Option<f64> = None;
    for row in rows {
        if !apps.contains(&row.platform)
            || row.adapter_profile.as_deref().unwrap_or(DEFAULT_PROFILE) != DEFAULT_PROFILE
            || is_reconnect_only(row.last_error.as_deref())
            || row.attempts >= OBLIGATION_MAX_ATTEMPTS
            || (now - row.created_at) > OBLIGATION_STALE_AFTER_SECONDS
        {
            continue;
        }
        let Some(due) = retry_not_before(row.updated_at, row.last_error.as_deref(), row.attempts)
        else {
            continue;
        };
        earliest = Some(earliest.map_or(due, |prev| prev.min(due)));
    }
    earliest
}

/// Arms the deadline-driven redelivery worker if any obligation awaits retry.
pub(super) async fn arm_redelivery_timers(gateway: &Arc<Gateway>, bot: &Arc<Bot>) {
    if next_retry_deadline(gateway, &bot.apps(gateway))
        .await
        .is_some()
    {
        bot.schedule_redelivery(gateway);
    }
}

/// Shared handle held in `Bot` so wakes arriving while a DB read finishes are never dropped.
pub(super) struct RedeliverySlot {
    pub(super) wake: Arc<tokio::sync::Notify>,
    pub(super) dirty: Arc<AtomicBool>,
}

/// Deadline-driven worker loop owned by `Bot` (`_schedule_flood_redelivery` in Hermes).
pub(super) async fn run_redelivery_worker(
    gateway: Arc<Gateway>,
    bot: Arc<Bot>,
    slot_lock: &Mutex<Option<RedeliverySlot>>,
    wake: Arc<tokio::sync::Notify>,
    dirty: Arc<AtomicBool>,
    cancel: tokio_util::sync::CancellationToken,
) {
    loop {
        if cancel.is_cancelled() || gateway.drain.is_cancelled() {
            let mut slot = slot_lock.lock().unwrap_or_else(PoisonError::into_inner);
            *slot = None;
            return;
        }
        dirty.store(false, Ordering::Release);
        let wake_fut = wake.notified();
        tokio::pin!(wake_fut);
        wake_fut.as_mut().enable();
        let apps = bot.apps(&gateway);
        let Some(deadline) = next_retry_deadline(&gateway, &apps).await else {
            let mut slot = slot_lock.lock().unwrap_or_else(PoisonError::into_inner);
            if dirty.swap(false, Ordering::AcqRel) {
                continue;
            }
            *slot = None;
            return;
        };
        let delay = flood_retry_delay(deadline - now_epoch());
        tokio::select! {
            () = cancel.cancelled() => {
                let mut slot = slot_lock.lock().unwrap_or_else(PoisonError::into_inner);
                *slot = None;
                return;
            }
            () = gateway.drain.cancelled() => {
                let mut slot = slot_lock.lock().unwrap_or_else(PoisonError::into_inner);
                *slot = None;
                return;
            }
            () = &mut wake_fut => continue,
            () = sleep(delay) => {}
        }
        if cancel.is_cancelled() || gateway.drain.is_cancelled() {
            let mut slot = slot_lock.lock().unwrap_or_else(PoisonError::into_inner);
            *slot = None;
            return;
        }
        for app in &apps {
            redeliver_failed(&gateway, &bot, app, false).await;
        }
    }
}

/// Sessions that currently hold an undelivered obligation (`pending_resume_sessions` in Hermes).
pub(super) async fn pending_resume_sessions(
    gateway: &Gateway,
) -> Result<HashSet<String>, StorageError> {
    gateway
        .storage
        .read(ferrmes_storage::Reader::list_pending_obligation_sessions)
        .await
}

/// Gives back an answer that nobody sent. One that the chat app told to wait keeps that reason.
async fn give_back(gateway: &Gateway, row: &ClaimedObligation, error: &str) {
    let own = row.last_error.as_deref();
    let error = own.filter(|own| is_flood_error(Some(own))).unwrap_or(error);
    release_runtime_claim_quiet(gateway, &row.obligation_id, error).await;
}

async fn release_runtime_claim_quiet(gateway: &Gateway, obligation_id: &str, error: &str) {
    let owner = owner_stamp();
    if owner.started_at.is_none() {
        return;
    }
    let id = obligation_id.to_owned();
    let err = error.to_owned();
    let now = now_epoch();
    if let Err(problem) = gateway
        .storage
        .write(move |store| store.release_runtime_obligation_claim(&id, &err, owner, now))
        .await
    {
        debug!(
            target: RUN,
            "failed to release runtime delivery claim {obligation_id}: {problem}"
        );
    }
}

fn recipient_for_obligation(row: &ClaimedObligation) -> Recipient {
    let thread_id = row.thread_id.clone().filter(|id| !id.is_empty());
    let is_dm_topic = row.platform == Platform::Telegram.as_str()
        && !row.chat_id.starts_with('-')
        && thread_id.is_some();
    let telegram = is_dm_topic.then(|| TelegramRoute {
        dm_topic_reply_fallback: true,
        direct_messages_topic_id: thread_id.clone().filter(|id| id != "1"),
        ..TelegramRoute::default()
    });
    Recipient {
        chat_id: row.chat_id.clone(),
        thread_id,
        reply_to: None,
        notify: None,
        telegram,
        ..Recipient::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obligation_id_matches_hermes_sha256_prefix() {
        let id = compute_obligation_id("agent:main:telegram:dm:42", "100", "hello");
        assert_eq!(id.len(), 24);
        assert_eq!(
            id,
            compute_obligation_id("agent:main:telegram:dm:42", "100", "hello")
        );
        assert_ne!(
            id,
            compute_obligation_id("agent:main:telegram:dm:42", "101", "hello")
        );
    }

    #[test]
    fn retry_not_before_follows_hermes_backoff_flood_and_dead_rules() {
        // Flood uses platform wait.
        assert_eq!(
            retry_not_before(1000.0, Some("flood_control:120"), 0),
            Some(1120.0)
        );
        assert_eq!(
            retry_not_before(
                1000.0,
                Some("Flood control exceeded. Retry in 90 seconds"),
                1
            ),
            Some(1090.0)
        );
        // Reconnect-only is due immediately.
        assert_eq!(
            retry_not_before(1000.0, Some("send_path_degraded"), 2),
            Some(1000.0)
        );
        // Whole-chat dead errors are never retried.
        assert_eq!(
            retry_not_before(1000.0, Some("Forbidden: bot was blocked by the user"), 0),
            None
        );
        assert_eq!(
            retry_not_before(1000.0, Some("Bad Request: chat not found"), 0),
            None
        );
        // Sub-chat not_found is NOT whole-chat dead -> retries with backoff.
        assert_eq!(
            retry_not_before(1000.0, Some("Bad Request: message to reply not found"), 0),
            Some(1030.0)
        );
        // Ordinary rejections back off (30s, 120s) and leave the last attempt to boot sweep.
        assert_eq!(
            retry_not_before(1000.0, Some("502 Bad Gateway"), 0),
            Some(1030.0)
        );
        assert_eq!(
            retry_not_before(1000.0, Some("502 Bad Gateway"), 1),
            Some(1120.0)
        );
        assert_eq!(retry_not_before(1000.0, Some("502 Bad Gateway"), 2), None);
    }

    #[test]
    fn skips_ledger_matches_slash_bang_and_ephemeral() {
        assert!(skips_ledger("/status", false));
        assert!(skips_ledger("  !help", false));
        assert!(skips_ledger("hello", true));
        assert!(!skips_ledger("hello", false));
    }

    #[test]
    fn ledger_enabled_reads_config_gate_and_defaults_true() {
        let off = ferrmes_yaml::safe_load("gateway:\n  delivery_ledger: false\n").unwrap();
        let off_str = ferrmes_yaml::safe_load("gateway:\n  delivery_ledger: 'off'\n").unwrap();
        let on = ferrmes_yaml::safe_load("gateway:\n  delivery_ledger: true\n").unwrap();
        assert!(!ledger_enabled(&off));
        assert!(!ledger_enabled(&off_str));
        assert!(ledger_enabled(&on));
        assert!(ledger_enabled(&Yaml::Null));
    }

    #[test]
    fn owner_alive_recognizes_self_and_dead_pid() {
        let self_stamp = owner_stamp();
        assert!(owner_alive(RecordedOwner {
            pid: Some(self_stamp.pid),
            started_at: self_stamp.started_at,
        }));
        assert!(!owner_alive(RecordedOwner {
            pid: None,
            started_at: None,
        }));
        assert!(!owner_alive(RecordedOwner {
            pid: Some(999_999_999),
            started_at: Some(1),
        }));
    }
}
