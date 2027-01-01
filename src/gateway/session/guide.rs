//! What a person says to the turn that runs, without a new turn.
//!
//! Hermes: `steer`, `redirect` and `_settle_turn_end_steer` in `agent/interrupt_control.py`, and
//! `begin_iteration` in `agent/turn_iteration_prep.py`.

use std::{mem, sync::Arc, time::Instant};

use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use super::{Session, Step, log_unsaved};

/// What the turn does now, for a correction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Stage {
    #[default]
    Between,
    /// The model answers.
    Asks,
    /// The answer is whole, and the file gets it.
    HasAnswer,
    RunsTools,
}

/// What the person said to the turn, and the turn did not take yet.
#[derive(Default)]
pub(super) struct Guide {
    stage: Stage,
    /// They wait for the results of the tools.
    notes: Vec<String>,
    /// They end the request that runs.
    corrections: Vec<String>,
    corrected: Arc<Notify>,
    /// How many requests in a row a correction ended.
    restarts: u32,
}

impl Guide {
    /// `notes`: what the turn before did not take.
    pub(super) fn with(notes: Vec<String>) -> Self {
        Self {
            notes,
            ..Self::default()
        }
    }

    /// What the turn did not take before its end.
    pub(super) fn rest(&mut self) -> Option<String> {
        let mut rest = mem::take(&mut self.notes);
        rest.append(&mut self.corrections);
        (!rest.is_empty()).then(|| rest.join("\n"))
    }
}

impl Session {
    /// Adds a text to the turn after its next results of tools. Returns false if no turn runs, or if the text is empty.
    pub(in crate::gateway) fn steer(&self, text: &str) -> bool {
        let text = text.trim();
        let mut state = self.state();
        let Some(running) = state.running.as_mut().filter(|_| !text.is_empty()) else {
            return false;
        };
        running.guide.notes.push(text.to_owned());
        true
    }

    /// Changes what the turn works on. During a request, the model stops and answers again with the text. Tools that run
    /// go on, and the model gets the text with their results. Returns false if the turn cannot take the text now.
    pub(in crate::gateway) fn redirect(&self, text: &str) -> bool {
        let text = text.trim();
        let mut state = self.state();
        let Some(running) = state.running.as_mut().filter(|_| !text.is_empty()) else {
            return false;
        };
        let guide = &mut running.guide;
        match guide.stage {
            Stage::RunsTools => guide.notes.push(text.to_owned()),
            Stage::Asks if !running.cancel.is_cancelled() => {
                guide.corrections.push(text.to_owned());
                guide.corrected.notify_one();
            }
            Stage::Asks | Stage::HasAnswer | Stage::Between => return false,
        }
        true
    }

    pub(super) fn set_stage(&self, now: Step) {
        let stage = match now {
            Step::Ask | Step::AskForTheWholeAnswer if self.is_out_of_requests().is_none() => {
                Stage::Asks
            }
            Step::RunTools => Stage::RunsTools,
            _ => Stage::Between,
        };
        self.with_guide(|guide| guide.stage = stage);
    }

    fn with_guide<T>(&self, change: impl FnOnce(&mut Guide) -> T) -> Option<T> {
        let mut state = self.state();
        Some(change(&mut state.running.as_mut()?.guide))
    }

    /// Waits until a stop ends the work of the turn. It comes too late for a whole answer that the file gets now.
    pub(super) async fn is_stopped(&self, cancel: &CancellationToken) {
        cancel.cancelled().await;
        if self.with_guide(|guide| guide.stage == Stage::HasAnswer) == Some(true) {
            std::future::pending::<()>().await;
        }
    }

    /// Waits until a correction ends the request that runs.
    pub(super) async fn is_corrected(&self) {
        let Some(corrected) = self.with_guide(|guide| Arc::clone(&guide.corrected)) else {
            return std::future::pending().await;
        };
        // An older correction can have left its call.
        while !self.has_correction() {
            corrected.notified().await;
        }
    }

    pub(super) fn has_correction(&self) -> bool {
        self.with_guide(|guide| !guide.corrections.is_empty())
            .unwrap_or_default()
    }

    /// Ends the request that runs for a correction. Returns false if this happened too often without an answer between.
    pub(super) fn restart_request(&self, most: u32) -> bool {
        self.with_turn(|turn| turn.drop_request(Instant::now()));
        let restarts = self.with_guide(|guide| {
            guide.stage = Stage::Between;
            guide.restarts += 1;
            guide.restarts
        });
        let may_go_on = restarts.is_some_and(|restarts| restarts <= most);
        if !may_go_on {
            // The text is from Hermes (MIT, see test-kit/HERMES-LICENSE).
            tracing::warn!(
                target: "agent.conversation_loop",
                "Redirected-message restart limit ({most}) exceeded; ending turn instead of refunding the iteration budget indefinitely."
            );
        }
        may_go_on
    }

    /// From here on, a correction ends the request that starts.
    pub(super) fn starts_request(&self) {
        self.with_guide(|guide| guide.stage = Stage::Asks);
    }

    /// The model server answered, so a later correction cannot end this request. `None`: a correction came before the
    /// answer, and the answer is old.
    pub(super) fn answer_in_time<T, E>(&self, answered: Result<T, E>) -> Option<Result<T, E>> {
        let is_old = self.with_guide(|guide| {
            guide.stage = Stage::Between;
            let is_old = !guide.corrections.is_empty();
            if !is_old && answered.is_ok() {
                guide.stage = Stage::HasAnswer;
                guide.restarts = 0;
            }
            is_old
        });
        (!is_old.unwrap_or_default()).then_some(answered)
    }

    /// Puts what the person said into the chat before the next request.
    pub(super) async fn take_guide(&self) {
        let is_changed = {
            let mut state = self.state();
            let Some(running) = &mut state.running else {
                return;
            };
            let (turn, guide) = (&mut running.turn, &mut running.guide);
            // Only results of tools can have a note after them. Else it waits.
            let notes = if turn.ends_with_result() {
                mem::take(&mut guide.notes)
            } else {
                Vec::new()
            };
            if !notes.is_empty() {
                turn.add_note(&notes.join("\n"));
            }
            let corrections = mem::take(&mut guide.corrections);
            if !corrections.is_empty() {
                turn.correct(&corrections.join("\n\n[Additional user correction]\n"));
            }
            !(notes.is_empty() && corrections.is_empty())
        };
        if is_changed && let Err(problem) = self.save_parts().await {
            log_unsaved(&problem);
        }
    }
}
