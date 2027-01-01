//! Telegram prompt rendering. The gateway owns pending approvals and questions.
//! The adapter binds each visible keyboard to the corresponding gateway entry.

mod callback;
mod vault;

use std::{
    collections::{BTreeSet, HashMap},
    sync::{
        Arc, LazyLock, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};

use serde_json::{Value, json};

use crate::{
    ApprovalAnswer, CommandApproval, Picker, Question, Recipient, SendError, SendResult, Sent,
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
    vault: Mutex<vault::Cards>,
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
        picker: Arc<dyn Picker>,
        items: Vec<Value>,
        /// The provider whose models the card showed last.
        provider: Option<usize>,
        provider_page: usize,
        heading: String,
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
            vault: Mutex::default(),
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

    /// The same after a tap that took its time. A newer card with this key stays.
    fn put_back(&self, key: String, card: Card) {
        self.cards
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(key)
            .or_insert(card);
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
        self.prompt_message(api, to, body, Some(mode), keyboard)
            .await
            .map(|(_, id)| id)
    }

    async fn plain_prompt(
        &self,
        api: &Api,
        to: &Recipient,
        body: &str,
    ) -> Result<String, SendError> {
        self.prompt_message(api, to, body, None, None)
            .await
            .map(|(_, id)| id)
    }

    async fn prompt_message(
        &self,
        api: &Api,
        to: &Recipient,
        body: &str,
        mode: Option<&str>,
        keyboard: Option<&Value>,
    ) -> Result<(String, String), SendError> {
        let mut route = Route::prompt(to, &self.options)?;
        loop {
            let mut form = Form::chat(&to.chat_id);
            form.set("text", body);
            self.options.previews(&mut form);
            route.address(&mut form);
            if let Some(mode) = mode {
                form.set("parse_mode", mode);
            }
            if let Some(markup) = keyboard {
                form.set_json("reply_markup", markup);
            }
            route.reply(&mut form);
            match api.call("sendMessage", &form).await {
                Ok(result) => {
                    let chat = result["chat"]["id"]
                        .as_i64()
                        .map_or_else(|| to.chat_id.clone(), |id| id.to_string());
                    return outbound::message_id(&result, "sendMessage")
                        .map(|id| (chat, id))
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

fn short_model_label(id: &str, prefix: &str, room: usize) -> String {
    let name = id
        .strip_prefix(prefix)
        .unwrap_or(id)
        .rsplit('/')
        .next()
        .unwrap_or_default();
    let n = name.chars().count();
    if n <= room {
        return name.to_owned();
    }
    let head = (room / 3).max(4);
    format!(
        "{}…{}",
        name.chars().take(head).collect::<String>(),
        name.chars().skip(n - room + head + 1).collect::<String>()
    )
}

fn model_labels(provider: &Value) -> Vec<String> {
    let ids: Vec<_> = provider["models"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| v.as_str().unwrap_or_default())
        .collect();
    let mut prefix = "";
    if ids.len() > 1 && ids.iter().any(|m| m.chars().count() > 44) {
        for (i, _) in ids[0].match_indices('.') {
            let candidate = &ids[0][..=i];
            if ids
                .iter()
                .all(|id| id.starts_with(candidate) && id.len() > candidate.len())
            {
                prefix = candidate;
            } else {
                break;
            }
        }
    }
    let initial: Vec<_> = ids
        .iter()
        .map(|id| short_model_label(id, prefix, 44))
        .collect();
    let mut labels = Vec::new();
    let mut suffixes = Vec::new();
    for (i, &id) in ids.iter().enumerate() {
        let suffix = provider["model_labels"][id]
            .as_str()
            .filter(|s| !s.is_empty())
            .map_or_else(String::new, |v| format!(" · {v}"));
        let room = 44usize.saturating_sub(suffix.chars().count()).max(6);
        let mut name = short_model_label(id, prefix, room);
        let others = ids
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i && initial[*j] == initial[i]);
        if let Some(diff) = others
            .map(|(_, other)| {
                if *other == id {
                    0
                } else {
                    id.chars()
                        .zip(other.chars())
                        .take_while(|(a, b)| a == b)
                        .count()
                }
            })
            .max()
        {
            let n = id.chars().count();
            name = if n <= room {
                id.to_owned()
            } else if diff < room - 4 {
                format!("{}…", id.chars().take(room - 1).collect::<String>())
            } else {
                let head = (room / 4).max(4);
                let start = diff.saturating_sub(4).max(head + 1);
                let mut body = id
                    .chars()
                    .skip(start)
                    .take(room - head - 1)
                    .collect::<String>();
                if start + body.chars().count() < n {
                    body.pop();
                    body.push('…');
                }
                format!("{}…{body}", id.chars().take(head).collect::<String>())
            };
        }
        labels.push(format!("{name}{suffix}"));
        suffixes.push(suffix);
    }
    let mut counts = HashMap::new();
    for label in &labels {
        *counts.entry(label.clone()).or_insert(0) += 1;
    }
    for (i, label) in labels.iter_mut().enumerate() {
        if counts[label.as_str()] > 1 {
            let tag = format!(" #{}{}", i + 1, suffixes[i]);
            let room = 44usize.saturating_sub(tag.chars().count());
            let id = ids[i];
            let name = if id.chars().count() > room {
                format!(
                    "{}…",
                    id.chars().take(room.saturating_sub(1)).collect::<String>()
                )
            } else {
                id.to_owned()
            };
            *label = format!("{name}{tag}");
        }
    }
    labels
}

fn model_keyboard(
    items: &[Value],
    provider: Option<usize>,
    page: usize,
    group: Option<&str>,
    lang: &str,
) -> (Value, String) {
    let mut buttons = Vec::new();
    let (size, prefix) = if let Some(index) = provider {
        for (i, label) in model_labels(&items[index]).iter().enumerate() {
            buttons.push(button(label, &format!("mm:{i}")));
        }
        (8, "mg")
    } else {
        let mut seen = BTreeSet::new();
        for item in items {
            let slug = item["slug"].as_str().unwrap_or_default();
            if let Some(id) = item["group_id"].as_str() {
                if group.is_none() {
                    if seen.insert(id) {
                        let members = items.iter().filter(|m| m["group_id"] == id);
                        let mark = if members.clone().any(|m| m["is_current"] == true) {
                            "✓ "
                        } else {
                            ""
                        };
                        let count: u64 = members
                            .map(|m| {
                                m["total_models"].as_u64().unwrap_or_else(|| {
                                    m["models"].as_array().map_or(0, |v| v.len() as u64)
                                })
                            })
                            .sum();
                        let name = item["group_name"].as_str().unwrap_or(id);
                        buttons.push(button(
                            &format!("{mark}{name} ▸ ({count})"),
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
    let total = buttons.len();
    let pages = buttons.len().div_ceil(size).max(1);
    let page = page.min(pages - 1);
    let visible = buttons
        .into_iter()
        .skip(page * size)
        .take(size)
        .collect::<Vec<_>>();
    let mut rows = visible
        .chunks(if provider.is_some() { 1 } else { 2 })
        .map(<[serde_json::Value]>::to_vec)
        .collect::<Vec<_>>();
    if pages > 1 {
        let mut nav = Vec::new();
        if page > 0 {
            nav.push(button(
                tr(lang, "picker.prev"),
                &format!("{prefix}:{}", page - 1),
            ));
        }
        nav.push(button(&format!("{}/{}", page + 1, pages), "mx:noop"));
        if page + 1 < pages {
            nav.push(button(
                tr(lang, "picker.next"),
                &format!("{prefix}:{}", page + 1),
            ));
        }
        rows.push(nav);
    }
    let mut end = Vec::new();
    if provider.is_some() || group.is_some() {
        end.push(button(tr(lang, "picker.back"), "mb"));
    }
    end.push(button(tr(lang, "picker.cancel"), "mx"));
    rows.push(end);
    let info = if pages > 1 {
        tr(lang, "picker.page_info")
            .replace("{start}", &(page * size + 1).to_string())
            .replace("{end}", &total.min((page + 1) * size).to_string())
            .replace("{total}", &total.to_string())
    } else {
        String::new()
    };
    (json!({"inline_keyboard":rows}), info)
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

    /// Sends a card with one button for each choice: `value`, `label` and `is_current`.
    ///
    /// # Errors
    /// Returns an error if the list is empty, the bot is offline or Telegram cannot deliver the keyboard.
    pub async fn send_choice_picker(
        &self,
        to: &Recipient,
        title: &str,
        choices: Vec<Value>,
        picker: Arc<dyn Picker>,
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
                picker,
                items: choices,
                provider_page: 0,
                heading: String::new(),
                provider: None,
            },
        )
        .await
    }

    /// Sends the card with the providers and their models.
    ///
    /// # Errors
    /// Returns an error if the bot is offline or Telegram cannot deliver the keyboard.
    pub async fn send_model_picker(
        &self,
        to: &Recipient,
        providers: Vec<Value>,
        model: &str,
        provider: &str,
        picker: Arc<dyn Picker>,
    ) -> SendResult {
        let lang = self.core.language();
        let (markup, info) = model_keyboard(&providers, None, 0, None, lang);
        let model = if model.is_empty() {
            tr(lang, "picker.unknown_model")
        } else {
            model
        };
        let name = providers
            .iter()
            .find(|p| p["slug"] == provider)
            .and_then(|p| p["name"].as_str())
            .unwrap_or(provider);
        let heading = format!(
            "⚙ *{}*\n\n{}\n{}\n\n{}",
            tr(lang, "picker.title"),
            tr(lang, "picker.current_model").replace("{model}", &format!("\x60{model}\x60")),
            tr(lang, "picker.provider_label").replace("{provider}", name),
            tr(lang, "picker.select_provider")
        );
        self.send_control(
            to,
            format!("model:{}", to.chat_id),
            &format!("{heading}{info}"),
            markup,
            Action::Picker {
                picker,
                items: providers,
                provider_page: 0,
                heading,
                provider: None,
            },
        )
        .await
    }

    /// Replaces the pending update prompt with a new yes-or-no question.
    ///
    /// # Errors
    /// Returns an error if the bot is offline or Telegram cannot deliver the prompt.
    pub async fn send_update_prompt(
        &self,
        to: &Recipient,
        prompt: &str,
        default: &str,
        session: &str,
    ) -> SendResult {
        let lang = self.core.language();
        let id = self.core.controls.next.fetch_add(1, Ordering::Relaxed);
        let hint = if default.is_empty() {
            String::new()
        } else {
            tr(lang, "prompt.default_hint").replace("{default}", default)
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
            &format!("❖ *{}*\n\n{prompt}{hint}", tr(lang, "prompt.update_header")),
            keyboard(&[
                button(tr(lang, "prompt.affirm"), &format!("update_prompt:y:{id}")),
                button(tr(lang, "prompt.negate"), &format!("update_prompt:n:{id}")),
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

#[test]
fn hermes_picker_distinguishes_models_and_retains_plan_chips() {
    let row = json!({"models":["org/a","else/a","b"],"model_labels":{"b":"3×"}});
    assert_eq!(model_labels(&row), ["org/a", "else/a", "b · 3×"]);
    let (markup, info) = model_keyboard(
        &[json!({"models":["0","1","2","3","4","5","6","7","8"]})],
        Some(0),
        1,
        None,
        "en",
    );
    assert_eq!(info, " (9–9 of 9)");
    assert_eq!(markup["inline_keyboard"][0][0]["callback_data"], "mm:8");
    assert_eq!(tr("es", "relay.confirm_approve_once"), "Aprobar una vez");
}
