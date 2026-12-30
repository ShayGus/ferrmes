//! Project context-file discovery, truncation, timeout reading, containment, and `/context` reporting.
//!
//! Ported from `agent/prompt_builder.py`, `agent/context_file_sources.py`, `agent/context_breakdown.py`,
//! `agent/subdirectory_hints.py`, and `agent/file_safety.py` of Hermes Agent v1.0.8
//! (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Component, Path, PathBuf},
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};

use ferrmes_yaml::Yaml;
use serde::Serialize;
use unicase::UniCase;

use crate::{
    threats::{ThreatScope, py_strip, scan_context_content, scan_for_threats},
    tokens::{CHARS_PER_TOKEN, estimate_tokens_rough, format_commas, python_json_dumps},
};

/// Default context-file truncation floor (`agent/prompt_builder.py::CONTEXT_FILE_MAX_CHARS`).
pub const CONTEXT_FILE_MAX_CHARS: usize = 20_000;
/// Head fraction retained during truncation.
pub const CONTEXT_TRUNCATE_HEAD_RATIO: f64 = 0.7;
/// Tail fraction retained during truncation.
pub const CONTEXT_TRUNCATE_TAIL_RATIO: f64 = 0.2;
/// Fraction of the model's context window allocated dynamically when no explicit cap is set.
const CONTEXT_FILE_WINDOW_FRACTION: f64 = 0.06;
/// Ceiling for dynamic context-file caps.
const CONTEXT_FILE_DYNAMIC_CEILING: usize = 500_000;
/// Default read timeout for context files (`agent/prompt_builder.py::_CONTEXT_FILE_READ_TIMEOUT_SECS`).
pub const DEFAULT_READ_TIMEOUT_SECS: f64 = 5.0;

/// Injectable file reader for testing slow or failing context-file reads deterministically.
pub trait TextReader: Send + Sync {
    /// Read UTF-8 text from `path` (stripping a leading UTF-8 BOM like Python's `utf-8-sig`).
    ///
    /// # Errors
    ///
    /// Returns any underlying I/O or UTF-8 decode error.
    fn read_text(&self, path: &Path) -> io::Result<String>;
}

/// Options controlling project context-file discovery, truncation, and containment.
#[derive(Clone, Debug, Default)]
pub struct ContextLoadOptions {
    /// Explicit `context_file_max_chars` from `config.yaml` (always wins over `context_length`).
    pub max_chars: Option<usize>,
    /// Model context window length in tokens (for dynamic cap scaling).
    pub context_length: Option<usize>,
    /// Explicit `context_file_read_timeout` (defaults to 5.0 seconds).
    pub read_timeout: Option<Duration>,
    /// Allow fallback `cwd == None` to load project files inside `install_tree_root` (`cli`/`tui`).
    pub allow_install_tree_fallback: bool,
    /// Optional Hermes install-tree root for the fallback-suppression guard.
    pub install_tree_root: Option<PathBuf>,
    /// User home directory (`~`) used by the containment root check (`$HOME` is never a containment root).
    pub user_home: Option<PathBuf>,
    /// Hermes home/root/profile directories protected by the read deny-list.
    pub hermes_credential_dirs: Vec<PathBuf>,
    /// Skip `SOUL.md` (set when `SOUL.md` already populated the identity slot).
    pub skip_soul: bool,
    /// Profile home directory holding `SOUL.md`.
    pub home_override: Option<PathBuf>,
}

impl ContextLoadOptions {
    /// Parse `context_file_max_chars` and `context_file_read_timeout` from `config.yaml`.
    #[must_use]
    pub fn from_config(cfg: Option<&Yaml>) -> Self {
        let max_chars = cfg
            .and_then(|root| root.get("context_file_max_chars"))
            .and_then(Yaml::to_float)
            .filter(|v| v.is_finite() && *v > 0.0)
            .and_then(positive_f64_to_usize);
        let read_timeout = cfg
            .and_then(|root| root.get("context_file_read_timeout"))
            .and_then(Yaml::to_float)
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(Duration::from_secs_f64);
        Self {
            max_chars,
            read_timeout,
            ..Self::default()
        }
    }
}

fn positive_f64_to_usize(value: f64) -> Option<usize> {
    if !value.is_finite() || value < 1.0 {
        return None;
    }
    let truncated = value.trunc();
    #[expect(
        clippy::cast_precision_loss,
        reason = "upper-bound check before truncating float config to usize"
    )]
    if truncated >= usize::MAX as f64 {
        return Some(usize::MAX);
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "value is finite, >= 1.0, and below usize::MAX"
    )]
    Some(truncated as usize)
}

/// Dynamic char cap from the model's context window, clamped to `[20_000, 500_000]`.
#[must_use]
pub fn dynamic_context_file_max_chars(context_length: Option<usize>) -> usize {
    let Some(ctx_len) = context_length.filter(|&len| len > 0) else {
        return CONTEXT_FILE_MAX_CHARS;
    };
    #[expect(
        clippy::cast_precision_loss,
        reason = "matches Python int(context_length * CHARS_PER_TOKEN * 0.06)"
    )]
    let raw = (ctx_len as f64) * (CHARS_PER_TOKEN as f64) * CONTEXT_FILE_WINDOW_FRACTION;
    let budget = positive_f64_to_usize(raw).unwrap_or(0);
    budget.clamp(CONTEXT_FILE_MAX_CHARS, CONTEXT_FILE_DYNAMIC_CEILING)
}

/// Effective context-file truncation cap: explicit config value wins, else dynamic cap.
#[must_use]
pub fn effective_context_file_max_chars(
    config_max_chars: Option<usize>,
    context_length: Option<usize>,
) -> usize {
    if let Some(explicit) = config_max_chars.filter(|&val| val > 0) {
        return explicit;
    }
    dynamic_context_file_max_chars(context_length)
}

/// Read UTF-8 text (stripping leading UTF-8 BOM) on a background thread bounded by `timeout`.
///
/// Returns `Ok(None)` on timeout (logging a warning matching Hermes), `Err` on I/O or decode
/// errors, and `Ok(Some(text))` on success.
///
/// # Errors
///
/// Propagates underlying filesystem or UTF-8 decode errors from the reader thread.
pub fn read_text_with_timeout(
    path: &Path,
    timeout: Duration,
    reader: Option<&dyn TextReader>,
) -> io::Result<Option<String>> {
    if let Some(custom) = reader {
        return custom.read_text(path).map(Some);
    }
    read_file_with_timeout_inner(path, timeout, None)
}

/// Same as [`read_text_with_timeout`] with an `Arc<dyn TextReader>` so even custom readers
/// run on a background thread and respect `timeout`.
///
/// # Errors
///
/// Propagates underlying filesystem or UTF-8 decode errors from the reader thread.
pub fn read_text_with_arc_timeout(
    path: &Path,
    timeout: Duration,
    reader: Option<Arc<dyn TextReader>>,
) -> io::Result<Option<String>> {
    read_file_with_timeout_inner(path, timeout, reader)
}

fn read_file_with_timeout_inner(
    path: &Path,
    timeout: Duration,
    reader: Option<Arc<dyn TextReader>>,
) -> io::Result<Option<String>> {
    let path_owned = path.to_path_buf();
    let thread_name = format!(
        "context-read:{}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("file")
    );
    let (tx, rx) = mpsc::channel::<io::Result<String>>();
    let _handle = thread::Builder::new().name(thread_name).spawn(move || {
        let outcome = if let Some(custom) = reader {
            custom.read_text(&path_owned)
        } else {
            fs::read_to_string(&path_owned).map(|raw| {
                let text = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
                // The text mode of Python knows the ends of lines of all systems.
                text.replace("\r\n", "\n").replace('\r', "\n")
            })
        };
        drop(tx.send(outcome));
    })?;

    match rx.recv_timeout(timeout) {
        Ok(Ok(text)) => Ok(Some(text)),
        Ok(Err(err)) => Err(err),
        Err(mpsc::RecvTimeoutError::Timeout) => {
            tracing::warn!(
                target: "agent.prompt_builder",
                "Context file {} read timed out after {:.1}s; skipping",
                path.display(),
                timeout.as_secs_f64()
            );
            Ok(None)
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => Ok(None),
    }
}

/// Extract Markdown headings (`#`..`######`) whose line starts in `[start_char, end_char)`,
/// skipping fenced code blocks (` ``` ` / `~~~`), capped at `limit` entries + `"..."`.
#[must_use]
pub fn omitted_headings(
    content: &str,
    start_char: usize,
    end_char: usize,
    limit: usize,
) -> Vec<String> {
    let mut headings = Vec::new();
    let mut offset = 0usize;
    let mut fenced = false;

    for line in splitlines_keepends(content) {
        let stripped = line.trim();
        if stripped.starts_with("```") || stripped.starts_with("~~~") {
            fenced = !fenced;
        } else if !fenced
            && offset >= start_char
            && offset < end_char
            && is_markdown_heading(stripped)
        {
            let title = stripped.trim_start_matches('#').trim();
            headings.push(title.to_owned());
        }
        offset += line.chars().count();
    }

    if headings.len() > limit {
        headings.truncate(limit);
        headings.push("...".to_owned());
    }
    headings
}

fn is_markdown_heading(stripped: &str) -> bool {
    let hashes = stripped.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return false;
    }
    let rest = &stripped[hashes..];
    let Some(after_space) = rest.strip_prefix(' ') else {
        return false;
    };
    after_space
        .chars()
        .next()
        .is_some_and(|ch| !ch.is_whitespace())
}

fn splitlines_keepends(content: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let bytes = content.as_bytes();
    let mut start = 0usize;
    let mut idx = 0usize;
    while idx < bytes.len() {
        let ch_start = idx;
        if let Some(ch) = content[idx..].chars().next() {
            let ch_len = ch.len_utf8();
            if ch == '\r' {
                if bytes.get(idx + 1) == Some(&b'\n') {
                    lines.push(&content[start..idx + 2]);
                    idx += 2;
                } else {
                    lines.push(&content[start..=idx]);
                    idx += 1;
                }
                start = idx;
                continue;
            }
            if matches!(
                ch,
                '\n' | '\x0b'
                    | '\x0c'
                    | '\x1c'
                    | '\x1d'
                    | '\x1e'
                    | '\u{0085}'
                    | '\u{2028}'
                    | '\u{2029}'
            ) {
                lines.push(&content[start..ch_start + ch_len]);
                idx = ch_start + ch_len;
                start = idx;
                continue;
            }
            idx += ch_len;
        } else {
            break;
        }
    }
    if start < content.len() {
        lines.push(&content[start..]);
    }
    lines
}

/// Head/tail truncation matching `agent/prompt_builder.py::_truncate_content`.
///
/// Uses Unicode scalar character counts (`len(str)` in Python), keeping 70% head and 20% tail,
/// listing omitted Markdown headings, and recording a warning in `warnings` when `queue_warning` is true.
#[must_use]
pub fn truncate_content(
    content: &str,
    filename: &str,
    max_chars: usize,
    read_path: Option<&str>,
    queue_warning: bool,
    warnings: &mut Vec<String>,
) -> String {
    let total_chars = content.chars().count();
    if total_chars <= max_chars {
        return content.to_owned();
    }
    let target_read_path = read_path.unwrap_or(filename);
    let remedy = if queue_warning {
        "trim the file, pin a larger context_file_max_chars, or use a larger-context model!"
            .to_owned()
    } else {
        format!("the full file stays readable with read_file: {target_read_path}")
    };
    let msg = format!(
        "⚠️  Context file {filename} TRUNCATED: {total_chars} chars exceeds limit of {max_chars} — {remedy}"
    );
    tracing::warn!(target: "agent.prompt_builder", "{msg}");
    if queue_warning {
        warnings.push(msg);
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "matches Python int(max_chars * ratio)"
    )]
    let head_chars =
        positive_f64_to_usize((max_chars as f64) * CONTEXT_TRUNCATE_HEAD_RATIO).unwrap_or(0);
    #[expect(
        clippy::cast_precision_loss,
        reason = "matches Python int(max_chars * ratio)"
    )]
    let tail_chars =
        positive_f64_to_usize((max_chars as f64) * CONTEXT_TRUNCATE_TAIL_RATIO).unwrap_or(0);

    let omitted = omitted_headings(
        content,
        head_chars,
        total_chars.saturating_sub(tail_chars),
        15,
    );
    let sections = if omitted.is_empty() {
        String::new()
    } else {
        format!(" Omitted sections: {}.", omitted.join("; "))
    };
    let marker = format!(
        "\n\n[...truncated {filename}: kept {head_chars}+{tail_chars} of {total_chars} chars. \
         The middle is omitted.{sections} If you need the full instructions, read the complete \
         file with the read_file tool: {target_read_path}]\n\n"
    );

    let head: String = content.chars().take(head_chars).collect();
    let tail: String = if tail_chars == 0 {
        content.to_owned()
    } else {
        content
            .chars()
            .skip(total_chars.saturating_sub(tail_chars))
            .collect()
    };
    format!("{head}{marker}{tail}")
}

/// Strip optional `---` YAML frontmatter from `.hermes.md` matching
/// `agent/prompt_builder.py::_strip_yaml_frontmatter`.
#[must_use]
pub fn strip_yaml_frontmatter(content: &str) -> String {
    let trimmed = content.trim_start_matches('\u{feff}');
    if !trimmed.starts_with("---") {
        return trimmed.to_owned();
    }
    let Some(rel_end) = trimmed[3..].find("\n---") else {
        return trimmed.to_owned();
    };
    let end = 3 + rel_end;
    let body = trimmed[end + 4..].trim_start_matches('\n');
    if body.is_empty() {
        trimmed.to_owned()
    } else {
        body.to_owned()
    }
}

// ── Containment and read deny-list (matching agent/file_safety.py & subdirectory_hints.py) ──

const BLOCKED_PROJECT_ENV_BASENAMES: [&str; 7] = [
    ".env",
    ".env.local",
    ".env.development",
    ".env.production",
    ".env.test",
    ".env.staging",
    ".envrc",
];

const BLOCKED_DEVICE_PATHS: [&str; 12] = [
    "/dev/zero",
    "/dev/random",
    "/dev/urandom",
    "/dev/full",
    "/dev/stdin",
    "/dev/tty",
    "/dev/console",
    "/dev/stdout",
    "/dev/stderr",
    "/dev/fd/0",
    "/dev/fd/1",
    "/dev/fd/2",
];

const BLOCKED_PROC_SUFFIXES: [&str; 12] = [
    "/fd/0",
    "/fd/1",
    "/fd/2",
    "/environ",
    "/cmdline",
    "/maps",
    "/smaps",
    "/smaps_rollup",
    "/numa_maps",
    "/mem",
    "/auxv",
    "/pagemap",
];

const CREDENTIAL_FILE_NAMES: [&str; 19] = [
    "auth.json",
    "auth.json.corrupt",
    "auth.lock",
    ".anthropic_oauth.json",
    ".env",
    ".op.env",
    "webhook_subscriptions.json",
    "auth/google_oauth.json",
    "bws_cache.json",
    "bws_cache.enc.json",
    "op_cache.json",
    "photon-sidecar.json",
    "cache/bws_cache.json",
    "cache/bws_cache.enc.json",
    "cache/op_cache.json",
    "runtime/photon-sidecar.json",
    "proxy_token",
    "google_token.json",
    "google_client_secret.json",
];

const EXTRA_CREDENTIAL_FILE_NAMES: [&str; 1] = ["google_oauth_pending.json"];

const READ_DENIED_SUBDIRS: [&str; 11] = [
    "mcp-tokens",
    "browser-profile",
    "vault",
    "webapp",
    "pairing",
    "platforms/pairing",
    "whatsapp/session",
    "platforms/whatsapp/session",
    "matrix/store",
    "platforms/matrix/store",
    "backend_migration",
];

/// Whether `path` uses a Windows NT/device namespace prefix (`\??\`, `\\.\`, `\\?\UNC\`, `\\?\GLOBALROOT\`).
#[must_use]
pub fn is_nt_namespace_path(path: &str) -> bool {
    let normalized = path.replace('/', "\\");
    if normalized.starts_with(r"\??\") || normalized.starts_with(r"\\.\") {
        return true;
    }
    if let Some(rest) = normalized.strip_prefix(r"\\?\") {
        let upper = rest.to_ascii_uppercase();
        return upper.starts_with(r"UNC\") || upper.starts_with(r"GLOBALROOT\");
    }
    false
}

/// Whether `name` is a blocked project-local `.env` filename (full Unicode case-folding).
#[must_use]
pub fn is_project_env_basename(name: &str) -> bool {
    // Handle Latin small letter long s ('ſ', U+017F) like Python str.casefold() in addition to UniCase.
    let folded_name = name.replace('\u{017f}', "s");
    let candidate = UniCase::new(folded_name.as_str());
    BLOCKED_PROJECT_ENV_BASENAMES
        .iter()
        .any(|blocked| candidate == UniCase::new(*blocked))
}

fn posix_normpath(raw: &str) -> String {
    if raw.is_empty() {
        return ".".to_owned();
    }
    let initial_slashes = if raw.starts_with("//") && !raw.starts_with("///") {
        2
    } else {
        usize::from(raw.starts_with('/'))
    };
    let mut comps: Vec<&str> = Vec::new();
    for comp in raw.split('/') {
        if comp.is_empty() || comp == "." {
            continue;
        }
        if comp == ".." {
            if let Some(&last) = comps.last()
                && last != ".."
            {
                comps.pop();
            } else if initial_slashes == 0 {
                comps.push("..");
            }
        } else {
            comps.push(comp);
        }
    }
    let mut out = "/".repeat(initial_slashes);
    out.push_str(&comps.join("/"));
    if out.is_empty() { ".".to_owned() } else { out }
}

fn is_blocked_device_or_proc(path: &Path) -> bool {
    let text = path.to_string_lossy();
    let normalized = posix_normpath(&text);
    if BLOCKED_DEVICE_PATHS.contains(&normalized.as_str()) {
        return true;
    }
    normalized.starts_with("/proc/")
        && BLOCKED_PROC_SUFFIXES
            .iter()
            .any(|suffix| normalized.ends_with(suffix))
}

/// Active Hermes home, default root, and every sibling profile directory under
/// `<default_hermes_root>/profiles/*`, matching `agent/file_safety.py::_credential_store_dirs`.
#[must_use]
pub fn credential_store_dirs(hermes_home: &Path, default_hermes_root: &Path) -> Vec<PathBuf> {
    let mut candidates = vec![hermes_home.to_path_buf(), default_hermes_root.to_path_buf()];
    let profiles_dir = default_hermes_root.join("profiles");
    if let Ok(entries) = fs::read_dir(&profiles_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                candidates.push(path);
            }
        }
    }
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(candidates.len());
    for dir in candidates {
        let resolved = fs::canonicalize(&dir).unwrap_or(dir);
        if seen.insert(resolved.clone()) {
            out.push(resolved);
        }
    }
    out
}

/// Whether `resolved` is blocked by Hermes's read deny-list (`agent/file_safety.py::get_read_block_error`).
#[must_use]
pub fn is_read_blocked_path(raw_path: &Path, resolved: &Path, hermes_dirs: &[PathBuf]) -> bool {
    let raw_str = raw_path.to_string_lossy();
    if is_nt_namespace_path(&raw_str) {
        return true;
    }
    if is_blocked_device_or_proc(raw_path) || is_blocked_device_or_proc(resolved) {
        return true;
    }
    for home in hermes_dirs {
        let base = fs::canonicalize(home).unwrap_or_else(|_| home.clone());
        let hub = base.join("skills").join(".hub");
        if resolved.starts_with(&hub) {
            return true;
        }
        for name in CREDENTIAL_FILE_NAMES
            .iter()
            .chain(EXTRA_CREDENTIAL_FILE_NAMES.iter())
        {
            let target = base.join(name);
            let canonical_target = fs::canonicalize(&target).unwrap_or(target);
            if resolved == canonical_target {
                return true;
            }
        }
        for subdir in READ_DENIED_SUBDIRS {
            let target = base.join(subdir);
            let canonical_target = fs::canonicalize(&target).unwrap_or(target);
            if resolved.starts_with(&canonical_target) {
                return true;
            }
        }
    }
    if let Some(name) = resolved.file_name().and_then(|n| n.to_str())
        && is_project_env_basename(name)
    {
        return true;
    }
    false
}

/// Containment root matching `agent/subdirectory_hints.py::_containment_root`:
/// returns `directory` whenever `anchor` is `$HOME` or an ancestor of `$HOME` (e.g. `/`),
/// or when `$HOME` cannot be determined; otherwise returns `anchor`.
#[must_use]
pub fn containment_root(anchor: &Path, directory: &Path, user_home: Option<&Path>) -> PathBuf {
    // `Path.resolve` leaves a path as it is where nothing exists.
    let resolve = |home: &Path| fs::canonicalize(home).unwrap_or_else(|_| home.to_owned());
    let wide = user_home.is_none_or(|home| resolve(home).starts_with(anchor));
    if wide {
        directory.to_path_buf()
    } else {
        anchor.to_path_buf()
    }
}

/// Vet a candidate context file path against containment and the read deny-list.
#[must_use]
pub fn resolved_hint_target(
    hint_path: &Path,
    root: &Path,
    hermes_dirs: &[PathBuf],
) -> Option<PathBuf> {
    let resolved = fs::canonicalize(hint_path).ok()?;
    let canonical_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    if !resolved.starts_with(&canonical_root) {
        return None;
    }
    if is_read_blocked_path(hint_path, &resolved, hermes_dirs) {
        return None;
    }
    Some(resolved)
}

// ── Path helpers ──────────────────────────────────────────────────────────────

fn exists_or_denied(path: &Path) -> bool {
    fs::metadata(path).is_ok()
}

fn is_file_or_denied(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file())
}

fn is_dir_or_denied(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_dir())
}

/// Nearest ancestor (or `start` itself) containing `.git`, treating unreadable parents as absent.
#[must_use]
pub fn find_git_root(start: &Path) -> Option<PathBuf> {
    let current = fs::canonicalize(start).unwrap_or_else(|_| start.to_path_buf());
    for ancestor in current.ancestors() {
        if exists_or_denied(&ancestor.join(".git")) {
            return Some(ancestor.to_path_buf());
        }
    }
    None
}

/// Nearest `.hermes.md` or `HERMES.md` walking from `cwd` up to the git root (or `cwd` only if no git root).
#[must_use]
pub fn find_hermes_md(cwd: &Path) -> Option<PathBuf> {
    let current = fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_path_buf());
    let stop_at = find_git_root(&current);
    let dirs: Vec<&Path> = if stop_at.is_some() {
        current.ancestors().collect()
    } else {
        vec![current.as_path()]
    };
    for dir in dirs {
        for name in [".hermes.md", "HERMES.md"] {
            let candidate = dir.join(name);
            if is_file_or_denied(&candidate) {
                return Some(candidate);
            }
        }
        if stop_at.as_deref() == Some(dir) {
            return None;
        }
    }
    None
}

/// Compute a relative path from `base` to `target` matching Python's `os.path.relpath`.
#[must_use]
pub fn relpath(target: &Path, base: &Path) -> PathBuf {
    let target_comps: Vec<Component<'_>> = target.components().collect();
    let base_comps: Vec<Component<'_>> = base.components().collect();
    let common = target_comps
        .iter()
        .zip(base_comps.iter())
        .take_while(|(a, b)| a == b)
        .count();
    let mut out = PathBuf::new();
    for _ in common..base_comps.len() {
        out.push("..");
    }
    for comp in &target_comps[common..] {
        out.push(comp.as_os_str());
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

fn is_install_tree(cwd_path: &Path, install_tree_root: Option<&Path>) -> bool {
    let Some(root) = install_tree_root else {
        return false;
    };
    let Ok(resolved_cwd) = fs::canonicalize(cwd_path) else {
        return false;
    };
    let Ok(resolved_root) = fs::canonicalize(root) else {
        return false;
    };
    resolved_cwd == resolved_root || resolved_cwd.starts_with(&resolved_root)
}

fn project_context_suppressed(
    explicit_cwd: Option<&Path>,
    cwd_path: &Path,
    options: &ContextLoadOptions,
) -> bool {
    explicit_cwd.is_none()
        && !options.allow_install_tree_fallback
        && is_install_tree(cwd_path, options.install_tree_root.as_deref())
}

// ── Shared candidate discovery ────────────────────────────────────────────────

/// Project-context category in priority order (first category with a non-empty file wins).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContextKind {
    HermesMd,
    AgentsMd,
    ClaudeMd,
    CursorRules,
}

/// One discovered project-context candidate (`content == None` means refused by containment).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextCandidate {
    pub kind: ContextKind,
    pub label: String,
    pub path: PathBuf,
    pub content: Option<String>,
}

fn project_root_for(cwd_path: &Path, directory: &Path, user_home: Option<&Path>) -> PathBuf {
    let resolved_cwd = fs::canonicalize(cwd_path).unwrap_or_else(|_| cwd_path.to_path_buf());
    let resolved_dir = fs::canonicalize(directory).unwrap_or_else(|_| directory.to_path_buf());
    let anchor = find_git_root(&resolved_cwd).unwrap_or(resolved_cwd);
    containment_root(&anchor, &resolved_dir, user_home)
}

fn read_context_file(
    path: &Path,
    root: Option<&Path>,
    options: &ContextLoadOptions,
    reader: Option<Arc<dyn TextReader>>,
) -> Option<String> {
    if !exists_or_denied(path) {
        return Some(String::new());
    }
    let read_target = if let Some(containment) = root {
        let Some(vetted) = resolved_hint_target(path, containment, &options.hermes_credential_dirs)
        else {
            tracing::warn!(
                target: "agent.prompt_builder",
                "Skipping context file {}: it resolves outside {} or to a protected file",
                path.display(),
                containment.display()
            );
            return None;
        };
        vetted
    } else {
        path.to_path_buf()
    };

    let timeout = options
        .read_timeout
        .unwrap_or_else(|| Duration::from_secs_f64(DEFAULT_READ_TIMEOUT_SECS));
    match read_text_with_arc_timeout(&read_target, timeout, reader) {
        Ok(Some(text)) => Some(py_strip(&text).to_owned()),
        Ok(None) => Some(String::new()),
        Err(err) => {
            tracing::debug!(
                target: "agent.prompt_builder",
                "Could not read {}: {}",
                read_target.display(),
                err
            );
            Some(String::new())
        }
    }
}

fn hermes_md_candidates(
    cwd_path: &Path,
    options: &ContextLoadOptions,
    reader: Option<&Arc<dyn TextReader>>,
) -> Vec<ContextCandidate> {
    let Some(path) = find_hermes_md(cwd_path) else {
        return Vec::new();
    };
    let label = match path.strip_prefix(cwd_path) {
        Ok(rel) => rel.to_string_lossy().into_owned(),
        Err(_) => path
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned()),
    };
    let dir = path.parent().unwrap_or(cwd_path);
    let root = project_root_for(cwd_path, dir, options.user_home.as_deref());
    let content = read_context_file(&path, Some(&root), options, reader.cloned());
    vec![ContextCandidate {
        kind: ContextKind::HermesMd,
        label,
        path,
        content,
    }]
}

fn agents_md_directory_chain(cwd_path: &Path) -> Vec<PathBuf> {
    let current = fs::canonicalize(cwd_path).unwrap_or_else(|_| cwd_path.to_path_buf());
    let Some(root) = find_git_root(&current) else {
        return vec![current];
    };
    if root == current {
        return vec![current];
    }
    let Ok(rel) = current.strip_prefix(&root) else {
        return vec![current];
    };
    let mut chain = vec![root.clone()];
    let mut acc = root;
    for comp in rel.components() {
        acc.push(comp.as_os_str());
        chain.push(acc.clone());
    }
    chain
}

fn agents_md_candidates(
    cwd_path: &Path,
    options: &ContextLoadOptions,
    reader: Option<&Arc<dyn TextReader>>,
) -> Vec<ContextCandidate> {
    let cwd_resolved = fs::canonicalize(cwd_path).unwrap_or_else(|_| cwd_path.to_path_buf());
    let mut found = Vec::new();
    for dir in agents_md_directory_chain(&cwd_resolved) {
        let root = project_root_for(&cwd_resolved, &dir, options.user_home.as_deref());
        for name in ["AGENTS.override.md", "AGENTS.md", "agents.md"] {
            let candidate = dir.join(name);
            if !exists_or_denied(&candidate) {
                continue;
            }
            let content = read_context_file(&candidate, Some(&root), options, reader.cloned());
            let label = if dir == cwd_resolved {
                name.to_owned()
            } else {
                relpath(&candidate, &cwd_resolved)
                    .to_string_lossy()
                    .into_owned()
            };
            let is_non_empty = content.as_deref().is_some_and(|c| !c.is_empty());
            found.push(ContextCandidate {
                kind: ContextKind::AgentsMd,
                label,
                path: candidate,
                content,
            });
            if is_non_empty {
                break;
            }
        }
    }
    found
}

fn claude_md_candidates(
    cwd_path: &Path,
    options: &ContextLoadOptions,
    reader: Option<&Arc<dyn TextReader>>,
) -> Vec<ContextCandidate> {
    let root = project_root_for(cwd_path, cwd_path, options.user_home.as_deref());
    let mut found = Vec::new();
    for name in ["CLAUDE.md", "claude.md"] {
        let candidate = cwd_path.join(name);
        if !exists_or_denied(&candidate) {
            continue;
        }
        let content = read_context_file(&candidate, Some(&root), options, reader.cloned());
        let is_non_empty = content.as_deref().is_some_and(|c| !c.is_empty());
        found.push(ContextCandidate {
            kind: ContextKind::ClaudeMd,
            label: name.to_owned(),
            path: candidate,
            content,
        });
        if is_non_empty {
            break;
        }
    }
    found
}

fn cursorrules_candidates(
    cwd_path: &Path,
    options: &ContextLoadOptions,
    reader: Option<&Arc<dyn TextReader>>,
) -> Vec<ContextCandidate> {
    let mut paths: Vec<(String, PathBuf)> =
        vec![(".cursorrules".to_owned(), cwd_path.join(".cursorrules"))];
    let rules_dir = cwd_path.join(".cursor").join("rules");
    if is_dir_or_denied(&rules_dir)
        && let Ok(entries) = fs::read_dir(&rules_dir)
    {
        let mut mdc_files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                #[expect(
                    clippy::case_sensitive_file_extension_comparisons,
                    reason = "Python Path.glob(\"*.mdc\") includes a literal \".mdc\" file and is case-sensitive on POSIX"
                )]
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|name| name.ends_with(".mdc"))
            })
            .collect();
        mdc_files.sort();
        for file in mdc_files {
            if let Some(name) = file.file_name().and_then(|n| n.to_str()) {
                paths.push((format!(".cursor/rules/{name}"), file));
            }
        }
    }
    let root = project_root_for(cwd_path, cwd_path, options.user_home.as_deref());
    paths
        .into_iter()
        .filter(|(_, path)| exists_or_denied(path))
        .map(|(label, path)| {
            let content = read_context_file(&path, Some(&root), options, reader.cloned());
            ContextCandidate {
                kind: ContextKind::CursorRules,
                label,
                path,
                content,
            }
        })
        .collect()
}

/// Enumerate every project-context file on disk in Hermes's priority order.
///
/// Shared by both [`build_context_files_prompt`] and [`list_context_file_sources`] so the
/// `/context` report and the injected prompt can never drift.
#[must_use]
pub fn discover_context_files(
    cwd_path: &Path,
    options: &ContextLoadOptions,
    reader: Option<&Arc<dyn TextReader>>,
) -> Vec<ContextCandidate> {
    let mut out = Vec::new();
    out.extend(hermes_md_candidates(cwd_path, options, reader));
    out.extend(agents_md_candidates(cwd_path, options, reader));
    out.extend(claude_md_candidates(cwd_path, options, reader));
    out.extend(cursorrules_candidates(cwd_path, options, reader));
    out
}

fn resolve_discovery_cwd(explicit_cwd: Option<&Path>) -> Option<PathBuf> {
    let target = match explicit_cwd {
        Some(path) => path.to_path_buf(),
        None => match std::env::current_dir() {
            Ok(dir) => dir,
            Err(err) => {
                tracing::warn!(
                    target: "agent.prompt_builder",
                    "skipping project-context discovery: could not resolve the working directory — set terminal.cwd to your project directory: {}",
                    err
                );
                return None;
            }
        },
    };
    match fs::canonicalize(&target) {
        Ok(resolved) => Some(resolved),
        Err(err) => {
            // Mirror Python Path.resolve(): an existing unreadable dir still resolves lexically
            // rather than crashing, while a deleted launch dir (cwd == None) returns None.
            if explicit_cwd.is_some() {
                Some(target)
            } else {
                tracing::warn!(
                    target: "agent.prompt_builder",
                    "skipping project-context discovery: could not resolve the working directory — set terminal.cwd to your project directory: {}",
                    err
                );
                None
            }
        }
    }
}

fn context_section(
    content: &str,
    label: &str,
    warn_name: &str,
    path: &Path,
    max_chars: usize,
    warnings: &mut Vec<String>,
) -> String {
    let scanned = scan_context_content(content, label, false);
    let body = format!("## {label}\n\n{scanned}");
    let read_path = path.to_string_lossy().into_owned();
    truncate_content(
        &body,
        warn_name,
        max_chars,
        Some(&read_path),
        true,
        warnings,
    )
}

fn load_hermes_md_section(
    cwd_path: &Path,
    options: &ContextLoadOptions,
    max_chars: usize,
    reader: Option<&Arc<dyn TextReader>>,
    warnings: &mut Vec<String>,
) -> String {
    for cand in hermes_md_candidates(cwd_path, options, reader) {
        if let Some(content) = cand.content
            && !content.is_empty()
        {
            let body = strip_yaml_frontmatter(&content);
            return context_section(
                &body,
                &cand.label,
                ".hermes.md",
                &cand.path,
                max_chars,
                warnings,
            );
        }
    }
    String::new()
}

fn load_agents_md_section(
    cwd_path: &Path,
    options: &ContextLoadOptions,
    max_chars: usize,
    reader: Option<&Arc<dyn TextReader>>,
    warnings: &mut Vec<String>,
) -> String {
    let mut sections = Vec::new();
    let mut seen_content: HashSet<String> = HashSet::new();
    for cand in agents_md_candidates(cwd_path, options, reader) {
        if let Some(content) = cand.content
            && !content.is_empty()
            && seen_content.insert(content.clone())
        {
            sections.push(context_section(
                &content,
                &cand.label,
                &cand.label,
                &cand.path,
                max_chars,
                warnings,
            ));
        }
    }
    match sections.len() {
        0 => String::new(),
        1 => sections.remove(0),
        _ => {
            let merged = sections.join("\n\n");
            let resolved_cwd =
                fs::canonicalize(cwd_path).unwrap_or_else(|_| cwd_path.to_path_buf());
            let read_path = resolved_cwd
                .join("AGENTS.md")
                .to_string_lossy()
                .into_owned();
            truncate_content(
                &merged,
                "AGENTS.md (directory chain)",
                max_chars,
                Some(&read_path),
                true,
                warnings,
            )
        }
    }
}

fn load_claude_md_section(
    cwd_path: &Path,
    options: &ContextLoadOptions,
    max_chars: usize,
    reader: Option<&Arc<dyn TextReader>>,
    warnings: &mut Vec<String>,
) -> String {
    for cand in claude_md_candidates(cwd_path, options, reader) {
        if let Some(content) = cand.content
            && !content.is_empty()
        {
            return context_section(
                &content,
                &cand.label,
                "CLAUDE.md",
                &cand.path,
                max_chars,
                warnings,
            );
        }
    }
    String::new()
}

fn load_cursorrules_section(
    cwd_path: &Path,
    options: &ContextLoadOptions,
    max_chars: usize,
    reader: Option<&Arc<dyn TextReader>>,
    warnings: &mut Vec<String>,
) -> String {
    let mut combined = String::new();
    for cand in cursorrules_candidates(cwd_path, options, reader) {
        if let Some(content) = cand.content
            && !content.is_empty()
        {
            let scanned = scan_context_content(&content, &cand.label, false);
            combined.push_str("## ");
            combined.push_str(&cand.label);
            combined.push_str("\n\n");
            combined.push_str(&scanned);
            combined.push_str("\n\n");
        }
    }
    if combined.is_empty() {
        return String::new();
    }
    let read_path = cwd_path.join(".cursorrules").to_string_lossy().into_owned();
    truncate_content(
        &combined,
        ".cursorrules",
        max_chars,
        Some(&read_path),
        true,
        warnings,
    )
}

/// Output of [`build_context_files_prompt`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContextFilesResult {
    /// Rendered `# Project Context` section, or empty string when nothing loaded.
    pub prompt: String,
    /// Truncation warnings accumulated during this build.
    pub warnings: Vec<String>,
}

/// Discover and load project context files and optional `SOUL.md` into the `# Project Context`
/// prompt section (`agent/prompt_builder.py::build_context_files_prompt`).
#[must_use]
pub fn build_context_files_prompt(
    cwd: Option<&Path>,
    options: &ContextLoadOptions,
    reader: Option<&Arc<dyn TextReader>>,
) -> ContextFilesResult {
    let max_chars = effective_context_file_max_chars(options.max_chars, options.context_length);
    let mut warnings = Vec::new();
    let mut sections: Vec<String> = Vec::new();

    if let Some(cwd_path) = resolve_discovery_cwd(cwd) {
        if project_context_suppressed(cwd, &cwd_path, options) {
            tracing::warn!(
                target: "agent.prompt_builder",
                "skipping project-context discovery: working-directory resolution fell back to the ferrmes install tree ({}) — set terminal.cwd to your project directory",
                cwd_path.display()
            );
        } else {
            let project = {
                let hermes =
                    load_hermes_md_section(&cwd_path, options, max_chars, reader, &mut warnings);
                if hermes.is_empty() {
                    let agents = load_agents_md_section(
                        &cwd_path,
                        options,
                        max_chars,
                        reader,
                        &mut warnings,
                    );
                    if agents.is_empty() {
                        let claude = load_claude_md_section(
                            &cwd_path,
                            options,
                            max_chars,
                            reader,
                            &mut warnings,
                        );
                        if claude.is_empty() {
                            load_cursorrules_section(
                                &cwd_path,
                                options,
                                max_chars,
                                reader,
                                &mut warnings,
                            )
                        } else {
                            claude
                        }
                    } else {
                        agents
                    }
                } else {
                    hermes
                }
            };
            if !project.is_empty() {
                sections.push(project);
            }
        }
    }

    if !options.skip_soul
        && let Some(home) = options.home_override.as_deref()
    {
        let soul = crate::soul::load_soul_md(home, options, reader.cloned());
        warnings.extend(soul.warnings);
        if let Some(content) = soul.content
            && !content.is_empty()
        {
            sections.push(content);
        }
    }

    if sections.is_empty() {
        return ContextFilesResult {
            prompt: String::new(),
            warnings,
        };
    }

    let prompt = format!(
        "# Project Context\n\nThe following project context files have been loaded and should be followed:\n\n{}",
        sections.join("\n")
    );
    ContextFilesResult { prompt, warnings }
}

// ── `/context` file manifest & status report (agent/context_file_sources.py) ──

/// Status of a context file considered for `/context`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextFileStatus {
    Loaded,
    Truncated,
    Shadowed,
    Blocked,
    Flagged,
    Empty,
    Unreadable,
    Skipped,
    Suppressed,
}

impl ContextFileStatus {
    /// Whether the file's content was loaded into the system prompt.
    #[must_use]
    pub const fn is_loaded(self) -> bool {
        matches!(self, Self::Loaded | Self::Truncated | Self::Flagged)
    }

    /// `(glyph, note)` matching `agent/context_file_sources.py::_STATUS_DISPLAY`.
    #[must_use]
    pub const fn display(self) -> (&'static str, &'static str) {
        match self {
            Self::Loaded => ("✓", ""),
            Self::Truncated => ("◐", "truncated — over context_file_max_chars"),
            Self::Shadowed => ("○", "not loaded — higher-priority context type wins"),
            Self::Blocked => ("✗", "not loaded — blocked by the prompt-injection scan"),
            Self::Flagged => (
                "⚠",
                "loaded — matched prompt-injection pattern(s); review the file",
            ),
            Self::Empty => ("○", "not loaded — empty file"),
            Self::Unreadable => ("✗", "not loaded — could not be read"),
            Self::Skipped => (
                "✗",
                "not loaded — resolves outside the project or to a protected file",
            ),
            Self::Suppressed => (
                "○",
                "not loaded — cwd fell back to the ferrmes install tree",
            ),
        }
    }
}

/// One file entry in the `/context` manifest (`agent/context_file_sources.py::_entry`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ContextFileSource {
    pub label: String,
    pub path: String,
    pub chars: usize,
    pub est_tokens: usize,
    pub loaded: bool,
    pub status: ContextFileStatus,
}

fn empty_status(path: &Path) -> ContextFileStatus {
    match fs::metadata(path) {
        Ok(meta) if meta.len() > 0 => ContextFileStatus::Unreadable,
        Ok(_) => ContextFileStatus::Empty,
        Err(_) => ContextFileStatus::Unreadable,
    }
}

fn loaded_status(
    content: &str,
    rendered_len: usize,
    max_chars: usize,
    user_authored: bool,
) -> ContextFileStatus {
    let trimmed = content.trim_start_matches('\u{feff}');
    if !scan_for_threats(trimmed, ThreatScope::Context).is_empty() {
        return if user_authored {
            ContextFileStatus::Flagged
        } else {
            ContextFileStatus::Blocked
        };
    }
    if rendered_len > max_chars {
        ContextFileStatus::Truncated
    } else {
        ContextFileStatus::Loaded
    }
}

fn make_source_entry(
    label: String,
    path: &Path,
    content: &str,
    status: ContextFileStatus,
) -> ContextFileSource {
    ContextFileSource {
        label,
        path: path.to_string_lossy().into_owned(),
        chars: content.chars().count(),
        est_tokens: estimate_tokens_rough(content),
        loaded: status.is_loaded(),
        status,
    }
}

/// List every context file Hermes considered in priority order (`agent/context_file_sources.py::list_context_file_sources`).
#[must_use]
pub fn list_context_file_sources(
    cwd: Option<&Path>,
    options: &ContextLoadOptions,
    reader: Option<&Arc<dyn TextReader>>,
) -> Vec<ContextFileSource> {
    let cwd_path = resolve_discovery_cwd(cwd);
    let max_chars = effective_context_file_max_chars(options.max_chars, options.context_length);
    let suppressed = cwd_path
        .as_deref()
        .is_some_and(|p| project_context_suppressed(cwd, p, options));

    let mut sources = Vec::new();
    let mut winner: Option<ContextKind> = None;

    if let Some(ref resolved_cwd) = cwd_path {
        for cand in discover_context_files(resolved_cwd, options, reader) {
            let (content, status) = match cand.content {
                None => (String::new(), ContextFileStatus::Skipped),
                Some(text) if text.is_empty() => (text, empty_status(&cand.path)),
                Some(text) if suppressed => (text, ContextFileStatus::Suppressed),
                Some(text) if winner.is_none() || winner == Some(cand.kind) => {
                    winner = Some(cand.kind);
                    let rendered_len = format!("## {}\n\n{text}", cand.label).chars().count();
                    let st = loaded_status(&text, rendered_len, max_chars, false);
                    (text, st)
                }
                Some(text) => (text, ContextFileStatus::Shadowed),
            };
            sources.push(make_source_entry(cand.label, &cand.path, &content, status));
        }
    }

    if !options.skip_soul
        && let Some(home) = options.home_override.as_deref()
    {
        let soul_path = home.join("SOUL.md");
        if exists_or_denied(&soul_path) {
            let content =
                read_context_file(&soul_path, None, options, reader.cloned()).unwrap_or_default();
            let status = if content.is_empty() {
                empty_status(&soul_path)
            } else {
                loaded_status(&content, content.chars().count(), max_chars, true)
            };
            sources.push(make_source_entry(
                "SOUL.md".to_owned(),
                &soul_path,
                &content,
                status,
            ));
        }
    }

    sources
}

/// Render the plain-text `Context files` section for `/context` (`agent/context_file_sources.py::render_context_file_lines`).
#[must_use]
pub fn render_context_file_lines(sources: &[ContextFileSource]) -> Vec<String> {
    if sources.is_empty() {
        return Vec::new();
    }
    let width = sources
        .iter()
        .map(|src| src.label.chars().count())
        .max()
        .unwrap_or(0);
    let mut lines = Vec::with_capacity(sources.len() + 1);
    lines.push("Context files".to_owned());
    for src in sources {
        let (glyph, note) = src.status.display();
        let suffix = if note.is_empty() {
            String::new()
        } else {
            format!("  ({note})")
        };
        let tokens = format_commas(src.est_tokens as u64);
        lines.push(format!(
            "{glyph} {:<width$} ~{tokens:>9} tokens{suffix}",
            src.label
        ));
    }
    lines
}

// ── `/context` category breakdown (agent/context_breakdown.py) ────────────────

const GRID_COLUMNS: usize = 20;
const GRID_ROWS: usize = 5;
const FREE_GLYPH: &str = "·";
/// The number of the used tokens is only a guess of this program.
pub(crate) const FROM_AN_ESTIMATE: &str = "local_estimate";

/// Category row in a `/context` breakdown (`agent/context_breakdown.py`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ContextCategory {
    pub id: String,
    pub label: String,
    pub color: String,
    pub tokens: usize,
}

/// Live or stored `/context` usage payload (`agent/context_breakdown.py`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ContextBreakdown {
    pub categories: Vec<ContextCategory>,
    pub estimated_total: usize,
    pub context_max: usize,
    pub context_used: usize,
    pub context_percent: usize,
    pub context_source: String,
    pub context_estimated: bool,
    pub model: String,
}

fn category_meta(id: &str) -> (&'static str, &'static str, &str) {
    match id {
        "system_prompt" => ("var(--context-usage-system)", "■", "System prompt"),
        "tool_definitions" => ("var(--context-usage-tools)", "▣", "Tool definitions"),
        "rules" => ("var(--context-usage-rules)", "▩", "Rules"),
        "skills" => ("var(--context-usage-skills)", "▤", "Skills"),
        "mcp" => ("var(--context-usage-mcp)", "▥", "MCP"),
        "subagent_definitions" => (
            "var(--context-usage-subagents)",
            "▦",
            "Subagent definitions",
        ),
        "memory" => ("var(--context-usage-memory)", "▧", "Memory"),
        "conversation" => ("var(--context-usage-conversation)", "▨", "Conversation"),
        _ => ("", "▪", id),
    }
}

fn tool_schema_name(tool: &serde_json::Value) -> &str {
    tool.get("function")
        .and_then(|f| f.get("name"))
        .and_then(serde_json::Value::as_str)
        .or_else(|| tool.get("name").and_then(serde_json::Value::as_str))
        .unwrap_or("")
}

/// The list of the skills in a system text, or an empty text (`_skills_block`).
fn skills_block(text: &str) -> &str {
    const END: &str = "</available_skills>";
    let Some(start) = text.find("<available_skills>") else {
        return "";
    };
    let block = &text[start..];
    block.find(END).map_or("", |end| &block[..end + END.len()])
}

/// Compute a `/context` category breakdown from the three assembled prompt tiers, tool schemas,
/// and conversation text token count (`agent/context_breakdown.py`).
#[must_use]
pub fn compute_context_breakdown(
    stable: &str,
    context: &str,
    volatile: &str,
    tools: &[serde_json::Value],
    conversation_tokens: usize,
    context_max: usize,
    model: &str,
) -> ContextBreakdown {
    let mut builtin_tools = Vec::new();
    let mut mcp_tools = Vec::new();
    let mut subagent_tools = Vec::new();
    for tool in tools {
        let name = tool_schema_name(tool);
        if name.starts_with("mcp_") {
            mcp_tools.push(tool.clone());
        } else if name == "delegate_task" {
            subagent_tools.push(tool.clone());
        } else {
            builtin_tools.push(tool.clone());
        }
    }

    let json_tokens = |slice: &[serde_json::Value]| -> usize {
        if slice.is_empty() {
            0
        } else {
            estimate_tokens_rough(&python_json_dumps(&serde_json::Value::Array(
                slice.to_vec(),
            )))
        }
    };

    let skills = skills_block(stable);
    let without_skills = if skills.is_empty() {
        stable.to_owned()
    } else {
        stable.replace(skills, "")
    };
    let system_prompt_text = [without_skills.trim(), volatile.trim()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");

    let mut tokens_by_id: HashMap<&str, usize> = HashMap::new();
    tokens_by_id.insert("system_prompt", estimate_tokens_rough(&system_prompt_text));
    tokens_by_id.insert("tool_definitions", json_tokens(&builtin_tools));
    tokens_by_id.insert("rules", estimate_tokens_rough(context));
    tokens_by_id.insert("skills", estimate_tokens_rough(skills));
    tokens_by_id.insert("mcp", json_tokens(&mcp_tools));
    tokens_by_id.insert("subagent_definitions", json_tokens(&subagent_tools));
    tokens_by_id.insert("memory", 0);
    tokens_by_id.insert("conversation", conversation_tokens);

    let order = [
        "system_prompt",
        "tool_definitions",
        "rules",
        "skills",
        "mcp",
        "subagent_definitions",
        "memory",
        "conversation",
    ];
    let mut categories = Vec::new();
    let mut estimated_total = 0usize;
    for id in order {
        let tokens = tokens_by_id.get(id).copied().unwrap_or(0);
        estimated_total += tokens;
        if tokens > 0 || id == "conversation" {
            let (color, _glyph, label) = category_meta(id);
            categories.push(ContextCategory {
                id: id.to_owned(),
                label: label.to_owned(),
                color: color.to_owned(),
                tokens,
            });
        }
    }

    let context_used = if context_max > 0 {
        estimated_total.min(context_max)
    } else {
        estimated_total
    };
    let context_percent = percent_of_window(context_used, context_max);

    ContextBreakdown {
        categories,
        estimated_total,
        context_max,
        context_used,
        context_percent,
        context_source: FROM_AN_ESTIMATE.to_owned(),
        context_estimated: true,
        model: model.to_owned(),
    }
}

/// `round(used / max * 100)` between 0 and 100. An unknown window is 0.
pub(crate) fn percent_of_window(used: usize, max: usize) -> usize {
    if max == 0 {
        return 0;
    }
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped percentage in 0..=100 matching Python round(used / max * 100)"
    )]
    {
        ((used as f64 / max as f64) * 100.0)
            .round_ties_even()
            .clamp(0.0, 100.0) as usize
    }
}

/// Render the 5x20 glyph grid matching `agent/context_breakdown.py::render_context_grid`.
#[must_use]
pub fn render_context_grid(payload: &ContextBreakdown) -> Vec<String> {
    let total_cells = GRID_COLUMNS * GRID_ROWS;
    let mut cells: Vec<&str> = Vec::with_capacity(total_cells);
    if payload.context_max > 0 {
        for cat in &payload.categories {
            let (_, glyph, _) = category_meta(&cat.id);
            #[expect(
                clippy::cast_precision_loss,
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "cell count bounded by 100"
            )]
            let rounded = ((cat.tokens as f64 / payload.context_max as f64) * (total_cells as f64))
                .round_ties_even() as usize;
            let count = if rounded == 0 && cat.tokens > 0 {
                1
            } else {
                rounded
            };
            for _ in 0..count {
                if cells.len() == total_cells {
                    break;
                }
                cells.push(glyph);
            }
        }
    }
    while cells.len() < total_cells {
        cells.push(FREE_GLYPH);
    }
    (0..GRID_ROWS)
        .map(|row| cells[row * GRID_COLUMNS..(row + 1) * GRID_COLUMNS].join(" "))
        .collect()
}

/// Render the `Estimated usage by category` table (`agent/context_breakdown.py::render_context_category_lines`).
#[must_use]
pub fn render_context_category_lines(payload: &ContextBreakdown) -> Vec<String> {
    let mut lines = vec!["Estimated usage by category".to_owned()];
    if payload.categories.is_empty() {
        lines.push("  (no data yet — send a message first)".to_owned());
        return lines;
    }
    let free_label = "Free space";
    let width = payload
        .categories
        .iter()
        .map(|c| c.label.chars().count())
        .fold(free_label.len(), usize::max);
    let denom = if payload.context_max > 0 {
        payload.context_max
    } else {
        payload.estimated_total
    };

    for cat in &payload.categories {
        let (_, glyph, _) = category_meta(&cat.id);
        let tokens = format_commas(cat.tokens as u64);
        #[expect(
            clippy::cast_precision_loss,
            reason = "display percentage matching Python float division"
        )]
        let pct = if denom > 0 {
            (cat.tokens as f64 / denom as f64) * 100.0
        } else {
            0.0
        };
        lines.push(format!(
            "{glyph} {:<width$} ~{tokens:>9} tokens ~{pct:>5.1}%",
            cat.label
        ));
    }

    if payload.context_max > 0 {
        let free = payload.context_max.saturating_sub(payload.estimated_total);
        let tokens = format_commas(free as u64);
        #[expect(
            clippy::cast_precision_loss,
            reason = "display percentage matching Python float division"
        )]
        let pct = (free as f64 / payload.context_max as f64) * 100.0;
        lines.push(format!(
            "{FREE_GLYPH} {free_label:<width$} ~{tokens:>9} tokens ~{pct:>5.1}%"
        ));
    }

    lines
}
