//! Telegram prompt rendering. The gateway owns pending approvals and questions.
//! The adapter binds each visible keyboard to the corresponding gateway entry.

mod callback;

use std::{
    collections::{BTreeSet, HashMap},
    sync::{
        Arc, LazyLock, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};

use serde_json::{Value, json};

use crate::{
    ApprovalAnswer, CommandApproval, Question, Recipient, SendError, SendResult, Sent,
    SlashConfirm, text::first_characters,
};

use super::{
    Core,
    api::{Api, Form},
    markdown,
    outbound::{self, Outbound},
    route::Route,
};

/// Localized strings from test-kit/telegram_oracle.py notices, MIT,
/// copyright 2025 Nous Research (test-kit/HERMES-LICENSE).
#[expect(
    clippy::expect_used,
    reason = "the checked-in language file is validated in the oracle tests"
)]
static WORDS: LazyLock<HashMap<String, HashMap<String, String>>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("notices.json")).expect("invalid Telegram notices")
});

pub(super) fn tr(language: &str, key: &str) -> &'static str {
    WORDS
        .get(language)
        .and_then(|table| table.get(key))
        .unwrap_or_else(|| &WORDS["en"][key])
}

pub(super) struct Controls {
    next: AtomicU64,
    cards: Mutex<HashMap<String, Card>>,
}

struct Card {
    chat: String,
    message: String,
    body: String,
    action: Action,
}

enum Action {
    Approval {
        request: Option<String>,
        session: String,
        allowed: Vec<ApprovalAnswer>,
    },
    Confirm {
        session: String,
    },
    Question {
        entry: Question,
        selected: BTreeSet<usize>,
    },
}

fn choice(answer: ApprovalAnswer) -> &'static str {
    match answer {
        ApprovalAnswer::Once => "once",
        ApprovalAnswer::Always => "always",
        ApprovalAnswer::Session => "session",
        ApprovalAnswer::Deny => "deny",
    }
}

fn html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#x27;")
}

fn fit(text: &str, max: usize, escape: fn(&str) -> String) -> String {
    let fits = |s: &str| escape(s).encode_utf16().count() <= max;
    if fits(text) {
        return text.to_owned();
    }
    let mut lower = 0;
    let mut upper = text.chars().count();
    while lower < upper {
        let mid = (lower + upper).div_ceil(2);
        if fits(first_characters(text, mid)) {
            lower = mid;
        } else {
            upper = mid - 1;
        }
    }
    format!("{}...", first_characters(text, lower))
}

fn deadline(lang: &str) -> String {
    html(&tr(lang, "deadline").replace("{window}", "5 minutes"))
}

fn approval_text(lang: &str, request: &CommandApproval, full: bool) -> (String, bool) {
    let header = format!("⚠️ <b>{}</b>\n\n<pre>", html(tr(lang, "header")));
    let label = format!("</pre>\n\n{}: ", html(tr(lang, "reason_label")));
    let suffix = format!("\n\n{}", deadline(lang));
    let key = if full {
        "truncated_full_above"
    } else {
        "truncated_deny_only"
    };
    let notice = format!(
        "\n\n{}",
        html(&tr(lang, key).replace("{total}", &request.command.chars().count().to_string()))
    );
    let room =
        4096usize.saturating_sub(format!("{header}{label}...{suffix}").encode_utf16().count());
    let reason = html(&fit(
        &request.reason,
        500.min(room.saturating_sub(notice.encode_utf16().count() + 123)),
        html,
    ));
    let budget = room.saturating_sub(reason.encode_utf16().count());
    let command = &request.command;
    let truncated = html(command).encode_utf16().count() > budget;
    let (preview, detail) = if truncated {
        (
            fit(
                command,
                budget.saturating_sub(notice.encode_utf16().count()),
                html,
            ),
            notice,
        )
    } else {
        (command.clone(), String::new())
    };
    (
        format!("{header}{}{label}{reason}{detail}{suffix}", html(&preview)),
        truncated,
    )
}

fn button(label: &str, callback: &str) -> Value {
    json!({"callback_data":callback,"text":label})
}

fn keyboard(buttons: &[Value]) -> Value {
    let rows: Vec<_> = buttons.chunks(2).collect();
    json!({"inline_keyboard":rows})
}

fn question_keyboard(lang: &str, entry: &Question, selected: &BTreeSet<usize>) -> Value {
    let id = &entry.id;
    let mut rows = Vec::new();
    for index in 0..entry.choices.len() {
        let number = index + 1;
        let item = if entry.takes_many {
            let mark = if selected.contains(&index) {
                "☑"
            } else {
                "☐"
            };
            button(&format!("{mark} {number}"), &format!("cl:{id}:t{index}"))
        } else {
            button(&number.to_string(), &format!("cl:{id}:{index}"))
        };
        rows.push(vec![item]);
    }
    rows.push(vec![button(
        tr(lang, "prompt.other"),
        &format!("cl:{id}:other"),
    )]);
    if entry.takes_many {
        rows.push(vec![button(
            tr(lang, "prompt.send"),
            &format!("cl:{id}:go"),
        )]);
    }
    json!({"inline_keyboard":rows})
}

impl Controls {
    #[cfg(test)]
    pub(super) fn seed(&self, id: u64) {
        self.next.store(id, Ordering::Relaxed);
    }
    pub fn new() -> Self {
        // A card left over from the previous process must not answer the next one.
        Self {
            next: AtomicU64::new(rand::random_range(1..=1_000_000_000_000)),
            cards: Mutex::default(),
        }
    }

    fn save(&self, key: String, card: Card) {
        self.cards
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, card);
    }
}

impl Outbound {
    async fn prompt(
        &self,
        api: &Api,
        to: &Recipient,
        body: &str,
        mode: &str,
        keyboard: Option<&Value>,
    ) -> Result<String, SendError> {
        let mut route = Route::prompt(to, &self.options)?;
        loop {
            let mut form = Form::chat(&to.chat_id);
            form.set("text", body);
            self.options.previews(&mut form);
            route.address(&mut form);
            form.set("parse_mode", mode);
            if let Some(markup) = keyboard {
                form.set_json("reply_markup", markup);
            }
            route.reply(&mut form);
            match api.call("sendMessage", &form).await {
                Ok(result) => {
                    return outbound::message_id(&result, "sendMessage")
                        .map_err(|err| SendError::new(err.text));
                }
                Err(err)
                    if matches!(route.topic, Some(super::route::Topic::Thread(_)))
                        && err.kind == super::api::Kind::BadRequest
                        && err.has(&["thread not found"]) =>
                {
                    self.prune(to, false);
                    route.clear_topic(&to.chat_id);
                }
                Err(err) => return Err(SendError::new(err.text)),
            }
        }
    }
}

impl Core {
    pub fn language(&self) -> &'static str {
        self.gateway.settings().notices.language()
    }

    fn remember(
        &self,
        key: String,
        to: &Recipient,
        message: String,
        body: String,
        action: Action,
    ) -> Sent {
        self.controls.save(
            key,
            Card {
                chat: to.chat_id.clone(),
                message: message.clone(),
                body,
                action,
            },
        );
        Sent::new(message)
    }

    pub async fn approval(
        &self,
        api: &Arc<Api>,
        to: &Recipient,
        request: &CommandApproval,
    ) -> SendResult {
        let lang = self.language();
        let (mut body, truncated) = approval_text(lang, request, true);
        let command = &request.command;
        let mut allowed = request.answers.clone();
        if truncated {
            let full = format!("```\n{command}\n```");
            if command.contains("```")
                || markdown::chunks(&markdown::format(&full), 4096).len() > 8
                || self.output.send(api, to, &full).await.is_err()
            {
                body = approval_text(lang, request, false).0;
                allowed.retain(|a| *a == ApprovalAnswer::Deny);
            }
        }
        let id = self.controls.next.fetch_add(1, Ordering::Relaxed);
        let buttons = allowed
            .iter()
            .map(|&answer| {
                let code = choice(answer);
                button(
                    tr(lang, &format!("approval.action_{code}")),
                    &format!("ea:{code}:{id}"),
                )
            })
            .collect::<Vec<_>>();
        let message = self
            .output
            .prompt(api, to, &body, "HTML", Some(&keyboard(&buttons)))
            .await?;
        let action = Action::Approval {
            request: request.request_id.clone(),
            session: request.session_key.clone(),
            allowed,
        };
        Ok(self.remember(format!("ea:{id}"), to, message, body, action))
    }

    pub async fn confirm(&self, api: &Api, to: &Recipient, request: &SlashConfirm) -> SendResult {
        let lang = self.language();
        let id = &request.id;
        let buttons = [
            ("approve_once", "once"),
            ("always_approve", "always"),
            ("cancel", "cancel"),
        ]
        .map(|(label, code)| {
            button(
                tr(lang, &format!("slash_confirm.{label}")),
                &format!("sc:{code}:{id}"),
            )
        });
        let body = markdown::format(&fit(&request.text, 4096 - 6, markdown::format));
        let message = self
            .output
            .prompt(api, to, &body, "MarkdownV2", Some(&keyboard(&buttons)))
            .await?;
        let action = Action::Confirm {
            session: request.session_key.clone(),
        };
        Ok(self.remember(format!("sc:{id}"), to, message, body, action))
    }

    pub async fn question(&self, api: &Api, to: &Recipient, entry: &Question) -> SendResult {
        use std::fmt::Write as _;
        let lang = self.language();
        let mut body = format!("❓ {}", html(&entry.text));
        let selected = BTreeSet::new();
        let keyboard = if entry.choices.is_empty() {
            None
        } else {
            body.push('\n');
            for (i, answer) in entry.choices.iter().enumerate() {
                let _written = write!(body, "\n{}. {}", i + 1, html(answer));
            }
            if entry.takes_many {
                let _written = write!(body, "\n\n<i>{}</i>", html(tr(lang, "prompt.multi_hint")));
            }
            Some(question_keyboard(lang, entry, &selected))
        };
        let message = self
            .output
            .prompt(api, to, &body, "HTML", keyboard.as_ref())
            .await?;
        let action = Action::Question {
            entry: entry.clone(),
            selected,
        };
        Ok(self.remember(format!("cl:{}", entry.id), to, message, body, action))
    }
}
