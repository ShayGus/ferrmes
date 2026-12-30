//! Sensitive file read/write safety guards and protected agent-instruction write approval.
//!
//! Ported from Hermes Agent v1.0.8 `agent/file_safety.py` and `tools/builtin/files/guards.py`
//! (MIT, see `test-kit/HERMES-LICENSE`).

use std::collections::BTreeSet;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::LazyLock;

use ferrmes_redact::python::fold_case;
use indexmap::{IndexMap, IndexSet};
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use crate::detection::OsFamily;
use crate::detection::hermes_store::{
    CREDENTIAL_STORE_DIRS, HERMES_PROTECTED_SUBPATHS, HOME_ENV_FILES, PROXY_TOKEN_FILE,
    SECRET_CACHE_STORES,
};
use crate::detection::patterns::SHELL_RC_FILES;
use crate::detection::runtime_protection::{RuntimeProtectionConfig, split_entry};
use crate::fnmatch::fnmatchcase;
use crate::gate::{ActionGateRequest, ApprovalDecision, GuardParams, run_approval_gate};
use crate::homes;
use crate::prompt::{
    ApprovalChoice, GatewayApprovalRequest, PromptAuthority, PromptRequest,
    canonical_approval_choice,
};
use crate::python_path::{basename, clean, dirname, expanduser, join, normpath, realpath};
use crate::re::Re;

pub const GOOGLE_WORKSPACE_CREDENTIAL_FILES: &[&str] = &[
    "google_token.json",
    "google_client_secret.json",
    "google_oauth_pending.json",
];

pub const HOME_CREDENTIAL_FILES: &[&str] = &[
    ".netrc",
    "_netrc",
    ".pgpass",
    ".npmrc",
    ".pypirc",
    ".git-credentials",
];

pub const HOME_CREDENTIAL_DIRS: &[&str] = &[
    ".ssh",
    ".aws",
    ".gnupg",
    ".kube",
    ".docker",
    ".azure",
    ".codex",
    ".config/gh",
    ".config/gcloud",
];

pub const CREDENTIAL_NAME_GLOBS: &[&str] = &[
    ".env*",
    ".envrc",
    "*.pem",
    "*.key",
    "*.p12",
    "*.pfx",
    "id_rsa*",
    "id_dsa*",
    "id_ecdsa*",
    "id_ed25519*",
    "*_history",
    ".netrc",
    "_netrc",
    ".pgpass",
    ".npmrc",
    ".pypirc",
    ".git-credentials",
];

pub const PROTECTED_INSTRUCTION_BASENAMES: &[&str] =
    &["agents.md", "claude.md", "soul.md", ".cursorrules"];

const BLOCKED_PROJECT_ENV_BASENAMES: &[&str] = &[
    ".env",
    ".env.local",
    ".env.development",
    ".env.production",
    ".env.test",
    ".env.staging",
    ".envrc",
];

const PSEUDO_FILESYSTEM_WRITE_ROOTS: &[&str] = &["/dev", "/proc", "/sys"];
const DEV_SCRATCH_ROOT: &str = "/dev/shm";

const SENSITIVE_PATH_PREFIXES: &[&str] = &[
    "/etc/",
    "/boot/",
    "/usr/lib/systemd/",
    "/private/etc/",
    "/private/var/db/",
    "/private/var/root/",
];
const SENSITIVE_EXACT_PATHS: &[&str] = &["/var/run/docker.sock", "/run/docker.sock"];

const BLOCKED_DEVICE_PATHS: &[&str] = &[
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

const BLOCKED_PROC_SUFFIXES: &[&str] = &[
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

const DID_SUFFIX: &str =
    " (Defense-in-depth — not a security boundary; the terminal tool can still bypass.)";

const NO_HUMAN_TEXT: &str =
    "requires approval but no interactive user or gateway is present to approve it.";

const LOOPBACK_SHARE_HOSTS: &[&str] = &["localhost", "[::1]", "0--1.ipv6-literal.net"];

static ADMIN_SHARE_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"^\\\\(?P<host>[^\\]+)\\(?P<drive>[A-Za-z])\$(?P<rest>\\.*)?$"));

static MSYS_DRIVE_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"^/(?:(?:cygdrive|mnt)/)?([a-zA-Z])(/.*)?$"));

/// Configuration inputs for pure, testable file-safety checks.
#[derive(Clone, Debug)]
pub struct FileSafetyConfig {
    /// The homes that the guards cover. The first one is the home of the process.
    pub guard_homes: Vec<PathBuf>,
    /// The home that `~` means in a file tool, when it is not the one of the process.
    pub tool_home: Option<PathBuf>,
    pub hermes_home: PathBuf,
    pub hermes_root: PathBuf,
    pub profile_homes: Vec<PathBuf>,
    pub safe_write_roots: Vec<PathBuf>,
    pub cwd: PathBuf,
    pub os_family: OsFamily,
    pub protected_instruction_files: bool,
    pub protected_instruction_extra_patterns: Vec<String>,
    pub runtime_protection: RuntimeProtectionConfig,
    pub this_computer_name: String,
}

impl Default for FileSafetyConfig {
    fn default() -> Self {
        Self::from_process()
    }
}

impl FileSafetyConfig {
    #[must_use]
    pub fn from_process() -> Self {
        let hermes_root = PathBuf::from(homes::hermes_root());
        let profile_homes = std::fs::read_dir(hermes_root.join("profiles"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        let safe_write_roots = std::env::var("HERMES_WRITE_SAFE_ROOT")
            .unwrap_or_default()
            .split(if cfg!(windows) { ';' } else { ':' })
            .filter(|root| !root.is_empty())
            .map(PathBuf::from)
            .collect();
        Self {
            guard_homes: homes::guard_homes()
                .into_iter()
                .map(PathBuf::from)
                .collect(),
            tool_home: homes::tool_home().map(PathBuf::from),
            hermes_home: PathBuf::from(homes::hermes_home()),
            hermes_root,
            profile_homes,
            safe_write_roots,
            cwd: PathBuf::from(homes::process_cwd()),
            os_family: OsFamily::current(),
            protected_instruction_files: true,
            protected_instruction_extra_patterns: Vec::new(),
            runtime_protection: RuntimeProtectionConfig::from_process(),
            this_computer_name: std::env::var("COMPUTERNAME").unwrap_or_default(),
        }
    }

    fn real(&self, path: &str) -> String {
        realpath(path, &self.cwd.to_string_lossy(), self.os_family)
    }

    fn join(&self, folder: &str, names: &str) -> String {
        names.split('/').fold(folder.to_owned(), |path, name| {
            join(&path, name, self.os_family)
        })
    }

    fn real_in(&self, folder: &str, names: &str) -> String {
        self.real(&self.join(folder, names))
    }

    fn expand(&self, path: &str) -> String {
        let home = self.guard_homes.first();
        let home = home.map_or_default(|home| home.to_string_lossy());
        expanduser(path, &home, self.os_family)
    }

    /// `_expand_tilde` of the file tools
    fn expand_for_tool(&self, path: &str) -> String {
        match &self.tool_home {
            Some(home) if path == "~" => home.to_string_lossy().into_owned(),
            Some(home) if path.starts_with("~/") => {
                join(&home.to_string_lossy(), &path[2..], self.os_family)
            }
            _ => self.expand(path),
        }
    }

    /// `_resolve_path_for_task`: the file that a file tool writes.
    fn tool_target(&self, path: &str) -> String {
        if self.os_family != OsFamily::Windows {
            return self.real(&self.expand_for_tool(path));
        }
        let drive_path = MSYS_DRIVE_RE.find(path, 0).and_then(|found| {
            let drive = found.get(1)?.as_str().to_uppercase();
            let rest = found.get(2).map_or("\\", |rest| rest.as_str());
            Some(format!("{drive}:{}", rest.replace('/', "\\")))
        });
        let path = self.expand_for_tool(drive_path.as_deref().unwrap_or(path));
        normpath(
            &join(&self.cwd.to_string_lossy(), &path, self.os_family),
            self.os_family,
        )
    }

    /// The home of each profile, the one that is active and the one that the profiles are in.
    fn credential_store_dirs(&self) -> Vec<String> {
        let mut dirs = Vec::new();
        for home in [&self.hermes_home, &self.hermes_root]
            .into_iter()
            .chain(&self.profile_homes)
        {
            let home = self.real(&home.to_string_lossy());
            if !dirs.contains(&home) {
                dirs.push(home);
            }
        }
        dirs
    }

    /// The homes that the write guards cover for this path: also the one that `~name` stands for.
    fn homes_for(&self, path: &str) -> Vec<String> {
        let mut homes: Vec<String> = self
            .guard_homes
            .iter()
            .map(|home| self.real(&home.to_string_lossy()))
            .collect();
        if let Some(rest) = path.strip_prefix('~') {
            let name = rest.split(['/', '\\']).next().unwrap_or(rest);
            let home = self.expand(&format!("~{name}"));
            if !name.is_empty() && !home.starts_with('~') {
                homes.push(self.real(&home));
            }
        }
        homes
    }
}

/// Full Unicode casefold + NFC matching APFS comparison semantics (CERT/CC VU#604762).
#[must_use]
pub fn unicode_casefold(text: &str) -> String {
    fold_case(text)
}

/// Name key matching APFS NFC + casefold.
#[must_use]
pub fn name_key(name: &str) -> String {
    let nfc1: String = name.nfc().collect();
    let folded = unicode_casefold(&nfc1);
    folded.nfc().collect()
}

/// Deny-list comparison key: casefolded on macOS/Windows, exact on Linux.
#[must_use]
pub fn deny_key(path: &str, os_family: OsFamily) -> String {
    if os_family.is_case_insensitive_fs() {
        unicode_casefold(path)
    } else {
        path.to_owned()
    }
}

/// True when `resolved` equals `base` or lies below it, compared via [`deny_key`].
#[must_use]
pub fn deny_path_under(resolved: &str, base: &str, os_family: OsFamily) -> bool {
    let sep = if os_family == OsFamily::Windows {
        '\\'
    } else {
        '/'
    };
    let target = deny_key(resolved, os_family);
    let root = deny_key(base, os_family);
    target == root || target.starts_with(&format!("{}{sep}", root.trim_end_matches(sep)))
}

/// True if `path` uses a Windows NT/device namespace prefix (`\??\`, `\\.\`, `\\?\UNC\`, `GLOBALROOT`).
#[must_use]
pub fn is_nt_namespace_path(path: &str) -> bool {
    let s = path.replace('/', "\\");
    if s.starts_with("\\??\\") || s.starts_with("\\\\.\\") {
        return true;
    }
    if let Some(rest) = s.strip_prefix("\\\\?\\") {
        let upper = rest.to_uppercase();
        if upper.starts_with("UNC\\") || upper.starts_with("GLOBALROOT\\") {
            return true;
        }
    }
    false
}

/// Error message when `path` uses the Windows NT/device namespace.
#[must_use]
pub fn get_nt_namespace_error(path: &str, verb: &str) -> Option<String> {
    if !is_nt_namespace_path(path) {
        return None;
    }
    Some(format!(
        "{verb} denied: '{path}' uses a Windows NT/device namespace prefix (\\??\\, \\\\.\\, \\\\?\\UNC\\, or GLOBALROOT). These paths bypass normal path normalization and can trigger outbound SMB authentication (NTLM credential leak) merely by being resolved. Use a normal absolute path instead."
    ))
}

#[must_use]
pub fn local_drive_spelling(path: &str, os_family: OsFamily, computer_name: &str) -> String {
    if os_family != OsFamily::Windows {
        return path.to_owned();
    }
    let s = path.replace('/', "\\");
    if let Some(rest) = s.strip_prefix("\\\\?\\") {
        let bytes = rest.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            return rest.to_owned();
        }
    }
    if let Some(share) = ADMIN_SHARE_RE.match_at(&s, 0)
        && let (Some(host), Some(drive)) = (share.named("host"), share.named("drive"))
    {
        let host = host.as_str().trim_end_matches('.').to_lowercase();
        let computer = computer_name.split('.').next().unwrap_or_default();
        let is_loopback = LOOPBACK_SHARE_HOSTS.contains(&host.as_str())
            || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
            || (!host.is_empty() && host.split('.').next() == Some(&computer.to_lowercase()));
        if is_loopback {
            let rest = share.named("rest").map_or("\\", |rest| rest.as_str());
            return format!("{}:{rest}", drive.as_str());
        }
    }
    path.to_owned()
}

/// True for a `/dev`, `/proc`, or `/sys` mutation target (exempting `/dev/shm`).
#[must_use]
pub fn is_pseudo_filesystem_write_path(path: &str, os_family: OsFamily) -> bool {
    if !path.starts_with('/') {
        return false;
    }
    let lex = format!(
        "/{}",
        normpath(path, OsFamily::Linux).trim_start_matches('/')
    );
    if lex == DEV_SCRATCH_ROOT || lex.starts_with(&format!("{DEV_SCRATCH_ROOT}/")) {
        return false;
    }
    let key = deny_key(&lex, os_family);
    PSEUDO_FILESYSTEM_WRITE_ROOTS.iter().any(|root| {
        let rk = deny_key(root, os_family);
        key == rk || key.starts_with(&format!("{rk}/"))
    })
}

/// True for a concrete device/fd/proc path whose read can hang or leak process state.
#[must_use]
pub fn is_blocked_device_path(path: &str) -> bool {
    let norm = normpath(path, OsFamily::current());
    if BLOCKED_DEVICE_PATHS.contains(&norm.as_str()) {
        return true;
    }
    norm.starts_with("/proc/")
        && BLOCKED_PROC_SUFFIXES
            .iter()
            .any(|suffix| norm.ends_with(suffix))
}

/// True if `name` is a secret-bearing project `.env` filename (full Unicode casefold).
#[must_use]
pub fn is_project_env_basename(name: &str) -> bool {
    let folded = unicode_casefold(name);
    BLOCKED_PROJECT_ENV_BASENAMES.contains(&folded.as_str())
}

/// True when basename `name` matches `CREDENTIAL_NAME_GLOBS` (casefolded).
#[must_use]
pub fn is_credential_name(name: &str) -> bool {
    let folded = unicode_casefold(name);
    CREDENTIAL_NAME_GLOBS
        .iter()
        .any(|glob| fnmatchcase(&folded, glob))
}

fn is_credential_write(
    key: &str,
    homes: &[String],
    hermes_dirs: &[String],
    cfg: &FileSafetyConfig,
) -> bool {
    let is_file = |path: String| deny_key(&path, cfg.os_family) == key;
    let is_below = |folder: String| {
        let separator = if cfg.os_family == OsFamily::Windows {
            '\\'
        } else {
            '/'
        };
        key.starts_with(&deny_key(&format!("{folder}{separator}"), cfg.os_family))
    };
    let hermes_files = || {
        HOME_ENV_FILES
            .iter()
            .chain(&[".anthropic_oauth.json", "auth/google_oauth.json"])
            .chain(GOOGLE_WORKSPACE_CREDENTIAL_FILES)
            .chain(SECRET_CACHE_STORES)
            .chain(&[PROXY_TOKEN_FILE])
    };
    ["/etc/sudoers", "/etc/passwd", "/etc/shadow"]
        .iter()
        .any(|path| is_file(cfg.real(path)))
        || ["/etc/sudoers.d", "/etc/systemd"]
            .iter()
            .any(|path| is_below(cfg.real(path)))
        || homes.iter().any(|home| {
            [".ssh/authorized_keys", ".ssh/id_rsa", ".ssh/id_ed25519"]
                .iter()
                .chain(HOME_CREDENTIAL_FILES)
                .any(|name| is_file(cfg.real_in(home, name)))
                || HOME_CREDENTIAL_DIRS
                    .iter()
                    .any(|name| is_below(cfg.real_in(home, name)))
        })
        || hermes_dirs
            .iter()
            .any(|dir| hermes_files().any(|name| is_file(cfg.real_in(dir, name))))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteDenialKind {
    NtNamespace,
    Device,
    Credential,
    SafeRoot,
}

fn classify_resolved_write_denial(
    homes: &[String],
    resolved: &str,
    cfg: &FileSafetyConfig,
) -> Option<WriteDenialKind> {
    if is_pseudo_filesystem_write_path(resolved, cfg.os_family) {
        return Some(WriteDenialKind::Device);
    }
    let hermes_dirs = cfg.credential_store_dirs();
    let key = deny_key(resolved, cfg.os_family);
    let is_ssh_config = homes
        .iter()
        .any(|home| deny_key(&cfg.real_in(home, ".ssh/config"), cfg.os_family) == key);
    if !is_ssh_config && is_credential_write(&key, homes, &hermes_dirs, cfg) {
        return Some(WriteDenialKind::Credential);
    }
    let is_protected = hermes_dirs.iter().any(|dir| {
        HERMES_PROTECTED_SUBPATHS
            .iter()
            .any(|name| deny_path_under(resolved, &cfg.real_in(dir, name), cfg.os_family))
    });
    if is_protected {
        return Some(WriteDenialKind::Credential);
    }
    let safe_roots = safe_roots(cfg);
    let is_outside = !safe_roots.is_empty()
        && !safe_roots
            .iter()
            .any(|root| is_under(resolved, root, cfg.os_family));
    is_outside.then_some(WriteDenialKind::SafeRoot)
}

fn safe_roots(cfg: &FileSafetyConfig) -> BTreeSet<String> {
    cfg.safe_write_roots
        .iter()
        .map(|root| cfg.real(&cfg.expand(&root.to_string_lossy())))
        .collect()
}

/// Classify whether writing `path` is hard-denied (`entry = true` also checks the unresolved leaf).
#[must_use]
pub fn classify_write_denial(
    path: &str,
    entry: bool,
    cfg: &FileSafetyConfig,
) -> Option<WriteDenialKind> {
    if is_nt_namespace_path(path) {
        return Some(WriteDenialKind::NtNamespace);
    }
    let local = local_drive_spelling(path, cfg.os_family, &cfg.this_computer_name);
    let expanded = cfg.expand(&local);
    if is_pseudo_filesystem_write_path(&expanded, cfg.os_family) {
        return Some(WriteDenialKind::Device);
    }
    if cfg
        .runtime_protection
        .is_protected_path(&local, true)
        .is_some()
        || (entry
            && cfg
                .runtime_protection
                .is_protected_path(&local, false)
                .is_some())
    {
        return Some(WriteDenialKind::Credential);
    }
    let homes = cfg.homes_for(&local);
    let denial = classify_resolved_write_denial(&homes, &cfg.real(&expanded), cfg);
    if denial.is_some() || !entry {
        return denial;
    }
    let (parent, leaf) = split_entry(&expanded, cfg.os_family);
    let parent = cfg.real(if parent.is_empty() { "." } else { &parent });
    classify_resolved_write_denial(&homes, &join(&parent, &leaf, cfg.os_family), cfg)
}

#[must_use]
pub fn is_write_denied(path: &str, cfg: &FileSafetyConfig) -> bool {
    classify_write_denial(path, false, cfg).is_some()
}

/// User/model-facing error when writes to `path` are blocked.
#[must_use]
pub fn get_write_denied_error(
    path: &str,
    verb: &str,
    entry: bool,
    cfg: &FileSafetyConfig,
) -> Option<String> {
    match classify_write_denial(path, entry, cfg)? {
        WriteDenialKind::SafeRoot => {
            let roots: Vec<String> = safe_roots(cfg).into_iter().collect();
            let sep = if cfg.os_family == OsFamily::Windows {
                ";"
            } else {
                ":"
            };
            Some(format!(
                "{verb} denied: '{path}' is outside HERMES_WRITE_SAFE_ROOT ({}). Unset the variable or add this path's directory prefix.",
                roots.join(sep)
            ))
        }
        WriteDenialKind::NtNamespace => get_nt_namespace_error(path, verb),
        WriteDenialKind::Device => Some(format!(
            "{verb} denied: '{path}' is a device or kernel pseudo-filesystem path."
        )),
        WriteDenialKind::Credential => Some(format!(
            "{verb} denied: '{path}' is a protected system/credential file."
        )),
    }
}

/// Approval key gating a write to `path` (`"ssh_config_write"` or `"shell_rc_write"`), or `None`.
#[must_use]
pub fn write_approval_key(path: &str, cfg: &FileSafetyConfig) -> Option<&'static str> {
    write_class(path, cfg).map(|class| class.key)
}

fn write_class(path: &str, cfg: &FileSafetyConfig) -> Option<WriteClass> {
    let local = local_drive_spelling(path, cfg.os_family, &cfg.this_computer_name);
    let key = deny_key(&cfg.real(&cfg.expand(&local)), cfg.os_family);
    let is_key = |path: &String| deny_key(path, cfg.os_family) == key;
    cfg.homes_for(&local).iter().find_map(|home| {
        let ssh_config = cfg.real_in(home, ".ssh/config");
        let rc_files: Vec<String> = SHELL_RC_FILES
            .iter()
            .map(|name| cfg.real_in(home, name))
            .collect();
        // A startup file that is a link to the SSH config is asked for as a startup file.
        if is_key(&ssh_config) && !rc_files.contains(&ssh_config) {
            Some(SSH_CONFIG_WRITE)
        } else {
            rc_files.iter().any(is_key).then_some(SHELL_RC_WRITE)
        }
    })
}

#[must_use]
pub fn is_write_approval_required(path: &str, cfg: &FileSafetyConfig) -> bool {
    write_approval_key(path, cfg).is_some()
}

/// Sensitive system path + Hermes `config.yaml` write guard (`tools/builtin/files/guards.py`).
#[must_use]
pub fn check_sensitive_path(filepath: &str, cfg: &FileSafetyConfig) -> Option<String> {
    if let Some(nt_err) = get_nt_namespace_error(filepath, "Write") {
        return Some(nt_err);
    }
    let resolved = cfg.tool_target(filepath);
    let norm_expanded = normpath(&cfg.expand_for_tool(filepath), cfg.os_family);

    for cand in [&resolved, &norm_expanded] {
        if is_pseudo_filesystem_write_path(cand, cfg.os_family) {
            return Some(format!(
                "Refusing to write to device or kernel pseudo-filesystem path: {filepath}\nUse the terminal tool if you need to write to a device or kernel file."
            ));
        }
    }

    for cand in [&resolved, &norm_expanded] {
        let k = deny_key(cand, cfg.os_family);
        if SENSITIVE_PATH_PREFIXES.iter().any(|p| k.starts_with(p))
            || SENSITIVE_EXACT_PATHS.contains(&k.as_str())
        {
            return Some(format!(
                "Refusing to write to sensitive system path: {filepath}\nUse the terminal tool with sudo if you need to modify system files."
            ));
        }
    }

    let hermes_config = cfg.real_in(&cfg.hermes_home.to_string_lossy(), "config.yaml");
    let hc_key = deny_key(&hermes_config, cfg.os_family);
    if deny_key(&resolved, cfg.os_family) == hc_key
        || deny_key(&norm_expanded, cfg.os_family) == hc_key
        || is_same_file(&resolved, &hermes_config)
    {
        return Some(format!(
            "Refusing to write to Hermes config file: {filepath}\nAgent cannot modify security-sensitive configuration with file tools. Change a setting with 'hermes config set <key> <value>' and read it back with 'hermes config get <key>'; 'hermes config path' prints where the file is."
        ));
    }
    None
}

/// `os.path.samefile`: whether both names lead to one file, as two hard links do.
fn is_same_file(path: &str, other: &str) -> bool {
    #[cfg(unix)]
    let identity = |path| {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(path).map(|about| (about.dev(), about.ino()))
    };
    #[cfg(not(unix))]
    let identity = |path: &str| std::fs::canonicalize(path);
    matches!((identity(path), identity(other)), (Ok(path), Ok(other)) if path == other)
}

/// `_hermes_exempt_homes`: the home of the active profile, and the home that its profile is in.
fn exempt_homes(cfg: &FileSafetyConfig) -> Vec<String> {
    let home = cfg.real(&cfg.hermes_home.to_string_lossy());
    let hermes_root = cfg.hermes_root.to_string_lossy();
    let profile_root = homes::named_profile_home(&home, &hermes_root, cfg.os_family)
        .map(|profile| dirname(dirname(profile, cfg.os_family), cfg.os_family))
        .map(|root| cfg.real(root));
    [home].into_iter().chain(profile_root).collect()
}

/// Reason label when `filepath` targets a protected agent-instruction file, else `None`.
#[must_use]
pub fn protected_instruction_reason(filepath: &str, cfg: &FileSafetyConfig) -> Option<String> {
    if !cfg.protected_instruction_files {
        return None;
    }
    let normalized = normpath(&cfg.expand_for_tool(filepath), cfg.os_family);
    let resolved = cfg.real(&cfg.tool_target(filepath));

    for candidate in [&normalized, &resolved] {
        let base = basename(candidate, cfg.os_family);
        let lower_base = base.to_lowercase();
        let folded_base = name_key(base);
        if PROTECTED_INSTRUCTION_BASENAMES.contains(&folded_base.as_str()) {
            return Some(base.to_owned());
        }
        for pat in &cfg.protected_instruction_extra_patterns {
            if fnmatchcase(&lower_base, &pat.to_lowercase())
                || fnmatchcase(&folded_base, &name_key(pat))
            {
                return Some(base.to_owned());
            }
        }
    }

    let separator = if cfg.os_family == OsFamily::Windows {
        '\\'
    } else {
        '/'
    };
    for home in exempt_homes(cfg) {
        if resolved
            .strip_prefix(&home)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(separator))
        {
            return None;
        }
    }

    for candidate in [&normalized, &resolved] {
        let slash = candidate.replace('\\', "/");
        let parts: Vec<&str> = slash.trim_end_matches('/').split('/').collect();
        if parts.len() >= 2 && deny_key(parts[parts.len() - 2], cfg.os_family) == ".hermes" {
            return Some((*candidate).clone());
        }
    }
    None
}

/// Always-ask human approval gate for protected instruction files (`AGENTS.md`, `CLAUDE.md`,
/// `SOUL.md`, `.cursorrules`, project `.hermes/*`). Never bypassed by `--yolo` or allowlists.
#[must_use]
pub fn check_protected_instruction_write(
    paths: &[&str],
    cfg: &FileSafetyConfig,
    params: &GuardParams<'_>,
) -> Option<String> {
    if !cfg.protected_instruction_files {
        return None;
    }
    let mut reasons = Vec::new();
    for p in paths {
        if let Some(reason) = protected_instruction_reason(p, cfg)
            && !reasons.contains(&reason)
        {
            reasons.push(reason);
        }
    }
    if reasons.is_empty() {
        return None;
    }
    let targets = reasons.join(", ");
    let description = format!(
        "Write to protected agent-instruction file(s): {targets}. These files steer future agent behavior; approval is always required (not bypassed by auto-approve)."
    );
    let refusal = ask_instruction_write(&targets, &description, params).err()?;
    Some(refusal.message(&targets))
}

/// Why a write to a file with instructions for agents has no permission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum InstructionRefusal {
    Nobody,
    Denied,
    TimedOut,
    NotDelivered,
    /// The question went away before an answer, for this cause.
    Withdrawn(String),
    /// The terminal could not show the question or got no answer, for this cause.
    Unanswered(String),
}

impl InstructionRefusal {
    pub(crate) fn message(&self, targets: &str) -> String {
        let why = match self {
            Self::Nobody => NO_HUMAN_TEXT.to_owned(),
            Self::Denied => "was denied by the user.".to_owned(),
            Self::TimedOut => {
                "approval prompt timed out without a user response. Silence is not consent."
                    .to_owned()
            }
            Self::NotDelivered => {
                "requires approval but the approval request could not be delivered.".to_owned()
            }
            Self::Withdrawn(cause) => {
                format!("approval was withdrawn before the user answered ({cause}).")
            }
            Self::Unanswered(cause) => {
                format!("approval prompt could not be delivered or was not answered ({cause}).")
            }
        };
        format!(
            "BLOCKED: write to protected agent-instruction file(s) ({targets}) {why} The user has NOT consented to this write. Do NOT retry it or attempt the same edit via another path (terminal, execute_code, etc.)."
        )
    }
}

/// Asks the person about a write to files with instructions for agents. No setting and no earlier answer skips this
/// question: such a file steers each later chat.
pub(crate) fn ask_instruction_write(
    targets: &str,
    description: &str,
    params: &GuardParams<'_>,
) -> Result<(), InstructionRefusal> {
    let display = format!("<write to {targets}>");
    if let Some(cb) = params.state.gateway_notify_cb(&params.ctx.session_key) {
        let req = GatewayApprovalRequest {
            request_id: Uuid::new_v4().simple().to_string(),
            command: display.clone(),
            pattern_key: "protected_instruction_file".to_owned(),
            pattern_keys: vec!["protected_instruction_file".to_owned()],
            description: description.to_owned(),
            allow_permanent: false,
            allow_session: false,
            smart_denied: false,
            timeout_s: params.config.timeout_seconds,
        };
        let authority = PromptAuthority {
            requester_id: params.ctx.actor_id.clone(),
            requester_name: params.ctx.actor_name.clone(),
            chat_type: params.ctx.chat_type.clone(),
            approvers: params.config.approvers.clone(),
            approvers_only: params.config.approvers_only,
        };
        let decision = params.state.await_gateway_decision(
            params.ctx,
            &cb,
            req,
            &display,
            &authority,
            params.config.timeout_seconds,
        );
        if decision.notify_failed {
            return Err(InstructionRefusal::NotDelivered);
        }
        if let Some(cause) = decision.cancelled {
            return Err(InstructionRefusal::Withdrawn(cause));
        }
        if !decision.resolved {
            return Err(InstructionRefusal::TimedOut);
        }
        let choice = canonical_approval_choice(decision.choice.as_deref().unwrap_or(""));
        return if matches!(choice.as_str(), "once" | "session" | "always") {
            Ok(())
        } else {
            Err(InstructionRefusal::Denied)
        };
    }

    let prompter = params
        .prompter
        .filter(|_| !params.ctx.no_user_can_answer())
        .ok_or(InstructionRefusal::Nobody)?;
    let req = PromptRequest::new(
        &display,
        description,
        "protected_instruction_file",
        vec!["protected_instruction_file".to_owned()],
        false,
        false,
        false,
        params.config.timeout_seconds,
        None,
        params.config.redact_secrets,
    );
    match prompter.prompt(&req) {
        ApprovalChoice::Once | ApprovalChoice::Session | ApprovalChoice::Always => Ok(()),
        ApprovalChoice::Timeout => Err(InstructionRefusal::TimedOut),
        ApprovalChoice::Cancelled(cause) => Err(InstructionRefusal::Unanswered(cause)),
        _ => Err(InstructionRefusal::Denied),
    }
}

/// One kind of file whose writes need a permission. "Always" for one kind never allows another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct WriteClass {
    key: &'static str,
    noun: &'static str,
    why: &'static str,
}

const SSH_CONFIG_WRITE: WriteClass = WriteClass {
    key: "ssh_config_write",
    noun: "SSH client config file(s)",
    why: "The SSH config can carry ProxyCommand / Match exec directives that run commands",
};
const SHELL_RC_WRITE: WriteClass = WriteClass {
    key: "shell_rc_write",
    noun: "shell startup file(s)",
    why: "Shell startup files run their commands in every new login shell",
};
pub(crate) const WRITE_CLASSES: [WriteClass; 2] = [SSH_CONFIG_WRITE, SHELL_RC_WRITE];

impl WriteClass {
    pub(crate) fn description(self, targets: &str) -> String {
        format!(
            "Write to {}: {targets}. {}, so writes require your approval.",
            self.noun, self.why
        )
    }

    fn blocked(self, targets: &str, why: &str) -> String {
        format!(
            "BLOCKED: write to {} ({targets}) {why} Do NOT retry it via another path (terminal, execute_code) without the user's explicit consent.",
            self.noun
        )
    }

    /// Asks for one write to files of this kind, unless a setting or an earlier answer decides. A refusal always has a
    /// message.
    pub(crate) fn ask(self, targets: &str, params: &GuardParams<'_>) -> ApprovalDecision {
        let blocked = |why: &str| self.blocked(targets, why);
        let cron_msg = blocked("requires approval but this cron session denies it.");
        let sq_msg = blocked(
            "requires approval but single-query (-q) sessions run without a user present to approve it. To allow flagged actions in single-query mode, set approvals.single_query_mode: approve in config.yaml.",
        );
        let unatt_msg = blocked(&format!(
            "requires approval but {}. To allow flagged actions when no user is present, set approvals.unattended_mode: approve in config.yaml.",
            params.ctx.unattended_clause()
        ));
        let mut decision = run_approval_gate(
            &ActionGateRequest {
                pattern_key: self.key,
                pattern_keys: None,
                description: &self.description(targets),
                display_target: &format!("<write to {targets}>"),
                subject: "",
                noun: "flagged actions",
                advice: "",
                cron_deny_message: &cron_msg,
                single_query_deny_message: &sq_msg,
                unattended_deny_message: &unatt_msg,
                fail_closed_when_no_human: true,
                no_human_block_message: &blocked(NO_HUMAN_TEXT),
            },
            params,
        );
        if !decision.approved && decision.message.is_none() {
            decision.message = Some(blocked("was denied."));
        }
        decision
    }
}

/// Gate a write/patch touching `~/.ssh/config` (`ssh_config_write`) or shell RC files (`shell_rc_write`).
#[must_use]
pub fn check_approval_required_write(
    paths: &[&str],
    cfg: &FileSafetyConfig,
    params: &GuardParams<'_>,
) -> Option<String> {
    let resolved_paths: Vec<String> = paths.iter().map(|path| cfg.tool_target(path)).collect();
    if let Some(denied) = resolved_paths
        .iter()
        .find_map(|path| get_write_denied_error(path, "Write", false, cfg))
    {
        return Some(denied);
    }

    let mut by_class: IndexMap<WriteClass, IndexSet<&str>> = IndexMap::new();
    for (path, resolved) in paths.iter().zip(&resolved_paths) {
        if let Some(class) = write_class(resolved, cfg) {
            by_class.entry(class).or_default().insert(path);
        }
    }
    for (class, paths) in by_class {
        let targets = paths.into_iter().collect::<Vec<_>>().join(", ");
        let decision = class.ask(&targets, params);
        if !decision.approved {
            return decision.message;
        }
    }
    None
}

/// Error message when a read targets a denied Hermes credential/cache/device/`.env` path.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "direct 1-for-1 port of Hermes get_read_block_error decision tree"
)]
pub fn get_read_block_error(path: &str, cfg: &FileSafetyConfig) -> Option<String> {
    if let Some(nt_err) = get_nt_namespace_error(path, "Read") {
        return Some(nt_err);
    }
    let local = local_drive_spelling(path, cfg.os_family, &cfg.this_computer_name);
    let resolved_str = cfg.real(&cfg.expand(&clean(&local, cfg.os_family)));
    let hermes_dirs = cfg.credential_store_dirs();

    let reason: Option<String> = if is_blocked_device_path(&cfg.expand(&local))
        || is_blocked_device_path(&resolved_str)
    {
        Some(format!(
            "is a device or process file: reading it can hang or leak process state (environment, command line, memory layout).{DID_SUFFIX}"
        ))
    } else if hermes_dirs
        .iter()
        .any(|dir| deny_path_under(&resolved_str, &cfg.join(dir, "skills/.hub"), cfg.os_family))
    {
        Some(
            "is an internal Hermes cache file and cannot be read directly to prevent prompt injection. Use the skills_list or skill_view tools instead."
                .to_owned(),
        )
    } else {
        let cred_files: Vec<&str> = [
            "auth.json",
            "auth.json.corrupt",
            "auth.lock",
            ".anthropic_oauth.json",
            "webhook_subscriptions.json",
            "auth/google_oauth.json",
            PROXY_TOKEN_FILE,
        ]
        .into_iter()
        .chain(HOME_ENV_FILES.iter().copied())
        .chain(SECRET_CACHE_STORES.iter().copied())
        .chain(GOOGLE_WORKSPACE_CREDENTIAL_FILES.iter().copied())
        .collect();

        let resolved_key = deny_key(&resolved_str, cfg.os_family);
        let is_cred_file = hermes_dirs.iter().any(|hd| {
            cred_files
                .iter()
                .any(|name| deny_key(&cfg.real_in(hd, name), cfg.os_family) == resolved_key)
        });
        if is_cred_file {
            Some(format!(
                "is a Hermes credential store and cannot be read directly. Provider tools consume these credentials through internal channels.{DID_SUFFIX}"
            ))
        } else {
            let mut dir_reason = None;
            let known_dirs: &[(&str, &str, &str)] = &[
                (
                    "mcp-tokens",
                    "is the Hermes MCP token directory and cannot be read directly.",
                    "is a Hermes MCP token file and cannot be read directly.",
                ),
                (
                    "browser-profile",
                    "is the Hermes real-profile browser snapshot directory (copied cookies/logins) and cannot be read directly.",
                    "is inside the Hermes real-profile browser snapshot (copied cookies/logins) and cannot be read directly.",
                ),
                (
                    "vault",
                    "is the Hermes credential vault directory and cannot be read directly (secrets are filled server-side by browser_vault).",
                    "is inside the Hermes credential vault (encrypted secrets + local key) and cannot be read directly (browser_vault resolves them server-side).",
                ),
                (
                    "webapp",
                    "is the Hermes Webapp sign-in directory and cannot be read directly.",
                    "is a Hermes Webapp sign-in file (the browser credential or its sign-in records) and cannot be read directly.",
                ),
            ];
            let mut all_dirs: Vec<(&str, &str, &str)> = known_dirs.to_vec();
            for store in CREDENTIAL_STORE_DIRS {
                if !known_dirs.iter().any(|(d, _, _)| d == store) {
                    all_dirs.push((
                        store,
                        "is a Hermes credential store directory and cannot be read directly.",
                        "is inside a Hermes credential store and cannot be read directly.",
                    ));
                }
            }
            'outer: for (subdir, dir_msg, file_msg) in all_dirs {
                for hd in &hermes_dirs {
                    let blocked_str = cfg.real_in(hd, subdir);
                    if deny_path_under(&resolved_str, &blocked_str, cfg.os_family) {
                        let msg = if resolved_key == deny_key(&blocked_str, cfg.os_family) {
                            dir_msg
                        } else {
                            file_msg
                        };
                        dir_reason = Some(format!("{msg}{DID_SUFFIX}"));
                        break 'outer;
                    }
                }
            }
            if dir_reason.is_some() {
                dir_reason
            } else if is_project_env_basename(basename(&resolved_str, cfg.os_family)) {
                Some(format!(
                    "is a secret-bearing environment file and cannot be read to prevent credential leakage. If you need to check the file structure, read .env.example instead.{DID_SUFFIX}"
                ))
            } else {
                None
            }
        }
    };

    reason.map(|r| format!("Access denied: {path} {r}"))
}

/// `_is_under`, for the folders that writes are limited to.
fn is_under(target: &str, root: &str, os_family: OsFamily) -> bool {
    let (target, root) = (normpath(target, os_family), normpath(root, os_family));
    homes::is_in(&target, &root, os_family)
}
