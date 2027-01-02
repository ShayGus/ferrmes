//! The turns in the table of the messages that a gateway accepted (`session_admissions`).
//!
//! A turn that began and has no end was lost: its gateway ended in the middle, and nobody knows what its tools did. The
//! chat takes no other turn until a person knows about it (or until a chat adapter settles a lost chat turn and tells
//! the chat). Hermes: `persistence/sqlite/authority/_admission_store.py`, `_admission_owner.py`, `_admission_media.py`,
//! `_queue_hold.py` and `persistence/authority/vocabulary.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use ferrmes_types::{BatchMessage, Json, JsonObject, SessionId, Wtf8, Wtf8Buf};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, named_params, types::ValueRef};
use sha2::{Digest, Sha256};
use tracing::warn;
use uuid::Uuid;

use super::{
    RETIRED_PREFIX,
    api::{self, ApiTarget},
    compression,
    leases::earlier_parts,
    local::{WAIT, count, open_again},
};
use crate::{
    Reader, Store, StoreError,
    hermes_format::LOG,
    messages::turn::{Tail, add_note, add_stop_note, tail_of},
    schema::meta,
};

/// Queued inputs one session holds before `admit_session_input` refuses with `queue_full`.
/// `ADMISSION_QUEUE_MAX` in Hermes.
pub const ADMISSION_QUEUE_MAX: i64 = 32;
/// Outcome of a queued admission handed to its FIFO's running claim (`STEERING` in Hermes).
pub const ADMISSION_STEERING: &str = "steering";

const WAIT_PREFIX: &str = "gateway.admission.wait.v1.";
pub(super) const QUEUE_HOLD_PREFIX: &str = "gateway.queue_hold.v1.";
pub(super) const ADMISSION_PREFIX: &str = "gateway.terminal_admission.v1.";
const IDENTITY_PREFIX: &str = "gateway.terminal_identity.v1.";
pub(super) const RESULT_PREFIX: &str = "gateway.admission.result.v1.";
const REPLY_SURFACES: [&str; 3] = ["desktop", "cli", "tui"];
const ADMITTED_CONFLICT_FIELD: &str = "request_id";
const ADMITTED_CONFLICT_DETAIL: &str = "this request id was already admitted with another payload";

/// The message that a turn answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnInput {
    /// The name that the gateway gave to the message.
    pub admission: String,
    /// The name that the client gave to it.
    pub request: String,
    /// The person who sent it, for example `uid:1000`.
    pub person: String,
    /// The number of this start of a gateway, from [`Store::begin_epoch`].
    pub epoch: i64,
    /// The message with its options, in the form of Hermes.
    pub payload: Json,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnOutcome {
    Completed,
    Failed,
    Interrupted,
    Rejected,
}

impl TurnOutcome {
    const fn name(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Interrupted => "interrupted",
            Self::Rejected => "rejected",
        }
    }
}

/// Lifecycle status of a durable `session_admissions` row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AdmissionStatus {
    Queued,
    Started,
    Unknown,
    Terminal,
}

impl AdmissionStatus {
    /// The column text Hermes stores in `session_admissions.status`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Started => "started",
            Self::Unknown => "unknown",
            Self::Terminal => "terminal",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "queued" => Some(Self::Queued),
            "started" => Some(Self::Started),
            "unknown" => Some(Self::Unknown),
            "terminal" => Some(Self::Terminal),
            _ => None,
        }
    }
}

/// Admission intent stored in `session_admissions.intent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AdmissionIntent {
    Queue,
    Steer,
    Redirect,
}

impl AdmissionIntent {
    /// The column text Hermes stores in `session_admissions.intent`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queue => "queue",
            Self::Steer => "steer",
            Self::Redirect => "redirect",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "queue" => Some(Self::Queue),
            "steer" => Some(Self::Steer),
            "redirect" => Some(Self::Redirect),
            _ => None,
        }
    }
}

/// One row of `session_admissions`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdmissionRow {
    pub seq: i64,
    pub admission_id: String,
    pub request_id: String,
    pub principal_id: String,
    pub target_session_id: String,
    pub payload: Json,
    pub intent: AdmissionIntent,
    pub status: AdmissionStatus,
    pub outcome: Option<String>,
    pub owner_epoch: Option<i64>,
    pub generation: Option<i64>,
    pub transcript_mark: Option<i64>,
    /// The `owner_epoch` the row held while queued before `claim_session_input` promoted it.
    pub queued_owner_epoch: Option<i64>,
}

/// Input to [`Store::admit_session_input`].
#[derive(Clone, Copy, Debug)]
pub struct NewAdmission<'a> {
    pub epoch: i64,
    pub principal_id: &'a str,
    pub session_id: &'a SessionId,
    pub request_id: &'a str,
    pub payload: &'a Json,
    pub intent: AdmissionIntent,
    /// Only for a request of the API server.
    pub api: Option<ApiTarget<'a>>,
}

/// Expected FIFO head for [`Store::claim_session_input`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpectedHead<'a> {
    /// Claim whichever row is first.
    Any,
    /// Expect the queue to be empty (returns [`ClaimOutcome::HeadChanged`] if a row exists).
    Empty,
    /// Claim only if this exact `admission_id` is still first.
    Admission(&'a str),
}

/// Result of [`Store::claim_session_input`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClaimOutcome {
    Claimed(Box<AdmissionRow>),
    Busy,
    Empty,
    HeadChanged,
}

/// How [`Store::resolve_unknown_session_input`] closes the transcript of a lost turn.
#[derive(Clone, Copy, Debug)]
pub enum UnknownBoundary<'a> {
    /// Operator discard: append `note` only if the active tail is still open after `transcript_mark`.
    IfOpen(&'a BatchMessage),
    /// Unattended / chat owner settlement: always append `note` to the compression tip.
    Always(&'a BatchMessage),
    /// As `IfOpen`, but the gateway still has the end of the turn that the file did not take before. It gets saved now.
    Found {
        note: &'a BatchMessage,
        outcome: TurnOutcome,
        result: &'a Json,
    },
}

/// Input to [`Store::settle_session_input`].
#[derive(Clone, Copy, Debug)]
pub struct SettleAdmission<'a> {
    pub epoch: i64,
    pub admission_id: &'a str,
    pub generation: i64,
    pub outcome: TurnOutcome,
    pub stop_note: Option<(&'a SessionId, i64, &'a BatchMessage)>,
    /// The result for a program that asks for it later.
    pub result: Option<&'a Json>,
}

/// Typed refusal or storage failure from the durable admission ledger.
#[derive(Debug, thiserror::Error)]
pub enum AdmissionError {
    #[error("invalid_params")]
    InvalidParams,
    #[error("stale_epoch")]
    StaleEpoch,
    #[error("not_found")]
    NotFound,
    #[error("admission_conflict")]
    Conflict {
        field: Option<&'static str>,
        detail: Option<&'static str>,
    },
    #[error("queue_full")]
    QueueFull,
    #[error("unknown_execution")]
    UnknownExecution,
    #[error("stale_generation")]
    StaleGeneration,
    #[error("queue_held")]
    QueueHeld,
    #[error("permission_denied")]
    PermissionDenied,
    #[error("chain_moved")]
    ChainMoved,
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// A turn that an earlier gateway did not end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LostTurn {
    pub chat: String,
    /// The place of the message in the table.
    pub sequence: i64,
    pub admission: String,
    pub request: String,
    /// Who sent the message.
    pub principal: String,
    /// The gateway that had the turn.
    pub epoch: i64,
    pub generation: i64,
    pub payload: Json,
}

/// Reference to a retained native input file for unheld-media queries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaRef {
    pub path: String,
    pub sha256: String,
    pub size: u64,
}

impl Store {
    /// Admits an input into the durable `session_admissions` queue for `input.session_id`.
    /// Returns `(row, created)`: `created == false` for an idempotent exact retry (live or retired tombstone).
    ///
    /// # Errors
    ///
    /// Returns [`AdmissionError::Conflict`] when the same `(principal, target, request)` already holds a
    /// different payload, [`AdmissionError::QueueFull`] at [`ADMISSION_QUEUE_MAX`] queued rows,
    /// [`AdmissionError::StaleEpoch`] when `input.epoch` is not current, [`AdmissionError::NotFound`] when
    /// the session does not exist, [`AdmissionError::InvalidParams`] for empty or overlong keys, or
    /// [`AdmissionError::Store`] if the file does not work.
    pub fn admit_session_input(
        &mut self,
        input: NewAdmission<'_>,
    ) -> Result<(AdmissionRow, bool), AdmissionError> {
        validate_text(input.principal_id)?;
        validate_text(input.session_id.as_str())?;
        validate_text(input.request_id)?;
        let stored_payload = for_cell(&canonical(input.payload));
        let decoded = Json::parse(&stored_payload).map_err(StoreError::from)?;
        let digest = digest_for_intent(input.session_id, &decoded, input.intent);
        let mut queue_full_count: Option<i64> = None;
        let outcome = self.write_for(WAIT, |tx| {
            queue_full_count = None;
            if let Err(err) = check_epoch(tx, input.epoch) {
                return Ok(Err(err));
            }
            if let Some(retired) = check_retired_admission(tx, input, &digest)? {
                return Ok(retired.map(|row| (row, false)));
            }
            if !session_row_exists(tx, input.session_id.as_str())? {
                return Ok(Err(AdmissionError::NotFound));
            }
            if let Some((old_digest, row)) = find_admission_with_digest(
                tx,
                input.principal_id,
                input.session_id,
                input.request_id,
            )? {
                if old_digest != digest {
                    return Ok(Err(AdmissionError::Conflict {
                        field: Some(ADMITTED_CONFLICT_FIELD),
                        detail: Some(ADMITTED_CONFLICT_DETAIL),
                    }));
                }
                return Ok(Ok((row, false)));
            }
            let queued: i64 = tx
                .prepare_cached(
                    "SELECT COUNT(*) FROM session_admissions
                     WHERE target_session_id = ? AND status = 'queued'",
                )?
                .query_row([input.session_id.as_str()], |row| row.get(0))?;
            if queued >= ADMISSION_QUEUE_MAX {
                queue_full_count = Some(queued);
                return Ok(Err(AdmissionError::QueueFull));
            }
            if let Some(target) = input.api
                && let Err(refused) = api::admit_target(tx, input, target)?
            {
                return Ok(Err(refused));
            }
            let admission_id = Uuid::new_v4().simple().to_string();
            let lineage: Json = [Json::from(input.session_id.as_str())]
                .into_iter()
                .collect();
            tx.prepare_cached(
                "INSERT INTO session_admissions (
                     admission_id, request_id, principal_id, target_session_id,
                     lineage_json, payload_json, payload_digest, intent, status, owner_epoch
                 ) VALUES (
                     :admission, :request, :principal, :session,
                     :lineage, :payload, :digest, :intent, 'queued', :epoch
                 )",
            )?
            .execute(named_params! {
                ":admission": &admission_id,
                ":request": input.request_id,
                ":principal": input.principal_id,
                ":session": input.session_id.as_str(),
                ":lineage": lineage.as_str(),
                ":payload": &stored_payload,
                ":digest": &digest,
                ":intent": input.intent.as_str(),
                ":epoch": input.epoch,
            })?;
            let row = load_admission(tx, &admission_id)?
                .ok_or_else(|| StoreError::NotWritable("inserted admission missing".to_owned()))?;
            Ok(Ok((row, true)))
        })?;
        if let Some(queued) = queue_full_count {
            warn!(
                target: LOG,
                "Admission refused (queue_full) for session {}: {queued}/{ADMISSION_QUEUE_MAX} queued (principal={})",
                input.session_id,
                input.principal_id,
            );
        }
        outcome
    }

    /// Claims the FIFO head of `session_id` (`intent = 'redirect'` first, then lowest `seq`), advancing
    /// `sessions.runtime_generation` and recording `transcript_mark`.
    ///
    /// # Errors
    ///
    /// Returns [`AdmissionError::StaleEpoch`], [`AdmissionError::NotFound`],
    /// [`AdmissionError::UnknownExecution`], [`AdmissionError::QueueHeld`],
    /// [`AdmissionError::StaleGeneration`], or [`AdmissionError::Store`].
    pub fn claim_session_input(
        &mut self,
        epoch: i64,
        session_id: &SessionId,
        expected_head: ExpectedHead<'_>,
    ) -> Result<ClaimOutcome, AdmissionError> {
        self.write_for(WAIT, |tx| {
            if let Err(err) = check_epoch(tx, epoch) {
                return Ok(Err(err));
            }
            let Some(current_generation) = tx
                .prepare_cached("SELECT runtime_generation FROM sessions WHERE id = ?")?
                .query_row([session_id.as_str()], |row| row.get::<_, i64>(0))
                .optional()?
            else {
                return Ok(Err(AdmissionError::NotFound));
            };
            let blocked: Vec<String> = tx
                .prepare_cached(
                    "SELECT status FROM session_admissions
                     WHERE target_session_id = ? AND status IN ('started', 'unknown')",
                )?
                .query_map([session_id.as_str()], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            if blocked.iter().any(|status| status == "unknown") {
                return Ok(Err(AdmissionError::UnknownExecution));
            }
            let workers: Vec<String> = tx
                .prepare_cached(
                    "SELECT status FROM worker_executions
                     WHERE session_id = ? AND status IN ('registered', 'running', 'unknown')",
                )?
                .query_map([session_id.as_str()], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            if workers.iter().any(|status| status == "unknown") {
                return Ok(Err(AdmissionError::UnknownExecution));
            }
            if !blocked.is_empty() || !workers.is_empty() {
                return Ok(Ok(ClaimOutcome::Busy));
            }
            let head = tx
                .prepare_cached(
                    "SELECT seq, admission_id, request_id, principal_id, target_session_id,
                            payload_json, intent, status, outcome, owner_epoch, generation, transcript_mark
                     FROM session_admissions
                     WHERE target_session_id = ? AND status = 'queued'
                     ORDER BY (intent = 'redirect') DESC, seq LIMIT 1",
                )?
                .query_row([session_id.as_str()], |row| Ok(admission_row(row)))
                .optional()?
                .transpose()?;
            let head_matches = match expected_head {
                ExpectedHead::Any => true,
                ExpectedHead::Empty => head.is_none(),
                ExpectedHead::Admission(id) => {
                    head.as_ref().map(|row| row.admission_id.as_str()) == Some(id)
                }
            };
            if !head_matches {
                return Ok(Ok(ClaimOutcome::HeadChanged));
            }
            let Some(head) = head else {
                return Ok(Ok(ClaimOutcome::Empty));
            };
            if held_requests(tx, session_id.as_str())?.contains(&head.request_id) {
                return Ok(Err(AdmissionError::QueueHeld));
            }
            let generation = current_generation + 1;
            tx.prepare_cached("UPDATE sessions SET runtime_generation = ? WHERE id = ?")?
                .execute((generation, session_id.as_str()))?;
            let mark: i64 = tx
                .prepare_cached("SELECT COALESCE(MAX(id), 0) FROM messages")?
                .query_row([], |row| row.get(0))?;
            let changed = tx
                .prepare_cached(
                    "UPDATE session_admissions
                     SET status = 'started', owner_epoch = ?, generation = ?, transcript_mark = ?
                     WHERE admission_id = ? AND status = 'queued'",
                )?
                .execute((epoch, generation, mark, &head.admission_id))?;
            if changed != 1 {
                return Ok(Err(AdmissionError::StaleGeneration));
            }
            drop_wait(tx, &head.admission_id)?;
            let mut claimed = load_admission(tx, &head.admission_id)?
                .ok_or_else(|| StoreError::NotWritable("claimed admission missing".to_owned()))?;
            claimed.queued_owner_epoch = head.owner_epoch;
            Ok(Ok(ClaimOutcome::Claimed(Box::new(claimed))))
        })?
    }

    /// Reopens a session row if it was previously marked ended, without altering admissions.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NoSession`] if `part` does not exist, or if the file does not work.
    pub fn reopen_session_if_ended(&mut self, part: &SessionId) -> Result<(), StoreError> {
        self.write_for(WAIT, |tx| {
            let has_ended: Option<bool> = tx
                .prepare_cached("SELECT end_reason IS NOT NULL FROM sessions WHERE id = ?")?
                .query_row([part.as_str()], |row| row.get(0))
                .optional()?;
            if has_ended.ok_or_else(|| StoreError::NoSession(part.clone()))? {
                open_again(tx, part.as_str())?;
            }
            Ok(())
        })
    }

    /// Settles a live claimed admission (`status = 'started'`) to `'terminal'` under its `(epoch, generation)` fence.
    /// Returns `(settled_row, runtime_revision)`.
    ///
    /// # Errors
    ///
    /// Returns [`AdmissionError::StaleEpoch`], [`AdmissionError::NotFound`],
    /// [`AdmissionError::StaleGeneration`], or [`AdmissionError::Store`].
    pub fn settle_session_input(
        &mut self,
        settle: SettleAdmission<'_>,
    ) -> Result<(AdmissionRow, i64), AdmissionError> {
        self.write_for(WAIT, |tx| {
            if let Err(err) = check_epoch(tx, settle.epoch) {
                return Ok(Err(err));
            }
            let row = match current_claim(tx, settle.epoch, settle.admission_id, settle.generation)? {
                Ok(row) => row,
                Err(err) => return Ok(Err(err)),
            };
            let members = execution_rows(tx, &row)?;
            retire_admission_workers(tx, &row, settle.epoch)?;
            if let Some((part, last_row, note)) = settle.stop_note {
                add_stop_note(tx, part, last_row, note)?;
            }
            for member in &members {
                if let Some(result) = settle.result {
                    api::save_result(tx, &member.admission_id, result)?;
                }
                tx.prepare_cached(
                    "UPDATE session_admissions SET status = 'terminal', outcome = ? WHERE admission_id = ?",
                )?
                .execute((settle.outcome.name(), &member.admission_id))?;
                drop_wait(tx, &member.admission_id)?;
            }
            let target = SessionId::new(&row.target_session_id)
                .map_err(|_| StoreError::NotWritable("invalid target session id".to_owned()))?;
            let revision = count(tx, &target, "runtime_revision")?;
            let updated = load_admission(tx, settle.admission_id)?
                .ok_or_else(|| StoreError::NotWritable("settled admission missing".to_owned()))?;
            Ok(Ok((updated, revision)))
        })?
    }

    /// Notes that nobody knows how a started admission ended, because the file did not take its end. Returns the status
    /// of the row after that. A row that is `terminal` or `unknown` already stays as it is.
    ///
    /// # Errors
    ///
    /// Returns [`AdmissionError::StaleEpoch`], [`AdmissionError::NotFound`],
    /// [`AdmissionError::StaleGeneration`], or [`AdmissionError::Store`].
    pub fn mark_admission_unknown(
        &mut self,
        epoch: i64,
        admission_id: &str,
        generation: i64,
    ) -> Result<AdmissionStatus, AdmissionError> {
        self.write_for(WAIT, |tx| {
            if let Err(err) = check_epoch(tx, epoch) {
                return Ok(Err(err));
            }
            let Some(row) = load_admission_or_tombstone(tx, admission_id)? else {
                return Ok(Err(AdmissionError::NotFound));
            };
            if row.owner_epoch != Some(epoch) || row.generation != Some(generation) {
                return Ok(Err(AdmissionError::StaleGeneration));
            }
            match row.status {
                AdmissionStatus::Terminal | AdmissionStatus::Unknown => return Ok(Ok(row.status)),
                AdmissionStatus::Queued => return Ok(Err(AdmissionError::StaleGeneration)),
                AdmissionStatus::Started => {}
            }
            for member in execution_rows(tx, &row)? {
                tx.prepare_cached(
                    "UPDATE session_admissions SET status = 'unknown'
                     WHERE admission_id = ? AND status = 'started'",
                )?
                .execute([&member.admission_id])?;
            }
            tx.prepare_cached(
                "UPDATE sessions SET runtime_revision = runtime_revision + 1 WHERE id = ?",
            )?
            .execute([&row.target_session_id])?;
            Ok(Ok(AdmissionStatus::Unknown))
        })?
    }

    /// Cancels a still-queued admission (`status = 'terminal', outcome = 'cancelled'`).
    ///
    /// # Errors
    ///
    /// Returns [`AdmissionError::StaleEpoch`], [`AdmissionError::NotFound`],
    /// [`AdmissionError::UnknownExecution`], [`AdmissionError::StaleGeneration`], or
    /// [`AdmissionError::Store`].
    pub fn cancel_session_input(
        &mut self,
        epoch: i64,
        admission_id: &str,
    ) -> Result<AdmissionRow, AdmissionError> {
        self.write_for(WAIT, |tx| {
            if let Err(err) = check_epoch(tx, epoch) {
                return Ok(Err(err));
            }
            let Some(row) = load_admission_or_tombstone(tx, admission_id)? else {
                return Ok(Err(AdmissionError::NotFound));
            };
            if row.status == AdmissionStatus::Unknown {
                return Ok(Err(AdmissionError::UnknownExecution));
            }
            if row.status == AdmissionStatus::Started
                || row.outcome.as_deref() == Some(ADMISSION_STEERING)
            {
                return Ok(Err(AdmissionError::StaleGeneration));
            }
            if row.status == AdmissionStatus::Queued {
                tx.prepare_cached(
                    "UPDATE session_admissions SET status = 'terminal', outcome = 'cancelled'
                     WHERE admission_id = ?",
                )?
                .execute([admission_id])?;
            }
            let updated = load_admission_or_tombstone(tx, admission_id)?
                .ok_or_else(|| StoreError::NotWritable("cancelled admission missing".to_owned()))?;
            Ok(Ok(updated))
        })?
    }

    /// Cancels every still-queued admission on `session_id` whose `principal_id` starts with
    /// `principal_prefix`, returning the cancelled rows in FIFO order. Leaves queued rows intact
    /// when `session_id` is paused on an `unknown` turn (matching Hermes `run_inbound.py`).
    ///
    /// # Errors
    ///
    /// Returns [`AdmissionError::InvalidParams`], [`AdmissionError::StaleEpoch`], or
    /// [`AdmissionError::Store`].
    pub fn cancel_queued_by_principal_prefix(
        &mut self,
        epoch: i64,
        session_id: &SessionId,
        principal_prefix: &str,
    ) -> Result<Vec<AdmissionRow>, AdmissionError> {
        validate_text(principal_prefix)?;
        let prefix_chars = i64::try_from(principal_prefix.chars().count())
            .map_err(|_| AdmissionError::InvalidParams)?;
        self.write_for(WAIT, |tx| {
            if let Err(err) = check_epoch(tx, epoch) {
                return Ok(Err(err));
            }
            if has_lost(tx, session_id)? {
                return Ok(Ok(Vec::new()));
            }
            let mut query = tx.prepare_cached(
                "SELECT seq, admission_id, request_id, principal_id, target_session_id,
                        payload_json, intent, status, outcome, owner_epoch, generation, transcript_mark
                 FROM session_admissions
                 WHERE target_session_id = ? AND status = 'queued' AND substr(principal_id, 1, ?) = ?
                 ORDER BY seq",
            )?;
            let rows: Vec<AdmissionRow> = query
                .query_map((session_id.as_str(), prefix_chars, principal_prefix), |row| {
                    Ok(admission_row(row))
                })?
                .map(|row| row?)
                .collect::<Result<_, _>>()?;
            let mut cancelled = Vec::with_capacity(rows.len());
            for mut row in rows {
                tx.prepare_cached(
                    "UPDATE session_admissions SET status = 'terminal', outcome = 'cancelled'
                     WHERE admission_id = ? AND status = 'queued'",
                )?
                .execute([&row.admission_id])?;
                row.status = AdmissionStatus::Terminal;
                row.outcome = Some("cancelled".to_owned());
                cancelled.push(row);
            }
            Ok(Ok(cancelled))
        })?
    }

    /// Re-targets still-queued `principal_prefix*` admissions from `old_session_id` onto `new_session_id`
    /// in one transaction (compression-exhaustion auto-reset). Does nothing if `old_session_id` has an
    /// `unknown` row. Returns moved admission IDs in FIFO order.
    ///
    /// # Errors
    ///
    /// Returns [`AdmissionError::InvalidParams`], [`AdmissionError::StaleEpoch`],
    /// [`AdmissionError::NotFound`], or [`AdmissionError::Store`].
    pub fn rehome_queued_inputs(
        &mut self,
        epoch: i64,
        old_session_id: &SessionId,
        new_session_id: &SessionId,
        principal_prefix: &str,
    ) -> Result<Vec<String>, AdmissionError> {
        validate_text(old_session_id.as_str())?;
        validate_text(new_session_id.as_str())?;
        validate_text(principal_prefix)?;
        let prefix_chars = i64::try_from(principal_prefix.chars().count())
            .map_err(|_| AdmissionError::InvalidParams)?;
        self.write_for(WAIT, |tx| {
            if let Err(err) = check_epoch(tx, epoch) {
                return Ok(Err(err));
            }
            if !session_row_exists(tx, new_session_id.as_str())? {
                return Ok(Err(AdmissionError::NotFound));
            }
            if has_lost(tx, old_session_id)? {
                return Ok(Ok(Vec::new()));
            }
            let mut query = tx.prepare_cached(
                "SELECT seq, admission_id, request_id, principal_id, target_session_id,
                        payload_json, intent, status, outcome, owner_epoch, generation, transcript_mark
                 FROM session_admissions
                 WHERE target_session_id = ? AND status = 'queued' AND substr(principal_id, 1, ?) = ?
                 ORDER BY seq",
            )?;
            let rows: Vec<AdmissionRow> = query
                .query_map(
                    (old_session_id.as_str(), prefix_chars, principal_prefix),
                    |row| Ok(admission_row(row)),
                )?
                .map(|row| row?)
                .collect::<Result<_, _>>()?;
            if rows.is_empty() {
                return Ok(Ok(Vec::new()));
            }
            let lineage: Json = [Json::from(new_session_id.as_str())].into_iter().collect();
            let mut moved = Vec::with_capacity(rows.len());
            let mut moved_requests = HashSet::with_capacity(rows.len());
            for row in &rows {
                let digest = digest_for_intent(new_session_id, &row.payload, row.intent);
                tx.prepare_cached(
                    "UPDATE session_admissions
                     SET target_session_id = ?, lineage_json = ?, payload_digest = ?
                     WHERE admission_id = ? AND status = 'queued'",
                )?
                .execute((
                    new_session_id.as_str(),
                    lineage.as_str(),
                    &digest,
                    &row.admission_id,
                ))?;
                moved.push(row.admission_id.clone());
                moved_requests.insert(row.request_id.clone());
            }
            let old_held = held_requests(tx, old_session_id.as_str())?;
            let transfer_held: HashSet<String> = old_held
                .intersection(&moved_requests)
                .cloned()
                .collect();
            if !transfer_held.is_empty() {
                add_held(tx, new_session_id.as_str(), &transfer_held)?;
            }
            for sid in [old_session_id, new_session_id] {
                tx.prepare_cached(
                    "UPDATE sessions SET runtime_revision = runtime_revision + 1 WHERE id = ?",
                )?
                .execute([sid.as_str()])?;
            }
            Ok(Ok(moved))
        })?
    }

    /// Resolves an `unknown` turn (fenced by `epoch` and `generation`), committing its transcript
    /// boundary in the same transaction.
    ///
    /// When `owner_settle` is `true` (auto-settled chat or automation turn), only the single winning
    /// caller succeeds and concurrent callers receive [`AdmissionError::StaleGeneration`]. When
    /// `owner_settle` is `false` (operator `/discard`), an already-terminal `interrupted` row at the
    /// same generation returns idempotently.
    ///
    /// # Errors
    ///
    /// Returns [`AdmissionError::StaleEpoch`], [`AdmissionError::NotFound`],
    /// [`AdmissionError::StaleGeneration`], or [`AdmissionError::Store`].
    pub fn resolve_unknown_session_input(
        &mut self,
        epoch: i64,
        admission_id: &str,
        generation: i64,
        boundary: UnknownBoundary<'_>,
        owner_settle: bool,
    ) -> Result<(AdmissionRow, i64), AdmissionError> {
        self.write_for(WAIT, |tx| {
            if let Err(err) = check_epoch(tx, epoch) {
                return Ok(Err(err));
            }
            let Some(row) = load_admission_or_tombstone(tx, admission_id)? else {
                return Ok(Err(AdmissionError::NotFound));
            };
            if !owner_settle
                && row.generation == Some(generation)
                && row.status == AdmissionStatus::Terminal
                && (row.outcome.as_deref() == Some("interrupted")
                    || meta::has(tx, &format!("{RESULT_PREFIX}{admission_id}"))?)
            {
                let rev: i64 = tx
                    .prepare_cached("SELECT runtime_revision FROM sessions WHERE id = ?")?
                    .query_row([&row.target_session_id], |r| r.get(0))
                    .optional()?
                    .unwrap_or(0);
                return Ok(Ok((row, rev)));
            }
            if row.status != AdmissionStatus::Unknown || row.generation != Some(generation) {
                return Ok(Err(AdmissionError::StaleGeneration));
            }
            let members: Vec<AdmissionRow> = execution_rows(tx, &row)?
                .into_iter()
                .filter(|member| member.status == AdmissionStatus::Unknown)
                .collect();
            let target = SessionId::new(&row.target_session_id)
                .map_err(|_| StoreError::NotWritable("invalid target session id".to_owned()))?;
            let tip = compression::tip(tx, &target)?;
            match boundary {
                UnknownBoundary::Always(note) => {
                    add_note(tx, &tip, note)?;
                }
                UnknownBoundary::IfOpen(note) | UnknownBoundary::Found { note, .. } => {
                    if tail_of(tx, &tip)?.is_some_and(|tail| is_open(&tail, row.transcript_mark)) {
                        add_note(tx, &tip, note)?;
                    }
                }
            }
            if let Some(row_epoch) = row.owner_epoch {
                retire_admission_workers(tx, &row, row_epoch)?;
            }
            for member in &members {
                let outcome = match boundary {
                    UnknownBoundary::Found {
                        outcome, result, ..
                    } => {
                        api::save_result(tx, &member.admission_id, result)?;
                        outcome.name()
                    }
                    UnknownBoundary::IfOpen(_) | UnknownBoundary::Always(_) => "interrupted",
                };
                tx.prepare_cached(
                    "UPDATE session_admissions SET status = 'terminal', outcome = ? WHERE admission_id = ?",
                )?
                .execute((outcome, &member.admission_id))?;
                drop_wait(tx, &member.admission_id)?;
            }
            let revision = count(tx, &target, "runtime_revision")?;
            let updated = load_admission(tx, admission_id)?
                .ok_or_else(|| StoreError::NotWritable("resolved admission missing".to_owned()))?;
            Ok(Ok((updated, revision)))
        })?
    }

    /// Computes which retained media references are unheld under the writer lock so no concurrent
    /// admission can commit in between. Matches `_admission_media.py::unheld_media` in Hermes.
    ///
    /// Returns `(unheld_candidate_paths, all_held_paths)`.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn unheld_admission_media(
        &mut self,
        references: &[(String, String)],
        after_id: i64,
        retain_history: bool,
        media_root: &str,
    ) -> Result<(Vec<String>, HashSet<String>), StoreError> {
        self.write_for(WAIT, |tx| {
            let mut held = held_media_paths(tx, media_root)?;
            if retain_history && !references.is_empty() {
                held.extend(history_mentions_on(tx, references, after_id)?);
            }
            let candidates = references
                .iter()
                .filter(|(path, _)| !held.contains(path))
                .map(|(path, _)| path.clone())
                .collect();
            Ok((candidates, held))
        })
    }

    /// Ends a lost turn, because a person knows about it now. The message does not run again. Its chat gets the `note`
    /// if its last message still waits for an answer. Returns the number of changes of the chat.
    ///
    /// # Errors
    ///
    /// [`StoreError::NotLost`] if this is no lost turn with this number, or if the file does not work.
    pub fn end_lost_turn(
        &mut self,
        chat: &SessionId,
        part: &SessionId,
        admission: &str,
        generation: i64,
        note: &BatchMessage,
    ) -> Result<i64, StoreError> {
        self.write_for(WAIT, |tx| {
            let mark = tx
                .prepare_cached(
                    "UPDATE session_admissions SET status = 'terminal', outcome = 'interrupted'
                     WHERE admission_id = ? AND target_session_id = ? AND generation = ? AND status = 'unknown'
                     RETURNING transcript_mark",
                )?
                .query_row((admission, chat.as_str(), generation), |row| {
                    row.get::<_, Option<i64>>(0)
                })
                .optional()?
                .ok_or(StoreError::NotLost)?;
            if tail_of(tx, part)?.is_some_and(|tail| is_open(&tail, mark)) {
                add_note(tx, part, note)?;
            }
            count(tx, chat, "runtime_revision")
        })
    }
}

impl Reader {
    /// Looks up one admission by its `admission_id` (falling back to a retired tombstone).
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn get_session_admission(
        &self,
        admission_id: &str,
    ) -> Result<Option<AdmissionRow>, StoreError> {
        self.read(|conn| load_admission_or_tombstone(conn, admission_id))
    }

    /// Looks up one admission by its exact durable identity `(principal_id, session_id, request_id)`.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn find_session_admission(
        &self,
        principal_id: &str,
        session_id: &SessionId,
        request_id: &str,
    ) -> Result<Option<AdmissionRow>, StoreError> {
        self.read(|conn| {
            Ok(
                find_admission_with_digest(conn, principal_id, session_id, request_id)?
                    .map(|(_, row)| row),
            )
        })
    }

    /// Lists admissions of `session_id` in FIFO (`seq`) order.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn list_session_admissions(
        &self,
        session_id: &SessionId,
        pending_only: bool,
    ) -> Result<Vec<AdmissionRow>, StoreError> {
        self.read(|conn| {
            let sql = if pending_only {
                "SELECT seq, admission_id, request_id, principal_id, target_session_id,
                        payload_json, intent, status, outcome, owner_epoch, generation, transcript_mark
                 FROM session_admissions
                 WHERE target_session_id = ? AND status IN ('queued', 'started', 'unknown')
                 ORDER BY seq"
            } else {
                "SELECT seq, admission_id, request_id, principal_id, target_session_id,
                        payload_json, intent, status, outcome, owner_epoch, generation, transcript_mark
                 FROM session_admissions
                 WHERE target_session_id = ?
                 ORDER BY seq"
            };
            let mut query = conn.prepare_cached(sql)?;
            query
                .query_map([session_id.as_str()], |row| Ok(admission_row(row)))?
                .map(|row| row?)
                .collect()
        })
    }

    /// Distinct `target_session_id` values with admissions in `statuses` (optionally filtered by `principal_id`).
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn pending_admission_targets(
        &self,
        statuses: &[AdmissionStatus],
        principal_id: Option<&str>,
    ) -> Result<Vec<String>, StoreError> {
        if statuses.is_empty() {
            return Ok(Vec::new());
        }
        self.read(|conn| {
            let placeholders = vec!["?"; statuses.len()].join(",");
            let sql = if principal_id.is_some() {
                format!(
                    "SELECT DISTINCT target_session_id FROM session_admissions
                     WHERE principal_id = ? AND status IN ({placeholders})"
                )
            } else {
                format!(
                    "SELECT DISTINCT target_session_id FROM session_admissions
                     WHERE status IN ({placeholders})"
                )
            };
            let mut params: Vec<rusqlite::types::Value> = Vec::with_capacity(statuses.len() + 1);
            if let Some(principal) = principal_id {
                params.push(rusqlite::types::Value::Text(principal.to_owned()));
            }
            for status in statuses {
                params.push(rusqlite::types::Value::Text(status.as_str().to_owned()));
            }
            let mut query = conn.prepare(&sql)?;
            let rows = query.query_map(rusqlite::params_from_iter(params), |row| row.get(0))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// Whether any admission row targets one of `session_ids` (any target when empty) with status in
    /// `statuses` (any status when `None`).
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn has_pending_admissions(
        &self,
        session_ids: &[&str],
        statuses: Option<&[AdmissionStatus]>,
    ) -> Result<bool, StoreError> {
        if matches!(statuses, Some([])) {
            return Ok(false);
        }
        self.read(|conn| {
            let mut clauses = Vec::new();
            let mut params: Vec<rusqlite::types::Value> = Vec::new();
            if !session_ids.is_empty() {
                let marks = vec!["?"; session_ids.len()].join(",");
                clauses.push(format!("target_session_id IN ({marks})"));
                for id in session_ids {
                    params.push(rusqlite::types::Value::Text((*id).to_owned()));
                }
            }
            if let Some(statuses) = statuses {
                let marks = vec!["?"; statuses.len()].join(",");
                clauses.push(format!("status IN ({marks})"));
                for status in statuses {
                    params.push(rusqlite::types::Value::Text(status.as_str().to_owned()));
                }
            }
            let sql = if clauses.is_empty() {
                "SELECT 1 FROM session_admissions LIMIT 1".to_owned()
            } else {
                format!(
                    "SELECT 1 FROM session_admissions WHERE {} LIMIT 1",
                    clauses.join(" AND ")
                )
            };
            let exists = conn
                .prepare(&sql)?
                .exists(rusqlite::params_from_iter(params))?;
            Ok(exists)
        })
    }

    /// The logical FIFO owner of `session_id`: the root of its compression lineage, or `session_id`
    /// itself when it has no compression ancestors (`SessionAuthority.logical_owner` in Hermes).
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn logical_owner(&self, session_id: &SessionId) -> Result<SessionId, StoreError> {
        self.read(|conn| {
            let ancestors = earlier_parts(conn, session_id.as_str())?;
            let Some(root) = ancestors.last() else {
                return Ok(session_id.clone());
            };
            Ok(SessionId::new(root).unwrap_or_else(|_| session_id.clone()))
        })
    }

    /// The live compression continuation tip of `session_id` (`get_compression_tip` in Hermes).
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn compression_tip(&self, session_id: &SessionId) -> Result<SessionId, StoreError> {
        self.read(|conn| compression::tip(conn, session_id))
    }

    /// Reads `(watermark_message_id, mentioned_paths)` from one read snapshot (`history_mentions` in Hermes).
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn history_media_mentions(
        &self,
        references: &[(String, String)],
    ) -> Result<(i64, HashSet<String>), StoreError> {
        if references.is_empty() {
            return Ok((0, HashSet::new()));
        }
        self.read_once(|conn| {
            let tx = conn.unchecked_transaction()?;
            let last_id: i64 = tx
                .prepare_cached("SELECT COALESCE(MAX(id), 0) FROM messages")?
                .query_row([], |row| row.get(0))?;
            let seen = history_mentions_on(&tx, references, 0)?;
            Ok((last_id, seen))
        })
    }

    /// Retained media lists from terminal admissions (`settled_media` in Hermes).
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn settled_admission_media(&self) -> Result<Vec<MediaRef>, StoreError> {
        self.read(|conn| {
            let mut query = conn.prepare_cached(
                "SELECT json_extract(payload_json, '$.attachments_v1.media', '$.native_text_v1.media')
                 FROM session_admissions
                 WHERE status = 'terminal'
                   AND (json_type(payload_json, '$.attachments_v1.media') IS NOT NULL
                     OR json_type(payload_json, '$.native_text_v1.media') IS NOT NULL)",
            )?;
            let mut refs = Vec::new();
            let mut rows = query.query([])?;
            while let Some(row) = rows.next()? {
                let encoded: String = row.get(0)?;
                if let Ok(serde_json::Value::Array(pair)) = serde_json::from_str(&encoded) {
                    for slot in pair {
                        extract_media_refs(&slot, &mut refs);
                    }
                }
            }
            Ok(refs)
        })
    }

    /// The lost turns, the oldest first: those of one `chat`, or those of all chats.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn lost_turns(&self, chat: Option<&SessionId>) -> Result<Vec<LostTurn>, StoreError> {
        self.read(|conn| {
            conn.prepare_cached(
                "SELECT target_session_id, seq, admission_id, request_id, owner_epoch, generation, payload_json,
                        principal_id
                 FROM session_admissions WHERE status = 'unknown' AND ?1 IN (target_session_id, '') ORDER BY seq",
            )?
            .query_map([chat.map_or("", SessionId::as_str)], |row| Ok(lost_turn(row)))?
            .map(|turn| turn?)
            .collect()
        })
    }
}

fn validate_text(value: &str) -> Result<(), AdmissionError> {
    if value.is_empty() || value.chars().count() > 1024 {
        return Err(AdmissionError::InvalidParams);
    }
    Ok(())
}

pub(super) fn check_epoch(conn: &Connection, epoch: i64) -> Result<(), AdmissionError> {
    let stored: Option<i64> = conn
        .prepare_cached("SELECT epoch FROM runtime_epoch WHERE singleton = 1")
        .map_err(StoreError::from)?
        .query_row([], |row| row.get(0))
        .optional()
        .map_err(StoreError::from)?;
    if stored != Some(epoch) {
        return Err(AdmissionError::StaleEpoch);
    }
    Ok(())
}

fn session_row_exists(conn: &Connection, session_id: &str) -> rusqlite::Result<bool> {
    conn.prepare_cached("SELECT 1 FROM sessions WHERE id = ?")?
        .exists([session_id])
}

fn check_retired_admission(
    conn: &Connection,
    input: NewAdmission<'_>,
    digest: &str,
) -> Result<Option<Result<AdmissionRow, AdmissionError>>, StoreError> {
    if !meta::has(conn, &format!("{RETIRED_PREFIX}{}", input.session_id))? {
        return Ok(None);
    }
    let identity_key = terminal_identity_key(
        input.principal_id,
        input.session_id.as_str(),
        input.request_id,
    );
    let Some(raw_id) = meta::get(conn, &identity_key)? else {
        return Ok(Some(Err(AdmissionError::NotFound)));
    };
    let Ok(admission_id) = serde_json::from_str::<String>(&raw_id) else {
        return Ok(Some(Err(AdmissionError::NotFound)));
    };
    let Some((stored_digest, row)) = load_tombstone_with_digest(conn, &admission_id)? else {
        return Ok(Some(Err(AdmissionError::NotFound)));
    };
    if stored_digest != digest {
        return Ok(Some(Err(AdmissionError::Conflict {
            field: Some(ADMITTED_CONFLICT_FIELD),
            detail: Some(ADMITTED_CONFLICT_DETAIL),
        })));
    }
    Ok(Some(Ok(row)))
}

pub(super) fn terminal_identity_key(principal_id: &str, session: &str, request_id: &str) -> String {
    let payload = JsonObject::from_iter([
        ("principal".into(), Json::from(principal_id)),
        ("request".into(), Json::from(request_id)),
    ]);
    let hash = fingerprint(session, &Json::from(&payload));
    format!("{IDENTITY_PREFIX}{hash}")
}

/// Hermes: `admission_fingerprint` in `persistence/sqlite/_state/keys.py`.
pub(super) fn fingerprint(session: &str, payload: &Json) -> String {
    let mut text = Wtf8Buf::from(r#"{"payload":"#);
    push_canonical(&mut text, payload);
    text.push_str(r#","target":"#);
    push_canonical(&mut text, &Json::from(session));
    text.push_str("}");
    base16ct::lower::encode_string(&Sha256::digest(text.as_bytes()))
}

fn load_admission(
    conn: &Connection,
    admission_id: &str,
) -> Result<Option<AdmissionRow>, StoreError> {
    conn.prepare_cached(
        "SELECT seq, admission_id, request_id, principal_id, target_session_id,
                payload_json, intent, status, outcome, owner_epoch, generation, transcript_mark
         FROM session_admissions WHERE admission_id = ?",
    )?
    .query_row([admission_id], |row| Ok(admission_row(row)))
    .optional()?
    .transpose()
}

pub(super) fn load_admission_or_tombstone(
    conn: &Connection,
    admission_id: &str,
) -> Result<Option<AdmissionRow>, StoreError> {
    if let Some(row) = load_admission(conn, admission_id)? {
        return Ok(Some(row));
    }
    Ok(load_tombstone_with_digest(conn, admission_id)?.map(|(_, row)| row))
}

fn load_tombstone_with_digest(
    conn: &Connection,
    admission_id: &str,
) -> Result<Option<(String, AdmissionRow)>, StoreError> {
    let Some(raw) = meta::get(conn, &format!("{ADMISSION_PREFIX}{admission_id}"))? else {
        return Ok(None);
    };
    tombstone(&raw, admission_id)
}

/// The row that stays of a deleted chat, with its digest.
pub(super) fn tombstone(
    raw: &str,
    admission_id: &str,
) -> Result<Option<(String, AdmissionRow)>, StoreError> {
    let parsed = Json::parse(raw)?;
    let Some(obj) = parsed.to_object() else {
        return Ok(None);
    };
    let get_str = |key: &str| {
        obj.get(key)
            .and_then(Json::to_text)
            .and_then(|text| text.as_str().ok().map(str::to_owned))
    };
    let get_i64 = |key: &str| {
        obj.get(key)
            .and_then(|val| val.as_str().parse::<i64>().ok())
    };
    let Some(digest) = get_str("payload_digest") else {
        return Ok(None);
    };
    let payload_text = get_str("payload_json").unwrap_or_else(|| "{}".to_owned());
    let payload = Json::parse(&payload_text)?;
    let intent = get_str("intent")
        .as_deref()
        .and_then(AdmissionIntent::parse)
        .unwrap_or(AdmissionIntent::Queue);
    let status = get_str("status")
        .as_deref()
        .and_then(AdmissionStatus::parse)
        .unwrap_or(AdmissionStatus::Terminal);
    Ok(Some((
        digest,
        AdmissionRow {
            seq: get_i64("seq").unwrap_or(0),
            admission_id: get_str("admission_id").unwrap_or_else(|| admission_id.to_owned()),
            request_id: get_str("request_id").unwrap_or_default(),
            principal_id: get_str("principal_id").unwrap_or_default(),
            target_session_id: get_str("target_session_id").unwrap_or_default(),
            payload,
            intent,
            status,
            outcome: get_str("outcome"),
            owner_epoch: get_i64("owner_epoch"),
            generation: get_i64("generation"),
            transcript_mark: get_i64("transcript_mark"),
            queued_owner_epoch: None,
        },
    )))
}

fn find_admission_with_digest(
    conn: &Connection,
    principal_id: &str,
    session_id: &SessionId,
    request_id: &str,
) -> Result<Option<(String, AdmissionRow)>, StoreError> {
    conn.prepare_cached(
        "SELECT seq, admission_id, request_id, principal_id, target_session_id,
                payload_json, intent, status, outcome, owner_epoch, generation, transcript_mark,
                payload_digest
         FROM session_admissions
         WHERE principal_id = ? AND target_session_id = ? AND request_id = ?",
    )?
    .query_row((principal_id, session_id.as_str(), request_id), |row| {
        let digest: String = row.get(12)?;
        Ok(admission_row(row).map(|parsed| (digest, parsed)))
    })
    .optional()?
    .transpose()
}

pub(super) fn admission_row(row: &Row<'_>) -> Result<AdmissionRow, StoreError> {
    let payload_raw: String = row.get(5)?;
    let intent_raw: String = row.get(6)?;
    let status_raw: String = row.get(7)?;
    let intent = AdmissionIntent::parse(&intent_raw).ok_or_else(|| {
        StoreError::NotWritable(format!("unknown admission intent `{intent_raw}`"))
    })?;
    let status = AdmissionStatus::parse(&status_raw).ok_or_else(|| {
        StoreError::NotWritable(format!("unknown admission status `{status_raw}`"))
    })?;
    Ok(AdmissionRow {
        seq: row.get(0)?,
        admission_id: row.get(1)?,
        request_id: row.get(2)?,
        principal_id: row.get(3)?,
        target_session_id: row.get(4)?,
        payload: Json::parse(&payload_raw)?,
        intent,
        status,
        outcome: row.get(8)?,
        owner_epoch: row.get(9)?,
        generation: row.get(10)?,
        transcript_mark: row.get(11)?,
        queued_owner_epoch: None,
    })
}

fn current_claim(
    conn: &Connection,
    epoch: i64,
    admission_id: &str,
    generation: i64,
) -> Result<Result<AdmissionRow, AdmissionError>, StoreError> {
    let Some(row) = load_admission_or_tombstone(conn, admission_id)? else {
        return Ok(Err(AdmissionError::NotFound));
    };
    let Some(session_generation) = conn
        .prepare_cached("SELECT runtime_generation FROM sessions WHERE id = ?")?
        .query_row([&row.target_session_id], |r| r.get::<_, i64>(0))
        .optional()?
    else {
        return Ok(Err(AdmissionError::NotFound));
    };
    if row.status != AdmissionStatus::Started
        || row.owner_epoch != Some(epoch)
        || row.generation != Some(generation)
        || session_generation != generation
    {
        return Ok(Err(AdmissionError::StaleGeneration));
    }
    Ok(Ok(row))
}

fn execution_rows(conn: &Connection, row: &AdmissionRow) -> Result<Vec<AdmissionRow>, StoreError> {
    let Some(generation) = row.generation else {
        return Ok(vec![row.clone()]);
    };
    let mut query = conn.prepare_cached(
        "SELECT seq, admission_id, request_id, principal_id, target_session_id,
                payload_json, intent, status, outcome, owner_epoch, generation, transcript_mark
         FROM session_admissions
         WHERE target_session_id = ? AND status IN ('started', 'unknown')
           AND owner_epoch IS ? AND generation = ?
         ORDER BY seq",
    )?;
    let rows: Vec<AdmissionRow> = query
        .query_map((&row.target_session_id, row.owner_epoch, generation), |r| {
            Ok(admission_row(r))
        })?
        .map(|item| item?)
        .collect::<Result<_, _>>()?;
    if rows.is_empty() {
        Ok(vec![row.clone()])
    } else {
        Ok(rows)
    }
}

fn retire_admission_workers(
    tx: &Transaction<'_>,
    row: &AdmissionRow,
    owner_epoch: i64,
) -> Result<(), StoreError> {
    let Some(generation) = row.generation else {
        return Ok(());
    };
    let target = SessionId::new(&row.target_session_id)
        .map_err(|_| StoreError::NotWritable("invalid target session id".to_owned()))?;
    let tip = compression::tip(tx, &target)?;
    tx.prepare_cached(
        "UPDATE worker_executions SET status = 'terminal'
         WHERE session_id IN (?, ?) AND generation = ? AND owner_epoch = ?",
    )?
    .execute((target.as_str(), tip.as_str(), generation, owner_epoch))?;
    Ok(())
}

fn drop_wait(tx: &Transaction<'_>, admission_id: &str) -> rusqlite::Result<()> {
    tx.prepare_cached("DELETE FROM state_meta WHERE key = ?")?
        .execute([format!("{WAIT_PREFIX}{admission_id}")])?;
    Ok(())
}

fn held_requests(conn: &Connection, session_id: &str) -> Result<HashSet<String>, StoreError> {
    let Some(raw) = meta::get(conn, &format!("{QUEUE_HOLD_PREFIX}{session_id}"))? else {
        return Ok(HashSet::new());
    };
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(&raw)
    else {
        return Ok(HashSet::new());
    };
    let mut held = HashSet::with_capacity(items.len());
    for item in items {
        let Some(text) = item.as_str() else {
            return Ok(HashSet::new());
        };
        held.insert(text.to_owned());
    }
    Ok(held)
}

fn add_held(
    tx: &Transaction<'_>,
    session_id: &str,
    request_ids: &HashSet<String>,
) -> Result<(), StoreError> {
    let mut merged = held_requests(tx, session_id)?;
    let before = merged.len();
    merged.extend(request_ids.iter().cloned());
    if merged.len() != before {
        let mut sorted: Vec<_> = merged.into_iter().collect();
        sorted.sort();
        let encoded = serde_json::to_string(&sorted)
            .map_err(|err| StoreError::NotWritable(err.to_string()))?;
        meta::set(tx, &format!("{QUEUE_HOLD_PREFIX}{session_id}"), &encoded)?;
    }
    Ok(())
}

fn held_media_paths(conn: &Connection, media_root: &str) -> Result<HashSet<String>, StoreError> {
    let mut query = conn.prepare_cached(
        "SELECT status, request_id,
                json_extract(payload_json, '$.attachments_v1.media', '$.native_text_v1.media', '$.api_turn_v1.media'),
                CASE WHEN status != 'terminal' AND request_id LIKE 'hosted:%'
                     THEN CAST(json_extract(payload_json, '$.text') AS BLOB) END
         FROM session_admissions
         WHERE status != 'terminal'
            OR json_type(payload_json, '$.api_turn_v1.media') IS NOT NULL",
    )?;
    let mut held = HashSet::new();
    let root = Path::new(media_root);
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let status: String = row.get(0)?;
        let request_id: String = row.get(1)?;
        let encoded: String = row.get(2)?;
        let prompt_bytes: Option<Vec<u8>> = row.get(3)?;
        if let Ok(serde_json::Value::Array(triple)) = serde_json::from_str(&encoded) {
            if let Some(api) = triple.get(2) {
                extract_media_paths(api, &mut held);
            }
            if status != "terminal" {
                if let Some(attachments) = triple.first() {
                    extract_media_paths(attachments, &mut held);
                }
                if let Some(native) = triple.get(1) {
                    extract_media_paths(native, &mut held);
                }
            }
        }
        if status != "terminal"
            && request_id.starts_with("hosted:")
            && let Some(bytes) = prompt_bytes
        {
            let text = String::from_utf8_lossy(&bytes);
            collect_hosted_document_paths(&text, root, &mut held);
        }
    }
    Ok(held)
}

fn extract_media_paths(slot: &serde_json::Value, out: &mut HashSet<String>) {
    let Some(items) = slot.as_array() else {
        return;
    };
    for item in items {
        if let Some(path) = item.get("path").and_then(serde_json::Value::as_str) {
            out.insert(path.to_owned());
        }
    }
}

fn extract_media_refs(slot: &serde_json::Value, out: &mut Vec<MediaRef>) {
    let Some(items) = slot.as_array() else {
        return;
    };
    for item in items {
        let Some(path) = item.get("path").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let Some(sha256) = item.get("sha256").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let Some(size) = item.get("size").and_then(serde_json::Value::as_u64) else {
            continue;
        };
        out.push(MediaRef {
            path: path.to_owned(),
            sha256: sha256.to_owned(),
            size,
        });
    }
}

pub(super) fn collect_hosted_document_paths(text: &str, root: &Path, out: &mut HashSet<String>) {
    const MARKER: &str = "\n[Shared attachment] file: ";
    let mut rest = text;
    while let Some(idx) = rest.find(MARKER) {
        let after = &rest[idx + MARKER.len()..];
        let Some(end) = after.find('\n') else {
            break;
        };
        let candidate = &after[..end];
        let path = Path::new(candidate);
        if path.is_absolute()
            && path.parent().and_then(Path::parent) == Some(root)
            && path
                .parent()
                .and_then(Path::file_name)
                .and_then(|name| name.to_str())
                .is_some_and(is_sha256_hex)
            && !path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(is_api_image_name)
        {
            out.insert(candidate.to_owned());
        }
        rest = &after[end..];
    }
}

fn is_sha256_hex(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_api_image_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("api_") else {
        return false;
    };
    let Some((hex, ext)) = rest.split_once('.') else {
        return false;
    };
    hex.len() == 32
        && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        && matches!(ext, "png" | "jpg" | "gif" | "webp")
}

fn history_mentions_on(
    conn: &Connection,
    references: &[(String, String)],
    after_id: i64,
) -> Result<HashSet<String>, StoreError> {
    if references.is_empty() {
        return Ok(HashSet::new());
    }
    let mut needles: HashMap<String, String> = HashMap::new();
    let mut prefixes: Vec<String> = Vec::new();
    for (raw, sha) in references {
        if !prefixes.contains(sha) {
            prefixes.push(sha.clone());
        }
        let name = Path::new(raw)
            .file_name()
            .map_or_default(|value| value.to_string_lossy().into_owned());
        for sep in ['/', '\\'] {
            let tail = format!("{sha}{sep}{name}");
            let escaped = serde_json::to_string(&tail).map_or_else(
                |_| tail.clone(),
                |quoted| quoted[1..quoted.len() - 1].to_owned(),
            );
            needles.insert(tail, raw.clone());
            needles.insert(escaped, raw.clone());
        }
    }
    prefixes.sort();
    let digests_json =
        serde_json::to_string(&prefixes).map_err(|err| StoreError::NotWritable(err.to_string()))?;
    let mut mentioned = HashSet::new();
    let mut scan_row = |row: &Row<'_>| -> rusqlite::Result<()> {
        let content = match row.get_ref(0)? {
            ValueRef::Null => return Ok(()),
            ValueRef::Text(bytes) | ValueRef::Blob(bytes) => {
                String::from_utf8_lossy(bytes).into_owned()
            }
            ValueRef::Integer(num) => num.to_string(),
            ValueRef::Real(num) => num.to_string(),
        };
        for (needle, raw) in &needles {
            if content.contains(needle) {
                mentioned.insert(raw.clone());
            }
        }
        Ok(())
    };
    if after_id > 0 {
        let mut stmt = conn.prepare_cached(
            "WITH digests(value) AS MATERIALIZED (SELECT value FROM json_each(?1))
             SELECT content FROM messages
             WHERE EXISTS (SELECT 1 FROM digests WHERE instr(content, digests.value))
               AND id > ?2",
        )?;
        let mut rows = stmt.query((&digests_json, after_id))?;
        while let Some(row) = rows.next()? {
            scan_row(row)?;
        }
    } else {
        let mut stmt = conn.prepare_cached(
            "WITH digests(value) AS MATERIALIZED (SELECT value FROM json_each(?1))
             SELECT content FROM messages
             WHERE EXISTS (SELECT 1 FROM digests WHERE instr(content, digests.value))",
        )?;
        let mut rows = stmt.query([&digests_json])?;
        while let Some(row) = rows.next()? {
            scan_row(row)?;
        }
    }
    Ok(mentioned)
}

fn lost_turn(row: &Row<'_>) -> Result<LostTurn, StoreError> {
    let payload: String = row.get(6)?;
    Ok(LostTurn {
        chat: row.get(0)?,
        sequence: row.get(1)?,
        admission: row.get(2)?,
        request: row.get(3)?,
        principal: row.get(7)?,
        epoch: row.get(4)?,
        generation: row.get(5)?,
        payload: Json::parse(&payload)?,
    })
}

/// Notes that a turn began. A turn that this gateway ended before, without an end in the file, gets its outcome
/// `before`: only a turn whose end nobody knows may stop the chat.
pub(super) fn begin(
    tx: &Transaction<'_>,
    chat: &SessionId,
    generation: i64,
    input: &TurnInput,
    before: Option<TurnOutcome>,
) -> Result<(), StoreError> {
    let payload = canonical(&input.payload);
    let lineage: Json = [Json::from(chat.as_str())].into_iter().collect();
    tx.prepare_cached(
        "UPDATE session_admissions SET status = 'terminal', outcome = ?
         WHERE target_session_id = ? AND status = 'started' AND owner_epoch = ?",
    )?
    .execute((before.map(TurnOutcome::name), chat.as_str(), input.epoch))?;
    // The high-water mark over all chats: each row after it that this chat gets is from this turn.
    tx.prepare_cached(
        "INSERT OR REPLACE INTO session_admissions (admission_id, request_id, principal_id, target_session_id,
             lineage_json, payload_json, payload_digest, intent, status, owner_epoch, generation, transcript_mark)
         VALUES (:admission, :request, :person, :chat, :lineage, :payload, :digest, 'queue', 'started', :epoch,
             :generation, (SELECT COALESCE(MAX(id), 0) FROM messages))",
    )?
    .execute(named_params! {
        ":admission": input.admission,
        ":request": input.request,
        ":person": input.person,
        ":chat": chat.as_str(),
        ":lineage": lineage.as_str(),
        ":payload": for_cell(&payload),
        ":digest": digest_for_intent(chat, &input.payload, AdmissionIntent::Queue),
        ":epoch": input.epoch,
        ":generation": generation,
    })?;
    Ok(())
}

pub(super) fn end(
    tx: &Transaction<'_>,
    admission: &str,
    outcome: TurnOutcome,
) -> rusqlite::Result<()> {
    tx.prepare_cached(
        "UPDATE session_admissions SET status = 'terminal', outcome = ? WHERE admission_id = ? AND status = 'started'",
    )?
    .execute((outcome.name(), admission))?;
    Ok(())
}

/// The turns of the gateways before the one of `epoch` are lost. Hermes: `recover_session_inputs`.
pub(super) fn find_lost(tx: &Transaction<'_>, epoch: i64) -> rusqlite::Result<()> {
    tx.prepare_cached(
        "UPDATE session_admissions SET outcome = 'interrupted'
         WHERE status = 'terminal' AND outcome = ? AND owner_epoch != ?",
    )?
    .execute((ADMISSION_STEERING, epoch))?;
    tx.prepare_cached(
        "UPDATE session_admissions SET status = 'unknown' WHERE status = 'started' AND owner_epoch != ?",
    )?
    .execute([epoch])?;
    Ok(())
}

pub(super) fn has_lost(conn: &Connection, chat: &SessionId) -> rusqlite::Result<bool> {
    conn.prepare_cached(
        "SELECT 1 FROM session_admissions WHERE target_session_id = ? AND status = 'unknown'",
    )?
    .exists([chat.as_str()])
}

/// Whether the next message would go on with the lost turn, because the chat ends in the middle of it. `mark` is the
/// last row before the turn. Hermes: `needs_discard_boundary` in `session_rules/turns.py`.
fn is_open(tail: &Tail, mark: Option<i64>) -> bool {
    let is_older = mark.is_some_and(|mark| tail.id <= mark);
    let is_open = match tail.role.as_str() {
        "user" => true,
        // Without a mark, nobody knows whether the result is from this turn.
        "tool" => mark.is_some(),
        "assistant" => tail.has_calls,
        _ => false,
    };
    is_open && !is_older
}

/// Strips upgrade-volatile `surface_v1.client` and desktop/cli/tui `surface_v1.surface` before hashing,
/// matching `retry_input` in `persistence/authority/vocabulary.py`.
fn retry_input(payload: &Json) -> Json {
    let Some(map) = payload.to_object() else {
        return payload.clone();
    };
    let Some(surface) = map.get("surface_v1").and_then(Json::to_object) else {
        return payload.clone();
    };
    if surface.is_empty() {
        return payload.clone();
    }
    let rest: JsonObject = surface
        .iter()
        .filter(|(key, value)| {
            if *key == Wtf8::new("client") {
                return false;
            }
            if *key == Wtf8::new("surface")
                && value.to_text().is_some_and(|text| {
                    text.as_str()
                        .is_ok_and(|label| REPLY_SURFACES.contains(&label))
                })
            {
                return false;
            }
            true
        })
        .map(|(key, value)| (key.to_owned(), value.clone()))
        .collect();
    let mut out: JsonObject = map
        .iter()
        .filter(|(key, _)| *key != Wtf8::new("surface_v1"))
        .map(|(key, value)| (key.to_owned(), value.clone()))
        .collect();
    if !rest.is_empty() {
        out.insert("surface_v1", Json::from(&rest));
    }
    Json::from(&out)
}

/// What makes two messages with the same name the same message. Hermes: `admission_fingerprint` in
/// `persistence/authority/vocabulary.py`.
fn digest_for_intent(chat: &SessionId, payload: &Json, intent: AdmissionIntent) -> String {
    let normalized = canonical(&retry_input(payload));
    let mut text = Wtf8Buf::from(r#"{"payload":{"input":"#);
    text.push_wtf8(&normalized);
    text.push_str(r#","intent":""#);
    text.push_str(intent.as_str());
    text.push_str(r#""},"target":"#);
    push_canonical(&mut text, &chat.as_str().into());
    text.push_str("}");
    base16ct::lower::encode_string(&Sha256::digest(text.as_bytes()))
}

/// The text of a cell cannot have half of a surrogate pair, so Python writes only ASCII then.
/// Hermes: `_sqlite_payload_json` in `persistence/sqlite/authority/_runtime.py`.
pub(super) fn for_cell(payload: &Wtf8) -> String {
    let escaped = |unit: u16| {
        let letter = char::from_u32(unit.into()).filter(|letter| matches!(letter, ' '..='~'));
        letter.map_or_else(|| format!("\\u{unit:04x}"), String::from)
    };
    payload.as_str().map_or_else(
        |_| payload.encode_wide().map(escaped).collect(),
        str::to_owned,
    )
}

/// `json.dumps(json, ensure_ascii=False, sort_keys=True, separators=(",", ":"))`.
pub(super) fn canonical(json: &Json) -> Wtf8Buf {
    let mut text = Wtf8Buf::new();
    push_canonical(&mut text, json);
    text
}

fn push_canonical(text: &mut Wtf8Buf, json: &Json) {
    if let Some(members) = json.to_object() {
        let mut members: Vec<_> = members.iter().collect();
        members.sort_by_key(|(name, _)| *name);
        text.push_str("{");
        for (place, (name, value)) in members.into_iter().enumerate() {
            text.push_str(if place == 0 { "" } else { "," });
            push_canonical(text, &name.into());
            text.push_str(":");
            push_canonical(text, value);
        }
        text.push_str("}");
    } else if let Some(items) = json.to_items() {
        text.push_str("[");
        for (place, item) in items.iter().enumerate() {
            text.push_str(if place == 0 { "" } else { "," });
            push_canonical(text, item);
        }
        text.push_str("]");
    } else if let Some(words) = json.to_text() {
        text.push_str("\"");
        for point in words.code_points() {
            match point.to_char() {
                Some(letter) if letter < ' ' || matches!(letter, '"' | '\\') => {
                    let quoted = Json::from(&*letter.encode_utf8(&mut [0; 4]));
                    let quoted = quoted.as_str();
                    text.push_str(&quoted[1..quoted.len() - 1]);
                }
                _ => text.push(point),
            }
        }
        text.push_str("\"");
    } else {
        text.push_str(json.as_str());
    }
}

#[cfg(test)]
mod tests {
    use ferrmes_types::{
        AssistantMessage, MessageLinks, NewMessage, NewSession, Source, ToolMessage, UserMessage,
    };
    use serde_json::json;
    use tempfile::TempDir;

    use super::*;
    use crate::StoreOptions;

    fn store_with_chat() -> (TempDir, Store, SessionId) {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let mut store = Store::open(&path, StoreOptions::default()).unwrap();
        let chat = SessionId::new("local-1").unwrap();
        let session = NewSession::new(chat.clone(), Source::new("cli").unwrap());
        store.create_session(&session).unwrap();
        (home, store, chat)
    }

    fn input(number: u32, epoch: i64) -> TurnInput {
        TurnInput {
            admission: format!("admission-{number}"),
            request: format!("request-{number}"),
            person: "uid:1000".to_owned(),
            epoch,
            payload: Json::from(json!({"text": format!("Task {number}")})),
        }
    }

    fn row(message: impl Into<NewMessage>) -> BatchMessage {
        BatchMessage {
            message: message.into(),
            links: MessageLinks::default(),
            data_use: Vec::new(),
            replay: ferrmes_types::BatchReplay::Fresh,
        }
    }

    fn note() -> BatchMessage {
        row(AssistantMessage::new("This turn did not complete."))
    }

    fn lost(store: &Store) -> Vec<(String, i64, i64)> {
        let turns = store.reader().unwrap().lost_turns(None).unwrap();
        let parts = |turn: LostTurn| (turn.admission, turn.epoch, turn.generation);
        turns.into_iter().map(parts).collect()
    }

    /// A turn that a kill ended stops its chat. The steps are those of
    /// `tests/gateway/test_authority_unknown_resolution.py` in Hermes.
    #[test]
    fn a_turn_without_an_end_stops_its_chat_until_a_person_discards_it() {
        let (_home, mut store, chat) = store_with_chat();
        let epoch = store.begin_epoch("owner-1").unwrap();
        let begun = store.start_turn(&chat, &chat, &input(1, epoch), None);
        assert_eq!(begun.unwrap(), 1);
        assert_eq!(lost(&store), [], "the turn runs");

        let epoch = store.begin_epoch("owner-2").unwrap();
        assert_eq!(lost(&store), [("admission-1".to_owned(), 1, 1)]);
        let refused = store.start_turn(&chat, &chat, &input(2, epoch), None);
        assert!(matches!(refused, Err(StoreError::LostTurn)), "{refused:?}");

        let stale = store.end_lost_turn(&chat, &chat, "admission-1", 2, &note());
        assert!(matches!(stale, Err(StoreError::NotLost)), "{stale:?}");
        let revision = store.end_lost_turn(&chat, &chat, "admission-1", 1, &note());
        assert_eq!(revision.unwrap(), 1);
        assert_eq!(lost(&store), []);
        let again = store.end_lost_turn(&chat, &chat, "admission-1", 1, &note());
        assert!(matches!(again, Err(StoreError::NotLost)), "{again:?}");
        let begun = store.start_turn(&chat, &chat, &input(2, epoch), None);
        assert_eq!(begun.unwrap(), 2);
    }

    /// Only a turn whose end nobody knows may stop the chat.
    #[test]
    fn a_turn_that_ended_is_not_lost() {
        let (_home, mut store, chat) = store_with_chat();
        let epoch = store.begin_epoch("owner-1").unwrap();
        for number in 1..=2 {
            let begun = store.start_turn(&chat, &chat, &input(number, epoch), None);
            assert_eq!(begun.unwrap(), i64::from(number));
            let end = (&*format!("admission-{number}"), TurnOutcome::Completed);
            store.end_turn(&chat, &chat, end, None).unwrap();
        }
        // The file did not take the end of the third turn, but the gateway went on.
        for (number, before) in [(3, None), (4, Some(TurnOutcome::Failed))] {
            let begun = store.start_turn(&chat, &chat, &input(number, epoch), before);
            assert_eq!(begun.unwrap(), i64::from(number));
        }
        store.begin_epoch("owner-2").unwrap();
        assert_eq!(lost(&store), [("admission-4".to_owned(), 1, 4)]);
        let outcomes: Vec<Option<String>> = store
            .read(|conn| {
                let mut query =
                    conn.prepare("SELECT outcome FROM session_admissions ORDER BY seq")?;
                let rows = query.query_map([], |row| row.get(0))?;
                Ok(rows.collect::<Result<_, _>>()?)
            })
            .unwrap();
        let outcomes: Vec<_> = outcomes.iter().map(Option::as_deref).collect();
        assert_eq!(
            outcomes,
            [Some("completed"), Some("completed"), Some("failed"), None]
        );
    }

    /// The next question must not become a part of the lost one. The rules are those of
    /// `needs_discard_boundary` in Hermes. An older Hermes wrote no mark.
    #[test]
    fn a_discarded_turn_gets_a_note_only_if_it_is_open() {
        let asked = || row(UserMessage::new("Delete the old logs"));
        let said = |text: &str| row(AssistantMessage::new(text));
        let call = json!({"id": "call_1", "type": "function",
            "function": {"name": "terminal", "arguments": r#"{"command": "ls"}"#}});
        let called = || {
            row(AssistantMessage {
                tool_calls: vec![call.clone().into()],
                ..AssistantMessage::new("")
            })
        };
        let result = || {
            row(ToolMessage {
                call_id: Some("call_1".into()),
                ..ToolMessage::new("a.log")
            })
        };
        for (name, before, during, has_mark, gets_note) in [
            ("question", vec![], vec![asked()], true, true),
            ("call", vec![], vec![asked(), called()], true, true),
            (
                "result",
                vec![],
                vec![asked(), called(), result()],
                true,
                true,
            ),
            ("answer", vec![], vec![asked(), said("Done")], true, false),
            ("nothing", vec![asked()], vec![], true, false),
            ("question, no mark", vec![], vec![asked()], false, true),
            (
                "result, no mark",
                vec![],
                vec![asked(), called(), result()],
                false,
                false,
            ),
        ] {
            let (_home, mut store, chat) = store_with_chat();
            store.append_batch(&chat, &before).unwrap();
            let epoch = store.begin_epoch("owner-1").unwrap();
            store
                .start_turn(&chat, &chat, &input(1, epoch), None)
                .unwrap();
            store.append_batch(&chat, &during).unwrap();
            if !has_mark {
                let forget = "UPDATE session_admissions SET transcript_mark = NULL";
                store
                    .write_for(WAIT, |tx| Ok(tx.execute(forget, [])?))
                    .unwrap();
            }
            store.begin_epoch("owner-2").unwrap();
            store
                .end_lost_turn(&chat, &chat, "admission-1", 1, &note())
                .unwrap();
            let messages = store.reader().unwrap().active_messages(&chat).unwrap();
            let number = messages.unwrap().len();
            let expected = before.len() + during.len() + usize::from(gets_note);
            assert_eq!(number, expected, "{name}");
        }
    }

    /// The rows have the form of Hermes v1.0.8. The texts are what its `_sqlite_payload_json` and
    /// `admission_fingerprint` gave for these messages.
    #[test]
    fn a_message_has_the_form_of_hermes() {
        let chat = SessionId::new("local-1").unwrap();
        for (message, cell, mark) in [
            (
                r#"{"text": "Read notes.txt, then say \"done\"\n\u05e9\u05dc\u05d5\u05dd \ud83d\ude00\u007f\u0001",
                    "finite": true, "cli_turn_v1": {"clarify_batch": true, "api_text": "Voice: read"}}"#,
                "{\"cli_turn_v1\":{\"api_text\":\"Voice: read\",\"clarify_batch\":true},\"finite\":true,\
                 \"text\":\"Read notes.txt, then say \\\"done\\\"\\nשלום 😀\u{7f}\\u0001\"}",
                "a1b63f20634dc459a5bfac94ffda00c6e2edabda3f3d9c7cc4aa3bce7b3887da",
            ),
            (
                r#"{"text": "half \ud83d of \ud83d\ude00 one"}"#,
                r#"{"text":"half \ud83d of \ud83d\ude00 one"}"#,
                "39819021d6baf888ed378650d8f0cee6ed812ca0a74d48e875178fe7a0deedd9",
            ),
        ] {
            let parsed = Json::parse(message).unwrap();
            let payload = canonical(&parsed);
            assert_eq!(for_cell(&payload), cell);
            assert_eq!(
                digest_for_intent(&chat, &parsed, AdmissionIntent::Queue),
                mark
            );
        }
    }

    #[test]
    fn admission_queue_admit_claim_settle_cancel_rehome_and_cap() {
        let (_home, mut store, chat) = store_with_chat();
        let epoch = store.begin_epoch("owner-1").unwrap();
        let principal = r#"messaging:[null,"telegram","42",null,"7"]"#;
        let input = |request_id, payload| NewAdmission {
            epoch,
            principal_id: principal,
            session_id: &chat,
            request_id,
            payload,
            intent: AdmissionIntent::Queue,
            api: None,
        };
        let payload_a = Json::from(json!({"text": "first", "native_text_v1": {"version": 1}}));
        let (first, created) = store
            .admit_session_input(input("msg-1", &payload_a))
            .unwrap();
        assert!(created);
        assert_eq!(first.status, AdmissionStatus::Queued);

        // Exact replay returns the same row without creating a duplicate.
        let (replay, created_again) = store
            .admit_session_input(input("msg-1", &payload_a))
            .unwrap();
        assert!(!created_again);
        assert_eq!(replay.admission_id, first.admission_id);

        // Different payload with the same request_id raises admission_conflict with request_id proof.
        let payload_diff = Json::from(json!({"text": "changed"}));
        let conflict = store
            .admit_session_input(input("msg-1", &payload_diff))
            .unwrap_err();
        assert!(matches!(
            conflict,
            AdmissionError::Conflict {
                field: Some("request_id"),
                ..
            }
        ));

        // Second message queues behind the first.
        let payload_b = Json::from(json!({"text": "second"}));
        let (second, _) = store
            .admit_session_input(input("msg-2", &payload_b))
            .unwrap();

        // Wrong expected head claims nothing.
        assert_eq!(
            store
                .claim_session_input(epoch, &chat, ExpectedHead::Admission(&second.admission_id))
                .unwrap(),
            ClaimOutcome::HeadChanged
        );
        // Claiming first promotes it to started and sets generation=1.
        let ClaimOutcome::Claimed(claimed) = store
            .claim_session_input(epoch, &chat, ExpectedHead::Admission(&first.admission_id))
            .unwrap()
        else {
            panic!("expected Claimed");
        };
        assert_eq!(claimed.admission_id, first.admission_id);
        assert_eq!(claimed.status, AdmissionStatus::Started);
        assert_eq!(claimed.generation, Some(1));
        assert_eq!(claimed.queued_owner_epoch, Some(epoch));

        // While started, another claim sees Busy.
        assert_eq!(
            store
                .claim_session_input(epoch, &chat, ExpectedHead::Any)
                .unwrap(),
            ClaimOutcome::Busy
        );
        // Starting row cannot be cancelled; queued row can.
        assert!(matches!(
            store.cancel_session_input(epoch, &first.admission_id),
            Err(AdmissionError::StaleGeneration)
        ));
        let cancelled = store
            .cancel_session_input(epoch, &second.admission_id)
            .unwrap();
        assert_eq!(cancelled.status, AdmissionStatus::Terminal);
        assert_eq!(cancelled.outcome.as_deref(), Some("cancelled"));

        // Settle first cleanly.
        let (settled, rev) = store
            .settle_session_input(SettleAdmission {
                epoch,
                admission_id: &first.admission_id,
                generation: 1,
                outcome: TurnOutcome::Completed,
                stop_note: None,
                result: None,
            })
            .unwrap();
        assert_eq!(settled.status, AdmissionStatus::Terminal);
        assert_eq!(settled.outcome.as_deref(), Some("completed"));
        assert_eq!(rev, 1);
    }

    #[test]
    fn admission_queue_cap_rehome_and_prefix_cancel() {
        let (_home, mut store, chat) = store_with_chat();
        let epoch = store.begin_epoch("owner-1").unwrap();
        let principal = r#"messaging:[null,"telegram","42",null,"7"]"#;
        // Queue cap at ADMISSION_QUEUE_MAX (32).
        for idx in 0..ADMISSION_QUEUE_MAX {
            store
                .admit_session_input(NewAdmission {
                    epoch,
                    principal_id: principal,
                    session_id: &chat,
                    request_id: &format!("cap-{idx}"),
                    payload: &Json::from(json!({"text": format!("msg {idx}")})),
                    intent: AdmissionIntent::Queue,
                    api: None,
                })
                .unwrap();
        }
        let overflow = store
            .admit_session_input(NewAdmission {
                epoch,
                principal_id: principal,
                session_id: &chat,
                request_id: "cap-overflow",
                payload: &Json::from(json!({"text": "overflow"})),
                intent: AdmissionIntent::Queue,
                api: None,
            })
            .unwrap_err();
        assert!(matches!(overflow, AdmissionError::QueueFull));

        // Rehome queued messaging rows onto a fresh session.
        let next = SessionId::new("local-2").unwrap();
        store
            .create_session(&NewSession::new(next.clone(), Source::new("cli").unwrap()))
            .unwrap();
        let moved = store
            .rehome_queued_inputs(epoch, &chat, &next, "messaging:")
            .unwrap();
        assert_eq!(i64::try_from(moved.len()).unwrap(), ADMISSION_QUEUE_MAX);
        assert_eq!(
            store
                .reader()
                .unwrap()
                .list_session_admissions(&chat, true)
                .unwrap(),
            []
        );
        assert_eq!(
            i64::try_from(
                store
                    .reader()
                    .unwrap()
                    .list_session_admissions(&next, true)
                    .unwrap()
                    .len()
            )
            .unwrap(),
            ADMISSION_QUEUE_MAX
        );

        // Cancel all queued rows by prefix.
        let cancelled_all = store
            .cancel_queued_by_principal_prefix(epoch, &next, "messaging:")
            .unwrap();
        assert_eq!(
            i64::try_from(cancelled_all.len()).unwrap(),
            ADMISSION_QUEUE_MAX
        );
        assert!(
            !store
                .reader()
                .unwrap()
                .has_pending_admissions(&[next.as_str()], Some(&[AdmissionStatus::Queued]))
                .unwrap()
        );
    }

    #[test]
    fn owner_settle_unknown_resolves_once_and_always_writes_boundary() {
        let (_home, mut store, chat) = store_with_chat();
        let epoch1 = store.begin_epoch("owner-1").unwrap();
        let (row, _) = store
            .admit_session_input(NewAdmission {
                epoch: epoch1,
                principal_id: r#"messaging:[null,"telegram","42",null,"7"]"#,
                session_id: &chat,
                request_id: "m1",
                payload: &Json::from(json!({"text": "run", "native_text_v1": {"version": 1}})),
                intent: AdmissionIntent::Queue,
                api: None,
            })
            .unwrap();
        let ClaimOutcome::Claimed(claimed) = store
            .claim_session_input(epoch1, &chat, ExpectedHead::Any)
            .unwrap()
        else {
            panic!("expected Claimed");
        };
        let generation = claimed.generation.unwrap();

        // Next owner boots -> started flips to unknown.
        let epoch2 = store.begin_epoch("owner-2").unwrap();
        let targets = store
            .reader()
            .unwrap()
            .pending_admission_targets(&[AdmissionStatus::Unknown], None)
            .unwrap();
        assert_eq!(targets, vec![chat.as_str().to_owned()]);

        // First owner_settle wins and writes boundary even on an empty/closed transcript.
        let (resolved, _) = store
            .resolve_unknown_session_input(
                epoch2,
                &row.admission_id,
                generation,
                UnknownBoundary::Always(&note()),
                true,
            )
            .unwrap();
        assert_eq!(resolved.status, AdmissionStatus::Terminal);
        assert_eq!(resolved.outcome.as_deref(), Some("interrupted"));
        assert_eq!(
            store
                .reader()
                .unwrap()
                .active_messages(&chat)
                .unwrap()
                .unwrap()
                .len(),
            1
        );

        // Concurrent second owner_settle loses with StaleGeneration.
        assert!(matches!(
            store.resolve_unknown_session_input(
                epoch2,
                &row.admission_id,
                generation,
                UnknownBoundary::Always(&note()),
                true,
            ),
            Err(AdmissionError::StaleGeneration)
        ));
    }

    /// Hermes: `_mark_unknown` and `_resolve_unknown` in `gateway/session_settlement_recovery.py`.
    #[test]
    fn an_end_that_the_file_did_not_take_is_unknown_until_a_person_resolves_it() {
        let (_home, mut store, chat) = store_with_chat();
        let epoch = store.begin_epoch("owner").unwrap();
        let (row, _) = store
            .admit_session_input(NewAdmission {
                epoch,
                principal_id: "api",
                session_id: &chat,
                request_id: "r1",
                payload: &Json::from(json!({"text": "run"})),
                intent: AdmissionIntent::Queue,
                api: None,
            })
            .unwrap();
        let id = row.admission_id.as_str();
        assert!(matches!(
            store.mark_admission_unknown(epoch, id, 1),
            Err(AdmissionError::StaleGeneration)
        ));
        let ClaimOutcome::Claimed(claimed) = store
            .claim_session_input(epoch, &chat, ExpectedHead::Any)
            .unwrap()
        else {
            panic!("expected Claimed");
        };
        let generation = claimed.generation.unwrap();
        assert!(matches!(
            store.mark_admission_unknown(epoch, id, generation + 1),
            Err(AdmissionError::StaleGeneration)
        ));
        assert!(matches!(
            store.mark_admission_unknown(epoch, "no-such-row", generation),
            Err(AdmissionError::NotFound)
        ));
        for _ in 0..2 {
            let status = store.mark_admission_unknown(epoch, id, generation).unwrap();
            assert_eq!(status, AdmissionStatus::Unknown);
        }

        // The end that the gateway still had is saved now, with its own outcome.
        let found = Json::from(json!({"result": {"final_response": "done"}, "usage": {}}));
        let (resolved, _) = store
            .resolve_unknown_session_input(
                epoch,
                id,
                generation,
                UnknownBoundary::Found {
                    note: &note(),
                    outcome: TurnOutcome::Completed,
                    result: &found,
                },
                false,
            )
            .unwrap();
        assert_eq!(resolved.status, AdmissionStatus::Terminal);
        assert_eq!(resolved.outcome.as_deref(), Some("completed"));
        assert_eq!(
            store.reader().unwrap().admission_result(id).unwrap(),
            Some(found)
        );
        let status = store.mark_admission_unknown(epoch, id, generation).unwrap();
        assert_eq!(status, AdmissionStatus::Terminal);
    }

    #[test]
    fn retry_input_strips_client_and_reply_surface_from_digest() {
        let chat = SessionId::new("local-1").unwrap();
        let a = Json::from(json!({
            "text": "hi",
            "surface_v1": {"client": "v1", "surface": "desktop"}
        }));
        let b = Json::from(json!({
            "text": "hi",
            "surface_v1": {"client": "v2", "surface": "cli"}
        }));
        let c = Json::from(json!({"text": "hi"}));
        let hud = Json::from(json!({
            "text": "hi",
            "surface_v1": {"client": "v2", "surface": "hud"}
        }));
        let da = digest_for_intent(&chat, &a, AdmissionIntent::Queue);
        let db = digest_for_intent(&chat, &b, AdmissionIntent::Queue);
        let dc = digest_for_intent(&chat, &c, AdmissionIntent::Queue);
        let dh = digest_for_intent(&chat, &hud, AdmissionIntent::Queue);
        assert_eq!(da, db);
        assert_eq!(db, dc);
        assert_ne!(da, dh);
    }

    #[test]
    fn cancel_queued_by_principal_prefix_preserves_queue_when_paused_on_unknown() {
        let (_dir, mut store, chat) = store_with_chat();
        let epoch1 = store.begin_epoch("g1").unwrap();
        let (first, _) = store
            .admit_session_input(NewAdmission {
                epoch: epoch1,
                principal_id: "local:user",
                session_id: &chat,
                request_id: "local-1",
                payload: &Json::from(json!({"text": "local"})),
                intent: AdmissionIntent::Queue,
                api: None,
            })
            .unwrap();
        let _ = store
            .claim_session_input(epoch1, &chat, ExpectedHead::Admission(&first.admission_id))
            .unwrap();
        let _ = store
            .admit_session_input(NewAdmission {
                epoch: epoch1,
                principal_id: "messaging:tg",
                session_id: &chat,
                request_id: "tg-2",
                payload: &Json::from(json!({"text": "queued follower"})),
                intent: AdmissionIntent::Queue,
                api: None,
            })
            .unwrap();
        // Reboot fences local-1 to `unknown`.
        let epoch2 = store.begin_epoch("g2").unwrap();
        let cancelled = store
            .cancel_queued_by_principal_prefix(epoch2, &chat, "messaging:")
            .unwrap();
        assert_eq!(cancelled.len(), 0);
        let rows = store
            .reader()
            .unwrap()
            .list_session_admissions(&chat, true)
            .unwrap();
        assert_eq!(
            rows.iter()
                .filter(|r| r.status == AdmissionStatus::Queued)
                .count(),
            1
        );
    }

    fn admit_quick(
        store: &mut Store,
        epoch: i64,
        principal: &str,
        chat: &SessionId,
        request_id: &str,
        payload: &Json,
        intent: AdmissionIntent,
    ) -> Result<(AdmissionRow, bool), AdmissionError> {
        store.admit_session_input(NewAdmission {
            epoch,
            principal_id: principal,
            session_id: chat,
            request_id,
            payload,
            intent,
            api: None,
        })
    }

    fn insert_worker(store: &mut Store, id: &str, chat: &SessionId, epoch: i64, status: &str) {
        store
            .write_for(WAIT, |tx| {
                tx.execute(
                    "INSERT INTO worker_executions
                     (execution_id, session_id, kind, owner_epoch, generation, status, adoption_digest)
                     VALUES (?, ?, 'child', ?, 1, ?, 'd')",
                    (id, chat.as_str(), epoch, status),
                )?;
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn admission_intents_parse_and_redirect_preempts_queue() {
        let (_home, mut store, chat) = store_with_chat();
        let epoch = store.begin_epoch("owner-1").unwrap();
        let p = r#"messaging:[null,"telegram","42",null,"7"]"#;
        let q = |s: &str| Json::from(json!({"text": s}));

        let _ = admit_quick(
            &mut store,
            epoch,
            p,
            &chat,
            "q-1",
            &q("q"),
            AdmissionIntent::Queue,
        )
        .unwrap();
        let (steer, _) = admit_quick(
            &mut store,
            epoch,
            p,
            &chat,
            "s-1",
            &q("s"),
            AdmissionIntent::Steer,
        )
        .unwrap();
        let (redirect, _) = admit_quick(
            &mut store,
            epoch,
            p,
            &chat,
            "r-1",
            &q("r"),
            AdmissionIntent::Redirect,
        )
        .unwrap();
        let listed = store
            .reader()
            .unwrap()
            .list_session_admissions(&chat, true)
            .unwrap();
        assert_eq!(
            (steer.intent, listed[1].intent, listed[2].intent),
            (
                AdmissionIntent::Steer,
                AdmissionIntent::Steer,
                AdmissionIntent::Redirect
            )
        );
        store
            .write_for(WAIT, |tx| {
                meta::set(tx, &format!("{WAIT_PREFIX}{}", redirect.admission_id), "1")?;
                Ok(())
            })
            .unwrap();
        let ClaimOutcome::Claimed(claimed) = store
            .claim_session_input(epoch, &chat, ExpectedHead::Any)
            .unwrap()
        else {
            panic!("expected Claimed redirect");
        };
        assert_eq!(claimed.admission_id, redirect.admission_id);
        let wait_present: bool = store
            .write_for(WAIT, |tx| {
                Ok(meta::has(
                    tx,
                    &format!("{WAIT_PREFIX}{}", redirect.admission_id),
                )?)
            })
            .unwrap();
        assert!(!wait_present);
    }

    #[test]
    fn worker_exclusion_blocks_claim_until_settle_retires_worker() {
        let (_home, mut store, chat) = store_with_chat();
        let epoch = store.begin_epoch("owner-1").unwrap();
        let p = "messaging:tg:1";
        let q = |s: &str| Json::from(json!({"text": s}));
        let (first, _) = admit_quick(
            &mut store,
            epoch,
            p,
            &chat,
            "w-1",
            &q("1"),
            AdmissionIntent::Queue,
        )
        .unwrap();
        let (second, _) = admit_quick(
            &mut store,
            epoch,
            p,
            &chat,
            "w-2",
            &q("2"),
            AdmissionIntent::Queue,
        )
        .unwrap();

        insert_worker(&mut store, "w-run", &chat, epoch, "running");
        assert_eq!(
            store
                .claim_session_input(epoch, &chat, ExpectedHead::Any)
                .unwrap(),
            ClaimOutcome::Busy
        );
        store
            .write_for(WAIT, |tx| {
                tx.execute(
                    "UPDATE worker_executions SET status = 'unknown' WHERE execution_id = 'w-run'",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        assert!(matches!(
            store.claim_session_input(epoch, &chat, ExpectedHead::Any),
            Err(AdmissionError::UnknownExecution)
        ));
        store
            .write_for(WAIT, |tx| {
                tx.execute(
                    "DELETE FROM worker_executions WHERE execution_id = 'w-run'",
                    [],
                )?;
                Ok(())
            })
            .unwrap();

        let ClaimOutcome::Claimed(claimed) = store
            .claim_session_input(epoch, &chat, ExpectedHead::Any)
            .unwrap()
        else {
            panic!("expected Claimed first");
        };
        assert_eq!(claimed.admission_id, first.admission_id);
        insert_worker(&mut store, "w-gen1", &chat, epoch, "running");
        store
            .settle_session_input(SettleAdmission {
                epoch,
                admission_id: &first.admission_id,
                generation: 1,
                outcome: TurnOutcome::Completed,
                stop_note: None,
                result: None,
            })
            .unwrap();
        let ClaimOutcome::Claimed(next) = store
            .claim_session_input(epoch, &chat, ExpectedHead::Any)
            .unwrap()
        else {
            panic!("expected Claimed after worker retired");
        };
        assert_eq!(next.admission_id, second.admission_id);
    }

    #[test]
    fn settle_fences_reject_wrong_status_epoch_and_generation() {
        let (_home, mut store, chat) = store_with_chat();
        let epoch = store.begin_epoch("owner-1").unwrap();
        let p = "messaging:tg:1";
        let (first, _) = admit_quick(
            &mut store,
            epoch,
            p,
            &chat,
            "m-1",
            &Json::from(json!({"text": "one"})),
            AdmissionIntent::Queue,
        )
        .unwrap();
        let (second, _) = admit_quick(
            &mut store,
            epoch,
            p,
            &chat,
            "m-2",
            &Json::from(json!({"text": "two"})),
            AdmissionIntent::Queue,
        )
        .unwrap();
        let ClaimOutcome::Claimed(claimed) = store
            .claim_session_input(epoch, &chat, ExpectedHead::Any)
            .unwrap()
        else {
            panic!("expected Claimed");
        };
        let gen1 = claimed.generation.unwrap();

        for (ep, id, g, expect_epoch) in [
            (epoch, second.admission_id.as_str(), gen1, false),
            (epoch, first.admission_id.as_str(), gen1 + 1, false),
            (epoch + 1, first.admission_id.as_str(), gen1, true),
        ] {
            let err = store
                .settle_session_input(SettleAdmission {
                    epoch: ep,
                    admission_id: id,
                    generation: g,
                    outcome: TurnOutcome::Completed,
                    stop_note: None,
                    result: None,
                })
                .unwrap_err();
            if expect_epoch {
                assert!(matches!(err, AdmissionError::StaleEpoch));
            } else {
                assert!(matches!(err, AdmissionError::StaleGeneration));
            }
        }
        store
            .write_for(WAIT, |tx| {
                tx.execute(
                    "UPDATE sessions SET runtime_generation = ? WHERE id = ?",
                    (gen1 + 1, chat.as_str()),
                )?;
                Ok(())
            })
            .unwrap();
        assert!(matches!(
            store.settle_session_input(SettleAdmission {
                epoch,
                admission_id: &first.admission_id,
                generation: gen1,
                outcome: TurnOutcome::Completed,
                stop_note: None,
                result: None,
            }),
            Err(AdmissionError::StaleGeneration)
        ));
    }

    #[test]
    fn operator_discard_is_idempotent_and_reopen_clears_ended_session() {
        let (_home, mut store, chat) = store_with_chat();
        let epoch = store.begin_epoch("owner-1").unwrap();
        let (first, _) = admit_quick(
            &mut store,
            epoch,
            "messaging:tg:1",
            &chat,
            "m-1",
            &Json::from(json!({"text": "one"})),
            AdmissionIntent::Queue,
        )
        .unwrap();
        let ClaimOutcome::Claimed(claimed) = store
            .claim_session_input(epoch, &chat, ExpectedHead::Any)
            .unwrap()
        else {
            panic!("expected Claimed");
        };
        let gen1 = claimed.generation.unwrap();

        let epoch2 = store.begin_epoch("owner-2").unwrap();
        let (r1, _) = store
            .resolve_unknown_session_input(
                epoch2,
                &first.admission_id,
                gen1,
                UnknownBoundary::Always(&note()),
                false,
            )
            .unwrap();
        let (r2, _) = store
            .resolve_unknown_session_input(
                epoch2,
                &first.admission_id,
                gen1,
                UnknownBoundary::Always(&note()),
                false,
            )
            .unwrap();
        assert_eq!(
            (r1.status, r1.outcome.as_deref(), r2.status),
            (
                AdmissionStatus::Terminal,
                Some("interrupted"),
                AdmissionStatus::Terminal
            )
        );
        assert_eq!(
            store
                .reader()
                .unwrap()
                .active_messages(&chat)
                .unwrap()
                .unwrap()
                .len(),
            1
        );
        assert!(matches!(
            store.resolve_unknown_session_input(
                epoch2,
                &first.admission_id,
                gen1 + 1,
                UnknownBoundary::Always(&note()),
                false
            ),
            Err(AdmissionError::StaleGeneration)
        ));

        store
            .write_for(WAIT, |tx| {
                tx.execute(
                    "UPDATE sessions SET ended_at = 1.0, end_reason = 'done' WHERE id = ?",
                    [chat.as_str()],
                )?;
                Ok(())
            })
            .unwrap();
        store.reopen_session_if_ended(&chat).unwrap();
        let end_reason: Option<String> = store
            .write_for(WAIT, |tx| {
                Ok(tx.query_row(
                    "SELECT end_reason FROM sessions WHERE id = ?",
                    [chat.as_str()],
                    |r| r.get(0),
                )?)
            })
            .unwrap();
        assert_eq!(end_reason, None);
        assert!(matches!(
            store.reopen_session_if_ended(&SessionId::new("missing-chat").unwrap()),
            Err(StoreError::NoSession(_))
        ));
    }

    #[test]
    fn admission_validation_and_reader_lookups() {
        let (_home, mut store, chat) = store_with_chat();
        let epoch = store.begin_epoch("owner-1").unwrap();
        let payload = Json::from(json!({"text": "hello"}));
        let too_long = "a".repeat(1025);
        let ghost = SessionId::new("no-such-session").unwrap();

        assert!(matches!(
            admit_quick(
                &mut store,
                epoch,
                "",
                &chat,
                "r1",
                &payload,
                AdmissionIntent::Queue
            ),
            Err(AdmissionError::InvalidParams)
        ));
        assert!(matches!(
            admit_quick(
                &mut store,
                epoch,
                &too_long,
                &chat,
                "r1",
                &payload,
                AdmissionIntent::Queue
            ),
            Err(AdmissionError::InvalidParams)
        ));
        assert!(matches!(
            admit_quick(
                &mut store,
                epoch + 9,
                "p",
                &chat,
                "r1",
                &payload,
                AdmissionIntent::Queue
            ),
            Err(AdmissionError::StaleEpoch)
        ));
        assert!(matches!(
            admit_quick(
                &mut store,
                epoch,
                "p",
                &ghost,
                "r1",
                &payload,
                AdmissionIntent::Queue
            ),
            Err(AdmissionError::NotFound)
        ));

        let exact_1024 = "b".repeat(1024);
        let (admitted, _) = admit_quick(
            &mut store,
            epoch,
            &exact_1024,
            &chat,
            "hold-req",
            &payload,
            AdmissionIntent::Queue,
        )
        .unwrap();
        let reader = store.reader().unwrap();
        assert_eq!(
            reader
                .get_session_admission(&admitted.admission_id)
                .unwrap()
                .unwrap()
                .admission_id,
            admitted.admission_id
        );
        assert_eq!(
            reader
                .find_session_admission(&exact_1024, &chat, "hold-req")
                .unwrap()
                .unwrap()
                .admission_id,
            admitted.admission_id
        );
        assert!(reader.has_pending_admissions(&[], None).unwrap());
        assert!(
            reader
                .has_pending_admissions(&[chat.as_str()], Some(&[AdmissionStatus::Queued]))
                .unwrap()
        );
        assert!(
            !reader
                .has_pending_admissions(&[ghost.as_str()], Some(&[AdmissionStatus::Queued]))
                .unwrap()
        );
        assert!(!reader.has_pending_admissions(&[], Some(&[])).unwrap());
    }

    #[test]
    fn queue_hold_blocks_claim_and_transfers_on_rehome() {
        let (_home, mut store, chat) = store_with_chat();
        let epoch = store.begin_epoch("owner-1").unwrap();
        let payload = Json::from(json!({"text": "hello"}));
        let (admitted, _) = admit_quick(
            &mut store,
            epoch,
            "messaging:tg",
            &chat,
            "hold-req",
            &payload,
            AdmissionIntent::Queue,
        )
        .unwrap();
        store
            .write_for(WAIT, |tx| {
                meta::set(
                    tx,
                    &format!("{QUEUE_HOLD_PREFIX}{}", chat.as_str()),
                    r#"["hold-req"]"#,
                )?;
                Ok(())
            })
            .unwrap();
        assert!(matches!(
            store.claim_session_input(epoch, &chat, ExpectedHead::Any),
            Err(AdmissionError::QueueHeld)
        ));
        let next = SessionId::new("local-held-next").unwrap();
        store
            .create_session(&NewSession::new(next.clone(), Source::new("cli").unwrap()))
            .unwrap();
        let moved = store
            .rehome_queued_inputs(epoch, &chat, &next, "messaging:")
            .unwrap();
        assert_eq!(moved, vec![admitted.admission_id]);
        assert!(matches!(
            store.claim_session_input(epoch, &next, ExpectedHead::Any),
            Err(AdmissionError::QueueHeld)
        ));
    }

    #[test]
    fn retired_session_replays_matching_tombstone_and_conflicts_on_mismatch() {
        let (_home, mut store, _chat) = store_with_chat();
        let epoch = store.begin_epoch("owner-1").unwrap();
        let principal = "messaging:tg:1";
        let payload = Json::from(json!({"text": "hello"}));
        let retired_sid = SessionId::new("retired-chat").unwrap();
        let digest = digest_for_intent(&retired_sid, &payload, AdmissionIntent::Queue);
        let id_key = terminal_identity_key(principal, retired_sid.as_str(), "ret-1");
        let tomb = json!({
            "seq": 7, "admission_id": "adm-ret-1", "request_id": "ret-1",
            "principal_id": principal, "target_session_id": retired_sid.as_str(),
            "payload_json": for_cell(&canonical(&payload)), "payload_digest": digest,
            "intent": "queue", "status": "terminal", "outcome": "completed"
        })
        .to_string();
        store
            .write_for(WAIT, |tx| {
                meta::set(
                    tx,
                    &format!("{RETIRED_PREFIX}{}", retired_sid.as_str()),
                    "1",
                )?;
                meta::set(tx, &id_key, r#""adm-ret-1""#)?;
                meta::set(tx, &format!("{ADMISSION_PREFIX}adm-ret-1"), &tomb)?;
                Ok(())
            })
            .unwrap();
        let (replayed, created) = admit_quick(
            &mut store,
            epoch,
            principal,
            &retired_sid,
            "ret-1",
            &payload,
            AdmissionIntent::Queue,
        )
        .unwrap();
        assert!(!created && replayed.admission_id == "adm-ret-1");
        assert!(matches!(
            admit_quick(
                &mut store,
                epoch,
                principal,
                &retired_sid,
                "ret-1",
                &Json::from(json!({"text": "different"})),
                AdmissionIntent::Queue
            ),
            Err(AdmissionError::Conflict { .. })
        ));
        assert!(matches!(
            admit_quick(
                &mut store,
                epoch,
                principal,
                &retired_sid,
                "ret-missing",
                &payload,
                AdmissionIntent::Queue
            ),
            Err(AdmissionError::NotFound)
        ));
    }

    #[test]
    fn retained_media_protects_queued_hosted_and_settled_admissions() {
        let (_home, mut store, chat) = store_with_chat();
        let epoch = store.begin_epoch("owner-1").unwrap();
        let root = "/media-root";
        let (sq, sa, sapi, sd, sh) = (
            "a".repeat(64),
            "b".repeat(64),
            "c".repeat(64),
            "d".repeat(64),
            "e".repeat(64),
        );
        let (pq, pa, papi, pd) = (
            format!("{root}/{sq}/q.jpg"),
            format!("{root}/{sa}/a.pdf"),
            format!("{root}/{sapi}/api.png"),
            format!("{root}/{sd}/d.jpg"),
        );
        let (ph_doc, ph_api, ph_bad) = (
            format!("{root}/{sh}/doc.pdf"),
            format!("{root}/{sh}/api_{}.png", "0".repeat(32)),
            format!("{root}/not-a-sha/doc.pdf"),
        );
        admit_quick(
            &mut store,
            epoch,
            "messaging:tg",
            &chat,
            "m-q",
            &Json::from(json!({
                "text": "hi",
                "native_text_v1": {"media": [{"path": pq, "sha256": sq, "size": 10}]},
                "attachments_v1": {"media": [{"path": pa, "sha256": sa, "size": 20}]}
            })),
            AdmissionIntent::Queue,
        )
        .unwrap();
        let hosted_text = format!(
            "x\n[Shared attachment] file: {ph_doc}\n[Shared attachment] file: {ph_api}\n[Shared attachment] file: {ph_bad}\n"
        );
        admit_quick(
            &mut store,
            epoch,
            "hosted:u",
            &chat,
            "hosted:1",
            &Json::from(json!({"text": hosted_text})),
            AdmissionIntent::Queue,
        )
        .unwrap();
        let (done, _) = admit_quick(
            &mut store,
            epoch,
            "messaging:tg",
            &chat,
            "m-d",
            &Json::from(json!({
                "text": "d",
                "native_text_v1": {"media": [{"path": pd, "sha256": sd, "size": 30}]},
                "api_turn_v1": {"media": [{"path": papi, "sha256": sapi, "size": 40}]}
            })),
            AdmissionIntent::Queue,
        )
        .unwrap();
        store
            .cancel_session_input(epoch, &done.admission_id)
            .unwrap();

        let settled = store.reader().unwrap().settled_admission_media().unwrap();
        assert_eq!(settled.len(), 1);
        assert_eq!(
            (
                settled[0].path.as_str(),
                settled[0].sha256.as_str(),
                settled[0].size
            ),
            (pd.as_str(), sd.as_str(), 30)
        );
        let refs = vec![
            (pq.clone(), sq),
            (pa.clone(), sa),
            (papi.clone(), sapi),
            (pd.clone(), sd),
            (ph_doc.clone(), sh.clone()),
            (ph_api.clone(), sh),
            (ph_bad.clone(), "not-a-sha".to_owned()),
        ];
        let (unheld, held) = store.unheld_admission_media(&refs, 0, false, root).unwrap();
        for hold in [&pq, &pa, &papi, &ph_doc] {
            assert!(held.contains(hold) && !unheld.contains(hold));
        }
        for release in [&pd, &ph_api, &ph_bad] {
            assert!(unheld.contains(release));
        }
    }

    #[test]
    fn history_media_mentions_honors_after_id_and_retain_flag() {
        let (_home, mut store, chat) = store_with_chat();
        let root = "/media-root";
        let (sh1, sh2) = ("1".repeat(64), "2".repeat(64));
        let (ph1, ph2) = (
            format!("{root}/{sh1}/old.jpg"),
            format!("{root}/{sh2}/new.jpg"),
        );
        store
            .append_batch(&chat, &[row(UserMessage::new(format!("r {sh1}/old.jpg")))])
            .unwrap();
        let (m1, seen1) = store
            .reader()
            .unwrap()
            .history_media_mentions(&[(ph1.clone(), sh1.clone())])
            .unwrap();
        assert!(m1 > 0 && seen1.contains(&ph1));
        store
            .append_batch(&chat, &[row(UserMessage::new(format!("r {sh2}\\new.jpg")))])
            .unwrap();

        let refs = vec![(ph1.clone(), sh1), (ph2.clone(), sh2)];
        let (unheld_after, held_after) =
            store.unheld_admission_media(&refs, m1, true, root).unwrap();
        assert!(held_after.contains(&ph2) && !unheld_after.contains(&ph2));
        assert!(unheld_after.contains(&ph1));

        let (_, held_all) = store.unheld_admission_media(&refs, 0, true, root).unwrap();
        assert!(held_all.contains(&ph1) && held_all.contains(&ph2));

        let (unheld_off, _) = store.unheld_admission_media(&refs, 0, false, root).unwrap();
        assert!(unheld_off.contains(&ph1) && unheld_off.contains(&ph2));
    }
}
