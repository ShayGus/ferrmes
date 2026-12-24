//! The bot: it logs in, keeps the live connection, knows the servers and people, and tells Hermes what happens.

use crate::{
    commands::Tree,
    error::{Error, Kind, Result},
    gateway::{Backoff, End, Event, GATEWAY, Link, Session, random},
    http::{Http, Options, Route},
    interaction::Interaction,
    message::Message,
    model::{
        Channel, Guild, Id, Kind as Place, Member, Person, Role, User, id_in, list_in, text_in,
    },
    net::Body,
    send::{AllowedMentions, Draft},
    ui::Store,
};
use ferrmes_objects as objects;
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
    task::{Context, Waker},
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot, watch},
    task::AbortHandle,
};
use twilight_gateway::queue::InMemoryQueue;

/// The bits of what a bot wants to hear.
pub mod intents {
    pub const GUILDS: u64 = 1;
    pub const MEMBERS: u64 = 1 << 1;
    pub const VOICE_STATES: u64 = 1 << 7;
    pub const GUILD_MESSAGES: u64 = 1 << 9;
    pub const DM_MESSAGES: u64 = 1 << 12;
    pub const PRESENCES: u64 = 1 << 8;
    pub const MESSAGE_CONTENT: u64 = 1 << 15;
    /// Everything for which Discord wants no permission.
    pub const DEFAULT: u64 = 53_575_421;
}

/// Which members this client keeps.
pub mod member_flags {
    pub const VOICE: u64 = 1;
    pub const JOINED: u64 = 1 << 1;
}

/// How many messages this client keeps, to know them when somebody changes them.
const MESSAGES: usize = 1000;
/// Without a new server for this time, all servers of the bot are there.
const READY_PAUSE: Duration = Duration::from_secs(2);
const OPEN_TIME: Duration = Duration::from_mins(1);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Something that happened. The name of `discord.py` for it is in [`Happened::name`].
#[derive(Debug, Clone)]
pub enum Happened {
    Connected,
    Ready,
    Resumed,
    Disconnected,
    /// The name of an event, before anything else is done with it.
    Heard(String),
    Message(Arc<Message>),
    MessageEdited(Arc<Message>, Arc<Message>),
    MessageDeleted(Arc<Message>),
    ThreadCreated(Arc<Channel>),
    ThreadJoined(Arc<Channel>),
    /// A changed thread as Discord sent it, also one that this client does not know.
    ThreadData(Value),
    ThreadChanged(Arc<Channel>, Arc<Channel>),
    ThreadDeleted(Arc<Channel>),
    Voice(
        Arc<Member>,
        Arc<crate::model::VoiceState>,
        Arc<crate::model::VoiceState>,
    ),
    Interaction(Arc<Interaction>),
    GuildJoined(Arc<Guild>),
    GuildAvailable(Arc<Guild>),
    GuildRemoved(Arc<Guild>),
}

impl Happened {
    /// The name of the function that `discord.py` calls, without `on_`.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Connected => "connect",
            Self::Ready => "ready",
            Self::Resumed => "resumed",
            Self::Disconnected => "disconnect",
            Self::Heard(_) => "socket_event_type",
            Self::Message(_) => "message",
            Self::MessageEdited(..) => "message_edit",
            Self::MessageDeleted(_) => "message_delete",
            Self::ThreadCreated(_) => "thread_create",
            Self::ThreadJoined(_) => "thread_join",
            Self::ThreadData(_) => "raw_thread_update",
            Self::ThreadChanged(..) => "thread_update",
            Self::ThreadDeleted(_) => "thread_delete",
            Self::Voice(..) => "voice_state_update",
            Self::Interaction(_) => "interaction",
            Self::GuildJoined(_) => "guild_join",
            Self::GuildAvailable(_) => "guild_available",
            Self::GuildRemoved(_) => "guild_remove",
        }
    }
}

/// What the owner of the bot does when something happens.
pub type Listener = Arc<dyn Fn(Happened) -> BoxFuture<'static, objects::Result<()>> + Send + Sync>;

/// What the voice connection of a server hears from the live connection.
#[derive(Debug, Clone)]
pub enum VoiceNews {
    /// The voice state of the bot itself.
    State(Value),
    /// The voice server of Discord.
    Server(Value),
}

pub struct Settings {
    pub intents: u64,
    pub allowed_mentions: Option<AllowedMentions>,
    pub gateway: String,
    pub http: Options,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            intents: intents::DEFAULT,
            allowed_mentions: None,
            gateway: GATEWAY.to_owned(),
            http: Options::default(),
        }
    }
}

/// Waits for all members of a server.
struct Chunk {
    guild: Id,
    nonce: String,
    waiting: Vec<oneshot::Sender<()>>,
}

#[derive(Default)]
struct Cache {
    user: Option<Arc<User>>,
    users: HashMap<Id, Weak<User>>,
    guilds: indexmap::IndexMap<Id, Arc<Guild>>,
    messages: VecDeque<Arc<Message>>,
}

/// All that the parts of the client share.
pub struct Core {
    pub http: Http,
    pub allowed_mentions: Option<AllowedMentions>,
    pub views: Arc<Store>,
    pub tree: Arc<Tree>,
    intents: u64,
    gateway: String,
    cache: Mutex<Cache>,
    application: Mutex<Option<Value>>,
    application_id: Mutex<Option<Id>>,
    listeners: Mutex<Vec<(String, Listener)>>,
    link: Mutex<Option<Arc<Link>>>,
    ready: watch::Sender<bool>,
    /// While the bot starts, its servers go here.
    starting: Mutex<Option<mpsc::UnboundedSender<Arc<Guild>>>>,
    ready_task: Mutex<Option<AbortHandle>>,
    chunks: Mutex<Vec<Chunk>>,
    voice: Mutex<HashMap<Id, mpsc::UnboundedSender<VoiceNews>>>,
    closed: watch::Sender<bool>,
    /// This object itself, for its parts.
    pub(crate) me: Weak<Self>,
}

impl std::fmt::Debug for Core {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        to.debug_struct("Core")
            .field("user", &self.own_id())
            .finish_non_exhaustive()
    }
}

impl Core {
    pub fn new(settings: Settings) -> Result<Arc<Self>> {
        if settings.intents & intents::GUILDS == 0 {
            tracing::warn!(
                "Guilds intent seems to be disabled. This may cause state related issues."
            );
        }
        let http = Http::new(&settings.http)?;
        Ok(Arc::new_cyclic(|me| Self {
            http,
            allowed_mentions: settings.allowed_mentions,
            views: Arc::default(),
            tree: Tree::new(me),
            intents: settings.intents,
            gateway: settings.gateway,
            cache: Mutex::default(),
            application: Mutex::default(),
            application_id: Mutex::default(),
            listeners: Mutex::default(),
            link: Mutex::default(),
            ready: watch::Sender::new(false),
            starting: Mutex::default(),
            ready_task: Mutex::default(),
            chunks: Mutex::default(),
            voice: Mutex::default(),
            closed: watch::Sender::new(false),
            me: Weak::clone(me),
        }))
    }

    pub const fn cached_members(&self) -> u64 {
        let voice = if self.intents & intents::VOICE_STATES == 0 {
            0
        } else {
            member_flags::VOICE
        };
        let joined = if self.intents & intents::MEMBERS == 0 {
            0
        } else {
            member_flags::JOINED
        };
        voice | joined
    }

    pub const fn intents(&self) -> u64 {
        self.intents
    }

    /// Calls `listener` for each event with this name, such as `message`.
    pub fn listen(&self, name: &str, listener: Listener) {
        lock(&self.listeners).push((name.to_owned(), listener));
    }

    /// The same, in place of the function that was there before.
    pub fn listen_only(&self, name: &str, listener: Listener) {
        let mut listeners = lock(&self.listeners);
        match listeners.iter_mut().find(|(known, _)| known == name) {
            Some((_, known)) => *known = listener,
            None => listeners.push((name.to_owned(), listener)),
        }
    }

    /// Tells the listeners what happened. Each one runs until it first has to wait before the next event comes in, so
    /// they start in the order of the events.
    fn tell(&self, what: &Happened) {
        let name = what.name();
        let listeners: Vec<_> = {
            let listeners = lock(&self.listeners);
            let listeners = listeners.iter().filter(|(known, _)| known == name);
            listeners
                .map(|(_, listener)| Arc::clone(listener))
                .collect()
        };
        for listener in listeners {
            let what = what.clone();
            let mut work: BoxFuture<'static, ()> = Box::pin(async move {
                let name = what.name();
                if let Err(error) = listener(what).await {
                    tracing::error!("Ignoring exception in on_{name}: {error}");
                }
            });
            if work
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
                .is_pending()
            {
                tokio::spawn(work);
            }
        }
    }

    pub fn user(&self, data: &Value, keep: bool) -> Arc<User> {
        let id = id_in(data, "id").unwrap_or_default();
        let is_shared = self.intents & intents::MEMBERS != 0;
        let mut cache = lock(&self.cache);
        if is_shared && let Some(user) = cache.users.get(&id).and_then(Weak::upgrade) {
            return user;
        }
        let user = Arc::new(User::new(data));
        if is_shared && keep {
            if cache.users.len() == cache.users.capacity() {
                cache.users.retain(|_, user| user.strong_count() > 0);
            }
            cache.users.insert(id, Arc::downgrade(&user));
        }
        user
    }

    /// Makes a member from its data. The caller decides whether the server keeps it.
    pub fn member(&self, guild: &Arc<Guild>, data: &Value) -> Member {
        Member::new(self.user(&data["user"], true), guild, data)
    }

    pub fn own_user(&self) -> Option<Arc<User>> {
        lock(&self.cache).user.clone()
    }

    pub fn own_id(&self) -> Option<Id> {
        self.own_user().map(|user| user.id)
    }

    pub fn guild(&self, id: Id) -> Option<Arc<Guild>> {
        lock(&self.cache).guilds.get(&id).cloned()
    }

    pub fn guilds(&self) -> Vec<Arc<Guild>> {
        lock(&self.cache).guilds.values().cloned().collect()
    }

    pub fn channel(&self, id: Id) -> Option<Arc<Channel>> {
        self.guilds()
            .iter()
            .find_map(|guild| guild.channel_or_thread(id))
    }

    fn message(&self, id: Id) -> Option<Arc<Message>> {
        lock(&self.cache)
            .messages
            .iter()
            .rev()
            .find(|message| message.id == id)
            .cloned()
    }

    pub fn application_id(&self) -> Option<Id> {
        *lock(&self.application_id)
    }

    /// What Discord says about the application of the bot.
    pub fn application(&self) -> Option<Value> {
        lock(&self.application).clone()
    }

    pub async fn application_info(&self) -> Result<Value> {
        self.http.get("/oauth2/applications/@me", &[]).await
    }

    /// The channel in which a message is. `guild` is used in place of the one in the message.
    pub fn place_of(self: &Arc<Self>, data: &Value, guild: Option<Id>) -> Arc<Channel> {
        let id = id_in(data, "channel_id").unwrap_or_default();
        let Some(guild_id) = guild.or_else(|| id_in(data, "guild_id")) else {
            return Arc::new(Channel::direct(self, id, Place::Direct, Vec::new(), None));
        };
        let known = self
            .guild(guild_id)
            .and_then(|guild| guild.channel_or_thread(id));
        known.unwrap_or_else(|| Arc::new(Channel::partial(self, id, Some(guild_id))))
    }

    /// Makes a channel from the data of Discord, for one that is not known.
    pub fn make_channel(
        self: &Arc<Self>,
        data: &Value,
        guild: Option<&Arc<Guild>>,
    ) -> Option<Arc<Channel>> {
        let kind = Place::from_number(data["type"].as_i64()?)?;
        if matches!(kind, Place::Direct | Place::Group) {
            let own = self.own_id();
            let people = list_in(data, "recipients")
                .iter()
                .map(|one| self.user(one, true));
            let people = people
                .filter(|user| kind == Place::Direct || Some(user.id) != own)
                .collect();
            let id = id_in(data, "id")?;
            return Some(Arc::new(Channel::direct(
                self,
                id,
                kind,
                people,
                text_in(data, "name"),
            )));
        }
        Some(Arc::new(Channel::new(self, guild?, kind, data)))
    }

    pub async fn fetch_channel(self: &Arc<Self>, id: Id) -> Result<Arc<Channel>> {
        let data = self
            .http
            .get("/channels/{channel_id}", &[("channel_id", &id.to_string())])
            .await?;
        let kind = data["type"].as_i64().and_then(Place::from_number);
        if kind.is_none() {
            let text = format!("Unknown channel type {} for channel ID {id}.", data["type"]);
            return Err(Error::new(Kind::InvalidData, text));
        }
        let guild = id_in(&data, "guild_id")
            .map(|id| self.guild(id).unwrap_or_else(|| self.empty_guild(id)));
        self.make_channel(&data, guild.as_ref()).ok_or_else(|| {
            Error::new(
                Kind::InvalidData,
                "Could not resolve the guild of the channel.",
            )
        })
    }

    /// A server that this client does not know. Nobody keeps it.
    pub fn empty_guild(self: &Arc<Self>, id: Id) -> Arc<Guild> {
        Guild::new(self, &json!({"id": id.to_string(), "unavailable": true}))
    }

    /// Lets the view of a sent message wait for its people.
    pub fn keep_view(&self, draft: &Draft, message: Id) {
        if let Some(view) = draft.view.value()
            && !view.is_finished()
            && view.is_active()
        {
            self.views.add(view, Some(message));
        }
    }

    pub fn is_ready(&self) -> bool {
        *self.ready.borrow()
    }

    pub async fn until_ready(&self) {
        // The sender lives as long as this object, so the wait cannot fail.
        drop(self.ready.subscribe().wait_for(|ready| *ready).await);
    }

    pub fn is_closed(&self) -> bool {
        *self.closed.borrow()
    }

    pub fn link(&self) -> Option<Arc<Link>> {
        lock(&self.link).clone()
    }

    /// The time that the last heartbeat took, in seconds.
    pub fn latency(&self) -> f64 {
        self.link()
            .and_then(|link| link.latency())
            .map_or(f64::INFINITY, |time| time.as_secs_f64())
    }

    /// Logs in and stays connected until somebody closes the bot, or until an error that a new try does not help.
    pub async fn start(self: &Arc<Self>, token: &str) -> Result<()> {
        self.login(token).await?;
        let mut closed = self.closed.subscribe();
        tokio::select! {
            done = self.connect() => done,
            _ = closed.wait_for(|closed| *closed) => Ok(()),
        }
    }

    async fn login(self: &Arc<Self>, token: &str) -> Result<()> {
        tracing::info!("logging in using static token");
        let me = self.http.login(token.trim()).await?;
        lock(&self.cache).user = Some(Arc::new(User::new(&me)));
        let application = self.application_info().await?;
        lock(&self.application_id).get_or_insert(id_in(&application, "id").unwrap_or_default());
        if application["interactions_endpoint_url"].is_string() {
            tracing::warn!(
                "Application has an interaction endpoint URL set, this means registered components and app commands will not be received by the library."
            );
        }
        *lock(&self.application) = Some(application);
        Ok(())
    }

    async fn connect(self: &Arc<Self>) -> Result<()> {
        let (mut backoff, mut known) = (Backoff::default(), None);
        // It makes each new session wait until 5 seconds after the last one.
        let queue = InMemoryQueue::default();
        loop {
            let error = match self.listen_to_link(known.take(), queue.clone()).await {
                End::Again { resume } => {
                    self.tell(&Happened::Disconnected);
                    known = resume.then(|| self.session()).flatten();
                    continue;
                }
                End::Failed(error) => error,
            };
            self.tell(&Happened::Disconnected);
            if self.is_closed() {
                return Ok(());
            }
            if error.kind == Kind::ConnectionClosed {
                if error.close_code == Some(4014) {
                    return Err(Error::privileged_intents());
                }
                if error.close_code != Some(1000) {
                    self.close().await;
                    return Err(error);
                }
            }
            let retry = backoff.pause(random());
            tracing::error!(
                "Attempting a reconnect in {:.2}s: {error}",
                retry.as_secs_f64()
            );
            tokio::time::sleep(retry).await;
            if self.link().is_none() {
                return Err(error);
            }
            known = self.session();
        }
    }

    fn session(&self) -> Option<Session> {
        self.link().map(|link| link.session())
    }

    /// One connection, from its start to its end.
    async fn listen_to_link(self: &Arc<Self>, known: Option<Session>, queue: InMemoryQueue) -> End {
        let token = self.http.token().unwrap_or_default();
        let open = Link::open(
            self.http.net(),
            &self.gateway,
            &token,
            self.intents,
            known,
            queue,
        );
        let link = match tokio::time::timeout(OPEN_TIME, open).await {
            Ok(Ok(link)) => link,
            Ok(Err(end)) => return end,
            Err(_) => return End::Failed(Error::new(Kind::Timeout, "")),
        };
        *lock(&self.link) = Some(Arc::clone(&link));
        loop {
            match link.next().await {
                Ok(event) => self.take(&event).await,
                Err(end) => return end,
            }
        }
    }

    pub async fn close(&self) {
        if self.closed.send_replace(true) {
            return;
        }
        if let Some(task) = lock(&self.ready_task).take() {
            task.abort();
        }
        lock(&self.voice).clear();
        if let Some(link) = self.link()
            && link.is_open()
        {
            link.close(1000).await;
        }
        self.ready.send_replace(false);
    }

    /// The voice connection of a server wants to know what Discord says about it. `None` when there is one already.
    pub fn watch_voice(&self, guild: Id) -> Option<mpsc::UnboundedReceiver<VoiceNews>> {
        let (news, heard) = mpsc::unbounded_channel();
        let mut voice = lock(&self.voice);
        if voice.contains_key(&guild) {
            return None;
        }
        voice.insert(guild, news);
        Some(heard)
    }

    pub fn forget_voice(&self, guild: Id) {
        lock(&self.voice).remove(&guild);
    }

    fn tell_voice(&self, guild: Option<Id>, news: VoiceNews) {
        let to = guild.and_then(|guild| lock(&self.voice).get(&guild).cloned());
        if let Some(to) = to
            && to.send(news).is_err()
        {
            tracing::debug!("The voice connection of a server ended.");
        }
    }

    /// Takes in one event of the live connection.
    pub async fn take(self: &Arc<Self>, event: &Event) {
        self.tell(&Happened::Heard(event.name.clone()));
        let data = &event.data;
        match event.name.as_str() {
            "READY" => self.take_ready(data),
            "RESUMED" => self.tell(&Happened::Resumed),
            "MESSAGE_CREATE" => self.take_message(data),
            "MESSAGE_UPDATE" => self.take_edit(data),
            "MESSAGE_DELETE" => self.take_delete(data),
            "INTERACTION_CREATE" => self.take_interaction(data),
            "GUILD_CREATE" => self.take_guild(data).await,
            "GUILD_UPDATE" => {
                if let Some(guild) = self.guild_of(data, "id") {
                    guild.update(self, data);
                }
            }
            "GUILD_DELETE" => self.take_lost_guild(data),
            "GUILD_MEMBERS_CHUNK" => self.take_members(data),
            "GUILD_MEMBER_ADD" | "GUILD_MEMBER_UPDATE" | "GUILD_MEMBER_REMOVE" => {
                self.take_member(&event.name, data);
            }
            "GUILD_ROLE_CREATE" | "GUILD_ROLE_UPDATE" | "GUILD_ROLE_DELETE" => self.take_role(data),
            "CHANNEL_CREATE" | "CHANNEL_UPDATE" | "CHANNEL_DELETE" => {
                self.take_channel(&event.name, data);
            }
            "THREAD_CREATE" => self.take_thread(data),
            "THREAD_UPDATE" => self.take_changed_thread(data),
            "THREAD_DELETE" => self.take_lost_thread(data),
            "THREAD_LIST_SYNC" => self.take_threads(data),
            "VOICE_STATE_UPDATE" => self.take_voice(data),
            "VOICE_SERVER_UPDATE" => {
                self.tell_voice(id_in(data, "guild_id"), VoiceNews::Server(data.clone()));
            }
            "USER_UPDATE" => {
                if let Some(user) = self.own_user() {
                    user.update(data);
                }
            }
            _ => {}
        }
    }

    fn guild_of(&self, data: &Value, key: &str) -> Option<Arc<Guild>> {
        let id = id_in(data, key);
        let guild = id.and_then(|id| self.guild(id));
        if guild.is_none() {
            tracing::debug!("An event is about the unknown guild ID {id:?}. Discarding.");
        }
        guild
    }

    fn take_ready(self: &Arc<Self>, data: &Value) {
        if let Some(task) = lock(&self.ready_task).take() {
            task.abort();
        }
        let user = Arc::new(User::new(&data["user"]));
        let shared = HashMap::from([(user.id, Arc::downgrade(&user))]);
        *lock(&self.cache) = Cache {
            user: Some(user),
            users: shared,
            ..Cache::default()
        };
        lock(&self.chunks).clear();
        if let Some(id) = id_in(&data["application"], "id") {
            lock(&self.application_id).get_or_insert(id);
        }
        let (starting, guilds) = mpsc::unbounded_channel();
        *lock(&self.starting) = Some(starting);
        for guild in list_in(data, "guilds") {
            let guild = Guild::new(self, guild);
            lock(&self.cache).guilds.insert(guild.id, guild);
        }
        self.tell(&Happened::Connected);
        let core = Arc::clone(self);
        let task = tokio::spawn(async move { core.wait_until_ready(guilds).await });
        *lock(&self.ready_task) = Some(task.abort_handle());
    }

    /// The servers come one after the other. The bot is ready when no new one comes.
    async fn wait_until_ready(self: Arc<Self>, mut guilds: mpsc::UnboundedReceiver<Arc<Guild>>) {
        let mut waiting = Vec::new();
        while let Ok(Some(guild)) = tokio::time::timeout(READY_PAUSE, guilds.recv()).await {
            if self.needs_members(&guild) {
                waiting.push((Arc::clone(&guild), self.ask_for_members(&guild).await));
            } else {
                self.tell_guild(&guild);
            }
        }
        for (guild, members) in waiting {
            self.wait_for_members(&guild, members).await;
            self.tell_guild(&guild);
        }
        *lock(&self.starting) = None;
        self.ready.send_replace(true);
        self.tell(&Happened::Ready);
        *lock(&self.ready_task) = None;
    }

    fn tell_guild(&self, guild: &Arc<Guild>) {
        let is_old = guild.data.read(|guild| guild.unavailable) == Some(false);
        let guild = Arc::clone(guild);
        self.tell(&if is_old {
            Happened::GuildAvailable(guild)
        } else {
            Happened::GuildJoined(guild)
        });
    }

    fn needs_members(&self, guild: &Guild) -> bool {
        self.intents & intents::MEMBERS != 0 && !guild.is_complete()
    }

    async fn ask_for_members(&self, guild: &Guild) -> oneshot::Receiver<()> {
        let (done, wait) = oneshot::channel();
        let nonce = {
            let mut chunks = lock(&self.chunks);
            if let Some(chunk) = chunks.iter_mut().find(|chunk| chunk.guild == guild.id) {
                chunk.waiting.push(done);
                None
            } else {
                let nonce = uuid::Uuid::new_v4().simple().to_string();
                chunks.push(Chunk {
                    guild: guild.id,
                    nonce: nonce.clone(),
                    waiting: vec![done],
                });
                Some(nonce)
            }
        };
        if let Some(nonce) = nonce
            && let Some(link) = self.link()
            && let Err(error) = link.ask_for_members(guild.id, &nonce)
        {
            tracing::warn!(
                "Could not ask for the members of guild ID {}: {error}",
                guild.id
            );
        }
        wait
    }

    async fn wait_for_members(&self, guild: &Guild, members: oneshot::Receiver<()>) {
        let count = guild.data.read(|guild| guild.member_count).unwrap_or(0);
        let time = Duration::from_secs((count / 10_000).max(5));
        if tokio::time::timeout(time, members).await.is_err() {
            tracing::warn!(
                "Shard ID None timed out waiting for chunks for guild_id {}.",
                guild.id
            );
        }
    }

    fn take_message(self: &Arc<Self>, data: &Value) {
        let channel = self.place_of(data, None);
        let message = Message::new(self, &channel, data);
        self.tell(&Happened::Message(Arc::clone(&message)));
        channel
            .data
            .write(|channel| channel.last_message_id = Some(message.id));
        let mut cache = lock(&self.cache);
        if cache.messages.len() == MESSAGES {
            cache.messages.pop_front();
        }
        cache.messages.push_back(message);
    }

    fn take_edit(self: &Arc<Self>, data: &Value) {
        let channel = self.place_of(data, None);
        let new = Message::new(self, &channel, data);
        if let Some(known) = self.message(new.id) {
            let old = known.copy();
            known.update(self, data);
            old.data.write(|old| old.author = new.author());
            self.tell(&Happened::MessageEdited(Arc::new(old), Arc::clone(&new)));
        }
        if data.get("components").is_some() {
            let id = id_in(&data["interaction"], "id").unwrap_or(new.id);
            self.views.refresh(id, &data["components"]);
        }
    }

    fn take_delete(&self, data: &Value) {
        let Some(message) = id_in(data, "id").and_then(|id| self.message(id)) else {
            return;
        };
        self.tell(&Happened::MessageDeleted(Arc::clone(&message)));
        lock(&self.cache)
            .messages
            .retain(|other| other.id != message.id);
    }

    fn take_interaction(self: &Arc<Self>, data: &Value) {
        let interaction = Interaction::new(self, data);
        match interaction.kind {
            2 | 4 => self.tree.used(&interaction),
            3 => self.views.used(
                interaction.message.as_ref().map(|message| message.id),
                &interaction,
            ),
            5 => self.views.sent(&interaction),
            _ => {}
        }
        self.tell(&Happened::Interaction(interaction));
    }

    async fn take_guild(self: &Arc<Self>, data: &Value) {
        let unavailable = data["unavailable"].as_bool();
        if unavailable == Some(true) {
            return;
        }
        let known = id_in(data, "id")
            .filter(|_| unavailable == Some(false))
            .and_then(|id| self.guild(id));
        let guild = if let Some(guild) = known {
            guild.update(self, data);
            guild
        } else {
            let guild = Guild::new(self, data);
            guild.data.write(|guild| guild.unavailable = unavailable);
            lock(&self.cache)
                .guilds
                .insert(guild.id, Arc::clone(&guild));
            guild
        };
        let starting = lock(&self.starting).clone();
        if starting.is_some_and(|starting| starting.send(Arc::clone(&guild)).is_ok()) {
            return;
        }
        if self.needs_members(&guild) {
            let core = Arc::clone(self);
            let members = self.ask_for_members(&guild).await;
            tokio::spawn(async move {
                core.wait_for_members(&guild, members).await;
                core.tell_guild(&guild);
            });
        } else {
            self.tell_guild(&guild);
        }
    }

    fn take_lost_guild(&self, data: &Value) {
        let Some(guild) = self.guild_of(data, "id") else {
            return;
        };
        if data["unavailable"].as_bool() == Some(true) {
            guild.data.write(|guild| guild.unavailable = Some(true));
            return;
        }
        {
            let mut cache = lock(&self.cache);
            cache.messages.retain(|message| {
                message
                    .guild
                    .as_ref()
                    .is_none_or(|other| other.id != guild.id)
            });
            cache.guilds.shift_remove(&guild.id);
        }
        self.tell(&Happened::GuildRemoved(guild));
    }

    fn take_members(self: &Arc<Self>, data: &Value) {
        let Some(guild) = self.guild_of(data, "guild_id") else {
            return;
        };
        if self.cached_members() & member_flags::JOINED != 0 {
            for one in list_in(data, "members") {
                let member = self.member(&guild, one);
                let known = guild.member(member.user.id);
                if known.is_none_or(|known| known.data.read(|known| known.joined_at.is_none())) {
                    guild.add_member(Arc::new(member));
                }
            }
        }
        let number = data["chunk_index"].as_u64().unwrap_or(0) + 1;
        if data["chunk_count"].as_u64() != Some(number) {
            return;
        }
        let mut chunks = lock(&self.chunks);
        let nonce = data["nonce"].as_str();
        if let Some(place) = chunks
            .iter()
            .position(|chunk| chunk.guild == guild.id && Some(chunk.nonce.as_str()) == nonce)
        {
            for waiting in chunks.swap_remove(place).waiting {
                // Whoever stopped to wait needs no answer.
                waiting.send(()).unwrap_or_default();
            }
        }
    }

    fn take_member(self: &Arc<Self>, event: &str, data: &Value) {
        let Some(guild) = self.guild_of(data, "guild_id") else {
            return;
        };
        let Some(id) = id_in(&data["user"], "id") else {
            return;
        };
        let is_kept = self.cached_members() & member_flags::JOINED != 0;
        let count = |more: i64| {
            guild.data.write(|guild| {
                guild.member_count = guild
                    .member_count
                    .map(|count| count.saturating_add_signed(more));
            });
        };
        match (event, guild.member(id)) {
            ("GUILD_MEMBER_REMOVE", known) => {
                count(-1);
                if known.is_some() {
                    guild.remove_member(id);
                }
            }
            ("GUILD_MEMBER_UPDATE", Some(member)) => {
                member.update(data);
                member.user.update(&data["user"]);
            }
            ("GUILD_MEMBER_ADD", Some(_)) => {}
            (_, _) => {
                if is_kept {
                    guild.add_member(Arc::new(self.member(&guild, data)));
                }
                if event == "GUILD_MEMBER_ADD" {
                    count(1);
                }
            }
        }
    }

    fn take_role(&self, data: &Value) {
        let Some(guild) = self.guild_of(data, "guild_id") else {
            return;
        };
        if let Some(id) = id_in(data, "role_id") {
            guild.data.write(|guild| guild.roles.shift_remove(&id));
            return;
        }
        let role = &data["role"];
        if let Some(known) = id_in(role, "id").and_then(|id| guild.role(id)) {
            known.update(role);
        } else {
            let role = Arc::new(Role::new(guild.id, role));
            guild.data.write(|guild| guild.roles.insert(role.id, role));
        }
    }

    fn take_channel(self: &Arc<Self>, event: &str, data: &Value) {
        let Some(guild) = self.guild_of(data, "guild_id") else {
            return;
        };
        let Some(id) = id_in(data, "id") else { return };
        match (event, guild.channel(id)) {
            ("CHANNEL_CREATE", _) => {
                if let Some(channel) = self.make_channel(data, Some(&guild)) {
                    guild.add_channel(channel);
                }
            }
            ("CHANNEL_UPDATE", Some(channel)) => channel.update(data),
            ("CHANNEL_DELETE", Some(channel)) => {
                let threads = channel.threads();
                guild.data.write(|guild| {
                    guild.channels.shift_remove(&id);
                    for thread in &threads {
                        guild.threads.shift_remove(&thread.id);
                    }
                });
                for thread in threads {
                    self.tell(&Happened::ThreadDeleted(thread));
                }
            }
            _ => tracing::debug!("{event} referencing an unknown channel ID: {id}. Discarding."),
        }
    }

    fn take_thread(self: &Arc<Self>, data: &Value) {
        let Some(guild) = self.guild_of(data, "guild_id") else {
            return;
        };
        let is_known = id_in(data, "id").is_some_and(|id| guild.thread(id).is_some());
        let thread = guild.store_thread(self, data);
        if is_known {
            return;
        }
        let is_new = data["newly_created"].as_bool() == Some(true);
        self.tell(&if is_new {
            Happened::ThreadCreated(thread)
        } else {
            Happened::ThreadJoined(thread)
        });
    }

    fn take_changed_thread(self: &Arc<Self>, data: &Value) {
        let Some(guild) = self.guild_of(data, "guild_id") else {
            return;
        };
        let known = id_in(data, "id").and_then(|id| guild.thread(id));
        self.tell(&Happened::ThreadData(data.clone()));
        let is_archived = |thread: &Channel| {
            thread
                .data
                .read(|thread| thread.thread.as_ref().is_some_and(|thread| thread.archived))
        };
        if let Some(thread) = known {
            let old = Arc::new(thread.copy());
            thread.update(data);
            if is_archived(&thread) {
                guild
                    .data
                    .write(|guild| guild.threads.shift_remove(&thread.id));
            }
            self.tell(&Happened::ThreadChanged(old, thread));
        } else {
            let thread = Arc::new(guild.make_thread(self, data));
            if !is_archived(&thread) {
                guild.add_channel(Arc::clone(&thread));
            }
            self.tell(&Happened::ThreadJoined(thread));
        }
    }

    fn take_lost_thread(&self, data: &Value) {
        let Some(guild) = self.guild_of(data, "guild_id") else {
            return;
        };
        let thread = id_in(data, "id")
            .and_then(|id| guild.data.write(|guild| guild.threads.shift_remove(&id)));
        if let Some(thread) = thread {
            self.tell(&Happened::ThreadDeleted(thread));
        }
    }

    /// The threads of these channels, or of the whole server, are the ones in the event.
    fn take_threads(self: &Arc<Self>, data: &Value) {
        let Some(guild) = self.guild_of(data, "guild_id") else {
            return;
        };
        let parents = data["channel_ids"].as_array().map(|ids| {
            ids.iter()
                .filter_map(|id| id.as_str()?.parse().ok())
                .collect::<Vec<Id>>()
        });
        let is_meant = |thread: &Channel| {
            let parent = thread.data.read(|thread| thread.parent_id);
            parents
                .as_ref()
                .is_none_or(|parents| parent.is_some_and(|parent| parents.contains(&parent)))
        };
        let old: Vec<Id> = guild
            .threads()
            .iter()
            .filter(|thread| is_meant(thread))
            .map(|thread| thread.id)
            .collect();
        guild
            .data
            .write(|guild| guild.threads.retain(|id, _| !old.contains(id)));
        for thread in list_in(data, "threads") {
            let thread = guild.store_thread(self, thread);
            if !old.contains(&thread.id) {
                self.tell(&Happened::ThreadJoined(thread));
            }
        }
    }

    fn take_voice(self: &Arc<Self>, data: &Value) {
        let Some(guild) = self.guild_of(data, "guild_id") else {
            return;
        };
        let (own, user) = (self.own_id(), id_in(data, "user_id"));
        if user == own {
            self.tell_voice(Some(guild.id), VoiceNews::State(data.clone()));
        }
        let Some((member, before, after)) = guild.update_voice(self, data) else {
            tracing::debug!(
                "VOICE_STATE_UPDATE referencing an unknown member ID: {user:?}. Discarding."
            );
            return;
        };
        let flags = self.cached_members();
        if flags & member_flags::VOICE != 0 {
            if id_in(data, "channel_id").is_some() {
                guild.add_member(Arc::clone(&member));
            } else if flags == member_flags::VOICE && user != own {
                guild.remove_member(member.user.id);
            }
        }
        self.tell(&Happened::Voice(member, before, after));
    }

    /// All commands that Discord has for the bot.
    pub async fn global_commands(&self, application: Id) -> Result<Value> {
        self.http
            .get(
                "/applications/{application_id}/commands",
                &[("application_id", &application.to_string())],
            )
            .await
    }

    /// Makes, changes or deletes one command, or puts all in place with `PUT`.
    pub async fn change_command(
        &self,
        method: &'static str,
        application: &str,
        command: Option<&str>,
        body: Option<Value>,
    ) -> Result<Value> {
        let body = body.map_or(Body::Empty, Body::Json);
        let route = match command {
            Some(command) => Route::new(
                method,
                "/applications/{application_id}/commands/{command_id}",
                &[("application_id", application), ("command_id", command)],
            ),
            None => Route::new(
                method,
                "/applications/{application_id}/commands",
                &[("application_id", application)],
            ),
        };
        self.http.request(&route, &body, "", None).await
    }
}

impl Guild {
    /// Asks Discord for one member.
    pub async fn fetch_member(self: &Arc<Self>, id: Id) -> Result<Arc<Member>> {
        let core = self.core().ok_or_else(crate::message::closed)?;
        let (guild, user) = (self.id.to_string(), id.to_string());
        let values = [("guild_id", guild.as_str()), ("member_id", user.as_str())];
        let data = core
            .http
            .get("/guilds/{guild_id}/members/{member_id}", &values)
            .await?;
        Ok(Arc::new(core.member(self, &data)))
    }

    /// Asks Discord for the members after `after`, at most 1000. The last one comes first.
    pub async fn fetch_members(
        self: &Arc<Self>,
        count: usize,
        after: Option<Id>,
    ) -> Result<Vec<Arc<Member>>> {
        let core = self.core().ok_or_else(crate::message::closed)?;
        if core.intents & intents::MEMBERS == 0 {
            return Err(Error::new(
                Kind::Client,
                "Intents.members must be enabled to use this.",
            ));
        }
        let route = Route::new(
            "GET",
            "/guilds/{guild_id}/members",
            &[("guild_id", &self.id.to_string())],
        );
        let query = crate::http::query(&[
            ("limit", Some(count.to_string())),
            ("after", after.map(|id| id.to_string())),
        ]);
        let data = core
            .http
            .request(&route, &Body::Empty, &query, None)
            .await?;
        let members = data.as_array().into_iter().flatten().rev();
        Ok(members
            .map(|one| Arc::new(core.member(self, one)))
            .collect())
    }
}

impl From<Arc<User>> for Person {
    fn from(user: Arc<User>) -> Self {
        Self::User(user)
    }
}
