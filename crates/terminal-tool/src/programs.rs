//! Programs that go on in the background.
//!
//! The start, the reading and the stop are copied from `terminal_backends/process_registry.py` and
//! `process_registry_termination.py` of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::ffi::OsStr;
use std::fmt;
use std::fs::File;
use std::io::{self, Read as _, Write as _};
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use ferrmes_redact::{KnownSecrets, StreamRedactor};
use ferrmes_yaml::Yaml;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, waitid};
use uuid::Uuid;

use crate::child_env::{KeyRules, Place, command_env};
use crate::errors::{of_start, to_argument};
use crate::home::temporary_folder;
use crate::host::{EnvMap, Host};
use crate::loggers;
use crate::paths::nearest_usable;
use crate::processes::{Descendant, Running, descendants};
use crate::questions::{Questions, Size};
use crate::shell::{Decoder, find_shell, with_dropped_folders};
use crate::sudo::rewrite_compound_background;

const MAX_OUTPUT_CHARS: usize = 200_000;
const MAX_PROGRAMS: usize = 64;
/// How long the output of a finished program stays.
const FINISHED_AGE: Duration = Duration::from_mins(30);
const TERMINAL_SIZE: Size = Size {
    rows: 30,
    columns: 120,
};
const NO_PAUSE: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 0,
};
const QUIET: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 200_000_000,
};
/// A program that this one left behind can hold the pipe open. This many quiet checks after the end stop the reading.
const QUIET_CHECKS: u32 = 3;
/// What `bash -i` says when it has no terminal.
const SHELL_NOISE: [&str; 3] = [
    "no job control in this shell",
    "cannot set terminal process group",
    "tcsetattr: Inappropriate ioctl for device",
];

/// The shell that keeps the two signals of Python away from a program with a terminal, and becomes that program.
const TERMINAL_START: [&str; 4] = ["/bin/sh", "-c", "trap '' PIPE XFSZ; exec \"$@\"", "sh"];
/// For a command with a zero byte. The library of Hermes for terminals makes the new process before Python looks at the
/// command, so that process ends without it, and the model reads that the program started.
const TERMINAL_WITHOUT_PROGRAM: [&str; 4] = ["/bin/sh", "-c", "exit 1", "sh"];
/// The most that a terminal holds after the end of its shell.
const LAST_OUTPUT: usize = 64 * 1024;
/// The code of a program that a stop ended, whatever its own code was.
const STOPPED: i32 = -15;
/// The grace of a stop without a setting.
const USUAL_GRACE: Duration = Duration::from_secs(2);
/// How long the system may need to take a killed program away.
const SETTLE: Duration = Duration::from_secs(1);
const PAUSE: Duration = Duration::from_millis(50);
/// The pause after each signal to a program with a terminal.
const TERMINAL_PAUSE: Duration = Duration::from_millis(100);

/// Gives the time that a program has to end by itself. Each stop reads the setting again.
pub(crate) type Grace = Arc<dyn Fn() -> Duration + Send + Sync>;

/// A program that the agent started and did not wait for.
pub struct Program {
    id: String,
    /// The key of the shell that started it.
    shell: String,
    cwd: String,
    pid: Pid,
    started: Instant,
    running: Mutex<Running>,
    has_terminal: bool,
    /// The side of ferrmes of the terminal, until the program ends.
    terminal: Mutex<Option<File>>,
    output: Mutex<Rolling>,
    end: Mutex<Option<End>>,
    grace: Grace,
}

#[derive(Debug, Clone, Copy)]
struct End {
    /// A signal that ends a program with a terminal leaves no code, as in Hermes.
    code: Option<i32>,
}

/// What a stop did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// The program and what it started have ended.
    Killed,
    /// The program had ended before, so nothing got a signal. What it left behind goes on.
    AlreadyEnded,
    /// These processes still run, and so the program counts as running.
    Incomplete(Vec<i32>),
}

impl fmt::Debug for Program {
    /// The output and the command can hold keys.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Program")
            .field("id", &self.id)
            .field("pid", &self.pid)
            .field("end", &*lock(&self.end))
            .finish_non_exhaustive()
    }
}

/// The last part of the output.
struct Rolling {
    text: String,
    redactor: StreamRedactor,
    has_real_output: bool,
}

/// What a program gets at its start.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Launch<'a> {
    /// In the form of [`ferrmes_types::python_text`].
    pub(crate) command: &'a str,
    pub(crate) cwd: &'a str,
    pub(crate) shell: &'a str,
    pub(crate) wants_terminal: bool,
}

/// The programs in the background. The end of the last owner stops all of them.
pub struct Programs {
    list: Mutex<Vec<Arc<Program>>>,
    grace: Grace,
}

impl fmt::Debug for Programs {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_list().entries(&*lock(&self.list)).finish()
    }
}

/// The setting `terminal.daemon_term_grace_seconds`. With 0 a stop sends its requests and kills nothing.
pub(crate) fn grace_of(host: &Host) -> Duration {
    let section = host.raw_config.get("terminal");
    let setting = section.and_then(|section| section.get("daemon_term_grace_seconds"));
    match setting {
        None | Some(Yaml::Null) => USUAL_GRACE,
        Some(seconds) => seconds.to_float().map_or(USUAL_GRACE, |seconds| {
            Duration::try_from_secs_f64(seconds.max(0.0)).unwrap_or(Duration::MAX)
        }),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Programs {
    pub(crate) fn new(grace: Grace) -> Self {
        Self {
            list: Mutex::default(),
            grace,
        }
    }

    pub(crate) fn start(
        &self,
        host: &Host,
        keys: &KeyRules,
        secrets: &Arc<KnownSecrets>,
        launch: &Launch<'_>,
    ) -> io::Result<Arc<Program>> {
        let shell = find_shell(host)?;
        let mut env = command_env(host, keys, Place::Background)?;
        env.insert("PYTHONUNBUFFERED".into(), "1".into());
        let script = with_dropped_folders(
            &rewrite_compound_background(launch.command),
            env.get(OsStr::new("PATH")).map(AsRef::as_ref),
        );
        let requested = if launch.cwd.is_empty() {
            std::env::current_dir()?
        } else {
            PathBuf::from(launch.cwd)
        };
        let cwd = nearest_usable(&requested, &temporary_folder(&host.env));
        let script = format!("set +m; {script}");
        let has_zero = script.contains('\0');
        let script = to_argument(&script)?;
        let command = |env: &EnvMap, before: &[&str], script: &OsStr| {
            let mut words = before.iter().map(OsStr::new).chain([
                shell.as_os_str(),
                OsStr::new("-lic"),
                script,
            ]);
            let mut command = Command::new(words.next().unwrap_or_default());
            command.args(words).env_clear().envs(env).current_dir(&cwd);
            command
        };
        let started = if launch.wants_terminal {
            // `git log` would show its pages here and wait for a key.
            for pager in ["GIT_PAGER", "PAGER"] {
                env.entry(pager.into()).or_insert_with(|| "cat".into());
            }
            let in_terminal = if has_zero {
                command(&env, &TERMINAL_WITHOUT_PROGRAM, OsStr::new(""))
            } else {
                command(&env, &TERMINAL_START, &script)
            };
            start_in_terminal(in_terminal).or_else(|error| {
                tracing::warn!(
                    target: loggers::PROCESSES,
                    "PTY spawn failed ({}), falling back to pipe mode",
                    of_start(&error, &shell)
                );
                start_with_pipe(command(&env, &[], &script))
            })
        } else {
            start_with_pipe(command(&env, &[], &script))
        };
        let Started {
            running,
            output,
            terminal,
        } = started.map_err(|error| of_start(&error, &shell))?;
        let program = Arc::new(Program {
            id: format!("proc_{}", &Uuid::new_v4().simple().to_string()[..12]),
            shell: launch.shell.to_owned(),
            cwd: cwd.to_string_lossy().into_owned(),
            pid: running.pid(),
            started: Instant::now(),
            running: Mutex::new(running),
            has_terminal: terminal.is_some(),
            terminal: Mutex::new(terminal),
            output: Mutex::new(Rolling {
                text: String::new(),
                redactor: StreamRedactor::new(Arc::clone(secrets)),
                has_real_output: false,
            }),
            end: Mutex::default(),
            grace: Arc::clone(&self.grace),
        });
        let reader = Arc::clone(&program);
        let thread = thread::Builder::new().name(format!("proc-reader-{}", program.id));
        if let Err(error) = thread.spawn(move || reader.read(output)) {
            // Nobody would ever read this program or see its end.
            program.stop();
            return Err(error);
        }
        self.keep(Arc::clone(&program));
        Ok(program)
    }

    fn keep(&self, program: Arc<Program>) {
        let mut list = lock(&self.list);
        list.retain(|old| !old.has_ended() || old.started.elapsed() <= FINISHED_AGE);
        if list.len() >= MAX_PROGRAMS
            && let Some(oldest) = list.iter().position(|old| old.has_ended())
        {
            // The list is in the order of the starts.
            list.remove(oldest);
        }
        list.push(program);
    }

    /// The program with this number.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<Arc<Program>> {
        lock(&self.list)
            .iter()
            .find(|program| program.id == id)
            .cloned()
    }

    /// Whether no program has started, or each one ended long ago.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        lock(&self.list).is_empty()
    }

    /// Whether a program of this shell still runs.
    pub(crate) fn runs_in(&self, shell: &str) -> bool {
        !self.running_in(shell).is_empty()
    }

    /// The programs of this shell that still run.
    pub(crate) fn running_in(&self, shell: &str) -> Vec<Arc<Program>> {
        let mut list = lock(&self.list).clone();
        list.retain(|program| program.shell == shell && !program.has_ended());
        list
    }

    /// Stops all programs.
    pub fn stop_all(&self) {
        let mut list = lock(&self.list).clone();
        list.retain(|program| !program.has_ended());
        stop_programs(&list);
    }
}

/// Stops these programs at the same time, because each stop can take some seconds. Returns how many have ended.
pub fn stop_programs(programs: &[Arc<Program>]) -> usize {
    thread::scope(|scope| {
        let stop = |program: &Arc<Program>| {
            let program = Arc::clone(program);
            scope.spawn(move || program.stop())
        };
        let stops: Vec<_> = programs.iter().map(stop).collect();
        let ends = stops.into_iter().filter_map(|stop| stop.join().ok());
        ends.filter(|end| !matches!(end, Stop::Incomplete(_)))
            .count()
    })
}

impl Drop for Programs {
    fn drop(&mut self) {
        self.stop_all();
    }
}

impl Program {
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    #[must_use]
    pub fn pid(&self) -> i32 {
        self.pid.as_raw_pid()
    }

    /// The folder where it started. It is another one than the requested one when that folder is gone.
    pub(crate) fn cwd(&self) -> &str {
        &self.cwd
    }

    /// The last 200,000 characters of the output. The known secrets are already hidden, and other keys are not.
    #[must_use]
    pub fn output(&self) -> String {
        lock(&self.output).text.clone()
    }

    #[must_use]
    pub fn has_ended(&self) -> bool {
        lock(&self.end).is_some()
    }

    /// The exit code after the end. A signal gives its number below zero, and with a terminal nothing.
    #[must_use]
    pub fn exit_code(&self) -> Option<i32> {
        lock(&self.end).and_then(|end| end.code)
    }

    /// Types into the terminal of the program.
    ///
    /// # Errors
    ///
    /// If the program has no terminal, or if the terminal is closed.
    pub fn write(&self, bytes: &[u8]) -> io::Result<()> {
        if !self.has_terminal {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "This process was started without stdin (terminal background=true without pty=true). \
                 Relaunch it with terminal(background=true, pty=true) to send input.",
            ));
        }
        lock(&self.terminal)
            .as_mut()
            .ok_or_else(|| io::Error::from(io::ErrorKind::BrokenPipe))?
            .write_all(bytes)
    }

    /// Ends the program, and then what it started and did not end itself.
    pub fn stop(&self) -> Stop {
        if self.has_ended() || self.is_shell_over() {
            return Stop::AlreadyEnded;
        }
        if self.has_terminal {
            self.hang_up();
        } else {
            self.terminate();
        }
        let survivors = self.survivors();
        if !survivors.is_empty() {
            let shown: Vec<String> = survivors.iter().map(i32::to_string).collect();
            tracing::warn!(
                target: loggers::PROCESSES,
                "Kill incomplete for {}: {} process(es) still alive ({}) — session kept running",
                self.id,
                survivors.len(),
                shown.join(", ")
            );
            return Stop::Incomplete(survivors);
        }
        // Both locks, so the reader can add nothing between the last output and the end.
        let mut output = lock(&self.output);
        output.finish();
        *lock(&self.end) = Some(End {
            code: Some(STOPPED),
        });
        Stop::Killed
    }

    fn is_shell_over(&self) -> bool {
        lock(&self.running).is_over()
    }

    /// Waits while a program of the list runs. The lock is free in between, because the reader needs it: a program that
    /// writes much while it ends must not wait for the reader.
    fn waits_for(&self, others: &[Descendant], limit: Duration) {
        let start = Instant::now();
        while start.elapsed() < limit
            && (!self.is_shell_over() || others.iter().any(|program| program.is_alive()))
        {
            thread::sleep(PAUSE);
        }
    }

    /// Asks the shell first, so it can end its programs in its own order. Whoever is left gets a request and then the
    /// signal that nobody can refuse.
    fn terminate(&self) {
        let grace = (self.grace)();
        // After the end of the shell nothing leads to its programs, so the list must come first.
        let mut others = descendants(self.pid);
        lock(&self.running).signal(Signal::TERM);
        self.waits_for(&[], grace);
        if !grace.is_zero() {
            others.retain(|program| program.is_alive());
        }
        for program in &others {
            program.signal(Signal::TERM);
        }
        if grace.is_zero() {
            return;
        }
        self.waits_for(&others, grace);
        let shown = |pid: Pid| {
            tracing::info!(
                target: loggers::PROCESSES,
                "Escalated to SIGKILL for pid {pid} (ignored SIGTERM within {:.1}s grace)",
                grace.as_secs_f64()
            );
        };
        if !self.is_shell_over() {
            // A shell that ignores the request goes on and can start more programs.
            for program in descendants(self.pid) {
                if !others.iter().any(|known| known.pid() == program.pid()) {
                    others.push(program);
                }
            }
            lock(&self.running).signal(Signal::KILL);
            shown(self.pid);
        }
        for program in others.iter().filter(|program| program.is_alive()) {
            program.signal(Signal::KILL);
            shown(program.pid());
        }
    }

    /// What happens to a program when somebody closes its terminal (`PtyProcess.terminate` of `ptyprocess`).
    fn hang_up(&self) {
        for signal in [Signal::HUP, Signal::CONT, Signal::INT, Signal::KILL] {
            lock(&self.running).signal(signal);
            thread::sleep(TERMINAL_PAUSE);
            if self.is_shell_over() {
                return;
            }
        }
    }

    /// The shell and its programs, when the shell still runs after a stop.
    fn survivors(&self) -> Vec<i32> {
        self.waits_for(&[], SETTLE);
        if self.is_shell_over() {
            return Vec::new();
        }
        let others = descendants(self.pid).into_iter();
        [self.pid]
            .into_iter()
            .chain(
                others
                    .filter(|program| program.is_alive())
                    .map(Descendant::pid),
            )
            .map(Pid::as_raw_pid)
            .collect()
    }

    fn read(&self, mut output: File) {
        let mut questions = self.has_terminal.then(|| Questions::new(TERMINAL_SIZE));
        let mut decoder = Decoder::default();
        let mut quiet_checks = 0;
        let mut last_output = 0;
        let mut bytes = vec![0; 4096];
        loop {
            // A terminal ends with its shell. What the shell wrote before still waits there, and what its programs write
            // later does not count.
            let is_last = self.has_terminal && self.is_shell_over();
            let pause = if is_last { &NO_PAUSE } else { &QUIET };
            match poll(&mut [PollFd::new(&output, PollFlags::IN)], Some(pause)) {
                Ok(0) if is_last => break,
                Ok(0) => {
                    if self.is_shell_over() {
                        quiet_checks += 1;
                        if quiet_checks >= QUIET_CHECKS {
                            break;
                        }
                    }
                }
                Ok(_) => match output.read(&mut bytes) {
                    Ok(0) => break,
                    Ok(length) => {
                        quiet_checks = 0;
                        let part = &bytes[..length];
                        let text = match &mut questions {
                            None => decoder.decode(part),
                            Some(questions) => {
                                let answered = questions.answer(part);
                                if !answered.reply.is_empty()
                                    && let Err(error) = self.write(&answered.reply)
                                {
                                    tracing::debug!("PTY query response write failed: {error}");
                                }
                                decoder.decode(&answered.output)
                            }
                        };
                        self.keep(&text);
                        if is_last {
                            last_output += length;
                            if last_output >= LAST_OUTPUT {
                                break;
                            }
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    // A terminal whose last program is gone gives an error instead of an end.
                    Err(_) => break,
                },
                Err(Errno::INTR) => {}
                Err(_) => break,
            }
        }
        if let Some(questions) = &mut questions {
            self.keep(&decoder.decode(&questions.finish()));
        }
        self.keep(decoder.finish());
        self.wait();
        // Both sides must close. A program that still writes gets an error then, and does not wait for a reader.
        drop(output);
        lock(&self.terminal).take();
    }

    fn keep(&self, text: &str) {
        let mut output = lock(&self.output);
        // A stop already gave the output to somebody.
        if !self.has_ended() {
            output.push(text, self.has_terminal);
        }
    }

    /// A program can close its output long before its end.
    fn wait(&self) {
        // The status stays with the system, so a stop at the same time can still read it. An error means that somebody
        // read it already.
        let ends = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT;
        while matches!(waitid(WaitId::Pid(self.pid), ends), Err(Errno::INTR)) {}
        let mut running = lock(&self.running);
        let code = running.poll();
        let has_code = !(self.has_terminal && running.was_killed());
        drop(running);
        let mut output = lock(&self.output);
        let mut end = lock(&self.end);
        if end.is_none() {
            output.finish();
            *end = Some(End {
                code: code.filter(|_| has_code),
            });
        }
    }
}

impl Rolling {
    fn push(&mut self, text: &str, is_from_terminal: bool) {
        let mut text = text;
        if !is_from_terminal && !self.has_real_output {
            // The shell writes its warnings line by line, so they can come in more than one part.
            while SHELL_NOISE.iter().any(|noise| {
                let first = text.split('\n').next().unwrap_or_default();
                first.contains(noise)
            }) {
                text = text.split_once('\n').map_or("", |(_, rest)| rest);
            }
            self.has_real_output = !text.trim().is_empty();
        }
        let safe = self.redactor.feed(text);
        self.add(&safe);
    }

    fn finish(&mut self) {
        let rest = self.redactor.finish();
        self.add(&rest);
    }

    fn add(&mut self, text: &str) {
        self.text.push_str(text);
        let extra = self.text.chars().count().saturating_sub(MAX_OUTPUT_CHARS);
        if extra > 0
            && let Some((start, _)) = self.text.char_indices().nth(extra)
        {
            self.text.drain(..start);
        }
    }
}

struct Started {
    running: Running,
    output: File,
    terminal: Option<File>,
}

fn start_with_pipe(mut command: Command) -> io::Result<Started> {
    let (output, stdout) = io::pipe()?;
    command
        .stdin(Stdio::null())
        .stderr(stdout.try_clone()?)
        .stdout(stdout);
    Ok(Started {
        running: Running::start(command)?,
        output: File::from(OwnedFd::from(output)),
        terminal: None,
    })
}

fn start_in_terminal(command: Command) -> io::Result<Started> {
    let of_library = |error| match error {
        pty_process::Error::Io(error) => error,
        pty_process::Error::Rustix(error) => error.into(),
    };
    let (terminal, program_side) = pty_process::blocking::open().map_err(of_library)?;
    terminal
        .resize(pty_process::Size::new(
            TERMINAL_SIZE.rows,
            TERMINAL_SIZE.columns,
        ))
        .map_err(of_library)?;
    let child = pty_process::blocking::Command::from(command)
        .spawn(program_side)
        .map_err(of_library)?;
    let terminal = File::from(OwnedFd::from(terminal));
    Ok(Started {
        running: Running::from_child(Box::new(child))?,
        output: terminal.try_clone()?,
        terminal: Some(terminal),
    })
}
