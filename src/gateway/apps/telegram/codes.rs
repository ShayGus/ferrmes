//! One-time codes for a login in the browser of the agent.
//!
//! A bot has no private form, so the code comes as a normal message. It answers a question of the bot, and only the
//! person of that question can give it. The bot deletes the message and gives the code to the waiting browser. The code
//! never gets to the agent, and never into a log. An answer to a question that ended is a code too.

use serde_json::{Value, json};

use super::{
    Done,
    adapter::{Adapter, settings},
    batches::read,
    buttons::{all_words, escape, told, words},
    errors::Problem,
    message::needs,
    prompts::Question,
    routes::number,
    send::Target,
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    delivery::caught,
    python::number as real_number,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, for_python, inner},
        values::{Dict, Object, Truth, is_true, is_word, to_text},
    },
};

const CARDS: &str = "_vault_code_reply_state";
/// The questions that ended, and the person of each one.
const ENDED: &str = "_vault_code_retired_state";
const MOST_ENDED: usize = 512;
/// The library writes each update into its log at the lowest level. This filter stops that while a question waits.
const FILTER: &str = "plugins.platforms.telegram.telegram_vault_code:_DropPendingCodeUpdates";
const CARD: &str = "plugins.platforms.telegram.telegram_vault_code:_CodeReply";
const TIME_IS_UP: &str = "plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin.send_vault_code_prompt.<locals>.<lambda>";
const NOW: &str = ":time.monotonic()";
const HTML: &str = "telegram.constants:ParseMode.HTML";

/// The most letters of the hint, and of the text in the empty field, which Telegram limits.
const MOST_HINT: usize = 300;
const MOST_LABEL: usize = 64;

fn start(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

/// The entries of a dictionary with two texts as the key: the chat and the message.
fn entries(state: Option<Value>) -> Vec<(Value, Value)> {
    let state = state
        .and_then(|mut state| state.get_mut("$map").map(Value::take))
        .unwrap_or_default();
    serde_json::from_value(state).unwrap_or_default()
}

fn place(chat: &str, message: &str) -> Value {
    json!({"$tuple": [chat, message]})
}

/// The message of a person, as far as it says whether it is a code.
struct Answer {
    chat: String,
    message: Value,
    person: String,
    replied_to: Option<String>,
    is_private: bool,
}

impl Answer {
    fn of(call: &Call) -> Done<Self> {
        let get = |name: &str| {
            call.need::<Value>(&format!(".msg.{name}"))
                .unwrap_or_default()
        };
        let text = |value: Value| {
            if is_true(&value) {
                to_text(&value).ok_or_else(for_python)
            } else {
                Ok(String::new())
            }
        };
        let replied_to = get("reply_to_message.message_id");
        let replied_to = (!replied_to.is_null())
            .then(|| text(replied_to))
            .transpose()?;
        Ok(Self {
            chat: text(get("chat_id"))?,
            message: get("message_id"),
            person: text(get("from_user.id"))?,
            replied_to,
            is_private: is_word(&get("chat.type"), "private"),
        })
    }
}

impl<'a> Adapter<'a> {
    /// The question that waits for this message, and whether the message answers a question that ended.
    ///
    /// Only the person of a question can answer it. A message of this person in a private chat answers the newest one.
    fn card_for(&self, answer: &Answer) -> Done<(Option<Value>, bool)> {
        let now: f64 = self.outside(NOW).ok_or_else(for_python)?;
        let cards = entries(self.setting(CARDS));
        let get = |card: &Value, field: &str| card["f"].get(field).cloned().unwrap_or_default();
        let is_own = |card: &Value| get(card, "user_id") == answer.person.as_str();
        let is_open =
            |card: &Value| real_number(&get(card, "expires_at")).is_some_and(|end| now < end);
        if let Some(message) = &answer.replied_to {
            let key = place(&answer.chat, message);
            let card = cards.iter().find(|(known, _)| *known == key);
            if let Some((_, card)) = card.filter(|(_, card)| is_own(card)) {
                return Ok(if is_open(card) {
                    (Some(key), false)
                } else {
                    (None, true)
                });
            }
            let ended = entries(self.setting(ENDED));
            if ended
                .iter()
                .any(|(known, person)| *known == key && *person == answer.person.as_str())
            {
                return Ok((None, true));
            }
        }
        if !answer.is_private {
            return Ok((None, false));
        }
        let is_here = |key: &Value| key["$tuple"][0] == answer.chat.as_str();
        let mut newest = cards.into_iter().rev();
        let card = newest.find(|(key, card)| is_here(key) && is_own(card) && is_open(card));
        Ok((card.map(|(key, _)| key), false))
    }

    /// One of the two dictionaries. It is new if the adapter does not have it.
    async fn state(&self, name: &str) -> Done<Live<'a>> {
        if let Some(state) = self.it.make("__dict__.get", [name]).await? {
            return Ok(state);
        }
        self.it.set(name, json!({})).await?;
        self.it.part(name).await
    }

    /// Counts the questions that wait, for the filter of the log.
    async fn count_waiting(&self, change: i64) -> Done<()> {
        let filter = self.it.other(FILTER);
        let waiting: i64 = filter.field("pending").await?;
        self.it
            .function(
                "builtins:setattr",
                (filter, "pending", (waiting + change).max(0)),
            )
            .await
    }

    /// Takes the question out of those that wait. A late answer to it is still a code.
    async fn take_card(&self, key: &Value) -> Done<Option<Live<'a>>> {
        let cards = self.state(CARDS).await?;
        let Some(card) = cards.make("pop", (key, None::<()>)).await? else {
            return Ok(None);
        };
        self.count_waiting(-1).await?;
        let ended = self.state(ENDED).await?;
        ended
            .put("", key, card.field::<Value>("user_id").await?)
            .await?;
        while ended.length().await? > MOST_ENDED {
            let first = self.it.other("builtins:iter").part_of("", [&ended]).await?;
            let first: Value = self.it.function("builtins:next", [first]).await?;
            ended.call::<()>("pop", [first]).await?;
        }
        Ok(Some(card))
    }

    async fn log_fault(&self, what: &str, result: Done<()>) -> Done<()> {
        if let Err(error) = caught(result)? {
            let error = Problem::new(&self.it, error).await?.safe_text().await;
            tracing::debug!("[{}] vault code {what} failed: {error}", self.name());
        }
        Ok(())
    }

    /// Writes the result into the question of the bot.
    async fn show_end(&self, card: &Live<'_>, is_done: bool) -> Done<()> {
        let end = if is_done { "submitted_footer" } else { "ended" };
        let work = async {
            let notice = words(
                &self.it,
                &format!("platform.shared.vault_code.{end}"),
                json!({}),
            )
            .await?;
            let [chat, message, text] =
                read(card, ["chat_id", "prompt_message_id", "prompt_text"]).await?;
            let [chat, message, text] =
                [chat, message, text].map(|value| to_text(&value).unwrap_or_default());
            let named = json!({
                "chat_id": number(&chat)?, "message_id": number(&message)?, "text": format!("{text}\n\n{notice}"),
                "parse_mode": Object::name(HTML),
            });
            self.it
                .call_named::<()>("_bot.edit_message_text", (), named)
                .await
        };
        self.log_fault("card edit", work.await).await
    }

    async fn end_card(&self, key: &Value, is_done: bool) -> Done<()> {
        match self.take_card(key).await? {
            Some(card) => self.show_end(&card, is_done).await,
            None => Ok(()),
        }
    }

    async fn tell_about_code(&self, chat: &str, message: &str, key: &str) -> Done<()> {
        let work = async {
            let named = json!({
                "chat_id": number(chat)?, "text": told(key, json!({})), "reply_to_message_id": number(message)?,
            });
            self.it
                .call_named::<()>("_bot.send_message", (), named)
                .await
        };
        self.log_fault("notice", work.await).await
    }

    /// Takes a message that is a code. `true` means that nothing else may see it.
    async fn take_code(&self, answer: &Answer) -> Done<bool> {
        let (key, is_late) = self.card_for(answer)?;
        let message = to_text(&answer.message).ok_or_else(for_python)?;
        let card = match &key {
            Some(key) => self.take_card(key).await?,
            None => None,
        };
        if card.is_none() && !is_late {
            return Ok(false);
        }
        self.it.call::<()>("_accept_update", ()).await?;
        // The answer says that the message is gone. A delete that only waits must not count.
        let is_deleted: Truth = self
            .it
            .call("delete_message_confirmed", (&answer.chat, message))
            .await?;
        let mut is_taken = false;
        let mut card_place = (
            answer.chat.clone(),
            answer.replied_to.clone().unwrap_or_default(),
        );
        if let Some(card) = &card {
            // The code stays in Python.
            let code = json!({(NEW.as_str()): "builtins:str.strip", "args": [Object::argument("msg.text")], "named": {}});
            let has_text = self
                .it
                .function::<Truth>("builtins:bool", [Object::argument("msg.text")])
                .await?
                .0;
            if has_text && self.it.function::<Truth>("builtins:bool", [&code]).await?.0 {
                is_taken = card.call::<Truth>("submit", [code]).await?.0;
            }
            self.show_end(card, is_taken).await?;
            let [chat, message] = read(card, ["chat_id", "prompt_message_id"]).await?;
            card_place = (
                to_text(&chat).unwrap_or_default(),
                to_text(&message).unwrap_or_default(),
            );
        }
        let (chat, message) = &card_place;
        if !is_deleted.0 {
            self.tell_about_code(chat, message, "platform.telegram.vault_code.delete_failed")
                .await?;
        }
        if !is_taken {
            self.tell_about_code(chat, message, "platform.shared.vault_code.ended")
                .await?;
        }
        Ok(true)
    }

    /// Asks the person for the code. In a group, only this person gets the field for the answer.
    async fn ask_for_code(
        &self,
        target: &Target<'_>,
        (site, hint, person): (&str, &str, &str),
        seconds: f64,
    ) -> Done<Value> {
        let texts = [
            told("platform.shared.vault_code.title", json!({"site": site})),
            told("platform.telegram.vault_code.body", json!({"site": site})),
            told("platform.shared.vault_code.input_label", json!({})),
        ];
        let [title, body, label] = all_words(&self.it, texts).await?;
        let mut text = format!("<b>{}</b>\n{}", escape(&title), escape(&body));
        if !hint.is_empty() {
            text = format!("{text}\n{}", escape(&start(hint, MOST_HINT)));
        }
        if target.text.starts_with('-') {
            text = format!(
                "<a href=\"tg://user?id={}\">\u{2063}</a>{text}",
                number(person)?
            );
        }
        let field =
            json!({"selective": true, "input_field_placeholder": start(&label, MOST_LABEL)});
        let field = self
            .it
            .other("telegram:ForceReply")
            .part_of_named("", (), field)
            .await?;
        let question = Question {
            text: text.clone(),
            form: Object::name(HTML).into(),
            buttons: Some(field),
        };
        let mut message = None;
        let way = (target.thread.as_deref(), &Value::Null);
        let keep = |sent: &Live<'a>, id: &Value| {
            message = Some((sent.clone(), id.clone()));
            Vec::new()
        };
        // The answer can come at once, and the log must not get it. So the filter begins before the question goes out.
        self.count_waiting(1).await?;
        let result = self
            .ask_person(
                "send_vault_code_prompt",
                target,
                way,
                async { Ok(Some(question)) },
                keep,
            )
            .await;
        if result.is_err() || message.is_none() {
            self.count_waiting(-1).await?;
        }
        let result = result?;
        let Some((message, id)) = message else {
            return Ok(result);
        };
        let chat = match message.known_field::<Value>("chat_id").await? {
            Some(chat) => to_text(&chat).unwrap_or_default(),
            None => target.text.clone(),
        };
        let id = to_text(&id).unwrap_or_default();
        let key = place(&chat, &id);
        let now: f64 = self
            .it
            .function(
                "plugins.platforms.telegram.telegram_vault_code:time.monotonic",
                (),
            )
            .await?;
        let card = json!({
            (NEW.as_str()): CARD, "args": [], "named": {
                "submit": Object::argument("submit"), "user_id": person, "chat_id": chat, "prompt_message_id": id,
                "prompt_text": text, "expires_at": now + seconds,
            },
        });
        self.state(CARDS).await?.put("", &key, card).await?;
        let known = json!({"self": self.it, "key": key});
        let end = self.it.callback(TIME_IS_UP, known, &[]).await?;
        let clock = self
            .it
            .other("asyncio:get_running_loop")
            .part_of("", ())
            .await?;
        clock.later("call_later", (seconds, end)).await?;
        Ok(result)
    }
}

const ANSWER: &[&str] = &[
    "name",
    CARDS,
    ENDED,
    NOW,
    ".msg.chat_id",
    ".msg.chat.type",
    ".msg.from_user.id",
    ".msg.message_id",
    ".msg.reply_to_message.message_id",
];

/// These functions also do the work of the helpers that only they call:
/// - `plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin._mark_vault_code_card` of Hermes
/// - `plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin._pop_vault_code_reply` of Hermes
/// - `plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin._vault_code_notice` of Hermes
/// - `plugins.platforms.telegram.telegram_vault_code:_t` of Hermes
pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin.send_vault_code_prompt",
        needs!(
            settings!(""),
            &["_send_message_with_thread_fallback.__qualname__"]
        ),
        |call,
         chat_id: Value,
         site: String,
         hint: Value,
         user_id: Value,
         timeout_s: f64,
         metadata: Option<Dict>| async {
            let target = Target::new(&chat_id, metadata.as_ref())?;
            let hint = if is_true(&hint) {
                to_text(&hint).ok_or_else(for_python)?
            } else {
                String::new()
            };
            let person = to_text(&user_id).ok_or_else(for_python)?;
            Adapter::of(call)
                .ask_for_code(&target, (&site, &hint, &person), timeout_s)
                .await
        }
    ),
    inner!(TIME_IS_UP, |call, key: Value| async {
        // The question ended without an answer.
        let near = Live::argument(call, "self");
        let end = near
            .later("_retire_vault_code_reply", (key, "ended"))
            .await?;
        near.other("asyncio:ensure_future").later("", [end]).await?;
        Ok::<_, HermesError>(())
    }),
    flow!(
        "plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin._retire_vault_code_reply",
        &["name"],
        |call, key: Value, outcome: String| async {
            Adapter::of(call)
                .end_card(&key, outcome == "submitted")
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin._match_vault_code_card",
        ANSWER,
        |call| async {
            let (key, is_late) = Adapter::of(call).card_for(&Answer::of(call)?)?;
            Ok::<_, HermesError>(json!({"$tuple": [key, is_late]}))
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin.consume_vault_code_reply",
        ANSWER,
        |call| async { Adapter::of(call).take_code(&Answer::of(call)?).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin._vault_code_replies",
        |call| async { Adapter::of(call).state(CARDS).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin._retired_vault_code_cards",
        |call| async { Adapter::of(call).state(ENDED).await }
    ),
];
