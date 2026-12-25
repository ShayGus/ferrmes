//! What the command line of a program says about it. The rules are those of `holders.py` of Hermes.

use std::{fs, path::Path};

use crate::files::{LOG, SHARED_MEMORY, beside, folder::profile_home};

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

/// The place of a home in an installation of Hermes.
struct Installation {
    root: String,
    /// The name of the profile, if the home belongs to one.
    profile: Option<String>,
}

impl Installation {
    fn of(home: &Path, hermes_home: Option<&Path>) -> Option<Self> {
        if let Some(profile) = profile_home(home, hermes_home) {
            return Some(Self {
                root: normal(&profile.parent()?.parent()?.to_string_lossy()),
                profile: Some(profile.file_name()?.to_string_lossy().into_owned()),
            });
        }
        (home.file_name()? == ".hermes").then(|| Self {
            root: normal(&home.to_string_lossy()),
            profile: None,
        })
    }

    /// Whether the path is in the home of another profile.
    fn has_other_profile(&self, path: &str) -> bool {
        let profiles = format!("{}/profiles/", self.root.trim_end_matches('/'));
        path.strip_prefix(&profiles).is_some_and(|rest| {
            let name = rest.split('/').next().unwrap_or_default();
            !name.is_empty() && Some(name) != self.profile.as_deref()
        })
    }
}

/// Whether the command line proves that the program works for another home. Without a proof, the answer is no.
///
/// One Hermes can work for each profile of a computer, so the path of the program itself proves nothing. In this order
/// count: the name of this database, the home or the profile that the command line selects, and then each other path.
fn has_other_home(arguments: &[String], database: &Path, hermes_home: Option<&Path>) -> bool {
    let database = std::path::absolute(database).unwrap_or_else(|_| database.to_owned());
    let home = database.parent().unwrap_or(&database);
    let installation = Installation::of(home, hermes_home);
    let files = [
        database.clone(),
        beside(&database, LOG),
        beside(&database, SHARED_MEMORY),
    ]
    .map(|file| normal(&file.to_string_lossy()));
    let home = normal(&home.to_string_lossy());
    let paths: Vec<_> = arguments
        .iter()
        .enumerate()
        .filter_map(|(place, argument)| Some((place, normal(path_in(argument)?))))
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
        let name = path.rsplit('/').next().unwrap_or(path);
        has_proof |= path.contains("/.hermes")
            || ["state.db", "state.db-wal", "state.db-shm"].contains(&name);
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
    home: &str,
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
        return answer(normal(selected) == home);
    }
    let profile = option_value(arguments, &["--profile", "-p"]).filter(|name| !name.is_empty())?;
    match installation {
        Some(Installation {
            profile: Some(own), ..
        }) => answer(profile == own),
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

fn is_in(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// `os.path.normpath`: the path without `.`, `..` and double slashes. It does not look at the disk. Two slashes at the
/// start stay, because they can have a meaning of their own.
fn normal(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    let is_absolute = path.starts_with('/');
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            ".." if is_absolute => {}
            part => parts.push(part),
        }
    }
    let root = if path.starts_with("//") && !path.starts_with("///") {
        "//"
    } else {
        "/"
    };
    let path = parts.join("/");
    match (is_absolute, path.is_empty()) {
        (true, _) => format!("{root}{path}"),
        (false, true) => ".".to_owned(),
        (false, false) => path,
    }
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

    /// The answers are those of Python 3.
    #[test]
    fn a_path_gets_the_form_of_python() {
        for (path, expected) in [
            ("/../a", "/a"),
            ("../../a", "../../a"),
            ("a/../../b", "../b"),
            ("a/./b//c/", "a/b/c"),
            ("a/..", "."),
            ("", "."),
            ("/..", "/"),
            ("//a/b", "//a/b"),
            ("//", "//"),
            ("///a", "/a"),
        ] {
            assert_eq!(normal(path), expected, "{path}");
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
}
