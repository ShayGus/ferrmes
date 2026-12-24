//! What an event carries, with the fields and the changes of `mautrix.types`.

use std::sync::{Arc, LazyLock};

use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use regex::Regex;
use serde_json::{Map, Value, json};

type Fields = Map<String, Value>;

/// A class of `mautrix.types`: its fields in Python, and their names on the wire.
pub(crate) struct Kind {
    class: &'static str,
    fields: &'static [(&'static str, &'static str)],
}

const fn kind(class: &'static str, fields: &'static [(&'static str, &'static str)]) -> Kind {
    Kind { class, fields }
}

static TEXT: Kind = kind(
    "mautrix.types.event.message:TextMessageEventContent",
    &[
        ("msgtype", "msgtype"),
        ("body", "body"),
        ("external_url", "external_url"),
        ("relates_to", "m.relates_to"),
        ("format", "format"),
        ("formatted_body", "formatted_body"),
    ],
);

static MEDIA: Kind = kind(
    "mautrix.types.event.message:MediaMessageEventContent",
    &[
        ("msgtype", "msgtype"),
        ("body", "body"),
        ("external_url", "external_url"),
        ("relates_to", "m.relates_to"),
        ("format", "format"),
        ("formatted_body", "formatted_body"),
        ("url", "url"),
        ("info", "info"),
        ("file", "file"),
        ("filename", "filename"),
    ],
);

static PLACE: Kind = kind(
    "mautrix.types.event.message:LocationMessageEventContent",
    &[
        ("msgtype", "msgtype"),
        ("body", "body"),
        ("external_url", "external_url"),
        ("relates_to", "m.relates_to"),
        ("geo_uri", "geo_uri"),
        ("info", "info"),
    ],
);

static REACTION: Kind = kind(
    "mautrix.types.event.reaction:ReactionEventContent",
    &[("relates_to", "m.relates_to")],
);

static RELATION: Kind = kind(
    "mautrix.types.event.message:RelatesTo",
    &[
        ("rel_type", "rel_type"),
        ("event_id", "event_id"),
        ("key", "key"),
        ("is_falling_back", "is_falling_back"),
        ("in_reply_to", "m.in_reply_to"),
    ],
);

/// `Obj`: a class for all that has no class of its own. Each field exists, and an unknown one is empty.
static FREE: Kind = kind("mautrix.types.util.obj:Obj", &[]);

/// The classes for the state of a room.
static STATES: &[(&str, Kind)] = &[
    (
        "m.room.member",
        kind(
            "mautrix.types.event.state:MemberStateEventContent",
            &[
                ("membership", "membership"),
                ("avatar_url", "avatar_url"),
                ("displayname", "displayname"),
                ("is_direct", "is_direct"),
                ("reason", "reason"),
                ("third_party_invite", "third_party_invite"),
            ],
        ),
    ),
    (
        "m.room.name",
        kind(
            "mautrix.types.event.state:RoomNameStateEventContent",
            &[("name", "name")],
        ),
    ),
    (
        "m.room.topic",
        kind(
            "mautrix.types.event.state:RoomTopicStateEventContent",
            &[("topic", "topic")],
        ),
    ),
    (
        "m.room.canonical_alias",
        kind(
            "mautrix.types.event.state:CanonicalAliasStateEventContent",
            &[("canonical_alias", "alias"), ("alt_aliases", "alt_aliases")],
        ),
    ),
    (
        "m.room.encryption",
        kind(
            "mautrix.types.event.state:RoomEncryptionStateEventContent",
            &[
                ("algorithm", "algorithm"),
                ("rotation_period_ms", "rotation_period_ms"),
                ("rotation_period_msgs", "rotation_period_msgs"),
            ],
        ),
    ),
];

/// The value of a field that the event does not have.
fn default_of(name: &str) -> Val {
    match name {
        "body" => "".into(),
        "is_direct" => false.into(),
        "membership" => "leave".into(),
        "rotation_period_ms" => 604_800_000.into(),
        "rotation_period_msgs" => 100.into(),
        "alt_aliases" => Vec::<Val>::new().into_iter().collect(),
        _ => Val::None,
    }
}

/// The content of an event, or a part of it.
pub(crate) struct Content {
    kind: &'static Kind,
    fields: Fields,
}

impl Content {
    pub(crate) fn free(value: Value) -> Self {
        let fields = match value {
            Value::Object(fields) => fields,
            _ => Fields::new(),
        };
        Self {
            kind: &FREE,
            fields,
        }
    }

    fn of(kind: &'static Kind, mut fields: Fields) -> Self {
        fields.retain(|name, value| {
            !value.is_null() || !kind.fields.iter().any(|(_, known)| known == name)
        });
        Self { kind, fields }
    }

    /// The state of a room of this type.
    pub(crate) fn state(event: &str, value: Value) -> Self {
        let known = STATES.iter().find(|(known, _)| *known == event);
        match (known, value) {
            (Some((_, kind)), Value::Object(fields)) => Self::of(kind, fields),
            (_, value) => Self::free(value),
        }
    }

    pub(crate) fn reaction(value: Value) -> std::result::Result<Self, Self> {
        match value {
            Value::Object(fields) if has_good_relation(&fields) => Ok(Self::of(&REACTION, fields)),
            value => Err(Self::free(value)),
        }
    }

    /// A message. An edit has the fields of its new text, and a reply loses its quote of the older message.
    pub(crate) fn message(value: Value) -> std::result::Result<Self, Self> {
        let Value::Object(mut fields) = value else {
            return Err(Self::free(value));
        };
        if !has_good_relation(&fields) {
            return Err(Self::free(fields.into()));
        }
        let relation = fields.get("m.relates_to").cloned().unwrap_or_default();
        if relation["rel_type"] == "m.replace"
            && let Some(Value::Object(new)) = fields.get_mut("m.new_content")
        {
            fields = std::mem::take(new);
            fields.insert("m.relates_to".to_owned(), relation);
        }
        let kind = match fields.get("msgtype").and_then(Value::as_str) {
            Some("m.text" | "m.notice" | "m.emote") => &TEXT,
            Some("m.image" | "m.sticker" | "m.video" | "m.audio" | "m.file") => &MEDIA,
            Some("m.location") => &PLACE,
            _ => return Ok(Self::free(fields.into())),
        };
        if kind.class == MEDIA.class && !has_good_file(&mut fields) {
            return Err(Self::free(fields.into()));
        }
        let mut message = Self::of(kind, fields);
        if kind.class != PLACE.class {
            message.trim_quote();
        }
        message.fields.entry("body").or_insert_with(|| "".into());
        Ok(message)
    }

    /// Without the text of the older message that some programs put above a reply.
    fn trim_quote(&mut self) {
        static HTML: LazyLock<Option<Regex>> =
            LazyLock::new(|| Regex::new(r"^<mx-reply>(?s:.+)</mx-reply>").ok());
        let reply = &self.fields.get("m.relates_to").unwrap_or(&Value::Null)["m.in_reply_to"];
        if reply["event_id"].as_str().is_none_or(str::is_empty) {
            return;
        }
        if let Some(Value::String(body)) = self.fields.get_mut("body")
            && (body.starts_with("> <") || body.starts_with("> * <"))
            && body.contains('\n')
        {
            let rest: Vec<_> = body
                .split('\n')
                .skip_while(|line| line.starts_with("> "))
                .collect();
            rest.join("\n").trim().clone_into(body);
        }
        let is_html = self
            .fields
            .get("format")
            .is_some_and(|format| format == "org.matrix.custom.html");
        if is_html
            && let Some(Value::String(body)) = self.fields.get_mut("formatted_body")
            && let Some(html) = &*HTML
        {
            *body = html.replace_all(body, "").into_owned();
        }
    }

    /// `serialize()`
    pub(crate) fn wire(&self) -> Value {
        let mut fields = self.fields.clone();
        if self
            .kind
            .fields
            .iter()
            .any(|(name, _)| *name == "relates_to")
        {
            drop_empty_relation(&mut fields);
        }
        let relation = fields.get("m.relates_to").unwrap_or(&Value::Null);
        let is_message = [TEXT.class, MEDIA.class, PLACE.class].contains(&self.kind.class);
        let is_edit = relation["rel_type"] == "m.replace"
            && relation["event_id"]
                .as_str()
                .is_some_and(|id| !id.is_empty());
        if is_message && is_edit {
            let mut new = fields.clone();
            new.shift_remove("m.relates_to");
            fields.insert("m.new_content".to_owned(), new.into());
            for name in ["body", "formatted_body"] {
                if let Some(Value::String(text)) = fields.get_mut(name) {
                    text.insert_str(0, "* ");
                }
            }
        }
        fields.into()
    }

    pub(crate) fn raw(&self, name: &str) -> &Value {
        self.fields.get(name).unwrap_or(&Value::Null)
    }

    fn shown(name: &str, value: &Value) -> Val {
        match value {
            Value::Object(fields) if name == "relates_to" => {
                Val::object(Self::of(&RELATION, fields.clone()))
            }
            Value::Object(fields) => Val::object(Self::free(fields.clone().into())),
            value => Val::from_json(value.clone()),
        }
    }
}

/// `RelatesTo` of the library cannot read a reply without the number of the older message.
fn has_good_relation(fields: &Fields) -> bool {
    match fields.get("m.relates_to") {
        None | Some(Value::Null) => true,
        Some(Value::Object(relation)) => match relation.get("m.in_reply_to") {
            None | Some(Value::Null) => true,
            Some(Value::Object(reply)) => reply.is_empty() || reply.contains_key("event_id"),
            Some(_) => false,
        },
        Some(_) => false,
    }
}

fn drop_empty_relation(fields: &mut Fields) {
    let relation = fields.get("m.relates_to").unwrap_or(&Value::Null);
    let has = |name: &str| match &relation[name] {
        Value::Null => false,
        Value::String(text) => !text.is_empty(),
        Value::Object(fields) => !fields.is_empty(),
        _ => true,
    };
    if !(has("rel_type") && has("event_id") || has("m.in_reply_to")) {
        fields.shift_remove("m.relates_to");
    }
}

/// Completes the keys of an encrypted file. `false` means that a part is not there.
fn has_good_file(fields: &mut Fields) -> bool {
    match fields.get_mut("file") {
        None | Some(Value::Null) => true,
        Some(Value::Object(file)) => {
            let Some(Value::Object(key)) = file.get_mut("key") else {
                return false;
            };
            if !key.contains_key("k") {
                return false;
            }
            for (name, value) in [
                ("alg", json!("A256CTR")),
                ("ext", json!(true)),
                ("kty", json!("oct")),
                ("key_ops", json!(["encrypt", "decrypt"])),
            ] {
                key.entry(name).or_insert(value);
            }
            file.entry("v").or_insert_with(|| "v2".into());
            file.contains_key("iv") && file.contains_key("hashes")
        }
        Some(_) => false,
    }
}

impl Object for Content {
    fn class(&self) -> &str {
        self.kind.class
    }

    fn get(&self, name: &str) -> Option<Val> {
        let known = self.kind.fields.iter().find(|(known, _)| *known == name);
        match known {
            Some((_, wire)) => {
                let value = self.fields.get(*wire).filter(|value| !value.is_null());
                Some(match value {
                    Some(value) => Self::shown(name, value),
                    None if name == "relates_to" => Val::object(Self::of(&RELATION, Fields::new())),
                    None => default_of(name),
                })
            }
            None if self.kind.fields.is_empty() && !["get", "serialize"].contains(&name) => {
                let name = name.trim_end_matches('_');
                let value = self.fields.get(name).filter(|value| !value.is_null());
                Some(match value {
                    Some(value) => Self::shown("", value),
                    None => Val::object(Self::free(Value::Null)),
                })
            }
            None => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        name == "serialize" || name == "get" && self.kind.fields.is_empty()
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "serialize" => Ok(Val::from_json(self.wire())),
                "get" if self.has("get") => {
                    let value = self.fields.get(args.text(0, "key")?);
                    let value = value.filter(|value| !value.is_null());
                    Ok(match value {
                        Some(value) => Self::shown("", value),
                        None => args.get(1, "default").cloned().unwrap_or_default(),
                    })
                }
                _ => Err(Error::no_field(self.class(), name)),
            }
        })
    }

    fn text(&self) -> Option<String> {
        self.kind.fields.is_empty().then(|| {
            let fields = Value::Object(self.fields.clone());
            Val::from_json(fields).to_text()
        })
    }

    fn repr(&self) -> Option<String> {
        self.text()
    }

    fn is_true(&self) -> bool {
        !self.kind.fields.is_empty() || !self.fields.is_empty()
    }
}
