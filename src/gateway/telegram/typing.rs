//! The line "typing…" at the top of the chat. Telegram takes it away after some seconds, so it is sent again and again.

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};

use ferrmes_channels::{Channel as _, Recipient, TelegramChannel};
use tokio::{
    task::JoinHandle,
    time::{sleep, timeout},
};

const PAUSE: Duration = Duration::from_secs(2);
/// A slow answer must not hold up the next one.
const TIME_TO_SEND: Duration = Duration::from_millis(1500);
const TIME_TO_END: Duration = Duration::from_millis(500);

pub(super) struct Typing {
    channel: Arc<TelegramChannel>,
    to: Recipient,
    is_paused: Arc<AtomicBool>,
    task: Mutex<Option<JoinHandle<()>>>,
}

impl Typing {
    pub(super) fn start(channel: Arc<TelegramChannel>, to: Recipient, is_wanted: bool) -> Self {
        let is_paused = Arc::new(AtomicBool::new(false));
        let task = is_wanted.then(|| {
            let (channel, to, is_paused) =
                (Arc::clone(&channel), to.clone(), Arc::clone(&is_paused));
            tokio::spawn(async move {
                loop {
                    if !is_paused.load(Relaxed) {
                        timeout(TIME_TO_SEND, channel.send_typing(&to)).await.ok();
                    }
                    sleep(PAUSE).await;
                }
            })
        });
        Self {
            channel,
            to,
            is_paused,
            task: Mutex::new(task),
        }
    }

    /// While a person decides about a command, nobody types.
    pub(super) fn pause(&self, is_paused: bool) {
        self.is_paused.store(is_paused, Relaxed);
    }

    pub(super) async fn stop(&self) {
        let task = self
            .task
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(task) = task {
            task.abort();
            // A call that is under way ends first, or it would show the line again.
            timeout(TIME_TO_END, task).await.ok();
            self.channel.stop_typing(&self.to).await;
        }
    }
}

impl Drop for Typing {
    fn drop(&mut self) {
        let task = self.task.get_mut().unwrap_or_else(PoisonError::into_inner);
        if let Some(task) = task {
            task.abort();
        }
    }
}
