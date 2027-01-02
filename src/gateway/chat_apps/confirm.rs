//! The question before a command that throws a part of the chat away (`/new`, `/reset` and `/undo`), and before
//! `/model` takes a model with a warning.
//!
//! Ported from `approval/slash_confirm.py` and `gateway/run_busy.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use std::{
    sync::PoisonError,
    time::{Duration, SystemTime},
};

use ferrmes_approval::{Answerer, PromptAuthority, command_refusal};
use ferrmes_channels::{ApprovalAnswer, MessageEvent, SessionSource};

use super::{model::Switch, talk::Talk};

/// After this time, the question counts for nothing.
const LIFE: Duration = Duration::from_secs(300);

const ONCE: [&str; 7] = [
    "approve",
    "approve once",
    "once",
    "yes",
    "y",
    "ok",
    "confirm",
];
const ALWAYS: [&str; 3] = ["always", "always approve", "remember"];
const CANCEL: [&str; 5] = ["cancel", "nevermind", "no", "n", "deny"];

/// A command that throws messages away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Destructive {
    New,
    Undo(usize),
}

impl Destructive {
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Undo(_) => "undo",
        }
    }

    pub(super) fn question(self) -> String {
        let detail = match self {
            Self::New => {
                "This starts a fresh session and discards the current conversation history."
                    .to_owned()
            }
            Self::Undo(1) => {
                "This removes the last user/assistant exchange from history.".to_owned()
            }
            Self::Undo(turns) => {
                format!("This removes the last {turns} user turns from history.")
            }
        };
        format!(
            "⚠️ **Confirm /{}**\n\n{detail}\n\nChoose:\n• **Approve Once** — proceed this time only\n• **Always Approve** \
             — proceed and silence this prompt permanently\n• **Cancel** — keep current conversation\n\n_Text fallback: \
             reply `/approve`, `/always`, or `/cancel`._",
            self.name()
        )
    }
}

/// What a question asks for.
pub(super) enum Asks {
    Throw(Destructive),
    Switch(Box<Switch>),
}

impl Asks {
    const fn name(&self) -> &'static str {
        match self {
            Self::Throw(command) => command.name(),
            Self::Switch(_) => "model",
        }
    }
}

/// The command that waits for a yes.
pub(super) struct Confirm {
    pub(super) id: String,
    pub(super) asks: Asks,
    /// The message with the command.
    pub(super) event: MessageEvent,
    authority: PromptAuthority,
    asked: SystemTime,
}

/// What a person said to the question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Said {
    Once,
    Always,
    Cancel,
}

impl Said {
    pub(super) fn of_text(text: &str) -> Option<Self> {
        let text = text.trim().to_lowercase();
        let is_in = |words: &[&str]| words.contains(&&*text);
        match () {
            () if is_in(&ONCE) => Some(Self::Once),
            () if is_in(&ALWAYS) => Some(Self::Always),
            () if is_in(&CANCEL) => Some(Self::Cancel),
            () => None,
        }
    }
}

impl From<ApprovalAnswer> for Said {
    fn from(answer: ApprovalAnswer) -> Self {
        match answer {
            ApprovalAnswer::Once | ApprovalAnswer::Session => Self::Once,
            ApprovalAnswer::Always => Self::Always,
            ApprovalAnswer::Deny => Self::Cancel,
        }
    }
}

/// Who may answer what this message asked for: its sender and the `approvers`.
pub(super) fn authority_of(event: &MessageEvent, approvers: Vec<String>) -> PromptAuthority {
    let source = &event.source;
    let (user, name) = match &event.user_id {
        Some(_) => (&event.user_id, &event.user_name),
        None => (&source.user_id, &source.user_name),
    };
    PromptAuthority {
        requester_id: user.clone().unwrap_or_default(),
        requester_name: name.clone().unwrap_or_default(),
        chat_type: source.chat_kind.as_str().to_owned(),
        approvers,
        approvers_only: false,
    }
}

impl Confirm {
    /// `approvers` is `approvals.approvers`: who may answer the questions of other people.
    pub(super) fn new(id: String, asks: Asks, event: MessageEvent, approvers: Vec<String>) -> Self {
        let authority = authority_of(&event, approvers);
        Self {
            id,
            asks,
            event,
            authority,
            asked: SystemTime::now(),
        }
    }

    fn is_stale(&self) -> bool {
        self.asked.elapsed().unwrap_or_default() > LIFE
    }

    /// Why this person may not answer.
    fn refusal(&self, answerer: &Answerer<'_>) -> Option<String> {
        command_refusal(&self.authority, answerer, self.asks.name())
    }
}

/// What to do with an answer.
pub(super) enum Answered {
    /// No question waits, or the text does not answer it.
    Nothing,
    /// The person may not answer. The question still waits.
    Refused(String),
    Run(Box<Confirm>, Said),
}

impl Talk {
    /// A new question takes the place of an old one.
    pub(super) fn ask(&self, confirm: Confirm) {
        *self.confirm.lock().unwrap_or_else(PoisonError::into_inner) = Some(confirm);
    }

    pub(super) fn has_question(&self) -> bool {
        self.confirm
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    /// The chat with the question.
    pub(super) fn question_source(&self) -> Option<SessionSource> {
        let waiting = self.confirm.lock().unwrap_or_else(PoisonError::into_inner);
        let confirm = waiting.as_ref()?;
        Some(confirm.event.source.clone())
    }

    /// Why this person may not answer the waiting question, without taking it away.
    pub(super) fn question_refusal(&self, id: &str, answerer: &Answerer<'_>) -> Option<String> {
        let waiting = self.confirm.lock().unwrap_or_else(PoisonError::into_inner);
        let confirm = waiting.as_ref().filter(|confirm| confirm.id == id)?;
        confirm.refusal(answerer)
    }

    /// Who may answer this question, and the command that it is about.
    pub(super) fn question_authority(&self, id: &str) -> Option<(PromptAuthority, Vec<String>)> {
        let waiting = self.confirm.lock().unwrap_or_else(PoisonError::into_inner);
        let confirm = waiting.as_ref().filter(|confirm| confirm.id == id)?;
        let command = confirm.asks.name().to_owned();
        Some((confirm.authority.clone(), vec![command]))
    }

    /// `/stop` ends a question that this person may answer. Returns whether the question still counted.
    pub(super) fn revoke_question(&self, answerer: &Answerer<'_>) -> bool {
        let mut waiting = self.confirm.lock().unwrap_or_else(PoisonError::into_inner);
        let revoked = waiting.take_if(|confirm| confirm.refusal(answerer).is_none());
        revoked.is_some_and(|confirm| !confirm.is_stale())
    }

    pub(super) fn drop_question(&self) {
        *self.confirm.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// A button below the question.
    pub(super) fn press(&self, id: &str, said: Said, answerer: &Answerer<'_>) -> Answered {
        let mut waiting = self.confirm.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(confirm) = waiting.take_if(|confirm| confirm.id == id) else {
            return Answered::Nothing;
        };
        if let Some(refusal) = confirm.refusal(answerer) {
            *waiting = Some(confirm);
            return Answered::Refused(refusal);
        }
        if confirm.is_stale() {
            return Answered::Nothing;
        }
        Answered::Run(Box::new(confirm), said)
    }

    /// The words of a person, if they answer the question.
    pub(super) fn say(
        &self,
        event: &MessageEvent,
        command: Option<&str>,
        answerer: &Answerer<'_>,
    ) -> Answered {
        let mut waiting = self.confirm.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(confirm) = waiting.take() else {
            return Answered::Nothing;
        };
        // A message from before `/new` can come after its question.
        let is_new = matches!(confirm.asks, Asks::Throw(Destructive::New));
        if is_new && event.received_at < confirm.asked {
            *waiting = Some(confirm);
            return Answered::Nothing;
        }
        let words = event.text.trim().trim_start_matches(['!', '/']);
        let said = command
            .and_then(Said::of_text)
            .or_else(|| Said::of_text(words));
        let Some(said) = said else {
            if !confirm.is_stale() {
                *waiting = Some(confirm);
            }
            return Answered::Nothing;
        };
        if let Some(refusal) = confirm.refusal(answerer) {
            *waiting = Some(confirm);
            return Answered::Refused(refusal);
        }
        if confirm.is_stale() {
            return Answered::Nothing;
        }
        Answered::Run(Box::new(confirm), said)
    }
}
