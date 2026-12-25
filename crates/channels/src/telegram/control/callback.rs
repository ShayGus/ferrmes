//! Claim a keyboard only after the profile authorizes its actor. Requester
//! refusals return the entry to the pending map for the rightful actor.

use serde_json::{Value, json};

use crate::{ChatKind, Recipient, text::first_characters, wire_json};

use super::{
    Action, Api, ApprovalAnswer, Card, Core, Form, PoisonError, choice, deadline, html, markdown,
    question_keyboard, tr,
};

struct Tap<'a> {
    query: &'a str,
    actor: String,
    user: &'a str,
    chat: String,
    message: String,
    body: &'a str,
    formatted: bool,
    thread: Option<String>,
    kind: ChatKind,
    operation: &'a str,
    id: &'a str,
    code: &'a str,
}

impl<'a> Tap<'a> {
    fn read(query: &'a Value, lang: &str) -> Option<Self> {
        let message = &query["message"];
        let actor = query["from"]["id"].as_i64()?.to_string();
        let user = query["from"]["first_name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| tr(lang, "user_fallback"));
        let chat = message["chat"]["id"]
            .as_i64()
            .map_or_else(|| actor.clone(), |id| id.to_string());
        let thread = message["message_thread_id"]
            .as_i64()
            .map(|id| id.to_string());
        let kind = match message["chat"]["type"].as_str() {
            Some("supergroup") if thread.is_some() => ChatKind::Forum,
            Some("group" | "supergroup") => ChatKind::Group,
            Some("channel") => ChatKind::Channel,
            _ => ChatKind::Direct,
        };
        let (operation, tail) = query["data"].as_str()?.split_once(':')?;
        let (a, b) = tail.split_once(':')?;
        let (id, code) = if operation == "cl" { (a, b) } else { (b, a) };
        Some(Self {
            query: query["id"].as_str()?,
            actor,
            user,
            chat,
            thread,
            kind,
            operation,
            id,
            code,
            message: message["message_id"]
                .as_i64()
                .map_or_else(String::new, |id| id.to_string()),
            body: message["text"].as_str().unwrap_or_default(),
            formatted: message["entities"]
                .as_array()
                .is_some_and(|v| !v.is_empty()),
        })
    }

    async fn toast(&self, api: &Api, text: &str, alert: bool) {
        let mut form = Form::new();
        form.set("callback_query_id", self.query);
        form.set("text", first_characters(text, 200));
        if alert {
            form.set("show_alert", "true");
        }
        // An expired callback can still have resolved the gateway entry.
        let _answered = api.call("answerCallbackQuery", &form).await;
    }

    async fn edit(
        &self,
        api: &Api,
        text: &str,
        mode: &str,
    ) -> Result<(), super::super::api::Error> {
        let mut form = Form::new();
        form.set("text", text);
        form.set("chat_id", &self.chat);
        form.set("message_id", &self.message);
        form.set("parse_mode", mode);
        api.call("editMessageText", &form).await.map(|_| ())
    }

    async fn decided(&self, api: &Api, lang: &str, body: &str, label: &str, expired: bool) {
        self.toast(api, label, false).await;
        let summary = if expired {
            tr(lang, "approval.expired_detail").replace("{label}", label)
        } else {
            tr(lang, "approval.resolved_by_user")
                .replace("{label}", label)
                .replace("{user}", self.user)
        };
        let prefix = if self.operation == "sc" || !self.formatted {
            html(self.body)
        } else {
            body.replace(&format!("\n\n{}", deadline(lang)), "")
        };
        if !prefix.is_empty() {
            let text = format!("{prefix}\n\n— {}", html(&summary));
            let result = self.edit(api, &text, "HTML").await;
            if !result.is_err_and(|e| e.kind == super::super::api::Kind::BadRequest) {
                return;
            }
        }
        let _edited = self
            .edit(api, &markdown::format(&summary), "MarkdownV2")
            .await;
    }
}

enum Resolution {
    Decision(Option<String>, Option<String>),
    Typed,
    Answer(String, bool),
    Toggle(Value, usize, usize),
    Retry(String, bool),
}

fn selected(entry: &crate::Question, selected: &std::collections::BTreeSet<usize>) -> Vec<String> {
    selected
        .iter()
        .filter_map(|&i| entry.choices.get(i))
        .map(|s| s.trim().to_owned())
        .collect()
}

impl Core {
    fn permitted(&self, tap: &Tap<'_>) -> bool {
        let gates = &self.settings.gates.senders;
        self.gateway
            .is_sender_authorized(&tap.actor, tap.kind, &tap.chat)
            .unwrap_or_else(|| {
                if gates.profile_users.is_empty() {
                    gates.callback_allow_all
                } else {
                    gates.profile_users.contains("*") || gates.profile_users.contains(&tap.actor)
                }
            })
    }

    fn resolve(&self, tap: &Tap<'_>, card: &mut Card, lang: &str) -> Resolution {
        let invalid = || Resolution::Retry(tr(lang, "prompt.invalid_choice").to_owned(), false);
        match &mut card.action {
            Action::Approval {
                session,
                request,
                allowed,
            } => {
                let Some(answer) = allowed.iter().copied().find(|&a| choice(a) == tap.code) else {
                    return invalid();
                };
                match self
                    .gateway
                    .resolve_approval(session, request.as_deref(), &tap.actor, answer)
                {
                    Err(text) => Resolution::Retry(text, true),
                    Ok(resolved) => Resolution::Decision(
                        resolved.then(|| format!("approval.resolved_{}", tap.code)),
                        None,
                    ),
                }
            }
            Action::Confirm { session } => {
                let answer = match tap.code {
                    "once" => ApprovalAnswer::Once,
                    "always" => ApprovalAnswer::Always,
                    "cancel" => ApprovalAnswer::Deny,
                    _ => return invalid(),
                };
                match self
                    .gateway
                    .resolve_slash_confirm(session, tap.id, &tap.actor, answer)
                {
                    Err(text) => Resolution::Retry(text, true),
                    Ok(response) => Resolution::Decision(
                        Some(format!("slash_confirm.resolved_{}", tap.code)),
                        response,
                    ),
                }
            }
            Action::Question {
                entry,
                selected: active,
            } => self.choose(tap, entry, active, lang),
        }
    }

    fn choose(
        &self,
        tap: &Tap<'_>,
        entry: &crate::Question,
        active: &mut std::collections::BTreeSet<usize>,
        lang: &str,
    ) -> Resolution {
        let invalid = || Resolution::Retry(tr(lang, "prompt.invalid_choice").to_owned(), false);
        if let Some(text) = self.gateway.question_refusal(tap.id, &tap.actor) {
            return Resolution::Retry(text, true);
        }
        if tap.code == "other" {
            active.clear();
            return if self.gateway.try_await_typed_answer(tap.id) {
                Resolution::Typed
            } else {
                Resolution::Answer(String::new(), false)
            };
        }
        let toggle = tap
            .code
            .strip_prefix('t')
            .and_then(|s| s.parse::<usize>().ok());
        let pending = self.gateway.question_pending(tap.id);
        if (toggle.is_some() || tap.code == "go") && (!entry.takes_many || !pending) {
            return Resolution::Answer(String::new(), false);
        }
        if let Some(index) = toggle {
            if index >= entry.choices.len() {
                return invalid();
            }
            if !active.remove(&index) {
                active.insert(index);
            }
            return Resolution::Toggle(question_keyboard(lang, entry, active), active.len(), index);
        }
        let (value, shown) = if tap.code == "go" {
            let values = selected(entry, active);
            if values.is_empty() {
                return Resolution::Retry(tr(lang, "prompt.select_one").to_owned(), false);
            }
            (wire_json::utf8(&json!(values), false), values.join(", "))
        } else {
            let Ok(index) = tap.code.parse::<usize>() else {
                return invalid();
            };
            let value = entry
                .choices
                .get(index)
                .filter(|_| pending)
                .cloned()
                .unwrap_or_else(|| format!("choice {}", index.saturating_add(1)));
            (value.clone(), value)
        };
        let resolved =
            self.gateway
                .resolve_question(&entry.session_key, &entry.id, &tap.actor, &value);
        Resolution::Answer(shown, resolved)
    }

    pub async fn callback(&self, api: &Api, query: &Value) {
        let lang = self.language();
        let data = query["data"].as_str().unwrap_or_default();
        if !["ea:", "sc:", "cl:"]
            .iter()
            .any(|prefix| data.starts_with(prefix))
        {
            if let Some(id) = query["id"].as_str() {
                let mut form = Form::new();
                form.set("callback_query_id", id);
                let _answered = api.call("answerCallbackQuery", &form).await;
            }
            return;
        }
        let Some(tap) = Tap::read(query, lang) else {
            return;
        };
        if query["message"].is_null() {
            return tap
                .toast(api, tr(lang, "slash_confirm.already_resolved"), false)
                .await;
        }
        if tap.operation == "ea" && tap.id.parse::<u64>().is_err() {
            return tap
                .toast(api, tr(lang, "approval.toast_invalid_data"), false)
                .await;
        }
        if !self.permitted(&tap) {
            return tap
                .toast(
                    api,
                    &tr(lang, "unauthorized").replace("{platform}", "telegram"),
                    false,
                )
                .await;
        }
        let key = format!("{}:{}", tap.operation, tap.id);
        let claimed = self
            .controls
            .cards
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&key);
        let Some(card) = claimed else {
            let stale = if tap.operation == "ea" {
                "approval.toast_already_resolved"
            } else {
                "slash_confirm.already_resolved"
            };
            return tap.toast(api, tr(lang, stale), false).await;
        };
        if card.chat != tap.chat || card.message != tap.message {
            self.controls.save(key, card);
            return tap
                .toast(api, tr(lang, "prompt.invalid_choice"), false)
                .await;
        }
        self.apply(api, tap, key, card, lang).await;
    }

    async fn apply(&self, api: &Api, tap: Tap<'_>, key: String, mut card: Card, lang: &str) {
        match self.resolve(&tap, &mut card, lang) {
            Resolution::Retry(message, alert) => {
                self.controls.save(key, card);
                tap.toast(api, &message, alert).await;
            }
            Resolution::Decision(label, response) => {
                tap.decided(
                    api,
                    lang,
                    &card.body,
                    tr(lang, label.as_deref().unwrap_or("approval.expired")),
                    label.is_none(),
                )
                .await;
                if let Some(response) = response.filter(|s| !s.is_empty()) {
                    let mut to = Recipient::chat(&tap.chat);
                    if tap.thread.is_some() && tap.kind == ChatKind::Direct {
                        to.reply_to = Some(tap.message);
                    }
                    to.thread_id = tap.thread;
                    let _sent = self
                        .output
                        .prompt(api, &to, &markdown::format(&response), "MarkdownV2", None)
                        .await;
                }
            }
            Resolution::Toggle(markup, count, index) => {
                let mut form = Form::chat(&tap.chat);
                form.set("message_id", &tap.message);
                form.set_json("reply_markup", &markup);
                let result = api.call("editMessageReplyMarkup", &form).await;
                if !self.gateway.question_pending(tap.id) {
                    return tap.show_answer(api, lang, "", false).await;
                }
                let note = if result.is_err_and(|e| {
                    e.kind != super::super::api::Kind::Uncertain && !e.has(&["not modified"])
                }) {
                    if let Action::Question { selected, .. } = &mut card.action
                        && !selected.remove(&index)
                    {
                        selected.insert(index);
                    }
                    tr(lang, "prompt.toggle_failed").to_owned()
                } else {
                    tr(lang, "prompt.selected_count").replace("{count}", &count.to_string())
                };
                self.controls.save(key, card);
                tap.toast(api, &note, false).await;
            }
            Resolution::Typed => {
                self.controls.save(key, card);
                tap.toast(api, tr(lang, "prompt.type_answer"), false).await;
                let awaiting = tr(lang, "prompt.awaiting_typed").replace("{user}", tap.user);
                let _edited = tap
                    .edit(
                        api,
                        &format!("❓ {}\n\n<i>{}</i>", tap.body, html(&awaiting)),
                        "HTML",
                    )
                    .await;
            }
            Resolution::Answer(shown, ok) => tap.show_answer(api, lang, &shown, ok).await,
        }
    }
}

impl Tap<'_> {
    async fn show_answer(&self, api: &Api, lang: &str, shown: &str, ok: bool) {
        let (label, body) = if ok {
            (
                format!("✓ {}", first_characters(shown, 60)),
                format!("<b>{}:</b> {}", html(self.user), html(shown)),
            )
        } else {
            (
                tr(lang, "prompt.expired_toast").to_owned(),
                format!("<i>{}</i>", html(tr(lang, "prompt.expired_body"))),
            )
        };
        self.toast(api, &label, false).await;
        let _edited = self
            .edit(api, &format!("❓ {}\n\n{body}", html(self.body)), "HTML")
            .await;
    }
}
