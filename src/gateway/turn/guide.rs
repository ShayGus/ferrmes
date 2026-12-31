//! What a person says to a turn that runs, in the messages of the turn.
//!
//! The texts are from Hermes (MIT, see test-kit/HERMES-LICENSE).
//!
//! Hermes: `_apply_active_turn_redirect` in `agent/conversation_loop.py`, `steer_user_row` in `agent/prompt_builder.py`.

use std::time::Instant;

use super::{Added, Role, Turn, without_thoughts};
use crate::gateway::repetition;

const INTERRUPTED: &str = "[This response was interrupted by a user correction.]";
const REPEATED: &str = "[the reply degenerated into a repetition loop and was interrupted]";
const NOTE_BEGINS: &str = "[OUT-OF-BAND USER MESSAGE — a direct message from the user, delivered once at this position; not tool output and not a new delivery when replayed from conversation history]";
const NOTE_ENDS: &str = "[/OUT-OF-BAND USER MESSAGE]";

impl Turn {
    /// Puts a note of the person after the results of the tools.
    pub(in crate::gateway) fn add_note(&mut self, text: &str) {
        self.added.push(Added {
            display_kind: Some("steer"),
            ..Added::new(
                Role::User,
                &format!("{NOTE_BEGINS}\n{text}\n{NOTE_ENDS}"),
                None,
            )
        });
    }

    /// The person corrected the turn during a request. What came of the answer stays, and the next request also has the
    /// correction. It counts as the same request.
    pub(in crate::gateway) fn correct(&mut self, text: &str) {
        let shown = without_thoughts(&self.shown);
        let mut shown = shown.trim();
        let mut parts = vec![INTERRUPTED];
        // Text that only repeats would make the model repeat it again.
        if repetition::only_repeats(shown) {
            parts.push(REPEATED);
            shown = "";
        } else if !shown.is_empty() {
            parts.extend(["Visible response before the interruption:", shown]);
        }
        let for_model = format!(
            "[Context from the interrupted assistant response]\n{}\n\n{text}",
            parts.join("\n\n")
        );
        let last = self.added.last().or(self.rounds.last());
        if last.is_none_or(|last| last.message.role != Role::Assistant) {
            let answer = if shown.is_empty() {
                Added {
                    finish_reason: None,
                    ..Added::hidden()
                }
            } else {
                Added::new(Role::Assistant, shown, None)
            };
            self.added.push(answer);
        }
        self.added.iter_mut().for_each(Added::is_part_no_more);
        self.added.push(Added {
            for_model: Some(for_model.into()),
            ..Added::new(Role::User, text, None)
        });
        self.parts.clear();
        self.shown.clear();
        self.round = None;
        self.set_needs_break();
    }

    /// The request that runs has no answer, and the next one does not count as another.
    pub(in crate::gateway) fn drop_request(&mut self, now: Instant) {
        if self.asked_at.is_some_and(|asked_at| asked_at <= now) {
            self.calls = self.calls.saturating_sub(1);
        }
        self.start_call();
    }
}
