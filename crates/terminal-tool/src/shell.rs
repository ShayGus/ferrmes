//! The shell of a chat: each command runs in a new `bash` that starts with the state of the last one.
//!
//! The rules are copied from `terminal_backends/environment.py`, `environment_output.py` and `local.py` of Hermes Agent
//! v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::io::{self, PipeReader, Read as _, Write as _};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use command_fds::{CommandFdExt as _, FdMapping};
use ferrmes_redact::KnownSecrets;
use ferrmes_types::python_text::escaped;
use regex::Regex;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use serde_json::Value;
use uuid::Uuid;

use crate::askpass::{self, CAPABILITY_PROBE};
use crate::capture::{Capture, CaptureSettings, spill_path};
use crate::child_env::{KeyRules, Place, command_env};
use crate::errors::{of_start, runtime_error, to_argument};
use crate::handoff::{Arrival, Handoff};
use crate::home::{shell_folder, temporary_folder};
use crate::host::Host;
use crate::loggers;
use crate::paths::{absolute, can_run, entries, nearest_usable, normal};
use crate::processes::Running;
use crate::script::{
    CommandScript, Dump, Markers, SECRETS_IN, SECRETS_OUT, SNAPSHOT_IN, before_command,
    command_script, first_script, is_shell_name, split_marker,
};
use crate::sudo;
use crate::text::{python_strip, quote};

/// How long the first login shell has to read the profile of the user.
const PROFILE_LIMIT: u32 = 30;
const PLAIN_SHELL_LIMIT: u32 = 15;
const PROBE_LIMIT: u32 = 3;
/// How long a finished command waits for the reader of its output.
const READER_WAIT: Duration = Duration::from_secs(2);
const INPUT_WAIT: Duration = Duration::from_secs(5);
/// After the end of the shell, a program that it left in the background can hold the pipe open. This many quiet checks
/// end the reading.
const QUIET_CHECKS: u32 = 3;
const QUIET: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 100_000_000,
};

const NO_SHELL: &str = "No shell found. ferrmes needs bash (Git for Windows on Windows). \
     Run `hermes pm install` or reinstall the bundle.";
const NO_SHELL_LOG: &str = "No shell found. Hermes needs bash (Git for Windows on Windows). \
     Run `hermes pm install` or reinstall the bundle.";

static EXPORTED_NAME: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?m)^(?:declare -[A-Za-z-]+|export) ([A-Za-z_][A-Za-z0-9_]*)").ok()
});

/// The time limit of a command. The answer shows it as the model wrote it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TimeLimit {
    pub(crate) seconds: f64,
    pub(crate) shown: String,
}

impl From<u32> for TimeLimit {
    fn from(seconds: u32) -> Self {
        Self::from_seconds(seconds.into())
    }
}

impl TimeLimit {
    pub(crate) fn from_seconds(seconds: i64) -> Self {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a limit of this size is not a number of seconds that anybody waits"
        )]
        Self {
            seconds: seconds as f64,
            shown: seconds.to_string(),
        }
    }

    /// The limit from a number in JSON. Nothing for another type.
    pub(crate) fn from_json(value: &Value) -> Option<Self> {
        // A yes is the number 1 in Python, and its text is `True`.
        if value.as_bool() == Some(true) {
            return Some(Self {
                seconds: 1.0,
                shown: "True".to_owned(),
            });
        }
        Some(Self {
            seconds: value.as_f64()?,
            shown: ferrmes_tools::json_fmt::python_json(value),
        })
    }

    pub(crate) fn duration(&self) -> Duration {
        // A setting can be a negative number, and then the time is over at once.
        if self.seconds < 0.0 {
            return Duration::ZERO;
        }
        Duration::try_from_secs_f64(self.seconds).unwrap_or(Duration::MAX)
    }
}

/// How the next command starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Start {
    /// With the snapshot of the first login shell.
    Snapshot,
    /// As a login shell each time, because the first one failed.
    Login,
    /// Without the profile, because a login shell does not work on this computer.
    Plain,
}

#[derive(Debug)]
struct State {
    cwd: String,
    start: Start,
}

/// A chat's shell.
#[derive(Debug)]
pub(crate) struct Shell {
    id: String,
    snapshot: String,
    markers: Markers,
    handoff: Handoff,
    keeps_exports: bool,
    limit: TimeLimit,
    state: Mutex<State>,
    takes_askpass: OnceLock<bool>,
}

/// A folder that is gone and the one that the command ran in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fallback {
    pub(crate) requested: String,
    pub(crate) used: String,
}

/// What one tool call gives to its commands.
pub(crate) struct CallFacts<'a> {
    pub(crate) host: &'a Host,
    pub(crate) keys: &'a KeyRules,
    pub(crate) is_stopped: &'a (dyn Fn() -> bool + Sync),
}

impl fmt::Debug for CallFacts<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CallFacts")
            .field("host", self.host)
            .finish_non_exhaustive()
    }
}

/// One command of the model.
#[derive(Debug)]
pub(crate) struct Order<'a> {
    /// In the form of [`ferrmes_types::python_text`].
    pub(crate) command: &'a str,
    pub(crate) cwd: &'a str,
    pub(crate) limit: &'a TimeLimit,
    /// Whether a folder that is gone leads to a parent of it.
    pub(crate) falls_back: bool,
    pub(crate) max_chars: usize,
    pub(crate) secrets: Arc<KnownSecrets>,
    pub(crate) sudo: &'a sudo::Access,
}

/// What a command gave.
#[derive(Debug, Default)]
pub(crate) struct Outcome {
    pub(crate) output: String,
    pub(crate) code: i32,
    /// The messages of `sudo` in the output before secrets were hidden.
    pub(crate) sudo_messages: BTreeSet<String>,
    pub(crate) pipe_status: Option<Vec<i64>>,
    /// The folder at the end of the command. Nothing when the command did not reach its end.
    pub(crate) cwd: Option<String>,
    pub(crate) fallback: Option<Fallback>,
    /// The file with the whole output and its length, when the output was too long.
    pub(crate) file: Option<(PathBuf, usize)>,
}

/// A script and how its shell starts.
struct Launch<'a> {
    /// In the form of [`ferrmes_types::python_text`].
    script: String,
    is_login: bool,
    /// The dump of exports that the script makes. A probe makes none.
    dump: Option<(&'a str, &'a BTreeSet<String>)>,
    input: Option<String>,
}

struct Spawned {
    running: Running,
    output: PipeReader,
    writer: Option<mpsc::Receiver<()>>,
    arrival: Option<Arrival>,
}

impl Shell {
    /// Starts the shell of a chat. The profile of the user runs once, and later commands load what it exported. `limit` is
    /// the one of the command that needs the shell, and it stays the one for each command without a limit of its own.
    pub(crate) fn open(
        facts: &CallFacts<'_>,
        cwd: &str,
        keeps_exports: bool,
        limit: &TimeLimit,
    ) -> Self {
        let id = Uuid::new_v4().simple().to_string()[..12].to_owned();
        let folder = shell_folder(facts.host);
        let shell = Self {
            snapshot: format!("{}/hermes-snap-{id}.sh", trimmed(&folder)),
            markers: Markers::new(&id),
            id,
            handoff: Handoff::default(),
            keeps_exports,
            limit: limit.clone(),
            state: Mutex::new(State {
                cwd: first_cwd(facts.host, cwd),
                start: Start::Login,
            }),
            takes_askpass: OnceLock::new(),
        };
        shell.read_profile(facts);
        shell
    }

    pub(crate) fn id(&self) -> &str {
        &self.id
    }

    pub(crate) fn limit(&self) -> &TimeLimit {
        &self.limit
    }

    /// The script of a command in `cwd` up to the command itself.
    pub(crate) fn before_command(&self, facts: &CallFacts<'_>, cwd: &str) -> io::Result<String> {
        let excluded = facts.keys.excluded(&self.captured_names(facts.host));
        let start = self.state().start;
        let script = before_command(&CommandScript {
            command: "",
            cwd: &escaped(cwd),
            markers: &self.markers,
            dump: Dump {
                snapshot: &self.snapshot,
                excluded: &excluded,
                secret_names: &BTreeSet::new(),
                generation: "",
            },
            has_snapshot: start == Start::Snapshot,
            keeps_exports: self.keeps_exports,
            falls_back: false,
        });
        if start != Start::Login {
            return Ok(script);
        }
        let env = command_env(facts.host, facts.keys, Place::Foreground)?;
        let path = env.get(OsStr::new("PATH")).map(OsString::as_os_str);
        Ok(login_script(facts.host, &script, path))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn cwd(&self) -> String {
        self.state().cwd.clone()
    }

    fn read_profile(&self, facts: &CallFacts<'_>) {
        let start = match self.save_profile(facts) {
            Ok(cwd) => {
                if let Some(cwd) = cwd {
                    self.state().cwd = cwd;
                }
                tracing::info!(
                    target: loggers::ENVIRONMENT,
                    "Session snapshot created (session={}, cwd={})",
                    self.id,
                    self.cwd()
                );
                Start::Snapshot
            }
            Err(error) => self.start_without_profile(facts, &error),
        };
        self.state().start = start;
    }

    fn save_profile(&self, facts: &CallFacts<'_>) -> Result<Option<String>, String> {
        let excluded = facts.keys.excluded(&self.captured_names(facts.host));
        let secret_names = self.secret_names(facts.host);
        let generation = Uuid::new_v4().simple().to_string();
        let script = first_script(
            &self.cwd(),
            &self.markers,
            &Dump {
                snapshot: &self.snapshot,
                excluded: &excluded,
                secret_names: &secret_names,
                generation: &generation,
            },
        );
        let launch = Launch {
            script,
            is_login: true,
            dump: Some((&generation, &excluded)),
            input: None,
        };
        let mut outcome = self
            .run_quietly(facts, launch, &PROFILE_LIMIT.into())
            .map_err(|error| error.to_string())?;
        if outcome.code != 0 {
            return Err(format!(
                "snapshot bootstrap failed with exit code {}",
                outcome.code
            ));
        }
        self.read_marks(&mut outcome, &mut Marked::default());
        Ok(outcome.cwd)
    }

    fn start_without_profile(&self, facts: &CallFacts<'_>, error: &str) -> Start {
        let log_error = if error == NO_SHELL {
            NO_SHELL_LOG
        } else {
            error
        };
        let probe = Launch::probe("true");
        let id = &self.id;
        let detail = match self.run_quietly(facts, probe, &PLAIN_SHELL_LIMIT.into()) {
            Ok(outcome) if outcome.code == 0 => {
                tracing::warn!(
                    target: loggers::ENVIRONMENT,
                    "init_session failed (session={id}): {log_error} — \
                     login bash unusable; falling back to non-login bash -c"
                );
                return Start::Plain;
            }
            Ok(_) => python_strip(log_error).to_owned(),
            Err(probe) => {
                let probe_text = probe.to_string();
                let log_probe = if probe_text == NO_SHELL {
                    NO_SHELL_LOG
                } else {
                    probe_text.as_str()
                };
                format!("{log_error}; non-login probe: {log_probe}")
            }
        };
        tracing::warn!(
            target: loggers::ENVIRONMENT,
            "init_session failed (session={id}): {detail} — falling back to bash -l per command"
        );
        Start::Login
    }

    /// Runs one command and gives its output with the secrets hidden.
    pub(crate) fn run(&self, facts: &CallFacts<'_>, order: &Order<'_>) -> io::Result<Outcome> {
        let ready = sudo::prepare(order.command, order.sudo, &order.secrets, &|probe| {
            self.answers_probe(facts, probe)
        });
        let command = sudo::rewrite_compound_background(&ready.command);
        let command = askpass::fill_time_limit(&command, order.limit.seconds);
        let shell_cwd = self.cwd();
        let requested = if order.cwd.is_empty() {
            shell_cwd.clone()
        } else {
            order.cwd.to_owned()
        };
        let (cwd, mut fallback) = if order.falls_back {
            self.usable_cwd(facts.host, &requested)
        } else {
            (requested.clone(), None)
        };
        let moves = order.falls_back || order.cwd.is_empty() || order.cwd == shell_cwd;

        let excluded = facts.keys.excluded(&self.captured_names(facts.host));
        let secret_names = self.secret_names(facts.host);
        let generation = Uuid::new_v4().simple().to_string();
        let start = self.state().start;
        let script = command_script(&CommandScript {
            command: &command,
            cwd: &escaped(&cwd),
            markers: &self.markers,
            dump: Dump {
                snapshot: &self.snapshot,
                excluded: &excluded,
                secret_names: &secret_names,
                generation: &generation,
            },
            has_snapshot: start == Start::Snapshot,
            keeps_exports: self.keeps_exports,
            falls_back: order.falls_back,
        });
        let launch = Launch {
            script,
            is_login: start == Start::Login,
            dump: Some((&generation, &excluded)),
            input: ready.input,
        };
        let capture = Capture::new(CaptureSettings {
            max_chars: order.max_chars,
            spill: Some(spill_path(&facts.host.hermes_home)),
            leading: order
                .falls_back
                .then_some(self.markers.cwd_fallback.as_str()),
            trailing: vec![&self.markers.pipe, &self.markers.cwd],
            watch: sudo::watch(),
            secrets: Arc::clone(&order.secrets),
        });
        let spawned = self.spawn(facts, launch)?;
        let (mut outcome, mut marked) = wait(spawned, capture, order.limit, facts.is_stopped);
        self.read_marks(&mut outcome, &mut marked);
        if moves && let Some(cwd) = &outcome.cwd {
            self.state().cwd.clone_from(cwd);
        }
        if order.falls_back {
            let used = marked.leading.or_else(|| {
                // A login shell can print something before the line.
                let (used, output) = split_marker(&outcome.output, &self.markers.cwd_fallback)?;
                outcome.output = output;
                used
            });
            if let Some(used) = used.filter(|used| !used.is_empty()) {
                fallback.get_or_insert(Fallback {
                    requested: cwd,
                    used,
                });
            }
        }
        outcome.fallback = fallback;
        Ok(outcome)
    }

    /// Whether a short script ends with 0. An error counts as a no.
    fn answers_probe(&self, facts: &CallFacts<'_>, probe: sudo::Probe) -> bool {
        let runs = |script| {
            self.run_quietly(facts, Launch::probe(script), &PROBE_LIMIT.into())
                .is_ok_and(|outcome| outcome.code == 0)
        };
        match probe {
            sudo::Probe::NeedsNoPassword => runs("sudo -n true"),
            sudo::Probe::TakesAskpass => *self.takes_askpass.get_or_init(|| runs(CAPABILITY_PROBE)),
        }
    }

    /// Runs a script of ferrmes itself. The whole output stays.
    fn run_quietly(
        &self,
        facts: &CallFacts<'_>,
        launch: Launch<'_>,
        limit: &TimeLimit,
    ) -> io::Result<Outcome> {
        let capture = Capture::new(CaptureSettings {
            max_chars: usize::MAX / 8,
            spill: None,
            leading: None,
            trailing: Vec::new(),
            watch: None,
            secrets: Arc::new(KnownSecrets::new()),
        });
        let spawned = self.spawn(facts, launch)?;
        Ok(wait(spawned, capture, limit, facts.is_stopped).0)
    }

    /// Takes the marked lines out of the output.
    fn read_marks(&self, outcome: &mut Outcome, marked: &mut Marked) {
        let mut value = |marker: &str| match marked.trailing.remove(marker) {
            Some(value) => value,
            None => split_marker(&outcome.output, marker).and_then(|(value, output)| {
                outcome.output = output;
                value
            }),
        };
        let status = value(&self.markers.pipe);
        let cwd = value(&self.markers.cwd);
        outcome.pipe_status = status.and_then(|status| {
            status
                .split_whitespace()
                .map(|code| code.parse().ok())
                .collect()
        });
        outcome.cwd = cwd.filter(|cwd| !cwd.is_empty() && Path::new(cwd).is_dir());
    }

    /// The folder where the command can start. The second value tells when it is not the requested one.
    pub(crate) fn usable_cwd(&self, host: &Host, cwd: &str) -> (String, Option<Fallback>) {
        let expanded = host.expand_user(cwd);
        let resolved = if expanded.as_os_str().is_empty() {
            expanded
        } else {
            Path::new(&self.cwd()).join(expanded)
        };
        let usable = nearest_usable(&resolved, &temporary_folder(&host.env));
        if usable == resolved {
            return (cwd.to_owned(), None);
        }
        let used = usable.to_string_lossy().into_owned();
        let fallback = Fallback {
            requested: cwd.to_owned(),
            used: used.clone(),
        };
        (used, Some(fallback))
    }

    /// The names of secrets whose exports must never go into the file: the ones of `.env` and each one that went through
    /// the memory before.
    fn secret_names(&self, host: &Host) -> BTreeSet<String> {
        let mut names = self.handoff.names();
        names.extend(
            host.secret_names
                .iter()
                .filter(|name| is_shell_name(name))
                .cloned(),
        );
        names
    }

    /// Each name that a command can get: from the program, from the memory, and from the snapshot.
    fn captured_names(&self, host: &Host) -> BTreeSet<String> {
        let mut names = self.handoff.names();
        names.extend(
            host.env
                .keys()
                .filter_map(|name| name.to_str())
                .map(str::to_owned),
        );
        if let Ok(snapshot) = fs::read(&self.snapshot)
            && let Some(pattern) = EXPORTED_NAME.as_ref()
        {
            let snapshot = String::from_utf8_lossy(&snapshot);
            names.extend(
                pattern
                    .captures_iter(&snapshot)
                    .filter_map(|found| found.get(1))
                    .map(|name| name.as_str().to_owned()),
            );
        }
        names
    }

    fn spawn(&self, facts: &CallFacts<'_>, launch: Launch<'_>) -> io::Result<Spawned> {
        let host = facts.host;
        let bash = find_bash(host)?;
        let env = command_env(host, facts.keys, Place::Foreground)?;
        let mut fds = Vec::new();
        let mut arrival = None;
        if let Some((generation, excluded)) = launch.dump {
            let snapshot = Path::new(&self.snapshot);
            if !launch.is_login {
                let (file, secrets) = self.handoff.open_snapshot(snapshot, excluded)?;
                fds.push(mapped(file, SNAPSHOT_IN));
                fds.push(mapped(secrets, SECRETS_IN));
            }
            let (writer, coming) = self.handoff.receive(snapshot, generation)?;
            fds.push(mapped(writer, SECRETS_OUT));
            arrival = Some(coming);
        }
        let script = if launch.is_login {
            login_script(
                host,
                &launch.script,
                env.get(OsStr::new("PATH")).map(OsString::as_os_str),
            )
        } else {
            launch.script
        };
        let (output, stdout) = io::pipe()?;
        let mut command = Command::new(&bash);
        if launch.is_login {
            command.arg("-l");
        }
        command
            .arg("-c")
            .arg(to_argument(&script)?)
            .env_clear()
            .envs(&env)
            .current_dir(nearest_usable(
                Path::new(&self.cwd()),
                &temporary_folder(&host.env),
            ))
            .stdin(if launch.input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stderr(stdout.try_clone()?)
            .stdout(stdout);
        command.fd_mappings(fds).map_err(io::Error::other)?;
        let mut running = Running::start(command).map_err(|error| of_start(&error, &bash))?;
        let writer = launch
            .input
            .zip(running.take_stdin())
            .map(|(text, stdin)| write_input(text, stdin))
            .transpose()?;
        Ok(Spawned {
            running,
            output,
            writer,
            arrival,
        })
    }

    /// Removes the files of the shell and forgets the secrets.
    pub(crate) fn close(&self) {
        let path = Path::new(&self.snapshot);
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let stem = name.trim_end_matches(".sh");
        let (half, child) = (format!("{name}.tmp."), format!("{stem}-"));
        let mut files = vec![path.to_owned()];
        if let Some(folder) = path.parent()
            && let Ok(found) = fs::read_dir(folder)
        {
            files.extend(found.filter_map(Result::ok).filter_map(|entry| {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                (name.starts_with(&half) || (name.starts_with(&child) && name.contains(".sh")))
                    .then(|| entry.path())
            }));
        }
        for file in files {
            // A file that is already gone is what the caller wants.
            fs::remove_file(file).ok();
        }
        self.handoff.forget();
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        self.close();
    }
}

impl Launch<'_> {
    fn probe(script: &str) -> Self {
        Self {
            script: script.to_owned(),
            is_login: false,
            dump: None,
            input: None,
        }
    }
}

fn mapped(file: impl Into<OwnedFd>, child_fd: i32) -> FdMapping {
    FdMapping {
        parent_fd: file.into(),
        child_fd,
    }
}

fn trimmed(folder: &Path) -> String {
    let folder = folder.to_string_lossy();
    folder.trim_end_matches('/').to_owned()
}

/// The folder of the first command. A relative one starts at the folder of the program.
fn first_cwd(host: &Host, cwd: &str) -> String {
    let launch = std::env::current_dir().ok();
    let current = launch
        .clone()
        .or_else(|| host.user_home())
        .unwrap_or_else(|| PathBuf::from("~"));
    let shown = |path: &Path| path.to_string_lossy().into_owned();
    if cwd.is_empty() {
        return shown(&current);
    }
    let expanded = host.expand_user(cwd);
    if expanded.is_absolute() {
        return shown(&expanded);
    }
    let candidate = if launch.is_some() {
        absolute(&expanded)
    } else {
        normal(&current.join(&expanded))
    };
    // A name that is the end of the current folder means that folder, not a second one inside it.
    let tail = normal(&expanded);
    if !candidate.is_dir() && tail != Path::new(".") && current.ends_with(&tail) {
        return shown(&current);
    }
    shown(&candidate)
}

/// The `bash` of the computer: the one on `PATH`, or a usual place for a service whose `PATH` is short.
fn find_bash(host: &Host) -> io::Result<PathBuf> {
    let path = host
        .env
        .get(OsStr::new("PATH"))
        .map_or(OsStr::new("/bin:/usr/bin"), |path| path.as_os_str());
    let user = host.variable("USER");
    let home = host.variable("HOME");
    let named = |folder: &str, value: Option<&String>, variable: &str| match value {
        Some(value) => folder.replace(variable, value),
        None => folder.to_owned(),
    };
    let usual = [
        "/usr/bin".to_owned(),
        "/bin".to_owned(),
        "/run/current-system/sw/bin".to_owned(),
        named("/etc/profiles/per-user/$USER/bin", user.as_ref(), "$USER"),
        named("$HOME/.nix-profile/bin", home.as_ref(), "$HOME"),
        "/nix/var/nix/profiles/default/bin".to_owned(),
    ];
    let login_shell = host
        .variable("SHELL")
        .map(PathBuf::from)
        .filter(|shell| shell.file_name() == Some(OsStr::new("bash")));
    entries(path)
        .into_iter()
        .chain(usual.map(PathBuf::from))
        .map(|folder| folder.join("bash"))
        .chain(login_shell)
        .find(|path| can_run(path))
        .ok_or_else(|| runtime_error(NO_SHELL))
}

/// The shell for a program in the background: the login shell of the user, when it takes the same options as `bash`.
pub(crate) fn find_shell(host: &Host) -> io::Result<PathBuf> {
    const LIKE_BASH: [&str; 6] = ["bash", "zsh", "sh", "dash", "ksh", "mksh"];
    let login_shell = host.variable("SHELL").map(PathBuf::from).filter(|shell| {
        let name = shell.file_name().unwrap_or_default();
        can_run(shell) && LIKE_BASH.iter().any(|known| name == *known)
    });
    login_shell.map_or_else(|| find_bash(host), Ok)
}

/// Puts the files of the user and the folders of `PATH` that a profile dropped in front of the script.
fn login_script(host: &Host, script: &str, path: Option<&OsStr>) -> String {
    let files = host.shell_init_files();
    let mut lines = Vec::new();
    if !files.is_empty() {
        lines.push("set +e".to_owned());
        lines.extend(files.iter().map(|file| {
            let file = file.replace('\'', "'\\''");
            format!("[ -r '{file}' ] && . '{file}' 2>/dev/null || true")
        }));
    }
    lines.push(with_dropped_folders(script, path));
    lines.join("\n")
}

/// Puts back the folders of `PATH` that a profile of the user drops. They go to the end, so each command that the
/// profile finds stays the same one.
pub(crate) fn with_dropped_folders(script: &str, path: Option<&OsStr>) -> String {
    let mut folders: Vec<String> = Vec::new();
    let path = path.unwrap_or_default().to_string_lossy();
    for folder in path.split(':').filter(|folder| !folder.is_empty()) {
        // A relative folder counts from the folder of the shell, so only an absolute one can be checked here.
        let exists = !folder.starts_with('/') || Path::new(folder).is_dir();
        let folder = quote(folder);
        if exists && !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    if folders.is_empty() {
        return script.to_owned();
    }
    format!(
        "for __hermes_p in {}; do \
         case \":$PATH:\" in *\":$__hermes_p:\"*) ;; *) PATH=\"${{PATH:+$PATH:}}$__hermes_p\" ;; esac; \
         done; unset __hermes_p; export PATH\n{script}",
        folders.join(" ")
    )
}

/// Writes the text for the command in a thread, because a full pipe would stop the caller.
fn write_input(
    text: String,
    mut stdin: std::process::ChildStdin,
) -> io::Result<mpsc::Receiver<()>> {
    let (done, end) = mpsc::channel();
    thread::Builder::new()
        .name("terminal-input".to_owned())
        .spawn(move || {
            // A command that does not read its input closes the pipe. That is normal.
            stdin.write_all(text.as_bytes()).ok();
            drop(stdin);
            done.send(()).ok();
        })?;
    Ok(end)
}

/// The values between the marks of a script.
#[derive(Debug, Default)]
struct Marked {
    leading: Option<String>,
    trailing: std::collections::BTreeMap<String, Option<String>>,
}

/// Waits for the end of the shell, the time limit or a stop.
fn wait(
    mut spawned: Spawned,
    capture: Capture,
    limit: &TimeLimit,
    is_stopped: &(dyn Fn() -> bool + Sync),
) -> (Outcome, Marked) {
    let capture = Arc::new(Mutex::new(capture));
    let reader = read_output(
        spawned.output,
        spawned.running.has_ended(),
        Arc::clone(&capture),
    );
    let started = Instant::now();
    let mut pause = Duration::from_millis(2);
    let (code, suffix) = loop {
        if let Some(code) = spawned.running.poll() {
            break (code, None);
        }
        if is_stopped() {
            spawned.running.stop();
            break (130, Some("\n[Command interrupted]".to_owned()));
        }
        if started.elapsed() > limit.duration() {
            spawned.running.stop();
            break (
                124,
                Some(format!("\n[Command timed out after {}s]", limit.shown)),
            );
        }
        thread::sleep(pause);
        // The first checks are close together, so a short command does not wait for a long pause.
        if started.elapsed() >= Duration::from_millis(50) {
            pause = pause.mul_f64(1.5).min(Duration::from_millis(200));
        }
    };
    if let Ok(reader) = reader {
        reader.end();
    }
    if let Some(writer) = spawned.writer
        && suffix.is_none()
    {
        writer.recv_timeout(INPUT_WAIT).ok();
    }
    let mut capture = capture.lock().unwrap_or_else(PoisonError::into_inner);
    let mut output = capture.render(suffix.as_deref().unwrap_or_default());
    if code == 124 && suffix.is_some() && capture.total_chars() == 0 {
        output = output.split_off(output.len() - output.trim_start().len());
    }
    let kept = capture.finish();
    if let Some(arrival) = spawned.arrival {
        arrival.wait();
    }
    let outcome = Outcome {
        output,
        code,
        sudo_messages: kept.seen,
        file: kept.file,
        ..Outcome::default()
    };
    let marked = Marked {
        leading: kept.leading,
        trailing: kept.marked,
    };
    (outcome, marked)
}

/// The thread that reads the output of a command.
struct Reader {
    ended: mpsc::Receiver<()>,
    must_end: Arc<AtomicBool>,
}

impl Reader {
    /// Waits for the end of the output. A program in the background can still write after the wait. Then the answer has
    /// what came until now, and the pipe closes, so that program gets an error for its next text.
    fn end(self) {
        if self.ended.recv_timeout(READER_WAIT) == Err(mpsc::RecvTimeoutError::Timeout) {
            self.must_end.store(true, Ordering::Release);
            // The thread sees the sign after one quiet check. It ends without a message only after a panic.
            self.ended.recv().ok();
        }
    }
}

/// Reads the output in a thread.
fn read_output(
    mut output: PipeReader,
    has_ended: Arc<AtomicBool>,
    capture: Arc<Mutex<Capture>>,
) -> io::Result<Reader> {
    let (done, ended) = mpsc::channel();
    let must_end = Arc::new(AtomicBool::new(false));
    let is_over = Arc::clone(&must_end);
    thread::Builder::new()
        .name("terminal-output".to_owned())
        .spawn(move || {
            let mut decoder = Decoder::default();
            let keep = |text: &str| {
                capture
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(text);
            };
            let mut quiet_checks = 0;
            let mut bytes = vec![0; 4096];
            while !is_over.load(Ordering::Acquire) {
                let mut waiting = [PollFd::new(&output, PollFlags::IN)];
                match poll(&mut waiting, Some(&QUIET)) {
                    Ok(0) => {
                        if has_ended.load(Ordering::Acquire) {
                            quiet_checks += 1;
                            if quiet_checks >= QUIET_CHECKS {
                                break;
                            }
                        }
                    }
                    Ok(_) => match output.read(&mut bytes) {
                        Ok(0) => break,
                        Ok(length) => {
                            keep(&decoder.decode(&bytes[..length]));
                            quiet_checks = 0;
                        }
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                        Err(_) => break,
                    },
                    Err(Errno::INTR) => {}
                    Err(_) => break,
                }
            }
            keep(decoder.finish());
            // The message says that the pipe is closed.
            drop(output);
            done.send(()).ok();
        })?;
    Ok(Reader { ended, must_end })
}

/// Turns bytes into text. A letter can come in two parts, and bytes that are no text become U+FFFD as in Python.
#[derive(Debug, Default)]
pub(crate) struct Decoder {
    waiting: Vec<u8>,
}

impl Decoder {
    pub(crate) fn decode(&mut self, bytes: &[u8]) -> String {
        self.waiting.extend_from_slice(bytes);
        let mut text = String::new();
        let mut rest = self.waiting.as_slice();
        loop {
            match std::str::from_utf8(rest) {
                Ok(valid) => {
                    text.push_str(valid);
                    rest = &[];
                    break;
                }
                Err(error) => {
                    let (valid, bad) = rest.split_at(error.valid_up_to());
                    text.push_str(&String::from_utf8_lossy(valid));
                    let Some(length) = error.error_len() else {
                        rest = bad;
                        break;
                    };
                    text.push('\u{fffd}');
                    rest = &bad[length..];
                }
            }
        }
        self.waiting = rest.to_vec();
        text
    }

    /// The sign for a letter whose second part never came.
    pub(crate) fn finish(&mut self) -> &'static str {
        if std::mem::take(&mut self.waiting).is_empty() {
            ""
        } else {
            "\u{fffd}"
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    struct LogBuf(Arc<Mutex<Vec<u8>>>);
    impl io::Write for LogBuf {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn no_shell_shows_ferrmes_and_logs_hermes() {
        assert_eq!(
            NO_SHELL,
            "No shell found. ferrmes needs bash (Git for Windows on Windows). \
             Run `hermes pm install` or reinstall the bundle."
        );
        assert_eq!(
            NO_SHELL_LOG,
            "No shell found. Hermes needs bash (Git for Windows on Windows). \
             Run `hermes pm install` or reinstall the bundle."
        );

        let dir = tempfile::tempdir().unwrap();
        let host = Host::new(
            crate::host::EnvMap::default(),
            dir.path().to_owned(),
            ferrmes_yaml::Yaml::Null,
        );
        let keys = KeyRules::new(&host, &crate::child_env::Passthrough::default());
        let is_stopped = || false;
        let facts = CallFacts {
            host: &host,
            keys: &keys,
            is_stopped: &is_stopped,
        };
        let shell = Shell::open(&facts, "", false, &PLAIN_SHELL_LIMIT.into());
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&bytes);
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || LogBuf(Arc::clone(&sink)))
            .finish();
        let _start = tracing::subscriber::with_default(subscriber, || {
            shell.start_without_profile(&facts, NO_SHELL)
        });
        let logged = String::from_utf8(bytes.lock().unwrap().clone()).unwrap();
        assert!(logged.contains(NO_SHELL_LOG), "{logged}");
        assert!(!logged.contains("ferrmes needs bash"), "{logged}");
    }
}
