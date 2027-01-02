//! The web server that Meta calls: once to check the address, and then with each message.

use std::{
    net::SocketAddr,
    sync::{Arc, atomic::Ordering},
};

use axum::{
    Router,
    extract::{ConnectInfo, RawQuery, Request, State},
    http::{StatusCode, header::CONTENT_TYPE},
    response::{IntoResponse, Response},
    routing::get,
};
use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};
use rustpython_wtf8::{CodePoint, Wtf8Buf};
use serde_json::json;
use subtle::ConstantTimeEq as _;
use tracing::{error, warn};

use super::{Account, LOG};
use crate::{
    ConnectError,
    listener::{self, ReadError, read_body},
    python::strip,
    web_client::json::parse,
    webhooks::hmac_sha256,
    wire_json,
};

/// Meta sends no longer message.
const LONGEST_MESSAGE: usize = 3 * 1024 * 1024;
const SIGNATURE: &str = "X-Hub-Signature-256";
/// The signs that an address never has in this form.
const QUOTED: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'[')
    .add(b'\\')
    .add(b']')
    .add(b'^')
    .add(b'`')
    .add(b'|');

pub(super) fn routes(account: &Arc<Account>) -> Result<Router, ConnectError> {
    let (path, health) = (&account.settings.path, &account.settings.health_path);
    if path == health {
        return Err(ConnectError::Connection(
            "Added route will never be executed, method GET is already registered".to_owned(),
        ));
    }
    let route = |path: &str| {
        let path = utf8_percent_encode(path, QUOTED).to_string();
        path.replace('{', "{{").replace('}', "}}")
    };
    Ok(Router::new()
        // A path of the owner can have each sign.
        .without_v07_checks()
        .route(&route(health), get(show_health))
        .route(&route(path), get(verify).post(receive))
        .with_state(Arc::clone(account)))
}

async fn show_health(State(account): State<Arc<Account>>) -> Response {
    let settings = &account.settings;
    let health = json!({
        "status": "ok",
        "platform": "whatsapp_cloud",
        "phone_number_id": settings.phone_number_id,
        "webhook_path": settings.path,
        "verify_token_configured": !settings.verify_token.is_empty(),
        "app_secret_configured": !settings.app_secret.is_empty(),
        "ffmpeg_present": settings.ffmpeg.is_some(),
        "accepted": account.accepted.load(Ordering::Relaxed),
        "duplicates": account.duplicates.load(Ordering::Relaxed),
        "rejected_signature": account.wrong_signatures.load(Ordering::Relaxed),
    });
    let content_type = [(CONTENT_TYPE, "application/json; charset=utf-8")];
    (content_type, wire_json::ascii(&health)).into_response()
}

/// Meta asks if this address belongs to the owner of the account. The answer is the word that Meta sent.
async fn verify(State(account): State<Arc<Account>>, RawQuery(query): RawQuery) -> Response {
    let token = &account.settings.verify_token;
    // Without a token of its own, each stranger could bring messages here.
    if token.is_empty() {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "verify_token not configured",
        )
            .into_response();
    }
    let query = query.unwrap_or_default();
    let field = |name| {
        let mut fields = form_urlencoded::parse(query.as_bytes());
        fields
            .find(|(field, _)| field == name)
            .map_or_else(String::new, |(_, value)| value.into_owned())
    };
    if field("hub.mode") != "subscribe" {
        return (StatusCode::BAD_REQUEST, "bad mode").into_response();
    }
    if !bool::from(field("hub.verify_token").as_bytes().ct_eq(token.as_bytes())) {
        return (StatusCode::FORBIDDEN, "verify_token mismatch").into_response();
    }
    let challenge = field("hub.challenge");
    if challenge.is_empty() {
        return (StatusCode::BAD_REQUEST, "missing challenge").into_response();
    }
    challenge.into_response()
}

fn empty(status: StatusCode) -> Response {
    status.into_response()
}

/// Takes messages. Meta tries for days until it gets 200, so each message with the right signature gets that.
async fn receive(
    State(account): State<Arc<Account>>,
    client: ConnectInfo<SocketAddr>,
    request: Request,
) -> Response {
    let (head, body) = request.into_parts();
    let body = match read_body(&head.headers, body, LONGEST_MESSAGE).await {
        Ok(body) => body,
        Err(ReadError::TooLarge) => return empty(StatusCode::PAYLOAD_TOO_LARGE),
        Err(ReadError::Broken(_)) => return empty(StatusCode::BAD_REQUEST),
    };
    let secret = &account.settings.app_secret;
    if secret.is_empty() {
        error!(
            target: LOG,
            "[whatsapp_cloud] webhook POST refused: app_secret unset. Set WHATSAPP_CLOUD_APP_SECRET to enable inbound \
             delivery.",
        );
        return (StatusCode::SERVICE_UNAVAILABLE, "app_secret not configured").into_response();
    }
    let raw_signature = head
        .headers
        .get(SIGNATURE)
        .map_or_default(reqwest::header::HeaderValue::as_bytes);
    let valid_sig = std::str::from_utf8(raw_signature)
        .is_ok_and(|signature| is_signed(secret, &body, signature));
    if !valid_sig {
        account.wrong_signatures.fetch_add(1, Ordering::Relaxed);
        warn!(
            target: LOG,
            "[whatsapp_cloud] rejected webhook: invalid X-Hub-Signature-256 (header={}, body_len={})",
            header_repr(raw_signature),
            body.len(),
        );
        return empty(StatusCode::UNAUTHORIZED);
    }
    let text = ferrmes_types::decode_json_text(&body);
    let Some(payload) = text.and_then(|text| parse(&text.to_string_lossy()).ok()) else {
        warn!(target: LOG, "[whatsapp_cloud] webhook body is not valid JSON");
        return empty(StatusCode::BAD_REQUEST);
    };
    if !payload.is_object() {
        return empty(StatusCode::BAD_REQUEST);
    }
    // Meta can hang up before a file is here. The message is known by then, so nobody would take it a second time.
    let taken = tokio::spawn(async move { account.take(&payload).await });
    match taken.await {
        Ok(Ok(())) => empty(StatusCode::OK),
        Ok(Err(error)) => listener::fault_of(client.0.ip(), error.kind, &error),
        Err(error) => listener::fault(client.0.ip(), &error),
    }
}

/// `repr(header)` as `aiohttp` decodes raw header bytes (`utf-8` with `surrogateescape`).
fn header_repr(bytes: &[u8]) -> String {
    let mut text = Wtf8Buf::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        text.push_str(chunk.valid());
        for &byte in chunk.invalid() {
            if let Some(code_point) = CodePoint::from_u32(0xdc00 | u32::from(byte)) {
                text.push(code_point);
            }
        }
    }
    ferrmes_types::str_repr(&text)
}

/// Whether Meta wrote the message (`_verify_signature`).
fn is_signed(secret: &str, body: &[u8], header: &str) -> bool {
    let Some(given) = header.strip_prefix("sha256=").map(strip) else {
        return false;
    };
    hmac_sha256(secret.as_bytes(), &[body]).is_some_and(|right| {
        let right = base16ct::lower::encode_string(&right);
        given
            .to_lowercase()
            .as_bytes()
            .ct_eq(right.as_bytes())
            .into()
    })
}
