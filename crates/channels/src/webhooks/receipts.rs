//! Non-durable routes persist their replay guard before triggering an effect.
//! Serialize the memory update and disk publication as one claim, including
//! matching releases after retryable failures. See `webhook_replay.py`.

use super::{LOG, Route, signature::Identity};
use crate::{web_client::json::parse, wire_json};
use indexmap::IndexMap;
use serde_json::{Map, Value};
use std::{
    io::{self, Write as _},
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
};
use tokio::{fs, sync::Mutex, task::spawn_blocking};
use tracing::{error, info, warn};

const FILE: &str = "webhook_replay_receipts.json";
const REPLAY: &str = "gateway.platforms.webhook_replay";
const MAX: usize = 4096;
pub(super) const TTL: f64 = 3600.0;
static LEDGERS: Mutex<()> = Mutex::const_new(());

#[derive(Default)]
pub(super) struct Receipts {
    seen: IndexMap<(String, String, String), f64>,
    prune_at: f64,
}

fn key(name: &str, id: &str) -> String {
    format!("{}:{name}:{id}", name.chars().count())
}

impl Route {
    fn memory_key(&self, id: &str) -> (String, String, String) {
        (
            self.profile.as_deref().unwrap_or("default").to_owned(),
            self.name.clone(),
            id.to_owned(),
        )
    }
}

async fn read(path: &Path) -> Result<IndexMap<String, f64>, ()> {
    let contents = match fs::read_to_string(path).await {
        Ok(data) => data,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(IndexMap::new()),
        Err(e) => {
            warn!(target:REPLAY,"[webhook] Replay receipt ledger {} is unreadable: {e}",path.display());
            return Err(());
        }
    };
    let values=parse(contents.strip_prefix('\u{feff}').unwrap_or(&contents)).map_err(|error|{
        warn!(target:REPLAY,"[webhook] Replay receipt ledger {} is unreadable: {error}",path.display());
    })?;
    let Value::Object(items) = values else {
        warn!(target:REPLAY,"[webhook] Replay receipt ledger {} is not a JSON object",path.display());
        return Err(());
    };
    let mut ledger = IndexMap::new();
    for (id, value) in items {
        let Some(timestamp) = value.as_f64() else {
            warn!(target:REPLAY,"[webhook] Replay receipt ledger {} has non-numeric timestamp",path.display());
            return Err(());
        };
        if !timestamp.is_finite() {
            warn!(target:REPLAY,"[webhook] Replay receipt ledger {} has non-finite timestamp",path.display());
            return Err(());
        }
        ledger.insert(id, timestamp);
    }
    Ok(ledger)
}

pub(super) fn publish(path: &Path, data: &str) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("invalid ledger path"))?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary
        .as_file()
        .set_permissions(std::fs::Permissions::from_mode(0o600))?;
    temporary.write_all(data.as_bytes())?;
    temporary.as_file().sync_all()?;
    temporary.persist(path)?;
    Ok(())
}

async fn save(
    path: PathBuf,
    ledger: IndexMap<String, f64>,
    lock: tokio::sync::MutexGuard<'static, ()>,
) -> Result<(), ()> {
    spawn_blocking(move || {
        // A disconnected client can cancel the request but cannot cancel
        // a blocking rename. Serialize until publication really finishes.
        let _lock = lock;
        let object: Map<_, _> = ledger
            .into_iter()
            .map(|(key, at)| (key, Value::from(at)))
            .collect();
        publish(&path, &wire_json::utf8(&Value::Object(object), false))
    })
    .await
    .map_err(|_| ())?
    .map_err(|_| ())
}

async fn claim(route: &Route, id: &str, now: f64) -> Result<(bool, f64), ()> {
    let lock = LEDGERS.lock().await;
    let path = route.home.join(FILE);
    let mut ledger = read(&path).await?;
    ledger.retain(|_, at| now - *at < TTL);
    let key = key(&route.name, id);
    if let Some(&at) = ledger.get(&key) {
        return Ok((false, at));
    }
    ledger.insert(key, now);
    if ledger.len() > MAX {
        ledger.sort_by(|_, a, _, b| a.total_cmp(b));
        ledger.drain(..ledger.len() - MAX);
    }
    save(path, ledger, lock).await?;
    Ok((true, now))
}

async fn forget(route: &Route, ids: &[String]) -> Result<(), ()> {
    let lock = LEDGERS.lock().await;
    let path = route.home.join(FILE);
    let mut ledger = read(&path).await?;
    let before = ledger.len();
    for id in ids {
        ledger.shift_remove(&key(&route.name, id));
    }
    if ledger.len() != before {
        save(path, ledger, lock).await?;
    }
    Ok(())
}

impl Receipts {
    pub(super) async fn take(
        &mut self,
        route: &Route,
        identity: &Identity,
        now: f64,
        rate: usize,
    ) -> Result<bool, ()> {
        let id = &identity.id;
        let name = &route.name;
        let entry = route.memory_key(id);
        if self.seen.get(&entry).is_some_and(|t| now - t < TTL) {
            info!(target:LOG,"[webhook] Skipping duplicate delivery {id} on route {name}");
            return Ok(false);
        }
        let (fresh, at) = claim(route, id, now).await.inspect_err(|()| {
            error!(target:LOG,"[webhook] Could not persist the replay receipt for route {name}");
        })?;
        self.seen.insert(entry, at);
        if self.seen.len() > rate.saturating_mul(2).max(128) && now >= self.prune_at {
            self.seen.retain(|_, t| now - *t <= TTL);
            self.prune_at = now + 60.0;
        }
        if !fresh {
            info!(target:LOG,"[webhook] Skipping delivery {id} on route {name}: receipt from before a restart");
        }
        Ok(fresh)
    }

    pub(super) async fn release(&mut self, route: &Route, ids: &[String]) {
        if forget(route, ids).await.is_err() {
            error!(target:LOG,"[webhook] Could not release replay receipts on route {}",route.name);
        }
        for id in ids {
            self.seen.shift_remove(&route.memory_key(id));
        }
    }
}
