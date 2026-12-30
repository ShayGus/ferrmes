//! Dangerous-command detection: normalization, tokenizing, and pattern tables.
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/patterns.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, OnceLock};

use ferrmes_redact::pattern::{Flags, Found};
use ferrmes_redact::python::is_space;
use indexmap::IndexSet;
use unicode_normalization::UnicodeNormalization;

use crate::detection::DetectionEnv;
use crate::detection::ansi_c::{expand_ansi_c_quotes, is_shell_comment_start};
use crate::detection::applescript::{
    OSASCRIPT_OPAQUE_DESCRIPTION, OSASCRIPT_RISKY_DESCRIPTION, classify_osascript,
};
use crate::detection::config_set::HERMES_CONFIG_SET_APPROVAL_POLICY;
use crate::detection::fetch_exec::{DownloadThenRunMatcher, heredoc_scan_sources};
use crate::detection::git_options::{GIT, GIT_PUSH, GIT_PUSH_ARGS, join_escaped_word_chars};
use crate::detection::grep_spans::grep_safe_detection_variant;
use crate::detection::hermes_store::{
    HERMES_HOME_BARE, HERMES_STORE_FILE, HERMES_STORE_PATH, HERMES_STORE_ROOT,
};
use crate::detection::home_fold::strip_ansi;
use crate::detection::lifecycle::contains_gateway_lifecycle_command;
use crate::detection::parser_budget::{
    BudgetResult, Halt, MAX_NESTED_WALKS, ScanOptions, StepKind, Visit, charge, first,
    memo_deobfuscate, record_scan, recorded_scan, scan_backtick_end, scan_dollar_paren_end,
    scan_shell, substitution_depth, with_parser_budget,
};
use crate::detection::pipe_launchers::{PIPE_PATH_PREFIX_RE, PIPE_WRAPPERS_RE};
use crate::detection::quoted_args::unquoted_word_variant;
use crate::detection::quoted_newlines::mask_quoted_newlines;
use crate::detection::remote_power::matches_ssh_remote_power;
use crate::detection::variation_selectors::{EMOJI_RANGE, has_hidden_variation_selector};
use crate::detection::windows_hardline::{
    PS_INCLUDE_NARROWS, whatif_preview_is_real, windows_hardline_patterns,
    windows_whatif_strict_patterns,
};
use crate::detection::wmic::matches_wmic_shadow_delete;
use crate::detection::wrappers::{
    hardline_detection_variants, is_query_option, literal_heredoc_bodies,
};
use crate::fnmatch::{fnmatchcase, shlex_split, shlex_split_posix};
use crate::python_path::{basename, dirname, join, realpath};
use crate::re::Re;

pub const SHELL_RC_FILES: &[&str] = &[
    ".bashrc",
    ".zshrc",
    ".profile",
    ".bash_profile",
    ".zprofile",
];

pub const SHELL_NAMES: &[&str] = &["bash", "sh", "zsh", "ksh", "dash"];
pub(crate) const SHELL_NAMES_RE: &str = "bash|sh|zsh|ksh|dash";

const SHELL_CARRIER_NAMES: &[&str] = &["eval", "sh", "bash", "zsh", "ksh", "dash", "source", "."];
const PIPE_SHELL_NAMES_RE: &str = "bash|sh|zsh|ksh|dash|fish|csh|tcsh|ash";

pub const INVISIBLE_UNICODE_DESCRIPTION: &str =
    "invisible or bidirectional Unicode control character (possible obfuscation)";
pub const CREDENTIAL_UPLOAD_DESCRIPTION: &str =
    "upload a secret or credential file via curl/wget (possible exfiltration)";
pub const WMIC_SHADOW_DELETE_DESCRIPTION: &str = "delete volume shadow copies (wmic)";
pub const DOWNLOAD_THEN_RUN_DESCRIPTION: &str = "execute a just-downloaded file";
pub const SSH_REMOTE_POWER_DESCRIPTION: &str = "shut down or reboot a remote host (ssh)";
pub const DEV_TCP_REDIRECT_DESCRIPTION: &str = "reverse shell via /dev/tcp or /dev/udp redirect";
pub const PIPE_REMOTE_TO_SHELL_DESCRIPTION: &str = "pipe remote content to shell";
pub const PS_PIPE_ALIAS_DESCRIPTION: &str = "PowerShell destructive delete (alias after pipe)";

pub const PARSER_LIMIT_DESCRIPTION: &str = "command parser limit exceeded";
pub const MALFORMED_EXEC_DESCRIPTION: &str = "command parser limit or malformed executable payload";
pub const SCAN_INCOMPLETE_DESCRIPTION: &str =
    "command too complex to scan fully; review before running";
pub const FALLBACK_MATCH_SUFFIX: &str =
    " (a quick re-read of a command too complex to scan fully; quoted text can match)";
pub const GATEWAY_LIFECYCLE_SPLICE_DESCRIPTION: &str =
    "stop/restart hermes gateway via shell-spliced verb (kills running agents)";

pub(crate) const MAX_DETECTION_COMMAND_CHARS: usize = 128_000;
pub(crate) const MAX_SEPARATOR_FREE_COMMAND_CHARS: usize = 4_096;
pub(crate) const MAX_DETECTION_SEGMENTS: usize = 25_000;
pub(crate) const MAX_SUBSTITUTION_DEPTH: usize = 32;
pub(crate) const MAX_EVAL_NESTING: usize = 8;

const QUOTE_MASKED_HARDLINE_DESCRIPTIONS: &[&str] = &["redirect to raw block device", "fork bomb"];

const QUOTE_MASKED_DANGEROUS_DESCRIPTIONS: &[&str] = &[
    "find dynamic shell word may expand to destructive flag",
    "dynamic shell word may expand to arbitrary program execution flag",
    DOWNLOAD_THEN_RUN_DESCRIPTION,
];

const PS_QUOTED_SCRIPT_LAUNCHERS: &[&str] = &[
    "ssh",
    "iex",
    "invoke-expression",
    "invoke-command",
    "icm",
    "pwsh",
    "powershell",
    "wsl",
    "runas",
    "start-process",
    "start-job",
    "saps",
    "cmd",
    "eval",
    "sh",
    "bash",
    "zsh",
    "ksh",
    "dash",
    "source",
    ".",
];

pub const CONTENT_RULE_DESCRIPTIONS: &[&str] = &[
    "upload a secret or credential file via curl/wget (possible exfiltration)",
    "pipe a credential file into a curl/wget upload (possible exfiltration)",
    "invisible or bidirectional Unicode control character (possible obfuscation)",
];

pub const SMART_MANUAL_ONLY_DESCRIPTIONS: &[&str] =
    &[OSASCRIPT_RISKY_DESCRIPTION, OSASCRIPT_OPAQUE_DESCRIPTION];

pub(crate) const GREP_OPTIONS_WITH_ARG: &[&str] = &[
    "--after-context",
    "--before-context",
    "--binary-files",
    "--context",
    "--directories",
    "--devices",
    "--exclude",
    "--exclude-dir",
    "--exclude-from",
    "--include",
    "--label",
    "--max-count",
    "--regexp",
    "--file",
];
pub(crate) const GREP_SHORT_OPTIONS_WITH_ARG: &[char] = &['A', 'B', 'C', 'D', 'd', 'e', 'f', 'm'];

const COMMAND_WRAPPER_WORDS: &[&str] = &[
    "sudo", "env", "exec", "nohup", "setsid", "time", "command", "builtin", "nice", "timeout",
    "stdbuf", "ionice", "chrt", "taskset", "chroot",
];

const SHELL_COMMAND_TRANSITIONS: &[&str] = &[
    "if", "then", "else", "elif", "do", "while", "until", "!", "coproc",
];

const BASH_OPTIONS_WITH_ARG: &[&str] = &["-O", "+O", "-o", "+o", "--init-file", "--rcfile"];
const BASH_SHORT_OPTION_LETTERS: &str = "ilrsDcabefhkmnptuvxBCEHPTOo";

const SSH_SENSITIVE_PATH: &str = r"(?:~|\$home|\$\{home\})/\.ssh(?:/|$)";
const HERMES_ENV_PATH: &str = concat!(
    r#"(?:~\/\.hermes/|(?:\$home|\$\{home\})/\.hermes/|(?:\$hermes_home|\$\{hermes_home\})/)"#,
    r#"(?:profiles/[^/\s"\'`]+/)?(?:\.op)?\.env\b"#,
);
const HERMES_CONFIG_PATH: &str = concat!(
    r#"(?:~\/\.hermes/|(?:\$home|\$\{home\})/\.hermes/|(?:\$hermes_home|\$\{hermes_home\})/)"#,
    r#"(?:profiles/[^/\s"\'`]+/)?config\.yaml\b"#,
);
const PROJECT_ENV_PATH: &str = r#"(?:(?:/|\.{1,2}/)?(?:[^\s/"\'`]+/)*\.env(?:\.[^/\s"\'`]+)?)"#;
const PROJECT_CONFIG_PATH: &str = r#"(?:(?:/|\.{1,2}/)?(?:[^\s/"\'`]+/)*config\.yaml)"#;
const SHELL_RC_FILES_RE: &str =
    r"(?:~|\$home|\$\{home\})/(?:\.bashrc|\.zshrc|\.profile|\.bash_profile|\.zprofile)\b";
const CREDENTIAL_FILES_RE: &str = r"(?:~|\$home|\$\{home\})/\.(?:netrc|pgpass|npmrc|pypirc)\b";
const HOME_PREFIX: &str = r"(?:~|\$home|\$\{home\})/";
const SECRET_VAR: &str = r"\$\{?\w*(?:key|token|secret|passwd|password|credential)\w*\}?";
const UPLOAD_FLAG: &str = concat!(
    r"(?<!\S)(?:(?-i:-[a-zA-Z]*[dFT])|--data(?:-binary|-raw|-urlencode|-ascii)?|--form(?:-string)?",
    r"|--upload-file|--json|--post-(?:data|file)|--body-(?:data|file))",
);
const GLOBAL_FLAGS: &str = r"(?:-\S++(?:\s++(?!-\S)\S++)?\s++)*";
const SYSTEM_CONFIG_PATH: &str = r"(?:/etc/|/private/(?:etc|var|tmp|home)/)";
const COMMAND_TAIL: &str = r"(?:\s*(?:&&|\|\||;).*)?$";
const WRITE_TARGET_BOUNDARY: &str = r#"(?=[\s;&|<>"\']|$)"#;

const CMD_PATH: &str = r"(?:/?+(?:[^\s/)=<>]++/)*+)?+";
const COMMAND_START: &str = r"(?:^|\n(?![^\S\n]*+\n)|`|\$\()\s*+";
const SUDO_LIST: &str =
    r"sudo[ \t]++(?:(?:-n++|--non-interactive)[ \t]++)*+(?:-n*+l[ln]*+|--list)(?=[ \t])";
const RM_COLLAPSE_SEG: &str = r"(?:(?:\.\.?)?/)*+(?:\.\.?)?";
const HARDLINE_SYSTEM_DIRS: &str =
    r"(?:/home|/root|/etc|/usr|/var|/bin|/sbin|/boot|/lib)(?:/++(?:\.\.?+/++)*+\*?)?+";
const PKG_OPTS: &str = r"(?:-[^\s]+(?:\s+[^-\s][^\s]*)?\s+)*";

const PS_RECURSE: &str = r"-r(?:e(?:c(?:u(?:r(?:s(?:e)?)?)?)?)?)?\b";
const PS_FORCE: &str = r"-fo(?:r(?:c(?:e)?)?)?\b";
const PS_FORCE_ONLY_F: &str = r"-f(?:o(?:r(?:c(?:e)?)?)?)?\b";
const PS_DELETE_VERB: &str = r"(?:remove-item|rmdir|erase|del|rd|ri|rm)";
const PS_LAUNCHER_OPTIONS: &str = r"(?:\s+-\S+(?:\s+[^\s;&|=-][^\s=]*(?!\S))?|\s+\w+=\S*)*";
const GIT_PUSH_ARG_START: &str = r#"\s["']?"#;
const REG_WRITE_VERB: &str = r"(?:sp|si|ni|set-item|new-item|md|mkdir)";

fn command_prefix() -> String {
    format!(
        concat!(
            r"(?:sudo\s++(?:-[^\s]++\s++)*+)?(?:env\s++(?:\w+=\S*+\s++)*+)?",
            r"(?:(?:exec|nohup|setsid|time)\s++)*+\s*+",
            r"(?:{cp}(?:busybox|toybox)\b\s++)?+{cp}",
        ),
        cp = CMD_PATH
    )
}

pub(crate) static CMDPOS: LazyLock<String> =
    LazyLock::new(|| format!("{COMMAND_START}{}", command_prefix()));

static POWER_CMDPOS: LazyLock<String> =
    LazyLock::new(|| format!("{COMMAND_START}(?!{SUDO_LIST}){}", command_prefix()));

static RM_ROOT_COLLAPSE_TAIL: LazyLock<String> = LazyLock::new(|| {
    format!(
        r#"(?:(?:\.\.?)?/|\.\.?(?=["\']/)|"{RM_COLLAPSE_SEG}"|\'{RM_COLLAPSE_SEG}\')*+(?:\.\.?)?\**+(?=\s|$|[)`;|&])"#,
    )
});

fn hardline_rm_path(path_alt: &str) -> String {
    let tail = r"(?:\s|$|[)`;|&])";
    format!(
        r#"(?:["\'](?:{path_alt})["\']{}|(?:{path_alt}){tail})"#,
        RM_ROOT_COLLAPSE_TAIL.as_str()
    )
}

static RM_FLAG_PREFIX_STR: LazyLock<String> =
    LazyLock::new(|| format!(r"{}rm(?:\.exe)?\s+(-[^\s]*\s+)*", CMDPOS.as_str()));

pub(crate) static RM_FLAG_PREFIX_RE: LazyLock<Re> =
    LazyLock::new(|| Re::with(&RM_FLAG_PREFIX_STR, Flags::IGNORE_CASE_DOT_ALL));

fn quoted_root_system_dir() -> String {
    let names = [
        "home", "root", "etc", "usr", "var", "bin", "sbin", "boot", "lib",
    ];
    let joined: Vec<String> = names
        .iter()
        .map(|name| {
            name.chars()
                .map(|c| c.to_string())
                .collect::<Vec<_>>()
                .join(r#"["\']*"#)
        })
        .collect();
    format!(
        r#"["\']/+["\']["\']*(?:{})["\']?{}"#,
        joined.join("|"),
        RM_ROOT_COLLAPSE_TAIL.as_str()
    )
}

#[derive(Clone, Copy)]
pub(crate) enum AsciiPrefilter {
    None,
    All(&'static [&'static str]),
    Any(&'static [&'static str]),
}

fn ascii_contains_ci(haystack: &str, needle: &str) -> bool {
    let hb = haystack.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() {
        return true;
    }
    hb.windows(nb.len()).any(|w| w.eq_ignore_ascii_case(nb))
}

impl AsciiPrefilter {
    fn might_match(self, haystack: &str) -> bool {
        if !haystack.is_ascii() {
            return true;
        }
        match self {
            Self::None => true,
            Self::All(needles) => needles.iter().all(|n| ascii_contains_ci(haystack, n)),
            Self::Any(needles) => needles.iter().any(|n| ascii_contains_ci(haystack, n)),
        }
    }
}

pub(crate) struct LazyRe {
    pattern: String,
    prefilter: AsciiPrefilter,
    compiled: OnceLock<Re>,
}

impl LazyRe {
    pub(crate) fn new(pattern: String, prefilter: AsciiPrefilter) -> Self {
        Self {
            pattern,
            prefilter,
            compiled: OnceLock::new(),
        }
    }

    fn regex(&self) -> &Re {
        self.compiled
            .get_or_init(|| Re::with(&self.pattern, Flags::IGNORE_CASE_DOT_ALL))
    }

    pub(crate) fn is_match(&self, haystack: &str) -> bool {
        self.prefilter.might_match(haystack) && self.regex().is_match(haystack)
    }

    fn starts(&self, haystack: &str) -> Vec<usize> {
        if !self.prefilter.might_match(haystack) {
            return Vec::new();
        }
        self.regex()
            .find_all(haystack)
            .map(|found| found.place(0).start)
            .collect()
    }
}

fn hardline_prefilter(description: &str) -> AsciiPrefilter {
    match description {
        "recursive delete of root filesystem" | "recursive delete of system directory" => {
            AsciiPrefilter::All(&["rm", "/"])
        }
        "recursive delete of drive root" => AsciiPrefilter::All(&[":", "/"]),
        "recursive delete of home directory" => AsciiPrefilter::All(&["rm"]),
        "format filesystem (mkfs)" => AsciiPrefilter::All(&["mkfs"]),
        "dd to raw block device" => AsciiPrefilter::All(&["dd", "of=/dev/"]),
        "redirect to raw block device" => AsciiPrefilter::All(&[">", "/dev/"]),
        "fork bomb" => AsciiPrefilter::All(&[":", "|", "&"]),
        "kill all processes" => AsciiPrefilter::All(&["kill", "-1"]),
        "system shutdown/reboot" => {
            AsciiPrefilter::Any(&["shutdown", "reboot", "halt", "poweroff"])
        }
        "init 0/6 (shutdown/reboot)" => AsciiPrefilter::All(&["init"]),
        "systemctl poweroff/reboot" => AsciiPrefilter::All(&["systemctl"]),
        "telinit 0/6 (shutdown/reboot)" => AsciiPrefilter::All(&["telinit"]),
        "system shutdown/reboot (PowerShell)" => AsciiPrefilter::All(&["-computer"]),
        "format filesystem (Format-Volume)" => AsciiPrefilter::All(&["format-volume"]),
        "format drive (format.com)" => AsciiPrefilter::All(&["format", ":"]),
        "wipe disk (Clear-Disk)" => AsciiPrefilter::All(&["clear-disk"]),
        _ => AsciiPrefilter::None,
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "complete per-rule ASCII prefilter table for dangerous patterns"
)]
fn dangerous_prefilter(description: &str) -> AsciiPrefilter {
    match description {
        "delete in root path" => AsciiPrefilter::All(&["rm", "/"]),
        "recursive delete"
        | "recursive delete (long flag)"
        | "recursive delete (flags after operands)" => AsciiPrefilter::All(&["rm", "-"]),
        "Windows cmd destructive delete" => AsciiPrefilter::All(&["cmd", "/"]),
        "Windows PowerShell destructive delete"
        | "Windows PowerShell destructive delete (later in the script)"
        | "PowerShell encoded command execution" => AsciiPrefilter::Any(&["powershell", "pwsh"]),
        "PowerShell destructive delete (Remove-Item)" => AsciiPrefilter::All(&["remove-item", "-"]),
        PS_PIPE_ALIAS_DESCRIPTION => AsciiPrefilter::All(&["|", "-"]),
        "Windows destructive delete (recursive/quiet switch)" => AsciiPrefilter::All(&["/"]),
        "pipe remote content to PowerShell (iwr | iex)"
        | "execute remote content via Invoke-Expression" => {
            AsciiPrefilter::Any(&["iex", "invoke-expression"])
        }
        "force kill processes (taskkill /F)" => AsciiPrefilter::All(&["taskkill", "/f"]),
        "force kill processes (Stop-Process -Force)" => {
            AsciiPrefilter::All(&["stop-process", "-f"])
        }
        "format filesystem (Format-Volume)" => AsciiPrefilter::All(&["format-volume"]),
        "wipe disk (Clear-Disk)" => AsciiPrefilter::All(&["clear-disk"]),
        "disk partitioning (diskpart)" => AsciiPrefilter::All(&["diskpart"]),
        "format drive (format.com)" => AsciiPrefilter::All(&["format", ":"]),
        "wipe free space (cipher /w)" => AsciiPrefilter::All(&["cipher", "/w"]),
        "grant Everyone access (icacls)" => AsciiPrefilter::All(&["icacls", "/grant"]),
        "reset ACLs recursively (icacls /reset)" => AsciiPrefilter::All(&["icacls", "/reset"]),
        "delete volume shadow copies (vssadmin)" => {
            AsciiPrefilter::All(&["vssadmin", "delete", "shadows"])
        }
        "delete backups (wbadmin)" => AsciiPrefilter::All(&["wbadmin", "delete"]),
        "modify boot configuration (bcdedit /set)" => AsciiPrefilter::All(&["bcdedit", "/set"]),
        "registry delete (reg delete)" => AsciiPrefilter::All(&["reg", "delete"]),
        "registry value delete (Remove-ItemProperty -Force)" => {
            AsciiPrefilter::All(&["remove-itemproperty", "-fo"])
        }
        "registry write (reg add/import/copy/restore/load/unload)" => AsciiPrefilter::All(&["reg"]),
        "registry write (regedit /s silent .reg import)" => AsciiPrefilter::All(&["regedit"]),
        "registry write (sp/ni/Set-Item/New-Item on a registry path)" => {
            AsciiPrefilter::All(&[":"])
        }
        "registry write (setx persistent environment variable)" => AsciiPrefilter::All(&["setx"]),
        "registry value write (Set-ItemProperty / New-ItemProperty)" => {
            AsciiPrefilter::All(&["-itemproperty"])
        }
        "force stop service (Stop-Service -Force)" => AsciiPrefilter::All(&["stop-service", "-f"]),
        "stop/delete service (sc)" => AsciiPrefilter::All(&["sc"]),
        "access to SSH keys (Windows path)" => AsciiPrefilter::All(&["users", ".ssh"]),
        "access to Hermes secrets (Windows path)" => {
            AsciiPrefilter::All(&["appdata", "hermes", ".env"])
        }
        "world/other-writable permissions" | "recursive world/other-writable (long flag)" => {
            AsciiPrefilter::All(&["chmod"])
        }
        "recursive chown to root" | "recursive chown to root (long flag)" => {
            AsciiPrefilter::All(&["chown", "root"])
        }
        "format filesystem" => AsciiPrefilter::All(&["mkfs"]),
        "disk copy" => AsciiPrefilter::All(&["dd", "if="]),
        "write to block device" => AsciiPrefilter::All(&[">", "/dev/sd"]),
        "SQL DROP" => AsciiPrefilter::All(&["drop"]),
        "SQL DELETE without WHERE" => AsciiPrefilter::All(&["delete", "from"]),
        "SQL TRUNCATE" => AsciiPrefilter::All(&["truncate"]),
        "overwrite system config" => AsciiPrefilter::All(&[">", "/"]),
        "stop/restart system service" => AsciiPrefilter::All(&["systemctl"]),
        "kill all processes" => AsciiPrefilter::All(&["kill", "-9", "-1"]),
        "force kill processes" => AsciiPrefilter::All(&["pkill", "-9"]),
        "force kill processes (killall -KILL)"
        | "force kill processes (killall -s KILL)"
        | "kill processes by regex (killall -r)" => AsciiPrefilter::All(&["killall"]),
        "fork bomb" => AsciiPrefilter::All(&[":", "|", "&"]),
        "execute remote script via process substitution"
        | "execute remote content via command substitution" => {
            AsciiPrefilter::Any(&["curl", "wget"])
        }
        "reverse shell via netcat -e/-c" => AsciiPrefilter::Any(&["nc", "netcat"]),
        "reverse shell via socat EXEC:/SYSTEM:" => AsciiPrefilter::All(&["socat", ":"]),
        "cloud metadata endpoint access (instance credentials)" => AsciiPrefilter::Any(&[
            "169.254.169.254",
            "100.100.100.200",
            "metadata.google.internal",
            "fd00:ec2::254",
        ]),
        "pipe decoded content to shell (possible command obfuscation)" => {
            AsciiPrefilter::All(&["base", "|"])
        }
        "pipe xxd-decoded content to shell (possible command obfuscation)" => {
            AsciiPrefilter::All(&["xxd", "|"])
        }
        "pipe tr-transformed output to shell (possible command obfuscation)" => {
            AsciiPrefilter::All(&["echo", "tr", "|"])
        }
        "pipe openssl-decoded content to shell (possible command obfuscation)" => {
            AsciiPrefilter::All(&["openssl", "|"])
        }
        CREDENTIAL_UPLOAD_DESCRIPTION => AsciiPrefilter::All(&["-"]),
        "pipe a credential file into a curl/wget upload (possible exfiltration)" => {
            AsciiPrefilter::All(&["|", "-"])
        }
        INVISIBLE_UNICODE_DESCRIPTION => AsciiPrefilter::Any(&[]),
        "overwrite system file via tee" | "overwrite project env/config via tee" => {
            AsciiPrefilter::All(&["tee"])
        }
        "overwrite system file via redirection"
        | "overwrite project env/config via redirection" => AsciiPrefilter::All(&[">"]),
        "xargs with rm" => AsciiPrefilter::All(&["xargs", "rm"]),
        "find -exec/-execdir rm" => AsciiPrefilter::All(&["find", "-exec", "rm"]),
        "find dynamic shell word may expand to destructive flag" => {
            AsciiPrefilter::All(&["find", "-"])
        }
        "find -delete" => AsciiPrefilter::All(&["find", "-delete"]),
        "dynamic shell word may expand to arbitrary program execution flag" => {
            AsciiPrefilter::All(&["--"])
        }
        "stop/restart hermes gateway (kills running agents)" => {
            AsciiPrefilter::All(&["hermes", "gateway"])
        }
        "hermes update (restarts gateway, kills running agents)" => {
            AsciiPrefilter::All(&["hermes", "update"])
        }
        "docker with remote daemon redirect (-H/--host)"
        | "docker with daemon redirect (--context: alternate daemon)"
        | "docker context use (switches default daemon for future commands)"
        | "docker compose restart/stop/kill/down (container lifecycle)"
        | "docker restart/stop/kill (container lifecycle)"
        | "docker compose rm (container destruction)" => AsciiPrefilter::All(&["docker"]),
        "podman with remote daemon redirect (--url/--connection/--identity)"
        | "podman remote mode (-r/--remote: remote daemon)" => AsciiPrefilter::All(&["podman"]),
        "docker/podman daemon redirect via environment (DOCKER_HOST/CONTAINER_HOST)" => {
            AsciiPrefilter::All(&["="])
        }
        "docker/podman rm (container destruction)"
        | "docker/podman volume rm/prune (volume data destruction)"
        | "docker/podman container/system prune, podman system reset (deletes stopped containers and unused data)" => {
            AsciiPrefilter::Any(&["docker", "podman"])
        }
        "start gateway outside systemd (use 'systemctl --user restart hermes-gateway')" => {
            AsciiPrefilter::All(&["gateway", "run"])
        }
        "kill hermes/gateway process (self-termination)" => {
            AsciiPrefilter::Any(&["pkill", "killall"])
        }
        "kill process via pgrep/pidof expansion (self-termination)"
        | "kill process via backtick pgrep/pidof expansion (self-termination)" => {
            AsciiPrefilter::All(&["kill"])
        }
        "stop/restart hermes launchd service (kills running agents)" => {
            AsciiPrefilter::All(&["launchctl", "hermes"])
        }
        "copy/move file into system config path"
        | "overwrite project env/config file"
        | "copy/move file into sensitive credential/SSH/shell-rc path" => {
            AsciiPrefilter::Any(&["cp", "mv", "install"])
        }
        "create a file in a sensitive credential/SSH/shell-rc path" => {
            AsciiPrefilter::Any(&["touch", "mkdir"])
        }
        "link a file into a sensitive credential/SSH/shell-rc path" => AsciiPrefilter::All(&["ln"]),
        "delete/move/wipe Hermes home or session store"
        | "overwrite Hermes session/credential store" => AsciiPrefilter::All(&["hermes"]),
        "modify Hermes session store via sqlite3" => AsciiPrefilter::All(&["sqlite3"]),
        "in-place edit of sensitive credential/SSH/shell-rc path"
        | "in-place edit of sensitive credential/SSH/shell-rc path (long flag)"
        | "in-place edit of system config"
        | "in-place edit of system config (long flag)"
        | "in-place edit of Hermes config/env"
        | "in-place edit of Hermes config/env (long flag)" => AsciiPrefilter::All(&["sed", "-"]),
        "in-place edit of sensitive credential/SSH/shell-rc path (perl/ruby)"
        | "in-place edit of Hermes config/env (perl/ruby)" => {
            AsciiPrefilter::Any(&["perl", "ruby"])
        }
        "shell execution via heredoc" => AsciiPrefilter::All(&["<<"]),
        "git reset --hard (destroys uncommitted changes)" => AsciiPrefilter::All(&["git", "reset"]),
        "git force push (rewrites remote history)"
        | "git force push short flag (rewrites remote history)" => {
            AsciiPrefilter::All(&["git", "push"])
        }
        "hermes config set approval settings" => AsciiPrefilter::All(&["hermes", "config", "set"]),
        "git clean with force (deletes untracked files)" => AsciiPrefilter::All(&["git", "clean"]),
        "git branch force delete"
        | "git branch force delete (long flags)"
        | "git branch force delete (long flags, force-first)" => {
            AsciiPrefilter::All(&["git", "branch"])
        }
        "chmod +x followed by immediate execution" => AsciiPrefilter::All(&["chmod", "+x", "./"]),
        "sudo with privilege flag (stdin/askpass/shell/list)"
        | "sudo with combined-flag privilege escalation" => AsciiPrefilter::All(&["sudo", "-"]),
        "package manager uninstall" => AsciiPrefilter::Any(&["npm", "pnpm", "yarn", "pip", "brew"]),
        _ => AsciiPrefilter::None,
    }
}

pub(crate) struct HardlineRule {
    matcher: LazyRe,
    pub description: &'static str,
    pub quote_masked: bool,
}

impl HardlineRule {
    pub(crate) fn is_match(&self, haystack: &str) -> bool {
        self.matcher.is_match(haystack)
    }
}

fn compile_hardline_rules(raw: Vec<(String, &'static str)>) -> Vec<HardlineRule> {
    raw.into_iter()
        .map(|(pattern, description)| {
            let quote_masked = QUOTE_MASKED_HARDLINE_DESCRIPTIONS.contains(&description);
            HardlineRule {
                matcher: LazyRe::new(pattern, hardline_prefilter(description)),
                description,
                quote_masked,
            }
        })
        .collect()
}

fn hardline_raw_patterns() -> Vec<(String, &'static str)> {
    let cmdpos = CMDPOS.as_str();
    let power_cmdpos = POWER_CMDPOS.as_str();
    let rm_prefix = RM_FLAG_PREFIX_STR.as_str();

    let mut rules: Vec<(String, &'static str)> = vec![
        (
            format!(
                "{rm_prefix}{}",
                hardline_rm_path(r"/(?:(?:\.\.?)?/)*(?:\.\.?)?\**|/ \*")
            ),
            "recursive delete of root filesystem",
        ),
        (
            format!(
                r"{cmdpos}rm\s+{PS_INCLUDE_NARROWS}(-[^\s]*\s+)*{}",
                hardline_rm_path(
                    r#"[a-z]:/(?:(?:\.\.?)?/)*(?:\.\.?)?\**|[a-z]:/ \*|[a-z]:(?=["\']["\']?/)"#
                )
            ),
            "recursive delete of drive root",
        ),
        (
            format!(
                "{rm_prefix}(?:{}|{})",
                hardline_rm_path(HARDLINE_SYSTEM_DIRS),
                quoted_root_system_dir()
            ),
            "recursive delete of system directory",
        ),
        (
            format!(
                "{rm_prefix}{}",
                hardline_rm_path(r"(?:~|\$\{?HOME\}?)(?:/?|/\*)?")
            ),
            "recursive delete of home directory",
        ),
        (
            format!(r"{cmdpos}mkfs(\.[a-z0-9]+)?\b"),
            "format filesystem (mkfs)",
        ),
        (
            format!(r"{cmdpos}dd\b[^\n]*\bof=/dev/(sd|nvme|hd|mmcblk|vd|xvd)[a-z0-9]*"),
            "dd to raw block device",
        ),
        (
            r">\s*/dev/(sd|nvme|hd|mmcblk|vd|xvd)[a-z0-9]*\b".to_owned(),
            "redirect to raw block device",
        ),
        (
            r":\(\)\s*\{\s*:\s*\|\s*:\s*&\s*\}\s*;\s*:".to_owned(),
            "fork bomb",
        ),
        (
            format!(r"{cmdpos}kill\s+(-[^\s]+\s+)*-1\b"),
            "kill all processes",
        ),
        (
            format!(r"{power_cmdpos}(shutdown|reboot|halt|poweroff)\b(?!-|\.(?!exe\b))"),
            "system shutdown/reboot",
        ),
        (
            format!(r"{power_cmdpos}init\s+[06]\b"),
            "init 0/6 (shutdown/reboot)",
        ),
        (
            format!(r"{power_cmdpos}systemctl\s+(poweroff|reboot|halt|kexec)\b"),
            "systemctl poweroff/reboot",
        ),
        (
            format!(r"{power_cmdpos}telinit\s+[06]\b"),
            "telinit 0/6 (shutdown/reboot)",
        ),
    ];
    rules.extend(windows_hardline_patterns(cmdpos));
    rules
}

pub(crate) static HARDLINE_PATTERNS_COMPILED: LazyLock<Vec<HardlineRule>> =
    LazyLock::new(|| compile_hardline_rules(hardline_raw_patterns()));

static HARDLINE_PATTERNS_NO_WHATIF: LazyLock<Vec<HardlineRule>> = LazyLock::new(|| {
    let strict_map: HashMap<&'static str, String> = windows_whatif_strict_patterns(CMDPOS.as_str())
        .into_iter()
        .collect();
    let mut out = Vec::new();
    for (pat, desc) in hardline_raw_patterns() {
        let effective = strict_map.get(desc).cloned().unwrap_or(pat);
        out.push(HardlineRule {
            matcher: LazyRe::new(effective, hardline_prefilter(desc)),
            description: desc,
            quote_masked: QUOTE_MASKED_HARDLINE_DESCRIPTIONS.contains(&desc),
        });
    }
    out
});

// ---- Pipe-to-shell & dev-socket custom matchers ----

static PIPE_FETCH_RE: LazyLock<Re> =
    LazyLock::new(|| Re::with(r"\b(?:curl|wget)\b", Flags::IGNORE_CASE));

static PIPE_OPERATOR_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"\|&?\s*|>\(\s*"));

static PIPE_ONLY_OPERATOR_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"(?<!\|)\|(?!\|)&?\s*|>\(\s*"));

static PIPE_BARE_SINK_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::with(
        &format!(r"\|\s*(?:[/\w]*/)?(?:{SHELL_NAMES_RE})(?:\s|$|-c)"),
        Flags::IGNORE_CASE,
    )
});

static PIPE_LOOKUP_ONLY_RE: LazyLock<Re> = LazyLock::new(|| {
    let pattern = format!(
        r"{PIPE_PATH_PREFIX_RE}(?:command\s+-[a-zA-Z]*[vV]|sudo\s+(?:-(?-i:[^\W\dugUCDhpRrtT])*l|--list))\b"
    );
    Re::with(&pattern, Flags::IGNORE_CASE)
});

static PIPE_SHELL_TOKEN_RE: LazyLock<String> = LazyLock::new(|| {
    format!(r#"['\"]?{PIPE_PATH_PREFIX_RE}(?:{PIPE_SHELL_NAMES_RE})(?:\.exe)?(?=['\"\s;&|<>)`]|$)"#)
});

static PIPE_SINK_RE: LazyLock<Re> = LazyLock::new(|| {
    let output_redir = r"\s*+(?:[0-9]*+>>?|&>>?)\s*+(?:&[0-9-]|[^\s;&|<>()`]++)";
    let interp = format!(
        r"{PIPE_PATH_PREFIX_RE}(?:python[0-9.]*|node|perl|ruby|php)(?:\.exe)?(?:\s++-)?(?:{output_redir})*+(?=\s*+(?:[;&|)`}}]|$))"
    );
    let pattern = format!(
        r"(?:\|&?\s*|>\(\s*)(?:[({{]\s*+)*+{}(?:{}|{interp})",
        PIPE_WRAPPERS_RE.as_str(),
        PIPE_SHELL_TOKEN_RE.as_str()
    );
    Re::with(&pattern, Flags::IGNORE_CASE)
});

fn matches_pipe_remote_to_shell(text: &str) -> BudgetResult<bool> {
    let Some(fetch) = PIPE_FETCH_RE.find(text, 0) else {
        return Ok(false);
    };
    let fetch_end = fetch.place(0).end;
    let has_sink = |text: &str, sink: &Re, operator: &Re, lookup_guard: bool| {
        let mut pos = fetch_end;
        while let Some(op) = operator.find(text, pos) {
            let op = op.place(0);
            if sink.match_at(text, op.start).is_some()
                && !(lookup_guard && PIPE_LOOKUP_ONLY_RE.match_at(text, op.end).is_some())
            {
                return true;
            }
            pos = op.end;
        }
        false
    };
    if has_sink(text, &PIPE_BARE_SINK_RE, &PIPE_OPERATOR_RE, false) {
        return Ok(true);
    }
    let masked;
    let widened = if contains_shell_carrier(text)? {
        text
    } else {
        masked = mask_quoted_prose(text)?;
        &masked
    };
    Ok(has_sink(
        widened,
        &PIPE_SINK_RE,
        &PIPE_ONLY_OPERATOR_RE,
        true,
    ))
}

static DEV_SOCKET_RE: LazyLock<Re> =
    LazyLock::new(|| Re::with(r"/dev/(?:tcp|udp)/", Flags::IGNORE_CASE));

static DEV_SOCKET_REDIRECT_OP_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"&>>?|<>|>>|>&|<&|>\||(?<!<)<(?!<)|>"));

fn matches_dev_socket_redirect(text: &str) -> BudgetResult<bool> {
    let masked = mask_quoted_prose(text)?;
    for op in DEV_SOCKET_REDIRECT_OP_RE.find_all(&masked) {
        let (_, _, word) = read_shell_word(text, op.place(0).end)?;
        let target = deobfuscate_shell_word_for_detection(word)?;
        if DEV_SOCKET_RE.match_at(&target, 0).is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

static DOWNLOAD_THEN_RUN: LazyLock<DownloadThenRunMatcher> =
    LazyLock::new(|| DownloadThenRunMatcher::new_fetch(SHELL_NAMES));

enum DangerousMatcher {
    Regex(Box<LazyRe>),
    PipeRemoteToShell,
    WmicShadowDelete,
    SshRemotePower,
    DevSocketRedirect,
    DownloadThenRun,
}

struct DangerousRule {
    matcher: DangerousMatcher,
    description: &'static str,
}

fn secret_file_re() -> String {
    format!(
        concat!(
            r"(?:{ssh}|{hermes_env}|{creds}|{proj_env}(?![\w-])",
            r"|{home}\.(?:aws/credentials|git-credentials|config/gh/hosts\.yml|docker/config\.json|kube/config)\b",
            r"|/etc/(?:shadow|passwd)\b|\bid_(?:rsa|ed25519|ecdsa|dsa)\b)",
        ),
        ssh = SSH_SENSITIVE_PATH,
        hermes_env = HERMES_ENV_PATH,
        creds = CREDENTIAL_FILES_RE,
        proj_env = PROJECT_ENV_PATH,
        home = HOME_PREFIX,
    )
}

fn sensitive_write_target() -> String {
    format!(
        r"(?:{SYSTEM_CONFIG_PATH}|/dev/sd|{SSH_SENSITIVE_PATH}|{HERMES_ENV_PATH}|{HERMES_CONFIG_PATH}|{SHELL_RC_FILES_RE}|{CREDENTIAL_FILES_RE})"
    )
}

fn user_sensitive_write_target() -> String {
    format!(r"(?:{SSH_SENSITIVE_PATH}|{SHELL_RC_FILES_RE}|{CREDENTIAL_FILES_RE})")
}

fn home_sensitive_create_target() -> String {
    format!(
        r#"(?:{SSH_SENSITIVE_PATH}|(?:{HOME_PREFIX}\.ssh|{SHELL_RC_FILES_RE}|{CREDENTIAL_FILES_RE}|{HERMES_ENV_PATH}|{HERMES_CONFIG_PATH})(?=["\'\s;&|)`<>]|$))"#
    )
}

fn project_sensitive_write_target() -> String {
    format!(r"(?:{PROJECT_ENV_PATH}|{PROJECT_CONFIG_PATH})")
}

fn ps_exe_at_command_position() -> String {
    format!(
        concat!(
            r#"(?:^|[;&|({{`]|\n(?![^\S\n]*+\n)"#,
            r#"|(?:^|[;&|({{`]|\n(?![^\S\n]*+\n))\s*+(?:sudo|doas|env|exec|nohup|start|time|nice|command|xargs|wsl|busybox|timeout\s+\S+)"#,
            r#"{opts}\s"#,
            r#"|\bcmd(?:\.exe)?\s+/[ck]\s+[\"']?"#,
            r#"|(?:^|[;&|({{`]|\n(?![^\S\n]*+\n))[^\S\n]*+ssh(?:[^\S\n]+-[^\s;&|]+(?:[^\S\n]+[^\s;&|-][^\s;&|]*)?)*[^\S\n]+[^\s;&|-][^\s;&|]*[^\S\n]+[\"']?)"#,
            r#"\s*+(?:[^\s;&|\"'(){{}}\x60]*[\\/])?(?:powershell|pwsh)(?:\.exe)?(?=\s)"#,
        ),
        opts = PS_LAUNCHER_OPTIONS
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "1-for-1 table of Hermes v1.0.8 DANGEROUS_PATTERNS in exact priority order"
)]
fn dangerous_raw_patterns() -> Vec<(String, &'static str)> {
    let cmdpos = CMDPOS.as_str();
    let git = GIT.as_str();
    let git_push = GIT_PUSH.as_str();
    let git_push_args = GIT_PUSH_ARGS.as_str();
    let secret_file = secret_file_re();
    let sensitive_write = sensitive_write_target();
    let user_sensitive = user_sensitive_write_target();
    let home_create = home_sensitive_create_target();
    let proj_sensitive = project_sensitive_write_target();
    let ps_exe = ps_exe_at_command_position();
    let hermes_store_path = HERMES_STORE_PATH.as_str();
    let hermes_store_file = HERMES_STORE_FILE.as_str();
    let hermes_home_bare = HERMES_HOME_BARE.as_str();
    let hermes_store_root = HERMES_STORE_ROOT.as_str();
    let pipe_wrappers = PIPE_WRAPPERS_RE.as_str();
    let pipe_shell_tok = PIPE_SHELL_TOKEN_RE.as_str();
    let config_set_policy = HERMES_CONFIG_SET_APPROVAL_POLICY.as_str();

    vec![
        (
            r#"\brm\s+(-[^\s]*\s+)*["\']?(?:[a-z]:)?/"#.to_owned(),
            "delete in root path",
        ),
        (r"\brm\s+-[^\s]*r".to_owned(), "recursive delete"),
        (
            r"\brm\s+--recursive\b".to_owned(),
            "recursive delete (long flag)",
        ),
        (
            r#"\brm\s+(?!--(?:\s|$))(?:(?!\s--(?:\s|$))[^\n"\';|&])*\s(?:-[a-z]*r[a-z]*\b|--recursive\b)"#
                .to_owned(),
            "recursive delete (flags after operands)",
        ),
        (
            r"\bcmd(?:\.exe)?\s+/(?:c|k)\s+.*\b(?:del|erase|rd|rmdir)\b".to_owned(),
            "Windows cmd destructive delete",
        ),
        (
            format!(
                r#"\b(?:powershell|pwsh)(?:\.exe)?\b(?:\s+-\S+)*\s+(?:-(?:command|c)\s+)?["\']?{PS_DELETE_VERB}\b"#
            ),
            "Windows PowerShell destructive delete",
        ),
        (
            format!(
                r#"{ps_exe}(?:\s+-\S+)*\s+(?:"[^"\n]*|\'[^\'\n]*)[|;{{(]\s*{PS_DELETE_VERB}(?![\w-])"#
            ),
            "Windows PowerShell destructive delete (later in the script)",
        ),
        (
            r"\b(?:powershell|pwsh)(?:\.exe)?\b.*\s-(?:encodedcommand|enc|e)\b".to_owned(),
            "PowerShell encoded command execution",
        ),
        (
            format!(r"\bremove-item\b[^\n;|&]*\s(?:{PS_RECURSE}|{PS_FORCE})"),
            "PowerShell destructive delete (Remove-Item)",
        ),
        (
            format!(r"\|\s*{PS_DELETE_VERB}(?![\w-])[^\n;|&]*\s(?:{PS_RECURSE}|{PS_FORCE})"),
            PS_PIPE_ALIAS_DESCRIPTION,
        ),
        (
            r"\b(?:del|erase|rd|rmdir)\s+(?:/[a-z]\s+)*/[sq]\b".to_owned(),
            "Windows destructive delete (recursive/quiet switch)",
        ),
        (
            r"\b(?:iwr|invoke-webrequest|invoke-restmethod|irm|curl|wget)\b[^\n]*\|\s*(?:iex|invoke-expression)\b"
                .to_owned(),
            "pipe remote content to PowerShell (iwr | iex)",
        ),
        (
            r"\b(?:iex|invoke-expression)\s*\(\s*(?:iwr|invoke-webrequest|invoke-restmethod|irm)\b"
                .to_owned(),
            "execute remote content via Invoke-Expression",
        ),
        (
            r"\btaskkill\b[^\n]*\s/f\b".to_owned(),
            "force kill processes (taskkill /F)",
        ),
        (
            format!(r"\bstop-process\b[^\n]*\s{PS_FORCE_ONLY_F}"),
            "force kill processes (Stop-Process -Force)",
        ),
        (
            r"\bformat-volume\b".to_owned(),
            "format filesystem (Format-Volume)",
        ),
        (r"\bclear-disk\b".to_owned(), "wipe disk (Clear-Disk)"),
        (r"\bdiskpart\b".to_owned(), "disk partitioning (diskpart)"),
        (
            r"\bformat(?:\.com)?\s+[a-z]:".to_owned(),
            "format drive (format.com)",
        ),
        (
            r"\bcipher\s+/w\b".to_owned(),
            "wipe free space (cipher /w)",
        ),
        (
            r"\bicacls\b[^\n]*\s/grant\b[^\n]*\b(?:everyone|todos|jeder|tout\s+le\s+monde|\*s-1-1-0)\b"
                .to_owned(),
            "grant Everyone access (icacls)",
        ),
        (
            r"\bicacls\b[^\n]*\s/reset\b".to_owned(),
            "reset ACLs recursively (icacls /reset)",
        ),
        (
            r"\bvssadmin\b[^\n]*\bdelete\s+shadows\b".to_owned(),
            "delete volume shadow copies (vssadmin)",
        ),
        (
            "wmic shadowcopy delete".to_owned(),
            WMIC_SHADOW_DELETE_DESCRIPTION,
        ),
        (
            r"\bwbadmin\b[^\n]*\bdelete\b".to_owned(),
            "delete backups (wbadmin)",
        ),
        (
            r"\bbcdedit\b[^\n]*\s/set\b".to_owned(),
            "modify boot configuration (bcdedit /set)",
        ),
        (
            r"\breg(?:\.exe)?\s+delete\b".to_owned(),
            "registry delete (reg delete)",
        ),
        (
            format!(r"\bremove-itemproperty\b[^\n]*\s{PS_FORCE}"),
            "registry value delete (Remove-ItemProperty -Force)",
        ),
        (
            r"\breg(?:\.exe)?\s+(?:add|import|copy|restore|load|unload)\b".to_owned(),
            "registry write (reg add/import/copy/restore/load/unload)",
        ),
        (
            r"\bregedit(?:\.exe)?\s+[/-]s\b".to_owned(),
            "registry write (regedit /s silent .reg import)",
        ),
        (
            format!(
                r"(?<![\w.]){REG_WRITE_VERB}\s(?:(?!(?<![\w.]){REG_WRITE_VERB}\s)[^\n;|&])*?(?:hk(?:cu|lm|cr|u|cc):|registry::)"
            ),
            "registry write (sp/ni/Set-Item/New-Item on a registry path)",
        ),
        (
            r"\bsetx(?:\.exe)?\s+[^\s;&|]".to_owned(),
            "registry write (setx persistent environment variable)",
        ),
        (
            r"\b(?:set|new)-itemproperty\b".to_owned(),
            "registry value write (Set-ItemProperty / New-ItemProperty)",
        ),
        (
            format!(r"\bstop-service\b[^\n]*\s{PS_FORCE_ONLY_F}"),
            "force stop service (Stop-Service -Force)",
        ),
        (
            r"\bsc(?:\.exe)?\s+(?:stop|delete)\b".to_owned(),
            "stop/delete service (sc)",
        ),
        (
            r"\busers[\\/][^\\/\s]+[\\/]\.ssh\b".to_owned(),
            "access to SSH keys (Windows path)",
        ),
        (
            r"\bappdata[\\/](?:local|roaming)[\\/]hermes[^\n]*\.env\b".to_owned(),
            "access to Hermes secrets (Windows path)",
        ),
        (
            r"\bchmod\s+(-[^\s]*\s+)*(777|666|o\+[rwx]*w|a\+[rwx]*w)\b".to_owned(),
            "world/other-writable permissions",
        ),
        (
            r"\bchmod\s+--recursive\b.*(777|666|o\+[rwx]*w|a\+[rwx]*w)".to_owned(),
            "recursive world/other-writable (long flag)",
        ),
        (
            r"\bchown\s+(-[^\s]*)?R\s+root".to_owned(),
            "recursive chown to root",
        ),
        (
            r"\bchown\s+--recur[a-z]*\b.*root".to_owned(),
            "recursive chown to root (long flag)",
        ),
        (format!(r"{cmdpos}mkfs\b"), "format filesystem"),
        (format!(r"{cmdpos}dd\s+.*if="), "disk copy"),
        (r">\s*/dev/sd".to_owned(), "write to block device"),
        (r"\bDROP\s+(TABLE|DATABASE)\b".to_owned(), "SQL DROP"),
        (
            r#"\bDELETE\s+FROM\b(?!(?:(?!--|/\*)(?:[^\n;&|#<>\'"`$]|\$(?![A-Za-z_0-9\x80-\U0010ffff]*\$)))*\bWHERE\b)"#
                .to_owned(),
            "SQL DELETE without WHERE",
        ),
        (r"\bTRUNCATE\s+(TABLE)?\s*\w".to_owned(), "SQL TRUNCATE"),
        (
            format!(r">\s*{SYSTEM_CONFIG_PATH}"),
            "overwrite system config",
        ),
        (
            r"\bsystemctl\s+(-[^\s]+\s+)*(stop|restart|disable|mask)\b".to_owned(),
            "stop/restart system service",
        ),
        (r"\bkill\s+-9\s+-1\b".to_owned(), "kill all processes"),
        (r"\bpkill\s+-9\b".to_owned(), "force kill processes"),
        (
            r"\bkillall\s+(-[^\s]*\s+)*-(9|KILL|SIGKILL)\b".to_owned(),
            "force kill processes (killall -KILL)",
        ),
        (
            r"\bkillall\s+(-[^\s]*\s+)*-s\s+(KILL|SIGKILL|9)\b".to_owned(),
            "force kill processes (killall -s KILL)",
        ),
        (
            r"\bkillall\s+(-[^\s]*\s+)*-r\b".to_owned(),
            "kill processes by regex (killall -r)",
        ),
        (
            r":\(\)\s*\{\s*:\s*\|\s*:\s*&\s*\}\s*;\s*:".to_owned(),
            "fork bomb",
        ),
        (
            format!(r"\b(curl|wget)\b.*(?:\|&?\s*{pipe_wrappers}|>\(\s*){pipe_shell_tok}"),
            PIPE_REMOTE_TO_SHELL_DESCRIPTION,
        ),
        (
            format!(r"(?<![\w.-])(?:{SHELL_NAMES_RE})\s+<\s*<?\s*\(\s*(curl|wget)\b"),
            "execute remote script via process substitution",
        ),
        (
            format!(r"{cmdpos}(?:source|\.)\s+<\s*\(\s*(curl|wget)\b"),
            "execute remote script via process substitution",
        ),
        (
            r#"(?:\beval\b|\bsource\b|\.)\s*["\']?(?:\$\(\s*|`\s*)(?:curl|wget)\b"#.to_owned(),
            "execute remote content via command substitution",
        ),
        (
            r"\b(?:curl|wget)\b.*(?:\s-[a-z]*o|--output|>).*(?:;|&&|\|\||\n)".to_owned(),
            DOWNLOAD_THEN_RUN_DESCRIPTION,
        ),
        (
            r"[<>]&?\s*/dev/(?:tcp|udp)/".to_owned(),
            DEV_TCP_REDIRECT_DESCRIPTION,
        ),
        (
            format!(
                r#"{cmdpos}(?:\S*/)?(?:nc|ncat|netcat)(?:\.\w+)?(?=[\s<>]|&>)(?:[^\n;&|#]|(?<!\s)#|(?<=[<>])&|(?<![<>])&(?=>))*\s["\']?(?:(?-i:-[a-zA-Z]*[ec])\b|--(?:sh-)?exec\b)"#
            ),
            "reverse shell via netcat -e/-c",
        ),
        (
            format!(
                r"{cmdpos}(?:\S*/)?socat(?:\.\w+)?(?=[\s<>]|&>)(?:[^\n;&|#]|(?<!\s)#|(?<=[<>])&|(?<![<>])&(?=>))*\b(?:exec|system):"
            ),
            "reverse shell via socat EXEC:/SYSTEM:",
        ),
        (
            concat!(
                r"(?<![\d.])(?:169\.254\.169\.254|100\.100\.100\.200)(?![\d.])",
                r"|(?<![\w.-])metadata\.google\.internal(?![\w.-])",
                r"|fd00:ec2::254",
            )
            .to_owned(),
            "cloud metadata endpoint access (instance credentials)",
        ),
        (
            format!(
                r"\b(base64|base32|base16)\s+(?:-[dD]|--decode)\b.*\|\s*\b(?:{SHELL_NAMES_RE})\b"
            ),
            "pipe decoded content to shell (possible command obfuscation)",
        ),
        (
            format!(r"\bxxd\s+-r\b.*\|\s*\b(?:{SHELL_NAMES_RE})\b"),
            "pipe xxd-decoded content to shell (possible command obfuscation)",
        ),
        (
            format!(r"\becho\b[^|]*\|\s*\btr\b[^|]*\|\s*\b(?:{SHELL_NAMES_RE})\b"),
            "pipe tr-transformed output to shell (possible command obfuscation)",
        ),
        (
            format!(
                r"\bopenssl\b.*\b(?:base64|enc)\b[^|]*\s+-[dD]\b[^|]*\|\s*\b(?:{SHELL_NAMES_RE})\b"
            ),
            "pipe openssl-decoded content to shell (possible command obfuscation)",
        ),
        (
            format!(
                r#"{UPLOAD_FLAG}(?:[\s=]+|(?=[@"\'$]))(?:"[^"]*(?:{SECRET_VAR}|{secret_file})|\'[^\']*{secret_file}|\$\([^)]*{secret_file}|\S*?(?:{SECRET_VAR}|{secret_file}))"#
            ),
            CREDENTIAL_UPLOAD_DESCRIPTION,
        ),
        (
            format!(r"{secret_file}[^|;&\n]*\|[^;&|\n]*\b(?:curl|wget)\b[^;&|\n]*{UPLOAD_FLAG}"),
            "pipe a credential file into a curl/wget upload (possible exfiltration)",
        ),
        (
            format!(
                concat!(
                    r"[\u200b\u200c\u200e\u200f\u202a-\u202e\u2060-\u2064\u2066-\u2069\ufeff\u180e\U000e0000-\U000e007f]",
                    r"|(?<![{emoji}\ufe0f])\u200d|\u200d(?![{emoji}])",
                ),
                emoji = EMOJI_RANGE
            ),
            INVISIBLE_UNICODE_DESCRIPTION,
        ),
        (
            format!(r#"\btee\b.*["\']?{sensitive_write}"#),
            "overwrite system file via tee",
        ),
        (
            format!(r#">>?\s*["\']?{sensitive_write}"#),
            "overwrite system file via redirection",
        ),
        (
            format!(r#"\btee\b.*["\']?{proj_sensitive}["\']?{WRITE_TARGET_BOUNDARY}"#),
            "overwrite project env/config via tee",
        ),
        (
            format!(r#">>?\s*["\']?{proj_sensitive}["\']?{WRITE_TARGET_BOUNDARY}"#),
            "overwrite project env/config via redirection",
        ),
        (r"\bxargs\s+.*\brm\b".to_owned(), "xargs with rm"),
        (
            r"\bfind\b.*-exec(?:dir)?\s+(/\S*/)?rm\b".to_owned(),
            "find -exec/-execdir rm",
        ),
        (
            format!(
                r"{cmdpos}find\s[^;|&\n]*(?<!\S)-(?:\{{[^}}\s]*(?:delete|exec(?:dir)?)[^}}\s]*\}}|(?:del(?:ete?)?|exec(?:dir)?)[*?\[])"
            ),
            "find dynamic shell word may expand to destructive flag",
        ),
        (r"\bfind\b.*-delete\b".to_owned(), "find -delete"),
        (
            r"\b(?:rg|sort|ag|man)\b[^;|&\n]*(?<!\S)--(?:pre|hostname-bin|compress-program|pager|html)(?:\{|[*?\[])"
                .to_owned(),
            "dynamic shell word may expand to arbitrary program execution flag",
        ),
        (
            format!(r"\bhermes\s+{GLOBAL_FLAGS}gateway\s+(stop|restart)\b"),
            "stop/restart hermes gateway (kills running agents)",
        ),
        (
            r"\bhermes\s+update\b".to_owned(),
            "hermes update (restarts gateway, kills running agents)",
        ),
        (
            format!(r"\bdocker\s+{GLOBAL_FLAGS}(?:-h|--host)[=\s]+\S+"),
            "docker with remote daemon redirect (-H/--host)",
        ),
        (
            format!(r"\bdocker\s+{GLOBAL_FLAGS}(?:-c|--context)[=\s]+\S+"),
            "docker with daemon redirect (--context: alternate daemon)",
        ),
        (
            r"\bdocker\s+context\s+use\b".to_owned(),
            "docker context use (switches default daemon for future commands)",
        ),
        (
            format!(r"\bpodman\s+{GLOBAL_FLAGS}(?:--url|--connection|--identity)[=\s]+\S+"),
            "podman with remote daemon redirect (--url/--connection/--identity)",
        ),
        (
            format!(r"\bpodman\s+{GLOBAL_FLAGS}(?:-r\b|--remote\b)"),
            "podman remote mode (-r/--remote: remote daemon)",
        ),
        (
            r"\b(?:docker_host|docker_context|container_host|container_connection)=\S+".to_owned(),
            "docker/podman daemon redirect via environment (DOCKER_HOST/CONTAINER_HOST)",
        ),
        (
            format!(r"\bdocker(?:-compose|\s+compose)\s+{GLOBAL_FLAGS}(restart|stop|kill|down)\b"),
            "docker compose restart/stop/kill/down (container lifecycle)",
        ),
        (
            format!(r"\bdocker\s+{GLOBAL_FLAGS}(?:container\s+)?(restart|stop|kill)\b"),
            "docker restart/stop/kill (container lifecycle)",
        ),
        (
            format!(r"\b(?:docker|podman)\s+{GLOBAL_FLAGS}(?:rm|container\s+(?:rm|remove))\b"),
            "docker/podman rm (container destruction)",
        ),
        (
            format!(r"\bdocker(?:-compose|\s+compose)\s+{GLOBAL_FLAGS}rm\b"),
            "docker compose rm (container destruction)",
        ),
        (
            format!(r"\b(?:docker|podman)\s+{GLOBAL_FLAGS}volume\s+(?:rm|remove|prune)\b"),
            "docker/podman volume rm/prune (volume data destruction)",
        ),
        (
            format!(
                r"\b(?:docker|podman)\s+{GLOBAL_FLAGS}(?:container\s+prune|system\s+(?:prune|reset))\b"
            ),
            "docker/podman container/system prune, podman system reset (deletes stopped containers and unused data)",
        ),
        (
            r"gateway\s+run\b.*(&\s*$|&\s*;|\bdisown\b|\bsetsid\b)".to_owned(),
            "start gateway outside systemd (use 'systemctl --user restart hermes-gateway')",
        ),
        (
            r"\bnohup\b.*gateway\s+run\b".to_owned(),
            "start gateway outside systemd (use 'systemctl --user restart hermes-gateway')",
        ),
        (
            r"\b(pkill|killall)\b.*\b(hermes|gateway|cli\.py)\b".to_owned(),
            "kill hermes/gateway process (self-termination)",
        ),
        (
            r"\bkill\b.*\$\(\s*(pgrep|pidof)\b".to_owned(),
            "kill process via pgrep/pidof expansion (self-termination)",
        ),
        (
            r"\bkill\b.*`\s*(pgrep|pidof)\b".to_owned(),
            "kill process via backtick pgrep/pidof expansion (self-termination)",
        ),
        (
            r"\A(?=[\s\S]*\blaunchctl\s+(?:stop|kickstart|bootout|unload|kill|disable|remove)\b)(?=[\s\S]*\b(?:hermes|ai\.hermes)\b)"
                .to_owned(),
            "stop/restart hermes launchd service (kills running agents)",
        ),
        (
            format!(r"\b(cp|mv|install)\b.*\s{SYSTEM_CONFIG_PATH}"),
            "copy/move file into system config path",
        ),
        (
            format!(r#"\b(cp|mv|install)\b.*\s["\']?{proj_sensitive}["\']?{COMMAND_TAIL}"#),
            "overwrite project env/config file",
        ),
        (
            format!(r#"\b(cp|mv|install)\b.*\s["\']?{sensitive_write}[^\s"\']*["\']?{COMMAND_TAIL}"#),
            "copy/move file into sensitive credential/SSH/shell-rc path",
        ),
        (
            format!(
                r#"{cmdpos}(?:touch|mkdir)\s(?:[^\n;&|]*\s)?(?:(?<!\s-r\s)(?<!\s--reference\s)|(?<=\s--\s-r\s)|(?<=\s--\s--reference\s))["\']?{home_create}"#
            ),
            "create a file in a sensitive credential/SSH/shell-rc path",
        ),
        (
            format!(
                concat!(
                    r#"{cmdpos}ln\s[^\n;&|]*\s(?:"{ssh}[^"]*+"|\'{ssh}[^\']*+\'"#,
                    r#"|(?P<ln_quote>["\']?){home_create}[^\s"\'<>;&|)`]*+(?P=ln_quote))"#,
                    r#"(?:\s*+\d*+[<>]++&?\s*+[^\s<>;&|)`]*+)*+\s*+(?:[\n;&|)`]|$|(?<=\s)#)"#,
                ),
                cmdpos = cmdpos,
                ssh = SSH_SENSITIVE_PATH,
                home_create = home_create,
            ),
            "link a file into a sensitive credential/SSH/shell-rc path",
        ),
        (
            format!(
                r#"{cmdpos}(?:rm|unlink|shred|truncate)\b[^;|&\n]*\s["\']?{hermes_store_path}"#
            ),
            "delete/move/wipe Hermes home or session store",
        ),
        (
            format!(
                r#"{cmdpos}mv\b[^;|&\n]*\s["\']?(?:{hermes_store_file}|{hermes_home_bare}(?=\s+[^\s;|&<>]))"#
            ),
            "delete/move/wipe Hermes home or session store",
        ),
        (
            format!(
                r#"{cmdpos}(?:cp|install|rsync)\b[^;|&\n]*\s["\']?{hermes_store_root}(?=\s*(?:$|[;&|#<>\n]|\d+[<>]))"#
            ),
            "overwrite Hermes session/credential store",
        ),
        (
            format!(r#"{cmdpos}dd\b[^;|&\n]*\bof=["\']?{hermes_store_root}"#),
            "overwrite Hermes session/credential store",
        ),
        (
            format!(r#"{cmdpos}tee\b[^;|&\n]*\s["\']?{hermes_store_root}"#),
            "overwrite Hermes session/credential store",
        ),
        (
            format!(r#">[>|]?\s*["\']?{hermes_store_root}"#),
            "overwrite Hermes session/credential store",
        ),
        (
            format!(
                concat!(
                    r"{cmdpos}sqlite3\b(?=[^\n]*{hsf})(?=[^\n]*(?:\b(?:delete\s+from|drop\s+\w+",
                    r"|update\s+(?:or\s+\w+\s+)?\S+\s+(?:as\s+\S+\s+)?set|insert\s+(?:or\s+\w+\s+)?into|replace\s+into",
                    r"|alter\s+table|vacuum(?!\s+(?:\w+\s+)?into))\b|\.restore\b|(?<!<)<<(?!<)))",
                ),
                cmdpos = cmdpos,
                hsf = hermes_store_file,
            ),
            "modify Hermes session store via sqlite3",
        ),
        (
            format!(r#"\bsed\s+-[^\s]*i.*(?:{user_sensitive})[^\s"\']*"#),
            "in-place edit of sensitive credential/SSH/shell-rc path",
        ),
        (
            format!(r#"\bsed\s+--in-place\b.*(?:{user_sensitive})[^\s"\']*"#),
            "in-place edit of sensitive credential/SSH/shell-rc path (long flag)",
        ),
        (
            format!(r#"\b(?:perl|ruby)\b.*(?:^|\s)-[^\s]*i\b.*(?:{user_sensitive})[^\s"\']*"#),
            "in-place edit of sensitive credential/SSH/shell-rc path (perl/ruby)",
        ),
        (
            format!(r"\bsed\s+-[^\s]*i.*\s{SYSTEM_CONFIG_PATH}"),
            "in-place edit of system config",
        ),
        (
            format!(r"\bsed\s+--in-place\b.*\s{SYSTEM_CONFIG_PATH}"),
            "in-place edit of system config (long flag)",
        ),
        (
            format!(r"\bsed\s+-[^\s]*i.*(?:{HERMES_CONFIG_PATH}|{HERMES_ENV_PATH})"),
            "in-place edit of Hermes config/env",
        ),
        (
            format!(r"\bsed\s+--in-place\b.*(?:{HERMES_CONFIG_PATH}|{HERMES_ENV_PATH})"),
            "in-place edit of Hermes config/env (long flag)",
        ),
        (
            format!(
                r"\b(?:perl|ruby)\b.*(?:^|\s)-[^\s]*i\b.*(?:{HERMES_CONFIG_PATH}|{HERMES_ENV_PATH})"
            ),
            "in-place edit of Hermes config/env (perl/ruby)",
        ),
        (
            format!(r"\b(?:{SHELL_NAMES_RE})\s+<<"),
            "shell execution via heredoc",
        ),
        (
            format!(r"{git}reset\s+--h(?:a(?:r(?:d)?)?)?\b"),
            "git reset --hard (destroys uncommitted changes)",
        ),
        (
            format!(r"{git_push}{git_push_args}{GIT_PUSH_ARG_START}--forc[a-z]*\b"),
            "git force push (rewrites remote history)",
        ),
        (
            format!(r"{git_push}{git_push_args}{GIT_PUSH_ARG_START}-(?!-)[a-np-z]*f[a-z]*\b"),
            "git force push short flag (rewrites remote history)",
        ),
        (
            format!(
                r#"{git_push}{git_push_args}(?<!\s)(?<!\s-o)(?<!\s--push-option)\s+["\']?\+[^\s;&|\n]+"#
            ),
            "git force push (rewrites remote history)",
        ),
        (
            format!("{cmdpos}{config_set_policy}"),
            "hermes config set approval settings",
        ),
        (
            format!(r"{git}clean\s+-[^\s]*f"),
            "git clean with force (deletes untracked files)",
        ),
        (
            format!(r"{git}branch\s+(?-i:-D)\b"),
            "git branch force delete",
        ),
        (
            format!(r"{git}branch\b[^;|&\n]*?(?:-d\b|--delete\b)[^;|&\n]*?(?:-f\b|--force\b)"),
            "git branch force delete (long flags)",
        ),
        (
            format!(r"{git}branch\b[^;|&\n]*?(?:-f\b|--force\b)[^;|&\n]*?(?:-d\b|--delete\b)"),
            "git branch force delete (long flags, force-first)",
        ),
        (
            r"\bchmod\s+\+x\b.*[;&|]+\s*\./".to_owned(),
            "chmod +x followed by immediate execution",
        ),
        (
            r"\bsudo\b[^;|&\n]*?\s+(?:-s\b|--st[a-z]*\b|-a\b|--a[a-z]*\b)".to_owned(),
            "sudo with privilege flag (stdin/askpass/shell/list)",
        ),
        (
            r"\bsudo\b[^;|&\n]*?\s+-[a-z]*[sa][a-z]*\b".to_owned(),
            "sudo with combined-flag privilege escalation",
        ),
        (
            format!(r"{cmdpos}npm\s+{PKG_OPTS}(?:uninstall|unlink|remove|rm|r|un)\b"),
            "package manager uninstall",
        ),
        (
            format!(r"{cmdpos}pnpm\s+{PKG_OPTS}(?:uninstall|remove|rm|un)\b"),
            "package manager uninstall",
        ),
        (
            format!(r"{cmdpos}yarn\s+{PKG_OPTS}(?:global\s+)?(?:uninstall|remove)\b"),
            "package manager uninstall",
        ),
        (
            format!(r"{cmdpos}pip(?:3)?\s+{PKG_OPTS}uninstall\b"),
            "package manager uninstall",
        ),
        (
            format!(r"{cmdpos}brew\s+{PKG_OPTS}(?:uninstall|remove|rm)\b"),
            "package manager uninstall",
        ),
        ("ssh host poweroff".to_owned(), SSH_REMOTE_POWER_DESCRIPTION),
    ]
}

static DANGEROUS_PATTERNS_COMPILED: LazyLock<Vec<DangerousRule>> = LazyLock::new(|| {
    dangerous_raw_patterns()
        .into_iter()
        .map(|(pat, description)| {
            let matcher = match description {
                PIPE_REMOTE_TO_SHELL_DESCRIPTION => DangerousMatcher::PipeRemoteToShell,
                WMIC_SHADOW_DELETE_DESCRIPTION => DangerousMatcher::WmicShadowDelete,
                SSH_REMOTE_POWER_DESCRIPTION => DangerousMatcher::SshRemotePower,
                DEV_TCP_REDIRECT_DESCRIPTION => DangerousMatcher::DevSocketRedirect,
                DOWNLOAD_THEN_RUN_DESCRIPTION => DangerousMatcher::DownloadThenRun,
                _ => DangerousMatcher::Regex(Box::new(LazyRe::new(
                    pat,
                    dangerous_prefilter(description),
                ))),
            };
            DangerousRule {
                matcher,
                description,
            }
        })
        .collect()
});

static PATTERN_KEY_ALIASES: LazyLock<HashMap<String, HashSet<String>>> = LazyLock::new(|| {
    let legacy_keys = dangerous_raw_patterns()
        .into_iter()
        .map(|(pattern, description)| {
            let pattern = pattern.replace(GIT.as_str(), r"\bgit\s+");
            let legacy = match pattern.split(r"\b").nth(1) {
                Some(part) => part.to_owned(),
                None => pattern.chars().take(20).collect(),
            };
            (description, legacy)
        })
        .chain(REMOVED_PATTERN_KEYS.map(|(key, legacy)| (key, legacy.to_owned())));
    let mut aliases: HashMap<String, HashSet<String>> = HashMap::new();
    for (canonical, legacy) in legacy_keys {
        let pair = [canonical.to_owned(), legacy];
        for key in &pair {
            aliases
                .entry(key.clone())
                .or_default()
                .extend(pair.iter().cloned());
        }
    }
    for (canonical, old) in CHANGED_PATTERN_KEYS {
        aliases
            .entry(canonical.to_owned())
            .or_default()
            .insert(old.to_owned());
        aliases
            .entry(old.to_owned())
            .or_default()
            .insert(canonical.to_owned());
    }
    aliases
});

/// Keys of the interpreter rules that Hermes removed. Approvals stored under them still count.
const REMOVED_PATTERN_KEYS: [(&str, &str); 2] = [
    (
        "script execution via -e/-c flag",
        r"(python[23]?|perl|ruby|node)\s+-[ec]\s+",
    ),
    (
        "script execution via heredoc",
        r"(python[23]?|perl|ruby|node)\s+<<",
    ),
];

/// The spelling that a key had before Hermes changed its pattern.
const CHANGED_PATTERN_KEYS: [(&str, &str); 3] = [
    ("git branch force delete", r"git\s+branch\s+-D"),
    ("delete in root path", r"rm\s+(-[^\s]*\s+)*/"),
    (
        "git reset --hard (destroys uncommitted changes)",
        r"git\s+reset\s+--hard",
    ),
];

/// All approval keys for `pattern_key`: the canonical description plus historical regex-derived keys.
#[must_use]
pub fn approval_key_aliases(pattern_key: &str) -> HashSet<String> {
    PATTERN_KEY_ALIASES
        .get(pattern_key)
        .cloned()
        .unwrap_or_else(|| {
            let mut s = HashSet::new();
            s.insert(pattern_key.to_owned());
            s
        })
}

// ---- Normalization & helper regexes ----

static BS_NEWLINE_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"\\\r?\n"));

static BS_CHAR_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"\\([^\n])"));

static EMPTY_QUOTES_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r#"''|\"\""#));

static IFS_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"\$\{IFS\b[^}]*\}|\$IFS\b"));

static LINE_CONTINUATION_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"(?<!\\)((?:\\\\)*+)\\\r?\n"));

static PARAM_REPLACEMENT_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"\$\{[^}/\s]+/[^}/]*/(?P<replacement>[^}]*)\}"));

static PARAM_DEFAULT_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"\$\{[^}:}\s]+:-(?P<default>[^}]*)\}"));

static SIMPLE_SHELL_LITERAL_RE: LazyLock<Re> =
    LazyLock::new(|| Re::whole(r"^[A-Za-z0-9_./:@%+=,-]+$", Flags::NONE));

static ENV_ASSIGNMENT_RE: LazyLock<Re> =
    LazyLock::new(|| Re::whole(r"[A-Za-z_][A-Za-z0-9_]*=.*", Flags::NONE));

static SHELL_REDIRECTION_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"(?:[0-9]+)?(?:>>|<<|<>|>&|<&|>\||[<>])"));

static BRACE_ALTERNATION_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::whole(
        r"\{([A-Za-z0-9_./:%@+=^-]+(?:,[A-Za-z0-9_./:%@+=^-]+)+)\}",
        Flags::NONE,
    )
});

static WIN_PATH_HINT_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"(?:[A-Za-z]:|\\\\)[\\\\]|[A-Za-z]:\\"));

static ECHO_FLAGS_RE: LazyLock<Re> = LazyLock::new(|| Re::whole(r"-[nEe]+", Flags::NONE));

static VERIFY_ARTIFACT_RE: LazyLock<Re> =
    LazyLock::new(|| Re::whole(r"hermes-(?:verify|ad-hoc)-[A-Za-z0-9_.-]+", Flags::NONE));

static CMD_EXEC_FLAG_RE: LazyLock<Re> =
    LazyLock::new(|| Re::with(r"cmd(?:\.exe)?\s+/[ck]\b", Flags::IGNORE_CASE_DOT_ALL));

static FALLBACK_COMMAND_START_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::new(r#"\$\(|[;&|(){}`'"\n]|(?<![\w./-])(?:if|then|else|elif|do|while|until|!)(?=\s)"#)
});

static FALLBACK_UNQUOTED_START_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::new(
        r"\$\(|[;&|()`\n]|(?<!\$)\{|\}|(?<![\w./-])(?:if|then|else|elif|do|while|until|!)(?=\s)",
    )
});

static INTERPRETER_NAME_RES: LazyLock<Vec<(&'static str, Re)>> = LazyLock::new(|| {
    [
        (
            "python",
            r"(?:py(?:\.exe)?|python[23]?(?:\.\d+)*(?:\.exe)?)",
        ),
        ("node", r"node(?:js)?(?:\.exe)?"),
        ("perl", r"perl[0-9]*(?:\.\d+)*(?:\.exe)?"),
        ("ruby", r"ruby[0-9.]*(?:\.exe)?"),
        ("php", r"php(?:\.exe)?"),
        ("powershell", r"(?:powershell(?:\.exe)?|pwsh(?:\.exe)?)"),
        ("bun", r"bun(?:\.exe)?"),
        ("deno", r"deno(?:\.exe)?"),
    ]
    .into_iter()
    .map(|(family, pattern)| (family, Re::whole(pattern, Flags::NONE)))
    .collect()
});

#[must_use]
pub(crate) fn basename_posix(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

#[must_use]
pub(crate) fn is_env_assignment(word: &str) -> bool {
    ENV_ASSIGNMENT_RE.is_match(word)
}

/// Normalize a command before pattern matching.
#[must_use]
pub fn normalize_command_for_detection(command: &str, env: &DetectionEnv) -> String {
    let expanded = expand_ansi_c_quotes(command);
    let stripped = strip_ansi(&expanded).replace('\0', "");
    let nfkc: String = stripped.nfkc().collect();
    let joined = BS_NEWLINE_RE.replace_all(&nfkc, |_| String::new());
    let folded = env.home_fold.rewrite_resolved_hermes_home(&joined);
    let folded = env.home_fold.rewrite_resolved_user_home(&folded);
    let unescaped = BS_CHAR_RE.replace_all(&folded, |found| group(found, 1));
    let no_empty = EMPTY_QUOTES_RE.replace_all(&unescaped, |_| String::new());
    IFS_RE.replace_all(&no_empty, |_| " ".to_owned())
}

/// Lowercase non-flag tokens while keeping dash-prefixed flag tokens verbatim.
#[must_use]
pub(crate) fn lower_preserving_flags(command: &str) -> String {
    let mut out = String::with_capacity(command.len());
    let mut rest = command;
    while let Some(first) = rest.chars().next() {
        let is_token = !is_space(first);
        let end = rest
            .find(|ch| is_space(ch) == is_token)
            .unwrap_or(rest.len());
        let (token, tail) = rest.split_at(end);
        if is_token && first != '-' {
            out.push_str(&token.to_lowercase());
        } else {
            out.push_str(token);
        }
        rest = tail;
    }
    out
}

/// Bound all parser work before normalization/tokenization.
#[must_use]
pub(crate) fn command_parser_limit_exceeded(command: &str) -> bool {
    let char_len = command.chars().count();
    if char_len > MAX_DETECTION_COMMAND_CHARS {
        return true;
    }
    if char_len > MAX_SEPARATOR_FREE_COMMAND_CHARS && !command.contains([';', '&', '|', '\n']) {
        return true;
    }
    let folded: String = command.nfkc().collect();
    let joined = LINE_CONTINUATION_RE.replace_all(&folded, |found| group(found, 1));
    let mut depth = substitution_depth(&folded);
    if joined != folded {
        depth = depth.max(substitution_depth(&joined));
    }
    if depth > MAX_SUBSTITUTION_DEPTH {
        return true;
    }
    let sep_count = command
        .bytes()
        .filter(|&b| matches!(b, b';' | b'&' | b'|' | b'\n'))
        .count();
    sep_count >= MAX_DETECTION_SEGMENTS
}

/// Apply sorted, non-overlapping `(start, end, text)` edits in one pass.
#[must_use]
pub(crate) fn splice(command: &str, edits: &[(usize, usize, &str)]) -> String {
    let mut out = String::with_capacity(command.len());
    let mut prev = 0usize;
    for &(start, end, text) in edits {
        if start >= prev && start <= command.len() {
            out.push_str(&command[prev..start]);
            out.push_str(text);
            prev = end.min(command.len());
        }
    }
    if prev <= command.len() {
        out.push_str(&command[prev..]);
    }
    out
}

pub(crate) fn shell_segment_tokens(segment: &str, start: usize) -> Option<Vec<String>> {
    shlex_split(&segment[start..], "<>", None)
}

/// The top-level command segments, in one pass from left to right.
pub(crate) fn iter_top_level_shell_segments(
    command: &str,
) -> impl Iterator<Item = BudgetResult<&str>> {
    let opts = ScanOptions {
        comments: true,
        ..ScanOptions::default()
    };
    let mut steps = scan_shell(command, 0, None, opts);
    let mut start = 0usize;
    std::iter::from_fn(move || {
        for step in steps.by_ref() {
            let step = match step {
                Ok(step) => step,
                Err(halt) => return Some(Err(halt)),
            };
            let separates = step.kind == StepKind::Comment
                || matches!(step.bare_char(command), Some(';' | '&' | '|' | '\n'));
            if separates {
                let segment = &command[start..step.start];
                start = step.end.unwrap_or(command.len());
                if !segment.is_empty() {
                    return Some(Ok(segment));
                }
            }
        }
        let rest = &command[start..];
        start = command.len();
        (!rest.is_empty()).then_some(Ok(rest))
    })
}

pub(crate) fn interpreter_family(executable: &str) -> Option<&'static str> {
    let name = basename_posix(executable).to_lowercase();
    INTERPRETER_NAME_RES
        .iter()
        .find(|(_, re)| re.is_match(&name))
        .map(|(fam, _)| *fam)
}

fn interpreter_exec_flags(family: &str) -> &'static [&'static str] {
    match family {
        "python" => &["-c"],
        "node" => &["-e", "--eval", "-p", "--print"],
        "perl" | "bun" => &["-e", "--eval"],
        "ruby" => &["-e"],
        "php" => &["-r"],
        "powershell" => &["-command", "-c", "-file", "-f"],
        "deno" => &["eval", "-e", "--eval"],
        _ => &[],
    }
}

fn interpreter_with_arg(family: &str) -> &'static [&'static str] {
    match family {
        "python" => &["-W", "-X", "--check-hash-based-pycs"],
        "node" => &[
            "-C",
            "--conditions",
            "--cpu-prof-dir",
            "--diagnostic-dir",
            "--icu-data-dir",
            "--import",
            "--loader",
            "--openssl-config",
            "--require",
            "--title",
        ],
        "perl" => &["-0", "-F", "-I", "-M", "-m", "-x"],
        "ruby" => &["-C", "-E", "-F", "-I", "-K", "-r"],
        "php" => &["-c", "-d", "-z"],
        "powershell" => &[
            "-configurationname",
            "-custompipename",
            "-executionpolicy",
            "-inputformat",
            "-outputformat",
            "-settingsfile",
            "-version",
            "-windowstyle",
            "-workingdirectory",
        ],
        "bun" => &["--config", "--cwd", "--env-file", "--preload", "--require"],
        "deno" => &["-L", "--log-level"],
        _ => &[],
    }
}

fn interpreter_exec_flag(family: &str, args: &[String]) -> Option<String> {
    let flags = interpreter_exec_flags(family);
    let with_arg = interpreter_with_arg(family);
    let is_ps = family == "powershell";
    let mut skip_value = false;
    for token in args {
        if skip_value {
            skip_value = false;
            continue;
        }
        if token == "--" || (!is_ps && !token.starts_with('-')) {
            if family == "deno" && token.to_lowercase() == "eval" {
                return Some("eval".to_owned());
            }
            break;
        }
        let (option, has_equals) = match token.split_once('=') {
            Some((opt, _)) => (opt, true),
            None => (token.as_str(), false),
        };
        let comparable = if is_ps {
            option.to_lowercase()
        } else {
            option.to_owned()
        };
        if flags.contains(&comparable.as_str()) {
            return Some(comparable);
        }
        let has_attached = with_arg.iter().any(|short| {
            short.starts_with('-')
                && !short.starts_with("--")
                && option.starts_with(short)
                && option.len() > short.len()
        });
        if !is_ps && !option.starts_with("--") && option.len() > 2 && !has_attached {
            for ch in option.chars().skip(1) {
                let candidate = format!("-{ch}");
                if flags.contains(&candidate.as_str()) {
                    return Some(candidate);
                }
            }
        }
        skip_value = with_arg.contains(&comparable.as_str()) && !has_equals;
    }
    None
}

fn bash_exec_payload(args: &[String]) -> (bool, Option<String>) {
    let mut index = 0usize;
    let mut found_c = false;
    while index < args.len() {
        let token = &args[index];
        if token == "--" {
            index += 1;
            break;
        }
        if !token.starts_with(['-', '+']) {
            break;
        }
        if BASH_OPTIONS_WITH_ARG.contains(&token.as_str()) {
            index += 2;
            continue;
        }
        if token.starts_with("--") {
            index += 1;
            continue;
        }
        let chars = &token[1..];
        if !chars.chars().all(|c| BASH_SHORT_OPTION_LETTERS.contains(c)) {
            index += 1;
            continue;
        }
        found_c = found_c || chars.contains('c');
        let consumed_arg = chars.contains('O') || chars.contains('o');
        index += 1 + usize::from(consumed_arg);
    }
    let payload = if found_c {
        args.get(index).cloned()
    } else {
        None
    };
    (found_c, payload)
}

fn read_tool_exec_flags(tool: &str) -> &'static [&'static str] {
    match tool {
        "sort" => &["--compress-program"],
        "rg" => &["--pre", "--hostname-bin"],
        "ag" => &["--pager"],
        "man" => &["--pager", "--html", "-P", "-H"],
        _ => &[],
    }
}

fn read_tool_long_options_with_arg(tool: &str) -> &'static [&'static str] {
    match tool {
        "rg" => &[
            "--after-context",
            "--before-context",
            "--color",
            "--colors",
            "--context",
            "--context-separator",
            "--dfa-size-limit",
            "--encoding",
            "--engine",
            "--field-context-separator",
            "--field-match-separator",
            "--file",
            "--generate",
            "--glob",
            "--hostname-bin",
            "--hyperlink-format",
            "--iglob",
            "--ignore-file",
            "--max-columns",
            "--max-count",
            "--max-depth",
            "--max-filesize",
            "--path-separator",
            "--pre",
            "--pre-glob",
            "--regex-size-limit",
            "--regexp",
            "--replace",
            "--sort",
            "--sortr",
            "--threads",
            "--type",
            "--type-add",
            "--type-clear",
            "--type-not",
        ],
        "sort" => &[
            "--batch-size",
            "--buffer-size",
            "--compress-program",
            "--field-separator",
            "--files0-from",
            "--key",
            "--output",
            "--parallel",
            "--random-source",
            "--sort",
            "--temporary-directory",
        ],
        "man" => &[
            "--config-file",
            "--encoding",
            "--extension",
            "--locale",
            "--manpath",
            "--pager",
            "--preprocessor",
            "--prompt",
            "--recode",
            "--sections",
            "--systems",
        ],
        "ag" => &[
            "--ackmate-dir-filter",
            "--color-line-number",
            "--color-match",
            "--color-path",
            "--depth",
            "--filename-pattern",
            "--file-search-regex",
            "--ignore",
            "--ignore-dir",
            "--max-count",
            "--pager",
            "--path-to-ignore",
            "--width",
            "--workers",
        ],
        _ => &[],
    }
}

fn read_tool_short_options_with_arg(tool: &str) -> &'static str {
    match tool {
        "rg" => "efEmjgdtTABCMr",
        "sort" => "koStT",
        "man" => "CRLmMSserEPp",
        "ag" => "gGmpW",
        _ => "",
    }
}

fn read_tool_exec_flag(tool: &str, args: &[String]) -> Option<(String, String)> {
    let flags = read_tool_exec_flags(tool);
    if flags.is_empty() {
        return None;
    }
    let long_with_arg = read_tool_long_options_with_arg(tool);
    let shorts = read_tool_short_options_with_arg(tool);
    let mut index = 0usize;
    while index < args.len() {
        let token = &args[index];
        if token == "--" {
            break;
        }
        let (option, has_eq, eq_val) = match token.split_once('=') {
            Some((o, v)) => (o, true, Some(v)),
            None => (token.as_str(), false, None),
        };
        let mut matched: Option<&str> = flags.contains(&option).then_some(option);
        let mut payload: Option<&str> = eq_val;
        if tool == "man" && (token.starts_with("-P") || token.starts_with("-H")) && token.len() > 2
        {
            matched = Some(&token[..2]);
            payload = Some(&token[2..]);
        }
        if let Some(opt_name) = matched {
            let effective = payload.or_else(|| args.get(index + 1).map(String::as_str));
            if let Some(prog) = effective
                && !prog.is_empty()
            {
                return Some((opt_name.to_owned(), prog.to_owned()));
            }
            index += if effective.is_some() && !has_eq { 2 } else { 1 };
        } else if long_with_arg.contains(&option) && !has_eq {
            index += 2;
        } else if token.starts_with('-') && !token.starts_with("--") && token.len() > 1 {
            let char_count = token.chars().count();
            let owner = token
                .chars()
                .skip(1)
                .enumerate()
                .find(|(_, ch)| shorts.contains(*ch))
                .map(|(k, _)| k + 1);
            index += if owner == Some(char_count - 1) { 2 } else { 1 };
        } else {
            index += 1;
        }
    }
    None
}

fn powershell_command_payload(args: &[String]) -> Option<String> {
    let with_arg = interpreter_with_arg("powershell");
    let mut skip_value = false;
    for (index, token) in args.iter().enumerate() {
        if skip_value {
            skip_value = false;
            continue;
        }
        let option = token.to_lowercase();
        if option == "-command" || option == "-c" {
            let joined = args[index + 1..].join(" ");
            return (!joined.is_empty()).then_some(joined);
        }
        if option == "-file" || option == "-f" || !option.starts_with('-') {
            return None;
        }
        skip_value = with_arg.contains(&option.as_str());
    }
    None
}

/// Gives each execution mechanism and its executable payload to `visit`.
pub(crate) fn execution_flag_findings(
    command: &str,
    visit: &mut dyn FnMut(&str, Option<&str>) -> BudgetResult<()>,
) -> BudgetResult<()> {
    for segment in iter_top_level_shell_segments(command) {
        let segment = segment?;
        for span in iter_shell_command_word_spans(segment) {
            let (start, _, word) = span?;
            let executable = deobfuscate_shell_word_for_detection(word)?;
            let tokens = shell_segment_tokens(segment, start);
            let exec_name = basename_posix(&executable).to_lowercase();
            let family = interpreter_family(&executable);
            let is_read_tool = !read_tool_exec_flags(&exec_name).is_empty();
            let Some(tokens) = tokens else {
                if family.is_some() || is_read_tool {
                    visit(MALFORMED_EXEC_DESCRIPTION, None)?;
                }
                continue;
            };
            let Some((_, args)) = tokens.split_first() else {
                continue;
            };
            if let Some(fam) = family
                && interpreter_exec_flag(fam, args).is_some()
            {
                let payload = if fam == "powershell" {
                    powershell_command_payload(args)
                } else {
                    None
                };
                visit("script execution via -e/-c flag", payload.as_deref())?;
            } else if family.is_some() && args.iter().any(|t| t.starts_with("<<")) {
                visit("script execution via heredoc", None)?;
            } else {
                if SHELL_NAMES.contains(&exec_name.as_str()) {
                    let (found, payload) = bash_exec_payload(args);
                    if found {
                        visit("shell command via -c/-lc flag", payload.as_deref())?;
                    }
                }
                if is_read_tool && let Some((opt, prog)) = read_tool_exec_flag(&exec_name, args) {
                    visit(
                        &format!("arbitrary program execution via {exec_name} {opt}"),
                        Some(&prog),
                    )?;
                }
            }
        }
    }
    Ok(())
}

fn eval_payload(args: &[String]) -> Option<String> {
    let slice = if args.first().map(String::as_str) == Some("--") {
        &args[1..]
    } else {
        args
    };
    let joined = slice.join(" ");
    (!joined.is_empty()).then_some(joined)
}

fn eval_payloads(command: &str, visit: Visit<'_>) -> BudgetResult<()> {
    for segment in iter_top_level_shell_segments(command) {
        let segment = segment?;
        for span in iter_shell_command_word_spans(segment) {
            let (start, _, word) = span?;
            let deob = deobfuscate_shell_word_for_detection(word)?;
            if basename_posix(&deob).to_lowercase() != "eval" {
                continue;
            }
            let seg = shell_command_segment(segment, start)?;
            if let Some(tokens) = shell_segment_tokens(&seg, 0)
                && !tokens.is_empty()
                && let Some(payload) = eval_payload(&tokens[1..])
            {
                visit(&payload)?;
            }
        }
    }
    Ok(())
}

/// Gives the payload of each program-bearing option and `eval` in `source` to `visit`, with its eval depth. Past
/// [`MAX_EVAL_NESTING`] the code of an `eval` is not surfaced, and `capped` tells the caller to refuse.
pub(crate) fn nested_payloads(
    source: &str,
    eval_depth: usize,
    capped: Option<&Cell<bool>>,
    visit: &mut dyn FnMut(&str, usize) -> BudgetResult<()>,
) -> BudgetResult<()> {
    execution_flag_findings(source, &mut |_, payload| match payload {
        Some(payload) if !payload.is_empty() => visit(payload, eval_depth),
        _ => Ok(()),
    })?;
    if eval_depth < MAX_EVAL_NESTING {
        eval_payloads(source, &mut |payload| visit(payload, eval_depth + 1))?;
    } else if let Some(capped) = capped
        && first(|visit| eval_payloads(source, visit), |_| Ok(Some(())))?.is_some()
    {
        capped.set(true);
    }
    Ok(())
}

pub(crate) fn skip_shell_whitespace(command: &str, pos: usize) -> usize {
    command[pos..]
        .find(|ch| !is_space(ch))
        .map_or(command.len(), |off| pos + off)
}

pub(crate) fn read_shell_word(command: &str, pos: usize) -> BudgetResult<(usize, usize, &str)> {
    let start = skip_shell_whitespace(command, pos);
    let mut end = start;
    let opts = ScanOptions {
        subst_unquoted: true,
        brace: true,
        ..ScanOptions::default()
    };
    for step in scan_shell(command, start, None, opts) {
        let step = step?;
        if step
            .bare_char(command)
            .is_some_and(|c| is_space(c) || ";|&<>()".contains(c))
        {
            break;
        }
        end = step.end.unwrap_or(command.len());
    }
    Ok((start, end, &command[start..end]))
}

fn literal_command_substitution_output(script: &str) -> BudgetResult<Option<String>> {
    charge(script.chars().count())?;
    let Some(tokens) = shlex_split_posix(script) else {
        return Ok(None);
    };
    if tokens.is_empty() {
        return Ok(None);
    }
    let command = tokens[0].to_lowercase();
    let mut args: &[String] = &tokens[1..];
    if command == "echo" {
        while !args.is_empty() && ECHO_FLAGS_RE.is_match(&args[0]) {
            args = &args[1..];
        }
    } else if command != "printf" {
        return Ok(None);
    }
    if args.len() == 1 && SIMPLE_SHELL_LITERAL_RE.is_match(&args[0]) {
        return Ok(Some(args[0].clone()));
    }
    if command == "printf"
        && args.len() == 2
        && args[0] == "%s"
        && SIMPLE_SHELL_LITERAL_RE.is_match(&args[1])
    {
        return Ok(Some(args[1].clone()));
    }
    Ok(None)
}

fn replace_simple_command_substitutions(word: &str) -> BudgetResult<String> {
    let mut out = String::with_capacity(word.len());
    let mut i = 0usize;
    while i < word.len() {
        let opener = if word[i..].starts_with("$(") {
            2
        } else {
            usize::from(word[i..].starts_with('`'))
        };
        let end = if opener == 2 {
            scan_dollar_paren_end(word, i)?
        } else if opener == 1 {
            scan_backtick_end(word, i)?
        } else {
            None
        };
        let replacement = if let Some(end_idx) = end {
            literal_command_substitution_output(&word[i + opener..end_idx - 1])?
        } else {
            None
        };
        if let (Some(rep), Some(end_idx)) = (replacement, end) {
            out.push_str(&rep);
            i = end_idx;
        } else {
            let ch = word[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    Ok(out)
}

fn replace_simple_shell_expansions(word: &str) -> BudgetResult<String> {
    let word = replace_simple_command_substitutions(word)?;
    let word = PARAM_REPLACEMENT_RE.replace_all(&word, |found| group(found, 1));
    Ok(PARAM_DEFAULT_RE.replace_all(&word, |found| group(found, 1)))
}

fn group(found: &Found<'_>, number: usize) -> String {
    found
        .get(number)
        .map_or_else(String::new, |part| part.as_str().to_owned())
}

pub(crate) fn strip_shell_word_syntax(word: &str) -> BudgetResult<String> {
    let mut out = String::with_capacity(word.len());
    for step in scan_shell(word, 0, None, ScanOptions::default()) {
        let step = step?;
        if step.kind == StepKind::Quote {
            continue;
        }
        if step.kind == StepKind::Esc {
            if let Some(ch) = word[step.start + 1..].chars().next() {
                out.push(ch);
            }
        } else if let Some(ch) = word[step.start..].chars().next() {
            out.push(ch);
        }
    }
    Ok(out)
}

pub(crate) fn deobfuscate_shell_word_for_detection(word: &str) -> BudgetResult<String> {
    memo_deobfuscate(word, deobfuscate_shell_word_inner)
}

fn deobfuscate_shell_word_inner(word: &str) -> BudgetResult<String> {
    if let Some(found) = BRACE_ALTERNATION_RE.find(word, 0)
        && let Some(inner) = found.get(1)
    {
        return Ok(inner.as_str().replace(',', " "));
    }
    let mut current = word.to_owned();
    for _ in 0..2 {
        let prev = current.clone();
        let expanded = replace_simple_shell_expansions(&current)?;
        current = strip_shell_word_syntax(&expanded)?;
        if current == prev {
            break;
        }
    }
    Ok(current)
}

fn scan_command_starts(
    command: &str,
    start: usize,
    end: usize,
    depth: usize,
    starts: &mut Vec<usize>,
) -> BudgetResult<()> {
    if depth > MAX_NESTED_WALKS {
        return Err(Halt::Nesting);
    }
    let opts = ScanOptions {
        subst_unquoted: true,
        subst_double_quoted: true,
        stop_unterminated: true,
        comments: true,
        ..ScanOptions::default()
    };
    let mut skip: Option<usize> = None;
    for step in scan_shell(command, start, Some(end), opts) {
        let step = step?;
        if step.kind == StepKind::Subst {
            let opener = if command[step.start..].starts_with('`') {
                1
            } else {
                2
            };
            let inner = step.start + opener;
            starts.push(inner);
            let inner_end = step.end.map_or(end, |j| j - 1);
            scan_command_starts(command, inner, inner_end, depth + 1, starts)?;
        } else if let Some(ch) = step.bare_char(command)
            && skip != Some(step.start)
        {
            let opens_group = ch == '{'
                && command[..step.start]
                    .chars()
                    .next_back()
                    .is_none_or(|prev| is_space(prev) || "(;&|)".contains(prev));
            let next = step.start + ch.len_utf8();
            if matches!(ch, '(' | ';' | '\n') || opens_group {
                starts.push(next);
            } else if matches!(ch, '&' | '|') {
                let repeated = next < end && command[next..].starts_with(ch);
                if repeated {
                    skip = Some(next);
                }
                starts.push(next + usize::from(repeated));
            }
        }
    }
    Ok(())
}

/// The offsets at which a command can start.
struct CommandStarts<'a> {
    command: &'a str,
    /// `None` before the first one is asked for.
    starts: Option<Vec<usize>>,
    next: usize,
    seen: HashSet<usize>,
    /// The run of white space that the last start skipped. Each newline of blank lines is a start that skips to the
    /// same word.
    run: Option<(usize, usize)>,
    /// The start that the caller got last. Its word is read only when the caller comes back for more.
    given: Option<usize>,
}

impl CommandStarts<'_> {
    fn advance(&mut self) -> BudgetResult<Option<usize>> {
        let command = self.command;
        let starts = if let Some(starts) = &mut self.starts {
            starts
        } else {
            let mut starts = vec![0];
            scan_command_starts(command, 0, command.len(), 0, &mut starts)?;
            self.starts.insert(starts)
        };
        if let Some(given) = self.given.take() {
            let (_, end, word) = read_shell_word(command, given)?;
            if SHELL_COMMAND_TRANSITIONS.contains(&word) {
                starts.push(end);
            }
        }
        while let Some(&raw_start) = starts.get(self.next) {
            self.next += 1;
            let start = match self.run {
                Some((from, to)) if from <= raw_start && raw_start <= to => to,
                _ => {
                    let to = skip_shell_whitespace(command, raw_start);
                    self.run = Some((raw_start, to));
                    to
                }
            };
            if start < command.len()
                && !self.seen.contains(&start)
                && !is_shell_comment_start(command, start)
            {
                self.seen.insert(start);
                self.given = Some(start);
                return Ok(Some(start));
            }
        }
        Ok(None)
    }
}

impl Iterator for CommandStarts<'_> {
    type Item = BudgetResult<usize>;

    fn next(&mut self) -> Option<Self::Item> {
        self.advance().transpose()
    }
}

pub(crate) fn iter_shell_command_starts(
    command: &str,
) -> impl Iterator<Item = BudgetResult<usize>> {
    CommandStarts {
        command,
        starts: None,
        next: 0,
        seen: HashSet::new(),
        run: None,
        given: None,
    }
}

pub(crate) fn mark_command_starts(
    command: &str,
    marker: &str,
    skip: &[(usize, usize)],
) -> BudgetResult<String> {
    let mut offsets = iter_shell_command_starts(command).collect::<BudgetResult<Vec<_>>>()?;
    offsets.retain(|&offset| {
        let after = skip.partition_point(|&(start, _)| start <= offset);
        offset > 0 && !(after > 0 && offset < skip[after - 1].1)
    });
    offsets.sort_unstable();
    let edits: Vec<(usize, usize, &str)> = offsets.into_iter().map(|o| (o, o, marker)).collect();
    Ok(splice(command, &edits))
}

fn command_wrapper_options_with_arg(wrapper: &str) -> &'static [&'static str] {
    match wrapper {
        "chroot" => &["--groups", "--userspec"],
        "sudo" => &[
            "-c",
            "--close-from",
            "-g",
            "--group",
            "-h",
            "--host",
            "-p",
            "--prompt",
            "-u",
            "--user",
        ],
        "env" => &[
            "-a",
            "--argv0",
            "-C",
            "--chdir",
            "-S",
            "--split-string",
            "-u",
            "--unset",
        ],
        "exec" => &["-a"],
        "nice" => &["-n", "--adjustment"],
        "time" => &["-f", "--format", "-o", "--output"],
        "timeout" => &["-k", "--kill-after", "-s", "--signal"],
        "stdbuf" => &["-e", "--error", "-i", "--input", "-o", "--output"],
        "ionice" => &["-c", "--class", "-n", "--classdata"],
        _ => &[],
    }
}

fn command_wrapper_non_executing_options(wrapper: &str) -> &'static [&'static str] {
    match wrapper {
        "command" => &["-v", "-V"],
        "chrt" | "taskset" => &["-p", "--pid"],
        "ionice" => &["-p", "--pid", "--pgid", "--uid"],
        "sudo" => &[
            "-l",
            "--list",
            "-v",
            "--validate",
            "-K",
            "--remove-timestamp",
        ],
        _ => &[],
    }
}

fn command_wrapper_positional_args(wrapper: &str) -> usize {
    usize::from(matches!(wrapper, "chroot" | "chrt" | "taskset" | "timeout"))
}

/// The start and end of a word in bytes, and the word.
type WordSpan<'a> = (usize, usize, &'a str);

/// The words at a command position that can name a program.
pub(crate) fn iter_shell_command_word_spans(
    command: &str,
) -> impl Iterator<Item = BudgetResult<WordSpan<'_>>> {
    CommandWords {
        command,
        starts: iter_shell_command_starts(command),
        current: None,
    }
}

struct CommandWords<'a, S> {
    command: &'a str,
    starts: S,
    current: Option<SimpleCommand>,
}

/// How far the words of one simple command are read.
struct SimpleCommand {
    pos: usize,
    wrapper: Option<String>,
    /// Operands of the wrapper that come before its command.
    positionals: usize,
    options: bool,
    skip_arg: bool,
}

impl<'a, S: Iterator<Item = BudgetResult<usize>>> CommandWords<'a, S> {
    fn advance(&mut self) -> BudgetResult<Option<WordSpan<'a>>> {
        loop {
            let mut current = match self.current.take() {
                Some(current) => current,
                None => match self.starts.next() {
                    Some(start) => SimpleCommand {
                        pos: start?,
                        wrapper: None,
                        positionals: 0,
                        options: true,
                        skip_arg: false,
                    },
                    None => return Ok(None),
                },
            };
            if let Some((span, has_more)) = current.next_name(self.command)? {
                self.current = has_more.then_some(current);
                return Ok(Some(span));
            }
        }
    }
}

impl<'a, S: Iterator<Item = BudgetResult<usize>>> Iterator for CommandWords<'a, S> {
    type Item = BudgetResult<WordSpan<'a>>;

    fn next(&mut self) -> Option<Self::Item> {
        self.advance().transpose()
    }
}

impl SimpleCommand {
    /// The next word that can name a program, and if it is a wrapper that runs one more.
    fn next_name<'a>(&mut self, command: &'a str) -> BudgetResult<Option<(WordSpan<'a>, bool)>> {
        while self.pos < command.len() {
            let word_at = skip_shell_whitespace(command, self.pos);
            if let Some(redirect) = SHELL_REDIRECTION_RE.match_at(command, word_at) {
                self.pos = read_shell_word(command, redirect.place(0).end)?.1;
                continue;
            }
            let (word_start, word_end, word) = read_shell_word(command, self.pos)?;
            if word_start == word_end {
                break;
            }
            self.pos = word_end;
            let deob = deobfuscate_shell_word_for_detection(word)?;
            if self.skip_arg {
                self.skip_arg = false;
                continue;
            }
            if let Some(wrapper) = &self.wrapper
                && self.options
            {
                if deob == "--" {
                    self.options = false;
                    continue;
                }
                if deob.starts_with('-') {
                    let option = deob.split('=').next().unwrap_or(&deob);
                    if stops_wrapper(wrapper, option, &deob) {
                        break;
                    }
                    self.skip_arg = !deob.contains('=')
                        && command_wrapper_options_with_arg(wrapper).contains(&option);
                    continue;
                }
            }
            if self.positionals > 0 {
                self.positionals -= 1;
                continue;
            }
            if is_env_assignment(word) {
                continue;
            }
            let name = basename_posix(&deob).to_lowercase();
            let is_wrapper = COMMAND_WRAPPER_WORDS.contains(&name.as_str());
            self.positionals = command_wrapper_positional_args(&name);
            self.wrapper = Some(name);
            self.options = true;
            return Ok(Some(((word_start, word_end, word), is_wrapper)));
        }
        Ok(None)
    }
}

/// If the wrapper runs no command after this option. The string of `env -S` and the rest of the arguments form one
/// command, which `env_split_payload` handles, so the suffix is no new program.
fn stops_wrapper(wrapper: &str, option: &str, word: &str) -> bool {
    match wrapper {
        "env" => option == "--split-string" || word.starts_with("-S"),
        "command" if !option.starts_with("--") => option.contains(['v', 'V']),
        "sudo" if is_query_option("sudo", option) => true,
        _ => command_wrapper_non_executing_options(wrapper).contains(&option),
    }
}

pub(crate) fn shell_command_segment(command: &str, start: usize) -> BudgetResult<String> {
    let mut end = command.len();
    // End of the last `<` or `>` that is no literal: an `&` or `|` right after it belongs to the redirection.
    let mut redirect_end: Option<usize> = None;
    let opts = ScanOptions {
        subst_unquoted: true,
        subst_double_quoted: true,
        brace: true,
        comments: true,
        ..ScanOptions::default()
    };
    for step in scan_shell(command, start, None, opts) {
        let step = step?;
        let i = step.start;
        let j = step.end.unwrap_or(command.len());
        let bare = step.bare_char(command);
        let is_redirect_part = match bare {
            Some('&') => redirect_end == Some(i) || command[j..].starts_with('>'),
            Some('|') => redirect_end == Some(i) && command[..i].ends_with('>'),
            _ => false,
        };
        if is_redirect_part {
            continue;
        }
        redirect_end = matches!(bare, Some('<' | '>')).then_some(j);
        if step.kind == StepKind::Comment
            || matches!(bare, Some(';' | '&' | '|' | '\n' | ')' | '`'))
        {
            end = i;
            break;
        }
    }
    Ok(command[start..end].trim_matches(is_space).to_owned())
}

fn contains_shell_carrier(command: &str) -> BudgetResult<bool> {
    for span in iter_shell_command_word_spans(command) {
        let (_, _, word) = span?;
        let deob = deobfuscate_shell_word_for_detection(word)?;
        if SHELL_CARRIER_NAMES.contains(&basename_posix(&deob).to_lowercase().as_str()) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Blanks out the text inside of quotes, except what a double-quoted substitution runs. Each byte becomes a space, so
/// that an offset in the masked text is the same place in `command`.
pub(crate) fn mask_quoted_prose(command: &str) -> BudgetResult<String> {
    let opts = ScanOptions {
        subst_double_quoted: true,
        naive_backtick: true,
        ..ScanOptions::default()
    };
    let mut out = String::with_capacity(command.len());
    for step in scan_shell(command, 0, None, opts) {
        let step = step?;
        let part = &command[step.start..step.end.unwrap_or(command.len())];
        if step.quote.is_none() || matches!(step.kind, StepKind::Quote | StepKind::Subst) {
            out.push_str(part);
        } else {
            out.extend(std::iter::repeat_n(' ', part.len()));
        }
    }
    Ok(out)
}

// ---- Variant generation ----

/// Gives each variant of the command to `visit`, with provably inert heredoc bodies dropped. The floors (`floors`)
/// also scan the raw command.
pub(crate) fn command_detection_variants(
    command: &str,
    env: &DetectionEnv,
    eval_depth: usize,
    capped: Option<&Cell<bool>>,
    floors: bool,
    visit: Visit<'_>,
) -> BudgetResult<()> {
    let mut seen: HashSet<String> = HashSet::new();
    for source in heredoc_scan_sources(command, floors) {
        single_command_detection_variants(
            &source,
            env,
            eval_depth,
            capped,
            floors,
            &mut |variant| {
                if seen.insert(variant.to_owned()) {
                    visit(variant)?;
                }
                Ok(())
            },
        )?;
    }
    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "direct 1-for-1 port of Hermes _single_command_detection_variants"
)]
fn single_command_detection_variants(
    raw_command: &str,
    env: &DetectionEnv,
    eval_depth: usize,
    capped: Option<&Cell<bool>>,
    floors: bool,
    visit: Visit<'_>,
) -> BudgetResult<()> {
    // The budget is a part of the verdict, so each scan below runs as often as in Hermes, also when its result was
    // already there.
    let command = expand_ansi_c_quotes(raw_command);
    let normalized = normalize_command_for_detection(&mask_quoted_newlines(&command)?, env);
    let (grep_safe, _) = grep_safe_detection_variant(&normalized)?;

    let mut seen = HashSet::from([grep_safe.clone()]);
    let mut fresh = |variant: &str| !variant.is_empty() && seen.insert(variant.to_owned());
    visit(&grep_safe)?;

    let mut pending: Vec<(String, usize)> = vec![(normalized.clone(), eval_depth)];
    if WIN_PATH_HINT_RE.is_match(&command) {
        let win_masked = mask_quoted_newlines(&command.replace('\\', "/"))?;
        let win_variant = normalize_command_for_detection(&win_masked, env);
        if fresh(&win_variant) {
            visit(&win_variant)?;
            pending.push((win_variant, eval_depth));
        }
        let marked_raw = mark_command_starts(&mask_quoted_newlines(&command)?, " \n", &[])?;
        let marked_win = normalize_command_for_detection(&marked_raw.replace('\\', "/"), env);
        if fresh(&marked_win) {
            visit(&marked_win)?;
        }
    }

    while let Some((source, depth)) = pending.pop() {
        nested_payloads(&source, depth, capped, &mut |payload, payload_depth| {
            if fresh(payload) {
                visit(payload)?;
                let marked_payload = mark_command_starts(payload, "\n", &[])?;
                if marked_payload != payload && fresh(&marked_payload) {
                    visit(&marked_payload)?;
                }
                pending.push((payload.to_owned(), payload_depth));
            }
            Ok(())
        })?;
    }
    if capped.is_some_and(Cell::get) {
        return Ok(());
    }

    nested_payloads(
        &mask_quoted_newlines(&command)?,
        eval_depth,
        capped,
        &mut |payload, payload_depth| {
            if payload == command {
                return Ok(());
            }
            command_detection_variants(
                payload,
                env,
                payload_depth,
                capped,
                floors,
                &mut |variant| {
                    if fresh(variant) {
                        visit(variant)?;
                    }
                    Ok(())
                },
            )
        },
    )?;

    let marked = mark_command_starts(&grep_safe, "\n", &[])?;
    if marked != grep_safe && fresh(&marked) {
        visit(&marked)?;
    }

    let faithful_marked = mark_command_starts(&mask_quoted_newlines(&command)?, " \n", &[])?;
    let faithful = normalize_command_for_detection(&faithful_marked, env);
    if fresh(&faithful) {
        visit(&faithful)?;
    }

    let joined = join_escaped_word_chars(&command);
    if joined != command {
        let variant = normalize_command_for_detection(&mask_quoted_newlines(&joined)?, env);
        if fresh(&variant) {
            visit(&variant)?;
        }
    }

    let unquoted = unquoted_word_variant(&command, env)?;
    if fresh(&unquoted) {
        visit(&unquoted)?;
    }

    let mut word_spans: Vec<(usize, usize, String)> = Vec::new();
    for span in iter_shell_command_word_spans(&normalized) {
        let (start, end, word) = span?;
        let deob = deobfuscate_shell_word_for_detection(word)?;
        if !deob.is_empty() && deob != word {
            word_spans.push((start, end, deob));
        }
    }
    word_spans.sort_by_key(|&(start, end, _)| (start, end));

    while !word_spans.is_empty() {
        let mut applied: Vec<(usize, usize, String)> = Vec::new();
        let mut carry: Vec<(usize, usize, String)> = Vec::new();
        let mut cursor = 0usize;
        for span in word_spans {
            if span.0 < cursor {
                carry.push(span);
            } else {
                cursor = span.1;
                applied.push(span);
            }
        }
        let edits: Vec<(usize, usize, &str)> = applied
            .iter()
            .map(|(start, end, text)| (*start, *end, text.as_str()))
            .collect();
        let variant = splice(&normalized, &edits);
        let marked = mark_command_starts(&variant, "\n", &literal_heredoc_bodies(&variant))?;
        for text in [variant, marked] {
            if fresh(&text) {
                visit(&text)?;
            }
        }
        word_spans = carry;
    }
    Ok(())
}

// ---- Hardline detection & fallback ----

fn hardline_fallback(command: &str, env: &DetectionEnv) -> Option<&'static str> {
    let expanded = expand_ansi_c_quotes(command);
    let normalized = normalize_command_for_detection(command, env);
    for text in [command, expanded.as_str(), normalized.as_str()] {
        let lowered = text.to_lowercase();
        let unquoted = lowered.replace(['\'', '"'], "");
        let started = FALLBACK_COMMAND_START_RE.replace_all(&lowered, |_| "\n".to_owned());
        let unquoted_started =
            FALLBACK_UNQUOTED_START_RE.replace_all(&unquoted, |_| "\n".to_owned());
        for variant in [lowered, started, unquoted, unquoted_started] {
            for rule in HARDLINE_PATTERNS_COMPILED.iter() {
                if rule.is_match(&variant) {
                    return Some(rule.description);
                }
            }
        }
    }
    None
}

fn names_prompt_expansion(command: &str) -> bool {
    let text = command.replace("\\\n", "");
    if text.contains("@P}") {
        return true;
    }
    let cleaned: String = text
        .chars()
        .filter(|&c| c != '\'' && c != '"' && c != '\\')
        .collect();
    cleaned.contains("PS4")
}

pub(crate) fn may_expand_prompt_string(command: &str) -> bool {
    names_prompt_expansion(command) || names_prompt_expansion(&expand_ansi_c_quotes(command))
}

fn detect_hardline_inner(command: &str, env: &DetectionEnv) -> BudgetResult<Option<&'static str>> {
    if command_parser_limit_exceeded(command) {
        return Ok(Some(PARSER_LIMIT_DESCRIPTION));
    }
    for source in heredoc_scan_sources(command, true) {
        let masked = mask_quoted_newlines(&expand_ansi_c_quotes(&source))?;
        if grep_safe_detection_variant(&masked)?.1 {
            return Ok(Some(MALFORMED_EXEC_DESCRIPTION));
        }
    }
    let use_no_whatif =
        command.to_lowercase().contains("whatif") && !whatif_preview_is_real(command);
    let patterns = if use_no_whatif {
        &*HARDLINE_PATTERNS_NO_WHATIF
    } else {
        &*HARDLINE_PATTERNS_COMPILED
    };
    let capped = Cell::new(false);
    let rule = first(
        |visit| hardline_detection_variants(command, env, Some(&capped), visit),
        |variant| {
            let variant_lower = variant.to_lowercase();
            let mut masked_lower: Option<String> = None;
            for rule in patterns {
                let target = if rule.quote_masked {
                    if masked_lower.is_none() {
                        masked_lower = Some(if contains_shell_carrier(variant)? {
                            variant_lower.clone()
                        } else {
                            mask_quoted_prose(variant)?.to_lowercase()
                        });
                    }
                    masked_lower.as_deref().unwrap_or(&variant_lower)
                } else {
                    &variant_lower
                };
                if rule.is_match(target) {
                    return Ok(Some(rule.description));
                }
            }
            Ok(None)
        },
    )?;
    Ok(rule.or_else(|| capped.get().then_some(PARSER_LIMIT_DESCRIPTION)))
}

/// Check hardline patterns (NEVER bypassable, even in YOLO) -> `(is_hardline, description)`.
#[must_use]
pub fn detect_hardline_command(command: &str, env: &DetectionEnv) -> (bool, Option<String>) {
    let scanned = with_parser_budget(command, || detect_hardline_inner(command, env));
    let description = match scanned {
        Ok(found) => found.map(str::to_owned),
        Err(Halt::Nesting) => Some(PARSER_LIMIT_DESCRIPTION.to_owned()),
        Err(Halt::Budget | Halt::Answered) => {
            hardline_fallback(command, env).map(|rule| format!("{rule}{FALLBACK_MATCH_SUFFIX}"))
        }
    };
    record_scan(command, matches!(scanned, Ok(_) | Err(Halt::Nesting)));
    (description.is_some(), description)
}

/// True when the hardline scan ran out of budget or the command may expand text as a prompt string.
#[must_use]
pub fn hardline_scan_incomplete(command: &str, env: &DetectionEnv) -> bool {
    let mut complete = recorded_scan(command);
    if complete.is_none() {
        drop(detect_hardline_command(command, env));
        complete = recorded_scan(command);
    }
    complete == Some(false) || may_expand_prompt_string(command)
}

// ---- Dangerous detection ----

fn is_verification_artifact_cleanup(command: &str, env: &DetectionEnv) -> bool {
    let Some(argv) = shlex_split_posix(command) else {
        return false;
    };
    let [rm, force, operand] = argv.as_slice() else {
        return false;
    };
    if rm != "rm" || force != "-f" {
        return false;
    }
    let cwd = &env.runtime_protection.cwd;
    let temp_dir = realpath(&env.temp_dir.to_string_lossy(), cwd, env.os_family);
    let name = basename(operand, env.os_family);
    *operand == join(&temp_dir, name, env.os_family)
        && dirname(&realpath(operand, cwd, env.os_family), env.os_family) == temp_dir
        && VERIFY_ARTIFACT_RE.is_match(name)
}

fn word_may_run_curl_or_wget(word: &str) -> BudgetResult<bool> {
    let deob = deobfuscate_shell_word_for_detection(word)?;
    let n1 = basename_posix(&deob);
    let n2 = word.rsplit(['/', '\\']).next().unwrap_or(word);
    for name in [n1, n2] {
        let lower = name.to_lowercase();
        let trimmed = lower.strip_suffix(".exe").unwrap_or(&lower);
        if trimmed == "curl" || trimmed == "wget" {
            return Ok(true);
        }
        if name.contains(['*', '?', '[']) {
            for tool in ["curl", "wget", "curl.exe", "wget.exe"] {
                if fnmatchcase(tool, &lower) {
                    return Ok(true);
                }
            }
        }
    }
    let unquoted = word.trim_start_matches(['\'', '"']);
    if unquoted.starts_with(['$', '`']) {
        return Ok(true);
    }
    Ok(!unquoted.starts_with('-')
        && !is_env_assignment(word)
        && (word.contains('$') || word.contains('`')))
}

fn upload_flag_owner_ranges(command: &str) -> BudgetResult<(Vec<usize>, Vec<usize>)> {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for span in iter_shell_command_word_spans(command) {
        let (start, _, _) = span?;
        let end = start + shell_command_segment(command, start)?.len();
        let mut pos = start;
        while pos < end {
            let word_at = skip_shell_whitespace(command, pos);
            if let Some(redirect) = SHELL_REDIRECTION_RE.match_at(command, word_at) {
                pos = read_shell_word(command, redirect.place(0).end)?.1;
                continue;
            }
            let (word_start, next_pos, word) = read_shell_word(command, pos)?;
            pos = next_pos;
            if word_start == pos {
                break;
            }
            if word_may_run_curl_or_wget(word)? {
                ranges.push((word_start, end));
                break;
            }
            if command[word_start..pos].contains(is_space) {
                ranges.push((word_start + 1, pos));
            }
        }
    }
    ranges.sort_unstable();
    let mut starts = Vec::new();
    let mut ends: Vec<usize> = Vec::new();
    for (rs, re) in ranges {
        if let Some(last_end) = ends.last_mut()
            && rs <= *last_end
        {
            *last_end = (*last_end).max(re);
        } else {
            starts.push(rs);
            ends.push(re);
        }
    }
    Ok((starts, ends))
}

fn upload_flag_owned_by_curl_or_wget(ranges: &(Vec<usize>, Vec<usize>), flag_start: usize) -> bool {
    let idx = ranges.0.partition_point(|&s| s <= flag_start);
    idx > 0 && flag_start < ranges.1[idx - 1]
}

fn quoted_text_is_executed(variant: &str, re: &LazyRe) -> BudgetResult<bool> {
    let mut prev_start: Option<usize> = None;
    for span in iter_shell_command_word_spans(variant) {
        let (start, _, word) = span?;
        let stage_start = prev_start.replace(start);
        let deob = deobfuscate_shell_word_for_detection(word)?;
        let lower = basename_posix(&deob).to_lowercase();
        let name = lower.strip_suffix(".exe").unwrap_or(&lower);
        if !PS_QUOTED_SCRIPT_LAUNCHERS.contains(&name) {
            continue;
        }
        let segment = lower_preserving_flags(&shell_command_segment(variant, start)?);
        if name == "cmd" && CMD_EXEC_FLAG_RE.match_at(&segment, 0).is_none() {
            continue;
        }
        if re.is_match(&segment) {
            return Ok(true);
        }
        // The body of a loop or condition comes after the words that follow it, so the word before this one can
        // stand later in the text. Its stage is then empty.
        let before = variant
            .get(stage_start.unwrap_or(0)..start)
            .unwrap_or("")
            .trim_end_matches(is_space);
        if matches!(name, "pwsh" | "powershell")
            && stage_start.is_some()
            && before.ends_with('|')
            && !before.ends_with("||")
            && re.is_match(&lower_preserving_flags(before))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn run_dangerous_matcher(
    rule: &DangerousRule,
    command_variant: &str,
    command_lower: &str,
    masked_lower: &mut Option<String>,
    env: &DetectionEnv,
) -> BudgetResult<bool> {
    let desc = rule.description;
    if QUOTE_MASKED_DANGEROUS_DESCRIPTIONS.contains(&desc) || desc == PS_PIPE_ALIAS_DESCRIPTION {
        if masked_lower.is_none() {
            *masked_lower = Some(lower_preserving_flags(&mask_quoted_prose(command_variant)?));
        }
        let masked = masked_lower.as_deref().unwrap_or(command_lower);
        let masked_hit = match &rule.matcher {
            DangerousMatcher::DownloadThenRun => DOWNLOAD_THEN_RUN.is_match(masked),
            DangerousMatcher::Regex(re) => re.is_match(masked),
            _ => false,
        };
        if masked_hit {
            return Ok(true);
        }
        if desc == PS_PIPE_ALIAS_DESCRIPTION
            && let DangerousMatcher::Regex(re) = &rule.matcher
            && re.is_match(command_lower)
            && quoted_text_is_executed(command_variant, re)?
        {
            return Ok(true);
        }
        return Ok(false);
    }
    if desc == CREDENTIAL_UPLOAD_DESCRIPTION
        && let DangerousMatcher::Regex(re) = &rule.matcher
    {
        let match_starts = re.starts(command_lower);
        if match_starts.is_empty() {
            return Ok(false);
        }
        let owner_ranges = upload_flag_owner_ranges(command_lower)?;
        return Ok(match_starts
            .into_iter()
            .any(|ms| upload_flag_owned_by_curl_or_wget(&owner_ranges, ms)));
    }
    match &rule.matcher {
        DangerousMatcher::Regex(re) => Ok(re.is_match(command_lower)),
        DangerousMatcher::PipeRemoteToShell => matches_pipe_remote_to_shell(command_lower),
        DangerousMatcher::WmicShadowDelete => matches_wmic_shadow_delete(command_lower),
        DangerousMatcher::SshRemotePower => matches_ssh_remote_power(command_lower, env),
        DangerousMatcher::DevSocketRedirect => matches_dev_socket_redirect(command_lower),
        DangerousMatcher::DownloadThenRun => Ok(DOWNLOAD_THEN_RUN.is_match(command_lower)),
    }
}

/// Gives the description of each dangerous match to `visit`, in the order of detection. `only` limits the scan to
/// these rules and leaves out the parser limit, the execution flags and the gateway splice, which are no content rule.
fn iter_dangerous_descriptions(
    command: &str,
    env: &DetectionEnv,
    only: Option<&[&str]>,
    visit: Visit<'_>,
) -> BudgetResult<()> {
    if command_parser_limit_exceeded(command) {
        if only.is_none() {
            visit(PARSER_LIMIT_DESCRIPTION)?;
        }
        return Ok(());
    }
    if is_verification_artifact_cleanup(command, env) {
        return Ok(());
    }
    if only.is_none() {
        let cleaned: String = command.replace('\0', "").nfkc().collect();
        for description in classify_osascript(&cleaned)? {
            visit(description)?;
        }
    }
    let capped = Cell::new(false);
    command_detection_variants(command, env, 0, Some(&capped), false, &mut |variant| {
        let command_lower = lower_preserving_flags(variant);
        let mut masked_lower: Option<String> = None;
        for rule in DANGEROUS_PATTERNS_COMPILED.iter() {
            if only.is_none_or(|only| only.contains(&rule.description))
                && run_dangerous_matcher(rule, variant, &command_lower, &mut masked_lower, env)?
            {
                visit(rule.description)?;
            }
        }
        Ok(())
    })?;
    if let Some(only) = only {
        if only.contains(&INVISIBLE_UNICODE_DESCRIPTION) && has_hidden_variation_selector(command) {
            visit(INVISIBLE_UNICODE_DESCRIPTION)?;
        }
        return Ok(());
    }
    if capped.get() {
        visit(PARSER_LIMIT_DESCRIPTION)?;
    }
    let normalized = normalize_command_for_detection(command, env);
    execution_flag_findings(&normalized, &mut |description, _| visit(description))?;
    if contains_gateway_lifecycle_command(
        command,
        env.current_profile.as_deref(),
        &env.host_interpreter_name,
    ) {
        visit(GATEWAY_LIFECYCLE_SPLICE_DESCRIPTION)?;
    }
    if has_hidden_variation_selector(command) {
        visit(INVISIBLE_UNICODE_DESCRIPTION)?;
    }
    Ok(())
}

/// Check dangerous patterns -> `(is_dangerous, pattern_key, description)` for the first match.
#[must_use]
pub fn detect_dangerous_command(
    command: &str,
    env: &DetectionEnv,
) -> (bool, Option<String>, Option<String>) {
    let scanned = with_parser_budget(command, || {
        first(
            |visit| iter_dangerous_descriptions(command, env, None, visit),
            |description| Ok(Some(description.to_owned())),
        )
    });
    let mut description = match scanned {
        Ok(found) => found,
        Err(Halt::Nesting) => Some(PARSER_LIMIT_DESCRIPTION.to_owned()),
        Err(Halt::Budget | Halt::Answered) => Some(SCAN_INCOMPLETE_DESCRIPTION.to_owned()),
    };
    if description.is_none() && hardline_scan_incomplete(command, env) {
        description = Some(SCAN_INCOMPLETE_DESCRIPTION.to_owned());
    }
    match description {
        Some(key) => {
            let shown = display_approval_description(&key);
            (true, Some(key), Some(shown))
        }
        None => (false, None, None),
    }
}

/// Converts an internal Hermes pattern key (preserved for `command_allowlist` compatibility in
/// `config.yaml`) into the user-facing ferrmes approval description, leaving lowercase `hermes`
/// command hints untouched.
fn display_approval_description(key: &str) -> String {
    match key {
        "access to Hermes secrets (Windows path)" => {
            "access to ferrmes secrets (Windows path)".to_owned()
        }
        "delete/move/wipe Hermes home or session store" => {
            "delete/move/wipe ferrmes home or session store".to_owned()
        }
        "overwrite Hermes session/credential store" => {
            "overwrite ferrmes session/credential store".to_owned()
        }
        "modify Hermes session store via sqlite3" => {
            "modify ferrmes session store via sqlite3".to_owned()
        }
        "in-place edit of Hermes config/env" => "in-place edit of ferrmes config/env".to_owned(),
        "in-place edit of Hermes config/env (long flag)" => {
            "in-place edit of ferrmes config/env (long flag)".to_owned()
        }
        "in-place edit of Hermes config/env (perl/ruby)" => {
            "in-place edit of ferrmes config/env (perl/ruby)".to_owned()
        }
        other => other.to_owned(),
    }
}

/// Pattern keys of every content-level rule (`CONTENT_RULE_DESCRIPTIONS`) the command matches.
#[must_use]
pub fn detect_content_rule_keys(command: &str, env: &DetectionEnv) -> Vec<String> {
    let mut keys = IndexSet::new();
    let scanned = with_parser_budget(command, || {
        iter_dangerous_descriptions(command, env, Some(CONTENT_RULE_DESCRIPTIONS), &mut |key| {
            keys.insert(key.to_owned());
            Ok(())
        })
    });
    // The hardline scan of a command that is too much for the budget ran out of it too, and the gate then asks for
    // the whole command.
    if scanned.is_err() {
        keys.clear();
    }
    keys.into_iter().collect()
}
