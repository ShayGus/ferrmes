use super::RelayDescriptor;
use super::{
    RelayChannel,
    context::Context,
    outbound::{declined, recipient_metadata, send_result},
};
use crate::telegram::control::{deadline, tr};
use crate::{
    ApprovalAnswer, CommandApproval, MessageEvent, Question, Recipient, RelayPromptKind, SendError,
    SendResult, SlashConfirm, python::truth,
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
    fn render(
        &self,
        desc: &RelayDescriptor,
        lang: &str,
        full: bool,
    ) -> (&'static str, String, Value) {
        match self {
            Self::Command(r) => {
                let options = r
                    .answers
                    .iter()
                    .map(|answer| match answer {
                        ApprovalAnswer::Once => {
                            json!({"id":"once","label":tr(lang,"action_once"),"style":"primary"})
                        }
                        ApprovalAnswer::Session => {
                            json!({"id":"session","label":tr(lang,"action_session")})
                        }
                        ApprovalAnswer::Always => {
                            json!({"id":"always","label":tr(lang,"action_always")})
                        }
                        ApprovalAnswer::Deny => {
                            json!({"id":"deny","label":tr(lang,"action_deny"),"style":"danger"})
                        }
                    })
                    .collect();
                (
                    "approval",
                    approval(r, desc, lang, full).0,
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
                json!([{"id":"once","label":tr(lang,"relay.confirm_approve_once"),"style":"primary"},{"id":"always","label":tr(lang,"relay.confirm_always_approve")},{"id":"cancel","label":tr(lang,"relay.confirm_cancel"),"style":"danger"}]),
            ),
            Self::Question(q) => {
                let (body, numbered) = clarify(q, desc);
                let mut options:Vec<_>=q.choices.iter().enumerate().map(|(i,c)|json!({"id":format!("c{i}"),"label":if numbered{(i+1).to_string()}else{crate::text::first_characters(c,75).to_owned()}})).collect();
                options.push(json!({"id":"other","label":tr(lang,"relay.prompt_other")}));
                ("clarify", body, Value::Array(options))
            }
        }
    }
}
impl RelayChannel {
    pub(super) async fn prompt(&self, to: &Recipient, mut prompt: Prompt) -> Option<SendResult> {
        let chat = &to.chat_id;
        let desc = self.descriptor_for_chat(chat);
        if !desc.supports_op("prompt") {
            return None;
        }
        let settings = self.context.gateway.settings();
        let lang = settings.notices.language();
        let mut full = true;
        if let Prompt::Command(r) = &mut prompt {
            let request_id = r.request_id.as_deref().filter(|id| !id.is_empty());
            if r.smart_denied {
                r.answers
                    .retain(|a| matches!(a, ApprovalAnswer::Once | ApprovalAnswer::Deny));
            }
            if approval(r, &desc, lang, true).1 {
                if let Some(id) = request_id {
                    self.context
                        .gateway
                        .set_approval_card_deny_only(&r.session_key, id, true);
                }
                let block = format!("```\n{}\n```", r.command);
                full = !r.command.contains("```")
                    && desc.message_length(&block) <= desc.max_message_length()
                    && self
                        .send_with_metadata(
                            &Recipient {
                                reply_to: None,
                                ..to.clone()
                            },
                            &block,
                            json!({"_interim_send":true}),
                        )
                        .await
                        .is_ok();
                if !full {
                    r.answers.retain(|a| *a == ApprovalAnswer::Deny);
                }
            }
            if full && let Some(id) = request_id {
                self.context
                    .gateway
                    .set_approval_card_deny_only(&r.session_key, id, false);
            }
        }
        let (kind, body, options) = prompt.render(&desc, lang, full);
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
        let action = json!({"op":"prompt","chat_id":chat,"content":body,"prompt_kind":kind,"prompt_id":id,"options":options,"reply_to":null,"metadata":metadata});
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
impl crate::RelayPromptAuthority {
    fn refusal(
        &self,
        kind: RelayPromptKind,
        choice: &str,
        actor: &str,
        admitted: bool,
        policy: &crate::RelayAnswerPolicy,
        lang: &str,
    ) -> Option<String> {
        let actor = crate::python::strip(actor);
        let admin = !actor.is_empty() && policy.admins.iter().any(|id| id == actor);
        let wildcard = self
            .approvers
            .as_ref()
            .is_none_or(|ids| ids.iter().any(|id| id == "*"));
        let listed = self
            .approvers
            .as_ref()
            .is_some_and(|ids| ids.iter().any(|id| id == actor));
        let command = match kind {
            RelayPromptKind::Approval => Some(if choice == "deny" { "deny" } else { "approve" }),
            RelayPromptKind::Slash => Some(self.invocation_keys.first().map_or("", String::as_str)),
            RelayPromptKind::Question => None,
        };
        if self.approvers_only && command.is_some() {
            let allowed = !actor.is_empty()
                && ((command == Some("deny") && admitted) || (!wildcard && (admin || listed)));
            return (!allowed).then(|| tr(lang, "not_requester_admins_only").into());
        }
        if wildcard {
            if command == Some("") && policy.enabled && !admin {
                return Some(tr(lang, "not_requester_admins_only").into());
            }
            if let Some(name) = command
                && policy.enabled
                && !admin
                && !policy.allowed_commands.iter().any(|key| {
                    key == name
                        || (name == "deny" && key == "approve")
                        || (kind == RelayPromptKind::Slash && self.invocation_keys.contains(key))
                })
            {
                return Some(
                    tr(lang, "admin_only")
                        .replace("{command}", name)
                        .replace("{suffix}", "")
                        .trim()
                        .into(),
                );
            }
            if admitted {
                return None;
            }
        }
        if !actor.is_empty() && (actor == self.requester_id || listed || admin) {
            return None;
        }
        let requester = if self.requester_name.is_empty() {
            &self.requester_id
        } else {
            &self.requester_name
        };
        Some(if requester.is_empty() {
            tr(lang, "not_requester_admins_only").into()
        } else {
            tr(lang, "not_requester").replace("{requester}", requester)
        })
    }
}

impl Context {
    fn resolve_prompt(
        &self,
        prompt: &Prompt,
        actor: &str,
        option: &str,
    ) -> Result<Vec<String>, String> {
        let answer = match option {
            "once" => ApprovalAnswer::Once,
            "session" => ApprovalAnswer::Session,
            "always" => ApprovalAnswer::Always,
            _ => ApprovalAnswer::Deny,
        };
        let answer = match prompt {
            Prompt::Command(r) if !r.answers.contains(&answer) => ApprovalAnswer::Deny,
            _ => answer,
        };
        match prompt {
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
        }
    }

    pub(super) fn answer(
        &self,
        event: &MessageEvent,
        (id, option): (String, String),
        owner: Option<String>,
    ) {
        let src = &event.source;
        let actor = src.user_id.as_deref().unwrap_or_default();
        let mut routing = self.routing();
        let admitted = src.platform != crate::Platform::Discord
            || (!actor.is_empty() && self.settings.admitted.has(actor));
        let prompts = &mut routing.prompts;
        if id
            .split_once('.')
            .is_some_and(|(owner, _)| Some(owner) != prompts.owner.as_deref())
            || prompts.resolved.contains(&id)
        {
            return;
        }
        let Some((_, chat, prompt)) = prompts
            .pending
            .get(&id)
            .filter(|(expires, _, _)| *expires >= Instant::now())
        else {
            tracing::info!(
                target: super::ADAPTER_LOG,
                "relay prompt_response for unknown/expired prompt {id} (option={option})"
            );
            if !src.chat_id.is_empty() {
                prompts.acks.push((
                    src.chat_id.clone(),
                    tr(
                        self.gateway.settings_for_source(src).notices.language(),
                        "relay.prompt_expired",
                    )
                    .into(),
                    src.thread_id.clone(),
                ));
            }
            return;
        };
        // A press in a new thread has the place of the thread, and the question is in the channel.
        let chat = chat.clone();
        let (kind, session, request_id) = match prompt {
            Prompt::Command(r) => (
                RelayPromptKind::Approval,
                &r.session_key,
                r.request_id.as_deref(),
            ),
            Prompt::Slash(r) => (RelayPromptKind::Slash, &r.session_key, Some(r.id.as_str())),
            Prompt::Question(q) => (
                RelayPromptKind::Question,
                &q.session_key,
                Some(q.id.as_str()),
            ),
        };
        let (session, request_id) = (session.clone(), request_id.map(str::to_owned));
        drop(routing);
        let mut source = src.clone();
        if let Some(relay) = &mut source.relay {
            relay.profile = owner;
        }
        let authority = self.gateway.relay_prompt_authority(
            &source,
            kind,
            &session,
            request_id.as_deref(),
            &option,
        );
        let policy = self.answer_policy(&source);
        let lang = self.gateway.settings_for_source(&source).notices.language();
        let refusal = authority
            .and_then(|authority| authority.refusal(kind, &option, actor, admitted, &policy, lang));
        if let Some(reason) = refusal {
            self.routing()
                .prompts
                .acks
                .push((chat, reason, src.thread_id.clone()));
            return;
        }
        let Some((expires, chat, prompt)) = self.routing().prompts.pending.remove(&id) else {
            return;
        };
        let result = self.resolve_prompt(&prompt, actor, &option);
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

fn clip(s: &str, limit: usize, d: &RelayDescriptor) -> String {
    if d.message_length(s) <= limit {
        return s.to_owned();
    }
    if limit == 0 {
        return String::new();
    }
    let mut used = 1;
    let mut text: String = s
        .chars()
        .take_while(|c| {
            used += if d.len_unit == "utf16" {
                c.len_utf16()
            } else {
                1
            };
            used <= limit
        })
        .collect();
    text.push('…');
    text
}

fn short_choice(text: &str, each: usize, anchor: usize) -> String {
    let n = text.chars().count();
    if n <= each {
        return text.to_owned();
    }
    let head = each.div_ceil(2);
    let tail = each / 2;
    let part =
        |start: usize, width: usize| text.chars().skip(start).take(width).collect::<String>();
    if anchor >= head && anchor < n - tail {
        let edge = each / 4;
        let width = each - edge * 2;
        let start = anchor
            .saturating_sub(width / 2)
            .clamp(edge + 1, (n - edge - width - 1).max(edge + 1));
        if n - edge - width - 1 > edge {
            return format!(
                "{}…{}…{}",
                part(0, edge).trim_end(),
                part(start, width).trim(),
                part(n - edge, edge).trim_start()
            );
        }
    }
    format!(
        "{}…{}",
        part(0, head).trim_end(),
        part(n - tail, tail).trim_start()
    )
}

fn clarify(q: &Question, d: &RelayDescriptor) -> (String, bool) {
    use unicode_width::UnicodeWidthChar as _;
    let head = format!("❓ {}", q.text);
    let limit = d.max_message_length();
    if q.choices.iter().all(|s| {
        s.trim()
            .chars()
            .map(|c| c.width().unwrap_or(1).max(1))
            .sum::<usize>()
            <= 48
    }) {
        return (clip(&head, limit, d), false);
    }
    let room = (limit / 2).max(limit.saturating_sub(2 + d.message_length(&head)));
    let texts: Vec<_> = q.choices.iter().map(|s| s.trim()).collect();
    let mut each = texts
        .iter()
        .map(|s| s.chars().count())
        .max()
        .unwrap_or_default();
    let common = |a: &str, b: &str| a.chars().zip(b.chars()).take_while(|(a, b)| a == b).count();
    let anchors: Vec<_> = texts
        .iter()
        .enumerate()
        .map(|(i, a)| {
            texts
                .iter()
                .enumerate()
                .filter(|(j, _)| i != *j)
                .map(|(_, b)| common(a, b))
                .max()
                .unwrap_or_default()
        })
        .collect();
    let list = loop {
        let mut lines: Vec<_> = texts
            .iter()
            .zip(&anchors)
            .map(|(text, &anchor)| short_choice(text, each, anchor))
            .collect();
        for _ in 0..texts.len() {
            let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
            for (i, line) in lines.iter().enumerate() {
                groups.entry(line.clone()).or_default().push(i);
            }
            let mut changed = false;
            for group in groups.values().filter(|g| g.len() > 1) {
                let first = texts[group[0]];
                if let Some(anchor) = group
                    .iter()
                    .map(|&i| texts[i])
                    .filter(|&s| s != first)
                    .map(|s| common(first, s))
                    .min()
                {
                    for &i in group {
                        let next = short_choice(texts[i], each, anchor);
                        changed |= lines[i] != next;
                        lines[i] = next;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        let list = lines
            .iter()
            .enumerate()
            .map(|(i, s)| format!("{}. {s}", i + 1))
            .collect::<Vec<_>>()
            .join("\n");
        if d.message_length(&list) <= room || each <= 1 {
            break list;
        }
        each = (each * 4 / 5).max(1);
    };
    (
        format!(
            "{}\n\n{list}",
            clip(&head, limit.saturating_sub(2 + d.message_length(&list)), d)
        ),
        true,
    )
}

fn approval(r: &CommandApproval, d: &RelayDescriptor, lang: &str, full: bool) -> (String, bool) {
    let reason = if r.reason.is_empty() {
        tr(lang, "default_reason")
    } else {
        &r.reason
    };
    let header = format!("⚠️ {}\n\n", tr(lang, "header"));
    let suffix = format!("\n{}: {reason}", tr(lang, "reason_label"));
    let end = format!("\n\n{}", deadline(lang, r));
    let notice = format!(
        "\n\n{}",
        tr(
            lang,
            if full {
                "truncated_full_above"
            } else {
                "truncated_deny_only"
            }
        )
        .replace("{total}", &r.command.chars().count().to_string())
    );
    let budget = d
        .max_message_length()
        .saturating_sub(d.message_length(&format!("{header}{suffix}{end}")) + 8)
        .min(1500);
    let mut fence = 3usize;
    loop {
        let room = budget.saturating_sub(2 * (fence - 3));
        let cut = d.message_length(&r.command) > room;
        let shown = if cut {
            let n = room.saturating_sub(d.message_length(&notice) + 3);
            let mut s = clip(&r.command, n + 1, d);
            s.pop();
            s.push_str("...");
            s
        } else {
            r.command.clone()
        };
        let needed = shown.split(|c| c != '`').map(str::len).max().unwrap_or(0) + 1;
        if needed > fence {
            fence = needed;
            continue;
        }
        let ticks = "`".repeat(needed.max(3));
        let note = if cut { notice.as_str() } else { "" };
        return (
            format!("{header}{ticks}\n{shown}\n{ticks}{suffix}{note}{end}"),
            cut,
        );
    }
}

#[test]
fn hermes_long_choices_and_fenced_approval() {
    let d = RelayDescriptor::initial("slack".into());
    let q = Question {
        id: "q".into(),
        session_key: "s".into(),
        text: "Which?".into(),
        choices: vec!["界".repeat(25), "other".into()],
        takes_many: false,
    };
    let (body, numbered) = clarify(&q, &d);
    assert!(numbered && body.ends_with("\n2. other"));
    let choices = ["A", "B"].map(|c| format!("{}{c}{}", "x".repeat(3000), "z".repeat(3000)));
    let (text, _) = clarify(
        &Question {
            choices: choices.into(),
            ..q
        },
        &d,
    );
    assert!(text.contains('A') && text.contains('B') && text.len() <= 4096);
    let r = CommandApproval {
        request_id: None,
        session_key: "s".into(),
        command: "echo ```".into(),
        reason: "check".into(),
        timeout_seconds: 60,
        smart_denied: true,
        answers: vec![ApprovalAnswer::Deny],
    };
    let (body, cut) = approval(&r, &d, "en", false);
    assert!(!cut);
    assert!(body.contains("````\necho ```\n````"));
    assert!(body.contains("within 1 minute"));
    assert!(body.contains("Smart DENY"));
}

#[test]
fn hermes_unadmitted_discord_other_keeps_question_pending() {
    let home = tempfile::tempdir().unwrap();
    let gateway = std::sync::Arc::new(crate::testing::Recorder::new(
        &json!({}),
        crate::Proxies::default(),
    ));
    let context = Context::new(
        super::RelaySettings::read(home.path().into(), &json!({}), |_| None),
        gateway.clone(),
    );
    let q = Question {
        id: "q".into(),
        session_key: "s".into(),
        text: "Which?".into(),
        choices: vec!["yes".into()],
        takes_many: false,
    };
    context.routing().prompts.pending.insert(
        "p".into(),
        (
            Instant::now() + Duration::from_secs(60),
            "c".into(),
            Prompt::Question(q),
        ),
    );
    let event = super::event::Incoming::decode(
        &json!({"source":{"platform":"discord","chat_id":"c","user_id":"7"},"text":"button"}),
    )
    .event;
    context.answer(&event, ("p".into(), "other".into()), None);
    assert!(gateway.awaited.lock().unwrap().is_empty());
    assert_eq!(
        context.routing().prompts.acks.last().unwrap().1,
        "Only an admin or a listed approver can answer this approval."
    );
    context.settings.admitted.note("7");
    context.answer(&event, ("p".into(), "other".into()), None);
    assert_eq!(*gateway.awaited.lock().unwrap(), ["q"]);
}

#[cfg(test)]
fn authority_prompt(kind: &str, session: &str, id: &str) -> Prompt {
    let session_key = session.to_owned();
    match kind {
        "q" => Prompt::Question(Question {
            session_key,
            id: id.to_owned(),
            text: "question".into(),
            choices: vec![],
            takes_many: false,
        }),
        "slash" => Prompt::Slash(SlashConfirm {
            session_key,
            id: id.to_owned(),
            title: String::new(),
            text: String::new(),
        }),
        _ => Prompt::Command(CommandApproval {
            session_key,
            request_id: Some(id.to_owned()),
            command: "echo".into(),
            reason: String::new(),
            timeout_seconds: 60,
            smart_denied: false,
            answers: vec![ApprovalAnswer::Once, ApprovalAnswer::Deny],
        }),
    }
}

#[tokio::test]
async fn hermes_press_authority_uses_owner_requester_admission_and_choice() {
    use crate::{Gateway, RelayAnswerPolicy, RelayPromptAuthority, SessionSource};
    struct Owner;
    impl Gateway for Owner {
        fn handle_message(&self, _: MessageEvent) {}
        fn await_typed_answer(&self, _: &str) {}
        fn settings(&self) -> crate::ChannelSettings {
            crate::ChannelSettings {
                notices: crate::Notices::in_language("en").unwrap(),
                shows_warnings: true,
                proxies: None,
            }
        }
        fn relay_answer_policy(&self, src: &SessionSource) -> Option<RelayAnswerPolicy> {
            assert_eq!(
                src.relay.as_ref().unwrap().profile.as_deref(),
                Some("owner")
            );
            Some(RelayAnswerPolicy {
                enabled: true,
                admins: vec!["owner-admin".into()],
                allowed_commands: vec!["deny".into()],
            })
        }
        fn relay_prompt_authority(
            &self,
            _: &SessionSource,
            _: RelayPromptKind,
            session: &str,
            _: Option<&str>,
            _: &str,
        ) -> Option<RelayPromptAuthority> {
            Some(RelayPromptAuthority {
                requester_id: "alice".into(),
                approvers: (session == "narrow").then(|| vec!["listed".into()]),
                invocation_keys: vec!["reload".into()],
                ..Default::default()
            })
        }
    }
    let home = tempfile::tempdir().unwrap();
    let context = Context::new(
        super::RelaySettings::read(
            home.path().into(),
            &json!({"platforms":{"discord":{"extra":{"allow_admin_from":"satellite-admin","group_allow_admin_from":"satellite-admin"}}}}),
            |_| None,
        ),
        std::sync::Arc::new(Owner),
    );
    for (kind, session, actor, option, inbound, allowed) in [
        ("q", "s", "mallory", "other", false, false),
        ("q", "s", "alice", "other", false, true),
        ("q", "s", "bob", "other", true, true),
        ("exec", "s", "bob", "once", true, false),
        ("exec", "s", "bob", "deny", true, true),
        ("exec", "narrow", "satellite-admin", "once", true, false),
        ("exec", "narrow", "listed", "once", false, true),
        ("exec", "narrow", "alice", "once", false, true),
        ("slash", "s", "alice", "once", false, false),
        ("slash", "s", "owner-admin", "once", false, true),
    ] {
        let id = format!("{kind}-{session}-{actor}-{option}");
        let prompt = authority_prompt(kind, session, &id);
        context.routing().prompts.pending.insert(
            id.clone(),
            (Instant::now() + Duration::from_secs(60), "c".into(), prompt),
        );
        let event = super::event::Incoming::decode(
            &json!({"source":{"platform":"discord","chat_id":"c","user_id":actor,"profile":"owner","chat_type":"group"},"message_id":id,"prompt_response":{"prompt_id":id,"option_id":option}}),
        );
        if inbound {
            assert!(super::tests::takes(&context, event).await);
        } else {
            context.interaction(event).await;
        }
        let routing = context.routing();
        assert_eq!(routing.prompts.resolved.contains(&id), allowed, "{id}");
        assert_eq!(routing.prompts.pending.contains_key(&id), !allowed, "{id}");
        if !allowed && session == "s" && kind != "q" {
            assert!(
                routing
                    .prompts
                    .acks
                    .last()
                    .unwrap()
                    .1
                    .contains("admin-only")
            );
        }
    }
}

#[test]
fn hermes_slash_access_coerces_discord_policy_before_wildcard_approval() {
    let mut source = super::event::Incoming::decode(
        &json!({"source":{"platform":"discord","chat_id":"c","user_id":"7"},"text":"button"}),
    )
    .event
    .source;
    for (group, dm) in [(json!(123), json!([456])), (json!([" 123 "]), json!(456))] {
        let config = json!({"platforms":{"discord":{"extra":{
            "group_allow_admin_from":group, "allow_admin_from":dm,
            "group_user_allowed_commands":"/CoDeX_runtime, /commands, /reload_skills",
            "user_allowed_commands":["///"]
        }}}});
        let settings = super::RelaySettings::read(std::path::PathBuf::new(), &config, |_| None);
        for (kind, id) in [
            (crate::ChatKind::Direct, "456"),
            (crate::ChatKind::Group, "123"),
        ] {
            source.chat_kind = kind;
            let policy = settings.answer_policy(&source);
            assert_eq!(policy.admins, [id]);
            assert_eq!(
                policy.allowed_commands,
                ["model-runtime", "help-pages", "reload-skills"]
            );
            let authority = crate::RelayPromptAuthority::default();
            for actor in ["7", id] {
                assert_eq!(
                    authority
                        .refusal(
                            RelayPromptKind::Approval,
                            "once",
                            actor,
                            true,
                            &policy,
                            "en"
                        )
                        .is_none(),
                    actor == id
                );
            }
        }
    }
}

#[test]
fn hermes_blank_chat_type_grants_only_common_permissions() {
    for kind in [Value::Null, json!(""), json!("  ")] {
        let source = super::event::Incoming::decode(&json!({"source":{"platform":"discord","chat_id":"c","chat_type":kind},"text":"button"})).event.source;
        assert_eq!(source.chat_kind, crate::ChatKind::Ambiguous);
        for (dm, group, expected) in [("", "g", "g"), ("d", "", "d"), ("d,both", "g,both", "both")]
        {
            let config = json!({"platforms":{"discord":{"extra":{"allow_admin_from":dm,"group_allow_admin_from":group,"user_allowed_commands":"help,approve","group_user_allowed_commands":"deny,help"}}}});
            let policy = super::RelaySettings::read(std::path::PathBuf::new(), &config, |_| None)
                .answer_policy(&source);
            assert!(policy.enabled);
            assert_eq!(policy.admins, [expected]);
            if expected == "both" {
                assert_eq!(policy.allowed_commands, ["help"]);
            }
            let authority = crate::RelayPromptAuthority::default();
            assert_eq!(
                authority
                    .refusal(
                        RelayPromptKind::Approval,
                        "once",
                        "member",
                        true,
                        &policy,
                        "en"
                    )
                    .is_none(),
                expected == "d"
            );
        }
    }
}
