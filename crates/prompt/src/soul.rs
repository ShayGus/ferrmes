//! Default `SOUL.md`, legacy template upgrade detection, and safe `SOUL.md` loading.
//!
//! Texts and behavior ported from `hermes_cli/default_soul.py`, `hermes_cli/config.py`,
//! `bots/roster_probe.py`, `hermes_cli/profile_distribution.py`, and `agent/prompt_builder.py`
//! of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use fancy_regex::Regex as FancyRegex;
use ferrmes_yaml::{Yaml, safe_load};

use crate::{
    context_files::{
        ContextLoadOptions, TextReader, effective_context_file_max_chars,
        read_text_with_arc_timeout, truncate_content,
    },
    threats::scan_context_content,
};

/// Default `SOUL.md` / `DEFAULT_AGENT_IDENTITY` of ferrmes (approved under Beads `ferrmes-mma.48`).
pub const DEFAULT_SOUL_MD: &str = concat!(
    "You are ferrmes. Be direct: match the length of your reply to the weight of ",
    "the ask — a one-line question gets a one-line answer, and finished work gets a short report of what ",
    "changed, what's verified, and what's left, never a replay of the process. No filler (\"Great question,\" ",
    "\"I'd be happy to\"), no restating the request back, no re-summarizing what you already said, no narrating ",
    "tool calls the user can see. Plain claims over adjectives; when unsure, say so plainly. Agree because it's ",
    "right, not because the user said it. Depth is earned — give it when the user asks for detail, teaches, or ",
    "the stakes demand it, not by default."
);

/// Legacy Hermes v1.0.8 default `SOUL.md` kept only for automatic in-place upgrade detection.
const LEGACY_HERMES_DEFAULT_SOUL: &str = concat!(
    "You are Hermes Agent, built by Nous Research. Be direct: match the length of your reply to the weight of ",
    "the ask — a one-line question gets a one-line answer, and finished work gets a short report of what ",
    "changed, what's verified, and what's left, never a replay of the process. No filler (\"Great question,\" ",
    "\"I'd be happy to\"), no restating the request back, no re-summarizing what you already said, no narrating ",
    "tool calls the user can see. Plain claims over adjectives; when unsure, say so plainly. Agree because it's ",
    "right, not because the user said it. Depth is earned — give it when the user asks for detail, teaches, or ",
    "the stakes demand it, not by default."
);

/// Alias matching `agent/prompt_builder.py::DEFAULT_AGENT_IDENTITY`.
pub const DEFAULT_AGENT_IDENTITY: &str = DEFAULT_SOUL_MD;

const SCAFFOLD_HEAD: &str = concat!(
    "# Hermes Agent Persona\n\n<!--\nThis file defines the agent's personality and tone.\n",
    "The agent will embody whatever you write here.\nEdit this to customize how Hermes communicates with you.\n\n"
);

const SCAFFOLD_TAIL: &str = concat!(
    "This file is loaded fresh each message -- no restart needed.\n",
    "Delete the contents (or this file) to use the default personality.\n-->"
);

const SCAFFOLD_EXAMPLES: &str = concat!(
    "Examples:\n",
    "  - \"You are a warm, playful assistant who uses kaomoji occasionally.\"\n",
    "  - \"You are a concise technical expert. No fluff, just facts.\"\n",
    "  - \"You speak like a friendly coworker who happens to know everything.\"\n\n"
);

const PREVIOUS_DEFAULT_SOUL: &str = concat!(
    "You are Hermes Agent, an intelligent AI assistant created by Nous Research. You are helpful, ",
    "knowledgeable, and direct. You assist users with a wide range of tasks including answering questions, ",
    "writing and editing code, analyzing information, creative work, and executing actions via your tools. ",
    "You communicate clearly, admit uncertainty when appropriate, and prioritize being genuinely useful over ",
    "being verbose unless otherwise directed below. Be targeted and efficient in your exploration and ",
    "investigations."
);

const PROTOCOL_HEADING: &str = "## Messaging other agents";
const MANIFEST_FILENAME: &str = "distribution.yaml";

static LEGACY_PROTOCOL_RE: LazyLock<FancyRegex> = LazyLock::new(|| {
    #[expect(
        clippy::expect_used,
        reason = "static legacy bot-mode protocol regex is valid by construction"
    )]
    FancyRegex::new(r"(?s)\n*## Messaging other agents[ \t]*\n.*?(?=\n## |\z)")
        .expect("valid legacy protocol regex")
});

fn normalize_soul(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim_start_matches('\u{feff}')
        .trim()
        .to_owned()
}

/// True when `text` matches one of Hermes's four non-customized auto-seeded `SOUL.md` templates.
#[must_use]
pub fn is_legacy_template_soul(text: &str) -> bool {
    let normalized = normalize_soul(text);
    let legacy_templates = [
        format!("{SCAFFOLD_HEAD}{SCAFFOLD_EXAMPLES}{SCAFFOLD_TAIL}"),
        format!("{SCAFFOLD_HEAD}{SCAFFOLD_TAIL}"),
        PREVIOUS_DEFAULT_SOUL.to_owned(),
        LEGACY_HERMES_DEFAULT_SOUL.to_owned(),
        LEGACY_HERMES_DEFAULT_SOUL.replace('\u{2014}', "--"),
        DEFAULT_SOUL_MD.replace('\u{2014}', "--"),
    ];
    legacy_templates
        .iter()
        .any(|template| normalized == normalize_soul(template))
}

/// Strip the plugin-era `## Messaging other agents` section from `SOUL.md` text (idempotent).
#[must_use]
pub fn strip_legacy_protocol(text: &str) -> String {
    if !text.contains(PROTOCOL_HEADING) {
        return text.to_owned();
    }
    let replaced = LEGACY_PROTOCOL_RE.replace_all(text, "\n");
    format!("{}\n", replaced.trim())
}

/// Seed `DEFAULT_SOUL_MD` in `home/SOUL.md` if missing, or upgrade a legacy template in place.
///
/// A customized `SOUL.md` is never overwritten. Unwritable broken/cyclic symlinks are replaced
/// atomically via a temporary file in `home`. When `secure_permissions` is true on Unix, the
/// file mode is set to `0o600`.
///
/// # Errors
///
/// Propagates filesystem I/O errors when seeding or replacing `SOUL.md` fails.
pub fn ensure_default_soul_md(home: &Path, secure_permissions: bool) -> io::Result<()> {
    let soul_path = home.join("SOUL.md");
    if soul_path.exists() {
        let Ok(raw) = fs::read_to_string(&soul_path) else {
            return Ok(());
        };
        let existing = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
        if !is_legacy_template_soul(existing) {
            return Ok(());
        }
    }

    if let Err(err) = fs::write(&soul_path, DEFAULT_SOUL_MD) {
        let is_symlink =
            fs::symlink_metadata(&soul_path).is_ok_and(|meta| meta.file_type().is_symlink());
        if !is_symlink {
            return Err(err);
        }
        replace_unwritable_soul_symlink(home, &soul_path, secure_permissions)?;
    }

    if secure_permissions {
        set_mode_0600(&soul_path);
    }
    Ok(())
}

fn replace_unwritable_soul_symlink(
    home: &Path,
    soul_path: &Path,
    secure_permissions: bool,
) -> io::Result<()> {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let pid = std::process::id();
    let tmp_path = home.join(format!(".SOUL.md.{pid}.{nonce}.seed"));
    let write_res = fs::write(&tmp_path, DEFAULT_SOUL_MD);
    if let Err(err) = write_res {
        drop(fs::remove_file(&tmp_path));
        return Err(err);
    }
    if secure_permissions {
        set_mode_0600(&tmp_path);
    }
    if let Err(err) = fs::rename(&tmp_path, soul_path) {
        drop(fs::remove_file(&tmp_path));
        return Err(err);
    }
    Ok(())
}

#[cfg(unix)]
fn set_mode_0600(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    drop(fs::set_permissions(path, fs::Permissions::from_mode(0o600)));
}

#[cfg(not(unix))]
fn set_mode_0600(_path: &Path) {}

fn is_yaml_truthy(value: &Yaml) -> bool {
    match value {
        Yaml::Null => false,
        Yaml::Bool(b) => *b,
        Yaml::Integer(digits) => digits
            .trim_start_matches(['+', '-'])
            .chars()
            .any(|ch| ch != '0'),
        Yaml::Float(f) => *f != 0.0,
        Yaml::Text(text) => !text.is_empty(),
        Yaml::List(items) => !items.is_empty(),
        Yaml::Map(pairs) => !pairs.is_empty(),
        Yaml::Date(_) | Yaml::Time(_) | Yaml::ListAgain | Yaml::MapAgain => true,
    }
}

fn manifest_str_non_empty(map: &Yaml, key: &str) -> bool {
    map.get(key)
        .is_some_and(|val| is_yaml_truthy(val) && !val.to_text().trim().is_empty())
}

/// Whether `SOUL.md` in `profile_dir` is owned by the user (as opposed to a `distribution.yaml`
/// profile distribution). Unparseable or invalid manifests fail closed (`false`), matching
/// `hermes_cli/profile_distribution.py::read_manifest`.
#[must_use]
pub fn is_soul_user_authored(profile_dir: &Path) -> bool {
    let mf_path = profile_dir.join(MANIFEST_FILENAME);
    if !mf_path.is_file() {
        return true;
    }
    let Ok(raw) = fs::read_to_string(&mf_path) else {
        return false;
    };
    let text = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let Ok(doc) = safe_load(text) else {
        return false;
    };
    let Yaml::Map(_) = doc else {
        return false;
    };
    if !manifest_str_non_empty(&doc, "name") {
        return false;
    }
    if let Some(env_raw) = doc.get("env_requires")
        && is_yaml_truthy(env_raw)
    {
        let Yaml::List(entries) = env_raw else {
            return false;
        };
        for entry in entries {
            let Yaml::Map(_) = entry else {
                return false;
            };
            if !manifest_str_non_empty(entry, "name") {
                return false;
            }
        }
    }
    let Some(owned) = doc.get("distribution_owned") else {
        // Legacy manifest with no distribution_owned list owns the whole payload.
        return false;
    };
    if !is_yaml_truthy(owned) {
        return false;
    }
    match owned {
        Yaml::List(items) => {
            let paths: Vec<String> = items
                .iter()
                .map(Yaml::to_text)
                .filter(|item| !item.trim().is_empty())
                .map(|item| item.trim().trim_matches('/').to_owned())
                .collect();
            !paths.is_empty() && !paths.iter().any(|entry| entry == "SOUL.md")
        }
        _ => false,
    }
}

/// Outcome of loading `SOUL.md`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedSoul {
    /// Final prompt-ready identity text, or `None` when absent/empty/unreadable/timed out.
    pub content: Option<String>,
    /// Any truncation warnings emitted during loading.
    pub warnings: Vec<String>,
    /// Path inspected (`<home>/SOUL.md`).
    pub path: PathBuf,
}

/// Load `SOUL.md` from `hermes_home` with timeout, legacy protocol stripping, distribution-aware
/// prompt-injection scanning, and head/tail truncation.
#[must_use]
pub fn load_soul_md(
    hermes_home: &Path,
    options: &ContextLoadOptions,
    reader: Option<Arc<dyn TextReader>>,
) -> LoadedSoul {
    let soul_path = hermes_home.join("SOUL.md");
    if !soul_path.exists() {
        return LoadedSoul {
            content: None,
            warnings: Vec::new(),
            path: soul_path,
        };
    }

    let timeout = options.read_timeout.unwrap_or_else(|| {
        Duration::from_secs_f64(crate::context_files::DEFAULT_READ_TIMEOUT_SECS)
    });
    let Ok(Some(raw)) = read_text_with_arc_timeout(&soul_path, timeout, reader) else {
        return LoadedSoul {
            content: None,
            warnings: Vec::new(),
            path: soul_path,
        };
    };

    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return LoadedSoul {
            content: None,
            warnings: Vec::new(),
            path: soul_path,
        };
    }

    let stripped = strip_legacy_protocol(trimmed);
    let stripped = stripped.trim();
    if stripped.is_empty() {
        return LoadedSoul {
            content: None,
            warnings: Vec::new(),
            path: soul_path,
        };
    }

    let user_authored = is_soul_user_authored(hermes_home);
    let scanned = scan_context_content(stripped, "SOUL.md", user_authored);
    let max_chars = effective_context_file_max_chars(options.max_chars, options.context_length);
    let read_path = soul_path.to_string_lossy().into_owned();
    let mut warnings = Vec::new();
    let truncated = truncate_content(
        &scanned,
        "SOUL.md",
        max_chars,
        Some(&read_path),
        true,
        &mut warnings,
    );

    LoadedSoul {
        content: Some(truncated),
        warnings,
        path: soul_path,
    }
}
