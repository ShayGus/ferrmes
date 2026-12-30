//! Runs a program for a tool, such as `rustfmt` or `rg`.

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::{fs::PermissionsExt, process::CommandExt, process::ExitStatusExt},
    process::{Child, Command, ExitStatus, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use rustix::process::{Pid, Signal, kill_process_group};

use crate::{
    posix::{is_absolute, join, os},
    python::{encode, encode_error, is_blank, os_error, shown, strip},
    search_output::{is_permission_message, left_out_message},
    task::Task,
};

const MOST_MESSAGE_BYTES: usize = 64 * 1024;

/// The variables that a program gets when nobody gave an environment. A key of a provider is never one of them.
const VARIABLES: &[&str] = &[
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "TERM",
    "TZ",
    "TMPDIR",
    "LANG",
    "LANGUAGE",
    "LC_ALL",
    "LC_COLLATE",
    "LC_CTYPE",
    "LC_MESSAGES",
    "LC_NUMERIC",
    "LC_TIME",
    "XDG_CACHE_HOME",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "RUSTUP_TOOLCHAIN",
    "GOPATH",
    "GOROOT",
    "GOCACHE",
    "GOENV",
    "GOFLAGS",
    "GOMODCACHE",
    "GOTOOLCHAIN",
];

/// What a program wrote to both of its outputs, in one text, and its exit code.
#[derive(Debug)]
pub(crate) struct Finished {
    pub(crate) output: String,
    pub(crate) code: i32,
}

/// How much of the output of ripgrep the caller wants.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rows {
    /// After so many lines, ripgrep ends.
    pub(crate) most: usize,
    pub(crate) limit: Duration,
    pub(crate) with_messages: bool,
    /// Comes before each line, so a file name with the shape of a message is still a file name.
    pub(crate) mark: &'static str,
}

impl Rows {
    pub(crate) fn without_messages(most: usize) -> Self {
        Self {
            most,
            limit: Duration::from_secs(30),
            with_messages: false,
            mark: "",
        }
    }
}

/// `shlex.quote` of Hermes for its own commands.
pub(crate) fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r#"'"'"'"#))
}

impl Task<'_> {
    pub(crate) fn environment(&self) -> &[(String, String)] {
        self.environment.get_or_init(|| {
            let of_shell = self.environment_source.and_then(|source| source(self.ctx));
            of_shell.unwrap_or_else(|| {
                VARIABLES
                    .iter()
                    .filter_map(|name| Some(((*name).to_owned(), (self.variable)(name)?)))
                    .collect()
            })
        })
    }

    /// `command -v`: the full path of a program.
    pub(crate) fn find_program(&self, name: &str) -> Option<String> {
        let (_, path) = self.environment().iter().find(|(name, _)| name == "PATH")?;
        path.split(':')
            .filter(|folder| is_absolute(folder))
            .map(|folder| join(folder, name))
            .find(|program| {
                os(program)
                    .metadata()
                    .is_ok_and(|found| found.is_file() && found.permissions().mode() & 0o111 != 0)
            })
    }

    pub(crate) fn command(&self, program: &str, arguments: &[&str], folder: &str) -> Command {
        let mut command = Command::new(os(program));
        command
            .args(arguments.iter().map(|argument| os(argument)))
            .current_dir(os(folder))
            .env_clear()
            .envs(self.environment().iter().cloned())
            .stdin(Stdio::null())
            // So that a stop ends the children of the program too.
            .process_group(0);
        command
    }

    /// Runs a program in `folder` and gives it `input`. Past `limit` it ends with the code 124, as `timeout` gives it, and
    /// after a stop of the turn with 130.
    pub(crate) fn run(
        &self,
        program: &str,
        arguments: &[&str],
        folder: &str,
        input: Option<&str>,
        limit: Duration,
    ) -> io::Result<Finished> {
        let (reader, writer) = io::pipe()?;
        let mut command = self.command(program, arguments, folder);
        command.stdout(writer.try_clone()?).stderr(writer);
        if input.is_some() {
            command.stdin(Stdio::piped());
        }
        let mut child = command.spawn()?;
        // It has the writing end of the pipe, and the read below would never end.
        drop(command);
        if let (Some(mut stdin), Some(input)) = (child.stdin.take(), input) {
            let input = encode(input);
            in_background(move || {
                // A program that ends before it reads all of it has its own exit code.
                if let Err(error) = stdin.write_all(&input) {
                    tracing::debug!(%error, "a program did not read all of its input");
                }
            });
        }
        let output = in_background(move || all_of(reader));
        let (bytes, cut) = self.wait(&child, &output, limit)?;
        let status = child.wait()?;
        let mut output = String::from_utf8_lossy(&bytes).into_owned();
        Ok(Finished {
            code: cut.map_or_else(|| exit_code(status), |cut| cut.tell(&mut output, limit)),
            output,
        })
    }

    /// A command of Hermes for its shell. One sentence of the shell is shorter than its parts in Rust, and has the same exit
    /// codes.
    ///
    /// # Errors
    ///
    /// The error that Python raises for a command that no program can get as an argument. The argument is the whole script
    /// around the command.
    pub(crate) fn run_in_shell(
        &self,
        command: &str,
        folder: &str,
        limit: Duration,
    ) -> Result<Finished, String> {
        if encode_error(command).is_some() {
            let script = self.before_command(folder) + &command.replace('\'', "'\\''");
            if let Some(error) = encode_error(&script) {
                return Err(error);
            }
        }
        if command.contains('\0') {
            return Err("embedded null byte".to_owned());
        }
        if folder == self.shell_folder()
            && let Some(output) = self.shell_failure()
        {
            return Ok(Finished { output, code: 126 });
        }
        Ok(self
            .find_program("bash")
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
            .and_then(|bash| self.run(&bash, &["-c", command], folder, None, limit))
            .unwrap_or_else(|error| Finished {
                output: error.to_string(),
                code: 127,
            }))
    }

    /// Runs ripgrep. Its messages come before its lines, in the same text.
    pub(crate) fn run_ripgrep(
        &self,
        program: &str,
        arguments: &[&str],
        folder: &str,
        rows: Rows,
    ) -> Finished {
        self.start_ripgrep(program, arguments, folder, rows)
            .unwrap_or_else(|error| Finished {
                output: format!("rg: {}", shown(&os_error(&error, program))),
                code: 2,
            })
    }

    fn start_ripgrep(
        &self,
        program: &str,
        arguments: &[&str],
        folder: &str,
        rows: Rows,
    ) -> io::Result<Finished> {
        let mut command = self.command(program, arguments, folder);
        command
            .stdout(Stdio::piped())
            .stderr(if rows.with_messages {
                Stdio::piped()
            } else {
                Stdio::null()
            });
        let mut child = command.spawn()?;
        let messages = child
            .stderr
            .take()
            .map(|messages| in_background(move || first_messages(messages)));
        let Some(lines) = child.stdout.take() else {
            stop(&child)?;
            return Err(io::Error::other("stdout pipe unavailable"));
        };
        let lines = in_background(move || first_lines(lines, rows.most));
        let ((lines, is_full), cut) = self.wait(&child, &lines, rows.limit)?;
        // Without it, a search goes on after the last line that anybody reads.
        stop(&child)?;
        let status = child.wait()?;
        let mut output = messages
            .and_then(|messages| messages.recv().ok())
            .unwrap_or_default();
        for line in String::from_utf8_lossy(&lines).split_inclusive('\n') {
            output.push_str(rows.mark);
            output.push_str(line);
        }
        let code = match cut {
            Some(cut) => cut.tell(&mut output, rows.limit),
            None if is_full => 0,
            None => exit_code(status),
        };
        Ok(Finished { output, code })
    }

    /// Waits for the output of a program. After the limit or a stop of the turn the program ends, and what it wrote until
    /// then is the output.
    fn wait<T: Default>(
        &self,
        child: &Child,
        output: &mpsc::Receiver<T>,
        limit: Duration,
    ) -> io::Result<(T, Option<Cut>)> {
        let start = Instant::now();
        let cut = loop {
            match output.recv_timeout(Duration::from_millis(50)) {
                Ok(output) => return Ok((output, None)),
                Err(_) if self.ctx.interrupt.is_stopped() => break Cut::Stopped,
                Err(_) if start.elapsed() > limit => break Cut::Late,
                Err(_) => {}
            }
        };
        stop(child)?;
        Ok((output.recv().unwrap_or_default(), Some(cut)))
    }
}

/// Why a program did not come to its end.
#[derive(Clone, Copy, Debug)]
enum Cut {
    Late,
    Stopped,
}

impl Cut {
    /// Says it at the end of the output, and gives the exit code for it.
    fn tell(self, output: &mut String, limit: Duration) -> i32 {
        match self {
            Self::Late => {
                output.extend([
                    "\n[Command timed out after ",
                    &limit.as_secs().to_string(),
                    "s]",
                ]);
                124
            }
            Self::Stopped => {
                output.push_str("\n[Command interrupted]");
                130
            }
        }
    }
}

fn in_background<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> mpsc::Receiver<T> {
    let (sender, receiver) = mpsc::channel();
    // Nobody waits for the writer of an input, so its message can have no receiver.
    thread::spawn(move || drop(sender.send(work())));
    receiver
}

fn all_of(mut output: impl Read) -> Vec<u8> {
    let mut bytes = Vec::new();
    // After an error, the part before it is the output.
    if let Err(error) = output.read_to_end(&mut bytes) {
        tracing::debug!(%error, "the output of a program ended early");
    }
    bytes
}

/// The first `most` lines, and if there are so many.
fn first_lines(output: impl Read, most: usize) -> (Vec<u8>, bool) {
    let mut output = BufReader::new(output);
    let mut bytes = Vec::new();
    for _ in 0..most {
        if !matches!(output.read_until(b'\n', &mut bytes), Ok(1..)) {
            return (bytes, false);
        }
    }
    (bytes, true)
}

/// `_drain_stderr_capped`: a large tree can have a message for each of its folders. The first ones stay, and the first one
/// that is no missing permission. The last line says how many are gone.
fn first_messages(output: impl Read) -> String {
    let mut output = BufReader::new(output);
    let (mut kept, mut left_out, mut has_other) = (Vec::new(), 0_usize, false);
    let mut line = Vec::new();
    let mut size = 0;
    while matches!(output.read_until(b'\n', &mut line), Ok(1..)) {
        if kept.is_empty() || size + line.len() <= MOST_MESSAGE_BYTES {
            size += line.len();
            kept.append(&mut line);
            continue;
        }
        let text = String::from_utf8_lossy(&line);
        if has_other || is_blank(&text) || is_permission_message(strip(&text)) {
            left_out += 1;
        } else {
            has_other = true;
            kept.extend_from_slice(&line);
        }
        line.clear();
    }
    let mut messages = String::from_utf8_lossy(&kept).into_owned();
    if left_out > 0 {
        messages.truncate(messages.trim_end_matches('\n').len());
        messages.extend(["\n", &left_out_message(left_out), "\n"]);
    }
    messages
}

/// Ends the program and its children.
pub(crate) fn stop(child: &Child) -> io::Result<()> {
    let group = i32::try_from(child.id()).ok().and_then(Pid::from_raw);
    match group.map(|group| kill_process_group(group, Signal::KILL)) {
        // It ended by itself.
        None | Some(Ok(()) | Err(rustix::io::Errno::SRCH)) => Ok(()),
        Some(Err(error)) => Err(error.into()),
    }
}

/// The code that a shell gives for a program that ended.
pub(crate) fn exit_code(status: ExitStatus) -> i32 {
    status
        .code()
        .unwrap_or_else(|| 128 + status.signal().unwrap_or_default())
}
