//! The line "typing…" at the top of the chat. The chat app takes it away after some seconds, so it is sent again and again.

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};

use ferrmes_channels::Recipient;
use tokio::{
    task::JoinHandle,
    time::{sleep, timeout},
};

use super::connection::Connection;

const PAUSE: Duration = Duration::from_secs(2);
/// A slow answer must not hold up the next one.
const TIME_TO_SEND: Duration = Duration::from_millis(1500);
const TIME_TO_END: Duration = Duration::from_millis(500);

pub(super) struct Typing {
    channel: Arc<Connection>,
    to: Recipient,
    is_paused: Arc<AtomicBool>,
    task: Mutex<Option<JoinHandle<()>>>,
}

impl Typing {
    pub(super) fn start(channel: Arc<Connection>, to: Recipient, is_wanted: bool) -> Self {
        let to = channel.typing_place(to);
        let is_paused = Arc::new(AtomicBool::new(false));
        let task = is_wanted.then(|| {
            let (channel, to, is_paused) =
                (Arc::clone(&channel), to.clone(), Arc::clone(&is_paused));
            tokio::spawn(async move {
                loop {
                    if !is_paused.load(Relaxed) && !channel.is_typing_paused(&to.chat_id) {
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

    /// Sends the first typing/read-receipt tick before starting the refresh loop, so a fast reply
    /// cannot abort the initial tick mid-flight.
    pub(super) async fn start_after_first(
        channel: Arc<Connection>,
        to: Recipient,
        is_wanted: bool,
    ) -> Self {
        let to = channel.typing_place(to);
        let is_paused = Arc::new(AtomicBool::new(false));
        if is_wanted {
            timeout(TIME_TO_SEND, channel.send_typing(&to)).await.ok();
        }
        let task = is_wanted.then(|| {
            let (channel, to, is_paused) =
                (Arc::clone(&channel), to.clone(), Arc::clone(&is_paused));
            tokio::spawn(async move {
                loop {
                    sleep(PAUSE).await;
                    if !is_paused.load(Relaxed) && !channel.is_typing_paused(&to.chat_id) {
                        timeout(TIME_TO_SEND, channel.send_typing(&to)).await.ok();
                    }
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

    /// Nobody types any more in this turn.
    pub(super) fn pause(&self) {
        self.is_paused.store(true, Relaxed);
    }

    /// While a person decides about a command, nobody types in the chat.
    pub(super) fn wait_for_a_yes(&self) {
        self.channel.pause_typing(&self.to.chat_id);
    }

    /// Returns false if the line had already stopped or was never there. A chat app that keeps the line until it is taken
    /// away can miss one call, so there are more (`_stop_typing_refresh`).
    pub(super) async fn stop(&self) -> bool {
        let task = self
            .task
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let Some(task) = task else {
            return false;
        };
        task.abort();
        // A call that is under way ends first, or it would show the line again.
        timeout(TIME_TO_END, task).await.ok();
        self.channel.resume_typing(&self.to.chat_id);
        self.channel.stop_typing(&self.to).await;
        self.channel.set_doing(&self.to.chat_id, None);
        self.clear(2).await;
        true
    }

    /// Stops the line behind the marks of the message, as for a message that no relay brought
    /// (`_process_message_in_task`).
    pub(super) async fn finish(&self) {
        if !self.stop().await {
            self.clear(2).await;
        }
        self.clear(1).await;
    }

    async fn clear(&self, times: usize) {
        for _ in 0..times {
            self.channel.stop_typing(&self.to).await;
        }
    }
}

impl Drop for Typing {
    fn drop(&mut self) {
        let task = self.task.get_mut().unwrap_or_else(PoisonError::into_inner);
        if let Some(task) = task {
            task.abort();
            self.channel.resume_typing(&self.to.chat_id);
        }
    }
}
