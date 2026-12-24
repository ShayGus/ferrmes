//! When the bot answers a message in a group, and what it does with the other messages.
//!
//! The bot answers each message of a private chat. In a group a message must reach it: with its name, as an answer to
//! it, with a word that wakes it, or in a group where it is free to answer. The owner says in `config.yaml` which
//! groups and topics count.

use serde_json::{Value, json};

use super::{
    Done,
    adapter::{Adapter, settings},
    gates::{GATES, Gates},
    message::{GENERAL, Message, Source, fields, handle, kind, needs},
    names,
};
use crate::gateway::{
    python::{integer, repr, strip},
    rules::{
        Call, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{AnyText, Object, Truth, is_true, to_text},
    },
};

/// The fields of the adapter that say who the bot is.
pub(super) const BOT: &[&str] = &[
    "_bot",
    "_bot.id",
    "_bot.username",
    "_bot_username_observed",
    "_mention_patterns",
    "name",
];

/// All that the rules of a group read.
const GROUP: &[&str] = needs!(
    settings!(""),
    GATES,
    BOT,
    fields!(".message.", chat),
    fields!(".message.", sender),
    fields!(".message.", words),
    fields!(".message.", reply),
    fields!(".message.", "message_id"),
);

/// This bot, as Telegram knows it.
#[derive(Clone)]
pub(super) struct Own {
    pub(super) is_there: bool,
    pub(super) id: Value,
    /// The name without the `@`. It can change while the gateway runs.
    pub(super) name: String,
}

impl Own {
    pub(super) fn of(adapter: &Adapter<'_>) -> Done<Self> {
        let text = |name: &str| match adapter.setting::<Value>(name) {
            Some(Value::String(text)) => Ok(text),
            Some(other) if is_true(&other) => Err(for_python()),
            _ => Ok(String::new()),
        };
        let seen = text("_bot_username_observed")?;
        Ok(Self {
            is_there: adapter.is("_bot", false),
            id: adapter.setting("_bot.id").unwrap_or_default(),
            name: if seen.is_empty() {
                handle(&text("_bot.username")?)
            } else {
                seen
            },
        })
    }

    /// Keeps a new name of the bot. The library has the old one until its next start.
    async fn learn(&mut self, adapter: &Adapter<'_>, name: &str) -> Done<()> {
        let name = handle(name);
        let before = adapter
            .setting::<AnyText>("_bot_username_observed")
            .unwrap_or_default()
            .0;
        if name.is_empty() || before == name {
            return Ok(());
        }
        adapter.it.set("_bot_username_observed", &name).await?;
        let now: f64 = adapter
            .it
            .function(&format!("{}:time.monotonic", super::ADAPTER), ())
            .await?;
        adapter.it.set("_bot_identity_checked_at", now).await?;
        if !before.is_empty() {
            tracing::info!(
                "[{}] Telegram bot username changed: @{before} -> @{name} (mention routing now follows the new handle)",
                adapter.name()
            );
        }
        self.name = name;
        Ok(())
    }

    /// Learns the name from a message that the bot wrote.
    async fn learn_from(&mut self, adapter: &Adapter<'_>, message: &Message<'_>) -> Done<()> {
        if self.id.is_null() {
            return Ok(());
        }
        for sender in ["from_user", "reply_to_message.from_user"] {
            let id = message.get(&format!("{sender}.id"))?;
            if !message.get(sender)?.is_null() && id == self.id {
                self.learn(adapter, &message.text(&format!("{sender}.username"))?)
                    .await?;
            }
        }
        Ok(())
    }
}

impl Message<'_> {
    pub(super) fn is_from(&self, own: &Own) -> Done<bool> {
        let id = self.get("from_user.id")?;
        Ok(own.is_there && !own.id.is_null() && !id.is_null() && id == own.id)
    }

    /// Whether another bot wrote it.
    fn is_from_other_bot(&self, own: &Own) -> Done<bool> {
        let id = self.get("from_user.id")?;
        Ok(self.has("from_user.is_bot")? && (own.id.is_null() || id.is_null() || id != own.id))
    }

    /// Whether it answers a message of the bot. In a topic each message has the first one of the topic as an answered
    /// message, and that says nothing.
    pub(super) fn answers(&self, own: &Own) -> Done<bool> {
        if !own.is_there || !self.has("reply_to_message")? {
            return Ok(false);
        }
        let topic = self.get("message_thread_id")?;
        let is_start = !self.get("reply_to_message.forum_topic_created")?.is_null()
            && !topic.is_null()
            && self.get("reply_to_message.message_id")? == topic;
        Ok(!is_start
            && self.has("reply_to_message.from_user")?
            && self.get("reply_to_message.from_user.id")? == own.id)
    }
}

/// A message in a group, with the bot that reads it.
pub(super) struct Group<'a, 'b> {
    adapter: &'b Adapter<'a>,
    pub(super) message: Message<'a>,
    pub(super) own: Own,
    pub(super) sources: Vec<Source>,
}

impl<'a, 'b> Group<'a, 'b> {
    pub(super) fn new(adapter: &'b Adapter<'a>, message: Message<'a>, own: Own) -> Done<Self> {
        let sources = message.sources()?;
        Ok(Self {
            adapter,
            message,
            own,
            sources,
        })
    }

    pub(super) fn names_us(&self) -> bool {
        self.own.is_there && names::names_us(&self.sources, &self.own.name, &self.own.id)
    }

    /// Whether the message is in one of the topics of the bot. `topic` is the number of the topic.
    async fn is_in_topic(
        &self,
        gates: &Gates<'_, '_>,
        topic: &Value,
        must_be_number: bool,
    ) -> Done<bool> {
        let topics = gates.topics().await?;
        let adapter = self.adapter;
        let written = if topic.is_null() {
            GENERAL.to_owned()
        } else {
            to_text(topic).ok_or_else(for_python)?
        };
        if !topics.is_empty() && !topics.contains(&written) {
            let args = json!([self.message.it(), topic, "allowed_topics", topics]);
            adapter.it.call::<()>("_log_topic_gate_drop", args).await?;
            return Ok(false);
        }
        if topic.is_null() {
            return Ok(true);
        }
        let Some(number) = integer(&written) else {
            if !must_be_number {
                return Ok(false);
            }
            tracing::warn!(
                "[{}] Ignoring non-numeric Telegram message_thread_id: {}",
                adapter.name(),
                repr(topic)
            );
            return Ok(true);
        };
        Ok(!gates.ignored_topics().await?.contains(&number))
    }

    /// Whether the message speaks to other bots and does not name this one.
    async fn speaks_to_others(&self, shows: bool) -> Done<bool> {
        let own = &self.own.name;
        if !self.own.is_there || own.is_empty() {
            return Ok(false);
        }
        let others = match names::other_target(&self.sources, own) {
            Some(target) => vec![target],
            None if names::bots(&self.sources, own).contains(own) => return Ok(false),
            None => names::addressed(&self.sources, own).into_iter().collect(),
        };
        if others.is_empty() {
            return Ok(false);
        }
        // Maybe the bot has a new name.
        let adapter = self.adapter;
        adapter
            .it
            .call::<()>("_schedule_bot_identity_recheck", ())
            .await?;
        if shows {
            let others = others
                .iter()
                .map(|name| format!("@{name}"))
                .collect::<Vec<_>>();
            tracing::info!(
                "[{}] Skipping message {} in chat {}: addressed to other bot(s) {}",
                adapter.name(),
                repr(&self.message.get("message_id")?),
                self.message.chat_id()?,
                others.join(", ")
            );
        }
        Ok(true)
    }

    async fn is_guest(&self, gates: &Gates<'_, '_>) -> Done<bool> {
        let is_channel = self.message.chat_kind()? == "channel";
        Ok(!is_channel && gates.takes_guests().await? && self.names_us())
    }

    /// Whether another bot wrote the message without the name of this one.
    async fn is_talk_of_bots(&self, gates: &Gates<'_, '_>) -> Done<bool> {
        Ok(gates.wants_name_from_bots().await?
            && self.message.is_from_other_bot(&self.own)?
            && !self.names_us())
    }

    async fn is_in_free_topic(&self, gates: &Gates<'_, '_>) -> Done<bool> {
        let topics = gates.free_topics().await?;
        let chat = self.message.chat_id()?;
        if topics.is_empty() || chat.is_empty() {
            return Ok(false);
        }
        let topic = self.message.topic()?;
        Ok(topics.contains(&format!("{chat}:{}", topic.as_deref().unwrap_or(GENERAL))))
    }

    async fn is_free(&self, gates: &Gates<'_, '_>) -> Done<bool> {
        let chat = self.message.chat_id()?;
        Ok(gates.free_chats().await?.contains(&chat) || self.is_in_free_topic(gates).await?)
    }

    /// Whether a word in the text wakes the bot. The patterns are from the owner, so Python searches them.
    pub(super) async fn wakes(&self) -> Done<bool> {
        let adapter = self.adapter;
        let patterns = adapter
            .setting::<Vec<Value>>("_mention_patterns")
            .ok_or_else(for_python)?;
        if patterns.is_empty() {
            return Ok(false);
        }
        let text = self.message.written_text()?;
        for pattern in patterns {
            if !text.is_empty()
                && adapter
                    .it
                    .made_by("re:search", (pattern, &text))
                    .await?
                    .is_some()
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether the bot answers the message. `is_spoken` means that it heard its word in a voice message.
    async fn is_for_us(&self, gates: &Gates<'_, '_>, is_spoken: bool) -> Done<bool> {
        let topic = self.message.topic()?.map_or(Value::Null, Value::from);
        if !self.is_in_topic(gates, &topic, true).await? {
            return Ok(false);
        }
        if gates.leaves_others().await? && self.speaks_to_others(true).await? {
            return Ok(false);
        }
        let is_guest = self.is_guest(gates).await?;
        let chats = gates.chats().await?;
        if is_guest || (!chats.is_empty() && !chats.contains(&self.message.chat_id()?)) {
            return Ok(is_guest);
        }
        if self.is_talk_of_bots(gates).await? {
            return Ok(false);
        }
        Ok(self.is_free(gates).await?
            || !gates.wants_name().await?
            || self.message.answers(&self.own)?
            || self.names_us()
            || is_spoken
            || self.wakes().await?)
    }

    /// Whether the agent must see a message later that the bot does not answer.
    pub(super) async fn is_to_observe(&self, gates: &Gates<'_, '_>) -> Done<bool> {
        if self.message.is_from(&self.own)?
            || !gates.observes().await?
            || !self.message.is_in_group()?
            || !self
                .is_in_topic(gates, &self.message.get("message_thread_id")?, false)
                .await?
            || (gates.leaves_others().await? && self.speaks_to_others(false).await?)
        {
            return Ok(false);
        }
        if !gates
            .observed_chats()
            .await?
            .contains(&self.message.chat_id()?)
        {
            return Ok(false);
        }
        if self.is_talk_of_bots(gates).await? {
            return Ok(true);
        }
        Ok(!self.is_free(gates).await?
            && gates.wants_name().await?
            && !self.message.answers(&self.own)?
            && !self.names_us()
            && !self.wakes().await?)
    }
}

/// Whether the bot answers a message of a person, in a group or in a private chat.
pub(super) async fn is_for_us(
    gates: &Gates<'_, '_>,
    message: Message<'_>,
    own: &mut Own,
    is_command: bool,
    is_spoken: bool,
) -> Done<bool> {
    let adapter = gates.adapter;
    own.learn_from(adapter, &message).await?;
    if message.is_from(own)? {
        return Ok(false);
    }
    if message.is_in_group()? {
        return Group::new(adapter, message, own.clone())?
            .is_for_us(gates, is_spoken)
            .await;
    }
    if is_command || !is_true(gates.get("ignore_root_dm")) {
        return Ok(true);
    }
    let args = [message.it()];
    let named = json!({"is_command": is_command});
    let is_ignored: Truth = adapter
        .it
        .call_named("_is_ignored_root_dm", args, named)
        .await?;
    Ok(!is_ignored.0)
}

/// Runs one of the rules of a group for the parameter `message`.
async fn group<T>(
    call: &Call,
    work: impl AsyncFnOnce(Group<'_, '_>, &Gates<'_, '_>) -> Done<T>,
) -> Done<T> {
    let adapter = Adapter::of(call);
    let gates = Gates::new(&adapter).await?;
    let group = Group::new(
        &adapter,
        Message::new(call, ".message."),
        Own::of(&adapter)?,
    )?;
    work(group, &gates).await
}

fn own_and<T>(call: &Call, work: impl FnOnce(Own, Message<'_>) -> Done<T>) -> Done<T> {
    work(
        Own::of(&Adapter::of(call))?,
        Message::new(call, ".message."),
    )
}

/// The kind of a chat for the gateway. Telegram makes a large group from each group with a name.
pub(super) fn normal_kind(kind: &str, is_forum: bool) -> &str {
    match kind {
        "" | "private" => "dm",
        "supergroup" if is_forum => "forum",
        "supergroup" => "group",
        other => other,
    }
}

/// The same for a message. A kind that the gateway does not know counts as a private chat.
pub(super) fn known_kind(kind: &str) -> &'static str {
    match normal_kind(kind, false) {
        "group" => "group",
        "forum" => "forum",
        "channel" => "channel",
        _ => "dm",
    }
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._normalize_chat_type",
        &[],
        |call, chat_type: Value, is_forum: Truth| async {
            let kind = if is_true(&chat_type) {
                chat_type
            } else {
                "dm".into()
            };
            let kind = kind.get("v").unwrap_or(&kind);
            let kind = to_text(kind).ok_or_else(for_python)?;
            Ok(normal_kind(&strip(&kind).to_lowercase(), is_forum.0).to_owned())
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._gateway_chat_type",
        |call, is_forum: Truth| async {
            let class = Live::argument(call, "cls");
            let kind: String = class
                .call("_chat_type_str", [Object::argument("chat")])
                .await?;
            let kind = if kind.is_empty() { "dm" } else { strip(&kind) };
            let kind = normal_kind(kind, is_forum.0);
            let is_known = matches!(kind, "group" | "forum" | "channel");
            Ok(if is_known { kind } else { "dm" }.to_owned())
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._chat_type_str",
        &[".chat.type"],
        |call, chat: Value| async {
            if is_true(&chat) {
                kind(
                    call.maybe::<Value>(".chat.type")
                        .map_err(|_| for_python())?
                        .as_ref(),
                )
            } else {
                Ok(String::new())
            }
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._chat_id_str",
        fields!(".message.", "chat.id"),
        |call| async { Message::new(call, ".message.").chat_id() }
    ),
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._topic_id_or_general",
        &[],
        |call, thread_id: Value| {
            if thread_id.is_null() {
                GENERAL.to_owned()
            } else {
                to_text(&thread_id)?
            }
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._is_group_chat",
        fields!(".message.", chat),
        |call| async { Message::new(call, ".message.").is_in_group() }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._effective_message_thread_id",
        fields!(".message.", chat),
        |call| async { Message::new(call, ".message.").topic() }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._current_bot_username",
        BOT,
        |call| async { Ok(Own::of(&Adapter::of(call))?.name) }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._note_bot_username",
        BOT,
        |call, username: AnyText| async {
            let adapter = Adapter::of(call);
            Own::of(&adapter)?.learn(&adapter, &username.0).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._observe_bot_identity_from_message",
        needs!(
            BOT,
            fields!(".message.", sender),
            fields!(".message.", reply)
        ),
        |call| async {
            let adapter = Adapter::of(call);
            let message = Message::new(call, ".message.");
            Own::of(&adapter)?.learn_from(&adapter, &message).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._is_own_message",
        needs!(BOT, fields!(".message.", sender)),
        |call| async { own_and(call, |own, message| message.is_from(&own)) }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._sender_is_other_bot",
        needs!(BOT, fields!(".message.", sender)),
        |call| async { own_and(call, |own, message| message.is_from_other_bot(&own)) }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._is_reply_to_bot",
        needs!(BOT, fields!(".message.", chat), fields!(".message.", reply)),
        |call| async { own_and(call, |own, message| message.answers(&own)) }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._message_mentions_bot",
        needs!(BOT, fields!(".message.", words)),
        |call| async {
            own_and(call, |own, message| {
                Ok(own.is_there && names::names_us(&message.sources()?, &own.name, &own.id))
            })
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._clean_bot_trigger_text",
        BOT,
        |call, text: Option<String>| async {
            let own = Own::of(&Adapter::of(call))?;
            Ok(text.map(|text| names::without_name(&text, &own.name)))
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._explicit_bot_mentions_exclude_self",
        GROUP,
        |call, log_skip: bool| async {
            group(call, async |group, _| {
                group.speaks_to_others(log_skip).await
            })
            .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._message_matches_mention_patterns",
        GROUP,
        |call| async { group(call, async |group, _| group.wakes().await).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._is_guest_mention",
        GROUP,
        |call| async { group(call, async |group, gates| group.is_guest(gates).await).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._bot_sender_suppressed",
        GROUP,
        |call| async {
            group(call, async |group, gates| {
                group.is_talk_of_bots(gates).await
            })
            .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._telegram_is_free_response_topic",
        GROUP,
        |call| async {
            group(call, async |group, gates| {
                group.is_in_free_topic(gates).await
            })
            .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._topic_gates_pass",
        GROUP,
        |call, thread_id: Value, warn_non_numeric: bool| async {
            let is_in = group(call, async |group, gates| {
                group.is_in_topic(gates, &thread_id, warn_non_numeric).await
            });
            // Hermes says `False` or nothing.
            Ok(if is_in.await? {
                Value::Null
            } else {
                false.into()
            })
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._should_observe_unmentioned_group_message",
        GROUP,
        |call| async { group(call, async |group, gates| group.is_to_observe(gates).await).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._should_process_message",
        GROUP,
        |call, is_command: Truth, spoken_mention: Truth| async {
            let adapter = Adapter::of(call);
            let gates = Gates::newest(&adapter).await?;
            let (message, mut own) = (Message::new(call, ".message."), Own::of(&adapter)?);
            is_for_us(&gates, message, &mut own, is_command.0, spoken_mention.0).await
        }
    ),
];
