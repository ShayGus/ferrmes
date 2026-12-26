//! The library calls its synchronous admission hook before each connection.
//! The device event loop resolves the Web build asynchronously and publishes
//! it to the library before letting that same connection proceed.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tokio::sync::Notify;
use whatsapp_rust::{ConnectAdmission, prelude::Client, wacore::store::commands::DeviceCommand};

#[derive(Default)]
pub(super) struct Gate {
    pending: AtomicBool,
    wake: Notify,
}

impl ConnectAdmission for Gate {
    fn delay(&self) -> Duration {
        self.pending.store(true, Ordering::Release);
        self.wake.notify_one();
        self.recheck()
    }

    fn recheck(&self) -> Duration {
        if self.pending.load(Ordering::Acquire) {
            Duration::from_millis(25)
        } else {
            Duration::ZERO
        }
    }
}

impl Gate {
    pub async fn requested(&self) {
        while !self.pending.load(Ordering::Acquire) {
            self.wake.notified().await;
        }
    }

    pub async fn publish(&self, client: &Client, [a, b, c]: [u32; 3]) {
        client
            .persistence_manager()
            .process_command(DeviceCommand::SetAppVersion((a, b, c)))
            .await;
        self.pending.store(false, Ordering::Release);
    }
}
