//! What the command line of a program says about it. The rules are those of `holders.py` of Hermes.

use std::{fs, os::unix::ffi::OsStrExt, path::Path};

use crate::{
    files::{LOG, SHARED_MEMORY, beside, folder::profile_home},
    hermes_format::{abspath, is_whitespace, normpath},
};

const PROGRAMS: [&str; 3] = ["hermes", "hermes-agent", "hermes-acp"];
const PYTHON_MODULES: [&str; 2] = ["acp_adapter", "hermes_cli.main"];
const PYTHON_SCRIPTS: [&str; 2] = ["hermes_cli/main.py", "run_agent.py"];

/// The arguments of a program, with its name first.
pub(crate) fn command_line(pid: u32) -> Option<Vec<String>> {
    let bytes = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_suffix('\0').unwrap_or(&text);
    (!bytes.is_empty()).then(|| text.split('\0').map(str::to_owned).collect())
}

/// The same on each system.
pub(crate) fn words(pid: u32) -> Option<Vec<String>> {
    #[cfg(target_os = "macos")]
    let words = arguments(pid);
    #[cfg(not(target_os = "macos"))]
    let words = command_line(pid);
    words.filter(|words| !words.is_empty())
}

/// The system gives nothing for a program of another user.
#[cfg(target_os = "macos")]
pub(crate) fn arguments(pid: u32) -> Option<Vec<String>> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

    let pid = Pid::from_u32(pid);
    let mut system = System::new().ok()?;
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        false,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always),
    );
    let arguments = system.process(pid)?.cmd().iter();
    let arguments = arguments.map(|argument| argument.to_string_lossy().into_owned());
    Some(arguments.collect())
}

/// `PID 123 (hermes gateway run)`.
pub(crate) fn describe(pid: u32) -> String {
    describe_arguments(pid, words(pid).unwrap_or_default())
}

fn describe_arguments(pid: u32, mut arguments: Vec<String>) -> String {
    const SHOWN: usize = 80;
    let Some(program) = arguments.first_mut() else {
        return format!("PID {pid} (command line unavailable)");
    };
    if let Some((_, name)) = program.rsplit_once('/') {
        *program = name.to_owned();
    }
    let line = arguments.join(" ");
    let words: Vec<_> = line
        .split(is_whitespace)
        .filter(|word| !word.is_empty())
        .collect();
    let line: String = words.join(" ").chars().take(SHOWN).collect();
    format!("PID {pid} ({line})")
}

/// Whether the program is a Hermes that can have this database open.
pub(crate) fn can_be_hermes_on(
    arguments: &[String],
    database: &Path,
    hermes_home: Option<&Path>,
) -> bool {
    is_hermes(arguments) && !has_other_home(arguments, database, hermes_home)
}

fn is_hermes(arguments: &[String]) -> bool {
    let Some(program) = arguments.first() else {
        return false;
    };
    let program = program_name(program);
    if PROGRAMS.contains(&program.as_str()) {
        return true;
    }
    if !is_python(&program) {
        return false;
    }
    match python_target(arguments) {
        Some(Target::Module(name)) => {
            PYTHON_MODULES.contains(&name.to_lowercase().replace('\\', "/").as_str())
        }
        Some(Target::Script(path)) => {
            let path = path.to_lowercase().replace('\\', "/");
            PYTHON_SCRIPTS.iter().any(|script| {
                path.strip_suffix(script)
                    .is_some_and(|before| before.is_empty() || before.ends_with('/'))
            })
        }
        None => false,
    }
}

fn program_name(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    name.strip_suffix(".exe")
        .map_or(name.clone(), str::to_owned)
}

fn is_python(name: &str) -> bool {
    ["python", "pypy"].iter().any(|python| {
        name.strip_prefix(python)
            .is_some_and(|version| version.chars().all(|ch| ch == '.' || ch.is_numeric()))
    })
}

/// What Python runs.
#[derive(Debug, PartialEq)]
enum Target<'a> {
    Module(&'a str),
    Script(&'a str),
}

fn python_target(arguments: &[String]) -> Option<Target<'_>> {
    let mut rest = arguments.iter().skip(1).map(String::as_str);
    while let Some(argument) = rest.next() {
        match argument {
            "--" => return rest.next().map(Target::Script),
            "--check-hash-based-pycs" | "--jit" => {
                rest.next();
            }
            _ if argument.starts_with("--") => {}
            _ if argument.starts_with('-') && argument != "-" => {
                for (place, option) in argument.char_indices().skip(1) {
                    let value = &argument[place + option.len_utf8()..];
                    match option {
                        'c' => return None,
                        'm' if value.is_empty() => return rest.next().map(Target::Module),
                        'm' => return Some(Target::Module(value)),
                        'Q' | 'W' | 'X' => {
                            if value.is_empty() {
                                rest.next();
                            }
                            break;
                        }
                        _ => {}
                    }
                }
            }
            script => return Some(Target::Script(script)),
        }
    }
    None
}

/// The place of a home in an installation of Hermes. A command line has U+FFFD for an unknown byte and a path has the
/// byte, so the two are never the same.
struct Installation {
    root: Vec<u8>,
    /// The name of the profile, if the home belongs to one.
    profile: Option<Vec<u8>>,
}

impl Installation {
    fn of(home: &Path, hermes_home: Option<&Path>) -> Option<Self> {
        if let Some(profile) = profile_home(home, hermes_home) {
            return Some(Self {
                root: bytes(profile.parent()?.parent()?),
                profile: Some(profile.file_name()?.as_bytes().to_vec()),
            });
        }
        (home.file_name()? == ".hermes").then(|| Self {
            root: bytes(home),
            profile: None,
        })
    }

    /// Whether the path is in the home of another profile.
    fn has_other_profile(&self, path: &[u8]) -> bool {
        let root = self.root.strip_suffix(b"/").unwrap_or(&self.root);
        let rest = path.strip_prefix(root);
        let rest = rest.and_then(|rest| rest.strip_prefix(b"/profiles/"));
        rest.is_some_and(|rest| {
            let name = rest.split(|byte| *byte == b'/').next().unwrap_or_default();
            !name.is_empty() && Some(name) != self.profile.as_deref()
        })
    }
}

/// Whether the command line proves that the program works for another home. Without a proof, the answer is no.
///
/// One Hermes can work for each profile of a computer, so the path of the program itself proves nothing. In this order
/// count: the name of this database, the home or the profile that the command line selects, and then each other path.
pub(super) fn has_other_home(
    arguments: &[String],
    database: &Path,
    hermes_home: Option<&Path>,
) -> bool {
    let database = abspath(database);
    let home = database.parent().unwrap_or(&database);
    let installation = Installation::of(home, hermes_home);
    let files = [
        database.clone(),
        beside(&database, LOG),
        beside(&database, SHARED_MEMORY),
    ]
    .map(|file| bytes(&file));
    let home = bytes(home);
    let paths: Vec<_> = arguments
        .iter()
        .enumerate()
        .filter_map(|(place, argument)| Some((place, normpath(path_in(argument)?.as_bytes()))))
        .collect();
    if paths.iter().any(|(_, path)| files.contains(path)) {
        return false;
    }
    let selected = selected_home(arguments, &home, installation.as_ref());
    if selected == Some(Selected::Ours) {
        return false;
    }
    let mut has_proof = selected == Some(Selected::Other);
    for (place, path) in &paths {
        if let Some(installation) = &installation {
            if installation.has_other_profile(path) {
                has_proof = true;
                continue;
            }
            if !is_in(path, &home) && is_in(path, &installation.root) {
                continue;
            }
        }
        if is_in(path, &home) {
            return false;
        }
        if *place == 0 && installation.is_none() {
            continue;
        }
        let names: [&[u8]; 3] = [b"state.db", b"state.db-wal", b"state.db-shm"];
        let name = path.rsplit(|byte| *byte == b'/').next().unwrap_or(path);
        has_proof |= names.contains(&name) || path.windows(8).any(|part| part == b"/.hermes");
    }
    has_proof
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Selected {
    Ours,
    Other,
}

/// The home that `--hermes-home`, `HERMES_HOME=` or `--profile` selects.
fn selected_home(
    arguments: &[String],
    home: &[u8],
    installation: Option<&Installation>,
) -> Option<Selected> {
    let answer = |is_ours| {
        Some(if is_ours {
            Selected::Ours
        } else {
            Selected::Other
        })
    };
    let from_environment = || {
        let mut values = arguments.iter().rev();
        values.find_map(|argument| argument.strip_prefix("HERMES_HOME="))
    };
    let selected = option_value(arguments, &["--hermes-home"])
        .filter(|value| !value.is_empty())
        .or_else(from_environment)
        .filter(|value| !value.is_empty());
    if let Some(selected) = selected {
        return answer(normpath(selected.as_bytes()) == home);
    }
    let profile = option_value(arguments, &["--profile", "-p"]).filter(|name| !name.is_empty())?;
    match installation {
        Some(Installation {
            profile: Some(own), ..
        }) => answer(profile.as_bytes() == own),
        Some(_) => answer(profile == "default"),
        None => answer(false),
    }
}

/// The last value of `--name VALUE` or `--name=VALUE`.
fn option_value<'a>(arguments: &'a [String], names: &[&str]) -> Option<&'a str> {
    let mut value = None;
    let mut rest = arguments.iter().peekable();
    while let Some(argument) = rest.next() {
        if names.contains(&argument.as_str())
            && let Some(next) = rest.next()
        {
            value = Some(next.as_str());
            continue;
        }
        let own_value = names
            .iter()
            .find_map(|name| argument.strip_prefix(name)?.strip_prefix('='));
        value = own_value.or(value);
    }
    value
}

/// The absolute path in `/path` or in `--name=/path`.
fn path_in(argument: &str) -> Option<&str> {
    if argument.starts_with('/') {
        return Some(argument);
    }
    let (_, value) = argument.strip_prefix('-')?.split_once('=')?;
    value.starts_with('/').then_some(value)
}

fn bytes(path: &Path) -> Vec<u8> {
    path.as_os_str().as_bytes().to_vec()
}

fn is_in(path: &[u8], folder: &[u8]) -> bool {
    path.strip_prefix(folder)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(b"/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &[&str]) -> Vec<String> {
        line.iter().copied().map(str::to_owned).collect()
    }

    /// The cases of `test_fts_runtime_rebuild.py`.
    #[test]
    fn only_a_program_of_hermes_is_hermes() {
        for line in [
            &["/usr/local/bin/hermes", "gateway"] as &[_],
            &["/usr/local/bin/hermes-agent", "serve"],
            &["/usr/local/bin/hermes-acp", "--stdio"],
            &["/usr/bin/python3", "-m", "hermes_cli.main", "gateway"],
            &["/usr/bin/python3", "-m", "acp_adapter"],
            &["/usr/bin/python3", "-Im", "hermes_cli.main", "gateway"],
            &["/usr/bin/python3", "-mhermes_cli.main", "gateway"],
            &["/usr/bin/python3", "-W", "ignore", "-m", "hermes_cli.main"],
            &["/usr/bin/python3", "-Xdev", "-m", "hermes_cli.main"],
            &[
                "/opt/hermes-agent/.venv/bin/python",
                "/opt/hermes-agent/hermes_cli/main.py",
            ],
            &["python.exe", "--", "hermes_cli/main.py", "gateway"],
            &[
                "python3",
                "/opt/hermes-agent/run_agent.py",
                "--query",
                "hello",
            ],
        ] {
            assert!(is_hermes(&words(line)), "{line:?}");
        }
        for line in [
            &["journalctl", "-u", "hermes-agent.service"] as &[_],
            &["grep", "hermes-agent", "/var/log/syslog"],
            &[
                "/usr/sbin/tailscaled",
                "be-child",
                "ssh",
                "--cmd=python -m hermes_cli.main gateway",
            ],
            &[
                "tmux",
                "new-session",
                "/opt/hermes-agent/.venv/bin/hermes gateway",
            ],
            &["python3", "/opt/hermes-agent/tools/check_state.py"],
            &["hermes-monitor", "gateway"],
            &["hermesctl", "serve"],
            &["python3", "worker.py", "hermes_cli.main"],
            &["python3", "-m", "other.module", "hermes_cli.main"],
            &["python3", "-c", "hermes_cli.main"],
            &[
                "python3",
                "-Icprint('hermes_cli.main')",
                "hermes_cli/main.py",
            ],
            &[],
        ] {
            assert!(!is_hermes(&words(line)), "{line:?}");
        }
    }

    #[test]
    fn an_option_of_python_can_have_a_value() {
        for options in [
            &["-Q", "new"] as &[_],
            &["-W", "ignore::DeprecationWarning"],
            &["-Werror::DeprecationWarning"],
            &["-X", "utf8"],
            &["-Xtracemalloc=5"],
            &["-Xc"],
            &["--check-hash-based-pycs", "always"],
            &["--jit", "on"],
        ] {
            let module = [&["python3"], options, &["-m", "hermes_cli.main", "gateway"]].concat();
            assert_eq!(
                python_target(&words(&module)),
                Some(Target::Module("hermes_cli.main"))
            );
            let script = [&["python3"], options, &["/opt/run_agent.py", "--query"]].concat();
            assert_eq!(
                python_target(&words(&script)),
                Some(Target::Script("/opt/run_agent.py"))
            );
        }
    }

    /// The answer is that of `describe_holder_pid` in `holders.py` of Hermes.
    #[test]
    fn a_program_is_shown_by_its_name_and_the_start_of_its_words() {
        let long = "x".repeat(90);
        let line = words(&["/opt/bin/hermes", "gateway", " run\n", &long]);
        let expected = format!("PID 7 (hermes gateway run {})", "x".repeat(61));
        assert_eq!(describe_arguments(7, line), expected);
    }
}
