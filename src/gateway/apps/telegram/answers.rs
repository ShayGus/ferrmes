//! What a press of a button does: the answer goes to the part of Hermes that asked.
//!
//! The order of the checks is the same for all buttons: the person may use the bot, the button belongs to a question that
//! is still open, and the person may answer this question. Only then the answer counts, and only the first one.

use std::fs;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{
    ADAPTER, Done,
    adapter::{Adapter, settings},
    buttons::{Card, Tap, escape, first_name, short, tap, toast, words},
    errors::{Kind, Problem},
    gates::GATES,
    message::needs,
    people::RIGHTS,
    prompts::{many_choices, waiting_with_many},
    routes::Place,
    send::telegram_form,
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    commands::loose::split_lines,
    delivery::caught,
    python::{first_letters, integer, repr, str_of, strip, whole_number},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Bytes, Dict, HermesPath, Object, Record, Truth, Tuple, is_true, to_text},
    },
};

const HOME: &str = "hermes_constants:get_hermes_home()";
/// The functions of the adapter whose work is done here. When a test has its own one, Python does all of the work.
const INSIDE: [&str; 7] = [
    "_handle_choice_picker_callback",
    "_handle_clarify_callback",
    "_handle_exec_approval_callback",
    "_handle_gmail_triage_callback",
    "_handle_model_picker_callback",
    "_handle_slash_confirm_callback",
    "_handle_update_prompt_callback",
];

macro_rules! answer {
    ($on:literal $(, $more:literal)* $(,)?) => {
        needs!(
            settings!(
                "",
                "_MODEL_PAGE_SIZE",
                "_PROVIDER_PAGE_SIZE",
                "_send_message_with_thread_fallback.__qualname__",
                "format_message.__qualname__"
                $(, $more)*
            ),
            GATES,
            RIGHTS,
            tap!($on),
            &[HOME],
        )
    };
}

/// The two parts of a button behind its first word, such as `ea:once:17`.
fn parts(data: &str) -> Option<(&str, &str)> {
    data.split_once(':')?.1.split_once(':')
}

/// The message that shows a question of the agent.
#[derive(Deserialize)]
struct Bound {
    #[serde(rename = "chat_id")]
    chat: Option<String>,
    #[serde(rename = "message_id")]
    message: Option<String>,
    #[serde(rename = "thread_id")]
    thread: Option<String>,
}

/// A question of the agent, and the press that answers it.
struct Answer<'a, 'b> {
    adapter: &'b Adapter<'a>,
    tap: &'b Tap<'a>,
    id: &'b str,
    bound: Bound,
    person: String,
}

impl<'a> Adapter<'a> {
    async fn say(&self, tap: &Tap<'_>, key: &str) -> Done<()> {
        let text = toast(&self.it, key).await?;
        tap.answer(Some(&text), false).await.map(|_| ())
    }

    /// Takes a question out of its list. `false` means that another press was first.
    async fn take(&self, list: &str, id: &Value) -> Done<bool> {
        let taken: Value = self
            .it
            .call(&format!("{list}.pop"), (id, None::<()>))
            .await?;
        Ok(is_true(&taken))
    }

    /// The open question of a button, when the person may use the bot.
    async fn open_question(
        &self,
        tap: &Tap<'_>,
        list: &str,
        id: &Value,
        closed: &str,
    ) -> Done<Option<Value>> {
        if !self.may_press(tap).await? {
            return Ok(None);
        }
        let known: Value = self.it.call(&format!("{list}.get"), [id]).await?;
        if is_true(&known) {
            return Ok(Some(known));
        }
        self.say(tap, closed).await?;
        Ok(None)
    }

    /// A permission for a command: `ea:<choice>:<number>`.
    async fn answer_permission(&self, tap: &Tap<'_>, data: &str) -> Done<()> {
        let near = &self.it;
        let Some((choice, id)) = parts(data) else {
            return Ok(());
        };
        let Some(id) = integer(id).map(Value::from) else {
            return self.say(tap, "approval.toast_invalid_data").await;
        };
        let closed = "approval.toast_already_resolved";
        let Some(session) = self
            .open_question(tap, "_approval_state", &id, closed)
            .await?
        else {
            return Ok(());
        };
        let request: Value = near.call("_approval_request_ids.get", [&id]).await?;
        let named = Map::from_iter([
            ("request_id".to_owned(), request.clone()),
            ("choice".to_owned(), choice.into()),
        ]);
        let refusal = self
            .refusal("approval_refusal", (&session, &tap.person), named)
            .await?;
        if self.refuse(tap, refusal).await? {
            return Ok(());
        }
        if !self.take("_approval_state", &id).await? {
            return self.say(tap, closed).await;
        }
        near.call::<()>("_approval_request_ids.pop", (&id, None::<()>))
            .await?;
        let person = first_name(near, tap).await?;
        // The answer comes first. When nobody waits for it any more, the message must not say that it counts.
        let named = json!({"actor_id": tap.person, "extra": Object::argument("self.config.extra")});
        let resolve = near.other("approval.gate:resolve_gateway_approval_card");
        let count = match caught(
            resolve
                .call_named::<Value>("", (&session, choice, request), named)
                .await,
        )? {
            Ok(count) => {
                let (shown, session, id) = (str_of(&count), str_of(&session), str_of(&tap.person));
                tracing::info!(
                    "Telegram button resolved {shown} approval(s) for session {session} (choice={choice}, user={id})"
                );
                is_true(&count)
            }
            Err(error) => {
                let error = Problem::new(near, error).await?.shown;
                tracing::error!("Failed to resolve gateway approval from Telegram button: {error}");
                false
            }
        };
        let (label, text) = if count {
            let label = match choice {
                "once" | "session" | "always" | "deny" => format!("approval.resolved_{choice}"),
                _ => "approval.resolved_generic".to_owned(),
            };
            let label = words(near, &label, json!({})).await?;
            let named = json!({"label": label, "user": person});
            (
                label,
                words(near, "approval.resolved_by_user", named).await?,
            )
        } else {
            let label = words(near, "approval.expired", json!({})).await?;
            let named = json!({"label": label});
            (label, words(near, "approval.expired_detail", named).await?)
        };
        tap.answer(Some(&short(&label)), false).await?;
        self.edit_with_decision(tap, &text).await?;
        // The sign that the bot writes stopped with the question.
        if count && let Some(chat) = tap.written("chat_id")? {
            near.call::<()>("resume_typing_for_chat", [chat]).await?;
        }
        Ok(())
    }

    /// The answer to the question of a command: `sc:<choice>:<number>`.
    async fn answer_confirm(&self, tap: &Tap<'_>, data: &str) -> Done<()> {
        let near = &self.it;
        let Some((choice, id)) = parts(data) else {
            return Ok(());
        };
        let (key, closed) = (Value::from(id), "slash_confirm.already_resolved");
        let Some(session) = self
            .open_question(tap, "_slash_confirm_state", &key, closed)
            .await?
        else {
            return Ok(());
        };
        let refusal = self
            .refusal(
                "slash_confirm_refusal",
                (&session, id, &tap.person),
                Map::new(),
            )
            .await?;
        if self.refuse(tap, refusal).await? {
            return Ok(());
        }
        if !self.take("_slash_confirm_state", &key).await? {
            return self.say(tap, closed).await;
        }
        let label = match choice {
            "once" | "always" | "cancel" => format!("slash_confirm.resolved_{choice}"),
            _ => "approval.resolved_generic".to_owned(),
        };
        let person = first_name(near, tap).await?;
        let label = words(near, &label, json!({})).await?;
        tap.answer(Some(&short(&label)), false).await?;
        let text = words(
            near,
            "approval.resolved_by_user",
            json!({"label": label, "user": person}),
        )
        .await?;
        self.edit_with_decision(tap, &text).await?;
        let end = async {
            let text: Value = near
                .function("approval.slash_confirm:resolve", (&session, id, choice))
                .await?;
            let Some(card) = tap.card.as_ref().filter(|_| is_true(&text)) else {
                return Ok(());
            };
            self.send_below(card, &to_text(&text).ok_or_else(for_python)?)
                .await
        };
        if let Err(error) = caught(end.await)? {
            let error = Problem::new(near, error).await?.shown;
            tracing::error!("[{}] slash-confirm callback failed: {error}", self.name());
        }
        Ok(())
    }

    /// Sends the result of a command to the topic of the question.
    async fn send_below(&self, card: &Card, text: &str) -> Done<()> {
        let chat = card.written("chat_id")?.unwrap_or_default();
        let number = super::routes::number(&chat)?;
        let mut named = Map::from_iter([
            ("chat_id".to_owned(), number.into()),
            ("text".to_owned(), self.with_signs(text).await?.into()),
            ("parse_mode".to_owned(), telegram_form()),
        ]);
        named.extend(self.previews().await?);
        if let Some(thread) = card.written("message_thread_id")? {
            let mut metadata = Map::from_iter([("thread_id".to_owned(), thread.as_str().into())]);
            let kind = card
                .written("chat.type")?
                .unwrap_or_default()
                .to_lowercase();
            let mut reply_to = None;
            if ["private", "chattype.private"].contains(&&*kind)
                && !card.get("message_id").is_null()
            {
                reply_to = Some(whole_number(card.get("message_id")).ok_or_else(for_python)?);
                named.insert("reply_to_message_id".to_owned(), reply_to.into());
                metadata.insert("telegram_dm_topic_reply_fallback".to_owned(), true.into());
            }
            let metadata = Dict(metadata);
            named.extend(Place::new(Some(&metadata)).named(
                Some(&thread),
                reply_to,
                &self.reply_mode(),
            )?);
        }
        if self.own("_send_message_with_thread_fallback") {
            self.send_control(named).await.map(|_| ())
        } else {
            self.it
                .call_named("_send_message_with_thread_fallback", (), named.into())
                .await
        }
    }

    /// The answer to a question of the agent: `cl:<question>:<answer>`.
    async fn answer_agent(&self, tap: &Tap<'a>, data: &str) -> Done<()> {
        let near = &self.it;
        let Some((id, chosen)) = parts(data) else {
            return Ok(());
        };
        let closed = "slash_confirm.already_resolved";
        let Some(bound) = self
            .open_question(tap, "_clarify_state", &id.into(), closed)
            .await?
        else {
            return Ok(());
        };
        let bound: Record<Bound> = serde_json::from_value(bound).map_err(|_| for_python())?;
        let mut answer = Answer {
            adapter: self,
            tap,
            id,
            bound: bound.fields,
            person: String::new(),
        };
        if !answer.is_from_its_message().await? {
            return Ok(());
        }
        let refusal = self
            .refusal("clarify_refusal", (id, &tap.person), Map::new())
            .await?;
        if self.refuse(tap, refusal).await? {
            return Ok(());
        }
        answer.person = first_name(near, tap).await?;
        if answer.is_one_of_many(chosen).await? {
            return Ok(());
        }
        if chosen == "other" {
            return answer.wait_for_text().await;
        }
        let Some(index) = integer(chosen) else {
            return self.say(tap, "prompt.invalid_choice").await;
        };
        let look = async {
            let entry = near
                .made_by("approval.clarify_gateway:get_pending", [id])
                .await?;
            match entry {
                Some(entry) => entry.field::<Option<Vec<Value>>>("choices").await,
                None => Ok(None),
            }
        };
        let choices = caught(look.await)?.ok().flatten().unwrap_or_default();
        let text = usize::try_from(index)
            .ok()
            .and_then(|index| choices.get(index));
        // The question can end in this moment. The agent then sees at least the number.
        let text = text.filter(|text| !text.is_null()).map_or_else(
            || Ok(format!("choice {}", index.saturating_add(1))),
            |text| to_text(text).ok_or_else(for_python),
        )?;
        answer.finish(&text, &text).await
    }

    /// The answer for a running update: `update_prompt:<y or n>:<number>`.
    async fn answer_update(&self, tap: &Tap<'_>, data: &str) -> Done<()> {
        let near = &self.it;
        let mut rest = data.splitn(3, ':').skip(1);
        let (answer, id) = (rest.next().unwrap_or_default(), rest.next());
        if !self.may_press(tap).await? {
            return Ok(());
        }
        let refusal = self
            .refusal("update_prompt_refusal", [&tap.person], Map::new())
            .await?;
        if self.refuse(tap, refusal).await? {
            return Ok(());
        }
        // A button from before the last question or from before the start answers nothing.
        let is_open =
            |open: &Value| open.is_null() || is_true(open) && id.is_some_and(|id| open == id);
        let mut open = near
            .known_field::<Value>("_update_prompt_id")
            .await?
            .unwrap_or_default();
        if is_open(&open) {
            // One step of Python reads it and closes the question, so that only one of two presses counts.
            let on = |function: &str, last: Value| json!({(NEW.as_str()): function, "args": [near, "_update_prompt_id", last], "named": {}});
            let steps = [
                on("builtins:getattr", Value::Null),
                on("builtins:setattr", "".into()),
            ];
            [open, _] = near.function("builtins:list", [steps]).await?;
        }
        if !is_open(&open) {
            return self.say(tap, "slash_confirm.already_resolved").await;
        }
        // The answer goes to the file first. If this fails, the buttons stay.
        let file = self
            .outside::<HermesPath>(HOME)
            .ok_or_else(for_python)?
            .path
            .join(".update_response");
        let new = file.with_extension("tmp");
        if let Err(error) = fs::write(&new, answer).and_then(|()| fs::rename(&new, &file)) {
            let error = HermesError::os(&error).text();
            tracing::error!("Failed to write update response from callback: {error}");
            return near.set("_update_prompt_id", open).await;
        }
        let person: String = near
            .function(&format!("{ADAPTER}:hash_for_log"), [&tap.person])
            .await?;
        tracing::info!("Telegram update prompt answered '{answer}' by user {person}");
        let text = words(near, "prompt.update_sent", json!({"answer": answer})).await?;
        tap.answer(Some(&short(&text)), false).await?;
        let word = if answer == "y" {
            "prompt.affirm_word"
        } else {
            "prompt.negate_word"
        };
        let word = words(near, word, json!({})).await?;
        let text = words(
            near,
            "prompt.update_answered",
            json!({"answer": format!("*{word}*")}),
        )
        .await?;
        self.edit_quiet(tap, &format!("☤ {text}")).await
    }

    /// A press below a mail in the report of the mail script: `gt:<action>:<value>`.
    async fn answer_mail(&self, tap: &Tap<'_>, data: &str) -> Done<()> {
        let near = &self.it;
        let Some((action, value)) = parts(data) else {
            return self.say(tap, "gmail_triage.invalid_data").await;
        };
        if !self.may_press(tap).await? {
            return Ok(());
        }
        let Some(mail) = Mail::of(action) else {
            let text = words(near, "gmail_triage.unknown_verb", json!({"verb": action})).await?;
            return tap.answer(Some(&short(&text)), false).await.map(|_| ());
        };
        let home = self
            .outside::<HermesPath>(HOME)
            .ok_or_else(for_python)?
            .path;
        let script = home.join("scripts/gmail-triage").join(mail.script);
        if !script.exists() {
            let text = words(
                near,
                "gmail_triage.script_missing",
                json!({"script": mail.script}),
            )
            .await?;
            tap.answer(Some(&short(&text)), false).await?;
            tracing::error!(
                "[{}] gmail-triage script missing: {}",
                self.name(),
                script.display()
            );
            return Ok(());
        }
        let (label, is_done) = mail
            .run(self, &script.display().to_string(), action, value)
            .await?;
        tap.answer(Some(&short(&label)), false).await?;
        if !is_done {
            return Ok(());
        }
        let person = first_name(near, tap).await?;
        let line = words(
            near,
            "gmail_triage.appended_by",
            json!({"label": label, "user": person}),
        )
        .await?;
        let mut named = json!({"text": format!("{}\n{line}", tap.text())});
        // An action for the sender keeps the buttons, so that another one can follow.
        if !mail.is_for_sender {
            named["reply_markup"] = Value::Null;
        }
        caught(
            tap.it
                .call_named::<()>("edit_message_text", (), named)
                .await,
        )
        .map(|_| ())
    }

    /// Finds the question of a button by the start of its data.
    async fn pressed(&self, tap: Tap<'a>) -> Done<()> {
        const MODELS: [&str; 8] = ["mp:", "mpg:", "mpv:", "mm:", "mc:", "mb", "mx", "mg:"];
        let tap = tap.with_known_card(self).await?;
        let data = tap.data.as_str();
        let is_model = MODELS.iter().any(|start| data.starts_with(start));
        if is_model || data.starts_with("cp:") {
            return self.pressed_list(&tap, is_model).await;
        }
        if data.starts_with("gt:") {
            return self.answer_mail(&tap, data).await;
        }
        if ["ea:", "sc:", "cl:", "update_prompt:"]
            .iter()
            .any(|start| data.starts_with(start))
        {
            // Without the message, nobody can say which question the button belongs to.
            if tap.card.is_none() {
                self.say(&tap, "slash_confirm.already_resolved").await
            } else if data.starts_with("ea:") {
                self.answer_permission(&tap, data).await
            } else if data.starts_with("sc:") {
                self.answer_confirm(&tap, data).await
            } else if data.starts_with("cl:") {
                self.answer_agent(&tap, data).await
            } else {
                self.answer_update(&tap, data).await
            }
        } else {
            let start = Value::from(first_letters(data, 64));
            tracing::debug!(
                "[{}] unhandled callback query (data={})",
                self.name(),
                repr(&start)
            );
            tap.answer(None, false).await.map(|_| ())
        }
    }

    /// A press in a list. It counts only for the newest list of the chat, and only for the person who opened it or for an
    /// administrator.
    async fn pressed_list(&self, tap: &Tap<'a>, is_model: bool) -> Done<()> {
        let Some(card) = &tap.card else {
            return self.say(tap, "picker.expired_rerun").await;
        };
        let chat = card
            .written("chat_id")?
            .unwrap_or_else(|| "None".to_owned());
        let list = if is_model {
            "_model_picker_state"
        } else {
            "_choice_picker_state"
        };
        let state: Option<Map<String, Value>> =
            self.it.call(&format!("{list}.get"), [&chat]).await?;
        let state = state.unwrap_or_default();
        if !self.may_press(tap).await? {
            return Ok(());
        }
        let shown = state.get("msg_id").filter(|id| !id.is_null());
        let pressed = Some(card.get("message_id")).filter(|id| !id.is_null());
        if let (Some(shown), Some(pressed)) = (shown, pressed)
            && to_text(shown) != to_text(pressed)
        {
            let text = toast(&self.it, "picker.expired_rerun").await?;
            return self.answer_or_write(tap, &text).await;
        }
        let select = ["on_model_selected", "on_choice_selected"];
        let select = select
            .iter()
            .filter_map(|name| state.get(*name))
            .find(|select| is_true(select));
        let refusal = self
            .refusal("picker_refusal", (select, &tap.person), Map::new())
            .await?;
        if self.refuse(tap, refusal).await? {
            return Ok(());
        }
        if is_model {
            self.press_model(tap, &tap.data, &chat).await
        } else {
            self.press_choice(tap, &tap.data, &chat).await
        }
    }
}

impl Answer<'_, '_> {
    /// Whether the press comes from the message of the question. The right to write in the chat is not enough: a button
    /// of another message must not answer it.
    async fn is_from_its_message(&self) -> Done<bool> {
        let (tap, bound, id) = (self.tap, &self.bound, self.id);
        if bound.message.is_none() {
            tracing::warn!(
                "Telegram clarify callback unverifiable: no prompt message bound (id={id})"
            );
            return Ok(true);
        }
        let [chat, message, thread] =
            ["chat_id", "message_id", "message_thread_id"].map(|name| tap.written(name));
        let (chat, message, thread) = (chat?, message?, thread?);
        if chat == bound.chat && message == bound.message {
            return Ok(true);
        }
        let shown = |text: &Option<String>| text.clone().unwrap_or_else(|| "None".to_owned());
        tracing::warn!(
            "Telegram clarify callback rejected: prompt binding mismatch (id={id}, expected chat={} message={} \
             thread={}, got chat={} message={} thread={}, callback_query={}, caller_id={})",
            shown(&bound.chat),
            shown(&bound.message),
            shown(&bound.thread),
            shown(&chat),
            shown(&message),
            shown(&thread),
            str_of(&tap.id),
            str_of(&tap.person),
        );
        let text = toast(&self.adapter.it, "prompt.invalid_choice").await?;
        caught(
            tap.it
                .call_named::<()>("answer", (), json!({"text": text}))
                .await,
        )?
        .ok();
        Ok(false)
    }

    async fn forget(&self) -> Done<()> {
        for list in ["_clarify_state", "_clarify_multi"] {
            self.adapter
                .it
                .call::<()>(&format!("{list}.pop"), (self.id, None::<()>))
                .await?;
        }
        Ok(())
    }

    /// Tells the person that nobody waits for this answer any more.
    async fn is_too_late(&self) -> Done<()> {
        let near = &self.adapter.it;
        let tell = async {
            let text = toast(near, "prompt.expired_toast").await?;
            self.tap.answer(Some(&text), false).await
        };
        caught(tell.await)?.ok();
        let note = words(near, "prompt.expired_body", json!({})).await?;
        let text = format!("❓ {}\n\n<i>{}</i>", escape(self.tap.text()), escape(&note));
        self.adapter.edit_html_quiet(self.tap, &text).await
    }

    /// The person wants to write an own answer. The next message is this answer.
    async fn wait_for_text(&self) -> Done<()> {
        let near = &self.adapter.it;
        near.call::<()>("_clarify_multi.pop", (self.id, None::<()>))
            .await?;
        let wait = near.function::<Truth>("approval.clarify_gateway:mark_awaiting_text", [self.id]);
        let waits = match caught(wait.await)? {
            Ok(waits) => waits.0,
            Err(error) => {
                let error = Problem::new(near, error).await?.shown;
                tracing::warn!(
                    "[{}] mark_awaiting_text failed: {error}",
                    self.adapter.name()
                );
                false
            }
        };
        if !waits {
            near.call::<()>("_clarify_state.pop", (self.id, None::<()>))
                .await?;
            return self.is_too_late().await;
        }
        self.adapter.say(self.tap, "prompt.type_answer").await?;
        let note = words(near, "prompt.awaiting_typed", json!({"user": self.person})).await?;
        // Hermes leaves the signs in the question here as they are.
        let text = format!("❓ {}\n\n<i>{}</i>", self.tap.text(), escape(&note));
        self.adapter.edit_html_quiet(self.tap, &text).await
    }

    /// Gives the answer to the agent, and shows it in place of the buttons.
    async fn finish(&self, answer: &str, shown: &str) -> Done<()> {
        let near = &self.adapter.it;
        self.forget().await?;
        let resolve = "approval.clarify_gateway:resolve_gateway_clarify";
        let is_done: Truth = near.function(resolve, (self.id, answer)).await?;
        let id = self.id;
        if !is_done.0 {
            self.is_too_late().await?;
            tracing::warn!(
                "Telegram clarify button: resolve_gateway_clarify returned False (id={id})"
            );
            return Ok(());
        }
        self.tap
            .answer(Some(&format!("✓ {}", first_letters(shown, 60))), false)
            .await?;
        let [question, person, answer] = [self.tap.text(), &self.person, shown].map(escape);
        self.adapter
            .edit_html_quiet(
                self.tap,
                &format!("❓ {question}\n\n<b>{person}:</b> {answer}"),
            )
            .await?;
        let none = || "None".to_owned();
        tracing::info!(
            "Telegram clarify button resolved (id={id}, choice_len={}, caller_id={}, callback_query={}, chat={}, message={})",
            shown.chars().count(),
            str_of(&self.tap.person),
            str_of(&self.tap.id),
            self.bound.chat.clone().unwrap_or_else(none),
            self.bound.message.clone().unwrap_or_else(none),
        );
        let shown = repr(&shown.into());
        let (person, shown) = (&self.person, first_letters(&shown, 100));
        tracing::debug!("Telegram clarify choice text (id={id}, user={person}): {shown}");
        Ok(())
    }

    /// A press in a question with more than one answer: a box (`t3`) or the end (`go`).
    async fn is_one_of_many(&self, chosen: &str) -> Done<bool> {
        let near = &self.adapter.it;
        let index = chosen
            .strip_prefix('t')
            .filter(|text| text.chars().all(|letter| letter.is_ascii_digit()));
        let index = index.filter(|text| !text.is_empty());
        if index.is_none() && chosen != "go" {
            return Ok(false);
        }
        let Some(entry) = waiting_with_many(near, self.id).await? else {
            self.forget().await?;
            self.is_too_late().await?;
            return Ok(true);
        };
        let choices: Vec<Value> = entry.field("choices").await?;
        let index = index.map(|text| text.parse::<usize>().unwrap_or(usize::MAX));
        if index.is_some_and(|index| index >= choices.len()) {
            self.adapter.say(self.tap, "prompt.invalid_choice").await?;
            return Ok(true);
        }
        let empty = json!({(NEW.as_str()): "builtins:set", "args": [], "named": {}});
        let ticks = near
            .part_of("_clarify_multi.setdefault", (self.id, empty))
            .await?;
        let known: Vec<usize> = near.function("builtins:sorted", [&ticks]).await?;
        if let Some(index) = index {
            self.tick(&entry, &ticks, known, index, choices.len())
                .await?;
            return Ok(true);
        }
        let labels = known.iter().filter_map(|index| choices.get(*index));
        let labels = labels.map(|label| {
            to_text(label)
                .ok_or_else(for_python)
                .map(|label| strip(&label).to_owned())
        });
        let labels: Vec<String> = labels.collect::<Done<_>>()?;
        if labels.is_empty() {
            self.adapter.say(self.tap, "prompt.select_one").await?;
            return Ok(true);
        }
        let named = json!({"ensure_ascii": false});
        let answer: String = near
            .other("json:dumps")
            .call_named("", [&labels], named)
            .await?;
        self.finish(&answer, &labels.join(", ")).await?;
        Ok(true)
    }

    /// Changes one box. It counts only when the person can see it, so that the end never sends a hidden choice.
    async fn tick(
        &self,
        entry: &Live<'_>,
        ticks: &Live<'_>,
        known: Vec<usize>,
        index: usize,
        count: usize,
    ) -> Done<()> {
        let (near, id) = (&self.adapter.it, self.id);
        let mut new = known.clone();
        new.retain(|known| *known != index);
        if new.len() == known.len() {
            new.push(index);
        }
        let buttons = many_choices(near, id, count, &new).await?;
        let named = json!({"reply_markup": buttons});
        let edit = self
            .tap
            .it
            .call_named::<()>("edit_message_reply_markup", (), named)
            .await;
        let mut failure = None;
        if let Err(error) = caught(edit)? {
            let problem = Problem::new(near, error).await?;
            if !problem.is_of_telegram().await {
                return Err(problem.error);
            }
            failure = Some(problem);
        }
        // The question can end while Telegram works.
        let now = near
            .made_by("approval.clarify_gateway:get_pending", [id])
            .await?;
        let is_open = match now {
            Some(now) => now.same(entry).await?,
            None => false,
        };
        if !is_open {
            self.forget().await?;
            return self.is_too_late().await;
        }
        if let Some(problem) = failure.filter(|problem| !problem.text.contains("not modified")) {
            let shown = &problem.shown;
            if !matches!(problem.kind().await?, Kind::Lost | Kind::ServerError) {
                tracing::warn!("Telegram clarify toggle not applied (id={id}): {shown}");
                return self.adapter.say(self.tap, "prompt.toggle_failed").await;
            }
            tracing::warn!("Telegram clarify toggle edit unconfirmed (id={id}): {shown}");
        }
        ticks
            .call::<()>("symmetric_difference_update", [[index]])
            .await?;
        let count = ticks.length().await?;
        let text = words(near, "prompt.selected_count", json!({"count": count})).await?;
        self.tap
            .answer(Some(&short(&text)), false)
            .await
            .map(|_| ())
    }
}

/// An action for a mail. The person has the scripts in the folder of Hermes.
struct Mail {
    script: &'static str,
    more: Option<&'static str>,
    done: &'static str,
    /// Whether it is a rule for the sender, and not only for this mail.
    is_for_sender: bool,
}

impl Mail {
    fn of(action: &str) -> Option<Self> {
        let (script, more, done, is_for_sender) = match action {
            "send" => ("send-draft.sh", None, "done_send", false),
            "archive" => ("archive.sh", None, "done_archive", false),
            "draft" => ("draft-blank.sh", None, "done_draft", false),
            "spam" => ("spam.sh", None, "done_spam", false),
            "mute" => ("mute-add.sh", Some("email"), "done_mute", true),
            "mute-domain" => ("mute-add.sh", Some("domain"), "done_mute_domain", true),
            "trust" => ("trusted-ops-add.sh", Some("email"), "done_trust", true),
            "trust-domain" => (
                "trusted-ops-add.sh",
                Some("domain"),
                "done_trust_domain",
                true,
            ),
            "vip" => ("vip-add.sh", Some("email"), "done_vip", true),
            "vip-domain" => ("vip-add.sh", Some("domain"), "done_vip_domain", true),
            _ => return None,
        };
        Some(Self {
            script,
            more,
            done,
            is_for_sender,
        })
    }

    /// Runs the script, and gives the text for the person.
    async fn run(
        &self,
        adapter: &Adapter<'_>,
        script: &str,
        action: &str,
        value: &str,
    ) -> Done<(String, bool)> {
        let (near, app) = (&adapter.it, adapter.name());
        let work = async {
            let mut args = vec![script, value];
            args.extend(self.more);
            let pipe = Object::name("asyncio.subprocess:PIPE");
            let named = json!({
                "stdin": Object::name("asyncio.subprocess:DEVNULL"), "stdout": pipe, "stderr": pipe,
                // The agent can write these scripts, so they do not get the logins of Hermes.
                "env": {
                    (NEW.as_str()): "terminal_backends.local:build_subprocess_env", "args": [],
                    "named": {"strip_launch_profile": true},
                },
            });
            let program = near
                .other("asyncio:create_subprocess_exec")
                .part_of_named("", args, named)
                .await?;
            let output = program.later("communicate", ()).await?;
            let output: Tuple<(Value, Bytes)> =
                near.function("asyncio:wait_for", (output, 60)).await?;
            Ok((
                program.field::<Value>("returncode").await?,
                output.items.1.0,
            ))
        };
        match caught(work.await)? {
            Ok((code, _)) if code == 0 => {
                let label = words(near, &format!("gmail_triage.{}", self.done), json!({})).await?;
                tracing::info!("[{app}] gmail-triage callback ok: verb={action} arg={value}");
                Ok((label, true))
            }
            Ok((code, errors)) => {
                let errors = String::from_utf8_lossy(&errors);
                let (errors, code) = (strip(&errors), str_of(&code));
                let line = match split_lines(errors).last() {
                    Some(line) => (*line).to_owned(),
                    None => words(near, "gmail_triage.exit_code", json!({"code": code})).await?,
                };
                let named = json!({"verb": action, "detail": first_letters(&line, 80)});
                let label = words(near, "gmail_triage.failed", named).await?;
                tracing::error!(
                    "[{app}] gmail-triage callback failed: verb={action} arg={value} rc={code} stderr={errors}"
                );
                Ok((label, false))
            }
            Err(error) if error.is("builtins:TimeoutError") => {
                tracing::error!(
                    "[{app}] gmail-triage callback timed out: verb={action} arg={value}"
                );
                Ok((
                    words(near, "gmail_triage.timed_out", json!({"verb": action})).await?,
                    false,
                ))
            }
            Err(error) => {
                let error = Problem::new(near, error).await?.shown;
                tracing::error!(
                    "[{app}] gmail-triage callback exception: verb={action} arg={value} err={error}"
                );
                let named = json!({"verb": action, "error": error});
                Ok((words(near, "gmail_triage.error", named).await?, false))
            }
        }
    }
}

macro_rules! pressed {
    ($name:literal, |$adapter:ident, $tap:ident, $data:ident| $work:expr) => {
        flow!(
            concat!("plugins.platforms.telegram.adapter:TelegramAdapter.", $name),
            answer!(".query."),
            |call, data: String| async {
                let ($adapter, $tap, $data) =
                    (Adapter::of(call), Tap::of(call, ".query."), data.as_str());
                $work.await
            }
        )
    };
}

/// These functions also do the work of the helpers that only they call:
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._callback_authorized` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._callback_ctx` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._claim_callback_state` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._edit_html_quiet` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._edit_md_quiet` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._notify_clarify_expired` of Hermes
/// - `plugins.platforms.telegram.adapter:_toast` of Hermes
/// - `plugins.platforms.telegram.telegram_clarify_binding:_ident` of Hermes
/// - `plugins.platforms.telegram.telegram_clarify_binding:log_resolved` of Hermes
/// - `plugins.platforms.telegram.telegram_clarify_binding:tap_matches_prompt` of Hermes
pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handle_callback_query",
        needs!(
            answer!(
                ".update.callback_query.",
                "_handle_choice_picker_callback.__qualname__",
                "_handle_clarify_callback.__qualname__",
                "_handle_exec_approval_callback.__qualname__",
                "_handle_gmail_triage_callback.__qualname__",
                "_handle_model_picker_callback.__qualname__",
                "_handle_slash_confirm_callback.__qualname__",
                "_handle_update_prompt_callback.__qualname__",
            ),
            &[".update.callback_query"],
        ),
        |call| async {
            let adapter = Adapter::of(call);
            if !adapter
                .outside::<Truth>(".update.callback_query")
                .is_some_and(|query| query.0)
            {
                return Ok(());
            }
            if INSIDE.iter().any(|method| !adapter.own(method)) {
                return Err(for_python());
            }
            adapter.it.call::<()>("_accept_update", ()).await?;
            adapter
                .pressed(Tap::of(call, ".update.callback_query."))
                .await
        }
    ),
    pressed!("_handle_exec_approval_callback", |adapter, tap, data| {
        adapter.answer_permission(&tap, data)
    }),
    pressed!("_handle_slash_confirm_callback", |adapter, tap, data| {
        adapter.answer_confirm(&tap, data)
    }),
    pressed!("_handle_clarify_callback", |adapter, tap, data| adapter
        .answer_agent(&tap, data)),
    pressed!("_handle_update_prompt_callback", |adapter, tap, data| {
        adapter.answer_update(&tap, data)
    }),
    pressed!("_handle_gmail_triage_callback", |adapter, tap, data| {
        adapter.answer_mail(&tap, data)
    }),
];
