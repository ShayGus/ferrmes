//! Used buttons, forms and commands, and their answers.

use super::{changes, draft, given, no_method, not_made, same};
use crate::{interaction::Interaction, objects::sends::view_of, ui::View};
use ferrmes_objects::{Args, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::Value;
use std::sync::Arc;

pub const NAMES: Names = &[
    (
        "discord:Interaction",
        Native::Class {
            bases: &[],
            make: not_made,
        },
    ),
    (
        "discord:InteractionResponse",
        Native::Class {
            bases: &[],
            make: not_made,
        },
    ),
    (
        "discord:Webhook",
        Native::Class {
            bases: &[],
            make: not_made,
        },
    ),
    (
        "discord.ui:View",
        Native::Class {
            bases: &[],
            make: not_made,
        },
    ),
];

impl Object for Interaction {
    fn class(&self) -> &'static str {
        "discord:Interaction"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "id" => self.id.into(),
            "user" => self.user.as_ref().map(Val::from).into(),
            "channel" => self.channel.as_ref().map(same).into(),
            "channel_id" => self.channel.as_ref().map(|channel| channel.id).into(),
            "guild" => self.guild.as_ref().map(same).into(),
            "guild_id" => self.guild_id.into(),
            "message" => self.message.as_ref().map(same).into(),
            "application_id" => self.application_id.into(),
            "response" => Val::object(Answers(self.me.upgrade()?)),
            "followup" => Val::object(Later(self.me.upgrade()?)),
            "data" => match &self.data {
                Value::Null => Val::None,
                data => Val::from_json(data.clone()),
            },
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        ["edit_original_response", "delete_original_response"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "edit_original_response" => {
                    world.later(
                        async move { Ok(same(&self.edit_answer(changes(&args)?, None).await?)) },
                    )
                }
                "delete_original_response" => world.later(async move {
                    self.delete_answer(None).await?;
                    Ok(Val::None)
                }),
                _ => return no_method("Interaction", name),
            })
        })
    }

    fn key(&self) -> Option<Val> {
        Some(super::key("interaction", self.id))
    }
}

/// `interaction.response`
struct Answers(Arc<Interaction>);

impl Object for Answers {
    fn class(&self) -> &'static str {
        "discord:InteractionResponse"
    }

    fn has(&self, name: &str) -> bool {
        [
            "is_done",
            "defer",
            "send_message",
            "edit_message",
            "send_modal",
        ]
        .contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        let used = Arc::clone(&self.0);
        let is = move |args: &Args, name| given(args, name).is_some_and(Val::is_true);
        Box::pin(async move {
            Ok(match name {
                "is_done" => used.is_answered().into(),
                "defer" => world.later(async move {
                    used.defer(is(&args, "ephemeral"), is(&args, "thinking"))
                        .await?;
                    Ok(Val::None)
                }),
                "send_message" => world.later(async move {
                    let message = used.send(draft(&args)?, is(&args, "ephemeral")).await?;
                    Ok(message.as_ref().map(same).into())
                }),
                "edit_message" => world.later(async move {
                    let message = used.change(changes(&args)?).await?;
                    Ok(message.as_ref().map(same).into())
                }),
                "send_modal" => world.later(async move {
                    used.show(&view_of(args.need(0, "modal")?)?).await?;
                    Ok(Val::None)
                }),
                _ => return no_method("InteractionResponse", name),
            })
        })
    }
}

/// `interaction.followup`
struct Later(Arc<Interaction>);

impl Object for Later {
    fn class(&self) -> &'static str {
        "discord:Webhook"
    }

    fn has(&self, name: &str) -> bool {
        name == "send"
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "send" {
                return no_method("Webhook", name);
            }
            let is_ephemeral = given(&args, "ephemeral").is_some_and(Val::is_true);
            Ok(world
                .later(async move { Ok(same(&self.0.follow(draft(&args)?, is_ephemeral).await?)) }))
        })
    }
}

/// The buttons under a message, or a form. The gateway makes them in Rust and keeps them in its own object.
impl Object for View {
    fn class(&self) -> &'static str {
        "discord.ui:View"
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "timeout").then(|| self.timeout().into())
    }

    fn has(&self, name: &str) -> bool {
        ["stop", "is_finished"].contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, _: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "stop" => {
                    Self::stop(&self);
                    Ok(Val::None)
                }
                "is_finished" => Ok(Self::is_finished(&self).into()),
                _ => no_method("View", name),
            }
        })
    }
}
