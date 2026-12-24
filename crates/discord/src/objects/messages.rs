//! Messages, and what is in them.

use super::{
    all, id_of, key, no_method, not_made, parts::Named, places::whole, reason, same,
    sends::changes, time,
};
use crate::message::{Attachment, Message, Reference, Resolved, Snapshot};
use ferrmes_objects::{Args, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use std::sync::Arc;

pub const NAMES: Names = &[
    (
        "discord:Message",
        Native::Class {
            bases: &["discord:PartialMessage"],
            make: not_made,
        },
    ),
    (
        "discord:PartialMessage",
        Native::Class {
            bases: &[],
            make: not_made,
        },
    ),
    (
        "discord:InteractionMessage",
        Native::Class {
            bases: &["discord:Message"],
            make: not_made,
        },
    ),
    (
        "discord:WebhookMessage",
        Native::Class {
            bases: &["discord:Message"],
            make: not_made,
        },
    ),
    (
        "discord:DeletedReferencedMessage",
        Native::Class {
            bases: &[],
            make: not_made,
        },
    ),
    (
        "discord:MessageSnapshot",
        Native::Class {
            bases: &[],
            make: not_made,
        },
    ),
    (
        "discord:Attachment",
        Native::Class {
            bases: &[],
            make: not_made,
        },
    ),
];

impl Object for Message {
    fn class(&self) -> &'static str {
        if self.is_partial {
            "discord:PartialMessage"
        } else {
            "discord:Message"
        }
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "id" => return Some(self.id.into()),
            "channel" => return Some(same(&self.channel)),
            "guild" => return Some(self.guild.as_ref().map(same).into()),
            "thread" => return Some(self.thread().as_ref().map(same).into()),
            "created_at" => return Some(time(crate::model::made_at(self.id))),
            "jump_url" => {
                let guild = self
                    .guild
                    .as_ref()
                    .map_or_else(|| "@me".to_owned(), |guild| guild.id.to_string());
                return Some(
                    format!(
                        "https://discord.com/channels/{guild}/{}/{}",
                        self.channel.id, self.id
                    )
                    .into(),
                );
            }
            _ if self.is_partial => return None,
            _ => {}
        }
        Some(match name {
            "content" => self.content().into(),
            "clean_content" => self.clean_content().into(),
            "author" => self.author().as_ref().map(Val::from).into(),
            "webhook_id" => self.webhook_id.into(),
            "application_id" => self.application_id.into(),
            "reference" => self.reference.as_ref().map(same).into(),
            "message_snapshots" => all(self.snapshots.iter().cloned()),
            "type" => Named::message(self.data.read(|data| data.kind)),
            "mentions" => self
                .data
                .read(|data| data.mentions.iter().map(Val::from).collect()),
            "role_mentions" => all(self.data.read(|data| data.role_mentions.clone())),
            "mention_everyone" => self.data.read(|data| data.mention_everyone).into(),
            "attachments" => all(self.data.read(|data| data.attachments.clone())),
            "embeds" => all(self.data.read(|data| data.embeds.clone())),
            "pinned" => self.data.read(|data| data.pinned).into(),
            "edited_at" => time(self.data.read(|data| data.edited_at)),
            _ => return None,
        })
    }

    fn set(&self, name: &str, value: Val) -> bool {
        if name != "content" || self.is_partial {
            return false;
        }
        self.data.write(|data| data.content = value.to_text());
        true
    }

    fn has(&self, name: &str) -> bool {
        const METHODS: [&str; 7] = [
            "edit",
            "delete",
            "add_reaction",
            "remove_reaction",
            "create_thread",
            "to_reference",
            "reply",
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
                "edit" => {
                    world.later(async move { Ok(same(&Self::edit(&self, changes(&args)?).await?)) })
                }
                "delete" => world.later(async move {
                    Self::delete(&self).await?;
                    Ok(Val::None)
                }),
                "add_reaction" => world.later(async move {
                    Self::add_reaction(&self, &args.need(0, "emoji")?.to_text()).await?;
                    Ok(Val::None)
                }),
                "remove_reaction" => world.later(async move {
                    let member = id_of(args.need(1, "member")?)?;
                    Self::remove_reaction(&self, &args.need(0, "emoji")?.to_text(), member).await?;
                    Ok(Val::None)
                }),
                "create_thread" => world.later(async move {
                    let title = args.need(usize::MAX, "name")?.to_text();
                    let (archive, slowmode) = (
                        whole(&args, "auto_archive_duration"),
                        whole(&args, "slowmode_delay"),
                    );
                    Ok(same(
                        &Self::create_thread(
                            &self,
                            &title,
                            archive,
                            slowmode,
                            reason(&args).as_deref(),
                        )
                        .await?,
                    ))
                }),
                "reply" => world.later(async move {
                    let mut draft = super::message(&args)?;
                    draft.reply = Some(self.to_reply(None));
                    Ok(same(&self.channel.send(draft).await?))
                }),
                "to_reference" => Val::object(self.to_reply(Some(
                    super::given(&args, "fail_if_not_exists").is_none_or(Val::is_true),
                ))),
                _ => return no_method(self.class(), name),
            })
        })
    }

    fn repr(&self) -> Option<String> {
        Some(format!(
            "<{} id={} channel={}>",
            self.class().trim_start_matches("discord:"),
            self.id,
            self.channel.id
        ))
    }

    fn key(&self) -> Option<Val> {
        Some(key("message", self.id))
    }
}

impl Object for Reference {
    fn class(&self) -> &'static str {
        "discord:MessageReference"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "message_id" => self.message_id.into(),
            "channel_id" => self.channel_id.into(),
            "guild_id" => self.guild_id.into(),
            "resolved" => match &self.resolved {
                Resolved::Unknown => Val::None,
                Resolved::Deleted => Val::object(Deleted {
                    message: self.message_id,
                    channel: self.channel_id,
                }),
                Resolved::Message(message) => same(message),
            },
            "cached_message" => match &self.resolved {
                Resolved::Message(message) => same(message),
                Resolved::Unknown | Resolved::Deleted => Val::None,
            },
            _ => return None,
        })
    }
}

/// `DeletedReferencedMessage`: a message that is gone.
struct Deleted {
    message: Option<u64>,
    channel: u64,
}

impl Object for Deleted {
    fn class(&self) -> &'static str {
        "discord:DeletedReferencedMessage"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "id" => Some(self.message.into()),
            "channel_id" => Some(self.channel.into()),
            _ => None,
        }
    }
}

impl Object for Snapshot {
    fn class(&self) -> &'static str {
        "discord:MessageSnapshot"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "content" => Some(self.content.as_str().into()),
            "attachments" => Some(all(self.attachments.iter().cloned())),
            "embeds" => Some(all(self.embeds.iter().cloned())),
            "created_at" => Some(time(self.created_at)),
            _ => None,
        }
    }
}

impl Object for Attachment {
    fn class(&self) -> &'static str {
        "discord:Attachment"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "id" => self.id.into(),
            "filename" => self.name.as_str().into(),
            "size" => self.size.into(),
            "url" => self.url.as_str().into(),
            "content_type" => self.content_type.as_deref().into(),
            "description" => self.description.as_deref().into(),
            "duration" => self.duration.into(),
            "waveform" => self.waveform.as_deref().into(),
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        ["read", "is_voice_message"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "read" => {
                    Ok(world.later(async move { Ok(Self::read(&self).await?.to_vec().into()) }))
                }
                "is_voice_message" => Ok(Self::is_voice_message(&self).into()),
                _ => no_method("Attachment", name),
            }
        })
    }

    fn text(&self) -> Option<String> {
        Some(self.url.clone())
    }

    fn key(&self) -> Option<Val> {
        Some(key("attachment", self.id))
    }
}
