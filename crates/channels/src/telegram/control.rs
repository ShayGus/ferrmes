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

pub(crate) fn tr(language: &str, key: &str) -> &'static str {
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
    thread: Option<String>,
    message: String,
    body: String,
    action: Action,
    markup: Value,
}

enum Action {
    Picker {
        session: String,
        items: Vec<Value>,
        provider: Option<usize>,
    },
    Update {
        session: String,
    },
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

pub(crate) fn deadline(lang: &str, r: &CommandApproval) -> String {
    let s = r.timeout_seconds;
    let (count, unit) = if s != 0 && s.is_multiple_of(3600) {
        (s / 3600, "hour")
    } else if s != 0 && s.is_multiple_of(60) {
        (s / 60, "minute")
    } else {
        (s, "second")
    };
    let key = format!("{unit}_{}", if count == 1 { "one" } else { "other" });
    let window = tr(lang, &key).replace("{count}", &count.to_string());
    let mut line = tr(lang, "deadline").replace("{window}", &window);
    if r.smart_denied {
        line.push_str("\n\n");
        line.push_str(tr(lang, "smart_deny_line"));
    }
    line
}

fn approval_text(lang: &str, request: &CommandApproval, full: bool) -> (String, bool) {
    let header = format!("⚠️ <b>{}</b>\n\n<pre>", html(tr(lang, "header")));
    let label = format!("</pre>\n\n{}: ", html(tr(lang, "reason_label")));
    let suffix = format!("\n\n{}", html(&deadline(lang, request)));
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
        markup: Value,
    ) -> Sent {
        self.controls.save(
            key,
            Card {
                chat: to.chat_id.clone(),
                thread: to.thread_id.clone(),
                message: message.clone(),
                body,
                action,
                markup,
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
        if request.smart_denied {
            allowed.retain(|a| matches!(a, ApprovalAnswer::Once | ApprovalAnswer::Deny));
        }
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
        let body = body
            .strip_suffix(&format!("\n\n{}", html(&deadline(lang, request))))
            .unwrap_or(&body)
            .to_owned();
        Ok(self.remember(
            format!("ea:{id}"),
            to,
            message,
            body,
            action,
            keyboard(&buttons),
        ))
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
        Ok(self.remember(
            format!("sc:{id}"),
            to,
            message,
            body,
            action,
            keyboard(&buttons),
        ))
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
        Ok(self.remember(
            format!("cl:{}", entry.id),
            to,
            message,
            body,
            action,
            keyboard.unwrap_or_default(),
        ))
    }
}

fn has_button(markup: &Value, data: &str) -> bool {
    markup["inline_keyboard"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_array)
        .flatten()
        .any(|b| b["callback_data"] == data)
}

impl Controls {
    pub(super) fn restore(&self, query: &mut Value) {
        if !query["message"].is_null() {
            return;
        }
        let (Some(actor), Some(data)) = (query["from"]["id"].as_i64(), query["data"].as_str())
        else {
            return;
        };
        if actor <= 0 {
            return;
        }
        let cards = self.cards.lock().unwrap_or_else(PoisonError::into_inner);
        let mut matches = cards.values().filter(|card| {
            card.chat == actor.to_string()
                && card.thread.is_some()
                && has_button(&card.markup, data)
        });
        let Some(card) = matches.next() else {
            return;
        };
        if matches.next().is_some() {
            return;
        }
        if let (Ok(id), Some(thread)) = (
            card.message.parse::<i64>(),
            card.thread
                .as_ref()
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|t| *t > 0),
        ) {
            query["message"] = json!({"chat":{"id":actor,"type":"private"},"message_thread_id":thread,"is_topic_message":true,"message_id":id,"text":card.body,"entities":[{"type":"bold"}]});
        }
    }
}

fn model_keyboard(
    items: &[Value],
    provider: Option<usize>,
    page: usize,
    group: Option<&str>,
) -> Value {
    let mut buttons = Vec::new();
    let (size, prefix) = if let Some(index) = provider {
        for (i, m) in items[index]["models"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            buttons.push(button(m.as_str().unwrap_or_default(), &format!("mm:{i}")));
        }
        (8, "mg")
    } else {
        let mut seen = BTreeSet::new();
        for item in items {
            let slug = item["slug"].as_str().unwrap_or_default();
            if let Some(id) = item["group_id"].as_str() {
                if group.is_none() {
                    if seen.insert(id) {
                        buttons.push(button(
                            item["group_name"].as_str().unwrap_or(id),
                            &format!("mpg:{id}"),
                        ));
                    }
                    continue;
                }
                if group != Some(id) {
                    continue;
                }
            } else if group.is_some() {
                continue;
            }
            let count = item["total_models"]
                .as_u64()
                .unwrap_or_else(|| item["models"].as_array().map_or(0, |m| m.len() as u64));
            let name = item["name"].as_str().unwrap_or(slug);
            let mark = if item["is_current"] == true {
                "✓ "
            } else {
                ""
            };
            buttons.push(button(
                &format!("{mark}{name} ({count})"),
                &format!("mp:{slug}"),
            ));
        }
        (10, "mpv")
    };
    let pages = buttons.len().div_ceil(size).max(1);
    let page = page.min(pages - 1);
    let visible = buttons
        .into_iter()
        .skip(page * size)
        .take(size)
        .collect::<Vec<_>>();
    let mut rows = visible
        .chunks(if provider.is_some() { 1 } else { 2 })
        .map(|v| v.to_vec())
        .collect::<Vec<_>>();
    if pages > 1 {
        let mut nav = Vec::new();
        if page > 0 {
            nav.push(button("◀ Prev", &format!("{prefix}:{}", page - 1)));
        }
        nav.push(button(
            &format!("{}/{}", page + 1, pages),
            &format!("{prefix}:{page}"),
        ));
        if page + 1 < pages {
            nav.push(button("Next ▶", &format!("{prefix}:{}", page + 1)));
        }
        rows.push(nav);
    }
    let mut end = Vec::new();
    if provider.is_some() || group.is_some() {
        end.push(button("◀ Back", "mb"));
    }
    end.push(button("Cancel", "mx"));
    rows.push(end);
    json!({"inline_keyboard":rows})
}

impl super::TelegramChannel {
    async fn send_control(
        &self,
        to: &Recipient,
        key: String,
        title: &str,
        markup: Value,
        action: Action,
    ) -> SendResult {
        let api = self.api()?;
        let body = markdown::format(title);
        let message = self
            .core
            .output
            .prompt(&api, to, &body, "MarkdownV2", Some(&markup))
            .await?;
        Ok(self.core.remember(key, to, message, body, action, markup))
    }

    pub async fn send_choice_picker(
        &self,
        to: &Recipient,
        title: &str,
        choices: Vec<Value>,
        session: &str,
    ) -> SendResult {
        if choices.is_empty() {
            return Err(SendError::new("No choices"));
        }
        let buttons = choices
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let mark = if item["is_current"] == true {
                    "✓ "
                } else {
                    ""
                };
                let label = item["label"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .or_else(|| item["value"].as_str())
                    .unwrap_or_default();
                button(&format!("{mark}{label}"), &format!("cp:{i}"))
            })
            .collect::<Vec<_>>();
        self.send_control(
            to,
            format!("choice:{}", to.chat_id),
            title,
            keyboard(&buttons),
            Action::Picker {
                session: session.into(),
                items: choices,
                provider: None,
            },
        )
        .await
    }

    pub async fn send_model_picker(
        &self,
        to: &Recipient,
        providers: Vec<Value>,
        model: &str,
        provider: &str,
        session: &str,
    ) -> SendResult {
        let markup = model_keyboard(&providers, None, 0, None);
        self.send_control(
            to,
            format!("model:{}", to.chat_id),
            &format!("Current model: {model} ({provider})\n\nSelect a provider:"),
            markup,
            Action::Picker {
                session: session.into(),
                items: providers,
                provider: None,
            },
        )
        .await
    }

    pub async fn send_update_prompt(
        &self,
        to: &Recipient,
        prompt: &str,
        default: &str,
        session: &str,
    ) -> SendResult {
        let id = self.core.controls.next.fetch_add(1, Ordering::Relaxed);
        let hint = if default.is_empty() {
            String::new()
        } else {
            format!(" (default: {default})")
        };
        self.core
            .controls
            .cards
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove("update");
        self.send_control(
            to,
            "update".into(),
            &format!("☤ *Update needs your input:*\n\n{prompt}{hint}"),
            keyboard(&[
                button("✓ Yes", &format!("update_prompt:y:{id}")),
                button("✗ No", &format!("update_prompt:n:{id}")),
            ]),
            Action::Update {
                session: session.into(),
            },
        )
        .await
    }
}

#[test]
fn hermes_missing_message_binds_unique_private_topic() {
    let controls = Controls::new();
    let card = |chat: &str| Card {
        chat: chat.into(),
        thread: Some("4".into()),
        message: "17".into(),
        body: "pick".into(),
        action: Action::Confirm {
            session: "s".into(),
        },
        markup: keyboard(&[button("yes", "sc:once:q")]),
    };
    let mut query = json!({"from":{"id":7},"data":"sc:once:q"});
    controls.save("foreign".into(), card("8"));
    controls.restore(&mut query);
    assert!(query["message"].is_null());
    controls.save("mine".into(), card("7"));
    controls.restore(&mut query);
    assert_eq!(query["message"]["message_id"], 17);
    query["message"] = Value::Null;
    controls.save("another".into(), card("7"));
    controls.restore(&mut query);
    assert!(query["message"].is_null());
}
