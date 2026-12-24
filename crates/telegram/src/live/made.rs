//! What Hermes makes for a request, such as the buttons below a message.

use std::sync::{Arc, Mutex, PoisonError};

use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::Value;

use super::{field, file, no_method, whole};
use crate::form::Field;

/// A class that Hermes makes objects of.
pub(super) struct Class {
    pub(super) name: &'static str,
    /// Its parameters. The first ones must be there.
    fields: &'static [&'static str],
    needed: usize,
    /// Fields that are always the same.
    fixed: &'static [(&'static str, Fixed)],
}

impl Class {
    /// The library writes the fields of a class by name, then those of the class above it, then the unknown ones.
    fn place<'a>(&self, name: &'a str) -> (u8, &'a str) {
        let is_known =
            self.fields.contains(&name) || self.fixed.iter().any(|(own, _)| *own == name);
        let is_from_above = match self.name {
            "telegram:InlineQueryResultArticle" => matches!(name, "id" | "type"),
            "telegram:InputMediaPhoto" => {
                !matches!(name, "has_spoiler" | "show_caption_above_media")
            }
            _ => false,
        };
        match (is_known, is_from_above) {
            (true, false) => (0, name),
            (true, true) => (1, name),
            (false, _) => (2, ""),
        }
    }
}

enum Fixed {
    Text(&'static str),
    Yes,
}

const fn class(
    name: &'static str,
    needed: usize,
    fields: &'static [&'static str],
    fixed: &'static [(&'static str, Fixed)],
) -> Class {
    Class {
        name,
        fields,
        needed,
        fixed,
    }
}

const CLASSES: [Class; 12] = [
    class(
        "telegram:InlineKeyboardButton",
        1,
        &[
            "text",
            "url",
            "callback_data",
            "switch_inline_query",
            "switch_inline_query_current_chat",
            "callback_game",
            "pay",
            "login_url",
            "web_app",
            "switch_inline_query_chosen_chat",
            "copy_text",
            "style",
            "icon_custom_emoji_id",
        ],
        &[],
    ),
    class(
        "telegram:InlineKeyboardMarkup",
        1,
        &["inline_keyboard"],
        &[],
    ),
    class(
        "telegram:LinkPreviewOptions",
        0,
        &[
            "is_disabled",
            "url",
            "prefer_small_media",
            "prefer_large_media",
            "show_above_text",
        ],
        &[],
    ),
    class("telegram:BotCommand", 2, &["command", "description"], &[]),
    class(
        "telegram:BotCommandScopeDefault",
        0,
        &[],
        &[("type", Fixed::Text("default"))],
    ),
    class(
        "telegram:BotCommandScopeAllPrivateChats",
        0,
        &[],
        &[("type", Fixed::Text("all_private_chats"))],
    ),
    class(
        "telegram:BotCommandScopeAllGroupChats",
        0,
        &[],
        &[("type", Fixed::Text("all_group_chats"))],
    ),
    class(
        "telegram:BotCommandScopeChat",
        1,
        &["chat_id"],
        &[("type", Fixed::Text("chat"))],
    ),
    class(
        "telegram:InlineQueryResultArticle",
        3,
        &[
            "id",
            "title",
            "input_message_content",
            "reply_markup",
            "url",
            "description",
            "thumbnail_url",
            "thumbnail_width",
            "thumbnail_height",
        ],
        &[("type", Fixed::Text("article"))],
    ),
    class(
        "telegram:InputTextMessageContent",
        1,
        &[
            "message_text",
            "parse_mode",
            "entities",
            "link_preview_options",
        ],
        &[],
    ),
    class(
        "telegram:InputMediaPhoto",
        1,
        &[
            "media",
            "caption",
            "parse_mode",
            "caption_entities",
            "filename_depr",
            "has_spoiler",
            "show_caption_above_media",
        ],
        &[("type", Fixed::Text("photo"))],
    ),
    class(
        "telegram:ForceReply",
        0,
        &["selective", "input_field_placeholder"],
        &[("force_reply", Fixed::Yes)],
    ),
];

/// The class with this name.
pub(super) const fn class_of(place: usize) -> &'static Class {
    const ALL: &[Class; 12] = &CLASSES;
    &ALL[place]
}

/// An object that Hermes made.
pub(super) struct Made {
    class: &'static Class,
    fields: Mutex<Vec<(String, Val)>>,
}

impl Made {
    /// Makes an object from the arguments of its constructor.
    pub(super) fn make(class: &'static Class, args: Args) -> Result {
        let short = class.name.rsplit(':').next().unwrap_or(class.name);
        let wrong =
            |text: String| Error::new("builtins:TypeError", format!("{short}.__init__() {text}"));
        let count = args.items.len();
        if count > class.fields.len() {
            let most = class.fields.len() + 1;
            return Err(wrong(format!(
                "takes {most} positional arguments but {} were given",
                count + 1
            )));
        }
        let names = class.fields.iter().map(|name| (*name).to_owned());
        let mut fields: Vec<(String, Val)> = names.zip(args.items).collect();
        for (name, value) in args.named {
            if fields.iter().any(|(own, _)| *own == name) {
                return Err(wrong(format!("got multiple values for argument '{name}'")));
            }
            // `api_kwargs` are fields that the library does not know.
            if name == "api_kwargs" {
                if let Val::Dict(more) = &value {
                    for (name, value) in more.items().iter() {
                        fields.push((name.0.to_text(), value.clone()));
                    }
                }
                continue;
            }
            if !class.fields.contains(&name.as_str()) && name != "filename" {
                return Err(wrong(format!(
                    "got an unexpected keyword argument '{name}'"
                )));
            }
            fields.push((name, value));
        }
        for name in &class.fields[..class.needed] {
            if !fields.iter().any(|(own, _)| own == name) {
                return Err(wrong(format!(
                    "missing 1 required positional argument: '{name}'"
                )));
            }
        }
        for (name, value) in class.fixed {
            let value = match value {
                Fixed::Text(text) => (*text).into(),
                Fixed::Yes => true.into(),
            };
            fields.push(((*name).to_owned(), value));
        }
        // A list of the library never changes.
        for (name, value) in &mut fields {
            if name == "inline_keyboard" {
                *value = rows(value);
            }
        }
        Ok(Val::object(Self {
            class,
            fields: Mutex::new(fields),
        }))
    }

    fn fields(&self) -> Vec<(String, Val)> {
        self.fields
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The object as a field of a request. A field that is not set stays out. The library writes them in this order.
    pub(super) async fn field(&self, world: &World) -> Result<Field> {
        let mut fields = Vec::new();
        for (name, value) in self.fields() {
            if value.is_none() || name.starts_with("filename") {
                continue;
            }
            let value = if name == "media" {
                file(&value, world).await?
            } else {
                field(&value, world).await?
            };
            fields.push((name, value));
        }
        fields.sort_by(|one, other| self.class.place(&one.0).cmp(&self.class.place(&other.0)));
        Ok(whole(fields))
    }
}

fn rows(rows: &Val) -> Val {
    let inside = |value: &Val| match value {
        Val::List(items) => items.items().clone(),
        Val::Tuple(items) => items.to_vec(),
        other => vec![other.clone()],
    };
    Val::tuple(inside(rows).iter().map(|row| Val::tuple(inside(row))))
}

impl Object for Made {
    fn class(&self) -> &'static str {
        self.class.name
    }

    fn get(&self, name: &str) -> Option<Val> {
        let fields = self.fields();
        let own = fields.iter().find(|(own, _)| own == name);
        own.map(|(_, value)| value.clone())
            .or_else(|| self.class.fields.contains(&name).then_some(Val::None))
    }

    fn has(&self, name: &str) -> bool {
        name == "to_dict"
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "to_dict" {
                return Err(no_method(self.class.name, name));
            }
            Ok(Val::from_json(match self.field(world).await? {
                Field::Plain(value) => value,
                _ => Value::Null,
            }))
        })
    }

    fn repr(&self) -> Option<String> {
        let short = self.class.name.rsplit(':').next()?;
        let fields = self
            .fields()
            .into_iter()
            .filter(|(_, value)| !value.is_none());
        let fields: Vec<_> = fields
            .map(|(name, value)| format!("{name}={}", value.repr()))
            .collect();
        Some(format!("{short}({})", fields.join(", ")))
    }

    /// Two objects with the same fields are equal.
    fn key(&self) -> Option<Val> {
        let fields = self
            .fields()
            .into_iter()
            .filter(|(_, value)| !value.is_none());
        let mut fields: Vec<_> = fields.collect();
        fields.sort_by(|one, other| self.class.place(&one.0).cmp(&self.class.place(&other.0)));
        let fields = fields
            .into_iter()
            .map(|(name, value)| Val::tuple([name.into(), value]));
        Some(Val::tuple([self.class.name.into(), Val::tuple(fields)]))
    }
}
