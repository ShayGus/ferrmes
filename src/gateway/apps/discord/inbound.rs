//! What the bot does with a message from Discord.

use serde_json::{Value, json};

use super::{HERE, id, is_a_discord, is_equal, say};
use crate::gateway::{
    commands::{
        function,
        step::{Step, except, is_a, new},
    },
    python::{is_true, str_of, strip},
    rules::{
        Rule,
        live::Live,
        values::{Object, Set, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._resolve_channel_skills",
        |call| { for_the_channel(&Live::argument(&call, "self"), "resolve_channel_skills").await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._resolve_channel_prompt",
        |call| { for_the_channel(&Live::argument(&call, "self"), "resolve_channel_prompt").await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._reply_target",
        |call| {
            let any = Live::name(&call, "plugins.platforms.discord.adapter:_Snowflake");
            answered(&any, Live::optional(&call, "reference").as_ref()).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._text_batch_delay_for",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let waits = Live::optional(&call, "pending");
                let waits: Option<Value> = match &waits {
                    Some(event) => event.known_field("_bot_tag_debounce").await?,
                    None => None,
                };
                if waits.as_ref().is_some_and(is_true) {
                    return me.field("_text_batch_split_delay_seconds").await;
                }
                let usual =
                    me.other("gateway.platforms.base:BasePlatformAdapter._text_batch_delay_for");
                usual.call::<Value>("", (&me, me.given("pending"))).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._handle_message",
        |call| {
            let (may_by_role, is_recovered): (Value, bool) =
                (call.get("role_authorized")?, call.get("recovered")?);
            let me = Live::argument(&call, "self");
            async {
                let mut turn = Turn::of(&me).await?;
                if !turn.is_for_the_bot().await? || !turn.opens_a_thread().await? {
                    return Ok(false);
                }
                turn.start(may_by_role, is_recovered).await
            }
            .await
        }
    ),
];

/// A setting for a channel, or else for the channel above it.
async fn for_the_channel(me: &Live<'_>, name: &str) -> Step<Value> {
    let args = (
        me.given("self.config.extra"),
        me.given("channel_id"),
        me.given("parent_id"),
    );
    me.function(&format!("gateway.platforms.base:{name}"), args)
        .await
}

/// The message that a person answers. When Discord does not send it, only its number.
async fn answered(any: &Live<'_>, reference: Option<&Live<'_>>) -> Step<Value> {
    let Some(reference) = reference else {
        return Ok(Value::Null);
    };
    if let Some(message) = reference.child("resolved").await?
        && message.known_field::<Value>("id").await?.is_some()
    {
        return Ok(json!(message));
    }
    let Some(number) = reference.known_field::<Value>("message_id").await? else {
        return Ok(Value::Null);
    };
    match any.function::<Value>("builtins:int", [number]).await {
        Ok(number) => Ok(new(&format!("{HERE}_Snowflake"), [number], json!({}))),
        Err(error) if is_a(any, &error, &["builtins:ValueError", "builtins:TypeError"]).await? => {
            Ok(Value::Null)
        }
        Err(error) => Err(error),
    }
}

/// A message on its way to the agent.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a fact about the message, and all of them can be true together"
)]
struct Turn<'a, 'b> {
    me: &'b Live<'a>,
    message: Live<'a>,
    channel: Live<'a>,
    /// The thread that the bot opened for this message.
    opened: Option<Live<'a>>,
    thread: Option<String>,
    parent: Option<String>,
    is_private: bool,
    text: String,
    /// The files of the messages that a person passed on.
    passed_on: Live<'a>,
    has_name: bool,
    keys: Set<String>,
    is_free: bool,
    is_beside_a_call: bool,
    /// Whether the bot does not see the messages between its answers.
    has_gaps: bool,
}

impl<'a, 'b> Turn<'a, 'b> {
    async fn of(me: &'b Live<'a>) -> Step<Self> {
        let message = me.given("message");
        let channel = message.part("channel").await?;
        let (mut thread, mut parent) = (None, None);
        if is_a_discord(&channel, "Thread").await? {
            thread = Some(str_of(&channel.field("id").await?));
            parent = me.call("_get_parent_channel_id", [&channel]).await?;
        }
        // When the bot opens a thread, `discord.py` can change the text of the message. So the bot reads it before.
        let written: String = message.field("content").await?;
        let mut text = strip(&written).to_owned();
        let passed_on = me.other("builtins:list").part_of("", ()).await?;
        if let Some(parts) = message.child("message_snapshots").await?
            && parts.is_true().await?
        {
            let mut texts = Vec::new();
            for index in 0..parts.length().await? {
                let Some(part) = parts.item(index).await? else {
                    continue;
                };
                let written: Option<String> = part.known_field("content").await?;
                texts.extend(
                    written
                        .filter(|text| !text.is_empty())
                        .map(|text| strip(&text).to_owned()),
                );
                if let Some(files) = part.child("attachments").await?
                    && files.is_true().await?
                {
                    passed_on.call::<()>("extend", [files]).await?;
                }
            }
            if !texts.is_empty() && text.is_empty() {
                text = texts.join("\n");
            }
        }
        let has_name: bool = me.call("_self_is_explicitly_mentioned", [&message]).await?;
        if has_name {
            if let Some(user) = me.child("_client.user").await?
                && user.is_true().await?
            {
                let own = str_of(&user.field("id").await?);
                for sign in [format!("<@{own}>"), format!("<@!{own}>")] {
                    let other = text.replace(&sign, "");
                    strip(&other).clone_into(&mut text);
                }
            }
            message.set("content", &text).await?;
        }
        Ok(Self {
            is_private: is_a_discord(&channel, "DMChannel").await?,
            keys: Set {
                items: Vec::new(),
                is_frozen: false,
            },
            me,
            message,
            channel,
            opened: None,
            thread,
            parent,
            text,
            passed_on,
            has_name,
            is_free: false,
            is_beside_a_call: false,
            has_gaps: false,
        })
    }

    /// Whether the bot may answer in this channel, and whether the message is for it.
    async fn is_for_the_bot(&mut self) -> Step<bool> {
        if self.is_private {
            return Ok(true);
        }
        let (me, message) = (self.me, &self.message);
        self.keys = me
            .call("_discord_channel_keys", (message, &self.parent))
            .await?;
        let keys = &self.keys.items;
        let has = |list: &Set<String>| {
            list.items
                .iter()
                .any(|entry| entry == "*" || keys.contains(entry))
        };
        let ignore = async |why: &str| {
            let name: String = me.field("name").await?;
            tracing::debug!(
                "[{name}] Ignoring message in {why} channel: {{{}}}",
                keys.join(", ")
            );
            Step::Ok(false)
        };
        let allowed: Set<String> = me.call("_get_allowed_channels", ()).await?;
        if !allowed.items.is_empty() && !has(&allowed) {
            return ignore("non-allowed").await;
        }
        if has(&me.call("_get_ignored_channels", ()).await?) {
            return ignore("ignored").await;
        }
        let free: Set<String> = me.call("_discord_free_response_channels", ()).await?;
        let needs_a_name: bool = me.call("_discord_require_mention", ()).await?;
        let beside_calls = me.part_of("_voice_text_channels.values", ()).await?;
        let beside_calls: Vec<Value> = me.function("builtins:list", [beside_calls]).await?;
        let own = str_of(&self.channel.field("id").await?);
        self.is_beside_a_call = beside_calls.iter().any(|channel| str_of(channel) == own);
        self.is_free = has(&free) || self.is_beside_a_call;
        let is_known: bool = me.call("_in_bot_thread", [message]).await?;
        self.has_gaps = needs_a_name && !self.is_free && !is_known;
        Ok(!self.has_gaps
            || self.has_name
            || me.call("_self_is_explicitly_mentioned", [message]).await?
            || me
                .call("_is_bot_tag_debounce_continuation", [message])
                .await?)
    }

    /// Opens a thread for a message in a text channel. `false` means that Discord refused it, and the person knows.
    async fn opens_a_thread(&mut self) -> Step<bool> {
        if self.thread.is_some() || self.is_private {
            return Ok(true);
        }
        let (me, message) = (self.me, &self.message);
        let without: Set<String> = me.call("_get_no_thread_channels", ()).await?;
        let stays = without
            .items
            .iter()
            .any(|entry| self.keys.items.contains(entry))
            || (self.is_free
                && !me
                    .call::<bool>("_discord_free_response_auto_thread", ())
                    .await?);
        let args = ("auto_thread", "DISCORD_AUTO_THREAD", "true");
        let is_on: bool = me
            .call_named("_extra_or_env_flag", args, json!({"truthy": true}))
            .await?;
        let is_an_answer = match message.child("type").await? {
            Some(kind) => {
                is_equal(
                    &kind,
                    message.other(&format!("{HERE}discord.MessageType.reply")),
                )
                .await?
            }
            None => false,
        };
        if !is_on || stays || self.is_beside_a_call || is_an_answer {
            return Ok(true);
        }
        if let Some(thread) = me.make("_auto_create_thread", [message]).await?
            && thread.is_true().await?
        {
            self.parent = Some(str_of(&self.channel.field("id").await?));
            let number = str_of(&thread.field("id").await?);
            // Discord sends the first message of the new thread once more, with the number of the thread. The bot must
            // know that number before it waits for something else.
            me.call::<Value>("_dedup.is_duplicate", [&number]).await?;
            me.call::<Value>("_threads.mark_async", [&number]).await?;
            self.thread = Some(number);
            self.opened = Some(thread);
            return Ok(true);
        }
        let tell = async {
            let text = say(me, "platform.discord.thread.auto_create_failed", json!({})).await?;
            let usual = say(
                me,
                "platform.discord.thread.auto_create_failed_generic",
                json!({}),
            )
            .await?;
            let text: Value = me.call("warning_text", (text, usual)).await?;
            self.channel.part_of("send", [text]).await
        };
        if let Err(error) = except(tell.await)? {
            let name: String = me.field("name").await?;
            tracing::warn!(
                "[{name}] Failed to notify user of auto-thread failure: {}",
                error.text()
            );
        }
        Ok(false)
    }

    /// The place of the talk and its person.
    async fn source(&self, may_by_role: Value) -> Step<Live<'a>> {
        let (me, message, channel) = (self.me, &self.message, &self.channel);
        let place = self.opened.as_ref().unwrap_or(channel);
        let is_thread = self.thread.is_some();
        let (kind, name): (_, Value) = if self.is_private {
            ("dm", message.field("author.name").await?)
        } else if is_thread {
            (
                "thread",
                me.call("_format_thread_chat_name", [place]).await?,
            )
        } else {
            let own = str_of(&channel.field("id").await?);
            let name: Value = channel
                .function("builtins:getattr", (channel, "name", own))
                .await?;
            let server: Option<Live<'_>> = channel.child("guild").await?;
            match server {
                Some(server) if server.is_true().await? => {
                    let server: Value = server.field("name").await?;
                    (
                        "group",
                        format!("{} / #{}", str_of(&server), str_of(&name)).into(),
                    )
                }
                _ => ("group", name),
            }
        };
        let topic: Value = me
            .call_named(
                "_get_effective_topic",
                [place],
                json!({"is_thread": is_thread}),
            )
            .await?;
        let server = match message.child("guild").await? {
            Some(server) if server.is_true().await? => Some(str_of(&server.field("id").await?)),
            _ => None,
        };
        let mut first_name = Value::Null;
        if let Some(thread) = &self.opened {
            first_name = thread
                .known_field("_hermes_auto_thread_initial_name")
                .await?
                .unwrap_or_default();
            if !is_true(&first_name) {
                let text = id(Some(&message.field("content").await?));
                first_name = me.call("_derive_auto_thread_name", [text]).await?;
            }
        }
        let author = message.part("author").await?;
        let named = json!({
            "chat_id": str_of(&place.field("id").await?),
            "chat_name": name,
            "chat_type": kind,
            "user_id": str_of(&author.field("id").await?),
            "user_name": author.child("display_name").await?,
            "thread_id": self.thread,
            "chat_topic": topic,
            "is_bot": self.is_from_a_program().await?,
            "guild_id": server,
            "parent_chat_id": self.parent,
            "message_id": str_of(&message.field("id").await?),
            "role_authorized": may_by_role,
            "auto_thread_created": self.opened.is_some(),
            "auto_thread_initial_name": first_name,
        });
        me.part_of_named("build_source", (), named).await
    }

    async fn is_from_a_program(&self) -> Step<bool> {
        self.me
            .function(&format!("{HERE}is_automated_message"), [&self.message])
            .await
    }

    /// The messages that the bot did not see.
    async fn before(&self, reference: Option<&Live<'_>>) -> Step<Option<String>> {
        let me = self.me;
        if self.is_private || !me.call::<bool>("_discord_history_backfill", ()).await? {
            return Ok(None);
        }
        if self.opened.is_some() || !(self.has_gaps || self.thread.is_some() || reference.is_some())
        {
            return Ok(None);
        }
        let target = match reference {
            Some(reference) => me.make("_reply_target", [reference]).await?,
            None => None,
        };
        let named = json!({"before": self.message, "reply_target": target});
        let text: Option<String> = me
            .call_named("_fetch_channel_context", [&self.channel], named)
            .await?;
        Ok(text.filter(|text| !text.is_empty()))
    }

    /// Gives the message to the agent. `false` means that it has nothing for the agent.
    async fn start(&self, may_by_role: Value, is_recovered: bool) -> Step<bool> {
        let (me, message, channel) = (self.me, &self.message, &self.channel);
        let reference = message.child("reference").await?;
        let answered = match &reference {
            Some(reference) if reference.is_true().await? => reference.child("resolved").await?,
            _ => None,
        };
        let read = me.other(&format!("{HERE}replied_files_for_turn"));
        let of_the_answered = read
            .part_of("", (me.given("self._client"), &answered))
            .await?;
        let missing = || crate::gateway::commands::step::wrong("replied_files");
        let (files, is_own) = (
            of_the_answered.item(0).await?.ok_or_else(missing)?,
            of_the_answered.item(1).await?,
        );
        let of_others = format!("{HERE}files_not_the_senders");
        let of_others = me
            .other(&of_others)
            .part_of("", (message, &answered, &self.passed_on, &files))
            .await?;
        let all = me
            .other("builtins:list")
            .part_of("", [message.part("attachments").await?])
            .await?;
        all.call::<()>("extend", [&self.passed_on]).await?;
        all.call::<()>("extend", [&files]).await?;
        let word = |word: &str| {
            json!(Object::name(&format!(
                "gateway.platforms.event:MessageType.{word}"
            )))
        };
        let (mut kind, mut is_text) = (word("TEXT"), false);
        if self.text.starts_with('/') {
            kind = word("COMMAND");
        } else if all.is_true().await?
            && let Some(first) = all.item(0).await?
        {
            kind = json!(me.part_of("_attachment_message_type", [first]).await?);
        } else {
            is_text = true;
        }
        let source = self.source(may_by_role).await?;
        let Tuple {
            items: (paths, types, in_the_text, documents),
        } = me
            .call::<Tuple<(Vec<Value>, Value, Value, Option<String>)>>(
                "_collect_attachment_media",
                (&all, of_others),
            )
            .await?;
        let has_documents = documents.as_ref().is_some_and(|text| !text.is_empty());
        let join = format!("{HERE}inline_document_text");
        let Tuple {
            items: (text, in_the_text),
        } = me
            .function::<Tuple<(Option<String>, Value)>>(&join, (&self.text, documents, in_the_text))
            .await?;
        let mut text = text.unwrap_or_default();
        let before = self.before(reference.as_ref()).await?;
        if strip(&text).is_empty() && before.is_none() {
            // A name of the bot without words asks for nothing.
            if self.has_name && paths.is_empty() && !has_documents {
                self.tell_that_it_asks_nothing().await?;
                return Ok(false);
            }
            "(The user sent a message with no text content)".clone_into(&mut text);
        }
        let parent = id(channel.known_field("parent_id").await?.as_ref());
        let of_the_channel = (
            str_of(&channel.field("id").await?),
            Some(parent).filter(|parent| !parent.is_empty()),
        );
        let skills: Value = me.call("_resolve_channel_skills", &of_the_channel).await?;
        let prompt: Value = me.call("_resolve_channel_prompt", &of_the_channel).await?;
        let (answers, answered_text) = answer_to(reference.as_ref(), answered.as_ref()).await?;
        let named = json!({
            "text": text,
            "message_type": kind,
            "source": source,
            "raw_message": message,
            "message_id": str_of(&message.field("id").await?),
            "media_urls": paths,
            "media_types": types,
            "media_text_inlined": in_the_text,
            "reply_to_message_id": answers,
            "reply_to_text": answered_text,
            "reply_to_is_own_message": is_own,
            "timestamp": message.child("created_at").await?,
            "auto_skill": skills,
            "channel_prompt": prompt,
            "channel_context": before,
        });
        let event = me
            .other(&format!("{HERE}MessageEvent"))
            .part_of_named("", (), named)
            .await?;
        // A message that the bot missed is already whole.
        self.hand_over(&event, is_text && !is_recovered).await?;
        Ok(true)
    }

    async fn tell_that_it_asks_nothing(&self) -> Step<()> {
        let name: String = self.me.field("name").await?;
        let person: Option<Value> = self.message.known_field("author.id").await?;
        let place: Option<Value> = self.channel.known_field("id").await?;
        let shown = |value: Option<Value>| {
            value.map_or_else(|| "unknown".to_owned(), |value| str_of(&value))
        };
        tracing::info!(
            "[{name}] Ignoring mention-only message from {} in {}",
            shown(person),
            shown(place)
        );
        Ok(())
    }

    /// Gives the event to the gateway. Discord cuts a long text into several messages, so a text can wait a moment for
    /// the rest.
    async fn hand_over(&self, event: &Live<'_>, can_wait: bool) -> Step<()> {
        let me = self.me;
        if self.is_from_a_program().await?
            && me
                .call("_is_bot_tag_debounce_continuation", [&self.message])
                .await?
        {
            event.set("_bot_tag_debounce", true).await?;
        }
        if let Some(thread) = &self.thread {
            me.call::<Value>("_threads.mark_async", [thread]).await?;
        }
        let time = me.given("self._text_batch_delay_seconds");
        let method = if can_wait && me.function("operator:gt", (time, 0)).await? {
            "_enqueue_text_event"
        } else {
            "handle_message"
        };
        me.call::<Value>(method, [event]).await.map(|_| ())
    }
}

/// The number and the text of the message that a message answers.
async fn answer_to(
    reference: Option<&Live<'_>>,
    answered: Option<&Live<'_>>,
) -> Step<(Option<String>, Option<Value>)> {
    let (mut number, mut text) = (None, None);
    if let Some(reference) = reference
        && reference.is_true().await?
    {
        number = Some(str_of(&reference.field("message_id").await?));
        if let Some(answered) = answered
            && answered.is_true().await?
        {
            let known = answered.known_field::<Value>("content").await?;
            text = known.filter(is_true);
        }
    }
    Ok((number, text))
}
