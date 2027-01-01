use tokio_util::{
    sync::{CancellationToken, WaitForCancellationFuture},
    task::{TaskTracker, task_tracker::TaskTrackerToken},
};

/// The gateway work that waits to send through one connection (`_background_tasks` of an adapter in
/// `gateway/platforms/base.py` of Hermes Agent v1.0.8).
///
/// A turn outlives the connection that its message came from, and only this wait ends with the connection.
#[derive(Debug, Default)]
pub struct Waiters {
    ended: CancellationToken,
    running: TaskTracker,
}

impl Waiters {
    /// Counts one piece of work until the token is dropped. [`Self::end`] waits for it.
    pub fn token(&self) -> TaskTrackerToken {
        self.running.token()
    }

    /// Ends the wait of everything that waits now, and returns when each one let go
    /// (`cancel_background_tasks`).
    pub async fn end(&self) {
        self.ended.cancel();
        self.running.close();
        self.running.wait().await;
    }

    #[must_use]
    pub fn have_ended(&self) -> bool {
        self.ended.is_cancelled()
    }

    /// Resolves when [`Self::end`] starts.
    pub fn ended(&self) -> WaitForCancellationFuture<'_> {
        self.ended.cancelled()
    }
}
