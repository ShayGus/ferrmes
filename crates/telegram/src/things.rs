//! What Telegram sends: messages, people, chats, presses of buttons. Each one has the class and the fields that the
//! Python library gives it, because the functions of Hermes read them by these names.

use std::{collections::HashMap, sync::LazyLock};

use serde_json::{Map, Value};

use crate::html::with_tags;

/// The classes and their fields, from the library. `test-kit/telegram_types.py` writes this file.
const TYPES: &str = include_str!("types.tsv");

static CLASSES: LazyLock<HashMap<&'static str, Class>> = LazyLock::new(|| {
    let mut classes: HashMap<_, Class> = HashMap::new();
    for line in TYPES.lines() {
        let mut parts = line.split('\t');
        let (name, second) = (
            parts.next().unwrap_or_default(),
            parts.next().unwrap_or_default(),
        );
        let class = classes.entry(name).or_default();
        class.name = name;
        if let Some(field) = second.strip_prefix('?') {
            class.chosen_by = Some((
                field,
                parts.filter_map(|part| part.split_once('=')).collect(),
            ));
        } else {
            class.above = Some(second).filter(|above| !above.is_empty());
            class.fields = parts.map(field).collect();
        }
    }
    classes
});

#[derive(Debug, Default)]
struct Class {
    name: &'static str,
    above: Option<&'static str>,
    /// The name of a field, and what it is.
    fields: HashMap<&'static str, Field>,
    /// The field that names the real class of a thing, and the class for each of its values.
    chosen_by: Option<(&'static str, HashMap<&'static str, &'static str>)>,
}

#[derive(Clone, Copy, Debug)]
struct Field {
    /// The name that Telegram has for it.
    key: &'static str,
    kind: Kind,
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    Plain,
    /// `false` when Telegram does not send it.
    Flag,
    Date,
    Thing(&'static str),
    /// A list. An empty name is a list of plain values.
    List(&'static str),
    Table(&'static str),
}

/// Reads a field of [`TYPES`], such as `from_user=from:User`.
fn field(text: &'static str) -> (&'static str, Field) {
    let (names, what) = text.split_once(':').unwrap_or((text, ""));
    let (name, key) = names.split_once('=').unwrap_or((names, names));
    let kind = kind(what);
    (name, Field { key, kind })
}

fn kind(what: &'static str) -> Kind {
    let inner = |kind: &'static str| {
        kind.strip_prefix('[')
            .and_then(|kind| kind.strip_suffix(']'))
    };
    match what {
        "" | "time" => Kind::Plain,
        "date" => Kind::Date,
        "flag" => Kind::Flag,
        kind => match inner(kind) {
            None => Kind::Thing(kind),
            Some(kind) => inner(kind).map_or(Kind::List(kind), Kind::Table),
        },
    }
}

/// One thing that Telegram sent.
#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    class: &'static str,
    data: Map<String, Value>,
}

/// A field of a thing.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Plain(Value),
    /// Seconds since 1970, in UTC.
    Date(i64),
    Thing(Thing),
    List(Vec<Self>),
}

impl Part {
    const NONE: Self = Self::Plain(Value::Null);

    fn thing(thing: Option<Thing>) -> Self {
        thing.map_or(Self::NONE, Self::Thing)
    }

    fn text(text: Option<String>) -> Self {
        Self::Plain(text.map_or(Value::Null, Value::String))
    }
}

/// The updates with a message, in the order in which the library looks for it. A press of a button has its message in
/// another place, so it stands between them.
pub(crate) const MESSAGES: [&str; 7] = [
    "message",
    "edited_message",
    "channel_post",
    "edited_channel_post",
    "business_message",
    "edited_business_message",
    "guest_message",
];

/// What a message can carry, in the order in which the library looks for it.
const ATTACHMENTS: [&str; 20] = [
    "animation",
    "audio",
    "contact",
    "dice",
    "document",
    "game",
    "invoice",
    "live_photo",
    "location",
    "paid_media",
    "passport_data",
    "photo",
    "poll",
    "sticker",
    "story",
    "successful_payment",
    "video",
    "video_note",
    "voice",
    "venue",
];

impl Thing {
    /// Makes a thing of a class. `None` when the data is no thing at all.
    pub fn new(class: &str, data: Value) -> Option<Self> {
        let Value::Object(data) = data else {
            return None;
        };
        let class = CLASSES.get(class)?;
        // The bot cannot read an old message any more. Telegram then sends one without a date.
        if class.name == "MaybeInaccessibleMessage" {
            let is_old = data.get("date").is_none_or(|date| *date == 0);
            let class = if is_old {
                "InaccessibleMessage"
            } else {
                "Message"
            };
            return Some(Self { class, data });
        }
        let real = class.chosen_by.as_ref().and_then(|(field, classes)| {
            let value = data.get(*field)?.as_str()?;
            classes.get(value).copied()
        });
        Some(Self {
            class: real.unwrap_or(class.name),
            data,
        })
    }

    pub const fn class(&self) -> &'static str {
        self.class
    }

    /// Whether it is a thing of this class, or of one below it.
    pub fn is(&self, class: &str) -> bool {
        self.class == class || self.classes().any(|own| own.above == Some(class))
    }

    /// Its class, the class above it, and so on.
    fn classes(&self) -> impl Iterator<Item = &'static Class> {
        std::iter::successors(CLASSES.get(self.class), |class| CLASSES.get(class.above?))
    }

    /// What Telegram sent.
    pub const fn data(&self) -> &Map<String, Value> {
        &self.data
    }

    /// A field of the thing. `None` when its class has no such field.
    pub fn part(&self, name: &str) -> Option<Part> {
        let mut fields = self.classes().map(|class| class.fields.get(name));
        let Some(Field { key, kind }) = fields.find_map(|field| field) else {
            return self.made(name);
        };
        let value = self.data.get(*key).cloned().unwrap_or_default();
        Some(read(*kind, value))
    }

    fn child(&self, name: &str) -> Option<Self> {
        match self.part(name) {
            Some(Part::Thing(thing)) => Some(thing),
            _ => None,
        }
    }

    fn text(&self, name: &str) -> Option<&str> {
        self.data
            .get(name)?
            .as_str()
            .filter(|text| !text.is_empty())
    }

    /// The first of these fields that has a thing.
    fn first(&self, names: impl IntoIterator<Item = &'static str>) -> Option<Self> {
        names.into_iter().find_map(|name| self.child(name))
    }

    /// The fields that the library makes from the others.
    fn made(&self, name: &str) -> Option<Part> {
        let is_person = self.is("User") || self.is("ChatBase");
        Some(match name {
            // Telegram has sent a field that the library does not know.
            "api_kwargs" => {
                let is_known = |key: &str| {
                    let mut fields = self.classes().flat_map(|class| class.fields.values());
                    fields.any(|field| field.key == key)
                };
                let new = self.data.iter().filter(|(key, _)| !is_known(key));
                let new = new.map(|(key, value)| (key.clone(), value.clone()));
                Part::Plain(Value::Object(new.collect()))
            }
            "effective_message" if self.is("Update") => Part::thing(self.message()),
            "effective_chat" if self.is("Update") => Part::thing(self.chat()),
            "effective_user" if self.is("Update") => Part::thing(self.user()),
            "effective_sender" if self.is("Update") => Part::thing(self.sender()),
            "id" if self.is("Message") => return self.part("message_id"),
            "chat_id" if self.is("Message") => return self.child("chat")?.part("id"),
            "link" if self.is("Message") => Part::text(self.address()),
            "text_html" if self.is("Message") => {
                let marks = self.data.get("entities").and_then(Value::as_array);
                let marks = marks.map_or(&[][..], Vec::as_slice);
                Part::text(self.text("text").map(|text| with_tags(text, marks)))
            }
            "effective_attachment" if self.is("Message") => {
                let mut parts = ATTACHMENTS.iter().filter_map(|name| self.part(name));
                let is_there = |part: &Part| match part {
                    Part::Plain(value) => !value.is_null(),
                    Part::List(list) => !list.is_empty(),
                    _ => true,
                };
                parts.find(is_there).unwrap_or(Part::NONE)
            }
            "is_accessible" if self.is("MaybeInaccessibleMessage") => {
                Part::Plain((self.data.get("date").is_some_and(|date| *date != 0)).into())
            }
            "date" if self.class == "InaccessibleMessage" => Part::Date(0),
            "full_name" if is_person => Part::text(self.full_name()),
            "link" if is_person => {
                let name = self.text("username");
                Part::text(name.map(|name| format!("https://t.me/{name}")))
            }
            "name" if self.is("User") => {
                let name = self.text("username").map(|name| format!("@{name}"));
                Part::text(name.or_else(|| self.full_name()))
            }
            "effective_name" if is_person && !self.is("User") => {
                let title = self.data.get("title").and_then(Value::as_str);
                Part::text(title.map(str::to_owned).or_else(|| self.full_name()))
            }
            _ => return None,
        })
    }

    fn full_name(&self) -> Option<String> {
        let first = self.text("first_name")?;
        let last = self.text("last_name");
        Some(last.map_or_else(|| first.to_owned(), |last| format!("{first} {last}")))
    }

    /// The address of a message in a public group, a large group or a channel.
    fn address(&self) -> Option<String> {
        let chat = self.child("chat")?;
        if matches!(chat.text("type"), Some("private" | "group")) {
            return None;
        }
        let place = chat.text("username").map_or_else(
            || {
                let id = chat.data.get("id").map(Value::to_string);
                let id = id.unwrap_or_default();
                format!("c/{}", id.get(4..).unwrap_or_default())
            },
            str::to_owned,
        );
        let number = |name| self.data.get(name).filter(|value| !value.is_null());
        let shown = |name| number(name).map_or_else(|| "None".to_owned(), Value::to_string);
        let message = shown("message_id");
        let topic = number("message_thread_id").filter(|topic| **topic != 0);
        let is_in_topic =
            topic.is_some() && self.data.get("is_topic_message") == Some(&true.into());
        let more = if is_in_topic || self.child("reply_to_message").is_some() {
            format!("?thread={}", shown("message_thread_id"))
        } else {
            String::new()
        };
        Some(format!("https://t.me/{place}/{message}{more}"))
    }

    fn message(&self) -> Option<Self> {
        if let Some(message) = self.first(["message", "edited_message"]) {
            return Some(message);
        }
        if let Some(press) = self.child("callback_query") {
            return press.child("message");
        }
        self.first(MESSAGES)
    }

    fn chat(&self) -> Option<Self> {
        let before = MESSAGES
            .into_iter()
            .take(6)
            .chain(["deleted_business_messages"]);
        if let Some(message) = self.first(before.chain(["guest_message"])) {
            return message.child("chat");
        }
        let message = self
            .child("callback_query")
            .and_then(|press| press.child("message"));
        let other = message.or_else(|| {
            self.first([
                "my_chat_member",
                "chat_member",
                "chat_join_request",
                "chat_boost",
                "removed_chat_boost",
                "message_reaction",
                "message_reaction_count",
            ])
        });
        other?.child("chat")
    }

    fn user(&self) -> Option<Self> {
        let thing = self.first([
            "message",
            "edited_message",
            "business_message",
            "edited_business_message",
            "guest_message",
            "channel_post",
            "edited_channel_post",
            "inline_query",
            "chosen_inline_result",
            "callback_query",
            "shipping_query",
            "pre_checkout_query",
            "poll_answer",
            "my_chat_member",
            "chat_member",
            "chat_join_request",
            "message_reaction",
            "business_connection",
            "purchased_paid_media",
            "managed_bot",
        ])?;
        thing.first(["from_user", "user"])
    }

    fn sender(&self) -> Option<Self> {
        let sender = match self.first(MESSAGES) {
            Some(message) => message.child("sender_chat"),
            None => match self.child("poll_answer") {
                Some(answer) => answer.child("voter_chat"),
                None => self
                    .child("message_reaction")
                    .and_then(|reaction| reaction.child("actor_chat")),
            },
        };
        sender.or_else(|| self.user())
    }
}

/// Reads the answer to a method. `class` is a class of the library, or a list as in [`TYPES`].
pub(crate) fn answer(class: &'static str, value: Value) -> Part {
    // A change of a message that is not in a chat has no message as its answer.
    if value.is_boolean() {
        return Part::Plain(value);
    }
    read(kind(class), value)
}

fn read(kind: Kind, value: Value) -> Part {
    match kind {
        Kind::Plain => Part::Plain(value),
        Kind::Flag => Part::Plain((value == true).into()),
        Kind::Date => value.as_i64().map_or(Part::Plain(value), Part::Date),
        Kind::Thing(class) => Part::thing(Thing::new(class, value)),
        Kind::List(class) => list(value, |value| {
            if class.is_empty() {
                Part::Plain(value)
            } else {
                Part::thing(Thing::new(class, value))
            }
        }),
        Kind::Table(class) => list(value, |row| read(Kind::List(class), row)),
    }
}

/// A list that Telegram did not send is an empty one.
fn list(value: Value, item: impl Fn(Value) -> Part) -> Part {
    let Value::Array(items) = value else {
        return Part::List(Vec::new());
    };
    Part::List(items.into_iter().map(item).collect())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn update(name: &str, value: &Value) -> Thing {
        Thing::new("Update", json!({"update_id": 1, name: value})).unwrap()
    }

    fn plain(value: impl Into<Value>) -> Part {
        Part::Plain(value.into())
    }

    fn message() -> Value {
        json!({
            "message_id": 7, "date": 1_700_000_000, "message_thread_id": 3, "is_topic_message": true,
            "chat": {"id": -1_001_234, "type": "supergroup", "title": "Room", "is_forum": true},
            "from": {"id": 5, "is_bot": false, "first_name": "Ada", "last_name": "L"},
            "text": "hi", "entities": [{"type": "bold", "offset": 0, "length": 2}],
            "rich_message": {"new": 1},
        })
    }

    #[test]
    fn a_message_has_the_fields_of_the_library() {
        let update = update("message", &message());
        let message = update.child("effective_message").unwrap();
        assert_eq!(message.class(), "Message");
        assert!(message.is("MaybeInaccessibleMessage"));
        assert_eq!(message.part("text").unwrap(), plain("hi"));
        assert_eq!(message.part("caption").unwrap(), plain(Value::Null));
        assert_eq!(message.part("date"), Some(Part::Date(1_700_000_000)));
        assert_eq!(message.part("chat_id").unwrap(), plain(-1_001_234));
        assert_eq!(message.part("photo"), Some(Part::List(Vec::new())));
        assert_eq!(message.part("effective_attachment"), Some(Part::NONE));
        assert_eq!(
            message.part("link").unwrap(),
            plain("https://t.me/c/1234/7?thread=3")
        );
        assert_eq!(message.part("no_such_field"), None);
        assert_eq!(
            message.part("api_kwargs").unwrap(),
            plain(json!({"rich_message": {"new": 1}}))
        );
        let user = update.child("effective_user").unwrap();
        assert_eq!(user.part("full_name").unwrap(), plain("Ada L"));
        assert_eq!(user.part("name").unwrap(), plain("Ada L"));
        assert_eq!(user.part("username").unwrap(), plain(Value::Null));
        assert_eq!(update.child("effective_chat"), message.child("chat"));
        let Some(Part::List(entities)) = message.part("entities") else {
            panic!("a list")
        };
        assert!(
            matches!(&entities[..], [Part::Thing(entity)] if entity.class() == "MessageEntity")
        );
    }

    #[test]
    fn a_press_has_the_message_with_the_button() {
        let press = |message: Value| {
            let user = json!({"id": 5, "first_name": "Ada", "username": "ada"});
            let press = json!({"id": "9", "from": user, "message": message, "data": "x"});
            update("callback_query", &press)
        };
        let update = press(message());
        assert_eq!(
            update
                .child("effective_message")
                .unwrap()
                .part("text")
                .unwrap(),
            plain("hi")
        );
        assert_eq!(
            update
                .child("effective_user")
                .unwrap()
                .part("name")
                .unwrap(),
            plain("@ada")
        );
        // The bot cannot read an old message. It has no date.
        let old = json!({"message_id": 7, "date": 0, "chat": {"id": 5, "type": "private"}});
        let message = press(old.clone()).child("effective_message").unwrap();
        assert_eq!(message.part("is_accessible").unwrap(), plain(false));
        assert_eq!(message.part("date"), Some(Part::Date(0)));
        let pinned = json!({"pinned_message": old});
        let pinned = Thing::new("Message", pinned)
            .unwrap()
            .child("pinned_message")
            .unwrap();
        assert_eq!(pinned.class(), "InaccessibleMessage");
        assert_eq!(pinned.part("text"), None);
    }

    #[test]
    fn a_thing_says_its_class() {
        let origin = |data| Thing::new("MessageOrigin", data).unwrap();
        let user = origin(json!({"type": "user", "sender_user": {"id": 1, "first_name": "A"}}));
        assert_eq!(user.class(), "MessageOriginUser");
        assert_eq!(user.child("sender_user").unwrap().class(), "User");
        assert_eq!(origin(json!({"type": "new"})).class(), "MessageOrigin");
        let keys = json!({"inline_keyboard": [[{"text": "Yes", "callback_data": "y"}]]});
        let keys = Thing::new("InlineKeyboardMarkup", keys).unwrap();
        let Some(Part::List(rows)) = keys.part("inline_keyboard") else {
            panic!("rows")
        };
        assert!(matches!(&rows[..], [Part::List(row)] if row.len() == 1));
    }

    #[test]
    fn each_class_in_the_file_is_there() {
        for class in CLASSES.values() {
            assert_ne!(class.name, "");
            for field in class.fields.values() {
                if let Kind::Thing(name) | Kind::List(name) | Kind::Table(name) = field.kind {
                    assert!(name.is_empty() || CLASSES.contains_key(name), "{name}");
                }
            }
        }
    }
}
