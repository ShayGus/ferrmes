//! Gateway lifecycle command detection (used by approval's shell-spliced verb check).
//!
//! Ported from Hermes Agent v1.0.8 `cron/lifecycle_guard.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::sync::LazyLock;

use ferrmes_redact::pattern::Flags;
use ferrmes_redact::python::{fold_case, is_space, lines};

use crate::detection::OsFamily;
use crate::detection::shell_heredoc::strip_inert_heredoc_bodies;
use crate::fnmatch::shlex_split;
use crate::python_path::separators;
use crate::re::Re;

static GATEWAY_LIFECYCLE_PATTERN: LazyLock<Re> = LazyLock::new(|| {
    Re::new(concat!(
        r"(?i)",
        r"(?:(?<![/\w.\-])hermes(?:\.(?:exe|cmd|bat|com|ps1))?\s+gateway\s+(?:restart|stop|uninstall)\b)",
        r"|(?:launchctl\s+(?:kickstart|unload|load|stop|restart|submit|bootstrap|bootout|remove|disable)\b[^\n]*\bhermes[.\-]?gateway)",
        r"|(?:systemctl\s+(?:-\S+\s+)*(?:restart|stop|start)\b[^\n]*\bhermes[.\-]?gateway)",
        r"|(?:\b(?:p?kill|taskkill|stop-process)\b[^\n]*\bhermes\b[^\n]*\bgateway)",
        r"|(?:\b(?:p?kill|taskkill|stop-process)\b[^\n]*\bgateway\b[^\n]*\bhermes)",
    ))
});

static PROFILE_FLAG_LIFECYCLE_PATTERN: LazyLock<Re> = LazyLock::new(|| {
    Re::new(concat!(
        r"(?i)",
        r"hermes\s+",
        r"(?:-\S++(?:\s++(?!-\S)\S++)?\s++)*",
        r"(?:--profile=([^\s]+)|(?:-p|--profile)\s+([^\s]+))",
        r"(?:\s++-\S++(?:\s++(?!-\S)\S++)?)*",
        r"\s+gateway\s+(?:restart|stop)",
    ))
});

static LAUNCHCTL_LIFECYCLE_VERBS_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::new(
        r"(?i)\blaunchctl\s+(?:kickstart|unload|load|stop|restart|bootout|kill|disable|remove)\b",
    )
});

static HERMES_GATEWAY_LABEL_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"(?i)\bhermes[.\-]?gateway\b"));

static SHELL_LINE_CONTINUATION: LazyLock<Re> = LazyLock::new(|| Re::new(r"\\\r?\n[ \t]*"));

static ARGV_LIST_PUNCTUATION: LazyLock<Re> = LazyLock::new(|| Re::new(r"[\[\],]+"));

static INTERPRETER_IMAGE_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"^pythonw?(?:\d+(?:\.\d+)*)?(?:\.exe)?$"));

static ERE_TAIL: LazyLock<Re> = LazyLock::new(|| Re::new(r"[.*+?\\\[\](){}|].*$"));

static ERE_WILDCARD_ONLY: LazyLock<Re> = LazyLock::new(|| Re::new(r"^[.*+?$\s]*$"));

static KILL_VERB_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"(?i)\b(?:kill|taskkill|stop-process)\b"));

static GATEWAY_CMDLINE_TOKEN_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::new(r"(?i)hermes_cli|\bhermes\b[^\n]*\bgateway\b|\bgateway\b[^\n]*\bhermes\b")
});

static TASKKILL_FI_RE: LazyLock<Re> =
    LazyLock::new(|| Re::with(r#"\s*['\"]?imagename\s+eq\s+(\S+)"#, Flags::IGNORE_CASE));

static ENV_ASSIGNMENT_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"^[A-Za-z_][A-Za-z0-9_]*="));

const NAME_KILLERS: &[&str] = &["pkill", "killall", "taskkill", "stop-process"];
const NAME_ENUMERATORS: &[&str] = &["pgrep", "pidof", "get-process"];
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
const MAX_PREFIX_PEELS: usize = 8;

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

fn split_logical_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escape = false;
    for ch in text.chars() {
        if escape {
            escape = false;
        } else if ch == '\\' {
            escape = true;
        } else if ch == '\'' && !in_double {
            in_single = !in_single;
        } else if ch == '"' && !in_single {
            in_double = !in_double;
        } else if ch == '\n' && !in_single && !in_double {
            lines.push(std::mem::take(&mut current));
            continue;
        }
        current.push(ch);
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// Split shell tokens on control-operator tokens (`;`, `&`, `|`, `(`, `)`).
///
/// With `keep_controls`, each control token is emitted as its own single-token segment so the
/// caller can rebuild the line in order.
#[must_use]
pub fn split_segments(tokens: Vec<String>, keep_controls: bool) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let mut seg = Vec::new();
    for token in tokens {
        if !token.is_empty() && token.chars().all(|c| ";&|()".contains(c)) {
            if !seg.is_empty() {
                out.push(std::mem::take(&mut seg));
            }
            if keep_controls {
                out.push(vec![token]);
            }
            continue;
        }
        seg.push(token);
    }
    if !seg.is_empty() {
        out.push(seg);
    }
    out
}

/// Shell-tokenize `command` into command segments per logical line, falling back to Python
/// `splitlines()` when shlex rejects a line (e.g., unbalanced quotes).
#[must_use]
pub fn iter_command_segments(command: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let joined = command.replace("\\\n", "");
    for line in split_logical_lines(&joined) {
        if let Some(tokens) = shlex_split(&line, ";&|()", Some('#')) {
            out.extend(split_segments(tokens, false));
        } else {
            for physical in lines(&line) {
                if let Some(tokens) = shlex_split(physical, ";&|()", Some('#')) {
                    out.extend(split_segments(tokens, false));
                }
            }
        }
    }
    out
}

/// `Path(token).name or token`
#[must_use]
pub fn executable_name(token: &str) -> &str {
    token
        .rsplit(separators(OsFamily::current()))
        .find(|name| !matches!(*name, "" | "."))
        .unwrap_or(token)
}

/// The name without the folder and `.exe`, in small letters.
fn command_name(token: &str) -> String {
    let name = executable_name(token).to_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).to_owned()
}

fn unquoted(text: &str) -> &str {
    text.trim_matches(is_space).trim_matches(['"', '\''])
}

/// Return the index of the command a wrapper chain executes, or `segment.len()` if none follows.
#[must_use]
pub fn peel_transparent_prefixes(segment: &[String], mut index: usize) -> usize {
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
            let token = &segment[index];
            if token == "--" {
                index += 1;
                break;
            }
            if value_options.contains(&token.as_str()) {
                index += 2;
                continue;
            }
            if token.starts_with('-') || ENV_ASSIGNMENT_RE.is_match(token) {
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

/// Return the executable token index after leading `VAR=value` assignments.
#[must_use]
pub fn command_token_index(segment: &[String]) -> Option<usize> {
    segment
        .iter()
        .position(|tok| !ENV_ASSIGNMENT_RE.is_match(tok))
}

/// Return the index of the command a segment executes after peeling env assignments and wrappers.
#[must_use]
pub fn executed_command_index(segment: &[String]) -> Option<usize> {
    let first = command_token_index(segment)?;
    let peeled = peel_transparent_prefixes(segment, first);
    (peeled < segment.len()).then_some(peeled)
}

fn is_interpreter_image(value: &str, substring: bool, host_interpreter: &str) -> bool {
    let trimmed = unquoted(value).to_lowercase();
    let name = trimmed.strip_suffix(".exe").unwrap_or(&trimmed);
    if name.is_empty() {
        return false;
    }
    let host_base = host_interpreter
        .strip_suffix(".exe")
        .unwrap_or(host_interpreter);
    if name.ends_with('*') {
        let prefix = name.trim_end_matches('*');
        return "python".starts_with(prefix)
            || (!host_interpreter.is_empty() && host_interpreter.starts_with(prefix));
    }
    if INTERPRETER_IMAGE_RE.is_match(name) || (!host_base.is_empty() && name == host_base) {
        return true;
    }
    substring && name.len() >= 2 && "python".starts_with(name)
}

fn pattern_reaches_host_interpreter(
    pattern: &str,
    full_cmdline: bool,
    exact: bool,
    host_interpreter: &str,
) -> bool {
    let core = unquoted(pattern).trim_start_matches('^');
    let core = core.strip_suffix('$').unwrap_or(core);
    let (head_raw, rest_raw) = if full_cmdline {
        match core.split_once(' ') {
            Some((h, r)) => (h, r),
            None => (core, ""),
        }
    } else {
        (core, "")
    };
    let (head, rest) = if is_interpreter_image(head_raw, !exact, host_interpreter) {
        (head_raw.to_owned(), rest_raw.to_owned())
    } else if let Some(m) = ERE_TAIL.find(head_raw, 0) {
        let (name, tail) = head_raw.split_at(m.place(0).start);
        (name.to_owned(), format!("{tail} {rest_raw}"))
    } else {
        (head_raw.to_owned(), rest_raw.to_owned())
    };
    if !is_interpreter_image(&head, !exact, host_interpreter) {
        return full_cmdline && GATEWAY_CMDLINE_TOKEN_RE.is_match(core);
    }
    rest.chars().all(is_space)
        || ERE_WILDCARD_ONLY.is_match(&rest)
        || rest.to_lowercase().contains("hermes")
}

fn killer_targets_host_interpreter(name: &str, args: &[String], host_interpreter: &str) -> bool {
    if matches!(name, "pkill" | "pgrep" | "killall" | "pidof") {
        let has_mode_flip = args
            .iter()
            .any(|t| matches!(t.as_str(), "-r" | "--regexp" | "-x" | "--exact"));
        let exact = name == "pidof" || ((name == "killall") != has_mode_flip);
        let full_cmdline = matches!(name, "pkill" | "pgrep")
            && args.iter().any(|t| matches!(t.as_str(), "-f" | "--full"));
        let val_opts = killer_value_options(name);
        let mut operands = Vec::new();
        let mut pos = 0usize;
        while pos < args.len() {
            let token = &args[pos];
            if token == "--" {
                operands.extend_from_slice(&args[pos + 1..]);
                break;
            }
            if val_opts.contains(&token.as_str()) {
                pos += 2;
                continue;
            }
            if !token.starts_with('-') {
                operands.push(token.clone());
            }
            pos += 1;
        }
        return operands
            .iter()
            .any(|op| pattern_reaches_host_interpreter(op, full_cmdline, exact, host_interpreter));
    }
    if name == "taskkill" {
        for (pos, token) in args.iter().enumerate().take(args.len().saturating_sub(1)) {
            let opt = token.to_lowercase();
            let opt = opt.trim_start_matches(['/', '-']);
            let value = &args[pos + 1];
            if opt == "im" && is_interpreter_image(value, false, host_interpreter) {
                return true;
            }
            if opt == "fi"
                && let Some(caps) = TASKKILL_FI_RE.match_at(value, 0)
                && let Some(img) = caps.get(1)
                && is_interpreter_image(img.as_str(), false, host_interpreter)
            {
                return true;
            }
        }
        return false;
    }
    let mut values = Vec::new();
    for (pos, token) in args.iter().enumerate() {
        let (opt, inline_val) = match token.split_once(':') {
            Some((o, v)) => (o, v),
            None => (token.as_str(), ""),
        };
        if matches!(opt.to_lowercase().as_str(), "-name" | "-processname" | "-n") {
            if !inline_val.is_empty() {
                values.push(inline_val.to_owned());
            } else if let Some(next) = args.get(pos + 1) {
                values.push(next.clone());
            }
        } else if name == "get-process"
            && !token.starts_with('-')
            && (pos == 0 || !args[pos - 1].starts_with('-'))
        {
            values.push(token.clone());
        }
    }
    values.iter().any(|v| {
        v.split(',')
            .any(|part| is_interpreter_image(part, false, host_interpreter))
    })
}

fn segment_names_host_interpreter(
    tokens: &[String],
    killers: &[&str],
    host_interpreter: &str,
) -> bool {
    let mut candidates = Vec::new();
    if let Some(idx) = executed_command_index(tokens) {
        candidates.push(idx);
    }
    for (i, token) in tokens.iter().enumerate() {
        if killers.contains(&command_name(token).as_str()) {
            candidates.push(i);
        }
    }
    for pos in candidates {
        let name = command_name(&tokens[pos]);
        if killers.contains(&name.as_str())
            && killer_targets_host_interpreter(&name, &tokens[pos + 1..], host_interpreter)
        {
            return true;
        }
    }
    false
}

/// Branch E: a process killer aimed at the interpreter image hosting the gateway.
#[must_use]
pub fn contains_host_interpreter_kill(text: &str, host_interpreter: &str) -> bool {
    let normalized = SHELL_LINE_CONTINUATION.replace_all(text, |_| " ".to_owned());
    let kill_verb_present = KILL_VERB_RE.is_match(&normalized);
    for segment in iter_command_segments(&normalized) {
        let joined = segment.join(" ");
        let stripped = ARGV_LIST_PUNCTUATION.replace_all(&joined, |_| " ".to_owned());
        let candidates: Vec<Vec<String>> = if stripped == joined {
            vec![segment]
        } else {
            let split_words = stripped
                .split(is_space)
                .filter(|word| !word.is_empty())
                .map(str::to_owned)
                .collect();
            vec![segment, split_words]
        };
        for tokens in &candidates {
            if segment_names_host_interpreter(tokens, NAME_KILLERS, host_interpreter) {
                return true;
            }
            if kill_verb_present
                && segment_names_host_interpreter(tokens, NAME_ENUMERATORS, host_interpreter)
            {
                return true;
            }
        }
    }
    false
}

/// Return true if `text` contains a gateway lifecycle command pattern.
#[must_use]
pub fn contains_gateway_lifecycle_command(
    text: &str,
    current_profile: Option<&str>,
    host_interpreter: &str,
) -> bool {
    if text.is_empty() {
        return false;
    }
    let stripped = strip_inert_heredoc_bodies(text, false);
    let normalized = SHELL_LINE_CONTINUATION.replace_all(&stripped, |_| " ".to_owned());
    if GATEWAY_LIFECYCLE_PATTERN.is_match(&normalized) {
        return true;
    }
    if let Some(found) = PROFILE_FLAG_LIFECYCLE_PATTERN.find(&normalized, 0)
        && let Some(named) = found.get(1).or_else(|| found.get(2))
        && let Some(current) = current_profile
        && !current.is_empty()
        && fold_case(unquoted(named.as_str()).trim_matches(is_space))
            == fold_case(current.trim_matches(is_space))
    {
        return true;
    }
    for segment in iter_command_segments(&normalized) {
        let joined = segment.join(" ");
        if GATEWAY_LIFECYCLE_PATTERN.is_match(&joined) {
            return true;
        }
        let cleaned = ARGV_LIST_PUNCTUATION.replace_all(&joined, |_| " ".to_owned());
        if cleaned != joined && GATEWAY_LIFECYCLE_PATTERN.is_match(&cleaned) {
            return true;
        }
    }
    (LAUNCHCTL_LIFECYCLE_VERBS_RE.is_match(&normalized)
        && HERMES_GATEWAY_LABEL_RE.is_match(&normalized))
        || contains_host_interpreter_kill(&normalized, host_interpreter)
}
