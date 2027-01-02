use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;

use crate::{
    Channel, ChatInfo, ChatKind, ConnectError, Connected, Gateway, Platform, Recipient, SendError,
    SendResult,
};

/// The connection of a bot whose settings have a mistake. Its first try to connect says so.
pub struct UnusableChannel {
    platform: Platform,
    gateway: Arc<dyn Gateway>,
    error: Mutex<Option<ConnectError>>,
}

impl UnusableChannel {
    #[must_use]
    pub fn new(platform: Platform, gateway: Arc<dyn Gateway>, error: ConnectError) -> Self {
        Self {
            platform,
            gateway,
            error: Mutex::new(Some(error)),
        }
    }
}

#[async_trait]
impl Channel for UnusableChannel {
    fn platform(&self) -> Platform {
        self.platform
    }

    fn gateway(&self) -> &dyn Gateway {
        &*self.gateway
    }

    async fn connect(&self, _is_reconnect: bool) -> Result<Connected, ConnectError> {
        let mut error = self.error.lock().unwrap_or_else(PoisonError::into_inner);
        let error = error.take();
        Err(error.unwrap_or_else(|| ConnectError::Connection("Not connected".to_owned())))
    }

    async fn disconnect(&self) {}

    async fn send(&self, _to: &Recipient, _text: &str) -> SendResult {
        Err(SendError::new("Not connected"))
    }

    async fn chat_info(&self, chat_id: &str) -> ChatInfo {
        ChatInfo::new(chat_id, ChatKind::Direct)
    }
}
