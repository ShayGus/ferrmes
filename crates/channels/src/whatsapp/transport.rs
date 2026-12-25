//! The boundary between the `WhatsApp` Web client and the local bridge.
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;

use super::native::Original;

/// A physical send. A large logical message can produce several of these.
pub(super) enum Payload {
    Text {
        body: String,
        edit: Option<String>,
    },
    Media(Media),
    Poll {
        name: String,
        options: Vec<String>,
        count: u32,
    },
    Location {
        latitude: f64,
        longitude: f64,
        name: Option<String>,
        address: Option<String>,
    },
}

pub(super) enum MediaKind {
    Image,
    Video { animated: bool },
    Audio { voice: bool },
    Document { name: String },
}

pub(super) struct Media {
    pub(super) kind: MediaKind,
    pub(super) bytes: Vec<u8>,
    pub(super) mime: &'static str,
    pub(super) caption: Option<String>,
}

/// Only messages still in the bridge's bounded cache can be quoted or
/// have a vote resolved. The transport owns the opaque protocol object.
#[derive(Clone)]
pub(super) struct Stored {
    pub(super) id: String,
    pub(super) original: Option<Arc<Original>>,
}

pub(super) struct Input {
    pub(super) key: Value,
    pub(super) name: String,
    pub(super) timestamp: i64,
    pub(super) content: Value,
    pub(super) bot_ids: Vec<String>,
    pub(super) original: Option<Arc<Original>>,
}

#[derive(Default)]
pub(super) struct Vote {
    pub(super) selected: Vec<String>,
    pub(super) aggregation: Vec<Value>,
}

#[async_trait]
pub(super) trait Transport: Send + Sync {
    async fn send(
        &self,
        chat: &str,
        message: Payload,
        mentions: &[String],
        quote: Option<&Stored>,
    ) -> Result<Stored, String>;
    async fn group(&self, chat: &str) -> Result<(String, Vec<String>), String>;
    async fn typing(&self, chat: &str) -> Result<(), String>;
    async fn read(&self, key: &Value) -> Result<(), String>;
    async fn download(&self, input: &Input) -> Result<Vec<u8>, String>;
    async fn vote(&self, creation: &Stored, input: &Input) -> Result<Vote, String>;
}
