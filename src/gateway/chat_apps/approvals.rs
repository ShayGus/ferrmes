//! Asks in the chat if a command may run, and says when the time for the answer is over.
//!
//! Ported from `gateway/run_turn_runner.py`, `gateway/run_turn_runner_approval_settle.py` and `gateway/run.py` of Hermes
//! Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{sync::Arc, time::Duration};

use ferrmes_approval::{
    ApprovalState, GatewayApprovalRequest, format_approval_window, redact_approval_display,
};
use ferrmes_channels::{
    ApprovalAnswer, CommandApproval, Recipient, SendResult, Streaming, TextUnit,
};
use ferrmes_redact::KnownSecrets;
use tokio::{
    runtime::Handle,
    time::{error::Elapsed, timeout},
};
use tracing::{debug, info, warn};

use super::connection::Connection;

const RUN: &str = "gateway.run";
const TIME_TO_SEND: Duration = Duration::from_secs(15);
const HEADER: &str = "ferrmes wants to run a command that needs your OK";
const SMART_DENY: &str = "⚠️ **Smart DENY — owner override for one operation:**";
const REASON: &str = "Why it was flagged";
const LONGEST_REASON: usize = 500;
const UNDELIVERABLE: &str =
    "exec approval undeliverable: connector egress declined this destination";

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

/// What became of a question on its way to the chat (`_approval_send_outcome`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Sent,
    Failed,
    /// It can be in the chat, so a second question would be one too many.
    Ambiguous,
    /// The connector of a relay does not let this agent write there.
    Declined,
}

impl Outcome {
    fn of(sent: &Result<SendResult, Elapsed>) -> Self {
        let problem = match sent {
            Err(_) => return Self::Ambiguous,
            Ok(Ok(_)) => return Self::Sent,
            Ok(Err(problem)) => problem,
        };
        let raw = problem.raw_response.as_deref();
        if let Some(raw) = raw.filter(|raw| raw["ambiguous"] == true) {
            let error = raw["error"].as_str();
            warn!(target: RUN, "Prompt send AMBIGUOUS (lost ack): {}", or_none(error));
            return Self::Ambiguous;
        }
        if problem.is_declined() {
            warn!(target: RUN, "Prompt send DECLINED by connector egress guard: {}", problem.text);
            return Self::Declined;
        }
        let text = Some(&*problem.text).filter(|text| !text.is_empty());
        warn!(target: RUN, "Prompt send failed: {}", text.unwrap_or("unknown error"));
        Self::Failed
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Sent => "sent",
            Self::Failed => "failed",
            Self::Ambiguous => "ambiguous",
            Self::Declined => "declined",
        }
    }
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
        if self.channel.cuts_off_in(&self.to.chat_id, &text) {
            let chat = self.channel.streaming_in(&self.to.chat_id);
            let (short, is_deny_only) = short_question(&request, &shown, &chat);
            text = short;
            if is_deny_only {
                self.state
                    .restrict_gateway_approval_text_to_deny(&self.route, id);
            }
        }
        let mut to = self.to.clone();
        if self.channel.relay().is_some() {
            // For a connector, `notify` is the mark of the last answer of a turn.
            to = to.interim();
            to.metadata
                .insert("is_approval_prompt".to_owned(), true.into());
        } else {
            // A chat app can make no sound for a message in the middle of a turn, and nobody would see that a command
            // waits.
            to.notify = Some(true);
        }
        let sent = timeout(TIME_TO_SEND, self.channel.send(&to, &text)).await;
        self.log_text(id, &sent);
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
        let sent = self.channel.send_command_approval(&self.to, &card);
        let sent = timeout(TIME_TO_SEND, sent).await;
        match Outcome::of(&sent) {
            Outcome::Sent => {
                let message = sent
                    .ok()
                    .and_then(Result::ok)
                    .and_then(|sent| sent.message_id);
                info!(
                    target: RUN,
                    "Exec approval card delivered (message_id={}, request_id={id}, session={}, requested_chat={}, requested_thread={})",
                    or_none(message.as_deref()),
                    self.route,
                    self.to.chat_id,
                    or_none(self.to.thread_id.as_deref()),
                );
                self.watch(id, shown.clone(), message);
                true
            }
            Outcome::Ambiguous => {
                warn!(target: RUN, "Button-based approval send timed out — treating as possibly-delivered (no re-send; the prompt stays armed for a late tap)");
                true
            }
            Outcome::Declined => {
                warn!(target: RUN, "Button-based approval DECLINED by the connector's egress guard — not falling back to text (the destination is not approved for this connection)");
                self.state
                    .give_up_gateway_approval(&self.route, id, UNDELIVERABLE);
                true
            }
            Outcome::Failed => {
                warn!(target: RUN, "Button-based approval failed (send returned error), falling back to text");
                false
            }
        }
    }

    fn log_text(&self, id: &str, sent: &Result<SendResult, Elapsed>) {
        let outcome = Outcome::of(sent);
        let (success, message, error) = match sent {
            Ok(Ok(sent)) => ("True", sent.message_id.as_deref(), None),
            Ok(Err(problem)) => ("False", None, Some(&*problem.text)),
            Err(_) => ("None", None, None),
        };
        let line = format!(
            "Exec approval text prompt send (success={success}, outcome={}, message_id={}, error={}, request_id={id}, session={})",
            outcome.name(),
            or_none(message),
            or_none(error),
            self.route,
        );
        if outcome == Outcome::Sent {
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
            let place = Recipient::chat(&self.to.chat_id);
            let chat = self.channel.streaming_in(&place.chat_id);
            let body = card_after_timeout(&notice, shown, &chat);
            let edited = self.channel.edit_message(&place, &card, &body, true).await;
            let is_skipped = |raw: &serde_json::Value| raw["skipped"] == true;
            if edited.is_ok_and(|sent| !sent.raw_response.as_deref().is_some_and(is_skipped)) {
                return;
            }
        }
        let to = self.to.clone().interim();
        if let Err(problem) = self.channel.send(&to, &notice).await {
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

/// The question where `question` is too long for the chat app (`_cutting_text_prompt`). It fits in one message.
/// Returns true if it does not show the whole command beside each answer: then a person can only say no.
pub(super) fn short_question(
    request: &GatewayApprovalRequest,
    shown: &Shown,
    chat: &Streaming,
) -> (String, bool) {
    const ONLY_DENY: &str = "`/deny` to cancel.\n";
    let (longest, units) = (chat.longest_message, |text: &str| chat.unit.length(text));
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
    if units(&text) <= longest {
        return (text, false);
    }
    let deny = format!(
        "{ONLY_DENY}The full approval prompt is too long for this platform, so only Deny is offered. Review it in the CLI or Desktop app.\n"
    );
    let text = prompt(&deny, whole, &fence(whole));
    if units(&text) <= longest {
        return (text, true);
    }
    let deny = format!(
        "{ONLY_DENY}Preview shortened ({} characters) and the full command could not be shown here, so only Deny is offered. Review it in the CLI or Desktop app.\n",
        whole.chars().count()
    );
    let start = |ticks: usize| {
        let around = units(&prompt(&deny, "", &"`".repeat(ticks))) + units("...");
        let room = longest.saturating_sub(around);
        fitted(whole, room.min(units(whole).saturating_sub(1)), chat.unit)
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
fn card_after_timeout(notice: &str, shown: &Shown, chat: &Streaming) -> String {
    let units = |text: &str| chat.unit.length(text);
    let (command, reason) = (split_fences(&shown.command), split_fences(&shown.reason));
    let head = format!(
        "{notice}\n{REASON}: {}\n```\n",
        fitted(&reason, LONGEST_REASON, chat.unit)
    );
    let around = units(&head) + units("\n```") + units("...");
    let room = chat.longest_message.saturating_sub(around);
    format!("{head}{}\n```", fitted(&command, room, chat.unit))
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

/// The text, or its longest start of at most `most` units with `...` after it.
pub(super) fn fitted(text: &str, most: usize, unit: TextUnit) -> String {
    if unit.length(text) <= most {
        return text.to_owned();
    }
    let mut used = 0;
    let kept = text.chars().take_while(|sign| {
        used += match unit {
            TextUnit::Character => 1,
            TextUnit::Utf16 => sign.len_utf16(),
        };
        used <= most
    });
    kept.collect::<String>() + "..."
}
