use std::{
    net::SocketAddr,
    str,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, SystemTime},
};

use axum::{
    Router,
    body::{Body, to_bytes},
    extract::{ConnectInfo, Request, State},
    http::{
        HeaderMap, StatusCode,
        header::{CONTENT_LENGTH, CONTENT_TYPE},
    },
    response::{IntoResponse, Response},
    routing::{get, post},
};
use http_body_util::LengthLimitError;
use indexmap::IndexMap;
use tracing::{debug, error, info, warn};

use super::{LOG, SmsSettings, signature};
use crate::{
    Gateway, MessageEvent, MessageKind, Platform, RawMessage, SeenMessages, SessionSource,
    listener::{self, ClientIsGone},
    python,
    send::hide_phone,
    url::UrlError,
};

/// The messages of Twilio are small.
const LONGEST_FORM: usize = 65_536;
/// The signature has no time in it, so only the id shows that a message is old.
const KEEPS_IDS_FOR: Duration = Duration::from_hours(24);
/// The answers go out with the REST API, so the web hook answers nothing.
const EMPTY_ANSWER: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Response></Response>"#;

type Form = IndexMap<String, Vec<String>>;

/// Takes the messages that Twilio brings.
pub(super) struct WebHook {
    auth_token: String,
    phone_number: String,
    url: String,
    bots: Vec<String>,
    gateway: Arc<dyn Gateway>,
    seen: Mutex<SeenMessages>,
}

pub(super) fn routes(web_hook: Arc<WebHook>) -> Router {
    Router::new()
        .route("/webhooks/twilio", post(receive))
        .route("/health", get(async || "ok"))
        .with_state(web_hook)
}

async fn receive(
    State(web_hook): State<Arc<WebHook>>,
    client: ConnectInfo<SocketAddr>,
    request: Request,
) -> Response {
    let (head, body) = request.into_parts();
    if declared_length(&head.headers).is_some_and(|length| length > LONGEST_FORM) {
        return answer(StatusCode::PAYLOAD_TOO_LARGE);
    }
    let form = match read_form(body).await {
        Ok(form) => form,
        Err(error) => {
            error!(target: LOG, "[sms] webhook parse error: {error}");
            let mut answer = answer(StatusCode::BAD_REQUEST);
            if let FormError::ConnectionLost = error {
                answer.extensions_mut().insert(ClientIsGone);
            }
            return answer;
        }
    };
    match web_hook.check_signature(&head.headers, &form) {
        Ok(()) => {}
        Err(Rejection::Broken(error)) => return listener::fault(client.0.ip(), &error),
        Err(reason) => {
            warn!(target: LOG, "[sms] Rejected: {reason}");
            return answer(StatusCode::FORBIDDEN);
        }
    }
    web_hook.take(form);
    answer(StatusCode::OK)
}

fn declared_length(headers: &HeaderMap) -> Option<usize> {
    headers.get(CONTENT_LENGTH)?.to_str().ok()?.parse().ok()
}

fn answer(status: StatusCode) -> Response {
    let content_type = [(CONTENT_TYPE, "application/xml; charset=utf-8")];
    (status, content_type, EMPTY_ANSWER).into_response()
}

/// Twilio did not send a form that can be read. The texts are the ones of Python.
#[derive(Debug, thiserror::Error)]
enum FormError {
    #[error("Content Too Large")]
    TooLarge,
    #[error("Connection lost")]
    ConnectionLost,
    #[error("{0}")]
    Encoding(String),
}

async fn read_form(body: Body) -> Result<Form, FormError> {
    let body = to_bytes(body, LONGEST_FORM).await.map_err(|error| {
        if error.into_inner().is::<LengthLimitError>() {
            FormError::TooLarge
        } else {
            FormError::ConnectionLost
        }
    })?;
    let text = str::from_utf8(&body)
        .map_err(|error| FormError::Encoding(python::utf8_error(&body, error)))?;
    let mut form = Form::new();
    for (name, value) in form_urlencoded::parse(text.as_bytes()) {
        form.entry(name.into_owned())
            .or_default()
            .push(value.into_owned());
    }
    Ok(form)
}

/// The message can be from somebody else than Twilio.
#[derive(Debug, thiserror::Error)]
enum Rejection {
    #[error("missing X-Twilio-Signature header")]
    NoSignature,
    #[error("invalid Twilio signature")]
    WrongSignature,
    /// The address in the settings is wrong.
    #[error(transparent)]
    Broken(#[from] UrlError),
}

impl WebHook {
    pub(super) fn new(settings: &SmsSettings, gateway: Arc<dyn Gateway>) -> Self {
        Self {
            auth_token: settings.auth_token.clone(),
            phone_number: settings.phone_number.clone(),
            url: settings.web_hook_url.clone(),
            bots: settings.bots.clone(),
            gateway,
            seen: Mutex::new(SeenMessages::new(SeenMessages::MOST, KEEPS_IDS_FOR)),
        }
    }

    /// Knows the messages that `previous` took, because Twilio can send one again.
    pub(super) fn take_seen_from(&self, previous: &Self) {
        let previous = previous.seen.lock();
        let previous = previous.unwrap_or_else(PoisonError::into_inner);
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        seen.absorb(&previous, SystemTime::now());
    }

    fn check_signature(&self, headers: &HeaderMap, form: &Form) -> Result<(), Rejection> {
        if self.url.is_empty() {
            return Ok(());
        }
        let signature = headers
            .get("X-Twilio-Signature")
            .filter(|signature| !signature.is_empty())
            .ok_or(Rejection::NoSignature)?;
        if signature::is_valid(&self.auth_token, &self.url, form, signature.as_bytes())? {
            Ok(())
        } else {
            Err(Rejection::WrongSignature)
        }
    }

    /// Gives a message to the gateway, if it is a new one from somebody else.
    fn take(&self, form: Form) {
        let value = |name| {
            let value = form.get(name).and_then(|values| values.first());
            python::strip(value.map_or("", String::as_str)).to_owned()
        };
        let (from, to, text, message_id) = (
            value("From"),
            value("To"),
            value("Body"),
            value("MessageSid"),
        );
        if from.is_empty() || text.is_empty() {
            return;
        }
        if from == self.phone_number {
            debug!(target: LOG, "[sms] ignoring echo from own number {}", hide_phone(&from));
            return;
        }
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        if seen.is_repeat(&message_id, SystemTime::now()) {
            info!(target: LOG, "[sms] ignoring repeat MessageSid {message_id}");
            return;
        }
        drop(seen);
        info!(
            target: LOG,
            "[sms] inbound from {} -> {} ({} chars)",
            hide_phone(&from),
            hide_phone(&to),
            text.chars().count(),
        );
        self.gateway.handle_message(MessageEvent::new(
            SessionSource {
                chat_name: Some(from.clone()),
                user_id: Some(from.clone()),
                user_name: Some(from.clone()),
                is_bot: self.bots.contains(&from),
                message_id: Some(message_id).filter(|id| !id.is_empty()),
                ..SessionSource::new(Platform::Sms, from)
            },
            text,
            MessageKind::Text,
            RawMessage::Form(form),
        ));
    }
}
