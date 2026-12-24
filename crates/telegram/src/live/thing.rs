//! A thing that Telegram sent, such as a message, and its methods.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::{Map, Value};

use super::{bot::BotObject, no_method, value};
use crate::things::{MESSAGES, Part, Thing};

pub(super) struct ThingObject {
    class: String,
    thing: Thing,
    bot: BotObject,
    /// The parts that somebody asked for. Hermes compares them by their identity, so each one is made only once.
    parts: Mutex<HashMap<String, Val>>,
}

impl ThingObject {
    pub(super) fn val(thing: Thing, bot: &BotObject) -> Val {
        Val::object(Self {
            class: format!("telegram:{}", thing.class()),
            thing,
            bot: bot.clone(),
            parts: Mutex::default(),
        })
    }

    pub(super) const fn data(&self) -> &Map<String, Value> {
        self.thing.data()
    }

    fn part(&self, name: &str) -> Option<Val> {
        let parts = || self.parts.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(part) = parts().get(name) {
            return Some(part.clone());
        }
        let part = match name {
            "effective_message" if self.thing.is("Update") => self.message(),
            _ => value(self.thing.part(name)?, &self.bot),
        };
        Some(parts().entry(name.to_owned()).or_insert(part).clone())
    }

    /// The message of an update. It is the same object as in its own field.
    fn message(&self) -> Val {
        let own = MESSAGES.into_iter().filter_map(|name| self.part(name));
        let mut own = own.filter(|message| !message.is_none());
        let of_button = || {
            let press = self.part("callback_query")?;
            press.as_object::<Self>()?.part("message")
        };
        own.next().or_else(of_button).unwrap_or_default()
    }

    /// What `to_dict` of the library gives. It also writes the signs of a message that are not set.
    fn dict(&self) -> Value {
        fn with_signs(class: &Thing) -> Value {
            let mut data = class.data().clone();
            for (name, value) in &mut data {
                if let Some(Part::Thing(part)) = class.part(field_of(name)) {
                    *value = with_signs(&part);
                }
            }
            if class.is("Message") {
                for sign in SIGNS {
                    data.entry(sign).or_insert(Value::Bool(false));
                }
            }
            data.into()
        }
        with_signs(&self.thing)
    }

    fn number(&self, name: &str) -> Option<Val> {
        self.part(name).filter(|value| !value.is_none())
    }

    /// `message.chat.type`.
    fn is_private(&self) -> bool {
        let chat = self.part("chat").and_then(|chat| chat.as_object::<Self>());
        chat.is_some_and(|chat| {
            chat.data()
                .get("type")
                .is_some_and(|kind| kind == "private")
        })
    }

    /// Answers a message in its chat and its topic. The answer shows the message only in a group.
    fn reply(&self, args: Args) -> Args {
        let mut args = shift(args, "text", self.part("chat_id"));
        let is_there = |args: &Args, name: &str| args.named.iter().any(|(own, _)| own == name);
        if let Some(business) = self.number("business_connection_id") {
            args = args.with("business_connection_id", business);
        }
        if !is_there(&args, "message_thread_id")
            && self.part("is_topic_message").is_some_and(|it| it.is_true())
            && let Some(topic) = self.number("message_thread_id")
        {
            args = args.with("message_thread_id", topic);
        }
        if !is_there(&args, "direct_messages_topic_id")
            && let Some(topic) = self.number("direct_messages_topic")
            && let Some(topic) = topic
                .as_object::<Self>()
                .and_then(|topic| topic.number("topic_id"))
        {
            args = args.with("direct_messages_topic_id", topic);
        }
        let quote = args.named.iter().position(|(own, _)| own == "do_quote");
        let quote = quote.map(|place| args.named.remove(place).1);
        let is_answer =
            is_there(&args, "reply_parameters") || is_there(&args, "reply_to_message_id");
        let is_quoted = quote.map_or(!self.is_private(), |quote| quote.is_true());
        if is_quoted
            && !is_answer
            && let Some(id) = self.number("message_id")
        {
            args = args.with("reply_to_message_id", id);
        }
        args
    }
}

/// A sign that the library writes also when it is not set.
const SIGNS: [&str; 4] = [
    "channel_chat_created",
    "delete_chat_photo",
    "group_chat_created",
    "supergroup_chat_created",
];

/// The name of a field in the library.
fn field_of(key: &str) -> &str {
    if key == "from" { "from_user" } else { key }
}

/// Puts the number of the chat before the arguments of a call. The first one can come without its name.
fn shift(mut args: Args, first: &str, chat: Option<Val>) -> Args {
    if !args.items.is_empty() {
        let first_value = args.items.remove(0);
        args.named.insert(0, (first.to_owned(), first_value));
    }
    if let Some(chat) = chat {
        args.named.insert(0, ("chat_id".to_owned(), chat));
    }
    args
}

impl Object for ThingObject {
    fn class(&self) -> &str {
        &self.class
    }

    fn get(&self, name: &str) -> Option<Val> {
        self.part(name)
    }

    fn has(&self, name: &str) -> bool {
        let is = |class| self.thing.is(class);
        match name {
            "to_dict" | "to_json" | "get_bot" => true,
            "reply_text" => is("Message"),
            "answer" => is("CallbackQuery") || is("InlineQuery"),
            "edit_message_text" | "edit_message_reply_markup" => is("CallbackQuery"),
            "get_file" => self.thing.part("file_id").is_some() && !is("File"),
            "download_as_bytearray" => is("File"),
            _ => false,
        }
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if !self.has(name) {
                return Err(no_method(&self.class, name));
            }
            let id = |name: &str| self.part(name).unwrap_or_default();
            let (method, args) = match name {
                "to_dict" => return Ok(Val::from_json(self.dict())),
                "to_json" => return Ok(self.dict().to_string().into()),
                "get_bot" => return Ok(Val::object(self.bot.clone())),
                "reply_text" => ("send_message", self.reply(args)),
                "answer" if self.thing.is("InlineQuery") => {
                    let args = shift(args, "results", None);
                    (
                        "answer_inline_query",
                        args.with("inline_query_id", id("id")),
                    )
                }
                "answer" => {
                    let args = shift(args, "text", None);
                    (
                        "answer_callback_query",
                        args.with("callback_query_id", id("id")),
                    )
                }
                "get_file" => ("get_file", args.with("file_id", id("file_id"))),
                "download_as_bytearray" => return Ok(self.load(args, world)),
                _ => return self.edit(name, args, world),
            };
            Ok(self.bot.start(method, args, world))
        })
    }

    fn key(&self) -> Option<Val> {
        let id = |name| self.number(name);
        let of = |name: &str, id: Val| Some(Val::tuple([name.into(), id]));
        match () {
            () if self.thing.is("Message") => Some(Val::tuple([
                "Message".into(),
                id("message_id")?,
                id("chat_id")?,
            ])),
            () if self.thing.is("ChatBase") => of("Chat", id("id")?),
            () if self.thing.is("User") => of("User", id("id")?),
            () if self.thing.is("Update") => of("Update", id("update_id")?),
            () => None,
        }
    }
}

impl ThingObject {
    /// Changes the message with the button that somebody pressed.
    fn edit(&self, name: &str, args: Args, world: &World) -> Result {
        let first = if name == "edit_message_text" {
            "text"
        } else {
            "reply_markup"
        };
        if let Some(inline) = self.number("inline_message_id") {
            let args = shift(args, first, None).with("inline_message_id", inline);
            return Ok(self.bot.start(name, args, world));
        }
        let message = self
            .part("message")
            .and_then(|message| message.as_object::<Self>());
        let message = message.filter(|message| message.thing.is("Message"));
        let Some(message) = message else {
            let text = "Cannot edit an inaccessible message";
            return Err(Error::new("builtins:TypeError", text));
        };
        let mut args = shift(args, first, message.part("chat_id"));
        if let Some(business) = message.number("business_connection_id") {
            args = args.with("business_connection_id", business);
        }
        let id = message.part("message_id").unwrap_or_default();
        Ok(self.bot.start(name, args.with("message_id", id), world))
    }

    /// Loads a file that Telegram has.
    fn load(&self, args: Args, world: &World) -> Val {
        let (bot, path) = (self.bot.clone(), self.part("file_path"));
        world.later(async move {
            let path = path.filter(Val::is_true);
            let text = "No `file_path` available for this file. Can not download.";
            let path = path.ok_or_else(|| Error::new("builtins:RuntimeError", text))?;
            bot.load(&path.to_text(), &args).await
        })
    }
}
