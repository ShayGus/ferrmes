//! Personality overlays, `agent.system_prompt` resolution, and `prefill_messages_file`.
//!
//! Ported from `hermes_cli/personality.py`, `hermes_cli/cli_config_load.py`, and
//! `agent/turn_request_assembly.py` of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{
        self,
        ErrorKind::{CrossesDevices, ResourceBusy},
        Write,
    },
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

use ferrmes_yaml::Yaml;
use indexmap::IndexMap;
use serde_json::{Value, json};
use thiserror::Error;

use crate::personality_file::with_personality;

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
        parts.extend(value.get("system_prompt").map(Yaml::to_text));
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
        .filter(|value| is_yaml_truthy(value))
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

/// The answer to `/personality`, and what the command changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonalityAnswer {
    pub text: String,
    /// The name that the settings have now, if the command saved one. An empty name is no personality. The next request
    /// of each chat needs the overlay of the new settings.
    pub saved: Option<String>,
}

/// Lists the personalities, or saves the one in `words`
/// (`gateway/slash_commands_model.py::_handle_personality_command`). For the other arguments, see
/// [`persist_personality`].
#[must_use]
pub fn personality_answer(
    config_path: &Path,
    cfg: Option<&Yaml>,
    words: &str,
    preserve_existing_mode: bool,
) -> PersonalityAnswer {
    let answer = |text: String| PersonalityAnswer { text, saved: None };
    let words = words.trim();
    if words.is_empty() {
        return answer(render_personality_list(cfg));
    }
    let name = normalize_personality_name(words);
    let personalities = available_personalities(cfg);
    if !name.is_empty() && !personalities.contains_key(&name) {
        let names = personalities.keys().map(|name| format!(", `{name}`"));
        return answer(format!(
            "Unknown personality: `{}`\n\nAvailable: `none`{}",
            words.to_lowercase(),
            names.collect::<String>()
        ));
    }
    let Ok(name) = persist_personality(config_path, &name, preserve_existing_mode) else {
        return answer("⚠️ Failed to save personality change: config write failed".to_owned());
    };
    let text = if name.is_empty() {
        "🎭 Personality cleared — using base agent behavior.".to_owned()
    } else {
        format!("🎭 Personality set to **{name}**")
    };
    PersonalityAnswer {
        text: text + "\n_(takes effect on next message)_",
        saved: Some(name),
    }
}

/// Saves the name in `display.personality` of `config_path` and returns it. All other settings and the comments stay
/// (`hermes_cli/personality.py::persist_personality`).
///
/// A program that also changes the file can hold its lock. Then this function waits up to 15 seconds.
///
/// # Errors
///
/// Returns [`PersistPersonalityError`] if the file or its folder refuses the change, if its text is not YAML, or if the
/// change would damage another setting. Then the file stays as it was.
pub fn persist_personality(
    config_path: &Path,
    value: &str,
    preserve_existing_mode: bool,
) -> Result<String, PersistPersonalityError> {
    let name = normalize_personality_name(value);
    let io = |source| PersistPersonalityError::Io {
        path: config_path.to_path_buf(),
        source,
    };
    if let Some(folder) = config_path.parent() {
        fs::create_dir_all(folder).map_err(io)?;
    }
    // A link stays a link, and all homes that share the file have one lock.
    let file = if config_path.is_symlink() {
        fs::canonicalize(config_path).map_err(io)?
    } else {
        config_path.to_path_buf()
    };
    let _lock = lock(&file).map_err(io)?;
    let text = match fs::read_to_string(&file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        text => text.map_err(io)?,
    };
    let edited =
        with_personality(&text, &name).map_err(|error| PersistPersonalityError::InvalidYaml {
            path: config_path.to_path_buf(),
            reason: error.to_string(),
        })?;
    if let Some(edited) = edited {
        replace(&file, &edited).map_err(io)?;
    }
    #[cfg(unix)]
    if !preserve_existing_mode {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).ok();
    }
    Ok(name)
}

/// Hermes takes the same lock.
fn lock(file: &Path) -> io::Result<File> {
    const LONGEST: Duration = Duration::from_secs(15);
    let mut name = file.file_name().unwrap_or_default().to_os_string();
    name.push(".lock");
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    let lock = options.open(file.with_file_name(name))?;
    let start = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(lock),
            Err(TryLockError::Error(error)) => return Err(error),
            Err(TryLockError::WouldBlock) if start.elapsed() >= LONGEST => {
                return Err(io::ErrorKind::TimedOut.into());
            }
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// Puts the text in the place of the file, which nobody sees half written.
fn replace(file: &Path, text: &str) -> io::Result<()> {
    static NUMBER: AtomicU64 = AtomicU64::new(0);
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    let new = file.with_file_name(format!(".config_{}_{number}.tmp", std::process::id()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let write = || {
        let mut target = options.open(&new)?;
        target.write_all(text.as_bytes())?;
        target.sync_all()?;
        #[cfg(unix)]
        if let Ok(old) = fs::metadata(file) {
            use std::os::unix::fs::{MetadataExt, chown};
            // A command of the administrator must not take the file from its owner.
            chown(&new, Some(old.uid()), Some(old.gid())).ok();
            fs::set_permissions(&new, old.permissions())?;
        }
        match fs::rename(&new, file) {
            // A container can have the file as a mount of its own, and nothing can take the place of a mount.
            Err(error) if [ResourceBusy, CrossesDevices].contains(&error.kind()) => {
                fs::write(file, text)?;
                fs::remove_file(&new)
            }
            renamed => renamed,
        }
    };
    write().inspect_err(|_| {
        fs::remove_file(&new).ok();
    })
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
