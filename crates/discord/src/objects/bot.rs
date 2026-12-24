//! The bot itself, its list of commands, and its connections.

use super::{all, id_of, no_method, not_made, parts::Places, same, slash::Adder};
use crate::{
    client::{Core, Happened, Listener, Settings, intents},
    commands::{Command, Tree},
    gateway::Link,
    http::Route,
    model::Cell,
    net::{Body, Part},
    send::AllowedMentions,
};
use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use rustix::time::{ClockId, clock_gettime};
use serde_json::Value;
use std::{sync::Arc, time::Duration};

pub const NAMES: Names = &[
    (
        "discord.ext.commands:Bot",
        Native::Class {
            bases: &["discord:Client"],
            make: new_bot,
        },
    ),
    (
        "discord:Client",
        Native::Class {
            bases: &[],
            make: new_bot,
        },
    ),
    (
        "discord:Intents.default",
        Native::Function(|_, _| {
            Box::pin(async { Ok(Val::object(Intents(Cell::new(intents::DEFAULT)))) })
        }),
    ),
    (
        "discord:Intents",
        Native::Class {
            bases: &[],
            make: |_, _| Box::pin(async { Ok(Val::object(Intents(Cell::new(0)))) }),
        },
    ),
    // The places of the classes in the Python library.
    ("discord.flags:Intents", Native::Same("discord:Intents")),
    ("discord.message:Message", Native::Same("discord:Message")),
    // The codec for sound is in the Rust client itself.
    (
        "discord:opus.is_loaded",
        Native::Function(|_, _| Box::pin(async { Ok(true.into()) })),
    ),
    (
        "discord.opus:is_loaded",
        Native::Same("discord:opus.is_loaded"),
    ),
    (
        "discord:AppInfo",
        Native::Class {
            bases: &[],
            make: not_made,
        },
    ),
    (
        "discord.app_commands:CommandTree",
        Native::Class {
            bases: &[],
            make: not_made,
        },
    ),
    (
        "discord.http:HTTPClient",
        Native::Class {
            bases: &[],
            make: not_made,
        },
    ),
    (
        "discord.gateway:DiscordWebSocket",
        Native::Class {
            bases: &[],
            make: not_made,
        },
    ),
];

/// What the bot wants to hear: each name is one bit.
struct Intents(Cell<u64>);

impl Intents {
    fn bits(name: &str) -> Option<u64> {
        Some(match name {
            "guilds" => intents::GUILDS,
            "members" => intents::MEMBERS,
            "voice_states" => intents::VOICE_STATES,
            "presences" => intents::PRESENCES,
            "guild_messages" => intents::GUILD_MESSAGES,
            "dm_messages" => intents::DM_MESSAGES,
            "messages" => intents::GUILD_MESSAGES | intents::DM_MESSAGES,
            "message_content" => intents::MESSAGE_CONTENT,
            _ => return None,
        })
    }
}

impl Object for Intents {
    fn class(&self) -> &'static str {
        "discord:Intents"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let all = self.0.get();
        if name == "value" {
            return Some(all.into());
        }
        Self::bits(name).map(|bits| (all & bits == bits).into())
    }

    fn set(&self, name: &str, value: Val) -> bool {
        let Some(bits) = Self::bits(name) else {
            return false;
        };
        self.0.write(|all| {
            if value.is_true() {
                *all |= bits;
            } else {
                *all &= !bits;
            }
        });
        true
    }
}

fn new_bot(args: Args, _: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move {
        let wrong = || Error::new("builtins:TypeError", "intents parameter must be Intent");
        let wanted = args
            .need(usize::MAX, "intents")?
            .as_object::<Intents>()
            .ok_or_else(wrong)?;
        let mut settings = Settings {
            intents: wanted.0.get(),
            ..Settings::default()
        };
        settings.allowed_mentions = args
            .named("allowed_mentions")
            .and_then(Val::as_object::<AllowedMentions>)
            .map(|rules| AllowedMentions::clone(&rules));
        settings.http.proxy = args.named("proxy").map(Val::to_text);
        Ok(Val::Object(Core::new(settings)?))
    })
}

impl Happened {
    /// The arguments of the function that `discord.py` calls for it.
    fn args(&self) -> Args {
        Args::new(match self {
            Self::Connected | Self::Ready | Self::Resumed | Self::Disconnected => vec![],
            Self::Heard(name) => vec![name.as_str().into()],
            Self::Message(message) | Self::MessageDeleted(message) => vec![same(message)],
            Self::MessageEdited(before, after) => vec![same(before), same(after)],
            Self::ThreadCreated(thread)
            | Self::ThreadJoined(thread)
            | Self::ThreadDeleted(thread) => vec![same(thread)],
            Self::ThreadData(data) => vec![Val::object(RawThread(data.clone()))],
            Self::ThreadChanged(before, after) => vec![same(before), same(after)],
            Self::Voice(member, before, after) => vec![same(member), same(before), same(after)],
            Self::Interaction(interaction) => vec![same(interaction)],
            Self::GuildJoined(guild) | Self::GuildAvailable(guild) | Self::GuildRemoved(guild) => {
                vec![same(guild)]
            }
        })
    }
}

/// `RawThreadUpdateEvent`
struct RawThread(Value);

impl Object for RawThread {
    fn class(&self) -> &'static str {
        "discord:RawThreadUpdateEvent"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let id = |key| crate::model::id_in(&self.0, key);
        match name {
            "thread_id" => Some(id("id").into()),
            "guild_id" => Some(id("guild_id").into()),
            "parent_id" => Some(id("parent_id").into()),
            "data" => Some(Val::from_json(self.0.clone())),
            _ => None,
        }
    }
}

/// A function of the gateway as the listener for an event.
fn listener(function: Val, world: &World) -> Listener {
    let world = world.clone();
    Arc::new(move |what| {
        let (function, world) = (function.clone(), world.clone());
        Box::pin(async move { world.run(&function, what.args()).await.map(drop) })
    })
}

impl Object for Core {
    fn class(&self) -> &'static str {
        "discord.ext.commands:Bot"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let me = || self.me.upgrade();
        Some(match name {
            "user" => self.own_user().as_ref().map(same).into(),
            "guilds" => all(self.guilds()),
            "http" => Val::object(Requests(me()?)),
            "tree" => same(&self.tree),
            "latency" => self.latency().into(),
            "ws" => self.link().map(|link| Val::object(Line(link))).into(),
            "application_id" => self.application_id().into(),
            "application" => self
                .application()
                .map(|about| Val::object(About(about)))
                .into(),
            "intents" => Val::object(Intents(Cell::new(self.intents()))),
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        const METHODS: [&str; 11] = [
            "event",
            "is_ready",
            "is_closed",
            "close",
            "start",
            "get_channel",
            "fetch_channel",
            "get_guild",
            "application_info",
            "add_listener",
            "wait_until_ready",
        ];
        METHODS.contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "is_ready" => Self::is_ready(&self).into(),
                "is_closed" => Self::is_closed(&self).into(),
                "get_channel" => self
                    .channel(id_of(args.need(0, "id")?)?)
                    .as_ref()
                    .map(same)
                    .into(),
                "get_guild" => self
                    .guild(id_of(args.need(0, "id")?)?)
                    .as_ref()
                    .map(same)
                    .into(),
                "fetch_channel" => {
                    let id = id_of(args.need(0, "channel_id")?)?;
                    world.later(async move { Ok(same(&Self::fetch_channel(&self, id).await?)) })
                }
                "application_info" => world.later(async move {
                    Ok(Val::object(About(Self::application_info(&self).await?)))
                }),
                "close" => world.later(async move {
                    Self::close(&self).await;
                    Ok(Val::None)
                }),
                "start" => {
                    let token = args.text(0, "token")?.to_owned();
                    world.later(async move {
                        Self::start(&self, &token).await?;
                        Ok(Val::None)
                    })
                }
                "wait_until_ready" => world.later(async move {
                    self.until_ready().await;
                    Ok(Val::None)
                }),
                // `@client.event`: the name of the function is the name of the event.
                "event" => {
                    let function = args.need(0, "coro")?.clone();
                    let name = world.get(&function, "__name__").await?.to_text();
                    self.listen(
                        name.strip_prefix("on_").unwrap_or(&name),
                        listener(function.clone(), world),
                    );
                    function
                }
                "add_listener" => {
                    let event = args.text(1, "name")?;
                    self.listen(
                        event.strip_prefix("on_").unwrap_or(event),
                        listener(args.need(0, "func")?.clone(), world),
                    );
                    Val::None
                }
                _ => return no_method("Bot", name),
            })
        })
    }
}

/// `client.http`
struct Requests(Arc<Core>);

/// The dictionaries of a form, as Hermes gives them to `request`.
fn form(value: &Val) -> Result<Body> {
    let wrong = || Error::new("builtins:TypeError", "form is a list of dictionaries");
    let Val::List(fields) = value else {
        return Err(wrong());
    };
    let part = |field: &Val| {
        let Val::Dict(field) = field else {
            return Err(wrong());
        };
        let text = |name| {
            field
                .get(name)
                .filter(|value| !value.is_none())
                .map(|value| value.to_text())
        };
        let value = field.get("value").ok_or_else(wrong)?;
        let data = value
            .bytes()
            .map_or_else(|| value.to_text().into(), |bytes| bytes.to_vec().into());
        Ok(Part {
            name: text("name").ok_or_else(wrong)?,
            file_name: text("filename"),
            content_type: text("content_type"),
            data,
        })
    };
    let fields = fields.items();
    Ok(Body::Form(fields.iter().map(part).collect::<Result<_>>()?))
}

impl Object for Requests {
    fn class(&self) -> &'static str {
        "discord.http:HTTPClient"
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "max_ratelimit_timeout").then(|| self.0.http.longest_wait().into())
    }

    fn set(&self, name: &str, value: Val) -> bool {
        let is_known = name == "max_ratelimit_timeout";
        if is_known {
            self.0.http.set_longest_wait(value.number());
        }
        is_known
    }

    fn has(&self, name: &str) -> bool {
        const METHODS: [&str; 5] = [
            "request",
            "get_global_commands",
            "upsert_global_command",
            "edit_global_command",
            "delete_global_command",
        ];
        METHODS.contains(&name)
    }

    fn key(&self) -> Option<Val> {
        Some(Val::tuple([
            "http".into(),
            (Arc::as_ptr(&self.0) as usize).into(),
        ]))
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let core = Arc::clone(&self.0);
            let text = |place, name| args.need(place, name).map(Val::to_text);
            let payload =
                |place| -> Result<Option<Value>> { Ok(args.need(place, "payload")?.to_json()) };
            let (method, command, body) = match name {
                "request" => {
                    let way = args.need(0, "route")?.as_object::<Route>();
                    let way =
                        way.ok_or_else(|| Error::new("builtins:TypeError", "route is no Route"))?;
                    let body = match (args.named("form"), args.named("json")) {
                        (Some(fields), _) => form(fields)?,
                        (None, Some(value)) => Body::Json(value.to_json().unwrap_or_default()),
                        (None, None) => Body::Empty,
                    };
                    return Ok(world.later(async move {
                        Ok(Val::from_json(
                            core.http.request(&way, &body, "", None).await?,
                        ))
                    }));
                }
                "get_global_commands" => {
                    let application = id_of(args.need(0, "application_id")?)?;
                    return Ok(world.later(async move {
                        Ok(Val::from_json(core.global_commands(application).await?))
                    }));
                }
                "upsert_global_command" => ("POST", None, payload(1)?),
                "edit_global_command" => ("PATCH", Some(text(1, "command_id")?), payload(2)?),
                "delete_global_command" => ("DELETE", Some(text(1, "command_id")?), None),
                _ => return no_method("HTTPClient", name),
            };
            let application = text(0, "application_id")?;
            Ok(world.later(async move {
                Ok(Val::from_json(
                    core.change_command(method, &application, command.as_deref(), body)
                        .await?,
                ))
            }))
        })
    }
}

/// `client.ws`: the live connection.
struct Line(Arc<Link>);

/// `time.perf_counter()` of Python for a moment of this program.
pub(super) fn counter(at: tokio::time::Instant) -> f64 {
    let now = clock_gettime(ClockId::Monotonic);
    let now = Duration::try_from(now).unwrap_or_default();
    now.saturating_sub(at.elapsed()).as_secs_f64()
}

impl Object for Line {
    fn class(&self) -> &'static str {
        "discord.gateway:DiscordWebSocket"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "open" => Some(self.0.is_open().into()),
            "latency" => Some(
                self.0
                    .latency()
                    .map_or(f64::INFINITY, |time| time.as_secs_f64())
                    .into(),
            ),
            "_keep_alive" => Some(if self.0.is_alive() {
                Val::object(Heart(Arc::clone(&self.0)))
            } else {
                Val::None
            }),
            _ => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        ["abort", "close"].contains(&name)
    }

    fn key(&self) -> Option<Val> {
        Some(Val::tuple([
            "ws".into(),
            (Arc::as_ptr(&self.0) as usize).into(),
        ]))
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                // Drops the connection without a word, as Hermes does with the socket below `aiohttp`.
                "abort" => {
                    self.0.abort();
                    Ok(true.into())
                }
                "close" => {
                    let code = args
                        .get(0, "code")
                        .and_then(Val::int)
                        .and_then(|code| u16::try_from(code).ok())
                        .unwrap_or(4000);
                    Ok(world.later(async move {
                        self.0.close(code).await;
                        Ok(Val::None)
                    }))
                }
                _ => no_method("DiscordWebSocket", name),
            }
        })
    }
}

/// The heartbeat of the live connection.
struct Heart(Arc<Link>);

impl Object for Heart {
    fn class(&self) -> &'static str {
        "discord.gateway:KeepAliveHandler"
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "_last_ack").then(|| counter(self.0.last_answer()).into())
    }
}

/// `discord.AppInfo`
struct About(Value);

impl Object for About {
    fn class(&self) -> &'static str {
        "discord:AppInfo"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let place = |number: &str| {
            let place = &self.0["integration_types_config"][number];
            Some(if place.is_object() {
                Val::object(Place(place.clone()))
            } else {
                Val::None
            })
        };
        match name {
            "id" => Some(crate::model::id_in(&self.0, "id").into()),
            "name" | "description" => Some(Val::from_json(self.0[name].clone())),
            "guild_integration_config" => place("0"),
            "user_integration_config" => place("1"),
            _ => None,
        }
    }
}

/// `IntegrationTypeConfig`
struct Place(Value);

impl Object for Place {
    fn class(&self) -> &'static str {
        "discord:IntegrationTypeConfig"
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "oauth2_install_params").then(|| Val::from_json(self.0[name].clone()))
    }
}

impl Object for Tree {
    fn class(&self) -> &'static str {
        "discord.app_commands:CommandTree"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let numbers = |places: &Cell<Option<Vec<u8>>>| {
            Some(
                places
                    .get()
                    .map_or(Val::None, |places| places.into_iter().collect()),
            )
        };
        match name {
            "allowed_installs" => numbers(&self.installs),
            "allowed_contexts" => numbers(&self.contexts),
            _ => None,
        }
    }

    fn set(&self, name: &str, value: Val) -> bool {
        let numbers = value
            .as_object::<Places>()
            .map(|places| places.numbers.clone());
        match name {
            "allowed_installs" => self.installs.write(|installs| *installs = numbers),
            "allowed_contexts" => self.contexts.write(|contexts| *contexts = numbers),
            _ => return false,
        }
        true
    }

    fn has(&self, name: &str) -> bool {
        ["get_commands", "add_command", "command", "sync"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "get_commands" => Ok(all(self.commands())),
                "command" => Ok(Val::object(Adder { tree: self, args })),
                "add_command" => {
                    let command = args.need(0, "command")?.as_object::<Command>();
                    self.add(command.ok_or_else(|| {
                        Error::new("builtins:TypeError", "Expected an application command")
                    })?)?;
                    Ok(Val::None)
                }
                "sync" => Ok(world.later(async move {
                    let core = self.core().ok_or_else(crate::message::closed)?;
                    let commands = Self::sync(&self, &core).await?;
                    Ok(commands
                        .as_array()
                        .into_iter()
                        .flatten()
                        .cloned()
                        .map(Val::from_json)
                        .collect())
                })),
                _ => no_method("CommandTree", name),
            }
        })
    }
}

impl Object for Command {
    fn class(&self) -> &'static str {
        "discord.app_commands:Command"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "name" => Some(self.name.as_str().into()),
            "description" => Some(self.description.as_str().into()),
            "default_permissions" => Some(
                self.needed_rights
                    .get()
                    .map(|bits| Val::object(super::parts::Permissions(bits)))
                    .into(),
            ),
            _ => None,
        }
    }

    fn set(&self, name: &str, value: Val) -> bool {
        let is_known = name == "default_permissions";
        if is_known {
            let bits = value
                .as_object::<super::parts::Permissions>()
                .map(|rights| rights.0);
            self.needed_rights.write(|needed| *needed = bits);
        }
        is_known
    }

    fn has(&self, name: &str) -> bool {
        name == "to_dict"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "to_dict" {
                return no_method("Command", name);
            }
            let tree = args.need(0, "tree")?.as_object::<Tree>();
            let tree =
                tree.ok_or_else(|| Error::new("builtins:TypeError", "tree is no CommandTree"))?;
            Ok(Val::from_json(self.to_json(&tree)))
        })
    }
}
