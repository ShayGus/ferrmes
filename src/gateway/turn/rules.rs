//! What the settings say about the end of a turn, and what follows an answer without calls.
//!
//! Hermes: `agent/turn_final_response.py` and `agent/turn_finalizer.py`.

use std::{
    mem,
    ops::ControlFlow,
    path::{Path, PathBuf},
    time::Instant,
};

use ferrmes_storage::profile_option;
use ferrmes_tools::{
    ExitFacts, FinalAnswerRules, FinalAnswerSettings, NO_TURN_LIMIT, Next, SUMMARY_REQUEST,
    ThoughtsOnly, TurnAnswer, exit_explanation, explained_answer,
};
use serde_json::Value;

use super::{
    ANSWER_NOW, Added, Found, Incomplete, Life, Part, Round, Stop, Turn, TurnEnd, merge_for_send,
    unsaved_because,
};
use crate::gateway::{
    config::Route,
    llm::{Answered, Message, Role},
    reasoning::{Carriers, Thoughts},
    recovery::{EmptyAnswer, Step},
    repetition,
    thoughts::{self, without_thoughts},
};

/// Of the chat before the turn, the rules read only the last messages.
const READ_BEFORE_TURN: usize = 5;

pub(in crate::gateway) struct TurnRules {
    pub(in crate::gateway) answers: FinalAnswerRules,
    /// The most requests of a turn.
    pub(in crate::gateway) limit: i64,
    /// A person reads why a turn has no answer.
    pub(in crate::gateway) explains: bool,
    /// A person reads which edits of files failed.
    pub(in crate::gateway) names_failed_edits: bool,
}

impl Default for TurnRules {
    fn default() -> Self {
        Self {
            answers: FinalAnswerRules::new(FinalAnswerSettings::new(None, false, "", "")),
            limit: NO_TURN_LIMIT,
            explains: true,
            names_failed_edits: true,
        }
    }
}

/// The names in a text about a file that does not take the chat.
#[derive(Default)]
pub(in crate::gateway) struct Places {
    home: String,
    profile_option: String,
    database: String,
    backups: String,
}

impl Places {
    /// `shown_home` is the path of the home for a person.
    pub(in crate::gateway) fn of(profile: &str, home: &Path, shown_home: &str) -> Self {
        let shown = |path: PathBuf| path.to_string_lossy().into_owned();
        let of_profiles = home.parent().filter(|parent| parent.ends_with("profiles"));
        let root = of_profiles.and_then(Path::parent).unwrap_or(home);
        Self {
            home: shown_home.to_owned(),
            profile_option: profile_option(profile, Some(home)),
            database: shown(home.join("state.db")),
            backups: shown(root.join("backups")),
        }
    }
}

impl Turn {
    pub(in crate::gateway) fn set_rules(&mut self, rules: TurnRules, places: Places) {
        (self.rules, self.places) = (rules, places);
    }

    /// The note about edits that failed. It stands under the answer, but not in the chat.
    pub(in crate::gateway) fn set_failed_edits(&mut self, note: Option<String>) {
        self.failed_edits = note.filter(|_| self.rules.names_failed_edits);
    }

    /// The number of requests and their limit, if the turn needs one more than it can have.
    pub(in crate::gateway) fn is_out_of_requests(&self) -> Option<(i64, i64)> {
        let (calls, limit) = self.use_of_limit();
        (self.asked_at.is_none() && calls >= limit).then_some((calls, limit))
    }

    pub(in crate::gateway) fn use_of_limit(&self) -> (i64, i64) {
        let calls = i64::try_from(self.calls).unwrap_or(i64::MAX);
        (calls, self.rules.limit)
    }

    /// Starts the last request of a turn that used all others. It counts as none of them.
    pub(in crate::gateway) fn ask_for_summary(
        &mut self,
        now: Instant,
        carriers: Carriers,
    ) -> Vec<Message> {
        self.carriers = carriers;
        self.hint = None;
        self.shown.clear();
        self.asked_at = Some(now);
        let mut chat = self.messages();
        merge_for_send(&mut chat, Message::new(Role::User, SUMMARY_REQUEST));
        chat
    }

    /// All tools of a round ran. `text` is the one beside its calls.
    pub(in crate::gateway) fn after_tools(&mut self, text: &str, names: &[String]) {
        self.recovery.after_tools();
        self.rules
            .answers
            .after_tool_round(text, names.iter().map(String::as_str));
    }

    /// Without calls, the rules say whether the text of a complete answer ends the turn.
    pub(super) fn add_complete_answer(
        &mut self,
        mut answer: Answered,
        route: &Route,
        now: Instant,
    ) -> ControlFlow<Stop, Step> {
        self.log_answer(&answer, route, now);
        self.usage += answer.usage.unwrap_or_default();
        self.unsaved = answer.usage;
        let has_thoughts = !answer.thoughts.is_empty();
        let needs_text = !answer.calls.is_empty() && self.carriers.needs_text;
        let thoughts = mem::take(&mut answer.thoughts).into_thoughts(&answer.text, needs_text);
        let mut visible = without_thoughts(&answer.text).trim().to_owned();
        if !answer.calls.is_empty() {
            self.round = Some(Round {
                text: visible,
                calls: answer.calls,
                reason: answer.reason,
                thoughts,
            });
            return self.go_on_with(Step::RunTools);
        }
        let promoted = self.promoted(&answer, &thoughts, route);
        let is_promoted = promoted.is_some();
        if let Some(promoted) = promoted {
            without_thoughts(&promoted).trim().clone_into(&mut visible);
            answer.text = promoted;
        }
        if visible.is_empty()
            && let Some(seen) = self.recovered()
        {
            return ControlFlow::Break(Stop::Recovered(seen));
        }
        let reason = match &*answer.reason {
            "" => "stop",
            reason => reason,
        };
        let (rows, question) = self.rows();
        let of_rules = TurnAnswer {
            text: &visible,
            is_promoted,
            has_inline_thoughts: thoughts::has_mark(&answer.text),
            finish_reason: reason,
            is_part: !self.parts.is_empty(),
        };
        match self.rules.answers.after_answer(of_rules, &rows, question) {
            Next::Answer => {
                let text = if is_promoted { String::new() } else { visible };
                self.take_answer(&answer.text, text, reason, thoughts, is_promoted)
            }
            Next::Empty => {
                // A text that is not empty only repeats the summary of the chat, so the marks in it do not count.
                let has_marks = visible.is_empty() && thoughts::has_mark(&answer.text);
                let has_thoughts = has_thoughts || has_marks;
                self.after_no_text(&answer, reason, has_thoughts, thoughts, route)
            }
            Next::AskAgain { hint, note } => {
                self.recovery.say_later(note.to_owned());
                self.hint = Some(hint);
                self.go_on_with(Step::Ask)
            }
            Next::GoOn { nudge } => {
                self.recovery.end_empty_answers();
                let text = if is_promoted { "" } else { &visible };
                let row = Added::new(Role::Assistant, text, Some("incomplete"));
                self.added.push(Added {
                    for_model: is_promoted.then(|| answer.text.into()),
                    ..row.with_thoughts(thoughts)
                });
                self.added.push(Added::new(Role::User, nudge, None));
                if !is_promoted {
                    self.recovery.show_whole(visible);
                }
                self.go_on_with(Step::Ask)
            }
            Next::End(end) => {
                if let Some(line) = end.line {
                    self.recovery.show(line.to_owned());
                }
                let answer = end.is_answer.then(|| (reason.to_owned(), thoughts));
                ControlFlow::Break(Stop::Ended(end, answer))
            }
        }
    }

    /// The whole answer, if it came only among the thoughts.
    fn promoted(&self, answer: &Answered, thoughts: &Thoughts, route: &Route) -> Option<String> {
        if !answer.text.trim().is_empty() {
            return None;
        }
        let messages = self.counted_messages();
        let is_round = |message: &&Message| message.of_tools.contains_key("tool_calls");
        let thoughts = ThoughtsOnly {
            thoughts: thoughts.text.as_deref()?,
            finish_reason: match &*answer.reason {
                "" => "stop",
                reason => reason,
            },
            details: &thoughts.details,
            model: &route.model,
            provider: &route.provider,
            base_url: &route.base_url,
            configured: None,
            api_calls: usize::try_from(self.calls).unwrap_or(usize::MAX),
            tool_turns: messages.iter().filter(is_round).count(),
        };
        thoughts.promoted().map(str::to_owned)
    }

    fn go_on_with(&mut self, step: Step) -> ControlFlow<Stop, Step> {
        self.start_call();
        ControlFlow::Continue(step)
    }

    /// The text that a person saw of an answer without a text. Only the marks for thoughts make it incomplete.
    fn recovered(&mut self) -> Option<String> {
        let seen = without_thoughts(&self.shown).trim().to_owned();
        if seen.is_empty() {
            return None;
        }
        tracing::info!(
            target: "agent.conversation_loop",
            "Partial stream content delivered ({} chars) — using as final response",
            seen.chars().count()
        );
        let line = "↻ Stream interrupted — using delivered content as final response";
        self.recovery.show(line.to_owned());
        Some(seen)
    }

    /// The end of the chat, and the place of the question in it.
    fn rows(&self) -> (Vec<Value>, usize) {
        let chat = self.counted_messages();
        let before = self.asked.len().saturating_sub(READ_BEFORE_TURN);
        let rows = chat[before..].iter();
        let mut rows: Vec<_> = rows
            .map(|message| serde_json::to_value(message).unwrap_or_default())
            .collect();
        let question = self.asked.len().saturating_sub(before + 1);
        if let (Some(kind), Some(row)) = (self.question_kind, rows.get_mut(question)) {
            row["display_kind"] = kind.into();
        }
        (rows, question)
    }

    /// `text` is the last part of the answer, and `last` is its text for the chat.
    fn take_answer(
        &mut self,
        text: &str,
        last: String,
        reason: &str,
        thoughts: Thoughts,
        is_promoted: bool,
    ) -> ControlFlow<Stop, Step> {
        self.recovery.end_empty_answers();
        self.parts.push(Part {
            text: text.to_owned(),
            is_from_broken_stream: false,
        });
        let answer = self.text();
        if answer.chars().count() >= repetition::RUNAWAY_LENGTH && repetition::only_repeats(&answer)
        {
            return self.stop_incomplete(Incomplete::RepeatsItself(Found::InTheWholeAnswer));
        }
        let Some(dropped) = self.rules.answers.dropped_call(reason) else {
            return ControlFlow::Break(Stop::Answered {
                last,
                reason: reason.to_owned(),
                thoughts,
                is_promoted,
            });
        };
        self.recovery.show(dropped.line);
        self.parts.clear();
        self.cuts = 0;
        for part in &mut self.added {
            part.is_part_no_more();
        }
        let answer = Added {
            finish_reason: Some(reason.to_owned().into()),
            ..Added::new(Role::Assistant, &last, None).with_thoughts(thoughts)
        };
        for message in [answer, Added::new(Role::User, dropped.nudge, None)] {
            self.added.push(Added {
                life: Life::ThisTurn,
                ..message
            });
        }
        self.go_on_with(Step::Ask)
    }

    fn after_no_text(
        &mut self,
        answer: &Answered,
        reason: &str,
        has_thoughts: bool,
        thoughts: Thoughts,
        route: &Route,
    ) -> ControlFlow<Stop, Step> {
        let tokens = answer.usage.filter(|usage| usage.prompt_tokens > 0);
        let answer = EmptyAnswer {
            reason: reason.to_owned(),
            has_thoughts,
            has_tokens: tokens
                .map(|usage| usage.completion_tokens > 0 || usage.reasoning_tokens > 0),
        };
        let Some((step, reminds)) = self.recovery.after_empty_answer(answer, route) else {
            return ControlFlow::Break(Stop::Empty(reason.to_owned(), thoughts));
        };
        self.hint = reminds.then_some(ANSWER_NOW);
        self.go_on_with(step)
    }

    /// Adds what a person has to know about the end. The chat keeps the answer without it.
    pub(super) fn explain(&self, end: &mut TurnEnd, route: Option<&Route>, storage_cause: &str) {
        if let Some(note) = &self.failed_edits
            && !end.response.is_empty()
        {
            end.response = format!("{}\n\n{note}", end.response.trim_end());
        }
        if !self.rules.explains {
            return;
        }
        let reason = end.exit_reason.as_deref().unwrap_or_default();
        let facts = self.facts(route, storage_cause);
        if let Some(text) = explained_answer(&end.response, reason, &facts) {
            end.response = text;
        }
    }

    /// The file did not take a message of the turn, so the turn ends.
    pub(super) fn unsaved_end(
        &self,
        end: TurnEnd,
        cause: &'static str,
        after_tools: bool,
        route: Option<&Route>,
    ) -> TurnEnd {
        const REASON: &str = "session_persistence_failed";
        let text = || exit_explanation(REASON, &self.facts(route, cause));
        let response = after_tools.then(text).flatten();
        let mut end = TurnEnd {
            failure_reason: Some(unsaved_because(cause)),
            exit_reason: Some(REASON.into()),
            response: response.unwrap_or_default(),
            ..end
        };
        self.explain(&mut end, route, cause);
        let error = if !end.response.is_empty() {
            Some(end.response.clone())
        } else if self.may_have_acted {
            text()
        } else {
            Some(format!(
                "session storage could not be written — check the state database health (`ferrmes {}doctor`), then \
                 send your message again",
                self.places.profile_option
            ))
        };
        TurnEnd {
            error,
            is_unsaved_after_tools: self.may_have_acted,
            ..end
        }
    }

    fn facts<'a>(&'a self, route: Option<&'a Route>, storage_cause: &'a str) -> ExitFacts<'a> {
        let Places {
            home,
            profile_option,
            database,
            backups,
        } = &self.places;
        ExitFacts {
            model: route.map_or("", |route| &route.model),
            storage_cause,
            tools_may_have_run: self.may_have_acted,
            home,
            profile_option,
            database,
            backups,
        }
    }
}
