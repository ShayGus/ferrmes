//! The things that go over the wire, with the fields that Hermes reads and writes: `microsoft_teams.api` and
//! `microsoft_teams.cards`.

use std::sync::{Arc, Mutex, PoisonError};

use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::{Map, Value};

/// A class of the SDK. A field has its name in Python, and on the wire it has the same name in `camelCase`.
pub(super) struct Kind {
    class: &'static str,
    fields: &'static [(&'static str, Shape)],
    /// These must be there in a thing that comes from outside.
    needs: &'static [&'static str],
    /// What a new thing has at the start.
    starts: &'static [(&'static str, Start)],
}

enum Start {
    Text(&'static str),
    Number(i32),
}

#[derive(Clone, Copy)]
enum Shape {
    Text,
    Any,
    Fields,
    One(&'static Kind),
    Many(&'static Kind),
    /// People, files and other things that a text names. Only a mention of a person has its own class here.
    Named,
}

use Shape::{Any, Fields, Many, Named, One, Text};

const ACCOUNT: Kind = Kind {
    class: "microsoft_teams.api.models.account:Account",
    fields: &[
        ("id", Text),
        ("aad_object_id", Text),
        ("type", Text),
        ("properties", Fields),
        ("is_targeted", Any),
        ("name", Text),
        ("email", Text),
        ("user_role", Text),
        ("role", Text),
        ("agentic_user_id", Text),
        ("agentic_app_id", Text),
        ("agentic_app_blueprint_id", Text),
        ("callback_uri", Text),
        ("tenant_id", Text),
    ],
    needs: &["id"],
    starts: &[],
};

const CHAT: Kind = Kind {
    class: "microsoft_teams.api.models.account:ConversationAccount",
    fields: &[
        ("id", Text),
        ("tenant_id", Text),
        ("conversation_type", Text),
        ("name", Text),
        ("is_group", Any),
    ],
    needs: &["id"],
    starts: &[],
};

const ATTACHMENT: Kind = Kind {
    class: "microsoft_teams.api.models.attachment.attachment:Attachment",
    fields: &[
        ("content_type", Text),
        ("content_url", Text),
        ("content", Any),
        ("name", Text),
        ("thumbnail_url", Text),
    ],
    needs: &[],
    starts: &[],
};

const MENTION: Kind = Kind {
    class: "microsoft_teams.api.models.entity.mention_entity:MentionEntity",
    fields: &[("type", Text), ("mentioned", One(&ACCOUNT)), ("text", Text)],
    needs: &["mentioned"],
    starts: &[("type", Start::Text("mention"))],
};

const OTHER: Kind = Kind {
    class: "microsoft_teams.api.models.entity.unknown_entity:UnknownEntity",
    fields: &[("type", Text)],
    needs: &[],
    starts: &[],
};

/// The fields of each message, sign and event.
macro_rules! activity {
    ($($more:expr),*) => {
        &[
            ("type", Text),
            ("id", Text),
            ("service_url", Text),
            ("timestamp", Any),
            ("locale", Text),
            ("local_timestamp", Any),
            ("channel_id", Text),
            ("from_", One(&ACCOUNT)),
            ("conversation", One(&CHAT)),
            ("recipient", One(&ACCOUNT)),
            ("reply_to_id", Text),
            ("entities", Named),
            ("channel_data", Fields),
            $($more),*
        ]
    };
}

const FROM_OUTSIDE: &[&str] = &["type", "id", "from_", "conversation", "recipient"];
const CHANNEL: (&str, Start) = ("channel_id", Start::Text("msteams"));

pub(super) const MESSAGE_CLASS: &str =
    "microsoft_teams.api.activities.message.message:MessageActivity";
pub(super) const CLICK_CLASS: &str =
    "microsoft_teams.api.activities.invoke.adaptive_card.action:AdaptiveCardInvokeActivity";

const MESSAGE: Kind = Kind {
    class: MESSAGE_CLASS,
    fields: activity![
        ("text", Text),
        ("text_format", Text),
        ("attachment_layout", Text),
        ("attachments", Many(&ATTACHMENT)),
        ("suggested_actions", Fields),
        ("summary", Text),
        ("delivery_mode", Text),
        ("value", Any)
    ],
    needs: FROM_OUTSIDE,
    starts: &[CHANNEL, ("text", Start::Text(""))],
};

const CARD_ACTION: Kind = Kind {
    class: CLICK_CLASS,
    fields: activity![("name", Text), ("value", One(&CARD_VALUE))],
    needs: &["type", "id", "from_", "conversation", "recipient", "value"],
    starts: &[CHANNEL],
};

const CARD_VALUE: Kind = Kind {
    class: "microsoft_teams.api.models.adaptive_card.adaptive_card_invoke_value:AdaptiveCardInvokeValue",
    fields: &[
        ("action", One(&BUTTON)),
        ("authentication", Fields),
        ("state", Text),
        ("trigger", Text),
    ],
    needs: &["action"],
    starts: &[],
};

const BUTTON: Kind = Kind {
    class: "microsoft_teams.api.models.adaptive_card.adaptive_card_invoke_action:AdaptiveCardInvokeAction",
    fields: &[
        ("type", Text),
        ("id", Text),
        ("verb", Text),
        ("data", Fields),
    ],
    needs: &["type", "data"],
    starts: &[],
};

/// Something that Hermes does not listen to, for example that a person came into a chat.
const EVENT: Kind = Kind {
    class: "microsoft_teams.api.models.activity:Activity",
    fields: activity![("name", Text), ("value", Any)],
    needs: FROM_OUTSIDE,
    starts: &[CHANNEL],
};

pub(super) const REFERENCE: Kind = Kind {
    class: "microsoft_teams.api.models.conversation.conversation_reference:ConversationReference",
    fields: &[
        ("activity_id", Text),
        ("user", One(&ACCOUNT)),
        ("locale", Text),
        ("bot", One(&ACCOUNT)),
        ("conversation", One(&CHAT)),
        ("channel_id", Text),
        ("service_url", Text),
    ],
    needs: &["bot", "conversation", "channel_id", "service_url"],
    starts: &[],
};

const NEW_MESSAGE: Kind = Kind {
    class: "microsoft_teams.api.activities.message.message:MessageActivityInput",
    fields: MESSAGE.fields,
    needs: &[],
    starts: &[("type", Start::Text("message"))],
};

const NEW_TYPING: Kind = Kind {
    class: "microsoft_teams.api.activities.typing:TypingActivityInput",
    fields: MESSAGE.fields,
    needs: &[],
    starts: &[("type", Start::Text("typing"))],
};

pub(super) const SENT: Kind = Kind {
    class: "microsoft_teams.api.activities.sent_activity:SentActivity",
    fields: MESSAGE.fields,
    needs: &[],
    starts: &[],
};

const CARD: Kind = Kind {
    class: "microsoft_teams.cards.core:AdaptiveCard",
    fields: &[
        ("type", Text),
        ("version", Text),
        ("body", Any),
        ("actions", Any),
    ],
    needs: &[],
    starts: &[
        ("type", Start::Text("AdaptiveCard")),
        ("version", Start::Text("1.5")),
    ],
};

const TEXT_BLOCK: Kind = Kind {
    class: "microsoft_teams.cards.core:TextBlock",
    fields: &[
        ("type", Text),
        ("text", Text),
        ("wrap", Any),
        ("weight", Text),
        ("is_subtle", Any),
    ],
    needs: &[],
    starts: &[("type", Start::Text("TextBlock"))],
};

const EXECUTE: Kind = Kind {
    class: "microsoft_teams.cards.core:ExecuteAction",
    fields: &[
        ("type", Text),
        ("title", Text),
        ("style", Text),
        ("data", Any),
        ("verb", Text),
    ],
    needs: &[],
    starts: &[("type", Start::Text("Action.Execute"))],
};

/// The answer to a click: another card in place of this one.
const NEW_CARD: Kind = Kind {
    class: "microsoft_teams.api.models.adaptive_card.adaptive_card_action_response:AdaptiveCardActionCardResponse",
    fields: ANSWER_FIELDS,
    needs: &[],
    starts: &[
        ("status_code", Start::Number(200)),
        ("type", Start::Text(CARD_TYPE)),
    ],
};

/// The answer to a click: a short text.
const NEW_TEXT: Kind = Kind {
    class: "microsoft_teams.api.models.adaptive_card.adaptive_card_action_response:AdaptiveCardActionMessageResponse",
    fields: ANSWER_FIELDS,
    needs: &[],
    starts: &[
        ("status_code", Start::Number(200)),
        (
            "type",
            Start::Text("application/vnd.microsoft.activity.message"),
        ),
    ],
};

const ANSWER_FIELDS: &[(&str, Shape)] = &[("status_code", Any), ("type", Text), ("value", Any)];

pub(super) const ANSWER: Kind = Kind {
    class: "microsoft_teams.api.models.invoke_response:InvokeResponse",
    fields: &[("status", Any), ("body", Any)],
    needs: &[],
    starts: &[],
};

const CARD_TYPE: &str = "application/vnd.microsoft.card.adaptive";

/// The name of a field on the wire.
fn on_wire(name: &str) -> String {
    if name == "from_" {
        return "from".to_owned();
    }
    let mut words = name.split('_');
    let first = words.next().unwrap_or_default().to_owned();
    words.fold(first, |text, word| {
        let (start, rest) = word.split_at_checked(1).unwrap_or_default();
        text + &start.to_uppercase() + rest
    })
}

/// One thing. A clone in Python is the same thing, so its fields are behind a lock.
pub(super) struct Model {
    kind: &'static Kind,
    fields: Mutex<Vec<(String, Val)>>,
}

impl Model {
    pub(super) fn new(kind: &'static Kind) -> Self {
        let starts = kind.starts.iter().map(|(name, start)| {
            let start = match start {
                Start::Text(text) => (*text).into(),
                Start::Number(number) => (*number).into(),
            };
            ((*name).to_owned(), start)
        });
        Self {
            kind,
            fields: Mutex::new(starts.collect()),
        }
    }

    pub(super) fn with(self, name: &str, value: impl Into<Val>) -> Self {
        self.put(name, value.into());
        self
    }

    pub(super) fn put(&self, name: &str, value: Val) {
        let mut fields = self.fields.lock().unwrap_or_else(PoisonError::into_inner);
        match fields.iter_mut().find(|(known, _)| known == name) {
            Some((_, old)) => *old = value,
            None => fields.push((name.to_owned(), value)),
        }
    }

    /// A thing with the arguments of Hermes. An argument can have the name in Python or the one on the wire.
    fn made(kind: &'static Kind, args: &Args) -> Self {
        let new = Self::new(kind);
        for (name, value) in &args.named {
            let known = kind.fields.iter().map(|(name, _)| *name);
            let mut known = known.filter(|known| known == name || on_wire(known) == *name);
            new.put(known.next().unwrap_or(name), value.clone());
        }
        new
    }

    /// A thing that came from outside. The error says what is wrong with it.
    pub(super) fn read(
        kind: &'static Kind,
        mut given: Map<String, Value>,
    ) -> std::result::Result<Self, String> {
        let new = Self::new(kind);
        for (name, shape) in kind.fields {
            let given = given
                .shift_remove(&on_wire(name))
                .or_else(|| given.shift_remove(*name));
            match given {
                None | Some(Value::Null) if kind.needs.contains(name) => {
                    return Err(format!("{}: Field required", on_wire(name)));
                }
                None => {}
                Some(Value::Null) => new.put(name, Val::None),
                Some(value) => {
                    let value = shape.read(value);
                    new.put(
                        name,
                        value.map_err(|error| format!("{}: {error}", on_wire(name)))?,
                    );
                }
            }
        }
        for (name, value) in given {
            new.put(&name, Val::from_json(value));
        }
        Ok(new)
    }

    pub(super) fn field(&self, name: &str) -> Option<Val> {
        let fields = self.fields.lock().unwrap_or_else(PoisonError::into_inner);
        let found = fields.iter().find(|(known, _)| known == name);
        let is_known = || self.kind.fields.iter().any(|(known, _)| *known == name);
        found
            .map(|(_, value)| value.clone())
            .or_else(|| is_known().then_some(Val::None))
    }

    /// The thing for the wire, without its empty fields.
    pub(super) fn wire(&self) -> Value {
        let fields = self.fields.lock().unwrap_or_else(PoisonError::into_inner);
        let fields = fields.clone();
        let fields = fields.iter().filter(|(_, value)| !value.is_none());
        let known = |name: &str| self.kind.fields.iter().any(|(known, _)| *known == name);
        let fields = fields.map(|(name, value)| {
            let name = if known(name) {
                on_wire(name)
            } else {
                name.clone()
            };
            (name, wire(value))
        });
        Value::Object(fields.collect())
    }
}

/// A value for the wire.
fn wire(value: &Val) -> Value {
    match value {
        Val::List(list) => {
            let items = list.items().clone();
            items.iter().map(wire).collect()
        }
        Val::Dict(dict) => {
            let fields = dict.items().clone();
            let fields = fields.iter().filter(|(_, value)| !value.is_none());
            let fields =
                fields.filter_map(|(name, value)| Some((name.text()?.to_owned(), wire(value))));
            Value::Object(fields.collect())
        }
        _ => match value.as_object::<Model>() {
            Some(model) => model.wire(),
            None => value.to_json().unwrap_or_default(),
        },
    }
}

impl Shape {
    fn read(self, value: Value) -> std::result::Result<Val, String> {
        match (self, value) {
            (Text, value @ Value::String(_))
            | (Any, value)
            | (Fields, value @ Value::Object(_)) => Ok(Val::from_json(value)),
            (Text, _) => Err("Input should be a valid string".to_owned()),
            (One(kind), Value::Object(fields)) => Model::read(kind, fields).map(Val::object),
            (Fields | One(_), _) => Err("Input should be a valid dictionary".to_owned()),
            (Many(kind), Value::Array(items)) => {
                items.into_iter().map(|item| One(kind).read(item)).collect()
            }
            (Named, Value::Array(items)) => {
                let read = |item: Value| {
                    let is_mention = item["type"] == "mention";
                    One(if is_mention { &MENTION } else { &OTHER }).read(item)
                };
                items.into_iter().map(read).collect()
            }
            (Many(_) | Named, _) => Err("Input should be a valid list".to_owned()),
        }
    }
}

/// What a person, or Teams itself, sent to the bot.
pub(super) fn activity(mut given: Map<String, Value>) -> std::result::Result<Model, String> {
    given.retain(|_, value| !value.is_null());
    let kind = given
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let name = given.get("name").and_then(Value::as_str);
    let kind = match (kind, name) {
        ("message", _) => &MESSAGE,
        ("invoke", Some("adaptiveCard/action")) => &CARD_ACTION,
        ("invoke", None) => return Err("name: Unable to extract tag".to_owned()),
        (
            "typing" | "command" | "commandResult" | "conversationUpdate" | "endOfConversation"
            | "event" | "invoke" | "installationUpdate" | "messageUpdate" | "messageDelete"
            | "messageReaction",
            _,
        ) => &EVENT,
        _ => {
            return Err(format!(
                "Input tag '{kind}' does not match any of the expected tags"
            ));
        }
    };
    Model::read(kind, given)
}

impl Object for Model {
    fn class(&self) -> &str {
        self.kind.class
    }

    fn get(&self, name: &str) -> Option<Val> {
        self.field(name)
    }

    fn set(&self, name: &str, value: Val) -> bool {
        self.put(name, value);
        true
    }

    fn has(&self, name: &str) -> bool {
        name.starts_with("with_")
            || ["add_card", "add_attachments", "add_text", "model_dump"].contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let add = |files: Vec<Val>| {
                let known = self.field("attachments").and_then(|known| match known {
                    Val::List(list) => Some(list.items().clone()),
                    _ => None,
                });
                let all = known.into_iter().flatten().chain(files);
                self.put("attachments", all.collect());
            };
            match name {
                "add_attachments" => add(args.items),
                "add_card" => {
                    let file = Model::new(&ATTACHMENT)
                        .with("content_type", CARD_TYPE)
                        .with("content", args.need(0, "card")?.clone());
                    add(vec![Val::object(file)]);
                }
                "add_text" => {
                    let old = self.field("text");
                    let old = old.as_ref().and_then(Val::text).unwrap_or_default();
                    self.put("text", (old.to_owned() + args.text(0, "text")?).into());
                }
                "model_dump" => return Ok(Val::from_json(self.wire())),
                _ => {
                    let field = name.strip_prefix("with_");
                    let field = field.ok_or_else(|| Error::no_field(self.kind.class, name))?;
                    self.put(field, args.need(0, field)?.clone());
                }
            }
            Ok(Val::Object(self))
        })
    }
}

/// What Hermes wants to send, as a message: a text, a card, or a message already.
pub(super) fn message(given: &Val) -> Result<Arc<Model>> {
    if let Some(text) = given.text() {
        return Ok(Arc::new(Model::new(&NEW_MESSAGE).with("text", text)));
    }
    let given = given.as_object::<Model>();
    let given = given.ok_or_else(|| Error::new("builtins:TypeError", "this is no message"))?;
    if given.kind.class == CARD.class {
        let file = Model::new(&ATTACHMENT)
            .with("content_type", CARD_TYPE)
            .with("content", Val::Object(given));
        let files: Val = [Val::object(file)].into_iter().collect();
        return Ok(Arc::new(
            Model::new(&NEW_MESSAGE).with("attachments", files),
        ));
    }
    Ok(given)
}

/// A person or a bot with this number.
pub(super) fn person(id: &str) -> Val {
    Val::object(Model::new(&ACCOUNT).with("id", id))
}

pub(super) fn chat(id: &str) -> Val {
    Val::object(Model::new(&CHAT).with("id", id))
}

/// The status and the body for an answer of Hermes.
pub(super) fn answer(given: &Val) -> (u16, Option<Value>) {
    let given = match given.as_object::<Model>() {
        Some(model) if model.kind.class == ANSWER.class => model.wire(),
        _ => match wire(given) {
            Value::Object(fields) if fields.get("status").is_some_and(Value::is_i64) => {
                Value::Object(fields)
            }
            Value::Null => return (200, None),
            other => return (200, Some(other)),
        },
    };
    let status = given["status"]
        .as_u64()
        .and_then(|status| status.try_into().ok());
    let body = given.get("body").filter(|body| !body.is_null());
    (status.unwrap_or(200), body.cloned())
}

macro_rules! class {
    ($name:literal, $kind:expr) => {
        (
            $name,
            Native::Class {
                bases: &[],
                make: |args, _| {
                    Box::pin(async move { Ok(Val::object(Model::made(&$kind, &args))) })
                },
            },
        )
    };
}

pub(super) const NAMES: Names = &[
    class!("microsoft_teams.api:Attachment", ATTACHMENT),
    class!("microsoft_teams.api:ConversationReference", REFERENCE),
    class!("microsoft_teams.api:Account", ACCOUNT),
    class!("microsoft_teams.api:ConversationAccount", CHAT),
    class!("microsoft_teams.api:MessageActivity", MESSAGE),
    class!("microsoft_teams.api:MessageActivityInput", NEW_MESSAGE),
    class!(
        "microsoft_teams.api.activities.typing:TypingActivityInput",
        NEW_TYPING
    ),
    class!(
        "microsoft_teams.api.models.adaptive_card:AdaptiveCardActionCardResponse",
        NEW_CARD
    ),
    class!(
        "microsoft_teams.api.models.adaptive_card:AdaptiveCardActionMessageResponse",
        NEW_TEXT
    ),
    class!(
        "microsoft_teams.api.models.invoke_response:InvokeResponse",
        ANSWER
    ),
    class!("microsoft_teams.cards:AdaptiveCard", CARD),
    class!("microsoft_teams.cards:ExecuteAction", EXECUTE),
    class!("microsoft_teams.cards:TextBlock", TEXT_BLOCK),
];
