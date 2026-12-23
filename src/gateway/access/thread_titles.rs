//! The titles of the threads that Hermes opens in Discord, and the way from the helper that finds a title to the chat
//! app. It is the other part of `gateway/run_topics.py` of Hermes.
//!
//! A relay is another program with the bot. It opens the thread after the answer, so the gateway does not know the
//! thread at the start of the turn.

use serde_json::{Value, json};

use super::{
    adapters::{flag, method, own_text, text},
    ask::{Done, except, is_a, must},
    steps::member,
    topics::Topics,
};
use crate::gateway::{
    python::{is_space, quoted},
    rules::{
        Rule,
        live::Live,
        values::{Object, Truth, Tuple, is_true},
    },
};

/// Discord counts an emoji as two letters.
const TITLE_LIMIT: usize = 80;
const FAILED: &str = "gateway.run_topics:GatewayTopicThreadsMixin._schedule_rename_from_title_thread.<locals>._log_rename_failure";

/// A function of the gateway. The closure gets the chat and the call.
macro_rules! thread {
    ($name:literal, |$threads:ident, $call:ident| $work:expr) => {
        function!(concat!("gateway.run_topics:", $name), &[], |$call| {
            let $threads = Topics {
                this: Live::argument(&$call, "self"),
                source: Live::argument(&$call, "source"),
            };
            $work.map(|done| json!(done))
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    thread!(
        "GatewayTopicThreadsMixin._sanitize_discord_thread_title",
        |chat, call| {
            let title: Value = call.get("title")?;
            chat.thread_title(&title).await
        }
    ),
    thread!(
        "GatewayTopicThreadsMixin._is_discord_auto_thread_lane",
        |chat, call| is_new_thread(&chat.source).await
    ),
    thread!(
        "GatewayTopicThreadsMixin._recover_discord_auto_thread_source",
        |chat, call| {
            let key: Value = call.get("session_key")?;
            chat.first_message(&key).await
        }
    ),
    thread!(
        "GatewayTopicThreadsMixin._is_relay_discord_channel_lane",
        |chat, call| chat.may_get_thread().await
    ),
    thread!(
        "GatewayTopicThreadsMixin._relay_auto_thread_info",
        |chat, call| chat.thread_of_relay().await
    ),
    thread!(
        "GatewayTopicThreadsMixin._await_relay_auto_thread_info",
        |chat, call| chat.next_thread_of_relay().await
    ),
    thread!(
        "GatewayTopicThreadsMixin._rename_discord_auto_thread_for_session_title",
        |chat, call| {
            let title: Value = call.get("title")?;
            let thread: Option<Tuple<(String, Value)>> = call.get("relay_info")?;
            chat.rename_thread(&title, thread.map(|thread| thread.items.0))
                .await
        }
    ),
    thread!(
        "GatewayTopicThreadsMixin._schedule_rename_from_title_thread",
        |chat, call| {
            let label: String = call.get("label")?;
            async {
                if let Some([lane, source]) = chat.outside().await? {
                    let work = chat.this.given("make_coro").later("", [source]).await?;
                    chat.start(&label, &lane, work).await?;
                }
                Ok(())
            }
            .await
        }
    ),
    function!(FAILED, &[], |call| {
        let label: String = call.get("label")?;
        // Also a rename that somebody cancelled is only a line in the log.
        if let Err(error) = Live::argument(&call, "fut").make("result", ()).await {
            let error = error.text();
            tracing::debug!("{label} failed: {error}");
        }
        Ok(())
    }),
    thread!(
        "GatewayTopicThreadsMixin._schedule_discord_semantic_thread_rename",
        |chat, call| {
            let title: Value = call.get("title")?;
            chat.start_thread_rename(&title).await
        }
    ),
    thread!(
        "GatewayTopicThreadsMixin._schedule_telegram_topic_title_rename",
        |chat, call| {
            let title: Value = call.get("title")?;
            chat.start_topic_rename(&title).await
        }
    ),
];

/// Whether Hermes just opened the thread for this message.
async fn is_new_thread(source: &Live<'_>) -> Done<bool> {
    Ok(member(source, "platform").await? == "discord"
        && source.field::<Value>("chat_type").await? == "thread"
        && flag(source, "auto_thread_created").await?
        && is_true(&source.field("thread_id").await?)
        && flag(source, "auto_thread_initial_name").await?)
}

impl<'a> Topics<'a> {
    async fn is_in_discord(&self) -> Done<bool> {
        Ok(member(&self.source, "platform").await? == "discord")
    }

    /// A title in one line that is not too long for Discord.
    async fn thread_title(&self, title: &Value) -> Done<String> {
        let title = self.one_line(title).await?;
        let size = |letters: &str| letters.chars().map(char::len_utf16).sum::<usize>();
        if size(&title) <= TITLE_LIMIT {
            return Ok(title);
        }
        let mut free = TITLE_LIMIT - 3;
        let fits = |letter: &char| {
            let rest = free.checked_sub(letter.len_utf16());
            free = rest.unwrap_or_default();
            rest.is_some()
        };
        let start: String = title.chars().take_while(fits).collect();
        Ok(format!("{}...", start.trim_end_matches(is_space)))
    }

    /// The message that opened the thread, for a later message in it. Only the first one has the mark of a new thread,
    /// so it comes from the list of the chats, or from the database.
    async fn first_message(&self, key: &Value) -> Done<Option<Live<'a>>> {
        let source = &self.source;
        let topic: Value = source.field("thread_id").await?;
        let same = || Ok(Some(source.clone()));
        if !self.is_in_discord().await?
            || source.field::<Value>("chat_type").await? != "thread"
            || !is_true(&topic)
            || flag(source, "delivered_via_upstream_relay").await?
            || is_new_thread(source).await?
        {
            return same();
        }
        let store = self.this.part("session_store").await?;
        let Some(entry) = store.make("lookup_by_session_key", [key]).await? else {
            return same();
        };
        let topic = text(source, &topic).await?;
        let opens = async |first: Option<Live<'a>>| -> Done<Option<Live<'a>>> {
            let Some(first) = first else {
                return Ok(None);
            };
            let here: Value = first.field("thread_id").await?;
            let is_first = text(&first, &here).await? == topic && is_new_thread(&first).await?;
            Ok(is_first.then_some(first))
        };
        let mut first = opens(entry.child("origin").await?).await?;
        if first.is_none() {
            let id: Value = entry.field("session_id").await?;
            let row = match store.make("_persistence_for_key", [key]).await? {
                Some(database) => database.make("sessions.get", [id]).await?,
                None => None,
            };
            let row: Option<Value> = match row {
                Some(row) => row.field("origin_json").await?,
                None => None,
            };
            if let Some(row) = row.filter(is_true) {
                first = opens(self.read_source(&row).await?).await?;
            }
        }
        let Some(first) = first else {
            return same();
        };
        let named = json!({
            "auto_thread_created": true,
            "auto_thread_initial_name": first.field::<Value>("auto_thread_initial_name").await?,
        });
        let replace = self.this.other("gateway.run_topics:replace_source");
        replace.make_named("", [source], named).await
    }

    /// The message of a row in the database. An old or a broken row has none.
    async fn read_source(&self, row: &Value) -> Done<Option<Live<'a>>> {
        let read = async {
            let row = must(self.this.made_by("json:loads", [row]).await?)?;
            let class = self.this.other("gateway.run_topics:SessionSource");
            class.make("from_dict", [row]).await
        };
        match read.await {
            Err(error)
                if is_a(
                    &self.this,
                    &error,
                    &[
                        "builtins:ValueError",
                        "builtins:KeyError",
                        "builtins:TypeError",
                    ],
                )
                .await? =>
            {
                Ok(None)
            }
            source => source,
        }
    }

    /// Whether the relay can open a thread for the answer.
    async fn may_get_thread(&self) -> Done<bool> {
        let source = &self.source;
        let kind: Value = source.field("chat_type").await?;
        let is_relay: Option<Value> = source.known_field("delivered_via_upstream_relay").await?;
        Ok(self.is_in_discord().await?
            && is_true(&source.field("chat_id").await?)
            && !is_true(&source.field("thread_id").await?)
            && (kind == "group" || kind == "channel")
            && is_relay == Some(true.into()))
    }

    /// Two texts for a thread: its number, and the name that the relay gave it.
    async fn as_thread(&self, found: Option<Live<'_>>) -> Done<Value> {
        self.this
            .function("gateway.run:_as_thread_info", [found])
            .await
    }

    /// The thread that the relay opens for this message. A new relay tells its number before. An old one tells only
    /// the first thread of a chat, after the answer.
    async fn thread_of_relay(&self) -> Done<Value> {
        let source = &self.source;
        let chat = own_text(source, "chat_id").await?;
        if !self.is_in_discord().await?
            || chat.is_empty()
            || !flag(source, "delivered_via_upstream_relay").await?
        {
            return Ok(Value::Null);
        }
        let known: Option<Value> = source.known_field("prospective_thread_id").await?;
        if let Some(known) = known.filter(is_true) {
            let items = (text(source, &known).await?, "");
            return Ok(json!(Tuple { items }));
        }
        let Some(find) = method(self.bot().await?.as_ref(), "auto_thread_info_for_chat").await?
        else {
            return Ok(Value::Null);
        };
        let found = async { self.as_thread(find.make("", [chat]).await?).await };
        except(found.await).map(Result::unwrap_or_default)
    }

    /// The same, but it waits for the answer of the turn. A turn without an answer ends the wait after its time.
    async fn next_thread_of_relay(&self) -> Done<Value> {
        let known: Value = self
            .this
            .call("_relay_auto_thread_info", [&self.source])
            .await?;
        if !known.is_null() {
            return Ok(known);
        }
        let wait = method(self.bot().await?.as_ref(), "wait_for_auto_thread_info").await?;
        let chat = own_text(&self.source, "chat_id").await?;
        let Some(wait) = wait.filter(|_| !chat.is_empty()) else {
            return Ok(Value::Null);
        };
        let limit = ("HERMES_AGENT_TIMEOUT", 1800);
        let limit: Value = self.this.function("gateway.run:_float_env", limit).await?;
        // Zero turns the limit of a turn off, but this wait needs one.
        let limit = Some(limit).filter(is_true).unwrap_or_else(|| 1800.into());
        let found = async { self.as_thread(wait.make("", (chat, limit)).await?).await };
        except(found.await).map(Result::unwrap_or_default)
    }

    /// Gives a new thread the title of its conversation. A person can rename the thread first, and that name stays.
    async fn rename_thread(&self, title: &Value, thread: Option<String>) -> Done<()> {
        let mut thread = thread;
        let is_new = "_is_discord_auto_thread_lane";
        if thread.is_none() && !is_true(&self.away(is_new, [&self.source], json!({})).await?) {
            if !self.may_get_thread().await? {
                return Ok(());
            }
            let wait = "_await_relay_auto_thread_info";
            let found: Option<Tuple<(String, Value)>> =
                self.this.call(wait, [&self.source]).await?;
            let Some(found) = found else {
                return Ok(());
            };
            thread = Some(found.items.0);
        }
        let bot = if flag(&self.this, "adapters").await? {
            self.bot().await?
        } else {
            None
        };
        let Some(bot) = bot else {
            return Ok(());
        };
        let Some(rename) = bot.child("rename_thread").await? else {
            return Ok(());
        };
        let title = self.thread_title(title).await?;
        // The relay knows the first name of the thread better than the gateway, so it checks the name itself. It finds
        // the owner of the thread by the chat above it.
        let (place, thread, named) = if let Some(thread) = thread {
            let chat = own_text(&self.source, "chat_id").await?;
            let chat = Some(chat).filter(|chat| !chat.is_empty());
            let named = json!({"prefer_connector_created": true, "parent_chat_id": chat});
            ("relay", thread, named)
        } else {
            let thread: Value = self.source.field("thread_id").await?;
            let name: Option<Value> = self.source.known_field("auto_thread_initial_name").await?;
            let named = json!({"only_if_current_name": name});
            ("native", text(&self.source, &thread).await?, named)
        };
        tracing::info!(
            "discord auto-thread rename: thread={thread} lane={place} new_title={}",
            quoted(&title)
        );
        match except(
            rename
                .call_named::<Truth>("", (&thread, title), named)
                .await,
        )? {
            Ok(Truth(is_done)) => {
                let is_done = if is_done { "True" } else { "False" };
                tracing::info!(
                    "discord auto-thread rename result: thread={thread} applied={is_done}"
                );
            }
            Err(error) if is_a(&self.this, &error, &["builtins:TypeError"]).await? => {
                let class = must(self.this.made_by("builtins:type", [bot]).await?)?;
                let class: String = class.field("__name__").await?;
                let error = error.text();
                tracing::warn!(
                    "Discord semantic thread rename raised TypeError (adapter={class}): {error}"
                );
            }
            Err(error) => {
                let error = error.text();
                tracing::debug!(
                    "Failed to rename Discord auto-thread for generated session title: {error}"
                );
            }
        }
        Ok(())
    }

    /// The event loop and a copy of the message for a rename. The helper that finds the title runs in another thread, so
    /// the rename must not share the message with it.
    async fn outside(&self) -> Done<Option<[Live<'a>; 2]>> {
        let lane = match self.this.made_by("asyncio:get_running_loop", ()).await {
            Err(error) if is_a(&self.this, &error, &["builtins:RuntimeError"]).await? => {
                self.this.child("_gateway_loop").await?
            }
            lane => lane?,
        };
        let Some(lane) = lane else {
            return Ok(None);
        };
        let Truth(is_closed) = lane.call("is_closed", ()).await?;
        if is_closed {
            return Ok(None);
        }
        let copy = "gateway.session_identity:replace_source";
        let copy = except(self.this.made_by(copy, [&self.source]).await)?;
        let copy = copy.ok().flatten().unwrap_or_else(|| self.source.clone());
        Ok(Some([lane, copy]))
    }

    /// Starts a rename in the event loop. An error of it is only a line in the log.
    async fn start(&self, label: &str, lane: &Live<'_>, work: Option<Live<'_>>) -> Done<()> {
        let named = json!({
            "logger": Object::name("gateway.run_topics:logger"),
            "log_message": format!("{label} failed to schedule"),
        });
        let start = self.this.other("gateway.run:safe_schedule_threadsafe");
        if let Some(future) = start.later_named("", (work, lane), named).await? {
            let known = json!({"label": label});
            let failed = self.this.callback(FAILED, known, &["fut"]).await?;
            future.call::<Value>("add_done_callback", [failed]).await?;
        }
        Ok(())
    }

    async fn start_thread_rename(&self, title: &Value) -> Done<()> {
        if !is_true(title) {
            return Ok(());
        }
        let mut thread = Value::Null;
        if !is_new_thread(&self.source).await? {
            // The title can be there before the answer. So a chat without a thread now is no reason to stop.
            thread = self
                .this
                .call("_relay_auto_thread_info", [&self.source])
                .await?;
            if thread.is_null() && !self.may_get_thread().await? {
                return Ok(());
            }
        }
        let Some([lane, source]) = self.outside().await? else {
            return Ok(());
        };
        let rename = "_rename_discord_auto_thread_for_session_title";
        let args = (source, Object::argument("session_id"), title);
        let work = self
            .this
            .later_named(rename, args, json!({"relay_info": thread}));
        self.start("Discord semantic thread rename", &lane, work.await?)
            .await
    }

    async fn start_topic_rename(&self, title: &Value) -> Done<()> {
        if !is_true(title) {
            return Ok(());
        }
        let Truth(is_topic) = self
            .this
            .call("_is_telegram_topic_lane", [&self.source])
            .await?;
        if !is_topic || self.keeps_titles().await? {
            return Ok(());
        }
        let Some([lane, source]) = self.outside().await? else {
            return Ok(());
        };
        let rename = "_rename_telegram_topic_for_session_title";
        let args = (source, Object::argument("session_id"), title);
        let work = self.this.later(rename, args).await?;
        self.start("Telegram topic title rename", &lane, work).await
    }
}
