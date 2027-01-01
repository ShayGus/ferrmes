//! The task card of Slack: one card in the thread of a turn that shows each tool and how it goes.
//!
//! Ported from `gateway/run_turn_progress.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{iter, sync::Arc};

use ferrmes_redact::python::is_space;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;
use tracing::{info, warn};

use super::{
    connection::Connection,
    progress::{Way, note, strip_end},
};

/// A card shows only the last tasks.
const MOST_TASKS: usize = 8;
const LONGEST_TITLE: usize = 120;
const LONGEST_PREVIEW: usize = 64;
/// The place has no thread, so each other card would fail too (`_CARD_DESTINATION_REFUSALS`).
const NO_CARD_HERE: [&str; 3] = [
    "No Slack thread target",
    "slack task_card requires a thread anchor",
    "slack task_card requires a thread anchor (Slack streams are thread replies)",
];

pub(super) type IsStopped = Box<dyn Fn() -> bool + Send + Sync>;

/// What a tool does now.
pub(super) enum Step {
    Started {
        id: String,
        tool: String,
        preview: String,
    },
    Ended {
        id: String,
        tool: String,
        is_error: bool,
    },
}

/// Shows the steps until the last sender goes, and then closes the card. `has_text`: the settings ask for the calls of
/// tools, so they come as a text where no card can be.
pub(super) async fn show(
    channel: Arc<Connection>,
    way: Way,
    is_stopped: IsStopped,
    has_text: bool,
    mut steps: UnboundedReceiver<Step>,
) {
    let mut card = Card {
        channel: &channel,
        way: &way,
        has_text,
        tasks: Tasks::default(),
        form: Form::Card,
    };
    while let Some(step) = steps.recv().await {
        if is_stopped() {
            continue;
        }
        card.tasks.take(step);
        if steps.is_closed() {
            // The turn is over, so one change shows all that is left.
            while let Ok(step) = steps.try_recv() {
                card.tasks.take(step);
            }
        }
        card.publish().await;
    }
    if let Some(relay) = channel.relay() {
        // The answer comes also if the card stays open.
        relay
            .stop_native_task_card_progress(&way.to, json!({}))
            .await
            .ok();
    }
}

enum Form {
    Card,
    /// One message that changes, with its id.
    Text(Option<String>),
    /// The place takes neither.
    Nothing,
}

struct Card<'c> {
    channel: &'c Connection,
    way: &'c Way,
    has_text: bool,
    tasks: Tasks,
    form: Form,
}

impl Card<'_> {
    /// `_task_card_publish`
    async fn publish(&mut self) {
        let Some(relay) = self.channel.relay() else {
            return;
        };
        if matches!(self.form, Form::Nothing) {
            return;
        }
        let to = &self.way.to;
        if !relay.native_task_card_destination_supported(to, &json!({})) {
            self.have_no_card("no thread anchor");
        }
        if matches!(self.form, Form::Card) {
            let tasks: Vec<_> = self
                .tasks
                .shown()
                .iter()
                .map(|task| self.chunk(task))
                .collect();
            let sent = relay.send_native_task_card_progress(to, &tasks, json!({}));
            let Err(problem) = sent.await else {
                return;
            };
            if problem.is_declined() {
                warn!(
                    target: "gateway.run",
                    "Slack native task-card progress DECLINED by the connector's egress guard — suppressing the text fallback for the rest of this turn (the destination is not approved)"
                );
                self.form = Form::Nothing;
            } else if NO_CARD_HERE.contains(&&*problem.text) {
                self.have_no_card(&problem.text);
            } else {
                warn!(
                    target: "gateway.run",
                    "Slack native task-card progress failed; falling back to an editable text update: {}", problem.text
                );
                self.form = Form::Text(None);
            }
        }
        self.publish_text().await;
    }

    fn chunk(&self, task: &Task) -> Value {
        json!({"id": task.id, "title": (self.way.hide)(&task.title), "status": task.status.name()})
    }

    /// `_task_card_uncardable_destination`
    fn have_no_card(&mut self, reason: &str) {
        let then = if self.has_text {
            if matches!(self.form, Form::Card) {
                self.form = Form::Text(None);
            }
            "tool progress continues as an editable text update"
        } else {
            self.form = Form::Nothing;
            "tool progress stays off for this turn"
        };
        info!(target: "gateway.run", "Slack native task cards are unsupported for this destination ({reason}); {then}");
    }

    /// `_task_card_send_or_edit_fallback`
    async fn publish_text(&mut self) {
        let Form::Text(message) = &mut self.form else {
            return;
        };
        let (channel, to) = (self.channel, &self.way.to);
        let text = (self.way.hide)(&self.tasks.text());
        if let Some(id) = message {
            match channel.edit_message(to, id, &text, false).await {
                Ok(_) => return,
                Err(problem) if problem.is_declined() => {
                    warn!(
                        target: "gateway.run",
                        "Task-card fallback edit DECLINED by the connector's egress guard; suppressing progress delivery for the rest of this turn (the destination is not approved)"
                    );
                    self.form = Form::Nothing;
                    return;
                }
                Err(_) => {}
            }
        }
        let sent = channel.send(to, &text).await;
        note(&self.way.traces, &sent);
        if let Some(id) = sent.ok().and_then(|sent| sent.message_id) {
            *message = Some(id);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Runs,
    Complete,
    Failed,
}

impl Status {
    const fn name(self) -> &'static str {
        match self {
            Self::Runs => "in_progress",
            Self::Complete => "complete",
            Self::Failed => "error",
        }
    }

    const fn word(self) -> &'static str {
        match self {
            Self::Runs => "running",
            Self::Complete => "complete",
            Self::Failed => "error",
        }
    }
}

struct Task {
    id: String,
    title: String,
    status: Status,
}

/// The tools of the turn in the order of their first step (`_TaskCardState`).
#[derive(Default)]
struct Tasks {
    all: Vec<Task>,
    without_id: usize,
}

impl Tasks {
    fn take(&mut self, step: Step) {
        match step {
            Step::Started { id, tool, preview } => {
                let preview = compact(&preview, LONGEST_PREVIEW);
                let title = if preview.is_empty() {
                    tool
                } else {
                    format!("{tool} - {preview}")
                };
                let id = self.id_of(id);
                self.begin(id, &title);
            }
            Step::Ended { id, tool, is_error } => {
                let id = self.id_of(id);
                let place = self.all.iter().position(|task| task.id == id);
                let place = place.unwrap_or_else(|| self.begin(id, &tool));
                self.all[place].status = if is_error {
                    Status::Failed
                } else {
                    Status::Complete
                };
            }
        }
    }

    fn id_of(&mut self, id: String) -> String {
        if !id.is_empty() {
            return id;
        }
        self.without_id += 1;
        format!("anonymous_{}", self.without_id)
    }

    /// Returns the place of the task.
    fn begin(&mut self, id: String, title: &str) -> usize {
        let task = Task {
            title: compact(title, LONGEST_TITLE),
            status: Status::Runs,
            id,
        };
        if let Some(place) = self.all.iter().position(|old| old.id == task.id) {
            self.all[place] = task;
            return place;
        }
        self.all.push(task);
        self.all.len() - 1
    }

    fn shown(&self) -> &[Task] {
        &self.all[self.all.len().saturating_sub(MOST_TASKS)..]
    }

    fn text(&self) -> String {
        let lines = self.shown().iter();
        let lines = lines.map(|task| format!("- {} - {}", task.title, task.status.word()));
        let lines: Vec<_> = iter::once("ferrmes is working".to_owned())
            .chain(lines)
            .collect();
        lines.join("\n")
    }
}

/// The text in one line that is not too long.
fn compact(text: &str, longest: usize) -> String {
    let words: Vec<_> = text
        .split(is_space)
        .filter(|word| !word.is_empty())
        .collect();
    let line = words.join(" ");
    if line.chars().count() <= longest {
        return line;
    }
    let start: String = line.chars().take(longest - 3).collect();
    format!("{}...", strip_end(&start))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started(id: &str, tool: &str, preview: &str) -> Step {
        Step::Started {
            id: id.to_owned(),
            tool: tool.to_owned(),
            preview: preview.to_owned(),
        }
    }

    fn ended(id: &str, tool: &str, is_error: bool) -> Step {
        Step::Ended {
            id: id.to_owned(),
            tool: tool.to_owned(),
            is_error,
        }
    }

    /// The expected texts follow `_TaskCardState` of Hermes.
    #[test]
    fn each_tool_keeps_its_line_from_the_start_to_the_end() {
        let mut tasks = Tasks::default();
        tasks.take(started("a", "terminal", "echo  one\n\ttwo"));
        tasks.take(started("b", "terminal", ""));
        tasks.take(ended("a", "terminal", true));
        tasks.take(ended("c", "patch", false));
        tasks.take(started("", "todo", "x"));
        tasks.take(ended("", "todo", false));
        assert_eq!(
            tasks.text(),
            "ferrmes is working\n- terminal - echo one two - error\n- terminal - running\n- patch - complete\n\
             - todo - x - running\n- todo - complete"
        );
        let ids: Vec<_> = tasks.shown().iter().map(|task| &*task.id).collect();
        assert_eq!(ids, ["a", "b", "c", "anonymous_1", "anonymous_2"]);
    }

    #[test]
    fn only_the_last_tasks_show_and_a_long_title_is_cut() {
        let mut tasks = Tasks::default();
        for id in 0..10 {
            tasks.take(started(&id.to_string(), "read_file", &"word ".repeat(40)));
        }
        let shown = tasks.shown();
        assert_eq!((shown.len(), &*shown[0].id), (MOST_TASKS, "2"));
        let preview = ["word"; 12].join(" ") + " w...";
        assert_eq!(shown[0].title, format!("read_file - {preview}"));
    }
}
