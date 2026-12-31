//! `/topic`: each topic of a direct chat is a conversation of its own, and the main chat only takes commands.
//!
//! Ported from `gateway/run_topics.py`, `gateway/slash_commands_session.py` and `gateway/run_turn_prepare.py` of
//! Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

pub(super) mod texts;

use std::{
    collections::HashMap,
    io::Write as _,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use ferrmes_channels::{
    Channel as _, ChatKind, MessageEvent, Platform, SessionSource, TelegramChannel,
};
use ferrmes_storage::{Bound, StoreError, Topic, TopicOwner};
use ferrmes_types::{Content, Message, SessionId as SavedId};
use serde_json::Value;
use tokio::task::spawn_blocking;
use tracing::{debug, error, info, warn};

use super::{
    chats::{self, ChatError, Place},
    delivery::recipient,
    display::is_true,
    runner::Bot,
};
use crate::gateway::{Gateway, storage::StorageError};

const LOG: &str = "gateway.run_topics";
const COMMANDS: &str = "gateway.slash_commands_session";
const PREPARE: &str = "gateway.run_turn_prepare";
/// The tables have a column for the profile, because Hermes can serve several bots with one file.
const PROFILE: &str = "default";
const BETWEEN_REMINDERS: Duration = Duration::from_secs(30);
const BETWEEN_PICTURES: Duration = Duration::from_secs(300);
const LISTED: u32 = 10;
/// It shows where `@BotFather` has the switch.
const PICTURE: &[u8] = include_bytes!("assets/telegram-botfather-threads-settings.jpg");

/// Where in a chat a message is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Area {
    /// A chat without `/topic`.
    Plain,
    /// The main chat, next to the topics.
    Lobby,
    Topic(Topic),
    /// `state.db` did not say whether the person turned on `/topic`.
    Unknown,
}

impl Area {
    pub(super) async fn of(gateway: &Gateway, source: &SessionSource) -> Self {
        if !is_direct(source) {
            return Self::Plain;
        }
        let chat = source.chat_id.clone();
        let user = source.user_id.clone().unwrap_or_default();
        let uses = gateway
            .storage
            .read(move |reader| reader.uses_topics(PROFILE, &chat, &user));
        match uses.await {
            Ok(false) => Self::Plain,
            Ok(true) => topic_of(source).map_or(Self::Lobby, Self::Topic),
            Err(problem) => {
                debug!(target: LOG, "Failed to read Telegram topic mode state: {}", problem.log_message());
                Self::Unknown
            }
        }
    }

    /// Whether each thread is a conversation of its own. After an error it is, so that no text goes to another one.
    pub(super) const fn splits_threads(&self) -> bool {
        !matches!(self, Self::Plain)
    }
}

fn is_direct(source: &SessionSource) -> bool {
    source.platform == Platform::Telegram && source.chat_kind == ChatKind::Direct
}

/// `None`: the main chat, or its topic "General".
fn topic_of(source: &SessionSource) -> Option<Topic> {
    let thread = source.thread_id.as_deref();
    let thread = thread.filter(|thread| !["", "1"].contains(thread))?;
    Some(topic_at(source, thread))
}

fn topic_at(source: &SessionSource, thread: &str) -> Topic {
    Topic {
        profile: PROFILE.to_owned(),
        chat: source.chat_id.clone(),
        thread: thread.to_owned(),
    }
}

/// When a chat last got a text that must not come again and again.
#[derive(Default)]
pub(super) struct Cooldowns {
    reminders: Mutex<HashMap<String, Instant>>,
    pictures: Mutex<HashMap<String, Instant>>,
}

impl Cooldowns {
    /// Whether the reminder may go to the main chat now. The next one waits.
    pub(super) fn may_remind(&self, chat: &str) -> bool {
        has_passed(&self.reminders, chat, BETWEEN_REMINDERS)
    }

    fn may_show_picture(&self, chat: &str) -> bool {
        has_passed(&self.pictures, chat, BETWEEN_PICTURES)
    }

    fn forget(&self, chat: &str) {
        for times in [&self.reminders, &self.pictures] {
            let mut times = times.lock().unwrap_or_else(PoisonError::into_inner);
            times.remove(chat);
        }
    }
}

fn has_passed(times: &Mutex<HashMap<String, Instant>>, chat: &str, pause: Duration) -> bool {
    let mut times = times.lock().unwrap_or_else(PoisonError::into_inner);
    if times.get(chat).is_some_and(|last| last.elapsed() < pause) {
        return false;
    }
    times.insert(chat.to_owned(), Instant::now());
    true
}

/// Brings the tables of an older Hermes up to date, before the first message.
pub(super) async fn prepare(gateway: &Gateway) {
    let storage = &gateway.storage;
    let done = async {
        if storage.read(|reader| reader.has_old_topics()).await? {
            storage.write(|store| store.update_topics()).await?;
        }
        Ok::<_, StorageError>(())
    };
    if let Err(problem) = done.await {
        warn!(
            target: "hermes_state",
            "telegram topic tables are pre-v3 and the heal failed; reading as empty: {}",
            problem.log_message()
        );
    }
}

// Which chat a topic has.

/// Before a turn, the route goes to the chat that the topic has. A topic without a chat gets the one of the route.
pub(super) async fn follow(
    gateway: &Arc<Gateway>,
    place: &Place,
    source: &SessionSource,
    topic: Topic,
) {
    if let Err(problem) = try_to_follow(gateway, place, source, topic).await {
        debug!(target: PREPARE, "Failed to record Telegram topic binding: {problem}");
    }
}

async fn try_to_follow(
    gateway: &Arc<Gateway>,
    place: &Place,
    source: &SessionSource,
    topic: Topic,
) -> Result<(), ChatError> {
    let (here, entry) = chats::route(gateway, place, source).await?;
    let of_read = topic.clone();
    let target = gateway
        .storage
        .read(move |reader| reader.topic_target(&of_read))
        .await?;
    let Some(target) = target else {
        return bind(gateway, place, source, topic, here, None).await;
    };
    if target.newest.is_empty() {
        return Ok(());
    }
    let newest = SavedId::new(target.newest.clone()).map_err(|_| ChatError::Gone)?;
    let mut now = here.clone();
    if newest != here {
        if !target.is_there || target.is_delegate {
            let row = if target.is_there {
                "a delegate subagent's row"
            } else {
                "no sessions row"
            };
            warn!(
                target: PREPARE,
                "Telegram topic binding for {} points at session {newest} with {row}; keeping the current session and rebinding",
                place.route
            );
            let stored = Some(target.stored);
            return bind(gateway, place, source, topic, here, stored).await;
        }
        if chats::switch(gateway, place, source, &entry, here, newest.clone()).await? {
            now = newest;
        }
    }
    if target.newest != target.stored {
        bind(gateway, place, source, topic, now, None).await?;
    }
    Ok(())
}

/// With `expected`, only while the topic still has that chat.
async fn bind(
    gateway: &Gateway,
    place: &Place,
    source: &SessionSource,
    topic: Topic,
    session: SavedId,
    expected: Option<String>,
) -> Result<(), ChatError> {
    let owner = TopicOwner {
        user: source.user_id.clone().unwrap_or_default(),
        route: place.route.clone(),
        session,
        is_restored: false,
    };
    let bound = gateway
        .storage
        .write(move |store| store.bind_topic(&topic, &owner, expected.as_deref()))
        .await?;
    if bound == Bound::Elsewhere {
        debug!(target: PREPARE, "Failed to record Telegram topic binding: the session has another topic");
    }
    Ok(())
}

/// After `/new` the topic has the new chat. With the old one, the next message would go back to it.
pub(super) async fn follow_new_chat(
    gateway: &Gateway,
    place: &Place,
    source: &SessionSource,
    session: &SavedId,
) {
    let Area::Topic(topic) = Area::of(gateway, source).await else {
        return;
    };
    let bound = bind(gateway, place, source, topic, session.clone(), None).await;
    if let Err(problem) = bound {
        warn!(target: LOG, "telegram topic binding refresh failed (new-command): {problem}");
    }
}

// Messages that come outside the topics.

/// The topic where the person wrote last, for a message in the main chat.
pub(super) async fn last_topic(gateway: &Gateway, source: &SessionSource) -> Option<String> {
    let user = source.user_id.clone().filter(|user| !user.is_empty())?;
    if source.chat_id.is_empty() || Area::of(gateway, source).await != Area::Lobby {
        return None;
    }
    let chat = source.chat_id.clone();
    let found = gateway
        .storage
        .read(move |reader| reader.newest_topic(PROFILE, &chat, &user));
    match found.await {
        Ok(thread) => thread.filter(|thread| !thread.is_empty()),
        Err(problem) => {
            debug!(target: LOG, "topic-recover: read failed: {}", problem.log_message());
            None
        }
    }
}

/// A new topic for a message in the main chat, if the settings want one. The second value says whether it is new.
pub(super) async fn topic_for_message(
    gateway: &Gateway,
    bot: &Bot,
    channel: &TelegramChannel,
    source: &SessionSource,
) -> Option<(String, bool)> {
    if source.chat_id.is_empty()
        || !has_switch(bot, "dm_topic_auto_transfer")
        || Area::of(gateway, source).await != Area::Lobby
    {
        return None;
    }
    let made = channel.create_handoff_thread(&source.chat_id, texts::NEW_TOPIC);
    if let Some(thread) = made.await {
        info!(
            target: LOG,
            "telegram topic auto-transfer: chat={} user={} root -> new topic {thread}",
            source.chat_id,
            source.user_id.as_deref().unwrap_or("None")
        );
        return Some((thread, true));
    }
    Some((last_topic(gateway, source).await?, false))
}

fn has_switch(bot: &Bot, name: &str) -> bool {
    bot.live.profile().extra.get(name).is_some_and(is_true_word)
}

/// `is_truthy_value`: a text must be one of the known words.
fn is_true_word(value: &Value) -> bool {
    match value {
        Value::String(text) => ["1", "true", "yes", "on"].contains(&&*text.trim().to_lowercase()),
        value => is_true(value),
    }
}

/// Telegram says that the topic is gone.
pub(super) async fn forget(gateway: Arc<Gateway>, chat: String, thread: String) {
    let topic = Topic {
        profile: PROFILE.to_owned(),
        chat: chat.clone(),
        thread: thread.clone(),
    };
    let removed = gateway
        .storage
        .write(move |store| store.unbind_topic(&topic));
    match removed.await {
        Ok(true) => info!(
            target: "hermes_plugins.telegram_platform.adapter",
            "[Telegram] Pruned stale Telegram DM topic binding chat={chat} thread={thread} (Bot API: thread not found)"
        ),
        Ok(false) => {}
        Err(problem) => debug!(
            target: "hermes_plugins.telegram_platform.adapter",
            "[Telegram] Failed to prune stale topic binding chat={chat} thread={thread}: {}",
            problem.log_message()
        ),
    }
}

// The name of a topic.

/// The Bot API takes 128 characters at most.
fn name_for(title: &str) -> String {
    const MOST: usize = 120;
    const END: &str = "...";
    let name = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return texts::NEW_TOPIC.to_owned();
    }
    if name.chars().count() <= MOST {
        return name;
    }
    let start: String = name.chars().take(MOST - END.len()).collect();
    format!("{}{END}", start.trim_end())
}

/// Gives a topic the name of its chat. A topic that the owner of the bot named keeps its name.
pub(super) async fn rename(
    gateway: Arc<Gateway>,
    bot: Arc<Bot>,
    source: SessionSource,
    session: String,
    title: String,
) {
    let Area::Topic(topic) = Area::of(&gateway, &source).await else {
        return;
    };
    if has_switch(&bot, "disable_topic_auto_rename") {
        return;
    }
    let Some(channel) = bot.channel() else {
        return;
    };
    if channel.is_named_topic(&topic.chat, &topic.thread).await {
        return;
    }
    let of_read = topic.clone();
    let target = gateway
        .storage
        .read(move |reader| reader.topic_target(&of_read));
    match target.await {
        Ok(target)
            if target
                .as_ref()
                .is_some_and(|target| target.stored != session) =>
        {
            return;
        }
        Ok(_) => {}
        Err(problem) => {
            debug!(target: LOG, "Failed to verify Telegram topic binding before rename: {}", problem.log_message());
            return;
        }
    }
    let Ok(thread) = topic.thread.parse() else {
        return;
    };
    let name = name_for(&title);
    let renamed = channel.rename_dm_topic(&topic.chat, thread, &name);
    if let Err(problem) = renamed.await {
        debug!(target: LOG, "Failed to rename Telegram topic for auto-generated title: {}", problem.text);
    }
}

// The command.

/// Who sent `/topic` and where.
pub(super) struct Request<'r> {
    pub(super) gateway: &'r Arc<Gateway>,
    pub(super) bot: &'r Arc<Bot>,
    pub(super) place: &'r Place,
    pub(super) event: &'r MessageEvent,
}

impl Request<'_> {
    fn source(&self) -> &SessionSource {
        &self.event.source
    }

    fn user(&self) -> String {
        self.source().user_id.clone().unwrap_or_default()
    }

    pub(super) async fn answer(&self, args: &str) -> Result<String, StorageError> {
        let source = self.source();
        if !is_direct(source) {
            return Ok(texts::NOT_HERE.to_owned());
        }
        let access = &self.bot.access;
        if !access.may_press(
            &self.user(),
            source.chat_kind,
            &source.chat_id,
            source.is_bot,
        ) {
            return Ok(texts::NOT_ALLOWED.to_owned());
        }
        let args = super::strip(args);
        let thread = source.thread_id.as_deref();
        let thread = thread.filter(|thread| !thread.is_empty());
        match (&*args.to_lowercase(), thread) {
            ("help" | "?" | "-h" | "--help", _) => Ok(texts::HELP.to_owned()),
            ("off" | "disable" | "stop", _) => Ok(self.turn_off().await),
            ("", thread) => self.turn_on(thread).await,
            (_, None) => Ok(texts::NEEDS_TOPIC.to_owned()),
            (_, Some(thread)) => self.restore(topic_at(source, thread), args).await,
        }
    }

    async fn turn_off(&self) -> String {
        let (chat, user) = (self.source().chat_id.clone(), self.user());
        let storage = &self.gateway.storage;
        let of_read = chat.clone();
        let is_on = storage.read(move |reader| reader.uses_topics(PROFILE, &of_read, &user));
        if !is_on.await.unwrap_or(false) {
            return texts::NOT_ON.to_owned();
        }
        let of_write = chat.clone();
        let done = storage.write(move |store| store.disable_topics(PROFILE, &of_write));
        if let Err(problem) = done.await {
            error!(target: LOG, "Failed to disable Telegram topic mode: {}", problem.log_message());
            return format!("Failed to disable topic mode: {problem}");
        }
        self.bot.desk.cooldowns.forget(&chat);
        texts::IS_OFF.to_owned()
    }

    async fn turn_on(&self, thread: Option<&str>) -> Result<String, StorageError> {
        let source = self.source();
        let abilities = match self.bot.channel() {
            Some(channel) => channel.topic_abilities().await,
            None => None,
        };
        let has_topics = abilities.and_then(|abilities| abilities.has_topics);
        let may_create = abilities.and_then(|abilities| abilities.users_may_create);
        let blocked = match (has_topics, may_create) {
            (Some(false), _) => Some(texts::TOPICS_OFF),
            (_, Some(false)) => Some(texts::USERS_MAY_NOT),
            _ => None,
        };
        if let Some(blocked) = blocked {
            if self.bot.desk.cooldowns.may_show_picture(&source.chat_id) {
                self.show_picture().await;
            }
            return Ok(blocked.to_owned());
        }
        let (chat, user) = (source.chat_id.clone(), self.user());
        let storage = &self.gateway.storage;
        let enabled = storage
            .write(move |store| store.enable_topics(PROFILE, &chat, &user, has_topics, may_create));
        if let Err(problem) = enabled.await {
            error!(target: COMMANDS, "Failed to enable Telegram topic mode: {}", problem.log_message());
            return Ok(format!("Failed to enable Telegram topic mode: {problem}"));
        }
        let Some(thread) = thread else {
            return Ok(self.unlinked_chats().await);
        };
        let topic = topic_at(source, thread);
        let found = storage.read(move |reader| {
            let Some(target) = reader.topic_target(&topic)? else {
                return Ok(None);
            };
            let id = SavedId::new(target.stored.clone()).ok();
            let title = id.and_then(|id| reader.title(&id).ok().flatten());
            Ok(Some((target.stored, title)))
        });
        Ok(match found.await {
            Ok(Some((id, title))) => format!(
                "This topic is linked to:\nSession: {}\nID: {id}\n\nUse /new to replace this topic with a fresh session.\nFor parallel work, open All Messages and send a message there to create another topic.",
                title_or_none(title.as_deref())
            ),
            Ok(None) => texts::READY.to_owned(),
            Err(problem) => {
                debug!(target: COMMANDS, "Failed to read Telegram topic binding: {}", problem.log_message());
                texts::READY.to_owned()
            }
        })
    }

    /// Shows where `@BotFather` has the switch.
    async fn show_picture(&self) {
        let Some(channel) = self.bot.channel() else {
            return;
        };
        let file = spawn_blocking(|| {
            let mut file = tempfile::Builder::new().suffix(".jpg").tempfile()?;
            file.write_all(PICTURE)?;
            Ok::<_, std::io::Error>(file.into_temp_path())
        });
        let sent = match file.await {
            Ok(Ok(file)) => {
                let to = ferrmes_channels::Recipient {
                    reply_to: None,
                    ..recipient(self.event)
                };
                let path = file.to_string_lossy();
                let sent = channel
                    .send_image_file(&to, &path, Some(texts::CAPTION))
                    .await;
                sent.err().map(|problem| problem.text)
            }
            Ok(Err(problem)) => Some(problem.to_string()),
            Err(problem) => Some(problem.to_string()),
        };
        if let Some(problem) = sent {
            debug!(target: LOG, "Failed to send Telegram topic setup image: {problem}");
        }
    }

    async fn unlinked_chats(&self) -> String {
        let user = self.user();
        // Hermes lists only the chats of the profile that the tables name.
        let chats = if self.gateway.home.name() == PROFILE {
            let storage = &self.gateway.storage;
            let chats = storage.read(move |reader| reader.unlinked_chats(PROFILE, &user, LISTED));
            chats.await.unwrap_or_else(|problem| {
                debug!(target: LOG, "Failed to list unlinked Telegram sessions: {}", problem.log_message());
                Vec::new()
            })
        } else {
            Vec::new()
        };
        let mut lines = vec![
            texts::IS_ON.to_owned(),
            String::new(),
            texts::HOW_TO.to_owned(),
            String::new(),
        ];
        let steps = texts::STEPS.map(str::to_owned);
        if let Some(first) = chats.first() {
            lines.push("Previous unlinked sessions:".to_owned());
            for chat in &chats {
                let title = title_or_none(chat.title.as_deref());
                let mut line = format!("- {title} — `{}`", chat.id);
                let preview = super::strip(&chat.preview);
                if !preview.is_empty() {
                    line.push_str(" — ");
                    line.push_str(preview);
                }
                lines.push(line);
            }
            lines.extend([String::new(), "To restore one:".to_owned()]);
            lines.extend(steps);
            lines.push(format!("Example: Send /topic {} inside a topic.", first.id));
        } else {
            lines.extend([
                texts::NO_UNLINKED.to_owned(),
                String::new(),
                "To restore a previous session later:".to_owned(),
            ]);
            lines.extend(steps);
        }
        lines.join("\n")
    }

    /// Gives the topic an earlier chat of the same person. The next message goes on there.
    async fn restore(&self, topic: Topic, wanted: &str) -> Result<String, StorageError> {
        let storage = &self.gateway.storage;
        let start = wanted.to_owned();
        let found = storage.read(move |reader| {
            let Some(id) = reader.session_id_from(&start)? else {
                return Ok(None);
            };
            let title = reader.title(&id)?;
            Ok(reader.session(&id)?.map(|session| (session, title)))
        });
        let Some((session, title)) = found.await? else {
            return Ok(format!("Session not found: {wanted}"));
        };
        if session.source.as_ref().map(ferrmes_types::Source::as_str) != Some("telegram") {
            return Ok(texts::NOT_TELEGRAM.to_owned());
        }
        let user = self.user();
        if session.details.route.user_id.clone().unwrap_or_default() != user {
            return Ok(texts::NOT_YOURS.to_owned());
        }
        let id = session.id;
        let owner = TopicOwner {
            user,
            route: self.place.route.clone(),
            session: id.clone(),
            is_restored: true,
        };
        let bound = storage.write(move |store| store.bind_topic(&topic, &owner, None));
        if bound.await? != Bound::Done {
            return Ok(texts::LINKED.to_owned());
        }
        let title = title.filter(|title| !title.is_empty());
        let title = title.unwrap_or_else(|| id.to_string());
        let (gateway, bot) = (Arc::clone(self.gateway), Arc::clone(self.bot));
        rename(
            gateway,
            bot,
            self.source().clone(),
            id.to_string(),
            title.clone(),
        )
        .await;
        let last = storage.read(move |reader| last_answer(reader, &id)).await;
        let last = last
            .ok()
            .flatten()
            .map_or_default(|text| format!("\n\nLast ferrmes message:\n{text}"));
        Ok(format!("Session restored: {title}{last}"))
    }
}

fn title_or_none(title: Option<&str>) -> &str {
    title
        .filter(|title| !title.is_empty())
        .unwrap_or(texts::UNTITLED)
}

fn last_answer(
    reader: &ferrmes_storage::Reader,
    session: &SavedId,
) -> Result<Option<String>, StoreError> {
    let messages = reader.active_messages(session)?.unwrap_or_default();
    Ok(messages
        .into_iter()
        .rev()
        .find_map(|message| match message.body {
            Message::Assistant(answer) => match answer.content {
                Content::Text(text) if !text.is_empty() => Some(text),
                _ => None,
            },
            _ => None,
        }))
}
