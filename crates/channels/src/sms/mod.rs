//! SMS with Twilio.

mod settings;
mod signature;
mod twilio;
mod web_hook;

#[cfg(test)]
mod tests;

use std::{any::Any, sync::Arc};

use async_trait::async_trait;
use tokio::sync::Mutex;
use tracing::{error, info, warn};

use self::{twilio::Twilio, web_hook::WebHook};
use crate::{
    Channel, ChatInfo, ChatKind, ConnectError, Connected, Gateway, Platform, Recipient, SendError,
    SendResult, Sent, Streaming, TextUnit, listener::Listener, send::hide_phone, split,
    web_client::WebClient, without_markdown,
};

pub use settings::{PortError, SmsSettings};

/// Hermes gives this name to the module of the channel.
const LOG: &str = "hermes_plugins.platforms__sms.adapter";
/// The longest text that Twilio takes. It is about ten messages of a phone.
const LONGEST_TEXT: usize = 1600;

/// The channel for SMS. Twilio brings each message to a web hook, and takes the answers with its REST API.
pub struct SmsChannel {
    settings: SmsSettings,
    gateway: Arc<dyn Gateway>,
    web_hook: Arc<WebHook>,
    twilio: Twilio,
    connection: Mutex<Option<Connection>>,
}

struct Connection {
    listener: Listener,
    client: WebClient,
}

impl SmsChannel {
    #[must_use]
    pub fn new(settings: SmsSettings, gateway: Arc<dyn Gateway>) -> Self {
        Self {
            web_hook: Arc::new(WebHook::new(&settings, Arc::clone(&gateway))),
            twilio: Twilio::new(&settings),
            settings,
            gateway,
            connection: Mutex::default(),
        }
    }

    fn web_client(&self) -> Result<WebClient, reqwest::Error> {
        WebClient::new(self.gateway.settings().proxies, self.twilio.timeout)
    }
}

#[async_trait]
impl Channel for SmsChannel {
    fn platform(&self) -> Platform {
        Platform::Sms
    }

    fn gateway(&self) -> &dyn Gateway {
        &*self.gateway
    }

    fn streaming(&self) -> Streaming {
        Streaming {
            longest_message: LONGEST_TEXT,
            ..Streaming::default()
        }
    }

    fn adopt_held_inbound(&self, previous: &dyn Channel) {
        if let Some(previous) = (previous as &dyn Any).downcast_ref::<Self>() {
            self.web_hook.take_seen_from(&previous.web_hook);
        }
    }

    async fn connect(&self, _is_reconnect: bool) -> Result<Connected, ConnectError> {
        let settings = &self.settings;
        if let Err(error) = settings.check() {
            error!(target: LOG, "{error}");
            return Err(error);
        }
        if settings.web_hook_url.is_empty() {
            warn!(
                target: LOG,
                "[sms] SMS_INSECURE_NO_SIGNATURE=true — Twilio signature validation is DISABLED. Any client that can \
                 reach port {} can inject messages. Do NOT use this in production.",
                settings.port,
            );
        }
        let app = web_hook::routes(Arc::clone(&self.web_hook));
        let listener = Listener::open(app, &settings.host, &settings.port).await?;
        let connected = Connected {
            listener_url: Some(listener.base_url().to_owned()),
        };
        let client = self.web_client()?;
        *self.connection.lock().await = Some(Connection { listener, client });
        info!(
            target: LOG,
            "[sms] Twilio webhook server listening on {}:{}, from: {}",
            settings.host,
            settings.port,
            hide_phone(&settings.phone_number),
        );
        Ok(connected)
    }

    async fn disconnect(&self) {
        if let Some(connection) = self.connection.lock().await.take() {
            connection.client.close().await;
            connection.listener.close().await;
        }
        info!(target: LOG, "[sms] Disconnected");
    }

    async fn send(&self, to: &Recipient, text: &str) -> SendResult {
        let connection = self.connection.lock().await;
        let client = connection
            .as_ref()
            .map(|connection| connection.client.clone());
        drop(connection);
        // A program that is not connected can send too.
        let client = match client.map_or_else(|| self.web_client(), Ok) {
            Ok(client) => client,
            Err(error) => return Err(SendError::new(error.to_string())),
        };
        let parts = split(&without_markdown(text), LONGEST_TEXT, TextUnit::Character);
        let mut sent = Sent::default();
        for (arrived, part) in parts.iter().enumerate() {
            sent = self
                .twilio
                .send(&client, &to.chat_id, part)
                .await
                .map_err(|error| error.after_parts(arrived, parts.len()))?;
        }
        Ok(sent)
    }

    async fn chat_info(&self, chat_id: &str) -> ChatInfo {
        ChatInfo::new(chat_id, ChatKind::Direct)
    }
}
