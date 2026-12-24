//! The connections that a client keeps for its next request.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use hyper::client::conn::http1::SendRequest;
use tokio::{
    sync::{OwnedSemaphorePermit, Semaphore},
    time::{Instant, sleep, timeout},
};
use tokio_util::task::AbortOnDropHandle;

use super::{activity::Activity, body::Frames, connect::Target, proxy::Proxy};

/// So long an answer that is read to its end waits until the connection takes the next request.
const READY: Duration = Duration::from_millis(100);

/// Connections with the same key can take each other's requests.
pub(super) type Key = (Target, Option<Proxy>);

/// One open connection. The end of it closes the socket.
#[derive(Debug)]
pub(super) struct Connection {
    pub(super) sender: SendRequest<Frames>,
    pub(super) activity: Arc<Activity>,
    pub(super) runs: AbortOnDropHandle<()>,
}

#[derive(Debug)]
pub(super) struct Pool {
    /// How many requests can run at the same time.
    pub(super) places: Option<Arc<Semaphore>>,
    most_idle: usize,
    idle_for: Option<Duration>,
    idle: Mutex<Idle>,
}

#[derive(Debug, Default)]
struct Idle {
    connections: HashMap<Key, Vec<(Instant, Connection)>>,
    /// A task closes the old ones.
    is_watched: bool,
}

/// A connection that a request uses, and its place in the pool.
#[derive(Debug)]
pub(super) struct Lease {
    pub(super) pool: Arc<Pool>,
    pub(super) key: Key,
    pub(super) connection: Connection,
    pub(super) _place: Option<OwnedSemaphorePermit>,
}

impl Pool {
    pub(super) fn new(
        most: Option<usize>,
        most_idle: Option<usize>,
        idle_for: Option<Duration>,
    ) -> Arc<Self> {
        Arc::new(Self {
            places: most.map(|most| Arc::new(Semaphore::new(most.min(Semaphore::MAX_PERMITS)))),
            most_idle: most_idle.unwrap_or(usize::MAX),
            idle_for,
            idle: Mutex::default(),
        })
    }

    fn idle(&self) -> MutexGuard<'_, Idle> {
        self.idle.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The connection that was used last, if it is still open.
    pub(super) fn take(&self, key: &Key) -> Option<Connection> {
        let mut idle = self.idle();
        let waiting = idle.connections.get_mut(key)?;
        while let Some((since, connection)) = waiting.pop() {
            let is_old = self.idle_for.is_some_and(|limit| since.elapsed() >= limit);
            if !is_old && connection.sender.is_ready() {
                return Some(connection);
            }
        }
        None
    }

    fn keep(self: &Arc<Self>, key: Key, connection: Connection) {
        let mut idle = self.idle();
        if idle.connections.values().map(Vec::len).sum::<usize>() >= self.most_idle {
            return;
        }
        idle.connections
            .entry(key)
            .or_default()
            .push((Instant::now(), connection));
        if let Some(limit) = self.idle_for.filter(|_| !idle.is_watched) {
            idle.is_watched = true;
            let pool = Arc::downgrade(self);
            tokio::spawn(async move {
                loop {
                    sleep(limit).await;
                    let Some(pool) = pool.upgrade() else { return };
                    let mut idle = pool.idle();
                    idle.connections.retain(|_, waiting| {
                        waiting.retain(|(since, connection)| {
                            since.elapsed() < limit && !connection.sender.is_closed()
                        });
                        !waiting.is_empty()
                    });
                    if idle.connections.is_empty() {
                        idle.is_watched = false;
                        return;
                    }
                }
            });
        }
    }

    /// Closes all connections that no request uses.
    pub(super) fn close(&self) {
        self.idle().connections.clear();
    }
}

impl Lease {
    /// The answer is read to its end. The connection waits for the next request, if the server allows it.
    pub(super) async fn give_back(mut self) {
        if self.pool.most_idle > 0
            && let Ok(Ok(())) = timeout(READY, self.connection.sender.ready()).await
        {
            self.pool.keep(self.key, self.connection);
        }
    }
}
