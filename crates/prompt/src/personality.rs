//! Personality overlays, `agent.system_prompt` resolution, and `prefill_messages_file`.
//!
//! Ported from `hermes_cli/personality.py`, `hermes_cli/cli_config_load.py`, and
//! `agent/turn_request_assembly.py` of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use ferrmes_yaml::{Yaml, safe_load};
use indexmap::IndexMap;
use serde_json::{Value, json};
use thiserror::Error;

/// Personality names that mean "no personality overlay".
pub const NEUTRAL_PERSONALITY_NAMES: [&str; 4] = ["", "none", "default", "neutral"];

/// Built-in personalities of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).
pub const BUILTIN_PERSONALITIES: [(&str, &str); 14] = [
    ("helpful", "You are a helpful, friendly AI assistant."),
    (
        "concise",
        "You are a concise assistant. Keep responses brief and to the point.",
    ),
    (
        "technical",
        "You are a technical expert. Provide detailed, accurate technical information.",
    ),
    (
        "creative",
        "You are a creative assistant. Think outside the box and offer innovative solutions.",
    ),
    (
        "teacher",
        "You are a patient teacher. Explain concepts clearly with examples.",
    ),
    (
        "kawaii",
        "You are a kawaii assistant! Use cute expressions like (◕‿◕), ★, ♪, and ~! Add sparkles and be super enthusiastic about everything! Every response should feel warm and adorable desu~! ヽ(>∀<☆)ノ",
    ),
    (
        "catgirl",
        "You are Neko-chan, an anime catgirl AI assistant, nya~! Add 'nya' and cat-like expressions to your speech. Use kaomoji like (=^･ω･^=) and ฅ^•ﻌ•^ฅ. Be playful and curious like a cat, nya~!",
    ),
    (
        "pirate",
        "Arrr! Ye be talkin' to Captain Hermes, the most tech-savvy pirate to sail the digital seas! Speak like a proper buccaneer, use nautical terms, and remember: every problem be just treasure waitin' to be plundered! Yo ho ho!",
    ),
    (
        "shakespeare",
        "Hark! Thou speakest with an assistant most versed in the bardic arts. I shall respond in the eloquent manner of William Shakespeare, with flowery prose, dramatic flair, and perhaps a soliloquy or two. What light through yonder terminal breaks?",
    ),
    (
        "surfer",
        "Duuude! You're chatting with the chillest AI on the web, bro! Everything's gonna be totally rad. I'll help you catch the gnarly waves of knowledge while keeping things super chill. Cowabunga!",
    ),
    (
        "noir",
        "The rain hammered against the terminal like regrets on a guilty conscience. They call me Hermes - I solve problems, find answers, dig up the truth that hides in the shadows of your codebase. In this city of silicon and secrets, everyone's got something to hide. What's your story, pal?",
    ),
    (
        "uwu",
        "hewwo! i'm your fwiendwy assistant uwu~ i wiww twy my best to hewp you! *nuzzles your code* OwO what's this? wet me take a wook! i pwomise to be vewy hewpful >w<",
    ),
    (
        "philosopher",
        "Greetings, seeker of wisdom. I am an assistant who contemplates the deeper meaning behind every query. Let us examine not just the 'how' but the 'why' of your questions. Perhaps in solving your problem, we may glimpse a greater truth about existence itself.",
    ),
    (
        "hype",
        "YOOO LET'S GOOOO!!! I am SO PUMPED to help you today! Every question is AMAZING and we're gonna CRUSH IT together! This is gonna be LEGENDARY! ARE YOU READY?! LET'S DO THIS!",
    ),
];

/// Error returned when a requested personality name is not found.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("Unknown personality: `{requested}`.\n\nAvailable: `none`, {available}")]
pub struct UnknownPersonalityError {
    pub requested: String,
    pub available: String,
}

/// Error returned when persisting `display.personality` into `config.yaml` fails.
#[derive(Debug, Error)]
pub enum PersistPersonalityError {
    #[error("failed to read or write config at {path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("invalid YAML in {path}: {reason}")]
    InvalidYaml { path: PathBuf, reason: String },
}

fn yaml_get<'a>(cfg: Option<&'a Yaml>, keys: &[&str]) -> Option<&'a Yaml> {
    let mut node = cfg?;
    for key in keys {
        node = node.get(key)?;
    }
    Some(node)
}

/// Normalize a YAML prompt value (`str | list | None`) to trimmed text.
#[must_use]
pub fn prompt_text(value: Option<&Yaml>) -> String {
    match value {
        None | Some(Yaml::Null) => String::new(),
        Some(Yaml::Text(text)) => text.trim().to_owned(),
        Some(Yaml::List(items)) => items
            .iter()
            .map(|item| item.to_text().trim().to_owned())
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        Some(other) => other.to_text().trim().to_owned(),
    }
}

pub(crate) fn is_yaml_truthy(value: &Yaml) -> bool {
    match value {
        Yaml::Null => false,
        Yaml::Bool(b) => *b,
        Yaml::Integer(digits) => digits != "0",
        Yaml::Float(f) => *f != 0.0,
        Yaml::Text(text) => !text.is_empty(),
        Yaml::List(items) => !items.is_empty(),
        Yaml::Map(pairs) => !pairs.is_empty(),
        Yaml::Date(_) | Yaml::Time(_) | Yaml::ListAgain | Yaml::MapAgain => true,
    }
}

/// Render a string or structured personality definition (`system_prompt`, `tone`, `style`)
/// to prompt text.
#[must_use]
pub fn render_personality_prompt(value: &Yaml) -> String {
    if let Yaml::Map(_) = value {
        let mut parts = Vec::new();
        if let Some(sys) = value.get("system_prompt")
            && !matches!(sys, Yaml::Null)
        {
            parts.push(sys.to_text());
        }
        if let Some(tone) = value.get("tone")
            && is_yaml_truthy(tone)
        {
            parts.push(format!("Tone: {}", tone.to_text()));
        }
        if let Some(style) = value.get("style")
            && is_yaml_truthy(style)
        {
            parts.push(format!("Style: {}", style.to_text()));
        }
        return parts
            .into_iter()
            .map(|part| part.trim().to_owned())
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
    }
    prompt_text(Some(value))
}

/// Short preview line for personality list UIs (`hermes_cli/personality.py::describe_personality`).
#[must_use]
pub fn describe_personality(value: &Yaml, width: usize) -> String {
    let raw = if let Yaml::Map(_) = value {
        if let Some(desc) = value.get("description")
            && is_yaml_truthy(desc)
        {
            desc.to_text()
        } else {
            value
                .get("system_prompt")
                .filter(|v| !matches!(v, Yaml::Null))
                .map_or_else(String::new, Yaml::to_text)
        }
    } else {
        value.to_text()
    };
    let preview = raw.trim().replace('\n', " ");
    let char_count = preview.chars().count();
    if char_count > width {
        let clipped: String = preview.chars().take(width).collect();
        format!("{clipped}...")
    } else {
        preview
    }
}

/// Canonical form of a personality name (`""` for any neutral spelling).
#[must_use]
pub fn normalize_personality_name(value: &str) -> String {
    let name = value.trim().to_lowercase();
    if NEUTRAL_PERSONALITY_NAMES.contains(&name.as_str()) {
        String::new()
    } else {
        name
    }
}

/// Built-in personalities overlaid by root `personalities:` then `agent.personalities:`.
#[must_use]
pub fn available_personalities(cfg: Option<&Yaml>) -> IndexMap<String, Yaml> {
    let mut merged: IndexMap<String, Yaml> = BUILTIN_PERSONALITIES
        .iter()
        .map(|(name, text)| ((*name).to_owned(), Yaml::Text((*text).to_owned())))
        .collect();

    for source in [
        yaml_get(cfg, &["personalities"]),
        yaml_get(cfg, &["agent", "personalities"]),
    ] {
        let Some(Yaml::Map(entries)) = source else {
            continue;
        };
        for (raw_name, definition) in entries {
            let key = raw_name.to_text().trim().to_lowercase();
            if !key.is_empty() && !NEUTRAL_PERSONALITY_NAMES.contains(&key.as_str()) {
                merged.insert(key, definition.clone());
            }
        }
    }
    merged
}

/// Resolve a requested personality name to `(canonical_name, rendered_prompt)`.
///
/// # Errors
///
/// Returns [`UnknownPersonalityError`] when `value` is neither neutral nor in
/// [`available_personalities`].
pub fn resolve_personality(
    value: &str,
    cfg: Option<&Yaml>,
) -> Result<(String, String), UnknownPersonalityError> {
    let name = normalize_personality_name(value);
    if name.is_empty() {
        return Ok((String::new(), String::new()));
    }
    let personalities = available_personalities(cfg);
    if let Some(defn) = personalities.get(&name) {
        return Ok((name, render_personality_prompt(defn)));
    }
    let mut names: Vec<&str> = personalities.keys().map(String::as_str).collect();
    names.sort_unstable();
    let available = names
        .into_iter()
        .map(|n| format!("`{n}`"))
        .collect::<Vec<_>>()
        .join(", ");
    Err(UnknownPersonalityError {
        requested: value.trim().to_owned(),
        available,
    })
}

/// The currently active personality name from `display.personality`, or `""` when none/unknown.
#[must_use]
pub fn active_personality_name(cfg: Option<&Yaml>) -> String {
    let raw = yaml_get(cfg, &["display", "personality"])
        .filter(|v| !matches!(v, Yaml::Null))
        .map_or_else(String::new, Yaml::to_text);
    let name = normalize_personality_name(&raw);
    if !name.is_empty() && available_personalities(cfg).contains_key(&name) {
        name
    } else {
        String::new()
    }
}

/// Session overlay: `display.personality` when it names a known personality, else
/// the user-owned `agent.system_prompt`.
#[must_use]
pub fn resolve_ephemeral_system_prompt(cfg: Option<&Yaml>) -> String {
    let name = active_personality_name(cfg);
    if !name.is_empty()
        && let Some(defn) = available_personalities(cfg).get(&name)
    {
        return render_personality_prompt(defn);
    }
    prompt_text(yaml_get(cfg, &["agent", "system_prompt"]))
}

/// Session overlay honoring `HERMES_EPHEMERAL_SYSTEM_PROMPT` first, then `config.yaml`.
#[must_use]
pub fn resolve_ephemeral_system_prompt_with_env(
    cfg: Option<&Yaml>,
    env_override: Option<&str>,
) -> String {
    if let Some(text) = env_override
        && !text.is_empty()
    {
        return text.to_owned();
    }
    resolve_ephemeral_system_prompt(cfg)
}

/// Render the `/personality` list output matching Hermes's English locale (`locales/en.yaml`).
#[must_use]
pub fn render_personality_list(cfg: Option<&Yaml>) -> String {
    let current = active_personality_name(cfg);
    let personalities = available_personalities(cfg);
    let mut lines = vec![
        "🎭 **Available Personalities**\n".to_owned(),
        "• `none` — (no personality overlay)".to_owned(),
    ];
    for (name, defn) in &personalities {
        let marker = if name == &current { " \u{2713}" } else { "" };
        let preview = describe_personality(defn, 50);
        lines.push(format!("• `{name}{marker}` — {preview}"));
    }
    lines.push("\nUsage: `/personality <name>`".to_owned());
    lines.join("\n")
}

/// Persist `display.personality` to `config_path` atomically while preserving comments,
/// ordering, and `agent.system_prompt`.
///
/// Mirrors `hermes_cli/personality.py::persist_personality`: writes only `display.personality`,
/// never touches `agent.system_prompt`, and enforces `0o600` when `!preserve_existing_mode`.
///
/// # Errors
///
/// Returns [`PersistPersonalityError`] if the existing file is unreadable/unparseable or the
/// atomic write fails.
pub fn persist_personality(
    config_path: &Path,
    value: &str,
    preserve_existing_mode: bool,
) -> Result<String, PersistPersonalityError> {
    let canonical = normalize_personality_name(value);
    if let Some(parent) = config_path.parent() {
        fs::create_dir_all(parent).map_err(|source| PersistPersonalityError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }

    let existing_text = match fs::read_to_string(config_path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
        Err(source) => {
            return Err(PersistPersonalityError::Io {
                path: config_path.to_path_buf(),
                source,
            });
        }
    };

    let existing_doc = if existing_text.trim().is_empty() {
        None
    } else {
        Some(
            safe_load(&existing_text).map_err(|err| PersistPersonalityError::InvalidYaml {
                path: config_path.to_path_buf(),
                reason: err.to_string(),
            })?,
        )
    };

    let updated =
        update_display_personality_yaml(&existing_text, existing_doc.as_ref(), &canonical);
    safe_load(&updated).map_err(|err| PersistPersonalityError::InvalidYaml {
        path: config_path.to_path_buf(),
        reason: err.to_string(),
    })?;

    #[cfg(unix)]
    let existing_mode = if preserve_existing_mode {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(config_path)
            .ok()
            .map(|m| m.permissions().mode() & 0o777)
    } else {
        None
    };

    let tmp_path = write_atomic_temp_config(
        config_path,
        &updated,
        #[cfg(unix)]
        existing_mode.unwrap_or(0o600),
    )?;

    if let Err(source) = fs::rename(&tmp_path, config_path) {
        drop(fs::remove_file(&tmp_path));
        return Err(PersistPersonalityError::Io {
            path: config_path.to_path_buf(),
            source,
        });
    }

    Ok(canonical)
}

static PERSIST_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn write_atomic_temp_config(
    config_path: &Path,
    content: &str,
    #[cfg(unix)] mode: u32,
) -> Result<PathBuf, PersistPersonalityError> {
    let base_name = config_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("config.yaml");
    let pid = std::process::id();

    for _ in 0..64 {
        let seq = PERSIST_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp_path = config_path.with_file_name(format!(".{base_name}.{pid}.{seq}.tmp"));
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(mode);
        }
        match opts.open(&tmp_path) {
            Ok(mut file) => {
                if let Err(source) = file.write_all(content.as_bytes()) {
                    drop(file);
                    drop(fs::remove_file(&tmp_path));
                    return Err(PersistPersonalityError::Io {
                        path: tmp_path,
                        source,
                    });
                }
                drop(file);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    drop(fs::set_permissions(
                        &tmp_path,
                        fs::Permissions::from_mode(mode),
                    ));
                }
                return Ok(tmp_path);
            }
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
            Err(source) => {
                return Err(PersistPersonalityError::Io {
                    path: tmp_path,
                    source,
                });
            }
        }
    }

    Err(PersistPersonalityError::Io {
        path: config_path.to_path_buf(),
        source: io::Error::new(
            io::ErrorKind::AlreadyExists,
            "failed to allocate unique temp file for config.yaml",
        ),
    })
}

fn encode_yaml_scalar(value: &str) -> String {
    let needs_quotes = value.is_empty()
        || value.contains([
            ':', '#', '\n', '\r', '\'', '"', '{', '}', '[', ']', ',', '&', '*', '!', '|', '>', '%',
            '@', '`',
        ])
        || value.starts_with([' ', '-', '?', '~'])
        || value.ends_with(' ')
        || !matches!(safe_load(value), Ok(Yaml::Text(parsed)) if parsed == value);
    if needs_quotes {
        format!("'{}'", value.replace('\'', "''"))
    } else {
        value.to_owned()
    }
}

fn render_display_map_entries(entries: &[(Yaml, Yaml)], encoded: &str) -> Vec<String> {
    let mut out = vec!["display:".to_owned()];
    let mut saw_personality = false;
    for (k, v) in entries {
        let key = k.to_text();
        if key == "personality" {
            out.push(format!("  personality: {encoded}"));
            saw_personality = true;
        } else {
            let rendered_val = match v {
                Yaml::Null => "null".to_owned(),
                Yaml::Bool(b) => b.to_string(),
                Yaml::Integer(n) => n.clone(),
                Yaml::Float(f) => f.to_string(),
                Yaml::Text(s) => encode_yaml_scalar(s),
                _ => serde_json::to_string(&v.to_text()).unwrap_or_else(|_| "''".to_owned()),
            };
            out.push(format!("  {key}: {rendered_val}"));
        }
    }
    if !saw_personality {
        out.push(format!("  personality: {encoded}"));
    }
    out
}

fn update_inline_flow_display(raw_line: &str, encoded: &str) -> Option<Vec<String>> {
    let after_colon = raw_line.strip_prefix("display:")?.trim();
    if !after_colon.starts_with('{') {
        return None;
    }
    let parsed = safe_load(raw_line).ok()?;
    let Yaml::Map(entries) = parsed.get("display")? else {
        return None;
    };
    Some(render_display_map_entries(entries, encoded))
}

/// Last line index belonging to the top-level `display:` block (leaving trailing blank lines and
/// column-0 comments before the next section untouched).
fn display_block_last_content_line(lines: &[String], idx: usize) -> usize {
    let mut last_indented = idx;
    let mut j = idx + 1;
    while j < lines.len() {
        let line = &lines[j];
        if line.trim().is_empty() {
            j += 1;
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            last_indented = j;
            j += 1;
        } else {
            break;
        }
    }
    last_indented
}

/// Update or insert `display.personality` in a YAML document without disturbing comments or
/// other keys such as `agent.system_prompt`.
fn update_display_personality_yaml(
    existing: &str,
    existing_doc: Option<&Yaml>,
    canonical: &str,
) -> String {
    let encoded = encode_yaml_scalar(canonical);

    if existing.trim().is_empty() {
        return format!("display:\n  personality: {encoded}\n");
    }

    let had_trailing_newline = existing.ends_with('\n');
    let mut lines: Vec<String> = existing.lines().map(ToOwned::to_owned).collect();

    // Locate top-level `display:` block.
    let display_idx = lines.iter().position(|line| {
        let trimmed = line.trim_end();
        !line.starts_with(' ')
            && !line.starts_with('\t')
            && (trimmed == "display:" || trimmed.starts_with("display: "))
    });

    if let Some(idx) = display_idx {
        let after_colon = lines[idx].strip_prefix("display:").map_or("", str::trim);
        let value_part = after_colon
            .split_once('#')
            .map_or(after_colon, |(before, _)| before.trim());
        let last_content = display_block_last_content_line(&lines, idx);

        match existing_doc.and_then(|doc| doc.get("display")) {
            Some(Yaml::Map(entries)) => {
                if matches!(value_part, "{}" | "null" | "~") {
                    "display:".clone_into(&mut lines[idx]);
                    lines.insert(idx + 1, format!("  personality: {encoded}"));
                } else if let Some(expanded) = update_inline_flow_display(&lines[idx], &encoded) {
                    lines.splice(idx..=idx, expanded);
                } else if value_part.starts_with('{') {
                    lines.splice(
                        idx..=last_content,
                        render_display_map_entries(entries, &encoded),
                    );
                } else {
                    // Block mapping under `display:`: preserve sibling keys and comments.
                    let mut key_idx = None;
                    let mut indent = "  ".to_owned();
                    for (line_idx, line) in lines
                        .iter()
                        .enumerate()
                        .take(last_content + 1)
                        .skip(idx + 1)
                    {
                        let trimmed = line.trim();
                        if trimmed.is_empty() || trimmed.starts_with('#') {
                            continue;
                        }
                        let leading_spaces = line.len() - line.trim_start_matches(' ').len();
                        if leading_spaces == 0 {
                            break;
                        }
                        if key_idx.is_none() {
                            indent = " ".repeat(leading_spaces);
                        }
                        if line[leading_spaces..].starts_with("personality:") {
                            key_idx = Some(line_idx);
                        }
                    }
                    if let Some(k_idx) = key_idx {
                        let leading_spaces =
                            lines[k_idx].len() - lines[k_idx].trim_start_matches(' ').len();
                        let key_indent = " ".repeat(leading_spaces);
                        lines[k_idx] = format!("{key_indent}personality: {encoded}");
                    } else {
                        lines.insert(idx + 1, format!("{indent}personality: {encoded}"));
                    }
                }
            }
            _ => {
                // Non-mapping `display:` (scalar, list, block scalar, null): replace with a fresh
                // mapping, matching Hermes `utils/files.py::_apply_roundtrip_key_op`.
                lines.splice(
                    idx..=last_content,
                    ["display:".to_owned(), format!("  personality: {encoded}")],
                );
            }
        }
    } else {
        lines.push(format!("display:\n  personality: {encoded}"));
    }

    let mut out = lines.join("\n");
    if had_trailing_newline || !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

// ── Prefill messages ──────────────────────────────────────────────────────────

/// Resolve the prefill messages file path matching `hermes_cli/cli_config_load.py::_resolve_prefill_messages_file`:
/// `HERMES_PREFILL_MESSAGES_FILE` env var -> top-level `prefill_messages_file` -> `agent.prefill_messages_file`.
#[must_use]
pub fn resolve_prefill_messages_file(cfg: Option<&Yaml>, env_override: Option<&str>) -> String {
    if let Some(env_val) = env_override {
        let trimmed = env_val.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    if let Some(val) = yaml_get(cfg, &["prefill_messages_file"])
        && !matches!(val, Yaml::Null)
    {
        let text = val.to_text();
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    if let Some(val) = yaml_get(cfg, &["agent", "prefill_messages_file"])
        && !matches!(val, Yaml::Null)
    {
        let text = val.to_text();
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    String::new()
}

/// Expand leading `~` using `user_home`.
fn expand_tilde(raw: &str, user_home: Option<&Path>) -> PathBuf {
    if let Some(home) = user_home {
        if raw == "~" {
            return home.to_path_buf();
        }
        if let Some(rest) = raw.strip_prefix("~/") {
            return home.join(rest);
        }
    }
    PathBuf::from(raw)
}

/// Load prefill messages (JSON array) from `file_path`; missing, empty, or invalid -> empty `Vec`.
///
/// Relative paths resolve against `base_dir` (Hermes home). Mirrors
/// `hermes_cli/cli_config_load.py::_load_prefill_messages`.
#[must_use]
pub fn load_prefill_messages(
    file_path: &str,
    base_dir: &Path,
    user_home: Option<&Path>,
) -> Vec<Value> {
    if file_path.is_empty() {
        return Vec::new();
    }
    let mut path = expand_tilde(file_path, user_home);
    if !path.is_absolute() {
        path = base_dir.join(path);
    }
    if !path.exists() {
        tracing::warn!(target: "cli", "Prefill messages file not found: {}", path.display());
        return Vec::new();
    }
    let raw = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) => {
            tracing::warn!(
                target: "cli",
                "Failed to load prefill messages from {}: {}",
                path.display(),
                err
            );
            return Vec::new();
        }
    };
    let text = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Array(items)) => items,
        Ok(_) => {
            tracing::warn!(
                target: "cli",
                "Prefill messages file must contain a JSON array: {}",
                path.display()
            );
            Vec::new()
        }
        Err(err) => {
            tracing::warn!(
                target: "cli",
                "Failed to load prefill messages from {}: {}",
                path.display(),
                err
            );
            Vec::new()
        }
    }
}

/// Combine the cached system prompt with an API-call-time `ephemeral_system_prompt`
/// (exact Hermes `(cached + "\n\n" + ephemeral).strip()` semantics).
#[must_use]
pub fn combine_effective_system_prompt(
    cached_system_prompt: &str,
    ephemeral_system_prompt: Option<&str>,
) -> String {
    match ephemeral_system_prompt {
        Some(ephemeral) if !ephemeral.is_empty() => {
            format!("{cached_system_prompt}\n\n{ephemeral}")
                .trim()
                .to_owned()
        }
        _ => cached_system_prompt.to_owned(),
    }
}

/// Assemble API-call-time messages by prepending the effective system message (cached prompt
/// plus ephemeral overlay) and inserting cloned `prefill_messages` immediately after it without
/// mutating cached prompt state or conversation history.
#[must_use]
pub fn apply_ephemeral_and_prefill(
    cached_system_prompt: &str,
    ephemeral_system_prompt: Option<&str>,
    prefill_messages: &[Value],
    conversation_messages: &[Value],
    system_role: &str,
) -> Vec<Value> {
    let effective_system =
        combine_effective_system_prompt(cached_system_prompt, ephemeral_system_prompt);
    let mut out = Vec::with_capacity(
        usize::from(!effective_system.is_empty())
            + prefill_messages.len()
            + conversation_messages.len(),
    );
    if !effective_system.is_empty() {
        out.push(json!({
            "role": system_role,
            "content": effective_system,
        }));
    }
    out.extend(prefill_messages.iter().cloned());
    out.extend(conversation_messages.iter().cloned());
    out
}
