//! Finds a command that must not run in the foreground, and the folder names that the tool refuses.
//!
//! The rules and the texts are copied from `tools/terminal_tool_guards.py` of Hermes Agent v1.0.8 (MIT, see
//! `test-kit/HERMES-LICENSE`).

use ferrmes_approval::detection::shell_heredoc::strip_inert_heredoc_bodies;
use ferrmes_types::python_text::repr;
use regex::Regex;

use crate::text::{Pattern, is_python_space, python_words};

static SHELL_BACKGROUND: Pattern =
    Pattern::new(r"(?im)(?:^|[;&|]\s*|&&\s*|\|\|\s*|\$\(\s*)(?:nohup|disown|setsid)\b");
static BACKGROUND_SIGN: Pattern = Pattern::new(r"\s&\s|\s&\s*(?:#.*)?\n?\z");
static LAST_BACKGROUND_SIGN: Pattern = Pattern::new(r"\s&\s*\z");
/// Forms of `&` that start nothing in the background.
static OTHER_SIGNS: Pattern = Pattern::new(r"&&|\d*[<>]&(?:\d+|-)?|&>>?|\|&");
static SINGLE_QUOTED: Pattern = Pattern::new(r"'[^']*'");
static DOUBLE_QUOTED: Pattern = Pattern::new(r#""(?:[^"\\]|\\.)*""#);
static BACKTICKS: Pattern = Pattern::new(r"`[^`]*`");
static SERVER: Pattern = Pattern::new(concat!(
    r"(?i)\b(?:npm|pnpm|yarn|bun)\s+(?:run\s+)?(?:dev|start|serve|watch)\b",
    r"|\bdocker\s+compose\s+up\b",
    r"|\bnext\s+dev\b",
    r"|\bvite(?:\s|\z)",
    r"|\bnodemon\b",
    r"|\buvicorn\b",
    r"|\bgunicorn\b",
    r"|\bpython(?:3)?\s+-m\s+http\.server\b",
));
static SEPARATORS: Pattern = Pattern::new(r"[;&|\n]+");
static FD_REDIRECT: Pattern = Pattern::new(r"\d*[<>]&(?:\d+|-)?|&>>?");
static TO_NOWHERE: Pattern = Pattern::new(r"\d*>>?\s*/dev/null(?P<next>[\s)}]|\z)");
static ASSIGNMENT: Pattern = Pattern::new(r"^[A-Za-z_]\w*=");
static DURATION: Pattern = Pattern::new(r"^\d+(?:\.\d+)?[smhd]?\z");
/// What is not `str.isalnum` of Python and not one of the few signs.
static NOT_IN_FOLDER: Pattern = Pattern::new(r"[^\p{L}\p{N}/\\:_\-.~ +@=,]");
static PYTHON: Pattern = Pattern::new(r"^(?:python[\d.]*|py)\z");

/// Each of them runs its content, whatever the program around it does.
const SUBSTITUTIONS: [&str; 4] = ["$(", "`", "<(", ">("];
/// A longer command gets no excuse, which limits the work for a huge one.
const MAX_SEGMENTS: usize = 2000;
const LOG_FOLLOWERS: [&str; 8] = [
    "tail",
    "docker",
    "docker-compose",
    "podman",
    "nerdctl",
    "kubectl",
    "oc",
    "journalctl",
];
const PLAIN_PACKAGE_OPTIONS: [&str; 12] = [
    "-q",
    "--quiet",
    "-y",
    "--yes",
    "-g",
    "--global",
    "-v",
    "--verbose",
    "--no-cache",
    "--no-cache-dir",
    "--no-input",
    "--disable-pip-version-check",
];
const PLAIN_GIT_OPTIONS: [&str; 7] = [
    "--no-pager",
    "-P",
    "-p",
    "--paginate",
    "--bare",
    "--no-replace-objects",
    "--literal-pathspecs",
];
const SYSTEM_FOLDERS: [&str; 6] = [
    "/bin/",
    "/sbin/",
    "/usr/bin/",
    "/usr/sbin/",
    "/usr/local/bin/",
    "/opt/homebrew/bin/",
];
const TRANSPARENT: [&str; 10] = [
    "time", "then", "do", "else", "elif", "if", "while", "until", "!", "env",
];
const SUDO_FLAGS: [&str; 6] = ["-E", "-H", "-n", "-k", "-S", "-b"];
const COMPOSE_OPTIONS_WITH_VALUE: [&str; 7] = [
    "-f",
    "--file",
    "-p",
    "--project-name",
    "--project-directory",
    "--profile",
    "--env-file",
];
const DATA_COMMANDS: &str = "echo printf cat ls ll dir type grep egrep fgrep rg ag ack head wc stat du df file which \
    whereis whence rm rmdir mkdir cp mv ln touch chmod chown cd pushd test [ sed awk sort uniq cut tr jq yq tree \
    basename dirname realpath readlink diff cmp tar zip unzip fd find tail tee locate pgrep ps lsof curl wget git \
    export unset column nl base64 xxd od fold paste tac rev comm md5sum sha256sum shasum true false done fi esac";
const DOCKER_REPORTS: [&str; 7] = ["ps", "port", "config", "images", "version", "ls", "inspect"];
const PACKAGE_TOOLS: &str =
    "npm pnpm yarn bun pip pip3 uv poetry pdm pipx brew apt apt-get apk dnf conda cargo gem";
const PACKAGE_DATA_COMMANDS: &str = "install i add update up upgrade remove rm uninstall ls list view info show why \
    outdated audit ci pkg search freeze download sync lock";
const VITE_LAUNCHERS: [&str; 10] = [
    "npx", "bunx", "pnpx", "npm", "pnpm", "yarn", "bun", "exec", "dlx", "x",
];

const WRAPPER_ADVICE: &str = "Foreground command uses shell-level background wrappers (nohup/disown/setsid). \
    Re-send WITHOUT the wrapper as terminal(command=\"<cmd>\", background=true, notify_on_complete=true) so ferrmes \
    tracks the process, then run readiness checks and tests in separate commands.";
const SIGN_ADVICE: &str = "Foreground command uses '&' backgrounding. Re-send WITHOUT the '&' as \
    terminal(command=\"<cmd>\", background=true) — add notify_on_complete=true for bounded jobs — then run health \
    checks and tests in follow-up terminal calls.";
const SERVER_ADVICE: &str = "This foreground command appears to start a long-lived server/watch process. Run it with \
    background=true, verify readiness (health endpoint/log signal), then execute tests in a separate command.";

/// Why the tool refuses the name of a folder. A name has letters, digits and a few signs only.
pub(crate) fn workdir_refusal(workdir: &str) -> Option<String> {
    let found = NOT_IN_FOLDER.get().and_then(|sign| sign.find(workdir))?;
    Some(refusal_of_sign(&repr(found.as_str())))
}

/// `shown` is the sign in the words of Python.
pub(crate) fn refusal_of_sign(shown: &str) -> String {
    format!(
        "Blocked: workdir contains disallowed character {shown}. Use a simple filesystem path without shell metacharacters."
    )
}

/// Whether the command waits for the end of its input. A PTY never gives it one.
pub(crate) fn needs_pipe(command: &str) -> bool {
    let command = lower_words(command);
    command.starts_with("gh auth login") && command.contains("--with-token")
}

/// What the model should do with a command that belongs in the background.
pub(crate) fn foreground_advice(command: &str) -> Option<&'static str> {
    if asks_for_help(command) {
        return None;
    }
    let shown = hide_quotes(command);
    if SHELL_BACKGROUND.is_match(&shown) {
        Some(WRAPPER_ADVICE)
    } else if BACKGROUND_SIGN.is_match(&shown) {
        Some(SIGN_ADVICE)
    } else {
        starts_server(&shown).then_some(SERVER_ADVICE)
    }
}

/// The command without its last `&`, when this sign is the only thing that puts it in the background.
///
/// The caller must still check that both forms need the same permission.
pub(crate) fn without_last_sign(command: &str) -> Option<String> {
    if asks_for_help(command) || SUBSTITUTIONS.iter().any(|sign| command.contains(sign)) {
        return None;
    }
    let shown = hide_quotes(command);
    let command = command
        .trim_end_matches(is_python_space)
        .strip_suffix('&')?;
    if !LAST_BACKGROUND_SIGN.is_match(&shown) {
        return None;
    }
    let shown = shown.trim_end_matches(is_python_space);
    let shown = shown.strip_suffix('&').unwrap_or(shown);
    let is_simple = !shown.contains(['\n', '\r', ';', '#'])
        && !SHELL_BACKGROUND.is_match(shown)
        && !OTHER_SIGNS.replace_all(shown, "").contains('&');
    if !is_simple {
        return None;
    }
    let mut kept = command;
    while let Some(rest) = kept.strip_suffix(is_python_space) {
        let backslashes = rest.len() - rest.trim_end_matches('\\').len();
        // A space after a backslash belongs to the last word.
        if backslashes % 2 == 1 {
            break;
        }
        kept = rest;
    }
    (!kept.trim_matches(is_python_space).is_empty()).then(|| kept.to_owned())
}

fn lower_words(text: &str) -> String {
    let text = text.to_lowercase();
    python_words(&text).collect::<Vec<_>>().join(" ")
}

fn asks_for_help(command: &str) -> bool {
    let command = lower_words(command);
    command.contains(" --help")
        || command.ends_with(" -h")
        || command.contains(" --version")
        || command.ends_with(" -v")
}

fn hide_quotes(command: &str) -> String {
    // The closing word of a heredoc can have quotes itself, so its body goes first.
    let text = strip_inert_heredoc_bodies(command, true);
    let text = SINGLE_QUOTED.replace_all(&text, "''");
    let text = DOUBLE_QUOTED.replace_all(&text, "\"\"");
    BACKTICKS.replace_all(&text, "``")
}

/// Whether one of the words is the option: a short letter alone or in a group, or a long name with or without a value.
fn has_flag(args: &[&str], letters: &[char], names: &[&str]) -> bool {
    args.iter().any(|arg| {
        if arg.starts_with("--") {
            let name = arg.split_once('=').map_or(*arg, |(name, _)| name);
            names.contains(&name)
        } else {
            arg.starts_with('-') && arg.contains(letters)
        }
    })
}

/// Whether `git` runs a command that stands in its own words.
fn git_runs_command(args: &[&str]) -> bool {
    let mut args = args;
    while let [option, rest @ ..] = args
        && option.starts_with('-')
    {
        args = match *option {
            "-C" => rest.get(1..).unwrap_or_default(),
            option if PLAIN_GIT_OPTIONS.contains(&option) => rest,
            _ => return true,
        };
    }
    let Some((subcommand, rest)) = args.split_first() else {
        return false;
    };
    match *subcommand {
        "bisect" | "difftool" | "mergetool" | "filter-branch" => true,
        "submodule" => rest.contains(&"foreach"),
        "rebase" => has_flag(rest, &['x'], &[]) || rest.iter().any(|arg| arg.starts_with("--exec")),
        "grep" => rest
            .iter()
            .any(|arg| arg.starts_with("-O") || arg.starts_with("--open-files-in-pager")),
        _ => false,
    }
}

fn tail_follows(args: &[&str]) -> bool {
    has_flag(args, &['f', 'F'], &[]) || args.iter().any(|arg| arg.starts_with("--f"))
}

/// Whether a program that only shows data runs a command or never ends because of its words.
fn runs_or_follows(word: &str, args: &[&str]) -> bool {
    match word {
        "find" => args
            .iter()
            .any(|arg| matches!(*arg, "-exec" | "-execdir" | "-ok" | "-okdir")),
        "tail" => tail_follows(args),
        "git" => git_runs_command(args),
        "fd" => has_flag(args, &['x', 'X'], &["--exec", "--exec-batch"]),
        "rg" => has_flag(args, &[], &["--pre", "--hostname-bin"]),
        "ag" => has_flag(args, &[], &["--pager"]),
        "sort" => has_flag(args, &[], &["--compress-program"]),
        "tar" => {
            args.contains(&"-I")
                || has_flag(
                    args,
                    &[],
                    &[
                        "--to-command",
                        "--checkpoint-action",
                        "--use-compress-program",
                    ],
                )
        }
        _ => false,
    }
}

fn is_listed(list: &str, word: &str) -> bool {
    list.split_whitespace().any(|known| known == word)
}

fn without_openers(word: &str) -> &str {
    word.trim_start_matches(['(', '{'])
}

fn last_part(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The program that a part of the command starts, and its words. A wrapper with an unknown option is the program itself.
fn command_word<'a>(words: &'a [&'a str]) -> (String, &'a [&'a str]) {
    let mut at = 0;
    while let Some(&first) = words.get(at) {
        let mut word = without_openers(first).to_lowercase();
        // `./echo` is a script of the project. Only a folder of the system makes it the known program.
        if SYSTEM_FOLDERS.iter().any(|folder| word.starts_with(folder)) && !word.contains("..") {
            word = last_part(&word).to_string();
        }
        if word == "sudo" {
            at += 1;
            while let Some(option) = words.get(at).filter(|word| word.starts_with('-')) {
                at += match *option {
                    "-u" | "-g" => 2,
                    option if SUDO_FLAGS.contains(&option) => 1,
                    _ => return (word, &[]),
                };
            }
        } else if word == "timeout"
            && words
                .get(at + 1)
                .is_some_and(|next| DURATION.is_match(next))
        {
            at += 2;
        } else if word.is_empty()
            || TRANSPARENT.contains(&word.as_str())
            || ASSIGNMENT.is_match(first)
        {
            at += 1;
        } else {
            return (word, &words[at + 1..]);
        }
    }
    (String::new(), &[])
}

/// `vite build` and `vite optimize` end by themselves, but not with a watch option or behind another program.
fn is_vite_build(words: &[&str]) -> bool {
    let words: Vec<String> = words.iter().map(|word| word.to_lowercase()).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let vite = words.windows(2).position(|pair| {
        pair[0].rsplit(['/', '\\']).next() == Some("vite")
            && matches!(pair[1], "build" | "optimize")
    });
    vite.is_some_and(|at| {
        words[..at].iter().all(|word| {
            VITE_LAUNCHERS.contains(word) || word.starts_with('-') || ASSIGNMENT.is_match(word)
        }) && !has_flag(&words, &['w'], &["--watch"])
    })
}

fn after_compose_options<'a>(mut args: &'a [&'a str]) -> &'a [&'a str] {
    while let [option, rest @ ..] = args
        && option.starts_with('-')
    {
        args = if COMPOSE_OPTIONS_WITH_VALUE.contains(option) {
            rest.get(1..).unwrap_or_default()
        } else {
            rest
        };
    }
    args
}

/// `docker compose up -d` ends when the containers have started.
fn is_detached_compose(word: &str, args: &[&str]) -> bool {
    let ("docker", ["compose", own @ ..]) = (word, args) else {
        return false;
    };
    // The words after `--` belong to another program.
    let own = own.split(|arg| *arg == "--").next().unwrap_or_default();
    let own = after_compose_options(own);
    own.first() == Some(&"up") && own.iter().any(|arg| matches!(*arg, "-d" | "--detach"))
}

fn is_data_command(word: &str, args: &[&str]) -> bool {
    if word == "command" {
        return matches!(args.first(), Some(&("-v" | "-V")));
    }
    let args = if word == "uv" && args.first() == Some(&"pip") {
        &args[1..]
    } else if PYTHON.is_match(last_part(word)) && args.starts_with(&["-m", "pip"]) {
        &args[2..]
    } else if is_listed(PACKAGE_TOOLS, word) {
        args
    } else {
        return is_listed(DATA_COMMANDS, word) && !runs_or_follows(word, args);
    };
    args.iter()
        .find(|arg| !PLAIN_PACKAGE_OPTIONS.contains(arg))
        .is_some_and(|subcommand| is_listed(PACKAGE_DATA_COMMANDS, subcommand))
}

/// Whether a program follows a log, also behind a wrapper.
fn follows_logs(words: &[&str]) -> bool {
    let mut seen = Vec::new();
    for (at, word) in words.iter().enumerate() {
        let name = last_part(without_openers(word)).to_lowercase();
        if !LOG_FOLLOWERS.contains(&name.as_str()) || seen.contains(&name) {
            continue;
        }
        let rest: Vec<&str> = words[at + 1..]
            .iter()
            .map(|arg| arg.split(['>', ')', '}']).next().unwrap_or_default())
            .collect();
        let follows = match name.as_str() {
            "tail" => tail_follows(&rest),
            "journalctl" => has_flag(&rest, &['f'], &["--follow"]),
            _ => rest
                .iter()
                .position(|arg| *arg == "logs")
                .is_some_and(|logs| has_flag(&rest[logs + 1..], &['f'], &["--follow"])),
        };
        if follows {
            return true;
        }
        seen.push(name);
    }
    false
}

fn ends_soon(word: &str, args: &[&str]) -> bool {
    match word {
        "sleep" => !args.is_empty() && args.iter().all(|arg| DURATION.is_match(arg)),
        "docker" => {
            let own = args.strip_prefix(&["compose"]).unwrap_or(args);
            after_compose_options(own)
                .first()
                .is_some_and(|subcommand| DOCKER_REPORTS.contains(subcommand))
        }
        _ => false,
    }
}

/// What a part of a command does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Empty,
    /// It has the name of a server, but it only builds or checks something.
    Bounded,
    /// It leaves its server in the background by itself.
    Detached,
    /// It handles text and files, so the name of a server in it starts nothing.
    Data,
    EndsSoon,
    Other,
}

/// A part of a command between two separators.
#[derive(Debug)]
struct Segment {
    kind: Kind,
    names_server: bool,
    writes_file: bool,
    is_piped: bool,
}

impl Segment {
    fn read(text: &str, separator: &str) -> Self {
        let mut segment = Self {
            kind: Kind::Other,
            names_server: SERVER.is_match(text),
            writes_file: TO_NOWHERE.replace_all(text, " $next").contains('>'),
            is_piped: separator.contains('|') && !separator.contains("||"),
        };
        let body = text.trim_end_matches([')', '}', ' ', '\t', '\r']);
        let runs_more = SUBSTITUTIONS.iter().any(|sign| text.contains(sign));
        // One more `)` than `(` is a branch of a `case`, whose first word is a pattern.
        if runs_more || body.matches(')').count() > body.matches('(').count() {
            return segment;
        }
        let words: Vec<&str> = python_words(body).collect();
        let (word, args) = command_word(&words);
        let is_check = last_part(&word) == "gunicorn" && args.contains(&"--check-config");
        segment.kind = if text.trim_matches(is_python_space).is_empty() {
            Kind::Empty
        } else if is_check || is_vite_build(&words) {
            Kind::Bounded
        } else if is_detached_compose(&word, args) {
            Kind::Detached
        } else if is_data_command(&word, args) {
            Kind::Data
        } else if ends_soon(&word, args) {
            Kind::EndsSoon
        } else {
            Kind::Other
        };
        segment.writes_file |= word == "tee";
        segment
    }
}

/// The text without each `2>&1`, which separates nothing and writes nothing. `&>file` and `>&file` still write a file.
fn without_redirects(shown: &str, redirect: &Regex) -> String {
    let mut text = String::new();
    let (mut copied, mut at) = (0, 0);
    while let Some(found) = redirect.find_at(shown, at) {
        let is_after_digit =
            shown[..found.start()].ends_with(|letter: char| letter.is_ascii_digit());
        if is_after_digit && !found.as_str().starts_with('&') {
            // In `2>&1>&2` the second sign belongs to no redirect for Hermes, so its `&` is a separator.
            at = found.start() + 1;
            continue;
        }
        text.push_str(&shown[copied..found.start()]);
        let writes_file = found.as_str().starts_with("&>") || found.as_str().ends_with('&');
        text.push_str(if writes_file { " > " } else { " " });
        (copied, at) = (found.end(), found.end());
    }
    text.push_str(&shown[copied..]);
    text
}

fn starts_server(shown: &str) -> bool {
    if !SERVER.is_match(shown) {
        return false;
    }
    let (Some(redirect), Some(separators)) = (FD_REDIRECT.get(), SEPARATORS.get()) else {
        return true;
    };
    let text = without_redirects(shown, redirect);
    let texts: Vec<&str> = separators.split(&text).collect();
    if texts.len() > MAX_SEGMENTS
        || texts
            .iter()
            .any(|text| follows_logs(&python_words(text).collect::<Vec<_>>()))
    {
        return true;
    }
    let between = separators.find_iter(&text).map(|found| found.as_str());
    let segments: Vec<Segment> = texts
        .iter()
        .zip(between.chain([""]))
        .map(|(text, separator)| Segment::read(text, separator))
        .collect();

    // From the last part to the first, because each answer depends on what comes later.
    let mut reaches_runner = false;
    let mut writes_file = false;
    let mut is_harmless_after = true;
    let mut next_is_data = true;
    for segment in segments.iter().rev() {
        reaches_runner = segment.is_piped && (!next_is_data || reaches_runner);
        writes_file = segment.writes_file || (segment.is_piped && writes_file);
        let is_excused = match segment.kind {
            Kind::Bounded => true,
            Kind::Detached => is_harmless_after,
            Kind::Data => !reaches_runner && (!writes_file || is_harmless_after),
            Kind::Empty | Kind::EndsSoon | Kind::Other => false,
        };
        if segment.names_server && !is_excused {
            return true;
        }
        is_harmless_after &= matches!(segment.kind, Kind::Empty | Kind::Data | Kind::EndsSoon);
        next_is_data = segment.kind == Kind::Data;
    }
    false
}
