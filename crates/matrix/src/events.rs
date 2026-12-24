//! An event of a room, as the functions of Hermes get it.

use std::sync::{Arc, OnceLock};

use ferrmes_objects::{Object, Val};
use serde_json::Value;

use crate::content::Content;

/// Where an event comes from. The same type can be a message in one place and a state in another.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Class {
    Message,
    State,
    Account,
    Ephemeral,
    Device,
}

impl Class {
    /// The class of a type that Hermes names, such as `EventType.ROOM_MESSAGE`.
    pub(crate) fn of(event: &str) -> Self {
        match event {
            "m.room.message" | "m.room.encrypted" | "m.room.redaction" | "m.reaction"
            | "m.sticker" => Self::Message,
            "m.direct" | "m.push_rules" | "m.tag" | "m.fully_read" | "m.ignored_user_list" => {
                Self::Account
            }
            "m.typing" | "m.receipt" | "m.presence" => Self::Ephemeral,
            "m.room_key" | "m.room_key_request" | "m.forwarded_room_key" => Self::Device,
            event if event.starts_with("m.room.") || event.starts_with("m.space.") => Self::State,
            _ => Self::Message,
        }
    }
}

pub(crate) struct Event {
    pub(crate) raw: Value,
    pub(crate) class: Class,
    pub(crate) content: Arc<Content>,
    /// It has all fields that the class of the library needs.
    is_whole: bool,
    /// `unsigned.invite_room_state`
    pub(crate) invite_state: OnceLock<Val>,
}

impl Event {
    pub(crate) fn new(mut raw: Value, class: Class) -> Self {
        let content = raw.get_mut("content").map_or_default(Value::take);
        let has = |name: &str| !raw[name].is_null();
        let has_all = match class {
            Class::Message => ["room_id", "event_id", "sender", "origin_server_ts", "type"]
                .into_iter()
                .all(has),
            Class::State => {
                raw.get("event_id").is_some()
                    && ["room_id", "sender", "origin_server_ts", "type", "state_key"]
                        .into_iter()
                        .all(has)
            }
            _ => has("type"),
        };
        let is_whole = has_all && content.is_object();
        let event = raw["type"].as_str().unwrap_or_default();
        let content = match (is_whole, class, event) {
            (true, Class::Message, "m.room.message" | "m.sticker") => Content::message(content),
            (true, Class::Message, "m.reaction") => Content::reaction(content),
            (true, Class::State, event) => Content::state(event, content),
            _ => Content::free(content),
        };
        Self {
            raw,
            class,
            content: Arc::new(content),
            is_whole,
            invite_state: OnceLock::new(),
        }
    }

    pub(crate) fn text(&self, name: &str) -> &str {
        self.raw[name].as_str().unwrap_or_default()
    }

    pub(crate) fn event(&self) -> &str {
        self.text("type")
    }

    /// A state of a room that the library can read.
    pub(crate) fn is_state(&self) -> bool {
        self.class == Class::State && self.is_whole
    }

    /// The content before this event, for a state.
    pub(crate) fn before(&self) -> Content {
        let before = &self.raw["unsigned"]["prev_content"];
        let before = if before.is_object() {
            before
        } else {
            &self.raw["prev_content"]
        };
        let before = match before {
            Value::Null => Value::Object(serde_json::Map::new()),
            before => before.clone(),
        };
        Content::state(self.event(), before)
    }
}

impl Object for Event {
    fn class(&self) -> &str {
        match (self.is_whole, self.class, self.event()) {
            (false, ..) => "mautrix.types.event.generic:GenericEvent",
            (_, Class::State, _) => "mautrix.types.event.state:StateEvent",
            (_, _, "m.reaction") => "mautrix.types.event.reaction:ReactionEvent",
            (_, _, "m.room.message" | "m.sticker") => "mautrix.types.event.message:MessageEvent",
            _ => "mautrix.types.event.base:BaseRoomEvent",
        }
    }

    fn get(&self, name: &str) -> Option<Val> {
        let wire = match name {
            "content" => return Some(Val::Object(Arc::clone(&self.content) as Arc<dyn Object>)),
            "prev_content" if self.is_state() => return Some(Val::object(self.before())),
            "unsigned" => {
                let unsigned = self.raw["unsigned"].clone();
                return Some(match self.invite_state.get() {
                    Some(state) => [("invite_room_state", state.clone())].into_iter().collect(),
                    None => Val::object(Content::free(unsigned)),
                });
            }
            "timestamp" if self.is_whole => "origin_server_ts",
            "room_id" | "event_id" | "sender" | "type" => name,
            "state_key" if self.class == Class::State || !self.is_whole => name,
            "redacts" | "timestamp" if !self.is_whole => name,
            _ => return None,
        };
        Some(Val::from_json(self.raw[wire].clone()))
    }
}
