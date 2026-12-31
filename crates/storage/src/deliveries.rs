//! Durable delivery-obligation ledger in `state.db` (`delivery_obligations`).
//!
//! Ported from `persistence/authority/coordination.py` and `persistence/sqlite/gateway/_delivery_ledger.py`
//! of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
    time::Duration,
};

use regex::Regex;
use rusqlite::{Connection, Transaction};

use crate::{Reader, Store, StoreError};

/// Maximum redelivery attempts before a row is abandoned (`OBLIGATION_MAX_ATTEMPTS`).
pub const OBLIGATION_MAX_ATTEMPTS: i64 = 3;
/// Maximum age in seconds before an undelivered row is abandoned (`OBLIGATION_STALE_AFTER_SECONDS`).
pub const OBLIGATION_STALE_AFTER_SECONDS: f64 = 24.0 * 3600.0;
/// Retention window in seconds for delivered/abandoned rows (`OBLIGATION_RETENTION_SECONDS`).
pub const OBLIGATION_RETENTION_SECONDS: f64 = 7.0 * 24.0 * 3600.0;
/// Maximum rows retained in `delivery_obligations` (`OBLIGATION_MAX_ROWS`).
pub const OBLIGATION_MAX_ROWS: i64 = 500;
/// Lock patience for ledger writes (`LEDGER_PATIENCE_S`).
pub const LEDGER_PATIENCE: Duration = Duration::from_secs(10);

pub const FLOOD_ERROR_PREFIX: &str = "flood_control:";
pub const FLOOD_RETRY_DEFAULT_SECONDS: f64 = 60.0;

pub const OBLIGATION_RECOVERED_MARKER: &str =
    "♻️ Recovered reply — the gateway restarted during delivery, so this may be a duplicate:\n\n";
pub const OBLIGATION_RECONNECTED_MARKER: &str = "♻️ Recovered reply — the messaging platform reconnected after the original delivery failed, so this may be a duplicate:\n\n";
pub const OBLIGATION_FLOOD_MARKER: &str = "♻️ Recovered reply — the messaging platform's rate limit refused the original, so part of it may already have arrived above:\n\n";

const CREATE_DELIVERIES: &str = include_str!("recovery/deliveries.sql");

#[expect(clippy::expect_used, reason = "constant regex pattern")]
static RAW_FLOOD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)flood control exceeded.*?retry in\s+(\d+(?:\.\d+)?)")
        .expect("raw flood regex is valid")
});

/// Process identity of a live gateway owner (`OwnerStamp`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OwnerStamp {
    pub pid: i64,
    pub started_at: Option<i64>,
}

/// Recorded owner stamp read from `delivery_obligations` (`RecordedOwner`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RecordedOwner {
    pub pid: Option<i64>,
    pub started_at: Option<i64>,
}

/// Input for recording a pending delivery obligation.
#[derive(Clone, Copy, Debug)]
pub struct NewObligation<'a> {
    pub obligation_id: &'a str,
    pub session_key: &'a str,
    pub platform: &'a str,
    pub chat_id: &'a str,
    pub thread_id: Option<&'a str>,
    pub content: &'a str,
    pub adapter_profile: Option<&'a str>,
    pub routing_metadata: Option<&'a str>,
    pub owner: OwnerStamp,
    pub now: f64,
}

/// Input for adopting a crash-left persisted reply (`record_crash_left_reply`).
#[derive(Clone, Copy, Debug)]
pub struct CrashLeftReply<'a> {
    pub obligation_id: &'a str,
    pub session_key: &'a str,
    pub platform: &'a str,
    pub chat_id: &'a str,
    pub thread_id: Option<&'a str>,
    pub content: &'a str,
    pub since: f64,
    pub adapter_profile: Option<&'a str>,
    pub now: f64,
}

/// A claimed or adopted obligation returned by a recovery sweep (`ClaimedObligation`).
#[derive(Clone, Debug, PartialEq)]
pub struct ClaimedObligation {
    pub obligation_id: String,
    pub session_key: String,
    pub platform: String,
    pub chat_id: String,
    pub thread_id: Option<String>,
    pub content: String,
    pub profile: String,
    pub attempts: i64,
    pub needs_marker: bool,
    pub marker: Option<String>,
    pub runtime_recovery: bool,
    pub last_error: Option<String>,
    pub adopted: bool,
    pub not_before: Option<f64>,
    pub routing_metadata: Option<String>,
}

/// A failed obligation owned by this process (`FailedObligationRow`).
#[derive(Clone, Debug, PartialEq)]
pub struct FailedObligationRow {
    pub platform: String,
    pub adapter_profile: Option<String>,
    pub updated_at: f64,
    pub last_error: Option<String>,
    pub attempts: i64,
    pub created_at: f64,
}

/// Candidate row read before computing runtime retry deadlines (`RetryCandidate`).
#[derive(Clone, Debug, PartialEq)]
pub struct RetryCandidate {
    pub obligation_id: String,
    pub updated_at: f64,
    pub last_error: Option<String>,
    pub attempts: i64,
}

/// Candidate paired with its caller-computed `not_before` deadline (`RetryDue`).
#[derive(Clone, Debug, PartialEq)]
pub struct RetryDue {
    pub obligation_id: String,
    pub updated_at: f64,
    pub last_error: Option<String>,
    pub attempts: i64,
    pub not_before: f64,
}

/// Extracts wait seconds from raw flood-control text (`_raw_flood_wait`).
fn raw_flood_wait(text: &str) -> Option<f64> {
    let caps = RAW_FLOOD_RE.captures(text)?;
    caps.get(1)?.as_str().parse::<f64>().ok()
}

/// True when `error` is a flood-control refusal (`is_flood_error`).
#[must_use]
pub fn is_flood_error(error: Option<&str>) -> bool {
    let Some(error) = error else {
        return false;
    };
    let text = error.trim().to_lowercase();
    text.starts_with(FLOOD_ERROR_PREFIX) || raw_flood_wait(&text).is_some()
}

/// Wait seconds requested by a flood-control error, or `default` when unreadable (`flood_wait_seconds`).
#[must_use]
pub fn flood_wait_seconds(error: Option<&str>, default: f64) -> f64 {
    let text = error.unwrap_or_default().trim().to_lowercase();
    let parsed = if let Some(rest) = text.strip_prefix(FLOOD_ERROR_PREFIX) {
        rest.trim().parse::<f64>().ok()
    } else {
        raw_flood_wait(&text)
    };
    match parsed {
        Some(wait) if wait.is_finite() && wait > 0.0 => wait,
        _ => default,
    }
}

/// Earliest unix timestamp a flood-refused obligation may be retried (`flood_not_before`).
#[must_use]
pub fn flood_not_before(updated_at: Option<f64>, last_error: Option<&str>) -> f64 {
    updated_at.unwrap_or(0.0) + flood_wait_seconds(last_error, FLOOD_RETRY_DEFAULT_SECONDS)
}

fn normalized_profile(profile: Option<&str>) -> &str {
    match profile.map(str::trim) {
        None | Some("" | "default") => "default",
        Some(other) => other,
    }
}

fn truncate_error(error: &str) -> Option<String> {
    if error.is_empty() {
        return None;
    }
    Some(error.chars().take(500).collect())
}

fn ensure_table(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch(CREATE_DELIVERIES)?;
    let mut stmt = tx.prepare_cached("PRAGMA table_info(delivery_obligations)")?;
    let columns: HashSet<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<rusqlite::Result<_>>()?;
    if !columns.contains("adapter_profile") {
        tx.execute_batch("ALTER TABLE delivery_obligations ADD COLUMN adapter_profile TEXT")?;
    }
    if !columns.contains("routing_metadata") {
        tx.execute_batch("ALTER TABLE delivery_obligations ADD COLUMN routing_metadata TEXT")?;
    }
    Ok(())
}

fn table_exists(conn: &Connection) -> rusqlite::Result<bool> {
    conn.prepare_cached(
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'delivery_obligations'",
    )?
    .exists([])
}

fn prune_unlocked(tx: &Transaction<'_>, now: f64) -> rusqlite::Result<()> {
    tx.prepare_cached(
        "DELETE FROM delivery_obligations
         WHERE state IN ('delivered', 'abandoned') AND updated_at < ?",
    )?
    .execute([now - OBLIGATION_RETENTION_SECONDS])?;
    let total: i64 = tx
        .prepare_cached("SELECT COUNT(*) FROM delivery_obligations")?
        .query_row([], |row| row.get(0))?;
    if total > OBLIGATION_MAX_ROWS {
        tx.prepare_cached(
            "DELETE FROM delivery_obligations WHERE obligation_id IN (
                 SELECT obligation_id FROM delivery_obligations
                 ORDER BY CASE state
                            WHEN 'delivered' THEN 0
                            WHEN 'abandoned' THEN 1
                            ELSE 2
                          END, updated_at ASC
                 LIMIT ?)",
        )?
        .execute([total - OBLIGATION_MAX_ROWS])?;
    }
    Ok(())
}

impl Store {
    /// Records a final reply as pending in `delivery_obligations` and prunes settled/excess rows.
    ///
    /// # Errors
    ///
    /// If the database cannot be written.
    pub fn record_delivery_obligation(
        &mut self,
        item: &NewObligation<'_>,
    ) -> Result<(), StoreError> {
        let profile = normalized_profile(item.adapter_profile);
        let thread = item.thread_id.filter(|id| !id.is_empty());
        self.write_for(LEDGER_PATIENCE, |tx| {
            ensure_table(tx)?;
            tx.prepare_cached(
                "INSERT OR REPLACE INTO delivery_obligations
                 (obligation_id, session_key, platform, chat_id, thread_id,
                  content, state, attempts, created_at, updated_at,
                  owner_pid, owner_started_at, adapter_profile, routing_metadata)
                 VALUES (?, ?, ?, ?, ?, ?, 'pending', 0, ?, ?, ?, ?, ?, ?)",
            )?
            .execute((
                item.obligation_id,
                item.session_key,
                item.platform,
                item.chat_id,
                thread,
                item.content,
                item.now,
                item.now,
                item.owner.pid,
                item.owner.started_at,
                profile,
                item.routing_metadata,
            ))?;
            prune_unlocked(tx, item.now)?;
            Ok(())
        })
    }

    /// Adopts a reply that a crashed process persisted to the transcript but never ledgered.
    ///
    /// Inserted unowned and `'attempting'` unless the same `(session_key, content)` was already
    /// ledgered at or after `item.since`. Returns whether a row was inserted.
    ///
    /// # Errors
    ///
    /// If the database cannot be written.
    pub fn record_crash_left_reply(
        &mut self,
        item: &CrashLeftReply<'_>,
    ) -> Result<bool, StoreError> {
        let profile = normalized_profile(item.adapter_profile);
        let thread = item.thread_id.filter(|id| !id.is_empty());
        self.write_for(LEDGER_PATIENCE, |tx| {
            ensure_table(tx)?;
            let inserted = tx
                .prepare_cached(
                    "INSERT OR IGNORE INTO delivery_obligations
                     (obligation_id, session_key, platform, chat_id, thread_id,
                      content, state, attempts, created_at, updated_at,
                      owner_pid, owner_started_at, adapter_profile)
                     SELECT ?, ?, ?, ?, ?, ?, 'attempting', 0, ?, ?, NULL, NULL, ?
                     WHERE NOT EXISTS (SELECT 1 FROM delivery_obligations
                                       WHERE session_key = ? AND content = ? AND created_at >= ?)",
                )?
                .execute((
                    item.obligation_id,
                    item.session_key,
                    item.platform,
                    item.chat_id,
                    thread,
                    item.content,
                    item.now,
                    item.now,
                    profile,
                    item.session_key,
                    item.content,
                    item.since,
                ))?;
            Ok(inserted > 0)
        })
    }

    fn update_obligation_state(
        &mut self,
        obligation_id: &str,
        state: &str,
        error: &str,
        now: f64,
    ) -> Result<(), StoreError> {
        let truncated = truncate_error(error);
        self.write_for(LEDGER_PATIENCE, |tx| {
            ensure_table(tx)?;
            tx.prepare_cached(
                "UPDATE delivery_obligations
                 SET state = ?, updated_at = ?, last_error = ?
                 WHERE obligation_id = ?",
            )?
            .execute((state, now, truncated.as_deref(), obligation_id))?;
            Ok(())
        })
    }

    /// Marks an obligation as `'attempting'` right before sending.
    ///
    /// # Errors
    ///
    /// If the database cannot be written.
    pub fn mark_obligation_attempting(
        &mut self,
        obligation_id: &str,
        now: f64,
    ) -> Result<(), StoreError> {
        self.update_obligation_state(obligation_id, "attempting", "", now)
    }

    /// Marks an obligation as `'delivered'` after a confirmed send.
    ///
    /// # Errors
    ///
    /// If the database cannot be written.
    pub fn mark_obligation_delivered(
        &mut self,
        obligation_id: &str,
        now: f64,
    ) -> Result<(), StoreError> {
        self.update_obligation_state(obligation_id, "delivered", "", now)
    }

    /// Marks an obligation as `'failed'` with the first 500 characters of `error`.
    ///
    /// # Errors
    ///
    /// If the database cannot be written.
    pub fn mark_obligation_failed(
        &mut self,
        obligation_id: &str,
        error: &str,
        now: f64,
    ) -> Result<(), StoreError> {
        self.update_obligation_state(obligation_id, "failed", error, now)
    }

    /// Refunds an unsent runtime claim back to `'failed'` without spending an attempt.
    ///
    /// Fails closed when `owner.started_at` is `None` or the row no longer belongs to `owner`
    /// in `'attempting'` state.
    ///
    /// # Errors
    ///
    /// If the database cannot be written.
    pub fn release_runtime_obligation_claim(
        &mut self,
        obligation_id: &str,
        error: &str,
        owner: OwnerStamp,
        now: f64,
    ) -> Result<bool, StoreError> {
        let Some(started) = owner.started_at else {
            return Ok(false);
        };
        let truncated = truncate_error(error);
        self.write_for(LEDGER_PATIENCE, |tx| {
            ensure_table(tx)?;
            let changed = tx
                .prepare_cached(
                    "UPDATE delivery_obligations
                     SET state = 'failed',
                         attempts = CASE WHEN attempts > 0 THEN attempts - 1 ELSE 0 END,
                         updated_at = ?,
                         last_error = ?
                     WHERE obligation_id = ? AND state = 'attempting'
                       AND owner_pid IS ? AND owner_started_at IS ?",
                )?
                .execute((now, truncated.as_deref(), obligation_id, owner.pid, started))?;
            Ok(changed > 0)
        })
    }

    /// Claims undelivered rows owned by dead processes (`sweep_recoverable_obligations`).
    ///
    /// Exhausted or stale dead-owner rows are marked `'abandoned'`. Flood-refused rows still
    /// inside their retry window are adopted (owner re-stamped, 0 attempts spent).
    ///
    /// # Errors
    ///
    /// If the database cannot be written.
    pub fn sweep_recoverable_obligations(
        &mut self,
        now: f64,
        owner: OwnerStamp,
        dead_owners: &HashSet<RecordedOwner>,
        deliverable_platforms: Option<&HashSet<String>>,
        deliverable_targets: Option<&HashSet<(String, Option<String>)>>,
    ) -> Result<Vec<ClaimedObligation>, StoreError> {
        self.write_for(LEDGER_PATIENCE, |tx| {
            ensure_table(tx)?;
            let rows = load_sweep_rows(tx)?;
            let mut claimed = Vec::new();
            for row in rows {
                let recorded = RecordedOwner {
                    pid: row.owner_pid,
                    started_at: row.owner_started_at,
                };
                if !dead_owners.contains(&recorded) {
                    continue;
                }
                if row.attempts >= OBLIGATION_MAX_ATTEMPTS
                    || (now - row.created_at) > OBLIGATION_STALE_AFTER_SECONDS
                {
                    tx.prepare_cached(
                        "UPDATE delivery_obligations
                         SET state = 'abandoned', updated_at = ?
                         WHERE obligation_id = ?",
                    )?
                    .execute((now, &row.obligation_id))?;
                    continue;
                }
                if deliverable_platforms.is_some_and(|set| !set.contains(&row.platform))
                    || deliverable_targets.is_some_and(|set| {
                        !set.contains(&(row.platform.clone(), row.adapter_profile.clone()))
                    })
                {
                    continue;
                }
                if let Some(item) = claim_boot_row(tx, row, now, owner)? {
                    claimed.push(item);
                }
            }
            Ok(claimed)
        })
    }

    /// Claims this process's due `'failed'` rows for one platform and profile
    /// (`sweep_failed_obligations_for_runtime`).
    ///
    /// # Errors
    ///
    /// If the database cannot be written.
    pub fn sweep_failed_obligations_for_runtime(
        &mut self,
        platform: &str,
        profile: Option<&str>,
        now: f64,
        owner: OwnerStamp,
        due: &[RetryDue],
    ) -> Result<Vec<ClaimedObligation>, StoreError> {
        let Some(started) = owner.started_at else {
            return Ok(Vec::new());
        };
        let expected_profile = normalized_profile(profile);
        self.write_for(LEDGER_PATIENCE, |tx| {
            ensure_table(tx)?;
            let current = load_runtime_sweep_rows(tx, platform)?;
            let mut claimed = Vec::new();
            for item in due {
                let Some(row) = current.get(&item.obligation_id) else {
                    continue;
                };
                if let Some(entry) =
                    claim_runtime_row(tx, row, item, expected_profile, now, owner.pid, started)?
                {
                    claimed.push(entry);
                }
            }
            Ok(claimed)
        })
    }
}

fn load_sweep_rows(tx: &Transaction<'_>) -> rusqlite::Result<Vec<SweepRow>> {
    let mut stmt = tx.prepare_cached(
        "SELECT obligation_id, session_key, platform, chat_id, thread_id,
                content, state, attempts, created_at,
                owner_pid, owner_started_at, adapter_profile, last_error,
                updated_at, routing_metadata
         FROM delivery_obligations
         WHERE state IN ('pending', 'attempting', 'failed')",
    )?;
    let mapped = stmt.query_map([], |row| {
        Ok(SweepRow {
            obligation_id: row.get(0)?,
            session_key: row.get(1)?,
            platform: row.get(2)?,
            chat_id: row.get(3)?,
            thread_id: row.get(4)?,
            content: row.get(5)?,
            state: row.get(6)?,
            attempts: row.get(7)?,
            created_at: row.get(8)?,
            owner_pid: row.get(9)?,
            owner_started_at: row.get(10)?,
            adapter_profile: row.get(11)?,
            last_error: row.get(12)?,
            updated_at: row.get(13)?,
            routing_metadata: row.get(14)?,
        })
    })?;
    mapped.collect()
}

fn claim_boot_row(
    tx: &Transaction<'_>,
    row: SweepRow,
    now: f64,
    owner: OwnerStamp,
) -> rusqlite::Result<Option<ClaimedObligation>> {
    let flood_row = row.state == "failed" && is_flood_error(row.last_error.as_deref());
    let flood_deadline = flood_not_before(Some(row.updated_at), row.last_error.as_deref());
    if flood_row && now < flood_deadline {
        let changed = tx
            .prepare_cached(
                "UPDATE delivery_obligations
                 SET owner_pid = ?, owner_started_at = ?,
                     adapter_profile = COALESCE(adapter_profile, 'default')
                 WHERE obligation_id = ?
                   AND owner_pid IS ? AND owner_started_at IS ?",
            )?
            .execute((
                owner.pid,
                owner.started_at,
                &row.obligation_id,
                row.owner_pid,
                row.owner_started_at,
            ))?;
        return Ok((changed > 0).then(|| ClaimedObligation {
            obligation_id: row.obligation_id,
            session_key: row.session_key,
            platform: row.platform,
            chat_id: row.chat_id,
            thread_id: row.thread_id,
            content: row.content,
            profile: row.adapter_profile.unwrap_or_else(|| "default".to_owned()),
            attempts: row.attempts,
            needs_marker: false,
            marker: None,
            runtime_recovery: false,
            last_error: None,
            adopted: true,
            not_before: Some(flood_deadline),
            routing_metadata: None,
        }));
    }
    let clear_error = i64::from(flood_row);
    let changed = tx
        .prepare_cached(
            "UPDATE delivery_obligations
             SET owner_pid = ?, owner_started_at = ?, attempts = attempts + 1,
                 updated_at = ?,
                 adapter_profile = COALESCE(adapter_profile, 'default'),
                 state = 'attempting',
                 last_error = CASE WHEN ? THEN NULL ELSE last_error END
             WHERE obligation_id = ?
               AND owner_pid IS ? AND owner_started_at IS ?",
        )?
        .execute((
            owner.pid,
            owner.started_at,
            now,
            clear_error,
            &row.obligation_id,
            row.owner_pid,
            row.owner_started_at,
        ))?;
    if changed == 0 {
        return Ok(None);
    }
    let needs_marker = row.state != "pending" || row.attempts > 0;
    let marker = (needs_marker && flood_row).then(|| OBLIGATION_FLOOD_MARKER.to_owned());
    Ok(Some(ClaimedObligation {
        obligation_id: row.obligation_id,
        session_key: row.session_key,
        platform: row.platform,
        chat_id: row.chat_id,
        thread_id: row.thread_id,
        content: row.content,
        profile: row.adapter_profile.unwrap_or_else(|| "default".to_owned()),
        attempts: row.attempts + 1,
        needs_marker,
        marker,
        runtime_recovery: false,
        last_error: row.last_error.filter(|err| !err.is_empty()),
        adopted: false,
        not_before: None,
        routing_metadata: row.routing_metadata,
    }))
}

fn load_runtime_sweep_rows(
    tx: &Transaction<'_>,
    platform: &str,
) -> rusqlite::Result<HashMap<String, RuntimeSweepRow>> {
    let mut stmt = tx.prepare_cached(
        "SELECT obligation_id, session_key, platform, chat_id, thread_id,
                content, attempts, created_at, owner_pid,
                owner_started_at, last_error, adapter_profile, updated_at,
                routing_metadata
         FROM delivery_obligations
         WHERE state = 'failed' AND platform = ?",
    )?;
    let mapped = stmt.query_map([platform], |row| {
        let obligation_id: String = row.get(0)?;
        Ok((
            obligation_id.clone(),
            RuntimeSweepRow {
                obligation_id,
                session_key: row.get(1)?,
                platform: row.get(2)?,
                chat_id: row.get(3)?,
                thread_id: row.get(4)?,
                content: row.get(5)?,
                attempts: row.get(6)?,
                created_at: row.get(7)?,
                owner_pid: row.get(8)?,
                owner_started_at: row.get(9)?,
                last_error: row.get(10)?,
                adapter_profile: row.get(11)?,
                updated_at: row.get(12)?,
                routing_metadata: row.get(13)?,
            },
        ))
    })?;
    mapped.collect()
}

fn claim_runtime_row(
    tx: &Transaction<'_>,
    row: &RuntimeSweepRow,
    item: &RetryDue,
    expected_profile: &str,
    now: f64,
    owner_pid: i64,
    started: i64,
) -> rusqlite::Result<Option<ClaimedObligation>> {
    if row.adapter_profile.as_deref() != Some(expected_profile)
        || row.owner_pid != Some(owner_pid)
        || row.owner_started_at != Some(started)
        || row.updated_at.to_bits() != item.updated_at.to_bits()
        || row.last_error != item.last_error
        || row.attempts != item.attempts
    {
        return Ok(None);
    }
    if row.attempts >= OBLIGATION_MAX_ATTEMPTS
        || (now - row.created_at) > OBLIGATION_STALE_AFTER_SECONDS
    {
        tx.prepare_cached(
            "UPDATE delivery_obligations
             SET state = 'abandoned', updated_at = ?
             WHERE obligation_id = ? AND state = 'failed'
               AND owner_pid IS ? AND owner_started_at IS ?",
        )?
        .execute((now, &row.obligation_id, owner_pid, started))?;
        return Ok(None);
    }
    if now < item.not_before {
        return Ok(None);
    }
    let changed = tx
        .prepare_cached(
            "UPDATE delivery_obligations
             SET state = 'attempting', attempts = attempts + 1,
                 updated_at = ?, last_error = NULL
             WHERE obligation_id = ? AND state = 'failed'
               AND owner_pid IS ? AND owner_started_at IS ?",
        )?
        .execute((now, &row.obligation_id, owner_pid, started))?;
    if changed == 0 {
        return Ok(None);
    }
    let flood = is_flood_error(row.last_error.as_deref());
    let marker = if flood {
        OBLIGATION_FLOOD_MARKER
    } else {
        OBLIGATION_RECONNECTED_MARKER
    };
    Ok(Some(ClaimedObligation {
        obligation_id: row.obligation_id.clone(),
        session_key: row.session_key.clone(),
        platform: row.platform.clone(),
        chat_id: row.chat_id.clone(),
        thread_id: row.thread_id.clone(),
        content: row.content.clone(),
        profile: expected_profile.to_owned(),
        attempts: row.attempts + 1,
        needs_marker: true,
        marker: Some(marker.to_owned()),
        runtime_recovery: true,
        last_error: row.last_error.clone().filter(|err| !err.is_empty()),
        adopted: false,
        not_before: None,
        routing_metadata: row.routing_metadata.clone(),
    }))
}

impl Reader {
    /// Distinct `(owner_pid, owner_started_at)` pairs across pending, attempting and failed rows.
    ///
    /// # Errors
    ///
    /// If the database cannot be read.
    pub fn list_obligation_owners(&self) -> Result<HashSet<RecordedOwner>, StoreError> {
        self.read(|conn| {
            if !table_exists(conn)? {
                return Ok(HashSet::new());
            }
            let mut stmt = conn.prepare_cached(
                "SELECT DISTINCT owner_pid, owner_started_at
                 FROM delivery_obligations
                 WHERE state IN ('pending', 'attempting', 'failed')",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(RecordedOwner {
                    pid: row.get(0)?,
                    started_at: row.get(1)?,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// All `'failed'` rows owned by this exact process instance (`list_owned_failed_obligations`).
    ///
    /// # Errors
    ///
    /// If the database cannot be read.
    pub fn list_owned_failed_obligations(
        &self,
        owner: OwnerStamp,
    ) -> Result<Vec<FailedObligationRow>, StoreError> {
        let Some(started) = owner.started_at else {
            return Ok(Vec::new());
        };
        self.read(|conn| {
            if !table_exists(conn)? {
                return Ok(Vec::new());
            }
            let mut stmt = conn.prepare_cached(
                "SELECT platform, adapter_profile, updated_at, last_error, attempts, created_at
                 FROM delivery_obligations
                 WHERE state = 'failed' AND owner_pid IS ? AND owner_started_at IS ?",
            )?;
            let rows = stmt.query_map((owner.pid, started), |row| {
                Ok(FailedObligationRow {
                    platform: row.get(0)?,
                    adapter_profile: row.get(1)?,
                    updated_at: row.get(2)?,
                    last_error: row.get(3)?,
                    attempts: row.get(4)?,
                    created_at: row.get(5)?,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// Candidate `'failed'` rows for one platform and profile owned by this exact process instance.
    ///
    /// # Errors
    ///
    /// If the database cannot be read.
    pub fn list_runtime_retry_candidates(
        &self,
        platform: &str,
        profile: Option<&str>,
        owner: OwnerStamp,
    ) -> Result<Vec<RetryCandidate>, StoreError> {
        let Some(started) = owner.started_at else {
            return Ok(Vec::new());
        };
        let expected_profile = normalized_profile(profile);
        self.read(|conn| {
            if !table_exists(conn)? {
                return Ok(Vec::new());
            }
            let mut stmt = conn.prepare_cached(
                "SELECT obligation_id, attempts, owner_pid, owner_started_at,
                        last_error, adapter_profile, updated_at
                 FROM delivery_obligations
                 WHERE state = 'failed' AND platform = ?",
            )?;
            let rows = stmt.query_map([platform], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                    row.get::<_, Option<i64>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, f64>(6)?,
                ))
            })?;
            let mut out = Vec::new();
            for row in rows {
                let (
                    oid,
                    attempts,
                    owner_pid,
                    owner_started_at,
                    last_error,
                    adapter_profile,
                    updated_at,
                ) = row?;
                if adapter_profile.as_deref() == Some(expected_profile)
                    && owner_pid == Some(owner.pid)
                    && owner_started_at == Some(started)
                {
                    out.push(RetryCandidate {
                        obligation_id: oid,
                        updated_at,
                        last_error,
                        attempts,
                    });
                }
            }
            Ok(out)
        })
    }

    /// Sessions that currently have an undelivered obligation (`list_pending_obligation_sessions`).
    ///
    /// Non-creating probe: returns an empty set when the table does not exist.
    ///
    /// # Errors
    ///
    /// If the database cannot be read.
    pub fn list_pending_obligation_sessions(&self) -> Result<HashSet<String>, StoreError> {
        self.read(|conn| {
            if !table_exists(conn)? {
                return Ok(HashSet::new());
            }
            let mut stmt = conn.prepare_cached(
                "SELECT DISTINCT session_key FROM delivery_obligations
                 WHERE state IN ('pending', 'attempting', 'failed')",
            )?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }
}

struct SweepRow {
    obligation_id: String,
    session_key: String,
    platform: String,
    chat_id: String,
    thread_id: Option<String>,
    content: String,
    state: String,
    attempts: i64,
    created_at: f64,
    owner_pid: Option<i64>,
    owner_started_at: Option<i64>,
    adapter_profile: Option<String>,
    last_error: Option<String>,
    updated_at: f64,
    routing_metadata: Option<String>,
}

struct RuntimeSweepRow {
    obligation_id: String,
    session_key: String,
    platform: String,
    chat_id: String,
    thread_id: Option<String>,
    content: String,
    attempts: i64,
    created_at: f64,
    owner_pid: Option<i64>,
    owner_started_at: Option<i64>,
    last_error: Option<String>,
    adapter_profile: Option<String>,
    updated_at: f64,
    routing_metadata: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StoreOptions;

    const NOW: f64 = 1_800_000_000.0;
    const OLD: OwnerStamp = OwnerStamp {
        pid: 11,
        started_at: Some(111),
    };
    const ME: OwnerStamp = OwnerStamp {
        pid: 22,
        started_at: Some(222),
    };

    fn dead_set() -> HashSet<RecordedOwner> {
        HashSet::from([
            RecordedOwner {
                pid: Some(11),
                started_at: Some(111),
            },
            RecordedOwner {
                pid: None,
                started_at: None,
            },
        ])
    }

    fn open_store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("state.db"), StoreOptions::default()).unwrap();
        (dir, store)
    }

    fn record(
        store: &mut Store,
        oid: &str,
        owner: OwnerStamp,
        platform: &str,
        profile: Option<&str>,
        content: &str,
        now: f64,
    ) {
        let key = format!("sk-{oid}");
        store
            .record_delivery_obligation(&NewObligation {
                obligation_id: oid,
                session_key: &key,
                platform,
                chat_id: "42",
                thread_id: None,
                content,
                adapter_profile: profile,
                routing_metadata: None,
                owner,
                now,
            })
            .unwrap();
    }

    /// Contract cases from `tests/contracts/authority/test_delivery_ledger_contract.py`:
    /// `test_flood_policy_helpers`.
    #[test]
    fn flood_policy_helpers_match_hermes() {
        assert!(is_flood_error(Some("flood_control:12")));
        assert!(is_flood_error(Some(
            "Flood control exceeded. Retry in 7 seconds"
        )));
        assert!(!is_flood_error(Some("send_path_degraded")));
        assert!(!is_flood_error(None));
        assert_eq!(
            flood_not_before(Some(100.0), Some("flood_control:12")),
            112.0
        );
        assert_eq!(
            flood_not_before(Some(100.0), Some("flood control exceeded, retry in 3.5")),
            103.5
        );
        assert_eq!(flood_not_before(None, Some("flood_control:junk")), 60.0);
    }

    /// Contract case: `test_owners_and_failed_rows_are_read_by_exact_stamp` (OUT-002).
    #[test]
    fn owners_and_failed_rows_are_read_by_exact_stamp() {
        let (_dir, mut store) = open_store();
        record(&mut store, "o-pending", OLD, "telegram", None, "reply", NOW);
        record(
            &mut store,
            "o-mine",
            ME,
            "telegram",
            Some(" bot "),
            "reply",
            NOW,
        );
        let long_err = "x".repeat(600);
        store
            .mark_obligation_failed("o-mine", &long_err, NOW)
            .unwrap();
        record(
            &mut store,
            "o-done",
            OwnerStamp {
                pid: 33,
                started_at: None,
            },
            "telegram",
            None,
            "reply",
            NOW,
        );
        store.mark_obligation_delivered("o-done", NOW).unwrap();

        let reader = store.reader().unwrap();
        assert_eq!(
            reader.list_obligation_owners().unwrap(),
            HashSet::from([
                RecordedOwner {
                    pid: Some(11),
                    started_at: Some(111)
                },
                RecordedOwner {
                    pid: Some(22),
                    started_at: Some(222)
                },
            ])
        );
        assert_eq!(
            reader.list_pending_obligation_sessions().unwrap(),
            HashSet::from(["sk-o-pending".to_owned(), "sk-o-mine".to_owned()])
        );
        assert_eq!(
            reader.list_owned_failed_obligations(ME).unwrap(),
            vec![FailedObligationRow {
                platform: "telegram".to_owned(),
                adapter_profile: Some("bot".to_owned()),
                updated_at: NOW,
                last_error: Some("x".repeat(500)),
                attempts: 0,
                created_at: NOW,
            }]
        );
        let no_start = OwnerStamp {
            pid: 22,
            started_at: None,
        };
        assert_eq!(reader.list_owned_failed_obligations(no_start).unwrap(), []);
        assert_eq!(
            reader
                .list_runtime_retry_candidates("telegram", Some("bot"), ME)
                .unwrap(),
            vec![RetryCandidate {
                obligation_id: "o-mine".to_owned(),
                updated_at: NOW,
                last_error: Some("x".repeat(500)),
                attempts: 0,
            }]
        );
        assert_eq!(
            reader
                .list_runtime_retry_candidates("telegram", None, ME)
                .unwrap(),
            []
        );
        assert_eq!(
            reader
                .list_runtime_retry_candidates("telegram", Some("bot"), no_start)
                .unwrap(),
            []
        );
    }

    /// Contract case: `test_crash_left_reply_is_unowned_attempting_and_idempotent` (OUT-002).
    #[test]
    fn crash_left_reply_is_unowned_attempting_and_idempotent() {
        let (_dir, mut store) = open_store();
        record(
            &mut store,
            "o-ledgered",
            OLD,
            "telegram",
            None,
            "hello",
            NOW,
        );
        assert!(
            !store
                .record_crash_left_reply(&CrashLeftReply {
                    obligation_id: "o-crash-1",
                    session_key: "sk-o-ledgered",
                    platform: "telegram",
                    chat_id: "42",
                    thread_id: None,
                    content: "hello",
                    since: NOW - 1.0,
                    adapter_profile: None,
                    now: NOW,
                })
                .unwrap()
        );
        assert!(
            store
                .record_crash_left_reply(&CrashLeftReply {
                    obligation_id: "o-crash-2",
                    session_key: "sk-new",
                    platform: "telegram",
                    chat_id: "42",
                    thread_id: Some("7"),
                    content: "hello",
                    since: NOW - 1.0,
                    adapter_profile: None,
                    now: NOW,
                })
                .unwrap()
        );
        assert!(
            !store
                .record_crash_left_reply(&CrashLeftReply {
                    obligation_id: "o-crash-2",
                    session_key: "sk-new",
                    platform: "telegram",
                    chat_id: "42",
                    thread_id: Some("7"),
                    content: "other",
                    since: NOW + 1.0,
                    adapter_profile: None,
                    now: NOW,
                })
                .unwrap()
        );
        let reader = store.reader().unwrap();
        assert_eq!(
            reader.list_obligation_owners().unwrap(),
            HashSet::from([
                RecordedOwner {
                    pid: Some(11),
                    started_at: Some(111)
                },
                RecordedOwner {
                    pid: None,
                    started_at: None
                },
            ])
        );
        let unowned = HashSet::from([RecordedOwner {
            pid: None,
            started_at: None,
        }]);
        let claimed = store
            .sweep_recoverable_obligations(NOW, ME, &unowned, None, None)
            .unwrap();
        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].obligation_id, "o-crash-2");
        assert_eq!(claimed[0].thread_id.as_deref(), Some("7"));
        assert_eq!(claimed[0].content, "hello");
        assert!(claimed[0].needs_marker);
    }

    /// Contract case: `test_release_runtime_claim_refunds_only_this_owners_attempting_row` (OUT-003).
    #[test]
    fn release_runtime_claim_refunds_only_this_owners_attempting_row() {
        let (_dir, mut store) = open_store();
        record(&mut store, "o-run", ME, "telegram", None, "reply", NOW);
        store.mark_obligation_attempting("o-run", NOW).unwrap();
        assert!(
            !store
                .release_runtime_obligation_claim(
                    "o-run",
                    "adapter gone",
                    OwnerStamp {
                        pid: 22,
                        started_at: None
                    },
                    NOW
                )
                .unwrap()
        );
        assert!(
            !store
                .release_runtime_obligation_claim("o-run", "adapter gone", OLD, NOW)
                .unwrap()
        );
        assert!(
            store
                .release_runtime_obligation_claim("o-run", "adapter gone", ME, NOW)
                .unwrap()
        );
        let reader = store.reader().unwrap();
        assert_eq!(
            reader.list_owned_failed_obligations(ME).unwrap()[0]
                .last_error
                .as_deref(),
            Some("adapter gone")
        );
        assert!(
            !store
                .release_runtime_obligation_claim("o-run", "", ME, NOW)
                .unwrap()
        );
    }

    /// Contract case: `test_recoverable_sweep_claims_dead_owners_rows` (OUT-002).
    #[test]
    fn recoverable_sweep_claims_dead_owners_rows() {
        let (_dir, mut store) = open_store();
        record(&mut store, "o-plain", OLD, "telegram", None, "reply", NOW);
        record(&mut store, "o-failed", OLD, "telegram", None, "reply", NOW);
        store
            .mark_obligation_failed("o-failed", "boom", NOW)
            .unwrap();
        record(&mut store, "o-live", ME, "telegram", None, "reply", NOW);

        let claimed: HashMap<_, _> = store
            .sweep_recoverable_obligations(NOW, ME, &dead_set(), None, None)
            .unwrap()
            .into_iter()
            .map(|c| (c.obligation_id.clone(), c))
            .collect();
        assert_eq!(claimed.len(), 2);
        let plain = &claimed["o-plain"];
        assert!(!plain.needs_marker);
        assert_eq!(plain.attempts, 1);
        assert_eq!(plain.profile, "default");
        let failed = &claimed["o-failed"];
        assert!(failed.needs_marker);
        assert_eq!(failed.marker, None);
        assert_eq!(failed.attempts, 1);
        assert_eq!(failed.last_error.as_deref(), Some("boom"));
        assert_eq!(
            store
                .sweep_recoverable_obligations(
                    NOW,
                    OLD,
                    &HashSet::from([RecordedOwner {
                        pid: Some(11),
                        started_at: Some(111)
                    }]),
                    None,
                    None
                )
                .unwrap(),
            []
        );
    }

    /// Contract cases: `test_recoverable_sweep_abandons_exhausted_and_filters_targets`
    /// and `test_recoverable_sweep_abandons_spent_budgets` (OUT-004).
    #[test]
    fn recoverable_sweep_abandons_exhausted_stale_and_filters_targets() {
        let (_dir, mut store) = open_store();
        record(&mut store, "o-stale", OLD, "telegram", None, "reply", NOW);
        let later = NOW + 24.0 * 3600.0 + 1.0;
        record(&mut store, "o-slack", OLD, "slack", None, "reply", later);
        record(
            &mut store,
            "o-bot",
            OLD,
            "telegram",
            Some("bot"),
            "reply",
            later,
        );
        let platforms = HashSet::from(["telegram".to_owned()]);
        let targets = HashSet::from([("telegram".to_owned(), Some("default".to_owned()))]);
        assert_eq!(
            store
                .sweep_recoverable_obligations(
                    later,
                    ME,
                    &dead_set(),
                    Some(&platforms),
                    Some(&targets)
                )
                .unwrap(),
            []
        );
        let mut claimed: Vec<_> = store
            .sweep_recoverable_obligations(later, ME, &dead_set(), None, None)
            .unwrap()
            .into_iter()
            .map(|c| c.obligation_id)
            .collect();
        claimed.sort();
        assert_eq!(claimed, ["o-bot", "o-slack"]);

        // Spent budget abandons on the 4th sweep.
        record(&mut store, "o-spent", OLD, "telegram", None, "reply", later);
        let old_dead = HashSet::from([RecordedOwner {
            pid: Some(11),
            started_at: Some(111),
        }]);
        for _ in 0..3 {
            store
                .mark_obligation_failed("o-spent", "boom", later)
                .unwrap();
            let got = store
                .sweep_recoverable_obligations(later, OLD, &old_dead, None, None)
                .unwrap();
            assert_eq!(got.len(), 1);
        }
        store
            .mark_obligation_failed("o-spent", "boom", later)
            .unwrap();
        assert_eq!(
            store
                .sweep_recoverable_obligations(later, ME, &old_dead, None, None)
                .unwrap(),
            []
        );
    }

    /// Contract case: `test_recoverable_sweep_adopts_a_flood_row_inside_its_wait`
    /// and `test_runtime_sweep_claims_due_unchanged_rows_of_this_owner` (OUT-002).
    #[test]
    fn recoverable_adopts_flood_and_runtime_claims_due_unchanged_rows() {
        let (_dir, mut store) = open_store();
        record(&mut store, "o-flood", OLD, "telegram", None, "reply", NOW);
        store
            .mark_obligation_failed("o-flood", "flood_control:30", NOW)
            .unwrap();
        let adopted = store
            .sweep_recoverable_obligations(NOW, ME, &dead_set(), None, None)
            .unwrap();
        assert_eq!(adopted.len(), 1);
        assert!(adopted[0].adopted);
        assert_eq!(adopted[0].not_before, Some(NOW + 30.0));
        assert_eq!(adopted[0].attempts, 0);
        assert!(!adopted[0].needs_marker);

        let me_dead = HashSet::from([RecordedOwner {
            pid: Some(22),
            started_at: Some(222),
        }]);
        let claimed = store
            .sweep_recoverable_obligations(NOW + 31.0, OLD, &me_dead, None, None)
            .unwrap();
        assert_eq!(claimed.len(), 1);
        assert!(!claimed[0].adopted);
        assert_eq!(claimed[0].marker.as_deref(), Some(OBLIGATION_FLOOD_MARKER));
        assert_eq!(claimed[0].attempts, 1);

        // Runtime sweep skips rows changed after the candidate read and claims due ones.
        for (oid, err) in [
            ("o-due", "send_path_degraded"),
            ("o-later", "boom"),
            ("o-rf", "flood_control:5"),
            ("o-moved", "boom"),
        ] {
            record(&mut store, oid, ME, "telegram", None, "reply", NOW);
            store.mark_obligation_failed(oid, err, NOW).unwrap();
        }
        let candidates = store
            .reader()
            .unwrap()
            .list_runtime_retry_candidates("telegram", None, ME)
            .unwrap();
        let due: Vec<_> = candidates
            .into_iter()
            .map(|c| RetryDue {
                not_before: NOW
                    + if c.obligation_id == "o-later" {
                        60.0
                    } else {
                        0.0
                    },
                obligation_id: c.obligation_id,
                updated_at: c.updated_at,
                last_error: c.last_error,
                attempts: c.attempts,
            })
            .collect();
        store
            .mark_obligation_failed("o-moved", "boom", NOW + 1.0)
            .unwrap();
        let no_start = OwnerStamp {
            pid: 22,
            started_at: None,
        };
        assert_eq!(
            store
                .sweep_failed_obligations_for_runtime("telegram", None, NOW + 1.0, no_start, &due)
                .unwrap(),
            []
        );
        let runtime_claimed: HashMap<_, _> = store
            .sweep_failed_obligations_for_runtime("telegram", None, NOW + 1.0, ME, &due)
            .unwrap()
            .into_iter()
            .map(|c| (c.obligation_id.clone(), c))
            .collect();
        assert_eq!(runtime_claimed.len(), 2);
        assert_eq!(
            runtime_claimed["o-due"].marker.as_deref(),
            Some(OBLIGATION_RECONNECTED_MARKER)
        );
        assert!(runtime_claimed["o-due"].runtime_recovery);
        assert_eq!(
            runtime_claimed["o-rf"].marker.as_deref(),
            Some(OBLIGATION_FLOOD_MARKER)
        );
    }

    /// Schema migration and row pruning (`TestSchemaMigration` / `TestPrune`).
    #[test]
    fn migrates_legacy_table_and_prunes_old_delivered_rows() {
        let (_dir, mut store) = open_store();
        store.with_conn(|conn| {
            conn.execute_batch(
                "CREATE TABLE delivery_obligations (
                    obligation_id TEXT PRIMARY KEY,
                    session_key TEXT NOT NULL,
                    platform TEXT NOT NULL,
                    chat_id TEXT NOT NULL,
                    thread_id TEXT,
                    content TEXT NOT NULL,
                    state TEXT NOT NULL,
                    attempts INTEGER NOT NULL DEFAULT 0,
                    created_at REAL NOT NULL,
                    updated_at REAL NOT NULL,
                    owner_pid INTEGER,
                    owner_started_at INTEGER,
                    last_error TEXT
                )",
            )
            .unwrap();
        });
        store.mark_obligation_attempting("ob-1", NOW).unwrap();
        let cols: HashSet<String> = store.with_conn(|conn| {
            conn.prepare("PRAGMA table_info(delivery_obligations)")
                .unwrap()
                .query_map([], |row| row.get(1))
                .unwrap()
                .map(Result::unwrap)
                .collect()
        });
        assert!(cols.contains("adapter_profile"));
        assert!(cols.contains("routing_metadata"));

        let old = NOW - OBLIGATION_RETENTION_SECONDS - 60.0;
        record(&mut store, "ob-old", ME, "telegram", None, "old", old);
        store.mark_obligation_delivered("ob-old", old).unwrap();
        record(&mut store, "ob-new", ME, "telegram", None, "new", NOW);
        let exists: bool = store.with_conn(|conn| {
            conn.prepare("SELECT 1 FROM delivery_obligations WHERE obligation_id = 'ob-old'")
                .unwrap()
                .exists([])
                .unwrap()
        });
        assert!(!exists);
    }

    #[test]
    fn fresh_store_reads_empty_and_pruning_preserves_pending_at_row_cap() {
        let (_dir, mut store) = open_store();
        let reader = store.reader().unwrap();
        // Before delivery_obligations exists, read queries succeed with empty results.
        assert!(reader.list_obligation_owners().unwrap().is_empty());
        assert_eq!(reader.list_owned_failed_obligations(ME).unwrap(), []);
        assert_eq!(
            reader
                .list_runtime_retry_candidates("telegram", None, ME)
                .unwrap(),
            []
        );

        // Delivered row inside the 7-day retention window stays; one past 7 days is pruned.
        let six_days_ago = NOW - 6.0 * 24.0 * 3600.0;
        let eight_days_ago = NOW - 8.0 * 24.0 * 3600.0;
        record(
            &mut store,
            "d-keep",
            ME,
            "telegram",
            None,
            "k",
            six_days_ago,
        );
        store
            .mark_obligation_delivered("d-keep", six_days_ago)
            .unwrap();
        record(
            &mut store,
            "d-drop",
            ME,
            "telegram",
            None,
            "d",
            eight_days_ago,
        );
        store
            .mark_obligation_delivered("d-drop", eight_days_ago)
            .unwrap();
        record(&mut store, "p-trigger", ME, "telegram", None, "p", NOW);
        let kept: HashSet<String> = store.with_conn(|conn| {
            conn.prepare("SELECT obligation_id FROM delivery_obligations")
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect()
        });
        assert!(kept.contains("d-keep"));
        assert!(!kept.contains("d-drop"));

        // Exceeding OBLIGATION_MAX_ROWS (500) prunes only the excess oldest settled rows and
        // never deletes pending obligations.
        store.with_conn(|conn| {
            conn.execute("DELETE FROM delivery_obligations", []).unwrap();
            let mut stmt = conn
                .prepare(
                    "INSERT INTO delivery_obligations
                     (obligation_id, session_key, platform, chat_id, thread_id, content,
                      state, attempts, created_at, updated_at, owner_pid, owner_started_at, adapter_profile)
                     VALUES (?, 'k', 'telegram', '1', NULL, 'ok', 'delivered', 0, ?, ?, 22, 222, 'default')",
                )
                .unwrap();
            for idx in 0..u32::try_from(OBLIGATION_MAX_ROWS).unwrap() {
                let ts = NOW - 1000.0 + f64::from(idx);
                stmt.execute((format!("settled-{idx:04}"), ts, ts)).unwrap();
            }
        });
        record(&mut store, "pending-a", ME, "telegram", None, "a", NOW);
        record(
            &mut store,
            "pending-b",
            ME,
            "telegram",
            None,
            "b",
            NOW + 1.0,
        );
        let ids: HashSet<String> = store.with_conn(|conn| {
            conn.prepare("SELECT obligation_id FROM delivery_obligations")
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect()
        });
        assert_eq!(i64::try_from(ids.len()).unwrap(), OBLIGATION_MAX_ROWS);
        assert!(ids.contains("pending-a"));
        assert!(ids.contains("pending-b"));
        assert!(!ids.contains("settled-0000"));
        assert!(!ids.contains("settled-0001"));
        assert!(ids.contains("settled-0002"));
    }

    #[test]
    fn flood_wait_bounds_thread_ids_target_filters_and_stale_boundaries() {
        assert!((flood_wait_seconds(Some("flood_control:0"), 60.0) - 60.0).abs() < f64::EPSILON);
        assert!((flood_wait_seconds(Some("flood_control:-5"), 60.0) - 60.0).abs() < f64::EPSILON);
        assert!((flood_wait_seconds(Some("flood_control:inf"), 60.0) - 60.0).abs() < f64::EPSILON);

        let (_dir, mut store) = open_store();
        store
            .record_delivery_obligation(&NewObligation {
                obligation_id: "ob-topic",
                session_key: "k",
                platform: "telegram",
                chat_id: "1",
                thread_id: Some("topic-42"),
                content: "hi",
                adapter_profile: Some("bot-a"),
                routing_metadata: None,
                owner: OLD,
                now: NOW,
            })
            .unwrap();
        store
            .record_delivery_obligation(&NewObligation {
                obligation_id: "ob-empty-thread",
                session_key: "k",
                platform: "telegram",
                chat_id: "1",
                thread_id: Some(""),
                content: "hi2",
                adapter_profile: Some("bot-b"),
                routing_metadata: None,
                owner: OLD,
                now: NOW,
            })
            .unwrap();

        // Target filter claims only the matching (platform, profile) tuple at exact 24h boundary.
        let targets = HashSet::from([("telegram".to_owned(), Some("bot-a".to_owned()))]);
        let claimed = store
            .sweep_recoverable_obligations(
                NOW + 24.0 * 3600.0,
                ME,
                &dead_set(),
                None,
                Some(&targets),
            )
            .unwrap();
        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].obligation_id, "ob-topic");
        assert_eq!(claimed[0].thread_id.as_deref(), Some("topic-42"));

        // Non-matching target was left untouched; claiming at 23h still recovers it with None thread.
        let claimed_b = store
            .sweep_recoverable_obligations(NOW + 23.0 * 3600.0, ME, &dead_set(), None, None)
            .unwrap();
        assert_eq!(claimed_b.len(), 1);
        assert_eq!(claimed_b[0].obligation_id, "ob-empty-thread");
        assert_eq!(claimed_b[0].thread_id, None);

        // At exact flood_deadline (now == updated_at + wait), boot sweep claims immediately.
        record(
            &mut store,
            "ob-flood-edge",
            OLD,
            "telegram",
            None,
            "reply",
            NOW,
        );
        store
            .mark_obligation_failed("ob-flood-edge", "flood_control:30", NOW)
            .unwrap();
        let at_edge = store
            .sweep_recoverable_obligations(NOW + 30.0, ME, &dead_set(), None, None)
            .unwrap();
        assert_eq!(at_edge.len(), 1);
        assert!(!at_edge[0].adopted);
        assert_eq!(at_edge[0].marker.as_deref(), Some(OBLIGATION_FLOOD_MARKER));
    }

    #[test]
    fn runtime_sweep_checks_snapshot_fields_and_due_edge() {
        let (_dir, mut store) = open_store();
        record(&mut store, "r-ok", ME, "telegram", None, "ok", NOW);
        store
            .mark_obligation_failed("r-ok", "flood_control:10", NOW)
            .unwrap();
        // Bump attempts to 1 so attempts + 1 == 2 distinguishes + from * and -.
        store.with_conn(|conn| {
            conn.execute(
                "UPDATE delivery_obligations SET attempts = 1 WHERE obligation_id = 'r-ok'",
                [],
            )
            .unwrap();
        });
        let wrong_attempts = vec![RetryDue {
            obligation_id: "r-ok".to_owned(),
            updated_at: NOW,
            last_error: Some("flood_control:10".to_owned()),
            attempts: 0,
            not_before: NOW + 10.0,
        }];
        assert_eq!(
            store
                .sweep_failed_obligations_for_runtime(
                    "telegram",
                    None,
                    NOW + 10.0,
                    ME,
                    &wrong_attempts
                )
                .unwrap(),
            []
        );
        let right = vec![RetryDue {
            obligation_id: "r-ok".to_owned(),
            updated_at: NOW,
            last_error: Some("flood_control:10".to_owned()),
            attempts: 1,
            not_before: NOW + 10.0,
        }];
        assert_eq!(
            store
                .sweep_failed_obligations_for_runtime("telegram", None, NOW + 10.0, OLD, &right)
                .unwrap(),
            []
        );
        let wrong_start = OwnerStamp {
            pid: ME.pid,
            started_at: Some(999),
        };
        assert_eq!(
            store
                .sweep_failed_obligations_for_runtime(
                    "telegram",
                    None,
                    NOW + 10.0,
                    wrong_start,
                    &right
                )
                .unwrap(),
            []
        );

        let claimed = store
            .sweep_failed_obligations_for_runtime("telegram", None, NOW + 10.0, ME, &right)
            .unwrap();
        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].attempts, 2);
        assert_eq!(claimed[0].last_error.as_deref(), Some("flood_control:10"));
    }

    #[test]
    fn runtime_sweep_abandons_stale_and_exhausted_rows_while_keeping_exact_age() {
        let (_dir, mut store) = open_store();
        record(&mut store, "r-stale", ME, "telegram", None, "s", NOW);
        store
            .mark_obligation_failed("r-stale", "boom", NOW)
            .unwrap();
        record(&mut store, "r-exact", ME, "telegram", None, "e", NOW + 1.0);
        store
            .mark_obligation_failed("r-exact", "boom", NOW + 1.0)
            .unwrap();
        let sweep_now = NOW + 24.0 * 3600.0 + 1.0;
        record(&mut store, "r-spent", ME, "telegram", None, "x", sweep_now);
        store
            .mark_obligation_failed("r-spent", "boom", sweep_now)
            .unwrap();
        store.with_conn(|conn| {
            conn.execute(
                "UPDATE delivery_obligations SET attempts = 3 WHERE obligation_id = 'r-spent'",
                [],
            )
            .unwrap();
        });
        let due = vec![
            RetryDue {
                obligation_id: "r-stale".to_owned(),
                updated_at: NOW,
                last_error: Some("boom".to_owned()),
                attempts: 0,
                not_before: NOW,
            },
            RetryDue {
                obligation_id: "r-exact".to_owned(),
                updated_at: NOW + 1.0,
                last_error: Some("boom".to_owned()),
                attempts: 0,
                not_before: NOW + 1.0,
            },
            RetryDue {
                obligation_id: "r-spent".to_owned(),
                updated_at: sweep_now,
                last_error: Some("boom".to_owned()),
                attempts: 3,
                not_before: sweep_now,
            },
        ];
        let got = store
            .sweep_failed_obligations_for_runtime("telegram", None, sweep_now, ME, &due)
            .unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].obligation_id, "r-exact");
        let states: HashMap<String, String> = store.with_conn(|conn| {
            conn.prepare("SELECT obligation_id, state FROM delivery_obligations WHERE obligation_id IN ('r-stale', 'r-spent')")
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .map(Result::unwrap)
                .collect()
        });
        assert_eq!(states["r-stale"], "abandoned");
        assert_eq!(states["r-spent"], "abandoned");
    }
}
