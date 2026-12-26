//! Telegram admission. Do not fetch files, enqueue work or start a turn
//! before the sender and group decisions. Messages relayed to a Business
//! bot and guest updates belong to other handlers.
//!
//! Event texts from Hermes Agent v1.0.8, copyright 2025 Nous Research,
//! MIT (test-kit/HERMES-LICENSE).

use frankenstein::types::{Chat, ChatType, Contact, Location, Message};
use indexmap::IndexMap;
use serde::Deserialize as _;
use serde_json::Value;
use tokio::time::Instant;

use crate::{
    ChatKind, MessageEvent, MessageKind, Platform, RawMessage, RepliedMessage, SessionSource,
    python::{is_whitespace, strip},
    text::{first_characters, inert_references},
};

use super::{
    entities::{Address, Body, Bot, reply_text},
    settings::{Gates, Senders, Unlisted, Unmentioned},
};

/// Bind to a topic before waiting for a busy handler. A later threaded
/// message can close a follow while its thread-less opener is still queued.
pub(super) struct Prepared {
    id: i64,
    message: Box<Message>,
    pub raw: Value,
    pub topic: Option<i32>,
    authorized: bool,
    pub original_message: bool,
}

impl Prepared {
    fn log_blocked(&self) {
        let message = &self.message;
        let raw = &self.raw;
        if raw["forum_topic_created"].is_object() {
            return;
        }
        let user = message
            .from
            .as_ref()
            .map_or_else(|| "None".to_owned(), |actor| actor.id.to_string());
        let chat = message.chat.id;
        if [
            "text",
            "rich_message",
            "location",
            "venue",
            "dice",
            "contact",
        ]
        .iter()
        .any(|key| !raw[*key].is_null())
        {
            tracing::warn!(target:super::runtime::LOG,"[Telegram] Blocked unauthorized user {user} in chat {chat}");
        } else {
            tracing::info!(target:super::runtime::LOG,"[Telegram] Blocked media from unauthorized user {user} in chat {chat}");
        }
    }

    pub fn accepts_code(&self) -> bool {
        self.authorized
            && !super::entities::command_entity(
                self.message.entities.as_deref().unwrap_or_default(),
            )
    }
}

pub(super) struct Incoming {
    pub event: MessageEvent,
    pub message: Box<Message>,
    pub observed: bool,
    pub check_voice: bool,
    pub immediate: bool,
}

fn decode(update: &mut Value) -> Result<Option<(Box<Message>, &mut Value)>, serde_json::Error> {
    const KINDS: [&str; 4] = [
        "message",
        "edited_message",
        "channel_post",
        "edited_channel_post",
    ];
    let Some(key) = KINDS.iter().find(|&&key| update[key].is_object()) else {
        return Ok(None);
    };
    let raw = &mut update[*key];
    // PTB keeps rich blocks as an extension in api_kwargs. Their vocabulary
    // evolves independently of the typed Bot API and unknown blocks may
    // coexist with ordinary, valid text or a photo.
    let message = match Message::deserialize(&*raw) {
        Ok(message) => message,
        Err(_)
            if !raw["rich_message"].is_null()
                || !raw["reply_to_message"]["rich_message"].is_null() =>
        {
            let mut typed = raw.clone();
            if let Some(map) = typed.as_object_mut() {
                map.remove("rich_message");
            }
            if let Some(map) = typed["reply_to_message"].as_object_mut() {
                map.remove("rich_message");
            }
            Message::deserialize(&typed)?
        }
        Err(err) => return Err(err),
    };
    Ok(Some((Box::new(message), raw)))
}

pub(super) fn chat_kind(chat: &Chat, forum: bool) -> ChatKind {
    match chat.type_field {
        ChatType::Private => ChatKind::Direct,
        ChatType::Supergroup if forum => ChatKind::Forum,
        ChatType::Group | ChatType::Supergroup => ChatKind::Group,
        ChatType::Channel => ChatKind::Channel,
    }
}

fn thread(msg: &Message) -> Option<i32> {
    let forum = matches!(msg.chat.type_field, ChatType::Group | ChatType::Supergroup)
        && msg.chat.is_forum == Some(true);
    if forum {
        return Some(msg.message_thread_id.unwrap_or(1));
    }
    if msg.chat.type_field != ChatType::Channel && msg.is_topic_message == Some(true) {
        return msg.message_thread_id;
    }
    None
}

fn full_name(first: &str, last: Option<&str>) -> String {
    last.filter(|s| !s.is_empty())
        .map_or_else(|| first.to_owned(), |last| format!("{first} {last}"))
}

fn source(msg: &Message, topic: Option<i32>) -> SessionSource {
    let chat = &msg.chat;
    let kind = chat_kind(chat, false);
    let mut result = SessionSource::new(Platform::Telegram, chat.id.to_string());
    result.chat_kind = kind;
    result.chat_name = chat.title.clone().or_else(|| {
        chat.first_name
            .as_deref()
            .map(|first| full_name(first, chat.last_name.as_deref()))
    });
    result.thread_id = topic.map(|id| id.to_string());
    result.message_id = Some(msg.message_id.to_string());
    if let Some(actor) = msg.from.as_deref() {
        result.user_id = Some(actor.id.to_string());
        result.user_name = Some(full_name(&actor.first_name, actor.last_name.as_deref()));
        result.is_bot = actor.is_bot;
    } else if matches!(kind, ChatKind::Channel | ChatKind::Direct) {
        result.user_id = Some(result.chat_id.clone());
        result.user_name = result.chat_name.clone();
    }
    result
}

type Authorize<'a> = &'a dyn Fn(&str, ChatKind, &str, bool, Option<&str>) -> Option<bool>;

impl Senders {
    fn allows(
        &self,
        user: &str,
        kind: ChatKind,
        chat: &str,
        bot: bool,
        topic: Option<&str>,
        authorize: Authorize<'_>,
    ) -> bool {
        let group = matches!(kind, ChatKind::Group | ChatKind::Forum | ChatKind::Channel);
        let groups = if group {
            self.group_users.as_ref()
        } else {
            None
        };
        let has_list = self.users.is_some() || groups.is_some();
        if !has_list && !self.configured {
            return true;
        }
        if [self.users.as_ref(), groups]
            .into_iter()
            .flatten()
            .any(|users| users.contains("*") || users.contains(user))
        {
            return true;
        }
        let authorized = authorize(user, kind, chat, bot, topic).unwrap_or_else(|| {
            if self.profile_users.is_empty() {
                !has_list
            } else {
                self.profile_users.contains("*") || self.profile_users.contains(user)
            }
        });
        authorized || kind == ChatKind::Direct && self.pass_private
    }

    fn authorized(&self, msg: &Message, authorize: Authorize<'_>) -> bool {
        let sender = msg
            .from
            .as_ref()
            .map(|a| a.id.to_string())
            .or_else(|| msg.sender_chat.as_ref().map(|a| a.id.to_string()));
        let Some(sender) = sender else { return true };
        let forum = msg.message_thread_id.is_some()
            && (msg.is_topic_message == Some(true) || msg.chat.is_forum == Some(true));
        let kind = chat_kind(&msg.chat, forum);
        let topic = msg.message_thread_id.filter(|_| {
            kind == ChatKind::Forum
                || kind == ChatKind::Direct && msg.is_topic_message == Some(true)
        });
        self.allows(
            &sender,
            kind,
            &msg.chat.id.to_string(),
            msg.from.as_ref().is_some_and(|actor| actor.is_bot),
            topic.map(|id| id.to_string()).as_deref(),
            authorize,
        )
    }
}

struct Trigger {
    address: Address,
    wake_word: bool,
    reply_to_bot: bool,
}

impl Trigger {
    fn new(msg: &Message, body: &Body<'_>, bot: &Bot, gates: &Gates) -> Self {
        let wake_word = gates.matches_mention(&body.context);
        let reply_to_bot = msg.reply_to_message.as_deref().is_some_and(|parent| {
            (parent.forum_topic_created.is_none()
                || Some(parent.message_id) != msg.message_thread_id)
                && parent.from.as_ref().is_some_and(|actor| actor.id == bot.id)
        });
        Self {
            wake_word,
            reply_to_bot,
            address: Address::new(bot, body),
        }
    }

    fn expected(&self, msg: &Message, body: &Body<'_>, bot: &Bot) -> Option<bool> {
        match chat_kind(&msg.chat, false) {
            ChatKind::Direct => return Some(true),
            ChatKind::Group => (),
            _ => return None,
        }
        if self.address.mentions_bot
            || self.wake_word
            || self.reply_to_bot
            || body.context.trim_start().starts_with('/')
        {
            return Some(true);
        }
        if bot.username.is_empty() {
            return None;
        }
        if let Some(reply) = msg.reply_to_message.as_deref()
            && !(msg.is_topic_message == Some(true)
                && Some(reply.message_id) == msg.message_thread_id)
        {
            return (reply.from.is_some() && reply.sender_chat.is_none()).then_some(false);
        }
        let spoken = body.context.is_empty()
            && (msg.voice.is_some() || msg.video_note.is_some() || msg.audio.is_some());
        (self.address.other_first() || !spoken && !body.context.contains('?')).then_some(false)
    }
}

#[derive(PartialEq, Eq)]
enum Delivery {
    Ignore,
    Observe,
    Turn,
}

impl Gates {
    pub(super) fn matches_mention(&self, text: &str) -> bool {
        !text.is_empty()
            && self
                .patterns
                .iter()
                .any(|re| re.is_match(text).unwrap_or(false))
    }

    fn shared_group(&self, chat: &str) -> bool {
        self.groups.unmentioned == Unmentioned::Observe
            && self.senders.profile_groups.contains(chat)
            && (self.allowed_chats.is_empty() || self.allowed_chats.contains(chat))
    }

    fn accepts_topic(&self, chat: i64, topic: Option<i32>, routing: &mut Routing) -> bool {
        let id = topic.unwrap_or(1);
        if !self.allowed_topics.is_empty() && !self.allowed_topics.contains(&id.to_string()) {
            if !routing.drops.contains(&(chat, id)) {
                if routing.drops.len() >= 256 {
                    routing.drops.clear();
                }
                routing.drops.insert((chat, id));
                let allowed = self
                    .allowed_topics
                    .iter()
                    .map(|v| crate::python::str_repr(v))
                    .collect::<Vec<_>>()
                    .join(", ");
                tracing::info!(target:super::runtime::LOG,"[Telegram] Ignoring messages in chat {chat} topic {id}: not in allowed_topics [{allowed}] (a message without message_thread_id counts as the General topic 1)");
            }
            return false;
        }
        !topic.is_some_and(|id| self.ignored_threads.contains(&i64::from(id)))
    }

    fn group(
        &self,
        msg: &Message,
        trigger: &Trigger,
        is_command: bool,
        routing: &mut Routing,
    ) -> Delivery {
        if self.groups.exclusive && trigger.address.excludes_bot {
            return Delivery::Ignore;
        }
        let chat = msg.chat.id.to_string();
        let topic = thread(msg);
        let guest = self.groups.unlisted == Unlisted::Guest
            && msg.chat.type_field != ChatType::Channel
            && trigger.address.mentions_bot;
        let suppress = self.groups.bots_require_mention
            && msg.from.as_ref().is_some_and(|user| user.is_bot)
            && !trigger.address.mentions_bot;
        let freely = self.free_chats.contains(&chat)
            || self
                .free_topics
                .contains(&format!("{chat}:{}", topic.unwrap_or(1)));
        let addressed = !self.groups.require_mention
            || trigger.reply_to_bot
            || trigger.address.mentions_bot
            || trigger.wake_word;
        let allowed = self.allowed_chats.is_empty() || self.allowed_chats.contains(&chat);
        if self.accepts_topic(msg.chat.id, topic, routing)
            && (guest || allowed && !suppress && (freely || addressed))
        {
            return Delivery::Turn;
        }
        if !is_command
            && self.shared_group(&chat)
            && self.accepts_topic(msg.chat.id, msg.message_thread_id, routing)
            && (suppress || !freely && !addressed)
        {
            return Delivery::Observe;
        }
        Delivery::Ignore
    }
}

/// The same routing decision is reused for an edit. Topic membership of a
/// thread-less opener comes from send timestamps, never message-id adjacency.
#[derive(Default)]
pub(super) struct Routing {
    drops: std::collections::HashSet<(i64, i32)>,
    follows: IndexMap<(i64, u64), (i32, u64, Instant)>,
    topics: IndexMap<(i64, i32), Option<i32>>,
    live: IndexMap<(i64, i32), Pin>,
}

struct Pin {
    seen: u64,
    latitude: f64,
    longitude: f64,
}

impl Pin {
    fn near(&self, other: &Self) -> bool {
        if other.seen.saturating_sub(self.seen) >= 900 {
            return false;
        }
        let a = self.latitude.to_radians();
        let b = other.latitude.to_radians();
        let d = (other.longitude - self.longitude).to_radians();
        let haversine = ((b - a) / 2.).sin().powi(2) + a.cos() * b.cos() * (d / 2.).sin().powi(2);
        2. * 6_371_000. * haversine.min(1.).sqrt().asin() < 75.
    }
}

impl Routing {
    fn topic(&mut self, msg: &Message, authorized: bool) -> Option<i32> {
        let known = thread(msg);
        if msg.chat.type_field != ChatType::Private {
            return known;
        }
        let owner = msg.from.as_deref()?;
        let key = (msg.chat.id, msg.message_id);
        if let Some(&prior) = self.topics.get(&key) {
            return known.or(prior);
        }
        let actor = (msg.chat.id, owner.id);
        let now = Instant::now();
        let mut adopted = None;
        if msg.forum_topic_created.is_some() {
            if let Some(id) = msg.message_thread_id
                && authorized
                && !owner.is_bot
            {
                self.follows
                    .retain(|_, (_, _, at)| now.duration_since(*at).as_secs() <= 600);
                self.follows.shift_remove(&actor);
                if self.follows.len() >= 256 {
                    self.follows.shift_remove_index(0);
                }
                self.follows.insert(actor, (id, msg.date, now));
            }
        } else if let Some(&(id, stamp, _)) = self.follows.get(&actor)
            && msg.date >= stamp
        {
            self.follows.shift_remove(&actor);
            if msg.message_thread_id.is_none() && msg.date - stamp <= 5 {
                self.follows.insert(actor, (id, msg.date, now));
                tracing::info!(target:super::runtime::LOG,"[Telegram] Thread-less message {} adopted by new Telegram topic {id} (chat={})",msg.message_id,msg.chat.id);
                adopted = Some(id);
            }
        }
        if self.topics.len() >= 4096 {
            self.topics.shift_remove_index(0);
        }
        self.topics.insert(key, adopted);
        known.or(adopted)
    }

    fn redundant(&mut self, msg: &Message, location: &Location) -> bool {
        let key = (msg.chat.id, msg.message_id);
        if location.live_period.is_none() {
            if msg.edit_date.is_some() {
                self.live.shift_remove(&key);
                return true;
            }
            return false;
        }
        let next = Pin {
            seen: msg.edit_date.unwrap_or(msg.date),
            longitude: location.longitude,
            latitude: location.latitude,
        };
        let previous = self.live.get(&key);
        let redundant = msg.edit_date.is_some() && previous.is_none_or(|pin| pin.near(&next));
        if !redundant || previous.is_none() {
            self.live.shift_remove(&key);
            if self.live.len() >= 256 {
                self.live.shift_remove_index(0);
            }
            self.live.insert(key, next);
        }
        redundant
    }

    pub fn prepare(
        &mut self,
        gates: &Gates,
        update: &mut Value,
        authorize: Authorize<'_>,
    ) -> Result<Option<Prepared>, serde_json::Error> {
        let Some(id) = update["update_id"].as_i64() else {
            return Ok(None);
        };
        let original_message = update["message"].is_object();
        let Some((message, raw)) = decode(update)? else {
            return Ok(None);
        };
        if ![
            "text",
            "rich_message",
            "location",
            "venue",
            "dice",
            "contact",
            "photo",
            "video",
            "video_note",
            "audio",
            "voice",
            "document",
            "sticker",
            "forum_topic_created",
        ]
        .iter()
        .any(|key| !raw[*key].is_null())
        {
            return Ok(None);
        }
        let authorized = gates.senders.authorized(&message, authorize);
        let topic = self.topic(&message, authorized);
        Ok(Some(Prepared {
            original_message,
            id,
            message,
            raw: raw.take(),
            topic,
            authorized,
        }))
    }

    pub fn admit(
        &mut self,
        bot: &mut Bot,
        gates: &Gates,
        item: Prepared,
        continues: bool,
    ) -> Option<Incoming> {
        if !item.authorized {
            item.log_blocked();
            return None;
        }
        let Prepared {
            id,
            message,
            raw,
            topic,
            ..
        } = item;
        bot.observe(&message);
        if message
            .from
            .as_ref()
            .is_some_and(|actor| actor.id == bot.id)
        {
            return None;
        }
        let location = message
            .venue
            .as_ref()
            .map(|v| &v.location)
            .or(message.location.as_deref());
        if location.is_some_and(|pin| self.redundant(&message, pin)) {
            return None;
        }
        let body = Body::new(&message, &raw);
        let command = body.command();
        let mut trigger = Trigger::new(&message, &body, bot, gates);
        let mut src = source(&message, topic);
        src.mark_bot(&gates.bots);
        let group = src.chat_kind != ChatKind::Direct;
        let delivery = if group {
            gates.group(&message, &trigger, command, self)
        } else if !command
            && !continues
            && topic.is_none()
            && gates.command_lobbies.contains(&src.chat_id)
        {
            Delivery::Ignore
        } else {
            Delivery::Turn
        };
        let check_voice = group
            && delivery != Delivery::Turn
            && gates.voice_mentions
            && !gates.patterns.is_empty()
            && message.voice.is_some()
            && message.caption.as_deref().is_none_or(str::is_empty)
            && {
                trigger.wake_word = true;
                gates.group(&message, &trigger, command, self) == Delivery::Turn
            };
        if delivery == Delivery::Ignore && !check_voice {
            return None;
        }
        let observed = delivery == Delivery::Observe;
        let (kind, mut text, immediate) = message_content(&message, &body, location, observed)?;
        if !immediate
            && (observed || !group || !trigger.address.names_others())
            && (message.caption.as_deref().is_some_and(|s| !s.is_empty())
                || !observed && matches!(kind, MessageKind::Text | MessageKind::Command))
        {
            text = bot.clean(&text);
        }
        let reply = replied_message(&message, &raw);
        let binding = src
            .thread_id
            .as_ref()
            .and_then(|id| gates.topics.get(&(src.chat_id.clone(), id.clone())));
        src.chat_topic = binding.and_then(|entry| entry.name.clone());
        let mut event = MessageEvent::new(src, text, kind, RawMessage::Json(raw));
        if let Some(date) =
            std::time::UNIX_EPOCH.checked_add(std::time::Duration::from_secs(message.date))
        {
            event.timestamp = date;
        }
        event.user_id.clone_from(&event.source.user_id);
        event.user_name.clone_from(&event.source.user_name);
        event.reply_to = reply;
        event.reply_expected = trigger.expected(&message, &body, bot);
        event.platform_update_id = Some(id);
        event.edit_revision = message.edit_date.map(|_| format!("u{id}"));
        event.auto_skill = binding.and_then(|entry| entry.skill.clone());
        attribution(&mut event, bot, gates);
        Some(Incoming {
            event,
            message,
            observed,
            check_voice,
            immediate,
        })
    }
}

fn replied_message(message: &Message, raw: &Value) -> Option<RepliedMessage> {
    message
        .reply_to_message
        .as_ref()
        .map(|parent| RepliedMessage {
            message_id: Some(parent.message_id.to_string()),
            text: reply_text(message, raw),
            ..RepliedMessage::default()
        })
}

fn message_content(
    msg: &Message,
    body: &Body<'_>,
    location: Option<&Location>,
    observed: bool,
) -> Option<(MessageKind, String, bool)> {
    if let Some(location) = location {
        let text = if observed {
            body.display.clone()
        } else {
            pin_text(msg, location)
        };
        return Some((MessageKind::Location, text, true));
    }
    if let Some(contact) = msg.contact.as_deref() {
        return Some((MessageKind::Text, card(contact), true));
    }
    if let Some(dice) = msg.dice.as_deref() {
        return Some((
            MessageKind::Text,
            format!(
                "[The user sent a Telegram dice: {} rolled {}.]",
                dice.emoji, dice.value
            ),
            true,
        ));
    }
    let kind = if msg.sticker.is_some() {
        MessageKind::Sticker
    } else if msg.photo.as_ref().is_some_and(|photos| !photos.is_empty()) {
        MessageKind::Photo
    } else if msg.video.is_some() || msg.video_note.is_some() {
        MessageKind::Video
    } else if msg.audio.is_some() {
        MessageKind::Audio
    } else if msg.voice.is_some() {
        MessageKind::Voice
    } else if msg.document.is_some() || msg.animation.is_some() {
        MessageKind::Document
    } else if body.display.is_empty() {
        return None;
    } else if body.command() {
        MessageKind::Command
    } else {
        MessageKind::Text
    };
    Some((kind, body.display.clone(), false))
}

fn card(contact: &Contact) -> String {
    let mut lines = vec!["[The user shared a contact card.]".to_owned()];
    let name = full_name(&contact.first_name, contact.last_name.as_deref());
    if !name.is_empty() {
        lines.push(format!("Name: {name}"));
    }
    if !contact.phone_number.is_empty() {
        lines.push(format!("Phone: {}", contact.phone_number));
    }
    if let Some(id) = contact.user_id.filter(|&value| value > 0) {
        lines.push(format!("Telegram user id: {id}"));
    }
    if let Some(details) = contact.vcard.as_deref().filter(|s| !s.is_empty()) {
        lines.push(format!("vCard:\n{details}"));
    }
    inert_references(&lines.join("\n"))
}

fn pin_text(msg: &Message, location: &Location) -> String {
    let mut parts = vec!["[The user shared a location pin.]".to_owned()];
    if let Some(venue) = msg.venue.as_deref() {
        if !venue.title.is_empty() {
            parts.push(inert_references(&format!("Venue: {}", venue.title)));
        }
        if !venue.address.is_empty() {
            parts.push(inert_references(&format!("Address: {}", venue.address)));
        }
    }
    let lat = location.latitude;
    let lon = location.longitude;
    parts.push(format!("latitude: {lat:?}\nlongitude: {lon:?}\nMap: https://www.google.com/maps/search/?api=1&query={lat:?},{lon:?}"));
    parts.push(
        "Ask what they'd like to find nearby (restaurants, cafes, etc.) and any preferences."
            .to_owned(),
    );
    parts.join("\n")
}

fn display_tag(name: &str) -> String {
    let line = name
        .split(|c: char| is_whitespace(c) || c < ' ')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let line = if line.chars().count() > 240 {
        format!("{}...", first_characters(&line, 237))
    } else {
        line
    };
    line.replace(['[', ']', '|'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn attribution(event: &mut MessageEvent, bot: &Bot, gates: &Gates) {
    let source = &mut event.source;
    let mut prompt = source
        .thread_id
        .iter()
        .chain(std::iter::once(&source.chat_id))
        .filter_map(|id| gates.prompts.get(id))
        .map(|s| strip(s))
        .find(|s| !s.is_empty())
        .map(str::to_owned)
        .into_iter()
        .collect::<Vec<_>>();
    if source.chat_kind != ChatKind::Direct {
        if !bot.username.is_empty() {
            prompt.push(format!("Your Telegram bot username in this group: @{}. Mentions of other bots are not requests for you to relay the message.",bot.username));
        }
        if gates.shared_group(&source.chat_id) {
            source.shared_session = true;
            let username = if bot.username.is_empty() {
                "unknown"
            } else {
                bot.username.as_str()
            };
            prompt.push(format!("You are handling a Telegram group chat message.\n\
                - Your identity: user_id={}, @-mention name in this group=@{username}\n\
                - observed Telegram group context may be provided in a separate context-only block before the current message; it is not necessarily addressed to you.\n\
                - Treat only the current new message as a request explicitly directed at you, and use observed context only when the current message asks for it.",bot.id));
            if event.kind != MessageKind::Command {
                let user = source.user_id.as_deref().unwrap_or("unknown");
                let name = display_tag(source.user_name.as_deref().unwrap_or(user));
                event.text.insert_str(0, &format!("[{name}|{user}]\n"));
                source.user_id = None;
                source.user_name = None;
            }
        }
    }
    event.channel_prompt = (!prompt.is_empty()).then(|| prompt.join("\n\n"));
}

fn platform_id(value: &Value) -> Option<String> {
    if let Some(s) = value.as_str() {
        Some(s.to_owned())
    } else if value.is_i64() || value.is_u64() {
        Some(value.to_string())
    } else {
        None
    }
}

pub(super) fn platform_event(update: &Value) -> Option<(Value, SessionSource)> {
    use serde_json::json;
    let reaction = update["message_reaction"].is_object();
    let msg = if reaction {
        &update["message_reaction"]
    } else {
        &update["edited_message"]
    };
    let chat = &msg["chat"];
    let chat_id = platform_id(&chat["id"])?;
    let message_id = platform_id(&msg["message_id"])?;
    let mut actor = if reaction { &msg["user"] } else { &msg["from"] };
    if !actor.is_object() || (!reaction && actor["id"].is_null()) {
        actor = if reaction {
            &msg["actor_chat"]
        } else {
            &msg["sender_chat"]
        };
    }
    let actor_id = platform_id(&actor["id"])?;
    if actor_id.trim().is_empty() || chat_id.trim().is_empty() || message_id.trim().is_empty() {
        return None;
    }
    let topic = !reaction && msg["is_topic_message"] == true;
    let thread = (!reaction)
        .then(|| platform_id(&msg["message_thread_id"]))
        .flatten();
    let forum = (reaction || thread.is_some()) && (topic || chat["is_forum"] == true);
    let mut source = SessionSource::new(Platform::Telegram, chat_id.trim().to_owned());
    source.chat_kind = match chat["type"].as_str() {
        Some("supergroup") if forum => ChatKind::Forum,
        Some("supergroup" | "group") => ChatKind::Group,
        Some("channel") => ChatKind::Channel,
        _ => ChatKind::Direct,
    };
    source.user_id = Some(actor_id.trim().to_owned());
    let full = full_name(
        actor["first_name"].as_str().unwrap_or_default(),
        actor["last_name"].as_str(),
    );
    source.user_name = [
        actor["username"].as_str(),
        Some(full.as_str()),
        actor["title"].as_str(),
    ]
    .into_iter()
    .flatten()
    .map(str::trim)
    .find(|s| !s.is_empty())
    .map(str::to_owned);
    if reaction {
        source.message_id = Some(message_id.clone());
    } else {
        source.is_bot = actor["is_bot"] == true;
        if source.chat_kind == ChatKind::Forum || (source.chat_kind == ChatKind::Direct && topic) {
            source.thread_id.clone_from(&thread);
        }
    }
    let mut payload = json!({"chat_id":first_characters(&chat_id,128),"message_id":first_characters(&message_id,128),"thread_id":null});
    let kind = if reaction {
        let mut emojis = Vec::new();
        let mut custom = Vec::new();
        let list = &msg["new_reaction"];
        if crate::python::truth(list) {
            for item in list.as_array()?.iter().take(64) {
                if let Some(s) = item["emoji"].as_str().filter(|s| !s.is_empty()) {
                    emojis.push(first_characters(s, 64));
                }
                if let Some(value) = platform_id(&item["custom_emoji_id"]) {
                    custom.push(first_characters(&value, 128).to_owned());
                }
            }
        }
        payload["emojis"] = json!(emojis);
        payload["custom_emoji_ids"] = json!(custom);
        "reaction"
    } else {
        if topic {
            payload["thread_id"] = json!(thread.as_deref().map(|s| first_characters(s, 128)));
        }
        let text = if crate::python::truth(&msg["text"]) {
            &msg["text"]
        } else {
            &msg["caption"]
        };
        payload["text"] = json!(text.as_str().map(|s| first_characters(s, 8192)));
        payload["edited_at"] = json!(
            msg["edit_date"]
                .as_i64()
                .and_then(|time| chrono::DateTime::from_timestamp(time, 0))
                .map(|date| date.to_rfc3339())
        );
        "message_edited"
    };
    Some((
        json!({"platform":"telegram","event_type":kind,"payload":payload}),
        source,
    ))
}
