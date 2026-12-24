//! A press of a button that comes without its message (`dm_topic_callbacks.py` of Hermes).
//!
//! In a private chat with topics, Telegram can leave the message out. So the bot remembers its cards in private chats:
//! chat, value of the button, and number of the message. A press without a message gets its card back only when exactly
//! one card of the person who pressed has such a button. A press of another person or in a group finds nothing, and the
//! bot refuses it.

use serde_json::{Map, Value, json};

use super::{Done, batches::read, sent::failed, start::nested};
use crate::gateway::{
    python::{integer, is_true, str_of},
    rules::{
        Call, Rule,
        live::Live,
        macros::flow,
        values::{Dict, Object, Tuple, to_text},
    },
};

/// The most buttons of all cards.
const MOST: usize = 512;
const CARDS: &str = "_messages";
const KEYBOARD: &str = "reply_markup";

/// The chat, the value of the button, and the number of the message.
type Key = Tuple<(String, String, Value)>;

/// A private chat has the number of its person, and that is positive.
fn private(chat: &Value) -> Option<String> {
    let chat = integer(&to_text(chat)?)?;
    (chat > 0).then(|| chat.to_string())
}

/// The chat of a message, if it is a private one, and its number.
async fn place(message: &Live<'_>) -> Done<(Option<String>, Value)> {
    let [chat, id] = read(message, ["chat_id", "message_id"]).await?;
    Ok((private(&chat), id))
}

/// The cards that the bot remembers.
struct Cards<'a>(Live<'a>);

impl<'a> Cards<'a> {
    async fn keys(&self) -> Done<Vec<Key>> {
        self.0
            .function("builtins:list", [self.0.part(CARDS).await?])
            .await
    }

    /// Forgets the buttons of a message. It gives the count of the others.
    async fn forget(&self, chat: &str, message: &Value) -> Done<usize> {
        let mut left = 0;
        for key in self.keys().await? {
            if key.items.0 == chat && key.items.2 == *message {
                self.0.call::<()>("_messages.__delitem__", [key]).await?;
            } else {
                left += 1;
            }
        }
        Ok(left)
    }

    /// Remembers the buttons of a message, in place of the ones that it had.
    async fn remember(&self, keyboard: &Live<'a>, message: &Live<'a>) -> Done<()> {
        let (Some(chat), id) = place(message).await? else {
            return Ok(());
        };
        let left = self.forget(&chat, &id).await?;
        let mut keys: Vec<Key> = Vec::new();
        for value in values(keyboard)
            .await?
            .iter()
            .filter(|value| is_true(value))
        {
            let key = Tuple {
                items: (chat.clone(), str_of(value), id.clone()),
            };
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        let count = left + keys.len();
        let new: Vec<_> = keys
            .into_iter()
            .map(|key| Tuple {
                items: (key, message),
            })
            .collect();
        self.0.call::<()>("_messages.update", [new]).await?;
        for _ in MOST..count {
            let oldest = self
                .0
                .part_of_named("_messages.popitem", (), json!({"last": false}));
            oldest.await?;
        }
        Ok(())
    }

    /// The press with its card. Each edit of the card then changes what the bot remembers.
    async fn track(&self, press: Live<'a>, bot: Option<Live<'a>>) -> Done<Live<'a>> {
        let near = &self.0;
        let with_card = |card: Live<'a>, bot: Option<Live<'a>>| {
            near.other("plugins.platforms.telegram.dm_topic_callbacks:TrackedCallbackQuery")
                .part_of("", (press.clone(), card, near, bot))
        };
        if let Some(message) = press.child("message").await? {
            let (chat, id) = place(&message).await?;
            let is_card = |key: &Key| chat.as_ref() == Some(&key.items.0) && key.items.2 == id;
            let is_known = chat.is_some() && self.keys().await?.iter().any(is_card);
            return if is_known {
                with_card(message, None).await
            } else {
                Ok(press)
            };
        }
        let [inline, person, data] =
            read(&press, ["inline_message_id", "from_user.id", "data"]).await?;
        let (Some(bot), Some(chat), Value::Null) = (bot, private(&person), inline) else {
            return Ok(press);
        };
        let data = if is_true(&data) {
            str_of(&data)
        } else {
            String::new()
        };
        let mut keys = self.keys().await?;
        keys.retain(|key| key.items.0 == chat && key.items.1 == data);
        let [key] = keys.as_slice() else {
            return Ok(press);
        };
        let card = near.part_of("_messages.__getitem__", [key]).await?;
        with_card(card, Some(bot)).await
    }
}

/// The values of all buttons of a keyboard.
async fn values(keyboard: &Live<'_>) -> Done<Vec<Value>> {
    let [rows] = read(keyboard, ["inline_keyboard"]).await?;
    if !is_true(&rows) {
        return Ok(Vec::new());
    }
    let rows = nested("builtins:getattr", &json!([keyboard, "inline_keyboard"]));
    let buttons = nested("itertools:chain.from_iterable", &json!([rows]));
    let same = |value: Value| nested("itertools:repeat", &json!([value]));
    let get = Object::name("builtins:getattr");
    let args = json!([
        get,
        buttons,
        same("callback_data".into()),
        same(Value::Null)
    ]);
    keyboard
        .function("builtins:list", [nested("builtins:map", &args)])
        .await
}

/// Edits the card of a press. A press without its message has no way to do this, so the bot does it by number.
async fn edit<'a>(
    call: &'a Call,
    method: &str,
    mut named: Map<String, Value>,
) -> Done<Option<Live<'a>>> {
    let press = Live::argument(call, "self");
    let has_buttons = named
        .get(KEYBOARD)
        .is_some_and(|buttons| !buttons.is_null());
    let bot = press.child("_bot").await?;
    let edited = if let Some(bot) = &bot {
        let [chat, message] = read(&press, ["message.chat_id", "message.message_id"]).await?;
        named.extend([
            ("chat_id".to_owned(), chat),
            ("message_id".to_owned(), message),
        ]);
        bot.make_named(method, (), named.into()).await?
    } else {
        press
            .make_named(&format!("_query.{method}"), (), named.into())
            .await?
    };
    if bot.is_some()
        && let Some(edited) = &edited
        && !read(edited, ["message_id"]).await?[0].is_null()
    {
        press.set("message", edited).await?;
    }
    let (cards, message) = (
        Cards(press.part("_index").await?),
        press.part("message").await?,
    );
    if has_buttons {
        let keyboard = if call.get::<Value>(KEYBOARD).is_some() {
            Live::argument(call, KEYBOARD)
        } else {
            let others = Live::argument(call, "kwargs");
            others.part_of("__getitem__", [KEYBOARD]).await?
        };
        cards.remember(&keyboard, &message).await?;
    } else {
        let [chat, id] = read(&message, ["chat_id", "message_id"]).await?;
        cards.forget(&str_of(&chat), &id).await?;
    }
    Ok(edited)
}

/// Edits a message for a bot object that another one replaced.
async fn edit_by_the_new_bot(call: &Call, named: Dict) -> Done<Value> {
    let adapter = Live::argument(call, "self");
    let Some(new) = adapter.make("_replacement_telegram_adapter", ()).await? else {
        return Ok(json!(failed("Not connected")));
    };
    let args = ["chat_id", "message_id", "content"].map(Object::argument);
    Ok(json!(
        new.make_named("edit_message", args, named.0.into()).await?
    ))
}

/// These functions also do the work of the helpers that only they call:
/// - `plugins.platforms.telegram.dm_topic_callbacks:DmPromptIndex._indexed` of Hermes
/// - `plugins.platforms.telegram.dm_topic_callbacks:TrackedCallbackQuery._reindex` of Hermes
/// - `plugins.platforms.telegram.dm_topic_callbacks:_private_chat_key` of Hermes
pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.dm_topic_callbacks:DmPromptIndex.remember",
        |call| async {
            let [keyboard, message] = ["keyboard", "msg"].map(|name| Live::argument(call, name));
            Cards(Live::argument(call, "self"))
                .remember(&keyboard, &message)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.dm_topic_callbacks:DmPromptIndex.forget",
        |call, chat_id: Value| async {
            let [message] = read(&Live::argument(call, "msg"), ["message_id"]).await?;
            let cards = Cards(Live::argument(call, "self"));
            cards.forget(&str_of(&chat_id), &message).await.map(drop)
        }
    ),
    flow!(
        "plugins.platforms.telegram.dm_topic_callbacks:DmPromptIndex.track",
        |call| async {
            let cards = Cards(Live::argument(call, "self"));
            cards
                .track(Live::argument(call, "query"), Live::optional(call, "bot"))
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.dm_topic_callbacks:TrackedCallbackQuery.edit_message_text",
        |call, text: Value, kwargs: Dict| {
            let mut named = kwargs.0;
            named.insert("text".to_owned(), text);
            edit(call, "edit_message_text", named)
        }
    ),
    flow!(
        "plugins.platforms.telegram.dm_topic_callbacks:TrackedCallbackQuery.edit_message_reply_markup",
        |call, reply_markup: Value, kwargs: Dict| {
            let mut named = kwargs.0;
            named.insert(KEYBOARD.to_owned(), reply_markup);
            edit(call, "edit_message_reply_markup", named)
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_replacement:TelegramReplacementMixin._edit_via_replacement",
        |call, kwargs: Dict| edit_by_the_new_bot(call, kwargs)
    ),
];
