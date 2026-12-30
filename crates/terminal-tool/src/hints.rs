//! Notes for the model about an exit code and about a well-known failure.
//!
//! The tables, the patterns and the texts are copied from `tools/terminal_hints.py` and `tools/terminal_tool_result.py`
//! of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::borrow::Cow;

use regex::Captures;

use crate::text::{Pattern, python_words};

/// The errors are at the start of an output, so only this much of it is read.
const SCAN_CHARS: usize = 4000;

static UNKNOWN_FIELD: Pattern = Pattern::new(r#"Unknown JSON field: "?(\w+)"#);
static CONFLICT: Pattern = Pattern::new(r"(?m)^CONFLICT |Automatic merge failed|needs merge");
static MISSING_COMMAND: Pattern =
    Pattern::new(r"(?:bash: line \d+: |bash: |sh: \d*:? ?)?([\w.+-]+): command not found");
static MISSING_MODULE: Pattern =
    Pattern::new(r"(?:ModuleNotFoundError|ImportError): No module named '?([\w.]+)");
static ALREADY_THERE: Pattern = Pattern::new(r"(?:fatal|error):.*?'([^']+)' already exists");
static RATE_LIMIT: Pattern = Pattern::new(r"API rate limit|was submitted too quickly");
static NO_PERMISSION: Pattern = Pattern::new(r"Permission denied|EACCES");
/// The error of `bash` for the `cd` that stands in front of each command.
static FAILED_CD: Pattern =
    Pattern::new(r"\A(?:[A-Za-z]:)?[^:\n]*: (?:[^:\n]+ \d+ ?: )?cd: (.+): ([^:\n]+)\z");

/// The last program of a pipe that ends with 0 whatever came before it.
static ENDS_IN_FILTER: Pattern =
    Pattern::new(r"(?:\A|[^|])\|\s*(?:tail|head|cat|tee|less|more|wc|sort|uniq)\b[^|]*\z");
static ENDS_IN_FALLBACK: Pattern = Pattern::new(r"\|\|\s*(?:echo\b|printf\b|true\b|:\s|:\z)");
static FAILURE: Pattern = Pattern::new(concat!(
    r"error\[E\d+\]",
    r"|error: could not compile",
    r"|error: aborting due to",
    r"|Traceback \(most recent call last\)",
    r"|(?m:^(?:=+ )?\d+ failed)",
    r"|(?m:^FAILED (?:\S+::|\S+\.py))",
    r"|compilation terminated\.",
    r"|npm ERR!",
    r"|BUILD FAILED|Build FAILED",
    r"|FAILED: ",
    r"|(?m:^make(?:\[\d+\])?: \*\*\*)",
));
static TEST_RUNNER: Pattern =
    Pattern::new(r#"(?:^|[\s/'"])run_tests(?:\.sh|_parallel\.py)(?:[\s'";&|)]|\z)"#);
static FAILED_FILES: Pattern = Pattern::new(
    r"(?m)^=== Summary: \d+ files, \d+ tests passed, \d+ failed[^\n;]*; FAILED: [1-9]\d* of \d+ files?\b",
);
static CHAIN: Pattern = Pattern::new(r"\s*(?:\|\||&&|[|;])\s*");

/// Programs that only read. Their output can have the words of an error without a failure.
const READERS: [&str; 17] = [
    "grep",
    "rg",
    "ag",
    "find",
    "ls",
    "cat",
    "head",
    "tail",
    "jq",
    "awk",
    "sed",
    "strings",
    "zcat",
    "journalctl",
    "dmesg",
    "echo",
    "printf",
];

const CONFLICT_HINT: &str = "Git merge conflict. Do not retry this command. Resolve the conflicted files listed above \
    (edit, then `git add`), then continue (`git rebase --continue` / commit the merge) — or abort with `--abort`.";
const NO_PYTHON: &str = "This system has no bare `python` — use `python3`, or the project venv's interpreter (e.g. \
    .venv/bin/python).";
const NO_PIP: &str = "This system has no bare `pip` — use `pip3`, `python3 -m pip`, or the project venv's pip (e.g. \
    .venv/bin/pip).";
const RATE_LIMIT_HINT: &str = "GitHub API rate limit hit — immediate retries will keep failing. Continue with other \
    work and retry this operation later.";
const NO_PERMISSION_HINT: &str = "Permission denied. Check ownership/mode of the target path (`ls -la`); prefer a \
    user-writable location. Only escalate to sudo if the task genuinely requires it.";
const NOT_EXECUTABLE: &str = "Exit 126: the file was found but is not executable — `chmod +x` it or invoke it via its \
    interpreter (e.g. `bash script.sh`).";
const TIMED_OUT: &str = "Exit 124: the command hit its timeout. Raise timeout= (foreground max 600s) or run it with \
    background=true and notify_on_complete=true.";
const FILTER_HIDES_CODE: &str = "exit_code 0 here is the status of the last pipeline command (tail/head/cat/...), NOT of \
    the command before the pipe — and the output contains failure indicators. Treat this run as FAILED until proven \
    otherwise: re-run the command WITHOUT the pipe (output is auto-truncated and the full text is saved to a file, so \
    piping through tail/head is never needed) to get the real exit code.";
const FALLBACK_HIDES_CODE: &str = "exit_code 0 here is the status of the `||` fallback (echo/true), NOT of the command \
    before it — and the output contains failure indicators. Treat this run as FAILED until proven otherwise: re-run the \
    command bare to get its real exit code.";
const RUNNER_HIDES_CODE: &str = "The test runner reported failed files despite shell exit_code 0. Check the failed-file \
    summary before treating this as a pass; run the tests separately if needed.";

/// The first characters of a text.
fn head(text: &str) -> &str {
    text.char_indices()
        .nth(SCAN_CHARS)
        .map_or(text, |(end, _)| &text[..end])
}

/// The last characters of a text.
fn tail(text: &str) -> &str {
    text.char_indices()
        .nth_back(SCAN_CHARS - 1)
        .map_or(text, |(start, _)| &text[start..])
}

/// What an exit code means when it is no error, or which signal ended the command.
pub(crate) fn meaning_of_exit(command: &str, code: i32) -> Option<Cow<'static, str>> {
    if code == 0 {
        return None;
    }
    if let Some(note) = signal_note(code) {
        return Some(note.into());
    }
    // The last command of a chain gives the exit code.
    let last = CHAIN
        .get()
        .and_then(|chain| chain.split(command).last())
        .unwrap_or(command);
    let program = python_words(last)
        .find(|word| !word.contains('=') || word.starts_with('-'))
        .map_or("", |word| word.rsplit('/').next().unwrap_or(word));
    let meaning = match (program, code) {
        ("grep" | "egrep" | "fgrep" | "rg" | "ag" | "ack", 1) => "No matches found (not an error)",
        ("diff" | "colordiff", 1) => "Files differ (expected, not an error)",
        ("test" | "[", 1) => "Condition evaluated to false (expected, not an error)",
        ("find", 1) => "Some directories were inaccessible (partial results may still be valid)",
        ("curl", 6) => "Could not resolve host",
        ("curl", 7) => "Failed to connect to host",
        ("curl", 22) => "HTTP response code indicated error (e.g. 404, 500)",
        ("curl", 28) => "Operation timed out",
        ("git", 1) => "Non-zero exit (often normal — e.g. 'git diff' returns 1 when files differ)",
        _ => return None,
    };
    Some(meaning.into())
}

/// A code below zero is surely a signal. A code above 128 usually is one, but a program can also choose it.
fn signal_note(code: i32) -> Option<String> {
    let known = |signal| {
        Some(match signal {
            3 => "SIGQUIT (quit from keyboard)",
            4 => "SIGILL (illegal instruction — corrupt binary or wrong architecture)",
            6 => "SIGABRT (abort — assertion failure, fatal runtime error, or glibc abort)",
            7 => "SIGBUS (bus error — misaligned or unmapped memory access)",
            8 => "SIGFPE (fatal arithmetic error, e.g. integer division by zero)",
            9 => {
                "SIGKILL — often the kernel OOM killer on memory exhaustion, or an explicit kill -9"
            }
            11 => "SIGSEGV (segmentation fault — the program crashed)",
            13 => "SIGPIPE (wrote to a closed pipe — e.g. output piped to a reader that exited)",
            15 => "SIGTERM (terminated — kill/timeout or shutdown requested it to stop)",
            24 => "SIGXCPU (CPU time limit exceeded)",
            25 => "SIGXFSZ (file size limit exceeded)",
            _ => return None,
        })
    };
    if code < 0 {
        let signal = -code;
        // The mark for an interrupted command tells this one.
        if signal == 2 {
            return None;
        }
        return Some(known(signal).map_or_else(
            || {
                let name = match signal {
                    // Python has a name for the ends of this range only. The library has none.
                    34 => "SIGRTMIN".to_owned(),
                    64 => "SIGRTMAX".to_owned(),
                    _ => nix::sys::signal::Signal::try_from(signal)
                        .map_or_else(|_| format!("signal {signal}"), |name| name.to_string()),
                };
                format!("Command terminated by {name} (signal {signal})")
            },
            |note| format!("Command terminated by signal {signal}: {note}"),
        ));
    }
    let signal = code - 128;
    let note = (signal > 0).then(|| known(signal)).flatten()?;
    Some(format!(
        "Exit code {code} usually means the command was terminated by signal {signal}: {note}"
    ))
}

/// A warning when a command ends with 0 but its output looks like a failure that the shell hid.
pub(crate) fn hidden_failure(command: &str, output: &str) -> Option<&'static str> {
    let window = head(output);
    if command.is_empty() || window.is_empty() || READERS.contains(&first_program(command)) {
        return None;
    }
    if FAILURE.is_match(window) {
        if ENDS_IN_FILTER.is_match(command) {
            return Some(FILTER_HIDES_CODE);
        }
        if ENDS_IN_FALLBACK.is_match(command) {
            return Some(FALLBACK_HIDES_CODE);
        }
    }
    let is_failed_run = TEST_RUNNER.is_match(command)
        && (FAILED_FILES.is_match(window) || FAILED_FILES.is_match(tail(output)));
    is_failed_run.then_some(RUNNER_HIDES_CODE)
}

fn first_program(command: &str) -> &str {
    python_words(command)
        .find(|word| {
            !word.contains('=')
                || word.starts_with('=')
                || word.starts_with("./")
                || word.starts_with('/')
        })
        .map_or("", |word| word.rsplit('/').next().unwrap_or(word))
}

/// The next step after a failed command.
pub(crate) fn next_step(code: i32, output: &str) -> Option<Cow<'static, str>> {
    if code == 0 {
        return None;
    }
    if code == 126
        && let Some(hint) = failed_cd(output)
    {
        return Some(hint.into());
    }
    let window = head(output);
    known_failure(window).or(match code {
        126 => Some(NOT_EXECUTABLE.into()),
        124 => Some(TIMED_OUT.into()),
        _ => None,
    })
}

/// The first failure in the order of the table, which is the order of how often they happen.
fn known_failure(output: &str) -> Option<Cow<'static, str>> {
    let find =
        |pattern: &'static Pattern| pattern.get().and_then(|pattern| pattern.captures(output));
    let first = |found: &Captures<'_>| found.get(1).map_or("", |name| name.as_str()).to_owned();
    if let Some(found) = find(&UNKNOWN_FIELD) {
        return Some(
            format!(
                "The installed gh does not support the JSON field '{}'. The valid field list is printed in the output \
                 above — retry using only fields from that list.",
                first(&found)
            )
            .into(),
        );
    }
    if CONFLICT.is_match(output) {
        return Some(CONFLICT_HINT.into());
    }
    if let Some(found) = find(&MISSING_COMMAND) {
        let missing = first(&found);
        return Some(match missing.as_str() {
            "python" => NO_PYTHON.into(),
            "pip" => NO_PIP.into(),
            _ => format!(
                "`{missing}` is not installed or not on PATH. Verify with `which {missing}`; install it or use an \
                 absolute path instead of retrying the same command."
            )
            .into(),
        });
    }
    if let Some(found) = find(&MISSING_MODULE) {
        return Some(
            format!(
                "Python cannot import '{}'. Most often the wrong interpreter is running: activate the project venv \
                 (e.g. `source .venv/bin/activate`) or invoke its python directly. Only pip install if the package is \
                 genuinely absent from that venv.",
                first(&found)
            )
            .into(),
        );
    }
    if let Some(found) = find(&ALREADY_THERE) {
        return Some(
            format!(
                "'{}' already exists — retrying unchanged will keep failing. Reuse it, choose another name, or delete \
                 it first if it is genuinely stale.",
                first(&found)
            )
            .into(),
        );
    }
    if RATE_LIMIT.is_match(output) {
        return Some(RATE_LIMIT_HINT.into());
    }
    NO_PERMISSION
        .is_match(output)
        .then_some(NO_PERMISSION_HINT.into())
}

/// The command never ran, because its shell could not enter the folder.
fn failed_cd(output: &str) -> Option<String> {
    let end = tail(output).trim_end_matches(crate::text::is_python_space);
    let line = end.rsplit('\n').next().unwrap_or(end);
    let found = FAILED_CD.get()?.captures(line)?;
    Some(format!(
        "The command never ran: ferrmes could not enter its working directory {} ({}) before running it, so a `cd` inside \
         the command cannot help. Pass `workdir` set to an accessible directory (on each call while this one stays \
         unusable).",
        &found[1], &found[2]
    ))
}

/// The output without its color codes and other escape sequences.
pub(crate) fn strip_ansi(text: &str) -> String {
    static ESCAPE: Pattern = Pattern::new(concat!(
        r"\x1b(?:\[[\x30-\x3f]*[\x20-\x2f]*[\x40-\x7e]",
        r"|\](?s:.*?)(?:\x07|\x1b\\)",
        r"|[PX^_](?s:.*?)(?:\x1b\\)",
        r"|[\x20-\x2f]+[\x30-\x7e]",
        r"|[\x30-\x7e])",
        r"|\x{9b}[\x30-\x3f]*[\x20-\x2f]*[\x40-\x7e]",
        r"|\x{9d}(?s:.*?)(?:\x07|\x{9c})",
        r"|[\x{80}-\x{9f}]",
    ));
    ESCAPE.replace_all(text, "")
}
