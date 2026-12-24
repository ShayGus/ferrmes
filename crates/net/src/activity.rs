//! What happens to a request right now, to know which time limit counts.

use std::{
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use tokio::{
    sync::Notify,
    time::{Instant, sleep_until},
};

use super::error::ErrorKind;

/// The way of one request, from its begin to the head of its answer. The connector and the body of the request tell it.
#[derive(Debug)]
pub(super) struct Activity {
    step: Mutex<Step>,
    changed: Notify,
    /// The request has a connection of its own, and not one that another request used before.
    is_new: AtomicBool,
    has_body: bool,
}

#[derive(Clone, Copy, Debug)]
enum Step {
    /// The connection is not open yet. It has a time limit of its own.
    Connects,
    /// The connection does not take the next piece of the body since then.
    Writes(Instant),
    /// The body has no next piece yet.
    Waits,
    /// All of the request is out since then, and the head of the answer is not here.
    Reads(Instant),
}

impl Activity {
    pub(super) fn new(has_body: bool) -> Arc<Self> {
        let new = Self {
            step: Mutex::new(Step::Connects),
            changed: Notify::new(),
            is_new: AtomicBool::new(false),
            has_body,
        };
        new.starts();
        Arc::new(new)
    }

    fn step(&self) -> MutexGuard<'_, Step> {
        self.step.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn goes_to(&self, step: Step) {
        *self.step() = step;
        self.changed.notify_one();
    }

    fn starts(&self) {
        let now = Instant::now();
        self.goes_to(if self.has_body {
            Step::Writes(now)
        } else {
            Step::Reads(now)
        });
    }

    pub(super) fn connects(&self) {
        self.is_new.store(true, Ordering::Relaxed);
        self.goes_to(Step::Connects);
    }

    pub(super) fn is_connected(&self) {
        // The request may have found another connection in the meantime.
        if matches!(*self.step(), Step::Connects) {
            self.starts();
        }
    }

    pub(super) fn is_new(&self) -> bool {
        self.is_new.load(Ordering::Relaxed)
    }

    /// The connection has room for the next piece of the body, and gets it.
    pub(super) fn writes(&self) {
        self.goes_to(Step::Writes(Instant::now()));
    }

    /// The connection has room, but the body has no piece.
    pub(super) fn waits(&self) {
        self.goes_to(Step::Waits);
    }

    /// The connection has the last piece.
    pub(super) fn is_sent(&self) {
        self.goes_to(Step::Reads(Instant::now()));
    }

    /// Ends when the server takes no bytes for longer than `write`, or gives no answer for longer than `read`.
    pub(super) async fn stops(&self, read: Option<Duration>, write: Option<Duration>) -> ErrorKind {
        loop {
            let next = match *self.step() {
                Step::Connects | Step::Waits => None,
                Step::Writes(since) => write.map(|limit| (since + limit, ErrorKind::WriteTimeout)),
                Step::Reads(since) => read.map(|limit| (since + limit, ErrorKind::ReadTimeout)),
            };
            let Some((at, kind)) = next else {
                self.changed.notified().await;
                continue;
            };
            if at <= Instant::now() {
                return kind;
            }
            tokio::select! {
                () = sleep_until(at) => {}
                () = self.changed.notified() => {}
            }
        }
    }
}
