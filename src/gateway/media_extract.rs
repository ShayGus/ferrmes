//! Outbound media, image, and local file extraction with Hermes v1.0.8 parity.
//!
//! Ported from `gateway/platforms/base.py` (`extract_media`, `extract_images`,
//! `extract_local_files`, `validate_media_delivery_path`, `filter_media_delivery_paths`,
//! `strip_media_directives_for_display`), `gateway/media_policy.py`, and
//! `gateway/stream_consumer_directives.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::{HashMap, HashSet},
    env, fs,
    path::{Component, Path, PathBuf},
    sync::LazyLock,
    time::{Duration, SystemTime},
};

use base64::{Engine as _, prelude::BASE64_STANDARD};
use fancy_regex::Regex as FancyRegex;
use ferrmes_yaml::Yaml;
use regex::Regex;
use tracing::{info, warn};

const LOG: &str = "gateway.platforms.base";

/// Default recency window (seconds) for strict-mode fresh-file trust.
pub const DEFAULT_TRUST_RECENT_SECONDS: f64 = 600.0;

/// Deliverable extensions shared by `extract_media`, `extract_local_files`, and display cleanup.
pub const MEDIA_DELIVERY_EXTS: &[&str] = &[
    ".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".tiff", ".svg", // images
    ".mp4", ".mov", ".avi", ".mkv", ".webm", ".3gp", // video
    ".mp3", ".m2a", ".wav", ".ogg", ".opus", ".m4a", ".flac", // audio
    ".pdf", ".docx", ".doc", ".odt", ".rtf", ".txt", ".md", ".epub", // documents
    ".xlsx", ".xls", ".ods", ".csv", ".tsv", ".json", ".xml", ".yaml", ".yml", // data
    ".kmz", ".kml", ".geojson", ".gpx", // geospatial
    ".pptx", ".ppt", ".odp", ".key", // presentations
    ".zip", ".tar", ".gz", ".tgz", ".bz2", ".xz", ".7z", ".rar", ".apk", ".ipa", // archives
    ".html", ".htm", // web
];

/// Audio extensions eligible for `[[audio_as_voice]]`.
pub const AUDIO_EXTS: &[&str] = &[".ogg", ".opus", ".mp3", ".m2a", ".wav", ".m4a", ".flac"];

/// Video extensions for outbound dispatch.
pub const VIDEO_EXTS: &[&str] = &[".mp4", ".mov", ".avi", ".mkv", ".webm", ".3gp"];

/// Image extensions for outbound dispatch.
pub const IMAGE_EXTS: &[&str] = &[".jpg", ".jpeg", ".png", ".webp", ".gif"];

const IMAGE_URL_MARKERS: &[&str] = &[
    ".png",
    ".jpg",
    ".jpeg",
    ".gif",
    ".webp",
    "fal.media",
    "fal-cdn",
    "replicate.delivery",
];

const MEDIA_CJK_TERMINATORS: &str =
    "（）〈〉《》：，。；！？、\u{201c}\u{201d}\u{2018}\u{2019}【】";

const TERMINAL_SENTINEL: &str = "<|eos|>";

const MEDIA_DELIVERY_CACHE_SUBDIRS: &[&str] = &[
    "images",
    "audio",
    "videos",
    "documents",
    "screenshots",
    "generated",
];

const LEGACY_CACHE_SUBDIRS: &[&str] = &[
    "image_cache",
    "audio_cache",
    "video_cache",
    "document_cache",
    "browser_screenshots",
];

const CONNECTOR_DOWNLOADS_SUBDIR: &str = "downloads";

const DENIED_SYSTEM_PREFIXES: &[&str] = &[
    "/etc", "/proc", "/sys", "/dev", "/root", "/boot", "/var/log", "/var/lib", "/var/run",
];

const DENIED_HOME_SUBPATHS: &[&str] = &[
    ".ssh",
    ".aws",
    ".gnupg",
    ".kube",
    ".docker",
    ".config",
    ".azure",
    ".gcloud",
    ".claude",
    ".claude.json",
    ".codex",
    "Library/Keychains",
];

const ROOT_CREDENTIAL_PATHS: &[&str] = &[
    ".env",
    ".op.env",
    "auth.json",
    "auth.lock",
    "credentials",
    "config.yaml",
    ".anthropic_oauth.json",
    "google_token.json",
    "google_client_secret.json",
    "google_oauth_pending.json",
    "auth/google_oauth.json",
    "webhook_subscriptions.json",
    "bws_cache.json",
    "bws_cache.enc.json",
    "op_cache.json",
    "photon-sidecar.json",
    "cache/bws_cache.json",
    "cache/bws_cache.enc.json",
    "cache/op_cache.json",
    "runtime/photon-sidecar.json",
    "proxy_token",
    "mcp-tokens",
    "vault",
    "pairing",
    "platforms/pairing",
    "whatsapp/session",
    "platforms/whatsapp/session",
    "matrix/store",
    "platforms/matrix/store",
    "backend_migration",
    "webapp",
    "sessions",
    "browser-profile",
    "state.db",
    "state.db-wal",
    "state.db-shm",
    "state.db-journal",
    "kanban.db",
    "kanban.db-wal",
    "kanban.db-shm",
    "kanban.db-journal",
];

const BLOCKED_PROJECT_ENV_BASENAMES: &[&str] = &[
    ".env",
    ".env.local",
    ".env.development",
    ".env.production",
    ".env.test",
    ".env.staging",
    ".envrc",
];

const STREAM_FLAGS: &[&str] = &["[[audio_as_voice]]", "[[as_document]]"];

const MD_IMAGE_TAG_PATTERN: &str = r"!\[([^\]]*)\]\((https?://[^\s\)]+)\)";
const HTML_IMAGE_TAG_PATTERN: &str =
    r#"<img\s+src=["']?(https?://[^\s"'<>]+)["']?\s*/?>\s*(?:</img>)?"#;

static MD_IMAGE_RE: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(MD_IMAGE_TAG_PATTERN, "md image"));
static HTML_IMAGE_RE: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(HTML_IMAGE_TAG_PATTERN, "html image"));
static MD_IMAGE_DISPLAY_RE: LazyLock<Regex> = LazyLock::new(|| {
    compile_regex(
        &format!(r"(?:{MD_IMAGE_TAG_PATTERN})(?:\r?\n){{0,2}}"),
        "md image display",
    )
});
static HTML_IMAGE_DISPLAY_RE: LazyLock<Regex> = LazyLock::new(|| {
    compile_regex(
        &format!(r"(?:{HTML_IMAGE_TAG_PATTERN})(?:\r?\n){{0,2}}"),
        "html image display",
    )
});
static FENCED_CODE_RE: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"(?s)```[^\n]*\n.*?```", "fenced code"));
static INLINE_CODE_RE: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"`[^`\n]+`", "inline code"));
static BLOCKQUOTE_RE: LazyLock<Regex> = LazyLock::new(|| compile_regex(r"(?m)^>.*$", "blockquote"));
static MEDIA_PREFIX_BEFORE_TICK_RE: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"MEDIA:\s*$", "media prefix before tick"));
static JSON_STRING_VALUE_RE: LazyLock<FancyRegex> = LazyLock::new(|| {
    compile_fancy(
        r#"(?<=[:,{\[])\s*"((?:[^"\\\n]|\\.)*)""#,
        "json string value",
    )
});
static JSON_MEDIA_INNER_RE: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"MEDIA:\s*(?:~/|/|[A-Za-z]:[/\\])", "json media inner"));
static TRIPLE_NEWLINE_RE: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"\n{3,}", "triple newline"));
static EXTENSION_TOKEN_RE: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"^[ \t]*[^ \t]+", "extension token"));

static MEDIA_EXT_ALTERNATION: LazyLock<String> = LazyLock::new(|| {
    let mut exts: Vec<&str> = MEDIA_DELIVERY_EXTS
        .iter()
        .map(|ext| ext.trim_start_matches('.'))
        .collect();
    exts.sort_by_key(|ext| std::cmp::Reverse(ext.len()));
    exts.join("|")
});

static MEDIA_TAG_CLEANUP_RE: LazyLock<FancyRegex> = LazyLock::new(|| {
    let alt = &*MEDIA_EXT_ALTERNATION;
    let known = format!(
        r"(?:~/|/|[A-Za-z]:[/\\])(?:(?!MEDIA:)\S)+?(?:[^\S\n]+(?:(?!MEDIA:)\S)+?)*?\.(?:{alt})"
    );
    let cjk = MEDIA_CJK_TERMINATORS;
    let pattern = format!(
        concat!(
            r#"(?i)[`"'*_]{{0,3}}MEDIA:\s*"#,
            r#"(?P<path>`[^`\n]+?`|"[^"\n]+?"|'[^'\n]+?'|{known}|{known}_(?:(?!MEDIA:)\S)+?)"#,
            r#"(?:(?=_{{0,3}}(?:[\s`"'*,;:)\]\}}\[{cjk}]|MEDIA:|\.(?:\s|$)|$))[`"'*_]{{0,3}}\.?|"#,
            r#"(?:\\[nrt])+(?=[\s`"'*_,;:)\]\}}\[{cjk}]|MEDIA:|$))"#
        ),
        known = known,
        cjk = cjk,
    );
    compile_fancy(&pattern, "media tag cleanup")
});

static MEDIA_EXTENSIONLESS_TAG_RE: LazyLock<FancyRegex> = LazyLock::new(|| {
    let cjk = MEDIA_CJK_TERMINATORS;
    let pattern = format!(
        concat!(
            r#"(?i)[`"'*_]{{0,3}}MEDIA:\s*"#,
            r#"(?P<path>`[^`\n]+`|"[^"\n]+"|'[^'\n]+'|"#,
            r#"(?:~/|/|[A-Za-z]:[/\\])[^\s\n`"']+?)"#,
            r#"(?=[`"'\s,;:)\]\}}{cjk}]|MEDIA:|$)"#,
            r#"[`"'*_]{{0,3}}\s*"#
        ),
        cjk = cjk,
    );
    compile_fancy(&pattern, "media extensionless tag")
});

static BACKUP_END_RE: LazyLock<FancyRegex> = LazyLock::new(|| {
    let alt = &*MEDIA_EXT_ALTERNATION;
    compile_fancy(&format!(r"(?i)\.(?:{alt})_\S+(?=\s)"), "backup end")
});

static LOCAL_FILE_PATH_RE: LazyLock<FancyRegex> = LazyLock::new(|| {
    let ext_part = MEDIA_DELIVERY_EXTS
        .iter()
        .map(|ext| ext.trim_start_matches('.'))
        .collect::<Vec<_>>()
        .join("|");
    let pattern = format!(
        r"(?i)(?<![/:\w.])(?:~/|/|[A-Za-z]:[/\\])(?:[\w.\-]+[/\\])*[\w.\-]+\.(?:{ext_part})\b"
    );
    compile_fancy(&pattern, "local file path")
});

static PENDING_MEDIA_RE: LazyLock<FancyRegex> = LazyLock::new(|| {
    compile_fancy(
        r#"(?i)MEDIA:\s*(?:$|[`"'~/\\]|[A-Za-z](?::|$))|(?<![A-Za-z0-9])[`"'*_]{0,3}M(?:E(?:D(?:I(?:A)?)?)?)?$"#,
        "pending media",
    )
});

static PENDING_FLAG_RE: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"\[\[?[A-Za-z_]*\]?$", "pending flag"));

static PENDING_IMAGE_RE: LazyLock<FancyRegex> = LazyLock::new(|| {
    compile_fancy(
        concat!(
            r#"!\[[^\]]*(?:\](?:\([^)\s]*)?)?\z|"#,
            r#"(?<![\w)\]"'”’!?.*_~`])!\z|"#,
            r#"<(?:i(?:m(?:g(?:\s+(?:s(?:r(?:c(?:=["']?[^\s"'<>]*["']?\s*/?)?)?)?)?)?)?)?)?\z|"#,
            r#"</(?:i(?:m(?:g)?)?)?\z"#
        ),
        "pending image",
    )
});

fn compile_regex(pattern: &str, name: &str) -> Regex {
    #[expect(clippy::expect_used, reason = "compile-time constant regex literal")]
    Regex::new(pattern).expect(name)
}

fn compile_fancy(pattern: &str, name: &str) -> FancyRegex {
    #[expect(clippy::expect_used, reason = "compile-time constant regex literal")]
    FancyRegex::new(pattern).expect(name)
}

/// Extracted `![alt](url)` or `<img src="...">` image reference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractedImage {
    pub url: String,
    pub alt: String,
}

/// Extracted `MEDIA:<path>` item with voice flag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaItem {
    pub path: String,
    pub is_voice: bool,
}

/// Result of [`extract_media`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractedMedia {
    pub items: Vec<MediaItem>,
    pub cleaned: String,
    pub as_document: bool,
}

/// Rejected media item recorded by [`filter_media_delivery_paths`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DroppedMedia {
    pub path: String,
    pub reason: &'static str,
}

/// Outbound media delivery policy matching Hermes `gateway/media_policy.py` and
/// `gateway/platforms/base.py`.
#[derive(Clone, Debug)]
pub struct MediaPolicy {
    pub strict: bool,
    pub trust_recent_files: bool,
    pub trust_recent_seconds: f64,
    pub allow_dirs: Vec<PathBuf>,
    pub hermes_home: PathBuf,
    pub hermes_root: PathBuf,
    pub user_home: Option<PathBuf>,
    pub env_home: Option<PathBuf>,
    pub real_home: Option<PathBuf>,
    pub media_delivery_enabled: bool,
    /// Optional `(host_root, container_root)` mounts for Docker path translation.
    pub docker_mounts: Vec<(PathBuf, PathBuf)>,
    /// Override for deterministic recency tests; `None` reads `SystemTime::now()`.
    pub now_override: Option<SystemTime>,
}

impl Default for MediaPolicy {
    fn default() -> Self {
        let user_home = env::home_dir();
        let env_home = env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        let real_home = env::var_os("HERMES_REAL_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        let default_root = user_home
            .clone()
            .unwrap_or_else(|| PathBuf::from("/"))
            .join(".hermes");
        let hermes_home = env::var_os("HERMES_HOME")
            .filter(|v| !v.is_empty())
            .map_or_else(|| default_root.clone(), PathBuf::from);
        Self {
            strict: false,
            trust_recent_files: true,
            trust_recent_seconds: DEFAULT_TRUST_RECENT_SECONDS,
            allow_dirs: Vec::new(),
            hermes_home,
            hermes_root: default_root,
            user_home,
            env_home,
            real_home,
            media_delivery_enabled: true,
            docker_mounts: Vec::new(),
            now_override: None,
        }
    }
}

impl MediaPolicy {
    /// Build a policy from the `gateway` section of `config.yaml` and environment variables,
    /// matching `gateway/media_policy.py` (env overrides config; unknown config values fail safe).
    #[must_use]
    pub fn from_config_and_env<F>(
        gateway_cfg: Option<&Yaml>,
        mut env_get: F,
        hermes_home: PathBuf,
        hermes_root: PathBuf,
        user_home: Option<PathBuf>,
    ) -> Self
    where
        F: FnMut(&str) -> Option<String>,
    {
        // An empty variable does not hide the setting. Without the setting it still means "off".
        let mut flag = |name: &str, key: &str, usual: bool, fail_safe: bool| {
            let variable = env_get(name);
            let is_set = gateway_cfg
                .and_then(|cfg| cfg.get(key))
                .is_some_and(|value| !matches!(value, Yaml::Null));
            match variable {
                Some(text) if !text.is_empty() || !is_set => parse_policy_flag(&text, usual),
                _ => config_flag(gateway_cfg, key, usual, fail_safe),
            }
        };
        let strict = flag("HERMES_MEDIA_DELIVERY_STRICT", "strict", false, true);
        let trust_recent_files = flag(
            "HERMES_MEDIA_TRUST_RECENT_FILES",
            "trust_recent_files",
            true,
            false,
        );
        // Unlike the switches above, the setting wins over the variable.
        let raw_seconds = yaml_string(gateway_cfg, "trust_recent_files_seconds")
            .or_else(|| env_get("HERMES_MEDIA_TRUST_RECENT_SECONDS"))
            .unwrap_or_default();
        let trust_recent_seconds = parse_recency_seconds(&raw_seconds);

        let raw_allow = env_get("HERMES_MEDIA_ALLOW_DIRS")
            .filter(|val| !val.is_empty())
            .or_else(|| yaml_allow_dirs(gateway_cfg))
            .unwrap_or_default();
        let allow_dirs = parse_allow_dirs(&raw_allow, user_home.as_deref());

        let env_home = env_get("HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
        let real_home = env_get("HERMES_REAL_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);

        Self {
            strict,
            trust_recent_files,
            trust_recent_seconds,
            allow_dirs,
            hermes_home,
            hermes_root,
            user_home,
            env_home,
            real_home,
            media_delivery_enabled: true,
            docker_mounts: Vec::new(),
            now_override: None,
        }
    }

    /// Effective recency window in seconds (`0.0` when `trust_recent_files` is disabled).
    #[must_use]
    pub fn recency_window_seconds(&self) -> f64 {
        if !self.trust_recent_files {
            return 0.0;
        }
        if self.trust_recent_seconds.is_finite() {
            self.trust_recent_seconds.max(0.0)
        } else {
            DEFAULT_TRUST_RECENT_SECONDS
        }
    }

    fn expand_tilde(&self, raw: &str) -> PathBuf {
        expand_tilde_with(raw, self.user_home.as_deref())
    }

    fn profile_dirs(&self) -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(self.hermes_root.join("profiles")) else {
            return Vec::new();
        };
        entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect()
    }

    fn credential_home_roots(&self) -> Vec<PathBuf> {
        let mut seen = HashSet::new();
        let mut roots = Vec::new();
        for root in std::iter::once(self.hermes_home.clone())
            .chain(std::iter::once(self.hermes_root.clone()))
            .chain(self.profile_dirs())
        {
            if seen.insert(root.clone()) {
                roots.push(root);
            }
        }
        roots
    }

    fn allowed_roots(&self) -> Vec<PathBuf> {
        let mut roots = Vec::new();
        for sub in LEGACY_CACHE_SUBDIRS {
            roots.push(self.hermes_home.join(sub));
        }
        for sub in MEDIA_DELIVERY_CACHE_SUBDIRS {
            roots.push(self.hermes_home.join("cache").join(sub));
        }
        let profiles = self.profile_dirs();
        for profile in &profiles {
            for sub in MEDIA_DELIVERY_CACHE_SUBDIRS {
                roots.push(profile.join("cache").join(sub));
            }
        }
        roots.push(self.hermes_home.join(CONNECTOR_DOWNLOADS_SUBDIR));
        for profile in &profiles {
            roots.push(profile.join(CONNECTOR_DOWNLOADS_SUBDIR));
        }
        roots.extend(self.allow_dirs.iter().cloned());
        roots
    }

    fn denied_paths(&self) -> Vec<PathBuf> {
        let mut paths: Vec<PathBuf> = DENIED_SYSTEM_PREFIXES.iter().map(PathBuf::from).collect();
        let mut homes_seen = HashSet::new();
        let mut homes = Vec::new();
        for home in [&self.user_home, &self.env_home, &self.real_home]
            .into_iter()
            .flatten()
        {
            if homes_seen.insert(home.clone()) {
                homes.push(home.clone());
            }
        }
        let cred_roots = self.credential_home_roots();
        for root in &cred_roots {
            let profile_home = root.join("home");
            if homes_seen.insert(profile_home.clone()) {
                homes.push(profile_home);
            }
        }
        for home in &homes {
            for sub in DENIED_HOME_SUBPATHS {
                paths.push(home.join(sub));
            }
        }
        for root in &cred_roots {
            for rel in ROOT_CREDENTIAL_PATHS {
                paths.push(root.join(rel));
            }
        }
        paths
    }

    fn path_under_denied_prefix(&self, resolved: &Path) -> bool {
        let resolved_home = self.user_home.as_deref().map(resolve_non_strict);
        for denied in self.denied_paths() {
            let resolved_denied = resolve_non_strict(&denied);
            if deny_path_under(resolved, &resolved_denied)
                && resolved_home.as_deref() != Some(resolved_denied.as_path())
            {
                return true;
            }
        }
        false
    }

    fn translate_docker_path(&self, candidate: &Path) -> Option<PathBuf> {
        if self.docker_mounts.is_empty() {
            return None;
        }
        let cand_str = candidate.to_string_lossy();
        if !cand_str.starts_with('/') {
            return None;
        }
        let mut matched: Vec<(&PathBuf, &PathBuf, usize)> = self
            .docker_mounts
            .iter()
            .filter_map(|(host_root, container_root)| {
                let raw = container_root.to_string_lossy();
                let prefix = raw.trim_end_matches('/');
                let prefix = if prefix.is_empty() { "/" } else { prefix };
                let is_match = if prefix == "/" {
                    cand_str.starts_with('/')
                } else {
                    cand_str == prefix
                        || (cand_str.starts_with(prefix)
                            && cand_str.as_bytes().get(prefix.len()) == Some(&b'/'))
                };
                is_match.then_some((host_root, container_root, prefix.len()))
            })
            .collect();
        matched.sort_by_key(|(_, _, len)| std::cmp::Reverse(*len));
        for (host_root, container_root, _) in matched {
            let Ok(rel) = candidate.strip_prefix(container_root) else {
                continue;
            };
            // A file that is not in this mount can be in one with a shorter path.
            let Ok(host_resolved) = fs::canonicalize(host_root) else {
                continue;
            };
            let Ok(translated) = fs::canonicalize(host_resolved.join(rel)) else {
                continue;
            };
            if translated == host_resolved || translated.starts_with(&host_resolved) {
                return Some(translated);
            }
        }
        None
    }

    fn file_is_recently_produced(&self, resolved: &Path, window_seconds: f64) -> bool {
        if window_seconds <= 0.0 {
            return false;
        }
        let Ok(meta) = fs::metadata(resolved) else {
            return false;
        };
        let Ok(modified) = meta.modified() else {
            return false;
        };
        let now = self.now_override.unwrap_or_else(SystemTime::now);
        match now.duration_since(modified) {
            Ok(age) => age <= Duration::from_secs_f64(window_seconds),
            // Future mtime (clock skew / test touch) satisfies `now - mtime <= window` in Python.
            Err(_) => true,
        }
    }
}

/// True if `name` is a secret-bearing project `.env` filename (case-folded like Hermes
/// `agent/file_safety.py::is_project_env_basename`).
#[must_use]
pub fn is_project_env_basename(name: &str) -> bool {
    let folded = unicode_casefold_ascii_plus_long_s(name);
    BLOCKED_PROJECT_ENV_BASENAMES.contains(&folded.as_str())
}

fn unicode_casefold_ascii_plus_long_s(text: &str) -> String {
    text.chars()
        .flat_map(|ch| match ch {
            '\u{017f}' => ['s', '\0'].into_iter().take(1),
            other => {
                // `to_lowercase()` handles standard Unicode; `\u{017f}` (long s) folds to `s`.
                let lower = other.to_lowercase().next().unwrap_or(other);
                [lower, '\0'].into_iter().take(1)
            }
        })
        .collect()
}

/// Validate a local file path for native outbound media delivery, matching Hermes
/// `gateway/platforms/base.py::validate_media_delivery_path`.
#[must_use]
pub fn validate_media_delivery_path(path: &str, policy: &MediaPolicy) -> Option<String> {
    if !policy.media_delivery_enabled {
        return None;
    }
    let candidate = normalize_media_tag_path(path);
    if candidate.is_empty() || candidate.contains('\0') {
        return None;
    }
    let expanded = policy.expand_tilde(&candidate);
    if !expanded.is_absolute() {
        return None;
    }
    let resolved = policy
        .translate_docker_path(&expanded)
        .or_else(|| fs::canonicalize(&expanded).ok())?;
    if !resolved.is_file() {
        return None;
    }
    if resolved
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(is_project_env_basename)
    {
        return None;
    }
    for root in policy.allowed_roots() {
        let resolved_root = resolve_non_strict(&root);
        if resolved.starts_with(&resolved_root) {
            return Some(resolved.to_string_lossy().into_owned());
        }
    }
    if !policy.strict {
        return (!policy.path_under_denied_prefix(&resolved))
            .then(|| resolved.to_string_lossy().into_owned());
    }
    let window = policy.recency_window_seconds();
    if window > 0.0
        && !policy.path_under_denied_prefix(&resolved)
        && policy.file_is_recently_produced(&resolved, window)
    {
        return Some(resolved.to_string_lossy().into_owned());
    }
    None
}

/// Drop unsafe `MEDIA:` paths and normalize accepted paths, collecting rejected items.
#[must_use]
pub fn filter_media_delivery_paths(
    media_files: &[MediaItem],
    policy: &MediaPolicy,
) -> (Vec<MediaItem>, Vec<DroppedMedia>) {
    let mut accepted = Vec::new();
    let mut dropped = Vec::new();
    for item in media_files {
        if let Some(safe) = validate_media_delivery_path(&item.path, policy) {
            accepted.push(MediaItem {
                path: safe,
                is_voice: item.is_voice,
            });
        } else {
            let reason = if existing_regular_file(&item.path, policy) {
                "denied by the delivery policy"
            } else {
                "not found on this host"
            };
            warn!(
                target: LOG,
                "Skipping MEDIA directive path ({reason}): {}",
                item.path
            );
            dropped.push(DroppedMedia {
                path: item.path.clone(),
                reason,
            });
        }
    }
    (accepted, dropped)
}

/// Drop unsafe bare local file paths and normalize accepted paths.
#[must_use]
pub fn filter_local_delivery_paths(file_paths: &[String], policy: &MediaPolicy) -> Vec<String> {
    let mut accepted = Vec::new();
    for raw in file_paths {
        if let Some(safe) = validate_media_delivery_path(raw, policy) {
            accepted.push(safe);
        } else {
            let reason = if existing_regular_file(raw, policy) {
                "denied by the delivery policy"
            } else {
                "not found on this host"
            };
            warn!(target: LOG, "Skipping local file path ({reason}): {raw}");
        }
    }
    accepted
}

/// Extract `![alt](url)` and `<img src="...">` image URLs from a response.
///
/// Mirrors `BasePlatformAdapter.extract_images`.
#[must_use]
pub fn extract_images(content: &str) -> (Vec<ExtractedImage>, String) {
    let mut images = Vec::new();
    for cap in MD_IMAGE_RE.captures_iter(content) {
        let Some(alt) = cap.get(1).map(|m| m.as_str()) else {
            continue;
        };
        let Some(url) = cap.get(2).map(|m| m.as_str()) else {
            continue;
        };
        let lower = url.to_lowercase();
        if IMAGE_URL_MARKERS
            .iter()
            .any(|marker| lower.ends_with(marker) || lower.contains(marker))
        {
            images.push(ExtractedImage {
                url: url.to_owned(),
                alt: alt.to_owned(),
            });
        }
    }
    for cap in HTML_IMAGE_RE.captures_iter(content) {
        if let Some(url) = cap.get(1).map(|m| m.as_str()) {
            images.push(ExtractedImage {
                url: url.to_owned(),
                alt: String::new(),
            });
        }
    }
    if images.is_empty() {
        return (images, content.to_owned());
    }
    let extracted_urls: HashSet<&str> = images.iter().map(|img| img.url.as_str()).collect();
    let cleaned = MD_IMAGE_RE.replace_all(content, |caps: &regex::Captures<'_>| {
        let url = caps.get(2).map_or("", |m| m.as_str());
        if extracted_urls.contains(url) {
            String::new()
        } else {
            caps.get(0).map_or("", |m| m.as_str()).to_owned()
        }
    });
    let cleaned = HTML_IMAGE_RE.replace_all(&cleaned, |caps: &regex::Captures<'_>| {
        let url = caps.get(1).map_or("", |m| m.as_str());
        if extracted_urls.contains(url) {
            String::new()
        } else {
            caps.get(0).map_or("", |m| m.as_str()).to_owned()
        }
    });
    let collapsed = TRIPLE_NEWLINE_RE.replace_all(&cleaned, "\n\n");
    (images, collapsed.trim().to_owned())
}

/// Hide image tags that [`extract_images`] delivers as attachments post-stream.
///
/// Mirrors `gateway/stream_consumer_directives.py::strip_image_tags_for_display`.
#[must_use]
pub fn strip_image_tags_for_display(text: &str) -> String {
    if !text.contains("![") && !text.contains("<img") {
        return text.to_owned();
    }
    let (images, _) = extract_images(text);
    if images.is_empty() {
        return text.to_owned();
    }
    let urls: HashSet<&str> = images.iter().map(|img| img.url.as_str()).collect();
    let stripped = MD_IMAGE_DISPLAY_RE.replace_all(text, |caps: &regex::Captures<'_>| {
        let url = caps.get(2).map_or("", |m| m.as_str());
        if urls.contains(url) {
            String::new()
        } else {
            caps.get(0).map_or("", |m| m.as_str()).to_owned()
        }
    });
    let stripped = HTML_IMAGE_DISPLAY_RE.replace_all(&stripped, |caps: &regex::Captures<'_>| {
        let url = caps.get(1).map_or("", |m| m.as_str());
        if urls.contains(url) {
            String::new()
        } else {
            caps.get(0).map_or("", |m| m.as_str()).to_owned()
        }
    });
    stripped.into_owned()
}

/// True while the end of cleaned streamed text may still become a hidden attachment.
///
/// Mirrors `gateway/stream_consumer_directives.py::has_pending_media_directive`.
#[must_use]
pub fn has_pending_media_directive(cleaned: &str) -> bool {
    let line = cleaned.rsplit_once('\n').map_or(cleaned, |(_, tail)| tail);
    if PENDING_MEDIA_RE.is_match(line).unwrap_or(false)
        || PENDING_IMAGE_RE.is_match(cleaned).unwrap_or(false)
    {
        return true;
    }
    PENDING_FLAG_RE.find(line).is_some_and(|m| {
        let fragment = m.as_str();
        STREAM_FLAGS.iter().any(|flag| flag.starts_with(fragment))
    })
}

/// Extract `MEDIA:<path>` tags and strip `[[audio_as_voice]]` / `[[as_document]]`.
///
/// Mirrors `BasePlatformAdapter.extract_media`.
#[must_use]
pub fn extract_media(content: &str, policy: &MediaPolicy) -> ExtractedMedia {
    let has_voice_tag = content.contains("[[audio_as_voice]]");
    let as_document = content.contains("[[as_document]]");
    let mut cleaned = content
        .replace("[[audio_as_voice]]", "")
        .replace("[[as_document]]", "");
    let scan_content = mask_media_scan_text(content, policy);

    let mut items = Vec::new();
    let mut seen_paths = HashSet::new();
    let mut dropped_nul = false;

    let mut add = |path: String| {
        if path.contains('\0') {
            dropped_nul = true;
            return;
        }
        if seen_paths.insert(path.clone()) {
            let is_audio = Path::new(&path)
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    AUDIO_EXTS.contains(&format!(".{}", ext.to_lowercase()).as_str())
                });
            items.push(MediaItem {
                path,
                is_voice: has_voice_tag && is_audio,
            });
        }
    };

    for m in media_tag_matches(&scan_content, policy) {
        let path = normalize_media_tag_path(&m.path);
        if !path.is_empty() {
            let expanded = if path.contains('\0') {
                path
            } else {
                policy.expand_tilde(&path).to_string_lossy().into_owned()
            };
            add(expanded);
        }
    }

    for (_, safe_path, _) in extensionless_media_matches(&scan_content, policy) {
        add(safe_path);
    }

    if !items.is_empty() || dropped_nul {
        let spans = deliverable_tag_spans(&cleaned, policy);
        if !spans.is_empty() {
            let deleted = delete_spans(&cleaned, &spans);
            TRIPLE_NEWLINE_RE
                .replace_all(&deleted, "\n\n")
                .trim()
                .clone_into(&mut cleaned);
        }
    }

    ExtractedMedia {
        items,
        cleaned,
        as_document,
    }
}

/// Strip `MEDIA:` directives and `[[audio_as_voice]]` / `[[as_document]]` for display.
///
/// Mirrors `BasePlatformAdapter.strip_media_directives_for_display`.
#[must_use]
pub fn strip_media_directives_for_display(text: &str, policy: &MediaPolicy) -> String {
    if !has_media_directives(text) {
        return text.to_owned();
    }
    let stripped = strip_media_tag_directives(text, policy);
    TRIPLE_NEWLINE_RE
        .replace_all(&stripped, "\n\n")
        .trim_end()
        .to_owned()
}

/// Extract bare local file paths (absolute, `~/`, or drive-letter) with deliverable extensions,
/// skipping fenced and inline code spans.
///
/// Mirrors `BasePlatformAdapter.extract_local_files`.
#[must_use]
pub fn extract_local_files(content: &str, policy: &MediaPolicy) -> (Vec<String>, String) {
    let spans = code_spans(content);
    let mut order: Vec<String> = Vec::new();
    let mut unique: HashMap<String, String> = HashMap::new();

    for mat in LOCAL_FILE_PATH_RE.find_iter(content).flatten() {
        let start = mat.start();
        if spans.iter().any(|&(s, e)| s <= start && start < e) {
            continue;
        }
        let raw = mat.as_str();
        let expanded_path = policy.expand_tilde(raw);
        let expanded = expanded_path.to_string_lossy().into_owned();
        if expanded_path.is_file() {
            unique.entry(expanded).or_insert_with(|| {
                order.push(expanded_path.to_string_lossy().into_owned());
                raw.to_owned()
            });
        } else {
            info!(
                target: LOG,
                "Skipping bare file path in reply (no file on disk): {raw}"
            );
        }
    }

    if order.is_empty() {
        return (Vec::new(), content.to_owned());
    }
    let mut cleaned = content.to_owned();
    for key in &order {
        if let Some(raw) = unique.get(key) {
            cleaned = cleaned.replace(raw, "");
        }
    }
    let cleaned = TRIPLE_NEWLINE_RE
        .replace_all(&cleaned, "\n\n")
        .trim()
        .to_owned();
    (order, cleaned)
}

fn has_media_directives(text: &str) -> bool {
    text.contains("MEDIA:")
        || text.contains("[[audio_as_voice]]")
        || text.contains("[[as_document]]")
}

fn strip_media_tag_directives(text: &str, policy: &MediaPolicy) -> String {
    if text.is_empty() || !has_media_directives(text) {
        return text.to_owned();
    }
    let cleaned = text
        .replace("[[audio_as_voice]]", "")
        .replace("[[as_document]]", "");
    let spans = deliverable_tag_spans(&cleaned, policy);
    delete_spans(&cleaned, &spans)
}

fn normalize_media_tag_path(raw: &str) -> String {
    let mut path = raw.trim();
    if path.len() >= 2 {
        let bytes = path.as_bytes();
        if bytes[0] == bytes[bytes.len() - 1] && matches!(bytes[0], b'`' | b'"' | b'\'') {
            path = path[1..path.len() - 1].trim();
        }
    }
    path.trim_start_matches(['`', '"', '\''])
        .trim_end_matches(['`', '"', '\'', ',', '.', ';', ':', ')', '}', ']'])
        .to_owned()
}

fn path_lacks_deliverable_extension(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_none_or(|ext| {
            let dot_ext = format!(".{}", ext.to_lowercase());
            !MEDIA_DELIVERY_EXTS.contains(&dot_ext.as_str())
        })
}

/// Puts each picture that a `MEDIA:` tag names into the text itself, because a program on another computer cannot read
/// the file. Other tags stay (`_resolve_media_to_data_urls` of `gateway/platforms/api_server.py`).
pub(super) fn with_pictures_inside(text: &str, policy: &MediaPolicy) -> Option<String> {
    let scanned = terminal_sentinel_start(text).map_or(text, |end| &text[..end]);
    let mut shown = String::new();
    let mut done = 0;
    for tag in MEDIA_TAG_CLEANUP_RE.captures_iter(scanned) {
        let tag = tag.ok()?;
        let (Some(whole), Some(path)) = (tag.get(0), tag.name("path")) else {
            continue;
        };
        if let Some(picture) = picture_as_data(path.as_str(), policy) {
            shown.push_str(&scanned[done..whole.start()]);
            shown.push_str(&picture);
            done = whole.end();
        }
    }
    (done > 0).then(|| shown + &scanned[done..])
}

fn picture_as_data(path: &str, policy: &MediaPolicy) -> Option<String> {
    /// `_MEDIA_DATA_URL_MAX_BYTES`
    const LARGEST: u64 = 5 * 1024 * 1024;
    let path = validate_media_delivery_path(path, policy)?;
    let path = Path::new(&path);
    let kind = match &*path.extension()?.to_str()?.to_lowercase() {
        "png" => "png",
        "jpg" | "jpeg" => "jpeg",
        "gif" => "gif",
        "webp" => "webp",
        "bmp" => "bmp",
        _ => return None,
    };
    if fs::metadata(path).ok()?.len() > LARGEST {
        return None;
    }
    let data = BASE64_STANDARD.encode(fs::read(path).ok()?);
    Some(format!("![image](data:image/{kind};base64,{data})"))
}

pub(super) fn terminal_sentinel_start(text: &str) -> Option<usize> {
    let trimmed = text.trim_end();
    let end = trimmed.len();
    let mut start = end;
    while trimmed[..start].ends_with(TERMINAL_SENTINEL) {
        start -= TERMINAL_SENTINEL.len();
    }
    (start < end).then_some(start)
}

fn mask_protected_spans(content: &str, policy: &MediaPolicy) -> String {
    let mut spans: Vec<(usize, usize)> = FENCED_CODE_RE
        .find_iter(content)
        .map(|m| (m.start(), m.end()))
        .collect();
    for m in INLINE_CODE_RE.find_iter(content) {
        let start = m.start();
        let lookback_start = floor_char_boundary(content, start.saturating_sub(20));
        if MEDIA_PREFIX_BEFORE_TICK_RE.is_match(&content[lookback_start..start]) {
            continue;
        }
        let inner = m.as_str()[1..m.as_str().len() - 1].trim();
        let tag = inner.get(..6);
        if tag.is_some_and(|tag| tag.eq_ignore_ascii_case("MEDIA:")) {
            let candidate = normalize_media_tag_path(&inner[6..]);
            if !candidate.is_empty() && validate_media_delivery_path(&candidate, policy).is_some() {
                continue;
            }
        }
        spans.push((start, m.end()));
    }
    spans.extend(
        BLOCKQUOTE_RE
            .find_iter(content)
            .map(|m| (m.start(), m.end())),
    );
    blank_spans(content, &spans)
}

fn mask_json_string_media(content: &str) -> String {
    if !content.contains('"') || !content.contains("MEDIA:") {
        return content.to_owned();
    }
    let mut spans = Vec::new();
    for caps in JSON_STRING_VALUE_RE.captures_iter(content).flatten() {
        if let Some(group) = caps.get(1)
            && JSON_MEDIA_INNER_RE.is_match(group.as_str())
        {
            spans.push((group.start(), group.end()));
        }
    }
    blank_spans(content, &spans)
}

fn mask_media_scan_text(text: &str, policy: &MediaPolicy) -> String {
    let mut masked = mask_json_string_media(&mask_protected_spans(text, policy));
    if let Some(start) = terminal_sentinel_start(text) {
        let end = text.trim_end().len();
        masked = blank_spans(&masked, &[(start, end)]);
    }
    masked
}

fn deliverable_tag_spans(text: &str, policy: &MediaPolicy) -> Vec<(usize, usize)> {
    let masked = mask_media_scan_text(text, policy);
    let mut spans = real_media_tag_spans(&masked, policy);
    if !spans.is_empty()
        && let Some(start) = terminal_sentinel_start(text)
    {
        spans.push((start, text.trim_end().len()));
    }
    spans
}

struct MediaMatch {
    start: usize,
    end: usize,
    path: String,
}

fn media_tag_matches(masked: &str, policy: &MediaPolicy) -> Vec<MediaMatch> {
    let mut out = Vec::new();
    for caps in MEDIA_TAG_CLEANUP_RE.captures_iter(masked).flatten() {
        let Some(whole) = caps.get(0) else {
            continue;
        };
        let Some(path_m) = caps.name("path") else {
            continue;
        };
        let raw = path_m.as_str();
        let mut chosen_start = whole.start();
        let mut chosen_end = whole.end();
        let mut chosen_path = raw.to_owned();

        if let Ok(Some(end_m)) = BACKUP_END_RE.find(raw)
            && !existing_regular_file(&normalize_media_tag_path(raw), policy)
        {
            let slice_end = path_m.start() + end_m.end();
            if let Ok(Some(shorter)) =
                MEDIA_TAG_CLEANUP_RE.captures_from_pos(&masked[..slice_end], whole.start())
                && let Some(shorter_whole) = shorter.get(0)
                && shorter_whole.start() == whole.start()
                && let Some(shorter_path) = shorter.name("path")
                && existing_regular_file(&normalize_media_tag_path(shorter_path.as_str()), policy)
            {
                chosen_start = shorter_whole.start();
                chosen_end = shorter_whole.end();
                shorter_path.as_str().clone_into(&mut chosen_path);
            }
        }
        out.push(MediaMatch {
            start: chosen_start,
            end: chosen_end,
            path: chosen_path,
        });
    }
    out
}

fn extensionless_media_matches(
    masked: &str,
    policy: &MediaPolicy,
) -> Vec<((usize, usize), String, usize)> {
    let known: Vec<(usize, usize)> = media_tag_matches(masked, policy)
        .into_iter()
        .filter(|m| {
            !m.path.contains("MEDIA:")
                && existing_regular_file(&normalize_media_tag_path(&m.path), policy)
        })
        .map(|m| (m.start, m.end))
        .collect();

    let mut out = Vec::new();
    for caps in MEDIA_EXTENSIONLESS_TAG_RE.captures_iter(masked).flatten() {
        let Some(whole) = caps.get(0) else {
            continue;
        };
        let Some(path_m) = caps.name("path") else {
            continue;
        };
        let path = normalize_media_tag_path(path_m.as_str());
        if !path.is_empty()
            && path_lacks_deliverable_extension(&path)
            && !known
                .iter()
                .any(|&(s, e)| s <= whole.start() && whole.start() < e)
            && let Some((safe_path, end_offset)) =
                match_extensionless_path(masked, path_m.start(), path_m.end(), policy)
        {
            out.push(((whole.start(), whole.end()), safe_path, end_offset));
        }
    }
    out
}

fn match_extensionless_path(
    scan_text: &str,
    path_start: usize,
    path_end: usize,
    policy: &MediaPolicy,
) -> Option<(String, usize)> {
    let path = normalize_media_tag_path(&scan_text[path_start..path_end]);
    if path.is_empty() {
        return None;
    }
    if let Some(safe) = validate_media_delivery_path(&path, policy) {
        return Some((safe, path_end));
    }
    let rest = &scan_text[path_start..];
    let mut segment = rest.split('\n').next().unwrap_or(rest);
    if let Some(nxt) = segment[1..].find("MEDIA:") {
        segment = &segment[..=nxt];
    }
    let mut pos = path_end - path_start;
    for _ in 0..8 {
        let Some(tok) = EXTENSION_TOKEN_RE.find(&segment[pos..]) else {
            break;
        };
        let tok_end = pos + tok.end();
        let candidate = normalize_media_tag_path(&segment[..tok_end]);
        if let Some(safe) = validate_media_delivery_path(&candidate, policy) {
            return Some((safe, path_start + tok_end));
        }
        pos = tok_end;
    }
    None
}

fn real_media_tag_spans(masked: &str, policy: &MediaPolicy) -> Vec<(usize, usize)> {
    let mut spans: Vec<(usize, usize)> = media_tag_matches(masked, policy)
        .into_iter()
        .map(|m| (m.start, m.end))
        .collect();
    for ((start, _), _, end_offset) in extensionless_media_matches(masked, policy) {
        spans.push((start, end_offset));
    }
    spans
}

fn code_spans(content: &str) -> Vec<(usize, usize)> {
    let mut spans: Vec<(usize, usize)> = FENCED_CODE_RE
        .find_iter(content)
        .map(|m| (m.start(), m.end()))
        .collect();
    spans.extend(
        INLINE_CODE_RE
            .find_iter(content)
            .map(|m| (m.start(), m.end())),
    );
    spans
}

/// Replace every non-newline character inside byte spans with an ASCII space, preserving byte
/// offsets (multi-byte UTF-8 chars are replaced by the same number of ASCII spaces so regex byte
/// indices remain aligned with the original string).
fn blank_spans(text: &str, spans: &[(usize, usize)]) -> String {
    if spans.is_empty() {
        return text.to_owned();
    }
    let mut bytes = text.as_bytes().to_vec();
    for &(start, end) in spans {
        let end = end.min(bytes.len());
        if start < end {
            for b in &mut bytes[start..end] {
                if *b != b'\n' {
                    *b = b' ';
                }
            }
        }
    }
    String::from_utf8(bytes).unwrap_or_else(|_| text.to_owned())
}

fn delete_spans(text: &str, spans: &[(usize, usize)]) -> String {
    if spans.is_empty() {
        return text.to_owned();
    }
    let mut sorted = spans.to_vec();
    sorted.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(sorted.len());
    for (s, e) in sorted {
        if let Some(last) = merged.last_mut()
            && s <= last.1
        {
            last.1 = last.1.max(e);
        } else {
            merged.push((s, e));
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for (s, e) in merged {
        if s > cursor {
            out.push_str(&text[cursor..s]);
        }
        cursor = e.max(cursor);
    }
    if cursor < text.len() {
        out.push_str(&text[cursor..]);
    }
    out
}

fn existing_regular_file(raw: &str, policy: &MediaPolicy) -> bool {
    if raw.contains('\0') {
        return false;
    }
    policy.expand_tilde(raw).is_file()
}

fn expand_tilde_with(raw: &str, home: Option<&Path>) -> PathBuf {
    if raw == "~"
        && let Some(home) = home
    {
        return home.to_path_buf();
    }
    if let Some(rest) = raw.strip_prefix("~/")
        && let Some(home) = home
    {
        return home.join(rest);
    }
    PathBuf::from(raw)
}

fn resolve_non_strict(path: &Path) -> PathBuf {
    if let Ok(canon) = fs::canonicalize(path) {
        return canon;
    }
    // Resolve the deepest existing ancestor so symlinks (e.g. /var -> /private/var) match.
    let mut missing = Vec::new();
    let mut current = path;
    loop {
        if let Ok(canon) = fs::canonicalize(current) {
            let mut result = canon;
            for part in missing.into_iter().rev() {
                result.push(part);
            }
            return lexical_normalize(&result);
        }
        match (current.parent(), current.file_name()) {
            (Some(parent), Some(name)) => {
                missing.push(name.to_os_string());
                current = parent;
            }
            _ => return lexical_normalize(path),
        }
    }
}

fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

fn deny_path_under(resolved: &Path, base: &Path) -> bool {
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        let target = resolved.to_string_lossy().to_lowercase();
        let root = base.to_string_lossy().to_lowercase();
        let trimmed = root.trim_end_matches(std::path::MAIN_SEPARATOR);
        target == root
            || target
                .strip_prefix(trimmed)
                .is_some_and(|rest| rest.starts_with(std::path::MAIN_SEPARATOR))
    } else {
        resolved == base || resolved.starts_with(base)
    }
}

fn floor_char_boundary(text: &str, mut index: usize) -> usize {
    index = index.min(text.len());
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

fn parse_policy_flag(raw: &str, default: bool) -> bool {
    let text = raw
        .trim()
        .trim_matches(['"', '\''])
        .trim()
        .to_ascii_lowercase();
    match text.as_str() {
        "1" | "true" | "yes" | "on" => true,
        "0" | "false" | "no" | "off" | "" => false,
        _ => default,
    }
}

fn config_flag(gateway_cfg: Option<&Yaml>, key: &str, default: bool, fail_safe: bool) -> bool {
    let Some(value) = gateway_cfg.and_then(|cfg| cfg.get(key)) else {
        return default;
    };
    match value {
        Yaml::Null => default,
        Yaml::Bool(b) => *b,
        Yaml::Text(s) => parse_policy_flag(s, fail_safe),
        Yaml::Integer(n) => parse_policy_flag(n, fail_safe),
        Yaml::Float(f) => parse_policy_flag(&f.to_string(), fail_safe),
        _ => fail_safe,
    }
}

fn yaml_string(gateway_cfg: Option<&Yaml>, key: &str) -> Option<String> {
    let value = gateway_cfg?.get(key)?;
    match value {
        Yaml::Null => None,
        other => Some(other.to_text()),
    }
}

fn yaml_allow_dirs(gateway_cfg: Option<&Yaml>) -> Option<String> {
    let value = gateway_cfg?.get("media_delivery_allow_dirs")?;
    let sep = if cfg!(windows) { ";" } else { ":" };
    match value {
        Yaml::List(items) => {
            let parts: Vec<String> = items
                .iter()
                .filter_map(|item| match item {
                    Yaml::Null => None,
                    other => {
                        let s = other.to_text();
                        (!s.is_empty()).then_some(s)
                    }
                })
                .collect();
            Some(parts.join(sep))
        }
        Yaml::Text(s) => Some(s.clone()),
        _ => None,
    }
}

fn parse_recency_seconds(raw: &str) -> f64 {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return DEFAULT_TRUST_RECENT_SECONDS;
    }
    match trimmed.parse::<f64>() {
        Ok(val) if val.is_finite() => val.max(0.0),
        _ => DEFAULT_TRUST_RECENT_SECONDS,
    }
}

fn parse_allow_dirs(raw: &str, user_home: Option<&Path>) -> Vec<PathBuf> {
    let sep = if cfg!(windows) { ';' } else { ':' };
    let mut dirs = Vec::new();
    for chunk in raw.split(sep) {
        for part in chunk.split(',') {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                continue;
            }
            let path = expand_tilde_with(trimmed, user_home);
            if path.is_absolute() {
                dirs.push(path);
            }
        }
    }
    dirs
}
