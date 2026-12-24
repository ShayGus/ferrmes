//! The messages of Discord, with their files, their answers and the threads that start from them.

use crate::{
    client::Core,
    embed::Embed,
    error::{Error, Kind, Result},
    http::Route,
    interaction::Interaction,
    model::{Cell, Channel, Guild, Id, Member, Person, Role, id_in, list_in, text_in, time_in},
    net::Body,
    send::{Draft, Reply},
};
use bytes::Bytes;
use chrono::{DateTime, Utc};
use regex::Regex;
use serde_json::{Value, json};
use std::sync::{Arc, LazyLock, Weak};

/// A file in a message.
#[derive(Debug)]
pub struct Attachment {
    pub id: Id,
    pub name: String,
    pub size: u64,
    pub url: String,
    pub content_type: Option<String>,
    pub description: Option<String>,
    /// The length of a voice message in seconds.
    pub duration: Option<f64>,
    pub waveform: Option<String>,
    core: Weak<Core>,
}

impl Attachment {
    fn new(core: &Arc<Core>, data: &Value) -> Arc<Self> {
        Arc::new(Self {
            id: id_in(data, "id").unwrap_or_default(),
            name: text_in(data, "filename").unwrap_or_default(),
            size: data["size"].as_u64().unwrap_or(0),
            url: text_in(data, "url").unwrap_or_default(),
            content_type: text_in(data, "content_type"),
            description: text_in(data, "description"),
            duration: data["duration_secs"].as_f64(),
            waveform: text_in(data, "waveform"),
            core: Arc::downgrade(core),
        })
    }

    fn all(core: &Arc<Core>, data: &Value) -> Vec<Arc<Self>> {
        list_in(data, "attachments")
            .iter()
            .map(|one| Self::new(core, one))
            .collect()
    }

    pub const fn is_voice_message(&self) -> bool {
        self.duration.is_some() && self.waveform.is_some()
    }

    /// Loads the content of the file.
    pub async fn read(&self) -> Result<Bytes> {
        let core = self.core.upgrade().ok_or_else(closed)?;
        core.http.load(&self.url).await
    }
}

/// The client of an old object is gone.
pub(crate) fn closed() -> Error {
    Error::new(Kind::Connection, "Session is closed")
}

/// The message to which another one answers.
#[derive(Debug, Clone)]
pub enum Resolved {
    /// Discord did not say what is there.
    Unknown,
    Deleted,
    Message(Arc<Message>),
}

#[derive(Debug, Clone)]
pub struct Reference {
    pub message_id: Option<Id>,
    pub channel_id: Id,
    pub guild_id: Option<Id>,
    pub resolved: Resolved,
}

/// The copy of a message that somebody forwarded.
#[derive(Debug)]
pub struct Snapshot {
    pub content: String,
    pub embeds: Vec<Arc<Embed>>,
    pub attachments: Vec<Arc<Attachment>>,
    pub created_at: Option<DateTime<Utc>>,
}

/// How the bot can change or delete a message.
#[derive(Debug, Clone, Default)]
pub enum Origin {
    /// With its own right, as a message of the channel.
    #[default]
    Channel,
    /// As the first answer to an interaction.
    Answer(Arc<Interaction>),
    /// As a later answer to an interaction.
    Later(Arc<Interaction>),
}

#[derive(Debug, Clone, Default)]
pub struct MessageData {
    pub content: String,
    pub author: Option<Person>,
    pub mentions: Vec<Person>,
    pub role_mentions: Vec<Arc<Role>>,
    pub attachments: Vec<Arc<Attachment>>,
    pub embeds: Vec<Arc<Embed>>,
    pub components: Value,
    pub kind: i64,
    pub flags: u64,
    pub pinned: bool,
    pub mention_everyone: bool,
    pub edited_at: Option<DateTime<Utc>>,
}

#[derive(Debug)]
pub struct Message {
    pub id: Id,
    pub channel: Arc<Channel>,
    pub guild: Option<Arc<Guild>>,
    pub webhook_id: Option<Id>,
    pub application_id: Option<Id>,
    pub reference: Option<Arc<Reference>>,
    pub snapshots: Vec<Arc<Snapshot>>,
    thread: Option<Arc<Channel>>,
    pub data: Cell<MessageData>,
    /// Only the id is known.
    pub is_partial: bool,
    origin: Origin,
    core: Weak<Core>,
}

fn cards(data: &Value) -> Vec<Arc<Embed>> {
    list_in(data, "embeds")
        .iter()
        .map(|one| Arc::new(Embed::from_json(one)))
        .collect()
}

impl Message {
    pub fn new(core: &Arc<Core>, channel: &Arc<Channel>, data: &Value) -> Arc<Self> {
        Self::from(core, channel, data, Origin::Channel)
    }

    pub fn from(
        core: &Arc<Core>,
        channel: &Arc<Channel>,
        data: &Value,
        origin: Origin,
    ) -> Arc<Self> {
        let webhook_id = id_in(data, "webhook_id");
        let guild = channel
            .guild()
            .or_else(|| core.guild(id_in(data, "guild_id")?));
        let thread = guild
            .as_ref()
            .filter(|_| data["thread"].is_object())
            .map(|guild| {
                let data = &data["thread"];
                let known = id_in(data, "id").and_then(|id| guild.thread(id));
                if let Some(known) = &known {
                    known.update(data);
                }
                known.unwrap_or_else(|| Arc::new(guild.make_thread(core, data)))
            });
        let message = Self {
            id: id_in(data, "id").unwrap_or_default(),
            channel: Arc::clone(channel),
            webhook_id,
            application_id: id_in(data, "application_id"),
            reference: reference(core, channel, data),
            snapshots: snapshots(core, data),
            thread,
            data: Cell::default(),
            is_partial: false,
            origin,
            core: Arc::downgrade(core),
            guild,
        };
        message.update(core, data);
        if let Some(author) = message.author_in(core, data) {
            message.data.write(|message| message.author = Some(author));
        }
        Arc::new(message)
    }

    /// A message of which only the id is known.
    pub fn partial(channel: &Arc<Channel>, id: Id) -> Arc<Self> {
        Arc::new(Self {
            id,
            channel: Arc::clone(channel),
            guild: channel.guild(),
            webhook_id: None,
            application_id: None,
            reference: None,
            snapshots: Vec::new(),
            thread: None,
            data: Cell::default(),
            is_partial: true,
            origin: Origin::Channel,
            core: channel
                .core()
                .map_or_else(Weak::new, |core| Arc::downgrade(&core)),
        })
    }

    /// The message as it is now. The cache changes its own one later.
    pub fn copy(&self) -> Self {
        Self {
            id: self.id,
            channel: Arc::clone(&self.channel),
            guild: self.guild.clone(),
            webhook_id: self.webhook_id,
            application_id: self.application_id,
            reference: self.reference.clone(),
            snapshots: self.snapshots.clone(),
            thread: self.thread.clone(),
            data: Cell::new(self.data.get()),
            is_partial: self.is_partial,
            origin: self.origin.clone(),
            core: Weak::clone(&self.core),
        }
    }

    fn author_in(&self, core: &Arc<Core>, data: &Value) -> Option<Person> {
        let author = data.get("author").filter(|author| author.is_object())?;
        let user = core.user(author, self.webhook_id.is_none());
        let Some(guild) = &self.guild else {
            return Some(Person::User(user));
        };
        let known = guild.member(user.id);
        let member = data.get("member").filter(|member| member.is_object());
        match (known, member) {
            (Some(known), member) => {
                if let Some(member) = member {
                    known.update_from_message(member);
                }
                Some(Person::Member(known))
            }
            (None, Some(member)) => {
                Some(Person::Member(Arc::new(Member::new(user, guild, member))))
            }
            (None, None) => Some(Person::User(user)),
        }
    }

    /// Takes over what Discord sent. What is not in it stays.
    pub fn update(&self, core: &Arc<Core>, data: &Value) {
        let mentions = data["mentions"].as_array().map(|mentions| {
            let people = mentions
                .iter()
                .filter(|one| one.is_object())
                .map(|one| self.mentioned(core, one));
            people.collect::<Vec<_>>()
        });
        let roles = data["mention_roles"].as_array().map(|roles| {
            let ids = roles.iter().filter_map(|id| id.as_str()?.parse().ok());
            ids.filter_map(|id| self.guild.as_ref()?.role(id))
                .collect::<Vec<_>>()
        });
        let has = |name: &str| data.get(name).is_some();
        self.data.write(|message| {
            if has("content") {
                message.content = text_in(data, "content").unwrap_or_default();
            }
            if has("attachments") {
                message.attachments = Attachment::all(core, data);
            }
            if has("embeds") {
                message.embeds = cards(data);
            }
            if has("components") {
                message.components = data["components"].clone();
            }
            if let Some(kind) = data["type"].as_i64() {
                message.kind = kind;
            }
            if let Some(flags) = data["flags"].as_u64() {
                message.flags = flags;
            }
            if let Some(pinned) = data["pinned"].as_bool() {
                message.pinned = pinned;
            }
            if let Some(everyone) = data["mention_everyone"].as_bool() {
                message.mention_everyone = everyone;
            }
            if has("edited_timestamp") {
                message.edited_at = time_in(data, "edited_timestamp");
            }
            if let Some(mentions) = mentions {
                message.mentions = mentions;
            }
            if let Some(roles) = roles {
                message.role_mentions = roles;
            }
        });
    }

    fn mentioned(&self, core: &Arc<Core>, data: &Value) -> Person {
        let known = || self.guild.as_ref()?.member(id_in(data, "id")?);
        if let Some(member) = known() {
            return Person::Member(member);
        }
        let user = core.user(data, true);
        match (
            &self.guild,
            data.get("member").filter(|member| member.is_object()),
        ) {
            (Some(guild), Some(member)) => {
                Person::Member(Arc::new(Member::new(user, guild, member)))
            }
            _ => Person::User(user),
        }
    }

    pub fn core(&self) -> Result<Arc<Core>> {
        self.core.upgrade().ok_or_else(closed)
    }

    pub fn author(&self) -> Option<Person> {
        self.data.read(|message| message.author.clone())
    }

    pub fn content(&self) -> String {
        self.data.read(|message| message.content.clone())
    }

    /// The thread that started from this message.
    pub fn thread(&self) -> Option<Arc<Channel>> {
        self.thread
            .clone()
            .or_else(|| self.guild.as_ref()?.thread(self.id))
    }

    /// The text with the names of the people, roles and channels in place of their numbers.
    pub fn clean_content(&self) -> String {
        static MENTION: LazyLock<Option<Regex>> =
            LazyLock::new(|| Regex::new(r"<(@[!&]?|#)([0-9]{15,20})>").ok());
        static CALL: LazyLock<Option<Regex>> =
            LazyLock::new(|| Regex::new(r"@(everyone|here|[!&]?[0-9]{17,20})").ok());
        let content = self.content();
        let (Some(mention), Some(call)) = (MENTION.as_ref(), CALL.as_ref()) else {
            return content;
        };
        let guild = self.guild.as_ref();
        let named = |found: &regex::Captures<'_>| {
            let id: Id = found[2].parse().unwrap_or(0);
            match &found[1] {
                "#" => {
                    let channel = guild
                        .and_then(|guild| guild.channel_or_thread(id))
                        .and_then(|channel| channel.name());
                    channel.map_or_else(|| "#deleted-channel".to_owned(), |name| format!("#{name}"))
                }
                "@&" => {
                    let known = guild.and_then(|guild| guild.role(id));
                    let mentioned = || {
                        guild?;
                        self.data.read(|message| {
                            message
                                .role_mentions
                                .iter()
                                .find(|role| role.id == id)
                                .cloned()
                        })
                    };
                    let role = known.or_else(mentioned);
                    let name = role.map(|role| role.data.read(|role| role.name.clone()));
                    name.map_or_else(|| "@deleted-role".to_owned(), |name| format!("@{name}"))
                }
                _ => {
                    let known = guild
                        .and_then(|guild| guild.member(id))
                        .map(|member| member.display_name());
                    let mentioned = || {
                        self.data.read(|message| {
                            message
                                .mentions
                                .iter()
                                .find(|one| one.id() == id)
                                .map(Person::display_name)
                        })
                    };
                    known
                        .or_else(mentioned)
                        .map_or_else(|| "@deleted-user".to_owned(), |name| format!("@{name}"))
                }
            }
        };
        let text = mention.replace_all(&content, named);
        call.replace_all(&text, "@\u{200b}$1").into_owned()
    }

    /// How a new message can answer to this one. Discord sends it also without this one when `must_exist` is false.
    pub fn to_reply(&self, must_exist: Option<bool>) -> Reply {
        Reply {
            message: self.id,
            channel: self.channel.id,
            guild: self.guild.as_ref().map(|guild| guild.id),
            must_exist,
        }
    }

    fn route(&self, method: &'static str, path: &'static str, more: &[(&str, &str)]) -> Route {
        let (channel, message) = (self.channel.id.to_string(), self.id.to_string());
        let mut values = vec![
            ("channel_id", channel.as_str()),
            ("message_id", message.as_str()),
        ];
        values.extend(more);
        Route::new(method, path, &values)
    }

    /// Changes the message. The parts that are missing in the draft stay.
    pub async fn edit(self: &Arc<Self>, draft: Draft) -> Result<Arc<Self>> {
        match &self.origin {
            Origin::Channel => {}
            Origin::Answer(interaction) => return interaction.edit_answer(draft, None).await,
            Origin::Later(interaction) => {
                return interaction.edit_answer(draft, Some(self.id)).await;
            }
        }
        let core = self.core()?;
        if !draft.view.is_missing() {
            core.views.forget_message(self.id);
        }
        let known = (!draft.content.is_missing())
            .then_some(core.allowed_mentions.as_ref())
            .flatten();
        let body = draft.body(draft.to_json(known)?);
        let route = self.route("PATCH", "/channels/{channel_id}/messages/{message_id}", &[]);
        let data = core.http.request(&route, &body, "", None).await?;
        let message = Self::new(&core, &self.channel, &data);
        core.keep_view(&draft, self.id);
        Ok(message)
    }

    pub async fn delete(&self) -> Result<()> {
        match &self.origin {
            Origin::Channel => {}
            Origin::Answer(interaction) => return interaction.delete_answer(None).await,
            Origin::Later(interaction) => return interaction.delete_answer(Some(self.id)).await,
        }
        let http = &self.core()?.http;
        http.delete_message(&self.channel.id.to_string(), &self.id.to_string(), None)
            .await?;
        Ok(())
    }

    /// The emoji in the form of an address: `name:id` for one of a server.
    fn emoji(emoji: &str) -> String {
        emoji.trim_matches(['<', '>']).to_owned()
    }

    pub async fn add_reaction(&self, emoji: &str) -> Result<()> {
        const PATH: &str = "/channels/{channel_id}/messages/{message_id}/reactions/{emoji}/@me";
        let route = self.route("PUT", PATH, &[("emoji", &Self::emoji(emoji))]);
        self.core()?
            .http
            .request(&route, &Body::Empty, "", None)
            .await?;
        Ok(())
    }

    pub async fn remove_reaction(&self, emoji: &str, member: Id) -> Result<()> {
        const OWN: &str = "/channels/{channel_id}/messages/{message_id}/reactions/{emoji}/@me";
        const OTHER: &str =
            "/channels/{channel_id}/messages/{message_id}/reactions/{emoji}/{member_id}";
        let core = self.core()?;
        let (emoji, id) = (Self::emoji(emoji), member.to_string());
        let route = if core.own_id() == Some(member) {
            self.route("DELETE", OWN, &[("emoji", &emoji)])
        } else {
            self.route("DELETE", OTHER, &[("emoji", &emoji), ("member_id", &id)])
        };
        core.http.request(&route, &Body::Empty, "", None).await?;
        Ok(())
    }

    /// Starts a thread from this message.
    pub async fn create_thread(
        &self,
        name: &str,
        archive_after: Option<i64>,
        slowmode: Option<i64>,
        reason: Option<&str>,
    ) -> Result<Arc<Channel>> {
        let guild = self.guild.as_ref().ok_or_else(|| {
            Error::new(
                Kind::Value,
                "This message does not have guild info attached.",
            )
        })?;
        let usual = self
            .channel
            .data
            .read(|channel| channel.archive_after)
            .unwrap_or(1440);
        let archive_after = archive_after.filter(|time| *time != 0).unwrap_or(usual);
        let payload = json!({"name": name, "auto_archive_duration": archive_after, "rate_limit_per_user": slowmode});
        let route = self.route(
            "POST",
            "/channels/{channel_id}/messages/{message_id}/threads",
            &[],
        );
        let core = self.core()?;
        let data = core
            .http
            .request(&route, &Body::Json(payload), "", reason)
            .await?;
        Ok(Arc::new(guild.make_thread(&core, &data)))
    }
}

impl PartialEq for Message {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

fn reference(core: &Arc<Core>, channel: &Arc<Channel>, data: &Value) -> Option<Arc<Reference>> {
    let own = data
        .get("message_reference")
        .filter(|own| own.is_object())?;
    let (channel_id, guild_id) = (id_in(own, "channel_id")?, id_in(own, "guild_id"));
    let resolved = match data.get("referenced_message") {
        None => Resolved::Unknown,
        Some(Value::Null) => Resolved::Deleted,
        Some(other) => {
            let is_here = channel_id == channel.id
                || (channel.kind().is_thread()
                    && channel.data.read(|channel| channel.parent_id) == Some(channel_id));
            let place = if is_here {
                Arc::clone(channel)
            } else {
                core.place_of(other, guild_id)
            };
            Resolved::Message(Message::new(core, &place, other))
        }
    };
    Some(Arc::new(Reference {
        message_id: id_in(own, "message_id"),
        channel_id,
        guild_id,
        resolved,
    }))
}

fn snapshots(core: &Arc<Core>, data: &Value) -> Vec<Arc<Snapshot>> {
    let snapshot = |one: &Value| {
        let data = &one["message"];
        Arc::new(Snapshot {
            content: text_in(data, "content").unwrap_or_default(),
            embeds: cards(data),
            attachments: Attachment::all(core, data),
            created_at: time_in(data, "timestamp"),
        })
    };
    list_in(data, "message_snapshots")
        .iter()
        .map(snapshot)
        .collect()
}

/// Which messages of a channel to read.
#[derive(Debug, Clone, Copy, Default)]
pub struct Range {
    /// How many. `None` is all of them.
    pub limit: Option<usize>,
    pub before: Option<Id>,
    pub after: Option<Id>,
    /// `None`: the oldest first when `after` is set.
    pub oldest_first: Option<bool>,
}

/// The messages of a channel, page after page.
pub struct History {
    channel: Arc<Channel>,
    range: Range,
    is_forward: bool,
    /// Where the next page starts.
    place: Option<Id>,
    page: std::vec::IntoIter<Value>,
    is_last: bool,
}

impl History {
    pub fn new(channel: &Arc<Channel>, range: Range) -> Self {
        let is_forward = range.oldest_first.unwrap_or(range.after.is_some());
        let place = if is_forward {
            Some(range.after.unwrap_or(0))
        } else {
            range.before
        };
        Self {
            channel: Arc::clone(channel),
            range,
            is_forward,
            place,
            page: Vec::new().into_iter(),
            is_last: false,
        }
    }

    pub async fn next(&mut self) -> Result<Option<Arc<Message>>> {
        const PAGE: usize = 100;
        let core = self.channel.core().ok_or_else(closed)?;
        loop {
            if let Some(data) = self.page.next() {
                return Ok(Some(Message::new(&core, &self.channel, &data)));
            }
            let count = self.range.limit.map_or(PAGE, |limit| limit.min(PAGE));
            if self.is_last || count == 0 {
                return Ok(None);
            }
            let side = if self.is_forward { "after" } else { "before" };
            let query = crate::http::query(&[
                ("limit", Some(count.to_string())),
                (side, self.place.map(|id| id.to_string())),
            ]);
            let channel = self.channel.id.to_string();
            let route = Route::new(
                "GET",
                "/channels/{channel_id}/messages",
                &[("channel_id", &channel)],
            );
            let data = core
                .http
                .request(&route, &Body::Empty, &query, None)
                .await?;
            let mut page = data.as_array().cloned().unwrap_or_default();
            if let Some(limit) = &mut self.range.limit {
                *limit = limit.saturating_sub(page.len());
            }
            let edge = if self.is_forward {
                page.first()
            } else {
                page.last()
            };
            self.place = edge.and_then(|message| id_in(message, "id")).or(self.place);
            if self.is_forward {
                page.reverse();
            }
            let other_side = if self.is_forward {
                self.range.before
            } else {
                self.range.after
            };
            if let Some(end) = other_side {
                let is_inside = |id: Id| if self.is_forward { id < end } else { id > end };
                page.retain(|message| id_in(message, "id").is_some_and(is_inside));
            }
            self.is_last = page.len() < PAGE;
            self.page = page.into_iter();
        }
    }
}

/// The threads of a channel that are in the archive, the last one first.
pub struct Archive {
    channel: Arc<Channel>,
    limit: Option<usize>,
    before: Option<String>,
    page: std::vec::IntoIter<Value>,
    is_last: bool,
}

impl Archive {
    pub fn new(channel: &Arc<Channel>, limit: Option<usize>) -> Self {
        Self {
            channel: Arc::clone(channel),
            limit,
            before: None,
            page: Vec::new().into_iter(),
            is_last: false,
        }
    }

    pub async fn next(&mut self) -> Result<Option<Arc<Channel>>> {
        let core = self.channel.core().ok_or_else(closed)?;
        let Some(guild) = self.channel.guild() else {
            return Ok(None);
        };
        loop {
            if self.limit == Some(0) {
                return Ok(None);
            }
            if let Some(data) = self.page.next() {
                self.limit = self.limit.map(|limit| limit - 1);
                return Ok(Some(Arc::new(guild.make_thread(&core, &data))));
            }
            if self.is_last {
                return Ok(None);
            }
            // Discord wants a limit of at least 2.
            let count = self.limit.map_or(100, |limit| limit.clamp(2, 100));
            let query = crate::http::query(&[
                ("before", self.before.clone()),
                ("limit", Some(count.to_string())),
            ]);
            let channel = self.channel.id.to_string();
            let route = Route::new(
                "GET",
                "/channels/{channel_id}/threads/archived/public",
                &[("channel_id", &channel)],
            );
            let data = core
                .http
                .request(&route, &Body::Empty, &query, None)
                .await?;
            let page = list_in(&data, "threads").to_vec();
            self.before = page
                .last()
                .and_then(|last| text_in(&last["thread_metadata"], "archive_timestamp"));
            self.is_last = !data["has_more"].as_bool().unwrap_or(false) || page.is_empty();
            self.page = page.into_iter();
        }
    }
}

/// What a new thread is.
#[derive(Clone, Default)]
pub struct NewThread {
    pub name: String,
    pub archive_after: Option<i64>,
    pub slowmode: Option<i64>,
    /// The number of the kind. `None` is a private thread.
    pub kind: Option<i64>,
    pub reason: Option<String>,
}

impl Channel {
    /// Sends a message here.
    pub async fn send(self: &Arc<Self>, mut draft: Draft) -> Result<Arc<Message>> {
        let core = self.core().ok_or_else(closed)?;
        draft.nonce.get_or_insert_with(rand_number);
        let body = draft.body(draft.to_json(core.allowed_mentions.as_ref())?);
        let route = self.route("POST", "/channels/{channel_id}/messages");
        let data = core.http.request(&route, &body, "", None).await?;
        let message = Message::new(&core, self, &data);
        core.keep_view(&draft, message.id);
        Ok(message)
    }

    pub async fn fetch_message(self: &Arc<Self>, id: Id) -> Result<Arc<Message>> {
        let core = self.core().ok_or_else(closed)?;
        let route = Message::partial(self, id).route(
            "GET",
            "/channels/{channel_id}/messages/{message_id}",
            &[],
        );
        let data = core.http.request(&route, &Body::Empty, "", None).await?;
        Ok(Message::new(&core, self, &data))
    }

    fn route(&self, method: &'static str, path: &'static str) -> Route {
        Route::new(method, path, &[("channel_id", &self.id.to_string())])
    }

    /// Starts a thread without a message, or a post in a forum with its first message.
    pub async fn create_thread(
        self: &Arc<Self>,
        new: NewThread,
        first: Option<Draft>,
    ) -> Result<(Arc<Self>, Option<Arc<Message>>)> {
        let core = self.core().ok_or_else(closed)?;
        let guild = self.guild().ok_or_else(closed)?;
        let usual = self
            .data
            .read(|channel| channel.archive_after)
            .unwrap_or(1440);
        let archive_after = new.archive_after.filter(|time| *time != 0).unwrap_or(usual);
        let route = self.route("POST", "/channels/{channel_id}/threads");
        let reason = new.reason.as_deref();
        if !self.kind().is_forum() {
            let payload = json!({"name": new.name, "auto_archive_duration": archive_after,
                "type": new.kind.unwrap_or(12), "invitable": true, "rate_limit_per_user": new.slowmode});
            let data = core
                .http
                .request(&route, &Body::Json(payload), "", reason)
                .await?;
            return Ok((Arc::new(guild.make_thread(&core, &data)), None));
        }
        let draft = first.unwrap_or_default();
        let payload = json!({"message": draft.to_json(core.allowed_mentions.as_ref())?, "name": new.name,
            "auto_archive_duration": archive_after, "rate_limit_per_user": new.slowmode, "type": 11});
        let data = core
            .http
            .request(&route, &draft.body(payload), "?use_nested_fields=1", reason)
            .await?;
        let thread = Arc::new(guild.make_thread(&core, &data));
        let message = Message::new(&core, &thread, &data["message"]);
        core.keep_view(&draft, message.id);
        Ok((thread, Some(message)))
    }

    /// Changes a thread or a channel. `changes` has the names of Discord.
    pub async fn edit(&self, changes: Value, reason: Option<&str>) -> Result<Arc<Self>> {
        let core = self.core().ok_or_else(closed)?;
        let route = self.route("PATCH", "/channels/{channel_id}");
        let data = core
            .http
            .request(&route, &Body::Json(changes), "", reason)
            .await?;
        let guild = self.guild().ok_or_else(closed)?;
        Ok(Arc::new(guild.make_thread(&core, &data)))
    }
}

fn rand_number() -> u64 {
    uuid::Uuid::new_v4().as_u64_pair().0
}
