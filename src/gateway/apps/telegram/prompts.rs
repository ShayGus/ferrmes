//! Questions with buttons: an update, a permission for a command, a choice of the agent, and the lists of models.
//!
//! Hermes keeps in the adapter which question a button belongs to. The number of a question is another one after each
//! start, so that an old button never answers a new question.

use std::sync::OnceLock;

use serde_json::{Map, Value, json};

use super::{
    ADAPTER, Done,
    adapter::{Adapter, settings},
    buttons::{all_words, button, escape, html_form, in_twos, keyboard, label, words},
    errors::Problem,
    message::needs,
    picker,
    send::{Target, telegram_form, value},
    sent::{failed, sent},
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    delivery::caught,
    python::is_true,
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Dict, Object, Tuple, to_text},
    },
};

macro_rules! prompt {
    ($($more:literal),* $(,)?) => {
        settings!(
            "",
            "_send_message_with_thread_fallback.__qualname__",
            "format_message.__qualname__"
            $(, $more)*
        )
    };
}

/// A question that is ready to go out.
pub(super) struct Question<'a> {
    pub(super) text: String,
    pub(super) form: Value,
    pub(super) buttons: Option<Live<'a>>,
}

/// What the adapter keeps after the send: the name of its dictionary, the key and the value.
pub(super) type Kept = (&'static str, Value, Value);

impl<'a> Adapter<'a> {
    /// Sends a question. Each error is a failed result, and Hermes then asks with a text.
    pub(super) async fn ask_person(
        &self,
        what: &str,
        target: &Target<'_>,
        (thread, mode): (Option<&str>, &Value),
        question: impl Future<Output = Done<Option<Question<'a>>>>,
        keep: impl FnOnce(&Live<'a>, &Value) -> Vec<Kept>,
    ) -> Done<Value> {
        if !self.is("_bot", false) {
            return value(&failed("Not connected"));
        }
        let send = async {
            let Some(Question {
                text,
                form,
                buttons,
            }) = question.await?
            else {
                return Ok(failed("No choices"));
            };
            let message = self
                .send_question(target, thread, &text, form, buttons.as_ref(), mode)
                .await?;
            let message = message.ok_or_else(for_python)?;
            self.it
                .call::<()>("_dm_prompt_index.remember", (&buttons, &message))
                .await?;
            let id: Value = message.field("message_id").await?;
            for (place, key, kept) in keep(&message, &id) {
                self.it.put(place, key, kept).await?;
            }
            Ok(sent(to_text(&id).ok_or_else(for_python)?))
        };
        let result = match caught(send.await)? {
            Ok(result) => result,
            Err(error) => {
                let error = Problem::new(&self.it, error).await?.safe_text().await;
                tracing::warn!("[{}] {what} failed: {error}", self.name());
                failed(error)
            }
        };
        value(&result)
    }

    /// The next number of a counter. The first number is another one after each start.
    async fn next_number(&self, counter: &str) -> Done<Value> {
        let numbers = if let Some(numbers) = self.it.child(counter).await? {
            numbers
        } else {
            let numbers = self
                .it
                .other(&format!("{ADAPTER}:prompt_id_counter"))
                .part_of("", ())
                .await?;
            self.it.set(counter, &numbers).await?;
            numbers
        };
        self.it.function("builtins:next", [numbers]).await
    }

    async fn update_question(&self, text: &str, default: &str) -> Done<Question<'a>> {
        let hint = if default.is_empty() {
            String::new()
        } else {
            words(&self.it, "prompt.default_hint", json!({"default": default})).await?
        };
        let header = words(&self.it, "prompt.update_header", json!({})).await?;
        let text = self
            .with_signs(&format!("☤ *{header}*\n\n{text}{hint}"))
            .await?;
        let number =
            to_text(&self.next_number("_update_prompt_counter").await?).ok_or_else(for_python)?;
        let buttons = vec![
            button(label("prompt.affirm"), format!("update_prompt:y:{number}")),
            button(label("prompt.negate"), format!("update_prompt:n:{number}")),
        ];
        let buttons = keyboard(&self.it, vec![buttons.into()]).await?;
        // This comes before the send: an older message must not answer while Telegram takes the new one.
        self.it.set("_update_prompt_id", number).await?;
        Ok(Question {
            text,
            form: telegram_form(),
            buttons: Some(buttons),
        })
    }

    async fn confirm_question(&self, message: &str, id: &str) -> Done<Question<'a>> {
        let buttons = vec![
            json!([
                button(label("slash_confirm.approve_once"), format!("sc:once:{id}")),
                button(
                    label("slash_confirm.always_approve"),
                    format!("sc:always:{id}")
                ),
            ]),
            json!([button(
                label("slash_confirm.cancel"),
                format!("sc:cancel:{id}")
            )]),
        ];
        let buttons = keyboard(&self.it, buttons).await?;
        // The signs of Telegram make the text longer, so the limit counts with them.
        let dots = self.with_signs("...").await?.encode_utf16().count();
        let room = self.most() - i64::try_from(dots).unwrap_or(0);
        let signs = json!({"escape": Object::argument("self.format_message")});
        let text: String = self
            .it
            .call_named("_ea_fit", (message, room), signs)
            .await?;
        let text = self.with_signs(&text).await?;
        Ok(Question {
            text,
            form: telegram_form(),
            buttons: Some(buttons),
        })
    }

    /// The answers stand in the text, because a phone cuts a long button. A button has only the number.
    async fn agent_question(
        &self,
        question: &str,
        choices: &[Value],
        id: &str,
    ) -> Done<Question<'a>> {
        let mut text = format!("❓ {}", escape(question));
        if choices.is_empty() {
            return Ok(Question {
                text,
                form: html_form(),
                buttons: None,
            });
        }
        text.push_str("\n\n");
        for (index, choice) in choices.iter().enumerate() {
            let line = if index == 0 { "" } else { "\n" };
            let choice = escape(&to_text(choice).ok_or_else(for_python)?);
            text += line;
            text += &(index + 1).to_string();
            text += ". ";
            text += &choice;
        }
        let buttons = if waiting_with_many(&self.it, id).await?.is_some() {
            let hint = words(&self.it, "prompt.multi_hint", json!({})).await?;
            text = text + "\n\n<i>" + &escape(&hint) + "</i>";
            many_choices(&self.it, id, choices.len(), &[]).await?
        } else {
            let mut rows: Vec<Value> = (0..choices.len())
                .map(|index| json!([button((index + 1).to_string(), format!("cl:{id}:{index}"))]))
                .collect();
            rows.push(json!([button(
                label("prompt.other"),
                format!("cl:{id}:other")
            )]));
            keyboard(&self.it, rows).await?
        };
        Ok(Question {
            text,
            form: html_form(),
            buttons: Some(buttons),
        })
    }
}

/// The question of the agent that waits for an answer, if the person can choose more than one answer.
pub(super) async fn waiting_with_many<'a>(near: &Live<'a>, id: &str) -> Done<Option<Live<'a>>> {
    let Some(entry) = near
        .made_by("approval.clarify_gateway:get_pending", [id])
        .await?
    else {
        return Ok(None);
    };
    let is_many =
        is_true(&entry.field("multi_select").await?) && is_true(&entry.field("choices").await?);
    Ok(is_many.then_some(entry))
}

/// The buttons for a question with more than one answer: a box for each choice, then another answer, then the end.
pub(super) async fn many_choices<'a>(
    near: &Live<'a>,
    id: &str,
    count: usize,
    chosen: &[usize],
) -> Done<Live<'a>> {
    let mut rows: Vec<Value> = (0..count)
        .map(|index| {
            let sign = if chosen.contains(&index) {
                '☑'
            } else {
                '☐'
            };
            json!([button(
                format!("{sign} {}", index + 1),
                format!("cl:{id}:t{index}")
            )])
        })
        .collect();
    rows.push(json!([button(
        label("prompt.other"),
        format!("cl:{id}:other")
    )]));
    rows.push(json!([button(label("prompt.send"), format!("cl:{id}:go"))]));
    keyboard(near, rows).await
}

/// A line of Hermes for the card of a permission. Its first word is bold.
async fn bold_label(near: &Live<'_>, key: &str) -> Done<String> {
    let line = words(near, key, json!({})).await?;
    Ok(match line.split_once(':') {
        Some((label, rest)) => format!("<b>{}:</b>{}", escape(label), escape(rest)),
        None => format!("<b>{}</b>", escape(&line)),
    })
}

/// These functions also do the work of the helpers that only they call:
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._send_prompt` of Hermes
/// - `plugins.platforms.telegram.adapter:_bold_label_html` of Hermes
pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._EA_HEADER",
        |call| async {
            let near = Live::argument(call, "self");
            let text = words(&near, "gateway.exec_approval.header", json!({})).await?;
            Ok(format!("⚠️ <b>{}</b>\n\n", escape(&text)))
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._EA_REASON_LABEL",
        |call| async {
            let near = Live::argument(call, "self");
            let text = words(&near, "gateway.exec_approval.reason_label", json!({})).await?;
            Ok(format!("{}: ", escape(&text)))
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._EA_SMART_DENY_LINE",
        |call| async {
            let near = Live::argument(call, "self");
            let line = bold_label(&near, "gateway.exec_approval.smart_deny_line").await?;
            Ok(format!("\n\n{line}"))
        }
    ),
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._ea_escape",
        &[],
        |call, text: String| escape(&text)
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._EA_ACTION_LABELS",
        |call| async {
            const ANSWERS: [&str; 4] = ["once", "session", "always", "deny"];
            // They are shorter than the usual words, because two buttons share a row on a phone.
            let texts = ANSWERS.map(|answer| label(&format!("approval.action_{answer}")));
            let texts = all_words(&Live::argument(call, "self"), texts).await?;
            let labels = ANSWERS
                .map(str::to_owned)
                .into_iter()
                .zip(texts.map(Value::from));
            Ok(labels.collect::<Map<_, _>>())
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._send_control_message",
        prompt!(),
        |call,
         chat_id: Value,
         text: String,
         parse_mode: Value,
         thread_id: Value,
         metadata: Option<Dict>,
         reply_markup: Value,
         reply_to_mode: Value| async {
            let adapter = Adapter::of(call);
            let target = Target::new(&chat_id, metadata.as_ref())?;
            let thread = if thread_id.is_null() {
                None
            } else {
                to_text(&thread_id)
            };
            let buttons = (!reply_markup.is_null()).then(|| Live::argument(call, "reply_markup"));
            adapter
                .send_question(
                    &target,
                    thread.as_deref(),
                    &text,
                    parse_mode,
                    buttons.as_ref(),
                    &reply_to_mode,
                )
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_update_prompt",
        prompt!(),
        |call, chat_id: Value, prompt: String, default: Value, metadata: Option<Dict>| async {
            let adapter = Adapter::of(call);
            let target = Target::new(&chat_id, metadata.as_ref())?;
            let default = if is_true(&default) {
                to_text(&default).ok_or_else(for_python)?
            } else {
                String::new()
            };
            let question = async { adapter.update_question(&prompt, &default).await.map(Some) };
            let way = (target.thread.as_deref(), &adapter.reply_mode());
            adapter
                .ask_person("send_update_prompt", &target, way, question, |_, _| {
                    Vec::new()
                })
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._send_exec_approval_prompt",
        needs!(
            prompt!(),
            &[
                ".prompt.actions",
                ".prompt.chat_id",
                ".prompt.metadata",
                ".prompt.request_id",
                ".prompt.session_key",
                ".prompt.text",
            ]
        ),
        |call| async {
            let adapter = Adapter::of(call);
            let chat: Value = call.need(".prompt.chat_id").ok_or_else(for_python)?;
            let metadata: Option<Dict> = call.need::<Option<Dict>>(".prompt.metadata").flatten();
            let actions: Vec<Action> = call.need(".prompt.actions").ok_or_else(for_python)?;
            let text: String = call.need(".prompt.text").ok_or_else(for_python)?;
            let [session, request] = [".prompt.session_key", ".prompt.request_id"]
                .map(|name| call.need::<Value>(name).unwrap_or_default());
            let target = Target::new(&chat, metadata.as_ref())?;
            let number = OnceLock::new();
            let question = async {
                let id = adapter.next_number("_approval_counter").await?;
                let shown = to_text(&id).ok_or_else(for_python)?;
                number.get_or_init(|| id);
                let buttons: Vec<Value> = actions
                    .into_iter()
                    .map(
                        |Tuple {
                             items: (label, choice, _),
                         }| {
                            button(
                                label,
                                format!("ea:{}:{shown}", to_text(&choice).unwrap_or_default()),
                            )
                        },
                    )
                    .collect();
                let buttons = keyboard(&adapter.it, in_twos(&buttons)).await?;
                Ok(Some(Question {
                    text,
                    form: html_form(),
                    buttons: Some(buttons),
                }))
            };
            let way = (target.thread.as_deref(), &adapter.reply_mode());
            let keep = |_: &Live<'_>, _: &Value| {
                let id = number.get().cloned().unwrap_or_default();
                let mut kept = vec![("_approval_state", id.clone(), session)];
                if is_true(&request) {
                    kept.push(("_approval_request_ids", id, request));
                }
                kept
            };
            adapter
                .ask_person("send_exec_approval", &target, way, question, keep)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_slash_confirm",
        prompt!(),
        |call,
         chat_id: Value,
         message: Value,
         session_key: Value,
         confirm_id: String,
         metadata: Option<Dict>| async {
            let adapter = Adapter::of(call);
            let target = Target::new(&chat_id, metadata.as_ref())?;
            let message = to_text(&message).ok_or_else(for_python)?;
            let question = async {
                adapter
                    .confirm_question(&message, &confirm_id)
                    .await
                    .map(Some)
            };
            let way = (target.thread.as_deref(), &adapter.reply_mode());
            let keep = |_: &Live<'_>, _: &Value| {
                vec![("_slash_confirm_state", json!(confirm_id), session_key)]
            };
            adapter
                .ask_person("send_slash_confirm", &target, way, question, keep)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_clarify",
        prompt!(),
        |call,
         chat_id: Value,
         question: String,
         choices: Option<Vec<Value>>,
         clarify_id: String,
         session_key: Value,
         metadata: Option<Dict>| async {
            let adapter = Adapter::of(call);
            let target = Target::new(&chat_id, metadata.as_ref())?;
            let choices = choices.unwrap_or_default();
            let question = async {
                adapter
                    .agent_question(&question, &choices, &clarify_id)
                    .await
                    .map(Some)
            };
            let way = (target.thread.as_deref(), &Value::Null);
            let keep = |message: &Live<'_>, _: &Value| {
                let bind =
                    "plugins.platforms.telegram.telegram_clarify_binding:ClarifyPrompt.from_sent";
                let bound =
                    json!({(NEW.as_str()): bind, "args": [session_key, message], "named": {}});
                vec![("_clarify_state", json!(clarify_id), bound)]
            };
            adapter
                .ask_person("send_clarify", &target, way, question, keep)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_model_picker",
        prompt!("_PROVIDER_PAGE_SIZE"),
        |call,
         chat_id: Value,
         providers: Vec<Value>,
         current_model: Value,
         current_provider: Value,
         session_key: Value,
         metadata: Option<Dict>| async {
            let adapter = Adapter::of(call);
            let target = Target::new(&chat_id, metadata.as_ref())?;
            let question = async {
                let (buttons, page) = picker::providers(&adapter, &providers, 0).await?;
                let shown = picker::name_of(&adapter.it, &current_provider).await?;
                let text = picker::list_text(&adapter.it, &current_model, &shown, &page).await?;
                let text = adapter.with_signs(&text).await?;
                Ok(Some(Question {
                    text,
                    form: telegram_form(),
                    buttons: Some(buttons),
                }))
            };
            let thread = target.place.get("thread_id");
            let thread = if thread.is_null() {
                None
            } else {
                to_text(thread)
            };
            let way = (thread.as_deref(), &adapter.reply_mode());
            let keep = |_: &Live<'_>, id: &Value| {
                let state = json!({
                    "msg_id": id,
                    "providers": Object::argument("providers"),
                    "session_key": session_key,
                    "on_model_selected": Object::argument("on_model_selected"),
                    "current_model": current_model,
                    "current_provider": current_provider,
                    "provider_page": 0,
                });
                vec![("_model_picker_state", json!(target.text), state)]
            };
            adapter
                .ask_person("send_model_picker", &target, way, question, keep)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_choice_picker",
        prompt!(),
        |call,
         chat_id: Value,
         title: String,
         choices: Vec<Map<String, Value>>,
         session_key: Value,
         metadata: Option<Dict>| async {
            let adapter = Adapter::of(call);
            let target = Target::new(&chat_id, metadata.as_ref())?;
            let question = async {
                if choices.is_empty() {
                    return Ok(None);
                }
                let mut buttons = Vec::with_capacity(choices.len());
                for (index, choice) in choices.iter().enumerate() {
                    let text = picker::first_of(choice, &["label", "value"])?;
                    let sign = if choice.get("is_current").is_some_and(is_true) {
                        "✓ "
                    } else {
                        ""
                    };
                    buttons.push(button(format!("{sign}{text}"), format!("cp:{index}")));
                }
                let buttons = keyboard(&adapter.it, in_twos(&buttons)).await?;
                let text = adapter.with_signs(&title).await?;
                Ok(Some(Question {
                    text,
                    form: telegram_form(),
                    buttons: Some(buttons),
                }))
            };
            let thread = target.place.get("thread_id");
            let thread = if thread.is_null() {
                None
            } else {
                to_text(thread)
            };
            let way = (thread.as_deref(), &adapter.reply_mode());
            let keep = |_: &Live<'_>, id: &Value| {
                let state = json!({
                    "msg_id": id,
                    "choices": Object::argument("choices"),
                    "session_key": session_key,
                    "on_choice_selected": Object::argument("on_choice_selected"),
                });
                vec![("_choice_picker_state", json!(target.text), state)]
            };
            adapter
                .ask_person("send_choice_picker", &target, way, question, keep)
                .await
        }
    ),
];

/// A button for a permission: the text, the answer and the color.
type Action = Tuple<(Value, Value, Value)>;
