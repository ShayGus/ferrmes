//! Sends from a separate process (the CLI and timed jobs). A listener has
//! to prove ownership before it sees the bearer, message or media path.
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use base64::{Engine as _, prelude::BASE64_URL_SAFE_NO_PAD};
use indexmap::IndexSet;
use reqwest::{Client, StatusCode, redirect::Policy};
use serde_json::{Value, json};
use subtle::ConstantTimeEq as _;
use tokio::{fs, task::spawn_blocking};
use tracing::warn;

use super::{
    LOG, WhatsAppChannel, WhatsAppSettings, bridge, identity, on, s, session, settings::PortSource,
};
use crate::{Recipient, SendError, SendResult, Sent, python};

const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

fn failed(error: impl std::fmt::Display) -> SendError {
    SendError::new(format!("WhatsApp send failed: {error}"))
}

pub(super) fn media_type(path: &Path, voice: bool, document: bool) -> &'static str {
    if document {
        return "document";
    }
    if voice {
        return "audio";
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "webp" | "gif" => "image",
        "mp4" | "mov" | "avi" | "mkv" | "webm" | "3gp" => "video",
        "ogg" | "opus" | "mp3" | "wav" | "m4a" | "flac" => "audio",
        _ => "document",
    }
}

fn normalize(mentions: &[String]) -> IndexSet<String> {
    mentions
        .iter()
        .map(|m| identity::target(m))
        .filter(|id| {
            id.split_once('@').is_some_and(|(user, domain)| {
                !user.is_empty()
                    && user.bytes().all(|b| b.is_ascii_digit())
                    && matches!(domain, "s.whatsapp.net" | "lid")
            })
        })
        .collect()
}

struct Sender {
    base: String,
    token: String,
    http: Client,
    mentions: IndexSet<String>,
}

impl Sender {
    async fn new(settings: &WhatsAppSettings, mentions: &[String]) -> Result<Self, SendError> {
        // Profile ports may have been allocated since the settings were read.
        let port = if settings.port_source == PortSource::Explicit {
            if let Some(error) = &settings.port_error {
                return Err(failed(error));
            }
            settings.port
        } else {
            let home = settings.home.clone();
            spawn_blocking(move || session::standalone_port(&home, None))
                .await
                .map_err(failed)?
                .map_err(failed)?
        };
        let path = settings.session.join(session::TOKEN_FILE);
        let missing = || {
            SendError::new(format!(
                "No WhatsApp bridge token at {}; start the gateway once so it spawns an authenticated bridge. Nothing was sent.",
                path.display()
            ))
        };
        let content = fs::read_to_string(&path).await.map_err(|_| missing())?;
        let token = python::strip(content.trim_start_matches('\u{feff}'));
        if token.is_empty() {
            return Err(missing());
        }
        let sender = Self {
            base: format!("http://127.0.0.1:{port}"),
            token: token.to_owned(),
            http: Client::builder()
                .no_proxy()
                .redirect(Policy::none())
                .build()
                .map_err(failed)?,
            mentions: normalize(mentions),
        };
        let Some(health) = sender.probe().await.map_err(failed)? else {
            return Err(SendError::new(format!(
                "WhatsApp bridge on port {port} failed authentication or answered /health with an error; nothing was sent."
            )));
        };
        let reported = s(&health["session"]);
        if !reported.is_empty() && reported != settings.session.to_string_lossy() {
            return Err(SendError::new(format!(
                "WhatsApp bridge on port {port} serves another profile's session ({reported}); nothing was sent. Give each profile its own platforms.whatsapp.extra.bridge_port."
            )));
        }
        if !sender.mentions.is_empty() && !on(&health["capabilities"]["outboundMentions"]) {
            return Err(SendError::new(
                "WhatsApp bridge does not support native mentions; restart it from the same Hermes version.",
            ));
        }
        Ok(sender)
    }

    async fn probe(&self) -> Result<Option<Value>, reqwest::Error> {
        let challenge = BASE64_URL_SAFE_NO_PAD.encode(rand::random::<[u8; 24]>());
        let proof = self
            .http
            .get(format!("{}/auth-proof", self.base))
            .header("X-Hermes-Bridge-Challenge", challenge.as_str())
            .timeout(PROBE_TIMEOUT)
            .send()
            .await?;
        if proof.status() != StatusCode::OK {
            return Ok(None);
        }
        let Ok(body) = serde_json::from_slice::<Value>(&proof.bytes().await?) else {
            return Ok(None);
        };
        let Some(expected) = bridge::answer(&self.token, challenge.as_bytes()) else {
            return Ok(None);
        };
        let actual = s(&body["authProof"]).as_bytes();
        if !bool::from(expected.as_bytes().ct_eq(actual)) {
            return Ok(None);
        }
        let health = self
            .http
            .get(format!("{}/health", self.base))
            .bearer_auth(&self.token)
            .timeout(PROBE_TIMEOUT)
            .send()
            .await?;
        if health.status() != StatusCode::OK {
            return Ok(None);
        }
        // Earlier bridges returned an empty successful health response.
        Ok(Some(
            serde_json::from_slice(&health.bytes().await?).unwrap_or(Value::Null),
        ))
    }

    async fn post(
        &mut self,
        route: &str,
        mut body: Value,
        label: Option<&str>,
    ) -> Result<Option<String>, SendError> {
        let seconds = if route == "send" { 30 } else { 120 };
        if !self.mentions.is_empty() {
            body["mentions"] = json!(self.mentions.drain(..).collect::<Vec<_>>());
        }
        let response = self
            .http
            .post(format!("{}/{route}", self.base))
            .header("Content-Type", "application/json")
            .bearer_auth(&self.token)
            .body(body.to_string())
            .timeout(Duration::from_secs(seconds))
            .send()
            .await
            .map_err(failed)?;
        let status = response.status();
        if status != StatusCode::OK {
            let Some(label) = label else { return Ok(None) };
            return Err(SendError::new(format!(
                "WhatsApp {label} error ({}): {}",
                status.as_u16(),
                response.text().await.map_err(failed)?
            )));
        }
        let data: Value =
            serde_json::from_slice(&response.bytes().await.map_err(failed)?).map_err(failed)?;
        Ok(data["messageId"].as_str().map(str::to_owned))
    }
}

impl WhatsAppChannel {
    /// Send from a CLI or timed job through the running profile. Each media
    /// entry is a path and whether the caller marked it as a voice clip.
    /// Only the first payload mentions people. A single file may have a caption.
    ///
    /// # Errors
    ///
    /// Returns an error if the profile has no authenticated bridge, a file is
    /// missing, or delivery fails. A missing single file still sends its caption.
    pub async fn send_standalone(
        settings: &WhatsAppSettings,
        to: &Recipient,
        text: &str,
        media: &[(PathBuf, bool)],
        force_document: bool,
        caption: Option<&str>,
        mentions: &[String],
    ) -> SendResult {
        let mut sender = Sender::new(settings, mentions).await?;
        let chat = identity::target(&to.chat_id);
        let caption = caption.filter(|c| !c.is_empty() && media.len() == 1);
        let mut sent = Sent::default();
        if !python::strip(text).is_empty() && caption.is_none() {
            sent.message_id = sender
                .post(
                    "send",
                    json!({"chatId":chat,"message":text}),
                    Some("bridge"),
                )
                .await?;
        }
        for (path, voice) in media {
            if !fs::try_exists(path).await.map_err(failed)? {
                if let Some(caption) = caption
                    && sender
                        .post("send", json!({"chatId":chat,"message":caption}), None)
                        .await
                        .is_err()
                {
                    warn!(target: LOG,"WhatsApp caption-fallback send failed for missing media");
                }
                return Err(SendError::new(format!(
                    "WhatsApp media file not found: {}",
                    path.display()
                )));
            }
            let kind = media_type(path, *voice, force_document);
            let mut body = json!({"chatId":chat,"filePath":path,"mediaType":kind});
            if kind == "document"
                && let Some(name) = path.file_name()
            {
                body["fileName"] = json!(name.to_string_lossy());
            }
            if let Some(caption) = caption {
                body["caption"] = json!(caption);
            }
            if let Some(id) = sender
                .post("send-media", body, Some("media"))
                .await?
                .filter(|s| !s.is_empty())
            {
                sent.message_id = Some(id);
            }
        }
        Ok(sent)
    }
}
