//! Supervised gateway lifecycle guard for the terminal tool.
//!
//! Ported from `cron/lifecycle_guard.py`, `cron/script_reader.py`,
//! `tools/terminal_tool_guards.py::gateway_lifecycle_block`,
//! `gateway/systemd_scope.py::_is_supervised_gateway_process`, and `gateway/restart.py` of
//! Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::FileTypeExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use serde_json::Value;

use crate::heredoc::{hide_harmless_bodies, hide_harmless_bodies_strict, iter_heredoc_bodies};
use crate::host::Host;
use crate::paths::real;
use crate::text::{Pattern, python_strip, shlex_tokens};

const MAX_REFERENCED_SCRIPT_BYTES: usize = 1024 * 1024;
const MAX_REFERENCED_SCRIPT_DEPTH: usize = 8;
const MAX_LIFECYCLE_SCAN_BYTES: usize = MAX_REFERENCED_SCRIPT_BYTES;
const MAX_LIFECYCLE_SCAN_LINES: usize = 16_384;
const MAX_LIFECYCLE_SCAN_LINE_BYTES: usize = 64 * 1024;
const MAX_LIFECYCLE_SCAN_PATHS: usize = 1024;
const MAX_PREFIX_PEELS: usize = 8;
const BINARY_SNIFF_BYTES: usize = 4096;
const WORKER_TIMEOUT: Duration = Duration::from_secs(5);
const BINARY_MAGICS: &[&[u8]] = &[
    b"\x7fELF",          // ELF: Linux/BSD executables and shared objects
    b"\xfe\xed\xfa\xce", // Mach-O 32-bit
    b"\xfe\xed\xfa\xcf", // Mach-O 64-bit
    b"\xce\xfa\xed\xfe", // Mach-O 32-bit, byte-swapped
    b"\xcf\xfa\xed\xfe", // Mach-O 64-bit, byte-swapped
    b"\xca\xfe\xba\xbe", // Mach-O universal ("fat") binary
    b"MZ",               // PE/COFF: Windows .exe/.dll
    b"!<arch>",          // static archive (.a)
    b"\x1f\x8b",         // gzip
    b"PK\x03\x04",       // zip (also .jar/.whl/.egg)
];
const BINARY_MAGICS_MAX_LEN: usize = 7;

const HOST_INTERPRETER_KILL_REJECTION: &str = "Blocked: this command kills every process whose \
    image/name matches the Python interpreter, which is the process hosting this gateway (and \
    this command). Stop only the process you own instead: process(action=\"kill\", \
    session_id=\"proc_…\") for a background job ferrmes started, or kill/taskkill by its explicit \
    PID.";

const LAUNCHCTL_SUBMIT_REJECTION: &str = "Blocked: launchctl submit/bootstrap is restricted \
    inside a supervised gateway regardless of the job label, to prevent indirect gateway restart \
    loops. This guard does not inspect the job's KeepAlive settings or determine whether it is \
    independent of ferrmes. Perform authorized LaunchAgent maintenance from a separate shell \
    outside the gateway, not by switching launchctl verbs to bypass this rejection.";

const DEFAULT_LIFECYCLE_REJECTION: &str = "Blocked: command or referenced script cannot restart, \
    stop, or uninstall the gateway from inside the gateway process. The gateway would kill this \
    command before it could complete (SIGTERM propagates to child processes). Run \
    `hermes gateway restart` from a separate shell outside the running gateway.";

static GATEWAY_LIFECYCLE_PATTERN: Pattern = Pattern::new(concat!(
    r"(?i)",
    r"(?:(?:^|[^/\w.\-])hermes(?:\.(?:exe|cmd|bat|com|ps1))?\s+gateway\s+(?:restart|stop|uninstall)\b)",
    r"|(?:launchctl\s+(?:kickstart|unload|load|stop|restart|submit|bootstrap|bootout|remove|disable)\b[^\n]*\bhermes[.\-]?gateway)",
    r"|(?:systemctl\s+(?:-\S+\s+)*(?:restart|stop|start)\b[^\n]*\bhermes[.\-]?gateway)",
    r"|(?:\b(?:p?kill|taskkill|stop-process)\b[^\n]*\bhermes\b[^\n]*\bgateway)",
    r"|(?:\b(?:p?kill|taskkill|stop-process)\b[^\n]*\bgateway\b[^\n]*\bhermes)",
));

static LAUNCHCTL_LIFECYCLE_VERBS_RE: Pattern = Pattern::new(
    r"(?i)\blaunchctl\s+(?:kickstart|unload|load|stop|restart|bootout|kill|disable|remove)\b",
);
static HERMES_GATEWAY_LABEL_RE: Pattern = Pattern::new(r"(?i)\bhermes[.\-]?gateway\b");
static SHELL_LINE_CONTINUATION: Pattern = Pattern::new(r"\\\r?\n[ \t]*");
static ARGV_LIST_PUNCTUATION: Pattern = Pattern::new(r"[\[\],]+");
static INTERPRETER_IMAGE_RE: Pattern = Pattern::new(r"^pythonw?(?:\d+(?:\.\d+)*)?(?:\.exe)?$");
static ERE_TAIL: Pattern = Pattern::new(r"[.*+?\\\[\](){}|].*$");
static ERE_WILDCARD_ONLY: Pattern = Pattern::new(r"^[.*+?$\s]*$");
static KILL_VERB_RE: Pattern = Pattern::new(r"(?i)\b(?:kill|taskkill|stop-process)\b");
static GATEWAY_CMDLINE_TOKEN_RE: Pattern =
    Pattern::new(r"(?i)hermes_cli|\bhermes\b[^\n]*\bgateway\b|\bgateway\b[^\n]*\bhermes\b");
static TASKKILL_FI_RE: Pattern = Pattern::new(r#"(?i)^\s*['"]?imagename\s+eq\s+(\S+)"#);
static DOT_COMMAND_ARGUMENT: Pattern = Pattern::new(r"^\.[A-Za-z]");
static PIPE_TO_INTERPRETER: Pattern =
    Pattern::new(r"\|\s*&?\s*(?:sudo\s+)?(?:sh|bash|dash|ksh|zsh|xargs|eval|source)\b");
static ENV_ASSIGNMENT: Pattern = Pattern::new(r"^[A-Za-z_][A-Za-z0-9_]*=");
static REDIRECT_OPERATOR_RE: Pattern = Pattern::new(r"^\d*(?:<<<|<<-|<<|<>|>>|>\||<|>)");
static WHATIF_PREVIEW_DISQUALIFIER_RE: Pattern =
    Pattern::new(r"(?i)[^\S \t]|[;|&{}()@$#`,%\\<>\u{2010}-\u{201f}]|--|powershell|pwsh");
static WHATIF_BOUND_RE: Pattern = Pattern::new(r"(?i)-(?:wh[a-z]*|wi):");
static PID_SCAN_SUBSTITUTION_RE: Pattern = Pattern::new(r"`([^`]*)`|\$\(([^()]*)\)");
static NON_SHELL_INTERPRETER_RE: Pattern =
    Pattern::new(r"^(?:node(?:js)?|deno|bun|tsx|ts-node|python[\d.]*|pypy[\d.]*)$");
static PROFILE_ID_RE: Pattern = Pattern::new(r"^[a-z0-9][a-z0-9_-]{0,63}$");
static COMMA_SPACES_RE: Pattern = Pattern::new(r"\s*,\s*");

const NAME_KILLERS: &[&str] = &["pkill", "killall", "taskkill", "stop-process"];
const NAME_ENUMERATORS: &[&str] = &["pgrep", "pidof", "get-process"];
const SHELL_EXECUTABLES: &[&str] = &["sh", "bash", "dash", "ksh", "zsh"];
const SHELL_OPTIONS_WITH_VALUES: &[&str] = &["-O", "+O", "-o", "+o"];
const SHELL_COMMAND_FLAGS: &[&str] = &["-c", "--command"];
const DATA_SINK_EXECUTABLES: &[&str] = &[
    "grep",
    "egrep",
    "fgrep",
    "rg",
    "ag",
    "ack",
    "journalctl",
    "sqlite3",
    "psql",
];
const UNSAFE_DATA_ARG_MARKERS: &[&str] = &["`", "$(", "<(", ">(", "\\!"];
const CLOUD_PLACEHOLDER_MARKERS: &[&str] = &["Mobile Documents", "CloudStorage"];
const TRANSPARENT_COMMAND_PREFIXES: &[&str] = &[
    "sudo",
    "doas",
    "env",
    "nohup",
    "setsid",
    "nice",
    "ionice",
    "stdbuf",
    "timeout",
    "exec",
    "command",
    "builtin",
    "eatmydata",
    "pkexec",
    "su",
    "runuser",
    "setpriv",
    "systemd-run",
    "nsenter",
    "unshare",
];
const PID_SCAN_SYNTAX_PREFIXES: &[&str] = &[
    "then", "do", "else", "elif", "if", "while", "until", "!", "{", "time",
];
const KILL_LISTING_OPTIONS: &[&str] = &["-l", "-L", "--list", "--table"];
const KILL_SIGNAL_VALUE_OPTIONS: &[&str] = &["-s", "-n", "--signal"];
const STOP_PROCESS_VALUE_PARAMS: &[&str] = &["-id", "-name", "-n", "-processname", "-inputobject"];
const WHATIF_SWITCHES: &[&str] = &["-whatif", "-wi", "-whatif:$true", "-wi:$true"];
const STOP_PROCESS_SWITCHES: &[&str] = &[
    "-whatif",
    "-wi",
    "-whatif:$true",
    "-wi:$true",
    "-force",
    "-passthru",
    "-confirm",
    "-cf",
    "-verbose",
    "-vb",
    "-debug",
    "-db",
];
const WHATIF_PREVIEW_COMMANDS: &[&str] = &["stop-process", "spps", "kill"];
const ENV_OPTIONS_WITH_VALUES: &[&str] = &["-u", "--unset", "-C", "--chdir"];
const ENV_FLAGS: &[&str] = &[
    "-",
    "-i",
    "--ignore-environment",
    "-0",
    "--null",
    "-S",
    "--split-string",
    "-v",
    "--debug",
];
const SHELL_SUFFIXES: &[&str] = &["sh", "bash", "zsh", "ksh"];
const NON_SHELL_SUFFIXES: &[&str] = &[
    "js", "mjs", "cjs", "jsx", "ts", "mts", "cts", "tsx", "json", "map", "py", "pyi", "pyw",
];

const CHECKED_AS_MENTION: u8 = 0;
const CHECKED_AS_SOFT: u8 = 1;
const CHECKED_AS_RUN: u8 = 2;
const CHECKED_AS_SHELL: u8 = 3;

// --- supervised gateway detection & profile identity ------------------------------------------

fn hermes_home(host: &Host) -> PathBuf {
    host.variable("HERMES_HOME")
        .filter(|value| !python_strip(value).is_empty())
        .map_or_else(
            || host.hermes_home.clone(),
            |value| host.expand_all(python_strip(&value)),
        )
}

fn launchd_job_label(host: &Host) -> Option<String> {
    for var in ["XPC_SERVICE_NAME", "HERMES_LAUNCHD_LABEL"] {
        if let Some(val) = host.variable(var) {
            let trimmed = python_strip(&val);
            if trimmed.starts_with("ai.hermes") {
                return Some(trimmed.to_owned());
            }
        }
    }
    None
}

fn is_supervised_gateway_launch(host: &Host) -> bool {
    if host
        .variable("HERMES_SUPERVISED_CHILD")
        .is_some_and(|v| !v.is_empty())
    {
        return true;
    }
    let has_nonempty = |name: &str| host.variable(name).is_some_and(|v| !v.is_empty());
    let xpc = host.variable("XPC_SERVICE_NAME").unwrap_or_default();
    has_nonempty("INVOCATION_ID")
        || has_nonempty("HERMES_S6_SUPERVISED_CHILD")
        || (!xpc.is_empty() && xpc != "0")
        || launchd_job_label(host).is_some()
        || host.is_on("HERMES_GATEWAY_EXTERNAL_SUPERVISOR")
}

fn parse_pid_file(path: &Path) -> Option<u32> {
    let text = fs::read_to_string(path).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(trimmed) {
        return map
            .get("pid")
            .and_then(Value::as_u64)
            .and_then(|pid| u32::try_from(pid).ok());
    }
    trimmed.parse::<u32>().ok()
}

fn running_gateway_pid(host: &Host) -> Option<u32> {
    let home = hermes_home(host);
    parse_pid_file(&home.join("gateway.pid")).or_else(|| parse_pid_file(&home.join("gateway.lock")))
}

/// Whether this process is the live, supervised Hermes gateway itself
/// (`gateway/systemd_scope.py::_is_supervised_gateway_process`).
pub(crate) fn is_supervised_gateway_process(host: &Host) -> bool {
    if host.variable("_HERMES_GATEWAY").as_deref() != Some("1") {
        return false;
    }
    if !is_supervised_gateway_launch(host) {
        return false;
    }
    running_gateway_pid(host) == Some(std::process::id())
}

fn current_profile_name(host: &Host) -> Option<String> {
    for env_name in ["HERMES_PROFILE_NAME", "HERMES_PROFILE"] {
        if let Some(val) = host.variable(env_name) {
            let trimmed = python_strip(&val);
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    let resolved = real(&hermes_home(host));
    let user_home = host.user_home()?;
    let default_home = real(&user_home.join(".hermes"));
    if resolved == default_home {
        return Some("default".to_owned());
    }
    let profiles_root = real(&user_home.join(".hermes/profiles"));
    if let Ok(rel) = resolved.strip_prefix(&profiles_root) {
        let parts: Vec<_> = rel.components().collect();
        if parts.len() == 1
            && let Component::Normal(name) = parts[0]
        {
            let name = name.to_string_lossy();
            if PROFILE_ID_RE.is_match(&name) {
                return Some(name.into_owned());
            }
        }
    }
    Some("custom".to_owned())
}

fn named_profile_is_current(host: &Host, named: &str) -> bool {
    let Some(current) = current_profile_name(host) else {
        return false;
    };
    let clean = named.trim().trim_matches(['"', '\'']);
    !clean.is_empty() && clean.to_lowercase() == current.trim().to_lowercase()
}

// --- host interpreter kill (Branch E) ---------------------------------------------------------

fn killer_value_options(name: &str) -> &'static [&'static str] {
    match name {
        "pkill" | "pgrep" => &[
            "-g",
            "--pgroup",
            "-G",
            "--group",
            "-P",
            "--parent",
            "-s",
            "--session",
            "-t",
            "--terminal",
            "-u",
            "--euid",
            "-U",
            "--uid",
            "-F",
            "--pidfile",
            "--ns",
            "--nslist",
            "-d",
            "--delimiter",
            "--signal",
            "-O",
            "--older",
            "-r",
            "--runstates",
            "--cgroup",
            "-A",
            "--ignore-ancestors",
        ],
        "killall" => &[
            "-s",
            "--signal",
            "-u",
            "--user",
            "-o",
            "--older-than",
            "-y",
            "--younger-than",
            "-n",
            "--ns",
            "-Z",
            "--context",
        ],
        "pidof" => &["-o", "--omit-pid", "-S", "--separator"],
        _ => &[],
    }
}

fn host_interpreter_name() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.file_name().map(|n| n.to_string_lossy().to_lowercase()))
            .unwrap_or_default()
    })
}

fn is_interpreter_image_for(value: &str, substring: bool, host_name: &str) -> bool {
    let lower = value.trim().trim_matches(['"', '\'']).to_lowercase();
    let name = lower.strip_suffix(".exe").unwrap_or(&lower);
    if name.is_empty() {
        return false;
    }
    if name.ends_with('*') {
        let prefix = name.trim_end_matches('*');
        return "python".starts_with(prefix)
            || (!host_name.is_empty() && host_name.starts_with(prefix));
    }
    let host_stem = host_name.strip_suffix(".exe").unwrap_or(host_name);
    if INTERPRETER_IMAGE_RE.is_match(name) || (!host_stem.is_empty() && name == host_stem) {
        return true;
    }
    substring && name.len() >= 2 && "python".starts_with(name)
}

fn pattern_reaches_host_interpreter(
    pattern: &str,
    full_cmdline: bool,
    exact: bool,
    host_name: &str,
) -> bool {
    let core = pattern
        .trim()
        .trim_matches(['"', '\''])
        .trim_start_matches('^');
    let core = core.strip_suffix('$').unwrap_or(core);
    let (mut head, mut rest) = if full_cmdline {
        match core.split_once(' ') {
            Some((h, r)) => (h.to_owned(), r.to_owned()),
            None => (core.to_owned(), String::new()),
        }
    } else {
        (core.to_owned(), String::new())
    };
    if !is_interpreter_image_for(&head, !exact, host_name)
        && let Some(m) = ERE_TAIL.get().and_then(|re| re.find(&head))
    {
        let tail = head[m.start()..].to_owned();
        head.truncate(m.start());
        rest = format!("{tail} {rest}");
    }
    if !is_interpreter_image_for(&head, !exact, host_name) {
        return full_cmdline && GATEWAY_CMDLINE_TOKEN_RE.is_match(core);
    }
    rest.trim().is_empty()
        || ERE_WILDCARD_ONLY.is_match(&rest)
        || rest.to_lowercase().contains("hermes")
}

fn killer_targets_host_interpreter(name: &str, args: &[String], host_name: &str) -> bool {
    if matches!(name, "pkill" | "pgrep" | "killall" | "pidof") {
        let has_re_or_exact = args
            .iter()
            .any(|t| matches!(t.as_str(), "-r" | "--regexp" | "-x" | "--exact"));
        let exact = name == "pidof" || ((name == "killall") != has_re_or_exact);
        let full_cmdline = matches!(name, "pkill" | "pgrep")
            && args.iter().any(|t| matches!(t.as_str(), "-f" | "--full"));
        let val_opts = killer_value_options(name);
        let mut operands = Vec::new();
        let mut pos = 0;
        while pos < args.len() {
            let tok = args[pos].as_str();
            if tok == "--" {
                operands.extend(args[pos + 1..].iter().map(String::as_str));
                break;
            }
            if val_opts.contains(&tok) {
                pos += 2;
                continue;
            }
            if !tok.starts_with('-') {
                operands.push(tok);
            }
            pos += 1;
        }
        return operands
            .into_iter()
            .any(|op| pattern_reaches_host_interpreter(op, full_cmdline, exact, host_name));
    }
    if name == "taskkill" {
        for pair in args.windows(2) {
            let option = pair[0].to_lowercase();
            let option = option.trim_start_matches(['/', '-']);
            let value = &pair[1];
            if option == "im" && is_interpreter_image_for(value, false, host_name) {
                return true;
            }
            if option == "fi"
                && let Some(caps) = TASKKILL_FI_RE.get().and_then(|re| re.captures(value))
                && let Some(img) = caps.get(1)
                && is_interpreter_image_for(img.as_str(), false, host_name)
            {
                return true;
            }
        }
        return false;
    }
    let mut values: Vec<&str> = Vec::new();
    for (pos, tok) in args.iter().enumerate() {
        let (opt, inline) = match tok.split_once(':') {
            Some((o, v)) => (o, Some(v)),
            None => (tok.as_str(), None),
        };
        if matches!(opt.to_lowercase().as_str(), "-name" | "-processname" | "-n") {
            if let Some(v) = inline {
                values.push(v);
            } else if let Some(next) = args.get(pos + 1) {
                values.push(next.as_str());
            }
        } else if name == "get-process"
            && !tok.starts_with('-')
            && (pos == 0 || !args[pos - 1].starts_with('-'))
        {
            values.push(tok.as_str());
        }
    }
    values
        .into_iter()
        .flat_map(|v| v.split(','))
        .any(|part| is_interpreter_image_for(part, false, host_name))
}

fn segment_names_host_interpreter(tokens: &[String], killers: &[&str], host_name: &str) -> bool {
    let mut candidates = Vec::new();
    if let Some(idx) = executed_command_index(tokens) {
        candidates.push(idx);
    }
    for (i, tok) in tokens.iter().enumerate() {
        let exe = executable_name(tok).to_lowercase();
        let exe = exe.strip_suffix(".exe").unwrap_or(&exe);
        if killers.contains(&exe) {
            candidates.push(i);
        }
    }
    for pos in candidates {
        let exe = executable_name(&tokens[pos]).to_lowercase();
        let exe = exe.strip_suffix(".exe").unwrap_or(&exe);
        if killers.contains(&exe)
            && killer_targets_host_interpreter(exe, &tokens[pos + 1..], host_name)
        {
            return true;
        }
    }
    false
}

fn contains_host_interpreter_kill_for(text: &str, host_name: &str) -> bool {
    let normalized = SHELL_LINE_CONTINUATION.replace_all(text, " ");
    let kill_verb_present = KILL_VERB_RE.is_match(&normalized);
    for segment in iter_command_segments(&normalized) {
        let joined = segment.join(" ");
        let stripped = ARGV_LIST_PUNCTUATION.replace_all(&joined, " ");
        let variants: Vec<Vec<String>> = if stripped == joined {
            vec![segment]
        } else {
            vec![
                segment,
                stripped.split_whitespace().map(str::to_owned).collect(),
            ]
        };
        for tokens in &variants {
            if segment_names_host_interpreter(tokens, NAME_KILLERS, host_name) {
                return true;
            }
            if kill_verb_present
                && segment_names_host_interpreter(tokens, NAME_ENUMERATORS, host_name)
            {
                return true;
            }
        }
    }
    false
}

pub(crate) fn contains_host_interpreter_kill(text: &str) -> bool {
    contains_host_interpreter_kill_for(text, host_interpreter_name())
}

// --- direct string scans ----------------------------------------------------------------------

/// Matches `hermes [flags] (-p|--profile[=]) <name> [flags] gateway (restart|stop)`.
fn profile_flag_lifecycle_target(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let mut search_from = 0;
    while let Some(rel) = lower[search_from..].find("hermes") {
        let pos = search_from + rel;
        search_from = pos + 6;
        let after = &text[pos + 6..];
        let Some(first_ch) = after.chars().next() else {
            continue;
        };
        if !first_ch.is_whitespace() {
            continue;
        }
        if let Some(profile) = match_profile_flag_words(after.split_whitespace()) {
            return Some(profile);
        }
    }
    None
}

fn match_profile_flag_words<'a>(words: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut iter = words.peekable();
    let mut profile: Option<String> = None;
    while let Some(w) = iter.next() {
        let wl = w.to_lowercase();
        if wl == "gateway" {
            if let Some(sub) = iter.next() {
                let sub_l = sub.to_lowercase();
                if sub_l.starts_with("restart") || sub_l.starts_with("stop") {
                    return profile;
                }
            }
            return None;
        }
        if !w.starts_with('-') {
            return None;
        }
        if let Some(val) = wl.strip_prefix("--profile=") {
            if val.is_empty() {
                return None;
            }
            let orig_val = &w["--profile=".len()..];
            profile = Some(orig_val.to_owned());
            continue;
        }
        if matches!(wl.as_str(), "-p" | "--profile") {
            let val = iter.next()?;
            profile = Some(val.to_owned());
            continue;
        }
        // Generic flag: consumes next token only if next is not a flag and not `gateway`.
        if let Some(&next) = iter.peek()
            && !next.starts_with('-')
            && next.to_lowercase() != "gateway"
        {
            let _ = iter.next();
        }
    }
    None
}

fn contains_launchctl_gateway_lifecycle(normalized: &str) -> bool {
    LAUNCHCTL_LIFECYCLE_VERBS_RE.is_match(normalized)
        && HERMES_GATEWAY_LABEL_RE.is_match(normalized)
}

pub(crate) fn contains_gateway_lifecycle_command(host: &Host, text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    let masked = hide_harmless_bodies_strict(text);
    let normalized = SHELL_LINE_CONTINUATION.replace_all(&masked, " ");
    if GATEWAY_LIFECYCLE_PATTERN.is_match(&normalized) {
        return true;
    }
    if let Some(named) = profile_flag_lifecycle_target(&normalized)
        && named_profile_is_current(host, &named)
    {
        return true;
    }
    for segment in iter_command_segments(&normalized) {
        let joined = segment.join(" ");
        if !joined.is_empty() && GATEWAY_LIFECYCLE_PATTERN.is_match(&joined) {
            return true;
        }
        let stripped = ARGV_LIST_PUNCTUATION.replace_all(&joined, " ");
        if stripped != joined && GATEWAY_LIFECYCLE_PATTERN.is_match(&stripped) {
            return true;
        }
    }
    contains_launchctl_gateway_lifecycle(&normalized) || contains_host_interpreter_kill(&normalized)
}

// --- scan budget ------------------------------------------------------------------------------

struct LifecycleScanBudget {
    bytes_remaining: usize,
    lines_remaining: usize,
    paths_remaining: usize,
    refusal: Option<String>,
    scanned_bodies: BTreeSet<String>,
    read_texts: BTreeMap<PathBuf, String>,
    accepted_texts: BTreeSet<String>,
    body_levels: BTreeMap<(PathBuf, String), u8>,
}

impl LifecycleScanBudget {
    fn new() -> Self {
        Self {
            bytes_remaining: MAX_LIFECYCLE_SCAN_BYTES,
            lines_remaining: MAX_LIFECYCLE_SCAN_LINES,
            paths_remaining: MAX_LIFECYCLE_SCAN_PATHS,
            refusal: None,
            scanned_bodies: BTreeSet::new(),
            read_texts: BTreeMap::new(),
            accepted_texts: BTreeSet::new(),
            body_levels: BTreeMap::new(),
        }
    }

    fn charge_text(&mut self, text: &str, written_body: bool, rescan: bool) -> bool {
        let mut written = written_body;
        if rescan {
            if !self.accepted_texts.contains(text) {
                return false;
            }
            written = true;
        }
        if written && !self.scanned_bodies.contains(text) {
            self.scanned_bodies.insert(text.to_owned());
            return true;
        }
        let encoded = text.len();
        if encoded > self.bytes_remaining {
            return false;
        }
        let lines = text.bytes().filter(|b| *b == b'\n').count() + 1;
        if lines > self.lines_remaining {
            return false;
        }
        let longest = text.split('\n').map(str::len).max().unwrap_or(0);
        if longest > MAX_LIFECYCLE_SCAN_LINE_BYTES {
            return false;
        }
        self.bytes_remaining -= encoded;
        self.lines_remaining -= lines;
        if !written {
            self.accepted_texts.insert(text.to_owned());
        }
        true
    }

    fn charge_path(&mut self) -> bool {
        if self.paths_remaining == 0 {
            return false;
        }
        self.paths_remaining -= 1;
        true
    }
}

fn lifecycle_scan_root_within_budget(text: &str) -> bool {
    LifecycleScanBudget::new().charge_text(text, false, false)
}

fn budget_exhausted(budget: &mut LifecycleScanBudget, what: &str, depth: usize) -> bool {
    budget.refusal = Some(format!(
        "the scan budget was exhausted ({what} at depth {depth})"
    ));
    true
}

// --- shell tokenization & prefixes ------------------------------------------------------------

fn split_logical_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let (mut in_single, mut in_double, mut escape) = (false, false, false);
    for ch in text.chars() {
        if escape {
            escape = false;
            current.push(ch);
        } else if ch == '\\' {
            escape = true;
            current.push(ch);
        } else if ch == '\'' && !in_double {
            in_single = !in_single;
            current.push(ch);
        } else if ch == '"' && !in_single {
            in_double = !in_double;
            current.push(ch);
        } else if ch == '\n' && !in_single && !in_double {
            lines.push(std::mem::take(&mut current));
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn split_segments(tokens: Vec<String>, keep_controls: bool) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let mut segment = Vec::new();
    for token in tokens {
        if !token.is_empty() && token.bytes().all(|b| b";&|()".contains(&b)) {
            if !segment.is_empty() {
                out.push(std::mem::take(&mut segment));
            }
            if keep_controls {
                out.push(vec![token]);
            }
            continue;
        }
        segment.push(token);
    }
    if !segment.is_empty() {
        out.push(segment);
    }
    out
}

fn iter_command_segments(command: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let collapsed = command.replace("\\\n", "");
    for line in split_logical_lines(&collapsed) {
        if let Ok(tokens) = shlex_tokens(&line, ";&|()", true) {
            out.extend(split_segments(tokens, false));
        } else {
            for physical in line.lines() {
                if let Ok(tokens) = shlex_tokens(physical, ";&|()", true) {
                    out.extend(split_segments(tokens, false));
                }
            }
        }
    }
    out
}

fn executable_name(token: &str) -> &str {
    Path::new(token)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(token)
}

fn transparent_prefix_value_options(name: &str) -> &'static [&'static str] {
    match name {
        "sudo" => &[
            "-u", "-g", "-U", "-C", "-p", "-r", "-t", "-T", "--user", "--group", "--prompt",
        ],
        "doas" => &["-u", "-C"],
        "env" => &["-u", "--unset", "-S", "--split-string", "-C", "--chdir"],
        "nice" => &["-n", "--adjustment"],
        "ionice" => &["-c", "-n", "-p", "--class", "--classdata"],
        "stdbuf" => &["-i", "-o", "-e", "--input", "--output", "--error"],
        "timeout" => &["-s", "-k", "--signal", "--kill-after"],
        "pkexec" => &["--user"],
        "su" => &["-s", "--shell", "-g", "--group", "-G", "--supp-group"],
        "runuser" => &[
            "-u",
            "--user",
            "-s",
            "--shell",
            "-g",
            "--group",
            "-G",
            "--supp-group",
        ],
        "setpriv" => &[
            "--reuid",
            "--regid",
            "--groups",
            "--inh-caps",
            "--ambient-caps",
            "--bounding-set",
            "--selinux-label",
            "--apparmor-profile",
        ],
        "systemd-run" => &[
            "-u",
            "--unit",
            "-p",
            "--property",
            "-E",
            "--setenv",
            "--slice",
            "--description",
            "--uid",
            "--gid",
            "--on-calendar",
            "--service-type",
        ],
        "nsenter" => &[
            "-t", "--target", "-S", "--setuid", "-G", "--setgid", "-r", "--root", "-w", "--wd",
        ],
        "unshare" => &[
            "--map-user",
            "--map-group",
            "--setgroups",
            "-R",
            "--root",
            "-w",
            "--wd",
        ],
        _ => &[],
    }
}

fn string_command_options(name: &str) -> &'static [&'static str] {
    match name {
        "env" => &["-S", "--split-string"],
        "su" | "runuser" => &["-c", "--command"],
        _ => &[],
    }
}

fn peel_transparent_prefixes(segment: &[String], mut index: usize) -> usize {
    for _ in 0..MAX_PREFIX_PEELS {
        if index >= segment.len() {
            return index;
        }
        let name = executable_name(&segment[index]);
        if !TRANSPARENT_COMMAND_PREFIXES.contains(&name) {
            return index;
        }
        let value_options = transparent_prefix_value_options(name);
        index += 1;
        while index < segment.len() {
            let token = segment[index].as_str();
            if token == "--" {
                index += 1;
                break;
            }
            if value_options.contains(&token) {
                index += 2;
                continue;
            }
            if token.starts_with('-') || ENV_ASSIGNMENT.is_match(token) {
                index += 1;
                continue;
            }
            break;
        }
        if name == "timeout" && index < segment.len() && !segment[index].starts_with('-') {
            index += 1;
        }
    }
    index
}

fn command_token_index(segment: &[String]) -> Option<usize> {
    segment.iter().position(|t| !ENV_ASSIGNMENT.is_match(t))
}

fn executed_command_index(segment: &[String]) -> Option<usize> {
    let idx = command_token_index(segment)?;
    let peeled = peel_transparent_prefixes(segment, idx);
    (peeled < segment.len()).then_some(peeled)
}

pub(crate) fn contains_launchctl_submit_command(command: &str) -> bool {
    for segment in iter_command_segments(command) {
        if let Some(idx) = executed_command_index(&segment)
            && executable_name(&segment[idx]) == "launchctl"
            && let Some(sub) = segment.get(idx + 1)
            && matches!(sub.to_lowercase().as_str(), "submit" | "bootstrap")
        {
            return true;
        }
    }
    false
}

// --- data-sink exemption ----------------------------------------------------------------------

fn mask_data_sink_arguments(text: &str) -> String {
    let raw_lines: Vec<&str> = if text.is_empty() {
        vec![""]
    } else {
        text.lines().collect()
    };
    let mut lines_out = Vec::with_capacity(raw_lines.len());
    let mut changed = false;
    for line in raw_lines {
        if PIPE_TO_INTERPRETER.is_match(line) {
            lines_out.push(line.to_owned());
            continue;
        }
        let Ok(tokens) = shlex_tokens(line, ";&|()", true) else {
            lines_out.push(line.to_owned());
            continue;
        };
        let mut rebuilt = Vec::new();
        for seg in split_segments(tokens, true) {
            if let Some(idx) = command_token_index(&seg)
                && DATA_SINK_EXECUTABLES.contains(&executable_name(&seg[idx]))
            {
                let args = &seg[idx + 1..];
                let unsafe_arg = args.iter().any(|arg| {
                    DOT_COMMAND_ARGUMENT.is_match(arg)
                        || UNSAFE_DATA_ARG_MARKERS.iter().any(|m| arg.contains(m))
                });
                if !unsafe_arg {
                    changed = true;
                    rebuilt.extend(seg[..=idx].iter().cloned());
                    rebuilt.extend(std::iter::repeat_n("arg".to_owned(), args.len()));
                    continue;
                }
            }
            rebuilt.extend(seg);
        }
        lines_out.push(rebuilt.join(" "));
    }
    if changed {
        lines_out.join("\n")
    } else {
        text.to_owned()
    }
}

fn lifecycle_command_scan_with_data_exemption(host: &Host, text: &str) -> bool {
    if !contains_gateway_lifecycle_command(host, text) {
        return false;
    }
    let normalized = SHELL_LINE_CONTINUATION.replace_all(text, " ");
    contains_gateway_lifecycle_command(host, &mask_data_sink_arguments(&normalized))
}

fn direct_lifecycle_scan(host: &Host, command: &str) -> bool {
    lifecycle_command_scan_with_data_exemption(host, command)
        || contains_launchctl_submit_command(command)
}

// --- literal gateway PID kill check -----------------------------------------------------------

fn sigusr2_number_str() -> &'static str {
    static NUM: OnceLock<String> = OnceLock::new();
    NUM.get_or_init(|| (nix::sys::signal::Signal::SIGUSR2 as i32).to_string())
}

fn is_nonlethal_signal(spec: &str) -> bool {
    let upper = spec.to_uppercase();
    let stripped = upper.strip_prefix("SIG").unwrap_or(&upper);
    matches!(stripped, "0" | "USR2") || stripped == sigusr2_number_str()
}

fn is_nonlethal_signal_option(arg: &str) -> bool {
    if !arg.starts_with('-') {
        return false;
    }
    let after_signal = arg
        .strip_prefix("--signal=")
        .unwrap_or(arg)
        .trim_start_matches('-');
    if is_nonlethal_signal(after_signal) {
        return true;
    }
    if let Some(rest) = arg.strip_prefix("-s").or_else(|| arg.strip_prefix("-n")) {
        return is_nonlethal_signal(rest);
    }
    false
}

fn is_pid_operand(mut token: &str, pid: u32, group: bool) -> bool {
    if let Some(rest) = token.strip_prefix('+') {
        token = rest;
    } else if group && let Some(rest) = token.strip_prefix('-') {
        token = rest;
    }
    !token.is_empty()
        && token.bytes().all(|b| b.is_ascii_digit())
        && token.trim_start_matches('0') == pid.to_string()
}

fn kill_targets_pid(args: &[String], pid: u32) -> bool {
    let mut pos = 0;
    let mut signal_given = false;
    while pos < args.len() {
        let arg = args[pos].as_str();
        if arg == "--" {
            return args[pos + 1..].iter().any(|t| is_pid_operand(t, pid, true));
        }
        if KILL_LISTING_OPTIONS.contains(&arg) || (!signal_given && is_nonlethal_signal_option(arg))
        {
            return false;
        }
        if KILL_SIGNAL_VALUE_OPTIONS.contains(&arg) {
            let next = args.get(pos + 1).map_or("", String::as_str);
            if is_nonlethal_signal(next) {
                return false;
            }
            signal_given = true;
            pos += 2;
            continue;
        }
        if is_pid_operand(arg, pid, signal_given) {
            return true;
        }
        if let Some(m) = REDIRECT_OPERATOR_RE.get().and_then(|re| re.find(arg)) {
            pos += if m.end() == arg.len() { 2 } else { 1 };
            continue;
        }
        if !arg.starts_with('-') {
            return args[pos + 1..].iter().any(|t| is_pid_operand(t, pid, true));
        }
        signal_given = true;
        pos += 1;
    }
    false
}

fn preview_words(command: &str) -> Option<Vec<(String, bool)>> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut quoted = false;
    for ch in command.chars() {
        if quote.is_some() || !matches!(ch, ' ' | '\t') {
            if quote.is_none() && matches!(ch, '\'' | '"') {
                quote = Some(ch);
                quoted = true;
            } else if quote == Some(ch) {
                quote = None;
            }
            current.push(ch);
        } else if !current.is_empty() {
            words.push((std::mem::take(&mut current), quoted));
            quoted = false;
        }
    }
    if quote.is_some() {
        return None;
    }
    if !current.is_empty() {
        words.push((current, quoted));
    }
    Some(words)
}

fn is_stop_process_whatif_preview(command: &str) -> bool {
    let Some(words) = preview_words(command) else {
        return false;
    };
    let Some((first, first_quoted)) = words.first() else {
        return false;
    };
    if *first_quoted || !WHATIF_PREVIEW_COMMANDS.contains(&first.to_lowercase().as_str()) {
        return false;
    }
    for (word, _) in &words {
        if WHATIF_SWITCHES.contains(&word.to_lowercase().as_str()) {
            continue;
        }
        if WHATIF_BOUND_RE.is_match(word) || WHATIF_PREVIEW_DISQUALIFIER_RE.is_match(word) {
            return false;
        }
    }
    for pair in words.windows(2) {
        let prev = pair[0].0.to_lowercase();
        let (word, quoted) = &pair[1];
        let after_value_param = prev.starts_with('-')
            && (prev.ends_with(':')
                || (!prev.contains(':') && !STOP_PROCESS_SWITCHES.contains(&prev.as_str())));
        if !quoted && WHATIF_SWITCHES.contains(&word.to_lowercase().as_str()) && !after_value_param
        {
            return true;
        }
    }
    false
}

fn windows_killer_targets_pid(name: &str, args: &[String], pid: u32, whatif_preview: bool) -> bool {
    let rejoined = COMMA_SPACES_RE.replace_all(&args.join(" "), ",");
    let split_args: Vec<&str> = rejoined.split_whitespace().collect();
    let lowered: Vec<String> = split_args.iter().map(|a| a.to_lowercase()).collect();
    if name == "stop-process" && whatif_preview {
        return false;
    }
    if name == "taskkill" && lowered.iter().any(|a| a == "/s") {
        return false;
    }
    let flags: &[&str] = if name == "taskkill" {
        &["/pid", "-pid"]
    } else {
        &["-id"]
    };
    let mut values: Vec<&str> = Vec::new();
    let mut pos = 0;
    while pos < split_args.len() {
        let (flag, has_colon, inline) = match lowered[pos].split_once(':') {
            Some((f, v)) => (f, true, v),
            None => (lowered[pos].as_str(), false, ""),
        };
        if flags.contains(&flag) {
            if has_colon {
                values.push(inline);
            } else if let Some(next) = split_args.get(pos + 1) {
                values.push(next);
            }
        } else if name == "stop-process" && !lowered[pos].starts_with('-') {
            values.push(split_args[pos]);
        }
        if name == "stop-process" && STOP_PROCESS_VALUE_PARAMS.contains(&flag) && !has_colon {
            pos += 1;
        }
        pos += 1;
    }
    values
        .into_iter()
        .flat_map(|v| v.split(','))
        .any(|part| is_pid_operand(part, pid, false))
}

fn string_runner_payload(name: &str, args: &[String]) -> Option<String> {
    let flags: Option<&[&str]> = match name {
        "eval" => None,
        "powershell" | "pwsh" => Some(&["-c", "-command"]),
        "cmd" => Some(&["/c", "/k"]),
        _ => return None,
    };
    let Some(flags) = flags else {
        return Some(args.join(" "));
    };
    for (i, arg) in args.iter().enumerate() {
        if flags.contains(&arg.to_lowercase().as_str()) {
            return Some(args[i + 1..].join(" "));
        }
    }
    None
}

fn targets_gateway_pid(
    command: &str,
    gateway_pid: u32,
    depth: usize,
    rescan: &mut dyn FnMut(&str) -> bool,
) -> bool {
    let whatif_preview = depth == 0 && is_stop_process_whatif_preview(command);
    let masked = hide_harmless_bodies(command);
    if depth < MAX_REFERENCED_SCRIPT_DEPTH
        && let Some(re) = PID_SCAN_SUBSTITUTION_RE.get()
    {
        for caps in re.captures_iter(&masked) {
            let body = caps
                .get(1)
                .or_else(|| caps.get(2))
                .map_or("", |m| m.as_str());
            if targets_gateway_pid(body, gateway_pid, depth + 1, &mut |inner| {
                targets_gateway_pid(inner, gateway_pid, depth + 2, &mut |_| false)
            }) {
                return true;
            }
        }
    }
    for segment in iter_command_segments(&masked) {
        let mut offset = 0;
        while offset < segment.len() {
            let tok = segment[offset].as_str();
            if PID_SCAN_SYNTAX_PREFIXES.contains(&tok) {
                offset +=
                    if tok == "time" && segment.get(offset + 1).map(String::as_str) == Some("-p") {
                        2
                    } else {
                        1
                    };
            } else if let Some(m) = REDIRECT_OPERATOR_RE.get().and_then(|re| re.find(tok)) {
                offset += if m.end() == tok.len() { 2 } else { 1 };
            } else {
                break;
            }
        }
        let slice = &segment[offset..];
        let Some(idx) = executed_command_index(slice) else {
            continue;
        };
        let raw_name = executable_name(&slice[idx]).to_lowercase();
        let raw_name = raw_name.strip_suffix(".exe").unwrap_or(&raw_name);
        let name = if raw_name == "spps" {
            "stop-process"
        } else {
            raw_name
        };
        let args = &slice[idx + 1..];
        if name == "kill" && kill_targets_pid(args, gateway_pid) {
            return true;
        }
        if matches!(name, "taskkill" | "stop-process")
            && windows_killer_targets_pid(name, args, gateway_pid, whatif_preview)
        {
            return true;
        }
        if matches!(name, "eval" | "powershell" | "pwsh" | "cmd")
            && depth < MAX_REFERENCED_SCRIPT_DEPTH
            && let Some(payload) = string_runner_payload(name, args)
            && !payload.is_empty()
            && rescan(&payload)
        {
            return true;
        }
    }
    false
}

// --- referenced script discovery & reading ----------------------------------------------------

fn is_cloud_placeholder_path(path: &Path) -> bool {
    let parts: Vec<String> = path
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    parts
        .windows(2)
        .any(|w| w[0] == "Library" && CLOUD_PLACEHOLDER_MARKERS.contains(&w[1].as_str()))
}

fn on_cloud_path(path: &Path) -> bool {
    is_cloud_placeholder_path(path) || is_cloud_placeholder_path(&real(path))
}

fn resolve_candidate_path(host: &Host, candidate: &str, cwd: &str) -> Option<PathBuf> {
    if candidate.is_empty() || candidate.contains('\0') {
        return None;
    }
    let expanded = host.expand_user(candidate);
    if expanded.is_absolute() {
        Some(expanded)
    } else {
        Some(Path::new(cwd).join(expanded))
    }
}

fn iter_option_values(segment: &[String], start: usize, option: &str) -> Vec<String> {
    let mut out = Vec::new();
    let prefix = format!("{option}=");
    for pos in (start + 1)..segment.len() {
        let tok = segment[pos].as_str();
        if tok == option && pos + 1 < segment.len() {
            out.push(segment[pos + 1].clone());
        } else if let Some(val) = tok.strip_prefix(&prefix) {
            out.push(val.to_owned());
        }
    }
    out
}

fn references_at(
    host: &Host,
    segment: &[String],
    index: usize,
    cwd: &str,
    out: &mut Vec<(PathBuf, bool)>,
) {
    let Some(executable) = segment.get(index) else {
        return;
    };
    let name = executable_name(executable);
    if matches!(name, "." | "source") {
        if let Some(target) = segment.get(index + 1)
            && let Some(path) = resolve_candidate_path(host, target, cwd)
        {
            out.push((path, true));
        }
        return;
    }
    if SHELL_EXECUTABLES.contains(&name) {
        let args = &segment[index + 1..];
        let mut arg_idx = 0;
        while arg_idx < args.len() {
            let arg = args[arg_idx].as_str();
            if arg == "--" {
                arg_idx += 1;
                break;
            }
            if SHELL_COMMAND_FLAGS.contains(&arg) {
                break;
            }
            if SHELL_OPTIONS_WITH_VALUES.contains(&arg) {
                arg_idx += 2;
                continue;
            }
            if arg.starts_with('-') {
                arg_idx += 1;
                continue;
            }
            break;
        }
        if let Some(target) = args.get(arg_idx)
            && !SHELL_COMMAND_FLAGS.contains(&target.as_str())
            && let Some(path) = resolve_candidate_path(host, target, cwd)
        {
            out.push((path, true));
        }
        return;
    }
    let has_shell_suffix = Path::new(executable)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e, "sh" | "bash" | "zsh"));
    if !executable.trim_matches('/').is_empty()
        && (executable.contains('/') || has_shell_suffix)
        && let Some(path) = resolve_candidate_path(host, executable, cwd)
    {
        out.push((path, false));
    }
}

fn iter_referenced_shell_scripts(host: &Host, command: &str, cwd: &str) -> Vec<(PathBuf, bool)> {
    let mut out = Vec::new();
    for segment in iter_command_segments(command) {
        let Some(idx) = command_token_index(&segment) else {
            continue;
        };
        references_at(host, &segment, idx, cwd, &mut out);
        let peeled = peel_transparent_prefixes(&segment, idx);
        if peeled != idx {
            references_at(host, &segment, peeled, cwd, &mut out);
        }
    }
    out
}

fn iter_shell_command_payloads(command: &str) -> Vec<String> {
    let mut out = Vec::new();
    for segment in iter_command_segments(command) {
        let Some(idx) = command_token_index(&segment) else {
            continue;
        };
        for opt in string_command_options(executable_name(&segment[idx])) {
            out.extend(iter_option_values(&segment, idx, opt));
        }
        let Some(exec_idx) = executed_command_index(&segment) else {
            continue;
        };
        if !SHELL_EXECUTABLES.contains(&executable_name(&segment[exec_idx])) {
            continue;
        }
        let args = &segment[exec_idx + 1..];
        for pair in args.windows(2) {
            if SHELL_COMMAND_FLAGS.contains(&pair[0].as_str()) {
                out.push(pair[1].clone());
                break;
            }
        }
    }
    out
}

fn env_interpreter(words: &[&str]) -> String {
    let mut iter = words.iter();
    while let Some(&word) = iter.next() {
        if ENV_OPTIONS_WITH_VALUES.contains(&word) {
            let _ = iter.next();
        } else if word.starts_with('-') {
            if !ENV_FLAGS.contains(&word) {
                return String::new();
            }
        } else if !word.contains('=') {
            return executable_name(word).to_owned();
        }
    }
    String::new()
}

fn interpreter_is_shell(script_text: &str) -> bool {
    let Some(rest) = script_text.strip_prefix("#!") else {
        return true;
    };
    let line = rest.split('\n').next().unwrap_or(rest);
    let words: Vec<&str> = line.split_whitespace().collect();
    let mut interp = words
        .first()
        .map_or_else(String::new, |w| executable_name(w).to_owned());
    if interp == "env" {
        interp = env_interpreter(&words[1..]);
    }
    !NON_SHELL_INTERPRETER_RE.is_match(&interp)
}

fn soft_target_is_shell(path: &Path, text: &str, written: bool) -> bool {
    if text.starts_with("#!") {
        return interpreter_is_shell(text);
    }
    let suffix = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase);
    if let Some(ref ext) = suffix {
        if SHELL_SUFFIXES.contains(&ext.as_str()) {
            return true;
        }
        if NON_SHELL_SUFFIXES.contains(&ext.as_str()) {
            return false;
        }
    } else if written {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        false
    }
}

fn heredoc_write_targets(unit: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(tokens) = shlex_tokens(unit, ";&|()<>", true) else {
        return out;
    };
    for seg in split_segments(tokens, false) {
        let Some(idx) = executed_command_index(&seg) else {
            continue;
        };
        let exe = executable_name(&seg[idx]);
        if !matches!(exe, "cat" | "tee") {
            continue;
        }
        let mut operator: Option<&str> = None;
        for tok in &seg[idx + 1..] {
            if let Some(op) = operator.take() {
                if matches!(op, ">" | ">>" | ">|" | "&>" | "&>>") {
                    out.push(tok.clone());
                }
            } else if !tok.is_empty() && tok.bytes().all(|b| b"<>|&".contains(&b)) {
                operator = Some(tok.as_str());
            } else if exe == "tee" && !tok.starts_with('-') {
                out.push(tok.clone());
            }
        }
    }
    out
}

fn collect_heredoc_written_scripts(
    host: &Host,
    command: &str,
    cwd: &str,
    written: &mut BTreeMap<PathBuf, Vec<String>>,
) {
    for (unit, body) in iter_heredoc_bodies(command) {
        for target in heredoc_write_targets(&unit) {
            if let Some(path) = resolve_candidate_path(host, &target, cwd) {
                let resolved = real(&path);
                let bodies = written.entry(resolved).or_default();
                if !bodies.contains(&body) {
                    bodies.push(body.clone());
                }
            }
        }
    }
}

enum ScriptRead {
    Text(String),
    Skip,
    Unsafe(String),
    ReaderFailed(String),
}

fn has_binary_magic(data: &[u8]) -> bool {
    if data.starts_with(b"#!") {
        return false;
    }
    BINARY_MAGICS.iter().any(|magic| data.starts_with(magic))
}

fn is_live_gateway_sqlite(host: &Host, path: &Path) -> bool {
    let db_path = real(&hermes_home(host).join("state.db"));
    if !db_path.exists() {
        return false;
    }
    let resolved = real(path);
    if resolved == db_path {
        return true;
    }
    let resolved_bytes = resolved.as_os_str().as_bytes();
    for suffix in ["-wal", "-shm"] {
        if let Some(main) = resolved_bytes.strip_suffix(suffix.as_bytes())
            && Path::new(OsStr::from_bytes(main)) == db_path
        {
            return true;
        }
    }
    false
}

fn size_refusal(path: &Path) -> String {
    format!(
        "`{}` is larger than the scan can read (1 MiB per script, less when the command's scan \
         budget is nearly spent)",
        path.display()
    )
}

fn timeout_refusal(path: &Path, timeout: Duration) -> String {
    let secs = timeout.as_secs_f64();
    format!(
        "`{}` could not be read within the {secs} s scan time limit",
        path.display()
    )
}

fn head_program() -> &'static str {
    if Path::new("/usr/bin/head").is_file() {
        "/usr/bin/head"
    } else {
        "head"
    }
}

fn kill_and_reap(child: &mut Child) {
    drop(child.kill());
    drop(child.wait());
}

fn wait_for_exit(child: &mut Child, deadline: Instant) -> Option<std::process::ExitStatus> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    kill_and_reap(child);
                    return None;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(_) => {
                kill_and_reap(child);
                return None;
            }
        }
    }
}

fn read_child_stdout(
    child: &mut Child,
    path: &Path,
    meta_len: u64,
    limit: usize,
    timeout: Duration,
) -> ScriptRead {
    let Some(mut stdout) = child.stdout.take() else {
        kill_and_reap(child);
        return ScriptRead::ReaderFailed(format!(
            "`{}` could not be checked: the guard's reader process failed",
            path.display()
        ));
    };

    let deadline = Instant::now() + timeout;
    let mut buf = Vec::new();
    let mut chunk = [0_u8; 4096];
    let mut size_checked = false;

    loop {
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            kill_and_reap(child);
            return ScriptRead::ReaderFailed(timeout_refusal(path, timeout));
        };
        let Ok(ts) = Timespec::try_from(remaining) else {
            kill_and_reap(child);
            return ScriptRead::ReaderFailed(timeout_refusal(path, timeout));
        };
        match poll(&mut [PollFd::new(&stdout, PollFlags::IN)], Some(&ts)) {
            Ok(0) => {
                kill_and_reap(child);
                return ScriptRead::ReaderFailed(timeout_refusal(path, timeout));
            }
            Ok(_) => {}
            Err(rustix::io::Errno::INTR) => continue,
            Err(_) => {
                kill_and_reap(child);
                return ScriptRead::ReaderFailed(format!(
                    "`{}` could not be checked: the guard's reader process failed",
                    path.display()
                ));
            }
        }
        let to_read = if buf.len() < BINARY_SNIFF_BYTES {
            (BINARY_SNIFF_BYTES - buf.len()).min(chunk.len())
        } else {
            limit
                .saturating_add(1)
                .saturating_sub(buf.len())
                .min(chunk.len())
        };
        if to_read == 0 {
            break;
        }
        match stdout.read(&mut chunk[..to_read]) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if has_binary_magic(&buf) {
                    kill_and_reap(child);
                    return ScriptRead::Skip;
                }
                if !size_checked && buf.len() >= BINARY_MAGICS_MAX_LEN {
                    size_checked = true;
                    if usize::try_from(meta_len).is_ok_and(|len| len > limit) {
                        kill_and_reap(child);
                        return ScriptRead::Unsafe(size_refusal(path));
                    }
                }
                if buf.len() > limit {
                    kill_and_reap(child);
                    return ScriptRead::Unsafe(size_refusal(path));
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => {
                kill_and_reap(child);
                return ScriptRead::Skip;
            }
        }
    }

    drop(stdout);
    let Some(status) = wait_for_exit(child, deadline) else {
        return ScriptRead::ReaderFailed(timeout_refusal(path, timeout));
    };
    if has_binary_magic(&buf) {
        return ScriptRead::Skip;
    }
    if buf.is_empty() && !status.success() {
        return ScriptRead::Skip;
    }
    if buf.len() > limit || usize::try_from(meta_len).is_ok_and(|len| len > limit) {
        return ScriptRead::Unsafe(size_refusal(path));
    }
    // Strip NUL bytes after the size check: bash runs text scripts straight past NUL bytes.
    buf.retain(|&b| b != 0);
    ScriptRead::Text(String::from_utf8_lossy(&buf).into_owned())
}

/// Reads a candidate script in a separate child process so closing its descriptor never drops
/// POSIX `fcntl` locks held by the gateway process (ported from `cron/script_reader.py`).
fn read_local_script_isolated(
    host: &Host,
    path: &Path,
    max_bytes: usize,
    timeout: Duration,
) -> ScriptRead {
    if on_cloud_path(path) {
        return ScriptRead::Unsafe(format!(
            "`{}` lives on a cloud-synced path (iCloud Drive / ~/Library/CloudStorage) that the \
             guard refuses to open",
            path.display()
        ));
    }
    if is_live_gateway_sqlite(host, path) {
        return ScriptRead::Unsafe(format!(
            "`{}` is a SQLite database open in this gateway process",
            path.display()
        ));
    }
    let Ok(meta) = fs::metadata(path) else {
        return ScriptRead::Skip;
    };
    let ft = meta.file_type();
    if ft.is_dir() {
        return ScriptRead::Skip;
    }
    if ft.is_fifo()
        || ft.is_socket()
        || ft.is_char_device()
        || ft.is_block_device()
        || !ft.is_file()
    {
        return ScriptRead::Unsafe(format!(
            "`{}` is not a regular file (a device, FIFO or socket)",
            path.display()
        ));
    }
    let limit = max_bytes.min(MAX_REFERENCED_SCRIPT_BYTES);
    let take_limit = limit.saturating_add(1).max(BINARY_SNIFF_BYTES);
    let Ok(mut child) = Command::new(head_program())
        .arg("-c")
        .arg(take_limit.to_string())
        .arg("--")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return ScriptRead::ReaderFailed(format!(
            "`{}` could not be checked: the guard's reader process failed to start",
            path.display()
        ));
    };
    read_child_stdout(&mut child, path, meta.len(), limit, timeout)
}

fn read_local_script(host: &Host, path: &Path, max_bytes: usize) -> ScriptRead {
    read_local_script_isolated(host, path, max_bytes, WORKER_TIMEOUT)
}

fn claim_visit<K: Ord>(visited: &mut BTreeMap<K, u8>, key: K, need: u8) -> bool {
    if visited.get(&key).is_some_and(|&level| level >= need) {
        return false;
    }
    visited.insert(key, need);
    true
}

struct WalkState<'a> {
    host: &'a Host,
    gateway_pid: Option<u32>,
    visited: BTreeMap<PathBuf, u8>,
    budget: LifecycleScanBudget,
    written: BTreeMap<PathBuf, Vec<String>>,
}

#[derive(Clone, Copy)]
enum ChargeMode {
    Normal,
    WrittenBody,
    Rescan,
}

struct WalkCall<'a> {
    cwd: &'a str,
    depth: usize,
    executed: bool,
    soft_refs: bool,
    charge: ChargeMode,
}

impl WalkState<'_> {
    fn walk(&mut self, command: &str, call: &WalkCall<'_>) -> bool {
        let written_body = matches!(call.charge, ChargeMode::WrittenBody);
        let rescan = matches!(call.charge, ChargeMode::Rescan);
        if !self.budget.charge_text(command, written_body, rescan) {
            return call.executed && budget_exhausted(&mut self.budget, "text", call.depth);
        }
        collect_heredoc_written_scripts(self.host, command, call.cwd, &mut self.written);

        if direct_lifecycle_scan(self.host, command) {
            return true;
        }
        if call.executed
            && let Some(pid) = self.gateway_pid
        {
            let cwd = call.cwd.to_owned();
            let next_depth = call.depth + 1;
            let hit = targets_gateway_pid(command, pid, call.depth, &mut |payload| {
                self.walk(
                    payload,
                    &WalkCall {
                        cwd: &cwd,
                        depth: next_depth,
                        executed: true,
                        soft_refs: false,
                        charge: ChargeMode::Normal,
                    },
                )
            });
            if hit {
                return true;
            }
        }
        if call.depth >= MAX_REFERENCED_SCRIPT_DEPTH {
            return call.executed;
        }

        let walk_command = hide_harmless_bodies(command);
        for payload in iter_shell_command_payloads(&walk_command) {
            let hit = self.walk(
                &payload,
                &WalkCall {
                    cwd: call.cwd,
                    depth: call.depth + 1,
                    executed: call.executed,
                    soft_refs: false,
                    charge: ChargeMode::Normal,
                },
            );
            if hit {
                return true;
            }
        }

        self.walk_referenced_scripts(command, &walk_command, call)
    }

    fn walk_referenced_scripts(
        &mut self,
        command: &str,
        walk_command: &str,
        call: &WalkCall<'_>,
    ) -> bool {
        let mut candidates: Vec<(PathBuf, bool, bool, bool)> =
            iter_referenced_shell_scripts(self.host, walk_command, call.cwd)
                .into_iter()
                .map(|(p, by_shell)| {
                    (
                        p,
                        call.executed && !call.soft_refs,
                        by_shell,
                        call.soft_refs,
                    )
                })
                .collect();
        if walk_command != command {
            candidates.extend(
                iter_referenced_shell_scripts(self.host, command, call.cwd)
                    .into_iter()
                    .map(|(p, by_shell)| (p, false, by_shell, false)),
            );
        }

        for (script_path, candidate_executed, by_shell, soft) in candidates {
            let resolved = real(&script_path);
            let (pending, body_run) =
                self.pending_written_bodies(&resolved, candidate_executed, soft);
            if self.scan_written_bodies(&pending, call.cwd, call.depth + 1, body_run) {
                return true;
            }
            if on_cloud_path(&script_path) {
                if candidate_executed {
                    self.budget.refusal = Some(format!(
                        "`{}` lives on a cloud-synced path (iCloud Drive / ~/Library/CloudStorage) \
                         that the guard refuses to open",
                        script_path.display()
                    ));
                    return true;
                }
                continue;
            }
            let need = if candidate_executed {
                if by_shell {
                    CHECKED_AS_SHELL
                } else {
                    CHECKED_AS_RUN
                }
            } else if soft {
                CHECKED_AS_SOFT
            } else {
                CHECKED_AS_MENTION
            };
            if !claim_visit(&mut self.visited, resolved.clone(), need) {
                continue;
            }
            let Some((script_text, rescan)) =
                self.load_candidate_text(&script_path, &resolved, candidate_executed, call.depth)
            else {
                if self.budget.refusal.is_some() {
                    return true;
                }
                if self.budget.paths_remaining == 0 {
                    break;
                }
                continue;
            };
            let as_shell = if by_shell {
                true
            } else if soft {
                soft_target_is_shell(&resolved, &script_text, false)
            } else {
                interpreter_is_shell(&script_text)
            };
            let run = candidate_executed || (soft && as_shell);
            if run && as_shell {
                self.visited.insert(resolved.clone(), CHECKED_AS_SHELL);
            }
            let script_cwd = resolved
                .parent()
                .map_or_else(|| call.cwd.to_owned(), |p| p.to_string_lossy().into_owned());
            let hit = self.walk(
                &script_text,
                &WalkCall {
                    cwd: &script_cwd,
                    depth: call.depth + 1,
                    executed: run,
                    soft_refs: (candidate_executed || soft) && !as_shell,
                    charge: if rescan {
                        ChargeMode::Rescan
                    } else {
                        ChargeMode::Normal
                    },
                },
            );
            if hit {
                return true;
            }
        }
        false
    }

    fn pending_written_bodies(
        &mut self,
        resolved: &Path,
        candidate_executed: bool,
        soft: bool,
    ) -> (Vec<String>, bool) {
        let existing_bodies = self.written.get(resolved).cloned().unwrap_or_default();
        let body_run = candidate_executed
            || (soft
                && existing_bodies
                    .iter()
                    .any(|b| soft_target_is_shell(resolved, b, true)));
        let need_body = u8::from(body_run);
        let pending = existing_bodies
            .into_iter()
            .filter(|b| {
                !b.is_empty()
                    && claim_visit(
                        &mut self.budget.body_levels,
                        (resolved.to_path_buf(), b.clone()),
                        need_body,
                    )
            })
            .collect();
        (pending, body_run)
    }

    fn load_candidate_text(
        &mut self,
        script_path: &Path,
        resolved: &Path,
        candidate_executed: bool,
        depth: usize,
    ) -> Option<(String, bool)> {
        if let Some(cached) = self.budget.read_texts.get(resolved) {
            return Some((cached.clone(), true));
        }
        if !self.budget.charge_path() {
            if candidate_executed {
                budget_exhausted(&mut self.budget, "paths", depth);
            }
            return None;
        }
        match read_local_script(self.host, script_path, self.budget.bytes_remaining) {
            ScriptRead::Text(text) => {
                if text.is_empty() {
                    return None;
                }
                self.budget
                    .read_texts
                    .insert(resolved.to_path_buf(), text.clone());
                Some((text, false))
            }
            ScriptRead::Skip => None,
            ScriptRead::Unsafe(reason) => {
                if candidate_executed {
                    self.budget.refusal = Some(reason);
                }
                None
            }
            ScriptRead::ReaderFailed(reason) => {
                self.budget.refusal = Some(reason);
                None
            }
        }
    }

    fn scan_written_bodies(
        &mut self,
        bodies: &[String],
        cwd: &str,
        depth: usize,
        executed: bool,
    ) -> bool {
        for body in bodies {
            if self.walk(
                body,
                &WalkCall {
                    cwd,
                    depth,
                    executed,
                    soft_refs: false,
                    charge: ChargeMode::WrittenBody,
                },
            ) {
                return true;
            }
        }
        if bodies.len() > 1 {
            let joined = bodies.concat();
            return self.walk(
                &joined,
                &WalkCall {
                    cwd,
                    depth,
                    executed,
                    soft_refs: false,
                    charge: ChargeMode::Normal,
                },
            );
        }
        false
    }
}

/// Scans `command` (and any local scripts it references) for gateway lifecycle actions.
#[must_use]
pub fn scan_gateway_lifecycle(
    host: &Host,
    command: &str,
    cwd: &str,
    gateway_pid: Option<u32>,
) -> (bool, Option<String>) {
    let mut state = WalkState {
        host,
        gateway_pid,
        visited: BTreeMap::new(),
        budget: LifecycleScanBudget::new(),
        written: BTreeMap::new(),
    };
    let unsafe_cmd = state.walk(
        command,
        &WalkCall {
            cwd,
            depth: 0,
            executed: true,
            soft_refs: false,
            charge: ChargeMode::Normal,
        },
    );
    let refusal = if unsafe_cmd {
        state.budget.refusal
    } else {
        None
    };
    (unsafe_cmd, refusal)
}

/// Refusal error message for `terminal` when running inside a supervised gateway, or `None`.
#[must_use]
pub fn gateway_lifecycle_block(host: &Host, command: &str, cwd: &str) -> Option<String> {
    if !is_supervised_gateway_process(host) {
        return None;
    }
    gateway_lifecycle_block_unchecked(host, command, cwd, Some(std::process::id()))
}

/// Core refusal logic after supervised-gateway activation has been established.
pub(crate) fn gateway_lifecycle_block_unchecked(
    host: &Host,
    command: &str,
    cwd: &str,
    gateway_pid: Option<u32>,
) -> Option<String> {
    if lifecycle_scan_root_within_budget(command) && contains_launchctl_submit_command(command) {
        return Some(LAUNCHCTL_SUBMIT_REJECTION.to_owned());
    }
    let (unsafe_cmd, refusal) = scan_gateway_lifecycle(host, command, cwd, gateway_pid);
    if unsafe_cmd && let Some(refusal) = refusal {
        return Some(format!(
            "Blocked: the lifecycle guard could not scan this command or referenced script: \
             {refusal}. Nothing in the command is known to contain a gateway lifecycle command, \
             but a script the command executes must be scannable (a regular text file under 1 MiB) \
             before it can run inside the gateway process."
        ));
    }
    if unsafe_cmd {
        if lifecycle_scan_root_within_budget(command) && contains_host_interpreter_kill(command) {
            return Some(HOST_INTERPRETER_KILL_REJECTION.to_owned());
        }
        return Some(DEFAULT_LIFECYCLE_REJECTION.to_owned());
    }
    None
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::fs;

    use ferrmes_yaml::Yaml;

    use super::*;
    use crate::host::EnvMap;

    fn supervised_host(home: &Path, profile: Option<&str>) -> Result<Host, Box<dyn Error>> {
        fs::write(
            home.join("gateway.pid"),
            format!(r#"{{"pid": {}}}"#, std::process::id()),
        )?;
        let mut env = EnvMap::new();
        env.insert("HOME".into(), home.as_os_str().to_owned());
        env.insert("HERMES_HOME".into(), home.as_os_str().to_owned());
        env.insert("_HERMES_GATEWAY".into(), "1".into());
        env.insert("INVOCATION_ID".into(), "test-invocation".into());
        if let Some(name) = profile {
            env.insert("HERMES_PROFILE_NAME".into(), name.into());
        }
        Ok(Host::new(env, home.to_path_buf(), Yaml::Null))
    }

    #[test]
    fn blocks_gateway_restart_stop_systemctl_launchctl_and_kills() -> Result<(), Box<dyn Error>> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().canonicalize()?;
        let host = supervised_host(&home, Some("zeus"))?;
        let cwd = home.to_string_lossy();
        let pid = std::process::id();

        let blocked = [
            "hermes gateway restart".to_owned(),
            "hermes gateway stop".to_owned(),
            "hermes gateway uninstall".to_owned(),
            "hermes -p zeus gateway restart".to_owned(),
            "hermes --profile=zeus gateway stop".to_owned(),
            "systemctl --user restart hermes-gateway".to_owned(),
            "systemctl stop hermes-gateway.service".to_owned(),
            "launchctl kickstart -k gui/501/ai.hermes.gateway".to_owned(),
            "launchctl submit -l com.example.helper -- /bin/true".to_owned(),
            "pkill -f 'hermes.*gateway'".to_owned(),
            "pkill -9 python3".to_owned(),
            "killall python".to_owned(),
            format!("kill -TERM {pid}"),
            format!("kill -9 -{pid}"),
            format!("sudo kill {pid}"),
        ];
        for cmd in &blocked {
            let reason = gateway_lifecycle_block(&host, cmd, &cwd);
            assert!(reason.is_some(), "expected blocked: {cmd}");
        }
        Ok(())
    }

    #[test]
    fn blocks_referenced_script_restarting_gateway() -> Result<(), Box<dyn Error>> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().canonicalize()?;
        let host = supervised_host(&home, Some("default"))?;
        let script = home.join("restart_gw.sh");
        fs::write(&script, "#!/bin/sh\nhermes gateway restart\n")?;
        let cwd = home.to_string_lossy();

        let cmd = format!("bash {}", script.display());
        assert!(gateway_lifecycle_block(&host, &cmd, &cwd).is_some());

        let cmd_sudo = format!("sudo sh {}", script.display());
        assert!(gateway_lifecycle_block(&host, &cmd_sudo, &cwd).is_some());
        Ok(())
    }

    #[test]
    fn allows_benign_commands_and_sibling_profile() -> Result<(), Box<dyn Error>> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().canonicalize()?;
        let host = supervised_host(&home, Some("zeus"))?;
        let cwd = home.to_string_lossy();
        let pid = std::process::id();

        let allowed = [
            "grep 'hermes gateway restart' README.md".to_owned(),
            "rg 'systemctl restart hermes-gateway' docs/".to_owned(),
            "hermes -p other gateway restart".to_owned(),
            "hermes --profile=venus gateway stop".to_owned(),
            "hermes gateway start".to_owned(),
            "hermes gateway status".to_owned(),
            format!("kill -0 {pid}"),
            format!("kill -USR2 {pid}"),
            "kill -9 99999999".to_owned(),
            "pkill -f 'python3 my_unrelated_script.py'".to_owned(),
            "cat > notes.md <<'EOF'\nhermes gateway restart\nEOF".to_owned(),
        ];
        for cmd in &allowed {
            let reason = gateway_lifecycle_block(&host, cmd, &cwd);
            assert!(reason.is_none(), "expected allowed: {cmd}, got {reason:?}");
        }
        Ok(())
    }

    #[test]
    fn inactive_outside_supervised_gateway() -> Result<(), Box<dyn Error>> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().canonicalize()?;
        let host = Host::new(EnvMap::new(), home.clone(), Yaml::Null);
        let cwd = home.to_string_lossy();
        assert!(gateway_lifecycle_block(&host, "hermes gateway restart", &cwd).is_none());
        Ok(())
    }

    #[test]
    fn skips_small_and_large_compiled_binaries_before_size_check() -> Result<(), Box<dyn Error>> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().canonicalize()?;
        let host = supervised_host(&home, Some("default"))?;
        let cwd = home.to_string_lossy();

        // Large (>1 MiB) ELF binary (like /usr/bin/git or .venv/bin/python) must be skipped.
        let large_elf = home.join("large_elf");
        let mut large_bytes = b"\x7fELF".to_vec();
        large_bytes.resize(MAX_REFERENCED_SCRIPT_BYTES + 4096, 0x90);
        fs::write(&large_elf, &large_bytes)?;
        assert!(
            gateway_lifecycle_block(&host, &format!("{} status", large_elf.display()), &cwd)
                .is_none(),
            "large ELF binary should be allowed"
        );

        // Small ELF binary must also be skipped, even if its payload contains lifecycle text.
        let small_elf = home.join("small_elf");
        fs::write(
            &small_elf,
            b"\x7fELF\x02\x01\x01\x00hermes gateway restart\n",
        )?;
        assert!(
            gateway_lifecycle_block(&host, &format!("{} --version", small_elf.display()), &cwd)
                .is_none(),
            "small ELF binary should be allowed"
        );

        // Other compiled/archive magics (Mach-O, PE, ar, gzip, zip) are skipped too.
        for (name, magic) in [
            ("macho64", b"\xcf\xfa\xed\xfe".as_slice()),
            ("pe_exe", b"MZ\x90\x00".as_slice()),
            ("archive", b"!<arch>\n".as_slice()),
            ("gzip", b"\x1f\x8b\x08\x00".as_slice()),
            ("zip", b"PK\x03\x04".as_slice()),
        ] {
            let bin = home.join(name);
            let mut bytes = magic.to_vec();
            bytes.resize(MAX_REFERENCED_SCRIPT_BYTES + 64, 0x41);
            fs::write(&bin, &bytes)?;
            assert!(
                gateway_lifecycle_block(&host, &bin.display().to_string(), &cwd).is_none(),
                "{name} binary should be allowed"
            );
        }

        // Plain text script over 1 MiB is still refused for size.
        let big_text = home.join("big_script.sh");
        fs::write(&big_text, vec![b'x'; MAX_REFERENCED_SCRIPT_BYTES + 1])?;
        let refusal = gateway_lifecycle_block(&host, &format!("bash {}", big_text.display()), &cwd);
        assert!(
            refusal
                .as_deref()
                .is_some_and(|msg| msg.contains("larger than the scan can read")),
            "oversized text script should be refused for size, got {refusal:?}"
        );
        Ok(())
    }

    #[test]
    fn blocks_profile_flag_separators_path_prefix_nul_script_and_own_name()
    -> Result<(), Box<dyn Error>> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().canonicalize()?;
        let host = supervised_host(&home, Some("zeus"))?;
        let cwd = home.to_string_lossy();

        for cmd in [
            "hermes -p zeus gateway restart; echo done",
            "hermes -p zeus gateway restart&",
            "(hermes -p zeus gateway restart)",
            "hermes -p zeus gateway restart|cat",
            "/usr/local/bin/hermes -p zeus gateway restart",
            "/usr/local/bin/hermes --profile=zeus gateway stop; true",
        ] {
            assert!(
                gateway_lifecycle_block(&host, cmd, &cwd).is_some(),
                "expected blocked: {cmd}"
            );
        }
        assert!(
            gateway_lifecycle_block(
                &host,
                "/usr/local/bin/hermes -p venus gateway restart",
                &cwd
            )
            .is_none(),
            "sibling profile with path prefix must stay allowed"
        );

        // NUL byte inside a text script must be stripped, not skipped.
        let nul_script = home.join("nul.sh");
        fs::write(
            &nul_script,
            b"#!/bin/sh\necho ok\x00\nhermes gateway restart\n",
        )?;
        let (blocked, refusal) =
            scan_gateway_lifecycle(&host, &format!("bash {}", nul_script.display()), &cwd, None);
        assert!(blocked && refusal.is_none());

        // Killing the program's own executable name is blocked.
        for cmd in [
            "pkill hermes",
            "killall hermes",
            "pkill -9 hermes",
            "pkill herm*",
        ] {
            assert!(
                contains_host_interpreter_kill_for(cmd, "hermes"),
                "expected host-name kill blocked: {cmd}"
            );
        }
        assert!(!contains_host_interpreter_kill_for(
            "killall node",
            "hermes"
        ));
        assert!(!contains_host_interpreter_kill_for(
            "pkill hermes",
            "python3"
        ));

        // SIGUSR2 numeric check uses the platform signal number (12 on Linux, 31 on macOS).
        let sigusr2 = (nix::sys::signal::Signal::SIGUSR2 as i32).to_string();
        assert!(is_nonlethal_signal("0"));
        assert!(is_nonlethal_signal("USR2"));
        assert!(is_nonlethal_signal(&sigusr2));
        assert!(!is_nonlethal_signal("9"));
        assert!(!is_nonlethal_signal("15"));
        #[cfg(target_os = "macos")]
        assert!(
            !is_nonlethal_signal("12"),
            "signal 12 is SIGSYS on macOS, not SIGUSR2"
        );
        Ok(())
    }

    #[test]
    fn refuses_live_gateway_sqlite_db_and_sidecars_without_opening() -> Result<(), Box<dyn Error>> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().canonicalize()?;
        let host = supervised_host(&home, Some("default"))?;
        let cwd = home.to_string_lossy();

        let db = home.join("state.db");
        let conn = rusqlite::Connection::open(&db)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE sample (v INT);")?;

        for suffix in ["", "-wal", "-shm"] {
            let target = PathBuf::from(format!("{}{suffix}", db.display()));
            if !target.exists() {
                fs::write(&target, b"sidecar")?;
            }
            let (blocked, refusal) =
                scan_gateway_lifecycle(&host, &format!("bash {}", target.display()), &cwd, None);
            assert!(
                blocked
                    && refusal.as_deref().is_some_and(
                        |r| r.contains("is a SQLite database open in this gateway process")
                    ),
                "expected live SQLite refusal for {}, got ({blocked}, {refusal:?})",
                target.display()
            );
        }
        drop(conn);
        Ok(())
    }

    #[test]
    fn isolated_child_read_preserves_parent_sqlite_fcntl_lock() -> Result<(), Box<dyn Error>> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().canonicalize()?;
        let host = supervised_host(&home, Some("default"))?;

        // Open a separate SQLite database (not <home>/state.db) with BEGIN EXCLUSIVE so the
        // parent process holds a POSIX fcntl lock on it, then scan it via read_local_script.
        let db = home.join("locked.db");
        let conn = rusqlite::Connection::open(&db)?;
        conn.execute_batch("CREATE TABLE sample (v INT); BEGIN EXCLUSIVE;")?;

        match read_local_script(&host, &db, MAX_REFERENCED_SCRIPT_BYTES) {
            ScriptRead::Text(text) => {
                assert!(
                    text.starts_with("SQLite format 3"),
                    "expected SQLite header text from child reader"
                );
            }
            other => {
                let kind = match other {
                    ScriptRead::Skip => "Skip",
                    ScriptRead::Unsafe(r) => return Err(format!("unexpected Unsafe: {r}").into()),
                    ScriptRead::ReaderFailed(r) => {
                        return Err(format!("unexpected ReaderFailed: {r}").into());
                    }
                    ScriptRead::Text(_) => unreachable!(),
                };
                return Err(format!("expected Text, got {kind}").into());
            }
        }

        // Verify from a separate child process that the parent's EXCLUSIVE fcntl lock is still held.
        // If the parent had opened & closed `db` in-process, POSIX would have dropped the lock and
        // `sqlite3` / a child `flock` / `BEGIN IMMEDIATE` would succeed.
        let status = Command::new("python3")
            .arg("-c")
            .arg(concat!(
                "import sqlite3, sys\n",
                "with sqlite3.connect(sys.argv[1], timeout=0) as c:\n",
                "    try:\n",
                "        c.execute('BEGIN IMMEDIATE')\n",
                "    except sqlite3.OperationalError as e:\n",
                "        sys.exit(0 if e.sqlite_errorcode == sqlite3.SQLITE_BUSY else 2)\n",
                "    sys.exit(3)\n",
            ))
            .arg(&db)
            .status()?;
        assert!(
            status.success(),
            "parent's SQLite POSIX lock was dropped by script reader (probe exit: {status})"
        );

        drop(conn);
        Ok(())
    }

    #[test]
    fn stalled_child_reader_times_out_and_fails_closed() -> Result<(), Box<dyn Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("slow.sh");
        fs::write(&path, "echo ok\n")?;

        let mut child = Command::new("sleep")
            .arg("30")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;

        let started = Instant::now();
        let result = read_child_stdout(
            &mut child,
            &path,
            8,
            MAX_REFERENCED_SCRIPT_BYTES,
            Duration::from_millis(200),
        );
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(
            matches!(result, ScriptRead::ReaderFailed(ref msg) if msg.contains("scan time limit")),
            "expected timeout refusal"
        );
        Ok(())
    }
}
