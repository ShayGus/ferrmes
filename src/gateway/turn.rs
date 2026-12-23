//! How one turn ends: the text for the person, the text for the chat, and the reason.

use std::{ops::ControlFlow, time::Duration};

use super::{
    config::Route,
    ids::random_hex,
    llm::{Ending, LlmError, Message, Role, TokenUsage},
    wire::Outcome,
};

/// Ends the text of a failed turn. The text is from Hermes (MIT, see test-kit/HERMES-LICENSE).
const NOT_PROCESSED: &str =
    "Your request was not processed. Send it again if you still want me to carry it out.";
/// Stands in the chat for an answer without text, as in Hermes.
const EMPTY_ANSWER: &str = "(empty)";
const CUT_AT_LIMIT: &str =
    "The model reached its limit for one answer, so the answer is not complete.";

/// The turn that runs now.
pub(super) struct Turn {
    id: String,
    /// The answer so far.
    text: String,
    text_utf16: usize,
    calls: u64,
    usage: TokenUsage,
}

/// Why a turn ended.
#[derive(Debug)]
pub(super) enum Stop {
    Answered(Ending),
    /// The model gave no text, also after more requests.
    Empty,
    Failed(LlmError),
    /// The settings name no model server that this port can use.
    NoRoute(String),
    Interrupted,
}

/// The end of a turn as the clients see it.
pub(super) struct TurnEnd {
    pub(super) outcome: Outcome,
    /// The text for the person.
    pub(super) response: String,
    /// The text for the chat, so that the model knows it in the next turn.
    pub(super) added: Message,
    pub(super) failure_reason: Option<&'static str>,
    pub(super) can_retry: bool,
    /// Whether the person sees a part of an answer that is not complete.
    pub(super) is_partial: bool,
    pub(super) error: Option<String>,
    pub(super) exit_reason: &'static str,
    pub(super) calls: u64,
    pub(super) usage: TokenUsage,
}

impl Turn {
    pub(super) fn new() -> Self {
        Self {
            id: random_hex(),
            text: String::new(),
            text_utf16: 0,
            calls: 0,
            usage: TokenUsage::default(),
        }
    }

    pub(super) fn id(&self) -> &str {
        &self.id
    }

    /// Adds a part of the answer. Returns the length of the text before it, in UTF-16 units.
    ///
    /// Hermes counts in these units because some of its clients are JavaScript programs.
    pub(super) fn add_text(&mut self, part: &str) -> usize {
        let offset = self.text_utf16;
        self.text.push_str(part);
        self.text_utf16 += part.encode_utf16().count();
        offset
    }

    /// Adds one request to the turn, and decides if the turn stops or sends the request again.
    ///
    /// A request is not sent again when the person already sees a part of the answer.
    pub(super) fn add_call(
        &mut self,
        answered: Result<(Ending, TokenUsage), LlmError>,
        is_last: bool,
    ) -> ControlFlow<Stop, Retry> {
        self.calls += 1;
        match answered {
            Ok((ending, usage)) => {
                self.usage += usage;
                if !self.text.is_empty() {
                    ControlFlow::Break(Stop::Answered(ending))
                } else if is_last {
                    ControlFlow::Break(Stop::Empty)
                } else {
                    ControlFlow::Continue(Retry {
                        problem: "the answer was empty".to_owned(),
                        after: None,
                    })
                }
            }
            Err(error) if is_last || !error.can_retry() || !self.text.is_empty() => {
                ControlFlow::Break(Stop::Failed(error))
            }
            Err(error) => ControlFlow::Continue(Retry {
                problem: error.to_string(),
                after: error.retry_after(),
            }),
        }
    }

    pub(super) fn end(self, stop: Stop, route: Option<&Route>) -> TurnEnd {
        let has_text = !self.text.is_empty();
        let with_note = |note: &str| {
            if has_text {
                format!("{}\n\n{note}", self.text)
            } else {
                note.to_owned()
            }
        };
        let added = |otherwise: &str| Message {
            role: Role::Assistant,
            content: if has_text {
                self.text.as_str()
            } else {
                otherwise
            }
            .into(),
        };
        let end = TurnEnd {
            outcome: Outcome::Failed,
            response: String::new(),
            added: added(NOT_PROCESSED),
            failure_reason: None,
            can_retry: false,
            is_partial: has_text,
            error: None,
            exit_reason: "api_error",
            calls: self.calls,
            usage: self.usage,
        };
        match stop {
            Stop::Answered(Ending::Finished) => TurnEnd {
                outcome: Outcome::Completed,
                is_partial: false,
                exit_reason: "text_response(finish_reason=stop)",
                response: self.text,
                ..end
            },
            Stop::Answered(Ending::CutAtLimit) => TurnEnd {
                response: with_note(CUT_AT_LIMIT),
                failure_reason: Some("truncated"),
                can_retry: true,
                error: Some(CUT_AT_LIMIT.to_owned()),
                exit_reason: "text_response(finish_reason=length)",
                ..end
            },
            Stop::Empty => TurnEnd {
                outcome: Outcome::Completed,
                // The text is from Hermes (MIT, see test-kit/HERMES-LICENSE).
                response: format!(
                    "⚠️ No reply: {} didn't produce a reply this time, even after retries. Send \
                     `continue` to try again, or switch models with /model.",
                    route.map_or("the model", |route| &route.model)
                ),
                added: added(EMPTY_ANSWER),
                failure_reason: Some("empty_response"),
                can_retry: true,
                exit_reason: "empty_response_exhausted",
                ..end
            },
            Stop::Failed(problem) => {
                let (reason, explanation) = explain(&problem, route, self.calls);
                TurnEnd {
                    response: with_note(&format!("{explanation}\n\nProvider said: {problem}")),
                    failure_reason: Some(reason),
                    can_retry: problem.can_retry(),
                    error: Some(problem.to_string()),
                    ..end
                }
            }
            Stop::NoRoute(problem) => TurnEnd {
                response: format!("This chat cannot ask a model: {problem}."),
                failure_reason: Some("configuration"),
                error: Some(problem),
                exit_reason: "configuration_error",
                ..end
            },
            Stop::Interrupted => TurnEnd {
                outcome: Outcome::Cancelled,
                response: with_note("Operation interrupted."),
                exit_reason: "interrupted",
                ..end
            },
        }
    }
}

impl TurnEnd {
    /// The text of the last event of the turn. It says when the request did not reach the model.
    pub(super) fn closing_text(&self) -> String {
        if self.outcome == Outcome::Failed && &*self.added.content == NOT_PROCESSED {
            format!("{}\n\n{NOT_PROCESSED}", self.response)
        } else {
            self.response.clone()
        }
    }
}

/// The reason to send a request again.
#[derive(Debug)]
pub(super) struct Retry {
    pub(super) problem: String,
    /// The pause that the model server asked for.
    pub(super) after: Option<Duration>,
}

/// The code of a problem in Hermes, and what it means for the person.
///
/// Most of the texts are from Hermes (MIT, see test-kit/HERMES-LICENSE).
fn explain(problem: &LlmError, route: Option<&Route>, calls: u64) -> (&'static str, String) {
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
                unavailable(&format!("rate-limited every one of {calls} attempts")),
            ),
            503 | 529 => (
                "overloaded",
                unavailable(&format!(
                    "reported it was overloaded on all {calls} attempts"
                )),
            ),
            500.. => (
                "server_error",
                unavailable(&format!("returned a server error on all {calls} attempts")),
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
                "didn't respond in time on any of {calls} attempts"
            )),
        ),
        LlmError::Broken(_) => (
            "timeout",
            format!("The connection to {provider} ended before the answer was complete. {NEXT}"),
        ),
        LlmError::Reported(_) | LlmError::NotAnAnswer(_) => (
            "invalid_response",
            format!(
                "{provider} sent back an empty or broken reply {calls} times — it is probably \
                 overloaded or rate-limiting you. {NEXT}"
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::StatusCode;

    fn usage(prompt_tokens: u64) -> TokenUsage {
        TokenUsage {
            prompt_tokens,
            ..TokenUsage::default()
        }
    }

    fn refused(status: StatusCode) -> LlmError {
        LlmError::Refused {
            status,
            message: "no".to_owned(),
            retry_after: None,
        }
    }

    #[test]
    fn only_a_problem_that_can_pass_is_tried_again() {
        let mut turn = Turn::new();
        let retry = turn.add_call(Err(refused(StatusCode::BAD_GATEWAY)), false);
        assert!(matches!(
            retry,
            ControlFlow::Continue(Retry { after: None, .. })
        ));
        let last = turn.add_call(Err(refused(StatusCode::BAD_GATEWAY)), true);
        assert!(matches!(last, ControlFlow::Break(Stop::Failed(_))));
        let refusal = turn.add_call(Err(refused(StatusCode::BAD_REQUEST)), false);
        assert!(matches!(refusal, ControlFlow::Break(Stop::Failed(_))));
    }

    #[test]
    fn a_question_is_not_sent_again_after_a_part_of_the_answer() {
        let mut turn = Turn::new();
        turn.add_text("Half");
        let broken = LlmError::Broken("reset".to_owned());
        assert!(matches!(
            turn.add_call(Err(broken), false),
            ControlFlow::Break(Stop::Failed(_))
        ));
    }

    #[test]
    fn an_empty_answer_is_asked_for_again_and_then_explained() {
        let mut turn = Turn::new();
        let empty = || Ok((Ending::Finished, usage(100)));
        assert!(matches!(
            turn.add_call(empty(), false),
            ControlFlow::Continue(_)
        ));
        let ControlFlow::Break(stop) = turn.add_call(empty(), true) else {
            panic!("the last request ends the turn");
        };
        let end = turn.end(stop, None);
        assert_eq!(end.outcome, Outcome::Completed);
        assert_eq!(end.failure_reason, Some("empty_response"));
        assert!(end.response.starts_with("⚠️ No reply"));
        assert_eq!(&*end.added.content, EMPTY_ANSWER);
        assert_eq!((end.calls, end.usage), (2, usage(200)));
    }

    #[test]
    fn an_answer_that_reached_the_limit_is_kept_and_marked() {
        let mut turn = Turn::new();
        turn.add_text("Long");
        let ControlFlow::Break(stop) = turn.add_call(Ok((Ending::CutAtLimit, usage(1))), false)
        else {
            panic!("an answer with text ends the turn");
        };
        let end = turn.end(stop, None);
        assert_eq!((end.outcome, end.is_partial), (Outcome::Failed, true));
        assert_eq!(end.response, format!("Long\n\n{CUT_AT_LIMIT}"));
        assert_eq!(&*end.added.content, "Long");
        assert_eq!(end.closing_text(), end.response);
    }

    #[test]
    fn a_turn_without_an_answer_says_that_the_request_was_not_processed() {
        let mut turn = Turn::new();
        turn.calls = 3;
        let end = turn.end(Stop::Failed(refused(StatusCode::SERVICE_UNAVAILABLE)), None);
        assert_eq!(end.failure_reason, Some("overloaded"));
        assert!(end.response.contains("on all 3 attempts"));
        assert!(end.can_retry);
        assert_eq!(&*end.added.content, NOT_PROCESSED);
        assert!(end.closing_text().ends_with(NOT_PROCESSED));
    }
}
