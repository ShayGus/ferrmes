//! One turn: the requests that make one answer, the text for the person, and the text for the chat.
//!
//! An answer can come in parts: a model reaches its limit, or the connection breaks. The turn then asks the
//! model to go on, as Hermes does.

use std::{
    mem,
    ops::ControlFlow,
    time::{Duration, Instant},
};

use super::{
    config::Route,
    ids::random_hex,
    llm::{Answered, Ending, LlmError, Message, Role},
    repetition,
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
const NO_TEXT_BEFORE_LIMIT: &str = "⚠️ **No visible answer was produced.** The model hit its output-token \
    limit on every continuation attempt — its reasoning consumed the entire budget each time.\n\n\
    To fix this:\n→ Lower reasoning effort: `/reasoning low` or `/reasoning none`\n\
    → Or raise max_tokens for this model";
/// Stands for a stopped answer that repeats itself.
const STOPPED_REPEATS: &str = "[the reply degenerated into a repetition loop and was interrupted]";

const MAX_CONTINUATIONS: u32 = 3;
/// A model with less space than this in its context cannot go on.
const SPACE_TO_GO_ON: u64 = 512;
/// A model often repeats some text after a break. A shorter repeat can be a part of the answer.
const SHORTEST_OVERLAP: usize = 32;
/// The code of an answer that is not complete.
const CUT: &str = "truncated";
const FIRST_PAUSE: Duration = Duration::from_secs(2);
const LONGEST_PAUSE: Duration = Duration::from_mins(1);

/// The turn that runs now.
pub(super) struct Turn {
    id: String,
    /// The chat for the model, up to the question of this turn.
    chat: Vec<Message>,
    /// Texts that ask for a next part and stand in the question, because no part came before them.
    after_question: String,
    /// The parts of the answer, and the texts that ask for a next part.
    added: Vec<Message>,
    parts: Vec<Part>,
    /// How many times the answer was cut.
    cuts: u32,
    /// The limit for the next request, after a cut.
    limit: Option<u32>,
    last_limit: Option<u32>,
    /// The text of the running request that a person saw, see [`Self::was_seen`].
    shown: String,
    /// Whether the clients have a text of the running request.
    has_begun: bool,
    /// White space at the start of an answer. The clients get it with the first word.
    unseen: String,
    /// The length of all text that the clients have, in UTF-16 units.
    sent_utf16: usize,
    /// When the current answer part started; request errors preserve this clock.
    asked_at: Option<Instant>,
    /// The number of requests for the same part of the answer.
    attempts: u32,
    /// The number of requests, without those that only repeat a failed request.
    calls: u64,
    usage: TokenUsage,
}

/// A part of an answer that was cut.
struct Part {
    text: String,
    is_from_broken_stream: bool,
}

/// Why a turn ended.
#[derive(Debug)]
pub(super) enum Stop {
    /// The last part of the answer came. The text is this part.
    Answered(String),
    Incomplete(Incomplete),
    /// The model did not want to answer. The text is its reason.
    Refused(String),
    /// The model gave no text, also after more requests.
    Empty,
    Failed(LlmError),
    /// The settings name no model server that this port can use.
    NoRoute(String),
    Interrupted,
}

/// Why the turn does not ask for the next part of an answer.
#[derive(Debug)]
pub(super) enum Incomplete {
    TooManyParts,
    ContextIsFull { prompt: u64, context: u64 },
    RepeatsItself(Found),
}

/// When the gateway found that a model repeats itself.
#[derive(Clone, Copy, Debug)]
pub(super) enum Found {
    WhileItCame,
    AfterACut,
    InTheWholeAnswer,
}

/// What a turn does after a request that did not end it.
#[derive(Debug)]
pub(super) enum Next {
    /// Asks for the next part of the answer.
    GoOn,
    /// Asks again for the same part.
    Retry { problem: String, after: Duration },
}

/// The end of a turn as the clients see it.
pub(super) struct TurnEnd {
    pub(super) outcome: Outcome,
    /// The text for the person.
    pub(super) response: String,
    /// The messages after the question, so that the model knows them in the next turn.
    pub(super) added: Vec<Message>,
    /// The text to put after the question.
    pub(super) after_question: String,
    /// The model did not want to answer. It does not get the question again.
    pub(super) is_refused: bool,
    pub(super) failure_reason: Option<&'static str>,
    pub(super) can_retry: bool,
    /// Whether the person sees a part of an answer that is not complete.
    pub(super) is_partial: bool,
    pub(super) error: Option<String>,
    pub(super) exit_reason: Option<&'static str>,
    pub(super) calls: u64,
    pub(super) usage: TokenUsage,
}

impl Turn {
    /// `messages` is what the model gets. The last message is the question.
    pub(super) fn new(messages: impl IntoIterator<Item = Message>) -> Self {
        let mut chat: Vec<Message> = Vec::new();
        for message in messages {
            if message.display_kind.is_some() {
                chat.push(Message::new(Role::Assistant, EMPTY_PART));
                continue;
            }
            // An empty part of an old answer is left out, and the messages around it become one.
            if message.role == Role::Assistant && message.content.is_empty() {
                continue;
            }
            match chat.last_mut() {
                Some(last) if last.role == Role::User && message.role == Role::User => {
                    last.append(&format!("\n\n{}", message.content));
                }
                _ => chat.push(message),
            }
        }
        Self {
            id: random_hex(),
            chat,
            after_question: String::new(),
            added: Vec::new(),
            parts: Vec::new(),
            cuts: 0,
            limit: None,
            last_limit: None,
            shown: String::new(),
            has_begun: false,
            unseen: String::new(),
            sent_utf16: 0,
            asked_at: None,
            attempts: 0,
            calls: 1,
            usage: TokenUsage::default(),
        }
    }

    pub(super) fn id(&self) -> &str {
        &self.id
    }

    pub(super) fn calls(&self) -> u64 {
        self.calls
    }

    /// The elapsed time for the current answer part.
    pub(super) fn waited(&self, now: Instant) -> Duration {
        self.asked_at
            .map_or(Duration::ZERO, |asked_at| now.duration_since(asked_at))
    }

    /// Starts a request. Returns the chat for the model and the longest answer.
    pub(super) fn ask(&mut self, now: Instant) -> (Vec<Message>, Option<u32>) {
        self.asked_at.get_or_insert(now);
        self.shown.clear();
        self.has_begun = false;
        self.unseen.clear();
        self.attempts += 1;
        let mut chat = self.chat.clone();
        if let Some(question) = chat.last_mut() {
            question.append(&self.after_question);
        }
        chat.extend(self.added.iter().cloned().map(|mut message| {
            if message.role == Role::Assistant && message.content.is_empty() {
                message.content = EMPTY_PART.into();
            }
            message
        }));
        self.last_limit = self.limit.take();
        (chat, self.last_limit)
    }

    /// Adds a part of the answer. Returns the text for the clients, and the length of the text before it in
    /// UTF-16 units.
    ///
    /// Hermes counts in these units because some of its clients are JavaScript programs.
    pub(super) fn add_text(&mut self, part: &str) -> Option<(String, usize)> {
        let mut text = mem::take(&mut self.unseen) + part;
        if !self.has_begun && text.trim().is_empty() {
            self.unseen = text;
            return None;
        }
        self.has_begun = true;
        if self.shown.is_empty() {
            let lines = text.len() - text.trim_start_matches('\n').len();
            text.drain(..lines);
        }
        if text.is_empty() {
            return None;
        }
        let offset = self.sent_utf16;
        self.sent_utf16 += text.encode_utf16().count();
        Some((text, offset))
    }

    /// A person saw this text on the way. What nobody saw is not a part of the answer when the answer
    /// breaks off: then the turn asks the same question again.
    pub(super) fn was_seen(&mut self, text: &str) {
        self.shown += text;
    }

    /// Adds what came back for a request, and decides if the turn ends or sends a new request.
    pub(super) fn add_answer(
        &mut self,
        answered: Result<Answered, LlmError>,
        route: &Route,
    ) -> ControlFlow<Stop, Next> {
        let is_last = self.attempts >= route.attempts.get();
        let (problem, pause) = match answered {
            Ok(answer) => match answer.ending {
                Ending::Refused => return ControlFlow::Break(Stop::Refused(answer.text)),
                Ending::RepeatedItself => return repeats_itself(Found::WhileItCame),
                Ending::CutAtLimit | Ending::BrokenOff => {
                    let is_from_broken_stream = answer.ending == Ending::BrokenOff;
                    let context = answer.usage.zip(route.context_length);
                    return self.go_on(answer.text, is_from_broken_stream, context);
                }
                Ending::Finished => {
                    self.usage += answer.usage.unwrap_or_default();
                    if !answer.text.trim().is_empty() {
                        return self.add_last_part(answer.text);
                    }
                    if is_last {
                        return ControlFlow::Break(Stop::Empty);
                    }
                    self.calls += 1;
                    self.asked_at = None;
                    ("the answer was empty".to_owned(), None)
                }
            },
            // The person already sees a part of the answer, so the question is not asked again.
            Err(_) if !self.shown.trim().is_empty() => {
                let text = self.shown.trim().to_owned();
                return self.go_on(text, true, None);
            }
            Err(error) if is_last || !error.can_retry() => {
                return ControlFlow::Break(Stop::Failed(error));
            }
            Err(error) => (error.to_string(), error.retry_after()),
        };
        let doubled = 2_u32.saturating_pow(self.attempts.saturating_sub(1));
        ControlFlow::Continue(Next::Retry {
            problem,
            after: pause.unwrap_or(FIRST_PAUSE.saturating_mul(doubled).min(LONGEST_PAUSE)),
        })
    }

    fn add_last_part(&mut self, text: String) -> ControlFlow<Stop, Next> {
        let last = text.trim().to_owned();
        self.parts.push(Part {
            text,
            is_from_broken_stream: false,
        });
        let answer = join(&self.parts);
        let answer = answer.trim();
        if answer.chars().count() >= repetition::RUNAWAY_LENGTH && repetition::only_repeats(answer)
        {
            return repeats_itself(Found::InTheWholeAnswer);
        }
        ControlFlow::Break(Stop::Answered(last))
    }

    /// Keeps a part of an answer that was cut, and asks for the next part if that makes sense.
    fn go_on(
        &mut self,
        text: String,
        is_from_broken_stream: bool,
        context: Option<(TokenUsage, u64)>,
    ) -> ControlFlow<Stop, Next> {
        if repetition::fills(&text) {
            return repeats_itself(Found::AfterACut);
        }
        if !text.is_empty() {
            self.added.push(Message::new(Role::Assistant, text.trim()));
            self.parts.push(Part {
                text,
                is_from_broken_stream,
            });
        }
        if let Some((usage, context)) = context
            && usage.prompt_tokens > 0
            && context.saturating_sub(usage.prompt_tokens) < SPACE_TO_GO_ON
        {
            return ControlFlow::Break(Stop::Incomplete(Incomplete::ContextIsFull {
                prompt: usage.prompt_tokens,
                context,
            }));
        }
        if self.cuts >= MAX_CONTINUATIONS {
            return ControlFlow::Break(Stop::Incomplete(Incomplete::TooManyParts));
        }
        self.cuts += 1;
        self.limit = Some(boosted_output_cap(self.last_limit, self.cuts));
        self.attempts = 0;
        self.calls += 1;
        self.asked_at = None;
        let more = if is_from_broken_stream {
            GO_ON_AFTER_BREAK
        } else {
            GO_ON_AFTER_LIMIT
        };
        // Some model servers refuse a chat with two messages of the person in a row.
        match self.added.last_mut() {
            None => self.after_question.extend(["\n\n", more]),
            Some(message) if message.role == Role::User => message.append(&format!("\n\n{more}")),
            Some(_) => self.added.push(Message::new(Role::User, more)),
        }
        ControlFlow::Continue(Next::GoOn)
    }

    pub(super) fn end(mut self, stop: Stop, route: Option<&Route>, now: Instant) -> TurnEnd {
        let text = join(&self.parts).trim().to_owned();
        let mut messages = mem::take(&mut self.added);
        let all_and = |last: Message| {
            messages.push(last);
            messages
        };
        let after_question = mem::take(&mut self.after_question);
        let end = TurnEnd::failed(&text, after_question, self.calls, self.usage);
        match stop {
            Stop::Answered(last) => TurnEnd {
                outcome: Outcome::Completed,
                added: all_and(Message::new(Role::Assistant, &last)),
                exit_reason: Some("text_response(finish_reason=stop)"),
                response: text,
                ..end
            },
            Stop::Incomplete(why) => {
                let (response, error) = why.explain(&text);
                TurnEnd {
                    response,
                    added: match why {
                        Incomplete::RepeatsItself(_) => {
                            all_and(Message::new(Role::Assistant, NOT_PROCESSED))
                        }
                        Incomplete::TooManyParts | Incomplete::ContextIsFull { .. } => end.added,
                    },
                    failure_reason: Some(CUT),
                    can_retry: true,
                    is_partial: true,
                    error: Some(error),
                    ..end
                }
            }
            Stop::Refused(reason) => {
                let (response, error) = explain_refusal(reason.trim(), route);
                TurnEnd {
                    response,
                    added: Vec::new(),
                    after_question: String::new(),
                    is_refused: true,
                    failure_reason: Some("content_policy_blocked"),
                    error: Some(error),
                    ..end
                }
            }
            Stop::Empty => TurnEnd {
                outcome: Outcome::Completed,
                response: no_reply(route),
                added: all_and(Message::new(Role::Assistant, EMPTY_ANSWER)),
                failure_reason: Some("empty_response"),
                can_retry: true,
                exit_reason: Some("empty_response_exhausted"),
                ..end
            },
            Stop::Failed(problem) => {
                let (reason, explanation) = explain(&problem, route, self.attempts);
                TurnEnd {
                    response: with_note(
                        &text,
                        &format!("{explanation}\n\nProvider said: {problem}"),
                    ),
                    failure_reason: Some(reason),
                    can_retry: problem.can_retry(),
                    is_partial: !text.is_empty(),
                    error: Some(problem.to_string()),
                    ..end
                }
            }
            Stop::NoRoute(problem) => TurnEnd {
                response: format!("This chat cannot ask a model: {problem}."),
                failure_reason: Some("configuration"),
                error: Some(problem),
                exit_reason: Some("configuration_error"),
                calls: 0,
                ..end
            },
            Stop::Interrupted => {
                let shown = self.shown.trim();
                let (response, last) = if shown.is_empty() {
                    let response = interrupted_after(self.waited(now));
                    (response, Message::new(Role::Assistant, NOT_PROCESSED))
                } else if repetition::only_repeats(shown) {
                    (STOPPED_REPEATS.to_owned(), Message::hidden())
                } else {
                    (shown.to_owned(), Message::new(Role::Assistant, shown))
                };
                TurnEnd {
                    outcome: Outcome::Interrupted,
                    response,
                    added: all_and(last),
                    exit_reason: Some("interrupted_during_api_call"),
                    ..end
                }
            }
        }
    }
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

fn repeats_itself(found: Found) -> ControlFlow<Stop, Next> {
    ControlFlow::Break(Stop::Incomplete(Incomplete::RepeatsItself(found)))
}

impl TurnEnd {
    /// The end of a turn that did not work. The caller adds the reason.
    fn failed(answer: &str, after_question: String, calls: u64, usage: TokenUsage) -> Self {
        // The chat has the parts of the answer as one message, without the texts between them.
        let one_message = match answer {
            "" => NOT_PROCESSED,
            answer => answer,
        };
        Self {
            outcome: Outcome::Failed,
            response: String::new(),
            added: vec![Message::new(Role::Assistant, one_message)],
            after_question,
            is_refused: false,
            failure_reason: None,
            can_retry: false,
            is_partial: false,
            error: None,
            exit_reason: None,
            calls,
            usage,
        }
    }

    /// The text of the last event of the turn. It says when the request was not carried out.
    pub(super) fn closing_text(&self) -> String {
        if self.outcome == Outcome::Failed && self.failure_reason != Some(CUT) {
            format!("{}\n\n{NOT_PROCESSED}", self.response)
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

fn no_reply(route: Option<&Route>) -> String {
    let model = route.map_or("the model", |route| &route.model);
    format!(
        "⚠️ No reply: {model} didn't produce a reply this time, even after retries. Send `continue` to try \
         again, or switch models with /model."
    )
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

/// The code of a problem in Hermes, and what it means for the person.
fn explain(problem: &LlmError, route: Option<&Route>, attempts: u32) -> (&'static str, String) {
    const NEXT: &str = "Wait a minute and send /retry, or switch models with /model.";
    let provider = route.map_or("the model server", |route| &route.provider);
    let unavailable =
        |what: &str| format!("{provider} {what} — it looks temporarily unavailable. {NEXT}");
    match problem {
        LlmError::Refused { status, .. } => match status.as_u16() {
            401 | 403 => (
                "auth",
                format!(
                    "{provider} rejected your API key, so the model can't be reached. Update it in \
                     Settings → Providers, or run `hermes setup` in a terminal."
                ),
            ),
            429 => (
                "rate_limit",
                unavailable(&format!("rate-limited every one of {attempts} attempts")),
            ),
            503 | 529 => (
                "overloaded",
                unavailable(&format!(
                    "reported it was overloaded on all {attempts} attempts"
                )),
            ),
            500.. => (
                "server_error",
                unavailable(&format!(
                    "returned a server error on all {attempts} attempts"
                )),
            ),
            400 | 422 => (
                "format_error",
                format!(
                    "{provider} rejected this request as malformed, so the model didn't answer. Start a \
                     clean session with /new or switch models with /model; if it keeps happening, run \
                     `hermes doctor`."
                ),
            ),
            _ => (
                "unknown",
                format!(
                    "{provider} rejected the request and retrying won't help. Pick another model with \
                     /model."
                ),
            ),
        },
        LlmError::Unreachable(_) => (
            "timeout",
            unavailable(&format!(
                "didn't respond in time on any of {attempts} attempts"
            )),
        ),
        LlmError::Broken(_) => (
            "timeout",
            format!("The connection to {provider} ended before the answer was complete. {NEXT}"),
        ),
        LlmError::Reported(_) | LlmError::NotAnAnswer(_) => (
            "invalid_response",
            format!(
                "{provider} sent back an empty or broken reply {attempts} times — it is probably \
                 overloaded or rate-limiting you. {NEXT}"
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use reqwest::StatusCode;

    use super::*;

    const REPEATED: &str = "This repeated sentence is longer than thirty-two characters.";

    fn turn() -> Turn {
        let mut turn = Turn::new([Message::new(Role::User, "Write a report")]);
        turn.ask(Instant::now());
        turn
    }

    fn refusal(status: StatusCode) -> LlmError {
        LlmError::Refused {
            status,
            message: "no".to_owned(),
            retry_after: None,
            rejects_usage: false,
        }
    }

    fn broken() -> LlmError {
        LlmError::Broken("reset".to_owned())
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
    fn answer(turn: &mut Turn, text: &str, ending: Ending) -> ControlFlow<Stop, Next> {
        show(turn, text);
        let answered = Answered {
            text: text.to_owned(),
            ending,
            usage: None,
        };
        turn.add_answer(Ok(answered), &Route::example())
    }

    /// The turn asks for the next part. Returns the chat for the model and the limit.
    fn next_part(turn: &mut Turn, next: &ControlFlow<Stop, Next>) -> (Vec<Message>, Option<u32>) {
        assert!(
            matches!(next, ControlFlow::Continue(Next::GoOn)),
            "{next:?}"
        );
        turn.ask(Instant::now())
    }

    fn end(turn: Turn, next: ControlFlow<Stop, Next>) -> TurnEnd {
        match next {
            ControlFlow::Break(stop) => turn.end(stop, Some(&Route::example()), Instant::now()),
            ControlFlow::Continue(next) => panic!("the turn goes on: {next:?}"),
        }
    }

    fn texts(messages: &[Message]) -> Vec<&str> {
        messages.iter().map(|message| &*message.content).collect()
    }

    /// Hermes `run_conversation`, `check_api_response`, and `record_response_usage` keep one clock across retries.
    #[test]
    fn retries_keep_the_call_clock_for_usage() {
        use crate::gateway::{usage::ChatUsage, wire::StatusBar};

        for status in [StatusCode::TOO_MANY_REQUESTS, StatusCode::BAD_GATEWAY] {
            let start = Instant::now();
            let mut turn = Turn::new([Message::new(Role::User, "Hello?")]);
            turn.ask(start);
            let next = turn.add_answer(
                Err(LlmError::Refused {
                    status,
                    message: "busy".to_owned(),
                    retry_after: Some(Duration::from_secs(60)),
                    rejects_usage: false,
                }),
                &Route::example(),
            );
            assert!(
                matches!(next, ControlFlow::Continue(Next::Retry { after, .. }) if after == Duration::from_secs(60))
            );
            turn.ask(start + Duration::from_secs(60));
            let finished = start + Duration::from_secs(61);
            let elapsed = turn.waited(finished);
            assert_eq!(elapsed, Duration::from_secs(61));
            assert_eq!(turn.calls(), 1);

            let tokens = TokenUsage {
                completion_tokens: 610,
                ..TokenUsage::default()
            };
            let mut usage = ChatUsage::default();
            usage.start_turn();
            usage.add(Some(tokens), elapsed);
            let stats = usage.stats(None);
            let bar = serde_json::to_value(StatusBar::from(&stats)).unwrap();
            let stats = serde_json::to_value(stats).unwrap();
            assert_eq!(stats["avg_latency_s"], 61.0);
            assert_eq!(stats["tokens_per_s"], 10.0);
            assert_eq!(bar["avg_latency_s"], 61.0);
            assert_eq!(bar["avg_tps"], 10.0);
            let stop = turn.add_answer(
                Ok(Answered {
                    text: "Ready.".to_owned(),
                    ending: Ending::Finished,
                    usage: Some(tokens),
                }),
                &Route::example(),
            );
            let ControlFlow::Break(stop) = stop else {
                panic!("the answer did not finish")
            };
            assert_eq!(turn.end(stop, None, finished).outcome, Outcome::Completed);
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
            let next = turn.add_answer(Err(broken()), &Route::example());
            let is_retry = matches!(next, ControlFlow::Continue(Next::Retry { .. }));
            assert_eq!(is_retry, is_asked_again, "{next:?}");
        }
    }

    /// Hermes `handle_api_interrupt` reports time since `api_start_time`, including retry backoff.
    #[test]
    fn interrupting_a_retry_reports_the_whole_call_wait() {
        for retry_started in [false, true] {
            let start = Instant::now();
            let mut turn = Turn::new([Message::new(Role::User, "Hello?")]);
            turn.ask(start);
            let next = turn.add_answer(
                Err(refusal(StatusCode::TOO_MANY_REQUESTS)),
                &Route::example(),
            );
            assert!(matches!(next, ControlFlow::Continue(Next::Retry { .. })));
            if retry_started {
                turn.ask(start + Duration::from_secs(2));
            }
            let end = turn.end(Stop::Interrupted, None, start + Duration::from_secs(3));
            assert_eq!(
                end.response,
                "Operation interrupted: waiting for model response (3.0s elapsed)."
            );
        }
    }

    /// Hermes `run_conversation` sets a new `api_start_time` after continuation and empty-answer restarts.
    #[test]
    fn new_calls_reset_the_clock_after_cuts_and_empty_answers() {
        for ending in [Ending::CutAtLimit, Ending::BrokenOff, Ending::Finished] {
            let start = Instant::now();
            let mut turn = Turn::new([Message::new(Role::User, "Hello?")]);
            turn.ask(start);
            let next = answer(&mut turn, "", ending);
            assert!(matches!(next, ControlFlow::Continue(_)));
            assert_eq!(turn.calls(), 2);
            turn.ask(start + Duration::from_secs(60));
            assert_eq!(
                turn.waited(start + Duration::from_secs(61)),
                Duration::from_secs(1)
            );
            let next = turn.add_answer(Err(broken()), &Route::example());
            assert!(matches!(next, ControlFlow::Continue(Next::Retry { .. })));
            turn.ask(start + Duration::from_secs(62));
            assert_eq!(
                turn.waited(start + Duration::from_secs(63)),
                Duration::from_secs(3)
            );
            assert_eq!(turn.calls(), 2);
        }
    }

    #[test]
    fn only_a_problem_that_can_pass_is_tried_again() {
        let route = Route::example();
        let mut turn = turn();
        for seconds in [2, 4] {
            let next = turn.add_answer(Err(refusal(StatusCode::BAD_GATEWAY)), &route);
            let ControlFlow::Continue(Next::Retry { after, .. }) = next else {
                panic!("{next:?}");
            };
            assert_eq!(after, Duration::from_secs(seconds));
            turn.ask(Instant::now());
        }
        let next = turn.add_answer(Err(refusal(StatusCode::BAD_GATEWAY)), &route);
        let end = end(turn, next);
        assert!(end.response.contains("on all 3 attempts"));
        assert_eq!(
            (end.failure_reason, end.can_retry),
            (Some("server_error"), true)
        );
        assert_eq!(
            end.calls, 1,
            "Hermes counts a request that is repeated once"
        );
        assert_eq!(texts(&end.added), [NOT_PROCESSED]);
        assert!(end.closing_text().ends_with(NOT_PROCESSED));

        let mut turn = self::turn();
        let next = turn.add_answer(Err(refusal(StatusCode::BAD_REQUEST)), &route);
        assert!(matches!(next, ControlFlow::Break(Stop::Failed(_))));
    }

    #[test]
    fn an_empty_answer_is_asked_for_again_and_then_explained() {
        let mut turn = turn();
        for _ in 0..2 {
            let next = answer(&mut turn, " \n", Ending::Finished);
            assert!(matches!(next, ControlFlow::Continue(Next::Retry { .. })));
            turn.ask(Instant::now());
        }
        let next = answer(&mut turn, "", Ending::Finished);
        let end = end(turn, next);
        assert_eq!(end.outcome, Outcome::Completed);
        assert_eq!(end.failure_reason, Some("empty_response"));
        assert!(end.response.starts_with("⚠️ No reply: small didn't"));
        assert_eq!(texts(&end.added), [EMPTY_ANSWER]);
        assert_eq!(end.calls, 3);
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
                            turn.add_answer(
                                Err(refusal(StatusCode::TOO_MANY_REQUESTS)),
                                &Route::example(),
                            )
                        };
                        assert!(matches!(next, ControlFlow::Continue(Next::Retry { .. })));
                        let (retried, max_tokens) = turn.ask(Instant::now());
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
        assert_eq!(end.exit_reason, Some("text_response(finish_reason=stop)"));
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
        let next = [Message::new(Role::User, "Thanks")];
        let (chat, _) =
            Turn::new(question.into_iter().chain(end.added).chain(next)).ask(Instant::now());
        assert_eq!(
            texts(&chat),
            [
                &format!("Write a report\n\n{GO_ON_AFTER_LIMIT}"),
                "Right",
                "Thanks"
            ]
        );
    }

    /// The cases of `test_length_continuation_window_headroom.py` in Hermes.
    #[test]
    fn a_chat_that_fills_the_context_does_not_go_on() {
        let route = Route {
            context_length: Some(32_768),
            ..Route::example()
        };
        let cut = |prompt_tokens| {
            let mut turn = turn();
            let answered = Answered {
                text: "part 0 ".to_owned(),
                ending: Ending::CutAtLimit,
                usage: Some(usage(prompt_tokens)),
            };
            let next = turn.add_answer(Ok(answered), &route);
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
        let route = Route::example();
        let mut turn = turn();
        show(&mut turn, "Half ");
        let next = turn.add_answer(Err(broken()), &route);
        let (chat, _) = next_part(&mut turn, &next);
        assert_eq!(texts(&chat), ["Write a report", "Half", GO_ON_AFTER_BREAK]);
        let next = turn.add_answer(Err(refusal(StatusCode::UNAUTHORIZED)), &route);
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
        assert!(end.is_refused && end.added.is_empty() && end.after_question.is_empty());
    }

    #[test]
    fn a_stopped_turn_keeps_the_text_that_the_person_saw() {
        let mut turn = turn();
        show(&mut turn, "Half ");
        let end = turn.end(Stop::Interrupted, None, Instant::now());
        assert_eq!(
            (end.outcome, &*end.response),
            (Outcome::Interrupted, "Half")
        );
        assert_eq!(texts(&end.added), ["Half"]);

        let end = self::turn().end(Stop::Interrupted, None, Instant::now());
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
