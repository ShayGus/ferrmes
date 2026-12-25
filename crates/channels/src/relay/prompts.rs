use super::{
    RelayChannel,
    context::Context,
    outbound::{declined, recipient_metadata, send_result},
};
use crate::{
    ApprovalAnswer, CommandApproval, MessageEvent, Question, Recipient, SendError, SendResult,
    SlashConfirm, python::truth,
};
use indexmap::IndexSet;
use serde_json::{Value, json};
use std::{collections::HashMap, time::Duration};
use tokio::time::Instant;

pub(super) enum Prompt {
    Command(CommandApproval),
    Slash(SlashConfirm),
    Question(Question),
}
#[derive(Default)]
pub(super) struct Prompts {
    owner: Option<String>,
    pending: HashMap<String, (Instant, String, Prompt)>,
    resolved: IndexSet<String>,
    pub acks: Vec<(String, String, Option<String>)>,
}

pub(super) fn unavailable() -> SendResult {
    Err(SendError::new("relay prompt op unavailable"))
}

impl Prompt {
    fn render(&self) -> (&'static str, String, Value) {
        match self {
            Self::Command(r) => {
                let options = r
                    .answers
                    .iter()
                    .map(|answer| match answer {
                        ApprovalAnswer::Once => {
                            json!({"id":"once","label":"Allow Once","style":"primary"})
                        }
                        ApprovalAnswer::Session => json!({"id":"session","label":"Allow Session"}),
                        ApprovalAnswer::Always => json!({"id":"always","label":"Always Allow"}),
                        ApprovalAnswer::Deny => {
                            json!({"id":"deny","label":"Deny","style":"danger"})
                        }
                    })
                    .collect();
                (
                    "approval",
                    format!(
                        "⚠️ Hermes wants to run a command that needs your OK\n\n\x60\x60\x60\n{}\n\x60\x60\x60\nWhy it was flagged: {}\n\nIf you don't answer within 5 minutes it will NOT run.",
                        r.command, r.reason
                    ),
                    Value::Array(options),
                )
            }
            Self::Slash(r) => (
                "approval",
                if r.title.is_empty() {
                    r.text.clone()
                } else {
                    format!("**{}**\n\n{}", r.title, r.text)
                },
                json!([{"id":"once","label":"Approve Once","style":"primary"},{"id":"always","label":"Always Approve"},{"id":"cancel","label":"Cancel","style":"danger"}]),
            ),
            Self::Question(q) => {
                let mut options:Vec<_>=q.choices.iter().enumerate().map(|(i,c)|json!({"id":format!("c{i}"),"label":c.chars().take(75).collect::<String>()})).collect();
                options.push(json!({"id":"other","label":"✏️ Other (type answer)"}));
                ("clarify", format!("❓ {}", q.text), Value::Array(options))
            }
        }
    }
}
impl RelayChannel {
    pub(super) async fn prompt(&self, to: &Recipient, prompt: Prompt) -> Option<SendResult> {
        let chat = &to.chat_id;
        if !self.descriptor_for_chat(chat).supports_op("prompt") {
            return None;
        }
        let (kind, body, options) = prompt.render();
        let id = {
            let mut routing = self.context.routing();
            let state = &mut routing.prompts;
            let now = Instant::now();
            state.pending.retain(|_, (deadline, _, _)| *deadline >= now);
            let owner = state
                .owner
                .get_or_insert_with(|| format!("{:06x}", rand::random::<u32>() & 0xff_ffff));
            let id = format!("{owner}.{:08x}", rand::random::<u32>());
            state.pending.insert(
                id.clone(),
                (now + Duration::from_secs(3600), chat.clone(), prompt),
            );
            id
        };
        let route = self.context.route(chat);
        let mut metadata = recipient_metadata(to, json!({}));
        route.scope(chat, &mut metadata, None);
        let action = json!({"op":"prompt","chat_id":chat,"content":body,"prompt_kind":kind,"prompt_id":id,"options":options,"reply_to":to.reply_to,"metadata":metadata});
        let result = self.request(action, route.platform).await;
        if !truth(&result["success"]) {
            self.context.routing().prompts.pending.remove(&id);
            if !declined(&result) {
                return None;
            }
        }
        Some(send_result(result, None, true))
    }
}
impl Context {
    pub(super) fn answer(&self, event: &MessageEvent, (id, option): (String, String)) {
        let src = &event.source;
        let actor = src.user_id.as_deref().unwrap_or_default();
        let mut routing = self.routing();
        let prompts = &mut routing.prompts;
        if id
            .split_once('.')
            .is_some_and(|(owner, _)| Some(owner) != prompts.owner.as_deref())
            || prompts.resolved.contains(&id)
        {
            return;
        }
        let Some((expires, chat, prompt)) = prompts
            .pending
            .remove(&id)
            .filter(|(expires, _, _)| *expires >= Instant::now())
        else {
            if !src.chat_id.is_empty() {
                prompts.acks.push((src.chat_id.clone(),"⌛ That prompt is no longer waiting for an answer. Send your reply as a normal message.".into(),src.thread_id.clone()));
            }
            return;
        };
        drop(routing);
        let answer = match option.as_str() {
            "once" => ApprovalAnswer::Once,
            "session" => ApprovalAnswer::Session,
            "always" => ApprovalAnswer::Always,
            _ => ApprovalAnswer::Deny,
        };
        let answer = match &prompt {
            Prompt::Command(r) if !r.answers.contains(&answer) => ApprovalAnswer::Deny,
            _ => answer,
        };
        let result: Result<Vec<String>, String> = match &prompt {
            Prompt::Command(r) => self
                .gateway
                .resolve_approval(&r.session_key, r.request_id.as_deref(), actor, answer)
                .map(|ok| {
                    vec![
                        if ok {
                            match answer {
                                ApprovalAnswer::Once => "✅ Approved once",
                                ApprovalAnswer::Always => "✅ Approved permanently",
                                ApprovalAnswer::Session => "✅ Approved for session",
                                ApprovalAnswer::Deny => "❌ Denied",
                            }
                        } else {
                            "⌛ Approval expired — no command was waiting."
                        }
                        .into(),
                    ]
                }),
            Prompt::Slash(r) => {
                let (choice, label) = match answer {
                    ApprovalAnswer::Once => (answer, "✅ Approved once"),
                    ApprovalAnswer::Always => (answer, "🔒 Always approve"),
                    _ => (ApprovalAnswer::Deny, "❌ Cancelled"),
                };
                self.gateway
                    .resolve_slash_confirm(&r.session_key, &r.id, actor, choice)
                    .map(|extra| {
                        std::iter::once(label.to_owned())
                            .chain(extra.filter(|s| !s.is_empty()))
                            .collect()
                    })
            }
            Prompt::Question(q) => {
                if let Some(reason) = self.gateway.question_refusal(&q.id, actor) {
                    Err(reason)
                } else if let Some(c) = option
                    .strip_prefix('c')
                    .and_then(|s| s.parse::<usize>().ok())
                    .and_then(|i| q.choices.get(i))
                {
                    self.gateway
                        .resolve_question(&q.session_key, &q.id, actor, c);
                    Ok(vec![format!("✅ {c}")])
                } else {
                    self.gateway.await_typed_answer(&q.id);
                    Ok(if option == "other" {
                        vec!["✏️ Type your answer:".into()]
                    } else {
                        vec![]
                    })
                }
            }
        };
        let mut routing = self.routing();
        let state = &mut routing.prompts;
        match result {
            Ok(messages) => {
                state.resolved.insert(id);
                if state.resolved.len() > 256 {
                    state.resolved.shift_remove_index(0);
                }
                for message in messages {
                    state
                        .acks
                        .push((chat.clone(), message, src.thread_id.clone()));
                }
            }
            Err(reason) => {
                state
                    .acks
                    .push((chat.clone(), reason, src.thread_id.clone()));
                state.pending.insert(id, (expires, chat, prompt));
            }
        }
    }
}
