//! Private topic configuration, the per-connection name cache, and the
//! directory of targets independent of the gateway's active sessions.

mod profile;

use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use serde_json::{Value, json};
use tracing::warn;

use super::{Api, Core, TelegramChannel, api::Form};
use crate::{
    ChatKind, MessageEvent, SendError,
    python::{as_integer, integer, json_str, strip, truth},
};

/// A named destination in Telegram's configured channel directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TelegramTarget {
    pub id: String,
    pub thread_id: String,
    pub name: String,
    pub kind: ChatKind,
}

/// What the owner of the bot allowed with `@BotFather`. `None`: Telegram does not say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TopicAbilities {
    pub has_topics: Option<bool>,
    pub users_may_create: Option<bool>,
}

#[derive(Clone)]
pub(super) struct Chat {
    pub id: String,
    pub topics: Vec<Value>,
}

impl Chat {
    pub fn parse(raw: &Value) -> Vec<Self> {
        match raw {
            Value::Array(entries) => entries
                .iter()
                .filter_map(|entry| {
                    Some(Self {
                        id: json_str(entry.get("chat_id").filter(|v| !v.is_null())?),
                        topics: entry["topics"].as_array()?.clone(),
                    })
                })
                .collect(),
            Value::Object(mapping) => mapping
                .iter()
                .filter_map(|(id, topics)| {
                    Some(Self {
                        id: id.clone(),
                        topics: topics.as_array()?.clone(),
                    })
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    fn named(&self, name: &str) -> Option<&Value> {
        self.topics.iter().find(|entry| entry["name"] == name)
    }
}

#[derive(Default)]
pub(super) struct Catalog {
    pub direct: Vec<Chat>,
    // A service message can supply a name even before a topic is configured.
    cached: Vec<(String, String, i64)>,
}

fn key(name: &str) -> String {
    strip(name.trim_start_matches('#')).to_lowercase()
}

fn directory(direct: &[Chat], groups: &[Chat]) -> Vec<TelegramTarget> {
    let mut found = Vec::new();
    let mut names: HashMap<String, HashSet<&str>> = HashMap::new();
    for (chats, kind) in [(direct, ChatKind::Direct), (groups, ChatKind::Group)] {
        for chat in chats {
            for entry in &chat.topics {
                if truth(&entry["thread_id"]) {
                    let thread = json_str(&entry["thread_id"]);
                    let name = if truth(&entry["name"]) {
                        json_str(&entry["name"])
                    } else {
                        format!("{} / topic {thread}", chat.id)
                    };
                    names.entry(key(&name)).or_default().insert(&chat.id);
                    found.push((&chat.id, thread, name, kind));
                }
            }
        }
    }
    found
        .into_iter()
        .map(|(chat, thread_id, name, kind)| TelegramTarget {
            id: format!("{chat}:{thread_id}"),
            thread_id,
            kind,
            name: if names.get(&key(&name)).is_some_and(|all| all.len() > 1) {
                format!("{chat} / {name}")
            } else {
                name
            },
        })
        .collect()
}

fn id(entry: &Value) -> Option<i64> {
    as_integer(&entry["thread_id"]).filter(|id| *id != 0)
}

impl Catalog {
    pub fn new(direct: Vec<Chat>) -> Self {
        Self {
            direct,
            ..Self::default()
        }
    }

    pub fn remember(&mut self, chat: &str, name: &str, thread: i64, replace: bool) {
        if let Some((_, _, value)) = self
            .cached
            .iter_mut()
            .find(|(c, n, _)| c == chat && n == name)
        {
            if replace {
                *value = thread;
            }
        } else {
            self.cached.push((chat.to_owned(), name.to_owned(), thread));
        }
    }

    fn cached_id(&self, chat: &str, name: &str) -> Option<i64> {
        self.cached
            .iter()
            .find(|(c, n, _)| c == chat && n == name)
            .map(|x| x.2)
    }

    fn lookup(&self, chat: &str, thread: i64) -> Option<Value> {
        let (_, name, _) = self
            .cached
            .iter()
            .find(|(c, _, id)| c == chat && *id == thread)?;
        Some(
            self.direct
                .iter()
                .find(|row| row.id == chat)
                .and_then(|row| row.named(name))
                .cloned()
                .unwrap_or_else(|| json!({"name":name})),
        )
    }

    pub async fn info(&mut self, home: &Path, chat: &str, thread: i64) -> Option<Value> {
        if let Some(value) = self.lookup(chat, thread) {
            return Some(value);
        }
        if let Some(saved) = profile::read(home).await {
            for row in &saved {
                for entry in &row.topics {
                    if let (Some(name), Some(thread)) = (entry["name"].as_str(), id(entry)) {
                        self.remember(&row.id, name, thread, false);
                    }
                }
            }
            self.direct = saved;
        }
        self.lookup(chat, thread)
    }

    fn locate(&mut self, chat: &str, name: &str) -> (usize, usize) {
        let row = self
            .direct
            .iter()
            .position(|row| row.id == chat)
            .unwrap_or_else(|| {
                self.direct.push(Chat {
                    id: chat.to_owned(),
                    topics: Vec::new(),
                });
                self.direct.len() - 1
            });
        let topics = &mut self.direct[row].topics;
        let topic = topics
            .iter()
            .position(|entry| entry["name"] == name)
            .unwrap_or_else(|| {
                topics.push(json!({"name":name}));
                topics.len() - 1
            });
        (row, topic)
    }

    async fn ensure(
        &mut self,
        api: &Api,
        home: &Path,
        chat: &str,
        name: &str,
        force: bool,
    ) -> Option<i64> {
        if !force && let Some(thread) = self.cached_id(chat, name) {
            return Some(thread);
        }
        let (row, topic) = self.locate(chat, name);
        let entry = &self.direct[row].topics[topic];
        if !force && let Some(thread) = id(entry) {
            self.remember(chat, name, thread, true);
            return Some(thread);
        }
        let thread = create(api, chat, name, entry).await?;
        self.remember(chat, name, thread, true);
        self.direct[row].topics[topic]["thread_id"] = json!(thread);
        profile::save(home, chat, name, thread, force).await;
        Some(thread)
    }

    async fn setup(&mut self, api: &Api, home: &Path) {
        if self.direct.is_empty() {
            return;
        }
        let saved = profile::read(home).await.unwrap_or_default();
        for row in 0..self.direct.len() {
            let chat = self.direct[row].id.clone();
            if chat.is_empty() || chat == "0" {
                continue;
            }
            for topic in 0..self.direct[row].topics.len() {
                let entry = &self.direct[row].topics[topic];
                let Some(name) = entry["name"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                else {
                    continue;
                };
                let stored = saved
                    .iter()
                    .rev()
                    .filter(|r| r.id == chat)
                    .flat_map(|r| r.topics.iter().rev())
                    .filter(|v| v["name"] == name)
                    .find_map(id);
                let known = stored
                    .or_else(|| id(entry))
                    .or_else(|| self.cached_id(&chat, &name));
                let thread = if let Some(thread) = known {
                    thread
                } else if let Some(thread) = create(api, &chat, &name, entry).await {
                    thread
                } else {
                    continue;
                };
                self.remember(&chat, &name, thread, true);
                self.direct[row].topics[topic]["thread_id"] = json!(thread);
                if known.is_none() {
                    profile::save(home, &chat, &name, thread, false).await;
                    // Empty topics stay hidden in Telegram's clients.
                    let mut form = Form::chat(&chat);
                    form.set("message_thread_id", thread.to_string());
                    form.set("text", format!("📌 {name}"));
                    if let Err(error) = api.call("sendMessage", &form).await {
                        tracing::debug!("Telegram topic seed failed: {}", error.text);
                    }
                }
            }
        }
    }
}

async fn create(api: &Api, chat: &str, name: &str, options: &Value) -> Option<i64> {
    let mut form = Form::chat(chat);
    form.set("name", name);
    if !options["icon_color"].is_null() {
        form.set("icon_color", json_str(&options["icon_color"]));
    }
    if truth(&options["icon_custom_emoji_id"]) {
        form.set(
            "icon_custom_emoji_id",
            json_str(&options["icon_custom_emoji_id"]),
        );
    }
    match api.call("createForumTopic", &form).await {
        Ok(result) => as_integer(&result["message_thread_id"]).filter(|id| *id != 0),
        Err(error) => {
            if error.has(&["already", "topic_name_duplicate"]) {
                tracing::info!("Telegram topic already exists in chat {chat}");
            } else {
                warn!(
                    "Telegram topic creation failed for chat {chat}: {}",
                    error.text
                );
            }
            None
        }
    }
}

impl Core {
    pub async fn setup_topics(&self, api: &Api) {
        self.topics.lock().await.setup(api, self.cache.home()).await;
    }

    pub async fn bind_topic(&self, event: &mut MessageEvent, created: Option<&str>) {
        let src = &mut event.source;
        if src.chat_kind != ChatKind::Direct {
            return;
        }
        let Some(thread) = src.thread_id.as_deref().and_then(integer) else {
            return;
        };
        let mut catalog = self.topics.lock().await;
        if let Some(entry) = catalog.info(self.cache.home(), &src.chat_id, thread).await {
            src.chat_topic = entry["name"].as_str().map(str::to_owned);
            event.auto_skill = super::settings::skill(&entry);
        }
        if let Some(name) = created.filter(|s| !s.is_empty()) {
            catalog.remember(&src.chat_id, name, thread, false);
            src.chat_topic.get_or_insert_with(|| name.to_owned());
        }
    }
}

impl TelegramChannel {
    /// Topics stay addressable even after pruning the gateway session.
    pub async fn configured_channels(&self) -> Vec<TelegramTarget> {
        directory(
            &self.core.topics.lock().await.direct,
            &self.core.settings.groups,
        )
    }

    /// Asks Telegram what the bot may do with topics in direct chats. `None`: it gave no answer.
    pub async fn topic_abilities(&self) -> Option<TopicAbilities> {
        let api = self.api().ok()?;
        match api.call("getMe", &Form::new()).await {
            Ok(me) => Some(TopicAbilities {
                has_topics: me["has_topics_enabled"].as_bool(),
                users_may_create: me["allows_users_to_create_topics"].as_bool(),
            }),
            Err(error) => {
                tracing::debug!(
                    "Failed to fetch Telegram getMe topic capabilities: {}",
                    error.text
                );
                None
            }
        }
    }

    /// Whether the settings or the service messages of the chat gave the topic its name.
    pub async fn is_named_topic(&self, chat_id: &str, thread_id: &str) -> bool {
        let Some(thread) = integer(thread_id) else {
            return false;
        };
        let mut catalog = self.core.topics.lock().await;
        let home = self.core.cache.home();
        catalog.info(home, chat_id, thread).await.is_some()
    }

    /// Return a named private chat's thread, optionally replacing a stale binding.
    pub async fn ensure_dm_topic(
        &self,
        chat_id: &str,
        name: &str,
        force_create: bool,
    ) -> Option<String> {
        let name = strip(name);
        let chat = integer(chat_id)?.to_string();
        if name.is_empty() {
            return None;
        }
        let api = self.api().ok()?;
        self.core
            .topics
            .lock()
            .await
            .ensure(&api, self.core.cache.home(), &chat, name, force_create)
            .await
            .map(|id| id.to_string())
    }

    /// Create a fresh thread for a session handoff, without updating profile settings.
    pub async fn create_handoff_thread(&self, chat_id: &str, name: &str) -> Option<String> {
        let chat = integer(chat_id)?.to_string();
        let api = self.api().ok()?;
        create(&api, &chat, name, &Value::Null)
            .await
            .map(|id| id.to_string())
    }

    /// Rename a Telegram thread without changing the gateway's configured name.
    ///
    /// # Errors
    /// Returns Telegram's refusal when the topic cannot be edited.
    pub async fn rename_dm_topic(
        &self,
        chat_id: &str,
        thread_id: i64,
        name: &str,
    ) -> Result<(), SendError> {
        let Ok(api) = self.api() else {
            return Ok(());
        };
        let mut form = Form::chat(chat_id);
        form.set("message_thread_id", thread_id.to_string());
        form.set("name", name);
        api.call("editForumTopic", &form)
            .await
            .map(|_| ())
            .map_err(|err| err.delivery(chat_id))
    }
}
