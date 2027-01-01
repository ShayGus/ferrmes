//! Asks in the chat if a command may run, and says when the time for the answer is over.
//!
//! Ported from `gateway/run_turn_runner.py`, `gateway/run_turn_runner_approval_settle.py` and `gateway/run.py` of Hermes
//! Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{sync::Arc, time::Duration};

use ferrmes_approval::{
    ApprovalState, GatewayApprovalRequest, format_approval_window, redact_approval_display,
};
use ferrmes_channels::{ApprovalAnswer, CommandApproval, Recipient, SendResult};
use ferrmes_redact::KnownSecrets;
use tokio::{runtime::Handle, time::timeout};
use tracing::{debug, info, warn};

use super::connection::Connection;

const RUN: &str = "gateway.run";
const TIME_TO_SEND: Duration = Duration::from_secs(15);
const HEADER: &str = "ferrmes wants to run a command that needs your OK";
const SMART_DENY: &str = "⚠️ **Smart DENY — owner override for one operation:**";
const REASON: &str = "Why it was flagged";
/// The longest message that the question may be, in units of UTF-16.
const LONGEST: usize = 4096;
const LONGEST_REASON: usize = 500;

/// Where the question goes, and for whom.
pub(super) struct Asker {
    pub(super) channel: Arc<Connection>,
    pub(super) to: Recipient,
    pub(super) route: String,
    pub(super) state: Arc<ApprovalState>,
    pub(super) known: Arc<KnownSecrets>,
    /// Another bot gets no notice, because it would answer it.
    pub(super) is_for_bot: bool,
    /// Whether the turn still counts. After `/stop` its late notices must not come.
    pub(super) is_current: Arc<dyn Fn() -> bool + Send + Sync>,
}

/// What the chat shows of the question.
#[derive(Clone)]
pub(super) struct Shown {
    pub(super) command: String,
    pub(super) reason: String,
    pub(super) timeout: u64,
}

impl Asker {
    /// Shows the question. The answer comes later, from a button or from `/approve`.
    pub(super) async fn ask(self: Arc<Self>, request: GatewayApprovalRequest) {
        let hide = |text: &str| self.known.redact(&redact_approval_display(text, true));
        let reason = hide(&request.description);
        let shown = Shown {
            command: hide(&request.command),
            reason: if reason.is_empty() {
                "dangerous command".to_owned()
            } else {
                reason
            },
            timeout: request.timeout_s,
        };
        if self.channel.has_approval_buttons() && self.ask_with_buttons(&request, &shown).await {
            return;
        }
        let id = &request.request_id;
        let mut text = question(&request, &shown);
        if self.channel.cuts_off(&text) {
            let (short, is_deny_only) = short_question(&request, &shown);
            text = short;
            if is_deny_only {
                self.state
                    .restrict_gateway_approval_text_to_deny(&self.route, id);
            }
        }
        // A chat app can make no sound for a message in the middle of a turn, and nobody would see that a command waits.
        let to = Recipient {
            notify: Some(true),
            ..self.to.clone()
        };
        let sent = timeout(TIME_TO_SEND, self.channel.send(&to, &text)).await;
        self.log_text(id, sent.as_ref().ok());
        self.watch(id, shown, None);
    }

    /// Returns false when the question must go out as a text.
    async fn ask_with_buttons(
        self: &Arc<Self>,
        request: &GatewayApprovalRequest,
        shown: &Shown,
    ) -> bool {
        let id = &request.request_id;
        let card = CommandApproval {
            request_id: Some(id.clone()),
            session_key: self.route.clone(),
            command: shown.command.clone(),
            reason: shown.reason.clone(),
            answers: answers(request),
            timeout_seconds: shown.timeout,
            smart_denied: request.smart_denied,
        };
        match timeout(
            TIME_TO_SEND,
            self.channel.send_command_approval(&self.to, &card),
        )
        .await
        {
            Ok(Ok(sent)) => {
                info!(
                    target: RUN,
                    "Exec approval card delivered (message_id={}, request_id={id}, session={}, requested_chat={}, requested_thread={})",
                    or_none(sent.message_id.as_deref()),
                    self.route,
                    self.to.chat_id,
                    or_none(self.to.thread_id.as_deref()),
                );
                self.watch(id, shown.clone(), sent.message_id);
                true
            }
            Err(_) => {
                // The card can be in the chat, so a second question would be one too many.
                warn!(target: RUN, "Button-based approval send timed out — treating as possibly-delivered (no re-send; the prompt stays armed for a late tap)");
                true
            }
            Ok(Err(_)) => {
                warn!(target: RUN, "Button-based approval failed (send returned error), falling back to text");
                false
            }
        }
    }

    fn log_text(&self, id: &str, sent: Option<&SendResult>) {
        let (success, outcome, message, error) = match sent {
            Some(Ok(sent)) => ("True", "sent", sent.message_id.as_deref(), None),
            Some(Err(problem)) => ("False", "failed", None, Some(&*problem.text)),
            None => ("None", "ambiguous", None, None),
        };
        let line = format!(
            "Exec approval text prompt send (success={success}, outcome={outcome}, message_id={}, error={}, request_id={id}, session={})",
            or_none(message),
            or_none(error),
            self.route,
        );
        if outcome == "sent" {
            info!(target: RUN, "{line}");
        } else {
            warn!(target: RUN, "{line}");
        }
    }

    /// Says it when nobody answered in time. Each other end already has its own words in the chat.
    fn watch(self: &Arc<Self>, id: &str, shown: Shown, card: Option<String>) {
        let asker = Arc::clone(self);
        let runtime = Handle::current();
        let end = move |reason: &str| {
            if reason == "timeout" && (asker.is_current)() && !asker.is_for_bot {
                runtime.spawn(async move { asker.tell_of_timeout(&shown, card).await });
            }
        };
        self.state
            .observe_gateway_settle(&self.route, id, Box::new(end));
    }

    async fn tell_of_timeout(&self, shown: &Shown, card: Option<String>) {
        let notice = format!(
            "⌛ Approval timed out after {} — the command was NOT run. Ask me to try again if you still want it, or raise \
             approvals.timeout in config.yaml.",
            format_approval_window(shown.timeout)
        );
        if let Some(card) = card {
            let body = card_after_timeout(&notice, shown);
            let edited = self
                .channel
                .edit_message(&self.to, &card, &body, true)
                .await;
            let is_skipped = |raw: &serde_json::Value| raw["skipped"] == true;
            if edited.is_ok_and(|sent| !sent.raw_response.as_deref().is_some_and(is_skipped)) {
                return;
            }
        }
        if let Err(problem) = self.channel.send(&self.to, &notice).await {
            debug!(target: RUN, "Approval timeout notice failed: {}", problem.text);
        }
    }
}

fn or_none(text: Option<&str>) -> &str {
    text.unwrap_or("None")
}

fn answers(request: &GatewayApprovalRequest) -> Vec<ApprovalAnswer> {
    let has_session = request.allow_session && !request.smart_denied;
    let all = [
        (true, ApprovalAnswer::Once),
        (has_session, ApprovalAnswer::Session),
        (
            has_session && request.allow_permanent,
            ApprovalAnswer::Always,
        ),
        (true, ApprovalAnswer::Deny),
    ];
    let offered = all.into_iter().filter(|(is_offered, _)| *is_offered);
    offered.map(|(_, answer)| answer).collect()
}

fn heading(request: &GatewayApprovalRequest) -> String {
    if request.smart_denied {
        SMART_DENY.to_owned()
    } else {
        format!("⚠️ **{HEADER}**")
    }
}

/// The ways to say yes in words.
fn ways(request: &GatewayApprovalRequest) -> String {
    let ways: Vec<&str> = answers(request)
        .into_iter()
        .filter_map(|answer| match answer {
            ApprovalAnswer::Once => Some("Reply `/approve` to run it once"),
            ApprovalAnswer::Session => {
                Some("`/approve session` to allow this pattern for the rest of this session")
            }
            ApprovalAnswer::Always => Some("`/approve always` to allow it permanently"),
            ApprovalAnswer::Deny => None,
        })
        .collect();
    ways.join(", ")
}

/// The question without buttons. The command is whole, because nobody must allow a part that they did not read.
pub(super) fn question(request: &GatewayApprovalRequest, shown: &Shown) -> String {
    format!(
        "{}\n```\n{}\n```\n{REASON}: {}\n\n{}, or `/deny` to cancel.\nIf you don't answer within {} it will NOT run.",
        heading(request),
        shown.command,
        shown.reason,
        ways(request),
        format_approval_window(shown.timeout),
    )
}

/// The question where `question` has too many messages for Telegram (`_cutting_text_prompt`). It fits in one message.
/// Returns true if it does not show the whole command beside each answer: then a person can only say no.
pub(super) fn short_question(request: &GatewayApprovalRequest, shown: &Shown) -> (String, bool) {
    const ONLY_DENY: &str = "`/deny` to cancel.\n";
    let whole = &shown.command;
    let prompt = |choices: &str, command: &str, fence: &str| {
        format!(
            "{}\n\n{choices}If you don't answer within {} it will NOT run.\n\n{REASON}: {}\n{fence}\n{command}\n{fence}",
            heading(request),
            format_approval_window(shown.timeout),
            shown.reason,
        )
    };
    let all = format!("{}, or {ONLY_DENY}", ways(request));
    let text = prompt(&all, whole, &fence(whole));
    if units(&text) <= LONGEST {
        return (text, false);
    }
    let deny = format!(
        "{ONLY_DENY}The full approval prompt is too long for this platform, so only Deny is offered. Review it in the CLI or Desktop app.\n"
    );
    let text = prompt(&deny, whole, &fence(whole));
    if units(&text) <= LONGEST {
        return (text, true);
    }
    let deny = format!(
        "{ONLY_DENY}Preview shortened ({} characters) and the full command could not be shown here, so only Deny is offered. Review it in the CLI or Desktop app.\n",
        whole.chars().count()
    );
    let start = |ticks: usize| {
        let around = units(&prompt(&deny, "", &"`".repeat(ticks))) + units("...");
        let room = LONGEST.saturating_sub(around);
        fitted(whole, room.min(units(whole).saturating_sub(1)))
    };
    // A longer fence leaves less room, and the start that fits beside it can have fewer backticks.
    let (mut least, mut most) = (3, fence(whole).len());
    while least < most {
        let middle = usize::midpoint(least, most);
        if fence(&start(middle)).len() <= middle {
            most = middle;
        } else {
            least = middle + 1;
        }
    }
    let command = start(least);
    (prompt(&deny, &command, &fence(&command)), true)
}

/// Backticks that the command cannot close: more than it has in a row.
fn fence(command: &str) -> String {
    let runs = command.split(|sign| sign != '`').map(str::len);
    "`".repeat(runs.max().map_or(3, |longest| (longest + 1).max(3)))
}

/// The card is now the only record of the question, so it keeps the reason and the command. All of it must fit in one
/// message, or Telegram cuts it.
fn card_after_timeout(notice: &str, shown: &Shown) -> String {
    let (command, reason) = (split_fences(&shown.command), split_fences(&shown.reason));
    let head = format!(
        "{notice}\n{REASON}: {}\n```\n",
        fitted(&reason, LONGEST_REASON)
    );
    let room = LONGEST.saturating_sub(units(&head) + units("\n```") + units("..."));
    format!("{head}{}\n```", fitted(&command, room))
}

/// Three backticks in a row would end the block of the command.
fn split_fences(text: &str) -> String {
    let mut split = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("```") {
        let count = rest[start..]
            .bytes()
            .take_while(|byte| *byte == b'`')
            .count();
        split.push_str(&rest[..start]);
        split.push_str(&vec!["`"; count].join("\u{200b}"));
        rest = &rest[start + count..];
    }
    split + rest
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The text, or its longest start of at most `most` units with `...` after it.
fn fitted(text: &str, most: usize) -> String {
    if units(text) <= most {
        return text.to_owned();
    }
    let mut used = 0;
    let kept = text.chars().take_while(|sign| {
        used += sign.len_utf16();
        used <= most
    });
    kept.collect::<String>() + "..."
}
