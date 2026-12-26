//! Shared bridge state. The authenticated loopback API and the gateway use
//! exactly the same connection and send queue.
use std::{
    collections::VecDeque,
    io::Write as _,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use axum::{
    Json, Router,
    body::to_bytes,
    extract::{Request, State},
    http::{
        HeaderMap, Method, StatusCode,
        header::{AUTHORIZATION, HOST},
    },
    response::{IntoResponse, Response},
};
use hmac::{Hmac, KeyInit as _, Mac as _};
use indexmap::{IndexMap, IndexSet};
use percent_encoding::percent_decode_str;
use serde_json::{Value, json};
use sha2::Sha256;
use subtle::ConstantTimeEq as _;
use tokio::{sync::Mutex as AsyncMutex, time::Instant};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

use super::{
    LOG, WhatsAppSettings,
    health::Health,
    on, s,
    session::Files,
    transport::{Stored, Transport},
    version::Build,
};

const CACHE_LIMIT: usize = 512;
const QUEUE_LIMIT: usize = 100;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Status {
    #[default]
    Connecting,
    Connected,
    Disconnected,
}

impl Status {
    fn name(self) -> &'static str {
        match self {
            Self::Connecting => "connecting",
            Self::Connected => "connected",
            Self::Disconnected => "disconnected",
        }
    }
}

#[derive(Default)]
pub(super) struct StateData {
    pub(super) status: Status,
    pub(super) version: Option<Build>,
    pub(super) refused: u32,
    pub(super) health: Health,
    /// Quote lookup refreshes recency. Media and own IDs are FIFO.
    stored: IndexMap<String, Stored>,
    media: IndexMap<(String, String), Value>,
    sent: IndexSet<String>,
    votes: IndexSet<String>,
    messages: VecDeque<Value>,
    delivery: VecDeque<Value>,
}

fn insert(ids: &mut IndexSet<String>, id: String) -> bool {
    let fresh = ids.insert(id);
    if ids.len() > CACHE_LIMIT {
        ids.shift_remove_index(0);
    }
    fresh
}

impl StateData {
    fn remember(&mut self, message: Stored) {
        if !message.id.is_empty() {
            self.stored.shift_remove(&message.id);
            self.stored.insert(message.id.clone(), message);
            if self.stored.len() > CACHE_LIMIT {
                self.stored.shift_remove_index(0);
            }
        }
    }

    pub(super) fn track(&mut self, message: Stored, save: bool) {
        if !message.id.is_empty() {
            insert(&mut self.sent, message.id.clone());
            if save {
                self.remember(message);
            }
        }
    }

    pub(super) fn inbound(&mut self, message: Stored, event: Value) {
        let key = (s(&event["chatId"]).to_owned(), message.id.clone());
        self.media.shift_remove(&key);
        self.media.insert(key, event.clone());
        if self.media.len() > CACHE_LIMIT {
            self.media.shift_remove_index(0);
        }
        self.remember(message);
        self.enqueue(event);
    }

    pub(super) fn voted(&mut self, key: String) -> bool {
        !insert(&mut self.votes, key)
    }

    pub(super) fn enqueue(&mut self, event: Value) {
        let queue = if event["event"] == "delivery_status" {
            &mut self.delivery
        } else {
            &mut self.messages
        };
        if queue.len() == QUEUE_LIMIT {
            queue.pop_front();
        }
        queue.push_back(event);
    }

    pub(super) fn sent(&self, id: &str) -> bool {
        self.sent.contains(id)
    }

    pub(super) fn quote(&mut self, id: &str) -> Option<Stored> {
        let index = self.stored.get_index_of(id)?;
        self.stored.move_index(index, self.stored.len() - 1);
        self.stored.get(id).cloned()
    }

    pub(super) fn quoted_media(&self, chat: &str, id: &str) -> Option<&Value> {
        self.media.get(&(chat.to_owned(), id.to_owned()))
    }

    pub(super) fn queued(&self) -> usize {
        self.messages.len()
    }
    pub(super) fn drain(&mut self) -> Vec<Value> {
        let mut result: Vec<_> = self
            .messages
            .drain(..)
            .chain(self.delivery.drain(..))
            .collect();
        result.push(self.health.event());
        result
    }
}

pub(super) const SCRIPT_HASH: &str = "cbf5c2fd36d65bcb";

pub(super) struct Bridge {
    pub(super) settings: Arc<WhatsAppSettings>,
    pub(super) transport: Arc<dyn Transport>,
    pub(super) sending: AsyncMutex<()>,
    pub(super) stopping: CancellationToken,
    files: Files,
    state: Mutex<StateData>,
    started: Instant,
}

#[derive(Debug)]
pub(super) struct Error(pub(super) StatusCode, pub(super) String);

pub(super) type Reply = Result<Value, Error>;

impl Error {
    pub(super) fn bad(text: impl Into<String>) -> Self {
        Self(StatusCode::BAD_REQUEST, text.into())
    }

    pub(super) fn failed(text: impl Into<String>) -> Self {
        Self(StatusCode::INTERNAL_SERVER_ERROR, text.into())
    }

    pub(super) fn body(&self) -> Value {
        json!({"error":self.1})
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (self.0, Json(self.body())).into_response()
    }
}

impl Bridge {
    pub(super) fn new(
        settings: Arc<WhatsAppSettings>,
        transport: Arc<dyn Transport>,
        files: Files,
    ) -> Self {
        let version = settings.version.map(Build::pinned);
        Self {
            settings,
            transport,
            files,
            sending: AsyncMutex::new(()),
            stopping: CancellationToken::new(),
            state: Mutex::new(StateData {
                version,
                ..StateData::default()
            }),
            started: Instant::now(),
        }
    }

    pub(super) fn state(&self) -> MutexGuard<'_, StateData> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) async fn log(&self, record: Value) {
        self.write_log(record.to_string()).await;
    }

    pub(super) async fn console(&self, text: &str) {
        let stamp = chrono::Local::now()
            .format("%Y-%m-%d %H:%M:%S,%3f")
            .to_string();
        self.write_log(format!("{stamp} {text}")).await;
    }

    async fn write_log(&self, record: String) {
        // A cancelled caller can leave the append running. Retain only the
        // open log, never the guard that removes this generation's bridge.pid.
        let log = self.files.log.clone();
        if let Err(error) = tokio::task::spawn_blocking(move || {
            if let Err(error) = writeln!(&*log, "{record}") {
                warn!(target: LOG,"Error writing WhatsApp bridge.log: {error}");
            }
        })
        .await
        {
            warn!(target: LOG,"Could not write WhatsApp bridge.log: {error}");
        }
    }

    pub(super) fn health(&self) -> Value {
        let state = self.state();
        json!({
            "status": state.status.name(),
            "healthy":state.status==Status::Connected && state.health.healthy(),
            "decrypt":state.health.snapshot(),
            "queueLength":state.messages.len(),
            "uptime":self.started.elapsed().as_secs_f64(),
            "scriptHash":SCRIPT_HASH,
            "sendReadReceipts":self.settings.receipts,
            "waVersion":state.version.map(Build::number),
            "waVersionSource":state.version.map_or("not connected yet",|version|version.source),
            "versionRefusals":state.refused,
            "session":self.settings.session,
            "capabilities":{"outboundMentions":true},
        })
    }

    pub(super) async fn chat(&self, chat: &str) -> Value {
        let group = chat.ends_with("@g.us");
        if group && let Ok((name, participants)) = self.transport.group(chat).await {
            return json!({"name":name,"isGroup":true,"participants":participants});
        }
        json!({"name":chat.split('@').next().unwrap_or_default(),"isGroup":group,"participants":[]})
    }

    pub(super) async fn post(&self, route: &str, data: &Value) -> Reply {
        if self.state().status != Status::Connected {
            return Err(Error(
                StatusCode::SERVICE_UNAVAILABLE,
                if matches!(route, "typing" | "read") {
                    "Not connected"
                } else {
                    "Not connected to WhatsApp"
                }
                .into(),
            ));
        }
        match route {
            "send" | "edit" => self.text(data, route == "edit").await,
            "send-media" => self.media(data).await,
            "send-location" => self.location(data).await,
            "send-poll" => self.poll(data).await,
            "typing" => {
                let chat = s(&data["chatId"]);
                if chat.is_empty() {
                    return Err(Error::bad("chatId required"));
                }
                Ok(json!({"success":self.transport.typing(chat).await.is_ok()}))
            }
            "read" => self.read(&data["key"]).await,
            _ => Err(Error(StatusCode::NOT_FOUND, "Not Found".into())),
        }
    }

    pub(super) async fn read(&self, key: &Value) -> Reply {
        let marked = self.settings.receipts
            && !on(&key["fromMe"])
            && !s(&key["id"]).is_empty()
            && !s(&key["remoteJid"]).is_empty();
        if marked && let Err(error) = self.transport.read(key).await {
            warn!(target: LOG, "[bridge] failed to send read receipt: {error}");
            return Err(Error::failed("Failed to send read receipt"));
        }
        Ok(json!({"success":true,"marked":marked}))
    }

    pub(super) fn delivery(
        &self,
        id: &str,
        chat: &str,
        status: &str,
        timestamp: i64,
        recipient: Option<&str>,
        error: Option<&str>,
    ) {
        let mut state = self.state();
        if !state.sent(id) {
            return;
        }
        let mut update = json!({
            "event":"delivery_status","messageId":id,"chatId":chat,"status":status,"timestamp":timestamp,
        });
        if let Some(recipient) = recipient {
            update["recipientId"] = json!(recipient);
        }
        if let Some(error) = error {
            update["error"] = json!(error);
        }
        state.enqueue(update);
    }

    pub(super) fn log_delivery(data: &Value) {
        let extra = |field: &str, name: &str| {
            data[field]
                .as_str()
                .map_or_else(String::new, |s| format!(" {name}={s}"))
        };
        info!(target: LOG, "[Whatsapp] WhatsApp delivery status: message={} chat={} status={}{} at={}{}",
            s(&data["messageId"]),s(&data["chatId"]),s(&data["status"]),extra("recipientId","recipient"),data["timestamp"],extra("error","error"));
    }
}

fn check_host(headers: &HeaderMap) -> Result<(), Error> {
    let raw = headers
        .get(HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default()
        .trim();
    if raw.is_empty() {
        return Err(Error::bad("Missing Host header"));
    }
    let host = raw
        .rsplit_once(':')
        .map_or(raw, |(h, _)| h)
        .trim_start_matches('[')
        .trim_end_matches(']');
    if !matches!(
        host.to_ascii_lowercase().as_str(),
        "localhost" | "127.0.0.1" | "[::1]" | "::1"
    ) {
        return Err(Error::bad(
            "Invalid Host header. Bridge accepts loopback hosts only.",
        ));
    }
    Ok(())
}

fn proof(headers: &HeaderMap, token: &str) -> Reply {
    let challenge = headers
        .get("x-hermes-bridge-challenge")
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::bad("Missing bridge challenge"))?;
    let proof =
        answer(token, challenge.as_bytes()).ok_or_else(|| Error::failed("Invalid token"))?;
    Ok(json!({"authProof":proof}))
}

pub(super) fn answer(token: &str, challenge: &[u8]) -> Option<String> {
    let mut mac = Hmac::<Sha256>::new_from_slice(token.as_bytes()).ok()?;
    mac.update(challenge);
    Some(base16ct::lower::encode_string(&mac.finalize().into_bytes()))
}

async fn handle(State(bridge): State<Arc<Bridge>>, request: Request) -> Result<Json<Value>, Error> {
    tokio::select! {
        biased;
        ()=bridge.stopping.cancelled()=>Err(Error(StatusCode::SERVICE_UNAVAILABLE,"Not connected".into())),
        result=handle_request(&bridge,request)=>result,
    }
}

async fn handle_request(bridge: &Bridge, request: Request) -> Result<Json<Value>, Error> {
    check_host(request.headers())?;
    let (parts, body) = request.into_parts();
    let route = parts
        .uri
        .path()
        .strip_prefix('/')
        .unwrap_or_default()
        .trim_end_matches('/');
    let token = &bridge.files.token;
    if parts.method == Method::GET && route == "auth-proof" {
        return proof(&parts.headers, token).map(Json);
    }
    let expected = format!("Bearer {token}");
    let authorized = parts
        .headers
        .get(AUTHORIZATION)
        .is_some_and(|a| bool::from(a.as_bytes().ct_eq(expected.as_bytes())));
    if token.is_empty() || !authorized {
        return Err(Error(StatusCode::UNAUTHORIZED, "Unauthorized".to_owned()));
    }
    if parts.method == Method::GET {
        match route {
            "health" => return Ok(Json(bridge.health())),
            "messages" => return Ok(Json(Value::Array(bridge.state().drain()))),
            _ => {
                if let Some(chat) = route.strip_prefix("chat/") {
                    let chat = percent_decode_str(chat)
                        .decode_utf8()
                        .map_err(|e| Error::bad(e.to_string()))?;
                    return Ok(Json(bridge.chat(&chat).await));
                }
            }
        }
    }
    if parts.method == Method::POST {
        let bytes = to_bytes(body, 100 * 1024)
            .await
            .map_err(|e| Error(StatusCode::PAYLOAD_TOO_LARGE, e.to_string()))?;
        let input: Value = serde_json::from_slice(&bytes).map_err(|e| Error::bad(e.to_string()))?;
        return bridge.post(route, &input).await.map(Json);
    }
    Err(Error(StatusCode::NOT_FOUND, "Not Found".to_owned()))
}

static OWNED: Mutex<Vec<std::sync::Weak<Bridge>>> = Mutex::new(Vec::new());

pub(super) fn stop_owned(session: &std::path::Path, port: u16, token: &str) -> bool {
    let mut owned = OWNED.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(bridge) = owned
        .iter()
        .filter_map(std::sync::Weak::upgrade)
        .find(|b| b.files.port == port && b.settings.session == session && b.files.token == token)
    else {
        return false;
    };
    bridge.stopping.cancel();
    owned.retain(|weak| !weak.ptr_eq(&Arc::downgrade(&bridge)));
    true
}

pub(super) fn router(bridge: Arc<Bridge>) -> Router {
    let mut owned = OWNED.lock().unwrap_or_else(PoisonError::into_inner);
    owned.retain(|b| b.strong_count() > 0);
    owned.push(Arc::downgrade(&bridge));
    Router::new().fallback(handle).with_state(bridge)
}
