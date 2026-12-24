//! Topics: the parts of a private chat and of a group. Each topic has its own session.
//!
//! The owner names the topics in `config.yaml`, and the adapter makes the missing ones. A person can make a topic too.

use serde_json::{Value, json};

use super::{
    ADAPTER, Done,
    adapter::{Adapter, settings},
    batches::read,
    errors::Problem,
    ids,
    message::{GENERAL, Message, fields, needs},
    received::change,
    routes::number,
};
use crate::gateway::{
    delivery::{address::chat_prompt, caught},
    python::{repr, strip, whole_number},
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Dict, Object, Truth, Tuple, is_true, to_text},
    },
};

const DECISIONS: &str = "_topic_follow_decisions";
const NEW_TOPICS: &str = "_pending_created_topics";
const TRANSFER: &str = "plugins.platforms.telegram.telegram_topic_transfer";
/// The parts of `config.yaml` that lead to the topics of private chats.
const PATH: [&str; 4] = ["platforms", "telegram", "extra", "dm_topics"];

fn items(value: Option<&Value>) -> &[Value] {
    value
        .and_then(Value::as_array)
        .map_or_default(Vec::as_slice)
}

/// `str(value)`.
fn text(value: &Value) -> Done<String> {
    to_text(value).ok_or_else(for_python)
}

fn text_or_none(value: Option<&Value>) -> Done<String> {
    value
        .filter(|value| !value.is_null())
        .map_or_else(|| Ok("None".to_owned()), text)
}

/// The place of an entry with this value in a list.
fn place_of(entries: &[Value], field: &str, wanted: &str) -> Option<usize> {
    entries
        .iter()
        .position(|entry| entry.get(field).and_then(to_text).as_deref() == Some(wanted))
}

/// A thing in a list or in a dictionary of Python.
async fn at<'a>(list: &Live<'a>, key: impl serde::Serialize) -> Done<Live<'a>> {
    list.part_of("__getitem__", [key]).await
}

/// `dictionary.setdefault(key, new)` as an object.
async fn or_new<'a>(dictionary: &Live<'a>, key: &str, new: Value) -> Done<Live<'a>> {
    dictionary.part_of("setdefault", (key, new)).await
}

/// `config.get("platforms", {})...["dm_topics"]` as an object of Python, or `None`.
async fn topics_in(config: Live<'_>) -> Done<Option<Live<'_>>> {
    let mut found = config;
    for key in PATH {
        let Some(next) = found.make("get", [key]).await? else {
            return Ok(None);
        };
        found = next;
    }
    Ok(Some(found))
}

/// The number and the name of a new topic, and when the person made it.
type NewTopic = Tuple<(String, f64, f64)>;

impl<'a> Adapter<'a> {
    /// Makes a topic in a private chat. `None` means that it did not work.
    async fn make_topic(
        &self,
        chat: &Value,
        name: &str,
        icon: &Value,
        emoji: &Value,
    ) -> Done<Value> {
        if !self.is("_bot", false) {
            return Ok(Value::Null);
        }
        let mut named = json!({"chat_id": chat, "name": name});
        if !icon.is_null() {
            named["icon_color"] = icon.clone();
        }
        if is_true(emoji) {
            named["icon_custom_emoji_id"] = emoji.clone();
        }
        let (own, chat) = (self.name(), text(chat)?);
        let work = async {
            let topic = self
                .it
                .part_of_named("_bot.create_forum_topic", (), named)
                .await?;
            topic.field::<Value>("message_thread_id").await
        };
        let problem = match caught(work.await)? {
            Ok(thread) => {
                let shown = text_or_none(Some(&thread))?;
                tracing::info!(
                    "[{own}] Created DM topic '{name}' in chat {chat} -> thread_id={shown}"
                );
                return Ok(thread);
            }
            Err(error) => Problem::new(&self.it, error).await?,
        };
        let says = |words: [&str; 2]| words.iter().any(|words| problem.text.contains(words));
        if says(["topic_name_duplicate", "already"]) {
            tracing::info!(
                "[{own}] DM topic '{name}' already exists in chat {chat} (will be mapped from incoming messages)"
            );
        } else if says(["not a forum", "forums_disabled"]) {
            tracing::warn!(
                "[{own}] Cannot create DM topic '{name}' in chat {chat}: Threaded Mode is not enabled. The bot owner \
                 must open the BotFather Mini App (search 'botfather' in Telegram, tap Open on the search result) -> \
                 My bots -> this bot -> Bot Settings -> Threads Settings -> enable Threaded Mode. This cannot be \
                 enabled from the DM chat, nor from the BotFather /mybots text menu."
            );
        } else {
            let error = problem.safe_text().await;
            tracing::warn!("[{own}] Failed to create DM topic '{name}' in chat {chat}: {error}");
        }
        Ok(Value::Null)
    }

    /// The number of a topic with this name. Makes the topic, and writes it into `config.yaml`, if there is none.
    async fn topic_with_name(
        &self,
        chat: &Value,
        name: &str,
        is_new: bool,
    ) -> Done<Option<String>> {
        let near = &self.it;
        let (name, Some(chat)) = (strip(name), whole_number(chat)) else {
            return Ok(None);
        };
        if name.is_empty() {
            return Ok(None);
        }
        let key = format!("{chat}:{name}");
        let known: Dict = near.field("_dm_topics").await?;
        if let Some(thread) = known
            .0
            .get(&key)
            .filter(|thread| is_true(thread) && !is_new)
        {
            return text(thread).map(Some);
        }
        let config = near.part("_dm_topics_config").await?;
        let entries: Vec<Value> = config.field("").await?;
        let place = place_of(&entries, "chat_id", &chat.to_string());
        let topics = place.map(|place| items(entries[place].get("topics")));
        let topic = topics.and_then(|topics| {
            topics
                .iter()
                .position(|topic| topic.get("name") == Some(&json!(name)))
        });
        let entry = topics
            .zip(topic)
            .map_or_else(Value::default, |(topics, topic)| topics[topic].clone());
        let get = |field: &str| entry.get(field).cloned().unwrap_or_default();
        let thread = get("thread_id");
        if is_true(&thread) && !is_new {
            let thread = number(&text(&thread)?)?;
            near.put("_dm_topics", &key, thread).await?;
            return Ok(Some(thread.to_string()));
        }
        let in_config = if let Some(place) = place {
            at(&config, place).await?
        } else {
            config
                .call::<()>("append", [json!({"chat_id": chat, "topics": []})])
                .await?;
            at(&config, -1).await?
        };
        let topics = or_new(&in_config, "topics", json!([])).await?;
        let in_topics = if let Some(topic) = topic {
            at(&topics, topic).await?
        } else {
            topics.call::<()>("append", [json!({"name": name})]).await?;
            at(&topics, -1).await?
        };
        let icons = json!({
            "name": name, "icon_color": get("icon_color"), "icon_custom_emoji_id": get("icon_custom_emoji_id"),
        });
        let thread: Value = near.call_named("_create_dm_topic", [chat], icons).await?;
        if !is_true(&thread) {
            return Ok(None);
        }
        in_topics.put("", "thread_id", &thread).await?;
        let written = text(&thread)?;
        let id = number(&written)?;
        near.put("_dm_topics", key, id).await?;
        let named = json!({"replace_existing": is_new});
        near.call_named::<()>("_persist_dm_topic_thread_id", (chat, name, id), named)
            .await?;
        Ok(Some(written))
    }

    /// Writes the number of a new topic into `config.yaml`, so that it is there after the next start.
    async fn write_topic(
        &self,
        chat: i64,
        name: &str,
        thread: &Value,
        does_replace: bool,
    ) -> Done<()> {
        const CONFIG: &str = "hermes_cli.config";
        let (near, own) = (&self.it, self.name());
        let home = near
            .other("hermes_constants:get_hermes_home")
            .part_of("", ())
            .await?;
        let path = home.part_of("__truediv__", ["config.yaml"]).await?;
        if !near
            .function::<Truth>(&format!("{CONFIG}:config_exists"), [&path])
            .await?
            .0
        {
            let path: String = near.function("builtins:str", [path]).await?;
            tracing::warn!("[{own}] Config file not found at {path}, cannot persist thread_id");
            return Ok(());
        }
        let config = near
            .other(&format!("{CONFIG}:read_user_config_raw"))
            .part_of("", [&path])
            .await?;
        let mut found = config.clone();
        for key in &PATH[..3] {
            found = or_new(&found, key, json!({})).await?;
        }
        let entries = or_new(&found, PATH[3], json!([])).await?;
        let known: Vec<Value> = entries.field("").await?;
        let id = |entry: &Value| match entry.get("chat_id") {
            None => Some(0),
            Some(id) => whole_number(id),
        };
        let new = json!({"name": name, "thread_id": thread});
        if let Some(place) = known.iter().position(|entry| id(entry) == Some(chat)) {
            let topics = or_new(&at(&entries, place).await?, "topics", json!([])).await?;
            let own = items(known[place].get("topics"));
            let topic = own
                .iter()
                .position(|topic| topic.get("name") == Some(&json!(name)));
            if let Some(topic) = topic {
                let before = own[topic].get("thread_id").unwrap_or(&Value::Null);
                if before == thread || (is_true(before) && !does_replace) {
                    return Ok(());
                }
                at(&topics, topic)
                    .await?
                    .put("", "thread_id", thread)
                    .await?;
            } else {
                topics.call::<()>("append", [new]).await?;
            }
        } else {
            entries
                .call::<()>("append", [json!({"chat_id": chat, "topics": [new]})])
                .await?;
        }
        near.function::<()>(&format!("{CONFIG}:atomic_config_write"), (path, config))
            .await?;
        let thread = text(thread)?;
        tracing::info!("[{own}] Persisted thread_id={thread} for topic '{name}' in config.yaml");
        Ok(())
    }

    /// Makes the topics of `config.yaml` that are not there yet.
    async fn make_topics(&self) -> Done<()> {
        let (near, own) = (&self.it, self.name());
        near.call::<()>("_merge_saved_dm_topic_ids", ()).await?;
        let Some(config) = near.child("_dm_topics_config").await? else {
            return Ok(());
        };
        let entries: Vec<Value> = config.field("").await?;
        for (place, entry) in entries.iter().enumerate() {
            let chat = entry.get("chat_id").unwrap_or(&Value::Null);
            let topics = items(entry.get("topics"));
            if !is_true(chat) || topics.is_empty() {
                continue;
            }
            let written = text(chat)?;
            tracing::info!(
                "[{own}] Setting up {} DM topic(s) for chat {written}",
                topics.len()
            );
            for (number_of, topic) in topics.iter().enumerate() {
                let get = |field: &str| topic.get(field).cloned().unwrap_or_default();
                let name = get("name");
                if !is_true(&name) {
                    continue;
                }
                let name = text(&name)?;
                let key = format!("{written}:{name}");
                let keep = async |thread: &Value| -> Done<()> {
                    let topics = at(&at(&config, place).await?, "topics").await?;
                    at(&topics, number_of)
                        .await?
                        .put("", "thread_id", thread)
                        .await?;
                    near.put("_dm_topics", &key, thread).await
                };
                let mut known = get("thread_id");
                if !is_true(&known) {
                    known = near
                        .field::<Dict>("_dm_topics")
                        .await?
                        .0
                        .remove(&key)
                        .unwrap_or_default();
                }
                if is_true(&known) {
                    let known = text(&known)?;
                    keep(&number(&known)?.into()).await?;
                    tracing::info!(
                        "[{own}] DM topic loaded from config: {key} -> thread_id={known}"
                    );
                    continue;
                }
                let id = ids::chat(chat).ok_or_else(for_python)?;
                let named = json!({
                    "chat_id": id, "name": name, "icon_color": get("icon_color"),
                    "icon_custom_emoji_id": get("icon_custom_emoji_id"),
                });
                let thread: Value = near.call_named("_create_dm_topic", (), named).await?;
                if !is_true(&thread) {
                    continue;
                }
                keep(&thread).await?;
                near.call::<()>(
                    "_persist_dm_topic_thread_id",
                    (number(&written)?, &name, &thread),
                )
                .await?;
                self.fill_topic(&id, &thread, &name).await?;
            }
        }
        Ok(())
    }

    /// Writes a first message into a new topic. The app of Telegram does not show an empty one.
    async fn fill_topic(&self, chat: &Value, thread: &Value, name: &str) -> Done<()> {
        let named = json!({"chat_id": chat, "message_thread_id": thread, "text": format!("\u{1f4cc} {name}")});
        let named = named.as_object().cloned().unwrap_or_default();
        if let Err(error) = caught(self.ask_telegram("send_message", &[], named).await)? {
            let error = Problem::new(&self.it, error).await?.shown;
            tracing::debug!(
                "[{}] Could not send seed message to topic '{name}': {error}",
                self.name()
            );
        }
        Ok(())
    }

    /// Reads the topics from `config.yaml` again. Another program can have made one since the start.
    async fn read_topics(&self) -> Done<()> {
        let (near, own) = (&self.it, self.name());
        let config = near
            .other("hermes_cli.config:load_config")
            .part_of("", ())
            .await?;
        let topics = topics_in(config).await?;
        let entries: Value = match &topics {
            Some(topics) => topics.field("").await?,
            None => Value::Null,
        };
        let keep = async |topics: Value, chats: Vec<String>| -> Done<()> {
            near.set("_dm_topics_config", &topics).await?;
            near.put("config.extra", PATH[3], topics).await?;
            near.set("_dm_topic_chat_ids", json!({"$set": chats})).await
        };
        let Some(topics) = topics.filter(|_| is_true(&entries)) else {
            // Both places have the same list, so a later change is in both.
            let none = near.other("builtins:list").part_of("", ()).await?;
            return keep(json!(none), Vec::new()).await;
        };
        let entries = items(Some(&entries));
        let chats = entries
            .iter()
            .filter_map(|entry| entry.get("chat_id"))
            .map(text_of_any);
        keep(json!(topics), chats.collect::<Done<_>>()?).await?;
        let known: Dict = near.field("_dm_topics").await?;
        for entry in entries {
            let chat = entry.get("chat_id").unwrap_or(&Value::Null);
            for topic in items(entry.get("topics")).iter().filter(|_| is_true(chat)) {
                let get = |field: &str| topic.get(field).filter(|value| is_true(value));
                let (Some(thread), Some(name)) = (get("thread_id"), get("name")) else {
                    continue;
                };
                let (key, thread) = (format!("{}:{}", text(chat)?, text(name)?), text(thread)?);
                if !known.0.contains_key(&key) {
                    near.put("_dm_topics", &key, number(&thread)?).await?;
                    tracing::info!(
                        "[{own}] Hot-loaded DM topic from config: {key} -> thread_id={thread}"
                    );
                }
            }
        }
        Ok(())
    }

    /// Takes the numbers of the topics from `config.yaml` that came there after the start.
    async fn read_numbers(&self) -> Done<()> {
        let near = &self.it;
        let read = async {
            let config = near
                .other("hermes_cli.config:load_config_readonly")
                .part_of("", ())
                .await?;
            match topics_in(config).await? {
                Some(topics) => topics.field::<Value>("").await,
                None => Ok(Value::Null),
            }
        };
        let saved = match caught(read.await)? {
            Ok(saved) => saved,
            Err(error) => {
                let error = Problem::new(near, error).await?.shown;
                tracing::debug!(
                    "[{}] Could not read saved DM topic thread_ids: {error}",
                    self.name()
                );
                Value::Null
            }
        };
        let Some(config) = near.child("_dm_topics_config").await? else {
            return Ok(());
        };
        let entries: Vec<Value> = config.field("").await?;
        for (place, entry) in entries.iter().enumerate() {
            let chat = text_or_none(entry.get("chat_id"))?;
            for (number_of, topic) in items(entry.get("topics")).iter().enumerate() {
                let same = items(Some(&saved)).iter().filter(|other| {
                    text_or_none(other.get("chat_id")).is_ok_and(|other| other == chat)
                });
                let same = same.flat_map(|other| items(other.get("topics")));
                let same = same.filter(|other| other.get("name") == topic.get("name"));
                let mut threads = same
                    .filter_map(|other| other.get("thread_id"))
                    .filter(|thread| is_true(thread));
                if let Some(thread) = threads.next_back() {
                    let topics = at(&at(&config, place).await?, "topics").await?;
                    at(&topics, number_of)
                        .await?
                        .put("", "thread_id", thread)
                        .await?;
                }
            }
        }
        Ok(())
    }

    /// Gives an event the name, the skill and the words of its topic.
    async fn give_inputs(&self, event: &Live<'a>) -> Done<()> {
        let near = &self.it;
        let [chat, thread] = read(event, ["source.chat_id", "source.thread_id"]).await?;
        let chat = text_or_none(Some(&chat))?;
        let topic: Value = near.call("_get_dm_topic_info", (&chat, &thread)).await?;
        let get = |field: &str| topic.get(field).cloned().unwrap_or_default();
        let source = replaced(event, json!({"chat_topic": get("name")})).await?;
        let extra: Dict = near.field("config.extra").await?;
        let prompt = chat_prompt(&extra.0, &thread, &chat.into());
        let fields = [
            ("source", json!(source)),
            ("auto_skill", get("skill")),
            ("channel_prompt", json!(prompt)),
        ];
        change(event, fields).await
    }

    /// Finds the topic of a message that came without one.
    async fn recover(&self, event: &Live<'a>, find: impl Future<Output = Done<()>>) -> Done<()> {
        let [source, before] = read(event, ["source", "source.thread_id"]).await?;
        find.await?;
        let [now, after] = read(event, ["source", "source.thread_id"]).await?;
        let before = if source.is_null() {
            Value::Null
        } else {
            before
        };
        if now.is_null() || after == before {
            return Ok(());
        }
        self.give_inputs(event).await
    }

    /// Moves a message of the first part of a private chat into a topic of its own, if the gateway wants it.
    async fn move_to_topic(&self, event: &Live<'a>) -> Done<()> {
        let near = &self.it;
        let Some(find) = near.child("_topic_transfer_fn").await? else {
            return Ok(());
        };
        let names = [
            "source.chat_type",
            "source.user_id",
            "source.chat_id",
            "internal",
            "allow_gateway_control",
        ];
        let [kind, person, chat, _, may_control] = read(event, names).await?;
        if kind != "dm" {
            return Ok(());
        }
        if is_true(&may_control) {
            // A plain "restart gateway" is a command too.
            near.function::<()>(
                &format!("{TRANSFER}:coerce_plaintext_gateway_command"),
                [event],
            )
            .await?;
        }
        let [is_internal, others] = read(event, ["internal", "metadata"]).await?;
        let session = others
            .get("gateway_session_key")
            .filter(|key| is_true(key))
            .and_then(to_text);
        if is_true(&is_internal)
            || event.call::<Truth>("get_command", ()).await?.0
            || session.is_some_and(|session| !strip(&session).is_empty())
        {
            return Ok(());
        }
        self.wait_for_rights().await?;
        let may: Option<bool> = near
            .call("_is_sender_authorized", (person, kind, chat))
            .await?;
        if may == Some(false) {
            return Ok(());
        }
        let source = event.part("source").await?;
        let found: Option<Tuple<(Value, Truth)>> =
            if let Ok(found) = caught(find.call("", [source]).await)? {
                found
            } else {
                tracing::debug!("telegram topic transfer hook failed");
                return Ok(());
            };
        let Some(Tuple {
            items: (thread, is_new),
        }) = found
        else {
            return Ok(());
        };
        let mut fields = json!({"thread_id": text(&thread)?});
        if is_new.0 {
            // The message is outside the new topic, so the answer cannot point to it.
            fields["message_id"] = Value::Null;
        }
        event.set("source", replaced(event, fields).await?).await?;
        if is_new.0 {
            event.set("reply_anchor_override", "").await?;
        }
        near.function(
            &format!("{TRANSFER}:apply_topic_prompt_inputs"),
            (near, event),
        )
        .await
    }
}

/// The source of an event with other values. The marks that Hermes has on the object stay.
async fn replaced<'a>(event: &Live<'a>, fields: Value) -> Done<Live<'a>> {
    let source = event.part("source").await?;
    event
        .other(&format!("{TRANSFER}:replace_source"))
        .part_of_named("", [source], fields)
        .await
}

fn text_of_any(value: &Value) -> Done<String> {
    text_or_none(Some(value))
}

/// The targets of the list of chats: each topic of `config.yaml` with a number. A name that is in two chats gets the
/// number of its chat too.
fn targets(own: &Value, groups: &Value) -> Done<Vec<Value>> {
    let groups = match groups {
        Value::Object(groups) if groups.contains_key("$map") => return Err(for_python()),
        Value::Object(groups) => groups
            .iter()
            .map(|(chat, topics)| json!({"chat_id": chat, "topics": topics}))
            .collect(),
        groups => items(Some(groups)).to_vec(),
    };
    let entries = items(Some(own)).iter().map(|entry| (entry, "dm"));
    let entries = entries.chain(groups.iter().map(|entry| (entry, "group")));
    let mut found = Vec::new();
    for (entry, kind) in entries {
        let Some(chat) = entry.get("chat_id").filter(|chat| !chat.is_null()) else {
            continue;
        };
        let chat = text(chat)?;
        for topic in items(entry.get("topics")) {
            let Some(thread) = topic.get("thread_id").filter(|thread| is_true(thread)) else {
                continue;
            };
            let thread = text(thread)?;
            let name = topic.get("name").filter(|name| is_true(name));
            let name = name.map_or_else(|| Ok(format!("{chat} / topic {thread}")), text)?;
            found.push((chat.clone(), thread, name, kind));
        }
    }
    let key = |name: &str| strip(name.trim_start_matches('#')).to_lowercase();
    let is_clear = |name: &str, chat: &str| {
        let name = key(name);
        found
            .iter()
            .all(|(other, _, other_name, _)| other == chat || key(other_name) != name)
    };
    let shown = found.iter().map(|(chat, thread, name, kind)| {
        let name = if is_clear(name, chat) {
            name.clone()
        } else {
            format!("{chat} / {name}")
        };
        json!({"id": format!("{chat}:{thread}"), "thread_id": thread, "type": kind, "name": name})
    });
    Ok(shown.collect())
}

impl Message<'_> {
    fn writer_id(&self) -> Done<String> {
        self.written("from_user.id")
    }

    /// The time when the person sent the message. An edit does not change it.
    async fn sent_at(&self) -> Done<Option<f64>> {
        if self.get("date")?.is_null() || self.live("date").child("timestamp").await?.is_none() {
            return Ok(None);
        }
        self.live("date").call("timestamp", ()).await.map(Some)
    }
}

/// The topic of the next messages after a person made a topic. The app of Telegram sends the first text without the
/// number of the new topic.
async fn follow(adapter: &Adapter<'_>, message: &Message<'_>) -> Done<Option<String>> {
    const MOST: usize = 4096;
    let near = &adapter.it;
    let id = message.get("message_id")?;
    if message.chat_kind()? != "private" || id.is_null() {
        return Ok(None);
    }
    // An edit of a message stays where the message is.
    let key = json!({"$tuple": [message.chat_id()?, id]});
    let known = near
        .part_of("__dict__.setdefault", (DECISIONS, json!({})))
        .await?;
    if known.call("__contains__", [&key]).await? {
        return known.call("get", [&key]).await;
    }
    while known.length().await? >= MOST {
        let keys = near.other("builtins:iter").part_of("", [&known]).await?;
        let first: Value = near.function("builtins:next", [keys]).await?;
        known.call::<()>("pop", [first]).await?;
    }
    let topic: Option<String> = near.call("_decide_topic_follow", [message.it()]).await?;
    known.put("", key, &topic).await?;
    Ok(topic)
}

async fn decide(adapter: &Adapter<'_>, message: &Message<'_>) -> Done<Option<String>> {
    let near = &adapter.it;
    let thread = message.get("message_thread_id")?;
    let time = message.sent_at().await?;
    let (false, Some(sent)) = (message.get("from_user")?.is_null(), time) else {
        return Ok(None);
    };
    let (chat, own) = (message.chat_id()?, adapter.name());
    let new = near
        .part_of("__dict__.setdefault", (NEW_TOPICS, json!({})))
        .await?;
    let key = json!({"$tuple": [chat, message.writer_id()?]});
    let now: f64 = near
        .function(
            &format!(
                "{}:time.monotonic",
                "plugins.platforms.telegram.telegram_topic_routing"
            ),
            (),
        )
        .await?;
    let setting = |name: &str| adapter.setting::<f64>(name).ok_or_else(for_python);
    if !message.get("forum_topic_created")?.is_null() {
        let is_bot = message.get("from_user.is_bot")? == true;
        let check = "_is_user_authorized_from_message";
        if thread.is_null() || is_bot || !near.call::<Truth>(check, [message.it()]).await?.0 {
            return Ok(None);
        }
        let all = new.part_of("items", ()).await?;
        let all: Vec<Tuple<(Value, NewTopic)>> = near.function("builtins:list", [all]).await?;
        let mut all: Vec<_> = all
            .into_iter()
            .map(|entry| (entry.items.0, entry.items.1.items.2))
            .collect();
        all.sort_by(|(_, one), (_, other)| other.total_cmp(one));
        let (longest, most) = (
            setting("_NEW_TOPIC_RECORD_TTL_SECONDS")?,
            setting("_NEW_TOPIC_OPENER_MAX_PENDING")?,
        );
        let most = whole_number(&most.into())
            .and_then(|most| usize::try_from(most).ok())
            .ok_or_else(for_python)?;
        for (number_of, (old, time)) in all.into_iter().enumerate() {
            if now - time > longest || number_of + 1 >= most {
                new.call::<()>("pop", [old]).await?;
            }
        }
        let thread = text(&thread)?;
        new.put("", key, json!({"$tuple": [thread, sent, now]}))
            .await?;
        tracing::debug!("[{own}] Recorded new Telegram topic {thread} (chat={chat})");
        return Ok(None);
    }
    let Some(Tuple {
        items: (topic, before, _),
    }) = new.call::<Option<NewTopic>>("get", [&key]).await?
    else {
        return Ok(None);
    };
    if sent < before {
        return Ok(None);
    }
    new.call::<()>("pop", [&key]).await?;
    if !thread.is_null() || sent - before > setting("_NEW_TOPIC_FOLLOW_SECONDS")? {
        return Ok(None);
    }
    new.put("", key, json!({"$tuple": [topic, sent, now]}))
        .await?;
    let id = repr(&message.get("message_id")?);
    tracing::info!(
        "[{own}] Thread-less message {id} adopted by new Telegram topic {topic} (chat={chat})"
    );
    Ok(Some(topic))
}

/// The chat and the person, when the first part of the chat takes only commands.
fn lobby(adapter: &Adapter<'_>, message: &Message<'_>) -> Done<Option<[String; 2]>> {
    let extra = adapter
        .setting::<Dict>("config.extra")
        .ok_or_else(for_python)?
        .0;
    let chat = message.chat_id()?;
    let chats: Value = adapter
        .setting("_dm_topic_chat_ids")
        .ok_or_else(for_python)?;
    let chats = items(chats.get("$set"));
    let is_lobby = extra.get("ignore_root_dm").is_some_and(is_true)
        && message.topic()?.is_none()
        && chats.iter().any(|known| *known == chat);
    is_lobby
        .then(|| Ok([chat, message.writer_id()?]))
        .transpose()
}

/// Whether the text is the next part of a long command that waits for its end.
async fn continues(
    adapter: &Adapter<'_>,
    message: &Message<'_>,
    lobby: &[String; 2],
) -> Done<bool> {
    let near = &adapter.it;
    if !message.has("text")? {
        return Ok(false);
    }
    let most: u64 = adapter.setting("_SPLIT_THRESHOLD").ok_or_else(for_python)?;
    let waiting = near.part_of("_pending_text_batches.values", ()).await?;
    let waiting = near.other("builtins:list").part_of("", [waiting]).await?;
    for place in 0..waiting.length().await? {
        let Some(event) = waiting.item(place).await? else {
            continue;
        };
        let [owner, length] = read(&event, ["_lobby_split_owner", "_last_chunk_len"]).await?;
        let owner: Option<Tuple<[String; 2]>> = serde_json::from_value(owner).unwrap_or_default();
        if owner.is_some_and(|owner| owner.items == *lobby)
            && length.as_u64().unwrap_or_default() >= most
        {
            return Ok(true);
        }
    }
    Ok(false)
}

const PRIVATE: &[&str] = needs!(
    settings!(
        "",
        "_NEW_TOPIC_FOLLOW_SECONDS",
        "_NEW_TOPIC_OPENER_MAX_PENDING",
        "_NEW_TOPIC_RECORD_TTL_SECONDS",
        "_SPLIT_THRESHOLD",
        "_dm_topic_chat_ids",
        "config.extra",
    ),
    fields!(".message.", chat),
    fields!(".message.", sender),
    fields!(
        ".message.",
        "message_id",
        "date",
        "text",
        "forum_topic_created"
    ),
);

/// Writes an error into the log, and goes on. The topics are no reason to stop the gateway.
async fn or_warn(
    adapter: &Adapter<'_>,
    work: impl Future<Output = Done<()>>,
    shows: bool,
    what: &str,
) -> Done<()> {
    if let Err(error) = caught(work.await)? {
        let error = Problem::new(&adapter.it, error).await?.shown;
        if shows {
            tracing::warn!("[{}] {what}: {error}", adapter.name());
        } else {
            tracing::debug!("[{}] {what}: {error}", adapter.name());
        }
    }
    Ok(())
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._create_dm_topic",
        settings!(""),
        |call, chat_id: Value, name: String, icon_color: Value, icon_custom_emoji_id: Value| async {
            Adapter::of(call)
                .make_topic(&chat_id, &name, &icon_color, &icon_custom_emoji_id)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.create_handoff_thread",
        |call, parent_chat_id: Value, name: Value| async {
            let Some(chat) = whole_number(&parent_chat_id) else {
                return Ok(None);
            };
            let near = Live::argument(call, "self");
            let thread: Value = near
                .call_named("_create_dm_topic", [chat], json!({"name": name}))
                .await?;
            is_true(&thread).then(|| text(&thread)).transpose()
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.ensure_dm_topic",
        settings!(""),
        |call, chat_id: Value, topic_name: Value, force_create: Truth| async {
            let name = if is_true(&topic_name) {
                text(&topic_name)?
            } else {
                String::new()
            };
            Adapter::of(call)
                .topic_with_name(&chat_id, &name, force_create.0)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.rename_dm_topic",
        settings!(""),
        |call, chat_id: Value, thread_id: Value, name: Value| async {
            let adapter = Adapter::of(call);
            if !adapter.is("_bot", false) {
                return Ok(());
            }
            let chat = whole_number(&chat_id).map_or_else(|| chat_id.clone(), Value::from);
            let thread = whole_number(&thread_id).ok_or_else(for_python)?;
            let named = json!({"chat_id": chat, "message_thread_id": thread, "name": name});
            adapter
                .it
                .call_named::<()>("_bot.edit_forum_topic", (), named)
                .await?;
            let (chat, name) = (text(&chat_id)?, text(&name)?);
            let own = adapter.name();
            tracing::info!(
                "[{own}] Renamed DM topic in chat {chat} thread_id={} -> '{name}'",
                text(&thread_id)?
            );
            Ok(())
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._persist_dm_topic_thread_id",
        settings!(""),
        |call, chat_id: i64, topic_name: String, thread_id: Value, replace_existing: Truth| async {
            let adapter = Adapter::of(call);
            let work = adapter.write_topic(chat_id, &topic_name, &thread_id, replace_existing.0);
            or_warn(
                &adapter,
                work,
                true,
                "Failed to persist thread_id to config",
            )
            .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._setup_dm_topics",
        settings!(""),
        |call| async { Adapter::of(call).make_topics().await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._reload_dm_topics_from_config",
        settings!(""),
        |call| async {
            let adapter = Adapter::of(call);
            or_warn(
                &adapter,
                adapter.read_topics(),
                false,
                "Failed to reload dm_topics from config",
            )
            .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._cache_dm_topic_from_message",
        settings!(""),
        |call, chat_id: String, thread_id: String, topic_name: String| async {
            let adapter = Adapter::of(call);
            let key = format!("{chat_id}:{topic_name}");
            if adapter
                .it
                .call::<bool>("_dm_topics.__contains__", [&key])
                .await?
            {
                return Ok(());
            }
            adapter
                .it
                .put("_dm_topics", &key, number(&thread_id)?)
                .await?;
            tracing::info!(
                "[{}] Cached DM topic from message: {key} -> thread_id={thread_id}",
                adapter.name()
            );
            Ok(())
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._merge_saved_dm_topic_ids",
        settings!(""),
        |call| async { Adapter::of(call).read_numbers().await }
    ),
    plain!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin.configured_channels",
        &["config.extra", "_dm_topics_config"],
        |call| {
            let extra = call.need::<Dict>("config.extra")?.0;
            let own = call.need::<Value>("_dm_topics_config")?;
            targets(&own, extra.get("group_topics").unwrap_or(&Value::Null)).ok()?
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._admit_topic_follow",
        PRIVATE,
        |call| async { follow(&Adapter::of(call), &Message::new(call, ".message.")).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._decide_topic_follow",
        PRIVATE,
        |call| async { decide(&Adapter::of(call), &Message::new(call, ".message.")).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._handle_forum_topic_created",
        &[".update.effective_message.forum_topic_created"],
        |call| async {
            let made = call.need::<Value>(".update.effective_message.forum_topic_created");
            if made.is_none_or(|made| made.is_null()) {
                return Ok(());
            }
            let message = Object::argument("update.effective_message");
            Live::argument(call, "self")
                .call::<()>("_admit_topic_follow", [message])
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._adopt_created_topic_thread",
        |call, chat_type: String, thread_id: Option<String>| async {
            if chat_type != "dm" {
                return Ok(thread_id);
            }
            let message = Object::argument("message");
            let topic = Live::argument(call, "self")
                .call("_admit_topic_follow", [message])
                .await?;
            Ok(thread_id.or(topic))
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._is_ignored_root_dm",
        PRIVATE,
        |call, is_command: bool| async {
            let (adapter, message) = (Adapter::of(call), Message::new(call, ".message."));
            let Some(lobby) = lobby(&adapter, &message)?.filter(|_| !is_command) else {
                return Ok(false);
            };
            let topic: Option<String> = adapter
                .it
                .call("_admit_topic_follow", [message.it()])
                .await?;
            Ok(topic.is_none() && !continues(&adapter, &message, &lobby).await?)
        }
    ),
    plain!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._root_lobby_key",
        PRIVATE,
        |call| lobby(&Adapter::of(call), &Message::new(call, ".message."))
            .ok()?
            .map(|items| Tuple { items })
    ),
    flow!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._continues_lobby_split",
        PRIVATE,
        |call, lobby: Tuple<[String; 2]>| async {
            continues(
                &Adapter::of(call),
                &Message::new(call, ".message."),
                &lobby.items,
            )
            .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._log_topic_gate_drop",
        needs!(
            settings!("", "_NEW_TOPIC_OPENER_MAX_PENDING"),
            fields!(".message.", "chat.id")
        ),
        |call, thread_id: Value, gate: String, allowed: Value| async {
            let adapter = Adapter::of(call);
            let chat = Message::new(call, ".message.").chat_id()?;
            let topic = if thread_id.is_null() {
                GENERAL.to_owned()
            } else {
                text(&thread_id)?
            };
            let known = ("_topic_gate_drops_logged", json!({"$set": []}));
            let known = adapter.it.part_of("__dict__.setdefault", known).await?;
            let key = json!({"$tuple": [chat, topic]});
            if known.call("__contains__", [&key]).await? {
                return Ok(());
            }
            let most: usize = adapter
                .setting("_NEW_TOPIC_OPENER_MAX_PENDING")
                .ok_or_else(for_python)?;
            if known.length().await? >= most {
                known.call::<()>("clear", ()).await?;
            }
            known.call::<()>("add", [key]).await?;
            tracing::info!(
                "[{}] Ignoring messages in chat {chat} topic {topic}: not in {gate} {} (a message without \
                 message_thread_id counts as the General topic 1)",
                adapter.name(),
                repr(&allowed)
            );
            Ok(())
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._text_batch_key",
        |call| async {
            let (near, event) = (Live::argument(call, "self"), Live::argument(call, "event"));
            near.call::<()>("_apply_topic_recovery", [&event]).await?;
            let key = "gateway.platforms.base:BasePlatformAdapter._text_batch_key";
            near.function::<Value>(key, (&near, event)).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._apply_topic_recovery",
        settings!(""),
        |call| async {
            let (adapter, event) = (Adapter::of(call), Live::argument(call, "event"));
            let find = "gateway.platforms.base:BasePlatformAdapter._apply_topic_recovery";
            adapter
                .recover(&event, adapter.it.function(find, (&adapter.it, &event)))
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_topic_transfer:apply_topic_recovery_with_inputs",
        settings!(".adapter."),
        |call| async {
            let (event, find) = (
                Live::argument(call, "event"),
                Live::argument(call, "recover"),
            );
            Adapter::given(call)
                .recover(&event, find.call("", [&event]))
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_topic_transfer:apply_topic_prompt_inputs",
        settings!(".adapter."),
        |call| async {
            Adapter::given(call)
                .give_inputs(&Live::argument(call, "event"))
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_topic_transfer:apply_root_dm_topic_transfer",
        settings!(".adapter.", "_authorization_check.prepare"),
        |call| async {
            Adapter::given(call)
                .move_to_topic(&Live::argument(call, "event"))
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.handle_message",
        |call| async {
            let (near, event) = (Live::argument(call, "self"), Live::argument(call, "event"));
            near.call::<()>("_accept_update", ()).await?;
            near.function::<()>(
                &format!("{ADAPTER}:apply_root_dm_topic_transfer"),
                (&near, &event),
            )
            .await?;
            let handle = "gateway.platforms.base:BasePlatformAdapter.handle_message";
            near.function::<()>(handle, (&near, &event)).await
        }
    ),
];
