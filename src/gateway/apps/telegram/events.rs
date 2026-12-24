//! Makes the event of the gateway from a message.

use base16ct::lower;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    Done,
    adapter::{Adapter, settings},
    gates::{GATES, Gates},
    groups::{BOT, Group, Own, known_kind},
    message::{Message, fields, needs},
    names,
    routes::number,
    words,
};
use crate::gateway::{
    delivery::{address::chat_prompt, caught},
    python::{is_space, strip},
    rules::{
        Call, Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Dict, Tuple, is_true, to_text},
    },
};

const EVENT: &str = "gateway.platforms.event:MessageEvent";

/// The parts of a message that go into its event.
macro_rules! whole {
    ($on:literal) => {
        needs!(
            fields!($on, chat),
            fields!($on, sender),
            fields!($on, words),
            fields!($on, reply),
            fields!(
                $on,
                "reply_to_message.text",
                "reply_to_message.caption",
                "reply_to_message.rich_message"
            ),
            fields!($on, "reply_to_message.api_kwargs"),
            fields!(
                $on,
                "reply_to_message.entities[type,offset,length,url,user.id]"
            ),
            fields!(
                $on,
                "reply_to_message.caption_entities[type,offset,length,url,user.id]"
            ),
            fields!($on, "quote", "quote.text", "quote.position"),
            fields!(
                $on,
                "chat.title",
                "chat.full_name",
                "from_user.full_name",
                "message_id"
            ),
            fields!(
                $on,
                "forum_topic_created",
                "forum_topic_created.name",
                "edit_date"
            ),
            fields!($on, "voice", "video_note", "audio"),
        )
    };
}
pub(super) use whole;

/// The parts of the adapter for the topics of private chats.
pub(super) const TOPICS: &[&str] = &[
    "_dm_topics",
    "_dm_topics_config",
    "_get_dm_topic_info.__qualname__",
];

/// The name of a topic and the skill that belongs to it.
#[derive(Default)]
struct Topic {
    name: Value,
    skill: Value,
}

impl Topic {
    fn of(entry: &Value) -> Self {
        let get = |name: &str| entry.get(name).cloned().unwrap_or_default();
        Self {
            name: get("name"),
            skill: get("skill"),
        }
    }
}

fn items(value: Option<&Value>) -> &[Value] {
    value
        .and_then(Value::as_array)
        .map_or_default(Vec::as_slice)
}

/// `str(value)`, where Python wants the text of a number or of a name.
fn text(value: &Value) -> Done<String> {
    to_text(value).ok_or_else(for_python)
}

/// The entry of a topic in the private chat with this person: from `config.yaml`, else only its name.
fn known_topic(topics: &Dict, config: &Value, chat: &str, thread: i64) -> Option<Value> {
    let start = format!("{chat}:");
    let mut names = topics.0.iter().filter(|(_, id)| **id == thread);
    let name = names.find_map(|(key, _)| key.strip_prefix(&start))?;
    let chats = items(Some(config)).iter();
    let chats =
        chats.filter(|entry| entry.get("chat_id").and_then(to_text).as_deref() == Some(chat));
    let mut topics = chats.flat_map(|entry| items(entry.get("topics")));
    let entry = topics.find(|topic| topic.get("name").is_some_and(|known| known == name));
    Some(entry.cloned().unwrap_or_else(|| json!({"name": name})))
}

/// The topic of a group in `config.yaml`. The older form has the number of the group as the key.
fn topic_of_group(groups: &Value, chat: &str, thread: &str) -> Done<Option<Topic>> {
    let entries: Vec<(String, &Value)> = match groups {
        Value::Object(groups) => groups
            .iter()
            .map(|(chat, topics)| (chat.clone(), topics))
            .collect(),
        groups => {
            let entries = items(Some(groups)).iter().filter_map(Value::as_object);
            let entries = entries.map(|entry| {
                let id = entry
                    .get("chat_id")
                    .map_or_else(|| Ok(String::new()), text)?;
                Ok((id, entry.get("topics").unwrap_or(&Value::Null)))
            });
            entries.collect::<Done<_>>()?
        }
    };
    let Some((_, topics)) = entries.into_iter().find(|(id, _)| id == chat) else {
        return Ok(None);
    };
    for topic in items(Some(topics)).iter().filter(|topic| topic.is_object()) {
        let id = topic.get("thread_id").filter(|id| !id.is_null());
        if id.map(text).transpose()?.as_deref() == Some(thread) {
            return Ok(Some(Topic::of(topic)));
        }
    }
    Ok(None)
}

impl Adapter<'_> {
    /// What `config.yaml` says about a topic of a private chat. A new topic can be in the file since a moment ago.
    async fn private_topic(&self, chat: &str, thread: &str) -> Done<Value> {
        if !self.own("_get_dm_topic_info") {
            return self.it.call("_get_dm_topic_info", (chat, thread)).await;
        }
        let thread = number(thread)?;
        let topics = self.setting::<Dict>("_dm_topics").ok_or_else(for_python)?;
        let config = self
            .setting::<Value>("_dm_topics_config")
            .unwrap_or_default();
        if let Some(topic) = known_topic(&topics, &config, chat, thread) {
            return Ok(topic);
        }
        self.it
            .call::<()>("_reload_dm_topics_from_config", ())
            .await?;
        let topics: Dict = self.it.field("_dm_topics").await?;
        let config: Value = self.it.field("_dm_topics_config").await?;
        Ok(known_topic(&topics, &config, chat, thread).unwrap_or_default())
    }

    async fn topic_of(
        &self,
        message: &Message<'_>,
        (chat, kind, thread): (&str, &str, Option<&str>),
        groups: &Value,
    ) -> Done<Topic> {
        let Some(thread) = thread.filter(|thread| !thread.is_empty()) else {
            return Ok(Topic::default());
        };
        if kind == "group" {
            return Ok(topic_of_group(groups, chat, thread)?.unwrap_or_default());
        }
        if kind != "dm" {
            return Ok(Topic::default());
        }
        let known = self.private_topic(chat, thread).await?;
        let mut topic = if is_true(&known) {
            Topic::of(&known)
        } else {
            Topic::default()
        };
        // The message about a new topic has its name.
        let name = message.get("forum_topic_created.name")?;
        if message.has("forum_topic_created")? && is_true(&name) {
            self.it
                .call::<()>("_cache_dm_topic_from_message", (chat, thread, &name))
                .await?;
            if !is_true(&topic.name) {
                topic.name = name;
            }
        }
        Ok(topic)
    }

    /// The number and the text of the message that the person answered. A part that the person marked wins over the
    /// whole text.
    async fn answered(
        &self,
        message: &Message<'_>,
        answered: &Message<'_>,
        chat: &str,
    ) -> Done<(Value, Value)> {
        if !message.has("reply_to_message")? {
            return Ok((Value::Null, Value::Null));
        }
        let id = message.written("reply_to_message.message_id")?;
        if !message.get("quote")?.is_null() {
            let quote = words::quoted(&message.under("quote."), answered)?;
            if !quote.is_empty() {
                return Ok((id.into(), quote.into()));
            }
        }
        let text = answered.whole_text()?;
        if !text.is_empty() {
            return Ok((id.into(), text.into()));
        }
        let find = "gateway.rich_sent_store:lookup";
        let found: Value = caught(self.it.function(find, (chat, &id)).await)?.unwrap_or_default();
        if !is_true(&found) {
            tracing::warn!(
                "[{}] reply_to_id={id} carries no recoverable text: Telegram echoed no body and the sent index has no \
                 entry",
                self.name()
            );
        }
        Ok((id.into(), found))
    }
}

impl Message<'_> {
    /// The sign of one edit of a message, or `None` for a new message. Two edits in one second have the same time.
    async fn edit(&self, near: &Live<'_>, update: &Value) -> Done<Value> {
        let edited = self.get("edit_date")?;
        if edited.is_null() || near.child("edit_date.timestamp").await?.is_none() {
            return Ok(Value::Null);
        }
        if !update.is_null() {
            return Ok(format!("u{}", text(update)?).into());
        }
        let time: f64 = near.call("edit_date.timestamp", ()).await?;
        let text = match self.text("text")? {
            text if text.is_empty() => self.text("caption")?,
            text => text,
        };
        let hash = lower::encode_string(&Sha256::digest(text)[..8]);
        Ok(format!("{:.0}.{hash}", time.trunc()).into())
    }
}

impl Group<'_, '_> {
    /// Whether the message begins with the name of somebody else.
    fn begins_with_other(&self) -> bool {
        self.sources.iter().any(|(text, entities)| {
            let start = text.chars().take_while(|letter| is_space(*letter)).count();
            entities.iter().any(|entity| {
                usize::try_from(entity.start) == Ok(start) && self.is_other(text, entity)
            })
        })
    }

    fn is_other(&self, text: &str, entity: &words::Entity) -> bool {
        names::names_other(text, entity, &self.own.name, &self.own.id)
    }

    fn names_others(&self) -> bool {
        let mut entities = self
            .sources
            .iter()
            .flat_map(|(text, all)| all.iter().map(move |entity| (text, entity)));
        entities.any(|(text, entity)| self.is_other(text, entity))
    }

    /// Whether the message needs an answer. `None` means that the agent can stay silent.
    async fn wants_answer(&self) -> Done<Option<bool>> {
        let (message, text) = (&self.message, self.message.written_text()?);
        if strip(&text).starts_with('/')
            || message.answers(&self.own)?
            || self.names_us()
            || self.wakes().await?
        {
            return Ok(Some(true));
        }
        if !self.own.is_there || self.own.name.is_empty() {
            return Ok(None);
        }
        // In a topic each message has the first one of the topic as an answered message.
        let is_start = message.has("is_topic_message")?
            && message.get("reply_to_message.message_id")? == message.get("message_thread_id")?;
        if !message.get("reply_to_message")?.is_null() && !is_start {
            let is_unknown = message.get("reply_to_message.from_user")?.is_null()
                || !message.get("reply_to_message.sender_chat")?.is_null();
            return Ok((!is_unknown).then_some(false));
        }
        if self.begins_with_other() {
            return Ok(Some(false));
        }
        let mut is_spoken = false;
        for sound in ["voice", "video_note", "audio"] {
            is_spoken |= text.is_empty() && message.has(sound)?;
        }
        Ok((!text.contains('?') && !is_spoken).then_some(false))
    }

    /// The text for the agent. With the names of others in it, our own name stays too.
    fn clean(&self, text: String, is_in_group: bool) -> String {
        if is_in_group && self.names_others() {
            text
        } else {
            names::without_name(&text, &self.own.name)
        }
    }

    /// Tells the agent its name in the group. It is always the same, so the agent can keep its start in the cache.
    fn with_name(&self, prompt: Option<String>) -> Option<String> {
        if !self.own.is_there || self.own.name.is_empty() {
            return prompt;
        }
        let name = format!(
            "Your Telegram bot username in this group: @{}. Mentions of other bots are not requests for you to relay \
             the message.",
            self.own.name
        );
        Some(match prompt.filter(|prompt| !prompt.is_empty()) {
            Some(prompt) => format!("{prompt}\n\n{name}"),
            None => name,
        })
    }
}

/// What the event needs besides the message.
pub(super) struct Incoming<'m> {
    pub(super) message: Message<'m>,
    pub(super) answered: Message<'m>,
    pub(super) it: Live<'m>,
    pub(super) kind: Value,
    pub(super) update: Value,
    /// Whether the message speaks to the bot, so that the name of the bot goes out of the text.
    pub(super) is_for_us: bool,
    /// Another text than the one of the message.
    pub(super) text: Option<String>,
}

impl Incoming<'_> {
    pub(super) async fn event<'a>(&self, gates: &Gates<'a, '_>, own: Own) -> Done<Live<'a>> {
        let (adapter, message) = (gates.adapter, &self.message);
        let chat = message.chat_id()?;
        let kind = known_kind(&message.chat_kind()?);
        let mut thread = message.topic()?;
        if kind == "dm" {
            // The first message of a new topic can come without the number of the topic.
            let created: Option<String> =
                adapter.it.call("_admit_topic_follow", [&self.it]).await?;
            thread = thread.or(created);
        }
        let groups = gates.get("group_topics");
        let topic = adapter
            .topic_of(message, (&chat, kind, thread.as_deref()), groups)
            .await?;
        let (title, full_name) = (message.get("chat.title")?, message.get("chat.full_name")?);
        let has_sender = message.has("from_user")?;
        let user_name = if has_sender {
            message.get("from_user.full_name")?
        } else {
            match kind {
                "dm" if !full_name.is_null() => full_name.clone(),
                "channel" => title.clone(),
                _ => Value::Null,
            }
        };
        let user = if has_sender {
            Some(message.written("from_user.id")?)
        } else {
            ["dm", "channel"].contains(&kind).then_some(chat.clone())
        };
        let id = message.written("message_id")?;
        let named = json!({
            "chat_id": chat,
            "chat_name": if is_true(&title) { title } else { full_name },
            "chat_type": kind,
            "user_id": user,
            "user_name": user_name,
            "thread_id": thread,
            "chat_topic": topic.name,
            "message_id": id,
            "is_bot": has_sender && message.has("from_user.is_bot")?,
        });
        let source = adapter.it.part_of_named("build_source", (), named).await?;
        let (reply_id, reply_text) = adapter.answered(message, &self.answered, &chat).await?;
        let mut prompt = chat_prompt(
            &gates.extra,
            &json!(thread.as_deref().unwrap_or(&chat)),
            &thread
                .as_ref()
                .map_or(Value::Null, |_| chat.as_str().into()),
        );
        let mut text = message.whole_text()?;
        let mut wants_answer = (kind == "dm").then_some(true);
        if message.is_in_group()? {
            let group = Group::new(adapter, *message, own)?;
            if kind == "group" {
                wants_answer = group.wants_answer().await?;
            }
            prompt = group.with_name(prompt);
            if self.is_for_us {
                text = group.clean(text, true);
            }
        } else if self.is_for_us {
            text = names::without_name(&text, &own.name);
        }
        let named = json!({
            "text": self.text.as_ref().unwrap_or(&text),
            "message_type": self.kind,
            "source": source,
            "raw_message": self.it,
            "message_id": id,
            "platform_update_id": self.update,
            "user_id": user.filter(|user| !user.is_empty()),
            "user_name": user_name,
            "reply_to_message_id": reply_id,
            "reply_to_text": reply_text,
            "auto_skill": topic.skill,
            "channel_prompt": prompt,
            "reply_expected": wants_answer,
            "edit_revision": message.edit(&self.it, &self.update).await?,
            "timestamp": message.field("date"),
        });
        adapter.it.other(EVENT).part_of_named("", (), named).await
    }
}

const MESSAGE: &[&str] = needs!(settings!(""), GATES, BOT, TOPICS, whole!(".message."));
/// The needs of a function that gets the adapter and a message.
const GIVEN: &[&str] = needs!(
    settings!(
        ".adapter.",
        "_bot.id",
        "_bot.username",
        "_bot_username_observed",
        "_mention_patterns",
    ),
    whole!(".message."),
);

fn given<'a, 'b>(call: &'a Call, adapter: &'b Adapter<'a>) -> Done<Group<'a, 'b>> {
    Group::new(adapter, Message::new(call, ".message."), Own::of(adapter)?)
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.telegram_context:group_reply_expected",
        GIVEN,
        |call, chat_type: String| async {
            if chat_type == "group" {
                given(call, &Adapter::given(call))?.wants_answer().await
            } else {
                Ok((chat_type == "dm").then_some(true))
            }
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_context:group_trigger_text",
        GIVEN,
        |call, text: Option<String>| async {
            let adapter = Adapter::given(call);
            let group = given(call, &adapter)?;
            let is_in_group = group.message.is_in_group()?;
            Ok(text.map(|text| group.clean(text, is_in_group)))
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._build_message_event",
        MESSAGE,
        |call, msg_type: Value, update_id: Value| async {
            let adapter = Adapter::of(call);
            let gates = Gates::new(&adapter).await?;
            let message = Message::new(call, ".message.");
            let incoming = Incoming {
                answered: message.under("reply_to_message."),
                message,
                it: Live::argument(call, "message"),
                kind: msg_type,
                update: update_id,
                is_for_us: false,
                text: None,
            };
            incoming.event(&gates, Own::of(&adapter)?).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._reply_context",
        MESSAGE,
        |call| async {
            let message = Message::new(call, ".message.");
            let answered = message.under("reply_to_message.");
            let chat = message.chat_id()?;
            let items = Adapter::of(call)
                .answered(&message, &answered, &chat)
                .await?;
            Ok(Tuple { items })
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._edit_revision",
        fields!(".message.", "edit_date", "text", "caption"),
        |call, update_id: Value| async {
            let message = Message::new(call, ".message.");
            message
                .edit(&Live::argument(call, "message"), &update_id)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._get_dm_topic_info",
        needs!(settings!(""), TOPICS),
        |call, chat_id: String, thread_id: Option<String>| async {
            match thread_id.filter(|thread| !thread.is_empty()) {
                Some(thread) => Adapter::of(call).private_topic(&chat_id, &thread).await,
                None => Ok(Value::Null),
            }
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._resolve_topic_binding",
        MESSAGE,
        |call, chat_type: String, thread_id_str: Option<String>| async {
            let adapter = Adapter::of(call);
            let extra = adapter
                .setting::<Dict>("config.extra")
                .ok_or_else(for_python)?
                .0;
            let message = Message::new(call, ".message.");
            let place = (&*message.chat_id()?, &*chat_type, thread_id_str.as_deref());
            let groups = extra.get("group_topics").unwrap_or(&Value::Null);
            let topic = adapter.topic_of(&message, place, groups).await?;
            Ok(Tuple {
                items: (topic.name, topic.skill),
            })
        }
    ),
];
