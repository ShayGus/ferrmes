//! The people, servers and channels of Discord, as `discord.py` keeps them. An object stays the same
//! one while Discord changes it, so its data is behind a lock. Two objects are equal when their ids
//! are equal.

use crate::client::{Core, member_flags};
use chrono::{DateTime, Utc};
use indexmap::IndexMap;
use serde_json::Value;
use std::sync::{Arc, PoisonError, RwLock, Weak};

/// The number of a person, a server, a channel or a message. A thread that starts from a message has
/// the number of this message.
pub type Id = u64;

/// Data that changes while others read it. The lock lives only as long as the closure.
#[derive(Debug, Default)]
pub struct Cell<T>(RwLock<T>);

impl<T> Cell<T> {
    pub const fn new(value: T) -> Self {
        Self(RwLock::new(value))
    }

    pub fn read<R>(&self, look: impl FnOnce(&T) -> R) -> R {
        look(&self.0.read().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn write<R>(&self, change: impl FnOnce(&mut T) -> R) -> R {
        change(&mut self.0.write().unwrap_or_else(PoisonError::into_inner))
    }
}

impl<T: Clone> Cell<T> {
    pub fn get(&self) -> T {
        self.read(T::clone)
    }
}

/// The number in `data[key]`: Discord writes it as a text.
pub fn id_in(data: &Value, key: &str) -> Option<Id> {
    match &data[key] {
        Value::String(text) => text.parse().ok(),
        Value::Number(number) => number.as_u64(),
        _ => None,
    }
}

pub fn text_in(data: &Value, key: &str) -> Option<String> {
    data[key].as_str().map(str::to_owned)
}

pub fn list_in<'a>(data: &'a Value, key: &str) -> &'a [Value] {
    data[key].as_array().map_or(&[], Vec::as_slice)
}

pub fn time_in(data: &Value, key: &str) -> Option<DateTime<Utc>> {
    let text = data[key].as_str()?;
    DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|time| time.with_timezone(&Utc))
}

fn ids(data: &Value, key: &str) -> Vec<Id> {
    list_in(data, key)
        .iter()
        .filter_map(|id| id.as_str()?.parse().ok())
        .collect()
}

pub fn made_at(id: Id) -> Option<DateTime<Utc>> {
    DateTime::from_timestamp_millis(crate::snowflake_millis(id))
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UserData {
    pub name: String,
    pub discriminator: String,
    pub global_name: Option<String>,
    pub avatar: Option<String>,
    pub bot: bool,
    pub system: bool,
    pub public_flags: u64,
}

#[derive(Debug)]
pub struct User {
    pub id: Id,
    pub data: Cell<UserData>,
}

impl User {
    pub fn new(data: &Value) -> Self {
        let user = Self {
            id: id_in(data, "id").unwrap_or_default(),
            data: Cell::default(),
        };
        user.update(data);
        user
    }

    pub fn update(&self, data: &Value) {
        let new = UserData {
            name: text_in(data, "username").unwrap_or_default(),
            discriminator: text_in(data, "discriminator").unwrap_or_else(|| "0".to_owned()),
            global_name: text_in(data, "global_name"),
            avatar: text_in(data, "avatar"),
            bot: data["bot"].as_bool().unwrap_or(false),
            system: data["system"].as_bool().unwrap_or(false),
            public_flags: data["public_flags"].as_u64().unwrap_or(0),
        };
        self.data.write(|user| *user = new);
    }

    pub fn display_name(&self) -> String {
        self.data.read(|user| {
            user.global_name
                .clone()
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| user.name.clone())
        })
    }

    /// `str(user)`: the name, for old accounts and bots with their four digits.
    pub fn tag(&self) -> String {
        self.data.read(|user| {
            if user.discriminator == "0" {
                user.name.clone()
            } else {
                format!("{}#{}", user.name, user.discriminator)
            }
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct MemberData {
    pub nick: Option<String>,
    pub roles: Vec<Id>,
    pub joined_at: Option<DateTime<Utc>>,
    pub premium_since: Option<DateTime<Utc>>,
    pub timed_out_until: Option<DateTime<Utc>>,
    pub avatar: Option<String>,
    pub pending: bool,
    pub flags: u64,
    pub permissions: Option<u64>,
}

/// A person in a server.
#[derive(Debug)]
pub struct Member {
    pub user: Arc<User>,
    pub guild_id: Id,
    guild: Weak<Guild>,
    pub data: Cell<MemberData>,
}

impl Member {
    pub fn new(user: Arc<User>, guild: &Arc<Guild>, data: &Value) -> Self {
        let member = MemberData {
            nick: text_in(data, "nick"),
            roles: ids(data, "roles"),
            joined_at: time_in(data, "joined_at"),
            premium_since: time_in(data, "premium_since"),
            timed_out_until: time_in(data, "communication_disabled_until"),
            avatar: text_in(data, "avatar"),
            pending: data["pending"].as_bool().unwrap_or(false),
            flags: data["flags"].as_u64().unwrap_or(0),
            permissions: id_in(data, "permissions"),
        };
        Self {
            user,
            guild_id: guild.id,
            guild: Arc::downgrade(guild),
            data: Cell::new(member),
        }
    }

    pub fn guild(&self) -> Option<Arc<Guild>> {
        self.guild.upgrade()
    }

    /// Takes over what a message says about its author.
    pub fn update_from_message(&self, data: &Value) {
        self.data.write(|member| {
            member.joined_at = time_in(data, "joined_at");
            member.premium_since = time_in(data, "premium_since");
            member.roles = ids(data, "roles");
            member.nick = text_in(data, "nick");
            member.pending = data["pending"].as_bool().unwrap_or(false);
            member.timed_out_until = time_in(data, "communication_disabled_until");
            member.flags = data["flags"].as_u64().unwrap_or(0);
        });
    }

    pub fn update(&self, data: &Value) {
        self.data.write(|member| {
            if data.get("nick").is_some() {
                member.nick = text_in(data, "nick");
            }
            if let Some(pending) = data["pending"].as_bool() {
                member.pending = pending;
            }
            member.premium_since = time_in(data, "premium_since");
            member.timed_out_until = time_in(data, "communication_disabled_until");
            member.roles = ids(data, "roles");
            member.avatar = text_in(data, "avatar");
            member.flags = data["flags"].as_u64().unwrap_or(0);
        });
    }

    /// The member as it was before a change.
    pub fn copy(&self) -> Self {
        Self {
            user: Arc::clone(&self.user),
            guild_id: self.guild_id,
            guild: Weak::clone(&self.guild),
            data: Cell::new(self.data.get()),
        }
    }

    pub fn display_name(&self) -> String {
        self.data
            .read(|member| member.nick.clone())
            .filter(|nick| !nick.is_empty())
            .unwrap_or_else(|| self.user.display_name())
    }

    /// The roles, from the lowest to the highest. The role of everybody is one of them.
    pub fn roles(&self) -> Vec<Arc<Role>> {
        let Some(guild) = self.guild() else {
            return Vec::new();
        };
        let mut roles: Vec<_> = self.data.read(|member| {
            member
                .roles
                .iter()
                .filter_map(|id| guild.role(*id))
                .collect()
        });
        roles.extend(guild.role(guild.id));
        roles.sort_by_key(|role| role.rank(guild.id));
        roles
    }

    pub fn voice(&self) -> Option<Arc<VoiceState>> {
        self.guild()?.voice_state(self.user.id)
    }
}

/// Somebody who writes: a member of the server, or a person without a server.
#[derive(Debug, Clone)]
pub enum Person {
    User(Arc<User>),
    Member(Arc<Member>),
}

impl Person {
    pub fn user(&self) -> &Arc<User> {
        match self {
            Self::User(user) => user,
            Self::Member(member) => &member.user,
        }
    }

    pub fn id(&self) -> Id {
        self.user().id
    }

    pub fn display_name(&self) -> String {
        match self {
            Self::User(user) => user.display_name(),
            Self::Member(member) => member.display_name(),
        }
    }

    pub fn is_bot(&self) -> bool {
        self.user().data.read(|user| user.bot)
    }

    pub fn member(&self) -> Option<&Arc<Member>> {
        match self {
            Self::User(_) => None,
            Self::Member(member) => Some(member),
        }
    }
}

impl PartialEq for Person {
    fn eq(&self, other: &Self) -> bool {
        self.id() == other.id()
    }
}

#[derive(Debug, Clone, Default)]
pub struct RoleData {
    pub name: String,
    pub position: i64,
    pub permissions: u64,
    pub color: u64,
    pub managed: bool,
    pub mentionable: bool,
    pub hoist: bool,
}

#[derive(Debug)]
pub struct Role {
    pub id: Id,
    pub guild_id: Id,
    pub data: Cell<RoleData>,
}

impl Role {
    pub fn new(guild_id: Id, data: &Value) -> Self {
        let role = Self {
            id: id_in(data, "id").unwrap_or_default(),
            guild_id,
            data: Cell::default(),
        };
        role.update(data);
        role
    }

    pub fn update(&self, data: &Value) {
        let flag = |key: &str| data[key].as_bool().unwrap_or(false);
        let new = RoleData {
            name: text_in(data, "name").unwrap_or_default(),
            position: data["position"].as_i64().unwrap_or(0),
            permissions: id_in(data, "permissions").unwrap_or(0),
            color: data["color"].as_u64().unwrap_or(0),
            managed: flag("managed"),
            mentionable: flag("mentionable"),
            hoist: flag("hoist"),
        };
        self.data.write(|role| *role = new);
    }

    /// The order of roles: the role of everybody is the lowest, and of two roles in one place the
    /// older one is higher.
    fn rank(&self, guild: Id) -> (bool, i64, std::cmp::Reverse<Id>) {
        (
            self.id != guild,
            self.data.read(|role| role.position),
            std::cmp::Reverse(self.id),
        )
    }
}

/// Where somebody is in the voice channels of a server.
#[derive(Debug, Clone, Default)]
pub struct VoiceState {
    pub session_id: Option<String>,
    pub channel: Option<Arc<Channel>>,
}

/// The kinds of channels, with their numbers and names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Direct,
    Voice,
    Group,
    Category,
    News,
    NewsThread,
    PublicThread,
    PrivateThread,
    Stage,
    Forum,
    Media,
    /// A channel of which only the id is known.
    Partial,
}

impl Kind {
    pub fn from_number(number: i64) -> Option<Self> {
        Some(match number {
            0 => Self::Text,
            1 => Self::Direct,
            2 => Self::Voice,
            3 => Self::Group,
            4 => Self::Category,
            5 => Self::News,
            10 => Self::NewsThread,
            11 => Self::PublicThread,
            12 => Self::PrivateThread,
            13 => Self::Stage,
            15 => Self::Forum,
            16 => Self::Media,
            _ => return None,
        })
    }

    /// The number and the name in `discord.ChannelType`.
    pub const fn number_and_name(self) -> Option<(i64, &'static str)> {
        Some(match self {
            Self::Text => (0, "text"),
            Self::Direct => (1, "private"),
            Self::Voice => (2, "voice"),
            Self::Group => (3, "group"),
            Self::Category => (4, "category"),
            Self::News => (5, "news"),
            Self::NewsThread => (10, "news_thread"),
            Self::PublicThread => (11, "public_thread"),
            Self::PrivateThread => (12, "private_thread"),
            Self::Stage => (13, "stage_voice"),
            Self::Forum => (15, "forum"),
            Self::Media => (16, "media"),
            Self::Partial => return None,
        })
    }

    /// The class of such a channel in `discord.py`.
    pub const fn class(self) -> &'static str {
        match self {
            Self::Text | Self::News => "discord:TextChannel",
            Self::Direct => "discord:DMChannel",
            Self::Group => "discord:GroupChannel",
            Self::Voice => "discord:VoiceChannel",
            Self::Stage => "discord:StageChannel",
            Self::Category => "discord:CategoryChannel",
            Self::Forum | Self::Media => "discord:ForumChannel",
            Self::NewsThread | Self::PublicThread | Self::PrivateThread => "discord:Thread",
            Self::Partial => "discord:PartialMessageable",
        }
    }

    pub const fn is_thread(self) -> bool {
        matches!(
            self,
            Self::NewsThread | Self::PublicThread | Self::PrivateThread
        )
    }

    pub const fn is_text(self) -> bool {
        matches!(self, Self::Text | Self::News)
    }

    pub const fn is_forum(self) -> bool {
        matches!(self, Self::Forum | Self::Media)
    }
}

/// What only a thread has.
#[derive(Debug, Clone, Default)]
pub struct ThreadData {
    pub owner_id: Option<Id>,
    pub archived: bool,
    pub locked: bool,
    pub archive_timestamp: Option<DateTime<Utc>>,
    pub auto_archive_duration: i64,
    pub created_at: Option<DateTime<Utc>>,
    pub message_count: i64,
    pub member_count: i64,
    pub applied_tags: Vec<Id>,
}

impl ThreadData {
    fn take_metadata(&mut self, data: &Value) {
        let metadata = &data["thread_metadata"];
        if metadata.is_object() {
            self.archived = metadata["archived"].as_bool().unwrap_or(false);
            self.locked = metadata["locked"].as_bool().unwrap_or(false);
            self.archive_timestamp = time_in(metadata, "archive_timestamp");
            self.auto_archive_duration = metadata["auto_archive_duration"].as_i64().unwrap_or(0);
            self.created_at = time_in(metadata, "create_timestamp");
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ChannelData {
    pub name: Option<String>,
    pub topic: Option<String>,
    pub position: i64,
    /// The channel of a thread, or the category of a channel.
    pub parent_id: Option<Id>,
    pub nsfw: bool,
    pub slowmode: i64,
    pub flags: u64,
    pub last_message_id: Option<Id>,
    /// After how many minutes a new thread goes to the archive.
    pub archive_after: Option<i64>,
    pub overwrites: Vec<Value>,
    pub tags: Vec<Value>,
    pub thread: Option<ThreadData>,
}

/// A channel of a server, a thread, or a chat with one person.
#[derive(Debug)]
pub struct Channel {
    pub id: Id,
    pub guild_id: Option<Id>,
    guild: Weak<Guild>,
    core: Weak<Core>,
    /// The other people of a chat without a server.
    pub recipients: Vec<Arc<User>>,
    kind: Cell<Kind>,
    pub data: Cell<ChannelData>,
}

impl Channel {
    /// A channel or a thread of a server.
    pub fn new(core: &Arc<Core>, guild: &Arc<Guild>, kind: Kind, data: &Value) -> Self {
        let channel = Self {
            id: id_in(data, "id").unwrap_or_default(),
            guild_id: Some(guild.id),
            guild: Arc::downgrade(guild),
            core: Arc::downgrade(core),
            recipients: Vec::new(),
            kind: Cell::new(kind),
            data: Cell::default(),
        };
        if kind.is_thread() {
            let thread = ThreadData {
                owner_id: id_in(data, "owner_id"),
                message_count: data["message_count"].as_i64().unwrap_or(0),
                member_count: data["member_count"].as_i64().unwrap_or(0),
                ..ThreadData::default()
            };
            channel.data.write(|channel| {
                channel.parent_id = id_in(data, "parent_id");
                channel.last_message_id = id_in(data, "last_message_id");
                channel.thread = Some(thread);
            });
        }
        channel.update(data);
        channel
    }

    /// A chat without a server. Without `recipients` it was made from a message.
    pub fn direct(
        core: &Arc<Core>,
        id: Id,
        kind: Kind,
        recipients: Vec<Arc<User>>,
        name: Option<String>,
    ) -> Self {
        Self {
            id,
            guild_id: None,
            guild: Weak::new(),
            core: Arc::downgrade(core),
            recipients,
            kind: Cell::new(kind),
            data: Cell::new(ChannelData {
                name,
                ..ChannelData::default()
            }),
        }
    }

    /// A channel that this client does not know.
    pub fn partial(core: &Arc<Core>, id: Id, guild_id: Option<Id>) -> Self {
        let guild = guild_id
            .and_then(|id| core.guild(id))
            .map_or_else(Weak::new, |guild| Arc::downgrade(&guild));
        Self {
            id,
            guild_id,
            guild,
            core: Arc::downgrade(core),
            recipients: Vec::new(),
            kind: Cell::new(Kind::Partial),
            data: Cell::default(),
        }
    }

    pub fn update(&self, data: &Value) {
        if let Some(kind) = data["type"].as_i64().and_then(Kind::from_number)
            && !self.kind().is_thread()
        {
            self.kind.write(|own| *own = kind);
        }
        let thread = self.kind().is_thread();
        self.data.write(|channel| {
            if data.get("name").is_some() {
                channel.name = text_in(data, "name");
            }
            channel.slowmode = data["rate_limit_per_user"].as_i64().unwrap_or(0);
            channel.flags = data["flags"].as_u64().unwrap_or(0);
            if thread {
                let own = channel.thread.get_or_insert_default();
                own.applied_tags = ids(data, "applied_tags");
                own.take_metadata(data);
                return;
            }
            channel.topic = text_in(data, "topic");
            channel.position = data["position"].as_i64().unwrap_or(0);
            channel.parent_id = id_in(data, "parent_id");
            channel.nsfw = data["nsfw"].as_bool().unwrap_or(false);
            channel.archive_after = Some(
                data.get("default_auto_archive_duration")
                    .map_or(1440, |time| time.as_i64().unwrap_or(0)),
            );
            channel.last_message_id = id_in(data, "last_message_id");
            channel.overwrites = list_in(data, "permission_overwrites").to_vec();
            channel.tags = list_in(data, "available_tags").to_vec();
        });
    }

    /// The channel as it was before a change.
    pub fn copy(&self) -> Self {
        Self {
            id: self.id,
            guild_id: self.guild_id,
            guild: Weak::clone(&self.guild),
            core: Weak::clone(&self.core),
            recipients: self.recipients.clone(),
            kind: Cell::new(self.kind()),
            data: Cell::new(self.data.get()),
        }
    }

    pub fn kind(&self) -> Kind {
        self.kind.get()
    }

    pub fn guild(&self) -> Option<Arc<Guild>> {
        self.guild.upgrade()
    }

    pub fn core(&self) -> Option<Arc<Core>> {
        self.core.upgrade()
    }

    pub fn name(&self) -> Option<String> {
        self.data.read(|channel| channel.name.clone())
    }

    /// The channel in which this thread is.
    pub fn parent(&self) -> Option<Arc<Self>> {
        let parent = self
            .kind()
            .is_thread()
            .then(|| self.data.read(|channel| channel.parent_id))
            .flatten()?;
        self.guild()?.channel(parent)
    }

    /// The other person of a direct chat.
    pub fn recipient(&self) -> Option<&Arc<User>> {
        self.recipients.first()
    }

    /// The threads of this channel that are not in the archive.
    pub fn threads(&self) -> Vec<Arc<Self>> {
        let mut threads = self.guild().map_or_default(|guild| guild.threads());
        threads.retain(|thread| thread.data.read(|data| data.parent_id) == Some(self.id));
        threads
    }

    /// Who is in this voice channel, also people of whom only the id is known.
    pub fn voice_states(&self) -> Vec<(Id, Arc<VoiceState>)> {
        let Some(guild) = self.guild() else {
            return Vec::new();
        };
        let mut states = guild.data.read(|guild| {
            guild
                .voice_states
                .iter()
                .map(|(id, state)| (*id, Arc::clone(state)))
                .collect::<Vec<_>>()
        });
        states.retain(|(_, state)| {
            state
                .channel
                .as_ref()
                .is_some_and(|channel| channel.id == self.id)
        });
        states
    }

    /// The members in this voice channel.
    pub fn voice_members(&self) -> Vec<Arc<Member>> {
        let Some(guild) = self.guild() else {
            return Vec::new();
        };
        self.voice_states()
            .into_iter()
            .filter_map(|(id, _)| guild.member(id))
            .collect()
    }
}

impl PartialEq for Channel {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.kind().class() == other.kind().class()
    }
}

#[derive(Debug, Clone, Default)]
pub struct GuildData {
    pub name: String,
    pub owner_id: Option<Id>,
    pub member_count: Option<u64>,
    pub premium_tier: u64,
    pub features: Vec<String>,
    /// `None` when Discord did not say it: then the bot has just joined.
    pub unavailable: Option<bool>,
    pub roles: IndexMap<Id, Arc<Role>>,
    pub channels: IndexMap<Id, Arc<Channel>>,
    pub threads: IndexMap<Id, Arc<Channel>>,
    pub members: IndexMap<Id, Arc<Member>>,
    pub voice_states: IndexMap<Id, Arc<VoiceState>>,
}

/// A server.
#[derive(Debug)]
pub struct Guild {
    pub id: Id,
    core: Weak<Core>,
    pub data: Cell<GuildData>,
}

impl PartialEq for Guild {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Guild {
    pub fn new(core: &Arc<Core>, data: &Value) -> Arc<Self> {
        let guild = Arc::new(Self {
            id: id_in(data, "id").unwrap_or_default(),
            core: Arc::downgrade(core),
            data: Cell::default(),
        });
        guild.update(core, data);
        guild
    }

    /// Takes over what Discord sent about the server. What is not in it stays, but for the roles.
    pub fn update(self: &Arc<Self>, core: &Arc<Core>, data: &Value) {
        let roles = list_in(data, "roles")
            .iter()
            .map(|role| Arc::new(Role::new(self.id, role)));
        let roles = roles.map(|role| (role.id, role)).collect();
        let channels = list_in(data, "channels").iter().filter_map(|channel| {
            let kind = Kind::from_number(channel["type"].as_i64()?)?;
            (!kind.is_thread()).then(|| Arc::new(Channel::new(core, self, kind, channel)))
        });
        let channels: Vec<_> = channels.collect();
        self.data.write(|guild| {
            if let Some(count) = data["member_count"].as_u64() {
                guild.member_count = Some(count);
            }
            guild.name = text_in(data, "name").unwrap_or_default();
            guild.owner_id = id_in(data, "owner_id");
            guild.premium_tier = data["premium_tier"].as_u64().unwrap_or(0);
            guild.features = list_in(data, "features")
                .iter()
                .filter_map(|name| name.as_str().map(str::to_owned))
                .collect();
            guild.unavailable = Some(data["unavailable"].as_bool().unwrap_or(false));
            guild.roles = roles;
            guild
                .channels
                .extend(channels.into_iter().map(|channel| (channel.id, channel)));
        });
        for state in list_in(data, "voice_states") {
            self.update_voice(core, state);
        }
        let flags = core.cached_members();
        for one in list_in(data, "members") {
            let member = Arc::new(core.member(self, one));
            let id = member.user.id;
            let in_voice = flags & member_flags::VOICE != 0
                && self.data.read(|guild| guild.voice_states.contains_key(&id));
            if flags & member_flags::JOINED != 0 || core.own_id() == Some(id) || in_voice {
                self.add_member(member);
            }
        }
        for thread in list_in(data, "threads") {
            self.store_thread(core, thread);
        }
    }

    pub fn core(&self) -> Option<Arc<Core>> {
        self.core.upgrade()
    }

    pub fn name(&self) -> String {
        self.data.read(|guild| guild.name.clone())
    }

    pub fn role(&self, id: Id) -> Option<Arc<Role>> {
        self.data.read(|guild| guild.roles.get(&id).cloned())
    }

    pub fn channel(&self, id: Id) -> Option<Arc<Channel>> {
        self.data.read(|guild| guild.channels.get(&id).cloned())
    }

    pub fn thread(&self, id: Id) -> Option<Arc<Channel>> {
        self.data.read(|guild| guild.threads.get(&id).cloned())
    }

    pub fn channel_or_thread(&self, id: Id) -> Option<Arc<Channel>> {
        self.data.read(|guild| {
            guild
                .channels
                .get(&id)
                .or_else(|| guild.threads.get(&id))
                .cloned()
        })
    }

    pub fn threads(&self) -> Vec<Arc<Channel>> {
        self.data
            .read(|guild| guild.threads.values().cloned().collect())
    }

    pub fn member(&self, id: Id) -> Option<Arc<Member>> {
        self.data.read(|guild| guild.members.get(&id).cloned())
    }

    pub fn members(&self) -> Vec<Arc<Member>> {
        self.data
            .read(|guild| guild.members.values().cloned().collect())
    }

    pub fn voice_state(&self, id: Id) -> Option<Arc<VoiceState>> {
        self.data.read(|guild| guild.voice_states.get(&id).cloned())
    }

    /// The text channels in the order in which Discord shows them.
    pub fn text_channels(&self) -> Vec<Arc<Channel>> {
        self.sorted(Kind::is_text)
    }

    pub fn forums(&self) -> Vec<Arc<Channel>> {
        self.sorted(Kind::is_forum)
    }

    fn sorted(&self, wanted: impl Fn(Kind) -> bool) -> Vec<Arc<Channel>> {
        let mut channels: Vec<_> = self.data.read(|guild| {
            guild
                .channels
                .values()
                .filter(|channel| wanted(channel.kind()))
                .cloned()
                .collect()
        });
        channels.sort_by_key(|channel| (channel.data.read(|data| data.position), channel.id));
        channels
    }

    /// How large a file in this server can be, in bytes.
    pub fn file_limit(&self) -> u64 {
        const MIB: u64 = 1024 * 1024;
        match self.data.read(|guild| guild.premium_tier) {
            2 => 50 * MIB,
            3 => 100 * MIB,
            _ => 10 * MIB,
        }
    }

    pub fn add_member(&self, member: Arc<Member>) {
        self.data
            .write(|guild| guild.members.insert(member.user.id, member));
    }

    pub fn remove_member(&self, id: Id) -> Option<Arc<Member>> {
        self.data.write(|guild| guild.members.shift_remove(&id))
    }

    pub fn add_channel(&self, channel: Arc<Channel>) {
        self.data.write(|guild| {
            let all = if channel.kind().is_thread() {
                &mut guild.threads
            } else {
                &mut guild.channels
            };
            all.insert(channel.id, channel);
        });
    }

    /// Makes a new object for this thread, in place of the one that is there.
    pub fn store_thread(self: &Arc<Self>, core: &Arc<Core>, data: &Value) -> Arc<Channel> {
        let thread = Arc::new(self.make_thread(core, data));
        self.add_channel(Arc::clone(&thread));
        thread
    }

    pub fn make_thread(self: &Arc<Self>, core: &Arc<Core>, data: &Value) -> Channel {
        let kind = data["type"]
            .as_i64()
            .and_then(Kind::from_number)
            .filter(|kind| kind.is_thread());
        Channel::new(core, self, kind.unwrap_or(Kind::PublicThread), data)
    }

    /// Whether all members of the server are known here.
    pub fn is_complete(&self) -> bool {
        self.data.read(|guild| {
            guild
                .member_count
                .is_some_and(|count| count == guild.members.len() as u64)
        })
    }

    /// Takes over where somebody is now. The answer is the member with the state before and after.
    pub fn update_voice(
        self: &Arc<Self>,
        core: &Arc<Core>,
        data: &Value,
    ) -> Option<(Arc<Member>, Arc<VoiceState>, Arc<VoiceState>)> {
        let user = id_in(data, "user_id")?;
        let channel = id_in(data, "channel_id").and_then(|id| self.channel(id));
        let (before, after) = self.data.write(|guild| {
            let known = guild.voice_states.get(&user).cloned();
            let session = known.as_ref().map_or_else(
                || text_in(data, "session_id"),
                |state| state.session_id.clone(),
            );
            let after = Arc::new(VoiceState {
                session_id: session,
                channel: channel.clone(),
            });
            // `discord.py` keeps the entry of somebody whom it did not know, also without a channel.
            if channel.is_none() && known.is_some() {
                guild.voice_states.shift_remove(&user);
            } else {
                guild.voice_states.insert(user, Arc::clone(&after));
            }
            let unknown = || {
                Arc::new(VoiceState {
                    session_id: text_in(data, "session_id"),
                    channel: None,
                })
            };
            (known.unwrap_or_else(unknown), after)
        });
        let from_data = || {
            data["member"]
                .is_object()
                .then(|| Arc::new(core.member(self, &data["member"])))
        };
        let member = self.member(user).or_else(from_data)?;
        Some((member, before, after))
    }
}
