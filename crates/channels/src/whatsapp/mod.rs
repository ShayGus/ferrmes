//! `WhatsApp` for a normal linked account (the Cloud API is a separate adapter).
//! Ported from Hermes Agent v1.0.8, see `hermes/whatsapp_LICENSE`.
mod bridge;
mod extract;
pub(super) mod format;
mod health;
mod identity;
mod inbound;
mod media;
mod native;
mod outbound;
mod reservation;
mod runtime;
mod session;
pub(super) mod settings;
pub(crate) mod setup;
mod standalone;
#[cfg(feature = "test-kit")]
pub mod test_kit;
#[cfg(test)]
mod tests;
mod transport;
mod upsert;
mod version;

use std::{path::Path, sync::Arc, time::Duration};

use async_trait::async_trait;
use serde_json::{Value, json};
use tokio::{
    sync::Mutex,
    time::{sleep, timeout},
};
use tracing::warn;

use self::{
    inbound::Adapter,
    runtime::{Endpoint, Running},
};
use crate::{
    Attachment, Channel, ChatInfo, ChatKind, ConnectError, Connected, FileCache, Gateway, Platform,
    Question, Recipient, ScopedLockOwner, SendError, SendResult, Sent, TextUnit,
    channel::send_question_default, python, rich_sent::SentIndex, split,
};

pub(crate) use self::{
    identity::broadcast,
    inbound::{is_text_document, text_of_document},
};
pub use self::{
    identity::{WhatsAppPeople, whatsapp_id},
    inbound::WhatsAppTranscriber,
    session::legacy_or,
    settings::{WhatsAppRules, WhatsAppSettings},
};

const LOG: &str = "hermes_plugins.platforms__whatsapp.adapter";

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

fn on(v: &Value) -> bool {
    v.as_bool().unwrap_or(false)
}

fn strings(v: &Value) -> impl Iterator<Item = &str> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str)
}

/// One linked-device session per profile. Connect only after pairing with the
/// setup command or the dashboard. Clones refer to the same live connection.
#[derive(Clone)]
pub struct WhatsAppChannel {
    adapter: Arc<Adapter>,
    running: Arc<Mutex<Option<Running>>>,
}

impl WhatsAppChannel {
    #[must_use]
    pub fn new(settings: WhatsAppSettings, gateway: Arc<dyn Gateway>) -> Self {
        let cache = FileCache::new(settings.home.clone(), None, None);
        Self::with_files(settings, gateway, cache)
    }

    /// The same with the limits and the rights of the files that the gateway keeps.
    #[must_use]
    pub fn with_files(
        settings: WhatsAppSettings,
        gateway: Arc<dyn Gateway>,
        cache: FileCache,
    ) -> Self {
        let sent = SentIndex::new(&settings.home);
        Self {
            adapter: Arc::new(Adapter {
                settings: Arc::new(settings),
                gateway,
                cache,
                sent,
                transcriber: None,
            }),
            running: Arc::default(),
        }
    }

    /// Attach the runner's routed speech service for opt-in group wake words.
    #[must_use]
    pub fn with_transcriber(mut self, transcriber: Arc<dyn WhatsAppTranscriber>) -> Self {
        Arc::make_mut(&mut self.adapter).transcriber = Some(transcriber);
        self
    }

    async fn bridge(&self) -> Result<Endpoint, SendError> {
        self.running
            .lock()
            .await
            .as_ref()
            .ok_or_else(|| SendError::new("Not connected"))?
            .sending()
    }

    async fn send_file(
        &self,
        to: &Recipient,
        path: &str,
        kind: &str,
        caption: Option<&str>,
        name: Option<&str>,
    ) -> SendResult {
        let bridge = self.bridge().await?;
        if !tokio::fs::try_exists(path)
            .await
            .map_err(|e| SendError::new(e.to_string()))?
        {
            return Err(SendError::new(format!("File not found: {path}")));
        }
        let chat = identity::target(&to.chat_id);
        let mut payload = json!({"chatId":chat,"filePath":path,"mediaType":kind});
        for (key, value) in [("caption", caption), ("fileName", name)] {
            if let Some(s) = value.filter(|s| !s.is_empty()) {
                payload[key] = json!(s);
            }
        }
        let sent = post(&bridge, "send-media", &payload, 120).await?;
        if let Some(id) = sent.message_id.as_deref() {
            let types = python::mime::types()
                .await
                .map_err(|error| SendError::new(error.to_string()))?;
            let guessed = types.guess(path, python::mime::Scope::Strict);
            let mime = guessed.as_deref().unwrap_or(match kind {
                "image" => "image/jpeg",
                "video" => "video/mp4",
                "audio" => "audio/ogg",
                _ => python::mime::BINARY,
            });
            self.adapter
                .sent
                .record_media(&chat, id, &[Attachment::new(path, mime)])
                .await;
        }
        Ok(sent)
    }

    /// Send a native poll. Poll updates return through the usual text input.
    ///
    /// # Errors
    ///
    /// Returns the bridge's validation or delivery error.
    pub async fn send_poll(
        &self,
        chat: &str,
        question: &str,
        options: &[String],
        selectable_count: u32,
    ) -> SendResult {
        let bridge = self.bridge().await?;
        let payload = json!({"chatId":identity::target(chat),"question":question,"options":options,"selectableCount":selectable_count});
        post(&bridge, "send-poll", &payload, 30).await
    }

    /// Send a native map location.
    ///
    /// # Errors
    ///
    /// Returns the bridge's validation or delivery error.
    pub async fn send_location(
        &self,
        chat: &str,
        latitude: f64,
        longitude: f64,
        name: Option<&str>,
        address: Option<&str>,
    ) -> SendResult {
        let bridge = self.bridge().await?;
        if !latitude.is_finite() || !longitude.is_finite() {
            return Err(SendError::new("latitude and longitude must be numbers"));
        }
        let mut payload =
            json!({"chatId":identity::target(chat),"latitude":latitude,"longitude":longitude});
        for (key, value) in [("name", name), ("address", address)] {
            if let Some(s) = value.filter(|s| !s.is_empty()) {
                payload[key] = json!(s);
            }
        }
        post(&bridge, "send-location", &payload, 30).await
    }
}

async fn post(bridge: &Endpoint, route: &str, payload: &Value, seconds: u64) -> SendResult {
    let result = timeout(Duration::from_secs(seconds), bridge.post(route, payload))
        .await
        .map_err(|_| SendError::new(""))?
        .map_err(|error| SendError::new(error.body().to_string()))?;
    Ok(Sent {
        message_id: result["messageId"].as_str().map(str::to_owned),
        raw_response: Some(Box::new(result)),
        ..Sent::default()
    })
}

#[async_trait]
impl Channel for WhatsAppChannel {
    fn platform(&self) -> Platform {
        Platform::WhatsApp
    }
    fn gateway(&self) -> &dyn Gateway {
        self.adapter.gateway.as_ref()
    }
    fn allow_takeover(&self, replace: Box<dyn Fn(&ScopedLockOwner) -> bool + Send + Sync>) {
        self.adapter.settings.lock.allow_takeover(replace);
    }

    async fn connect(&self, _is_reconnect: bool) -> Result<Connected, ConnectError> {
        let mut running = self.running.lock().await;
        if let Some(active) = running.as_ref().filter(|active| active.bridge().is_some()) {
            return Ok(active.connected());
        }
        if let Some(old) = running.take() {
            old.shutdown().await;
        }
        let active = Running::start(self.adapter.clone()).await?;
        let connection = active.connected();
        *running = Some(active);
        Ok(connection)
    }

    async fn disconnect(&self) {
        let mut running = self.running.lock().await;
        if let Some(active) = running.take() {
            active.shutdown().await;
            println!("[Whatsapp] Disconnected");
        }
    }

    async fn send(&self, to: &Recipient, text: &str) -> SendResult {
        let bridge = self.bridge().await?;
        if python::strip(text).is_empty() {
            return Ok(Sent::default());
        }
        let chat = identity::target(&to.chat_id);
        let chunks = split(
            &format::message(text),
            self.adapter.settings.chunk_limit(),
            TextUnit::Character,
        );
        let mut ids = Vec::new();
        let mut last = None;
        for (index, chunk) in chunks.iter().enumerate() {
            let mut body = json!({"chatId":chat,"message":chunk});
            if index == 0
                && let Some(quoted) = to.reply_to.as_deref().filter(|s| !s.is_empty())
            {
                body["replyTo"] = json!(quoted);
            }
            last = post(&bridge, "send", &body, 30).await?.message_id;
            if let Some(id) = &last {
                ids.push(id.clone());
            }
            if chunks.len() > 1 {
                sleep(Duration::from_millis(300)).await;
            }
        }
        let raw_response = Some(Box::new(json!({"message_ids":ids})));
        ids.pop();
        Ok(Sent {
            message_id: last,
            continuation_message_ids: ids,
            raw_response,
            ..Default::default()
        })
    }

    fn can_edit(&self) -> bool {
        true
    }

    async fn edit_message(
        &self,
        to: &Recipient,
        id: &str,
        text: &str,
        _is_last: bool,
    ) -> SendResult {
        let bridge = self.bridge().await?;
        let data = json!({"chatId":identity::target(&to.chat_id),"messageId":id,"message":text});
        post(&bridge, "edit", &data, 15).await?;
        Ok(Sent::new(id))
    }

    async fn chat_info(&self, chat: &str) -> ChatInfo {
        let Ok(bridge) = self.bridge().await else {
            return ChatInfo::new("Unknown", ChatKind::Direct);
        };
        let data = timeout(
            Duration::from_secs(10),
            bridge.chat(&identity::target(chat)),
        )
        .await
        .map_err(|_| String::new())
        .and_then(|reply| reply.map_err(|error| error.1));
        let data = match data {
            Ok(data) => data,
            Err(reason) => {
                tracing::debug!(target:LOG,"Could not get WhatsApp chat info for {chat}: {reason}");
                return ChatInfo::new(chat, ChatKind::Direct);
            }
        };
        let kind = if on(&data["isGroup"]) {
            ChatKind::Group
        } else {
            ChatKind::Direct
        };
        let mut info = ChatInfo::new(data["name"].as_str().unwrap_or(chat), kind);
        info.participants = Some(strings(&data["participants"]).map(str::to_owned).collect());
        info
    }

    async fn send_typing(&self, to: &Recipient) {
        if let Ok(bridge) = self.bridge().await {
            let chat = identity::target(&to.chat_id);
            drop(
                timeout(
                    Duration::from_secs(5),
                    bridge.post("typing", &json!({"chatId":chat})),
                )
                .await,
            );
        }
    }

    async fn send_image(&self, to: &Recipient, url: &str, caption: Option<&str>) -> SendResult {
        if let Ok(file) = self
            .adapter
            .cache
            .image_from_url(url, ".jpg", &self.gateway().settings())
            .await
        {
            self.send_image_file(to, &file.to_string_lossy(), caption)
                .await
        } else {
            let fallback = caption
                .filter(|s| !s.is_empty())
                .map_or_else(|| url.to_owned(), |s| format!("{s}\n{url}"));
            crate::send::link(self.send(to, &fallback).await)
        }
    }

    async fn send_image_file(
        &self,
        to: &Recipient,
        path: &str,
        caption: Option<&str>,
    ) -> SendResult {
        self.send_file(to, path, "image", caption, None).await
    }

    async fn send_voice(&self, to: &Recipient, path: &str, caption: Option<&str>) -> SendResult {
        self.send_file(to, path, "audio", caption, None).await
    }

    async fn send_audio(
        &self,
        to: &Recipient,
        path: &str,
        caption: Option<&str>,
        is_voice: bool,
    ) -> SendResult {
        if is_voice {
            self.send_voice(to, path, caption).await
        } else {
            self.send_document(to, path, None, caption).await
        }
    }

    async fn send_video(&self, to: &Recipient, path: &str, caption: Option<&str>) -> SendResult {
        self.send_file(to, path, "video", caption, None).await
    }

    async fn send_document(
        &self,
        to: &Recipient,
        path: &str,
        file_name: Option<&str>,
        caption: Option<&str>,
    ) -> SendResult {
        let name = file_name
            .filter(|s| !s.is_empty())
            .or_else(|| Path::new(path).file_name()?.to_str());
        self.send_file(to, path, "document", caption, name).await
    }

    async fn send_question(&self, to: &Recipient, question: &Question) -> SendResult {
        let choices: Vec<_> = question
            .choices
            .iter()
            .map(|s| python::strip(s))
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        if (2..=12).contains(&choices.len()) {
            match self
                .send_poll(&to.chat_id, python::strip(&question.text), &choices, 1)
                .await
            {
                Ok(sent) => return Ok(sent),
                Err(error) => {
                    warn!(target: LOG,"[Whatsapp] Native WhatsApp clarify poll failed; falling back to text: {error}");
                }
            }
        }
        send_question_default(self, to, question).await
    }
}
