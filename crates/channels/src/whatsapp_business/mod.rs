//! `WhatsApp` for a business account, with the Cloud API of Meta. A personal account has its own channel, and both can run
//! at the same time.
//!
//! Ported from `plugins/platforms/whatsapp_cloud/adapter.py`, `gateway/platforms/access_policy_mixin.py` and
//! `gateway/platforms/base_exec_approval.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

mod card;
mod graph;
mod inbound;
mod media;
mod settings;
mod setup;
mod taps;
#[cfg(test)]
mod tests;
mod value;
mod web_hook;

use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, AtomicU64},
};

use async_trait::async_trait;
use indexmap::IndexMap;
use serde_json::{Value, json};
use tokio::sync::Mutex as AsyncMutex;
use tracing::{info, warn};
use uuid::Uuid;

use self::{
    graph::{Graph, Kind},
    media::File,
};
use crate::{
    Channel, ChatInfo, ChatKind, CommandApproval, ConnectError, Connected, Gateway, Platform,
    Question, Recipient, SendError, SendResult, Sent, SlashConfirm, TextUnit,
    channel::credential_fingerprint, listener::Listener, python::strip, rich_sent::SentIndex,
    split, whatsapp::format,
};

pub use settings::WhatsAppBusinessSettings;

/// Hermes gives this name to the module of the channel.
const LOG: &str = "hermes_plugins.platforms__whatsapp_cloud.adapter";
/// Meta sends a message again after minutes if it got no answer.
const MOST_SEEN: usize = 5000;
/// Of each kind of cards, and of the chats whose last message the channel knows.
const MOST_KEPT: usize = 1000;

/// The channel for a business account.
pub struct WhatsAppBusinessChannel(Arc<Account>);

/// The account with everything that the channel knows while it runs.
struct Account {
    settings: WhatsAppBusinessSettings,
    gateway: Arc<dyn Gateway>,
    graph: Graph,
    listener: AsyncMutex<Option<Listener>>,
    /// The texts of old messages, because Meta names only the id of a message that somebody answers.
    sent: SentIndex,
    seen: Mutex<Newest<()>>,
    accepted: AtomicU64,
    duplicates: AtomicU64,
    wrong_signatures: AtomicU64,
    /// The last message of each chat. Meta shows that an answer comes only at a message.
    last_messages: Mutex<Newest<String>>,
    questions: Mutex<Newest<String>>,
    approvals: Mutex<Newest<Approval>>,
    confirms: Mutex<Newest<String>>,
    told_of_no_ffmpeg: AtomicBool,
}

/// A card that waits for an answer about a command.
#[derive(Clone)]
struct Approval {
    session_key: String,
    request_id: Option<String>,
    /// False when the whole command could not be shown, so only a Deny tap may resolve it.
    can_approve: bool,
}

/// The newest entries. The oldest one goes when there are too many (`bounded_put`).
struct Newest<V> {
    entries: IndexMap<String, V>,
    limit: usize,
}

impl<V> Default for Newest<V> {
    fn default() -> Self {
        Self::with_limit(MOST_KEPT)
    }
}

impl<V> Newest<V> {
    fn with_limit(limit: usize) -> Self {
        Self {
            entries: IndexMap::new(),
            limit,
        }
    }

    fn put(&mut self, key: String, value: V) {
        self.entries.shift_remove(&key);
        self.entries.insert(key, value);
        if self.entries.len() > self.limit {
            self.entries.shift_remove_index(0);
        }
    }

    fn get(&self, key: &str) -> Option<&V> {
        self.entries.get(key)
    }

    fn take(&mut self, key: &str) -> Option<V> {
        self.entries.shift_remove(key)
    }
}

impl Newest<()> {
    /// True if this non-empty wamid was already seen; otherwise records it with `O(1)` FIFO eviction.
    fn is_repeat(&mut self, id: &str) -> bool {
        if id.is_empty() {
            return false;
        }
        if self.entries.contains_key(id) {
            return true;
        }
        self.put(id.to_owned(), ());
        false
    }
}

fn open<V>(entries: &Mutex<V>) -> std::sync::MutexGuard<'_, V> {
    entries.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `_outbound_payload`. `reply_to` is the message that this one shows as its question.
fn message(chat: &str, kind: &str, block: &Value, reply_to: Option<&str>) -> Value {
    let mut payload = json!({
        "messaging_product": "whatsapp",
        "recipient_type": "individual",
        "to": chat,
        "type": kind,
        kind: block,
    });
    if let Some(id) = reply_to.filter(|id| !id.is_empty()) {
        payload["context"] = json!({"message_id": id});
    }
    payload
}

/// The id that Meta gave to the message, if it gave one.
fn first_id(messages: &[Value]) -> Option<String> {
    let id = messages.first()?.get("id")?;
    Some(id.as_str()?.to_owned())
}

impl Account {
    /// Sends a text with any length, and the first part shows the message that it answers.
    async fn send(&self, chat: &str, text: &str, reply_to: Option<&str>) -> SendResult {
        let Some(client) = self.graph.client().await else {
            return Err(SendError::new("Not connected"));
        };
        if strip(text).is_empty() {
            return Ok(Sent::default());
        }
        let text = format::message(text);
        let mut last = None;
        let mut reply_to = reply_to;
        for part in split(&text, self.settings.part_length, TextUnit::Character) {
            let block = json!({"body": part, "preview_url": true});
            let payload = message(chat, "text", &block, reply_to.take());
            let sent = self.graph.post(&client, &payload, Kind::Text).await;
            let sent = sent.map_err(SendError::new)?;
            if !sent.is_empty() {
                last = first_id(&sent);
            }
        }
        if let Some(id) = last.as_deref().filter(|id| !id.is_empty()) {
            self.sent.record(chat, id, &text).await;
        }
        Ok(Sent {
            message_id: last,
            ..Sent::default()
        })
    }

    async fn send_card(&self, to: &Recipient, card: &Value) -> SendResult {
        let reply_to = to
            .metadata
            .get("reply_to_message_id")
            .and_then(Value::as_str);
        let payload = message(&to.chat_id, "interactive", card, reply_to);
        self.post(&payload, Kind::Card).await
    }

    async fn post(&self, payload: &Value, kind: Kind) -> SendResult {
        let Some(client) = self.graph.client().await else {
            return Err(SendError::new("Not connected"));
        };
        let sent = self.graph.post(&client, payload, kind).await;
        Ok(Sent {
            message_id: first_id(&sent.map_err(SendError::new)?),
            ..Sent::default()
        })
    }
}

impl WhatsAppBusinessChannel {
    #[must_use]
    pub fn new(settings: WhatsAppBusinessSettings, gateway: Arc<dyn Gateway>) -> Self {
        Self(Arc::new(Account {
            graph: Graph::new(&settings),
            listener: AsyncMutex::default(),
            sent: SentIndex::new(&settings.home),
            seen: Mutex::new(Newest::with_limit(MOST_SEEN)),
            accepted: AtomicU64::default(),
            duplicates: AtomicU64::default(),
            wrong_signatures: AtomicU64::default(),
            last_messages: Mutex::default(),
            questions: Mutex::default(),
            approvals: Mutex::default(),
            confirms: Mutex::default(),
            told_of_no_ffmpeg: AtomicBool::default(),
            settings,
            gateway,
        }))
    }
}

#[async_trait]
impl Channel for WhatsAppBusinessChannel {
    fn platform(&self) -> Platform {
        Platform::WhatsAppBusiness
    }

    fn gateway(&self) -> &dyn Gateway {
        &*self.0.gateway
    }

    fn token_fingerprint(&self) -> Option<String> {
        credential_fingerprint(&self.0.settings.app_id)
    }

    async fn connect(&self, _is_reconnect: bool) -> Result<Connected, ConnectError> {
        let account = &self.0;
        let settings = &account.settings;
        if settings.phone_number_id.is_empty() || settings.access_token.is_empty() {
            let text =
                "WHATSAPP_CLOUD_PHONE_NUMBER_ID and WHATSAPP_CLOUD_ACCESS_TOKEN are required.";
            return Err(ConnectError::Fatal {
                code: "whatsapp_cloud_unconfigured",
                text: text.to_owned(),
                is_retryable: false,
            });
        }
        let proxies = account.gateway.settings().proxies;
        let client = account.graph.open(settings, proxies).await;
        client.map_err(|error| ConnectError::Connection(error.text))?;
        let routes = web_hook::routes(account)?;
        let host = settings.host.as_deref();
        let listener = Listener::open(routes, host.unwrap_or_default(), &settings.port).await?;
        let connected = Connected {
            listener_url: Some(listener.base_url().to_owned()),
        };
        *account.listener.lock().await = Some(listener);
        info!(
            target: LOG,
            "[whatsapp_cloud] Listening on {}:{}{} (Graph {}, phone_id={})",
            host.unwrap_or("None"),
            settings.port,
            settings.path,
            settings.api_version,
            settings.phone_number_id,
        );
        if settings.verify_token.is_empty() {
            warn!(
                target: LOG,
                "[whatsapp_cloud] WHATSAPP_CLOUD_VERIFY_TOKEN is not set — the GET subscription handshake will fail \
                 until it is.",
            );
        }
        if settings.app_secret.is_empty() {
            warn!(
                target: LOG,
                "[whatsapp_cloud] WHATSAPP_CLOUD_APP_SECRET is not set — incoming webhook POSTs will be refused with \
                 503. Set the app secret to enable inbound message delivery.",
            );
        }
        Ok(connected)
    }

    async fn disconnect(&self) {
        let listener = self.0.listener.lock().await.take();
        if let Some(listener) = listener {
            listener.close().await;
        }
        self.0.graph.close().await;
    }

    async fn send(&self, to: &Recipient, text: &str) -> SendResult {
        self.0.send(&to.chat_id, text, to.reply_to.as_deref()).await
    }

    async fn chat_info(&self, chat_id: &str) -> ChatInfo {
        ChatInfo::new(chat_id, ChatKind::Direct)
    }

    async fn send_typing(&self, to: &Recipient) {
        let last = open(&self.0.last_messages).get(&to.chat_id).cloned();
        if let Some(id) = last {
            self.0.graph.show_typing(&id).await;
        }
    }

    async fn send_image(&self, to: &Recipient, url: &str, caption: Option<&str>) -> SendResult {
        self.0.send_file(to, url, File::image(caption)).await
    }

    async fn send_image_file(
        &self,
        to: &Recipient,
        path: &str,
        caption: Option<&str>,
    ) -> SendResult {
        self.0.send_file(to, path, File::image(caption)).await
    }

    async fn send_voice(&self, to: &Recipient, path: &str, caption: Option<&str>) -> SendResult {
        self.0.send_voice(to, path, caption).await
    }

    async fn send_audio(
        &self,
        to: &Recipient,
        path: &str,
        caption: Option<&str>,
        is_voice: bool,
    ) -> SendResult {
        if is_voice {
            self.0.send_voice(to, path, caption).await
        } else {
            self.0.send_audio(to, path, caption).await
        }
    }

    async fn send_video(&self, to: &Recipient, path: &str, caption: Option<&str>) -> SendResult {
        self.0.send_file(to, path, File::video(caption)).await
    }

    async fn send_document(
        &self,
        to: &Recipient,
        path: &str,
        file_name: Option<&str>,
        caption: Option<&str>,
    ) -> SendResult {
        let name = file_name.filter(|name| !name.is_empty());
        let name = name.unwrap_or_else(|| media::file_name(path));
        self.0
            .send_file(to, path, File::document(name, caption))
            .await
    }

    fn has_approval_buttons(&self) -> bool {
        true
    }

    async fn send_command_approval(&self, to: &Recipient, request: &CommandApproval) -> SendResult {
        let notices = self.0.gateway.settings().notices;
        let language = notices.language();
        let (mut text, is_cut) = card::approval_text(request, language, true);
        let mut can_approve = card::can_approve(request);
        let request_id = request.request_id.as_deref().filter(|id| !id.is_empty());
        let mut whole_shown = true;
        if is_cut {
            // Re-mark Deny-only while the full command is in flight so an early tap cannot approve it.
            if let Some(request_id) = request_id {
                self.0
                    .gateway
                    .set_approval_card_deny_only(&request.session_key, request_id, true);
            }
            // The person must see the whole command before the button that lets it run.
            let command = &request.command;
            whole_shown = !command.contains("```")
                && self
                    .0
                    .send(&to.chat_id, &format!("```\n{command}\n```"), None)
                    .await
                    .is_ok();
            if !whole_shown {
                (text, _) = card::approval_text(request, language, false);
                can_approve = false;
            }
        }
        if whole_shown && let Some(request_id) = request_id {
            self.0
                .gateway
                .set_approval_card_deny_only(&request.session_key, request_id, false);
        }
        let id = Uuid::new_v4().simple().to_string()[..12].to_owned();
        let card = card::approval(&id, &text, can_approve, notices);
        let sent = self.0.send_card(to, &card).await?;
        let waiting = Approval {
            session_key: request.session_key.clone(),
            request_id: request_id.map(str::to_owned),
            can_approve,
        };
        open(&self.0.approvals).put(id, waiting);
        Ok(sent)
    }

    async fn send_slash_confirm(&self, to: &Recipient, request: &SlashConfirm) -> SendResult {
        let card = card::slash_confirm(request, self.0.gateway.settings().notices);
        let sent = self.0.send_card(to, &card).await?;
        open(&self.0.confirms).put(request.id.clone(), request.session_key.clone());
        Ok(sent)
    }

    async fn send_question(&self, to: &Recipient, question: &Question) -> SendResult {
        if question.choices.is_empty() {
            let text = format!("❓ {}", strip(&question.text));
            let reply_to = to
                .metadata
                .get("reply_to_message_id")
                .and_then(Value::as_str);
            return self.0.send(&to.chat_id, &text, reply_to).await;
        }
        let card = card::question(question, self.0.gateway.settings().notices);
        let sent = self.0.send_card(to, &card).await?;
        open(&self.0.questions).put(question.id.clone(), question.session_key.clone());
        Ok(sent)
    }
}
