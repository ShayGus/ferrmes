//! The log, as Hermes writes it: files in the home that `hermes logs` reads, and stderr.
//!
//! The target of an event is the name of the logger in Hermes, for example `gateway.run`. The texts of the
//! events are from Hermes (MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::{HashMap, HashSet},
    fmt::{self, Write as _},
    fs::{self, File, Metadata, OpenOptions, Permissions},
    io::{self, Write},
    mem,
    os::unix::fs::{MetadataExt, PermissionsExt, chown},
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError},
};

use chrono::Local;
use ferrmes_plugins::LogLine;
use ferrmes_redact::Redactor;
use serde::Deserialize;
use tracing::{
    Event, Level, Subscriber,
    field::{Field, Visit},
    level_filters::LevelFilter,
};
use tracing_appender::non_blocking::{NonBlocking, NonBlockingBuilder, WorkerGuard};
use tracing_subscriber::{
    filter::FilterFn,
    fmt::{
        FmtContext, FormatEvent, FormatFields, FormattedFields,
        format::{self, Writer},
        writer::{MakeWriterExt, OptionalWriter},
    },
    layer::{Layer, SubscriberExt},
    registry::LookupSpan,
    util::SubscriberInitExt,
};

const MEGABYTE: u64 = 1024 * 1024;
/// How many lines can wait for a slow disk, as in Hermes. After that, new lines are lost.
const MOST_WAITING_LINES: usize = 4096;
/// The loggers whose lines are also in `gateway.log`.
const OF_THE_GATEWAY: [&str; 4] = [
    "gateway",
    "hermes_plugins",
    "plugins.platforms",
    "agent.memory_caller_scope",
];
/// The rights of a log file in the home of a package manager. Its group can read the files.
const FOR_THE_GROUP: u32 = 0o660;
const ALL_RIGHTS: u32 = 0o7777;

/// Settings for `agent.log`. Its level also contributes to the shared filter in `subscribe`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LogSettings {
    pub(crate) level: LevelFilter,
    /// Without a limit, the file is never full.
    pub(crate) limit: Option<Limit>,
}

impl Default for LogSettings {
    fn default() -> Self {
        Self {
            level: LevelFilter::INFO,
            limit: Some(Limit::default()),
        }
    }
}

/// When a log file is full, and how many full files stay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Limit {
    pub(crate) size: u64,
    /// At least one.
    pub(crate) old_files: u64,
}

impl Default for Limit {
    fn default() -> Self {
        Self {
            size: 5 * MEGABYTE,
            old_files: 3,
        }
    }
}

/// The files of the log. The last lines are written by [`close`].
pub(crate) struct Log {
    folder: PathBuf,
    /// The rights of each file, if they are not the choice of the system.
    mode: Option<u32>,
    limit: Option<Limit>,
    files: Arc<Files>,
    /// The most that some file or stderr takes.
    level: LevelFilter,
}

/// The threads that write the files. Without them, the files take no more lines. They belong to the process and not to
/// [`Log`]: a hook can still log after all other parts of the gateway have ended.
static WRITERS: Mutex<Vec<WorkerGuard>> = Mutex::new(Vec::new());

/// Waits for the lines before this call, for each file at most a second, and closes the log of the process.
pub(crate) fn close() {
    let writers = mem::take(&mut *WRITERS.lock().unwrap_or_else(PoisonError::into_inner));
    drop(writers);
}

/// The files that are open. Each has its own thread, so that a slow disk does not stop a chat.
#[derive(Default)]
struct Files {
    agent: OnceLock<NonBlocking>,
    errors: OnceLock<NonBlocking>,
    gateway: OnceLock<NonBlocking>,
}

type Place = fn(&Files) -> &OnceLock<NonBlocking>;

impl Log {
    /// Begins the log of this process with `agent.log` and `errors.log`. As in Hermes, a file that cannot be
    /// opened now is no problem. `stderr` is the level for stderr.
    pub(crate) fn start(
        home: &Path,
        is_managed: bool,
        settings: LogSettings,
        stderr: LevelFilter,
    ) -> Self {
        let files = Arc::new(Files::default());
        // As in Hermes, a higher level of `agent.log` also keeps the usual lines out of `gateway.log`, if stderr does
        // not get them.
        let level = LevelFilter::WARN.max(settings.level).max(stderr);
        subscribe(&files, settings.level, stderr, level);
        let mut log = Self {
            folder: home.join("logs"),
            mode: is_managed.then_some(FOR_THE_GROUP),
            limit: settings.limit,
            files,
            level,
        };
        log.open_first_files().ok();
        log
    }

    /// Adds `gateway.log`, and begins to write to stderr. A gateway that finds another one does not get here.
    pub(crate) fn add_gateway(&mut self) -> io::Result<()> {
        self.open_first_files()?;
        self.open("gateway.log", Some(Limit::default()), |files| {
            &files.gateway
        })
    }

    /// [`Self::level`] as a number of `logging` in Python.
    pub(crate) fn level_for_python(&self) -> u8 {
        if self.level >= LevelFilter::DEBUG {
            10
        } else if self.level >= LevelFilter::INFO {
            20
        } else {
            30
        }
    }

    fn open_first_files(&mut self) -> io::Result<()> {
        self.open("agent.log", self.limit, |files| &files.agent)?;
        let limit = Limit {
            size: 2 * MEGABYTE,
            old_files: 2,
        };
        self.open("errors.log", Some(limit), |files| &files.errors)
    }

    fn open(&mut self, name: &str, limit: Option<Limit>, place: Place) -> io::Result<()> {
        if place(&self.files).get().is_some() {
            return Ok(());
        }
        fs::create_dir_all(&self.folder)?;
        let file = LogFile::open(self.folder.join(name), limit, self.mode)?;
        let (writer, guard) = NonBlockingBuilder::default()
            .buffered_lines_limit(MOST_WAITING_LINES)
            .thread_name(name)
            .finish(file);
        place(&self.files).get_or_init(|| writer);
        WRITERS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(guard);
        Ok(())
    }
}

/// Sends the events of this process to the files and to stderr.
fn subscribe(files: &Arc<Files>, agent: LevelFilter, stderr: LevelFilter, most: LevelFilter) {
    let writer = |place: Place| {
        let files = Arc::clone(files);
        move || OptionalWriter::from(place(&files).get().cloned())
    };
    let to_files = writer(|files| &files.agent)
        .with_filter(move |event| *event.level() <= agent)
        .and(writer(|files| &files.errors).with_max_level(Level::WARN))
        .and(
            writer(|files| &files.gateway)
                .with_max_level(Level::INFO)
                .with_filter(move |event| is_of_the_gateway(event.target())),
        );
    let to_stderr = {
        let files = Arc::clone(files);
        move || OptionalWriter::from(files.gateway.get().map(|_| io::stderr()))
    };
    let redactor = Arc::new(Redactor::new(true));
    let layer = |names_chat| {
        let redactor = Arc::clone(&redactor);
        tracing_subscriber::fmt::layer()
            .event_format(Line {
                names_chat,
                redactor,
            })
            .fmt_fields(fields())
            .with_ansi(false)
            .log_internal_errors(false)
    };
    tracing_subscriber::registry()
        .with(
            FilterFn::new(move |event| {
                // The names of Hermes have no `::`. The libraries write only their warnings.
                *event.level() <= most
                    && (*event.level() <= Level::WARN || !event.target().contains("::"))
            })
            .with_max_level_hint(most),
        )
        .with(layer(true).with_writer(to_files).and_then(
            layer(false).with_writer(to_stderr.with_filter(move |event| *event.level() <= stderr)),
        ))
        .init();
}

fn is_of_the_gateway(logger: &str) -> bool {
    OF_THE_GATEWAY.iter().any(|name| logger.starts_with(name))
}

/// Writes a line of Python. The target of an event is a part of the program, and a plugin can have any name for its
/// logger, so the event has the name in a field.
pub(crate) fn write_python(line: &LogLine) {
    macro_rules! write {
        ($target:literal, $level:ident) => {
            tracing::event!(
                target: $target,
                Level::$level,
                python.logger = line.logger,
                python.level = line.level_name,
                python.details = line.details,
                "{}",
                line.text
            )
        };
    }
    match (is_of_the_gateway(&line.logger), line.level) {
        (true, 40..) => write!("gateway", ERROR),
        (true, 30..) => write!("gateway", WARN),
        (true, 20..) => write!("gateway", INFO),
        (true, 10..) => write!("gateway", DEBUG),
        (true, _) => write!("gateway", TRACE),
        (false, 40..) => write!("python", ERROR),
        (false, 30..) => write!("python", WARN),
        (false, 20..) => write!("python", INFO),
        (false, 10..) => write!("python", DEBUG),
        (false, _) => write!("python", TRACE),
    }
}

/// The fields of a span. A span of ferrmes has only the chat.
fn fields() -> impl for<'writer> FormatFields<'writer> + 'static {
    format::debug_fn(|writer, field, value| match field.name() {
        "chat" => write!(writer, "{value:?}"),
        name => write!(writer, " {name}={value:?}"),
    })
}

/// The fields of an event. An event of ferrmes has only its text, and one of [`write_python`] also the others.
#[derive(Default)]
struct Fields {
    text: String,
    logger: Option<String>,
    level: Option<String>,
    details: String,
}

impl Visit for Fields {
    fn record_str(&mut self, field: &Field, value: &str) {
        match field.name() {
            "python.logger" => self.logger = Some(value.to_owned()),
            "python.level" => self.level = Some(value.to_owned()),
            "python.details" => value.clone_into(&mut self.details),
            _ => self.record_debug(field, &value),
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        let written = match field.name() {
            "message" => write!(self.text, "{value:?}"),
            name => write!(self.text, " {name}={value:?}"),
        };
        // The value itself failed. The text up to it stays.
        written.ok();
    }
}

/// The form of a line: `2026-12-25 10:10:24,667 INFO [chat] gateway.run: text`.
struct Line {
    names_chat: bool,
    redactor: Arc<Redactor>,
}

impl<S, N> FormatEvent<S, N> for Line
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'writer> FormatFields<'writer> + 'static,
{
    fn format_event(
        &self,
        context: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        let level = match *event.metadata().level() {
            Level::ERROR if event.metadata().name() == "startup_watchdog.fired" => "CRITICAL",
            Level::ERROR => "ERROR",
            Level::WARN => "WARNING",
            Level::INFO => "INFO",
            Level::DEBUG | Level::TRACE => "DEBUG",
        };
        let mut fields = Fields::default();
        event.record(&mut fields);
        let level = fields.level.as_deref().unwrap_or(level);
        let target = event.metadata().target();
        let logger = fields.logger.as_deref().unwrap_or(target);
        let mut head = format!("{} {level} ", Local::now().format("%Y-%m-%d %H:%M:%S,%3f"));
        if self.names_chat
            && let Some(span) = context.parent_span()
            && let Some(chat) = span.extensions().get::<FormattedFields<N>>()
        {
            write!(head, "[{chat}] ")?;
        }
        write!(head, "{logger}: ")?;
        let (text, details) = (&fields.text, &fields.details);
        writeln!(
            writer,
            "{}",
            redact_log_entry(&self.redactor, logger, &head, text, details)
        )
    }
}

const MISSING_PREFIX: &str = "ferrmes does not have ";
const MISSING_SUFFIX: &str = " of Hermes v1.0.8 yet.";
const WAITS_PREFIX: &str = " It waits for ";
const NOT_IN_HERMES_NAME_PREFIX: &str = "Hermes v1.0.8 does not have the name ";
const NOT_IN_HERMES_SUFFIX: &str = " either.";

#[derive(Default)]
struct MissingNamesInventory {
    modules: HashMap<String, String>,
    waits_for: HashSet<String>,
}

impl MissingNamesInventory {
    fn load() -> Self {
        #[derive(Deserialize)]
        struct RawModule {
            #[serde(default)]
            missing: String,
        }
        #[derive(Deserialize)]
        struct RawInventory {
            #[serde(default)]
            modules: HashMap<String, RawModule>,
            #[serde(default)]
            waits_for: HashMap<String, String>,
        }
        let Ok(raw) = serde_json::from_str::<RawInventory>(ferrmes_plugin_library::NAMES) else {
            return Self::default();
        };
        let modules = raw
            .modules
            .into_iter()
            .map(|(name, info)| (name, info.missing))
            .collect();
        let waits_for = raw.waits_for.into_values().collect();
        Self { modules, waits_for }
    }

    fn is_missing_name(&self, name: &str) -> bool {
        if let Some(module) = name.strip_prefix("the program ") {
            return self.modules.contains_key(module);
        }
        let Some((module, symbol)) = name.rsplit_once('.') else {
            return false;
        };
        let Some(missing) = self.modules.get(module) else {
            return false;
        };
        if symbol == "*" {
            missing
                .split_ascii_whitespace()
                .any(|item| item == "__all__" || !item.starts_with('_'))
        } else {
            missing.split_ascii_whitespace().any(|item| item == symbol)
        }
    }

    fn is_waits_for(&self, target: &str) -> bool {
        self.waits_for.contains(target)
    }

    fn is_known_module(&self, module: &str) -> bool {
        self.modules.contains_key(module)
    }
}

fn missing_names_inventory() -> &'static MissingNamesInventory {
    static INVENTORY: LazyLock<MissingNamesInventory> = LazyLock::new(MissingNamesInventory::load);
    &INVENTORY
}

fn has_missing_name_marker(text: &str) -> bool {
    text.contains(MISSING_PREFIX) || text.contains(NOT_IN_HERMES_NAME_PREFIX)
}

fn unique_marker(texts: &[&str]) -> String {
    let mut tag = 0usize;
    loop {
        let candidate = format!("ferrmesmissing{tag}sym");
        if !texts.iter().any(|text| text.contains(&candidate)) {
            return candidate;
        }
        tag += 1;
    }
}

fn push_placeholder(
    output: &mut String,
    value: &str,
    marker: &str,
    replacements: &mut Vec<(String, String)>,
) {
    let placeholder = format!("{marker}{}end", replacements.len());
    output.push_str(&placeholder);
    replacements.push((placeholder, value.to_owned()));
}

/// Replaces verified Hermes v1.0.8 missing-name symbols inside `ferrmes` diagnostic sentences with
/// inert placeholders so Hermes's secret redactor (e.g. `fal_...` or `secret_scope:...`) does not
/// hide them. Unverified text and real secrets are left untouched for the redactor.
fn mask_missing_names(
    input: &str,
    marker: &str,
    replacements: &mut Vec<(String, String)>,
) -> String {
    if !has_missing_name_marker(input) {
        return input.to_owned();
    }
    let inventory = missing_names_inventory();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    while cursor < input.len() {
        let rest = &input[cursor..];
        let next_missing = rest.find(MISSING_PREFIX);
        let next_not_in_hermes = rest.find(NOT_IN_HERMES_NAME_PREFIX);
        let Some((offset, is_missing)) = (match (next_missing, next_not_in_hermes) {
            (Some(a), Some(b)) => Some(if a <= b { (a, true) } else { (b, false) }),
            (Some(a), None) => Some((a, true)),
            (None, Some(b)) => Some((b, false)),
            (None, None) => None,
        }) else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..offset]);
        cursor += offset;
        if is_missing {
            out.push_str(MISSING_PREFIX);
            cursor += MISSING_PREFIX.len();
            let after_prefix = &input[cursor..];
            let line_end = after_prefix.find('\n').unwrap_or(after_prefix.len());
            if let Some(end) = after_prefix[..line_end].find(MISSING_SUFFIX) {
                let candidate = &after_prefix[..end];
                if inventory.is_missing_name(candidate) {
                    push_placeholder(&mut out, candidate, marker, replacements);
                } else {
                    out.push_str(candidate);
                }
                out.push_str(MISSING_SUFFIX);
                cursor += end + MISSING_SUFFIX.len();
                if let Some(after_waits) = input[cursor..].strip_prefix(WAITS_PREFIX) {
                    let waits_line_end = after_waits.find('\n').unwrap_or(after_waits.len());
                    let token_end = after_waits[..waits_line_end]
                        .find(|ch: char| ch.is_ascii_whitespace())
                        .unwrap_or(waits_line_end);
                    if let Some(target) = after_waits[..token_end].strip_suffix('.')
                        && inventory.is_waits_for(target)
                    {
                        out.push_str(WAITS_PREFIX);
                        push_placeholder(&mut out, target, marker, replacements);
                        out.push('.');
                        cursor += WAITS_PREFIX.len() + token_end;
                    }
                }
            }
        } else {
            out.push_str(NOT_IN_HERMES_NAME_PREFIX);
            cursor += NOT_IN_HERMES_NAME_PREFIX.len();
            let after_prefix = &input[cursor..];
            let line_end = after_prefix.find('\n').unwrap_or(after_prefix.len());
            if let Some(end) = after_prefix[..line_end].find(NOT_IN_HERMES_SUFFIX) {
                let candidate = &after_prefix[..end];
                if let Some((module, attr)) = candidate.rsplit_once('.')
                    && inventory.is_known_module(module)
                {
                    push_placeholder(&mut out, module, marker, replacements);
                    out.push('.');
                    out.push_str(attr);
                } else {
                    out.push_str(candidate);
                }
                out.push_str(NOT_IN_HERMES_SUFFIX);
                cursor += end + NOT_IN_HERMES_SUFFIX.len();
            }
        }
    }
    out
}

fn restore_missing_names(mut text: String, replacements: &[(String, String)]) -> String {
    for (placeholder, original) in replacements {
        text = text.replace(placeholder, original);
    }
    text
}

fn redact_log_entry(
    redactor: &Redactor,
    logger: &str,
    head: &str,
    text: &str,
    details: &str,
) -> String {
    if !has_missing_name_marker(text) && !has_missing_name_marker(details) {
        return redactor.log_entry(logger, head, text, details);
    }
    let marker = unique_marker(&[head, text, details]);
    let mut replacements = Vec::new();
    let masked_text = mask_missing_names(text, &marker, &mut replacements);
    let masked_details = mask_missing_names(details, &marker, &mut replacements);
    if replacements.is_empty() {
        return redactor.log_entry(logger, head, text, details);
    }
    let redacted = redactor.log_entry(logger, head, &masked_text, &masked_details);
    restore_missing_names(redacted, &replacements)
}

pub(crate) fn redact_outgoing(redactor: &Redactor, text: &str) -> String {
    if !has_missing_name_marker(text) {
        return redactor.outgoing(true).redact(text);
    }
    let marker = unique_marker(&[text]);
    let mut replacements = Vec::new();
    let masked = mask_missing_names(text, &marker, &mut replacements);
    if replacements.is_empty() {
        return redactor.outgoing(true).redact(text);
    }
    restore_missing_names(redactor.outgoing(true).redact(&masked), &replacements)
}

/// A log file that other programs write and rename too.
///
/// The programs of Hermes have the same files open, and each of them can put a new file in the place of a full one.
/// The libraries for this (`file-rotate`, `logroller`, `rolling-file`) then go on with the old file.
struct LogFile {
    path: PathBuf,
    limit: Option<Limit>,
    mode: Option<u32>,
    file: Option<File>,
    /// The person knows that the file cannot be written.
    said_so: bool,
}

impl LogFile {
    fn open(path: PathBuf, limit: Option<Limit>, mode: Option<u32>) -> io::Result<Self> {
        let mut log = Self {
            path,
            limit,
            mode,
            file: None,
            said_so: false,
        };
        log.file = Some(log.new_file()?);
        Ok(log)
    }

    /// Opens the file at the path, or makes it.
    fn new_file(&self) -> io::Result<File> {
        let file = OpenOptions::new()
            .append(true)
            .create(true)
            .open(&self.path)?;
        if let Some(mode) = self.mode {
            file.set_permissions(Permissions::from_mode(mode)).ok();
        }
        Ok(file)
    }

    /// Adds a line. One line has one call, see [`NonBlocking`].
    fn add(&mut self, line: &[u8]) -> io::Result<()> {
        let mut file = match self.file.take() {
            Some(file) if self.is_at_the_path(&file) => file,
            _ => self.new_file()?,
        };
        if let Some(limit) = self.limit {
            let found = file.metadata()?;
            let is_full = found.len() + line.len() as u64 >= limit.size;
            if is_full && found.len() > 0 && found.is_file() {
                drop(file);
                file = self.replace(&found, limit.old_files)?;
            }
        }
        file.write_all(line)?;
        self.file = Some(file);
        Ok(())
    }

    fn is_at_the_path(&self, file: &File) -> bool {
        match (fs::metadata(&self.path), file.metadata()) {
            (Ok(there), Ok(ours)) => (there.dev(), there.ino()) == (ours.dev(), ours.ino()),
            (Err(error), _) => error.kind() != io::ErrorKind::NotFound,
            (Ok(_), Err(_)) => false,
        }
    }

    /// Renames the full file and the older ones, and makes a new file with the same rights.
    fn replace(&self, full: &Metadata, old_files: u64) -> io::Result<File> {
        let old = |number: u64| self.path.with_added_extension(number.to_string());
        for number in (1..old_files).rev() {
            rename_if_there(&old(number), &old(number + 1))?;
        }
        rename_if_there(&self.path, &old(1))?;
        let file = self.new_file()?;
        // Else a program of the other user could not write to the file any more.
        if rustix::process::geteuid().is_root() {
            chown(&self.path, Some(full.uid()), Some(full.gid())).ok();
        }
        if self.mode.is_none() {
            file.set_permissions(Permissions::from_mode(full.mode() & ALL_RIGHTS))
                .ok();
        }
        Ok(file)
    }
}

fn rename_if_there(from: &Path, to: &Path) -> io::Result<()> {
    match fs::rename(from, to) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}

impl Write for LogFile {
    /// Adds a line. A line that cannot be written is lost, and the first one is named on stderr.
    fn write(&mut self, line: &[u8]) -> io::Result<usize> {
        let done = self.add(line);
        if let Err(error) = &done
            && !self.said_so
        {
            let path = self.path.display();
            writeln!(
                io::stderr(),
                "hermes_logging: {path} unavailable ({error}); file logging paused until it recovers"
            )
            .ok();
        }
        self.said_so = done.is_err();
        Ok(line.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn cases_and_answers() -> impl Iterator<Item = (Value, Value)> {
        let read = |text| serde_json::from_str::<Value>(text).unwrap();
        let mut cases = read(include_str!("../tests/gateway/hermes/cases.json"));
        let answers = read(include_str!("../tests/gateway/hermes/rotations.json"));
        let list = |value: Value| serde_json::from_value::<Vec<Value>>(value).unwrap();
        let (cases, answers) = (list(cases["rotations"].take()), list(answers));
        assert_eq!(cases.len(), answers.len());
        cases.into_iter().zip(answers)
    }

    #[test]
    fn a_full_or_changed_file_is_treated_as_in_hermes() {
        for (case, answer) in cases_and_answers() {
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join("a.log");
            let number = |name: &str| case[name].as_u64().unwrap();
            let limit = Limit {
                size: number("size"),
                old_files: number("backups"),
            };
            // In Hermes, a zero in one of the two means that there is no limit.
            let limit = Some(limit).filter(|limit| limit.size > 0 && limit.old_files > 0);
            let mode = case.get("managed").map(|_| FOR_THE_GROUP);
            let mut log = LogFile::open(path.clone(), limit, mode).unwrap();
            let mode_of = |path: &Path| fs::metadata(path).unwrap().mode() & 0o777;
            // The rights of a new file are the choice of the person. In the answers they are 644.
            let usual = mode.is_none().then(|| mode_of(&path));
            for step in case["do"].as_array().unwrap() {
                if let Some(line) = step.as_str() {
                    log.write_all(format!("{line}\n").as_bytes()).unwrap();
                    continue;
                }
                let (what, value) = step.as_object().unwrap().iter().next().unwrap();
                let value = value.as_str().unwrap();
                match what.as_str() {
                    "rename" => fs::rename(&path, folder.path().join(value)).unwrap(),
                    "remove" => fs::remove_file(folder.path().join(value)).unwrap(),
                    "write" => fs::write(&path, value).unwrap(),
                    "mode" => {
                        let mode = u32::from_str_radix(value, 8).unwrap();
                        fs::set_permissions(&path, Permissions::from_mode(mode)).unwrap();
                    }
                    _ => unreachable!("{what}"),
                }
            }
            let mut files = json!({});
            for file in fs::read_dir(folder.path()).unwrap().map(Result::unwrap) {
                let mode = Some(mode_of(&file.path())).filter(|mode| Some(*mode) != usual);
                let mode = mode.unwrap_or(0o644);
                files[file.file_name().to_str().unwrap()] = json!([
                    fs::read_to_string(file.path()).unwrap(),
                    format!("{mode:o}")
                ]);
            }
            assert_eq!(files, answer["files"], "{}", case["name"]);
        }
    }

    /// Hermes goes on without the file, and says it one time for each problem.
    #[test]
    #[cfg(target_os = "linux")]
    fn the_log_goes_on_when_the_file_can_be_written_again() {
        use std::os::unix::fs::symlink;

        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.log");
        let mut log = LogFile::open(path.clone(), None, None).unwrap();
        for line in ["one\n", "two\n"] {
            // A disk that is always full.
            fs::remove_file(&path).unwrap();
            symlink("/dev/full", &path).unwrap();
            for _ in 0..2 {
                log.write_all(b"lost\n").unwrap();
                assert!(log.said_so);
            }
            fs::remove_file(&path).unwrap();
            log.write_all(line.as_bytes()).unwrap();
            assert!(!log.said_so);
            assert_eq!(fs::read_to_string(&path).unwrap(), line);
        }
    }

    #[test]
    fn every_redacted_hermes_missing_name_survives_log_redaction() {
        let redactor = Redactor::new(true);
        let head = "2026-12-29 12:00:00,000 WARNING hermes_cli.plugins: ";
        let inventory = missing_names_inventory();

        // Check every `fal_` missing name in Hermes v1.0.8 (all 73 entries that Hermes's redactor masks).
        let mut checked_missing = 0usize;
        for (module, missing) in &inventory.modules {
            let module_has_fal = module.contains("fal_");
            for symbol in missing.split_ascii_whitespace() {
                if !module_has_fal && !symbol.contains("fal_") {
                    continue;
                }
                let full = format!("{module}.{symbol}");
                let line = format!(
                    "Plugin 'demo': __init__.py:1: ferrmes does not have {full} of Hermes v1.0.8 yet."
                );
                let plain = redactor.log_entry("hermes_cli.plugins", head, &line, "");
                if !plain.contains(&full) {
                    checked_missing += 1;
                    let preserved =
                        redact_log_entry(&redactor, "hermes_cli.plugins", head, &line, "");
                    assert!(
                        preserved.contains(&full),
                        "missing name {full} was redacted: {preserved}"
                    );
                    let outgoing = redact_outgoing(&redactor, &line);
                    assert!(
                        outgoing.contains(&full),
                        "outgoing missing name {full} was redacted: {outgoing}"
                    );
                }
            }
        }
        assert_eq!(checked_missing, 73);

        // Star imports, program names, waits_for targets, and unknown attributes on a known Hermes module stay readable.
        for expected in [
            "ferrmes does not have tools.fal_media_inputs.* of Hermes v1.0.8 yet.",
            "ferrmes does not have the program tools.fal_media_inputs of Hermes v1.0.8 yet.",
            "ferrmes does not have tools.fal_media_inputs.prepare_media_inputs of Hermes v1.0.8 yet. It waits for agent.secret_scope:_AUTO_PINNED_HOME.",
            "Hermes v1.0.8 does not have the name tools.fal_media_inputs.not_real either.",
        ] {
            let preserved = redact_log_entry(&redactor, "hermes_cli.plugins", head, expected, "");
            assert!(preserved.contains(expected), "{preserved}");
        }

        // Real secrets, spoofed missing-name sentences, and colliding placeholder text stay redacted.
        let mixed = concat!(
            "ferrmesmissing0sym0end ",
            "ferrmes does not have tools.fal_media_inputs.prepare_media_inputs of Hermes v1.0.8 yet. ",
            "ferrmes does not have fal_spoofedsecret12345 of Hermes v1.0.8 yet. ",
            "key=fal_realsecret1234567890"
        );
        let details = "ferrmes_library.MissingName: ferrmes does not have tools.tool_backend_helpers.fal_key_is_configured of Hermes v1.0.8 yet.\ntoken=fal_tracebacksecret12345";
        let preserved = redact_log_entry(&redactor, "hermes_cli.plugins", head, mixed, details);
        assert!(preserved.contains("ferrmesmissing0sym0end"), "{preserved}");
        assert!(
            preserved.contains("tools.fal_media_inputs.prepare_media_inputs"),
            "{preserved}"
        );
        assert!(
            preserved.contains("tools.tool_backend_helpers.fal_key_is_configured"),
            "{preserved}"
        );
        assert!(!preserved.contains("fal_spoofedsecret12345"), "{preserved}");
        assert!(
            !preserved.contains("fal_realsecret1234567890"),
            "{preserved}"
        );
        assert!(
            !preserved.contains("fal_tracebacksecret12345"),
            "{preserved}"
        );
    }
}
