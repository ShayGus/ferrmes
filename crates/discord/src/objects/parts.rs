//! Small values: kinds, cards, files, and the rules for notifications.

use super::{given, id_of, key, no_method, text_of};
use crate::{
    embed::{Embed, color},
    http::{File, Route},
    message::Message,
    model::{Id, Kind, made_at},
    send::{AllowedMentions, Notify, Reply},
    ui::Style,
};
use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::Value;
use std::{path::Path, sync::Arc};

/// A value of an `Enum` of `discord.py`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Named {
    class: &'static str,
    name: &'static str,
    value: i64,
}

const CHANNEL_TYPE: &str = "discord:ChannelType";
const MESSAGE_TYPE: &str = "discord:MessageType";
const BUTTON_STYLE: &str = "discord:ButtonStyle";

impl Named {
    pub fn channel(kind: Kind) -> Option<Val> {
        let (value, name) = kind.number_and_name()?;
        Some(Val::object(Self {
            class: CHANNEL_TYPE,
            name,
            value,
        }))
    }

    pub fn message(value: i64) -> Val {
        let name = match value {
            0 => "default",
            1 => "recipient_add",
            2 => "recipient_remove",
            3 => "call",
            4 => "channel_name_change",
            5 => "channel_icon_change",
            6 => "pins_add",
            7 => "new_member",
            8 => "premium_guild_subscription",
            9 => "premium_guild_tier_1",
            10 => "premium_guild_tier_2",
            11 => "premium_guild_tier_3",
            12 => "channel_follow_add",
            18 => "thread_created",
            19 => "reply",
            20 => "chat_input_command",
            21 => "thread_starter_message",
            22 => "guild_invite_reminder",
            23 => "context_menu_command",
            24 => "auto_moderation_action",
            46 => "poll_result",
            _ => "unknown",
        };
        Val::object(Self {
            class: MESSAGE_TYPE,
            name,
            value,
        })
    }
}

impl Named {
    pub fn style(style: Style) -> Val {
        let name = match style {
            Style::Primary => "primary",
            Style::Secondary => "secondary",
            Style::Success => "success",
            Style::Danger => "danger",
            Style::Link => "link",
        };
        Val::object(Self {
            class: BUTTON_STYLE,
            name,
            value: style as i64,
        })
    }
}

macro_rules! style {
    ($name:literal) => {
        (
            concat!("discord:ButtonStyle.", $name),
            Native::Value(|| Style::named($name).map(Named::style).into()),
        )
    };
}

impl Object for Named {
    fn class(&self) -> &'static str {
        self.class
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "name" => Some(self.name.into()),
            "value" => Some(self.value.into()),
            _ => None,
        }
    }

    fn text(&self) -> Option<String> {
        // Only this kind has its own `__str__`.
        if self.class == CHANNEL_TYPE {
            Some(self.name.to_owned())
        } else {
            self.repr().map(|text| {
                text.trim_matches(['<', '>'])
                    .rsplit_once(':')
                    .map_or_default(|(name, _)| name.to_owned())
            })
        }
    }

    fn repr(&self) -> Option<String> {
        let class = self.class.rsplit(':').next().unwrap_or_default();
        Some(format!("<{class}.{}: {}>", self.name, self.value))
    }

    fn key(&self) -> Option<Val> {
        Some(Val::tuple([self.class.into(), self.value.into()]))
    }
}

/// `discord.Color`. An embed has it as a number.
struct Color(u64);

impl Object for Color {
    fn class(&self) -> &'static str {
        "discord:Color"
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "value").then(|| self.0.into())
    }

    fn text(&self) -> Option<String> {
        Some(format!("#{:06x}", self.0))
    }

    fn key(&self) -> Option<Val> {
        Some(key("color", self.0))
    }
}

macro_rules! color {
    ($name:literal) => {
        (
            concat!("discord:Color.", $name),
            Native::Function(|_, _| {
                Box::pin(async { Ok(Val::object(Color(color($name).unwrap_or(0)))) })
            }),
        )
    };
}

fn number_of_color(value: &Val) -> Option<u64> {
    match value {
        Val::Object(object) => u64::try_from(object.get("value")?.int()?).ok(),
        value => u64::try_from(value.int()?).ok(),
    }
}

fn new_embed(args: Args, _: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move {
        let color = args.named("color").or_else(|| args.named("colour"));
        let embed = Embed::new(
            text_of(args.named("title")),
            text_of(args.named("description")),
            color.and_then(number_of_color),
        );
        for name in ["url", "timestamp"] {
            if let Some(value) = args.named(name) {
                embed.set(name, plain(value));
            }
        }
        Ok(Val::object(embed))
    })
}

/// A value for JSON. A time becomes its text.
fn plain(value: &Val) -> Value {
    ferrmes_objects::DateTime::write(value)
        .map(Value::from)
        .or_else(|| value.to_json())
        .unwrap_or_default()
}

impl Object for Embed {
    fn class(&self) -> &'static str {
        "discord:Embed"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "color" | "colour" => Some(
                Embed::get(self, "color")
                    .as_u64()
                    .map(|color| Val::object(Color(color)))
                    .into(),
            ),
            "title" | "description" | "url" => Some(Val::from_json(Embed::get(self, name))),
            "fields" => Some(match Embed::get(self, name) {
                Value::Array(fields) => fields
                    .into_iter()
                    .map(|field| Val::object(Part(field)))
                    .collect(),
                _ => Vec::<Val>::new().into_iter().collect(),
            }),
            "footer" | "author" | "image" | "thumbnail" => {
                Some(Val::object(Part(Embed::get(self, name))))
            }
            _ => None,
        }
    }

    fn set(&self, name: &str, value: Val) -> bool {
        match name {
            "color" | "colour" => Embed::set(self, "color", number_of_color(&value).into()),
            "title" | "description" | "url" => Embed::set(self, name, text_of(Some(&value)).into()),
            "timestamp" => Embed::set(self, name, plain(&value)),
            _ => return false,
        }
        true
    }

    fn has(&self, name: &str) -> bool {
        [
            "set_footer",
            "set_author",
            "add_field",
            "clear_fields",
            "to_dict",
        ]
        .contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let text = |name| text_of(args.named(name));
            let needed = |name| args.need(usize::MAX, name).map(Val::to_text);
            match name {
                "set_footer" => self.set_footer(text("text"), text("icon_url")),
                "set_author" => self.set_author(&needed("name")?, text("url"), text("icon_url")),
                "add_field" => {
                    let is_inline = given(&args, "inline").is_none_or(Val::is_true);
                    self.add_field(&needed("name")?, &needed("value")?, is_inline);
                }
                "clear_fields" => self.clear_fields(),
                "to_dict" => return Ok(Val::from_json(self.to_json())),
                _ => return no_method("Embed", name),
            }
            Ok(Val::Object(self))
        })
    }
}

/// `EmbedProxy`: a part of a card. A name that is not there is `None`.
struct Part(Value);

impl Object for Part {
    fn class(&self) -> &'static str {
        "discord.embeds:EmbedProxy"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(Val::from_json(self.0[name].clone()))
    }

    fn is_true(&self) -> bool {
        self.0.as_object().is_some_and(|fields| !fields.is_empty())
    }
}

fn new_file(args: Args, world: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move {
        let content = args.need(0, "fp")?;
        let name = text_of(args.get(1, "filename"));
        let path = match content {
            Val::Text(path) => Some(path.to_string()),
            Val::Object(object) if object.class().starts_with("pathlib:") => object.text(),
            _ => None,
        };
        let mut file = if let Some(path) = path {
            File::open(Path::new(&path), name.as_deref())
                .await
                .map_err(|error| of_file(&error, &path))?
        } else if let Some(bytes) = content.bytes() {
            File::new(
                name.unwrap_or_else(|| "untitled".to_owned()),
                bytes.to_vec(),
            )
        } else {
            let own = if let Val::Object(object) = content {
                object.get("name").map(|name| name.to_text())
            } else {
                None
            };
            let bytes = world
                .wait(world.call(content, "read", Args::default()).await?)
                .await?;
            let bytes = bytes
                .bytes()
                .ok_or_else(|| {
                    Error::new(
                        "builtins:ValueError",
                        format!(
                            "File buffer {} must be seekable and readable",
                            content.repr()
                        ),
                    )
                })?
                .to_vec();
            File::new(name.or(own).unwrap_or_else(|| "untitled".to_owned()), bytes)
        };
        file.description = text_of(args.named("description"));
        if args.named("spoiler").is_some_and(Val::is_true) && !file.name.starts_with("SPOILER_") {
            file.name = format!("SPOILER_{}", file.name);
        }
        Ok(Val::object(file))
    })
}

/// The error of `open(path)`.
fn of_file(error: &std::io::Error, path: &str) -> Error {
    let class = match error.kind() {
        std::io::ErrorKind::NotFound => "builtins:FileNotFoundError",
        std::io::ErrorKind::PermissionDenied => "builtins:PermissionError",
        std::io::ErrorKind::IsADirectory => "builtins:IsADirectoryError",
        _ => "builtins:OSError",
    };
    let number = error.raw_os_error().unwrap_or(0);
    let text = error.to_string();
    let text = text.split(" (os error").next().unwrap_or_default();
    Error::new(
        class,
        format!("[Errno {number}] {text}: {}", Val::from(path).repr()),
    )
    .with("errno", number)
}

impl Object for File {
    fn class(&self) -> &'static str {
        "discord:File"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "filename" => Some(self.name.as_str().into()),
            "description" => Some(self.description.as_deref().into()),
            _ => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        name == "close"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, _: Args, _: &'a World) -> BoxFuture<'a, Result> {
        // The content is in the memory already, so there is nothing to close.
        Box::pin(async move {
            if name == "close" {
                Ok(Val::None)
            } else {
                no_method("File", name)
            }
        })
    }
}

fn notify(value: Option<&Val>) -> Result<Option<Notify>> {
    let Some(value) = value else { return Ok(None) };
    let items = match value {
        Val::List(list) => list.items().clone(),
        Val::Tuple(items) => items.to_vec(),
        value => return Ok(Some(Notify::All(value.is_true()))),
    };
    Ok(Some(Notify::Only(
        items.iter().map(id_of).collect::<Result<_>>()?,
    )))
}

fn new_mentions(args: Args, _: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move {
        Ok(Val::object(AllowedMentions {
            everyone: args.named("everyone").map(Val::is_true),
            users: notify(args.named("users"))?,
            roles: notify(args.named("roles"))?,
            replied_user: args.named("replied_user").map(Val::is_true),
        }))
    })
}

impl Object for AllowedMentions {
    fn class(&self) -> &'static str {
        "discord:AllowedMentions"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let who = |who: &Option<Notify>| match who {
            None => Val::from(true),
            Some(Notify::All(all)) => (*all).into(),
            Some(Notify::Only(ids)) => ids.iter().copied().collect(),
        };
        match name {
            "everyone" => Some(self.everyone.unwrap_or(true).into()),
            "replied_user" => Some(self.replied_user.unwrap_or(true).into()),
            "users" => Some(who(&self.users)),
            "roles" => Some(who(&self.roles)),
            _ => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        name == "to_dict"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, _: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name == "to_dict" {
                Ok(Val::from_json(self.to_json()))
            } else {
                no_method("AllowedMentions", name)
            }
        })
    }
}

fn new_reference(args: Args, _: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move {
        Ok(Val::object(Reply {
            message: id_of(args.need(usize::MAX, "message_id")?)?,
            channel: id_of(args.need(usize::MAX, "channel_id")?)?,
            guild: args.named("guild_id").map(id_of).transpose()?,
            must_exist: Some(given(&args, "fail_if_not_exists").is_none_or(Val::is_true)),
        }))
    })
}

impl Object for Reply {
    fn class(&self) -> &'static str {
        "discord:MessageReference"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "message_id" => Some(self.message.into()),
            "channel_id" => Some(self.channel.into()),
            "guild_id" => Some(self.guild.into()),
            "fail_if_not_exists" => Some(self.must_exist.unwrap_or(true).into()),
            "resolved" => Some(Val::None),
            _ => None,
        }
    }
}

/// The message to which a new message answers.
pub fn reply_to(value: &Val) -> Result<Reply> {
    if let Some(reply) = value.as_object::<Reply>() {
        return Ok(Reply::clone(&reply));
    }
    if let Some(message) = value.as_object::<Message>() {
        return Ok(message.to_reply(None));
    }
    let field = |name| {
        if let Val::Object(object) = value {
            object.get(name).filter(|id| !id.is_none())
        } else {
            None
        }
    };
    if let (Some(message), Some(channel)) = (field("message_id"), field("channel_id")) {
        let guild = field("guild_id").as_ref().map(id_of).transpose()?;
        return Ok(Reply {
            message: id_of(&message)?,
            channel: id_of(&channel)?,
            guild,
            must_exist: None,
        });
    }
    Err(Error::new(
        "builtins:TypeError",
        "reference parameter must be Message, MessageReference, or PartialMessage",
    ))
}

/// `discord.Object`: only an id.
struct Snowflake(Id);

fn new_snowflake(args: Args, _: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move {
        let id = args.need(0, "id")?;
        let wrong = |_| {
            Error::new(
                "builtins:TypeError",
                format!("id parameter must be convertible to int not {}", id.repr()),
            )
        };
        Ok(Val::object(Snowflake(id_of(id).map_err(wrong)?)))
    })
}

impl Object for Snowflake {
    fn class(&self) -> &'static str {
        "discord:Object"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "id" => Some(self.0.into()),
            "created_at" => Some(super::time(made_at(self.0))),
            _ => None,
        }
    }

    fn repr(&self) -> Option<String> {
        Some(format!(
            "<Object id={} type=<class 'discord.object.Object'>>",
            self.0
        ))
    }

    fn key(&self) -> Option<Val> {
        Some(key("object", self.0))
    }
}

/// `discord.Permissions`: the rights as bits.
pub struct Permissions(pub u64);

fn new_permissions(args: Args, _: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move {
        let bits = args.get(0, "permissions").map_or(Some(0), Val::int);
        let bits = bits.and_then(|bits| u64::try_from(bits).ok());
        let wrong = || Error::new("builtins:TypeError", "Expected int parameter");
        Ok(Val::object(Permissions(bits.ok_or_else(wrong)?)))
    })
}

impl Object for Permissions {
    fn class(&self) -> &'static str {
        "discord:Permissions"
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "value").then(|| self.0.into())
    }

    fn key(&self) -> Option<Val> {
        Some(key("permissions", self.0))
    }
}

fn new_route(args: Args, _: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move {
        // The names of `Route` live as long as the program, and Hermes asks for a few only.
        const METHODS: [&str; 5] = ["GET", "POST", "PUT", "PATCH", "DELETE"];
        const PATHS: [&str; 2] = [
            "/channels/{channel_id}/messages",
            "/channels/{channel_id}/typing",
        ];
        let known = |place, name, all: &[&'static str]| {
            let wanted = args.text(place, name)?;
            all.iter()
                .find(|one| **one == wanted)
                .copied()
                .ok_or_else(|| {
                    Error::new(
                        "builtins:NotImplementedError",
                        format!("{wanted} is not known here"),
                    )
                })
        };
        let (method, path) = (known(0, "method", &METHODS)?, known(1, "path", &PATHS)?);
        let values: Vec<_> = args
            .named
            .iter()
            .map(|(name, value)| (name.as_str(), value.to_text()))
            .collect();
        let values: Vec<_> = values
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        Ok(Val::object(Route::new(method, path, &values)))
    })
}

impl Object for Route {
    fn class(&self) -> &'static str {
        "discord.http:Route"
    }
}

/// `AppInstallationType` and `AppCommandContext`: where a command is, as numbers.
pub struct Places {
    class: &'static str,
    pub numbers: Vec<u8>,
}

impl Places {
    fn make(class: &'static str, args: &Args, names: &[&str]) -> Val {
        let numbers = (0..)
            .zip(names)
            .filter(|(_, name)| args.named(name).is_some_and(Val::is_true));
        Val::object(Self {
            class,
            numbers: numbers.map(|(number, _)| number).collect(),
        })
    }
}

impl Object for Places {
    fn class(&self) -> &'static str {
        self.class
    }

    fn get(&self, name: &str) -> Option<Val> {
        let names: &[&str] = if self.class == INSTALLS {
            &["guild", "user"]
        } else {
            &["guild", "dm_channel", "private_channel"]
        };
        let place = names.iter().position(|known| *known == name)?;
        Some(
            self.numbers
                .iter()
                .any(|number| usize::from(*number) == place)
                .into(),
        )
    }

    fn has(&self, name: &str) -> bool {
        name == "to_array"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, _: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name == "to_array" {
                Ok(self.numbers.iter().copied().collect())
            } else {
                no_method(self.class, name)
            }
        })
    }

    fn key(&self) -> Option<Val> {
        Some(Val::tuple([
            self.class.into(),
            Val::from(self.numbers.clone()),
        ]))
    }
}

const INSTALLS: &str = "discord.app_commands:AppInstallationType";
const CONTEXTS: &str = "discord.app_commands:AppCommandContext";

pub const NAMES: Names = &[
    (
        CHANNEL_TYPE,
        Native::Class {
            bases: &[],
            make: super::not_made,
        },
    ),
    (
        MESSAGE_TYPE,
        Native::Class {
            bases: &[],
            make: super::not_made,
        },
    ),
    (
        "discord:ChannelType.public_thread",
        Native::Value(|| Named::channel(Kind::PublicThread).into()),
    ),
    (
        "discord:ChannelType.private_thread",
        Native::Value(|| Named::channel(Kind::PrivateThread).into()),
    ),
    (
        "discord:ChannelType.forum",
        Native::Value(|| Named::channel(Kind::Forum).into()),
    ),
    (
        "discord:MessageType.default",
        Native::Value(|| Named::message(0)),
    ),
    (
        "discord:MessageType.reply",
        Native::Value(|| Named::message(19)),
    ),
    (
        "discord:Color",
        Native::Class {
            bases: &[],
            make: |args, _| {
                Box::pin(async move {
                    Ok(Val::object(Color(
                        args.need(0, "value")
                            .ok()
                            .and_then(number_of_color)
                            .unwrap_or(0),
                    )))
                })
            },
        },
    ),
    (
        BUTTON_STYLE,
        Native::Class {
            bases: &[],
            make: super::not_made,
        },
    ),
    style!("primary"),
    style!("secondary"),
    style!("success"),
    style!("danger"),
    style!("link"),
    style!("blurple"),
    style!("grey"),
    style!("gray"),
    style!("green"),
    style!("red"),
    style!("url"),
    color!("blue"),
    color!("dark_grey"),
    color!("gold"),
    color!("green"),
    color!("greyple"),
    color!("orange"),
    color!("purple"),
    color!("red"),
    (
        "discord:Embed",
        Native::Class {
            bases: &[],
            make: new_embed,
        },
    ),
    (
        "discord:File",
        Native::Class {
            bases: &[],
            make: new_file,
        },
    ),
    (
        "discord:AllowedMentions",
        Native::Class {
            bases: &[],
            make: new_mentions,
        },
    ),
    (
        "discord:MessageReference",
        Native::Class {
            bases: &[],
            make: new_reference,
        },
    ),
    (
        "discord:Object",
        Native::Class {
            bases: &[],
            make: new_snowflake,
        },
    ),
    (
        "discord:Permissions",
        Native::Class {
            bases: &[],
            make: new_permissions,
        },
    ),
    (
        "discord.http:Route",
        Native::Class {
            bases: &[],
            make: new_route,
        },
    ),
    (
        INSTALLS,
        Native::Class {
            bases: &[],
            make: |args, _| {
                Box::pin(async move { Ok(Places::make(INSTALLS, &args, &["guild", "user"])) })
            },
        },
    ),
    (
        CONTEXTS,
        Native::Class {
            bases: &[],
            make: |args, _| {
                Box::pin(async move {
                    Ok(Places::make(
                        CONTEXTS,
                        &args,
                        &["guild", "dm_channel", "private_channel"],
                    ))
                })
            },
        },
    ),
];
