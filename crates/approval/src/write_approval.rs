//! Write-approval gate and file-backed pending store for memory and skill writes.
//!
//! Ported from Hermes Agent v1.0.8 `approval/write_approval.py` (`tools/write_approval.py`)
//! (MIT, see `test-kit/HERMES-LICENSE`).

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

use ferrmes_redact::pattern::Flags;
use ferrmes_redact::python::is_space;
use ferrmes_yaml::Yaml;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use tracing::{error, warn};
use uuid::Uuid;

use crate::homes;
use crate::prompt::{ApprovalChoice, ApprovalPrompter, PromptRequest};
use crate::re::Re;

pub const CONFIG_KEY: &str = "write_approval";

const TRUTHY_STRINGS: &[&str] = &["on", "true", "yes", "1", "approve", "enabled"];
const HEADLESS_PLATFORMS: &[&str] = &["webhook", "msgraph_webhook", "api_server"];

static DESCRIPTION_RE: LazyLock<Re> =
    LazyLock::new(|| Re::with(r"^description:\s*(.+)$", Flags::MULTI_LINE));

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WriteSubsystem {
    Memory,
    Skills,
}

impl WriteSubsystem {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Memory => "memory",
            Self::Skills => "skills",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "memory" => Some(Self::Memory),
            "skills" => Some(Self::Skills),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WriteOrigin {
    #[default]
    Foreground,
    BackgroundReview,
}

impl WriteOrigin {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Foreground => "foreground",
            Self::BackgroundReview => "background_review",
        }
    }
}

#[derive(Debug, Error)]
pub enum WriteApprovalError {
    #[error("Invalid pending write id")]
    InvalidPendingId,
}

/// Normalize a YAML config value for `<subsystem>.write_approval`.
#[must_use]
pub fn normalize_enabled_yaml(value: &Yaml) -> bool {
    match value {
        Yaml::Bool(b) => *b,
        Yaml::Text(s) => normalize_enabled_str(s),
        _ => false,
    }
}

#[must_use]
pub fn normalize_enabled_str(value: &str) -> bool {
    TRUTHY_STRINGS.contains(&value.trim_matches(is_space).to_lowercase().as_str())
}

/// Read `<subsystem>.write_approval` from parsed `config.yaml`.
#[must_use]
pub fn write_approval_enabled(config_yaml: &Yaml, subsystem: WriteSubsystem) -> bool {
    config_yaml
        .get(subsystem.as_str())
        .and_then(|sub| sub.get(CONFIG_KEY))
        .is_some_and(normalize_enabled_yaml)
}

#[must_use]
pub fn pending_dir(hermes_home: &Path, subsystem: WriteSubsystem) -> PathBuf {
    hermes_home.join("pending").join(subsystem.as_str())
}

/// Validate `pending_id` (strictly 8 lowercase hex chars) and return its JSON file path.
///
/// # Errors
///
/// Returns [`WriteApprovalError::InvalidPendingId`] if `pending_id` is not 8 lowercase hex chars.
pub fn pending_path(
    hermes_home: &Path,
    subsystem: WriteSubsystem,
    pending_id: &str,
) -> Result<PathBuf, WriteApprovalError> {
    if pending_id.len() != 8
        || !pending_id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(WriteApprovalError::InvalidPendingId);
    }
    Ok(pending_dir(hermes_home, subsystem).join(format!("{pending_id}.json")))
}

/// File-backed staged write record under `<HERMES_HOME>/pending/{memory,skills}/<id>.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PendingWriteRecord {
    pub id: String,
    pub subsystem: String,
    pub action: String,
    pub summary: String,
    pub origin: String,
    pub created_at: f64,
    pub payload: Value,
}

fn atomic_json_write(path: &Path, record: &PendingWriteRecord) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        homes::make_dir(folder)?;
    }
    let json = serde_json::to_string_pretty(record).map_err(io::Error::other)?;
    let unfinished = path.with_file_name(format!(
        ".{}_{}.tmp",
        record.id,
        &Uuid::new_v4().simple().to_string()[..8]
    ));
    let written = File::create_new(&unfinished)
        .and_then(|mut file| {
            file.write_all(json.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&unfinished, path));
    if written.is_err() {
        drop(fs::remove_file(&unfinished));
    }
    written
}

/// Persist a pending write and return its record (`id` + metadata).
#[must_use]
pub fn stage_write(
    hermes_home: &Path,
    subsystem: WriteSubsystem,
    payload: Value,
    summary: &str,
    origin: WriteOrigin,
) -> PendingWriteRecord {
    let pid = Uuid::new_v4().simple().to_string()[..8].to_owned();
    let action = payload
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let created_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64());
    let record = PendingWriteRecord {
        id: pid.clone(),
        subsystem: subsystem.as_str().to_owned(),
        action,
        summary: summary.trim_matches(is_space).to_owned(),
        origin: origin.as_str().to_owned(),
        created_at,
        payload,
    };
    match pending_path(hermes_home, subsystem, &pid) {
        Ok(path) => {
            if let Err(err) = atomic_json_write(&path, &record) {
                error!(
                    subsystem = subsystem.as_str(),
                    error = %err,
                    "Failed to stage pending write"
                );
            }
        }
        Err(err) => {
            error!(error = %err, "Failed to build pending path");
        }
    }
    record
}

/// Return a single pending record by id, or `None`.
#[must_use]
pub fn get_pending(
    hermes_home: &Path,
    subsystem: WriteSubsystem,
    pending_id: &str,
) -> Option<PendingWriteRecord> {
    let path = pending_path(hermes_home, subsystem, pending_id).ok()?;
    let raw = fs::read_to_string(path).ok()?;
    let trimmed = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let record: PendingWriteRecord = serde_json::from_str(trimmed).ok()?;
    (record.id == pending_id).then_some(record)
}

/// Return all valid pending records for `subsystem`, oldest first.
#[must_use]
pub fn list_pending(hermes_home: &Path, subsystem: WriteSubsystem) -> Vec<PendingWriteRecord> {
    let dir = pending_dir(hermes_home, subsystem);
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut records = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if let Some(rec) = get_pending(hermes_home, subsystem, stem) {
            records.push(rec);
        } else {
            warn!(path = %path.display(), "Skipping unreadable pending record");
        }
    }
    records.sort_by(|a, b| a.created_at.total_cmp(&b.created_at));
    records
}

/// Delete a matching pending record. Returns `true` on success.
#[must_use]
pub fn discard_pending(hermes_home: &Path, subsystem: WriteSubsystem, pending_id: &str) -> bool {
    if get_pending(hermes_home, subsystem, pending_id).is_none() {
        return false;
    }
    let Ok(path) = pending_path(hermes_home, subsystem, pending_id) else {
        return false;
    };
    fs::remove_file(path).is_ok()
}

/// Cheap count of pending `.json` files (for notification badges).
#[must_use]
pub fn pending_count(hermes_home: &Path, subsystem: WriteSubsystem) -> usize {
    let dir = pending_dir(hermes_home, subsystem);
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| e.path().extension().and_then(|ext| ext.to_str()) == Some("json"))
        .count()
}

/// Result of evaluating the write-approval gate (exactly one of `allow`, `blocked`, `stage` is true).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GateDecision {
    pub allow: bool,
    pub blocked: bool,
    pub stage: bool,
    pub message: String,
}

/// Context inputs for [`evaluate_gate`].
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "models Hermes write_approval surface and origin predicates"
)]
pub struct WriteGateContext {
    pub enabled: bool,
    pub origin: WriteOrigin,
    pub is_kanban_task: bool,
    pub is_cron_session: bool,
    pub platform: String,
    pub no_user_can_answer: bool,
    pub hermes_home: PathBuf,
    pub timeout_seconds: u64,
    pub redact_secrets: bool,
}

impl WriteGateContext {
    #[must_use]
    pub fn slash_review_surface(&self) -> bool {
        if self.is_kanban_task || self.is_cron_session {
            return false;
        }
        let plat = self.platform.trim_matches(is_space).to_lowercase();
        !HEADLESS_PLATFORMS.contains(&plat.as_str())
    }
}

fn staged_decision(subsystem: WriteSubsystem, ctx: &WriteGateContext) -> GateDecision {
    let name = subsystem.as_str();
    let command = format!("/{name} pending");
    let where_hint = if ctx.slash_review_surface() {
        format!("review with {command}")
    } else {
        format!(
            "pending records live in {} (review from an interactive CLI session with {command})",
            pending_dir(&ctx.hermes_home, subsystem).display()
        )
    };
    GateDecision {
        stage: true,
        message: format!(
            "Staged for approval ({name}.write_approval is on). Not yet saved — {where_hint}."
        ),
        ..GateDecision::default()
    }
}

/// Decide what to do with a memory or skill write.
#[must_use]
pub fn evaluate_gate(
    subsystem: WriteSubsystem,
    ctx: &WriteGateContext,
    inline_summary: &str,
    inline_detail: &str,
    prompter: Option<&dyn ApprovalPrompter>,
) -> GateDecision {
    if !ctx.enabled {
        return GateDecision {
            allow: true,
            ..GateDecision::default()
        };
    }
    if subsystem == WriteSubsystem::Skills || ctx.origin == WriteOrigin::BackgroundReview {
        return staged_decision(subsystem, ctx);
    }
    if ctx.no_user_can_answer {
        return staged_decision(WriteSubsystem::Memory, ctx);
    }
    let Some(prompt_fn) = prompter else {
        return staged_decision(WriteSubsystem::Memory, ctx);
    };
    let header = match inline_summary.trim_matches(is_space) {
        "" => "Save to memory?",
        summary => summary,
    };
    let detail = match inline_detail.trim_matches(is_space) {
        "" => header,
        detail => detail,
    };
    let req = PromptRequest::new(
        detail,
        &format!("Save to memory: {header}"),
        "memory_write",
        vec!["memory_write".to_owned()],
        false,
        true,
        false,
        ctx.timeout_seconds,
        Some("Save to memory?".to_owned()),
        ctx.redact_secrets,
    );
    match prompt_fn.prompt(&req) {
        ApprovalChoice::Once | ApprovalChoice::Session => GateDecision {
            allow: true,
            ..GateDecision::default()
        },
        ApprovalChoice::Deny => GateDecision {
            blocked: true,
            message: "Memory write denied by user. The change was not saved.".to_owned(),
            ..GateDecision::default()
        },
        _ => staged_decision(WriteSubsystem::Memory, ctx),
    }
}

/// Extract the `description:` value from SKILL.md YAML frontmatter (at most 140 chars).
#[must_use]
pub fn frontmatter_description(content: &str) -> String {
    let found = DESCRIPTION_RE.find(content, 0);
    found
        .and_then(|found| found.get(1))
        .map_or("", |description| description.as_str())
        .trim_matches(is_space)
        .trim_matches(['\'', '"'])
        .chars()
        .take(140)
        .collect()
}

/// One-line heuristic gist for a pending skill write.
#[must_use]
pub fn skill_gist(
    action: &str,
    name: &str,
    content: &str,
    file_path: &str,
    old_string: &str,
    new_string: &str,
) -> String {
    if matches!(action, "create" | "edit") && !content.is_empty() {
        let desc = frontmatter_description(content);
        let char_len = content.chars().count();
        let size = if char_len >= 1024 {
            format!("{} KB", char_len / 1024 + 1)
        } else {
            format!("{char_len} chars")
        };
        let verb = if action == "create" {
            "create"
        } else {
            "rewrite"
        };
        let suffix = if desc.is_empty() {
            String::new()
        } else {
            format!(" — {desc}")
        };
        return format!("{verb} '{name}'{suffix} ({size})");
    }
    if action == "patch" {
        let removed = if old_string.is_empty() {
            0
        } else {
            old_string.matches('\n').count() + 1
        };
        let added = if new_string.is_empty() {
            0
        } else {
            new_string.matches('\n').count() + 1
        };
        let target = if file_path.is_empty() {
            "SKILL.md"
        } else {
            file_path
        };
        return format!("patch '{name}' {target} (+{added}/-{removed} lines)");
    }
    match action {
        "write_file" => format!("write {file_path} in '{name}'"),
        "remove_file" => format!("remove {file_path} from '{name}'"),
        "delete" => format!("delete skill '{name}'"),
        other => format!("{other} '{name}'"),
    }
}
