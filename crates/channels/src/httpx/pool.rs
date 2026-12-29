//! A connection belongs to one request until its entire body has arrived.
//! Dropping the request early also drops its socket, so a partial response
//! can never be mistaken for an answer to a later request.

use http_body_util::Full;
use hyper::{
    Request,
    body::Bytes,
    client::conn::http1::{self, SendRequest},
};
use hyper_util::rt::TokioIo;
use std::{
    collections::VecDeque,
    sync::{Mutex, PoisonError},
    time::Duration,
};
use tokio::time::Instant;
use tokio_util::task::{AbortOnDropHandle, TaskTracker};

use super::{
    HttpError, Receive, Response, Timeouts, decode,
    progress::{Driver, Progress, Stream},
};

pub(super) struct Connection {
    sender: SendRequest<Full<Bytes>>,
    progress: Progress,
    driver: Driver,
    _running: AbortOnDropHandle<()>,
}

impl Connection {
    pub(super) async fn new(io: Stream, tasks: &TaskTracker) -> Result<Self, HttpError> {
        let (progress, measured) = Progress::new(io);
        let (sender, connection) = http1::handshake(TokioIo::new(measured))
            .await
            .map_err(HttpError::local)?;
        let (driver, run) = Driver::new(connection);
        let running = tasks.spawn(async move {
            // Hyper also sends protocol and I/O errors to the pending request.
            if let Err(_closed) = run.await {}
        });
        Ok(Self {
            sender,
            progress,
            driver,
            _running: AbortOnDropHandle::new(running),
        })
    }

    pub(super) async fn send(
        &mut self,
        request: Request<Full<Bytes>>,
        limits: Timeouts,
        receive: Receive,
    ) -> Result<Response, HttpError> {
        self.progress
            .limit(limits, Some(&self.driver), async {
                let head = self
                    .sender
                    .send_request(request)
                    .await
                    .map_err(|error| self.progress.error(&error))?;
                decode::read(head, receive).await
            })
            .await
    }
}

struct Idle {
    origin: String,
    since: Instant,
    connection: Connection,
}

pub(super) struct Pool {
    idle: Mutex<VecDeque<Idle>>,
    max_idle: usize,
    expiry: Duration,
}

impl Pool {
    pub(super) fn new(max_idle: usize, expiry: Duration) -> Self {
        Self {
            idle: Mutex::default(),
            max_idle,
            expiry,
        }
    }
    pub(super) fn take(&self, origin: &str, free: usize) -> Option<Connection> {
        let mut idle = self.idle.lock().unwrap_or_else(PoisonError::into_inner);
        idle.retain(|entry| {
            entry.since.elapsed() < self.expiry && !entry.connection.sender.is_closed()
        });
        let found = idle
            .iter()
            .position(|entry| entry.origin == origin && entry.connection.sender.is_ready());
        let connection = found
            .and_then(|index| idle.remove(index))
            .map(|entry| entry.connection);
        while idle.len() > free {
            idle.pop_front();
        }
        connection
    }

    pub(super) fn put(&self, origin: String, connection: Connection) {
        if self.max_idle == 0 || self.expiry.is_zero() || connection.sender.is_closed() {
            return;
        }
        let mut idle = self.idle.lock().unwrap_or_else(PoisonError::into_inner);
        if idle.len() >= self.max_idle {
            idle.pop_front();
        }
        idle.push_back(Idle {
            origin,
            connection,
            since: Instant::now(),
        });
    }

    pub(super) fn clear(&self) {
        self.idle
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}
