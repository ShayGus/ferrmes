//! The topics of a private chat in Telegram. Each topic is a conversation of its own, and the first place of the chat
//! is only a lobby. It is the Telegram part of `gateway/run_topics.py` of Hermes.
//!
//! The database knows which conversation a topic has. It must always know the same as the list of the chats, or the
//! next message puts the topic back to its old conversation.

use std::path::Path;

use serde::Serialize;
use serde_json::{Value, json};

use super::{
    adapters::{method, own_text, text},
    ask::{Done, except, is_a, must, things},
    settings::yes,
    steps::member,
};
use crate::gateway::{
    python::{first_letters, is_space, quoted, strip, words},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple, is_true},
    },
};

const LANE: &str = "_is_telegram_topic_lane";
const TITLE_LIMIT: usize = 120;
const NO_TITLE: &str = "gateway.topic.default_title";
const LOBBY_TIMES: &str = "_telegram_lobby_reminder_ts";
const HINT_TIMES: &str = "_telegram_capability_hint_ts";
const PICTURE: &str = "assets/telegram-botfather-threads-settings.jpg";

/// A function of the gateway. The closure gets the chat and the call.
macro_rules! topic {
    ($name:literal, |$topics:ident, $call:ident| $work:expr) => {
        function!(concat!("gateway.run_topics:", $name), &[], |$call| {
            let $topics = Topics {
                this: Live::argument(&$call, "self"),
                source: Live::argument(&$call, "source"),
            };
            $work.map(|done| json!(done))
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    topic!("_topic_restore_steps", |chat, call| chat
        .steps()
        .await
        .map(|items| Tuple { items })),
    topic!("_collapse_title", |chat, call| {
        let title: Value = call.get("title")?;
        chat.one_line(&title).await
    }),
    topic!(
        "GatewayTopicThreadsMixin._telegram_topic_profile_name",
        |chat, call| chat.profile().await
    ),
    topic!("GatewayTopicThreadsMixin._sync_session_db", |chat, call| {
        chat.store().await
    }),
    topic!("GatewayTopicThreadsMixin._is_telegram_dm", |chat, call| {
        chat.is_private().await
    }),
    topic!(
        "GatewayTopicThreadsMixin._telegram_topic_mode_enabled",
        |chat, call| chat.has_topics().await
    ),
    topic!(
        "GatewayTopicThreadsMixin._is_telegram_topic_root_lobby",
        |chat, call| chat.is_lobby().await
    ),
    topic!(
        "GatewayTopicThreadsMixin._is_telegram_topic_lane",
        |chat, call| chat.is_topic().await
    ),
    topic!(
        "GatewayTopicThreadsMixin._telegram_topic_cooldown_key",
        |chat, call| chat.key_of_times().await
    ),
    topic!(
        "GatewayTopicThreadsMixin._telegram_cooldown_elapsed",
        |chat, call| {
            let (times, seconds): (String, f64) = (call.get("attr")?, call.get("cooldown_s")?);
            chat.is_time(&times, seconds).await
        }
    ),
    topic!(
        "GatewayTopicThreadsMixin._should_send_telegram_lobby_reminder",
        |chat, call| chat
            .is_time_again(LOBBY_TIMES, "_TELEGRAM_LOBBY_REMINDER_COOLDOWN_S")
            .await
    ),
    topic!(
        "GatewayTopicThreadsMixin._should_send_telegram_capability_hint",
        |chat, call| chat
            .is_time_again(HINT_TIMES, "_TELEGRAM_CAPABILITY_HINT_COOLDOWN_S")
            .await
    ),
    topic!(
        "GatewayTopicThreadsMixin._telegram_topic_root_lobby_message",
        |chat, call| chat.say("root_lobby").await
    ),
    topic!(
        "GatewayTopicThreadsMixin._telegram_topic_root_new_message",
        |chat, call| chat.say("root_new").await
    ),
    topic!(
        "GatewayTopicThreadsMixin._telegram_topic_new_header",
        |chat, call| {
            async {
                let Truth(is_topic) = chat.this.call(LANE, [&chat.source]).await?;
                if is_topic {
                    chat.say("new_header").await
                } else {
                    Ok(Value::Null)
                }
            }
            .await
        }
    ),
    topic!(
        "GatewayTopicThreadsMixin._telegram_topic_help_text",
        |chat, call| chat.say("help").await
    ),
    topic!(
        "GatewayTopicThreadsMixin._record_telegram_topic_binding",
        |chat, call| {
            let expected: Value = call.get("expected_session_id")?;
            let Truth(does_move) = call.get("move_session")?;
            chat.bind(&chat.this.given("session_entry"), expected, does_move)
                .await
        }
    ),
    topic!(
        "GatewayTopicThreadsMixin._sync_telegram_topic_binding",
        |chat, call| {
            let reason: String = call.get("reason")?;
            chat.bind_again(&chat.this.given("session_entry"), &reason)
                .await
        }
    ),
    topic!(
        "GatewayTopicThreadsMixin._telegram_topic_key",
        |chat, call| chat.key().await
    ),
    topic!(
        "GatewayTopicThreadsMixin._telegram_topic_publication_token",
        |chat, call| chat.switches().await
    ),
    topic!(
        "GatewayTopicThreadsMixin._telegram_topic_publication_moved",
        |chat, call| {
            let before: Value = call.get("token")?;
            let was_open = is_true(&before["$tuple"][0]);
            chat.switches().await.map(|now| was_open || now != before)
        }
    ),
    topic!(
        "GatewayTopicThreadsMixin._follow_telegram_topic_switch",
        |chat, call| {
            let (reason, does_move): (Value, Truth) = (call.get("reason")?, call.get("move")?);
            chat.follow(&reason, does_move.0).await
        }
    ),
    topic!(
        "GatewayTopicThreadsMixin._rename_telegram_topic_after_switch",
        |chat, call| {
            let title: Value = call.get("title")?;
            chat.rename_after_switch(&title).await
        }
    ),
    topic!(
        "GatewayTopicThreadsMixin._bind_telegram_topic_if_route_holds",
        |chat, call| {
            let (reason, Truth(does_move)): (String, Truth) =
                (call.get("reason")?, call.get("move")?);
            let released = Live::optional(&call, "released");
            let entry = chat.this.given("session_entry");
            chat.bind_if_same(&entry, &reason, does_move, released.as_ref())
                .await
        }
    ),
    topic!(
        "GatewayTopicThreadsMixin._handoff_repoint_with_topic_binding",
        |chat, call| chat.hand_over().await
    ),
    topic!(
        "GatewayTopicThreadsMixin._handoff_source_session_id",
        |chat, call| {
            let profile: Option<String> = call.get("profile_name")?;
            chat.may_hand_over(profile.as_deref()).await
        }
    ),
    topic!(
        "GatewayTopicThreadsMixin._telegram_topic_switch_conflict",
        |chat, call| {
            let id: Value = call.get("target_session_id")?;
            chat.conflict(&id).await
        }
    ),
    topic!(
        "GatewayTopicThreadsMixin._recover_telegram_topic_thread_id",
        |chat, call| {
            async {
                if chat.does_move_lobby().await? && chat.is_lobby().await? {
                    return Ok(None);
                }
                chat.last_topic().await
            }
            .await
        }
    ),
    topic!(
        "GatewayTopicThreadsMixin._recover_telegram_lobby_thread_id",
        |chat, call| chat.last_topic().await
    ),
    topic!(
        "GatewayTopicThreadsMixin._telegram_dm_topic_auto_transfer_configured",
        |chat, call| chat.does_move_lobby().await
    ),
    topic!(
        "GatewayTopicThreadsMixin._telegram_topic_auto_transfer_enabled",
        |chat, call| async { Ok(chat.does_move_lobby().await? && chat.is_lobby().await?) }.await
    ),
    topic!(
        "GatewayTopicThreadsMixin._transfer_telegram_root_dm",
        |chat, call| chat.move_lobby().await
    ),
    topic!(
        "GatewayTopicThreadsMixin._get_telegram_topic_capabilities",
        |chat, call| chat.rights_of_bot().await
    ),
    topic!(
        "GatewayTopicThreadsMixin._send_telegram_topic_setup_image",
        |chat, call| chat.send_picture().await
    ),
    topic!(
        "GatewayTopicThreadsMixin._sanitize_telegram_topic_title",
        |chat, call| {
            let title: Value = call.get("title")?;
            chat.title(&title).await
        }
    ),
    topic!(
        "GatewayTopicThreadsMixin._telegram_topic_auto_rename_disabled",
        |chat, call| chat.keeps_titles().await
    ),
    topic!(
        "GatewayTopicThreadsMixin._rename_telegram_topic_for_session_title",
        |chat, call| {
            let (id, title): (Value, Value) = (call.get("session_id")?, call.get("title")?);
            chat.rename(&id, &title).await
        }
    ),
    topic!(
        "GatewayTopicThreadsMixin._disable_telegram_topic_mode_for_chat",
        |chat, call| chat.stop().await
    ),
    topic!(
        "GatewayTopicThreadsMixin._telegram_topic_root_status_message",
        |chat, call| chat.status().await
    ),
    topic!(
        "GatewayTopicThreadsMixin._restore_telegram_topic_session",
        |chat, call| {
            let source = Live::argument(&call, "event.source");
            let typed: String = call.get("raw_session_id")?;
            Topics { source, ..chat }.restore(strip(&typed)).await
        }
    ),
];

/// The gateway and the chat of a message.
pub(super) struct Topics<'a> {
    pub(super) this: Live<'a>,
    pub(super) source: Live<'a>,
}

impl<'a> Topics<'a> {
    /// A text in the language of the person.
    pub(super) async fn say(&self, key: &str) -> Done<Value> {
        self.say_with(key, json!({})).await
    }

    async fn say_with(&self, key: &str, named: Value) -> Done<Value> {
        let say = self.this.other("gateway.run_topics:t");
        let key = if key.starts_with("gateway.") {
            key.to_owned()
        } else {
            format!("gateway.topic.{key}")
        };
        say.call_named("", [key], named).await
    }

    async fn steps(&self) -> Done<[Value; 2]> {
        let (one, two) = (
            self.say("restore_step_1").await?,
            self.say("restore_step_2").await?,
        );
        Ok([one, two])
    }

    /// Calls a function of the gateway in another thread, because it reads the database.
    pub(super) async fn away(
        &self,
        method: &str,
        args: impl Serialize,
        named: Value,
    ) -> Done<Value> {
        let thread = self.this.other("asyncio:to_thread");
        let mut all = vec![json!(self.this.child(method).await?)];
        if let Value::Array(args) = json!(args) {
            all.extend(args);
        }
        thread.call_named("", all, named).await
    }

    /// Whether the chat is a topic, asked in another thread.
    async fn is_topic_away(&self) -> Done<bool> {
        let is_topic = self.away(LANE, [&self.source], json!({})).await?;
        Ok(is_true(&is_topic))
    }

    /// `str(source.name or "")`.
    async fn own(&self, name: &str) -> Done<String> {
        own_text(&self.source, name).await
    }

    /// `str(source.name)`, so a missing value is the word `None`.
    async fn as_text(&self, name: &str) -> Done<String> {
        let value: Value = self.source.field(name).await?;
        text(&self.source, &value).await
    }

    /// The profile of the bot that got the message, and never the profile of the program. Two bots can have a chat
    /// with the same number in one database.
    async fn profile(&self) -> Done<String> {
        let name: Option<Value> = self.source.known_field("profile").await?;
        let name = match name.filter(is_true) {
            Some(name) => text(&self.source, &name).await?,
            None => String::new(),
        };
        let name = strip(&name);
        Ok(if name.is_empty() { "default" } else { name }.to_owned())
    }

    async fn store(&self) -> Done<Option<Live<'a>>> {
        self.this.child("persistence").await
    }

    /// The part of the database with the topics, for work in the event loop.
    async fn routing(&self) -> Done<Option<Live<'a>>> {
        match self.store().await? {
            Some(store) => store.part("aio.routing").await.map(Some),
            None => Ok(None),
        }
    }

    async fn is_private(&self) -> Done<bool> {
        Ok(member(&self.source, "platform").await? == "telegram"
            && self.source.field::<Value>("chat_type").await? == "dm")
    }

    async fn has_topics(&self) -> Done<bool> {
        let store = if self.is_private().await? {
            self.store().await?
        } else {
            None
        };
        let Some(store) = store else {
            return Ok(false);
        };
        let named = json!({
            "chat_id": self.as_text("chat_id").await?, "user_id": self.as_text("user_id").await?,
            "profile_name": self.profile().await?,
        });
        let read = store.call_named::<Value>("routing.is_topic_mode_enabled", (), named);
        Ok(match except(read.await)? {
            // Only a real yes turns the topics on.
            Ok(is_on) => is_on == true,
            Err(error) => {
                let error = error.text();
                tracing::debug!("Failed to read Telegram topic mode state: {error}");
                false
            }
        })
    }

    async fn has_topics_by_name(&self) -> Done<bool> {
        let Truth(has_topics) = self
            .this
            .call("_telegram_topic_mode_enabled", [&self.source])
            .await?;
        Ok(has_topics)
    }

    /// Whether the number is the first place of the chat. Telegram has more than one number for it.
    async fn is_general(&self, topic: &str) -> Done<bool> {
        let general = "_TELEGRAM_GENERAL_TOPIC_IDS.__contains__";
        self.this.call(general, [topic]).await
    }

    async fn is_lobby(&self) -> Done<bool> {
        Ok(self.is_private().await?
            && self.has_topics_by_name().await?
            && self.is_general(&self.own("thread_id").await?).await?)
    }

    /// A conversation that its chat left has no topic, so its turns change neither the topic nor its title.
    async fn is_topic(&self) -> Done<bool> {
        let left = "gateway.session_detached:detached_route_of";
        let left = self.this.made_by(left, [&self.source]).await?;
        if left.is_some() || !self.is_private().await? || !self.has_topics_by_name().await? {
            return Ok(false);
        }
        let topic = self.own("thread_id").await?;
        Ok(!topic.is_empty() && !self.is_general(&topic).await?)
    }

    async fn key_of_times(&self) -> Done<Option<String>> {
        let chat = self.own("chat_id").await?;
        let profile = self.profile().await?;
        Ok((!chat.is_empty()).then(|| format!("{profile}:{chat}")))
    }

    async fn is_time_again(&self, times: &str, seconds: &str) -> Done<bool> {
        let seconds: f64 = self.this.field(seconds).await?;
        self.is_time(times, seconds).await
    }

    /// Whether enough time went by since the last note in this chat. Then this is the new last time.
    async fn is_time(&self, times: &str, seconds: f64) -> Done<bool> {
        if self.this.known_field::<Value>(times).await?.is_none() {
            self.this.set(times, json!({})).await?;
        }
        let Some(key) = self.key_of_times().await? else {
            return Ok(true);
        };
        let times = self.this.part(times).await?;
        let now: f64 = self
            .this
            .function("gateway.run_topics:time.monotonic", ())
            .await?;
        let last: f64 = times.call("get", (&key, 0.0)).await?;
        if now - last < seconds {
            return Ok(false);
        }
        times.call::<Value>("__setitem__", (key, now)).await?;
        Ok(true)
    }

    /// Writes into the database which conversation the topic has.
    async fn bind(&self, entry: &Live<'_>, expected: Value, does_move: bool) -> Done<()> {
        let Some(store) = self.store().await? else {
            return Ok(());
        };
        let (chat, topic) = (self.own("chat_id").await?, self.own("thread_id").await?);
        if chat.is_empty() || topic.is_empty() {
            return Ok(());
        }
        let named = json!({
            "chat_id": chat, "thread_id": topic, "user_id": self.own("user_id").await?,
            "session_key": entry.field::<Value>("session_key").await?,
            "session_id": entry.field::<Value>("session_id").await?,
            "profile_name": self.profile().await?, "expected_session_id": expected, "move_session": does_move,
        });
        store
            .call_named::<Value>("routing.bind_topic", (), named)
            .await
            .map(drop)
    }

    /// The same after Hermes made the conversation shorter in the middle of a turn. Without it the next message brings
    /// the long conversation back.
    async fn bind_again(&self, entry: &Live<'_>, reason: &str) -> Done<()> {
        let Truth(is_topic) = self.this.call(LANE, [&self.source]).await?;
        if !is_topic {
            return Ok(());
        }
        if let Err(error) = except(self.bind_if_same(entry, reason, false, None).await)? {
            warn_about_binding(reason, &error);
        }
        Ok(())
    }

    async fn key(&self) -> Done<Tuple<[String; 2]>> {
        let items = [
            self.as_text("chat_id").await?,
            self.as_text("thread_id").await?,
        ];
        Ok(Tuple { items })
    }

    /// How many switches of the topic are at work now, and how many there were.
    async fn switches(&self) -> Done<Value> {
        let none = json!(Tuple { items: (0, 0) });
        let all = self
            .this
            .part_of("__dict__.get", ("_topic_publications", json!({})));
        let counts = all.await?.part_of("get", (self.key().await?, none)).await?;
        self.this.function("builtins:tuple", [counts]).await
    }

    /// After a switch of the chat, the database must name the new conversation too. `false` means that a newer switch
    /// came first.
    async fn follow(&self, reason: &Value, does_move: bool) -> Done<bool> {
        if !self.is_topic_away().await? {
            return Ok(true);
        }
        let entry = self.this.given("session_entry");
        let released = must(self.this.made_by("builtins:list", ()).await?)?;
        let named = json!({"reason": reason, "move": does_move, "released": released});
        let bind = "_bind_telegram_topic_if_route_holds";
        let holds = match self.away(bind, (&self.source, &entry), named).await {
            Err(error) if is_a(&self.this, &error, &["builtins:ValueError"]).await? => {
                let named =
                    json!({"expected_session_id": entry.field::<Value>("session_id").await?});
                let before = [Object::argument("departed")];
                self.away("session_store.restore_route", before, named)
                    .await?;
                let problem = self.say("already_linked").await?;
                let problem = text(&self.this, &problem).await?;
                return Err(HermesError::new(
                    "gateway.run_topics:TopicLinkedElsewhere",
                    problem,
                ));
            }
            holds => holds?,
        };
        let keys: Vec<Value> = released.field("").await?;
        for key in keys {
            // The next message of the topic that lost the conversation starts a new one, without the old choices.
            let named = json!({"reason": "handoff_moved"});
            self.this
                .call_named::<Value>("_clear_conversation_scope", [&key], named)
                .await?;
            self.this
                .call::<Value>("_evict_cached_agent", [&key])
                .await?;
        }
        Ok(is_true(&holds))
    }

    /// Gives the topic the title of its new conversation. The titles come in the order of the switches.
    async fn rename_after_switch(&self, title: &Value) -> Done<()> {
        if !is_true(title) || !self.is_topic_away().await? {
            return Ok(());
        }
        let entry = self.this.given("session_entry");
        let locks = self
            .this
            .part_of("__dict__.setdefault", ("_topic_switch_locks", json!({})));
        let wait = self.this.other("gateway.session_authority:keyed_turn");
        let work = async {
            let key = [entry.field::<Value>("session_key").await?];
            let now = self
                .away("session_store.peek_session_id", key, json!({}))
                .await?;
            let id: Value = entry.field("session_id").await?;
            if now == id {
                let rename = "_rename_telegram_topic_for_session_title";
                self.this
                    .call::<Value>(rename, (&self.source, id, title))
                    .await?;
            }
            Ok(())
        };
        wait.within("", (locks.await?, self.key().await?), work)
            .await
    }

    /// Writes the conversation of the topic only while the chat still has it. Two commands can run at the same time,
    /// and the older one must not win. One lock is around the check and the write.
    async fn bind_if_same(
        &self,
        entry: &Live<'_>,
        reason: &str,
        does_move: bool,
        released: Option<&Live<'_>>,
    ) -> Done<bool> {
        let work = async {
            let key: Value = entry.field("session_key").await?;
            let id: Value = entry.field("session_id").await?;
            let now: Value = self
                .this
                .call("session_store.peek_session_id", [&key])
                .await?;
            if now != id {
                let (key, id) = (text(entry, &key).await?, text(entry, &id).await?);
                tracing::info!(
                    "Topic binding for {key} not moved to {id} ({reason}): the route switched again since"
                );
                return Ok(false);
            }
            let Truth(is_topic) = self.this.call(LANE, [&self.source]).await?;
            if !is_topic {
                return Ok(true);
            }
            let left = match self.store().await? {
                Some(store) if does_move => {
                    let find = "routing.get_topic_binding_for_session";
                    store
                        .make_named(find, (), json!({"session_id": id}))
                        .await?
                }
                _ => None,
            };
            match except(self.bind(entry, Value::Null, does_move).await)? {
                Ok(()) => {}
                Err(error) if is_a(&self.this, &error, &["builtins:ValueError"]).await? => {
                    return Err(error);
                }
                Err(error) => {
                    warn_about_binding(reason, &error);
                    return Ok(true);
                }
            }
            let left: Option<Value> = match &left {
                Some(left) => left.known_field("session_key").await?,
                None => None,
            };
            if let Some(left) = left.filter(|left| is_true(left) && *left != key) {
                let release = "session_store.release_route";
                let Truth(is_free) = self.this.call(release, (&left, id)).await?;
                if let Some(released) = released.filter(|_| is_free) {
                    released.call::<Value>("append", [left]).await?;
                }
            }
            Ok(true)
        };
        let lock = self
            .this
            .other("gateway.run_topics:_TOPIC_SWITCH_BIND_LOCK");
        lock.hold("", work).await
    }

    /// Gives a conversation of the command line to a chat. The person can switch the topic at the same time, and then
    /// the conversation stays where it was.
    async fn hand_over(&self) -> Done<()> {
        let target = self.this.given("dest.source");
        let load = "async_session_store.get_or_create_session";
        let before = self.this.make(load, [&target]).await?;
        let work = async {
            let args = ["dest", "session_key", "cli_session_id"].map(Object::argument);
            let entry = self.this.make("_handoff_repoint", args).await?;
            let named = json!({"reason": "handoff", "departed": before, "move": true});
            let follow = "_follow_telegram_topic_switch";
            self.this
                .call_named::<Truth>(follow, (&target, entry), named)
                .await
        };
        let scope = "_telegram_topic_publication";
        let Truth(holds) = self.this.within(scope, [&target], work).await?;
        if holds {
            return Ok(());
        }
        let problem = "the destination topic switched to another session during the handoff";
        Err(HermesError::new("builtins:RuntimeError", problem))
    }

    /// Whether the topic of another profile has the conversation already.
    async fn may_hand_over(&self, profile: Option<&str>) -> Done<Value> {
        let row = self.this.given("row");
        let id: Value = row.call("__getitem__", ["id"]).await?;
        let app: Value = row.call("get", ["handoff_platform"]).await?;
        let app = if is_true(&app) {
            text(&row, &app).await?
        } else {
            String::new()
        };
        let Some(routing) = self.routing().await? else {
            return Ok(id);
        };
        if strip(&app).to_lowercase() != "telegram" {
            return Ok(id);
        }
        let head = "gateway.session_route_recovery:conversation_head";
        let head = must(self.this.made_by(head, (&self.this, &id)).await?)?;
        let head = json!({"session_id": head.value::<Value>(2).await?});
        let find = "get_topic_binding_for_session";
        if let Some(bound) = routing.make_named(find, (), head).await? {
            let owner: Value = bound.field("profile_name").await?;
            let owner = if is_true(&owner) {
                text(&bound, &owner).await?
            } else {
                String::new()
            };
            let owner = Some(owner).filter(|owner| !owner.is_empty());
            let profile = profile.filter(|profile| !profile.is_empty());
            if owner.as_deref().unwrap_or("default") != profile.unwrap_or("default") {
                let problem = self.say("already_linked").await?;
                let problem = text(&self.this, &problem).await?;
                return Err(HermesError::new("builtins:RuntimeError", problem));
            }
        }
        Ok(id)
    }

    /// The text for the person when another topic has the conversation already.
    async fn conflict(&self, id: &Value) -> Done<Value> {
        let Some(routing) = self.routing().await? else {
            return Ok(Value::Null);
        };
        if !self.is_topic_away().await? {
            return Ok(Value::Null);
        }
        let find = "get_topic_binding_for_session";
        let bound = routing
            .make_named(find, (), json!({"session_id": id}))
            .await?;
        let Some(bound) = bound else {
            return Ok(Value::Null);
        };
        let here = [
            self.profile().await?,
            self.as_text("chat_id").await?,
            self.as_text("thread_id").await?,
        ];
        for (name, here) in ["profile_name", "chat_id", "thread_id"]
            .into_iter()
            .zip(here)
        {
            let there: Value = bound.field(name).await?;
            if text(&bound, &there).await? != here {
                return self.say("already_linked").await;
            }
        }
        Ok(Value::Null)
    }

    /// The last topic of the person, for a message in the lobby. A topic that Hermes does not know stays as it is,
    /// because it can be a new one.
    async fn last_topic(&self) -> Done<Option<String>> {
        let (chat, person) = (self.own("chat_id").await?, self.own("user_id").await?);
        if !self.is_private().await?
            || chat.is_empty()
            || person.is_empty()
            || !self.has_topics_by_name().await?
        {
            return Ok(None);
        }
        let here = self.own("thread_id").await?;
        if !here.is_empty() && !self.is_general(&here).await? {
            return Ok(None);
        }
        let Some(store) = self.store().await? else {
            return Ok(None);
        };
        let named = json!({"chat_id": chat, "profile_name": self.profile().await?});
        let list = "routing.list_topic_bindings_for_chat";
        let list = match except(store.make_named(list, (), named).await)? {
            Ok(list) => list,
            Err(error) => {
                let error = error.text();
                tracing::debug!("topic-recover: read failed: {error}");
                return Ok(None);
            }
        };
        let Some(list) = list else {
            return Ok(None);
        };
        // The newest comes first.
        for topic in things(&self.this, json!(list)).await? {
            let own = async |name| own_text(&topic, name).await;
            if own("user_id").await? == person {
                let topic = own("thread_id").await?;
                return Ok(Some(topic).filter(|topic| !topic.is_empty() && *topic != here));
            }
        }
        Ok(None)
    }

    /// The bot that answers the chat.
    pub(super) async fn bot(&self) -> Done<Option<Live<'a>>> {
        self.this
            .make("_delivery_adapter_for", [&self.source])
            .await
    }

    /// A setting of the bot that got the message. Each bot has its own.
    async fn has_setting(&self, key: &str) -> Done<bool> {
        let Some(bot) = self.bot().await? else {
            return Ok(false);
        };
        let Some(extra) = bot.child("config.extra").await? else {
            return Ok(false);
        };
        let value: Value = extra.call("get", [key]).await?;
        Ok(yes(Some(&value), false))
    }

    /// Whether a message in the lobby gets a new topic. The normal answer is no.
    async fn does_move_lobby(&self) -> Done<bool> {
        self.has_setting("dm_topic_auto_transfer").await
    }

    pub(super) async fn keeps_titles(&self) -> Done<bool> {
        self.has_setting("disable_topic_auto_rename").await
    }

    /// Makes a topic for a message in the lobby. If that fails, the message goes to the last topic of the person.
    async fn move_lobby(&self) -> Done<Value> {
        let chat = self.own("chat_id").await?;
        let is_lobby = "_is_telegram_topic_root_lobby";
        if chat.is_empty()
            || !self.does_move_lobby().await?
            || !is_true(&self.away(is_lobby, [&self.source], json!({})).await?)
        {
            return Ok(Value::Null);
        }
        let answer = |topic: String, is_new: bool| {
            json!(Tuple {
                items: (topic, is_new)
            })
        };
        let mut new = Value::Null;
        if let Some(make) = method(self.bot().await?.as_ref(), "_create_dm_topic").await? {
            let work = async {
                let number: Value = self.source.field("chat_id").await?;
                let number: Value = self.this.function("builtins:int", [number]).await?;
                make.call("", (number, self.say(NO_TITLE).await?)).await
            };
            match except(work.await)? {
                Ok(topic) => new = topic,
                Err(error) => {
                    let error = error.text();
                    tracing::debug!(
                        "Failed to auto-transfer Telegram root DM into a new topic: {error}"
                    );
                }
            }
        }
        if is_true(&new) {
            let new = text(&self.this, &new).await?;
            let person = self.as_text("user_id").await?;
            tracing::info!(
                "telegram topic auto-transfer: chat={chat} user={person} root -> new topic {new}"
            );
            return Ok(answer(new, true));
        }
        let last = "_recover_telegram_lobby_thread_id";
        let last = self.away(last, [&self.source], json!({})).await?;
        Ok(match last {
            Value::String(topic) if !topic.is_empty() => answer(topic, false),
            _ => Value::Null,
        })
    }

    /// Whether Telegram lets the bot have topics.
    async fn rights_of_bot(&self) -> Done<Value> {
        let unknown = json!({"checked": false});
        let bot = match self.bot().await? {
            Some(bot) => bot.child("_bot").await?,
            None => None,
        };
        let Some(ask) = (match bot {
            Some(bot) => bot.child("get_me").await?,
            None => None,
        }) else {
            return Ok(unknown);
        };
        let me = match except(ask.make("", ()).await)? {
            Ok(Some(me)) => me,
            Ok(None) => return Ok(unknown),
            Err(error) => {
                let error = error.text();
                tracing::debug!("Failed to fetch Telegram getMe topic capabilities: {error}");
                return Ok(unknown);
            }
        };
        let mut rights = json!({"checked": true});
        for name in ["has_topics_enabled", "allows_users_to_create_topics"] {
            rights[name] = right(&me, name).await?;
        }
        Ok(rights)
    }

    /// A picture of the setting that the person must change.
    async fn send_picture(&self) -> Done<()> {
        let Some(bot) = self.bot().await? else {
            return Ok(());
        };
        let file: String = self
            .this
            .other("gateway.run_topics:__file__")
            .field("")
            .await?;
        let picture = Path::new(&file).with_file_name(PICTURE);
        let chat: Value = self.source.field("chat_id").await?;
        if !is_true(&chat) || bot.child("send_image_file").await?.is_none() || !picture.exists() {
            return Ok(());
        }
        let topic = self.own("thread_id").await?;
        let place = (!topic.is_empty()).then(|| json!({"thread_id": topic}));
        let named = json!({
            "chat_id": chat, "image_path": picture.to_string_lossy(),
            "caption": self.say("setup_image_caption").await?, "metadata": place,
        });
        let send = bot.make_named("send_image_file", (), named).await;
        if let Err(error) = except(send)? {
            let error = error.text();
            tracing::debug!("Failed to send Telegram topic setup image: {error}");
        }
        Ok(())
    }

    /// A title in one line, or the normal title.
    pub(super) async fn one_line(&self, title: &Value) -> Done<String> {
        let title = if is_true(title) {
            text(&self.this, title).await?
        } else {
            String::new()
        };
        let title = words(&title).collect::<Vec<_>>().join(" ");
        if !title.is_empty() {
            return Ok(title);
        }
        let title = self.say(NO_TITLE).await?;
        text(&self.this, &title).await
    }

    /// The same for Telegram. A title there has at most 128 letters.
    async fn title(&self, title: &Value) -> Done<String> {
        let title = self.one_line(title).await?;
        if title.chars().count() <= TITLE_LIMIT {
            return Ok(title);
        }
        let start = first_letters(&title, TITLE_LIMIT - 3).trim_end_matches(is_space);
        Ok(format!("{start}..."))
    }

    /// Gives the topic a title of Hermes. The person can turn it off, and a topic with a fixed name keeps it.
    async fn rename(&self, id: &Value, title: &Value) -> Done<()> {
        let is_topic = self.is_topic_away().await?;
        let (chat, topic) = (self.own("chat_id").await?, self.own("thread_id").await?);
        if !is_topic || chat.is_empty() || topic.is_empty() || self.keeps_titles().await? {
            return Ok(());
        }
        let bot = self.bot().await?;
        if let Some(bot) = &bot
            && has_fixed_name(bot, &chat, &topic).await?
        {
            return Ok(());
        }
        if let Some(routing) = self.routing().await? {
            let named = json!({
                "chat_id": chat, "thread_id": topic, "profile_name": self.profile().await?,
            });
            let read = async {
                Ok(
                    match routing.make_named("get_topic_binding", (), named).await? {
                        Some(bound) => {
                            let now: Value = bound.field("session_id").await?;
                            let now = if is_true(&now) {
                                text(&bound, &now).await?
                            } else {
                                String::new()
                            };
                            now == text(&bound, id).await?
                        }
                        None => true,
                    },
                )
            };
            match except(read.await)? {
                Ok(true) => {}
                Ok(false) => return Ok(()),
                Err(error) => {
                    let error = error.text();
                    tracing::debug!(
                        "Failed to verify Telegram topic binding before rename: {error}"
                    );
                    return Ok(());
                }
            }
        }
        let Some(bot) = bot else {
            return Ok(());
        };
        let title = self.title(title).await?;
        if let Err(error) = except(self.write_title(&bot, [&chat, &topic, &title]).await)? {
            let error = error.text();
            tracing::debug!("Failed to rename Telegram topic for auto-generated title: {error}");
        }
        Ok(())
    }

    async fn write_title(&self, bot: &Live<'_>, [chat, topic, title]: [&str; 3]) -> Done<()> {
        if let Some(rename) = bot.child("rename_dm_topic").await? {
            let named = json!({"chat_id": chat, "thread_id": topic, "name": title});
            return rename.make_named("", (), named).await.map(drop);
        }
        let Some(api) = bot.child("_bot").await? else {
            return Ok(());
        };
        let mut edit = api.child("edit_forum_topic").await?;
        if edit.is_none() {
            edit = api.child("editForumTopic").await?;
        }
        let Some(edit) = edit else {
            return Ok(());
        };
        let work = async {
            let chat: Value = self.this.function("builtins:int", [chat]).await?;
            let topic: Value = self.this.function("builtins:int", [topic]).await?;
            let named = json!({"chat_id": chat, "message_thread_id": topic, "name": title});
            edit.make_named("", (), named).await
        };
        match work.await {
            Err(error)
                if is_a(
                    &self.this,
                    &error,
                    &["builtins:TypeError", "builtins:ValueError"],
                )
                .await? =>
            {
                let named = json!({
                    "chat_id": self.source.child("chat_id").await?,
                    "message_thread_id": self.source.child("thread_id").await?, "name": title,
                });
                edit.make_named("", (), named).await.map(drop)
            }
            done => done.map(drop),
        }
    }

    /// Turns the topics of the chat off.
    async fn stop(&self) -> Done<Value> {
        let Some(routing) = self.routing().await? else {
            let prefix = self
                .say("gateway.shared.session_db_unavailable_prefix")
                .await?;
            let write = self
                .this
                .other("storage_user_copy:format_session_db_unavailable");
            return write.call_named("", (), json!({"prefix": prefix})).await;
        };
        let chat = self.own("chat_id").await?;
        if chat.is_empty() {
            return self.say("no_chat_id").await;
        }
        let profile = self.profile().await?;
        let person = self.own("user_id").await?;
        let named = json!({"chat_id": chat, "user_id": person, "profile_name": profile});
        let is_on = routing.call_named::<Value>("is_topic_mode_enabled", (), named);
        if !except(is_on.await)?.is_ok_and(|is_on| is_true(&is_on)) {
            return self.say("mode_not_enabled").await;
        }
        let named = json!({"chat_id": chat, "profile_name": profile});
        let stop = routing.call_named::<Value>("disable_topic_mode", (), named);
        if let Err(error) = except(stop.await)? {
            let problem = error.text();
            tracing::error!("Failed to disable Telegram topic mode: {problem}");
            return self
                .say_with("disable_failed", json!({"error": error}))
                .await;
        }
        // The next start of the topics must not wait for the time of the last note.
        if let Some(key) = self.key_of_times().await? {
            for times in [LOBBY_TIMES, HINT_TIMES] {
                if let Some(times) = self.this.child(times).await?
                    && times.is_one_of(&["builtins:dict"]).await?
                {
                    times.call::<Value>("pop", (&key, Value::Null)).await?;
                }
            }
        }
        self.say("mode_disabled").await
    }

    /// The conversations of the person without a topic, and how to bring one back.
    async fn status(&self) -> Done<String> {
        let mut lines = vec![
            self.say("status_enabled").await?,
            "".into(),
            self.say("status_how_to").await?,
            "".into(),
        ];
        let list = match except(self.free_conversations().await)? {
            Ok(list) => list,
            Err(error) => {
                let error = error.text();
                tracing::debug!("Failed to list unlinked Telegram sessions: {error}");
                Vec::new()
            }
        };
        if let Some(first) = list.first() {
            lines.push(self.say("previous_unlinked").await?);
            for row in &list {
                lines.push(self.row(row).await?.into());
            }
            lines.extend(["".into(), self.say("restore_one").await?]);
            lines.extend(self.steps().await?);
            let id: Value = first.field("session.session_id").await?;
            let example = self.say_with("restore_example", json!({"session_id": id}));
            lines.push(example.await?);
        } else {
            lines.extend([self.say("no_unlinked").await?, "".into()]);
            lines.push(self.say("restore_later").await?);
            lines.extend(self.steps().await?);
        }
        let lines: Vec<_> = lines
            .iter()
            .map(|line| line.as_str().unwrap_or_default())
            .collect();
        Ok(lines.join("\n"))
    }

    /// Only the database of the profile of the topic knows them.
    async fn free_conversations(&self) -> Done<Vec<Live<'a>>> {
        let profile = self.profile().await?;
        let store = self.store().await?;
        let is_right = match &store {
            Some(store) => store.field::<Value>("scope.name").await? == profile.as_str(),
            None => false,
        };
        let Some(store) = store.filter(|_| is_right) else {
            let problem = format!("no storage handle for profile {}", quoted(&profile));
            return Err(HermesError::new(
                "persistence.core.errors:StoreUnavailable",
                problem,
            ));
        };
        let named = json!({"user_id": self.as_text("user_id").await?, "limit": 10});
        let list = "aio.sessions.list_unlinked_telegram_sessions";
        let list = store.make_named(list, (), named).await?;
        things(&self.this, json!(list)).await
    }

    async fn row(&self, row: &Live<'_>) -> Done<String> {
        let own = async |name| own_text(row, name).await;
        let mut title = own("session.title").await?;
        if title.is_empty() {
            let none = self.say("untitled_session").await?;
            title = text(row, &none).await?;
        }
        let (id, start) = (own("session.session_id").await?, own("preview").await?);
        let start = strip(&start);
        let start = if start.is_empty() {
            String::new()
        } else {
            format!(" — {start}")
        };
        Ok(format!("- {title} — `{id}`{start}"))
    }

    /// Brings an old conversation of the same person into this topic.
    async fn restore(&self, typed: &str) -> Done<String> {
        let store = self.this.part("persistence.aio").await?;
        let sessions = store.part("sessions").await?;
        let id: Value = sessions.call("resolve_id", [typed]).await?;
        let session = if is_true(&id) {
            sessions.make("get", [&id]).await?
        } else {
            None
        };
        let answer = async |key, named| {
            let answer = self.say_with(key, named).await?;
            text(&self.this, &answer).await
        };
        let Some(session) = session else {
            return answer("session_not_found", json!({"session_id": typed})).await;
        };
        let own = async |name| own_text(&session, name).await;
        if own("source").await? != "telegram" {
            return answer("not_telegram_session", json!({})).await;
        }
        let person = self.as_text("user_id").await?;
        if own("user_id").await? != person {
            return answer("not_your_session", json!({})).await;
        }
        let routing = store.part("routing").await?;
        let named = json!({"session_id": id});
        let Truth(is_linked) = routing
            .call_named("is_session_linked_to_topic", (), named)
            .await?;
        let mut place = json!({
            "chat_id": self.as_text("chat_id").await?, "thread_id": self.as_text("thread_id").await?,
            "profile_name": self.profile().await?,
        });
        let bound = routing
            .make_named("get_topic_binding", (), place.clone())
            .await?;
        let is_here = match &bound {
            Some(bound) => bound.field::<Value>("session_id").await? == id,
            None => false,
        };
        if is_linked && !is_here {
            return answer("already_linked", json!({})).await;
        }
        place["user_id"] = person.into();
        place["session_key"] = self
            .this
            .call("_session_key_for_source", [&self.source])
            .await?;
        place["session_id"] = id.clone();
        place["managed_mode"] = "restored".into();
        match routing.make_named("bind_topic", (), place).await {
            Err(error)
                if is_a(
                    &self.this,
                    &error,
                    &["gateway.run_topics:TopicAlreadyLinked"],
                )
                .await? =>
            {
                return answer("already_linked", json!({})).await;
            }
            done => done.map(drop)?,
        }
        let title: Value = sessions.call("get_title", [&id]).await?;
        let title = if is_true(&title) { title } else { id.clone() };
        let rename = "_rename_telegram_topic_for_session_title";
        self.this
            .call::<Value>(rename, (&self.source, &id, &title))
            .await?;
        let last = except(self.last_answer(&store, &id).await)?.unwrap_or_default();
        let mut words = answer("restored", json!({"title": title})).await?;
        if let Some(last) = last {
            words.push_str(&answer("restored_last_message", json!({"text": last})).await?);
        }
        Ok(words)
    }

    /// The last words of the agent in a conversation.
    async fn last_answer(&self, store: &Live<'_>, id: &Value) -> Done<Option<String>> {
        let rows = store.make("messages.read_transcript", [id]).await?;
        for row in things(&self.this, json!(rows)).await?.iter().rev() {
            let message = row.part_of("as_wire_row", ()).await?;
            if message.call::<Value>("get", ["role"]).await? != "assistant" {
                continue;
            }
            let shown = "gateway.run_topics:project_compaction_message_for_display";
            if let Some(shown) = self.this.made_by(shown, [message]).await? {
                let words: Value = shown.call("get", ["content"]).await?;
                if is_true(&words) {
                    return text(&shown, &words).await.map(Some);
                }
            }
        }
        Ok(None)
    }
}

fn warn_about_binding(reason: &str, error: &HermesError) {
    let error = error.text();
    tracing::warn!("telegram topic binding refresh failed ({reason}): {error}");
}

/// What Telegram says about a right of the bot. The library knows new fields only by their name in the answer.
async fn right(me: &Live<'_>, name: &str) -> Done<Value> {
    if let Some(right) = me.known_field(name).await? {
        return Ok(right);
    }
    for content in [me.child("api_kwargs").await?, Some(me.clone())]
        .into_iter()
        .flatten()
    {
        if content.is_one_of(&["builtins:dict"]).await? {
            let Truth(is_there) = content.call("__contains__", [name]).await?;
            if is_there {
                return content.call("get", [name]).await;
            }
        }
    }
    Ok(Value::Null)
}

/// Whether the owner gave the topic a name in the settings. Only the class of the bot counts, because an object of a
/// test has every method.
async fn has_fixed_name(bot: &Live<'_>, chat: &str, topic: &str) -> Done<bool> {
    let class = bot.made_by("builtins:type", [bot]).await?;
    let Some(find) = method(class.as_ref(), "_get_dm_topic_info").await? else {
        return Ok(false);
    };
    let found = find.make("", (bot, chat, topic)).await;
    match except(found)? {
        Ok(Some(found)) => found.is_one_of(&["builtins:dict"]).await,
        _ => Ok(false),
    }
}
