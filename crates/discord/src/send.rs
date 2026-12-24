//! What a message is made of when the bot sends or changes it.

use crate::{
    embed::Embed,
    error::{Error, Kind, Result},
    http::{File, with_files},
    model::Id,
    net::Body,
    ui::View,
};
use serde_json::{Map, Value, json};
use std::sync::Arc;

pub mod flags {
    pub const SUPPRESS_EMBEDS: u64 = 1 << 2;
    pub const EPHEMERAL: u64 = 1 << 6;
    pub const SILENT: u64 = 1 << 12;
}

/// A part of a message. `Missing` stays as it is when the bot changes a message, `Nothing` goes away.
#[derive(Debug, Clone, Default)]
pub enum Field<T> {
    #[default]
    Missing,
    Nothing,
    Value(T),
}

impl<T> From<Option<T>> for Field<T> {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Nothing, Self::Value)
    }
}

impl<T> Field<T> {
    pub const fn is_missing(&self) -> bool {
        matches!(self, Self::Missing)
    }

    pub const fn value(&self) -> Option<&T> {
        match self {
            Self::Value(value) => Some(value),
            Self::Missing | Self::Nothing => None,
        }
    }
}

/// Who gets a notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notify {
    All(bool),
    Only(Vec<Id>),
}

/// For whom a message may make a notification. `None` is the default, which is everybody.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AllowedMentions {
    pub everyone: Option<bool>,
    pub users: Option<Notify>,
    pub roles: Option<Notify>,
    pub replied_user: Option<bool>,
}

impl AllowedMentions {
    /// These rules, with those of `other` in front.
    #[must_use]
    pub fn merge(&self, other: &Self) -> Self {
        Self {
            everyone: other.everyone.or(self.everyone),
            users: other.users.clone().or_else(|| self.users.clone()),
            roles: other.roles.clone().or_else(|| self.roles.clone()),
            replied_user: other.replied_user.or(self.replied_user),
        }
    }

    pub fn to_json(&self) -> Value {
        let (mut parse, mut data) = (Vec::new(), Map::new());
        if self.everyone.unwrap_or(true) {
            parse.push("everyone");
        }
        for (name, who) in [("users", &self.users), ("roles", &self.roles)] {
            match who {
                None | Some(Notify::All(true)) => parse.push(name),
                Some(Notify::All(false)) => {}
                Some(Notify::Only(ids)) => drop(data.insert(name.to_owned(), json!(ids))),
            }
        }
        if self.replied_user.unwrap_or(true) {
            data.insert("replied_user".to_owned(), true.into());
        }
        data.insert("parse".to_owned(), json!(parse));
        data.into()
    }
}

/// The message to which a new one answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub message: Id,
    pub channel: Id,
    pub guild: Option<Id>,
    /// `Some(false)`: Discord sends the new message also when the old one is gone. `None`: the message itself was
    /// given, and Discord takes its default.
    pub must_exist: Option<bool>,
}

impl Reply {
    pub fn to_json(&self) -> Value {
        let mut data = json!({});
        if self.must_exist.is_some() {
            data["type"] = 0.into();
        }
        data["message_id"] = self.message.into();
        data["channel_id"] = self.channel.into();
        if let Some(guild) = self.guild {
            data["guild_id"] = guild.into();
        }
        if let Some(must_exist) = self.must_exist {
            data["fail_if_not_exists"] = must_exist.into();
        }
        data
    }
}

/// The content of a message to send or to change.
#[derive(Clone, Default)]
pub struct Draft {
    pub content: Field<String>,
    /// An empty list takes all cards away.
    pub embeds: Option<Vec<Arc<Embed>>>,
    pub view: Field<Arc<View>>,
    pub files: Option<Vec<File>>,
    pub reply: Option<Reply>,
    pub allowed_mentions: Option<AllowedMentions>,
    pub flags: Option<u64>,
    /// A number that Discord uses once, so that a repeated request sends one message only.
    pub nonce: Option<u64>,
}

impl Draft {
    /// The payload of `discord.py` without its files. `known` are the rules of the client for notifications.
    pub fn to_json(&self, known: Option<&AllowedMentions>) -> Result<Value> {
        let mut data = json!({});
        self.add_cards(&mut data)?;
        self.add_text(&mut data);
        if let Some(nonce) = self.nonce {
            data["nonce"] = nonce.to_string().into();
            data["enforce_nonce"] = true.into();
        }
        if let Some(reply) = &self.reply {
            data["message_reference"] = reply.to_json();
        }
        data["tts"] = false.into();
        self.add_rest(&mut data, known);
        Ok(data)
    }

    /// The same for an answer to an interaction, which has another order.
    pub fn to_answer(&self, known: Option<&AllowedMentions>) -> Result<Value> {
        let mut data = json!({"tts": false});
        self.add_cards(&mut data)?;
        self.add_text(&mut data);
        self.add_rest(&mut data, known);
        Ok(data)
    }

    /// The body of a request with this payload and the files.
    pub fn body(&self, payload: Value) -> Body {
        with_files(payload, self.files.as_deref().unwrap_or_default())
    }

    fn add_cards(&self, data: &mut Value) -> Result<()> {
        let Some(embeds) = &self.embeds else {
            return Ok(());
        };
        if embeds.len() > 10 {
            return Err(Error::new(
                Kind::Value,
                "embeds has a maximum of 10 elements.",
            ));
        }
        data["embeds"] = embeds.iter().map(|embed| embed.to_json()).collect();
        Ok(())
    }

    fn add_text(&self, data: &mut Value) {
        match &self.content {
            Field::Missing => {}
            Field::Nothing => data["content"] = Value::Null,
            Field::Value(text) => data["content"] = text.as_str().into(),
        }
        match &self.view {
            Field::Missing => {}
            Field::Nothing => data["components"] = json!([]),
            Field::Value(view) => data["components"] = view.to_json(),
        }
    }

    fn add_rest(&self, data: &mut Value, known: Option<&AllowedMentions>) {
        if let Some(flags) = self.flags {
            data["flags"] = flags.into();
        }
        let mentions = match (&self.allowed_mentions, known) {
            (Some(own), Some(known)) => Some(known.merge(own)),
            (own, known) => own.as_ref().or(known).cloned(),
        };
        if let Some(mentions) = mentions {
            data["allowed_mentions"] = mentions.to_json();
        }
        if let Some(files) = &self.files {
            data["attachments"] = files
                .iter()
                .enumerate()
                .map(|(index, file)| file.to_json(index))
                .collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_has_the_payload_of_discord_py() {
        let known = AllowedMentions {
            everyone: Some(false),
            roles: Some(Notify::All(false)),
            users: Some(Notify::All(true)),
            replied_user: Some(true),
        };
        let reply = Reply {
            message: 5,
            channel: 6,
            guild: Some(7),
            must_exist: Some(false),
        };
        let draft = Draft {
            content: Field::Value("hi".to_owned()),
            view: Field::Nothing,
            reply: Some(reply),
            nonce: Some(9),
            files: Some(vec![File::new("a.txt", "x")]),
            ..Draft::default()
        };
        let text = concat!(
            r#"{"content":"hi","components":[],"nonce":"9","enforce_nonce":true,"message_reference":{"type":0,"#,
            r#""message_id":5,"channel_id":6,"guild_id":7,"fail_if_not_exists":false},"tts":false,"#,
            r#""allowed_mentions":{"replied_user":true,"parse":["users"]},"attachments":[{"id":0,"filename":"a.txt"}]}"#
        );
        assert_eq!(draft.to_json(Some(&known)).unwrap().to_string(), text);
    }

    #[test]
    fn own_rules_for_notifications_win() {
        let known = AllowedMentions {
            everyone: Some(false),
            ..AllowedMentions::default()
        };
        let own = AllowedMentions {
            users: Some(Notify::Only(vec![3])),
            replied_user: Some(false),
            ..known.clone()
        };
        assert_eq!(
            known.merge(&own).to_json(),
            json!({"users": [3], "parse": ["roles"]})
        );
        assert_eq!(
            AllowedMentions::default().to_json()["parse"],
            json!(["everyone", "users", "roles"])
        );
    }

    #[test]
    fn eleven_cards_are_too_many() {
        let draft = Draft {
            embeds: Some((0..11).map(|_| Arc::default()).collect()),
            ..Draft::default()
        };
        assert_eq!(
            draft.to_json(None).unwrap_err().message,
            "embeds has a maximum of 10 elements."
        );
    }
}
