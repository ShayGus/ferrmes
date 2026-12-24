//! `subprocess`, and `asyncio.create_subprocess_exec`.
//!
//! tokio starts a program and waits for it. The crate `process-wrap` gives it a session of its own. As in Python, a
//! program that ended stays in the list of the system until somebody asks for its number.

use std::{
    collections::VecDeque,
    fs::File as StdFile,
    os::fd::OwnedFd,
    path::PathBuf,
    process::{ExitStatus, Stdio},
    sync::{LazyLock, Weak},
    time::Duration,
};

use process_wrap::tokio::{ChildWrapper, CommandWrap, ProcessSession};
use rustix::pipe::PipeFlags;
use std::os::unix::process::ExitStatusExt;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::unix::pipe,
    process::Command,
    sync::watch,
    task::JoinHandle,
    time::{Instant, timeout_at},
};

use crate::{
    arguments::class_name,
    collections::dictionary,
    descriptors, environ,
    io::{File, Options},
    prelude::*,
};

const PIPE: i128 = -1;
const STDOUT: i128 = -2;
const DEVNULL: i128 = -3;
const EXPIRED: &str = "subprocess:TimeoutExpired";
const FAILED: &str = "subprocess:CalledProcessError";

/// How the bytes of a program are a text: the encoding and `errors`. `None` are bytes.
type Form = Option<(String, String)>;

/// How a program starts.
struct Plan {
    args: Val,
    words: Vec<PathBuf>,
    program: Option<PathBuf>,
    folder: Option<PathBuf>,
    environment: Vec<(PathBuf, PathBuf)>,
    has_session: bool,
    group: Option<i32>,
    umask: Option<u32>,
    form: Form,
    has_lines: bool,
    is_unbuffered: bool,
}

impl Plan {
    async fn of(args: &Args, command: &Val, world: &World) -> Result<Self> {
        for name in ["preexec_fn", "pass_fds", "user", "group", "extra_groups"] {
            if args.named(name).is_some_and(Val::is_true) {
                let text = format!("the gateway in Rust starts no program with '{name}'");
                return Err(Error::new("builtins:NotImplementedError", text));
            }
        }
        let mut words = match command {
            Val::Text(_) | Val::Bytes(_) => vec![path_of(command)?],
            command if Path::get(command).is_some() => vec![path_of(command)?],
            command => {
                let words = world.items(command).await?;
                words.iter().map(path_of).collect::<Result<_>>()?
            }
        };
        if args.named("shell").is_some_and(Val::is_true) {
            words.splice(0..0, ["/bin/sh".into(), "-c".into()]);
        }
        if words.is_empty() {
            return Err(Error::new("builtins:IndexError", "list index out of range"));
        }
        let environment = match args.named("env") {
            None => {
                let all = environ::all().into_iter();
                all.map(|(name, value)| (name.into(), value.into()))
                    .collect()
            }
            Some(given) => {
                let given = dictionary(Args::new([given.clone()]), world).await?;
                let Val::Dict(given) = given else {
                    return Err(type_error("env must be a mapping"));
                };
                let items = given.items().clone().into_iter();
                items
                    .map(|(name, value)| Ok((path_of(&name.0)?, path_of(&value)?)))
                    .collect::<Result<_>>()?
            }
        };
        let place = usize::MAX;
        let (encoding, errors) = (
            args.maybe_text(place, "encoding"),
            args.maybe_text(place, "errors"),
        );
        let is_text = ["text", "universal_newlines"]
            .iter()
            .any(|name| args.named(name).is_some_and(Val::is_true));
        let form = (is_text || encoding.is_some() || errors.is_some()).then(|| {
            (
                encoding.unwrap_or_else(|| "utf-8".to_owned()),
                errors.unwrap_or_else(|| "strict".to_owned()),
            )
        });
        let whole = |name: &str| -> Result<_> {
            let value = args.whole(place, name)?;
            Ok(value.and_then(|value| u32::try_from(value).ok()))
        };
        let buffer = args.whole(place, "bufsize")?;
        Ok(Self {
            args: command.clone(),
            words,
            program: args.maybe_path(place, "executable")?,
            folder: args.maybe_path(place, "cwd")?,
            environment,
            has_session: args.named("start_new_session").is_some_and(Val::is_true),
            group: whole("process_group")?.and_then(|group| i32::try_from(group).ok()),
            umask: whole("umask")?,
            has_lines: buffer == Some(1) && form.is_some(),
            is_unbuffered: buffer == Some(0) && form.is_none(),
            form,
        })
    }

    fn start(&self, [input, output, errors]: [Stdio; 3]) -> Result<Box<dyn ChildWrapper>> {
        let (name, rest) = self
            .words
            .split_first()
            .ok_or_else(|| type_error("no program"))?;
        let program = self.program.as_ref().unwrap_or(name);
        let mut command = if let Some(umask) = self.umask {
            // Safe Rust cannot give one program its own mask, so a shell sets it and becomes the program.
            let mut command = Command::new("/bin/sh");
            command.args(["-c", &format!("umask {umask:o}; exec \"$0\" \"$@\"")]);
            command.arg(program);
            command
        } else {
            let mut command = Command::new(program);
            command.arg0(name);
            command
        };
        command.args(rest).env_clear().envs(
            self.environment
                .iter()
                .map(|(name, value)| (name.as_os_str(), value.as_os_str())),
        );
        if let Some(folder) = &self.folder {
            command.current_dir(folder);
        }
        if let Some(group) = self.group {
            command.process_group(group);
        }
        command.stdin(input).stdout(output).stderr(errors);
        let mut command = CommandWrap::from(command);
        if self.has_session {
            command.wrap(ProcessSession);
        }
        match command.spawn() {
            // The wrapper of a session waits for all programs of it. Python waits for the first one.
            Ok(child) if self.has_session => Ok(child.into_inner()),
            Ok(child) => Ok(child),
            Err(error) => {
                let folder = self.folder.as_deref();
                let folder = folder.filter(|folder| !folder.is_dir());
                Err(io_error(&error, &[folder.unwrap_or(program)]))
            }
        }
    }

    /// The file object for one end of a pipe.
    fn file(&self, file: &Arc<OwnedFd>, can_write: bool) -> Result<Val> {
        let form = self.form.as_ref();
        let form = form.map(|(encoding, errors)| (encoding.as_str(), errors.as_str()));
        let mut options = Options::pipe(can_write, form)?;
        options.buffer(self.has_lines, self.is_unbuffered);
        let number = descriptors::publish(file);
        Ok(Val::object(File::new(
            Arc::clone(file),
            number.into(),
            &options,
        )))
    }

    /// What a program wrote, as the caller wants it.
    fn value(&self, bytes: Vec<u8>) -> Result {
        match &self.form {
            None => Ok(bytes.into()),
            Some((encoding, errors)) => {
                let options = Options::pipe(false, Some((encoding, errors)))?;
                options.read(&bytes).map(Val::from)
            }
        }
    }

    /// What a program reads.
    fn bytes(&self, value: &Val) -> Result<Vec<u8>> {
        match (&self.form, value) {
            (_, Val::None) => Ok(Vec::new()),
            (None, Val::Bytes(bytes)) => Ok(bytes.to_vec()),
            (Some((encoding, errors)), Val::Text(text)) => {
                let options = Options::pipe(true, Some((encoding, errors)))?;
                options.write(text)
            }
            (Some(_), value) => {
                let class = class_name(value);
                Err(Error::new(
                    "builtins:AttributeError",
                    format!("'{class}' object has no attribute 'encode'"),
                ))
            }
            (None, value) => {
                let class = class_name(value);
                let text = format!("memoryview: a bytes-like object is required, not '{class}'");
                Err(type_error(text))
            }
        }
    }
}

/// One of `stdin`, `stdout` and `stderr`: what the program gets, and our end of a pipe.
async fn end(
    given: Option<&Val>,
    can_write: bool,
    world: &World,
) -> Result<(Stdio, Option<OwnedFd>)> {
    let Some(given) = given else {
        return Ok((Stdio::inherit(), None));
    };
    let number = match given.int() {
        Some(PIPE) => {
            let ends = rustix::pipe::pipe_with(PipeFlags::CLOEXEC);
            let (read, write) = ends.map_err(|error| os_error(error.raw_os_error(), &[]))?;
            return Ok(if can_write {
                (read.into(), Some(write))
            } else {
                (write.into(), Some(read))
            });
        }
        Some(DEVNULL) => return Ok((Stdio::null(), None)),
        Some(number) => number,
        None => {
            let number = world.call(given, "fileno", Args::default()).await?;
            int_of(&number).ok_or_else(|| type_error("fileno() returned a non-integer"))?
        }
    };
    let number = i32::try_from(number).unwrap_or(-1);
    let file = rustix::io::fcntl_dupfd_cloexec(descriptors::find(number)?, 3);
    let file = file.map_err(|error| os_error(error.raw_os_error(), &[]))?;
    Ok((file.into(), None))
}

/// The three ends that a program gets, and our three ends.
async fn ends(
    [input, output, errors]: [Option<Val>; 3],
    world: &World,
) -> Result<([Stdio; 3], [Option<OwnedFd>; 3])> {
    let copy = |file: &OwnedFd| {
        let copy = file.try_clone();
        copy.map_err(|error| io_error(&error, &[]))
    };
    let (input, own_input) = end(input.as_ref(), true, world).await?;
    if errors.as_ref().and_then(Val::int) != Some(STDOUT) {
        let (output, own_output) = end(output.as_ref(), false, world).await?;
        let (errors, own_errors) = end(errors.as_ref(), false, world).await?;
        return Ok(([input, output, errors], [own_input, own_output, own_errors]));
    }
    // Both go to the same place.
    let (place, own_output): (OwnedFd, _) = match output.as_ref().and_then(Val::int) {
        Some(PIPE) => {
            let ends = rustix::pipe::pipe_with(PipeFlags::CLOEXEC);
            let (read, write) = ends.map_err(|error| os_error(error.raw_os_error(), &[]))?;
            (write, Some(read))
        }
        Some(DEVNULL) => {
            let nothing = StdFile::options().write(true).open("/dev/null");
            (nothing.map_err(|error| io_error(&error, &[]))?.into(), None)
        }
        number => {
            let number = match (number, &output) {
                (Some(number), _) => number,
                (None, None) => 1,
                (None, Some(output)) => {
                    let number = world.call(output, "fileno", Args::default()).await?;
                    int_of(&number).ok_or_else(|| type_error("fileno() returned a non-integer"))?
                }
            };
            let file = descriptors::find(i32::try_from(number).unwrap_or(-1))?;
            let file = rustix::io::fcntl_dupfd_cloexec(file, 3);
            (
                file.map_err(|error| os_error(error.raw_os_error(), &[]))?,
                None,
            )
        }
    };
    let second = copy(&place)?;
    Ok((
        [input, place.into(), second.into()],
        [own_input, own_output, None],
    ))
}

/// The number that Python gives for the end of a program. A signal is a number below zero.
fn code_of(status: ExitStatus) -> i32 {
    let signal = status.signal().map(|signal| -signal);
    status.code().or(signal).unwrap_or_default()
}

/// The answers of a program while it runs.
struct Reading {
    bytes: Arc<Mutex<Vec<u8>>>,
    work: JoinHandle<()>,
}

impl Reading {
    /// Reads a pipe to its end. What the program wrote so far is there at any time.
    fn start(file: OwnedFd) -> Result<Self> {
        let mut pipe =
            pipe::Receiver::from_owned_fd(file).map_err(|error| io_error(&error, &[]))?;
        let bytes = Arc::<Mutex<Vec<u8>>>::default();
        let all = Arc::clone(&bytes);
        let work = tokio::spawn(async move {
            let mut part = Vec::with_capacity(1 << 16);
            while pipe.read_buf(&mut part).await.is_ok_and(|count| count > 0) {
                lock(&all).append(&mut part);
            }
        });
        Ok(Self { bytes, work })
    }

    async fn end(&mut self) -> Vec<u8> {
        if !self.work.is_finished() {
            // The work itself has no error, and nobody stops it.
            (&mut self.work).await.ok();
        }
        lock(&self.bytes).clone()
    }
}

fn feed(file: OwnedFd, bytes: Vec<u8>) -> Result<()> {
    let mut pipe = pipe::Sender::from_owned_fd(file).map_err(|error| io_error(&error, &[]))?;
    tokio::spawn(async move {
        // A program can end before it reads everything. Python ignores that too.
        pipe.write_all(&bytes).await.ok();
    });
    Ok(())
}

type Child = Arc<tokio::sync::Mutex<Box<dyn ChildWrapper>>>;

/// The programs whose `Popen` is gone, and how those of them ended that nobody asked about.
#[derive(Default)]
struct Left {
    running: Vec<(u32, Child)>,
    ended: VecDeque<(u32, i32)>,
}

/// So many ends stay here for `os.waitpid`.
const ENDS: usize = 4096;
static LEFT: LazyLock<Mutex<Left>> = LazyLock::new(Mutex::default);

impl Left {
    /// Looks which programs ended. The system then takes them from its list.
    fn look(&mut self) {
        let Self { running, ended } = self;
        running.retain(|(pid, child)| {
            let status = child.try_lock().map(|mut child| child.try_wait());
            match status {
                Ok(Ok(Some(status))) => ended.push_back((*pid, status.into_raw())),
                Ok(Err(_)) => {}
                Ok(Ok(None)) | Err(_) => return true,
            }
            false
        });
        let more = ended.len().saturating_sub(ENDS);
        ended.drain(..more);
    }
}

/// `os.waitpid(pid, WNOHANG)`, for the programs whose `Popen` is gone. Python would also take the end of a program from a
/// `Popen` that still waits for it, and the `Popen` would then have a wrong number.
pub(crate) fn waitpid(args: &Args) -> Result {
    let pid = args.need_whole(0, "pid")?;
    if args.need_whole(1, "options")? != 1 {
        let text = "the gateway in Rust waits for a program only with WNOHANG";
        return Err(Error::new("builtins:NotImplementedError", text));
    }
    let is_asked = |own: u32| pid == -1 || i64::from(own) == pid;
    let mut left = lock(&LEFT);
    left.look();
    let place = left.ended.iter().position(|(own, _)| is_asked(*own));
    let ended = place.and_then(|place| left.ended.remove(place));
    let (own, status) = match ended {
        Some(ended) => ended,
        None if left.running.iter().any(|(own, _)| is_asked(*own)) => (0, 0),
        None => return Err(os_error(rustix::io::Errno::CHILD.raw_os_error(), &[])),
    };
    Ok(Val::tuple([Val::from(own), Val::from(status)]))
}

impl Drop for Popen {
    fn drop(&mut self) {
        if lock(&self.code).is_none() {
            let mut left = lock(&LEFT);
            left.running.push((self.pid, Arc::clone(&self.child)));
            left.look();
        }
    }
}

/// `subprocess.Popen`.
pub(crate) struct Popen {
    plan: Plan,
    pid: u32,
    child: Child,
    code: Mutex<Option<i32>>,
    /// The file objects of our ends.
    files: [Val; 3],
    /// Our ends, as long as their file objects are open.
    ends: [Weak<OwnedFd>; 3],
    /// What `communicate` reads. It goes on when the time of one call was over.
    talk: tokio::sync::Mutex<Option<[Option<Reading>; 2]>>,
}

impl Object for Popen {
    fn class(&self) -> &'static str {
        "subprocess:Popen"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let form = self.plan.form.as_ref();
        Some(match name {
            "args" => self.plan.args.clone(),
            "pid" => self.pid.into(),
            "returncode" => lock(&self.code).map_or(Val::None, Val::from),
            "stdin" => self.files[0].clone(),
            "stdout" => self.files[1].clone(),
            "stderr" => self.files[2].clone(),
            "encoding" => form.map(|form| form.0.clone()).into(),
            "errors" => form.map(|form| form.1.clone()).into(),
            "text_mode" | "universal_newlines" => form.is_some().into(),
            _ => return None,
        })
    }

    fn repr(&self) -> Option<String> {
        let code = self.get("returncode")?.repr();
        let args = self.plan.args.repr();
        Some(format!("<Popen: returncode: {code} args: {args}>"))
    }
}

impl Popen {
    async fn start(args: &Args, command: &Val, world: &World) -> Result<Self> {
        let plan = Plan::of(args, command, world).await?;
        let given = |place: usize, name: &str| args.get(place, name).cloned();
        let given = [given(3, "stdin"), given(4, "stdout"), given(5, "stderr")];
        let (theirs, own) = ends(given, world).await?;
        let child = plan.start(theirs)?;
        let mut files = [Val::None, Val::None, Val::None];
        let mut ends = [Weak::new(), Weak::new(), Weak::new()];
        for (place, file) in own.into_iter().enumerate() {
            if let Some(file) = file {
                let file = Arc::new(file);
                ends[place] = Arc::downgrade(&file);
                files[place] = plan.file(&file, place == 0)?;
            }
        }
        Ok(Self {
            plan,
            pid: child.id().unwrap_or_default(),
            child: Arc::new(tokio::sync::Mutex::new(child)),
            code: Mutex::default(),
            files,
            ends,
            talk: tokio::sync::Mutex::default(),
        })
    }

    /// `poll()`: the number of the end, when the program ended.
    fn poll(&self) -> Result<Option<i32>> {
        if let Some(code) = *lock(&self.code) {
            return Ok(Some(code));
        }
        // Somebody else waits for the program now, and sets the number.
        let Ok(mut child) = self.child.try_lock() else {
            return Ok(None);
        };
        let status = child.try_wait().map_err(|error| io_error(&error, &[]))?;
        let code = status.map(code_of);
        *lock(&self.code) = code;
        Ok(code)
    }

    async fn end(&self) -> Result<i32> {
        let mut child = self.child.lock().await;
        if let Some(code) = *lock(&self.code) {
            return Ok(code);
        }
        let status = child.wait().await.map_err(|error| io_error(&error, &[]))?;
        let code = code_of(status);
        *lock(&self.code) = Some(code);
        Ok(code)
    }

    async fn wait(&self, limit: Option<&Val>) -> Result<i32> {
        match deadline(limit) {
            Some(end) => timeout_at(end, self.end())
                .await
                .unwrap_or_else(|_| Err(expired(&self.plan.args, limit, [None, None]))),
            None => self.end().await,
        }
    }

    fn send(&self, signal: i64) -> Result<()> {
        if self.poll()?.is_none() {
            match crate::os::send_signal(self.pid.into(), signal) {
                Err(error) if error.class() == "builtins:ProcessLookupError" => {}
                done => return done,
            }
        }
        Ok(())
    }

    /// Our end of a pipe for work with tokio. The file object closes.
    fn take(&self, place: usize) -> Result<Option<OwnedFd>> {
        let Some(file) = self.files[place].as_object::<File>() else {
            return Ok(None);
        };
        let copy = self.ends[place].upgrade();
        let copy = copy.map(|file| file.try_clone()).transpose();
        let copy = copy.map_err(|error| io_error(&error, &[]))?;
        match file.close() {
            // The program is gone. Python ignores that here.
            Err(error) if error.class() != "builtins:BrokenPipeError" => Err(error),
            _ => Ok(copy),
        }
    }

    /// `communicate(input, timeout)`.
    async fn communicate(&self, input: &Val, limit: Option<&Val>) -> Result<[Val; 2]> {
        let end = deadline(limit);
        let mut talk = self.talk.lock().await;
        if talk.is_some() && input.is_true() {
            return Err(value_error(
                "Cannot send input after starting communication",
            ));
        }
        if talk.is_none() {
            let input = self.plan.bytes(input)?;
            if let Some(file) = self.take(0)?
                && !input.is_empty()
            {
                feed(file, input)?;
            }
            let reading = |place| self.take(place)?.map(Reading::start).transpose();
            *talk = Some([reading(1)?, reading(2)?]);
        }
        let mut nothing = [None, None];
        let parts = talk.as_mut().unwrap_or(&mut nothing);
        let work = async {
            let [output, errors] = &mut *parts;
            let output = match output {
                Some(output) => Some(output.end().await),
                None => None,
            };
            let errors = match errors {
                Some(errors) => Some(errors.end().await),
                None => None,
            };
            self.end().await?;
            Ok([output, errors])
        };
        let done = match end {
            Some(end) => timeout_at(end, work).await.ok(),
            None => Some(work.await),
        };
        let Some(done) = done else {
            let so_far = parts.each_ref().map(|part| {
                let bytes = part.as_ref().map(|part| lock(&part.bytes).clone());
                bytes.filter(|bytes| !bytes.is_empty())
            });
            return Err(expired(&self.plan.args, limit, so_far));
        };
        let [output, errors] = done?.map(|bytes| match bytes {
            Some(bytes) => self.plan.value(bytes),
            None => Ok(Val::None),
        });
        Ok([output?, errors?])
    }
}

fn deadline(limit: Option<&Val>) -> Option<Instant> {
    let limit = crate::arguments::number_of(limit?)?;
    let limit = Duration::try_from_secs_f64(limit.max(0.0)).ok()?;
    Instant::now().checked_add(limit)
}

/// The text of a command in an error: `str` of a list or of a text.
fn expired(command: &Val, limit: Option<&Val>, [output, errors]: [Option<Vec<u8>>; 2]) -> Error {
    let limit = limit.cloned().unwrap_or_default();
    let [output, errors] = [output, errors].map(|bytes| bytes.map_or(Val::None, Into::into));
    time_over(vec![command.clone(), limit], output, errors)
}

fn time_over(args: Vec<Val>, output: Val, errors: Val) -> Error {
    let command = args.first().cloned().unwrap_or_default();
    let limit = args.get(1).cloned().unwrap_or_default();
    let shown = format!(
        "Command '{}' timed out after {} seconds",
        command.to_text(),
        limit.to_text()
    );
    Error::with_args(EXPIRED, args)
        .with_text(shown)
        .with("cmd", command)
        .with("timeout", limit)
        .with("output", output.clone())
        .with("stdout", output)
        .with("stderr", errors)
}

fn failed(args: Vec<Val>, output: Val, errors: Val) -> Error {
    let code = args.first().cloned().unwrap_or_default();
    let command = args.get(1).cloned().unwrap_or_default();
    let shown = command.to_text();
    let shown = match code.int() {
        Some(code) if code < 0 => {
            let signal = i32::try_from(-code).ok().and_then(crate::signal::shown);
            match signal {
                Some(signal) => format!("Command '{shown}' died with {signal}."),
                None => format!("Command '{shown}' died with unknown signal {}.", -code),
            }
        }
        _ => format!(
            "Command '{shown}' returned non-zero exit status {}.",
            code.to_text()
        ),
    };
    Error::with_args(FAILED, args)
        .with_text(shown)
        .with("returncode", code)
        .with("cmd", command)
        .with("output", output.clone())
        .with("stdout", output)
        .with("stderr", errors)
}

/// The constructor of one of the two errors. The names of its first two arguments are `names`.
fn make_error(args: &Args, names: [&str; 2], make: fn(Vec<Val>, Val, Val) -> Error) -> Result {
    let given = |place, name: &str| args.given(place, name).cloned();
    let first = [args.need(0, names[0])?, args.need(1, names[1])?].map(Clone::clone);
    let output = given(2, "output").or_else(|| given(usize::MAX, "stdout"));
    let errors = given(3, "stderr");
    let (output, errors) = (output.unwrap_or_default(), errors.unwrap_or_default());
    Ok(make(first.to_vec(), output, errors).into())
}

/// `subprocess.CompletedProcess`.
struct Completed {
    args: Val,
    code: Val,
    output: Val,
    errors: Val,
}

impl Object for Completed {
    fn class(&self) -> &'static str {
        "subprocess:CompletedProcess"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "args" => Some(self.args.clone()),
            "returncode" => Some(self.code.clone()),
            "stdout" => Some(self.output.clone()),
            "stderr" => Some(self.errors.clone()),
            _ => None,
        }
    }

    fn repr(&self) -> Option<String> {
        let mut parts = vec![
            format!("args={}", self.args.repr()),
            format!("returncode={}", self.code.repr()),
        ];
        for (name, value) in [("stdout", &self.output), ("stderr", &self.errors)] {
            if !value.is_none() {
                parts.push(format!("{name}={}", value.repr()));
            }
        }
        Some(format!("CompletedProcess({})", parts.join(", ")))
    }
}

impl Completed {
    fn check(&self) -> Result<()> {
        if !self.code.is_true() {
            return Ok(());
        }
        let args = vec![self.code.clone(), self.args.clone()];
        Err(failed(args, self.output.clone(), self.errors.clone()))
    }
}

fn completed(args: &Args) -> Result {
    let given = |place, name: &str| args.given(place, name).cloned().unwrap_or_default();
    Ok(Val::object(Completed {
        args: args.need(0, "args")?.clone(),
        code: args.need(1, "returncode")?.clone(),
        output: given(2, "stdout"),
        errors: given(3, "stderr"),
    }))
}

/// `subprocess.run(...)`, with the names that only it has.
async fn run(mut args: Args, world: &World) -> Result<Arc<Completed>> {
    let mut take = |name: &str| {
        let place = args.named.iter().position(|(known, _)| known == name)?;
        Some(args.named.remove(place).1).filter(|value| !value.is_none())
    };
    let (input, limit, check) = (take("input"), take("timeout"), take("check"));
    let has_output = take("capture_output").is_some_and(|value| value.is_true());
    if input.is_some() {
        if args.named("stdin").is_some() {
            let text = "stdin and input arguments may not both be used.";
            return Err(value_error(text));
        }
        args.named.push(("stdin".to_owned(), PIPE.into()));
    }
    if has_output {
        if args.named("stdout").or(args.named("stderr")).is_some() {
            let text = "stdout and stderr arguments may not be used with capture_output.";
            return Err(value_error(text));
        }
        args.named.push(("stdout".to_owned(), PIPE.into()));
        args.named.push(("stderr".to_owned(), PIPE.into()));
    }
    let command = args.need(0, "args")?.clone();
    let program = Popen::start(&args, &command, world).await?;
    let input = input.unwrap_or_default();
    let done = program.communicate(&input, limit.as_ref()).await;
    let [output, errors] = match done {
        Ok(done) => done,
        Err(error) => {
            program.send(9)?;
            program.end().await?;
            return Err(error);
        }
    };
    let code = lock(&program.code).map_or(Val::None, Val::from);
    let done = Completed {
        args: command,
        code,
        output,
        errors,
    };
    if check.is_some_and(|value| value.is_true()) {
        done.check()?;
    }
    Ok(Arc::new(done))
}

async fn check_output(mut args: Args, world: &World) -> Result {
    for name in ["stdout", "check"] {
        if args.named.iter().any(|(known, _)| known == name) {
            return Err(value_error(format!(
                "{name} argument not allowed, it will be overridden."
            )));
        }
    }
    args.named.push(("stdout".to_owned(), PIPE.into()));
    args.named.push(("check".to_owned(), true.into()));
    Ok(run(args, world).await?.output.clone())
}

async fn call(args: Args, world: &World) -> Result {
    let limit = args.named("timeout").cloned();
    let command = args.need(0, "args")?.clone();
    let program = Popen::start(&args, &command, world).await?;
    match program.wait(limit.as_ref()).await {
        Ok(code) => Ok(code.into()),
        Err(error) => {
            program.send(9)?;
            program.end().await?;
            Err(error)
        }
    }
}

async fn check_call(args: Args, world: &World) -> Result {
    let command = args.need(0, "args")?.clone();
    let code = call(args, world).await?;
    if code.is_true() {
        return Err(failed(vec![code, command], Val::None, Val::None));
    }
    Ok(code)
}

async fn popen(args: Args, world: &World) -> Result {
    let command = args.need(0, "args")?.clone();
    Ok(Val::object(Popen::start(&args, &command, world).await?))
}

async fn leave(args: Args, _: &World) -> Result<()> {
    let own = args.me::<Popen>()?;
    for place in 0..own.files.len() {
        own.take(place)?;
    }
    own.end().await?;
    Ok(())
}

/// The process of `asyncio.create_subprocess_exec`. Its number is there as soon as the program ends.
struct Process {
    program: Arc<Popen>,
    code: watch::Receiver<Option<i32>>,
}

impl Object for Process {
    fn class(&self) -> &'static str {
        "asyncio.subprocess:Process"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "pid" => Some(self.program.pid.into()),
            "returncode" => Some(self.code.borrow().map_or(Val::None, Val::from)),
            _ => None,
        }
    }

    fn repr(&self) -> Option<String> {
        Some(format!("<Process {}>", self.program.pid))
    }
}

impl Process {
    async fn end(&self) -> Result<i32> {
        let mut code = self.code.clone();
        let code = code.wait_for(Option::is_some).await;
        let code = code.map(|code| code.unwrap_or_default());
        code.map_err(|_| Error::new("builtins:RuntimeError", "nobody waits for the program"))
    }

    fn send(&self, signal: i64) -> Result<()> {
        if self.code.borrow().is_some() {
            return Err(Error::with_args("builtins:ProcessLookupError", Vec::new()));
        }
        self.program.send(signal)
    }
}

async fn create_exec(args: Args, world: World) -> Result {
    let command: Val = args.items.iter().cloned().collect();
    let given = Args {
        items: vec![command.clone()],
        named: args.named,
    };
    let program = Arc::new(Popen::start(&given, &command, &world).await?);
    let (sender, code) = watch::channel(None);
    let waiting = Arc::clone(&program);
    tokio::spawn(async move {
        if let Ok(code) = waiting.end().await {
            sender.send_replace(Some(code));
        }
    });
    Ok(Val::object(Process { program, code }))
}

async fn create_shell(mut args: Args, world: World) -> Result {
    args.items.splice(0..0, ["/bin/sh".into(), "-c".into()]);
    create_exec(args, world).await
}

async fn talk(args: Args, _: World) -> Result {
    let own = args.me::<Process>()?;
    let input = args.get(1, "input").cloned().unwrap_or_default();
    let done = own.program.communicate(&input, None).await?;
    own.end().await?;
    Ok(Val::tuple(done))
}

fn signal_of(args: &Args) -> Result<i64> {
    args.need_whole(1, "signal")
}

pub(crate) static NAMES: Names = &[
    ("subprocess:PIPE", value!(PIPE)),
    ("subprocess:STDOUT", value!(STDOUT)),
    ("subprocess:DEVNULL", value!(DEVNULL)),
    ("asyncio.subprocess:PIPE", value!(PIPE)),
    ("asyncio.subprocess:STDOUT", value!(STDOUT)),
    ("asyncio.subprocess:DEVNULL", value!(DEVNULL)),
    (
        "subprocess:SubprocessError",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        EXPIRED,
        class!(
            &["subprocess:SubprocessError"],
            quickly!(|args: &Args| make_error(args, ["cmd", "timeout"], time_over))
        ),
    ),
    (
        FAILED,
        class!(
            &["subprocess:SubprocessError"],
            quickly!(|args: &Args| make_error(args, ["returncode", "cmd"], failed))
        ),
    ),
    (
        "subprocess:run",
        calls!(async |args: Args, world: &World| {
            let done: Arc<dyn Object> = run(args, world).await?;
            Ok::<_, Error>(Val::Object(done))
        }),
    ),
    ("subprocess:check_output", calls!(check_output)),
    ("subprocess:call", calls!(call)),
    ("subprocess:check_call", calls!(check_call)),
    (
        "subprocess:CompletedProcess",
        class!(&[], quickly!(completed)),
    ),
    (
        "subprocess:CompletedProcess.check_returncode",
        quick!(|args: &Args| args.me::<Completed>()?.check()),
    ),
    ("subprocess:Popen", class!(&[], calling!(popen))),
    (
        "subprocess:Popen.poll",
        quick!(|args: &Args| args.me::<Popen>()?.poll()),
    ),
    (
        "subprocess:Popen.wait",
        calls!(async |args: Args, _: &World| {
            let own = args.me::<Popen>()?;
            own.wait(args.get(1, "timeout")).await
        }),
    ),
    (
        "subprocess:Popen.communicate",
        calls!(async |args: Args, _: &World| {
            let input = args.get(1, "input").cloned().unwrap_or_default();
            let own = args.me::<Popen>()?;
            let done = own.communicate(&input, args.get(2, "timeout")).await?;
            Ok::<_, Error>(Val::tuple(done))
        }),
    ),
    (
        "subprocess:Popen.kill",
        quick!(|args: &Args| args.me::<Popen>()?.send(9)),
    ),
    (
        "subprocess:Popen.terminate",
        quick!(|args: &Args| args.me::<Popen>()?.send(15)),
    ),
    (
        "subprocess:Popen.send_signal",
        quick!(|args: &Args| args.me::<Popen>()?.send(signal_of(args)?)),
    ),
    (
        "subprocess:Popen.__enter__",
        quick!(|args: &Args| Ok::<_, Error>(args.items.first().cloned())),
    ),
    ("subprocess:Popen.__exit__", calls!(leave)),
    ("asyncio:create_subprocess_exec", later!(create_exec)),
    (
        "asyncio.subprocess:create_subprocess_exec",
        Native::Same("asyncio:create_subprocess_exec"),
    ),
    ("asyncio:create_subprocess_shell", later!(create_shell)),
    (
        "asyncio.subprocess:Process",
        class!(
            &[],
            quickly!(|_: &Args| Err::<Val, _>(type_error("only asyncio makes a Process")))
        ),
    ),
    (
        "asyncio.subprocess:Process.wait",
        later!(async |args: Args, _: World| args.me::<Process>()?.end().await),
    ),
    ("asyncio.subprocess:Process.communicate", later!(talk)),
    (
        "asyncio.subprocess:Process.kill",
        quick!(|args: &Args| args.me::<Process>()?.send(9)),
    ),
    (
        "asyncio.subprocess:Process.terminate",
        quick!(|args: &Args| args.me::<Process>()?.send(15)),
    ),
    (
        "asyncio.subprocess:Process.send_signal",
        quick!(|args: &Args| args.me::<Process>()?.send(signal_of(args)?)),
    ),
];
