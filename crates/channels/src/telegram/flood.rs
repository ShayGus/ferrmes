//! A typed rate-limit error reserves the whole peer, including its other
//! topics. Keep just the active deadlines, translated between the monotonic
//! clock in memory and UNIX time in the profile's JSON file.

use std::{
    collections::{HashMap, VecDeque},
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};
use tokio::{
    sync::{Mutex as AsyncMutex, OnceCell},
    task::spawn_blocking,
    time::{Instant, sleep_until},
};
use tracing::warn;

use crate::SendError;

use super::api::normalized;

pub(super) const INLINE: Duration = Duration::from_secs(5);
const MAX: Duration = Duration::from_secs(300);

pub(super) struct Traffic {
    path: Option<PathBuf>,
    windows: OnceCell<AsyncMutex<indexmap::IndexMap<String, Instant>>>,
    chats: Mutex<HashMap<String, Arc<AsyncMutex<Chat>>>>,
}

#[derive(Default)]
pub(super) struct Chat {
    next: Option<Instant>,
    cooldown: Option<Instant>,
    last_typing: Option<Instant>,
    last_retrigger: Option<Instant>,
    actions: VecDeque<Instant>,
    pub previews: HashMap<String, String>,
}

impl Chat {
    pub fn busy(&self) -> bool {
        self.next.is_some_and(|time| time > Instant::now())
    }

    pub async fn wait(&self, chat: &str) {
        if let Some(next) = self.next.filter(|_| self.busy()) {
            tracing::debug!(target:super::runtime::LOG,"[Telegram] pacing send for chat {chat} (shared send+edit budget: slot in {:.1}s)",next.saturating_duration_since(Instant::now()).as_secs_f64());
            sleep_until(next).await;
        }
    }

    pub fn reserve(&mut self) {
        self.next = Some(Instant::now() + Duration::from_secs(1));
    }

    /// Telegram counts typing and drafts together. A skipped frame costs
    /// no allowance and the next one supersedes it.
    pub fn action(&mut self) -> Option<Duration> {
        let now = Instant::now();
        while self
            .actions
            .front()
            .is_some_and(|at| now.duration_since(*at) >= Duration::from_secs(30))
        {
            self.actions.pop_front();
        }
        let count = self.actions.len();
        let delay = [(20, INLINE), (40, Duration::from_secs(30))]
            .into_iter()
            .filter_map(|(max, window)| {
                let oldest = *self.actions.get(count.checked_sub(max)?)?;
                window
                    .checked_sub(now.duration_since(oldest))
                    .filter(|d| !d.is_zero())
            })
            .max();
        if delay.is_none() {
            self.actions.push_back(now);
        }
        delay
    }

    pub fn typing(&mut self) -> bool {
        let now = Instant::now();
        if self.busy()
            || self.cooldown.is_some_and(|until| until > now)
            || self
                .last_typing
                .is_some_and(|at| now.duration_since(at) < Duration::from_secs(2))
            || self.action().is_some()
        {
            return false;
        }
        self.last_typing = Some(now);
        true
    }

    pub fn cooldown(&mut self, wait: Duration) {
        self.cooldown = Instant::now().checked_add(wait);
    }

    pub fn retrigger(&mut self, interval: Duration) -> bool {
        let now = Instant::now();
        if self
            .last_retrigger
            .is_some_and(|at| now.duration_since(at) < interval)
        {
            return false;
        }
        self.last_retrigger = Some(now);
        true
    }
}

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0., |d| d.as_secs_f64())
}

fn load(path: &Path) -> io::Result<indexmap::IndexMap<String, Instant>> {
    let bytes = match fs::read(path) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(indexmap::IndexMap::new()),
        other => other?,
    };
    let data: Value =
        serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))?;
    let mut values = indexmap::IndexMap::new();
    let wall = now();
    let at = Instant::now();
    if let Some(entries) = data["until"].as_object() {
        for (chat, value) in entries {
            if let Some(end) = value.as_f64().filter(|&s| s > wall) {
                warn!(
                    "[Telegram] Flood window for chat {chat} carried over from the previous run ({:.0}s left)",
                    (end - wall).min(MAX.as_secs_f64())
                );
                values.insert(
                    chat.clone(),
                    at + Duration::from_secs_f64((end - wall).min(MAX.as_secs_f64())),
                );
            }
        }
    }
    Ok(values)
}

fn save(path: &Path, values: &indexmap::IndexMap<String, f64>) -> io::Result<()> {
    let Some(home) = path.parent() else {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    };
    ferrmes_storage::make_profile_dir(home, Some(home)).map_err(io::Error::other)?;
    crate::atomic::publish(
        path,
        crate::wire_json::utf8(&json!({"until":values}), false).as_bytes(),
        false,
    )
}

pub(super) fn refused(wait: Duration, edit: bool) -> SendError {
    let value = if edit {
        wait.as_secs().to_string()
    } else {
        format!("{:?}", wait.as_secs_f64())
    };
    SendError {
        retry_after: Some(wait),
        ..SendError::new(format!("flood_control:{value}"))
    }
}

impl Traffic {
    pub fn new(home: &Path, token: &str) -> Self {
        let key = token
            .split(':')
            .next()
            .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()));
        Self {
            path: key.map(|id| home.join(format!("telegram_flood_cooldown_{id}.json"))),
            windows: OnceCell::new(),
            chats: Mutex::default(),
        }
    }

    pub fn chat(&self, chat: &str) -> Arc<AsyncMutex<Chat>> {
        let mut chats = self.chats.lock().unwrap_or_else(PoisonError::into_inner);
        if chats.len() >= 512 {
            let now = Instant::now();
            chats.retain(|_, slot| {
                if Arc::strong_count(slot) > 1 {
                    return true;
                }
                let Ok(chat) = slot.try_lock() else {
                    return true;
                };
                chat.busy()
                    || chat.cooldown.is_some_and(|time| time > now)
                    || !chat.previews.is_empty()
                    || chat
                        .actions
                        .back()
                        .is_some_and(|last| now.duration_since(*last) < Duration::from_secs(30))
            });
        }
        chats.entry(normalized(chat)).or_default().clone()
    }

    async fn deadlines(&self) -> &AsyncMutex<indexmap::IndexMap<String, Instant>> {
        self.windows
            .get_or_init(|| async {
                if let Some(path) = self.path.clone() {
                    let window_path = path.display().to_string();
                    match spawn_blocking(move || load(&path)).await {
                        Ok(Ok(entries)) => return AsyncMutex::new(entries),
                        Ok(Err(error)) => {
                            warn!(%error,"[Telegram] Ignoring unreadable flood windows at {window_path}");
                        }
                        Err(error) => warn!("Could not load Telegram flood windows: {error}"),
                    }
                }
                AsyncMutex::default()
            })
            .await
    }

    pub async fn remaining(&self, chat: &str) -> Option<Duration> {
        let mut windows = self.deadlines().await.lock().await;
        let key = normalized(chat);
        let deadline = windows.get(&key)?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            windows.shift_remove(&key);
            return None;
        }
        Some(remaining)
    }

    pub async fn flood(&self, chat: &str, wait: Duration) -> SendError {
        let mut windows = self.deadlines().await.lock().await;
        let at = Instant::now();
        windows.retain(|_, end| *end > at);
        windows.insert(
            normalized(chat),
            at + wait.clamp(Duration::from_secs(1), MAX),
        );
        if let Some(path) = self.path.clone() {
            let wall = now();
            let map = windows
                .iter()
                .map(|(name, end)| (name.clone(), wall + end.duration_since(at).as_secs_f64()))
                .collect();
            let window_path = path.display().to_string();
            match spawn_blocking(move || save(&path, &map)).await {
                Ok(Ok(())) => (),
                Ok(Err(err)) => {
                    warn!(%err,"[Telegram] Failed to persist flood windows to {window_path}");
                }
                Err(err) => warn!("Telegram flood-window worker failed: {err}"),
            }
        }
        refused(wait, false)
    }
}

#[test]
fn hermes_flood_file_preserves_chat_order_and_spacing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cooldown.json");
    save(
        &path,
        &[("99".into(), 123.5), ("1".into(), 124.5)]
            .into_iter()
            .collect(),
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        r#"{"until": {"99": 123.5, "1": 124.5}}"#
    );
}

#[test]
fn hermes_delayed_flood_save_respects_deleted_profile() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("profiles/gone");
    assert!(save(&home.join("windows.json"), &indexmap::IndexMap::new()).is_err());
    assert!(!home.exists());
}
