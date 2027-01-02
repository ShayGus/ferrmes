//! Durable waiting queue of a chat app (`session_admissions` with `native_text_v1` envelope) and
//! content-addressed retained media (`cache/documents/native-inputs/<sha256>/<name>`).
//!
//! Ported from `gateway/session_envelope.py`, `gateway/session_ingress.py`,
//! `gateway/session_ingress_media.py`, `gateway/session_unattended_unknown.py`, and
//! `gateway/run_runtime.py` of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::{HashMap, HashSet},
    fs::{self, DirBuilder, File, OpenOptions, Permissions},
    io::{self, Read as _, Write as _},
    os::unix::fs::{
        DirBuilderExt as _, MetadataExt as _, OpenOptionsExt as _, PermissionsExt as _,
    },
    path::{Path, PathBuf},
    sync::{
        Arc, LazyLock, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use chrono::{DateTime, SecondsFormat, Utc};
use ferrmes_channels::{
    Attachment, AutoSkill, MessageEvent, MessageKind, Platform, RawMessage, Recipient,
    RepliedMessage, SessionSource,
};
use ferrmes_storage::{
    AdmissionError, AdmissionIntent, AdmissionRow, AdmissionStatus, MediaRef, NewAdmission,
    SettleAdmission, TurnOutcome, UnknownBoundary, iso_local, parse_iso_epoch,
};
use ferrmes_tools::json_fmt::compact_ascii_json;
use ferrmes_types::{Json, SessionId as SavedId};
use rustix::fs::{Mode, OFlags};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use tokio::{
    task::spawn_blocking,
    time::{sleep, timeout},
};
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use super::{
    chats::{self, Place},
    connection::Connection,
    delivery::{LedgerBracket, to as recipient_to},
    runner::Bot,
    turn::Turns,
    webhook,
};
use crate::gateway::{
    Gateway,
    plugins::live_settings,
    session::{AUTOMATION_INTERRUPTED_NOTICE, boundary_with, is_unattended, scope_in},
    storage::StorageError,
};

const RUN: &str = "gateway.run";
/// The reason of a pause while the bot has no connection.
pub(super) const NOT_FOUND: &str = "not_found";
/// The reason if the saved message and its conversation no longer fit.
pub(super) const CONFLICT: &str = "admission_conflict";
const INGRESS_LOG: &str = "gateway.session_ingress";
const LATE_LOG: &str = "gateway.session_native_recovery_routes";
const UNATTENDED_LOG: &str = "gateway.session_unattended_unknown";

/// Default per-admission retained media size cap (128 MiB, matching Hermes `DEFAULT_INBOUND_MEDIA_MAX_BYTES`).
const DEFAULT_MAX_INBOUND_MEDIA_BYTES: u64 = 128 * 1024 * 1024;
/// Settled retained media cache lifetime (`MEDIA_CACHE_MAX_AGE_HOURS = 24`).
const MEDIA_CACHE_MAX_AGE_SECS: f64 = 24.0 * 3600.0;
/// Minimum interval between settled-media age sweeps per home (`_SWEEP_INTERVAL_S`).
const SWEEP_INTERVAL_SECS: f64 = 3600.0;
const NOTICE_SEND_TIMEOUT: Duration = Duration::from_secs(60);
pub(super) const NOTICE_SHUTDOWN_GRACE: Duration = Duration::from_secs(5);

pub(super) const QUEUE_FULL_REPLY: &str = "⏳ Too many messages are already waiting in this conversation; send this again after the current reply.";
pub(super) const ALREADY_ADMITTED_REPLY: &str = "⚠️ ferrmes already received a different message under this message id, so this version was not saved. Send it again as a new message to continue.";
pub(super) const MEDIA_SIZE_LIMIT_REPLY: &str =
    "⚠️ This message's attachments exceed the inbound media size limit and were not saved.";
pub(super) const UNKNOWN_PAUSED_REPLY: &str = "⚠️ This conversation is paused on an interrupted turn whose outcome is unknown. Use /discard to acknowledge it, or /reset to start fresh.";
pub(super) const LOST_CHAT_TURN_NOTICE: &str = "ferrmes restarted before it finished your last message, so that request was stopped and will not be run again. It may have partly run: check what it did before you send it again. The conversation is not paused, so your next message runs normally.";

/// In-process coordination between concurrent media captures and unheld-media releases
/// (`_leases`, `_releases`, `_lease_lock` in `gateway/session_ingress_media.py`).
#[derive(Default)]
struct MediaState {
    leases: HashMap<String, usize>,
    releases: HashMap<u64, HashSet<String>>,
    last_sweep: HashMap<PathBuf, f64>,
}

static MEDIA_STATE: LazyLock<Mutex<MediaState>> = LazyLock::new(Mutex::default);
static NEXT_RELEASE_ID: AtomicU64 = AtomicU64::new(1);

impl MediaState {
    fn touch(&mut self, path: &str) {
        for touched in self.releases.values_mut() {
            touched.insert(path.to_owned());
        }
    }
}

/// Holds captured paths against concurrent `release_unheld_media` until admission commits or fails.
struct CaptureLease {
    held: Vec<String>,
}

impl CaptureLease {
    fn new() -> Self {
        Self { held: Vec::new() }
    }

    fn record_under_lock(&mut self, state: &mut MediaState, path: String) {
        *state.leases.entry(path.clone()).or_insert(0) += 1;
        state.touch(&path);
        self.held.push(path);
    }

    fn drop_paths(&mut self, drop_set: &HashSet<String>) {
        if self.held.is_empty() || drop_set.is_empty() {
            return;
        }
        let mut state = MEDIA_STATE.lock().unwrap_or_else(PoisonError::into_inner);
        let mut remaining = Vec::with_capacity(self.held.len());
        for path in self.held.drain(..) {
            if drop_set.contains(&path) {
                release_one_lease(&mut state, &path);
            } else {
                remaining.push(path);
            }
        }
        self.held = remaining;
    }

    fn release_all(&mut self) {
        if self.held.is_empty() {
            return;
        }
        let mut state = MEDIA_STATE.lock().unwrap_or_else(PoisonError::into_inner);
        for path in self.held.drain(..) {
            release_one_lease(&mut state, &path);
        }
    }
}

impl Drop for CaptureLease {
    fn drop(&mut self) {
        self.release_all();
    }
}

fn release_one_lease(state: &mut MediaState, path: &str) {
    state.touch(path);
    if let Some(count) = state.leases.get_mut(path) {
        *count = count.saturating_sub(1);
        if *count == 0 {
            state.leases.remove(path);
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub(super) enum QueueError {
    #[error("invalid_params: {0}")]
    InvalidParams(&'static str),
    #[error("storage_unavailable: {0}")]
    StorageUnavailable(String),
    /// The gateway does not know the connection that the message came through (`AuthorityRefusal`).
    #[error("{0}")]
    Unproven(&'static str),
    #[error("{0}")]
    Chat(#[from] chats::ChatError),
    #[error("{0}")]
    Admission(#[from] AdmissionError),
    #[error("{0}")]
    Storage(#[from] StorageError),
}

impl QueueError {
    /// The reason of Hermes for a refusal that stays the same when the message comes again (`_PERMANENT_REFUSALS`).
    pub(super) const fn refusal(&self) -> Option<&'static str> {
        match self {
            Self::InvalidParams(_) | Self::Admission(AdmissionError::InvalidParams) => {
                Some("invalid_params")
            }
            Self::Admission(AdmissionError::Conflict { .. }) => Some("admission_conflict"),
            Self::Admission(AdmissionError::NotFound) => Some(NOT_FOUND),
            Self::Unproven(reason) => Some(reason),
            _ => None,
        }
    }
}

/// Why no turn answers a message, in words for its sender.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    MediaSize,
    QueueFull,
    AlreadyAdmitted,
    Paused,
}

impl Refusal {
    pub(super) const fn text(self) -> &'static str {
        match self {
            Self::MediaSize => MEDIA_SIZE_LIMIT_REPLY,
            Self::QueueFull => QUEUE_FULL_REPLY,
            Self::AlreadyAdmitted => ALREADY_ADMITTED_REPLY,
            Self::Paused => UNKNOWN_PAUSED_REPLY,
        }
    }
}

/// Outcome of admitting a message into `session_admissions`.
#[derive(Debug)]
pub(super) enum AdmitOutcome {
    /// Durably queued (or already running) on `owner`.
    Admitted {
        owner: SavedId,
        admission_id: String,
    },
    /// Exact replay of an already-settled turn; nothing to send or run.
    AlreadyTerminal,
    /// Exact replay of a lost chat turn that just self-settled (and notified its chat).
    UnknownSettled,
    Refused(Refusal),
}

/// Result of preflighting the FIFO head of a conversation before claiming it.
pub(super) enum Preflight {
    Ready(Box<MessageEvent>),
    /// Sender is no longer authorized under the current allowlist; leave queued untouched.
    Unauthorized,
    /// Route moved to another conversation; refuse head.
    RouteMoved,
    /// Retained media missing or corrupted; leave paused.
    BrokenMedia(String),
    /// The connection that the message came through is not there (`AuthorityRefusal`); leave queued untouched.
    Paused(&'static str),
}

/// `<home>/cache/documents/native-inputs` (unresolved).
pub(in crate::gateway) fn native_inputs_store(home: &Path) -> PathBuf {
    home.join("cache").join("documents").join("native-inputs")
}

/// Stable principal ID for a sender and chat (`messaging:[null,platform,chat,thread,user]`, in ASCII).
pub(super) fn principal_id(source: &SessionSource) -> String {
    let tuple = Json::from(json!([
        null,
        source.platform.as_str(),
        source.chat_id,
        source.thread_id,
        source.user_id,
    ]));
    format!("messaging:{}", compact_ascii_json(&tuple))
}

/// Stable request ID for a message event.
pub(super) fn request_id(event: &MessageEvent) -> String {
    if event.message_id.is_empty() {
        return Uuid::new_v4().simple().to_string();
    }
    if let Some(rev) = event.edit_revision.as_deref().filter(|rev| !rev.is_empty()) {
        return format!("{}:edit:{rev}", event.message_id);
    }
    event.message_id.clone()
}

/// Selects the true FIFO head matching `Store::claim_session_input`
/// (`ORDER BY (intent = 'redirect') DESC, seq ASC`).
pub(in crate::gateway) fn select_fifo_head(rows: &[AdmissionRow]) -> Option<&AdmissionRow> {
    rows.iter()
        .filter(|row| row.status == AdmissionStatus::Queued)
        .min_by_key(|row| (row.intent != AdmissionIntent::Redirect, row.seq))
}

/// Whether a `session_admissions` row is a self-settling chat message (`is_chat_message` in Hermes).
pub(super) fn is_self_settling_chat_turn(row: &AdmissionRow) -> bool {
    row.payload.get("native_text_v1").is_some() && !row.request_id.starts_with("hosted:")
}

/// Whether nobody can send the message of this row again, see [`is_unattended`].
fn has_no_person(row: &AdmissionRow) -> bool {
    is_unattended(&row.principal_id, &row.payload)
}

/// Admits a `MessageEvent` into `session_admissions`, capturing any local attachments
/// into `<home>/cache/documents/native-inputs/<sha256>/<name>` first.
pub(super) async fn admit_message(
    gateway: &Arc<Gateway>,
    bot: &Arc<Bot>,
    place: &Place,
    event: &MessageEvent,
    channel: Option<&Connection>,
    intent: AdmissionIntent,
) -> Result<AdmitOutcome, QueueError> {
    let provenance = match channel {
        Some(channel) => {
            Some(provenance(gateway, channel, &event.source).map_err(QueueError::Unproven)?)
        }
        // A relay vouches for a message only while it is there.
        None if event.source.relay.is_some() => return Err(QueueError::Unproven(NOT_FOUND)),
        None => None,
    };
    let (chat_id, _entry) = chats::route(gateway, place, &event.source).await?;
    let owner_query = chat_id.clone();
    let owner = gateway
        .storage
        .read(move |reader| reader.logical_owner(&owner_query))
        .await?;
    let cleaned = drop_non_local_attachments(event);
    let (fresh_media, mut lease) = match capture_event_media(gateway.home.path(), &cleaned).await {
        Ok(captured) => captured,
        Err(QueueError::InvalidParams("media_size_limit")) => {
            return Ok(AdmitOutcome::Refused(Refusal::MediaSize));
        }
        Err(err) => return Err(err),
    };

    let principal = principal_id(&cleaned.source);
    let req_id = request_id(&cleaned);
    let raw_payload = build_native_payload(&place.route, &cleaned, &fresh_media, provenance);
    let payload = match reconcile_native_retry(
        gateway,
        &principal,
        &owner,
        &req_id,
        raw_payload,
        &fresh_media,
        &mut lease,
    )
    .await
    {
        Ok(payload) => payload,
        Err(err) => {
            lease.release_all();
            if !fresh_media.is_empty() {
                let _ = release_unheld_media(gateway, &fresh_media, false).await;
            }
            return Err(err);
        }
    };

    let epoch: i64 = gateway.identity.epoch.into();
    let owner_for_write = owner.clone();
    let principal_for_write = principal.clone();
    let req_for_write = req_id.clone();
    let admit_res = gateway
        .storage
        .write(move |store| {
            Ok(store.admit_session_input(NewAdmission {
                epoch,
                principal_id: &principal_for_write,
                session_id: &owner_for_write,
                request_id: &req_for_write,
                payload: &payload,
                intent,
                api: None,
            }))
        })
        .await?;

    match admit_res {
        Ok((row, _created)) => {
            lease.release_all();
            match row.status {
                AdmissionStatus::Terminal => Ok(AdmitOutcome::AlreadyTerminal),
                AdmissionStatus::Unknown => {
                    if settle_unknown_chat_turns(gateway, bot, &owner).await {
                        Ok(AdmitOutcome::UnknownSettled)
                    } else {
                        Ok(AdmitOutcome::Refused(Refusal::Paused))
                    }
                }
                AdmissionStatus::Queued | AdmissionStatus::Started => Ok(AdmitOutcome::Admitted {
                    owner,
                    admission_id: row.admission_id,
                }),
            }
        }
        Err(err) => {
            lease.release_all();
            if !fresh_media.is_empty() {
                let _ = release_unheld_media(gateway, &fresh_media, false).await;
            }
            not_admitted(err, event)
        }
    }
}

fn not_admitted(problem: AdmissionError, event: &MessageEvent) -> Result<AdmitOutcome, QueueError> {
    match problem {
        AdmissionError::QueueFull => Ok(AdmitOutcome::Refused(Refusal::QueueFull)),
        AdmissionError::Conflict {
            field: Some("request_id"),
            ..
        } => {
            // The receipt of a message from a connector has a line of its own.
            if event.source.relay.is_none() {
                warn!(
                    target: INGRESS_LOG,
                    "Native message {} refused: its id is already admitted with other content",
                    event.message_id
                );
            }
            Ok(AdmitOutcome::Refused(Refusal::AlreadyAdmitted))
        }
        other => Err(QueueError::Admission(other)),
    }
}

async fn capture_event_media(
    home: &Path,
    cleaned: &MessageEvent,
) -> Result<(Vec<MediaRef>, CaptureLease), QueueError> {
    if cleaned.attachments.is_empty() {
        return Ok((Vec::new(), CaptureLease::new()));
    }
    let max_bytes = max_inbound_media_bytes(home);
    let home = home.to_owned();
    let attachments = cleaned.attachments.clone();
    spawn_blocking(move || {
        let mut lease = CaptureLease::new();
        let refs = capture_native_media(&home, &attachments, max_bytes, &mut lease)?;
        Ok::<_, QueueError>((refs, lease))
    })
    .await
    .map_err(|err| QueueError::StorageUnavailable(err.to_string()))?
}

/// Settles all self-settling `unknown` turns on `owner` and tells the person of each one once per winning
/// resolution. Returns `true` if at least one row settled (here or by a concurrent caller).
pub(super) async fn settle_unknown_chat_turns(
    gateway: &Arc<Gateway>,
    bot: &Arc<Bot>,
    owner: &SavedId,
) -> bool {
    let owner_q = owner.clone();
    let rows = match gateway
        .storage
        .read(move |reader| reader.list_session_admissions(&owner_q, true))
        .await
    {
        Ok(rows) => rows,
        Err(problem) => {
            warn!(target: UNATTENDED_LOG, "Could not list pending admissions for {owner}: {problem}");
            return false;
        }
    };
    let mut groups: HashMap<(Option<i64>, Option<i64>), Vec<AdmissionRow>> = HashMap::new();
    for row in rows {
        if row.status == AdmissionStatus::Unknown {
            groups
                .entry((row.owner_epoch, row.generation))
                .or_default()
                .push(row);
        }
    }
    let epoch: i64 = gateway.identity.epoch.into();
    let mut settled_any = false;
    for group in groups.into_values() {
        if !(group.iter()).all(|row| has_no_person(row) || is_self_settling_chat_turn(row)) {
            continue;
        }
        let has_person = !group.iter().all(has_no_person);
        let Some(head) = group.into_iter().next() else {
            continue;
        };
        let Some(generation) = head.generation else {
            continue;
        };
        let admission_id = head.admission_id.clone();
        let res = gateway
            .storage
            .write(move |store| {
                let notice = if has_person {
                    LOST_CHAT_TURN_NOTICE
                } else {
                    AUTOMATION_INTERRUPTED_NOTICE
                };
                Ok(store.resolve_unknown_session_input(
                    epoch,
                    &admission_id,
                    generation,
                    UnknownBoundary::Always(&boundary_with(notice)),
                    has_person,
                ))
            })
            .await;
        match res {
            Ok(Ok((resolved, _rev))) => {
                settled_any = true;
                let _ = release_admission_media(gateway, &head.admission_id).await;
                if has_person && resolved.outcome.as_deref() == Some("interrupted") {
                    info!(
                        target: UNATTENDED_LOG,
                        "Lost chat turn {} on session {} settled interrupted (not replayed); telling the chat",
                        head.admission_id,
                        owner
                    );
                    dispatch_lost_turn_notice(gateway, bot, head);
                }
            }
            Ok(Err(AdmissionError::StaleGeneration)) if has_person => {
                // Another caller won this exact transition and owns its chat notice.
                settled_any = true;
            }
            Ok(Err(other)) => {
                warn!(
                    target: UNATTENDED_LOG,
                    "Lost admission {} left unknown: {other}",
                    head.admission_id
                );
            }
            Err(problem) => {
                warn!(
                    target: UNATTENDED_LOG,
                    "Lost admission {} left unknown: {problem}",
                    head.admission_id
                );
            }
        }
    }
    settled_any
}

fn dispatch_lost_turn_notice(gateway: &Arc<Gateway>, bot: &Arc<Bot>, row: AdmissionRow) {
    let Some((source, route)) = restore_native_source(&row.payload).zip(route_of(&row.payload))
    else {
        warn!(
            target: UNATTENDED_LOG,
            "Lost chat turn {} settled, but its source could not be restored",
            row.admission_id
        );
        return;
    };
    let (gateway, bot_clone) = (Arc::clone(gateway), Arc::clone(bot));
    let admission_id = row.admission_id;
    bot.spawn_lost_turn_notice(async move {
        let Some(channel) = bot_clone.channel() else {
            warn!(
                target: UNATTENDED_LOG,
                "Lost chat turn {admission_id} settled, but no connected adapter could tell its chat"
            );
            return;
        };
        let to = Recipient {
            notify: Some(true),
            ..recipient_to(&source, None)
        };
        let text = format!("⚠️ {LOST_CHAT_TURN_NOTICE}");
        let source = SessionSource {
            message_id: None,
            ..source
        };
        let home = gateway.home.path();
        let mut answer = LedgerBracket {
            gateway: &gateway,
            bot: &bot_clone,
            yaml: &live_settings().all(home),
            route: &route,
            scope: &scope_in(home),
            event: &MessageEvent::new(source, "", MessageKind::Text, RawMessage::None),
            is_ephemeral: false,
            turn_token: None,
        };
        let sent = answer.send_final(&channel, to, &text);
        match timeout(NOTICE_SEND_TIMEOUT, sent).await {
            Ok(Ok(_)) => {}
            Ok(Err(problem)) => {
                warn!(
                    target: UNATTENDED_LOG,
                    "Lost chat turn {admission_id} settled, but telling its chat failed: {}",
                    problem.text
                );
            }
            Err(_) => {
                warn!(
                    target: UNATTENDED_LOG,
                    "Lost chat turn {admission_id} settled, but its chat notice timed out after {:.0}s",
                    NOTICE_SEND_TIMEOUT.as_secs_f64()
                );
            }
        }
    });
}

fn route_of(payload: &Json) -> Option<String> {
    let payload: Value = serde_json::from_str(payload.as_str()).ok()?;
    payload
        .pointer("/native_text_v1/route")?
        .as_str()
        .map(str::to_owned)
}

/// Cancels all queued `messaging:` admissions on `place`'s current session (`/stop` and `/new`) and
/// releases their unheld retained media.
pub(super) async fn cancel_queued_for_route(gateway: &Gateway, place: &Place) -> usize {
    let Ok(Some(entry)) = chats::entry(gateway, place).await else {
        return 0;
    };
    let Some(session_id) = entry["session_id"]
        .as_str()
        .and_then(|id| SavedId::new(id).ok())
    else {
        return 0;
    };
    cancel_queued_for_session(gateway, &session_id).await
}

/// Cancels all queued `messaging:` admissions on `session_id`'s logical owner.
pub(super) async fn cancel_queued_for_session(gateway: &Gateway, session_id: &SavedId) -> usize {
    let query = session_id.clone();
    let Ok(owner) = gateway
        .storage
        .read(move |reader| reader.logical_owner(&query))
        .await
    else {
        return 0;
    };
    let epoch: i64 = gateway.identity.epoch.into();
    let cancelled = match gateway
        .storage
        .write(move |store| {
            Ok(store.cancel_queued_by_principal_prefix(epoch, &owner, "messaging:"))
        })
        .await
    {
        Ok(Ok(rows)) => rows,
        Ok(Err(err)) => {
            debug!(target: RUN, "cancel_queued_by_principal_prefix failed: {err}");
            return 0;
        }
        Err(err) => {
            debug!(target: RUN, "cancel_queued_by_principal_prefix storage failed: {err}");
            return 0;
        }
    };
    let count = cancelled.len();
    for row in cancelled {
        let _ = release_admission_media(gateway, &row.admission_id).await;
    }
    count
}

/// Moves queued `messaging:` admissions from `old_id`'s logical owner onto `new_id` after
/// compression-exhaustion auto-reset.
pub(super) async fn rehome_queued_after_reset(
    gateway: &Gateway,
    app: &str,
    old_id: &SavedId,
    new_id: &SavedId,
) -> usize {
    let query = old_id.clone();
    let Ok(old_owner) = gateway
        .storage
        .read(move |reader| reader.logical_owner(&query))
        .await
    else {
        return 0;
    };
    let epoch: i64 = gateway.identity.epoch.into();
    let new_owned = new_id.clone();
    match gateway
        .storage
        .write(move |store| {
            Ok(store.rehome_queued_inputs(epoch, &old_owner, &new_owned, "messaging:"))
        })
        .await
    {
        Ok(Ok(moved)) => moved.len(),
        Ok(Err(err)) => {
            warn!(target: RUN, "Rehoming queued {app} admissions failed: {err}");
            0
        }
        Err(err) => {
            warn!(target: RUN, "Rehoming queued {app} admissions failed: {err}");
            0
        }
    }
}

/// Read-only preflight of a queued `native_text_v1` admission before claiming it
/// (`check_native_route` in `gateway/session_envelope.py`).
pub(super) async fn preflight_head(
    gateway: &Gateway,
    bot: &Bot,
    place: &Place,
    owner: &SavedId,
    row: &AdmissionRow,
) -> Preflight {
    let provenance = provenance_of(&row.payload);
    if let Some(provenance) = &provenance {
        let Some(channel) = bot.channel() else {
            return Preflight::Paused(NOT_FOUND);
        };
        let source = restore_native_source(&row.payload);
        let current = source.map_or(Err("invalid_params"), |source| {
            self::provenance(gateway, &channel, &source)
        });
        match current {
            Ok(current) if current == *provenance => {}
            Ok(_) => return Preflight::Paused("profile_mismatch"),
            Err(reason) => return Preflight::Paused(reason),
        }
    }
    let home = gateway.home.path().to_owned();
    let payload = row.payload.clone();
    let event = match spawn_blocking(move || restore_native_event(&home, &payload)).await {
        Ok(Ok(event)) => event,
        Ok(Err(err)) => return Preflight::BrokenMedia(err.to_string()),
        Err(err) => return Preflight::BrokenMedia(err.to_string()),
    };
    // Verify current allowlist authorization BEFORE claiming or consuming the row.
    if !bot.access.may_use(&event.source) {
        warn!(
            target: "gateway.session_envelope",
            "Native admission refused: permission_denied (user_not_authorized) platform={} chat={} message={}",
            event.source.platform.as_str(),
            event.source.chat_id,
            event.message_id
        );
        return Preflight::Unauthorized;
    }
    let is_webhook = event.source.platform == Platform::Webhook;
    let envelope = row.payload.get("native_text_v1");
    let of_webhook = |name| envelope.as_ref()?.get(name);
    let stored_route = envelope
        .as_ref()
        .and_then(|env| env.get("route"))
        .and_then(|val| val.to_text())
        .and_then(|text| text.as_str().ok().map(str::to_owned));
    if stored_route.as_deref() != Some(place.route.as_str())
        || (is_webhook
            && Place::of(gateway, &bot.live.now(), &event.source, false).route != place.route)
    {
        return Preflight::RouteMoved;
    }
    let Ok(Some(entry)) = chats::entry(gateway, place).await else {
        return Preflight::RouteMoved;
    };
    let Some(entry_sid) = entry["session_id"]
        .as_str()
        .and_then(|id| SavedId::new(id).ok())
    else {
        return Preflight::RouteMoved;
    };
    let current_owner = gateway
        .storage
        .read(move |reader| reader.logical_owner(&entry_sid))
        .await
        .ok();
    if current_owner.as_ref() != Some(owner) {
        return Preflight::RouteMoved;
    }
    let Some(channel) = bot.channel() else {
        return Preflight::Paused(NOT_FOUND);
    };
    if is_webhook {
        let digest = of_webhook("webhook_route").and_then(|digest| digest.to_text());
        let digest = digest.as_ref().and_then(|digest| digest.as_str().ok());
        let destination = of_webhook("webhook_delivery");
        let destination = destination.and_then(|json| serde_json::from_str(json.as_str()).ok());
        let destination = destination.unwrap_or_default();
        let chat = &event.source.chat_id;
        if let Err(reason) = channel.check_delivery(chat, digest, &destination).await {
            return match reason {
                CONFLICT => Preflight::RouteMoved,
                reason => Preflight::Paused(reason),
            };
        }
    }
    Preflight::Ready(Box::new(event))
}

/// Recovers queued and unknown native sessions of this chat app at the start, and never after a later connection
/// (`recover_gateway_native_sessions` in `gateway/run_runtime.py`).
pub(super) async fn recover_native_sessions(gateway: &Arc<Gateway>, bot: &Arc<Bot>) {
    if let Err(problem) = try_to_recover(gateway, bot).await {
        warn!(target: RUN, "Native session recovery scan failed: {problem}");
    }
}

/// [`recover_native_sessions`] after the relay got a new connection. Returns whether it could read what waits
/// (`recover_after_late_connection` in `gateway/session_native_recovery_routes.py`).
pub(super) async fn recover_after_late_connection(gateway: &Arc<Gateway>, bot: &Arc<Bot>) -> bool {
    let Err(problem) = try_to_recover(gateway, bot).await else {
        return true;
    };
    let id = gateway.home.id();
    warn!(target: LATE_LOG, "Native recovery after a late Relay connection failed ({id}): {problem}");
    false
}

/// The next tries after [`recover_after_late_connection`] failed. The connector brings none of the messages again.
pub(super) async fn retry_recovery(gateway: &Arc<Gateway>, bot: &Arc<Bot>) {
    for seconds in [5, 30, 120, 300] {
        sleep(Duration::from_secs(seconds)).await;
        if recover_after_late_connection(gateway, bot).await {
            return;
        }
    }
    let id = gateway.home.id();
    error!(target: LATE_LOG, "Native recovery for {id} gave up; queued input runs at the next restart or reconnect");
}

async fn try_to_recover(gateway: &Arc<Gateway>, bot: &Arc<Bot>) -> Result<(), StorageError> {
    let Some(channel) = bot.channel() else {
        return Ok(());
    };
    if bot.live.app.platform() == Platform::Webhook {
        webhook::end_settled(gateway, bot).await;
    }
    let pending = gateway.storage.read(|reader| {
        reader.pending_admission_targets(&[AdmissionStatus::Queued, AdmissionStatus::Unknown], None)
    });
    let pending: HashSet<String> = pending.await?.into_iter().collect();
    if pending.is_empty() {
        return Ok(());
    }
    let scope = scope_in(gateway.home.path());
    let scope_q = scope.clone();
    let routes = gateway
        .storage
        .read(move |reader| reader.routing_entries(&scope_q));
    for route in routes.await? {
        recover_one_native_route(gateway, bot, &channel, &pending, &scope, &route).await;
    }
    Ok(())
}

async fn recover_one_native_route(
    gateway: &Arc<Gateway>,
    bot: &Arc<Bot>,
    channel: &Arc<Connection>,
    pending: &HashSet<String>,
    scope: &str,
    route: &ferrmes_storage::RoutingEntry,
) {
    let Ok(entry) = serde_json::from_str::<Value>(&route.entry_json) else {
        return;
    };
    let app = entry["platform"].as_str().unwrap_or_default();
    if !bot.serves(gateway, app) || entry["origin"].is_null() {
        return;
    }
    let Some(sid) = entry["session_id"]
        .as_str()
        .and_then(|id| SavedId::new(id).ok())
    else {
        return;
    };
    let Ok(owner) = gateway
        .storage
        .read(move |reader| reader.logical_owner(&sid))
        .await
    else {
        return;
    };
    if !pending.contains(owner.as_str()) {
        return;
    }
    if channel.relay().is_some()
        && let Some(source) = recovered_source(gateway, channel, &entry, &owner).await
    {
        channel.prime(&source);
    }
    let _ = settle_unknown_chat_turns(gateway, bot, &owner).await;
    let owner_q = owner.clone();
    let Ok(queued) = gateway
        .storage
        .read(move |reader| reader.list_session_admissions(&owner_q, true))
        .await
    else {
        return;
    };
    let Some(head) = select_fifo_head(&queued).filter(|row| is_self_settling_chat_turn(row)) else {
        return;
    };
    let place = Place {
        route: route.session_key.clone(),
        scope: scope.to_owned(),
    };
    match preflight_head(gateway, bot, &place, &owner, head).await {
        Preflight::Ready(_) => {
            let talk = bot.desk.talks.of(&place.route);
            if let Some(run) = talk.begin_drain() {
                let turns = Turns {
                    gateway: Arc::clone(gateway),
                    bot: Arc::clone(bot),
                    place,
                    talk,
                };
                bot.desk
                    .spawn(turns.drain(Arc::clone(channel), run, owner.clone()));
                info!(
                    target: "gateway.run_runtime",
                    "Native session startup recovery {owner} ({}): scheduled",
                    gateway.home.id()
                );
            }
        }
        Preflight::Unauthorized => {
            info!(
                target: "gateway.run_runtime",
                "Native session startup recovery {owner} ({}): permission_denied (kept queued)",
                gateway.home.id()
            );
        }
        Preflight::RouteMoved => {
            info!(
                target: "gateway.run_runtime",
                "Native session startup recovery {owner} ({}): admission_conflict",
                gateway.home.id()
            );
        }
        Preflight::Paused(reason) => {
            info!(
                target: "gateway.run_runtime",
                "Native session startup recovery {owner} ({}): {reason}",
                gateway.home.id()
            );
        }
        Preflight::BrokenMedia(reason) => {
            warn!(
                target: "gateway.run_runtime",
                "Native session startup recovery {owner} ({}): {reason}",
                gateway.home.id()
            );
        }
    }
}

/// Who wrote last in a conversation (`recovered_native_source` in `gateway/session_native_recovery_routes.py`). The
/// newest saved message names them if the relay of now still vouches for it. An older route says it otherwise.
async fn recovered_source(
    gateway: &Gateway,
    channel: &Connection,
    entry: &Value,
    owner: &SavedId,
) -> Option<SessionSource> {
    let owner = owner.clone();
    let rows = gateway
        .storage
        .read(move |reader| reader.list_session_admissions(&owner, false));
    let rows = rows.await.unwrap_or_default();
    let mut saved = rows.iter().rev().map(|row| &row.payload);
    let newest = saved.find_map(|payload| Some((restore_native_source(payload)?, payload)));
    if let Some((source, payload)) = newest
        && provenance(gateway, channel, &source).ok() == provenance_of(payload)
    {
        return Some(source);
    }
    chats::source_of(entry["origin"].as_object()?)
}

/// Cancels a single queued admission by id (used when `/stop` or `/new` fenced an in-flight admit). Returns whether it
/// waits no longer.
pub(super) async fn cancel_fenced_admission(gateway: &Gateway, admission_id: &str) -> bool {
    let epoch: i64 = gateway.identity.epoch.into();
    let id = admission_id.to_owned();
    let cancelled = gateway
        .storage
        .write(move |store| {
            let cancelled = store.cancel_session_input(epoch, &id);
            if let Err(err) = &cancelled {
                debug!(target: RUN, "Cancelling fenced admission {id} skipped: {err}");
            }
            Ok(cancelled.is_ok())
        })
        .await
        .unwrap_or_else(|problem| {
            debug!(target: RUN, "Cancelling fenced admission failed: {problem}");
            false
        });
    let _ = release_admission_media(gateway, admission_id).await;
    cancelled
}

/// Whether no turn takes the message any more, or takes it again.
pub(super) async fn is_settled(gateway: &Gateway, admission_id: &str) -> bool {
    let id = admission_id.to_owned();
    let found = gateway
        .storage
        .read(move |reader| reader.get_session_admission(&id));
    let row = found.await.ok().flatten();
    row.is_none_or(|row| {
        matches!(
            row.status,
            AdmissionStatus::Terminal | AdmissionStatus::Unknown
        )
    })
}

/// Fallback settlement for a claimed admission whose turn aborted before `Session::end_turn`.
pub(super) async fn settle_claimed_fallback(
    gateway: &Gateway,
    admission_id: &str,
    generation: i64,
    outcome: TurnOutcome,
) {
    let epoch: i64 = gateway.identity.epoch.into();
    let id = admission_id.to_owned();
    if let Err(problem) = gateway
        .storage
        .write(move |store| {
            if let Err(err) = store.settle_session_input(SettleAdmission {
                epoch,
                admission_id: &id,
                generation,
                outcome,
                stop_note: None,
                result: None,
            }) {
                debug!(target: RUN, "Fallback settlement for {id} skipped: {err}");
            }
            Ok(())
        })
        .await
    {
        debug!(target: RUN, "Fallback settlement storage write failed: {problem}");
    }
}

/// Releases retained native media for a terminal admission if no live row or transcript mentions
/// it, then runs the hourly age-based sweep (`sweep_settled_media` in Hermes).
pub(super) async fn release_admission_media(gateway: &Gateway, admission_id: &str) -> usize {
    let id = admission_id.to_owned();
    let Ok(Some(row)) = gateway
        .storage
        .read(move |reader| reader.get_session_admission(&id))
        .await
    else {
        return 0;
    };
    if row.status != AdmissionStatus::Terminal {
        return 0;
    }
    let refs = extract_media_refs_from_payload(&row.payload);
    let released = if refs.is_empty() {
        0
    } else {
        release_unheld_media(gateway, &refs, true).await
    };
    released + sweep_settled_media(gateway, now_epoch_f64()).await
}

fn now_epoch_f64() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

/// At most hourly per home: evicts settled native inputs older than 24h even if referenced in
/// transcript history, plus aged unadmitted orphan captures (`sweep_settled_media` in Hermes).
pub(super) async fn sweep_settled_media(gateway: &Gateway, now: f64) -> usize {
    let home = gateway.home.path().to_owned();
    {
        let mut state = MEDIA_STATE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(&last) = state.last_sweep.get(&home)
            && now - last < SWEEP_INTERVAL_SECS
        {
            return 0;
        }
        state.last_sweep.insert(home.clone(), now);
    }
    let cutoff = now - MEDIA_CACHE_MAX_AGE_SECS;
    let settled = gateway
        .storage
        .read(ferrmes_storage::Reader::settled_admission_media)
        .await
        .unwrap_or_default();
    let mut stale: HashMap<String, MediaRef> = HashMap::new();
    for item in settled {
        if is_older_than(Path::new(&item.path), cutoff) {
            stale.insert(item.path.clone(), item);
        }
    }
    let stale_paths: HashSet<String> = stale.keys().cloned().collect();
    let stale_list: Vec<MediaRef> = stale.into_values().collect();
    let mut released = if stale_list.is_empty() {
        0
    } else {
        release_unheld_media(gateway, &stale_list, false).await
    };
    let orphans = collect_aged_orphan_media(&home, cutoff, &stale_paths);
    if !orphans.is_empty() {
        released += release_unheld_media(gateway, &orphans, true).await;
    }
    released
}

fn is_older_than(path: &Path, cutoff: f64) -> bool {
    fs::symlink_metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .is_some_and(|age| age.as_secs_f64() < cutoff)
}

fn collect_aged_orphan_media(home: &Path, cutoff: f64, settled: &HashSet<String>) -> Vec<MediaRef> {
    let store = native_inputs_store(home);
    let Ok(resolved) = store.canonicalize() else {
        return Vec::new();
    };
    if resolved != store {
        return Vec::new();
    }
    let mut out = Vec::new();
    let Ok(dirs) = fs::read_dir(&store) else {
        return out;
    };
    for dir_entry in dirs.flatten() {
        let dir_path = dir_entry.path();
        let Some(sha) = dir_path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if sha.len() != 64 || !sha.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            continue;
        }
        let Ok(files) = fs::read_dir(&dir_path) else {
            continue;
        };
        for file_entry in files.flatten() {
            let path = file_entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if name.starts_with("api_") {
                continue;
            }
            let path_str = path.to_string_lossy().into_owned();
            if settled.contains(&path_str) || !is_older_than(&path, cutoff) {
                continue;
            }
            let size = fs::symlink_metadata(&path).map_or(0, |m| m.len());
            out.push(MediaRef {
                path: path_str,
                sha256: sha.to_owned(),
                size,
            });
        }
    }
    out
}

/// Deletes unheld retained native media files (`release_unheld_media` in `session_ingress_media.py`).
pub(in crate::gateway) async fn release_unheld_media(
    gateway: &Gateway,
    refs: &[MediaRef],
    retain_history: bool,
) -> usize {
    let home = gateway.home.path().to_owned();
    let Ok(root) = native_inputs_store(&home).canonicalize() else {
        return 0;
    };
    let collectable: Vec<MediaRef> = refs
        .iter()
        .filter(|item| is_collectable_media(item, &root))
        .cloned()
        .collect();
    if collectable.is_empty() {
        return 0;
    }
    let release_id = NEXT_RELEASE_ID.fetch_add(1, Ordering::Relaxed);
    {
        let mut state = MEDIA_STATE.lock().unwrap_or_else(PoisonError::into_inner);
        state.releases.insert(release_id, HashSet::new());
    }
    let outcome = async {
        let mut remaining = collectable;
        let mut after_id = 0;
        if retain_history {
            let pairs: Vec<(String, String)> = remaining
                .iter()
                .map(|r| (r.path.clone(), r.sha256.clone()))
                .collect();
            let (watermark, seen) = gateway
                .storage
                .read(move |reader| reader.history_media_mentions(&pairs))
                .await
                .unwrap_or((0, HashSet::new()));
            after_id = watermark;
            remaining.retain(|item| !seen.contains(&item.path));
            if remaining.is_empty() {
                return 0;
            }
        }
        let pairs: Vec<(String, String)> = remaining
            .iter()
            .map(|r| (r.path.clone(), r.sha256.clone()))
            .collect();
        let root_str = root.to_string_lossy().into_owned();
        let Ok((candidates, held)) = gateway
            .storage
            .write(move |store| {
                store.unheld_admission_media(&pairs, after_id, retain_history, &root_str)
            })
            .await
        else {
            return 0;
        };
        let Some(identities) = held_file_identities(&held, &root) else {
            return 0;
        };
        let touched = {
            let state = MEDIA_STATE.lock().unwrap_or_else(PoisonError::into_inner);
            state.releases.get(&release_id).cloned().unwrap_or_default()
        };
        unlink_unheld(&candidates, &held, &identities, &touched)
    }
    .await;
    {
        let mut state = MEDIA_STATE.lock().unwrap_or_else(PoisonError::into_inner);
        state.releases.remove(&release_id);
    }
    outcome
}

async fn reconcile_native_retry(
    gateway: &Gateway,
    principal: &str,
    owner: &SavedId,
    req_id: &str,
    mut payload: Json,
    fresh_media: &[MediaRef],
    lease: &mut CaptureLease,
) -> Result<Json, QueueError> {
    let p = principal.to_owned();
    let o = owner.clone();
    let r = req_id.to_owned();
    let Some(existing) = gateway
        .storage
        .read(move |reader| reader.find_session_admission(&p, &o, &r))
        .await?
    else {
        return Ok(payload);
    };
    let Ok(mut payload_val) = serde_json::from_str::<Value>(payload.as_str()) else {
        return Ok(payload);
    };
    let Ok(retained_val) = serde_json::from_str::<Value>(existing.payload.as_str()) else {
        return Ok(payload);
    };
    // An older version saved the same message without its connection (`_snapshot_native`).
    if let Some(older) = without_provenance(&payload_val).filter(|older| *older == retained_val) {
        payload_val = older;
    }
    let (Some(env), Some(ret_env)) = (
        payload_val
            .get_mut("native_text_v1")
            .and_then(Value::as_object_mut),
        retained_val
            .get("native_text_v1")
            .and_then(Value::as_object),
    ) else {
        return Ok(payload);
    };
    // Arrival timestamp and channel_context are not retry identity.
    if let Some(ts) = ret_env.get("timestamp") {
        env.insert("timestamp".to_owned(), ts.clone());
    }
    if let Some(ev) = env.get_mut("event").and_then(Value::as_object_mut) {
        ev.remove("channel_context");
        if let Some(ctx) = ret_env.get("event").and_then(|v| v.get("channel_context")) {
            ev.insert("channel_context".to_owned(), ctx.clone());
        }
    }
    // Match media by committed (sha256, size) sequence instead of disposable staging filename.
    let committed_refs = extract_media_refs_from_value(&retained_val);
    let fresh_sig: Vec<(&str, u64)> = fresh_media
        .iter()
        .map(|m| (m.sha256.as_str(), m.size))
        .collect();
    let committed_sig: Vec<(&str, u64)> = committed_refs
        .iter()
        .map(|m| (m.sha256.as_str(), m.size))
        .collect();
    if !fresh_media.is_empty() && !committed_refs.is_empty() && fresh_sig == committed_sig {
        if let Some(committed_json) = ret_env.get("media") {
            env.insert("media".to_owned(), committed_json.clone());
        }
        if existing.status != AdmissionStatus::Terminal {
            let home = gateway.home.path().to_owned();
            let check_refs = committed_refs.clone();
            spawn_blocking(move || restore_native_media(&home, &check_refs))
                .await
                .map_err(|err| QueueError::StorageUnavailable(err.to_string()))??;
        }
        let kept: HashSet<&str> = committed_refs.iter().map(|r| r.path.as_str()).collect();
        let unowned: Vec<MediaRef> = fresh_media
            .iter()
            .filter(|r| !kept.contains(r.path.as_str()))
            .cloned()
            .collect();
        if !unowned.is_empty() {
            let drop_set: HashSet<String> = unowned.iter().map(|r| r.path.clone()).collect();
            lease.drop_paths(&drop_set);
            let _ = release_unheld_media(gateway, &unowned, false).await;
        }
    }
    payload = Json::from(payload_val);
    Ok(payload)
}

fn max_inbound_media_bytes(home: &Path) -> u64 {
    let val = &live_settings().all(home).to_json()["gateway"]["max_inbound_media_bytes"];
    if let Some(signed) = val.as_i64() {
        return u64::try_from(signed).unwrap_or(0);
    }
    val.as_u64().unwrap_or(DEFAULT_MAX_INBOUND_MEDIA_BYTES)
}

/// Drops any non-absolute/missing remote attachment paths (matching `_drop_remote_media`).
fn drop_non_local_attachments(event: &MessageEvent) -> MessageEvent {
    if event.attachments.iter().all(|att| att.path.is_absolute()) {
        return event.clone();
    }
    let mut out = event.clone();
    let mut kept = Vec::new();
    let mut kept_inlined = Vec::new();
    let mut notes = Vec::new();
    for (idx, att) in event.attachments.iter().enumerate() {
        if att.path.is_absolute() {
            kept.push(att.clone());
            if let Some(flag) = event.media_text_inlined.get(idx) {
                kept_inlined.push(*flag);
            }
        } else {
            let kind = if att.media_type.is_empty() {
                "file"
            } else {
                &att.media_type
            };
            notes.push(format!(
                "[The user sent an attachment ({kind}) that could not be retrieved.]"
            ));
        }
    }
    if !notes.is_empty() {
        let mut parts = Vec::new();
        if !out.text.is_empty() {
            parts.push(out.text);
        }
        parts.extend(notes);
        out.text = parts.join("\n");
    }
    out.attachments = kept;
    if !event.media_text_inlined.is_empty() {
        out.media_text_inlined = kept_inlined;
    }
    out
}

fn capture_native_media(
    home: &Path,
    attachments: &[Attachment],
    limit: u64,
    lease: &mut CaptureLease,
) -> Result<Vec<MediaRef>, QueueError> {
    let store_dir = native_inputs_store(home);
    ensure_user_dir(&store_dir)?;
    let root = store_dir
        .canonicalize()
        .map_err(|err| QueueError::StorageUnavailable(err.to_string()))?;
    let mut total: u64 = 0;
    let mut staged: Vec<(PathBuf, MediaRef)> = Vec::with_capacity(attachments.len());

    let copy_result: Result<(), QueueError> = (|| {
        for att in attachments {
            let mut src = open_regular_nofollow(&att.path)?;
            let temp_path = root.join(format!(".capture-{}", Uuid::new_v4().simple()));
            let mut temp_file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&temp_path)
                .map_err(|err| QueueError::StorageUnavailable(err.to_string()))?;
            let mut hasher = Sha256::new();
            let mut size: u64 = 0;
            let mut buf = vec![0_u8; 64 * 1024];
            loop {
                let n = src
                    .read(&mut buf)
                    .map_err(|err| QueueError::StorageUnavailable(err.to_string()))?;
                if n == 0 {
                    break;
                }
                size = size.saturating_add(u64::try_from(n).unwrap_or(u64::MAX));
                if limit > 0 && total.saturating_add(size) > limit {
                    fs::remove_file(&temp_path).ok();
                    return Err(QueueError::InvalidParams("media_size_limit"));
                }
                hasher.update(&buf[..n]);
                temp_file
                    .write_all(&buf[..n])
                    .map_err(|err| QueueError::StorageUnavailable(err.to_string()))?;
            }
            temp_file
                .sync_all()
                .map_err(|err| QueueError::StorageUnavailable(err.to_string()))?;
            drop(temp_file);
            let sha256 = base16ct::lower::encode_string(&hasher.finalize());
            let name = att
                .path
                .file_name()
                .ok_or(QueueError::InvalidParams("media_urls"))?;
            let target = root.join(&sha256).join(name);
            total = total.saturating_add(size);
            staged.push((
                temp_path,
                MediaRef {
                    path: target.to_string_lossy().into_owned(),
                    sha256,
                    size,
                },
            ));
        }

        for (temp_path, item) in &staged {
            let target = Path::new(&item.path);
            let Some(parent) = target.parent() else {
                return Err(QueueError::InvalidParams("media_urls"));
            };
            ensure_user_dir(parent)?;
            if parent.canonicalize().ok().as_deref() != Some(parent) {
                return Err(QueueError::InvalidParams("media_urls"));
            }
            let mut state = MEDIA_STATE.lock().unwrap_or_else(PoisonError::into_inner);
            lease.record_under_lock(&mut state, item.path.clone());
            let exists = target.symlink_metadata().is_ok();
            if exists {
                verify_one_media(&root, item)?;
                if let Ok(file) = OpenOptions::new().write(true).open(target) {
                    file.set_modified(SystemTime::now()).ok();
                }
            } else {
                fs::rename(temp_path, target)
                    .map_err(|err| QueueError::StorageUnavailable(err.to_string()))?;
            }
            drop(state);
            sync_ancestor_dirs(parent, home);
        }
        Ok(())
    })();

    for (temp_path, _) in &staged {
        fs::remove_file(temp_path).ok();
    }
    copy_result?;
    Ok(staged.into_iter().map(|(_, item)| item).collect())
}

fn restore_native_media(home: &Path, refs: &[MediaRef]) -> Result<Vec<PathBuf>, QueueError> {
    if refs.is_empty() {
        return Ok(Vec::new());
    }
    let root = native_inputs_store(home)
        .canonicalize()
        .map_err(|err| QueueError::StorageUnavailable(err.to_string()))?;
    let mut paths = Vec::with_capacity(refs.len());
    for item in refs {
        verify_one_media(&root, item)?;
        paths.push(PathBuf::from(&item.path));
    }
    Ok(paths)
}

fn verify_one_media(root: &Path, item: &MediaRef) -> Result<(), QueueError> {
    let path = Path::new(&item.path);
    if path.parent().and_then(Path::parent) != Some(root)
        || path.canonicalize().ok().as_deref() != Some(path)
        || path
            .parent()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            != Some(item.sha256.as_str())
    {
        return Err(QueueError::StorageUnavailable(
            "foreign media reference".to_owned(),
        ));
    }
    let mut file = open_regular_nofollow(path)?;
    let meta = file
        .metadata()
        .map_err(|err| QueueError::StorageUnavailable(err.to_string()))?;
    if meta.len() != item.size {
        return Err(QueueError::StorageUnavailable(
            "changed media size".to_owned(),
        ));
    }
    let mut hasher = Sha256::new();
    let mut buf = vec![0_u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|err| QueueError::StorageUnavailable(err.to_string()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let actual = base16ct::lower::encode_string(&hasher.finalize());
    if actual != item.sha256 {
        return Err(QueueError::StorageUnavailable(
            "changed media bytes".to_owned(),
        ));
    }
    Ok(())
}

fn open_regular_nofollow(path: &Path) -> Result<File, QueueError> {
    if !path.is_absolute() {
        return Err(QueueError::InvalidParams("media_urls"));
    }
    let meta = fs::symlink_metadata(path)
        .map_err(|err| QueueError::StorageUnavailable(err.to_string()))?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err(QueueError::InvalidParams("media_urls"));
    }
    let fd = rustix::fs::open(
        path,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|err| QueueError::StorageUnavailable(err.to_string()))?;
    let file = File::from(fd);
    let opened = file
        .metadata()
        .map_err(|err| QueueError::StorageUnavailable(err.to_string()))?;
    if !opened.is_file() {
        return Err(QueueError::InvalidParams("media_urls"));
    }
    Ok(file)
}

fn ensure_user_dir(path: &Path) -> Result<(), QueueError> {
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
        .map_err(|err| QueueError::StorageUnavailable(err.to_string()))?;
    fs::set_permissions(path, Permissions::from_mode(0o700)).ok();
    Ok(())
}

fn sync_ancestor_dirs(mut dir: &Path, stop_at: &Path) {
    for _ in 0..5 {
        if let Ok(handle) = File::open(dir) {
            handle.sync_all().ok();
        }
        if dir == stop_at {
            break;
        }
        let Some(parent) = dir.parent() else {
            break;
        };
        dir = parent;
    }
}

fn is_collectable_media(item: &MediaRef, root: &Path) -> bool {
    let path = Path::new(&item.path);
    path.parent().and_then(Path::parent) == Some(root)
        && path
            .parent()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            == Some(item.sha256.as_str())
        && path.exists()
}

fn file_identity(path: &Path) -> io::Result<(u64, u64)> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.file_type().is_file() || meta.ino() == 0 {
        return Err(io::Error::other("uncertain native file identity"));
    }
    Ok((meta.dev(), meta.ino()))
}

fn held_file_identities(paths: &HashSet<String>, root: &Path) -> Option<HashSet<(u64, u64)>> {
    let mut identities = HashSet::with_capacity(paths.len());
    for raw in paths {
        let path = Path::new(raw);
        let parent = path.parent()?;
        if parent.parent() != Some(root) || parent.canonicalize().ok().as_deref() != Some(parent) {
            return None;
        }
        identities.insert(file_identity(path).ok()?);
    }
    Some(identities)
}

fn unlink_unheld(
    candidates: &[String],
    held: &HashSet<String>,
    identities: &HashSet<(u64, u64)>,
    touched: &HashSet<String>,
) -> usize {
    let mut released = 0;
    for raw in candidates {
        if held.contains(raw) {
            continue;
        }
        let path = Path::new(raw);
        let Some(parent) = path.parent() else {
            continue;
        };
        let state = MEDIA_STATE.lock().unwrap_or_else(PoisonError::into_inner);
        let still_held = state.leases.contains_key(raw)
            || touched.contains(raw)
            || parent.canonicalize().ok().as_deref() != Some(parent)
            || file_identity(path).map_or(true, |id| identities.contains(&id));
        if still_held {
            continue;
        }
        let removed = fs::remove_file(path).is_ok();
        drop(state);
        if removed {
            released += 1;
            fs::remove_dir(parent).ok();
        }
    }
    released
}

/// What a saved message knows of the connection that it came through (`_binding` in
/// `gateway/session_ingress_context.py`). The message waits until the gateway has the same connection, so the bot of
/// another token never answers it. An error is the reason of an `AuthorityRefusal`.
pub(super) fn provenance(
    gateway: &Gateway,
    channel: &Connection,
    source: &SessionSource,
) -> Result<Value, &'static str> {
    let home = gateway.home.id().to_string();
    let mut provenance = json!({
        "transport_home": home,
        "runtime_home": home,
        "platform": source.platform.as_str(),
        "connector": channel.connector,
    });
    let Some(routing) = &source.relay else {
        return Ok(provenance);
    };
    let relay = channel.relay().ok_or(NOT_FOUND)?;
    if routing
        .profile
        .as_ref()
        .is_some_and(|name| !name.is_empty())
    {
        return Err("profile_mismatch");
    }
    let connector = relay.connector(source.platform.as_str());
    provenance["connector"] = connector.ok_or("permission_denied")?.into();
    let sealed = json!([provenance, chats::origin_of(source), source.is_bot]);
    provenance["relay"] = relay.seal(sealed).ok_or("permission_denied")?.into();
    Ok(provenance)
}

fn without_provenance(payload: &Value) -> Option<Value> {
    let mut payload = payload.clone();
    payload
        .pointer_mut("/native_text_v1")?
        .as_object_mut()?
        .remove("provenance")?;
    Some(payload)
}

pub(super) fn provenance_of(payload: &Json) -> Option<Value> {
    let payload = serde_json::from_str::<Value>(payload.as_str()).ok()?;
    payload.pointer("/native_text_v1/provenance").cloned()
}

/// The time of a message as Hermes saves it. A time from the chat app or the relay is in UTC and says so. The time of the
/// arrival is local and has no zone.
fn iso_of_time(event: &MessageEvent) -> String {
    let time = event.timestamp;
    if time == event.received_at {
        let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
        return iso_local(since.as_secs_f64());
    }
    DateTime::<Utc>::from(time).to_rfc3339_opts(SecondsFormat::AutoSi, false)
}

/// Builds the Hermes-compatible `native_text_v1` payload for a `MessageEvent`.
/// `provenance` is the [`provenance`] of the connection that the message came through.
pub(super) fn build_native_payload(
    route: &str,
    event: &MessageEvent,
    media: &[MediaRef],
    provenance: Option<Value>,
) -> Json {
    Json::from(json!({
        "text": event.text,
        "native_text_v1": native_envelope(route, event, media, provenance),
    }))
}

pub(super) fn native_envelope(
    route: &str,
    event: &MessageEvent,
    media: &[MediaRef],
    provenance: Option<Value>,
) -> Map<String, Value> {
    let encoded_source = encode_native_source(&event.source);
    let mut ev = encode_native_event(event);
    let mut envelope = Map::new();
    envelope.insert("source".to_owned(), encoded_source);
    envelope.insert("route".to_owned(), Value::String(route.to_owned()));
    envelope.insert("timestamp".to_owned(), iso_of_time(event).into());
    if let Some(provenance) = provenance {
        envelope.insert("provenance".to_owned(), provenance);
    }
    if !matches!(event.kind, MessageKind::Text | MessageKind::Command) {
        envelope.insert(
            "message_type".to_owned(),
            Value::String(event.kind.as_str().to_owned()),
        );
    }
    if !media.is_empty() {
        attach_native_media_fields(&mut envelope, &mut ev, event, media);
    }
    envelope.insert("event".to_owned(), Value::Object(ev));
    envelope
}

fn encode_native_source(source: &SessionSource) -> Value {
    let mut encoded = chats::origin_of(source);
    encoded.insert("is_bot".to_owned(), source.is_bot.into());
    Value::Object(encoded)
}

fn encode_native_event(event: &MessageEvent) -> Map<String, Value> {
    let reply = event.reply_to.as_ref();
    let mut ev = Map::new();
    ev.insert(
        "user_id".to_owned(),
        event.user_id.clone().map_or(Value::Null, Value::String),
    );
    ev.insert(
        "user_name".to_owned(),
        event.user_name.clone().map_or(Value::Null, Value::String),
    );
    ev.insert(
        "message_id".to_owned(),
        Value::String(event.message_id.clone()),
    );
    ev.insert(
        "platform_update_id".to_owned(),
        event
            .platform_update_id
            .map_or(Value::Null, |id| Value::Number(id.into())),
    );
    ev.insert(
        "reply_to_message_id".to_owned(),
        reply
            .and_then(|r| r.message_id.clone())
            .map_or(Value::Null, Value::String),
    );
    ev.insert(
        "reply_to_text".to_owned(),
        reply
            .and_then(|r| r.text.clone())
            .map_or(Value::Null, Value::String),
    );
    ev.insert(
        "reply_to_author_id".to_owned(),
        reply
            .and_then(|r| r.author_id.clone())
            .map_or(Value::Null, Value::String),
    );
    ev.insert(
        "reply_to_author_name".to_owned(),
        reply
            .and_then(|r| r.author_name.clone())
            .map_or(Value::Null, Value::String),
    );
    ev.insert(
        "reply_to_is_own_message".to_owned(),
        Value::Bool(reply.is_some_and(|r| r.is_own)),
    );
    ev.insert(
        "allow_gateway_control".to_owned(),
        Value::Bool(event.allow_gateway_control),
    );
    if let Some(skill) = &event.auto_skill {
        let val = match skill {
            AutoSkill::One(s) => Value::String(s.clone()),
            AutoSkill::Many(list) => {
                Value::Array(list.iter().cloned().map(Value::String).collect())
            }
        };
        ev.insert("auto_skill".to_owned(), val);
    }
    if let Some(val) = &event.channel_prompt {
        ev.insert("channel_prompt".to_owned(), Value::String(val.clone()));
    }
    if let Some(val) = &event.channel_context {
        ev.insert("channel_context".to_owned(), Value::String(val.clone()));
    }
    if let Some(val) = event.reply_expected {
        ev.insert("reply_expected".to_owned(), Value::Bool(val));
    }
    if let Some(val) = &event.reply_anchor_override {
        ev.insert(
            "reply_anchor_override".to_owned(),
            Value::String(val.clone()),
        );
    }
    if let Some(val) = &event.edit_revision {
        ev.insert("edit_revision".to_owned(), Value::String(val.clone()));
    }
    ev
}

fn attach_native_media_fields(
    envelope: &mut Map<String, Value>,
    ev: &mut Map<String, Value>,
    event: &MessageEvent,
    media: &[MediaRef],
) {
    let media_json: Vec<Value> = media
        .iter()
        .map(|m| json!({"path": m.path, "sha256": m.sha256, "size": m.size}))
        .collect();
    envelope.insert("media".to_owned(), Value::Array(media_json));
    let media_types: Vec<Value> = event
        .attachments
        .iter()
        .map(|att| Value::String(att.media_type.clone()))
        .collect();
    ev.insert("media_types".to_owned(), Value::Array(media_types));
    let inlined: Vec<Value> = event
        .media_text_inlined
        .iter()
        .map(|flag| flag.map_or(Value::Null, Value::Bool))
        .collect();
    ev.insert("media_text_inlined".to_owned(), Value::Array(inlined));
    if event
        .attachments
        .iter()
        .any(|att| att.original_name.is_some())
    {
        let names: Vec<Value> = event
            .attachments
            .iter()
            .map(|att| Value::String(att.original_name.clone().unwrap_or_default()))
            .collect();
        ev.insert("media_filenames".to_owned(), Value::Array(names));
    }
}

/// Restores `SessionSource` from a `native_text_v1` payload without reading media from disk.
pub(super) fn restore_native_source(payload: &Json) -> Option<SessionSource> {
    let val: Value = serde_json::from_str(payload.as_str()).ok()?;
    let src = val.pointer("/native_text_v1/source")?.as_object()?;
    let mut source = chats::source_of(src)?;
    source.is_bot = src.get("is_bot").and_then(Value::as_bool).unwrap_or(false);
    if val.pointer("/native_text_v1/provenance/relay").is_none() {
        source.relay = None;
    }
    Some(source)
}

/// Restores a complete `MessageEvent` from a `native_text_v1` payload, verifying retained media.
pub(super) fn restore_native_event(
    home: &Path,
    payload: &Json,
) -> Result<MessageEvent, QueueError> {
    let val: Value = serde_json::from_str(payload.as_str())
        .map_err(|err| QueueError::StorageUnavailable(err.to_string()))?;
    let source = restore_native_source(payload)
        .ok_or_else(|| QueueError::StorageUnavailable("invalid native source".to_owned()))?;
    let text = val
        .get("text")
        .and_then(Value::as_str)
        .ok_or(QueueError::InvalidParams("text"))?
        .to_owned();
    let env = val
        .get("native_text_v1")
        .and_then(Value::as_object)
        .ok_or(QueueError::InvalidParams("native_text_v1"))?;
    let ev = env
        .get("event")
        .and_then(Value::as_object)
        .ok_or(QueueError::InvalidParams("event"))?;
    let kind = parse_message_kind(env.get("message_type").and_then(Value::as_str));
    let timestamp = env
        .get("timestamp")
        .and_then(Value::as_str)
        .and_then(parse_iso_epoch)
        .filter(|&secs| secs > 0.0)
        .and_then(|secs| UNIX_EPOCH.checked_add(Duration::from_secs_f64(secs)))
        .unwrap_or_else(SystemTime::now);
    let (attachments, media_text_inlined) = restore_event_attachments(home, &val, ev)?;
    let opt_str = |key: &str| ev.get(key).and_then(Value::as_str).map(str::to_owned);
    let mut event = MessageEvent::new(source, text, kind, RawMessage::None);
    event.timestamp = timestamp;
    event.received_at = SystemTime::now();
    event.user_id = opt_str("user_id");
    event.user_name = opt_str("user_name");
    event.message_id = opt_str("message_id").unwrap_or_default();
    event.platform_update_id = ev.get("platform_update_id").and_then(Value::as_i64);
    event.reply_to = restore_replied_message(ev);
    // An older version of Hermes saved that a webhook may give commands.
    event.allow_gateway_control = event.source.platform != Platform::Webhook
        && ev
            .get("allow_gateway_control")
            .and_then(Value::as_bool)
            .unwrap_or(true);
    event.auto_skill = restore_auto_skill(ev.get("auto_skill"));
    event.channel_prompt = opt_str("channel_prompt");
    event.channel_context = opt_str("channel_context");
    event.reply_expected = ev.get("reply_expected").and_then(Value::as_bool);
    event.reply_anchor_override = opt_str("reply_anchor_override");
    event.edit_revision = opt_str("edit_revision");
    event.attachments = attachments;
    event.media_text_inlined = media_text_inlined;
    Ok(event)
}

fn parse_message_kind(raw: Option<&str>) -> MessageKind {
    match raw.unwrap_or("text") {
        "location" => MessageKind::Location,
        "photo" => MessageKind::Photo,
        "video" => MessageKind::Video,
        "audio" => MessageKind::Audio,
        "voice" => MessageKind::Voice,
        "document" => MessageKind::Document,
        "sticker" => MessageKind::Sticker,
        "command" => MessageKind::Command,
        _ => MessageKind::Text,
    }
}

fn restore_event_attachments(
    home: &Path,
    val: &Value,
    ev: &Map<String, Value>,
) -> Result<(Vec<Attachment>, Vec<Option<bool>>), QueueError> {
    let media_refs = extract_media_refs_from_value(val);
    let restored_paths = restore_native_media(home, &media_refs)?;
    let media_types: Vec<String> = ev
        .get("media_types")
        .and_then(Value::as_array)
        .map_or_default(|items| {
            items
                .iter()
                .map(|v| v.as_str().unwrap_or_default().to_owned())
                .collect()
        });
    let media_filenames: Vec<Option<String>> = ev
        .get("media_filenames")
        .and_then(Value::as_array)
        .map_or_default(|items| {
            items
                .iter()
                .map(|v| v.as_str().filter(|s| !s.is_empty()).map(str::to_owned))
                .collect()
        });
    let attachments = restored_paths
        .into_iter()
        .enumerate()
        .map(|(idx, path)| Attachment {
            path,
            media_type: media_types.get(idx).cloned().unwrap_or_default(),
            original_name: media_filenames.get(idx).cloned().flatten(),
        })
        .collect();
    let media_text_inlined = ev
        .get("media_text_inlined")
        .and_then(Value::as_array)
        .map_or_default(|items| items.iter().map(Value::as_bool).collect());
    Ok((attachments, media_text_inlined))
}

fn restore_replied_message(ev: &Map<String, Value>) -> Option<RepliedMessage> {
    let opt_str = |key: &str| ev.get(key).and_then(Value::as_str).map(str::to_owned);
    let reply_to_message_id = opt_str("reply_to_message_id");
    let reply_to_text = opt_str("reply_to_text");
    let reply_to_author_id = opt_str("reply_to_author_id");
    let reply_to_author_name = opt_str("reply_to_author_name");
    let reply_to_is_own = ev
        .get("reply_to_is_own_message")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let has_reply = reply_to_message_id.is_some()
        || reply_to_text.is_some()
        || reply_to_author_id.is_some()
        || reply_to_author_name.is_some()
        || reply_to_is_own;
    has_reply.then_some(RepliedMessage {
        message_id: reply_to_message_id,
        text: reply_to_text,
        author_id: reply_to_author_id,
        author_name: reply_to_author_name,
        is_own: reply_to_is_own,
    })
}

fn restore_auto_skill(val: Option<&Value>) -> Option<AutoSkill> {
    match val {
        Some(Value::String(s)) => Some(AutoSkill::One(s.clone())),
        Some(Value::Array(items)) => Some(AutoSkill::Many(
            items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
        )),
        _ => None,
    }
}

fn extract_media_refs_from_payload(payload: &Json) -> Vec<MediaRef> {
    serde_json::from_str::<Value>(payload.as_str())
        .map_or_default(|val| extract_media_refs_from_value(&val))
}

fn extract_media_refs_from_value(val: &Value) -> Vec<MediaRef> {
    let mut out = Vec::new();
    for pointer in ["/native_text_v1/media", "/attachments_v1/media"] {
        if let Some(items) = val.pointer(pointer).and_then(Value::as_array) {
            for item in items {
                if let (Some(path), Some(sha256), Some(size)) = (
                    item.get("path").and_then(Value::as_str),
                    item.get("sha256").and_then(Value::as_str),
                    item.get("size").and_then(Value::as_u64),
                ) {
                    out.push(MediaRef {
                        path: path.to_owned(),
                        sha256: sha256.to_owned(),
                        size,
                    });
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use ferrmes_channels::{ChatKind, Platform};

    use super::*;

    #[test]
    fn native_envelope_round_trips_event_and_media() {
        let home = tempfile::tempdir().unwrap();
        let src_file = home.path().join("photo.jpg");
        fs::write(&src_file, b"\xff\xd8\xff\xe0hello-jpeg").unwrap();

        let mut source = SessionSource::new(Platform::Telegram, "-10042");
        source.chat_kind = ChatKind::Forum;
        source.thread_id = Some("7".to_owned());
        source.user_id = Some("99".to_owned());
        source.user_name = Some("Ada".to_owned());
        let mut event =
            MessageEvent::new(source, "look at this", MessageKind::Photo, RawMessage::None);
        event.message_id = "msg-42".to_owned();
        event.user_id = Some("99".to_owned());
        event.user_name = Some("Ada".to_owned());
        event.reply_expected = Some(true);
        event.timestamp = UNIX_EPOCH + Duration::from_secs(1_798_797_605);
        event.channel_prompt = Some("extra prompt".to_owned());
        event.attachments.push(Attachment {
            path: src_file.clone(),
            media_type: "image/jpeg".to_owned(),
            original_name: Some("cat.jpg".to_owned()),
        });
        event.media_text_inlined.push(Some(false));

        let mut lease = CaptureLease::new();
        let media =
            capture_native_media(home.path(), &event.attachments, 1024 * 1024, &mut lease).unwrap();
        assert_eq!(media.len(), 1);
        assert!(Path::new(&media[0].path).exists());
        // Original staging file can be deleted without affecting retained copy.
        fs::remove_file(&src_file).unwrap();

        let payload =
            build_native_payload("agent:main:telegram:forum:-10042:7", &event, &media, None);
        let saved: Value = serde_json::from_str(payload.as_str()).unwrap();
        assert_eq!(
            saved["native_text_v1"]["timestamp"],
            "2027-01-01T10:00:05+00:00"
        );
        let restored = restore_native_event(home.path(), &payload).unwrap();
        assert_eq!(restored.timestamp, event.timestamp);
        assert_eq!(restored.text, "look at this");
        assert_eq!(restored.kind, MessageKind::Photo);
        assert_eq!(restored.message_id, "msg-42");
        assert_eq!(restored.source.chat_id, "-10042");
        assert_eq!(restored.source.thread_id.as_deref(), Some("7"));
        assert_eq!(restored.reply_expected, Some(true));
        assert_eq!(restored.channel_prompt.as_deref(), Some("extra prompt"));
        assert_eq!(restored.attachments.len(), 1);
        assert_eq!(restored.attachments[0].media_type, "image/jpeg");
        assert_eq!(
            restored.attachments[0].original_name.as_deref(),
            Some("cat.jpg")
        );
        assert_eq!(
            fs::read(&restored.attachments[0].path).unwrap(),
            b"\xff\xd8\xff\xe0hello-jpeg"
        );
        // Verify directory permissions are 0o700.
        let dir_mode = fs::metadata(native_inputs_store(home.path()))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(dir_mode, 0o700);
    }

    #[test]
    fn principal_id_matches_hermes_format() {
        let mut source = SessionSource::new(Platform::Telegram, "42");
        source.user_id = Some("7".to_owned());
        assert_eq!(
            principal_id(&source),
            r#"messaging:[null,"telegram","42",null,"7"]"#
        );
        source.thread_id = Some("9".to_owned());
        assert_eq!(
            principal_id(&source),
            r#"messaging:[null,"telegram","42","9","7"]"#
        );
    }
}
