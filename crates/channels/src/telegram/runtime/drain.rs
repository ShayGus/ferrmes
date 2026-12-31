//! A gateway restart pauses the producer first. Existing handlers, delayed
//! batches, the send client and the bot lease remain live until disconnect.

use tokio::sync::oneshot;

use super::{
    CancellationToken, ConnectError, Duration, Fetched, JoinSet, Link, Ordering, Poller,
    TelegramChannel, clear, fatal, timeout,
};

pub(super) struct Polling {
    fence: CancellationToken,
    task: JoinSet<Poller>,
    parked: Option<Poller>,
}

impl Polling {
    pub fn begin(poller: Poller) -> Self {
        let fence = poller.stop.clone();
        let mut task = JoinSet::new();
        task.spawn(poller.run());
        Self {
            fence,
            task,
            parked: None,
        }
    }

    pub async fn pause(&mut self) -> Result<(), ConnectError> {
        self.fence.cancel();
        if let Some(result) = self.task.join_next().await {
            self.parked = Some(result.map_err(|e| {
                ConnectError::Connection(format!("Telegram polling task stopped: {e}"))
            })?);
        }
        Ok(())
    }

    async fn settle(&mut self) -> Result<(), ConnectError> {
        self.pause().await?;
        let Some(poller) = self.parked.as_ref() else {
            return Err(changed());
        };
        // The marker is behind every update fetched by the completed
        // poll. Its acknowledgement also waits for buffered batch timers.
        let (barrier, complete) = oneshot::channel();
        poller
            .queue
            .send(Fetched::Settle(barrier))
            .map_err(|_| changed())?;
        let settled = timeout(Duration::from_secs(30), complete)
            .await
            .map_err(|_| {
                ConnectError::Connection("Telegram restart settlement timed out".to_owned())
            })?
            .map_err(|_| changed())?;
        if !settled || poller.shutdown.is_cancelled() {
            return Err(changed());
        }
        if poller.core.inbox.pending() {
            return Err(ConnectError::Connection(
                "Telegram still holds unadmitted input after settlement".to_owned(),
            ));
        }
        Ok(())
    }

    async fn resume(&mut self) -> Result<(), ConnectError> {
        let Some(parked) = self.parked.as_ref() else {
            return Ok(());
        };
        if parked.shutdown.is_cancelled() {
            return Ok(());
        }
        if clear(&parked.api, false).await.is_err() {
            let reason =
                "Telegram polling could not resume; recovering without restarting the gateway";
            parked.shutdown.cancel();
            parked.live.send_replace(Link::Offline);
            parked
                .core
                .gateway
                .notify_fatal_error(fatal("telegram_network_error", reason, true));
            return Err(fatal("telegram_network_error", reason, true));
        }
        if let Some(mut poller) = self.parked.take() {
            poller.stop = poller.shutdown.child_token();
            poller.recovery.pause();
            poller.begin_generation();
            poller.core.degraded.store(true, Ordering::Release);
            self.fence = poller.stop.clone();
            self.task.spawn(poller.run());
        }
        Ok(())
    }
}

fn changed() -> ConnectError {
    ConnectError::Connection("Telegram adapter changed during restart settlement".to_owned())
}

impl TelegramChannel {
    /// Stop long polling before the gateway removes its inbound handler.
    /// Repeated stops are harmless. Webhook delivery is unaffected.
    ///
    /// # Errors
    /// Returns an error if the polling task failed during shutdown.
    pub async fn stop_inbound(&self) -> Result<(), ConnectError> {
        let mut active = self.running.lock().await;
        if let Some(source) = active.as_mut().and_then(|running| running.polling.as_mut()) {
            source.pause().await?;
        }
        Ok(())
    }

    /// Wait for work already fetched from Telegram. A false result means
    /// polling is unavailable or already stopped. On success the caller
    /// can disconnect or resume the same session.
    ///
    /// # Errors
    /// Returns a settlement error if delivery is still pending. Polling
    /// resumes automatically after a failed settlement.
    pub async fn settle_inbound_for_restart(&self) -> Result<bool, ConnectError> {
        let mut active = self.running.lock().await;
        let Some(running) = active.as_mut() else {
            return Ok(false);
        };
        let Some(source) = running.polling.as_mut() else {
            return Ok(true);
        };
        if source.fence.is_cancelled() || self.core.degraded.load(Ordering::Acquire) {
            return Ok(false);
        }
        if let Err(error) = source.settle().await {
            source.resume().await?;
            return Err(error);
        }
        Ok(true)
    }

    /// Resume long polling after a deferred restart. No pending update
    /// may be discarded during resumption.
    ///
    /// # Errors
    /// A failed restart requires the gateway to rebuild the connection.
    pub async fn resume_inbound_after_restart(&self) -> Result<(), ConnectError> {
        let mut active = self.running.lock().await;
        if let Some(source) = active.as_mut().and_then(|running| running.polling.as_mut()) {
            source.resume().await?;
        }
        Ok(())
    }
}
