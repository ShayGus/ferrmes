//! What the chat shows while a turn works: the calls of tools, and a line after some minutes.
//!
//! Ported from `gateway/run_turn_progress.py` and `gateway/run_turn.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use std::{
    collections::VecDeque,
    fs::{self, OpenOptions},
    io::{self, Write as _},
    mem,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use chrono::Local;
use ferrmes_channels::{Channel as _, Recipient, SendError, SendResult, TelegramChannel, TextUnit};
use ferrmes_redact::python::lines;
use ferrmes_tools::json_fmt::python_json;
use serde_json::Value;
use tokio::{
    sync::mpsc::{self, UnboundedReceiver, UnboundedSender},
    task::{JoinHandle, spawn_blocking},
    time::{Instant, sleep, sleep_until, timeout},
};
use tracing::{debug, info, warn};

use super::{
    display::{Display, Switch, ToolMode},
    talk::{Run, Talk},
};

const BETWEEN_EDITS: Duration = Duration::from_millis(1500);
/// A new message takes the line "typing…" away.
const BEFORE_TYPING: Duration = Duration::from_millis(300);
const USUAL_FLOOD: Duration = Duration::from_secs(30);
/// The last change of the list does not hold up the answer for longer.
const TIME_TO_FINISH: Duration = Duration::from_secs(5);
/// The longest message of Telegram, in units of UTF-16, with some room for the marks of the format.
const LONGEST: usize = 4096 - 64;
const USUAL_PREVIEW: usize = 40;
const LARGEST_LOG: u64 = 5 * 1024 * 1024;
const OLD_LOGS: usize = 3;
/// `_OWED_SEND_ATTEMPTS`.
const MOST_TRIES: usize = 5;
const NO_EMOJI: &str = "⚙️";

/// Hides keys.
pub(super) type Hide = Arc<dyn Fn(&str) -> String + Send + Sync>;

/// The ids of the messages that told of the work. A setting deletes them after the answer.
pub(super) type Traces = Arc<Mutex<Vec<String>>>;

fn note(traces: &Traces, sent: &SendResult) {
    let id = sent.as_ref().ok().and_then(|sent| sent.message_id.clone());
    traces
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .extend(id);
}

/// How the list goes with its turn.
pub(super) struct Way {
    pub(super) hide: Hide,
    pub(super) is_current: Box<dyn Fn() -> bool + Send + Sync>,
    pub(super) traces: Traces,
}

/// The list of the calls of tools. It is one message that grows.
pub(super) struct Bubble {
    events: UnboundedSender<Event>,
    task: JoinHandle<()>,
}

enum Event {
    Tool {
        name: String,
        preview: String,
        args: Value,
    },
    /// A text of the model is in the chat, so the next call goes into a new list below it.
    Content,
}

/// The emoji of a tool, and the words before its main argument.
fn face(tool: &str) -> (&'static str, Option<&'static str>) {
    match tool {
        "terminal" => ("💻", Some("Running ")),
        "execute_code" => ("🐍", Some("Running code ")),
        "read_file" => ("📖", Some("Reading ")),
        "write_file" => ("✍️", Some("Writing ")),
        "patch" => ("🔧", Some("Editing ")),
        "search_files" => ("🔎", Some("Searching files for ")),
        _ => (NO_EMOJI, None),
    }
}

/// How the lines look.
pub(super) struct Style {
    mode: ToolMode,
    /// The longest main argument. 0: the usual one, or no limit if all is shown.
    preview: usize,
    has_words: bool,
}

impl Bubble {
    pub(super) fn start(
        channel: Arc<TelegramChannel>,
        to: Recipient,
        display: &Display,
        mode_of_environment: Option<&str>,
        logs: &Path,
        way: Way,
    ) -> Option<Self> {
        let style = Style::of(display, mode_of_environment);
        let (events, received) = mpsc::unbounded_channel();
        let task = match style.mode {
            ToolMode::Off => return None,
            ToolMode::Log => {
                let file = logs.join("tool_calls.log");
                tokio::spawn(write_log(received, file, style.preview, way.hide))
            }
            ToolMode::New | ToolMode::All | ToolMode::Verbose => {
                let list = List {
                    channel,
                    to,
                    style,
                    way,
                    can_edit: !display.separates_tools(),
                    lines: Vec::new(),
                    message: None,
                    last_tool: String::new(),
                    last_line: None,
                    repeats: 1,
                    was_command: false,
                    is_owed: false,
                    owed_lists: VecDeque::new(),
                    carried: None,
                    closed_until: None,
                    last_edit: None,
                };
                tokio::spawn(list.run(received))
            }
        };
        Some(Self { events, task })
    }

    pub(super) fn tool(&self, name: &str, preview: &str, args: &Value) {
        let event = Event::Tool {
            name: name.to_owned(),
            preview: preview.to_owned(),
            args: args.clone(),
        };
        self.events.send(event).ok();
    }

    /// Closes the list at each text of the model that lands in the chat.
    pub(super) fn closer(&self) -> impl Fn() + Send + Sync + 'static {
        // The list ends when its last sender goes, and the text of the model may live longer.
        let events = self.events.downgrade();
        move || {
            if let Some(events) = events.upgrade() {
                events.send(Event::Content).ok();
            }
        }
    }

    /// Shows what is still missing.
    pub(super) async fn finish(self) {
        let Self { events, mut task } = self;
        drop(events);
        if timeout(TIME_TO_FINISH, &mut task).await.is_err() {
            task.abort();
        }
    }
}

struct List {
    channel: Arc<TelegramChannel>,
    to: Recipient,
    style: Style,
    way: Way,
    /// `false`: each call gets a message of its own.
    can_edit: bool,
    lines: Vec<String>,
    message: Option<String>,
    last_tool: String,
    last_line: Option<String>,
    repeats: usize,
    was_command: bool,
    /// The chat does not show the last lines yet.
    is_owed: bool,
    /// Lists above a text that still lack their last change: the message and its text.
    owed_lists: VecDeque<(String, String)>,
    /// How often a send of lines from a list above failed. `None`: there are no such lines.
    carried: Option<usize>,
    /// Telegram wants no message until then.
    closed_until: Option<Instant>,
    last_edit: Option<Instant>,
}

impl List {
    async fn run(mut self, mut events: UnboundedReceiver<Event>) {
        loop {
            let is_due = self.is_owed || !self.owed_lists.is_empty();
            let due = is_due.then(|| self.next_edit());
            let event = tokio::select! {
                event = events.recv() => event,
                () = sleep_until(due.unwrap_or_else(Instant::now)), if due.is_some() => {
                    if !(self.way.is_current)() {
                        return;
                    }
                    self.catch_up().await;
                    continue;
                }
            };
            if !(self.way.is_current)() {
                return;
            }
            match event {
                None => break,
                Some(Event::Content) => self.close().await,
                Some(Event::Tool {
                    name,
                    preview,
                    args,
                }) => self.add(&name, &preview, &args).await,
            }
        }
        if self.is_owed && !self.must_wait() && (self.way.is_current)() {
            self.show().await;
        }
    }

    /// Whether Telegram wants no message now.
    fn must_wait(&self) -> bool {
        self.closed_until.is_some_and(|end| end > Instant::now())
    }

    async fn catch_up(&mut self) {
        let Some((id, text)) = self.owed_lists.front() else {
            self.show().await;
            return;
        };
        let shown = self.channel.edit_in_topic(&self.to, id, text, true).await;
        self.last_edit = Some(Instant::now());
        log_failure(&shown);
        let is_kept =
            shown.is_err_and(|problem| self.waits_for_flood(&problem) || problem.is_retryable);
        if !is_kept {
            self.owed_lists.pop_front();
        }
    }

    fn waits_for_flood(&mut self, problem: &SendError) -> bool {
        let is_flood = is_flood(problem);
        if is_flood {
            self.closed_until = Some(Instant::now() + problem.retry_after.unwrap_or(USUAL_FLOOD));
        }
        is_flood
    }

    fn next_edit(&self) -> Instant {
        let after_last = self.last_edit.map(|last| last + BETWEEN_EDITS);
        let times = [after_last, self.closed_until];
        times
            .into_iter()
            .flatten()
            .max()
            .unwrap_or_else(Instant::now)
    }

    async fn close(&mut self) {
        if self.is_owed && !self.must_wait() {
            self.show().await;
        }
        let mut lines = mem::take(&mut self.lines);
        if !self.is_owed || self.message.is_none() && self.carried.is_none() {
            lines.clear();
        } else if let Some(id) = self.message.take() {
            // The list above gets one more change. What does not fit into it goes into the next list.
            let mut groups = groups(&lines).into_iter();
            if let Some(first) = groups.next() {
                self.owed_lists.push_back((id, first.join("\n")));
            }
            lines = groups.flatten().collect();
        }
        self.is_owed = !lines.is_empty();
        self.carried = self.is_owed.then(|| self.carried.unwrap_or_default());
        self.lines = lines;
        self.message = None;
        self.last_line = None;
        self.repeats = 1;
    }

    async fn add(&mut self, name: &str, preview: &str, args: &Value) {
        if self.style.mode == ToolMode::New && name == self.last_tool {
            return;
        }
        name.clone_into(&mut self.last_tool);
        let line = (self.way.hide)(&self.style.line(name, preview, args, &mut self.was_command));
        let is_again =
            self.style.mode != ToolMode::Verbose && self.last_line.as_ref() == Some(&line);
        if is_again {
            self.repeats += 1;
            // Without a list, the line is already a message of its own.
            self.lines.pop();
            self.lines.push(with_count(&line, self.repeats));
        } else {
            self.lines.push(line.clone());
            self.last_line = Some(line);
            self.repeats = 1;
        }
        if self.can_edit {
            self.is_owed = true;
            return;
        }
        let text = self.lines.pop().unwrap_or_default();
        self.lines.clear();
        if self.must_wait() {
            // Without a list, only the newest line comes later.
            self.lines.push(text);
            self.is_owed = true;
            return;
        }
        self.send_alone(&text).await;
        self.type_again().await;
    }

    async fn send_alone(&mut self, line: &str) {
        self.is_owed = false;
        self.last_edit = Some(Instant::now());
        for part in split(line) {
            let sent = self.channel.send(&self.to, &part).await;
            note(&self.way.traces, &sent);
            log_failure(&sent);
            if sent.is_err_and(|problem| self.waits_for_flood(&problem)) {
                self.lines = vec![line.to_owned()];
                self.is_owed = true;
                return;
            }
        }
    }

    /// Lines from a list above are nowhere else in the chat, so a failed send of them comes again, but not for ever.
    fn tries_again(&mut self) -> bool {
        let Some(failures) = &mut self.carried else {
            return false;
        };
        *failures += 1;
        if *failures < MOST_TRIES {
            return true;
        }
        warn!(target: "gateway.run", "Progress: gave up on carried tool-progress lines after {MOST_TRIES} failed sends");
        self.carried = None;
        false
    }

    /// Brings the list in the chat up to date.
    async fn show(&mut self) {
        if !self.can_edit {
            if let Some(line) = self.lines.pop() {
                self.send_alone(&line).await;
                self.type_again().await;
            }
            return;
        }
        self.is_owed = false;
        self.last_edit = Some(Instant::now());
        let lines = mem::take(&mut self.lines);
        let mut groups = groups(&lines);
        while !groups.is_empty() {
            let group = groups.remove(0);
            let text = group.join("\n");
            let is_edit = self.message.is_some();
            let shown = if let Some(id) = &self.message {
                self.channel.edit_in_topic(&self.to, id, &text, true).await
            } else {
                let sent = self.channel.send(&self.to, &text).await;
                note(&self.way.traces, &sent);
                sent
            };
            log_failure(&shown);
            match shown {
                Ok(sent) => {
                    if !is_edit {
                        self.message = sent.message_id;
                        self.carried = None;
                    }
                }
                Err(problem) => {
                    if self.waits_for_flood(&problem)
                        || is_edit && problem.is_retryable
                        || !is_edit && self.tries_again()
                    {
                        self.is_owed = true;
                        self.lines = [group].into_iter().chain(groups).flatten().collect();
                        return;
                    }
                    if is_edit {
                        // The message cannot change any more, so each next call comes as a message.
                        self.can_edit = false;
                        self.message = None;
                        self.send_alone(lines.last().map_or("", String::as_str))
                            .await;
                        self.type_again().await;
                        return;
                    }
                }
            }
            if groups.is_empty() {
                self.lines = group;
            } else {
                self.message = None;
            }
        }
        self.type_again().await;
    }

    async fn type_again(&self) {
        sleep(BEFORE_TYPING).await;
        if (self.way.is_current)() {
            self.channel.send_typing(&self.to).await;
        }
    }
}

fn log_failure(sent: &SendResult) {
    match sent {
        Err(problem) if is_flood(problem) => {
            info!(target: "gateway.run", "[Telegram] Progress edit flood control, backing off");
        }
        Err(problem) => {
            debug!(target: "gateway.run", "Progress message error: {}", problem.text);
        }
        Ok(_) => {}
    }
}

fn is_flood(problem: &SendError) -> bool {
    let text = problem.text.to_lowercase();
    problem.retry_after.is_some() || text.contains("flood") || text.contains("retry after")
}

impl Style {
    pub(super) fn of(display: &Display, mode_of_environment: Option<&str>) -> Self {
        Self {
            mode: display.tool_mode(mode_of_environment),
            preview: display.preview_length(),
            has_words: display.is_on(Switch::HasFriendlyLabels),
        }
    }

    /// The line for one call (`_progress_build_message`).
    pub(super) fn line(
        &self,
        tool: &str,
        preview: &str,
        args: &Value,
        was_command: &mut bool,
    ) -> String {
        let (emoji, words) = face(tool);
        let is_whole = self.mode == ToolMode::Verbose;
        let command = args["command"]
            .as_str()
            .filter(|command| tool == "terminal" && !command.trim().is_empty());
        let had_command = mem::replace(was_command, command.is_some());
        if let Some(command) = command {
            // Commands in a row are blocks without the name of the tool between them.
            let head = if had_command {
                String::new()
            } else {
                format!("{emoji} {tool}\n")
            };
            let command = command.trim_end();
            let shown = if is_whole {
                command.to_owned()
            } else {
                self.first_line(command)
            };
            return format!("{head}```\n{shown}\n```");
        }
        if is_whole && let Some(args) = args.as_object().filter(|args| !args.is_empty()) {
            let names: Vec<_> = args.keys().map(|name| format!("'{name}'")).collect();
            return format!(
                "{emoji} {tool}([{}])\n{}",
                names.join(", "),
                self.whole(args)
            );
        }
        if preview.is_empty() {
            return format!("{emoji} {tool}...");
        }
        let short = cut(preview, if is_whole { 0 } else { self.most() });
        match words.filter(|_| self.has_words && !is_whole) {
            Some(words) => format!("{emoji} {words}{short}"),
            None => format!("{emoji} {tool}: \"{short}\""),
        }
    }

    const fn most(&self) -> usize {
        if self.preview == 0 {
            USUAL_PREVIEW
        } else {
            self.preview
        }
    }

    fn first_line(&self, command: &str) -> String {
        let mut lines = lines(command);
        let line = lines.next().unwrap_or(command);
        if line.chars().count() > self.most() {
            return shortened(line, self.most());
        }
        let more = if lines.next().is_some() { " ..." } else { "" };
        format!("{line}{more}")
    }

    /// `verbose_tool_args_text`.
    fn whole(&self, args: &serde_json::Map<String, Value>) -> String {
        let mut text = python_json(&Value::Object(args.clone()));
        if self.preview > 0 && text.chars().count() > self.preview {
            text = shortened(&text, self.preview);
        }
        if text.contains("```") {
            return text;
        }
        let mut shown = String::new();
        let mut signs = text.chars();
        while let Some(sign) = signs.next() {
            match (sign, sign == '\\') {
                (_, false) => shown.push(sign),
                (_, true) => match signs.next() {
                    Some('n') => shown.push('\n'),
                    Some('t') => shown.push('\t'),
                    Some(other) => shown.extend(['\\', other]),
                    None => shown.push('\\'),
                },
            }
        }
        format!("```\n{shown}\n```")
    }
}

/// The text, or its start with `...`. 0 is no limit.
fn cut(text: &str, most: usize) -> String {
    if most == 0 || text.chars().count() <= most {
        return text.to_owned();
    }
    match most.checked_sub(3) {
        Some(kept) => first(text, kept) + "...",
        None => ".".repeat(most),
    }
}

/// `text[:most - 3] + "..."` of a text that is longer than `most`. Below 0, Python counts from the end.
fn shortened(text: &str, most: usize) -> String {
    let kept = most
        .checked_sub(3)
        .unwrap_or_else(|| (text.chars().count() + most).saturating_sub(3));
    first(text, kept) + "..."
}

fn first(text: &str, count: usize) -> String {
    text.chars().take(count).collect()
}

/// A count behind the end of a block would keep the block open, so there it gets a line of its own.
fn with_count(line: &str, count: usize) -> String {
    let ends_block = line
        .rsplit('\n')
        .next()
        .is_some_and(|last| last.trim() == "```");
    let gap = if ends_block { '\n' } else { ' ' };
    format!("{line}{gap}(×{count})")
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

fn split(text: &str) -> Vec<String> {
    if units(text) <= LONGEST {
        return vec![text.to_owned()];
    }
    ferrmes_channels::split(text, LONGEST, TextUnit::Utf16)
}

/// The lines as messages that Telegram takes.
fn groups(lines: &[String]) -> Vec<Vec<String>> {
    let mut groups: Vec<Vec<String>> = Vec::new();
    let mut length = 0;
    for part in lines.iter().flat_map(|line| split(line)) {
        let more = units(&part) + 1;
        match groups.last_mut() {
            Some(group) if length + more <= LONGEST => {
                group.push(part);
                length += more;
            }
            _ => {
                groups.push(vec![part]);
                length = more;
            }
        }
    }
    groups
}

async fn write_log(mut events: UnboundedReceiver<Event>, file: PathBuf, most: usize, hide: Hide) {
    while let Some(event) = events.recv().await {
        let Event::Tool { name, preview, .. } = event else {
            continue;
        };
        let when = Local::now().format("%Y-%m-%d %H:%M:%S");
        let what = if preview.is_empty() {
            format!("{name}:")
        } else {
            format!("{name}: \"{}\"", cut(&preview, most))
        };
        let line = hide(&format!("{when}  {what}"));
        let file = file.clone();
        match spawn_blocking(move || append(&file, &line)).await {
            Ok(Ok(())) => {}
            Ok(Err(problem)) => warn!(target: "gateway.run", "Tool log write failed: {problem}"),
            Err(problem) => warn!(target: "gateway.run", "Tool log write failed: {problem}"),
        }
    }
}

/// Adds a line. A log that is too large becomes `tool_calls.log.1`.
fn append(file: &Path, line: &str) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let length = fs::metadata(file).map_or(0, |data| data.len());
    if length > 0 && length + line.len() as u64 >= LARGEST_LOG {
        let old = |number: usize| PathBuf::from(format!("{}.{number}", file.display()));
        for number in (1..OLD_LOGS).rev() {
            match fs::rename(old(number), old(number + 1)) {
                Err(problem) if problem.kind() != io::ErrorKind::NotFound => return Err(problem),
                _ => {}
            }
        }
        fs::rename(file, old(1))?;
    }
    let mut log = OpenOptions::new().create(true).append(true).open(file)?;
    writeln!(log, "{line}")
}

/// Says every few minutes that a long turn still works. It is one message that changes.
pub(super) struct Heartbeat(JoinHandle<()>);

impl Heartbeat {
    pub(super) fn start(
        channel: Arc<TelegramChannel>,
        to: Recipient,
        pause: Duration,
        is_generic: bool,
        (talk, run): (Arc<Talk>, Run),
        traces: Traces,
    ) -> Self {
        let beat = async move {
            let began = Instant::now();
            let mut message: Option<String> = None;
            loop {
                sleep(pause).await;
                let Some(doing) = talk.doing().filter(|_| talk.is_current(run)) else {
                    return;
                };
                let detail = doing
                    .tool
                    .map_or_else(String::new, |tool| format!(" — {tool}"));
                let minutes = began.elapsed().as_secs() / 60;
                let text = if is_generic {
                    "still on it".to_owned()
                } else {
                    format!("⏳ Working — {minutes} min{detail}")
                };
                if let Some(id) = &message
                    && channel
                        .edit_message(&to.chat_id, id, &text, false)
                        .await
                        .is_ok()
                {
                    continue;
                }
                if !talk.is_current(run) {
                    return;
                }
                let sent = channel.send(&to, &text).await;
                note(&traces, &sent);
                match sent {
                    Ok(sent) => message = sent.message_id,
                    Err(problem) => {
                        debug!(target: "gateway.run", "Long-running notification error: {}", problem.text);
                    }
                }
            }
        };
        Self(tokio::spawn(beat))
    }
}

impl Drop for Heartbeat {
    fn drop(&mut self) {
        self.0.abort();
    }
}
