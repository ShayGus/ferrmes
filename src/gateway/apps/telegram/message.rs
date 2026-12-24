//! A message that Telegram gave, as the functions here read it.
//!
//! Python sends the fields of the message with the call, because one more question for each field costs time.

use serde_json::Value;

use super::{
    Done,
    words::{self, Entity},
};
use crate::gateway::{
    python::strip,
    rules::{
        Call,
        live::Live,
        macros::for_python,
        values::{Object, is_true, is_word, to_text},
    },
};

/// The first topic of a forum. Telegram gives its messages without a number.
pub(super) const GENERAL: &str = "1";

/// The needs of a rule that reads fields of a message. `$on` leads to the message, such as `".message."`, and the
/// names after it are the groups of fields.
macro_rules! fields {
    ($on:literal, chat) => {
        fields!($on, "chat", "chat.id", "chat.type", "chat.is_forum", "message_thread_id", "is_topic_message")
    };
    ($on:literal, sender) => {
        fields!($on, "from_user", "from_user.id", "from_user.is_bot", "from_user.username")
    };
    ($on:literal, words) => {
        fields!(
            $on,
            "text",
            "caption",
            "rich_message",
            "api_kwargs",
            "entities[type,offset,length,url,user.id]",
            "caption_entities[type,offset,length,url,user.id]"
        )
    };
    ($on:literal, reply) => {
        fields!(
            $on,
            "reply_to_message",
            "reply_to_message.message_id",
            "reply_to_message.from_user",
            "reply_to_message.from_user.id",
            "reply_to_message.from_user.username",
            "reply_to_message.forum_topic_created",
            "reply_to_message.sender_chat"
        )
    };
    ($on:literal, $($name:literal),+) => {
        &[$(concat!($on, $name)),+]
    };
}
pub(super) use fields;

pub(super) const fn count(lists: &[&[&str]]) -> usize {
    let (mut all, mut next) = (0, 0);
    while next < lists.len() {
        all += lists[next].len();
        next += 1;
    }
    all
}

pub(super) const fn joined<const ALL: usize>(lists: &[&[&'static str]]) -> [&'static str; ALL] {
    let mut all = [""; ALL];
    let (mut done, mut list) = (0, 0);
    while list < lists.len() {
        let mut item = 0;
        while item < lists[list].len() {
            all[done] = lists[list][item];
            (done, item) = (done + 1, item + 1);
        }
        list += 1;
    }
    all
}

/// One list with the needs of a rule, from the lists of the things that it reads.
macro_rules! needs {
    ($($list:expr),+ $(,)?) => {{
        use $crate::gateway::apps::telegram::message::{count, joined};
        const LISTS: &[&[&str]] = &[$($list),+];
        const ALL: &[&str] = &joined::<{ count(LISTS) }>(LISTS);
        ALL
    }};
}
pub(super) use needs;

/// A message in a parameter of the function, or in a field of one.
#[derive(Clone, Copy)]
pub(super) struct Message<'a> {
    call: &'a Call,
    on: &'static str,
    /// A part of the message that has the form of a message too, such as `"reply_to_message."`.
    part: &'static str,
}

impl<'a> Message<'a> {
    /// `on` is the same as in the needs of the rule.
    pub(super) const fn new(call: &'a Call, on: &'static str) -> Self {
        Self { call, on, part: "" }
    }

    pub(super) const fn under(self, part: &'static str) -> Self {
        Self { part, ..self }
    }

    fn path(&self, name: &str) -> String {
        format!("{}{}{name}", self.on, self.part)
    }

    /// The message itself, for Python.
    pub(super) fn it(&self) -> Object {
        Object::argument(self.path("").trim_matches('.'))
    }

    /// The field itself, for Python.
    pub(super) fn field(&self, name: &str) -> Object {
        Object::argument(self.path(name).trim_start_matches('.'))
    }

    /// The field as an object, to call its methods.
    pub(super) fn live(&self, name: &str) -> Live<'a> {
        Live::argument(self.call, self.path(name).trim_start_matches('.'))
    }

    /// `getattr(message, name, None)`.
    pub(super) fn get(&self, name: &str) -> Done<Value> {
        Ok(self.maybe(name)?.unwrap_or_default())
    }

    fn maybe(&self, name: &str) -> Done<Option<Value>> {
        self.call.maybe(&self.path(name)).map_err(|_| for_python())
    }

    /// Whether Python takes the field for true.
    pub(super) fn has(&self, name: &str) -> Done<bool> {
        Ok(is_true(&self.get(name)?))
    }

    /// `str(getattr(message, name, ""))`.
    pub(super) fn written(&self, name: &str) -> Done<String> {
        let value = self.maybe(name)?;
        value.map_or_else(
            || Ok(String::new()),
            |value| to_text(&value).ok_or_else(for_python),
        )
    }

    /// `getattr(message, name, None) or ""`.
    pub(super) fn text(&self, name: &str) -> Done<String> {
        match self.get(name)? {
            Value::String(text) => Ok(text),
            other if !is_true(&other) => Ok(String::new()),
            _ => Err(for_python()),
        }
    }

    pub(super) fn chat_id(&self) -> Done<String> {
        self.written("chat.id")
    }

    /// The kind of the chat: `private`, `group`, `supergroup` or `channel`. Without a chat it is empty.
    pub(super) fn chat_kind(&self) -> Done<String> {
        if self.has("chat")? {
            kind(self.maybe("chat.type")?.as_ref())
        } else {
            Ok(String::new())
        }
    }

    /// `str(chat.type or "dm")` for the rules of access, which do not cut the word at a point.
    pub(super) fn kind_of_chat(&self) -> Done<String> {
        let kind = self.maybe("chat.type")?.unwrap_or_else(|| "dm".into());
        if !is_true(&kind) {
            return Ok("dm".to_owned());
        }
        let kind = to_text(kind.get("v").unwrap_or(&kind)).ok_or_else(for_python)?;
        Ok(strip(&kind).to_lowercase())
    }

    /// Whether many people read the chat. A channel has the same rules as a group.
    pub(super) fn is_in_group(&self) -> Done<bool> {
        Ok(["group", "supergroup", "channel"].contains(&&*self.chat_kind()?))
    }

    /// The topic of the message. A normal answer in a group has a number there too, but it leads to no topic.
    pub(super) fn topic(&self) -> Done<Option<String>> {
        let kind = self.chat_kind()?;
        let thread = self.get("message_thread_id")?;
        let is_group = ["group", "supergroup"].contains(&&*kind);
        let is_forum = is_group && self.get("chat.is_forum")? == true;
        if thread.is_null() {
            return Ok(is_forum.then(|| GENERAL.to_owned()));
        }
        let is_topic = (is_group || kind == "private") && self.has("is_topic_message")?;
        if is_forum || is_topic {
            to_text(&thread).map(Some).ok_or_else(for_python)
        } else {
            Ok(None)
        }
    }

    /// The text and what Telegram found in it, then the same for the text of a picture. A message with only a rich
    /// text has a third part.
    pub(super) fn sources(&self) -> Done<Vec<Source>> {
        let (text, caption) = (self.text("text")?, self.text("caption")?);
        let is_empty = text.is_empty() && caption.is_empty();
        let mut sources = vec![
            (text, self.entities("entities")?),
            (caption, self.entities("caption_entities")?),
        ];
        if is_empty {
            let rich = words::rich(&self.rich()?, words::View::ToFindNames);
            let found = words::names_and_commands(&rich);
            sources.push((rich, found));
        }
        Ok(sources)
    }

    /// The text that a person wrote, for the words that wake the bot.
    pub(super) fn written_text(&self) -> Done<String> {
        for name in ["text", "caption"] {
            let text = self.text(name)?;
            if !text.is_empty() {
                return Ok(text);
            }
        }
        Ok(words::rich(&self.rich()?, words::View::WithoutAddresses))
    }

    /// The text for the agent, with the addresses of the hidden links.
    pub(super) fn whole_text(&self) -> Done<String> {
        for (name, entities) in [("text", "entities"), ("caption", "caption_entities")] {
            let text = self.text(name)?;
            if !text.is_empty() {
                return Ok(words::with_links(&text, &self.entities(entities)?));
            }
        }
        self.rich_text()
    }

    /// The text of a rich message for the agent.
    pub(super) fn rich_text(&self) -> Done<String> {
        Ok(words::rich(&self.rich()?, words::View::Whole))
    }

    /// The parts of a rich message. An older library has them only in `api_kwargs`.
    pub(super) fn rich(&self) -> Done<Value> {
        let rich = match self.get("rich_message")? {
            Value::Null => match self.get("api_kwargs")? {
                Value::Object(mut others) if !others.contains_key("$ref") => {
                    others.remove("rich_message").unwrap_or_default()
                }
                Value::Null => Value::Null,
                _ => return Err(for_python()),
            },
            rich => rich,
        };
        if words::is_plain(&rich) {
            Ok(rich)
        } else {
            Err(for_python())
        }
    }

    pub(super) fn entities(&self, name: &str) -> Done<Vec<Entity>> {
        let found = self.get(&format!("{name}[type,offset,length,url,user.id]"))?;
        let found = found.as_array().map_or_default(Vec::as_slice);
        found.iter().map(Entity::read).collect()
    }
}

/// A text of the message, and what Telegram found in it.
pub(super) type Source = (String, Vec<Entity>);

/// The last word of a value of the library, such as `ChatType.PRIVATE`, with small letters.
pub(super) fn kind(value: Option<&Value>) -> Done<String> {
    let Some(value) = value else {
        return Ok(String::new());
    };
    let word = value
        .get("v")
        .filter(|word| is_word(value, word.as_str().unwrap_or_default()));
    let text = to_text(word.unwrap_or(value)).ok_or_else(for_python)?;
    Ok(text.rsplit('.').next().unwrap_or_default().to_lowercase())
}

/// The name of a bot or of a person without the sign before it, with small letters.
pub(super) fn handle(name: &str) -> String {
    name.trim_start_matches('@').to_lowercase()
}

/// The same for a part of a text.
pub(super) fn handle_in(text: &str) -> String {
    handle(strip(text))
}
