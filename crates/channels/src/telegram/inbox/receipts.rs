//! Update claims suppress simultaneous redelivery. Only a completed Telegram
//! handler can promote a claim to a durable, per-bot receipt.

use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use indexmap::IndexMap;
use serde_json::{Value, json};
use tokio::{
    sync::mpsc,
    task::{JoinSet, spawn_blocking},
};
use tracing::warn;

use crate::wire_json;

const LOG: &str = "plugins.platforms.telegram.update_admission";
const LIMIT: usize = 4096;
const TTL: f64 = 86_400.;

#[derive(Default)]
struct Entries {
    seen: IndexMap<i64, f64>,
    pending: HashSet<i64>,
}

#[derive(Clone)]
pub(super) struct Receipts {
    entries: Arc<Mutex<Entries>>,
    dirty: mpsc::Sender<()>,
}

pub(super) struct Claim {
    id: i64,
    receipts: Receipts,
}

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0., |d| d.as_secs_f64())
}

fn read(path: &Path) -> io::Result<Entries> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Entries::default()),
        Err(err) => return Err(err),
    };
    let payload: Value =
        serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))?;
    let cutoff = now() - TTL;
    let mut entries = payload["update_ids"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(key, stamp)| {
            Some((
                key.parse::<i64>().ok()?,
                stamp.as_f64().filter(|&ts| ts > cutoff)?,
            ))
        })
        .collect::<Vec<_>>();
    entries.sort_by(|(a, t), (b, u)| {
        t.total_cmp(u)
            .then_with(|| a.to_string().cmp(&b.to_string()))
    });
    let extra = entries.len().saturating_sub(LIMIT);
    let seen = entries.into_iter().skip(extra).collect();
    Ok(Entries {
        seen,
        ..Entries::default()
    })
}

fn write(path: &Path, mut data: IndexMap<i64, f64>) -> io::Result<()> {
    let cutoff = now() - TTL;
    data.retain(|_, stamp| *stamp > cutoff);
    let Some(home) = path.parent() else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    ferrmes_storage::make_profile_dir(home, Some(home)).map_err(io::Error::other)?;
    let ids = data
        .into_iter()
        .map(|(id, time)| (id.to_string(), json!(time)))
        .collect::<serde_json::Map<_, _>>();
    crate::atomic::publish(
        path,
        wire_json::utf8(&json!({"update_ids":ids}), false).as_bytes(),
        false,
    )
}

async fn flush(path: PathBuf, entries: Arc<Mutex<Entries>>, mut dirty: mpsc::Receiver<()>) {
    while dirty.recv().await.is_some() {
        let snapshot = entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .seen
            .clone();
        let file = path.clone();
        if !matches!(
            spawn_blocking(move || write(&file, snapshot)).await,
            Ok(Ok(()))
        ) {
            warn!(target:LOG,"[Telegram] Failed to persist update receipts to {}",path.display());
        }
    }
}

#[derive(Default)]
pub(super) struct Cache(tokio::sync::Mutex<std::collections::HashMap<u64, Arc<Mutex<Entries>>>>);

impl Cache {
    pub async fn open(&self, home: &Path, bot: u64, jobs: &mut JoinSet<()>) -> Receipts {
        let path = home.join(format!("telegram_update_receipts_{bot}.json"));
        let mut cache = self.0.lock().await;
        let entries = if let Some(entries) = cache.get(&bot) {
            Arc::clone(entries)
        } else {
            let input = path.clone();
            let data = match spawn_blocking(move || read(&input)).await {
                Ok(Ok(entries)) => entries,
                Ok(Err(_)) | Err(_) => {
                    warn!(target:LOG,"[Telegram] Ignoring unreadable update receipts at {}",path.display());
                    Entries::default()
                }
            };
            let entries = Arc::new(Mutex::new(data));
            cache.insert(bot, Arc::clone(&entries));
            entries
        };
        let (dirty, changes) = mpsc::channel(1);
        jobs.spawn(flush(path, Arc::clone(&entries), changes));
        Receipts { entries, dirty }
    }
}
impl Receipts {
    pub fn claim(&self, id: i64) -> Option<Claim> {
        let mut state = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        if state.seen.contains_key(&id) || !state.pending.insert(id) {
            return None;
        }
        Some(Claim {
            id,
            receipts: self.clone(),
        })
    }
}

impl Claim {
    pub fn complete(self) {
        let mut state = self
            .receipts
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if state.seen.len() >= LIMIT {
            state.seen.shift_remove_index(0);
        }
        state.seen.insert(self.id, now());
        // Full means a flush including this entry is already queued.
        if let Err(mpsc::error::TrySendError::Closed(())) = self.receipts.dirty.try_send(()) {
            warn!("Telegram receipt writer closed unexpectedly");
        }
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        self.receipts
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pending
            .remove(&self.id);
    }
}

#[tokio::test]
async fn hermes_receipt_failures_report_the_bot_file() {
    use crate::testing::Log;
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("telegram_update_receipts_12.json");
    fs::create_dir(&path).unwrap();
    Log::start();
    let mut jobs = JoinSet::new();
    let receipts = Cache::default().open(home.path(), 12, &mut jobs).await;
    receipts.claim(1).unwrap().complete();
    drop(receipts);
    jobs.join_next().await.unwrap().unwrap();
    let lines = Log::lines();
    for message in [
        "Ignoring unreadable update receipts at",
        "Failed to persist update receipts to",
    ] {
        assert!(
            lines.contains(&format!(
                "WARNING plugins.platforms.telegram.update_admission: [Telegram] {message} {}",
                path.display()
            )),
            "{lines:?}"
        );
    }
}
