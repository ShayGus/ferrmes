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
use ferrmes_channels::{Recipient, SendError, SendResult, Streaming, TextUnit};
use ferrmes_redact::python::{is_space, lines};
use ferrmes_storage::deliveries::{flood_wait_seconds, is_flood_error};
use ferrmes_tools::json_fmt::python_json;
use futures_util::future::join_all;
use serde_json::Value;
use tokio::{
    sync::mpsc::{self, UnboundedReceiver, UnboundedSender, WeakUnboundedSender},
    task::{JoinHandle, spawn_blocking},
    time::{Instant, sleep, sleep_until, timeout},
};
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};

use super::{
    connection::Connection,
    display::{Display, LiveStatus, Switch, ToolMode},
    strip,
    talk::{Run, Talk},
    task_card::{self, Step},
};
use crate::gateway::session::Work;

const BETWEEN_EDITS: Duration = Duration::from_millis(1500);
/// A new message takes the line "typing…" away.
const BEFORE_TYPING: Duration = Duration::from_millis(300);
const USUAL_FLOOD: Duration = Duration::from_secs(30);
/// The last change of the list does not hold up the answer for longer.
const TIME_TO_FINISH: Duration = Duration::from_secs(5);
const USUAL_PREVIEW: usize = 40;
const LARGEST_LOG: u64 = 5 * 1024 * 1024;
const OLD_LOGS: usize = 3;
/// `_OWED_SEND_ATTEMPTS`.
const MOST_TRIES: usize = 5;
const NO_EMOJI: &str = "⚙️";
/// Slack cuts a longer text at the line "typing…".
const LONGEST_PHRASE: usize = 48;

/// Hides keys.
pub(super) type Hide = Arc<dyn Fn(&str) -> String + Send + Sync>;

/// The ids of the messages that told of the work. A setting deletes them after the answer.
pub(super) type Traces = Arc<Mutex<Vec<String>>>;

pub(super) fn note(traces: &Traces, sent: &SendResult) {
    let id = sent.as_ref().ok().and_then(|sent| sent.message_id.clone());
    traces
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .extend(id);
}

/// How the list goes with its turn.
pub(super) struct Way {
    pub(super) to: Recipient,
    /// Where the line "typing…" of the turn is.
    pub(super) typing_at: Recipient,
    pub(super) hide: Hide,
    pub(super) is_current: Box<dyn Fn() -> bool + Send + Sync>,
    pub(super) traces: Traces,
}

/// Tells of the calls of tools and of the thoughts.
pub(super) struct Bubble {
    /// One message that grows.
    list: Option<Lane<Event>>,
    log: Option<Lane<Event>>,
    /// The task card of Slack takes the place of the list.
    card: Option<Lane<Step>>,
    has_tools: bool,
    has_thoughts: bool,
}

struct Lane<E> {
    events: UnboundedSender<E>,
    end: CancellationToken,
    task: JoinHandle<()>,
}

enum Event {
    Thought(String),
    Tool {
        name: String,
        preview: String,
        args: Value,
    },
    /// A text of the model is in the chat, so the next call goes into a new list below it.
    Content,
}

/// The emoji of a tool, what it does, and what stands between that and its main argument.
fn face(tool: &str) -> (&'static str, Option<(&'static str, &'static str)>) {
    match tool {
        "terminal" => ("💻", Some(("Running", " "))),
        "execute_code" => ("🐍", Some(("Running code", " "))),
        "read_file" => ("📖", Some(("Reading", " "))),
        "write_file" => ("✍️", Some(("Writing", " "))),
        "patch" => ("🔧", Some(("Editing", " "))),
        "search_files" => ("🔎", Some(("Searching files", " for "))),
        _ => (NO_EMOJI, None),
    }
}

/// What stands behind the name of the bot while a tool runs (`build_status_phrase`). `None`: the usual text.
pub(super) fn phrase(display: &Display, tool: &str, preview: &str) -> Option<String> {
    let status = display.live_status();
    if status == LiveStatus::Off || !display.is_on(Switch::HasFriendlyLabels) {
        return None;
    }
    let mut phrase = match face(tool).1 {
        Some((verb, gap)) => {
            let preview = cut(preview, display.preview_length());
            let preview = lines(&preview).next().map(strip);
            let preview = preview.filter(|_| status == LiveStatus::Full);
            let object = preview.map_or_default(|preview| format!("{gap}{preview}"));
            format!("is {}{object}", verb.to_lowercase())
        }
        None => format!("is using {tool}"),
    };
    if phrase.chars().count() > LONGEST_PHRASE {
        phrase = first(&phrase, LONGEST_PHRASE - 1);
        phrase.truncate(strip_end(&phrase).len());
    }
    Some(phrase + "…")
}

/// The longest message of a list.
#[derive(Clone, Copy)]
struct Room {
    longest: usize,
    unit: TextUnit,
}

impl Room {
    /// It leaves some space for the marks of the format.
    fn of(chat: &Streaming) -> Self {
        let longest = chat.longest_message;
        let spare = if longest > 128 { 64 } else { 0 };
        Self {
            longest: (longest - spare).max(1),
            unit: chat.unit,
        }
    }

    fn split(self, text: &str) -> Vec<String> {
        ferrmes_channels::split(text, self.longest, self.unit)
    }

    /// The parts of one line, each without its number (`_cap_sized_pieces`).
    fn pieces(self, line: &str) -> Vec<String> {
        let mut parts = self.split(line);
        let count = parts.len();
        if count > 1 {
            for (number, part) in (1..).zip(&mut parts) {
                let end = format!(" ({number}/{count})");
                let kept = part.strip_suffix(&end).unwrap_or(part).len();
                part.truncate(kept);
            }
        }
        parts
    }

    /// The lines as messages that the chat app takes (`_split_progress_groups`).
    fn groups(self, lines: &[String]) -> Vec<Vec<String>> {
        let mut groups: Vec<Vec<String>> = Vec::new();
        let mut length = 0;
        for part in lines.iter().flat_map(|line| self.pieces(line)) {
            let own = self.unit.length(&part);
            match groups.last_mut() {
                Some(group) if length + 1 + own <= self.longest => {
                    group.push(part);
                    length += 1 + own;
                }
                _ => {
                    groups.push(vec![part]);
                    length = own;
                }
            }
        }
        groups
    }
}

/// The emoji of a tool for a program (`get_tool_emoji` without a default of its own).
pub(in crate::gateway) fn emoji_for_programs(tool: &str) -> &'static str {
    match face(tool) {
        (emoji, Some(_)) => emoji,
        _ => "⚡",
    }
}

/// Narrow outbound surface needed by [`List`] so unit tests can drive partial-split
/// continuation deterministically without a live Bot API server.
trait ProgressSender: Send + Sync {
    fn log_name(&self) -> &'static str;
    fn send(&self, to: &Recipient, text: &str) -> impl Future<Output = SendResult> + Send;
    fn edit_message(
        &self,
        to: &Recipient,
        id: &str,
        text: &str,
        is_last: bool,
    ) -> impl Future<Output = SendResult> + Send;
    fn resume_partial_send(
        &self,
        to: &Recipient,
        error: &SendError,
    ) -> impl Future<Output = Option<SendResult>> + Send;
    fn send_typing(&self, to: &Recipient) -> impl Future<Output = ()> + Send;
}

impl ProgressSender for Arc<Connection> {
    fn log_name(&self) -> &'static str {
        Connection::log_name(self)
    }

    async fn send(&self, to: &Recipient, text: &str) -> SendResult {
        self.channel.send(to, text).await
    }

    async fn edit_message(
        &self,
        to: &Recipient,
        id: &str,
        text: &str,
        is_last: bool,
    ) -> SendResult {
        self.channel.edit_message(to, id, text, is_last).await
    }

    async fn resume_partial_send(&self, to: &Recipient, error: &SendError) -> Option<SendResult> {
        self.channel.resume_partial_send(to, error).await
    }

    async fn send_typing(&self, to: &Recipient) {
        Connection::send_typing(self, to).await;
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
    /// `card` tells if the turn was stopped. Without it, the chat has no task card.
    pub(super) fn start(
        channel: Arc<Connection>,
        display: &Display,
        mode_of_environment: Option<&str>,
        logs: &Path,
        is_for_bot: bool,
        card: Option<task_card::IsStopped>,
        way: Way,
    ) -> Option<Self> {
        let style = Style::of(display, mode_of_environment);
        let has_tools = !is_for_bot && !matches!(style.mode, ToolMode::Off | ToolMode::Log);
        let has_thoughts = !is_for_bot && card.is_none() && display.is_on(Switch::ShowsThoughts);
        let log = (style.mode == ToolMode::Log).then(|| {
            let file = logs.join("tool_calls.log");
            let (preview, hide) = (style.preview, Arc::clone(&way.hide));
            Lane::start(|events, _| write_log(events, file, preview, hide))
        });
        let mut list = None;
        if let Some(is_stopped) = card {
            let card =
                Lane::start(|steps, _| task_card::show(channel, way, is_stopped, has_tools, steps));
            return Some(Self {
                list,
                log,
                card: Some(card),
                has_tools,
                has_thoughts,
            });
        }
        if (has_tools || has_thoughts) && channel.can_edit() {
            let tools = List {
                room: Room::of(&channel.streaming_in(&way.to.chat_id)),
                channel,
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
                owed_tail: None,
                owed_tail_failures: 0,
                carried: None,
                closed_until: None,
                last_edit: None,
            };
            list = Some(Lane::start(|events, end| tools.run(events, end)));
        }
        (list.is_some() || log.is_some()).then_some(Self {
            list,
            log,
            card: None,
            has_tools,
            has_thoughts,
        })
    }

    pub(super) fn tool(&self, name: &str, preview: &str, args: &Value) {
        let list = self.list.as_ref().filter(|_| self.has_tools);
        for lane in list.into_iter().chain(&self.log) {
            let event = Event::Tool {
                name: name.to_owned(),
                preview: preview.to_owned(),
                args: args.clone(),
            };
            lane.events.send(event).ok();
        }
    }

    /// Tells the task card what a tool does.
    pub(super) fn step(&self, step: impl FnOnce() -> Step) {
        if let Some(card) = &self.card {
            card.events.send(step()).ok();
        }
    }

    pub(super) fn thought(&self, text: &str) {
        if let Some(list) = self.list.as_ref().filter(|_| self.has_thoughts)
            && !text.is_empty()
        {
            list.events.send(Event::Thought(text.to_owned())).ok();
        }
    }

    /// Closes the list at each text of the model that lands in the chat.
    pub(super) fn closer(&self) -> impl Fn() + Send + Sync + 'static {
        // The list ends when its last sender goes, and the text of the model may live longer.
        let events = self.list.as_ref().map(|list| list.events.downgrade());
        move || {
            if let Some(events) = events.as_ref().and_then(WeakUnboundedSender::upgrade) {
                events.send(Event::Content).ok();
            }
        }
    }

    /// Shows what is still missing.
    pub(super) async fn finish(self) {
        let lanes = [self.list, self.log].into_iter().flatten();
        join_all(lanes.map(Lane::finish)).await;
        if let Some(Lane { events, task, .. }) = self.card {
            drop(events);
            // The card must be closed before the answer, or Slack shows it as unfinished.
            if let Err(problem) = task.await {
                warn!(target: "gateway.run", "The task card ended early: {problem}");
            }
        }
    }
}

impl<E> Lane<E> {
    fn start<F>(run: impl FnOnce(UnboundedReceiver<E>, CancellationToken) -> F) -> Self
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let (events, received) = mpsc::unbounded_channel();
        let end = CancellationToken::new();
        Self {
            events,
            end: end.clone(),
            task: tokio::spawn(run(received, end)),
        }
    }

    async fn finish(self) {
        let Self {
            events,
            end,
            mut task,
        } = self;
        drop(events);
        end.cancel();
        if timeout(TIME_TO_FINISH, &mut task).await.is_err() {
            task.abort();
        }
    }
}

struct List<S = Arc<Connection>> {
    channel: S,
    room: Room,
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
    /// Certain-undelivered remainder of a partly delivered split send/edit (`st.owed_tail`).
    owed_tail: Option<SendError>,
    /// Consecutive non-flood retry failures for `owed_tail` (capped at `MOST_TRIES`).
    owed_tail_failures: usize,
    /// How often a send of lines from a list above failed. `None`: there are no such lines.
    carried: Option<usize>,
    /// The chat app wants no message until then.
    closed_until: Option<Instant>,
    last_edit: Option<Instant>,
}

impl<S: ProgressSender> List<S> {
    /// `send_progress_messages`. The turn ends the list with `end`. A list that only waits for a call stays as it is then,
    /// and one that just changed gets its last change.
    async fn run(mut self, mut events: UnboundedReceiver<Event>, end: CancellationToken) {
        while (self.way.is_current)() {
            let due = self.is_due().then(|| self.next_edit());
            let event = tokio::select! {
                biased;
                () = end.cancelled() => return,
                event = events.recv() => event,
                () = sleep_until(due.unwrap_or_else(Instant::now)), if due.is_some() => {
                    self.catch_up().await;
                    self.last_edit = Some(Instant::now());
                    continue;
                }
            };
            let Some(event) = event else {
                return;
            };
            let Some(line) = self.take(event) else {
                continue;
            };
            let mut pause = BEFORE_TYPING;
            let mut is_shown = self.rolls_over().await;
            if !is_shown {
                // A line that comes too soon waits for the next one, or for the end of the turn.
                let after_last = self.last_edit.map(|last| last + BETWEEN_EDITS);
                pause = after_last.map_or(Duration::ZERO, |next| next - Instant::now());
                if pause.is_zero() {
                    if !(self.way.is_current)() {
                        return;
                    }
                    if !self.show(&line).await {
                        continue;
                    }
                    is_shown = true;
                    pause = BEFORE_TYPING;
                }
            }
            if is_shown {
                self.last_edit = Some(Instant::now());
            }
            tokio::select! {
                biased;
                () = end.cancelled() => return self.finish(events).await,
                () = sleep(pause) => (),
            }
            if is_shown && (self.way.is_current)() {
                self.channel.send_typing(&self.way.typing_at).await;
            }
        }
    }

    /// The last change of the list (`_drain_progress_on_cancel`). Lines without a message of their own are not sent.
    async fn finish(mut self, mut events: UnboundedReceiver<Event>) {
        while let Ok(event) = events.try_recv() {
            if matches!(event, Event::Content) {
                self.rolls_over().await;
                self.flush().await;
            }
            if self.take(event).is_some() {
                self.rolls_over().await;
            }
        }
        if self.message.is_some() {
            self.rolls_over().await;
        }
        self.flush().await;
    }

    /// `_flush_progress_edit`. It comes also when the message shows all lines.
    async fn flush(&self) {
        if let Some(id) = &self.message
            && self.can_edit
            && !self.lines.is_empty()
            && !self.must_wait()
        {
            let text = self.lines.join("\n");
            let shown = self
                .channel
                .edit_message(&self.way.to, id, &text, true)
                .await;
            log_failure(self.channel.log_name(), &shown);
        }
    }

    /// Puts an event into the list. Returns the new line.
    fn take(&mut self, event: Event) -> Option<String> {
        match event {
            Event::Content => {
                self.close();
                None
            }
            Event::Thought(text) => {
                let line = (self.way.hide)(&format!("💬 {text}"));
                self.lines.push(line.clone());
                Some(line)
            }
            Event::Tool {
                name,
                preview,
                args,
            } => self.add(&name, &preview, &args),
        }
    }

    /// Whether the chat app wants no message now.
    fn must_wait(&self) -> bool {
        self.closed_until.is_some_and(|end| end > Instant::now())
    }

    /// Whether a change waits that the chat app did not take.
    fn is_due(&self) -> bool {
        self.is_owed && !self.lines.is_empty()
            || !self.owed_lists.is_empty()
            || self.owed_tail.is_some()
    }

    /// Holds the certain-undelivered tail of a partly delivered split send/edit (`_hold_partial_tail`).
    fn hold_partial_tail(&mut self, problem: &SendError) -> bool {
        if !is_partial_delivery(problem) {
            return false;
        }
        if has_undelivered_tail(problem) {
            self.owed_tail = Some(problem.clone());
        }
        true
    }

    /// Settles a partly delivered progress group so its head is never replayed whole; its unsent
    /// tail becomes `owed_tail` and any remaining groups ride as a fresh bubble (`_settle_partial_progress`).
    fn settle_partial_progress(&mut self, problem: &SendError, rest: Vec<String>) -> bool {
        if !self.hold_partial_tail(problem) {
            return false;
        }
        let _ = self.waits_for_flood(problem);
        self.message = None;
        self.lines = rest;
        self.is_owed = !self.lines.is_empty();
        self.carried = self.is_owed.then(|| self.carried.unwrap_or_default());
        true
    }

    /// Resumes `owed_tail` ahead of newer progress (`_owed_tail_blocks` in Hermes).
    /// Returns `true` while a tail remains owed so later lines wait in order.
    async fn owed_tail_blocks(&mut self) -> bool {
        let Some(tail) = self.owed_tail.take() else {
            return false;
        };
        let resumed = self.channel.resume_partial_send(&self.way.to, &tail).await;
        match resumed {
            None => {
                self.owed_tail_failures = 0;
                false
            }
            Some(Ok(sent)) => {
                note(&self.way.traces, &Ok(sent));
                self.owed_tail_failures = 0;
                false
            }
            Some(Err(problem)) => {
                log_error(self.channel.log_name(), &problem);
                let flooded = self.waits_for_flood(&problem);
                if !flooded {
                    self.owed_tail_failures += 1;
                }
                if has_undelivered_tail(&problem)
                    && (flooded || self.owed_tail_failures < MOST_TRIES)
                {
                    self.owed_tail = Some(problem);
                    return true;
                }
                if !flooded {
                    warn!(
                        target: "gateway.run",
                        "Progress: gave up on the undelivered tail of a split tool-progress message"
                    );
                }
                self.owed_tail_failures = 0;
                false
            }
        }
    }

    /// Brings what the chat app did not take (`_deliver_flood_pending_progress`).
    async fn catch_up(&mut self) {
        if self.must_wait() {
            return;
        }
        if let Some((id, text)) = self.owed_lists.front().cloned() {
            let shown = self
                .channel
                .edit_message(&self.way.to, &id, &text, true)
                .await;
            log_failure(self.channel.log_name(), &shown);
            let is_kept = match shown {
                Ok(_) => false,
                Err(problem) => {
                    let partial = self.hold_partial_tail(&problem);
                    let flooded = self.waits_for_flood(&problem);
                    !partial && (flooded || problem.is_retryable)
                }
            };
            if !is_kept {
                self.owed_lists.pop_front();
            }
            return;
        }
        let waits = self.is_owed && !self.lines.is_empty();
        if self.owed_tail.is_some() && (self.owed_tail_blocks().await || !waits) {
            return;
        }
        if let Some(last) = self.lines.last().cloned()
            && !self.rolls_over().await
        {
            self.show(&last).await;
        }
    }

    /// `_note_flood`
    fn waits_for_flood(&mut self, problem: &SendError) -> bool {
        let is_flood = is_flood(problem);
        if is_flood {
            let wait = problem.retry_after.unwrap_or_else(|| {
                let secs = flood_wait_seconds(Some(&problem.text), USUAL_FLOOD.as_secs_f64());
                Duration::try_from_secs_f64(secs.max(0.0)).unwrap_or(USUAL_FLOOD)
            });
            self.closed_until = Some(Instant::now() + wait);
            self.is_owed = true;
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

    /// A text of the model is in the chat (`_reset_progress_bubble`).
    fn close(&mut self) {
        let mut lines = mem::take(&mut self.lines);
        let message = self.message.take();
        if let Some(id) = message.filter(|_| self.is_owed && self.can_edit && !lines.is_empty()) {
            // The list above gets one more change. What does not fit into it goes into the next list.
            let mut groups = self.room.groups(&lines).into_iter();
            if let Some(first) = groups.next() {
                self.owed_lists.push_back((id, first.join("\n")));
            }
            lines = groups.flatten().collect();
        } else if self.carried.is_none() {
            lines.clear();
        }
        self.carried = (!lines.is_empty()).then(|| self.carried.unwrap_or_default());
        self.lines = lines;
        self.last_line = None;
        self.repeats = 1;
    }

    fn add(&mut self, name: &str, preview: &str, args: &Value) -> Option<String> {
        if self.style.mode == ToolMode::New && name == self.last_tool {
            return None;
        }
        name.clone_into(&mut self.last_tool);
        let line = (self.way.hide)(&self.style.line(name, preview, args, &mut self.was_command));
        let is_again =
            self.style.mode != ToolMode::Verbose && self.last_line.as_ref() == Some(&line);
        let shown = if is_again {
            self.repeats += 1;
            self.lines.pop();
            with_count(&line, self.repeats)
        } else {
            self.last_line = Some(line.clone());
            self.repeats = 1;
            line
        };
        self.lines.push(shown.clone());
        Some(shown)
    }

    /// Lines from a list above are nowhere else in the chat, so a failed send of them comes again, but not for ever
    /// (`_owed_send_failed`).
    fn tries_again(&mut self) -> bool {
        let Some(failures) = &mut self.carried else {
            return false;
        };
        *failures += 1;
        if *failures < MOST_TRIES {
            self.is_owed = true;
            return true;
        }
        warn!(target: "gateway.run", "Progress: gave up on carried tool-progress lines after {MOST_TRIES} failed sends");
        self.carried = None;
        false
    }

    /// `_send_progress_text`
    async fn send(&self, text: &str) -> SendResult {
        let sent = self.channel.send(&self.way.to, text).await;
        note(&self.way.traces, &sent);
        log_failure(self.channel.log_name(), &sent);
        sent
    }

    /// Puts a list that is too long for one message into more of them (`_roll_progress_overflow_if_needed`). Returns
    /// false if nothing is done with the new line yet.
    async fn rolls_over(&mut self) -> bool {
        if self.lines.is_empty() || !self.can_edit || self.must_wait() {
            return false;
        }
        let mut groups = VecDeque::from(self.room.groups(&self.lines));
        if groups.len() <= 1 {
            return false;
        }
        if self.owed_tail_blocks().await {
            return true;
        }
        if let Some(id) = &self.message {
            let first = groups.pop_front().unwrap_or_default().join("\n");
            let shown = self
                .channel
                .edit_message(&self.way.to, id, &first, true)
                .await;
            log_failure(self.channel.log_name(), &shown);
            if let Err(problem) = shown {
                if self.settle_partial_progress(&problem, groups.into_iter().flatten().collect()) {
                    return true;
                }
                if problem.is_retryable || self.waits_for_flood(&problem) {
                    return true;
                }
                self.can_edit = false;
                return false;
            }
        }
        while let Some(group) = groups.pop_front() {
            match self.send(&group.join("\n")).await {
                Ok(sent) => {
                    if let Some(id) = sent.message_id {
                        self.message = Some(id);
                        self.carried = self.carried.map(|_| 0);
                    }
                }
                Err(problem) => {
                    let rest = groups.iter().flatten().cloned().collect();
                    if self.settle_partial_progress(&problem, rest) {
                        return true;
                    }
                    if self.waits_for_flood(&problem) || self.tries_again() {
                        groups.push_front(group);
                        self.message = None;
                        self.lines = groups.into_iter().flatten().collect();
                        return true;
                    }
                }
            }
            self.lines = group;
        }
        self.is_owed = false;
        self.carried = None;
        true
    }

    /// Brings the list in the chat up to date (`_progress_send_or_edit`). Returns false if it still waits.
    async fn show(&mut self, line: &str) -> bool {
        if self.must_wait() || self.owed_tail_blocks().await {
            self.is_owed = true;
            return false;
        }
        if let Some(id) = self.message.as_ref().filter(|_| self.can_edit) {
            let text = self.lines.join("\n");
            let shown = self
                .channel
                .edit_message(&self.way.to, id, &text, true)
                .await;
            log_failure(self.channel.log_name(), &shown);
            let Err(problem) = shown else {
                self.is_owed = false;
                return true;
            };
            if self.settle_partial_progress(&problem, Vec::new()) {
                return true;
            }
            if problem.is_retryable {
                return false;
            }
            if self.waits_for_flood(&problem) {
                info!(target: "gateway.run", "[{}] Progress edit flood control, backing off", self.channel.log_name());
                return false;
            }
            self.can_edit = false;
        }
        let text = if self.can_edit {
            &self.lines.join("\n")
        } else {
            line
        };
        match self.send(text).await {
            Ok(sent) => {
                self.is_owed = false;
                if sent.message_id.is_some() {
                    self.message = sent.message_id;
                    self.carried = None;
                }
            }
            Err(problem) => {
                if !self.settle_partial_progress(&problem, Vec::new())
                    && !self.waits_for_flood(&problem)
                    && !self.tries_again()
                {
                    self.is_owed = false;
                }
            }
        }
        true
    }
}

fn log_failure(app: &str, sent: &SendResult) {
    if let Err(problem) = sent {
        log_error(app, problem);
    }
}

fn log_error(app: &str, problem: &SendError) {
    debug!(target: "gateway.run", "[{app}] Progress message error: {}", problem.text);
}

fn is_flood(problem: &SendError) -> bool {
    if problem.retry_after.is_some() || is_flood_error(Some(&problem.text)) {
        return true;
    }
    let lower = problem.text.to_ascii_lowercase();
    lower.contains("flood") || lower.contains("retry after")
}

fn is_partial_delivery(problem: &SendError) -> bool {
    problem.delivered.is_some()
        || problem
            .raw_response
            .as_deref()
            .is_some_and(|raw| raw["partial_overflow"] == true)
}

fn has_undelivered_tail(problem: &SendError) -> bool {
    problem.raw_response.as_deref().is_some_and(|raw| {
        raw["undelivered_chunks"]
            .as_array()
            .is_some_and(|arr| !arr.is_empty())
            || raw["undelivered_rich_parts"]
                .as_array()
                .is_some_and(|arr| !arr.is_empty())
    })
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
            Some((verb, gap)) => format!("{emoji} {verb}{gap}{short}"),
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

/// `text.rstrip()`
pub(super) fn strip_end(text: &str) -> &str {
    text.trim_end_matches(is_space)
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

/// What the message of a long turn says.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Words {
    General,
    /// How long it works, and on what.
    Short,
    /// The number of the request to the model too.
    Full,
}

/// Says every few minutes that a long turn still works. It is one message that changes.
pub(super) struct Heartbeat(JoinHandle<()>);

impl Heartbeat {
    pub(super) fn start(
        channel: Arc<Connection>,
        to: Recipient,
        pause: Duration,
        words: Words,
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
                let iteration = doing.work.as_ref().filter(|_| words == Words::Full);
                let last = doing.work.as_ref().map(|work| work.last.clone());
                let parts: Vec<String> = iteration
                    .map(Work::iteration)
                    .into_iter()
                    .chain(doing.tool.or(last).filter(|doing| !doing.is_empty()))
                    .collect();
                let detail = if parts.is_empty() {
                    String::new()
                } else {
                    format!(" — {}", parts.join(", "))
                };
                let minutes = began.elapsed().as_secs() / 60;
                let text = if words == Words::General {
                    "still on it".to_owned()
                } else {
                    format!("⏳ Working — {minutes} min{detail}")
                };
                if let Some(id) = &message
                    && channel.edit_message(&to, id, &text, false).await.is_ok()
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

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use ferrmes_channels::Sent;
    use serde_json::json;

    use super::*;

    /// `_split_progress_groups` of Hermes v1.0.8 gave these groups (`gateway/run_turn_progress.py`).
    #[test]
    fn lines_go_into_messages_as_in_hermes() {
        let of = |unit| Room { longest: 60, unit };
        let lines = |lines: &[&str]| lines.iter().map(ToString::to_string).collect::<Vec<_>>();
        for unit in [TextUnit::Utf16, TextUnit::Character] {
            let fit = lines(&[&"a".repeat(29), &"b".repeat(30)]);
            assert_eq!(of(unit).groups(&fit), [fit]);
            let long = lines(&[&"a".repeat(29), &"b".repeat(31)]);
            assert_eq!(of(unit).groups(&long), [&long[..1], &long[1..]]);
            let words: Vec<_> = (0..30).map(|number| format!("word{number}")).collect();
            let wanted = [
                vec![words[0..7].join(" ")],
                vec![words[7..13].join(" ")],
                vec![words[13..19].join(" ")],
                vec![words[19..25].join(" ")],
                vec![words[25..].join(" "), "end".to_owned()],
            ];
            let one = [words.join(" "), "end".to_owned()];
            assert_eq!(of(unit).groups(&one), wanted);
        }
        // A cat is one character and two units of UTF-16.
        let cats = lines(&[&"🐈".repeat(31), "b"]);
        assert_eq!(of(TextUnit::Character).groups(&cats), [&cats[..]]);
        let parts = [lines(&[&"🐈".repeat(22)]), lines(&[&"🐈".repeat(9), "b"])];
        assert_eq!(of(TextUnit::Utf16).groups(&cats), parts);
    }

    fn sent_with_id(id: impl Into<String>) -> Sent {
        Sent {
            message_id: Some(id.into()),
            ..Sent::default()
        }
    }

    type DecideFn = Box<dyn Fn(&str, usize) -> SendResult + Send + Sync>;

    struct FakeSender {
        edits: Mutex<Vec<String>>,
        sends: Mutex<Vec<String>>,
        resumes: Mutex<Vec<Vec<String>>>,
        landed: Mutex<Vec<String>>,
        decide_edit: Mutex<Option<DecideFn>>,
        decide_send: Mutex<Option<DecideFn>>,
        decide_resume: Mutex<Option<DecideFn>>,
    }

    impl FakeSender {
        fn new() -> Self {
            Self {
                edits: Mutex::default(),
                sends: Mutex::default(),
                resumes: Mutex::default(),
                landed: Mutex::default(),
                decide_edit: Mutex::default(),
                decide_send: Mutex::default(),
                decide_resume: Mutex::default(),
            }
        }
    }

    impl ProgressSender for Arc<FakeSender> {
        fn log_name(&self) -> &'static str {
            "Telegram"
        }

        fn send(&self, _to: &Recipient, text: &str) -> impl Future<Output = SendResult> + Send {
            let attempt = {
                let mut sends = self.sends.lock().unwrap();
                sends.push(text.to_owned());
                sends.len()
            };
            let result = {
                let guard = self.decide_send.lock().unwrap();
                match guard.as_ref() {
                    Some(f) => f(text, attempt),
                    None => Ok(sent_with_id(format!("m{attempt}"))),
                }
            };
            if result.is_ok() {
                self.landed.lock().unwrap().push(text.to_owned());
            }
            std::future::ready(result)
        }

        fn edit_message(
            &self,
            _to: &Recipient,
            _id: &str,
            text: &str,
            _is_last: bool,
        ) -> impl Future<Output = SendResult> + Send {
            let attempt = {
                let mut edits = self.edits.lock().unwrap();
                edits.push(text.to_owned());
                edits.len()
            };
            let result = {
                let guard = self.decide_edit.lock().unwrap();
                match guard.as_ref() {
                    Some(f) => f(text, attempt),
                    None => Ok(sent_with_id("7")),
                }
            };
            std::future::ready(result)
        }

        fn resume_partial_send(
            &self,
            _to: &Recipient,
            error: &SendError,
        ) -> impl Future<Output = Option<SendResult>> + Send {
            let Some(chunks) = error
                .raw_response
                .as_deref()
                .and_then(|raw| raw.get("undelivered_chunks"))
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect::<Vec<_>>()
                })
            else {
                return std::future::ready(None);
            };
            let attempt = {
                let mut resumes = self.resumes.lock().unwrap();
                resumes.push(chunks.clone());
                resumes.len()
            };
            let joined = chunks.join("\n");
            let result = {
                let guard = self.decide_resume.lock().unwrap();
                match guard.as_ref() {
                    Some(f) => f(&joined, attempt),
                    None => Ok(sent_with_id(format!("r{attempt}"))),
                }
            };
            if result.is_ok() {
                self.landed.lock().unwrap().extend(chunks);
            }
            std::future::ready(Some(result))
        }

        fn send_typing(&self, _to: &Recipient) -> impl Future<Output = ()> + Send {
            std::future::ready(())
        }
    }

    fn test_list(sender: Arc<FakeSender>) -> List<Arc<FakeSender>> {
        List {
            channel: sender,
            room: Room::of(&Streaming::default()),
            style: Style {
                mode: ToolMode::All,
                preview: 0,
                has_words: false,
            },
            way: Way {
                to: Recipient::chat("-1001"),
                typing_at: Recipient::chat("-1001"),
                hide: Arc::new(str::to_owned),
                is_current: Box::new(|| true),
                traces: Traces::default(),
            },
            can_edit: true,
            lines: Vec::new(),
            message: Some("7".to_owned()),
            last_tool: String::new(),
            last_line: None,
            repeats: 1,
            was_command: false,
            is_owed: false,
            owed_lists: VecDeque::new(),
            owed_tail: None,
            owed_tail_failures: 0,
            carried: None,
            closed_until: None,
            last_edit: None,
        }
    }

    fn partial_error(undelivered: &[&str], retry_after: Option<Duration>, text: &str) -> SendError {
        let mut err = SendError::new(text).after_parts(1, 1 + undelivered.len());
        err.retry_after = retry_after;
        err.raw_response = Some(Box::new(json!({
            "partial_overflow": true,
            "delivered_chunks": 1,
            "total_chunks": 1 + undelivered.len(),
            "undelivered_chunks": undelivered,
        })));
        err
    }

    /// Mirrors `test_run_progress_owed_overflow.py`: a partial edit/send settles the head once and
    /// retries ONLY its undelivered tail without re-editing or re-posting landed chunks.
    #[tokio::test]
    async fn partial_split_continues_only_undelivered_tail_without_reposting_head() {
        let sender = Arc::new(FakeSender::new());
        *sender.decide_edit.lock().unwrap() = Some(Box::new(|_, _| {
            Err(partial_error(
                &["tail-chunk-2", "tail-chunk-3"],
                None,
                "Connection reset",
            ))
        }));
        *sender.decide_resume.lock().unwrap() = Some(Box::new(|_, attempt| {
            if attempt == 1 {
                Err(partial_error(&["tail-chunk-3"], None, "Connection reset"))
            } else {
                Ok(sent_with_id("r2"))
            }
        }));
        let mut list = test_list(Arc::clone(&sender));
        list.message = None;
        list.owed_lists
            .push_back(("7".to_owned(), "chunk-1-head".to_owned()));
        list.lines = vec!["later-tool-line".to_owned()];
        list.is_owed = true;

        // Tick 1: owed edit partially lands -> popped from owed_lists, tail saved in owed_tail.
        list.catch_up().await;
        assert!(list.owed_lists.is_empty());
        assert!(list.owed_tail.is_some());
        assert_eq!(sender.edits.lock().unwrap().len(), 1);
        assert!(sender.sends.lock().unwrap().is_empty());

        // Tick 2: resume attempt 1 delivers tail-chunk-2 and narrows owed_tail to tail-chunk-3.
        list.catch_up().await;
        assert!(list.owed_tail.is_some());
        assert!(sender.sends.lock().unwrap().is_empty());

        // Tick 3: resume attempt 2 delivers tail-chunk-3, then later-tool-line sends in order.
        list.catch_up().await;
        assert!(list.owed_tail.is_none());
        assert_eq!(sender.edits.lock().unwrap().len(), 1);
        assert_eq!(sender.resumes.lock().unwrap().len(), 2);
        assert_eq!(
            sender.resumes.lock().unwrap()[1],
            vec!["tail-chunk-3".to_owned()]
        );
        assert_eq!(
            *sender.sends.lock().unwrap(),
            vec!["later-tool-line".to_owned()]
        );
    }

    /// Raw flood wording without `retry_after` still arms the flood window and stops looping.
    #[tokio::test]
    async fn raw_flood_wording_arms_window_without_looping() {
        let sender = Arc::new(FakeSender::new());
        *sender.decide_send.lock().unwrap() = Some(Box::new(|_, _| {
            Err(SendError::new(
                "Flood control exceeded. Retry in 20 seconds",
            ))
        }));
        let mut list = test_list(Arc::clone(&sender));
        list.message = None;
        list.lines = vec!["tool line".to_owned()];
        list.is_owed = true;

        list.catch_up().await;
        assert!(list.must_wait());
        assert_eq!(sender.sends.lock().unwrap().len(), 1);

        // Subsequent tick during open flood window must not fire another send.
        list.catch_up().await;
        assert_eq!(sender.sends.lock().unwrap().len(), 1);

        // Bare "retry after" without numeric seconds or retry_after also arms the flood window.
        let mut bare_list = test_list(Arc::new(FakeSender::new()));
        assert!(bare_list.waits_for_flood(&SendError::new("Too many requests, retry after soon")));
        assert!(bare_list.must_wait());
    }

    /// Non-flood tail retries give up after 5 attempts and log the Hermes warning.
    #[tokio::test]
    async fn owed_tail_gives_up_after_five_non_flood_failures() {
        let sender = Arc::new(FakeSender::new());
        *sender.decide_resume.lock().unwrap() = Some(Box::new(|_, _| {
            Err(partial_error(&["stuck-tail"], None, "Bad Request"))
        }));
        let mut list = test_list(Arc::clone(&sender));
        list.owed_tail = Some(partial_error(&["stuck-tail"], None, "Bad Request"));

        for attempt in 1..MOST_TRIES {
            assert!(list.owed_tail_blocks().await, "attempt {attempt}");
        }
        assert!(!list.owed_tail_blocks().await, "5th failure gives up");
        assert!(list.owed_tail.is_none());
        assert_eq!(list.owed_tail_failures, 0);
        assert_eq!(sender.resumes.lock().unwrap().len(), MOST_TRIES);
    }

    /// A partial delivery whose tail is uncertain (no `undelivered_chunks`) is NOT resent.
    #[tokio::test]
    async fn uncertain_partial_tail_is_not_resent() {
        let sender = Arc::new(FakeSender::new());
        let mut uncertain = SendError::new("timed out").after_parts(1, 2);
        uncertain.raw_response = Some(Box::new(json!({
            "partial_overflow": true,
            "delivered_chunks": 1,
            "total_chunks": 2,
            "delivery_uncertain": true,
        })));
        let err_clone = uncertain.clone();
        *sender.decide_edit.lock().unwrap() = Some(Box::new(move |_, _| Err(err_clone.clone())));

        let mut list = test_list(Arc::clone(&sender));
        list.message = None;
        list.owed_lists
            .push_back(("7".to_owned(), "chunk-1-head".to_owned()));
        list.catch_up().await;
        assert!(list.owed_lists.is_empty());
        assert!(list.owed_tail.is_none());
        assert_eq!(sender.edits.lock().unwrap().len(), 1);
    }
}
