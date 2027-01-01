//! Compares the answer of the model with what grew in the chat, so that the chat gets all of it, and once.
//!
//! Ported from `gateway/run_turn.py` and `gateway/run_turn_final_reconcile.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use std::time::Duration;

use ferrmes_channels::{Recipient, SendError, SendResult};
use ferrmes_storage::deliveries::{
    FLOOD_RETRY_DEFAULT_SECONDS, flood_wait_seconds, is_flood_error,
};
use tokio::time::sleep;
use tracing::{info, warn};

use super::connection::Connection;
use crate::gateway::stream_consumer::StreamOutcome;

const RUN: &str = "gateway.run";
/// The longest time that the chat app can ask for before the answer goes out as a new message.
const LONGEST_WAIT: Duration = Duration::from_secs(60);
/// The chat app counts from its own clock.
const SLACK: Duration = Duration::from_secs(1);
const MOST_WAITS: usize = 2;

pub(super) struct Check<'c, F> {
    pub(super) channel: &'c Connection,
    pub(super) to: &'c Recipient,
    pub(super) route: &'c str,
    pub(super) is_current: &'c F,
    /// The text grew word by word.
    pub(super) took_parts: bool,
}

/// How the change of a message ended.
enum Edited {
    Done,
    /// A newer turn or `/stop` came, so nobody wants this answer.
    Replaced,
    Failed(String),
}

impl<F: Fn() -> bool> Check<'_, F> {
    /// Whether the chat has the whole answer. A message that has only a part of it gets the rest here.
    pub(super) async fn has_arrived(
        &self,
        outcome: &StreamOutcome,
        answer: &str,
        cleaned: &str,
    ) -> bool {
        let route = self.route;
        let matches = outcome.delivered_final_matches(answer);
        let is_stale = matches == Some(false);
        let streamed = if outcome.final_response_sent {
            !is_stale
        } else {
            outcome.has_durably_delivered_text(answer)
        };
        let has_content = outcome.final_content_delivered && !is_stale;
        if streamed || has_content {
            info!(
                target: RUN,
                "Suppressing normal final send for session {route}: final delivery already confirmed (streamed={} previewed=False content_delivered={}).",
                word(streamed),
                word(has_content)
            );
            return true;
        }
        if is_stale && outcome.final_content_delivered {
            return self.replace_stale(outcome, cleaned).await;
        }
        if let Some(id) = outcome.own_preview() {
            return match self.edit(id, &outcome.for_display(cleaned)).await {
                Edited::Done => {
                    info!(target: RUN, "Finished streamed preview {id} in place for session {route} (final not confirmed).");
                    true
                }
                Edited::Replaced => true,
                Edited::Failed(problem) => {
                    warn!(target: RUN, "Unconfirmed-final preview edit failed for session {route} ({problem}); sending normally.");
                    false
                }
            };
        }
        if self.took_parts {
            warn!(
                target: RUN,
                "Normal final-send NOT suppressed despite active stream consumer for session {route}: streamed={} previewed=False content_delivered={} transformed=False final_len={} — possible duplicate send (see wecom ack-timeout RCA).",
                word(outcome.final_response_sent),
                word(outcome.final_content_delivered),
                answer.chars().count()
            );
        }
        false
    }

    /// The chat has another end than the answer, for example the text before a last change of it.
    async fn replace_stale(&self, outcome: &StreamOutcome, cleaned: &str) -> bool {
        let route = self.route;
        if outcome.is_split() {
            info!(target: RUN, "Stale streamed finalize detected for session {route} on a multi-message split; skipping the in-place reconciliation edit and delivering the complete response via normal final send (#78541).");
            return false;
        }
        let Some(id) = outcome.editable_message() else {
            info!(target: RUN, "Stale streamed finalize detected for session {route} with no editable message; delivering complete response via normal final send (#71643).");
            return false;
        };
        match self.edit(id, &outcome.for_display(cleaned)).await {
            Edited::Done => {
                info!(target: RUN, "Reconciled stale streamed finalize for session {route}: edited message {id} with the complete response (#71643).");
                true
            }
            Edited::Replaced => true,
            Edited::Failed(problem) => {
                warn!(target: RUN, "Stale-finalize reconciliation edit failed for session {route} ({problem}); sending complete response via normal final send.");
                false
            }
        }
    }

    /// `edit_preview_to_final`.
    async fn edit(&self, id: &str, text: &str) -> Edited {
        if !(self.is_current)() {
            return Edited::Replaced;
        }
        let mut result: SendResult = self.channel.edit_message(self.to, id, text, true).await;
        for _ in 0..MOST_WAITS {
            let Err(problem) = &result else {
                return Edited::Done;
            };
            let Some(wait) = flood_wait(problem).filter(|wait| *wait <= LONGEST_WAIT) else {
                break;
            };
            info!(target: RUN, "Streamed preview {id}: final edit flood-refused, retrying in {:.0}s", wait.as_secs_f64());
            sleep(wait + SLACK).await;
            if !(self.is_current)() {
                info!(target: RUN, "Streamed preview {id}: turn no longer current after the flood wait; not finishing it");
                return Edited::Replaced;
            }
            let has_a_part = problem
                .raw_response
                .as_ref()
                .is_some_and(|raw| raw["partial_overflow"] == true);
            result = if has_a_part {
                match self.channel.resume_partial_send(self.to, problem).await {
                    Some(resumed) => resumed,
                    None => break,
                }
            } else {
                self.channel.edit_message(self.to, id, text, true).await
            };
        }
        match result {
            Ok(_) => Edited::Done,
            Err(problem) => Edited::Failed(problem.text),
        }
    }
}

fn flood_wait(problem: &SendError) -> Option<Duration> {
    if !is_flood_error(Some(&problem.text)) {
        return None;
    }
    if let Some(wait) = problem.retry_after.filter(|wait| !wait.is_zero()) {
        return Some(wait);
    }
    let seconds = flood_wait_seconds(Some(&problem.text), FLOOD_RETRY_DEFAULT_SECONDS);
    Duration::try_from_secs_f64(seconds).ok()
}

const fn word(is_true: bool) -> &'static str {
    if is_true { "True" } else { "False" }
}
