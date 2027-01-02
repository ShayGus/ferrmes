//! What a tap on a button of a card does. The id of a button names the card, and the channel knows the rest.

use serde_json::Value;
use tracing::{info, warn};

use super::{
    Account, LOG, open,
    value::{WrongForm, get, text, word},
};
use crate::{
    ApprovalAnswer,
    python::{parse_int, str_repr, truth},
};

/// The button or the row that the person chose (`_interactive_inner`).
pub(super) fn chosen(message: &Value) -> Result<&Value, WrongForm> {
    let interactive = get(message, "interactive")?;
    let button = get(interactive, "button_reply")?;
    if truth(button) {
        return Ok(button);
    }
    get(interactive, "list_reply")
}

impl Account {
    /// Gives a tap to whoever waits for it. `false`: nobody does, so the words on the button are a message.
    pub(super) async fn take_tap(&self, message: &Value) -> Result<bool, WrongForm> {
        let chosen = chosen(message)?;
        let button = word(get(chosen, "id")?);
        if button.is_empty() {
            return Ok(false);
        }
        let from = text(message.get("from"));
        let sender = word(&message["from"]);
        // A card can be older than the rule that the person may not use the bot any more.
        if sender.is_empty() || !self.settings.lets_in(&sender).await {
            warn!(
                target: LOG,
                "[whatsapp_cloud] Rejected unauthorized interactive tap from {} (button_id={})",
                if sender.is_empty() { "<unknown>" } else { &sender },
                str_repr(&button),
            );
            return Ok(true);
        }
        let parts: Vec<_> = button.splitn(3, ':').collect();
        Ok(match parts[..] {
            ["cl", id, choice] => {
                let title = text(Some(get(chosen, "title")?));
                self.answer_question(&from, id, choice, title).await
            }
            ["appr", id, choice] => self.answer_approval(&from, id, choice).await,
            ["sc", choice, id] => self.answer_confirm(&from, id, choice).await,
            _ => false,
        })
    }

    async fn reply(&self, to: &str, text: &str) {
        // The log has the reason if this fails, and the answer counts in each case.
        drop(self.send(to, text, None).await);
    }

    async fn answer_question(&self, from: &str, id: &str, choice: &str, title: String) -> bool {
        if let Some(refusal) = self.gateway.question_refusal(id, from) {
            self.reply(from, &refusal).await;
            return true;
        }
        let Some(session_key) = open(&self.questions).take(id) else {
            info!(
                target: LOG,
                "[whatsapp_cloud] clarify tap with no matching state (clarify_id={id}) — likely stale; falling back to \
                 text",
            );
            return false;
        };
        let keep = || open(&self.questions).put(id.to_owned(), session_key.clone());
        if choice == "other" {
            // The next text of the person is the answer. Without this, it would interrupt the work.
            if !self.gateway.try_await_typed_answer(id) {
                info!(
                    target: LOG,
                    "[whatsapp_cloud] clarify 'Other' tap but entry missing (clarify_id={id}); falling back to text",
                );
                return false;
            }
            keep();
            let words = &self.gateway.settings().notices.whatsapp;
            self.reply(from, &words.type_answer).await;
            return true;
        }
        let Some(index) = parse_int(choice)
            .ok()
            .and_then(|index| index.parse::<i64>().ok())
        else {
            warn!(
                target: LOG,
                "[whatsapp_cloud] clarify tap had non-int choice: {}",
                str_repr(choice),
            );
            keep();
            return false;
        };
        // The words on the button are only a number, and the agent still has its own question to read it.
        let answer = if title.is_empty() {
            index.saturating_add(1).to_string()
        } else {
            title
        };
        let is_waiting = self
            .gateway
            .resolve_question(&session_key, id, from, &answer);
        if !is_waiting {
            info!(
                target: LOG,
                "[whatsapp_cloud] clarify resolver reported no waiter (clarify_id={id}) — falling back to text",
            );
        }
        is_waiting
    }

    async fn answer_approval(&self, from: &str, id: &str, choice: &str) -> bool {
        let Some(waiting) = open(&self.approvals).get(id).cloned() else {
            info!(
                target: LOG,
                "[whatsapp_cloud] approval tap with no matching state (approval_id={id}) — likely stale; falling back \
                 to text",
            );
            return false;
        };
        let requested = if choice == "deny" {
            ApprovalAnswer::Deny
        } else {
            ApprovalAnswer::Once
        };
        if let Some(refusal) = self.gateway.approval_refusal(
            &waiting.session_key,
            waiting.request_id.as_deref(),
            from,
            requested,
        ) {
            self.reply(from, &refusal).await;
            return true;
        }
        let answer = match choice {
            "approve" => ApprovalAnswer::Once,
            "deny" => ApprovalAnswer::Deny,
            _ => return false,
        };
        let Some(waiting) = open(&self.approvals).take(id) else {
            info!(
                target: LOG,
                "[whatsapp_cloud] approval tap with no matching state (approval_id={id}) — likely stale; falling back \
                 to text",
            );
            return false;
        };
        let keep = |waiting| open(&self.approvals).put(id.to_owned(), waiting);
        let (session_key, request_id) = (&waiting.session_key, waiting.request_id.as_deref());
        // A card without a request id or restricted to Deny must never let Approve resolve the command.
        let resolved =
            if request_id.is_none() || (!waiting.can_approve && answer != ApprovalAnswer::Deny) {
                Ok(false)
            } else {
                self.gateway
                    .resolve_approval(session_key, request_id, from, answer)
            };
        let words = &self.gateway.settings().notices.whatsapp;
        let text = match (resolved, answer) {
            // Only another person may answer, so the card goes on.
            (Err(refusal), _) => {
                keep(waiting);
                refusal
            }
            (Ok(true), ApprovalAnswer::Deny) => words.denied.clone(),
            (Ok(true), _) => words.approved.clone(),
            // The time was over, and then the command did not run.
            (Ok(false), _) => {
                info!(
                    target: LOG,
                    "[whatsapp_cloud] approval resolver reported no waiter (session_key={session_key}) — likely already \
                     resolved",
                );
                words.expired.clone()
            }
        };
        self.reply(from, &text).await;
        true
    }

    async fn answer_confirm(&self, from: &str, id: &str, choice: &str) -> bool {
        let Some(session_key) = open(&self.confirms).get(id).cloned() else {
            info!(
                target: LOG,
                "[whatsapp_cloud] slash_confirm tap with no matching state (confirm_id={id}) — likely stale",
            );
            return false;
        };
        if let Some(refusal) = self.gateway.slash_confirm_refusal(&session_key, id, from) {
            self.reply(from, &refusal).await;
            return true;
        }
        let answer = match choice {
            "once" => ApprovalAnswer::Once,
            "always" => ApprovalAnswer::Always,
            "cancel" => ApprovalAnswer::Deny,
            _ => return false,
        };
        let Some(session_key) = open(&self.confirms).take(id) else {
            info!(
                target: LOG,
                "[whatsapp_cloud] slash_confirm tap with no matching state (confirm_id={id}) — likely stale",
            );
            return false;
        };
        let keep = |session_key| open(&self.confirms).put(id.to_owned(), session_key);
        match self
            .gateway
            .resolve_slash_confirm(&session_key, id, from, answer)
        {
            Ok(Some(text)) => self.reply(from, &text).await,
            Ok(None) => {}
            Err(refusal) => {
                keep(session_key);
                self.reply(from, &refusal).await;
            }
        }
        true
    }
}
