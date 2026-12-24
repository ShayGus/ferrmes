//! Buttons below a message: how they are made, who may press them, and how the bot answers a press.
//!
//! A person who may not press a button gets a short text, and nothing else happens. A button of an old message can stay
//! in the chat after a new start, so each press must come from the message that Hermes knows.

use serde::Serialize;
use serde_json::{Map, Value, json};

use super::{
    ADAPTER, Done,
    adapter::{Adapter, settings},
    errors::Problem,
    gates::Gates,
    markdown::to_telegram,
    message::needs,
    send::{Target, telegram_form},
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    delivery::caught,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Object, Truth, is_true, to_text},
    },
};

/// The most letters in the short answer to a press.
const MOST_ANSWER: usize = 200;

/// The needs of a function that gets the press of a button.
macro_rules! tap {
    ($on:literal) => {
        &[
            concat!($on, "id"),
            concat!($on, "data"),
            concat!($on, "from_user.id"),
            concat!($on, "from_user.first_name"),
            concat!($on, "message"),
            concat!($on, "message.chat_id"),
            concat!($on, "message.chat.type"),
            concat!($on, "message.message_thread_id"),
            concat!($on, "message.message_id"),
            concat!($on, "message.is_topic_message"),
            concat!($on, "message.text"),
            concat!($on, "message.text_html"),
        ]
    };
}
pub(super) use tap;

/// The message with the buttons.
pub(super) struct Card {
    fields: Map<String, Value>,
}

impl Card {
    const FIELDS: [&str; 7] = [
        "chat_id",
        "chat.type",
        "message_thread_id",
        "message_id",
        "is_topic_message",
        "text",
        "text_html",
    ];

    pub(super) fn get(&self, name: &str) -> &Value {
        self.fields.get(name).unwrap_or(&Value::Null)
    }

    /// `str(message.name)`, or `None`.
    pub(super) fn written(&self, name: &str) -> Done<Option<String>> {
        let value = self.get(name);
        // A word of the library is its text.
        let value = value.get("v").unwrap_or(value);
        (!value.is_null())
            .then(|| to_text(value).ok_or_else(for_python))
            .transpose()
    }
}

/// A press of a button.
pub(super) struct Tap<'a> {
    pub(super) it: Live<'a>,
    pub(super) id: Value,
    pub(super) data: String,
    /// The person who pressed it.
    pub(super) person: Value,
    pub(super) name: Value,
    pub(super) card: Option<Card>,
}

impl<'a> Tap<'a> {
    /// The press in a parameter. `on` is the path to it, such as `.query.`.
    pub(super) fn of(call: &'a Call, on: &str) -> Self {
        let get = |name: &str| {
            call.need::<Value>(&format!("{on}{name}"))
                .unwrap_or_default()
        };
        let has_card = !get("message").is_null();
        Self {
            it: Live::argument(call, on.trim_matches('.')),
            id: get("id"),
            data: get("data").as_str().unwrap_or_default().to_owned(),
            person: get("from_user.id"),
            name: get("from_user.first_name"),
            card: has_card.then(|| Card {
                fields: Card::FIELDS
                    .map(|name| (name.to_owned(), get(&format!("message.{name}"))))
                    .into_iter()
                    .collect(),
            }),
        }
    }

    /// Telegram can leave the message out in a private chat with topics. Hermes knows its own messages there.
    pub(super) async fn with_known_card(mut self, adapter: &Adapter<'a>) -> Done<Self> {
        let bot = adapter.it.child("_bot").await?;
        self.it = adapter
            .it
            .part_of("_dm_prompt_index.track", (&self.it, bot))
            .await?;
        if self.card.is_none()
            && let Some(message) = self.it.child("message").await?
        {
            let mut fields = Map::new();
            for name in Card::FIELDS {
                fields.insert(
                    name.to_owned(),
                    message.known_field(name).await?.unwrap_or_default(),
                );
            }
            self.card = Some(Card { fields });
        }
        Ok(self)
    }

    /// A field of the message with the button, as a text.
    pub(super) fn written(&self, name: &str) -> Done<Option<String>> {
        self.card
            .as_ref()
            .map_or(Ok(None), |card| card.written(name))
    }

    pub(super) fn text(&self) -> &str {
        self.card
            .as_ref()
            .and_then(|card| card.get("text").as_str())
            .unwrap_or_default()
    }

    /// Shows a short text to the person. `false` means that the press is too old for an answer.
    pub(super) async fn answer(&self, text: Option<&str>, is_alert: bool) -> Done<bool> {
        let named = match text {
            None => json!({}),
            Some(text) if is_alert => json!({"text": text, "show_alert": true}),
            Some(text) => json!({"text": text}),
        };
        let Err(error) = caught(self.it.call_named::<Value>("answer", (), named).await)? else {
            return Ok(true);
        };
        let problem = Problem::new(&self.it, error).await?;
        if !problem.is_old_press().await {
            return Err(problem.error);
        }
        tracing::debug!("[Telegram] callback answer refused for an expired query");
        Ok(false)
    }

    /// Changes the message, and takes its buttons away.
    pub(super) async fn edit(&self, text: &str, form: Value) -> Done<()> {
        let named = json!({"text": text, "parse_mode": form, "reply_markup": null});
        self.it
            .call_named::<Value>("edit_message_text", (), named)
            .await
            .map(|_| ())
    }
}

/// `html.escape(text)`.
pub(super) fn escape(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => safe.push_str("&amp;"),
            '<' => safe.push_str("&lt;"),
            '>' => safe.push_str("&gt;"),
            '"' => safe.push_str("&quot;"),
            '\'' => safe.push_str("&#x27;"),
            letter => safe.push(letter),
        }
    }
    safe
}

pub(super) fn html_form() -> Value {
    Object::name(&format!("{ADAPTER}:ParseMode.HTML")).into()
}

/// A text of Hermes in the language of the person. Python reads it when it makes the button or the message.
pub(super) fn told(key: &str, named: Value) -> Value {
    let key = if ["gateway.", "platform."]
        .iter()
        .any(|start| key.starts_with(start))
    {
        key.to_owned()
    } else {
        format!("platform.telegram.{key}")
    };
    let mut text = json!({(NEW.as_str()): format!("{ADAPTER}:t"), "args": [key]});
    text["named"] = named;
    text
}

/// The text itself.
pub(super) async fn words(near: &Live<'_>, key: &str, named: Value) -> Done<String> {
    near.function("builtins:str", [told(key, named)]).await
}

/// Some texts with one question to Python.
pub(super) async fn all_words<const N: usize>(
    near: &Live<'_>,
    texts: [Value; N],
) -> Done<[String; N]> {
    let texts: Vec<String> = near.function("builtins:list", [texts.to_vec()]).await?;
    texts
        .try_into()
        .map_err(|_| HermesError::new("builtins:ValueError", "a text is missing"))
}

/// The first name of the person who pressed the button.
pub(super) async fn first_name(near: &Live<'_>, tap: &Tap<'_>) -> Done<String> {
    if is_true(&tap.name) {
        return to_text(&tap.name).ok_or_else(for_python);
    }
    words(near, "user_fallback", json!({})).await
}

/// The start of a text that is not too long for the answer to a press.
pub(super) fn short(text: &str) -> String {
    text.chars().take(MOST_ANSWER).collect()
}

/// A text of Hermes for the answer to a press.
pub(super) async fn toast(near: &Live<'_>, key: &str) -> Done<String> {
    words(near, key, json!({})).await.map(|text| short(&text))
}

/// The same for the label of a button.
pub(super) fn label(key: &str) -> Value {
    told(key, json!({}))
}

/// A button. `press` is what Telegram sends for a press, at most 64 bytes.
pub(super) fn button(label: impl Into<Value>, press: impl Into<Value>) -> Value {
    let (label, press) = (label.into(), press.into());
    json!({
        (NEW.as_str()): format!("{ADAPTER}:InlineKeyboardButton"), "args": [label], "named": {"callback_data": press},
    })
}

/// Two buttons in each row. More of them would be too small on a phone.
pub(super) fn in_twos(buttons: &[Value]) -> Vec<Value> {
    buttons.chunks(2).map(|row| row.to_vec().into()).collect()
}

pub(super) async fn keyboard<'a>(near: &Live<'a>, rows: Vec<Value>) -> Done<Live<'a>> {
    near.other(&format!("{ADAPTER}:InlineKeyboardMarkup"))
        .part_of("", [rows])
        .await
}

impl<'a> Adapter<'a> {
    /// The text with the signs of Telegram.
    pub(super) async fn with_signs(&self, text: &str) -> Done<String> {
        if self.own("format_message") {
            to_telegram(&self.it, text).await
        } else {
            self.it.call("format_message", [text]).await
        }
    }

    /// Changes the message of a press to this text. It is no fault when this does not work.
    pub(super) async fn edit_quiet(&self, tap: &Tap<'_>, text: &str) -> Done<()> {
        let edit = async {
            let text = self.with_signs(text).await?;
            tap.edit(&text, telegram_form()).await
        };
        caught(edit.await).map(|_| ())
    }

    pub(super) async fn edit_html_quiet(&self, tap: &Tap<'_>, text: &str) -> Done<()> {
        caught(tap.edit(text, html_form()).await).map(|_| ())
    }

    /// Adds the decision to the message with the question, so that the chat keeps what was asked.
    pub(super) async fn edit_with_decision(&self, tap: &Tap<'_>, decision: &str) -> Done<()> {
        let text = tap
            .card
            .as_ref()
            .and_then(|card| card.get("text_html").as_str());
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            let limit: String = self.it.call("_ea_deadline_line", ()).await?;
            let text = if limit.is_empty() {
                text.to_owned()
            } else {
                text.replace(&limit, "")
            };
            let text = format!("{text}\n\n— {}", escape(decision));
            let Err(error) = caught(tap.edit(&text, "HTML".into()).await)? else {
                return Ok(());
            };
            let problem = Problem::new(&self.it, error).await?;
            if !problem.is_refusal().await {
                if !problem.is_from_the_library().await? {
                    return Err(problem.error);
                }
                // The change can be in the chat, so the message stays as it is.
                tracing::debug!("Telegram resolved-prompt edit failed: {}", problem.shown);
                return Ok(());
            }
        }
        self.edit_quiet(tap, decision).await
    }

    /// Answers a press on an old message. When it is too old for this, the text goes to the chat.
    pub(super) async fn answer_or_write(&self, tap: &Tap<'_>, text: &str) -> Done<()> {
        if tap.answer(Some(text), false).await? {
            return Ok(());
        }
        let Some(card) = &tap.card else {
            return Ok(());
        };
        let Some(chat) = card.written("chat_id")? else {
            return Ok(());
        };
        let thread = card
            .written("message_thread_id")?
            .filter(|_| *card.get("is_topic_message") == true);
        let named = json!({"parse_mode": null, "thread_id": thread, "metadata": null});
        let send = self
            .it
            .call_named::<Value>("_send_control_message", (chat, text), named);
        if let Err(error) = caught(send.await)? {
            let error = Problem::new(&self.it, error).await?.safe_text().await;
            tracing::debug!("[Telegram] expired-tap chat note could not be sent: {error}");
        }
        Ok(())
    }

    /// Tells a person that only another one can answer. `requester` is the name of that one, or a sign of Hermes.
    /// `false` means that the person may answer.
    pub(super) async fn refuse(&self, tap: &Tap<'_>, requester: Option<String>) -> Done<bool> {
        let Some(requester) = requester.filter(|name| !name.is_empty()) else {
            return Ok(false);
        };
        let text: String = self
            .it
            .function("gateway.approval_actor:refusal_text", [requester])
            .await?;
        tap.answer(Some(&short(&text)), true).await?;
        Ok(true)
    }

    /// Waits for the rules about people. They can come from a store that needs some time to answer.
    pub(super) async fn wait_for_rights(&self) -> Done<()> {
        if self
            .setting::<Value>("_authorization_check.prepare")
            .is_some_and(|wait| !wait.is_null())
        {
            let wait = format!("{ADAPTER}:authorization_ready");
            self.it.function::<Value>(&wait, [&self.it]).await?;
        }
        Ok(())
    }

    /// Whether the gateway lets the person use the bot.
    pub(super) async fn is_known(
        &self,
        person: &str,
        name: &Value,
        (chat, kind, topic): (Option<String>, Option<String>, Option<String>),
    ) -> Done<bool> {
        if self.own("_is_callback_user_authorized") {
            let name = if is_true(name) { to_text(name) } else { None };
            return Gates::newest(self)
                .await?
                .may_press(person, name, (chat, kind, topic))
                .await;
        }
        let named =
            json!({"chat_id": chat, "chat_type": kind, "thread_id": topic, "user_name": name});
        let is_known: Truth = self
            .it
            .call_named("_is_callback_user_authorized", [person], named)
            .await?;
        Ok(is_known.0)
    }

    /// Whether the person of a press may use the bot. If not, the person gets a short text.
    pub(super) async fn may_press(&self, tap: &Tap<'_>) -> Done<bool> {
        self.wait_for_rights().await?;
        let person = if tap.person.is_null() {
            String::new()
        } else {
            to_text(&tap.person).ok_or_else(for_python)?
        };
        let place = (
            tap.written("chat_id")?,
            tap.written("chat.type")?,
            tap.written("message_thread_id")?,
        );
        if self.is_known(&person, &tap.name, place).await? {
            return Ok(true);
        }
        let refusal = refused(&self.it).await?;
        tap.answer(Some(&refusal), false).await?;
        Ok(false)
    }

    /// The refusal of `gateway.approval_actor` for the person of a press, see [`Adapter::refuse`]. It looks at the
    /// lists of people who may answer for others.
    pub(super) async fn refusal(
        &self,
        rule: &str,
        args: impl Serialize,
        mut named: Map<String, Value>,
    ) -> Done<Option<String>> {
        named.insert(
            "extra".to_owned(),
            Object::argument("self.config.extra").into(),
        );
        let rule = self.it.other(&format!("gateway.approval_actor:{rule}"));
        rule.call_named("", args, named.into()).await
    }

    /// Sends a message with a question or buttons to its topic.
    pub(super) async fn send_question(
        &self,
        target: &Target<'_>,
        thread: Option<&str>,
        text: &str,
        form: Value,
        buttons: Option<&Live<'_>>,
        mode: &Value,
    ) -> Done<Option<Live<'a>>> {
        let reply_to = target.place.reply_to(&Value::Null, mode);
        let mut named = Map::from_iter([
            ("chat_id".to_owned(), target.chat.clone()),
            ("text".to_owned(), text.into()),
            ("parse_mode".to_owned(), form),
        ]);
        named.extend(self.previews().await?);
        if let Some(buttons) = buttons {
            named.insert("reply_markup".to_owned(), json!(buttons));
        }
        named.insert("reply_to_message_id".to_owned(), reply_to.into());
        named.extend(target.place.named(thread, reply_to, mode)?);
        if self.own("_send_message_with_thread_fallback") {
            self.send_control(named).await
        } else {
            self.it
                .make_named("_send_message_with_thread_fallback", (), named.into())
                .await
        }
    }
}

/// The answer to a person who may not press a button.
async fn refused(near: &Live<'_>) -> Done<String> {
    let app = Object::name("gateway.config:Platform.TELEGRAM");
    let tell = format!("{ADAPTER}:unauthorized_action_notice");
    let text: String = near.function(&tell, [app]).await?;
    Ok(text.chars().take(MOST_ANSWER).collect())
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:_unauthorized",
        |call| async { refused(&Live::argument(call, "")).await }
    ),
    flow!(
        "plugins.platforms.telegram.callback_answer:is_stale_query_error",
        |call| async {
            let error = call.get("exc").ok_or_else(for_python)?;
            let near = Live::argument(call, "exc");
            Ok::<_, HermesError>(Problem::new(&near, error).await?.is_old_press().await)
        }
    ),
    flow!(
        "plugins.platforms.telegram.callback_answer:answer_callback",
        tap!(".query."),
        |call, text: Option<String>, show_alert: Truth| async {
            Tap::of(call, ".query.")
                .answer(text.as_deref(), show_alert.0)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.callback_answer:answer_or_note",
        needs!(settings!(".adapter."), tap!(".query.")),
        |call, text: String| async {
            Adapter::given(call)
                .answer_or_write(&Tap::of(call, ".query."), &text)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_resolved_prompt:edit_keeping_prompt",
        needs!(
            settings!(".adapter.", "format_message.__qualname__"),
            tap!(".query.")
        ),
        |call, decision: String| async {
            Adapter::given(call)
                .edit_with_decision(&Tap::of(call, ".query."), &decision)
                .await
        }
    ),
];
