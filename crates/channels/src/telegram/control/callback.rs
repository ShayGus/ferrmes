//! Claim a keyboard only after the profile authorizes its actor. Requester
//! refusals return the entry to the pending map for the rightful actor.

use serde_json::{Value, json};

use crate::{ChatKind, Recipient, text::first_characters, wire_json};

use super::{
    Action, Api, ApprovalAnswer, Card, Core, Form, PoisonError, choice, html, markdown,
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
    /// The topic of a forum, and no thread of replies.
    topic: Option<String>,
    kind: ChatKind,
    operation: &'a str,
    id: &'a str,
    code: &'a str,
}

impl<'a> Tap<'a> {
    fn recognizes(data: &str) -> bool {
        [
            "ea:",
            "sc:",
            "cl:",
            "cp:",
            "mp:",
            "mpg:",
            "mpv:",
            "mm:",
            "mc:",
            "mg:",
            "update_prompt:",
            "gt:",
            "mb",
            "mx",
        ]
        .iter()
        .any(|prefix| data.starts_with(prefix))
    }

    fn is_for_a_picker(&self) -> bool {
        !matches!(self.operation, "ea" | "sc" | "cl" | "gt" | "update_prompt")
    }

    /// Whether Telegram still shows the answer of this tap.
    async fn answer(&self, api: &Api, text: Option<&str>, alert: bool) -> bool {
        let mut form = Form::new();
        form.set("callback_query_id", self.query);
        if let Some(text) = text {
            form.set("text", first_characters(text, 200));
        }
        if alert {
            form.set("show_alert", "true");
        }
        let answered = api.call("answerCallbackQuery", &form).await;
        !answered.is_err_and(|error| {
            error.kind == super::super::api::Kind::BadRequest
                && error.has(&[
                    "query is too old",
                    "query id is invalid",
                    "response timeout expired",
                ])
        })
    }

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
        let data = query["data"].as_str()?;
        let (operation, tail) = data.split_once(':').unwrap_or((data, ""));
        let (id, code) = match operation {
            "ea" | "sc" | "gt" | "update_prompt" => {
                let (a, b) = tail.split_once(':')?;
                (b, a)
            }
            "cl" => tail.split_once(':')?,
            "cp" => ("choice", tail),
            _ => ("model", tail),
        };
        Some(Self {
            query: query["id"].as_str()?,
            actor,
            user,
            chat,
            topic: thread
                .clone()
                .filter(|_| message["is_topic_message"] == true),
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
        // An expired callback can still have resolved the gateway entry.
        let _is_shown = self.answer(api, Some(text), alert).await;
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
            body.to_owned()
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
    fn resolve(&self, tap: &Tap<'_>, card: &mut Card, lang: &str) -> Resolution {
        let invalid = || Resolution::Retry(tr(lang, "prompt.invalid_choice").to_owned(), false);
        match &mut card.action {
            Action::Picker { .. } | Action::Update { .. } => invalid(),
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
        if !Tap::recognizes(data) {
            if let Some(id) = query["id"].as_str() {
                let mut form = Form::new();
                form.set("callback_query_id", id);
                let _answered = api.call("answerCallbackQuery", &form).await;
            }
            return;
        }
        let Some(tap) = Tap::read(query, lang) else {
            if let Some(id) = query["id"].as_str() {
                let mut form = Form::new();
                if data.starts_with("gt:") {
                    form.set("text", tr(lang, "gmail_triage.invalid_data"));
                }
                form.set("callback_query_id", id);
                let _answered = api.call("answerCallbackQuery", &form).await;
            }
            return;
        };
        if query["message"].is_null() && tap.operation != "gt" {
            let key = if tap.is_for_a_picker() {
                "picker.expired_rerun"
            } else {
                "slash_confirm.already_resolved"
            };
            return tap.toast(api, tr(lang, key), false).await;
        }
        if tap.operation == "ea" && tap.id.parse::<u64>().is_err() {
            return tap
                .toast(api, tr(lang, "approval.toast_invalid_data"), false)
                .await;
        }
        if !self
            .control_authorized(
                &tap.actor,
                tap.kind,
                &tap.chat,
                tap.thread.as_deref(),
                query["from"]["is_bot"] == true,
            )
            .await
        {
            return tap
                .toast(
                    api,
                    &tr(lang, "unauthorized").replace("{platform}", "telegram"),
                    false,
                )
                .await;
        }
        if tap.operation == "gt" {
            return self.triage(api, &tap).await;
        }
        if tap.is_for_a_picker() {
            return self.pick(api, &tap, lang).await;
        }
        let key = match tap.operation {
            "ea" | "sc" | "cl" => format!("{}:{}", tap.operation, tap.id),
            _ => "update".into(),
        };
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
        if matches!(card.action, Action::Update { .. }) {
            return self.update(api, &tap, key, card, data).await;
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
    async fn show_card(&self, api: &Api, text: &str, markup: &Value) {
        let mut form = Form::chat(&self.chat);
        form.set("message_id", &self.message);
        form.set("text", text);
        form.set("parse_mode", "MarkdownV2");
        form.set_json("reply_markup", markup);
        if let Err(error) = api.call("editMessageText", &form).await {
            tracing::warn!("[Telegram] model picker re-render failed: {}", error.text);
        }
    }

    /// The result of a choice takes the place of the card.
    async fn show_selection(&self, api: &Api, text: &str) {
        let shown = self.edit(api, &markdown::format(text), "MarkdownV2").await;
        if shown.is_err() {
            let mut form = Form::chat(&self.chat);
            form.set("message_id", &self.message);
            form.set("text", text);
            let _shown = api.call("editMessageText", &form).await;
        }
    }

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

fn picker_page(
    items: &[Value],
    provider: Option<usize>,
    page: usize,
    group: Option<&str>,
    lang: &str,
    heading: &str,
) -> (String, Value) {
    let (markup, info) = super::model_keyboard(items, provider, page, group, lang);
    let header = tr(lang, "picker.title");
    let body = if let Some(i) = provider {
        let p = &items[i];
        let name = p["name"]
            .as_str()
            .or_else(|| p["slug"].as_str())
            .unwrap_or_default();
        let label = tr(lang, "picker.provider_label").replace("{provider}", &format!("*{name}*"));
        let plan = p["plan_line"]
            .as_str()
            .filter(|v| !v.is_empty())
            .map_or_else(String::new, |v| format!("\n⚠️ {v}"));
        let shown = p["models"].as_array().map_or(0, Vec::len) as u64;
        let extra = p["total_models"]
            .as_u64()
            .filter(|n| *n > shown)
            .map_or_else(String::new, |n| {
                format!(
                    "\n*{}*",
                    tr(lang, "picker.more_available").replace("{count}", &(n - shown).to_string())
                )
            });
        format!(
            "⚙ *{header}*\n\n{label}{info}{plan}\n{}{extra}",
            tr(lang, "picker.select_model")
        )
    } else if let Some(id) = group {
        let name = items
            .iter()
            .find(|p| p["group_id"] == id)
            .and_then(|p| p["group_name"].as_str())
            .unwrap_or(id);
        format!(
            "⚙ *{header}*\n\n{}\n\n{}",
            tr(lang, "picker.provider_family").replace("{family}", &format!("*{name}*")),
            tr(lang, "picker.select_provider")
        )
    } else {
        format!("{heading}{info}")
    };
    (markdown::format(&body), markup)
}

impl Core {
    async fn update(&self, api: &Api, tap: &Tap<'_>, key: String, card: Card, data: &str) {
        let Action::Update { session } = &card.action else {
            return;
        };
        if !super::has_button(&card.markup, data)
            || !self.gateway.telegram_control_allowed(&tap.actor, session)
        {
            self.controls.save(key, card);
            return tap
                .toast(api, tr(self.language(), "prompt.invalid_choice"), true)
                .await;
        }
        self.apply_update(api, tap, key, card).await;
    }

    async fn apply_update(&self, api: &Api, tap: &Tap<'_>, key: String, card: Card) {
        let path = self.cache.home().join(".update_response");
        let answer = tap.code.to_owned();
        let result = tokio::task::spawn_blocking(move || {
            crate::atomic::publish(&path, answer.as_bytes(), false)
        })
        .await
        .map_err(std::io::Error::other)
        .and_then(|r| r);
        if let Err(error) = result {
            tracing::error!("Failed to write update response from callback: {error}");
            self.controls.save(key, card);
            return;
        }
        let actor = crate::log::hash_for_log(self.cache.home(), &tap.actor).await;
        tracing::info!(
            "Telegram update prompt answered '{}' by user {actor}",
            tap.code
        );
        let lang = self.language();
        tap.toast(
            api,
            &tr(lang, "prompt.update_sent").replace("{answer}", tap.code),
            false,
        )
        .await;
        let word = tr(
            lang,
            if tap.code == "y" {
                "prompt.affirm_word"
            } else {
                "prompt.negate_word"
            },
        );
        let text = tr(lang, "prompt.update_answered").replace("{answer}", &format!("*{word}*"));
        let _edited = tap
            .edit(api, &markdown::format(&format!("❖ {text}")), "MarkdownV2")
            .await;
    }

    /// A tap on the card of `/model` or on one with plain choices.
    async fn pick(&self, api: &Api, tap: &Tap<'_>, lang: &str) {
        let key = format!("{}:{}", tap.id, tap.chat);
        let claimed = self
            .controls
            .cards
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&key);
        let Some(mut card) = claimed else {
            let expired = if tap.id == "model" {
                "picker.expired_model"
            } else {
                "picker.expired_rerun"
            };
            return self.note_expiry(api, tap, tr(lang, expired)).await;
        };
        // A card from before a restart, or from before a newer card, keeps its buttons.
        if card.message != tap.message {
            self.controls.save(key, card);
            return self
                .note_expiry(api, tap, tr(lang, "picker.expired_rerun"))
                .await;
        }
        let Action::Picker {
            picker,
            items,
            provider,
            provider_page,
            heading,
        } = &mut card.action
        else {
            return;
        };
        if let Some(refusal) = picker.refusal(&tap.actor) {
            self.controls.save(key, card);
            return tap.toast(api, &refusal, true).await;
        }
        let screen = Screen {
            picker: &**picker,
            items,
            provider,
            provider_page,
            heading,
            lang,
        };
        let picked = screen.press(api, tap).await;
        let Picked::Text(text, toast) = picked else {
            return self.controls.put_back(key, card);
        };
        if tap.operation == "mx" {
            tap.answer(api, None, false).await;
            return tap.show_selection(api, &text).await;
        }
        tap.show_selection(api, &text).await;
        tap.answer(api, toast.map(|key| tr(lang, key)), false).await;
    }

    /// Telegram takes no answer to an old tap, so the chat gets the text then.
    async fn note_expiry(&self, api: &Api, tap: &Tap<'_>, text: &str) {
        if tap.answer(api, Some(text), false).await {
            return;
        }
        let mut to = Recipient::chat(&tap.chat);
        to.thread_id.clone_from(&tap.topic);
        let sent = self.output.plain_prompt(api, &to, text).await;
        if let Err(problem) = sent {
            tracing::debug!(
                "[Telegram] expired-tap chat note could not be sent: {}",
                problem.text
            );
        }
    }

    async fn triage(&self, api: &Api, tap: &Tap<'_>) {
        use std::process::Stdio;
        let verb = tap.code;
        let arg = tap.id;
        let label =
            |k: &str| tr(self.language(), &format!("gmail_triage.{k}")).replace("{verb}", verb);
        let Some(script) = triage_script(verb) else {
            return tap.toast(api, &label("unknown_verb"), false).await;
        };
        let home = self.cache.home();
        let path = home.join("scripts/gmail-triage").join(script);
        if !path.exists() {
            tap.toast(
                api,
                &label("script_missing").replace("{script}", script),
                false,
            )
            .await;
            tracing::error!("[Telegram] gmail-triage script missing: {}", path.display());
            return;
        }
        let mut command = tokio::process::Command::new(path);
        command
            .env_clear()
            .env("HERMES_HOME", home)
            .arg(tap.id)
            .kill_on_drop(true)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        for key in ["PATH", "HOME", "LANG", "USER", "TMPDIR"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        let sticky = script.ends_with("-add.sh");
        if sticky {
            command.arg(if verb.ends_with("-domain") {
                "domain"
            } else {
                "email"
            });
        }
        let message = match tokio::time::timeout(
            std::time::Duration::from_secs(60),
            command.output(),
        )
        .await
        {
            Ok(Ok(output)) if output.status.success() => {
                tracing::info!("[Telegram] gmail-triage callback ok: verb={verb} arg={arg}");
                let action = label(&format!("done_{}", verb.replace('-', "_")));
                tap.toast(api, &action, false).await;
                if !tap.message.is_empty() {
                    let note = label("appended_by")
                        .replace("{label}", &action)
                        .replace("{user}", tap.user);
                    let mut form = Form::chat(&tap.chat);
                    form.set("message_id", &tap.message);
                    form.set("text", format!("{}\n{note}", tap.body));
                    if !sticky {
                        form.set_json("reply_markup", &Value::Null);
                    }
                    let _edited = api.call("editMessageText", &form).await;
                }
                return;
            }
            Ok(Ok(output)) => {
                use std::os::unix::process::ExitStatusExt as _;
                let code = output
                    .status
                    .code()
                    .unwrap_or_else(|| -output.status.signal().unwrap_or_default());
                let stderr = String::from_utf8_lossy(&output.stderr);
                let stderr = stderr.trim();
                tracing::error!(
                    "[Telegram] gmail-triage callback failed: verb={verb} arg={arg} rc={code} stderr={stderr}"
                );
                let exit = label("exit_code").replace("{code}", &code.to_string());
                label("failed").replace(
                    "{detail}",
                    first_characters(stderr.lines().next_back().unwrap_or(&exit), 80),
                )
            }
            Ok(Err(error)) => {
                tracing::error!(
                    "[Telegram] gmail-triage callback exception: verb={verb} arg={arg} err={error}"
                );
                label("error").replace("{error}", &error.to_string())
            }
            Err(_) => {
                tracing::error!(
                    "[Telegram] gmail-triage callback timed out: verb={verb} arg={arg}"
                );
                label("timed_out")
            }
        };
        tap.toast(api, &message, false).await;
    }
}

/// What a tap on a card came to.
enum Picked {
    /// The card stays.
    Open,
    /// The card ends with this text, and the tap gets the text of this name.
    Text(String, Option<&'static str>),
}

struct Screen<'s> {
    picker: &'s dyn crate::Picker,
    items: &'s [Value],
    provider: &'s mut Option<usize>,
    provider_page: &'s mut usize,
    heading: &'s str,
    lang: &'s str,
}

impl Screen<'_> {
    async fn press(self, api: &Api, tap: &Tap<'_>) -> Picked {
        let toast = |key: &'static str| tap.toast(api, tr(self.lang, key), false);
        let index = tap.code.parse::<usize>().ok();
        match tap.operation {
            "cp" => {
                let Some(item) = index.and_then(|index| self.items.get(index)) else {
                    toast("picker.invalid_selection").await;
                    return Picked::Open;
                };
                let value = item["value"].as_str().unwrap_or_default();
                let text = self.picker.pick(None, value).await.unwrap_or_else(|error| {
                    tracing::error!("Choice picker selection failed: {error}");
                    tr(self.lang, "picker.apply_error").replace("{error}", &error)
                });
                return Picked::Text(text, None);
            }
            "mp" => {
                let found = self.items.iter().position(|item| item["slug"] == tap.code);
                if found.is_none() {
                    toast("picker.provider_not_found").await;
                    return Picked::Open;
                }
                *self.provider = found;
                self.show(api, tap, found, 0, None).await;
            }
            "mpg" => {
                if !self.items.iter().any(|item| item["group_id"] == tap.code) {
                    toast("picker.group_not_found").await;
                    return Picked::Open;
                }
                self.show(api, tap, None, 0, Some(tap.code)).await;
            }
            "mg" | "mpv" => {
                let Some(page) = index else {
                    toast("picker.invalid_page").await;
                    return Picked::Open;
                };
                if tap.operation == "mg" {
                    self.show(api, tap, *self.provider, page, None).await;
                } else {
                    *self.provider_page = page;
                    self.show(api, tap, None, page, None).await;
                }
            }
            "mm" | "mc" => return self.press_model(api, tap, index).await,
            "mb" => self.show(api, tap, None, *self.provider_page, None).await,
            "mx" if tap.code.is_empty() => {
                return Picked::Text(tr(self.lang, "picker.cancelled").to_owned(), None);
            }
            // The number of the page is a button too.
            _ => {
                tap.answer(api, None, false).await;
            }
        }
        Picked::Open
    }

    async fn press_model(&self, api: &Api, tap: &Tap<'_>, index: Option<usize>) -> Picked {
        let Some(index) = index else {
            let text = tr(self.lang, "picker.invalid_selection");
            tap.toast(api, text, false).await;
            return Picked::Open;
        };
        let provider = self.provider.and_then(|at| self.items.get(at));
        let model = provider.and_then(|item| item["models"].get(index)?.as_str());
        let slug = provider.and_then(|item| item["slug"].as_str());
        let Some((model, slug)) = model.zip(slug) else {
            let text = tr(self.lang, "picker.invalid_model_index");
            tap.toast(api, text, false).await;
            return Picked::Open;
        };
        if tap.operation == "mm"
            && let Some((title, text)) = self.picker.warning(slug, model)
        {
            let button = |key: &str, data: &str| super::button(tr(self.lang, key), data);
            let markup = json!({"inline_keyboard": [
                [button("picker.switch_anyway", &format!("mc:{index}"))],
                [button("picker.back", "mb"), button("picker.cancel", "mx")],
            ]});
            let text = markdown::format(&format!("⚠ *{title}*\n\n{text}"));
            let toast = tr(self.lang, "picker.confirm_selection");
            tap.answer(api, Some(toast), false).await;
            tap.show_card(api, &text, &markup).await;
            return Picked::Open;
        }
        match self.picker.pick(Some(slug), model).await {
            Ok(text) => Picked::Text(text, Some("picker.switched")),
            Err(error) => {
                tracing::error!("Model picker switch failed: {error}");
                let text = tr(self.lang, "picker.switch_error").replace("{error}", &error);
                Picked::Text(text, Some("picker.switch_failed"))
            }
        }
    }

    async fn show(
        &self,
        api: &Api,
        tap: &Tap<'_>,
        provider: Option<usize>,
        page: usize,
        group: Option<&str>,
    ) {
        let (text, markup) =
            picker_page(self.items, provider, page, group, self.lang, self.heading);
        // The answer comes first, so the button stops waiting also if Telegram refuses the new card.
        tap.answer(api, None, false).await;
        tap.show_card(api, &text, &markup).await;
    }
}

fn triage_script(verb: &str) -> Option<&'static str> {
    Some(match verb {
        "send" => "send-draft.sh",
        "archive" => "archive.sh",
        "draft" => "draft-blank.sh",
        "spam" => "spam.sh",
        "mute" | "mute-domain" => "mute-add.sh",
        "trust" | "trust-domain" => "trusted-ops-add.sh",
        "vip" | "vip-domain" => "vip-add.sh",
        _ => return None,
    })
}
