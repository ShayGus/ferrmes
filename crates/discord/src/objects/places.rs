//! Servers, channels and threads.

use super::{all, draft, given, id_of, key, no_method, not_made, parts::Named, reason, same, time};
use crate::{
    message::{Archive, History, Message, NewThread, Range},
    model::{Channel, Guild, Kind, made_at},
};
use chrono::{DateTime as Exact, Utc};
use ferrmes_objects::{Args, DateTime, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::json;
use std::sync::Arc;
use tokio::sync::Mutex;

const MESSAGEABLE: &str = "discord.abc:Messageable";
const OF_GUILD: &str = "discord.abc:GuildChannel";

pub const NAMES: Names = &[
    (
        MESSAGEABLE,
        Native::Class {
            bases: &[],
            make: not_made,
        },
    ),
    (
        OF_GUILD,
        Native::Class {
            bases: &[],
            make: not_made,
        },
    ),
    (
        "discord:TextChannel",
        Native::Class {
            bases: &[MESSAGEABLE, OF_GUILD],
            make: not_made,
        },
    ),
    (
        "discord:VoiceChannel",
        Native::Class {
            bases: &[MESSAGEABLE, OF_GUILD],
            make: not_made,
        },
    ),
    (
        "discord:StageChannel",
        Native::Class {
            bases: &[MESSAGEABLE, OF_GUILD],
            make: not_made,
        },
    ),
    (
        "discord:CategoryChannel",
        Native::Class {
            bases: &[OF_GUILD],
            make: not_made,
        },
    ),
    (
        "discord:ForumChannel",
        Native::Class {
            bases: &[OF_GUILD],
            make: not_made,
        },
    ),
    (
        "discord:DMChannel",
        Native::Class {
            bases: &[MESSAGEABLE],
            make: not_made,
        },
    ),
    (
        "discord:GroupChannel",
        Native::Class {
            bases: &[MESSAGEABLE],
            make: not_made,
        },
    ),
    (
        "discord:PartialMessageable",
        Native::Class {
            bases: &[MESSAGEABLE],
            make: not_made,
        },
    ),
    (
        "discord:Thread",
        Native::Class {
            bases: &[MESSAGEABLE],
            make: not_made,
        },
    ),
    (
        "discord:Guild",
        Native::Class {
            bases: &[],
            make: not_made,
        },
    ),
];

impl Object for Guild {
    fn class(&self) -> &'static str {
        "discord:Guild"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "id" => self.id.into(),
            "name" => self.name().into(),
            "owner_id" => self.data.read(|guild| guild.owner_id).into(),
            "member_count" => self.data.read(|guild| guild.member_count).into(),
            "members" => all(self.members()),
            "roles" => all(self
                .data
                .read(|guild| guild.roles.values().cloned().collect::<Vec<_>>())),
            "text_channels" => all(self.text_channels()),
            "forums" => all(self.forums()),
            "threads" => all(self.threads()),
            "channels" => all(self
                .data
                .read(|guild| guild.channels.values().cloned().collect::<Vec<_>>())),
            "filesize_limit" => self.file_limit().into(),
            "me" => {
                let own = self.core().and_then(|core| core.own_id());
                own.and_then(|id| self.member(id)).as_ref().map(same).into()
            }
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        [
            "get_member",
            "fetch_member",
            "fetch_members",
            "get_channel",
            "get_thread",
            "get_role",
        ]
        .contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "get_member" => self
                    .member(id_of(args.need(0, "user_id")?)?)
                    .as_ref()
                    .map(same)
                    .into(),
                "get_channel" => self
                    .channel(id_of(args.need(0, "channel_id")?)?)
                    .as_ref()
                    .map(same)
                    .into(),
                "get_thread" => self
                    .thread(id_of(args.need(0, "thread_id")?)?)
                    .as_ref()
                    .map(same)
                    .into(),
                "get_role" => self
                    .role(id_of(args.need(0, "role_id")?)?)
                    .as_ref()
                    .map(same)
                    .into(),
                "fetch_member" => {
                    let id = id_of(args.need(0, "member_id")?)?;
                    world.later(async move { Ok(same(&self.fetch_member(id).await?)) })
                }
                "fetch_members" => {
                    let limit = args.named("limit").or(args.items.first());
                    let left = if given(&args, "limit").is_some_and(Val::is_none) {
                        None
                    } else {
                        Some(count(limit).unwrap_or(1000))
                    };
                    let after = args.get(1, "after").map(id_of).transpose()?;
                    let walk = Walk::Members {
                        guild: self,
                        left,
                        after,
                        page: Vec::new().into_iter(),
                        is_last: false,
                    };
                    Val::object(Pages(Mutex::new(walk)))
                }
                _ => return no_method("Guild", name),
            })
        })
    }

    fn text(&self) -> Option<String> {
        Some(self.name())
    }

    fn key(&self) -> Option<Val> {
        Some(key("guild", self.id))
    }
}

/// A number of things. `None` is no limit.
fn count(value: Option<&Val>) -> Option<usize> {
    value
        .and_then(Val::int)
        .and_then(|count| usize::try_from(count).ok())
}

/// An `async` iterator over pages of Discord.
struct Pages(Mutex<Walk>);

enum Walk {
    Messages(History),
    Threads(Archive),
    Members {
        guild: Arc<Guild>,
        left: Option<usize>,
        after: Option<u64>,
        page: std::vec::IntoIter<Arc<crate::model::Member>>,
        is_last: bool,
    },
}

impl Walk {
    async fn next(&mut self) -> Result<Option<Val>> {
        match self {
            Self::Messages(history) => Ok(history.next().await?.as_ref().map(same)),
            Self::Threads(archive) => Ok(archive.next().await?.as_ref().map(same)),
            Self::Members {
                guild,
                left,
                after,
                page,
                is_last,
            } => loop {
                if let Some(member) = page.next() {
                    return Ok(Some(same(&member)));
                }
                let most = left.map_or(1000, |left| left.min(1000));
                if *is_last || most == 0 {
                    return Ok(None);
                }
                let found = guild.fetch_members(most, *after).await?;
                *is_last = found.len() < 1000;
                *left = left.map(|left| left - most);
                *after = found.first().map(|member| member.user.id);
                *page = found.into_iter();
            },
        }
    }
}

impl Object for Pages {
    fn class(&self) -> &'static str {
        "builtins:async_generator"
    }

    fn has(&self, name: &str) -> bool {
        ["__aiter__", "__anext__", "aclose"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "__aiter__" => Val::Object(self),
                "__anext__" => world.later(async move {
                    let next = self.0.lock().await.next().await?;
                    next.ok_or_else(|| Error::with_args("builtins:StopAsyncIteration", Vec::new()))
                }),
                "aclose" => world.later(async { Ok(Val::None) }),
                _ => return no_method("async_generator", name),
            })
        })
    }
}

/// The side of a time or of a message in the history: `before=` and `after=`.
fn side(args: &Args, name: &str, is_after: bool) -> Result<Option<u64>> {
    let Some(value) = args.named(name) else {
        return Ok(None);
    };
    let Some(at) = value.as_object::<DateTime>() else {
        return id_of(value).map(Some);
    };
    let at = Exact::<Utc>::from_naive_utc_and_offset(at.in_utc(), Utc);
    let millis = u64::try_from(at.timestamp_millis() - crate::EPOCH).unwrap_or(0);
    Ok(Some(
        (millis << 22) + if is_after { (1 << 22) - 1 } else { 0 },
    ))
}

impl Channel {
    /// The names that only some kinds of channels have.
    fn own_field(&self, name: &str) -> Option<Val> {
        let kind = self.kind();
        let data = |read: fn(&crate::model::ChannelData) -> Val| Some(self.data.read(read));
        if kind.is_thread() {
            let thread = |read: fn(&crate::model::ThreadData) -> Val| {
                self.data.read(|data| data.thread.as_ref().map(read))
            };
            return match name {
                "parent" => Some(self.parent().as_ref().map(same).into()),
                "parent_id" => data(|data| data.parent_id.into()),
                "owner_id" => thread(|thread| thread.owner_id.into()),
                "archived" => thread(|thread| thread.archived.into()),
                "locked" => thread(|thread| thread.locked.into()),
                "auto_archive_duration" => thread(|thread| thread.auto_archive_duration.into()),
                "archive_timestamp" => thread(|thread| time(thread.archive_timestamp)),
                "message_count" => thread(|thread| thread.message_count.into()),
                _ => None,
            };
        }
        match (name, kind) {
            ("recipient", Kind::Direct) => Some(self.recipient().map(same).into()),
            ("recipients", Kind::Direct | Kind::Group) => Some(all(self.recipients.clone())),
            ("topic", Kind::Text | Kind::News | Kind::Forum | Kind::Media | Kind::Stage) => {
                data(|data| data.topic.as_deref().into())
            }
            ("threads", Kind::Text | Kind::News | Kind::Forum | Kind::Media) => {
                Some(all(self.threads()))
            }
            ("members", Kind::Voice | Kind::Stage) => Some(all(self.voice_members())),
            ("category_id", _) if self.guild_id.is_some() => data(|data| data.parent_id.into()),
            ("category", _) if self.guild_id.is_some() => {
                Some(self.parent().as_ref().map(same).into())
            }
            _ => None,
        }
    }
}

impl Object for Channel {
    fn class(&self) -> &'static str {
        self.kind().class()
    }

    fn get(&self, name: &str) -> Option<Val> {
        let kind = self.kind();
        match name {
            "id" => Some(self.id.into()),
            // A chat with one person has no name.
            "name" if matches!(kind, Kind::Direct | Kind::Partial) => None,
            "name" => Some(self.name().into()),
            "guild" => Some(self.guild().as_ref().map(same).into()),
            "guild_id" if kind == Kind::Partial => Some(self.guild_id.into()),
            "type" => Some(Named::channel(kind).into()),
            "mention" => Some(format!("<#{}>", self.id).into()),
            "created_at" => Some(time(made_at(self.id))),
            _ => self.own_field(name),
        }
    }

    fn has(&self, name: &str) -> bool {
        match name {
            "send" | "history" | "get_partial_message" | "fetch_message" => {
                !matches!(self.kind(), Kind::Forum | Kind::Media | Kind::Category)
            }
            "create_thread" | "archived_threads" => matches!(
                self.kind(),
                Kind::Text | Kind::News | Kind::Forum | Kind::Media
            ),
            "edit" => self.guild_id.is_some() && self.kind() != Kind::Partial,
            "connect" => matches!(self.kind(), Kind::Voice | Kind::Stage),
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
                return no_method(self.class(), name);
            }
            Ok(match name {
                "send" => {
                    world.later(async move { Ok(same(&self.send(super::message(&args)?).await?)) })
                }
                "history" => {
                    let limit = if given(&args, "limit").is_some_and(Val::is_none) {
                        None
                    } else {
                        Some(count(args.named("limit")).unwrap_or(100))
                    };
                    let range = Range {
                        limit,
                        before: side(&args, "before", false)?,
                        after: side(&args, "after", true)?,
                        oldest_first: args.named("oldest_first").map(Val::is_true),
                    };
                    Val::object(Pages(Mutex::new(Walk::Messages(History::new(
                        &self, range,
                    )))))
                }
                "archived_threads" => {
                    let limit = if given(&args, "limit").is_some_and(Val::is_none) {
                        None
                    } else {
                        Some(count(args.named("limit")).unwrap_or(100))
                    };
                    Val::object(Pages(Mutex::new(Walk::Threads(Archive::new(&self, limit)))))
                }
                "get_partial_message" => same(&Message::partial(
                    &self,
                    id_of(args.need(0, "message_id")?)?,
                )),
                "fetch_message" => {
                    let id = id_of(args.need(0, "id")?)?;
                    world.later(async move { Ok(same(&self.fetch_message(id).await?)) })
                }
                "connect" => super::voice::connect(self, world),
                "create_thread" => world.later(async move { self.new_thread(&args).await }),
                "edit" => world.later(async move {
                    let mut changes = json!({});
                    for (name, value) in args.named.iter().filter(|(name, _)| name != "reason") {
                        changes[name] = value.to_json().unwrap_or_default();
                    }
                    Ok(same(&self.edit(changes, reason(&args).as_deref()).await?))
                }),
                _ => return no_method(self.class(), name),
            })
        })
    }

    fn text(&self) -> Option<String> {
        match self.kind() {
            Kind::Direct => Some(self.recipient().map_or_else(
                || "Direct Message with Unknown User".to_owned(),
                |user| format!("Direct Message with {}", user.tag()),
            )),
            _ => self.name(),
        }
    }

    fn key(&self) -> Option<Val> {
        Some(key("channel", self.id))
    }
}

impl Channel {
    async fn new_thread(self: &Arc<Self>, args: &Args) -> Result {
        let is_forum = matches!(self.kind(), Kind::Forum | Kind::Media);
        let new = NewThread {
            name: args.need(usize::MAX, "name")?.to_text(),
            archive_after: whole(args, "auto_archive_duration"),
            slowmode: whole(args, "slowmode_delay"),
            kind: args.named("type").and_then(|kind| match kind {
                Val::Object(kind) => i64::try_from(kind.get("value")?.int()?).ok(),
                kind => i64::try_from(kind.int()?).ok(),
            }),
            reason: reason(args),
        };
        if is_forum {
            let (thread, message) = self.create_thread(new, Some(draft(args)?)).await?;
            return Ok(Val::object(Started { thread, message }));
        }
        if let Some(message) = args.named("message") {
            let message = Message::partial(self, id_of(message)?);
            return Ok(same(
                &message
                    .create_thread(
                        &new.name,
                        new.archive_after,
                        new.slowmode,
                        new.reason.as_deref(),
                    )
                    .await?,
            ));
        }
        Ok(same(&self.create_thread(new, None).await?.0))
    }
}

pub(super) fn whole(args: &Args, name: &str) -> Option<i64> {
    args.named(name)
        .and_then(Val::int)
        .and_then(|number| i64::try_from(number).ok())
}

/// `ThreadWithMessage`, a pair with names.
struct Started {
    thread: Arc<Channel>,
    message: Option<Arc<Message>>,
}

impl Object for Started {
    fn class(&self) -> &'static str {
        "discord.channel:ThreadWithMessage"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "thread" => Some(same(&self.thread)),
            "message" => Some(self.message.as_ref().map(same).into()),
            _ => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        ["__getitem__", "__len__"].contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match (name, args.items.first().and_then(Val::int)) {
                ("__len__", _) => Ok(2.into()),
                ("__getitem__", Some(0 | -2)) => Ok(same(&self.thread)),
                ("__getitem__", Some(1 | -1)) => Ok(self.message.as_ref().map(same).into()),
                ("__getitem__", _) => Err(Error::new(
                    "builtins:IndexError",
                    "tuple index out of range",
                )),
                _ => no_method("ThreadWithMessage", name),
            }
        })
    }
}
