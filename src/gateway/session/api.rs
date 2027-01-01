//! What a request of the API server adds to a turn, and what it sees of the turn while it runs.
//!
//! Hermes: the observers and `prepare_api_execution` in `gateway/session_api_turn.py`.

use std::{
    collections::VecDeque,
    mem,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicBool, Ordering::SeqCst},
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use ferrmes_types::{JsonObject, SessionId as SavedId, StoredMessage};
use serde_json::{Map, Value};
use tokio::sync::mpsc;

use super::{Ended, Running, Session, State, StopCause};
use crate::gateway::{
    chat_apps::{MOST_FOLLOWING, hide_failure},
    ids::Generation,
    turn::TurnEnd,
    wire::Outcome,
};

/// What one request adds to its turn.
#[derive(Clone, Debug)]
pub(in crate::gateway) struct ApiTurn {
    /// The chat before the question, if the program sent it. It counts instead of the saved one.
    pub(in crate::gateway) history: Option<Arc<Vec<StoredMessage>>>,
    pub(in crate::gateway) question: QuestionFrom,
    pub(in crate::gateway) observers: Arc<Observers>,
    /// The fixed model of the chat, as the usage of the turn names it. An error says that the turn has another one.
    pub(in crate::gateway) runtime: Option<Result<Value, String>>,
    /// The turn fails because of something in the request that Hermes does not check before.
    pub(in crate::gateway) breaks_off: Option<BreaksOff>,
    /// The message has parts, and none of them is a text. The chat keeps a message without content.
    pub(in crate::gateway) has_no_text: bool,
    /// The watchers get what the model says between two tools as a text of its own.
    pub(in crate::gateway) shows_comments: bool,
}

/// Where a turn fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gateway) enum BreaksOff {
    /// Before the agent.
    Start,
    /// At the question, before the agent saves it.
    Question,
    /// At the rest of what the model gets.
    Context,
}

/// Where the question of a turn comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gateway) enum QuestionFrom {
    Request,
    /// The chat ends with the same question, because the turn before did not answer it. The turn answers that one.
    LastOfTheChat,
    /// It is what a person said too late to the turn before, see [`Late`].
    TooLate,
}

/// What a person said to the turn of a program after its last request.
///
/// Hermes: `_settle_turn_end_steer` in `agent/interrupt_control.py`, and `_run_agent_drain_pending` and
/// `_run_agent_queued_followup` in `gateway/run_turn.py`.
#[derive(Clone, Debug)]
pub(in crate::gateway) enum Late {
    /// It is the next question, for the same request.
    Next(String),
    /// The gateway ends, so no turn takes it. `is_of_turn`: the person said it to this turn, not to the one before.
    Dropped { text: String, is_of_turn: bool },
    /// Too many turns followed each other already. The next request brings it.
    Postponed { text: String, is_of_turn: bool },
}

/// What a turn of a program leaves for the one after it.
#[derive(Default)]
pub(super) struct Later {
    /// How many turns followed each other for one request.
    following: u8,
    /// When the first one of them began.
    began: Option<Instant>,
    /// They wait for the results of the tools in the next turn.
    pub(super) notes: Vec<String>,
    /// They are the questions after the next turn.
    questions: VecDeque<String>,
    /// The first turn of the chat leaves a note, and the last one of its request writes it.
    pub(super) owes_note: bool,
}

/// A step of the turn for a program that watches it.
#[derive(Clone, Debug)]
pub(in crate::gateway) enum Observed {
    Text(String),
    Thoughts(String),
    Status {
        kind: &'static str,
        text: String,
    },
    /// A text of the model as a whole, beside its calls.
    Comment {
        text: String,
        already_streamed: bool,
    },
    ToolStarted {
        call: ToolCall,
        /// What the call does, in few words.
        preview: Option<String>,
    },
    ToolEnded {
        call: ToolCall,
        result: Arc<str>,
        is_error: bool,
    },
    /// A question about a permission, or its end. The type is one of the events of a chat, such as `approval.request`.
    Question {
        kind: &'static str,
        payload: Value,
    },
}

/// A call as the model wrote it. The events of a chat have a shorter form.
#[derive(Clone, Debug)]
pub(in crate::gateway) struct ToolCall {
    pub(in crate::gateway) id: String,
    pub(in crate::gateway) tool: String,
    pub(in crate::gateway) args: Arc<Map<String, Value>>,
    /// The same with each letter and number as the model wrote it.
    pub(in crate::gateway) exact_args: Option<Arc<JsonObject>>,
}

/// When the clients last heard something of a turn, and which tools it has open then. Hermes: `note_progress` in
/// `gateway/session_events.py`.
pub(super) struct ProgressOfTurn {
    generation: Generation,
    /// The newest one is the last.
    tools: Vec<(String, String)>,
    at: f64,
}

/// The programs that watch one request.
#[derive(Debug)]
pub(in crate::gateway) struct Observers {
    seats: Mutex<Vec<Seat>>,
    /// Somebody can answer the questions of the turn later too, also after a restart.
    is_always_answerable: bool,
    nobody_answers: Arc<AtomicBool>,
}

#[derive(Debug)]
struct Seat {
    steps: mpsc::UnboundedSender<Observed>,
    wants: Wants,
}

/// What a program does with the steps of the turn that it watches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::gateway) enum Wants {
    /// It shows nothing before the end, so the text of a turn that stops counts as unseen.
    TheEnd,
    Text,
    /// It also gets the questions about permissions, and has a way to answer them.
    Questions,
}

/// One program that watches a request, until this goes away.
#[derive(Debug)]
pub(in crate::gateway) struct Observer {
    pub(in crate::gateway) steps: mpsc::UnboundedReceiver<Observed>,
    of: Weak<Observers>,
}

impl Late {
    pub(super) const fn is_next(&self) -> bool {
        matches!(self, Self::Next(_))
    }

    /// The program gets the text back with the result.
    pub(super) fn returned(&self) -> Option<&str> {
        match self {
            Self::Dropped { text, is_of_turn } | Self::Postponed { text, is_of_turn } => {
                is_of_turn.then_some(text)
            }
            Self::Next(_) => None,
        }
    }
}

impl Later {
    /// Whether the request goes on with another turn.
    pub(super) const fn is_open(&self) -> bool {
        self.following > 0
    }
}

impl Observers {
    pub(in crate::gateway) fn new(is_always_answerable: bool) -> Arc<Self> {
        Arc::new(Self {
            seats: Mutex::default(),
            is_always_answerable,
            nobody_answers: Arc::new(AtomicBool::new(!is_always_answerable)),
        })
    }

    fn seats(&self) -> MutexGuard<'_, Vec<Seat>> {
        self.seats.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(in crate::gateway) fn add(self: &Arc<Self>, wants: Wants) -> Observer {
        let (sender, steps) = mpsc::unbounded_channel();
        let mut seats = self.seats();
        seats.push(Seat {
            steps: sender,
            wants,
        });
        self.count(&mut seats);
        Observer {
            steps,
            of: Arc::downgrade(self),
        }
    }

    fn count(&self, seats: &mut Vec<Seat>) {
        seats.retain(|seat| !seat.steps.is_closed());
        let can_answer = self.is_always_answerable || seats.iter().any(Seat::can_answer);
        self.nobody_answers.store(!can_answer, SeqCst);
    }

    /// True while nobody can answer a question of the turn. Hermes: `is_api_turn_without_approver`.
    pub(in crate::gateway) fn nobody_answers(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.nobody_answers)
    }

    /// Returns whether somebody can see the step now.
    pub(in crate::gateway) fn tell(&self, step: impl FnOnce() -> Observed) -> bool {
        let seats = self.seats();
        if seats.is_empty() {
            return false;
        }
        let step = step();
        let mut is_seen = false;
        for seat in &*seats {
            if seat.can_answer() || !matches!(step, Observed::Question { .. }) {
                // A program that left takes its seat away itself.
                let is_there = seat.steps.send(step.clone()).is_ok();
                is_seen |= is_there && seat.wants != Wants::TheEnd;
            }
        }
        is_seen
    }
}

impl Seat {
    fn can_answer(&self) -> bool {
        self.wants == Wants::Questions
    }
}

impl Drop for Observer {
    fn drop(&mut self) {
        self.steps.close();
        if let Some(of) = self.of.upgrade() {
            of.count(&mut of.seats());
        }
    }
}

impl Session {
    /// What the request of the running turn added, if it came from the API server.
    pub(super) fn api_turn(&self) -> Option<ApiTurn> {
        self.chat_app()?.api.clone()
    }

    /// Tells the programs that watch the turn of a step. Returns whether one of them can show it now.
    pub(in crate::gateway) fn observe(&self, step: impl FnOnce() -> Observed) -> bool {
        let chat = self.chat_app();
        let api = chat.as_ref().and_then(|chat| chat.api.as_ref());
        api.is_some_and(|api| api.observers.tell(step))
    }

    /// Whether programs get the steps of the turn, and not only its end.
    pub(in crate::gateway) fn is_observed(&self) -> bool {
        self.chat_app().is_some_and(|chat| chat.api.is_some())
    }

    /// The answer of another model than the fixed one does not count. Hermes: `_settle_api_runtime_lock`.
    pub(super) fn refuse_other_model(&self, end: &mut TurnEnd) {
        let runtime = self.api_turn().and_then(|api| api.runtime);
        if let Some(Err(problem)) = runtime
            && end.has_run()
            && end.had_model()
        {
            end.fail(problem, hide_failure);
        }
    }

    /// Takes what the person said to the ending turn of a program too late for it.
    pub(super) fn take_late(
        &self,
        state: &mut State,
        running: &mut Running,
        end: &TurnEnd,
    ) -> Option<Late> {
        if !self.is_observed() {
            return None;
        }
        let following = mem::take(&mut state.later.following);
        let rest = running.guide.rest();
        if matches!(
            running.stopped_by,
            Some(StopCause::Person | StopCause::Silence)
        ) {
            return None;
        }
        // After another problem, the agent of Hermes keeps the text for its next turn.
        if end.exit_reason.is_none() && end.outcome != Outcome::Interrupted {
            state.later.notes.extend(rest);
            return None;
        }
        let is_of_turn = rest.is_some();
        let text = rest.or_else(|| state.later.questions.pop_front())?;
        Some(if self.drain.is_cancelled() {
            Late::Dropped { text, is_of_turn }
        } else if following >= MOST_FOLLOWING {
            state.later.questions.push_front(text.clone());
            Late::Postponed { text, is_of_turn }
        } else {
            state.later.following = following + 1;
            Late::Next(text)
        })
    }

    /// Keeps what the person said while the turn ended. Returns when the first turn of the request began.
    pub(super) fn note_rest(
        &self,
        later: &mut Later,
        ended: &mut Ended,
        rest: Option<String>,
        began: Instant,
    ) -> Instant {
        if !self.is_observed() {
            ended.unheard = rest;
            return began;
        }
        later.notes.extend(rest);
        let first = *later.began.get_or_insert(began);
        if !later.is_open() {
            later.began = None;
        }
        first
    }

    pub(super) fn note_progress(state: &mut State) {
        let generation = state.generation;
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let at = now.unwrap_or_default().as_secs_f64();
        match &mut state.progress {
            Some(progress) if progress.generation == generation => progress.at = at,
            progress => {
                *progress = Some(ProgressOfTurn {
                    generation,
                    tools: Vec::new(),
                    at,
                });
            }
        }
    }

    /// A call began with this name, or it ended.
    pub(in crate::gateway) fn note_tool(&self, id: &str, name: Option<&str>) {
        let mut state = self.state();
        if state.running.is_none() || !self.is_observed() {
            return;
        }
        Self::note_progress(&mut state);
        let Some(progress) = &mut state.progress else {
            return;
        };
        match name {
            Some(name) => {
                let name = if name.is_empty() { "tool" } else { name };
                match progress.tools.iter_mut().find(|(open, _)| open == id) {
                    Some((_, open)) => name.clone_into(open),
                    None => progress.tools.push((id.to_owned(), name.to_owned())),
                }
            }
            None => progress.tools.retain(|(open, _)| open != id),
        }
    }

    /// The tool that the turn of a program runs now.
    pub(in crate::gateway) fn open_tool(&self) -> Option<String> {
        let state = self.state();
        let progress = state.progress.as_ref();
        let (_, tool) = progress
            .filter(|progress| progress.generation == state.generation)?
            .tools
            .last()?;
        Some(tool.clone())
    }

    /// What the turn with this number did last (`progress_for`). Empty: nobody heard anything of it.
    pub(in crate::gateway) fn progress_of(&self, generation: i64) -> Map<String, Value> {
        let state = self.state();
        let mut shown = Map::new();
        if let Some(progress) = &state.progress
            && i64::from(progress.generation) == generation
        {
            shown.insert("progress_at".to_owned(), progress.at.into());
            if let Some((_, tool)) = progress.tools.last() {
                shown.insert("tool".to_owned(), tool.as_str().into());
            }
        }
        shown
    }

    /// The questions that wait for an answer.
    pub(in crate::gateway) fn questions_for_programs(&self) -> Vec<Value> {
        let mut state = self.state();
        let place = state.place();
        self.open_questions(&mut state, place)
    }

    /// The part of the chat that has its messages now, and the number of its turn.
    pub(in crate::gateway) fn running_part(&self) -> Option<(SavedId, i64)> {
        let state = self.state();
        state.running.as_ref()?;
        Some((state.part.id.clone(), state.generation.into()))
    }
}
