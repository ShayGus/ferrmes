//! The Bot API uses POST form fields, including JSON-encoded nested
//! objects. Telegram's HTTP status and exception class govern retry safety.
//! Error texts follow Hermes v1.0.8 (MIT, test-kit/HERMES-LICENSE).

use std::{
    sync::{Mutex, PoisonError},
    time::Duration,
};
use tokio::task::JoinSet;
use tracing::warn;

use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use tokio::time::timeout;

use crate::{
    ConnectError, Proxies, SendError,
    httpx::{Body, ErrorKind, Field, HttpError, Response, SizeLimit, Timeouts},
    python::strip,
};

use super::{
    network::{Paths, unsent},
    settings::{MEDIA_WRITE_TIMEOUT, TelegramSettings},
};

const ALL_UPDATES: [&str; 25] = [
    "message",
    "edited_message",
    "channel_post",
    "edited_channel_post",
    "inline_query",
    "chosen_inline_result",
    "callback_query",
    "shipping_query",
    "pre_checkout_query",
    "poll",
    "poll_answer",
    "my_chat_member",
    "chat_member",
    "chat_join_request",
    "chat_boost",
    "removed_chat_boost",
    "message_reaction",
    "message_reaction_count",
    "business_connection",
    "business_message",
    "edited_business_message",
    "deleted_business_messages",
    "purchased_paid_media",
    "managed_bot",
    "guest_message",
];

const STARTUP_FAILED: &str = "Telegram startup failed: ";
const REJECTED: &str = "Telegram bot token rejected: ";
const NEEDS_TOKEN: &str = ". The token is invalid or was revoked — generate a new one with @BotFather and update \
                           TELEGRAM_BOT_TOKEN.";

/// The error inside a text of [`Error::fatal`]. The log of Hermes has it without the words for people.
pub(super) fn cause(text: &str) -> &str {
    let text = text.strip_prefix(STARTUP_FAILED).unwrap_or(text);
    let token = text.strip_prefix(REJECTED);
    let token = token.and_then(|text| text.strip_suffix(NEEDS_TOKEN));
    token.unwrap_or(text)
}

const TIMED_OUT: &str = "Timed out";
const POOL_TIMEOUT: &str = "Pool timeout: All connections in the connection pool are occupied. Request was *not* sent to Telegram. Consider adjusting the connection pool size or the pool timeout.";
const INVALID_RESPONSE: &str = "Invalid server response";

pub(super) struct Api {
    base: String,
    file: String,
    token: String,
    general: Paths,
    polling: Paths,
    timeouts: Timeouts,
    background: Mutex<Option<JoinSet<()>>>,
}

/// PTB sends text fields first, then multipart files.
#[derive(Default)]
pub(super) struct Form {
    pub fields: Vec<(String, String)>,
    pub files: Vec<Upload>,
}

pub(super) struct Upload {
    pub disk: bool,
    pub name: String,
    pub filename: String,
    pub bytes: Vec<u8>,
}

impl Form {
    fn media_budget(&self) -> (Duration, Duration) {
        let size: u64 = self
            .files
            .iter()
            .filter(|f| f.disk)
            .map(|f| f.bytes.len() as u64)
            .sum();
        let extra = Duration::from_secs(size) / 131_072;
        (
            MEDIA_WRITE_TIMEOUT + extra,
            (Duration::from_secs(300) + extra + extra / 2).min(Duration::from_secs(3600)),
        )
    }

    pub fn new() -> Self {
        Self::default()
    }

    pub fn chat(chat: &str) -> Self {
        let mut result = Self::new();
        result.set("chat_id", normalized(chat));
        result
    }

    pub fn set(&mut self, name: &str, value: impl Into<String>) {
        self.fields.push((name.to_owned(), value.into()));
    }

    pub fn set_json(&mut self, name: &str, value: &Value) {
        self.set(name, crate::wire_json::ascii(value));
    }

    pub fn allow_updates(&mut self) {
        self.set_json("allowed_updates", &json!(ALL_UPDATES));
    }

    fn body(&self) -> Body {
        if self.files.is_empty() {
            return Body::Form(self.fields.clone());
        }
        let mut items = self
            .fields
            .iter()
            .map(|(k, v)| Field::Text(k.clone(), v.clone()))
            .collect::<Vec<_>>();
        items.extend(self.files.iter().map(|file| Field::File {
            name: file.name.clone(),
            filename: file.filename.clone(),
            content_type: None,
            scope: crate::python::mime::Scope::IncludeCommon,
            bytes: file.bytes.clone(),
        }));
        Body::Multipart(items)
    }
}

pub(super) fn normalized(chat: &str) -> String {
    let s = strip(chat);
    s.parse::<i64>()
        .map_or_else(|_| s.to_owned(), |id| id.to_string())
}

pub(super) fn is_private(chat: &str) -> bool {
    strip(chat).parse::<i64>().is_ok_and(|id| id > 0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    InvalidToken,
    Forbidden,
    BadRequest,
    Conflict,
    Flood(Duration),
    Unsent,
    Uncertain,
    Server,
    Local,
}

#[derive(Debug, thiserror::Error)]
#[error("{text}")]
pub(super) struct Error {
    pub kind: Kind,
    pub text: String,
}

impl Error {
    pub fn new(kind: Kind, text: impl Into<String>) -> Self {
        Self {
            kind,
            text: text.into(),
        }
    }

    pub fn local(text: impl Into<String>) -> Self {
        Self::new(Kind::Local, text)
    }

    pub fn fatal(&self) -> ConnectError {
        if matches!(self.kind, Kind::Forbidden | Kind::InvalidToken) {
            ConnectError::Fatal {
                code: "telegram_auth_error",
                is_retryable: false,
                text: format!("{REJECTED}{}{NEEDS_TOKEN}", self.text),
            }
        } else {
            ConnectError::Fatal {
                code: "telegram_connect_error",
                is_retryable: true,
                text: format!("{STARTUP_FAILED}{}", self.text),
            }
        }
    }

    /// `TimedOut` of python-telegram-bot.
    pub fn is_timeout(&self) -> bool {
        self.text == TIMED_OUT || self.text == POOL_TIMEOUT
    }

    /// `_looks_like_network_error`: a new connection can help.
    pub fn is_network(&self) -> bool {
        matches!(self.kind, Kind::Unsent | Kind::Uncertain | Kind::Server)
            && self.text != INVALID_RESPONSE
    }

    pub fn has(&self, words: &[&str]) -> bool {
        let text = self.text.to_lowercase();
        words.iter().any(|word| text.contains(word))
    }

    pub fn bad_format(&self) -> bool {
        matches!(self.kind, Kind::BadRequest | Kind::Local)
            && self.has(&["parse", "markdown", "html", "entit"])
    }

    pub fn capability(&self) -> bool {
        self.kind == Kind::InvalidToken
            || self.has(&["no such method"])
            || self.has(&["method", "endpoint"]) && self.has(&["not found", "does not exist"])
    }

    pub fn thread_not_found(&self) -> bool {
        self.has(&["thread not found"])
    }
    pub fn topic_gone(&self, chat: &str) -> bool {
        self.kind == Kind::BadRequest
            && (self.thread_not_found()
                || is_private(chat)
                    && self.has(&["topic_deleted", "topic not found", "direct_messages_topic"]))
    }

    pub fn missing_anchor(&self) -> bool {
        self.kind == Kind::BadRequest
            && self.has(&["message to be replied not found", "reply message not found"])
    }

    pub fn rich_retry_after(&self) -> Option<Duration> {
        static RETRY: std::sync::LazyLock<Option<regex::Regex>> =
            std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)retry\s+(?:in\s+)?(\d+)").ok());
        if let Kind::Flood(wait) = self.kind {
            return Some(wait);
        }
        RETRY.as_ref()?.captures(&self.text)?[1]
            .parse()
            .ok()
            .map(Duration::from_secs)
    }

    pub fn delivery(self, chat: &str) -> SendError {
        if self.has(&["message_too_long", "too long"]) {
            return SendError::new("message_too_long");
        }
        let target = strip(chat);
        let named = target.strip_prefix('@').is_some_and(|name| {
            (4..=32).contains(&name.len())
                && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        });
        let hint = named && self.has(&["chat not found"]);
        let mut text = self.text;
        if hint {
            text = format!(
                "{}. Telegram resolves '{target}' only when it is a public channel or supergroup, never a private chat. Use the numeric chat id instead (for the home channel: send /sethome in that chat, or set TELEGRAM_HOME_CHANNEL to the id).",
                text.trim_end_matches(['.', ' '])
            );
        }
        SendError {
            is_retryable: self.kind != Kind::Uncertain,
            is_final: self.kind == Kind::Uncertain,
            raw_response: (self.kind == Kind::Uncertain)
                .then(|| Box::new(json!({"delivery_uncertain":true}))),
            ..SendError::new(text)
        }
    }
}

fn message(raw: &str) -> String {
    let mut text = raw;
    for prefix in ["Error: ", "[Error]: ", "Bad Request: "] {
        if let Some(s) = text.strip_prefix(prefix) {
            text = s;
        }
    }
    if text == raw {
        return text.to_owned();
    }
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first
            .to_uppercase()
            .chain(chars.flat_map(char::to_lowercase))
            .collect()
    })
}

fn token_label(token: &str) -> String {
    token
        .split_once(':')
        .filter(|(id, _)| id.bytes().all(|c| c.is_ascii_digit()))
        .map_or_else(|| "***".to_owned(), |(id, _)| format!("{id}:***"))
}

pub(super) fn sanitized(text: &str, token: &str) -> String {
    let text = if token.is_empty() {
        text.to_owned()
    } else {
        text.replace(token, &token_label(token))
    };
    // A proxy URL can appear in an exception before a request is made.
    // Suppress userinfo on all URL schemes, including percent-encoded data.
    if !text.contains('@') {
        return text;
    }
    let mut safe = String::new();
    let mut rest = text.as_str();
    while let Some((left, after)) = rest.split_once("://") {
        safe.push_str(left);
        safe.push_str("://");
        let end = after
            .find(|c: char| c.is_whitespace() || matches!(c, '/' | '?' | '#'))
            .unwrap_or(after.len());
        let authority = &after[..end];
        safe.push_str(
            authority
                .rsplit_once('@')
                .map_or(authority, |(_, host)| host),
        );
        rest = &after[end..];
    }
    safe.push_str(rest);
    safe
}

fn transport_error(error: &HttpError, token: &str) -> Error {
    let kind = if unsent(error.kind) {
        Kind::Unsent
    } else {
        Kind::Uncertain
    };
    let text = match error.kind {
        ErrorKind::PoolTimeout => POOL_TIMEOUT.to_owned(),
        ErrorKind::ConnectTimeout | ErrorKind::ReadTimeout | ErrorKind::WriteTimeout => {
            TIMED_OUT.to_owned()
        }
        _ => format!(
            "httpx.{}: {}",
            error.kind.as_str(),
            sanitized(&error.text, token)
        ),
    };
    Error::new(kind, text)
}

fn decode(response: &Response, token: &str) -> Result<Value, Error> {
    let status = response.status;
    let parsed = response.json();
    if (200..300).contains(&status) {
        return parsed
            .map(|mut data| data["result"].take())
            .map_err(|_| Error::new(Kind::Uncertain, INVALID_RESPONSE));
    }
    let reason = StatusCode::from_u16(status)
        .ok()
        .and_then(|s| s.canonical_reason())
        .unwrap_or("Unknown HTTPError");
    let fallback = format!("{reason} ({status})");
    let Ok(data) = parsed else {
        return Err(Error::new(
            Kind::Uncertain,
            format!("{fallback}. Parsing the server response failed"),
        ));
    };
    if let Some(wait) = data["parameters"]["retry_after"]
        .as_u64()
        .filter(|n| *n > 0)
    {
        return Err(Error::new(
            Kind::Flood(Duration::from_secs(wait)),
            format!("Flood control exceeded. Retry in {wait} seconds"),
        ));
    }
    if let Some(id) = data["parameters"]["migrate_to_chat_id"].as_i64() {
        return Err(Error::local(format!(
            "Group migrated to supergroup. New chat id: {id}"
        )));
    }
    let class = match status {
        400 => Kind::BadRequest,
        401 | 404 => Kind::InvalidToken,
        403 => Kind::Forbidden,
        409 => Kind::Conflict,
        504 => Kind::Uncertain,
        _ => Kind::Server,
    };
    let description = data["description"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(&fallback);
    Err(Error::new(class, sanitized(&message(description), token)))
}

fn with_token(base: &str, token: &str) -> String {
    if base.contains("{token}") {
        base.replace("{token}", token)
    } else {
        format!("{base}{token}")
    }
}

impl Api {
    pub async fn new(
        settings: &TelegramSettings,
        proxies: Option<&Proxies>,
    ) -> Result<Self, Error> {
        let network = &settings.network;
        let token = settings.token.clone();
        let (general, polling) = Paths::pair(network, proxies)
            .await
            .map_err(|err| transport_error(&err, &token))?;
        let api = network
            .base
            .as_ref()
            .map_or("https://api.telegram.org/bot", |b| &b.api);
        let file = network
            .base
            .as_ref()
            .map_or("https://api.telegram.org/file/bot", |b| &b.file);
        Ok(Self {
            base: with_token(api, &token),
            file: with_token(file, &token),
            token,
            general,
            polling,
            timeouts: network.timeouts,
            background: Mutex::new(Some(JoinSet::new())),
        })
    }

    pub async fn call(&self, operation: &str, form: &Form) -> Result<Value, Error> {
        self.post(operation, form, false).await
    }

    pub async fn post(
        &self,
        operation: &str,
        form: &Form,
        standalone_media: bool,
    ) -> Result<Value, Error> {
        let url = format!("{}/{operation}", self.base);
        let mut limits = self.timeouts;
        let paths = if operation == "getUpdates" {
            let seconds = form
                .fields
                .iter()
                .find_map(|(k, v)| if k == "timeout" { v.parse().ok() } else { None })
                .unwrap_or(0);
            limits.read = limits.read.saturating_add(Duration::from_secs(seconds));
            &self.polling
        } else {
            &self.general
        };
        let deadline = if matches!(
            operation,
            "sendPhoto"
                | "sendAnimation"
                | "sendVoice"
                | "sendAudio"
                | "sendVideo"
                | "sendDocument"
                | "sendMediaGroup"
        ) {
            let (budget, deadline) = form.media_budget();
            limits.read = budget;
            limits.write = budget;
            // The one-shot file sender uses only PTB's per-phase budgets.
            (!standalone_media).then_some(deadline)
        } else if operation == "getUpdates" {
            // Leave the 150 second stall diagnosis to the heartbeat.
            Some(Duration::from_secs(300))
        } else {
            Some(Duration::from_secs(30))
        };
        let body = || form.body();
        let request = paths.request(&url, Method::POST, &body, limits, None);
        #[cfg(test)]
        super::tests::uploads::observe_budget(operation, limits, deadline);
        let result = match deadline {
            Some(deadline) => timeout(deadline, request)
                .await
                .map_err(|_| Error::new(Kind::Uncertain, TIMED_OUT))?,
            None => request.await,
        }
        .map_err(|err| transport_error(&err, &self.token))?;
        decode(&result, &self.token)
    }

    pub async fn reset_polling(&self, general: bool) {
        if general
            && timeout(Duration::from_secs(15), self.general.renew())
                .await
                .is_err()
        {
            warn!("Telegram general pool renewal timed out");
        }
        if timeout(Duration::from_secs(15), self.polling.renew())
            .await
            .is_err()
        {
            warn!("Telegram polling pool renewal timed out");
        }
    }

    pub async fn identify(&self) -> Result<super::entities::Bot, Error> {
        let info = self.call("getMe", &Form::new()).await.map_err(|error| {
            if error.kind == Kind::InvalidToken {
                Error::new(
                    Kind::InvalidToken,
                    format!(
                        "The token `{}` was rejected by the server.",
                        token_label(&self.token)
                    ),
                )
            } else {
                error
            }
        })?;
        let Some(id) = info["id"].as_u64() else {
            return Err(Error::local(INVALID_RESPONSE));
        };
        Ok(super::entities::Bot::new(
            id,
            info["username"].as_str().unwrap_or_default(),
        ))
    }

    pub async fn poll(&self, offset: i64, seconds: u64) -> Result<Vec<Value>, Error> {
        let mut form = Form::new();
        form.set("timeout", seconds.to_string());
        form.set("offset", offset.to_string());
        form.allow_updates();
        match self.call("getUpdates", &form).await? {
            Value::Array(messages) => Ok(messages),
            _ => Err(Error::local(INVALID_RESPONSE)),
        }
    }

    pub async fn download(&self, path: &str, limit: SizeLimit) -> Result<Vec<u8>, Error> {
        let url = format!("{}/{path}", self.file);
        let response = self
            .general
            .request(
                &url,
                Method::GET,
                &|| Body::Empty,
                self.timeouts,
                Some(limit),
            )
            .await
            .map_err(|err| transport_error(&err, &self.token))?;
        if (200..300).contains(&response.status) {
            return Ok(response.body);
        }
        decode(&response, &self.token)?;
        Err(Error::local("Invalid file response"))
    }

    /// Optional UI hints and deferred deletes belong to this connection.
    /// Disconnect stops them before closing either HTTP pool.
    pub fn spawn(&self, task: impl Future<Output = ()> + Send + 'static) {
        let mut guard = self
            .background
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(set) = guard.as_mut() {
            while let Some(result) = set.try_join_next() {
                if let Err(err) = result {
                    warn!("Telegram background task failed: {err}");
                }
            }
            set.spawn(task);
        }
    }

    pub async fn finish_background(&self) {
        let pending = self
            .background
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(set) = pending {
            set.join_all().await;
        }
    }

    pub async fn close(&self) {
        let pending = self
            .background
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(mut set) = pending {
            set.shutdown().await;
        }

        tokio::join!(self.general.close(), self.polling.close());
    }
}

#[test]
fn hermes_media_budget_counts_disk_album_and_thumbnail_only() {
    let mut form = Form::new();
    assert_eq!(
        form.media_budget(),
        (Duration::from_secs(60), Duration::from_secs(300))
    );
    for (name, disk) in [("photo", true), ("thumbnail", true), ("document", false)] {
        form.files.push(Upload {
            disk,
            name: name.into(),
            filename: name.into(),
            bytes: vec![0; 65536],
        });
    }
    assert_eq!(
        form.media_budget(),
        (Duration::from_secs(61), Duration::from_millis(301_500))
    );
}
