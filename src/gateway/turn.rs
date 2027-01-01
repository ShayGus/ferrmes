//! One turn: the requests that make one answer, the text for the person, and the text for the chat.
//!
//! An answer can come in parts: a model reaches its limit, or the connection breaks. The turn then asks the
//! model to go on, as Hermes does.

use std::{
    borrow::Cow,
    collections::HashSet,
    mem,
    ops::ControlFlow,
    slice,
    sync::Arc,
    time::{Duration, Instant},
};

mod guide;
mod rules;
mod shown;

use chrono::{DateTime, Local, Utc};
use ferrmes_redact::python::is_space;
use ferrmes_storage::{Appended, says_disk_full};
use ferrmes_tools::{
    IncomingToolCall, LoggedRow, SUMMARY_REQUEST, TurnEnd as EndByRule, ValidationLine,
    calls::TRUNCATED_COPY, exit_reason_failure, limit_exit_reason,
};
use serde_json::{Value, json};

pub(super) use self::rules::{Places, TurnRules};
use self::shown::Delivered;
use super::{
    agent::Notes,
    config::{Route, names_unknown_provider},
    ids::random_hex,
    llm::{AnswerKind, Answered, Ending, ForServer, LlmError, Message, Reason, Role},
    reasoning::{Carriers, Items, Received, Thoughts},
    recovery::{self, Health, Notice, Recovery, Sent, Step},
    repetition,
    thoughts::{self, Filter, without_thoughts},
    tool_calls,
    usage::TokenUsage,
    wire::Outcome,
};

// The texts for the person and for the model are from Hermes (MIT, see test-kit/HERMES-LICENSE).

/// Ends the text of a failed turn.
const NOT_PROCESSED: &str =
    "Your request was not processed. Send it again if you still want me to carry it out.";
/// Stands in the chat for an answer without text.
const EMPTY_ANSWER: &str = "(empty)";
/// What the model gets for a part that was only white space. Some model servers refuse an empty message.
const EMPTY_PART: &str = "[interrupt: no assistant output for this turn]";
/// Asks for the next part after the limit of the model.
const GO_ON_AFTER_LIMIT: &str = "[System: Your previous response was truncated by the output length limit. \
    Continue exactly where you left off. Do not restart or repeat prior text. Finish the answer directly.]";
/// Asks for the next part after a broken connection.
const GO_ON_AFTER_BREAK: &str = "[System: The previous response was cut off by a network error mid-stream — a \
    transport interruption, NOT a change in your capabilities. Your tools are still fully available; call \
    them as normal and ignore any earlier claim that you lack tool access. Continue the task from where you \
    left off. Do not restart or repeat prior text.]";
/// The two sides of the names of the calls that a broken connection took away.
const LOST_CALLS: [&str; 2] = [
    "[System: Your previous tool call (",
    ") was too large and the stream timed out before it could be delivered. Do NOT retry the same tool call with the \
     same large content. Instead, break the content into multiple smaller tool calls (e.g. use multiple patch calls \
     or write smaller files). Each tool call's arguments must be under ~8K tokens to avoid stream timeouts. The cut \
     was a transport interruption, not a capability change — your tools remain fully available.]",
];
/// Tells the person that the text comes a second time.
const RECONNECTS: &str = "\n\n⚠ Connection dropped mid tool-call; reconnecting…\n\n";
/// Ends the text of a failed turn that ran tools, and stands for the end of a turn that was lost.
const PARTLY_DONE: &str = "This turn did not complete. Some actions may already have run; verify their effects \
    before resending.";
const NO_TEXT_BEFORE_LIMIT: &str = "⚠️ **No visible answer was produced.** The model hit its output-token \
    limit on every continuation attempt — its reasoning consumed the entire budget each time.\n\n\
    To fix this:\n→ Lower reasoning effort: `/reasoning low` or `/reasoning none`\n\
    → Or raise max_tokens for this model";
const ONLY_THOUGHTS: &str = "⚠️ **Thinking Budget Exhausted**\n\nThe model used all its output tokens on \
    reasoning and had none left for the actual response.\n\nTo fix this:\n\
    → Lower reasoning effort: `/reasoning low` or `/reasoning minimal`\n\
    → Or switch to a larger/non-reasoning model with `/model`";
/// Asks for an answer after one that had only thoughts.
const ANSWER_NOW: &str = "[System: Your previous response contained only internal reasoning and never produced \
    a visible answer or tool call. Do not keep thinking. Produce your final answer as plain text now (or make \
    the tool call you were planning).]";
/// Why Hermes finds no model for a chat of a program whose place a new chat got
/// (`gateway/session_api_turn.py`).
pub(super) const NO_MODEL_WITHOUT_PLACE: &str =
    "'LocalSessionAdapter' object has no attribute '_model_routes'";
/// What the person reads after an error of the program. Hermes: `gateway.errors.generic_failed_with_hint`.
const BROKE_OFF: &str = "⚠️ Something went wrong and I couldn't finish this reply.\nUse /retry to try again, or /new to \
    start a fresh conversation. Technical details are in the gateway log (`ferrmes logs`).";
/// What the person reads without a model. Hermes: `gateway.errors.no_credentials` in `locales/en.yaml`.
const NOT_CONNECTED: &str = "⚠️ I couldn't connect to the AI model service, so this message wasn't processed. Use \
    /login to sign in again, or /model to pick a different model. If it keeps failing, run `ferrmes doctor` on the host.";
/// Stands in the chat after a turn that the end of the gateway stopped.
pub(super) const GATEWAY_STOPS: &str = "Gateway shutting down: this turn was interrupted and will not be run again. \
    Send your message again once ferrmes is back.";
/// The same for a gateway that starts again.
pub(super) const GATEWAY_RESTARTS: &str = "Gateway restarting: this turn was interrupted and will not be run again. \
    Send your message again once ferrmes reconnects.";
/// Says that nobody can read the chat. The next message starts no new chat in its place.
const NO_HISTORY: &str = "⚠️ This session's history is temporarily unavailable, so this message was not processed. \
    Ask the operator to inspect state.db, then resend after it is healthy. Use /reset only if you intentionally \
    want to start a new conversation.";
/// Stands for a stopped answer that repeats itself.
const STOPPED_REPEATS: &str = "[the reply degenerated into a repetition loop and was interrupted]";

const TOO_LARGE_TO_GO_ON: &str = "The request no longer fits the model's context window, so the partial response \
    was not continued. Run /compress to shrink this session, or /new to continue in a fresh one.";
const STREAM_TOO_LARGE: &str = "⚠️ Stream ended on a context-overflow error after partial delivery — not continuing (the \
    request no longer fits the model's context window).";
/// Ends the text of a turn after which the chat starts new.
const NEW_CHAT: &str = "🔄 Session auto-reset — the conversation exceeded the maximum context size and could \
    not be compressed further. Your next message will start a fresh session.";

/// The line that says that the model works.
const FACES: [&str; 15] = [
    "(｡•́︿•̀｡)",
    "(◔_◔)",
    "(¬‿¬)",
    "( •_•)>⌐■-■",
    "(⌐■_■)",
    "(´･_･`)",
    "◉_◉",
    "(°ロ°)",
    "( ˘⌣˘)♡",
    "ヽ(>∀<☆)☆",
    "٩(๑❛ᴗ❛๑)۶",
    "(⊙_⊙)",
    "(¬_¬)",
    "( ͡° ͜ʖ ͡°)",
    "ಠ_ಠ",
];
const VERBS: [&str; 15] = [
    "pondering",
    "contemplating",
    "musing",
    "cogitating",
    "ruminating",
    "deliberating",
    "mulling",
    "reflecting",
    "processing",
    "reasoning",
    "analyzing",
    "computing",
    "synthesizing",
    "formulating",
    "brainstorming",
];

/// Words in an error about a stream that ended too soon.
const STREAM_WORDS: [&str; 7] = [
    "stream connection",
    "peer closed connection",
    "incomplete chunked read",
    "connection broken",
    "stream ended prematurely",
    "sse",
    "mid-stream",
];

const MAX_CONTINUATIONS: u32 = 3;
/// How many times the turn asks again for calls that were cut at the limit.
const MOST_CUT_CALLS: u32 = 4;
/// A model with less space than this in its context cannot go on.
const SPACE_TO_GO_ON: u64 = 512;
/// A model often repeats some text after a break. A shorter repeat can be a part of the answer.
const SHORTEST_OVERLAP: usize = 32;
/// The code of an answer that is not complete.
const CUT: &str = "truncated";
/// A limit that ends sooner than this is a short problem for the person.
const LONG_LIMIT: Duration = Duration::from_mins(2);

/// The kind of an answer that says only why there is none.
const FAILED_TURN: &str = "failed_turn";
/// The longest text of an error in the chat, in characters.
const LONGEST_ERROR: usize = 2000;

/// The finish reasons of messages whose text has another source than one complete answer.
const NOT_FROM_MODEL: [&str; 2] = ["error", "interrupted"];

/// How long a message stays in the chat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Life {
    Usual,
    /// A part of a cut answer, or the question for the next part. The last part makes them usual messages.
    PartOfCut,
    /// Only the later requests of this turn have the message.
    ThisTurn,
}

/// A message that a turn puts after its question.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Added {
    pub(super) message: Message,
    pub(super) finish_reason: Option<Cow<'static, str>>,
    /// Tells a client how to show the message.
    pub(super) display_kind: Option<&'static str>,
    pub(super) display_metadata: Option<Value>,
    /// What the model gets in place of the text.
    pub(super) for_model: Option<Cow<'static, str>>,
    pub(super) life: Life,
    /// The text before the last addition to the message.
    pub(super) before_addition: Option<Arc<str>>,
    /// The message in its form in the file. `None` until somebody tries to save it.
    pub(super) logged: Option<Box<LoggedRow>>,
}

impl Added {
    /// The message as the model gets it in later requests.
    pub(super) fn in_later_requests(&self) -> Message {
        let mut message = self.message.clone();
        if let Some(text) = &self.for_model {
            message.content = text.as_ref().into();
        }
        message.kind = AnswerKind::of(self.finish_reason.as_deref(), Items::None);
        message
    }

    /// Whether the message only says that there is no answer.
    pub(super) fn is_notice(&self) -> bool {
        self.display_kind == Some(FAILED_TURN)
    }

    fn with_thoughts(mut self, thoughts: Thoughts) -> Self {
        self.message.thoughts = Some(thoughts.into());
        self
    }

    /// What the tools put into the chat.
    pub(super) fn logged(message: Message, row: LoggedRow) -> Self {
        Self {
            message,
            logged: Some(Box::new(row)),
            ..Self::new(Role::Tool, "", None)
        }
    }

    /// Whether the model wrote the text, and the file does not have it yet.
    pub(super) fn is_text_of_model(&self) -> bool {
        let reason = self.finish_reason.as_deref();
        let is_from_model = reason.is_some_and(|reason| !NOT_FROM_MODEL.contains(&reason));
        is_from_model && self.logged.is_none()
    }

    /// The row of the message in the file.
    pub(super) fn saved(&self) -> Option<&Appended> {
        self.logged.as_ref()?.saved.as_ref()
    }

    fn new(role: Role, text: &str, finish_reason: Option<&'static str>) -> Self {
        Self {
            message: Message::new(role, text),
            finish_reason: finish_reason.map(Cow::Borrowed),
            display_kind: None,
            display_metadata: None,
            for_model: None,
            life: Life::Usual,
            before_addition: None,
            logged: None,
        }
    }

    /// The answer has all its parts, so each one is a usual message.
    fn is_part_no_more(&mut self) {
        if self.life == Life::PartOfCut {
            self.life = Life::Usual;
        }
    }

    /// Says why the turn has no answer.
    pub(super) fn no_answer(text: &str) -> Self {
        Self {
            display_kind: Some(FAILED_TURN),
            ..Self::new(Role::Assistant, text, None)
        }
    }

    /// Stands for the end of a turn that a person discarded, because the gateway ended in the middle of it.
    pub(super) fn lost() -> Self {
        Self::no_answer(PARTLY_DONE)
    }

    /// Stands for an answer that nobody should see again. The model gets a note in its place.
    fn hidden() -> Self {
        Self {
            display_kind: Some("hidden"),
            for_model: Some(EMPTY_PART.into()),
            ..Self::new(Role::Assistant, "", Some("interrupted"))
        }
    }
}

/// An answer that calls tools.
pub(super) struct Round {
    /// The text beside the calls, without thoughts.
    pub(super) text: String,
    pub(super) calls: Vec<IncomingToolCall>,
    /// The word of the server for the end of the answer.
    pub(super) reason: String,
    pub(super) thoughts: Thoughts,
}

/// What became one message in the chat before the turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Joins {
    Nothing,
    Older,
    /// The chat ended with a message of the person, so the model gets the question as a part of it.
    Question,
}

/// The turn that runs now.
pub(super) struct Turn {
    id: String,
    /// The chat with the question, before parts of it join for the request.
    asked: Vec<Message>,
    /// The fields for thoughts in the running request.
    carriers: Carriers,
    /// The number of messages before the question.
    history: usize,
    joins: Joins,
    /// Texts that ask for a next part and stand in the question, because no part came before them.
    after_question: String,
    /// The messages up to the last results of tools.
    rounds: Vec<Added>,
    /// The parts of the answer after `rounds`, and the texts that ask for a next part.
    added: Vec<Added>,
    /// The calls of the last answer, until the tools begin.
    round: Option<Round>,
    parts: Vec<Part>,
    /// How many times the answer was cut.
    cuts: u32,
    /// The limit for the next request, after a cut.
    limit: Option<u32>,
    last_limit: Option<u32>,
    /// How many times the calls of an answer were cut at the limit since the last results of tools.
    cut_calls: u32,
    /// The names of the calls that the model began in the running request. The clients do not get its text after them.
    begun_calls: Vec<String>,
    /// What the clients have.
    sent: Delivered,
    /// The text of the running request that a person saw, see [`Self::was_seen`].
    shown: String,
    /// The line of the running request still says that the model works.
    shows_face: bool,
    /// Takes the thoughts out of the text of the running request.
    filter: Filter,
    /// When the current answer part started; request errors preserve this clock.
    asked_at: Option<Instant>,
    recovery: Recovery,
    /// What the chat knows about its model server.
    health: Health,
    /// The part of the gateway that ends the turn, if it is no person.
    pub(super) issuer: Option<&'static str>,
    rules: TurnRules,
    places: Places,
    /// Ends the last message of the next request, because the answer before was none.
    hint: Option<&'static str>,
    /// The `display_kind` of a question that no person wrote.
    question_kind: Option<&'static str>,
    /// The thoughts took all the space for the last answer, so the next request asks for none.
    wants_no_thoughts: bool,
    /// A tool ran, and it may have changed something.
    may_have_acted: bool,
    /// The note about edits of files that failed.
    failed_edits: Option<String>,
    /// The number of requests, without those that only repeat a failed request.
    calls: u64,
    usage: TokenUsage,
    /// The tokens of the last answer, until the file has them.
    unsaved: Option<TokenUsage>,
}

/// A part of an answer that was cut.
struct Part {
    text: String,
    is_from_broken_stream: bool,
}

/// An answer that ended too soon.
struct Cut<'a> {
    text: String,
    thoughts: Received,
    /// The names of the calls that did not come completely.
    lost_calls: &'a [String],
    how: HowCut,
    usage: Option<TokenUsage>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HowCut {
    AtLimit,
    /// The server closed the stream without a reason for the end.
    BySilentEnd,
    /// The connection broke.
    ByBreak,
}

/// Why a turn ended.
#[derive(Debug)]
pub(super) enum Stop {
    /// The last part of the answer came.
    Answered {
        last: String,
        /// The word of the server for the end of the answer.
        reason: String,
        thoughts: Thoughts,
        /// The answer came among the thoughts, so the chat keeps no text for it.
        is_promoted: bool,
    },
    Incomplete(Incomplete),
    /// The model did not want to answer. The text is its reason.
    Refused(String),
    /// The model gave no text, also after more requests. These are the word of the server for the end of the last answer,
    /// and its thoughts.
    Empty(String, Thoughts),
    /// The whole answer has no text without its thoughts, but the person saw this text of it.
    Recovered(String),
    /// The turn needs no answer of the model. These are the word of the server for the end of the last answer, and its
    /// thoughts, if the new row is that answer.
    Ended(EndByRule, Option<(String, Thoughts)>),
    /// The turn used all its requests. The text sums it up.
    OutOfRequests(String),
    /// The chat became too large for the model during the answer. A request for the next part would be larger.
    TooLargeToGoOn,
    Failed(LlmError),
    /// The settings name no model server that this port can use.
    NoRoute(String),
    /// The same before the turn asked a model.
    NoModel(String),
    /// Nobody can read the chat, so the turn did not begin.
    NoHistory,
    /// Hermes breaks off with an error of the program before it asks the model.
    Broken,
    /// Too many chats have a turn now, so this one did not begin.
    Full {
        refusal: String,
        /// The client asks one question and ends, so it needs a failure to see that it got no answer.
        is_finite: bool,
    },
    Interrupted,
    /// A correction ended each request, so no answer came.
    TooManyCorrections,
    /// The calls went in a circle. The text says so, and the chat has it.
    Halted(String),
    /// The model gave no calls that can run.
    WrongCalls {
        response: String,
        reason: &'static str,
    },
    /// The file did not take the calls or their results.
    Unsaved {
        cause: &'static str,
        /// The tools of the round ran.
        after_tools: bool,
    },
}

/// Why the turn does not ask for the next part of an answer.
#[derive(Debug)]
pub(super) enum Incomplete {
    TooManyParts,
    ContextIsFull {
        prompt: u64,
        context: u64,
    },
    /// The thoughts took all the space for the answer.
    OnlyThoughts,
    RepeatsItself(Found),
}

/// When the gateway found that a model repeats itself.
#[derive(Clone, Copy, Debug)]
pub(super) enum Found {
    WhileItCame,
    AfterACut,
    InTheWholeAnswer,
}

/// Whether a turn failed because the chat is too long (`is_context_overflow_failure_result`). The last guess of Hermes, for
/// a failure without a reason, is not here: each failure of this port has one.
pub(super) fn is_about_length(reason: Option<&str>, error: Option<&str>) -> bool {
    const TOO_LONG: [&str; 3] = ["context_overflow", "payload_too_large", "long_context_tier"];
    const SAY_NOTHING: [&str; 2] = ["format_error", "unknown"];
    const PHRASES: [&str; 12] = [
        "context length",
        "context size",
        "context window",
        "maximum context",
        "token limit",
        "too many tokens",
        "reduce the length",
        "exceeds the limit",
        "request entity too large",
        "prompt is too long",
        "payload too large",
        "input is too long",
    ];
    match reason {
        Some(reason) if TOO_LONG.contains(&reason) => true,
        Some(reason) if !SAY_NOTHING.contains(&reason) => false,
        _ => {
            let error = error.unwrap_or_default().to_lowercase();
            PHRASES.iter().any(|phrase| error.contains(phrase))
        }
    }
}

/// The reason of a turn whose chat names a provider that nobody knows.
const UNKNOWN_PROVIDER: &str = "invalid_provider";

/// What the model gets of the chat with the next question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kept {
    All,
    /// The model did not want to answer. It does not get the question again.
    AllButTheQuestion,
    /// The chat is too large for the model server, so the next question starts a new one.
    Nothing,
}

/// The end of a turn as the clients see it.
#[expect(
    clippy::struct_excessive_bools,
    reason = "Hermes gives these as separate values, and more than one can be true"
)]
pub(super) struct TurnEnd {
    pub(super) outcome: Outcome,
    /// The text for the person.
    pub(super) response: String,
    /// The messages after the question, so that the model knows them in the next turn.
    pub(super) added: Vec<Added>,
    /// The text to put after the question.
    pub(super) after_question: String,
    pub(super) kept: Kept,
    pub(super) failure_reason: Option<&'static str>,
    pub(super) can_retry: bool,
    /// When the limit of the model server ends, in seconds from 1970.
    pub(super) resets_at: Option<f64>,
    /// Whether the person sees a part of an answer that is not complete.
    pub(super) is_partial: bool,
    pub(super) error: Option<String>,
    pub(super) exit_reason: Option<Cow<'static, str>>,
    pub(super) calls: u64,
    pub(super) usage: TokenUsage,
    ran: Ran,
    /// A tool may have changed something, and the file does not know it.
    pub(super) is_unsaved_after_tools: bool,
    /// Whether the turn ended in its usual way, and before its last request.
    pub(super) is_complete: bool,
}

/// What ran in a turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ran {
    /// The turn got no place among those of the other chats.
    NoPlace,
    /// The turn did not begin.
    Nothing,
    /// The settings gave no model, so the turn asked nobody.
    NoModel,
    /// An error of the program ended the turn before it asked the model.
    Broke,
    Model,
    Tools,
}

impl Turn {
    pub(super) fn new(history: Vec<Message>, question: Message, health: Health) -> Self {
        let mut older = repaired(history);
        older.retain(|message| !is_left_out(message));
        Self::after(older, question, health)
    }

    /// A turn after these messages, also the empty ones.
    pub(super) fn after(older: Vec<Message>, question: Message, health: Health) -> Self {
        let history = older.len();
        let mut asked = repaired(older);
        let is_open = |last: &Message| last.role == Role::User && !last.is_summary;
        let joins = if asked.last().is_some_and(is_open) {
            Joins::Question
        } else if asked.len() < history {
            Joins::Older
        } else {
            Joins::Nothing
        };
        merge_saved(&mut asked, question, true);
        Self {
            id: random_hex(),
            asked,
            carriers: Carriers::default(),
            history,
            joins,
            after_question: String::new(),
            rounds: Vec::new(),
            added: Vec::new(),
            round: None,
            parts: Vec::new(),
            cuts: 0,
            limit: None,
            last_limit: None,
            cut_calls: 0,
            begun_calls: Vec::new(),
            sent: Delivered::default(),
            shown: String::new(),
            shows_face: false,
            filter: Filter::new(),
            asked_at: None,
            issuer: None,
            recovery: Recovery::new(fastrand::f64),
            health,
            rules: TurnRules::default(),
            places: Places::default(),
            hint: None,
            question_kind: None,
            wants_no_thoughts: false,
            may_have_acted: false,
            failed_edits: None,
            calls: 0,
            usage: TokenUsage::default(),
            unsaved: None,
        }
    }

    /// Adds a text for the model to the question.
    pub(super) fn add_notes(&mut self, notes: &Notes) {
        if let Some(question) = self.asked.last_mut()
            && let Some(text) = notes.around(&question.content)
        {
            question.replace_text(text);
        }
    }

    /// The question has this `display_kind`, because no person wrote it.
    pub(super) fn set_question_kind(&mut self, kind: &'static str) {
        self.question_kind = Some(kind);
    }

    /// The number of messages before the question.
    pub(super) fn history(&self) -> usize {
        self.history
    }

    pub(super) fn joins(&self) -> Joins {
        self.joins
    }

    pub(super) fn id(&self) -> &str {
        &self.id
    }

    pub(super) fn takes_no_stream(&self) -> bool {
        self.health.takes_no_stream
    }

    /// The number of requests, without those that only repeat a failed request.
    pub(super) fn calls(&self) -> u64 {
        self.calls
    }

    /// Whether the next request asks for an answer without thoughts. Only this one request does.
    pub(super) fn wants_no_thoughts(&mut self) -> bool {
        mem::take(&mut self.wants_no_thoughts)
    }

    /// The tokens of the last answer, if the server gave them and the file does not have them.
    pub(super) fn take_unsaved_usage(&mut self) -> Option<TokenUsage> {
        self.unsaved.take()
    }

    /// The elapsed time for the current answer part.
    pub(super) fn waited(&self, now: Instant) -> Duration {
        self.asked_at
            .map_or(Duration::ZERO, |asked_at| now.duration_since(asked_at))
    }

    /// Starts a request. Returns the chat for the model and the longest answer.
    pub(super) fn ask(&mut self, now: Instant, carriers: Carriers) -> (Vec<Message>, Option<u32>) {
        self.carriers = carriers;
        if self.asked_at.is_none() {
            self.asked_at = Some(now);
            self.calls += 1;
            let any = |words: [&'static str; 15]| words[fastrand::usize(..words.len())];
            self.recovery
                .say_now(format!("{} {}...", any(FACES), any(VERBS)));
        }
        self.shown.clear();
        self.begun_calls.clear();
        self.shows_face = true;
        self.sent.start_request();
        self.last_limit = self.limit;
        tool_calls::order_results(&mut self.rounds, |added| &added.message);
        (self.messages(), self.limit)
    }

    /// The messages of the chat up to now, before anything joins or changes them for the request.
    pub(super) fn counted_messages(&self) -> Vec<Message> {
        let mut chat = self.asked.clone();
        if let Some(question) = chat.last_mut() {
            question.append(&self.after_question);
        }
        let messages = self.rounds.iter().chain(&self.added);
        chat.extend(messages.map(Added::in_later_requests));
        chat
    }

    /// The chat for the model.
    ///
    /// Hermes: `build_api_messages` in `agent/turn_context.py`, then `_sanitize_api_messages` and
    /// `drop_thinking_only_and_merge_users` in `agent/agent_runtime_helpers.py`.
    fn messages(&self) -> Vec<Message> {
        let has_no_text = |message: &Message| {
            matches!(message.role, Role::User | Role::Assistant)
                && message.of_tools.is_empty()
                && message.content.trim_matches(is_space).is_empty()
        };
        let mut all = self.counted_messages();
        all.retain(|message| message.role != Role::Unknown);
        if let Some((_, older)) = all.split_last_mut() {
            for message in older {
                if has_no_text(message) && !self.carriers.shape(message).has_payload() {
                    message.content = EMPTY_PART.into();
                    message.is_null = false;
                }
            }
        }
        let mut chat = Vec::new();
        for message in tool_calls::repair(all) {
            // Some servers refuse an answer that has only thoughts.
            if !(has_no_text(&message) && self.carriers.shape(&message).is_thought()) {
                merge_for_send(&mut chat, message);
            }
        }
        for message in &mut chat {
            let text = message.content.trim_matches(is_space);
            if text.len() < message.content.len() {
                message.content = text.into();
            }
        }
        if let Some(hint) = self.hint
            && let Some(last) = chat.last_mut()
            && last.role != Role::Assistant
        {
            last.append(&format!("\n\n{hint}"));
        }
        chat
    }

    /// Whether a request of the turn runs now.
    pub(super) fn is_asking(&self) -> bool {
        self.asked_at.is_some() && self.recovery.waits_for().is_none()
    }

    /// Makes each pause of the turn as long as `chance` says.
    #[cfg(test)]
    pub(super) fn with_chance(mut self, chance: fn() -> f64) -> Self {
        self.recovery = Recovery::new(chance);
        self
    }

    /// The texts for the person since the last call.
    pub(super) fn take_notices(&mut self) -> impl Iterator<Item = Notice> + use<> {
        self.recovery.take_notices()
    }

    /// Adds what came back for a request, and decides if the turn ends or sends a new request.
    pub(super) fn add_answer(
        &mut self,
        answered: Result<Answered, LlmError>,
        sent: &Sent<'_>,
        now: Instant,
    ) -> ControlFlow<Stop, Step> {
        // Without the call, the text that the person saw is worth nothing, so the turn asks again.
        if let Err(error) = &answered
            && self.has_shown_text()
            && !self.begun_calls.is_empty()
            && self.recovery.reconnects_in_call(error, sent.route)
        {
            self.recovery.add_text(RECONNECTS.to_owned());
            self.shown.clear();
        }
        match answered {
            Ok(answer) => self.add_good_answer(answer, sent.route, now),
            // The person already sees a part of the answer, so the question is not asked again.
            Err(error) if self.has_shown_text() => {
                let mut text = self.shown.trim().to_owned();
                let length = text.chars().count();
                tracing::warn!(
                    target: "agent.chat_completion_helpers",
                    parent: None,
                    "Streaming failed after partial delivery, not retrying: {error}"
                );
                if error.reason() == Reason::ContextOverflow {
                    tracing::warn!(
                        target: "agent.chat_completion_helpers",
                        "Partial stream ended on a context-overflow error after {length} chars; NOT seeding a \
                         continuation stub (transcript is already over budget): {error}"
                    );
                    self.tell_of_cut(HowCut::ByBreak, None, None, sent.route);
                    self.recovery.show_trail(None);
                    self.recovery.print(STREAM_TOO_LARGE.to_owned());
                    return ControlFlow::Break(Stop::TooLargeToGoOn);
                }
                tracing::warn!(
                    target: "agent.chat_completion_helpers",
                    "Partial stream delivered before error; returning length-truncated stub with {length} chars of \
                     recovered content so the loop can continue from where the stream died: {error}"
                );
                let names = mem::take(&mut self.begun_calls);
                if !names.is_empty() {
                    let warning = stalled(&names);
                    tracing::warn!(
                        target: "agent.chat_completion_helpers",
                        "Partial stream dropped tool call(s) {names:?} after {length} chars of text; surfaced warning \
                         to user: {error}"
                    );
                    text += &warning;
                    self.recovery.add_text(warning);
                }
                let cut = Cut {
                    text,
                    thoughts: Received::default(),
                    lost_calls: &names,
                    how: HowCut::ByBreak,
                    usage: None,
                };
                self.go_on(cut, sent.route)
            }
            Err(error) => {
                if error.name_of_drop().is_none() {
                    tracing::error!(
                        target: "agent.chat_completion_helpers",
                        parent: None,
                        "Streaming failed before delivery: {}",
                        error.log_message()
                    );
                }
                let next = self
                    .recovery
                    .after_error(error, sent, &mut self.health, now);
                self.keep_limit_for(next.as_ref().ok());
                self.go_on_or_fail(next, sent.route)
            }
        }
    }

    /// Adds what came back for the question for the whole answer.
    pub(super) fn add_whole_answer(
        &mut self,
        answered: Result<Answered, LlmError>,
        route: &Route,
        now: Instant,
    ) -> ControlFlow<Stop, Step> {
        match answered {
            Ok(answer) => self.add_good_answer(answer, route, now),
            Err(error) => {
                let next =
                    self.recovery
                        .after_error_of_whole_answer(error, route, &mut self.health);
                self.keep_limit_for(next.as_ref().ok());
                self.go_on_or_fail(next, route)
            }
        }
    }

    /// Only a request that repeats the one before has its limit. A new try has none, as in Hermes.
    fn keep_limit_for(&mut self, step: Option<&Step>) {
        let is_same = step == Some(&Step::AskForTheWholeAnswer) || self.recovery.is_reconnecting();
        self.limit = self.limit.filter(|_| is_same);
    }

    pub(super) fn after_pause(&mut self, route: &Route) -> ControlFlow<Stop, Step> {
        let next = self.recovery.after_pause(&mut self.health);
        self.go_on_or_fail(next, route)
    }

    /// See [`Recovery::network_is`].
    pub(super) fn network_is(
        &mut self,
        is_reachable: bool,
        address: &str,
        place: impl FnOnce() -> Duration,
        route: &Route,
        now: Instant,
    ) -> ControlFlow<Stop, Step> {
        let health = &mut self.health;
        let next = self
            .recovery
            .network_is(is_reachable, address, place, route, health, now);
        self.go_on_or_fail(next, route)
    }

    /// See [`Recovery::network_wait`].
    pub(super) fn network_wait(&self, route: &Route) -> Option<(Duration, Duration)> {
        self.recovery.network_wait(route, Instant::now())
    }

    fn go_on_or_fail(
        &mut self,
        next: Result<Step, LlmError>,
        route: &Route,
    ) -> ControlFlow<Stop, Step> {
        match next {
            Ok(step) => ControlFlow::Continue(step),
            Err(error) => {
                let tries = self.recovery.tries();
                let Route {
                    provider, model, ..
                } = route;
                match error.reason() {
                    Reason::PayloadTooLarge if self.is_over_limit(&error) => tracing::error!(
                        target: "agent.conversation_loop",
                        "413 payload too large: current user turn exceeds declared limit ({error})."
                    ),
                    Reason::PayloadTooLarge => tracing::error!(
                        target: "agent.conversation_loop",
                        "413 payload too large. Cannot compress further."
                    ),
                    Reason::ContextOverflow => tracing::error!(
                        target: "agent.conversation_loop",
                        "Context length exceeded. Cannot compress further."
                    ),
                    reason if reason.can_retry() => tracing::error!(
                        target: "agent.conversation_loop",
                        "API call failed after {tries} retries. {} | provider={provider} model={model}",
                        error.log_message()
                    ),
                    _ => tracing::error!(
                        target: "agent.conversation_loop",
                        "Non-retryable client error: {}",
                        error.log_message()
                    ),
                }
                self.recovery.show_trail(last_line(&error, route, tries));
                ControlFlow::Break(Stop::Failed(error))
            }
        }
    }

    fn add_good_answer(
        &mut self,
        answer: Answered,
        route: &Route,
        now: Instant,
    ) -> ControlFlow<Stop, Step> {
        self.health.is_good();
        self.limit = None;
        self.hint = None;
        match answer.ending {
            Ending::Refused => {
                tracing::warn!(
                    target: "agent.conversation_loop",
                    "Model declined to respond (finish_reason=content_filter). model={} provider={}",
                    route.model,
                    route.provider
                );
                ControlFlow::Break(Stop::Refused(answer.text))
            }
            Ending::RepeatedItself => {
                self.stop_incomplete(Incomplete::RepeatsItself(Found::WhileItCame))
            }
            Ending::CutAtLimit if !answer.calls.is_empty() => {
                let full = full_context(answer.usage, route);
                self.tell_of_cut(HowCut::AtLimit, answer.usage, full, route);
                self.ask_again_for_calls()
            }
            Ending::CutAtLimit | Ending::BrokenOff => {
                let how = if answer.ending == Ending::BrokenOff {
                    HowCut::BySilentEnd
                } else {
                    HowCut::AtLimit
                };
                if how == HowCut::BySilentEnd && answer.lost_calls.is_empty() {
                    tracing::warn!(
                        target: "agent.chat_completion_helpers",
                        parent: None,
                        "Clean EOF, no finish_reason: server ended the stream (no transport exception) after \
                         delivering text with no tool calls. The server or a proxy closed the stream cleanly."
                    );
                }
                let cut = Cut {
                    text: answer.text,
                    thoughts: answer.thoughts,
                    lost_calls: &answer.lost_calls,
                    how,
                    usage: answer.usage,
                };
                self.go_on(cut, route)
            }
            Ending::Finished => self.add_complete_answer(answer, route, now),
        }
    }

    fn log_answer(&self, answer: &Answered, route: &Route, now: Instant) {
        let Route {
            provider, model, ..
        } = route;
        let tokens = answer.usage.map_or_else(
            || "in=? out=? total=?".to_owned(),
            |usage| {
                let (prompt, answer, all) =
                    (usage.prompt_tokens, usage.completion_tokens, usage.total());
                format!("in={prompt} out={answer} total={all}")
            },
        );
        tracing::info!(
            target: "agent.conversation_loop",
            "API call #{}: model={model} provider={provider} {tokens} latency={:.1}s",
            self.calls,
            self.waited(now).as_secs_f64()
        );
    }

    /// The calls of the answer are not complete, so none of them runs. The model gets more space for them. The same
    /// request goes out again, so it counts as no new one.
    fn ask_again_for_calls(&mut self) -> ControlFlow<Stop, Step> {
        if self.cut_calls >= MOST_CUT_CALLS {
            let last = "⚠️  Truncated tool call response detected again — refusing to execute incomplete tool arguments.";
            self.recovery.show_trail(None);
            self.recovery.print(last.to_owned());
            return ControlFlow::Break(Stop::WrongCalls {
                response: TRUNCATED_COPY.to_owned(),
                reason: CUT,
            });
        }
        self.cut_calls += 1;
        let number = self.cut_calls;
        self.recovery.print_later(format!(
            "⚠️  Truncated tool call detected — retrying API call ({number}/{MOST_CUT_CALLS})..."
        ));
        self.limit = Some(boosted_output_cap(self.last_limit, number));
        ControlFlow::Continue(Step::Ask)
    }

    /// The calls that the tools have to run now.
    pub(super) fn take_round(&mut self) -> Option<Round> {
        self.round.take()
    }

    /// The parts of the answer that the file does not have yet, and the text to put after the question.
    pub(super) fn unsaved(&mut self) -> (&mut Vec<Added>, &str) {
        (&mut self.added, &self.after_question)
    }

    /// The ids of all calls in the chat.
    pub(super) fn call_ids(&self) -> HashSet<String> {
        let messages = self.asked.iter();
        let messages = messages.chain(self.rounds.iter().map(|added| &added.message));
        let calls = messages.filter_map(|message| message.of_tools.get("tool_calls")?.as_array());
        let ids = calls.flatten().filter_map(|call| call["id"].as_str());
        ids.map(str::to_owned).collect()
    }

    /// Whether the last message of the chat is a result of a tool.
    pub(super) fn ends_with_result(&self) -> bool {
        self.added.is_empty() && self.last_is_result()
    }

    fn last_is_result(&self) -> bool {
        let last = self.rounds.last();
        last.is_some_and(|last| last.message.role == Role::Tool)
    }

    /// The tools put these messages into the chat, after the parts of the answer.
    pub(super) fn add_round(&mut self, messages: Vec<Added>) {
        if !messages.is_empty() {
            self.rounds.append(&mut self.added);
            self.rounds.extend(messages);
        }
    }

    /// Tells the person about calls that cannot run.
    pub(super) fn say(&mut self, lines: Vec<ValidationLine>) {
        for line in lines {
            match line {
                ValidationLine::Now(text) => self.recovery.print(text),
                ValidationLine::IfTheTurnFails(text) => self.recovery.print_later(text),
                ValidationLine::ShowWaiting => self.recovery.show_trail(None),
            }
        }
    }

    /// The turn goes on after a round of tools.
    pub(super) fn end_round(&mut self) {
        self.cut_calls = 0;
        self.set_needs_break();
    }

    /// A tool of the turn ran, and it may have changed something.
    pub(super) fn may_have_acted(&mut self) {
        self.may_have_acted = true;
    }

    /// The next request does not only repeat a failed one.
    fn start_call(&mut self) {
        self.recovery.start_part();
        self.asked_at = None;
    }

    /// The answer so far, without the thoughts.
    fn text(&self) -> String {
        without_thoughts(&join(&self.parts)).trim().to_owned()
    }

    /// The texts for the person and the log are from Hermes (MIT, see test-kit/HERMES-LICENSE).
    fn tell_of_cut(
        &mut self,
        how: HowCut,
        usage: Option<TokenUsage>,
        full: Option<(u64, u64)>,
        route: &Route,
    ) {
        let what = match (how, full) {
            (HowCut::BySilentEnd, _) => {
                "— server ended the stream without ever sending finish_reason (no transport error — the server or a \
                 proxy closed the stream cleanly)"
                    .to_owned()
            }
            (HowCut::ByBreak, _) => "— stream ended before completion".to_owned(),
            (HowCut::AtLimit, Some((prompt, context))) => format!(
                "(finish_reason='length') - the prompt filled the context window ({}/{} tokens)",
                with_commas(prompt),
                with_commas(context)
            ),
            (HowCut::AtLimit, None) => {
                "(finish_reason='length') - model hit max output tokens".to_owned()
            }
        };
        self.recovery
            .print(format!("⚠️  Response truncated {what}"));
        tracing::info!(
            target: "agent.conversation_loop",
            "API call #{} truncated: finish_reason=length out={} cap={} model={}",
            self.calls,
            usage.map_or(0, |usage| usage.completion_tokens),
            self.last_limit
                .map_or_else(|| "None".to_owned(), |limit| limit.to_string()),
            route.model
        );
    }

    /// The turn does not ask for the rest of the answer.
    fn stop_incomplete(&mut self, why: Incomplete) -> ControlFlow<Stop, Step> {
        let line = match &why {
            Incomplete::TooManyParts => {
                let result = if self.text().is_empty() {
                    "no visible text was produced."
                } else {
                    "keeping the partial response received so far."
                };
                format!(
                    "⚠️  Response still truncated after {} continuation attempts — {result}",
                    MAX_CONTINUATIONS + 1
                )
            }
            Incomplete::ContextIsFull { .. } => {
                "⚠️  Not continuing — each attempt would only grow the prompt.".to_owned()
            }
            Incomplete::OnlyThoughts => {
                "💭 Reasoning exhausted the output token budget — no visible response was \
                                         produced."
                    .to_owned()
            }
            Incomplete::RepeatsItself(found) => {
                let stopping = match found {
                    Found::WhileItCame => "the stream mid-loop",
                    Found::AfterACut => "instead of continuing a degenerate response",
                    Found::InTheWholeAnswer => "before delivery",
                };
                format!("🔁 Response dominated by repeated text — stopping {stopping}.")
            }
        };
        self.recovery.print(line);
        ControlFlow::Break(Stop::Incomplete(why))
    }

    /// Keeps a part of an answer that was cut, and asks for the next part if that makes sense.
    fn go_on(&mut self, cut: Cut<'_>, route: &Route) -> ControlFlow<Stop, Step> {
        let Cut {
            text,
            thoughts,
            lost_calls,
            how,
            usage,
        } = cut;
        let is_from_broken_stream = how != HowCut::AtLimit;
        let full = full_context(usage, route);
        self.tell_of_cut(how, usage, full, route);
        let visible = without_thoughts(&text);
        let visible = visible.trim();
        if visible.is_empty() && thoughts::has_open_mark(&text) {
            return self.stop_incomplete(Incomplete::OnlyThoughts);
        }
        if repetition::fills(visible) {
            return self.stop_incomplete(Incomplete::RepeatsItself(Found::AfterACut));
        }
        let is_empty = text.is_empty();
        if !is_empty {
            let part = Added::new(Role::Assistant, visible, Some("length"));
            self.added.push(Added {
                life: Life::PartOfCut,
                ..part.with_thoughts(thoughts.into_thoughts(&text, false))
            });
            self.parts.push(Part {
                text,
                is_from_broken_stream,
            });
        }
        if let Some((prompt, context)) = full {
            return self.stop_incomplete(Incomplete::ContextIsFull { prompt, context });
        }
        if self.cuts >= MAX_CONTINUATIONS {
            return self.stop_incomplete(Incomplete::TooManyParts);
        }
        self.cuts += 1;
        self.wants_no_thoughts = is_empty && !is_from_broken_stream;
        self.limit = Some(boosted_output_cap(self.last_limit, self.cuts));
        self.start_call();
        let more = if !lost_calls.is_empty() {
            let names = lost_calls[..lost_calls.len().min(3)].join(", ");
            Cow::Owned(LOST_CALLS.join(&names))
        } else if is_from_broken_stream {
            GO_ON_AFTER_BREAK.into()
        } else {
            GO_ON_AFTER_LIMIT.into()
        };
        // Some model servers refuse a chat with two messages of the person in a row.
        let follows_result = self.ends_with_result();
        match self.added.last_mut() {
            None if !follows_result => self.after_question.extend(["\n\n", &*more]),
            Some(last) if last.message.role == Role::User => {
                last.before_addition = Some(Arc::clone(&last.message.content));
                last.message.append(&format!("\n\n{more}"));
            }
            _ => self.added.push(Added {
                life: Life::PartOfCut,
                ..Added::new(Role::User, &more, None)
            }),
        }
        ControlFlow::Continue(Step::Ask)
    }

    /// Returns the end for the clients, and what the chat now knows about its model server.
    pub(super) fn end(
        &mut self,
        stop: Stop,
        route: Option<&Route>,
        now: Instant,
    ) -> (TurnEnd, Health) {
        let text = self.text();
        let is_question_too_large =
            matches!(&stop, Stop::Failed(problem) if self.is_question_too_large(problem));
        let (mut rounds, mut messages) = (mem::take(&mut self.rounds), mem::take(&mut self.added));
        for list in [&mut rounds, &mut messages] {
            list.retain(|added| added.life != Life::ThisTurn);
        }
        let is_result = |added: &Added| added.message.role == Role::Tool;
        let has_result = messages.is_empty() && rounds.last().is_some_and(is_result);
        let reason = match &stop {
            Stop::Incomplete(_) => "length",
            _ => "error",
        };
        let end = TurnEnd::failed(
            &text,
            reason,
            mem::take(&mut self.after_question),
            (self.calls, self.usage),
            if rounds.iter().any(is_result) {
                Ran::Tools
            } else {
                Ran::Model
            },
        );
        let mut end = match stop {
            Stop::Incomplete(why) => end.incomplete(&why, &text, messages),
            Stop::Refused(reason) => end.refused(&reason, route),
            Stop::TooLargeToGoOn => TurnEnd {
                response: TOO_LARGE_TO_GO_ON.to_owned(),
                added: closed(messages, has_result, TOO_LARGE_TO_GO_ON),
                failure_reason: Some(Reason::ContextOverflow.name()),
                error: Some(TOO_LARGE_TO_GO_ON.to_owned()),
                ..end
            },
            Stop::Failed(problem) => {
                let explanation = explain(&problem, route, self.recovery.tries());
                if problem.reason().is_size() {
                    end.too_large(explanation, is_question_too_large)
                } else {
                    end.because_of(&problem, &explanation, &text)
                }
            }
            Stop::NoRoute(problem) => end.without_route(problem),
            Stop::NoModel(problem) => TurnEnd {
                added: Vec::new(),
                ran: Ran::NoModel,
                ..end.without_route(problem)
            },
            // The text comes as the error, and there is no answer.
            Stop::Broken => TurnEnd {
                error: Some(format!("{BROKE_OFF}\n\n{PARTLY_DONE}")),
                added: vec![Added::no_answer(PARTLY_DONE)],
                ran: Ran::Broke,
                ..end
            },
            Stop::NoHistory => TurnEnd {
                response: NO_HISTORY.to_owned(),
                ran: Ran::Nothing,
                ..end
            },
            Stop::Full { refusal, is_finite } => TurnEnd {
                response: refusal,
                outcome: if is_finite {
                    Outcome::Failed
                } else {
                    Outcome::Completed
                },
                ran: Ran::NoPlace,
                ..end
            },
            Stop::Interrupted => self.interrupted(messages, has_result, end, now),
            Stop::WrongCalls { response, reason } => {
                let is_open = !has_result && !rounds.is_empty();
                end.because_of_calls(response, reason, has_result, is_open.then_some(messages))
            }
            Stop::Unsaved { cause, after_tools } => {
                self.unsaved_end(end, cause, after_tools, route)
            }
            stop => self.completed(stop, text, messages, end, route),
        };
        if end.kept != Kept::AllButTheQuestion {
            end.added.splice(0..0, rounds);
        }
        end.note_error(route);
        // A new chat learns again what its model server can do.
        let health = match end.kept {
            Kept::Nothing => Health::default(),
            Kept::All | Kept::AllButTheQuestion => mem::take(&mut self.health),
        };
        (end, health)
    }

    /// The end of a turn with an answer, or with a text in its place.
    fn completed(
        &self,
        stop: Stop,
        text: String,
        mut messages: Vec<Added>,
        mut end: TurnEnd,
        route: Option<&Route>,
    ) -> TurnEnd {
        let is_answered = !matches!(stop, Stop::TooManyCorrections);
        let (calls, limit) = self.use_of_limit();
        let row = |text: &str| Some(Added::new(Role::Assistant, text, None));
        let (response, last, reason) = match stop {
            Stop::Answered {
                last,
                reason,
                thoughts,
                is_promoted,
            } => {
                messages.iter_mut().for_each(Added::is_part_no_more);
                let exit_reason = format!("text_response(finish_reason={reason})");
                let last = Added {
                    finish_reason: Some(reason.into()),
                    for_model: is_promoted.then(|| text.clone().into()),
                    ..Added::new(Role::Assistant, &last, None).with_thoughts(thoughts)
                };
                (text, Some(last), exit_reason.into())
            }
            Stop::Empty(reason, thoughts) => {
                let last = Added {
                    finish_reason: Some(reason.into()),
                    ..Added::new(Role::Assistant, EMPTY_ANSWER, None).with_thoughts(thoughts)
                };
                (
                    EMPTY_ANSWER.to_owned(),
                    Some(last),
                    "empty_response_exhausted".into(),
                )
            }
            Stop::Recovered(text) => {
                let last = row(&text);
                (text, last, "partial_stream_recovery".into())
            }
            Stop::Ended(by_rule, answer) => {
                let (reason, thoughts) = answer.unzip();
                let last = Added {
                    finish_reason: reason.map(Cow::Owned),
                    ..Added::new(Role::Assistant, &by_rule.row, None)
                        .with_thoughts(thoughts.unwrap_or_default())
                };
                (by_rule.answer, Some(last), by_rule.exit_reason.into())
            }
            Stop::OutOfRequests(summary) => {
                messages.push(Added::new(Role::User, SUMMARY_REQUEST, None));
                let last = row(&summary);
                (summary, last, limit_exit_reason(calls, limit).into())
            }
            Stop::Halted(response) => (response, None, Cow::Borrowed("guardrail_halt")),
            Stop::TooManyCorrections => {
                // The chat gets the note of a failed turn, so the next question does not follow this one.
                messages.append(&mut end.added);
                let reason = "redirect_restart_limit_exceeded";
                (String::new(), None, Cow::Borrowed(reason))
            }
            // `Self::end` handles all others itself.
            _ => (String::new(), None, Cow::default()),
        };
        messages.extend(last);
        let failure = exit_reason_failure(&reason);
        let mut end = TurnEnd {
            outcome: Outcome::Completed,
            response,
            added: messages,
            failure_reason: failure.map(|failure| failure.code),
            can_retry: failure.is_some_and(|failure| failure.is_retryable),
            is_complete: is_answered && (calls < limit || reason.starts_with("text_response(")),
            exit_reason: Some(reason),
            ..end
        };
        self.explain(&mut end, route, "");
        end
    }

    fn interrupted(
        &mut self,
        messages: Vec<Added>,
        has_result: bool,
        end: TurnEnd,
        now: Instant,
    ) -> TurnEnd {
        self.health.was_stopped();
        // The text stands after the results. Without one, only the model reads that there is no answer.
        let without_answer = |response: &str| {
            let note = json!({"interrupted": true});
            match response {
                _ if !has_result => Added::no_answer(end.notice()),
                "" => Added {
                    display_metadata: Some(note),
                    ..Added::hidden()
                },
                response => Added {
                    display_metadata: Some(note),
                    ..Added::new(Role::Assistant, response, Some("interrupted"))
                },
            }
        };
        let was_in_tools = has_result && self.asked_at.is_none();
        let shown = without_thoughts(&self.shown);
        let shown = shown.trim();
        let waits_for = self.recovery.waits_for();
        let (response, last) = if let Some(waits_for) = waits_for {
            let response = format!("Operation interrupted: {waits_for}.");
            let last = without_answer(&response);
            (response, last)
        } else if was_in_tools {
            (String::new(), without_answer(""))
        } else if shown.is_empty() {
            let response = interrupted_after(self.waited(now));
            let last = without_answer(&response);
            (response, last)
        } else if repetition::only_repeats(shown) {
            (STOPPED_REPEATS.to_owned(), Added::hidden())
        } else {
            let part = Added {
                display_metadata: Some(json!({"interrupted": true})),
                ..Added::new(Role::Assistant, shown, Some("interrupted"))
            };
            (shown.to_owned(), part)
        };
        TurnEnd {
            outcome: Outcome::Interrupted,
            response,
            added: with(messages, last),
            exit_reason: match waits_for {
                Some(_) => None,
                None => Some(match (was_in_tools, self.issuer) {
                    (true, None) => "interrupted_by_user".into(),
                    (true, Some(issuer)) => format!("interrupted_by_system({issuer})").into(),
                    (false, None) => "interrupted_during_api_call".into(),
                    (false, Some(issuer)) => {
                        format!("interrupted_during_api_call({issuer})").into()
                    }
                }),
            },
            ..end
        }
    }

    /// Whether the last question alone is too large for the model server, and not the chat.
    fn is_question_too_large(&self, problem: &LlmError) -> bool {
        if problem.reason() != Reason::PayloadTooLarge {
            return false;
        }
        let (question, chat) = self.sizes();
        2 * question >= chat || self.is_over_limit(problem)
    }

    /// Whether the last question alone is larger than the server says that a request can be.
    fn is_over_limit(&self, problem: &LlmError) -> bool {
        let largest = problem.largest_request();
        largest.is_some_and(|largest| self.sizes().0 >= largest)
    }

    /// The bytes of the last question and of the whole chat.
    fn sizes(&self) -> (usize, usize) {
        let size = |messages: &[Message]| {
            let messages = messages.iter();
            let messages: Vec<_> = messages
                .map(|message| ForServer(message, self.carriers))
                .collect();
            serde_json::to_vec(&messages).map_or(0, |json| json.len())
        };
        let chat = self.messages();
        let question = chat.iter().rfind(|message| message.role == Role::User);
        let question = question.map_or(0, |question| size(slice::from_ref(question)));
        (question, size(&chat))
    }
}

/// A saved chat in which the sides take turns and each call has its result.
///
/// Hermes: the passes of `repair_message_sequence` in `session_rules/turns.py` after `project_partial_batches`. A pass can
/// put two messages of one side after each other. For answers, only the next repair joins them.
fn repaired(messages: Vec<Message>) -> Vec<Message> {
    let mut chat = tool_calls::keep_pairs(joined(messages, Role::Assistant));
    tool_calls::order_results(&mut chat, |message| message);
    joined(chat, Role::User)
}

/// The messages of a chat after [`merge_saved`] for one side.
fn joined(messages: Vec<Message>, side: Role) -> Vec<Message> {
    let mut chat = Vec::with_capacity(messages.len());
    for message in messages {
        if message.role == side {
            merge_saved(&mut chat, message, false);
        } else {
            chat.push(message);
        }
    }
    chat
}

/// The model does not get an older message without a text again, also not the thoughts beside it. An answer that came
/// among the thoughts has its text only in `content`.
///
/// Hermes: `_build_gateway_agent_history` in `gateway/run.py`.
fn is_left_out(message: &Message) -> bool {
    message.stored.trim_matches(is_space).is_empty()
        && (message.role == Role::User
            || message.role == Role::Assistant
                && message.of_tools.is_empty()
                && message.content.is_empty())
}

/// Passes 0 and 3 of Hermes (`_merge_consecutive_assistants` and `_merge_consecutive_users` in
/// `session_rules/turns.py`): joins consecutive messages of one side by their stored texts (or the live question's
/// outgoing text when `is_live` is true) and drops `api_content`. Keeps a summary separate (matching Hermes
/// `scaffolding_replay_fields`) so pass 2 can join its outgoing text at send time.
fn merge_saved(chat: &mut Vec<Message>, message: Message, is_live: bool) {
    let last = chat.last_mut().filter(|last| last.role == message.role);
    match last {
        Some(last) if last.role == Role::Assistant => match (last.kind, message.kind) {
            (AnswerKind::Interim, _) | (_, AnswerKind::Interim) => chat.push(message),
            (AnswerKind::Candidate, _) => *last = message,
            _ => merge_answer(last, message),
        },
        Some(last) if last.role == Role::User && !last.is_summary => {
            let next = if is_live {
                &message.content
            } else {
                &message.stored
            };
            let merged = join_texts(&last.stored, next, "\n\n");
            last.stored = Arc::clone(&merged);
            last.content = merged;
        }
        _ => chat.push(message),
    }
}

/// `_merge_assistant_into` of Hermes. The last answer gets the calls of both.
fn merge_answer(last: &mut Message, message: Message) {
    let strip = |text: &str| text.trim_matches(is_space).to_owned();
    let merged = join_texts(&strip(&last.stored), &strip(&message.stored), "\n");
    if merged != last.stored {
        last.content = Arc::clone(&merged);
        last.stored = merged;
    }
    last.is_null = last.stored.is_empty() && (last.is_null || message.is_null);
    if let Some(content) = message.thoughts.and_then(|later| later.content.clone())
        && let earlier = Arc::make_mut(last.thoughts.get_or_insert_default())
        && earlier.content.as_ref().is_none_or(String::is_empty)
    {
        earlier.content = Some(content);
    }
    for (name, value) in message.of_tools {
        match (last.of_tools.get_mut(&name), value) {
            (Some(Value::Array(calls)), Value::Array(more)) => calls.extend(more),
            (_, value) => {
                last.of_tools.insert(name, value);
            }
        }
    }
}

/// Joins what the person wrote in two messages after each other, right before sending. Two answers stay apart.
///
/// Hermes: `drop_thinking_only_and_merge_users` in `agent/agent_runtime_helpers.py`.
fn merge_for_send(chat: &mut Vec<Message>, message: Message) {
    let last = chat.last_mut().filter(|last| last.role == Role::User);
    match last {
        Some(last) if message.role == Role::User => {
            last.content = join_texts(&last.content, &message.content, "\n\n");
        }
        _ => chat.push(message),
    }
}

fn join_texts(prev: &str, next: &str, between: &str) -> Arc<str> {
    if !prev.is_empty() && !next.is_empty() {
        format!("{prev}{between}{next}").into()
    } else if !prev.is_empty() {
        prev.into()
    } else {
        next.into()
    }
}

fn with(mut messages: Vec<Added>, last: Added) -> Vec<Added> {
    messages.push(last);
    messages
}

/// Hermes `boosted_output_cap` in `agent/turn_truncation.py`.
fn boosted_output_cap(last_limit: Option<u32>, cut: u32) -> u32 {
    let base = last_limit.unwrap_or(4096);
    (base * 2_u32.pow(cut)).min((base * 2).max(32768))
}

impl Incomplete {
    /// The text for the person, after the parts of the answer that came, and the text of the error.
    fn explain(&self, answer: &str) -> (String, String) {
        match self {
            Self::TooManyParts => (
                match answer {
                    "" => NO_TEXT_BEFORE_LIMIT.to_owned(),
                    answer => answer.to_owned(),
                },
                "Response remained truncated after 4 continuation attempts".to_owned(),
            ),
            &Self::ContextIsFull { prompt, context } => (
                with_note(answer, &context_is_full(prompt, context)),
                format!("Prompt used {prompt} of {context} context tokens; no room to answer"),
            ),
            Self::OnlyThoughts => (
                ONLY_THOUGHTS.to_owned(),
                "Model used all output tokens on reasoning with none left for the response. Try lowering \
                 reasoning effort or increasing max_tokens."
                    .to_owned(),
            ),
            Self::RepeatsItself(found) => {
                let (result, refusal) = match found {
                    Found::WhileItCame => (
                        "the stream was stopped instead of running on. The partial response was discarded",
                        " and the stream was cut mid-loop; discarding the",
                    ),
                    Found::AfterACut => (
                        "continuing would only produce more repeated text. The partial response was discarded",
                        " and was truncated mid-loop; refusing to continue a",
                    ),
                    Found::InTheWholeAnswer => (
                        "the repeated output was discarded",
                        "; refusing to return a",
                    ),
                };
                let response = format!(
                    "⚠️ **Response Stopped — Repetition Detected**\n\nThe model fell into a repetition loop \
                     while writing this response, so {result}.\n\n\
                     → Switch to a different model with `/model`\n\
                     → Or resend your message (your conversation history is preserved)"
                );
                let error =
                    format!("Model output entered a repetition loop{refusal} degenerate response.");
                (response, error)
            }
        }
    }
}

fn notice_after(ran: Ran) -> &'static str {
    if ran == Ran::Tools {
        PARTLY_DONE
    } else {
        NOT_PROCESSED
    }
}

/// Ends a chat whose last message is a result. Some models invent an answer if the next question follows a result.
fn closed(messages: Vec<Added>, has_result: bool, text: &str) -> Vec<Added> {
    if has_result {
        vec![Added::new(Role::Assistant, text, None)]
    } else {
        messages
    }
}

/// Says that calls with these names did not run, because the connection broke.
fn stalled(names: &[String]) -> String {
    let more = match names.len() {
        0..=3 => String::new(),
        all => format!(", +{} more", all - 3),
    };
    let names = names[..names.len().min(3)].join(", ");
    format!(
        "\n\n⚠ Stream stalled mid tool-call ({names}{more}); the action was not executed. Ask me to retry if you want \
         to continue."
    )
}

/// `session_persistence_failed:<cause>` for each cause of `classify_persistence_error`.
fn unsaved_because(cause: &str) -> &'static str {
    match cause {
        "corrupt" => "session_persistence_failed:corrupt",
        "replaced" => "session_persistence_failed:replaced",
        "deleted_wal" => "session_persistence_failed:deleted_wal",
        "session_row_missing" => "session_persistence_failed:session_row_missing",
        "compression_closed" => "session_persistence_failed:compression_closed",
        "disk" => "session_persistence_failed:disk",
        "locked" => "session_persistence_failed:locked",
        "fts_index" => "session_persistence_failed:fts_index",
        "compression" => "session_persistence_failed:compression",
        "turn_lease" => "session_persistence_failed:turn_lease",
        _ => "session_persistence_failed:unknown",
    }
}

/// The tokens of the request and the space of the model, if the request took nearly all of it.
fn full_context(usage: Option<TokenUsage>, route: &Route) -> Option<(u64, u64)> {
    let (prompt, context) = (usage?.prompt_tokens, route.window.tokens);
    (prompt > 0 && context.saturating_sub(prompt) < SPACE_TO_GO_ON).then_some((prompt, context))
}

impl TurnEnd {
    /// The end of a turn that did not work. The caller adds the reason.
    fn failed(
        answer: &str,
        finish_reason: &'static str,
        after_question: String,
        (calls, usage): (u64, TokenUsage),
        ran: Ran,
    ) -> Self {
        // The chat has the parts of the answer as one message, without the texts between them.
        let one_message = match answer {
            "" => Added::no_answer(notice_after(ran)),
            answer => Added::new(Role::Assistant, answer, Some(finish_reason)),
        };
        Self {
            outcome: Outcome::Failed,
            response: String::new(),
            added: vec![one_message],
            after_question,
            kept: Kept::All,
            failure_reason: None,
            can_retry: false,
            resets_at: None,
            is_partial: false,
            error: None,
            exit_reason: None,
            calls,
            usage,
            ran,
            is_unsaved_after_tools: false,
            is_complete: false,
        }
    }

    /// The last thoughts of the model since the last message of the person.
    ///
    /// Hermes: `_last_turn_reasoning` in `agent/turn_finalizer.py`.
    pub(super) fn last_thoughts(&self) -> Option<&str> {
        let answers = self.added.iter().rev();
        let mut answers = answers.take_while(|added| added.message.role != Role::User);
        let last = answers.find_map(|added| {
            let text = added.message.thoughts.as_ref()?.text.as_deref();
            text.filter(|text| !text.is_empty())
        });
        // Only the result of a whole turn of Hermes has them.
        let last = last.filter(|_| self.exit_reason.is_some());
        let last = last.map(|text| text.trim_matches(is_space));
        last.filter(|text| !text.is_empty())
    }

    fn without_route(self, problem: String) -> Self {
        // A chat can name a provider that the settings have no more. Only another choice helps.
        if names_unknown_provider(&problem) {
            return Self {
                response: format!("⚠️ {problem}"),
                failure_reason: Some(UNKNOWN_PROVIDER),
                can_retry: false,
                error: Some(problem),
                ..self
            };
        }
        if problem == NO_MODEL_WITHOUT_PLACE {
            return Self {
                response: NOT_CONNECTED.to_owned(),
                failure_reason: Some("auth_permanent"),
                can_retry: false,
                error: Some(problem),
                ..self
            };
        }
        Self {
            response: format!("This chat cannot ask a model: {problem}."),
            failure_reason: Some("configuration"),
            error: Some(problem),
            exit_reason: Some("configuration_error".into()),
            ..self
        }
    }

    /// Whether the turn began at all.
    pub(super) fn has_run(&self) -> bool {
        !matches!(self.ran, Ran::NoPlace | Ran::Nothing)
    }

    pub(super) fn broke_off(&self) -> bool {
        self.ran == Ran::Broke
    }

    /// Whether the settings gave a model to the turn.
    pub(super) fn had_model(&self) -> bool {
        self.ran != Ran::NoModel
    }

    /// The last message of a chat whose question got no answer.
    pub(super) fn no_answer(&self) -> Added {
        Added::no_answer(notice_after(self.ran))
    }

    pub(super) fn had_place(&self) -> bool {
        self.ran != Ran::NoPlace
    }

    fn incomplete(self, why: &Incomplete, answer: &str, messages: Vec<Added>) -> Self {
        let (response, error) = why.explain(answer);
        Self {
            response,
            added: match why {
                Incomplete::OnlyThoughts | Incomplete::RepeatsItself(_) => {
                    with(messages, Added::no_answer(self.notice()))
                }
                Incomplete::TooManyParts | Incomplete::ContextIsFull { .. } => self.added,
            },
            failure_reason: Some(CUT),
            can_retry: true,
            is_partial: true,
            error: Some(error),
            ..self
        }
    }

    /// The model gave no calls that can run. `messages` are the ones after an answer of the last tools, if it has any.
    fn because_of_calls(
        self,
        response: String,
        reason: &'static str,
        has_result: bool,
        messages: Option<Vec<Added>>,
    ) -> Self {
        Self {
            added: messages.unwrap_or_else(|| closed(self.added, has_result, &response)),
            failure_reason: Some(reason),
            can_retry: true,
            is_partial: true,
            error: Some(response.clone()),
            response,
            ..self
        }
    }

    /// Says what the person can do after a turn that did not work.
    fn notice(&self) -> &'static str {
        notice_after(self.ran)
    }

    /// Adds the error to its note in the chat, so that a client can show it again after a restart.
    fn note_error(&mut self, route: Option<&Route>) {
        let error = self.error.iter().flat_map(|error| error.trim().chars());
        let error: String = error.take(LONGEST_ERROR).collect();
        let note = json!({"error": error, "error_surface": self.error_surface(route)});
        let last = self.added.last_mut();
        let is_failed = self.outcome == Outcome::Failed;
        let is_note = |last: &&mut Added| is_failed && last.is_notice();
        if let Some(last) = last.filter(is_note) {
            last.display_metadata = Some(note);
        }
    }

    /// Whether the turn failed because the chat is too long.
    pub(super) fn is_too_long(&self) -> bool {
        self.outcome == Outcome::Failed
            && (self.kept == Kept::Nothing
                || is_about_length(self.failure_reason, self.error.as_deref()))
    }

    /// What a client needs to show the error, as in `agent/error_surface.py` of Hermes.
    pub(super) fn error_surface(&self, route: Option<&Route>) -> Value {
        let error = if self.has_run() {
            self.error.clone().unwrap_or_default()
        } else {
            self.closing_text()
        };
        let words = error.to_lowercase();
        let is_drop = STREAM_WORDS.iter().any(|word| words.contains(word));
        let (layer, code, can_retry) = match self.failure_reason {
            _ if says_disk_full(&error) => ("disk", "disk_full", false),
            None if is_drop => ("streaming", "stream_drop", true),
            None => ("provider", "unknown", true),
            Some(code @ ("auth" | "billing")) => (code, code, self.can_retry),
            Some("timeout") => ("endpoint", "timeout", self.can_retry),
            Some(code) if is_drop => ("streaming", code, self.can_retry),
            Some(code) => ("provider", code, self.can_retry),
        };
        let mut surface = json!({"layer": layer, "code": code, "retryable": can_retry});
        // A turn that did not begin has no model server.
        if let Some(Route {
            provider, model, ..
        }) = route.filter(|_| self.has_run())
        {
            surface["provider"] = provider.as_str().into();
            surface["model"] = model.as_str().into();
            surface["provider_label"] = provider.as_str().into();
            if layer == "auth" {
                surface["auth_kind"] = "api_key".into();
            }
        }
        if code == UNKNOWN_PROVIDER {
            surface["message"] = error.into();
        }
        if let Some(resets_at) = self.resets_at.filter(|_| layer != "disk") {
            surface["resets_at"] = resets_at.into();
        }
        surface
    }

    /// The model did not want to answer, so nothing of the turn stays for it.
    fn refused(self, reason: &str, route: Option<&Route>) -> Self {
        let (response, error) = explain_refusal(reason.trim(), route);
        Self {
            response,
            added: Vec::new(),
            after_question: String::new(),
            kept: Kept::AllButTheQuestion,
            failure_reason: Some("content_policy_blocked"),
            error: Some(error),
            ..self
        }
    }

    /// Another problem. The person also sees the `answer` so far.
    fn because_of(self, problem: &LlmError, explanation: &str, answer: &str) -> Self {
        Self {
            response: with_note(answer, explanation),
            failure_reason: Some(problem.reason().name()),
            can_retry: problem.reason().can_retry(),
            resets_at: end_of_limit(problem).map(seconds_since_1970),
            is_partial: !answer.is_empty(),
            error: Some(problem.to_string()),
            ..self
        }
    }

    /// The question or the chat is too large for the model server. In Hermes this follows after it tried to make the
    /// chat shorter, which this port cannot do yet.
    fn too_large(self, explanation: String, is_question: bool) -> Self {
        let end = Self {
            error: Some(explanation.clone()),
            response: explanation,
            is_partial: true,
            ..self
        };
        if is_question {
            Self {
                failure_reason: Some(Reason::PayloadTooLarge.name()),
                ..end
            }
        } else {
            Self {
                failure_reason: Some(Reason::ContextOverflow.name()),
                added: Vec::new(),
                kept: Kept::Nothing,
                ..end
            }
        }
    }

    /// What the person can do after a turn that did not work, if the text of the turn does not say it already.
    pub(super) fn note_for_person(&self) -> Option<&'static str> {
        let is_closed = [
            CUT,
            Reason::PayloadTooLarge.name(),
            Reason::ContextOverflow.name(),
        ];
        let says_it = is_closed.map(Some).contains(&self.failure_reason);
        (self.outcome == Outcome::Failed && !says_it).then(|| self.notice())
    }

    /// Makes a failure of an ended turn. Its messages stay. `explain` says it to the person.
    pub(super) fn fail(&mut self, problem: String, explain: impl FnOnce(&str) -> String) {
        self.response = explain(&problem);
        self.outcome = Outcome::Failed;
        self.is_complete = false;
        self.error = Some(problem);
    }

    /// Makes a failure of a turn that did nothing for too long. `text` says so. Its messages stay.
    /// Hermes: `_run_agent_timeout_result` in `gateway/run_turn.py`.
    pub(super) fn give_up(&mut self, text: Option<String>) {
        if let Some(text) = text
            && self.outcome == Outcome::Interrupted
        {
            self.response = text;
            self.outcome = Outcome::Failed;
            self.is_partial = false;
            self.error = None;
            self.exit_reason = None;
        }
    }

    /// The text of the last event of the turn. It says when the request was not carried out.
    pub(super) fn closing_text(&self) -> String {
        if !self.has_run() {
            self.response.clone()
        } else if self.kept == Kept::Nothing {
            with_note(&self.response, NEW_CHAT)
        } else if let Some(note) = self.note_for_person() {
            with_note(&self.response, note)
        } else {
            self.response.clone()
        }
    }
}

/// Puts the parts of an answer together.
fn join(parts: &[Part]) -> String {
    let mut text = String::new();
    let mut is_after_break = false;
    for part in parts {
        let next = if is_after_break {
            without_overlap(&text, &part.text)
        } else {
            &part.text
        };
        let is_word = |letter: char| !letter.is_whitespace();
        if text.ends_with(is_word) && next.starts_with(is_word) {
            text.push('\n');
        }
        text += next;
        is_after_break = part.is_from_broken_stream;
    }
    text
}

/// Removes the start of `next` when it repeats the end of `text`.
fn without_overlap<'a>(text: &str, next: &'a str) -> &'a str {
    text.char_indices()
        .map(|(start, _)| &text[start..])
        .find_map(|tail| Some((tail, next.strip_prefix(tail)?)))
        .filter(|(tail, _)| tail.chars().count() >= SHORTEST_OVERLAP)
        .map_or(next, |(_, rest)| rest)
}

fn context_is_full(prompt: u64, context: u64) -> String {
    format!(
        "⚠️ **Context window full.** The prompt used {} of this model's {}-token context window, leaving no \
         room to answer in. This is a context-window limit, not an output-length limit.\n\nTo fix this:\n\
         → Compress the conversation with `/compress` or start a new session\n\
         → Or raise the model's context window (e.g. Ollama `num_ctx`)",
        with_commas(prompt),
        with_commas(context)
    )
}

/// Writes 1234567 as `1,234,567`.
fn with_commas(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (place, digit) in digits.char_indices() {
        if place > 0 && (digits.len() - place).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

fn with_note(answer: &str, note: &str) -> String {
    if answer.is_empty() {
        note.to_owned()
    } else {
        format!("{answer}\n\n{note}")
    }
}

fn interrupted_after(waited: Duration) -> String {
    let seconds = waited.as_secs_f64();
    format!("Operation interrupted: waiting for model response ({seconds:.1}s elapsed).")
}

/// The text for the person and the text of the error when a model did not want to answer.
fn explain_refusal(reason: &str, route: Option<&Route>) -> (String, String) {
    let provider = route.map_or("the model server", |route| &route.provider);
    let (reason, error) = match reason {
        "" => (
            "the model returned no explanation",
            "model declined (content_filter)",
        ),
        reason => (reason, reason),
    };
    let response = format!(
        "⚠️ {provider}'s safety filter refused this request, so the model didn't answer. That message has \
         been left out of this conversation, so you're not stuck — just ask something else and you can keep \
         going. Rewording it, removing any sensitive attachments, or switching models with /model can also \
         help. If a later message is refused too, start a new chat with /new (in a Bot Chat, Archive it from \
         its tab menu).\n\nProvider said: {reason}"
    );
    (response, format!("content_policy_blocked: {error}"))
}

/// The last line about the tries of a turn that fails.
fn last_line(problem: &LlmError, route: &Route, tries: u32) -> Option<String> {
    let reason = problem.reason();
    if reason.is_size() {
        return None;
    }
    if !reason.can_retry() {
        let provider = &route.provider;
        return Some(format!(
            "❌ {provider} rejected the request and retrying won't help: {problem}"
        ));
    }
    if reason != Reason::RateLimit {
        return Some(format!("❌ API failed after {tries} retries — {problem}"));
    }
    let times = if tries == 1 { "attempt" } else { "retries" };
    let reset = problem.limit().end.and_then(recovery::until_reset);
    let reset = reset.map(|reset| format!(" (resets in {reset})"));
    Some(format!(
        "❌ Rate limited after {tries} {times} — {problem}{}",
        reset.unwrap_or_default()
    ))
}

/// When the limit of the server ends, if the problem is a limit.
fn end_of_limit(problem: &LlmError) -> Option<DateTime<Utc>> {
    let end = problem.limit().end;
    end.filter(|_| problem.reason() == Reason::RateLimit)
}

fn seconds_since_1970(time: DateTime<Utc>) -> f64 {
    (time - DateTime::UNIX_EPOCH).as_seconds_f64()
}

/// What a problem means for the person, and when a limit ends.
fn explain(problem: &LlmError, route: Option<&Route>, tries: u32) -> String {
    let explanation = explain_problem(problem, route, tries);
    let end = end_of_limit(problem).map(|end| (end, time_until(end).as_secs()));
    // A limit that ends in less than a second is over when a person reads this.
    let Some((end, seconds)) = end.filter(|(_, seconds)| *seconds > 0) else {
        return explanation;
    };
    let minutes = seconds.div_ceil(60);
    let wait = match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes}m"),
        (hours, minutes) => format!("{hours}h {minutes:02}m"),
    };
    let end = end.with_timezone(&Local);
    format!(
        "{explanation}\n\nLimit resets at {} (in {wait}).",
        end.format("%H:%M")
    )
}

/// The time until a moment, or zero.
fn time_until(moment: DateTime<Utc>) -> Duration {
    (moment - Utc::now()).to_std().unwrap_or_default()
}

fn explain_problem(problem: &LlmError, route: Option<&Route>, tries: u32) -> String {
    const NEXT: &str = "Wait a minute and send /retry, or switch models with /model.";
    let provider = route.map_or("the model server", |route| &route.provider);
    let model = route.map_or("the model", |route| &route.model);
    let what = match problem.reason() {
        Reason::Billing => {
            let name: String = provider
                .chars()
                .take(1)
                .flat_map(char::to_uppercase)
                .collect();
            let name = name + &provider.chars().skip(1).collect::<String>();
            return format!(
                "Billing or credits exhausted: {problem}\n\n{name} reported that billing, credits, or account \
                 entitlement is exhausted for {model}.\nAdd credits or update billing with that provider, then \
                 retry.\nYou can switch providers temporarily with /model <model> --provider <provider>."
            );
        }
        Reason::Auth => {
            return format!(
                "{provider} rejected your API key, so the model can't be reached. Update it in Settings → \
                 Providers, or run `hermes setup` in a terminal.\n\nProvider said: {problem}"
            );
        }
        Reason::FormatError => {
            return format!(
                "{provider} rejected this request as malformed, so the model didn't answer. Start a clean \
                 session with /new or switch models with /model; if it keeps happening, run `ferrmes doctor`.\n\n\
                 Provider said: {problem}"
            );
        }
        Reason::ModelNotFound => {
            return format!(
                "Model '{model}' isn't available on {provider}. Pick a different model with /model (or `hermes \
                 model` in a terminal).\n\nProvider said: {problem}"
            );
        }
        Reason::PayloadTooLarge => {
            return format!(
                "This conversation (including attachments) has grown too large to send to {model}, and ferrmes \
                 couldn't shrink it enough automatically. Start a new session with /new (your history is kept), \
                 or try /compress once more."
            );
        }
        Reason::ContextOverflow => {
            return format!(
                "This conversation has grown too long for {model} to read, and ferrmes couldn't shrink it enough \
                 automatically. Start a new session with /new (your history is kept), or try /compress once more. \
                 Switching to a model with a bigger context window also works."
            );
        }
        Reason::RateLimit if tries == 1 => "is rate-limiting requests right now".to_owned(),
        Reason::RateLimit => format!("rate-limited every one of {tries} attempts"),
        Reason::Overloaded => format!("reported it was overloaded on all {tries} attempts"),
        Reason::ServerError => format!("returned a server error on all {tries} attempts"),
        Reason::Timeout => format!("didn't respond in time on any of {tries} attempts"),
        Reason::Unknown => format!("didn't answer after {tries} attempts"),
    };
    let limit = problem.limit().end_of_use.map(time_until);
    let limit = limit.filter(|limit| *limit >= LONG_LIMIT || tries == 1 && !limit.is_zero());
    let now = limit.map_or_else(
        || format!("it looks temporarily unavailable. {NEXT}"),
        |limit| {
            format!(
                "its usage limit resets in {}. Send /retry after that, or switch models with /model.",
                rounded_up(limit.as_secs())
            )
        },
    );
    // Hermes says it for each connection that was lost.
    let text = problem.to_string().to_lowercase();
    let is_drop = problem.status().is_none()
        && [
            "connection lost",
            "connection reset",
            "connection closed",
            "network connection",
            "network error",
            "terminated",
        ]
        .iter()
        .any(|words| text.contains(words));
    let advice = if is_drop {
        "\n\nThe connection kept dropping while the model was writing — this often happens when it writes a \
         very large file in one go. Ask me to write the file in smaller sections (or via execute_code with \
         Python's open())."
    } else {
        ""
    };
    format!(
        "{provider} {what} — {now} To avoid this in future, add a backup provider with `hermes fallback add`.\n\n\
         Provider said: {problem}{advice}"
    )
}

/// A time in full hours or minutes.
fn rounded_up(seconds: u64) -> String {
    if seconds >= 3600 {
        format!("~{}h", seconds.div_ceil(3600))
    } else {
        format!("~{} min", seconds.div_ceil(60))
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    /// An empty earlier question does not leave a blank line before the next one.
    #[test]
    fn an_empty_earlier_question_does_not_add_a_blank_line() {
        let mut chat = vec![Message::asked("", None)];
        merge_saved(&mut chat, Message::asked("next", None), true);
        assert_eq!(chat.len(), 1);
        assert_eq!(&*chat[0].content, "next");
    }

    /// An empty later question keeps the earlier text. It does not clear the joined row.
    #[test]
    fn an_empty_later_question_keeps_the_earlier_text() {
        let mut chat = vec![Message::asked("earlier", None)];
        merge_saved(&mut chat, Message::asked("", None), true);
        assert_eq!(chat.len(), 1);
        assert_eq!(&*chat[0].content, "earlier");
    }

    /// A recorded gateway request joins the earlier saved text with the live question's other text.
    #[test]
    fn a_saved_question_joins_the_live_other_text() {
        let mut turn = Turn::new(
            vec![Message::asked("Stored one", Some("Api one"))],
            Message::asked("Stored two", Some("Api two")),
            Health::default(),
        );
        let (messages, _) = turn.ask(Instant::now(), Carriers::default());
        assert_eq!(messages.len(), 1);
        assert_eq!(&*messages[0].content, "Stored one\n\nApi two");
    }

    /// Two saved unanswered questions join their stored texts and drop `api_content`, as Hermes
    /// `_merge_consecutive_users` does.
    #[test]
    fn two_saved_questions_join_their_stored_texts() {
        let mut turn = Turn::new(
            vec![
                Message::asked("stored one", Some("other one")),
                Message::asked("stored two", Some("other two")),
                Message::new(Role::Assistant, "ok"),
            ],
            Message::asked("live", None),
            Health::default(),
        );
        let (messages, _) = turn.ask(Instant::now(), Carriers::default());
        assert_eq!(messages.len(), 3);
        assert_eq!(&*messages[0].content, "stored one\n\nstored two");
        assert_eq!(turn.history(), 2);
    }

    /// A chat goes on with the answers that the model already knows. The expected values are what
    /// `repair_message_sequence` of Hermes v1.0.8 gives for the same rows.
    #[test]
    fn saved_answers_after_each_other_join_as_in_hermes() {
        let answer = |stored: &str, api: &str, calls: &[&str]| {
            let mut message = Message::new(Role::Assistant, api).with_stored(stored);
            message.is_null = stored.is_empty() && !calls.is_empty();
            if !calls.is_empty() {
                message.of_tools.insert("tool_calls".into(), json!(calls));
            }
            message
        };
        let part = "[interrupt: no assistant output for this turn]";
        let cases = [
            (
                [
                    answer("", part, &[]),
                    answer("Gateway stops.", "Gateway stops.", &[]),
                ],
                json!({"role": "assistant", "content": "Gateway stops."}),
            ),
            (
                [answer("one", "ONE", &[]), answer("", "TWO", &[])],
                json!({"role": "assistant", "content": "ONE"}),
            ),
            (
                [answer(" one\n", "ONE", &[]), answer(" two ", "TWO", &[])],
                json!({"role": "assistant", "content": "one\ntwo"}),
            ),
            (
                [answer("text", "text", &[]), answer("", "", &["a"])],
                json!({"role": "assistant", "content": "text", "tool_calls": ["a"]}),
            ),
            (
                [answer("", "", &["a"]), answer("more", "more", &["b"])],
                json!({"role": "assistant", "content": "more", "tool_calls": ["a", "b"]}),
            ),
            (
                [answer("", "", &["a"]), answer("", "", &["b"])],
                json!({"role": "assistant", "content": null, "tool_calls": ["a", "b"]}),
            ),
        ];
        for (saved, expected) in cases {
            assert_eq!(
                json!(joined(saved.to_vec(), Role::Assistant)),
                json!([expected])
            );
        }
    }

    /// The task: after a crash the chat has a call without a result, and the model must not see one
    /// (`test-kit/message_pairs_oracle.py`).
    #[test]
    fn saved_calls_and_results_come_in_pairs_as_in_hermes() {
        let saved = include_str!("../../tests/gateway/hermes/message_pairs.json");
        let saved: Value = serde_json::from_str(saved).unwrap();
        let read = |list: &Value| -> Vec<Message> {
            let messages = list.as_array().unwrap().iter().map(|one| {
                let role = match one["role"].as_str().unwrap() {
                    "user" => Role::User,
                    "assistant" => Role::Assistant,
                    _ => Role::Tool,
                };
                let of_tools = ["tool_calls", "tool_call_id"].into_iter();
                let of_tools =
                    of_tools.filter_map(|name| Some((name.into(), one.get(name)?.clone())));
                let thoughts = one["reasoning_content"].as_str().map(|text| Thoughts {
                    content: Some(text.to_owned()),
                    ..Thoughts::default()
                });
                Message {
                    of_tools: of_tools.collect(),
                    thoughts: thoughts.map(Arc::new),
                    kind: AnswerKind::of(one["finish_reason"].as_str(), Items::None),
                    ..Message::new(role, one["content"].as_str().unwrap())
                }
            });
            messages.collect()
        };
        for case in saved["cases"].as_array().unwrap() {
            let found = repaired(read(&case["chat"]));
            assert_eq!(found, read(&case["expected"]), "{}", case["name"]);
        }
    }

    /// A saved summary stays separate in pass 1 (preserving history count) and joins with `api_content` at send time.
    #[test]
    fn a_summary_and_question_keep_history_count_and_join_other_texts() {
        let mut summary = Message::asked("stored summary", Some("other summary"));
        summary.is_summary = true;
        let mut turn = Turn::new(
            vec![summary, Message::asked("stored next", Some("other next"))],
            Message::asked("live", Some("other live")),
            Health::default(),
        );
        assert_eq!(turn.history(), 2);
        let (messages, _) = turn.ask(Instant::now(), Carriers::default());
        assert_eq!(messages.len(), 1);
        assert_eq!(
            &*messages[0].content,
            "other summary\n\nstored next\n\nother live"
        );
    }

    /// A saved summary right before a live question joins both outgoing texts at send time.
    #[test]
    fn a_summary_before_a_live_question_joins_both_other_texts() {
        let mut summary = Message::asked("A summary.", Some("Api summary."));
        summary.is_summary = true;
        let mut turn = Turn::new(
            vec![summary],
            Message::asked("Next?", Some("Api next?")),
            Health::default(),
        );
        let (messages, _) = turn.ask(Instant::now(), Carriers::default());
        assert_eq!(messages.len(), 1);
        assert_eq!(&*messages[0].content, "Api summary.\n\nApi next?");
    }

    /// Text appended to a question with other text (such as a continuation nudge after an empty cut)
    /// is preserved when a later user message joins onto it at send time.
    #[test]
    fn appended_continuation_text_is_kept_when_joining_at_send_time() {
        let mut chat = vec![Message::asked("Stored", Some("Api"))];
        chat[0].append("\n\nContinue.");
        merge_for_send(&mut chat, Message::asked("More?", Some("Api more?")));
        assert_eq!(chat.len(), 1);
        assert_eq!(&*chat[0].content, "Api\n\nContinue.\n\nApi more?");
    }
    use ferrmes_prompt::WindowSource;
    use reqwest::{
        StatusCode,
        header::{HeaderMap, HeaderValue, RETRY_AFTER},
    };

    use super::*;
    use crate::gateway::{
        limits::{Limit, Words},
        llm::Break,
        reasoning::Received,
        windows::Window,
    };

    const REPEATED: &str = "This repeated sentence is longer than thirty-two characters.";

    fn turn() -> Turn {
        ask([Message::new(Role::User, "Write a report")], Instant::now())
    }

    /// A turn whose first request began.
    fn ask(messages: impl IntoIterator<Item = Message>, now: Instant) -> Turn {
        let mut messages: Vec<_> = messages.into_iter().collect();
        let question = messages.pop().unwrap();
        let mut turn = Turn::new(messages, question, Health::default());
        turn.ask(now, Carriers::default());
        turn
    }

    /// The last request gave no answer.
    fn fail(turn: &mut Turn, problem: LlmError) -> ControlFlow<Stop, Step> {
        let now = Instant::now();
        let sent = Sent {
            route: &Route::example(),
            at: now,
            size: 0,
        };
        turn.add_answer(Err(problem), &sent, now)
    }

    fn refusal(status: StatusCode) -> LlmError {
        LlmError::Refused {
            status,
            summary: format!("HTTP {}: no", status.as_u16()),
            reason: Reason::new(status, "", ""),
            limit: Limit::default(),
            largest_request: None,
            rejects_usage: false,
            refuses_thinking: false,
            text: Box::default(),
        }
    }

    fn usage(prompt_tokens: u64) -> TokenUsage {
        TokenUsage {
            prompt_tokens,
            ..TokenUsage::default()
        }
    }

    /// The model sent this text, and a person saw it. Returns what the clients get.
    fn show(turn: &mut Turn, text: &str) -> Option<(String, usize)> {
        let sent = turn.add_text(text);
        if let Some((text, _)) = &sent {
            turn.was_seen(text);
        }
        sent
    }

    /// The model sent this text, and then the answer ended.
    fn answer(turn: &mut Turn, text: &str, ending: Ending) -> ControlFlow<Stop, Step> {
        show(turn, text);
        let answered = Answered {
            text: text.to_owned(),
            ending,
            reason: String::new(),
            usage: None,
            thoughts: Received::default(),
            calls: Vec::new(),
            lost_calls: Vec::new(),
        };
        turn.add_good_answer(answered, &Route::example(), Instant::now())
    }

    /// The turn asks for the next part. Returns the chat for the model and the limit.
    fn next_part(turn: &mut Turn, next: &ControlFlow<Stop, Step>) -> (Vec<Message>, Option<u32>) {
        assert!(matches!(next, ControlFlow::Continue(Step::Ask)), "{next:?}");
        turn.ask(Instant::now(), Carriers::of(&Route::example()))
    }

    fn end(mut turn: Turn, next: ControlFlow<Stop, Step>) -> TurnEnd {
        match next {
            ControlFlow::Break(stop) => turn.end(stop, Some(&Route::example()), Instant::now()).0,
            ControlFlow::Continue(next) => panic!("the turn goes on: {next:?}"),
        }
    }

    impl AsRef<Message> for Added {
        fn as_ref(&self) -> &Message {
            &self.message
        }
    }

    impl AsRef<Message> for Message {
        fn as_ref(&self) -> &Message {
            self
        }
    }

    fn texts<'a>(
        messages: impl IntoIterator<Item = &'a (impl AsRef<Message> + 'a)>,
    ) -> Vec<&'a str> {
        let messages = messages.into_iter().map(AsRef::as_ref);
        messages.map(|message| &*message.content).collect()
    }

    /// Hermes `run_conversation`, `check_api_response`, and `record_response_usage` keep one clock across retries.
    #[test]
    fn retries_keep_the_call_clock_for_usage() {
        use crate::gateway::{usage::ChatUsage, wire::StatusBar};

        for status in [StatusCode::TOO_MANY_REQUESTS, StatusCode::BAD_REQUEST] {
            let start = Instant::now();
            let mut turn = ask([Message::new(Role::User, "Hello?")], start);
            let _next = fail(&mut turn, refusal(status));
            turn.ask(start + Duration::from_secs(60), Carriers::default());
            let elapsed = turn.waited(start + Duration::from_secs(61));
            assert_eq!(elapsed, Duration::from_secs(61));
            assert_eq!(turn.calls, 1);

            let tokens = TokenUsage {
                completion_tokens: 610,
                ..TokenUsage::default()
            };
            let mut usage = ChatUsage::default();
            usage.start_turn();
            usage.add(Some(tokens), elapsed, 1);
            let stats = usage.stats(None);
            let bar = serde_json::to_value(StatusBar::from(&stats)).unwrap();
            let stats = serde_json::to_value(stats).unwrap();
            assert_eq!(stats["avg_latency_s"], 61.0);
            assert_eq!(stats["tokens_per_s"], 10.0);
            assert_eq!(bar["avg_latency_s"], 61.0);
            assert_eq!(bar["avg_tps"], 10.0);
        }
    }

    /// Hermes `_forget_invisible_deltas`: somebody who comes back in the middle and gets only a space did not see
    /// a part of the answer.
    #[test]
    fn a_question_is_asked_again_when_a_person_saw_only_a_space() {
        for (seen, is_asked_again) in [(" ", true), ("word ", false)] {
            let mut turn = turn();
            turn.add_text("A").unwrap();
            show(&mut turn, seen).unwrap();
            let next = fail(&mut turn, LlmError::Broken(Break::Closed));
            let is_retry = matches!(next, ControlFlow::Continue(Step::Pause(_)));
            assert_eq!(is_retry, is_asked_again, "{next:?}");
        }
    }

    /// Hermes `handle_api_interrupt` reports time since `api_start_time`, including retry backoff.
    #[test]
    fn interrupting_a_retry_reports_the_whole_call_wait() {
        let start = Instant::now();
        let mut turn = ask([Message::new(Role::User, "Hello?")], start);
        let _pause = fail(&mut turn, refusal(StatusCode::TOO_MANY_REQUESTS));
        let _ask = turn.after_pause(&Route::example());
        turn.ask(start + Duration::from_secs(2), Carriers::default());
        let (end, _) = turn.end(Stop::Interrupted, None, start + Duration::from_secs(3));
        assert_eq!(
            end.response,
            "Operation interrupted: waiting for model response (3.0s elapsed)."
        );
    }

    /// Hermes `run_conversation` sets a new `api_start_time` after continuation and empty-answer restarts.
    #[test]
    fn new_calls_reset_the_clock_after_cuts_and_empty_answers() {
        for ending in [Ending::CutAtLimit, Ending::BrokenOff, Ending::Finished] {
            let start = Instant::now();
            let mut turn = ask([Message::new(Role::User, "Hello?")], start);
            let next = answer(&mut turn, "", ending);
            assert!(matches!(next, ControlFlow::Continue(_)));
            assert_eq!(turn.calls(), 1);
            turn.ask(start + Duration::from_secs(60), Carriers::default());
            assert_eq!(
                turn.waited(start + Duration::from_secs(61)),
                Duration::from_secs(1)
            );
            let next = fail(&mut turn, LlmError::Broken(Break::Closed));
            assert!(matches!(next, ControlFlow::Continue(Step::Pause(_))));
            turn.ask(start + Duration::from_secs(62), Carriers::default());
            assert_eq!(
                turn.waited(start + Duration::from_secs(63)),
                Duration::from_secs(3)
            );
            assert_eq!(turn.calls(), 2);
        }
    }

    /// Hermes `boosted_output_cap` and `test_continuation_ceiling_wedge.py`.
    #[test]
    fn an_answer_that_is_cut_goes_on_and_the_fourth_cut_ends_the_turn() {
        for ending in [Ending::CutAtLimit, Ending::BrokenOff] {
            for (retry_at, empty, limits) in [
                (None, false, [8192, 32768, 65536]),
                (Some(0), false, [8192, 16384, 32768]),
                (Some(0), true, [8192, 16384, 32768]),
                (Some(1), false, [8192, 32768, 32768]),
                (Some(1), true, [8192, 32768, 32768]),
                (Some(2), false, [8192, 32768, 65536]),
                (Some(2), true, [8192, 32768, 65536]),
            ] {
                let mut turn = turn();
                for (index, (part, limit)) in ["part one ", "part two ", "part three "]
                    .into_iter()
                    .zip(limits)
                    .enumerate()
                {
                    let next = answer(&mut turn, part, ending);
                    let (chat, max_tokens) = next_part(&mut turn, &next);
                    let [.., before, last] = chat.as_slice() else {
                        panic!("{chat:?}")
                    };
                    assert_eq!(&*before.content, part.trim());
                    let more = if ending == Ending::BrokenOff {
                        GO_ON_AFTER_BREAK
                    } else {
                        GO_ON_AFTER_LIMIT
                    };
                    assert_eq!(*last, Message::new(Role::User, more));
                    assert_eq!(max_tokens, Some(limit));
                    if retry_at == Some(index) {
                        let next = if empty {
                            answer(&mut turn, "", Ending::Finished)
                        } else {
                            // Only the same request has the limit of the one before.
                            let _pause = fail(&mut turn, LlmError::Broken(Break::Closed));
                            assert_eq!(
                                turn.ask(Instant::now(), Carriers::default()),
                                (chat.clone(), Some(limit))
                            );
                            fail(&mut turn, refusal(StatusCode::TOO_MANY_REQUESTS))
                        };
                        assert!(matches!(next, ControlFlow::Continue(Step::Pause(_))));
                        let (retried, max_tokens) = turn.ask(Instant::now(), Carriers::default());
                        assert_eq!(max_tokens, None);
                        assert_eq!(retried, chat);
                    }
                }
                let next = answer(&mut turn, "part four.", ending);
                let end = end(turn, next);
                let whole = "part one part two part three part four.";
                assert_eq!((end.outcome, end.is_partial), (Outcome::Failed, true));
                assert_eq!(end.failure_reason, Some(CUT));
                assert_eq!(end.response, whole);
                assert_eq!(end.closing_text(), whole);
                assert_eq!(texts(&end.added), [whole]);
                assert!(end.error.unwrap().contains("after 4 continuation attempts"));
                assert_eq!(end.calls, 4 + u64::from(empty));
            }
        }
    }

    /// A turn whose answer broke off four times. Returns the chat after it.
    fn exhaust_the_ceiling() -> Vec<Message> {
        let question = Message::new(Role::User, "write me a long report");
        let mut turn = ask([question.clone()], Instant::now());
        for part in ["part one ", "part two ", "part three "] {
            let next = answer(&mut turn, part, Ending::BrokenOff);
            next_part(&mut turn, &next);
        }
        let next = answer(&mut turn, "part four.", Ending::BrokenOff);
        let end = end(turn, next);
        assert_eq!((end.outcome, end.calls), (Outcome::Failed, 4));
        let added = end.added.iter().map(Added::in_later_requests);
        [question].into_iter().chain(added).collect()
    }

    /// `test_new_user_message_issues_fresh_request` in `tests/agent/test_continuation_ceiling_wedge.py` of Hermes.
    #[test]
    fn a_question_after_the_continuation_ceiling_is_one_new_request() {
        let mut chat = exhaust_the_ceiling();
        chat.push(Message::new(Role::User, "hi"));
        let mut turn = ask(chat, Instant::now());
        let next = answer(&mut turn, "Hello! How can I help?", Ending::Finished);
        let end = end(turn, next);
        assert_eq!((end.outcome, end.calls), (Outcome::Completed, 1));
        assert_eq!(end.response, "Hello! How can I help?");
        assert_eq!(end.error, None);
    }

    /// `test_ceiling_replaces_scaffolding_with_settled_turn` in `tests/agent/test_continuation_ceiling_wedge.py` of
    /// Hermes.
    #[test]
    fn the_continuation_ceiling_leaves_one_answer_with_all_parts() {
        let chat = exhaust_the_ceiling();
        let roles: Vec<_> = chat.iter().map(|message| message.role).collect();
        assert_eq!(roles, [Role::User, Role::Assistant]);
        assert!(
            !chat[0]
                .content
                .contains("Continue exactly where you left off")
        );
        for part in ["part one", "part two", "part three", "part four"] {
            assert!(chat[1].content.contains(part), "{part}");
        }
    }

    /// `test_new_turn_does_not_inherit_continuation_counter` in `tests/agent/test_continuation_ceiling_wedge.py` of
    /// Hermes.
    #[test]
    fn a_question_after_the_continuation_ceiling_has_its_own_continuations() {
        let mut chat = exhaust_the_ceiling();
        chat.push(Message::new(Role::User, "try again"));
        let mut turn = ask(chat, Instant::now());
        let next = answer(&mut turn, "second turn partial ", Ending::BrokenOff);
        let (_, limit) = next_part(&mut turn, &next);
        assert_eq!(limit, Some(8192));
        let next = answer(&mut turn, "and the rest.", Ending::Finished);
        let end = end(turn, next);
        assert_eq!(end.outcome, Outcome::Completed);
        assert!(end.response.contains("second turn partial"));
        assert!(end.response.contains("and the rest."));
    }

    /// Each request gives this problem, until the turn ends.
    fn fail_to_the_end(turn: &mut Turn, problem: impl Fn() -> LlmError) -> ControlFlow<Stop, Step> {
        loop {
            let next = fail(turn, problem());
            if next.is_break() {
                return next;
            }
            turn.ask(Instant::now(), Carriers::default());
        }
    }

    /// `test_terminal_error_keeps_partial_and_collapses_this_turns_trail` in
    /// `tests/agent/test_retry_exhaustion_partial_retention.py` of Hermes.
    #[test]
    fn an_error_after_a_part_keeps_the_part_and_only_of_this_turn() {
        const PARTIAL: &str = "Here is the first half of the report, already shown to the user.";
        for status in [StatusCode::TOO_MANY_REQUESTS, StatusCode::UNAUTHORIZED] {
            let chat = [
                Message::new(Role::User, "earlier turn"),
                Message::new(Role::Assistant, "stale"),
                Message::new(Role::User, "write a long report"),
            ];
            let mut turn = ask(chat, Instant::now());
            let next = answer(&mut turn, PARTIAL, Ending::BrokenOff);
            next_part(&mut turn, &next);
            let next = fail_to_the_end(&mut turn, || refusal(status));
            let end = end(turn, next);
            assert_eq!((end.outcome, end.is_partial), (Outcome::Failed, true));
            assert!(end.response.contains(PARTIAL) && !end.response.contains("stale"));
            assert_ne!(end.response.trim(), end.error.unwrap().trim());
            assert_eq!(end.after_question, "");
            let [added] = &end.added[..] else {
                panic!("{:?}", end.added);
            };
            assert_eq!(added.message, Message::new(Role::Assistant, PARTIAL));
            assert_eq!(added.finish_reason.as_deref(), Some("error"));
        }
    }

    /// `test_rate_limit_reset_rides_the_surface` in `tests/agent/test_error_surface.py` of Hermes. The test
    /// `an_error_has_the_end_of_its_limit_but_not_for_a_full_disk` has its part about the result of a turn.
    #[test]
    fn an_error_says_when_the_limit_ends_if_the_server_says_it() {
        let surface = |status: StatusCode, pause: Option<HeaderValue>, message| {
            let head = pause.into_iter().map(|pause| (RETRY_AFTER, pause));
            let head = HeaderMap::from_iter(head);
            let body = json!({"error": {"message": message}});
            let words = Words::of_body(&body, &body.to_string());
            let mut turn = turn();
            let next = fail_to_the_end(&mut turn, || LlmError::Refused {
                status,
                summary: format!("HTTP {}: {message}", status.as_u16()),
                reason: Reason::new(status, message, &words.all),
                limit: Limit::read(status, &head, &body, &words),
                largest_request: None,
                rejects_usage: false,
                refuses_thinking: false,
                text: Box::default(),
            });
            end(turn, next).error_surface(None)
        };
        let now = || seconds_since_1970(Utc::now());
        let before = now();
        let pause = HeaderValue::from_static("3600");
        let limited = surface(
            StatusCode::TOO_MANY_REQUESTS,
            Some(pause.clone()),
            "The usage limit has been reached",
        );
        assert_eq!(limited["code"], "rate_limit");
        assert_eq!(limited["retryable"], true);
        let end = limited["resets_at"].as_f64().unwrap();
        assert!((before + 3500.0..=now() + 3600.0).contains(&end), "{end}");
        let bare = surface(StatusCode::TOO_MANY_REQUESTS, None, "Rate limit exceeded");
        assert_eq!(bare["resets_at"], Value::Null);
        let wrong_key = surface(StatusCode::UNAUTHORIZED, Some(pause), "No");
        assert_eq!(wrong_key["code"], "auth");
        assert_eq!(wrong_key["resets_at"], Value::Null);
    }

    /// `test_zero_char_partial_stream_retries_instead_of_empty_stub` in `tests/agent/test_streaming.py` of Hermes.
    #[test]
    fn an_answer_that_broke_off_before_its_first_letter_is_asked_for_again() {
        let mut turn = turn();
        show(&mut turn, " \n");
        let next = fail(&mut turn, LlmError::Broken(Break::Closed));
        assert!(matches!(next, ControlFlow::Continue(Step::Pause(_))));
        let (chat, _) = turn.ask(Instant::now(), Carriers::default());
        assert_eq!(texts(&chat), ["Write a report"]);
        let next = answer(&mut turn, "Recovered answer.", Ending::Finished);
        let end = end(turn, next);
        assert_eq!((end.outcome, end.calls), (Outcome::Completed, 1));
        assert_eq!(end.response, "Recovered answer.");
    }

    /// `test_empty_response_retry_backoff_status` in `tests/agent/test_run_agent_conversation.py` of Hermes. The pause is
    /// 5 seconds, and up to half of it more.
    #[test]
    fn an_empty_answer_is_asked_for_again_after_a_pause() {
        let mut turn = turn();
        let next = answer(&mut turn, "", Ending::Finished);
        let ControlFlow::Continue(Step::Pause(pause)) = next else {
            panic!("{next:?}");
        };
        assert!((5.0..=7.5).contains(&pause.as_secs_f64()), "{pause:?}");
        assert!(matches!(
            turn.after_pause(&Route::example()),
            ControlFlow::Continue(Step::Ask)
        ));
        turn.ask(Instant::now(), Carriers::default());
        let next = answer(&mut turn, "Final ok response.", Ending::Finished);
        let end = end(turn, next);
        assert_eq!(end.outcome, Outcome::Completed);
        assert_eq!(end.response, "Final ok response.");
    }

    /// Hermes `test_glued_parts_get_a_newline`, `test_existing_whitespace_is_not_doubled`, and
    /// `test_degenerate_inputs` in `test_continuation_ceiling_wedge.py`.
    #[test]
    fn the_last_part_completes_the_answer() {
        let mut turn = turn();
        let next = answer(&mut turn, "\nEdited index.html", Ending::CutAtLimit);
        next_part(&mut turn, &next);
        let next = answer(&mut turn, "Review the 5 changes\n", Ending::Finished);
        let end = end(turn, next);
        assert_eq!(end.outcome, Outcome::Completed);
        assert_eq!(end.response, "Edited index.html\nReview the 5 changes");
        assert_eq!(
            texts(&end.added),
            [
                "Edited index.html",
                GO_ON_AFTER_LIMIT,
                "Review the 5 changes"
            ]
        );
        assert_eq!(
            end.exit_reason.as_deref(),
            Some("text_response(finish_reason=stop)")
        );
        for (parts, expected) in [
            (&[][..], ""),
            (&["only"][..], "only"),
            (&["a", "", "b"][..], "a\nb"),
            (
                &["Edited index.html", "Review the 5 changes"][..],
                "Edited index.html\nReview the 5 changes",
            ),
            (&["line one\n", "line two"][..], "line one\nline two"),
            (&["word", " next"][..], "word next"),
        ] {
            let parts: Vec<_> = parts
                .iter()
                .map(|text| Part {
                    text: (*text).to_owned(),
                    is_from_broken_stream: false,
                })
                .collect();
            assert_eq!(join(&parts), expected);
        }
    }

    /// A model server can refuse two messages of the person in a row. As in Hermes, the text stays in the question.
    #[test]
    fn a_cut_without_text_asks_in_the_question() {
        let mut turn = turn();
        for count in 1..=3 {
            let next = answer(&mut turn, "", Ending::CutAtLimit);
            let (chat, _) = next_part(&mut turn, &next);
            assert_eq!(chat.len(), 1);
            assert_eq!(chat[0].content.matches(GO_ON_AFTER_LIMIT).count(), count);
            assert!(chat[0].content.starts_with("Write a report\n\n[System: "));
        }
        let next = answer(&mut turn, "", Ending::CutAtLimit);
        let end = end(turn, next);
        assert_eq!(end.response, NO_TEXT_BEFORE_LIMIT);
        assert_eq!(texts(&end.added), [NOT_PROCESSED]);
        assert_eq!(end.after_question.matches(GO_ON_AFTER_LIMIT).count(), 3);
    }

    #[test]
    fn a_part_of_white_space_stands_as_a_note_for_the_model() {
        let mut turn = turn();
        let next = answer(&mut turn, " \n", Ending::CutAtLimit);
        let (chat, _) = next_part(&mut turn, &next);
        assert_eq!(
            texts(&chat),
            ["Write a report", EMPTY_PART, GO_ON_AFTER_LIMIT]
        );
        let next = answer(&mut turn, "Right", Ending::Finished);
        let end = end(turn, next);
        assert_eq!(end.response, "Right");
        assert_eq!(texts(&end.added), ["", GO_ON_AFTER_LIMIT, "Right"]);

        let question = [Message::new(Role::User, "Write a report")];
        let next = Message::new(Role::User, "Thanks");
        let added = end.added.iter().map(Added::in_later_requests);
        let chat = question.into_iter().chain(added).collect();
        let mut later = Turn::new(chat, next, Health::default());
        let (chat, _) = later.ask(Instant::now(), Carriers::default());
        assert_eq!(
            texts(&chat),
            [
                &format!("Write a report\n\n{GO_ON_AFTER_LIMIT}"),
                "Right",
                "Thanks"
            ]
        );
    }

    /// `build_error_surface_from_result` of Hermes.
    #[test]
    fn an_error_has_the_end_of_its_limit_but_not_for_a_full_disk() {
        let mut end = TurnEnd::failed("", "error", String::new(), (1, usage(0)), Ran::Model);
        end.resets_at = Some(5.0);
        for (error, resets_at) in [("HTTP 429: wait", json!(5.0)), ("Disk full", Value::Null)] {
            end.error = Some(error.to_owned());
            let surface = end.error_surface(None);
            assert_eq!(surface["resets_at"], resets_at, "{error}");
        }
    }

    /// `build_error_surface_from_result` of Hermes.
    #[test]
    fn an_error_without_a_reason_can_be_a_broken_connection() {
        let mut end = TurnEnd::failed("", "error", String::new(), (1, usage(0)), Ran::Model);
        end.failure_reason = None;
        for (error, layer, code) in [
            ("no model", "provider", "unknown"),
            ("Connection broken", "streaming", "stream_drop"),
        ] {
            end.error = Some(error.to_owned());
            let expected = json!({"layer": layer, "code": code, "retryable": true});
            assert_eq!(end.error_surface(None), expected);
        }
    }

    /// Hermes v1.0.8 sends this chat after a first part with thoughts and a space.
    #[test]
    fn a_part_with_only_thoughts_is_not_for_the_model() {
        let mut turn = turn();
        let answered = Answered {
            text: " ".to_owned(),
            ending: Ending::CutAtLimit,
            reason: String::new(),
            usage: None,
            thoughts: Received {
                content: Some("I think.".to_owned()),
                ..Received::default()
            },
            calls: Vec::new(),
            lost_calls: Vec::new(),
        };
        let next = turn.add_good_answer(answered, &Route::example(), Instant::now());
        let (chat, _) = next_part(&mut turn, &next);
        assert_eq!(
            texts(&chat),
            [format!("Write a report\n\n{GO_ON_AFTER_LIMIT}")]
        );
    }

    /// The cases of `test_length_continuation_window_headroom.py` in Hermes.
    #[test]
    fn a_chat_that_fills_the_context_does_not_go_on() {
        let route = Route {
            window: Window {
                tokens: 32_768,
                source: WindowSource::Settings,
            },
            ..Route::example()
        };
        let cut = |prompt_tokens| {
            let mut turn = turn();
            let answered = Answered {
                text: "part 0 ".to_owned(),
                ending: Ending::CutAtLimit,
                reason: "length".to_owned(),
                usage: Some(usage(prompt_tokens)),
                thoughts: Received::default(),
                calls: Vec::new(),
                lost_calls: Vec::new(),
            };
            let next = turn.add_good_answer(answered, &route, Instant::now());
            (turn, next)
        };
        let (mut turn, next) = cut(4_000);
        next_part(&mut turn, &next);
        let (mut turn, next) = cut(32_256);
        next_part(&mut turn, &next);

        let (turn, next) = cut(32_257);
        assert!(matches!(
            next,
            ControlFlow::Break(Stop::Incomplete(Incomplete::ContextIsFull {
                prompt: 32_257,
                context: 32_768,
            }))
        ));
        let stopped = end(turn, next);
        assert_eq!((stopped.is_partial, stopped.can_retry), (true, true));
        assert_eq!(texts(&stopped.added), ["part 0"]);

        let (turn, next) = cut(32_638);
        let end = end(turn, next);
        assert!(
            end.response
                .starts_with("part 0\n\n⚠️ **Context window full.**")
        );
        assert!(
            end.response
                .contains("used 32,638 of this model's 32,768-token")
        );
        assert_eq!((end.is_partial, end.can_retry), (true, true));
        assert_eq!(texts(&end.added), ["part 0"]);
    }

    /// The cases of `test_partial_stream_finish_reason.py` in Hermes.
    #[test]
    fn a_broken_answer_goes_on_and_a_repeated_end_is_removed() {
        for (ending, copies, more) in [
            (Ending::BrokenOff, 1, GO_ON_AFTER_BREAK),
            (Ending::CutAtLimit, 2, GO_ON_AFTER_LIMIT),
        ] {
            let mut turn = turn();
            let next = answer(&mut turn, &format!("The first half.\n\n{REPEATED}"), ending);
            let (chat, _) = next_part(&mut turn, &next);
            assert_eq!(*chat.last().unwrap(), Message::new(Role::User, more));
            let next = answer(&mut turn, REPEATED, Ending::Finished);
            let end = end(turn, next);
            assert_eq!(end.response.matches(REPEATED).count(), copies);
        }
        assert_eq!(
            without_overlap("a short end", "short end and more"),
            "short end and more"
        );
        let text = "0123456789012345678901234567890";
        assert_eq!(without_overlap(text, text), text);
        assert_eq!(
            without_overlap(&format!("{text}x"), &format!("{text}xy")),
            "y"
        );
    }

    #[test]
    fn a_problem_after_a_part_of_the_answer_does_not_lose_the_part() {
        let mut turn = turn();
        show(&mut turn, "Half ");
        let next = fail(&mut turn, LlmError::Broken(Break::Closed));
        let (chat, _) = next_part(&mut turn, &next);
        assert_eq!(texts(&chat), ["Write a report", "Half", GO_ON_AFTER_BREAK]);
        let next = fail(&mut turn, refusal(StatusCode::UNAUTHORIZED));
        let end = end(turn, next);
        assert!(
            end.response
                .starts_with("Half\n\ncustom rejected your API key")
        );
        assert!(end.response.ends_with("Provider said: HTTP 401: no"));
        assert_eq!((end.is_partial, end.can_retry), (true, false));
        assert_eq!(texts(&end.added), ["Half"]);
    }

    /// The case of `test_content_filter_refusal_surfaced_not_retried` in Hermes.
    #[test]
    fn a_refusal_ends_the_turn_and_leaves_nothing_for_the_model() {
        let mut turn = turn();
        let next = answer(&mut turn, "A start.", Ending::CutAtLimit);
        next_part(&mut turn, &next);
        let next = answer(&mut turn, "I won't help with that.", Ending::Refused);
        let end = end(turn, next);
        assert_eq!((end.outcome, end.can_retry), (Outcome::Failed, false));
        assert_eq!(end.failure_reason, Some("content_policy_blocked"));
        assert!(end.response.starts_with("⚠️ custom's safety filter"));
        assert!(
            end.response
                .ends_with("Provider said: I won't help with that.")
        );
        assert_eq!(
            end.error.as_deref(),
            Some("content_policy_blocked: I won't help with that.")
        );
        assert_eq!(end.kept, Kept::AllButTheQuestion);
        assert!(end.added.is_empty() && end.after_question.is_empty());
    }

    #[test]
    fn a_stopped_turn_keeps_the_text_that_the_person_saw() {
        let mut turn = turn();
        show(&mut turn, "Half ");
        let (end, _) = turn.end(Stop::Interrupted, None, Instant::now());
        assert_eq!(
            (end.outcome, &*end.response),
            (Outcome::Interrupted, "Half")
        );
        assert_eq!(texts(&end.added), ["Half"]);

        let (end, _) = self::turn().end(Stop::Interrupted, None, Instant::now());
        assert_eq!(
            end.response,
            "Operation interrupted: waiting for model response (0.0s elapsed)."
        );
        assert_eq!(texts(&end.added), [NOT_PROCESSED]);
    }

    #[test]
    fn space_before_the_first_word_waits_for_the_word() {
        let mut turn = turn();
        let mut add = |part: &str| show(&mut turn, part);
        assert_eq!(add("\n"), None);
        assert_eq!(add(" "), None);
        assert_eq!(add("🦀 a"), Some((" 🦀 a".to_owned(), 0)));
        assert_eq!(add("\n"), Some(("\n".to_owned(), 5)));
        assert_eq!(add("b"), Some(("b".to_owned(), 6)));
    }

    #[test]
    fn a_long_number_has_commas() {
        assert_eq!(
            [0, 999, 1_000, 32_768, 1_234_567].map(with_commas),
            ["0", "999", "1,000", "32,768", "1,234,567"]
        );
    }
}
