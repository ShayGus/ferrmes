//! The end of a turn that used all its requests: the model sums up what it did.
//!
//! Hermes: `handle_max_iterations` in `agent/chat_completion_helpers.py`.

use std::{sync::Arc, time::Instant};

use ferrmes_tools::{limit_notices, limit_summary, without_limit_summary};

use super::{AnswerPart, Session, to_body, waiting::Waits};
use crate::gateway::{
    config::Route,
    llm::{AnswerForm, LlmClient, Question},
    turn::{Stop, Turn},
};

impl Session {
    /// The number of requests of the running turn and their limit, if the turn needs one more than it can have.
    pub(super) fn is_out_of_requests(&self) -> Option<(i64, i64)> {
        self.with_turn(|turn| turn.is_out_of_requests()).flatten()
    }

    pub(super) async fn sum_up(
        &self,
        (calls, limit): (i64, i64),
        llm: &LlmClient,
        route: &Route,
    ) -> Stop {
        let [line, printed] = limit_notices(calls, limit);
        self.tell(&line);
        self.print(&printed);
        let Some(question) = self.last_question(route) else {
            return Stop::Interrupted;
        };
        let on_part = |part: AnswerPart<'_>| {
            if matches!(part, AnswerPart::Began(_)) {
                self.add_part(part);
            }
        };
        let mut is_retry = false;
        loop {
            let body = match to_body(&question, route) {
                std::ops::ControlFlow::Continue(body) => body,
                std::ops::ControlFlow::Break(stop) => return stop,
            };
            let request = llm.whole_answer(route, body, on_part);
            let answer = match self.wait(Waits::of(route, false), request).await {
                Ok(answer) => answer,
                Err(problem) => {
                    return Stop::OutOfRequests(summary_failure(limit, &problem));
                }
            };
            let summary = limit_summary(&answer.text, !answer.calls.is_empty(), is_retry);
            if let Some(summary) = summary {
                return Stop::OutOfRequests(summary);
            }
            is_retry = true;
        }
    }

    fn last_question(&self, route: &Route) -> Option<Question> {
        self.change_text(Turn::end_filter);
        let mut state = self.state();
        let thinking = state.refused.thinking_for(Some(route), false);
        let carriers = state.refused.carriers_for(route).for_summary();
        let running = state.running.as_mut()?;
        running.heard = tokio::time::Instant::now();
        Some(Question {
            system: running.system.clone(),
            messages: running.turn.ask_for_summary(Instant::now(), carriers),
            tools: Arc::clone(&running.tools),
            max_tokens: None,
            thinking,
            carriers,
            form: AnswerForm::Whole,
        })
    }
}

fn summary_failure(limit: i64, problem: &crate::gateway::llm::LlmError) -> String {
    without_limit_summary(limit, &problem.log_message())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gateway::llm::LlmError;

    #[test]
    fn summary_failure_logs_hermes_offline_text() {
        let error = LlmError::Unanswered {
            reason: LlmError::NO_NETWORK_USER,
            was_connected: false,
            is_timeout: false,
        };
        let (_reply, logged) = crate::gateway::capture_logs(|| summary_failure(5, &error));
        assert!(
            logged.contains(
                "Failed to get summary response: Hermes can't reach the model provider. You may be offline. Check your internet connection and try again."
            ),
            "{logged}"
        );
        assert!(
            !logged.contains("ferrmes can't reach the model provider"),
            "{logged}"
        );
    }
}
