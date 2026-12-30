//! The bash scripts around a command. The first one saves the state of a login shell in a file. Each later one loads that
//! file, runs the command and saves the new state.
//!
//! The scripts are copied from `terminal_backends/environment_session_env.py` of Hermes Agent v1.0.8 (MIT, see
//! `test-kit/HERMES-LICENSE`).

use std::collections::BTreeSet;

use crate::text::quote;

/// The number of the pipe in the shell that takes the secret exports out. Hermes takes any free number. A command can
/// open the numbers up to 9 by itself, and it must not close or fill this pipe that way.
pub(crate) const SECRETS_OUT: i32 = 39;
/// The number of the open snapshot in the shell.
pub(crate) const SNAPSHOT_IN: i32 = 38;
/// The number of the pipe in the shell that brings the secret exports of that snapshot back.
pub(crate) const SECRETS_IN: i32 = 37;

const SNAPSHOT_TEMP_SUFFIX: &str = ".tmp.XXXXXXXXXX";
const SNAPSHOT_TEMP: &str = "\"$__hermes_snap_tmp\"";

/// Names whose value is a credential by convention. Such an export still reaches the next command, but not in the file.
const SECRET_NAMES: [&str; 27] = [
    "*_TOKEN",
    "*_TOKENS",
    "TOKEN",
    "*AUTHTOKEN",
    "*_KEY",
    "KEY",
    "*APIKEY",
    "*PRIVATEKEY",
    "*_KEY_ID",
    "*_ACCESS_KEY*",
    "*_CLIENT_ID",
    "*_SECRET",
    "*_SECRET_*",
    "SECRET",
    "*PASSWORD",
    "*_PASSWD",
    "PASSWD",
    "*_PASS",
    "PASS",
    "*_PWD",
    "*_AUTH",
    "*_BEARER",
    "*_DSN",
    "*_CREDENTIAL*",
    "*_CREDS*",
    "*COOKIE*",
    "*_WEBHOOK*",
];
/// Names whose value may hold `user:password@`. The script looks at their values only, so it does not read every value.
const URL_NAMES: [&str; 7] = [
    "*URL*",
    "*URI*",
    "*_DSN*",
    "*PROXY*",
    "*DATABASE*",
    "*CONN*",
    "*_HOST*",
];
/// A cheap list that covers both lists above. bash tests every export against it, and the few that pass against the exact lists.
const CANDIDATE_NAMES: [&str; 17] = [
    "*TOKEN*",
    "*KEY*",
    "*SECRET*",
    "*PASS*",
    "*PWD*",
    "*AUTH*",
    "*BEARER*",
    "*DSN*",
    "*CRED*",
    "*COOKIE*",
    "*WEBHOOK*",
    "*_CLIENT_ID",
    "*UR[LI]*",
    "*PROXY*",
    "*DATABASE*",
    "*CONN*",
    "*_HOST*",
];

/// The marks that a script prints around the facts it reports. They hold the id of the shell, so no output has them by chance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Markers {
    pub(crate) cwd: String,
    pub(crate) cwd_fallback: String,
    pub(crate) pipe: String,
}

impl Markers {
    pub(crate) fn new(shell_id: &str) -> Self {
        Self {
            cwd: format!("__HERMES_CWD_{shell_id}__"),
            cwd_fallback: format!("__HERMES_CWDFB_{shell_id}__"),
            pipe: format!("__HERMES_PIPE_{shell_id}__"),
        }
    }
}

/// What both scripts need to save the state of the shell.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Dump<'a> {
    /// The file that the script writes.
    pub(crate) snapshot: &'a str,
    /// Names that never stay in the snapshot. Each command gets its own values for them.
    pub(crate) excluded: &'a BTreeSet<String>,
    /// Names that are secret whatever they are called.
    pub(crate) secret_names: &'a BTreeSet<String>,
    /// The id of this dump. The first line of the snapshot names it.
    pub(crate) generation: &'a str,
}

/// A name that bash accepts for a variable.
pub(crate) fn is_shell_name(name: &str) -> bool {
    let mut letters = name.bytes();
    letters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == b'_')
        && letters.all(|letter| letter.is_ascii_alphanumeric() || letter == b'_')
}

/// The target of `cd`. A leading `~` stays outside the quotes, so the shell still puts the home folder there.
pub(crate) fn quote_cd_target(cwd: &str) -> String {
    match cwd {
        "~" => "~".to_owned(),
        "~/" => "$HOME".to_owned(),
        _ => match cwd.strip_prefix("~/") {
            Some(rest) => format!("$HOME/{}", quote(rest)),
            None => quote(cwd),
        },
    }
}

/// `cd` into the folder of the chat. With a mark, a missing folder leads to its nearest parent that exists, then to the
/// home folder, then to `/`, and the script prints where it landed. Without a mark a missing folder is refused.
fn change_dir(target: &str, fallback_marker: Option<&str>) -> String {
    let Some(marker) = fallback_marker else {
        return format!("builtin cd -- {target} || exit 126");
    };
    format!(
        "builtin cd -- {target} 2>/dev/null || {{ __hermes_d={target}\n\
         while [ -n \"$__hermes_d\" ] && ! builtin cd -- \"$__hermes_d\" 2>/dev/null; do\n\
         \x20 case $__hermes_d in /*/*|[!/]*/*) __hermes_d=${{__hermes_d%/*}};; /?*) __hermes_d=/;; *) __hermes_d=;; esac\n\
         done\n\
         [ -n \"$__hermes_d\" ] || builtin cd -- \"$HOME\" 2>/dev/null || builtin cd / || exit 126\n\
         printf '\\n{marker}%s{marker}\\n' \"$(pwd -P)\"; }}"
    )
}

/// Whether the script may read the status of each part of the last pipeline. An open heredoc would take the added line as
/// its text, and a backslash at the end would join it.
fn can_read_pipe_status(command: &str) -> bool {
    !command.contains("<<") && !command.ends_with('\\')
}

/// The pattern with each letter in both cases. `compgen -X` of bash 3.2 ignores `nocasematch`.
fn in_any_case(pattern: &str) -> String {
    let mut result = String::new();
    let mut letters = pattern.chars();
    while let Some(letter) = letters.next() {
        if letter == '[' {
            result.push('[');
            for inside in letters.by_ref().take_while(|inside| *inside != ']') {
                result.push(inside.to_ascii_uppercase());
                result.push(inside.to_ascii_lowercase());
            }
            result.push(']');
        } else if letter.is_ascii_alphabetic() {
            result.push('[');
            result.push(letter.to_ascii_uppercase());
            result.push(letter.to_ascii_lowercase());
            result.push(']');
        } else {
            result.push(letter);
        }
    }
    result
}

/// The lines that send each secret export through the pipe and drop it before `export -p` writes the file. A write that
/// fails still drops the value and leaves out the closing record, so the program then keeps nothing of that dump.
fn hand_off_secrets(names: &BTreeSet<String>, generation: &str) -> String {
    let names: Vec<&str> = names
        .iter()
        .map(String::as_str)
        .filter(|name| is_shell_name(name))
        .collect();
    let secret = [&SECRET_NAMES[..], &names].concat().join("|");
    let url = URL_NAMES.join("|");
    let mut candidates: Vec<String> = CANDIDATE_NAMES.map(in_any_case).to_vec();
    candidates.extend(names.iter().map(|name| (*name).to_owned()));
    let candidates = candidates.join("|");
    format!(
        "builtin set +e; builtin trap '' PIPE; builtin shopt -s extglob; \
         __hermes_ifs=${{IFS-}}; IFS=$'\\n'; __hermes_bad=; \
         builtin printf '__hermes_sgen=%s\\n' {generation}; \
         __hermes_c=$(builtin compgen -A export -X '!@({candidates})'); builtin shopt -s nocasematch; \
         for __hermes_v in $__hermes_c; do \
         case \"$__hermes_v\" in {secret}) ;; {url}) \
         case \"${{!__hermes_v-}}\" in *://*:*@*) ;; *) continue ;; esac ;; *) continue ;; esac; \
         {{ builtin printf '%s=' \"$__hermes_v\" && builtin declare -p \"$__hermes_v\" && builtin printf '\\0'; }} \
         >&{SECRETS_OUT} 2>/dev/null || __hermes_bad=1; \
         builtin export -n \"$__hermes_v\"; builtin unset \"$__hermes_v\" 2>/dev/null; done; \
         [ -z \"$__hermes_bad\" ] && builtin printf '\\0' >&{SECRETS_OUT} 2>/dev/null; \
         IFS=$__hermes_ifs; builtin unset __hermes_v __hermes_c __hermes_ifs __hermes_bad; "
    )
}

/// The part of a script that writes the exports of the shell into a new file, without the names of one chat or one call.
///
/// The names go away with `unset` before `export -p`. A filter over its lines is not safe: bash 3.2 prints a value with a
/// new line over more lines, so a part of a foreign text would stay in the file and run at the next command.
fn write_exports(dump: &Dump<'_>) -> String {
    let mut extra = String::new();
    for name in dump.excluded.iter().filter(|name| !name.is_empty()) {
        extra.push(' ');
        extra.push_str(&quote(name));
    }
    let handoff = hand_off_secrets(dump.secret_names, dump.generation);
    format!(
        "{{ ( unset ${{!HERMES_SESSION_*}} ${{!HERMES_CRON_AUTO_DELIVER_*}} \
         AI_AGENT HERMES_AGENT \
         HERMES_DELEGATED_CHILD_CONTEXT HERMES_CRON_SESSION \
         ${{!HERMES_RPC_*}} HERMES_KERNEL_DIR \
         HERMES_UI_SESSION_ID{extra} 2>/dev/null; \
         builtin export -n SHELLOPTS BASHOPTS 2>/dev/null; \
         {handoff}export -p; ) || true; }} \
         >| {SNAPSHOT_TEMP}"
    )
}

fn print_cwd(marker: &str) -> String {
    format!("printf '\\n{marker}%s{marker}\\n' \"$(pwd -P)\"")
}

/// The script of the login shell. It saves the exports, functions and aliases that the profile of the user makes.
///
/// It writes a temporary file and moves it over the snapshot, so another command never loads a half file.
pub(crate) fn first_script(cwd: &str, markers: &Markers, dump: &Dump<'_>) -> String {
    let snapshot = quote(dump.snapshot);
    let template = quote(&format!("{}{SNAPSHOT_TEMP_SUFFIX}", dump.snapshot));
    let exports = write_exports(dump);
    let target = quote_cd_target(cwd);
    let print_cwd = print_cwd(&markers.cwd);
    format!(
        "umask 077\n\
         __hermes_snap_tmp=$(mktemp {template}) || exit 1\n\
         {exports}\n\
         __hermes_fns=$(declare -F | awk '{{print $3}}' | grep -vE '^_[^_]') || true\n\
         [ -n \"$__hermes_fns\" ] && declare -f $__hermes_fns >> {SNAPSHOT_TEMP} 2>/dev/null || true\n\
         alias -p >> {SNAPSHOT_TEMP}\n\
         echo 'shopt -s expand_aliases' >> {SNAPSHOT_TEMP}\n\
         echo 'set +e' >> {SNAPSHOT_TEMP}\n\
         echo 'set +u' >> {SNAPSHOT_TEMP}\n\
         mv -f {SNAPSHOT_TEMP} {snapshot} || rm -f {SNAPSHOT_TEMP}\n\
         builtin cd -- {target} 2>/dev/null || true\n\
         {print_cwd}\n"
    )
}

/// How one command runs in its script.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CommandScript<'a> {
    pub(crate) command: &'a str,
    pub(crate) cwd: &'a str,
    pub(crate) markers: &'a Markers,
    pub(crate) dump: Dump<'a>,
    /// False when the login shell gave no snapshot. The command then runs without the state of earlier commands.
    pub(crate) has_snapshot: bool,
    /// False when the setting says that exports of a command do not stay.
    pub(crate) keeps_exports: bool,
    /// Whether a missing folder leads to a parent of it.
    pub(crate) falls_back: bool,
}

/// The script of a command up to the command itself: load the snapshot, and change the folder. bash counts the line in its
/// messages from the start of this script, and Python the place of a character that it cannot write.
pub(crate) fn before_command(script: &CommandScript<'_>) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut restore: Vec<String> = Vec::new();
    // The values of these names come from the environment of this call, so the snapshot must not replace them.
    for name in script.dump.excluded {
        let present = format!("_HERMES_RUNTIME_PASSTHROUGH_{name}_PRESENT");
        let value = format!("_HERMES_RUNTIME_PASSTHROUGH_{name}_VALUE");
        lines.push(format!("{present}=${{{name}+x}}"));
        lines.push(format!("{value}=${{{name}-}}"));
        restore.push(format!(
            "if [ \"${present}\" = x ]; then export {name}=\"${value}\"; else unset {name}; fi"
        ));
        restore.push(format!("unset {present} {value}"));
    }
    if script.has_snapshot {
        lines.push(format!(
            "source /dev/fd/{SNAPSHOT_IN} >/dev/null 2>&1 || true"
        ));
        // `read` ends with 1 at the end of the pipe, which `set -e` of the user would take as an error.
        lines.push(format!(
            "IFS= builtin read -r -d '' __hermes_d <&{SECRETS_IN} || :; builtin eval \"${{__hermes_d-}}\"; \
             builtin unset __hermes_d __hermes_sgen"
        ));
    }
    lines.append(&mut restore);
    let fallback_marker = script
        .falls_back
        .then_some(script.markers.cwd_fallback.as_str());
    lines.push(
        "export AI_AGENT=\"${AI_AGENT:-hermes-agent}\" HERMES_AGENT=\"${HERMES_AGENT:-true}\""
            .to_owned(),
    );
    lines.push("export GIT_PAGER=\"${GIT_PAGER:-cat}\" PAGER=\"${PAGER:-cat}\"".to_owned());
    lines.push(change_dir(&quote_cd_target(script.cwd), fallback_marker));
    lines.push("eval '".to_owned());
    lines.join("\n")
}

/// The script of one command: what comes before it, then run it, save the exports and print the marks.
pub(crate) fn command_script(script: &CommandScript<'_>) -> String {
    let escaped = script.command.replace('\'', "'\\''");
    let reads_pipe_status = can_read_pipe_status(script.command);
    let status = if reads_pipe_status {
        // The status list must be read inside the same `eval`. The left side of `&&` keeps `set -e` and `trap ERR` quiet.
        "\n\n__hermes_rc=$? __hermes_ps=(\"${PIPESTATUS[@]}\"); (exit $__hermes_rc) && :"
    } else {
        ""
    };
    let closed_inputs = if script.has_snapshot {
        format!(" {SNAPSHOT_IN}>&- {SECRETS_IN}<&-")
    } else {
        String::new()
    };
    let start = before_command(script);
    let mut lines = vec![format!(
        "{start}{escaped}{status}' {SECRETS_OUT}>&-{closed_inputs}"
    )];
    lines.push("__hermes_ec=$?".to_owned());
    lines.push("umask 077".to_owned());
    if script.has_snapshot && script.keeps_exports {
        let snapshot = quote(script.dump.snapshot);
        let template = quote(&format!("{}{SNAPSHOT_TEMP_SUFFIX}", script.dump.snapshot));
        let exports = write_exports(&script.dump);
        lines.push(format!(
            "__hermes_snap_tmp=$(mktemp {template}) && \
             {{ {exports} \
             && mv -f {SNAPSHOT_TEMP} {snapshot}; }} \
             2>/dev/null || rm -f {SNAPSHOT_TEMP} 2>/dev/null || true"
        ));
    }
    if reads_pipe_status {
        let marker = &script.markers.pipe;
        lines.push(format!(
            "printf '\\n{marker}%s{marker}\\n' \"${{__hermes_ps[*]-}}\""
        ));
    }
    lines.push(print_cwd(&script.markers.cwd));
    lines.push("exit $__hermes_ec".to_owned());
    lines.join("\n")
}

/// The value between the last pair of marks in the output, and the output without that line.
pub(crate) fn split_marker(output: &str, marker: &str) -> Option<(Option<String>, String)> {
    let last = output.rfind(marker)?;
    // Hermes looks back 4096 characters. A path is shorter.
    let search_start = output[..last]
        .char_indices()
        .rev()
        .nth(4095)
        .map_or(0, |(at, _)| at);
    let first = search_start + output[search_start..last].rfind(marker)?;
    let value = &output[first + marker.len()..last];
    let line_start = output[..first].rfind('\n').unwrap_or(first);
    let after = last + marker.len();
    let line_end = output[after..]
        .find('\n')
        .map_or(output.len(), |at| after + at + 1);
    let rest = [&output[..line_start], &output[line_end..]].concat();
    Some(((!value.is_empty()).then(|| value.to_owned()), rest))
}
