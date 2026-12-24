//! People, servers' members, and their roles.

use super::{all, key, not_made, same, time};
use crate::model::{Member, Person, Role, User, VoiceState, made_at};
use ferrmes_objects::{Names, Native, Object, Val};

pub const NAMES: Names = &[
    (
        "discord:User",
        Native::Class {
            bases: &["discord.abc:User", "discord.abc:Messageable"],
            make: not_made,
        },
    ),
    (
        "discord:Member",
        Native::Class {
            bases: &["discord.abc:User", "discord.abc:Messageable"],
            make: not_made,
        },
    ),
    (
        "discord:Role",
        Native::Class {
            bases: &[],
            make: not_made,
        },
    ),
    (
        "discord:VoiceState",
        Native::Class {
            bases: &[],
            make: not_made,
        },
    ),
    (
        "discord.abc:User",
        Native::Class {
            bases: &[],
            make: not_made,
        },
    ),
];

impl From<&Person> for Val {
    fn from(person: &Person) -> Self {
        match person {
            Person::User(user) => same(user),
            Person::Member(member) => same(member),
        }
    }
}

impl Object for User {
    fn class(&self) -> &'static str {
        "discord:User"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "id" => self.id.into(),
            "name" => self.data.read(|user| user.name.as_str().into()),
            "discriminator" => self.data.read(|user| user.discriminator.as_str().into()),
            "global_name" => self.data.read(|user| user.global_name.as_deref().into()),
            "display_name" => self.display_name().into(),
            "bot" => self.data.read(|user| user.bot).into(),
            "system" => self.data.read(|user| user.system).into(),
            "mention" => format!("<@{}>", self.id).into(),
            "created_at" => time(made_at(self.id)),
            _ => return None,
        })
    }

    fn text(&self) -> Option<String> {
        Some(self.tag())
    }

    fn repr(&self) -> Option<String> {
        let (name, global, bot) = self.data.read(|user| {
            (
                Val::from(user.name.as_str()),
                Val::from(user.global_name.as_deref()),
                Val::from(user.bot),
            )
        });
        Some(format!(
            "<User id={} name={} global_name={} bot={}>",
            self.id,
            name.repr(),
            global.repr(),
            bot.repr()
        ))
    }

    fn key(&self) -> Option<Val> {
        Some(key("user", self.id))
    }
}

impl Object for Member {
    fn class(&self) -> &'static str {
        "discord:Member"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "display_name" => self.display_name().into(),
            "nick" => self.data.read(|member| member.nick.as_deref().into()),
            "roles" => all(self.roles()),
            "guild" => self.guild().as_ref().map(same).into(),
            "voice" => self.voice().as_ref().map(same).into(),
            "joined_at" => time(self.data.read(|member| member.joined_at)),
            _ => return self.user.get(name),
        })
    }

    fn text(&self) -> Option<String> {
        Some(self.user.tag())
    }

    fn key(&self) -> Option<Val> {
        self.user.key()
    }
}

impl Object for Role {
    fn class(&self) -> &'static str {
        "discord:Role"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "id" => self.id.into(),
            "name" => self.data.read(|role| role.name.as_str().into()),
            "position" => self.data.read(|role| role.position).into(),
            _ => return None,
        })
    }

    fn text(&self) -> Option<String> {
        Some(self.data.read(|role| role.name.clone()))
    }

    fn key(&self) -> Option<Val> {
        Some(key("role", self.id))
    }
}

impl Object for VoiceState {
    fn class(&self) -> &'static str {
        "discord:VoiceState"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "channel" => Some(self.channel.as_ref().map(same).into()),
            "session_id" => Some(self.session_id.as_deref().into()),
            _ => None,
        }
    }
}
