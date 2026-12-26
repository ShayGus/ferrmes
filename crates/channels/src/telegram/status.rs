//! A short description belongs to the operator. Only replace a captured
//! description, and restore it once the optional indicator is turned off.

use std::{
    collections::{BTreeSet, HashMap},
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError, Weak,
        atomic::{AtomicBool, Ordering},
    },
};

use super::runtime::LOG;
use indexmap::IndexMap;
use serde_json::{Value, json};
use tokio::{fs, sync::Mutex as AsyncMutex, task::spawn_blocking};
use tracing::{debug, info};

use crate::{Channel, MessageEvent, Recipient, SendResult, text::first_characters};

use super::{Api, TelegramChannel, api::Form};

const LIMIT: usize = 2000;
type Key = (String, String);

#[derive(Default)]
pub(super) struct Statuses {
    locks: Mutex<HashMap<Key, Weak<AsyncMutex<()>>>>,
    messages: Mutex<IndexMap<Key, String>>,
}

impl Statuses {
    fn lock(&self, key: &Key) -> Arc<AsyncMutex<()>> {
        let mut locks = self.locks.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(lock) = locks.get(key).and_then(Weak::upgrade) {
            return lock;
        }
        if locks.len() >= LIMIT {
            locks.retain(|_, lock| lock.strong_count() > 0);
        }
        let lock = Arc::new(AsyncMutex::new(()));
        locks.insert(key.clone(), Arc::downgrade(&lock));
        lock
    }

    fn remember(&self, key: Key, message: &str) {
        let mut cache = self.messages.lock().unwrap_or_else(PoisonError::into_inner);
        if cache.len() >= LIMIT {
            drop(cache.drain(..LIMIT / 2));
        }
        cache.insert(key, message.to_owned());
    }
}

impl TelegramChannel {
    /// Update the last status for this key. If Telegram cannot edit that
    /// message, start a new one and remember its id for the next update.
    ///
    /// # Errors
    /// Returns the send error when the replacement cannot be delivered.
    pub async fn send_or_update_status(
        &self,
        to: &Recipient,
        status_key: &str,
        content: &str,
    ) -> SendResult {
        let statuses = &self.core.statuses;
        let key = (to.chat_id.clone(), status_key.to_owned());
        let lock = statuses.lock(&key);
        let _guard = lock.lock().await;
        let previous = statuses
            .messages
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
            .cloned();
        if let Some(id) = previous {
            let result = self.edit_in_topic(to, &id, content, true).await;
            let mut cache = statuses
                .messages
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Ok(sent) = result {
                if let Some(next) = sent.message_id.as_ref()
                    && let Some(entry) = cache.get_mut(&key)
                    && entry == &id
                {
                    entry.clone_from(next);
                }
                return Ok(sent);
            }
            cache.shift_remove(&key);
        }
        let result = self.send(to, content).await?;
        if let Some(id) = &result.message_id {
            statuses.remember(key, id);
        }
        Ok(result)
    }

    pub(super) async fn react(&self, event: &MessageEvent, emoji: Option<&str>) {
        if !self.core.settings.reactions || event.source.chat_id.is_empty() {
            return;
        }
        let (Ok(api), Ok(id)) = (self.api(), event.message_id.parse::<i64>()) else {
            return;
        };
        let mut form = Form::chat(&event.source.chat_id);
        form.set("message_id", id.to_string());
        if let Some(emoji) = emoji {
            form.set_json("reaction", &json!([{"emoji":emoji,"type":"emoji"}]));
        }
        if let Err(err) = api.call("setMessageReaction", &form).await {
            debug!(
                "Telegram could not update the processing reaction: {}",
                err.text
            );
        }
    }
}

#[derive(Clone)]
pub(super) struct Indicator {
    pub enabled: bool,
    pub online: String,
    pub offline: String,
}

pub(super) struct Description {
    file: PathBuf,
    owner: String,
    options: Indicator,
    saved: AtomicBool,
}

fn persist(file: &Path, entries: &Value) -> io::Result<()> {
    let home = file.parent().ok_or(io::ErrorKind::InvalidInput)?;
    ferrmes_storage::make_profile_dir(home, Some(home)).map_err(io::Error::other)?;
    crate::atomic::publish(file, &serde_json::to_vec_pretty(entries)?, false)
}

async fn read(file: &Path) -> Value {
    // Hermes treats an unreadable or non-object sidecar as an empty map.
    let Ok(bytes) = fs::read(file).await else {
        return json!({});
    };
    match serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)) {
        Ok(obj @ Value::Object(_)) => obj,
        _ => json!({}),
    }
}

async fn write_description(api: &Api, text: &str) -> Result<(), super::api::Error> {
    let mut form = Form::new();
    form.set("short_description", first_characters(text, 120));
    api.call("setMyShortDescription", &form).await.map(|_| ())
}

impl Description {
    pub fn new(home: &Path, id: u64, options: Indicator) -> Self {
        Self {
            file: home.join("telegram_status_description.json"),
            owner: id.to_string(),
            options,
            saved: AtomicBool::default(),
        }
    }

    async fn save(&self, data: Value) -> bool {
        let file = self.file.clone();
        if let Err(error) = spawn_blocking(move || persist(&file, &data))
            .await
            .map_err(io::Error::other)
            .and_then(std::convert::identity)
        {
            debug!(target:LOG,"[Telegram] Bot short description capture/restore failed: {error}");
            return false;
        }
        true
    }

    pub async fn update(&self, api: &Api, online: bool) {
        let options = &self.options;
        if !online && (!options.enabled || !self.saved.swap(false, Ordering::AcqRel)) {
            return;
        }
        let mut data = read(&self.file).await;
        let item = &data[&self.owner];
        if !options.enabled && !item.is_object() {
            return;
        }
        let live = match api.call("getMyShortDescription", &Form::new()).await {
            Ok(live) => live,
            Err(error) => {
                debug!(target:LOG,"[Telegram] Bot short description capture/restore failed: {}",error.text);
                return;
            }
        };
        let live = live["short_description"].as_str().unwrap_or_default();
        let mut written: BTreeSet<_> = item["written"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let on = first_characters(&options.online, 120);
        let off = first_characters(&options.offline, 120);
        written.extend([on, off]);
        if !options.enabled {
            if written.contains(live)
                && let Some(original) = item["original"].as_str()
            {
                if let Err(error) = write_description(api, original).await {
                    debug!(target:LOG,"[Telegram] Bot short description capture/restore failed: {}",error.text);
                    return;
                }
                info!(target:LOG,"[Telegram] status_indicator is off: restored the bot's own short description");
            }
            if let Some(map) = data.as_object_mut() {
                map.shift_remove(&self.owner);
            }
            let _saved = self.save(data).await;
            return;
        }
        let ours = written.contains(live);
        let labels = json!(written);
        let entry = &mut data[&self.owner];
        if !entry.is_object() {
            *entry = json!({});
        }
        if !ours {
            entry["original"] = json!(live);
        }
        entry["written"] = labels;
        if self.save(data).await {
            self.saved.store(true, Ordering::Release);
            let label = if online { on } else { off };
            match write_description(api, label).await {
                Ok(()) => {
                    info!(target:LOG,"[Telegram] Set bot status indicator to {}",crate::python::str_repr(label));
                }
                Err(error) => {
                    debug!(target:LOG,"[Telegram] Failed to set bot status indicator to {}: {}",crate::python::str_repr(label),error.text);
                }
            }
        }
    }
}
