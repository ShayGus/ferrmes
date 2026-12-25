//! A2A uses Python's `BaseHTTPRequestHandler`, which answers over HTTP/1.0
//! and closes each response, including event streams. See test-kit/HERMES-LICENSE.
mod transport;
use super::{
    Core, protocol,
    rpc::Dispatch,
    security::{self, field},
};
use crate::{python::strip, web_client, wire_json};
use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    extract::{Extension, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, Version, header},
    response::Response,
};
use futures_util::stream;
use hyper::ext::ReasonPhrase;
use serde_json::{Value, json};
use std::{convert::Infallible, net::SocketAddr};
use tokio::sync::mpsc;
pub(super) use transport::Running;

const MAX_BODY: usize = 1_048_576;

#[derive(Clone, Copy)]
enum Length {
    Bytes(usize),
    Negative,
    Invalid,
    TooLarge,
}
#[derive(Clone, Copy)]
struct Source {
    client: SocketAddr,
    #[cfg(target_os = "linux")]
    local: SocketAddr,
    length: Length,
}

fn router(state: Dispatch) -> Router {
    Router::new().fallback(handle).with_state(state)
}

fn response(status: StatusCode, media: &'static str, body: Body) -> Response {
    let mut reply = Response::new(body);
    *reply.version_mut() = Version::HTTP_10;
    *reply.status_mut() = status;
    let headers = reply.headers_mut();
    headers.insert(
        header::SERVER,
        HeaderValue::from_static("BaseHTTP/0.6 Python/3.14.7"),
    );
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(media));
    if status == StatusCode::PAYLOAD_TOO_LARGE {
        reply
            .extensions_mut()
            .insert(ReasonPhrase::from_static(b"Content Too Large"));
    }
    reply
}
pub(super) fn json_response(status: StatusCode, body: &Value) -> Response {
    let data = wire_json::ascii(body);
    let length = data.len();
    let mut reply = response(status, "application/json", Body::from(data));
    reply
        .headers_mut()
        .insert(header::CONTENT_LENGTH, HeaderValue::from(length));
    reply
}
pub(super) fn events() -> (mpsc::Sender<String>, Response) {
    let (tx, rx) = mpsc::channel(8);
    let parts = stream::unfold(rx, |mut rx| async move {
        let next = rx.recv().await?;
        Some((Ok::<_, Infallible>(Bytes::from(next)), rx))
    });
    let mut reply = response(
        StatusCode::OK,
        "text/event-stream",
        Body::from_stream(parts),
    );
    reply
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    (tx, reply)
}

fn unsupported(method: &Method) -> Response {
    let reason = format!("Unsupported method ('{method}')");
    let message = reason
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let data = format!(
        r#"<!DOCTYPE HTML>
<html lang="en">
    <head>
        <meta charset="utf-8">
        <style type="text/css">
            :root {{
                color-scheme: light dark;
            }}
        </style>
        <title>Error response</title>
    </head>
    <body>
        <h1>Error response</h1>
        <p>Error code: 501</p>
        <p>Message: {message}.</p>
        <p>Error code explanation: 501 - Server does not support this operation.</p>
    </body>
</html>
"#
    );
    let length = data.len();
    let mut reply = response(
        StatusCode::NOT_IMPLEMENTED,
        "text/html;charset=utf-8",
        Body::from(data),
    );
    if let Ok(reason) = ReasonPhrase::try_from(reason.into_bytes()) {
        reply.extensions_mut().insert(reason);
    }
    reply
        .headers_mut()
        .insert(header::CONNECTION, HeaderValue::from_static("close"));
    reply
        .headers_mut()
        .insert(header::CONTENT_LENGTH, HeaderValue::from(length));
    reply
}

fn public_url(configured: &str, headers: &HeaderMap) -> String {
    if !configured.is_empty() {
        return configured.to_owned();
    }
    let mut host = field(headers, "x-forwarded-host");
    if host.is_empty() {
        host = field(headers, "host");
    }
    let host = strip(host.split(',').next().unwrap_or_default());
    if host.is_empty() {
        return String::new();
    }
    let raw = field(headers, "x-forwarded-proto");
    let proto = if raw.is_empty() {
        "http"
    } else {
        strip(raw.split(',').next().unwrap_or_default())
    };
    format!("{proto}://{host}/")
}

fn get(core: &Core, source: Source, headers: &HeaderMap, path: &str) -> Response {
    let settings = &core.settings;
    let (agent, sub) = settings.route(path);
    let base = public_url(&settings.public_url, headers);
    let body = match sub.trim_end_matches('/') {
        "/.well-known/agent.json" | "/.well-known/agent-card.json" => {
            settings.card(agent, &base, core.runtime.as_ref())
        }
        "/metrics" => core.metrics().snapshot(core.wire.time()),
        "" | "/health" => {
            let served = settings.security.localhost_only()
                || settings
                    .security
                    .authenticate(headers, source.client.ip())
                    .is_some();
            settings.health(agent, &base, served)
        }
        _ => return json_response(StatusCode::NOT_FOUND, &json!({"error":"not found"})),
    };
    json_response(StatusCode::OK, &body)
}

fn fault(status: StatusCode, code: i32, reason: &str) -> Response {
    json_response(status, &protocol::error(&Value::Null, code, reason))
}
fn denied(message: &str) -> Response {
    fault(StatusCode::FORBIDDEN, protocol::UNAUTHORIZED, message)
}
fn malformed(message: &str) -> Response {
    fault(StatusCode::BAD_REQUEST, protocol::PARSE, message)
}

async fn handle(
    State(service): State<Dispatch>,
    Extension(source): Extension<Source>,
    request: Request,
) -> Response {
    let line = format!(
        "{} {} {:?}",
        request.method(),
        request.uri(),
        request.version()
    );
    let response = respond(service, source, request).await;
    tracing::debug!(target:super::LOG,"A2A http: \"{line}\" {} -",response.status().as_u16());
    response
}

async fn respond(service: Dispatch, source: Source, request: Request) -> Response {
    let settings = &service.core.settings;
    let local = settings.security.localhost_only();
    let (meta, body) = request.into_parts();
    let headers = &meta.headers;
    if local {
        if !security::host_allowed(&field(headers, "host"), &settings.public_url) {
            return denied(
                "Host must be a loopback name or the A2A_PUBLIC_URL host (no A2A token configured)",
            );
        }
        #[cfg(target_os = "linux")]
        if let Some(reason) = super::peer::other_user(source.client, source.local).await {
            return denied(reason);
        }
    }
    let path = meta.uri.path();
    if meta.method == Method::GET {
        return get(&service.core, source, headers, path);
    }
    if meta.method != Method::POST {
        return unsupported(&meta.method);
    }
    let Some(peer) = settings.security.authenticate(headers, source.client.ip()) else {
        return fault(
            StatusCode::UNAUTHORIZED,
            protocol::UNAUTHORIZED,
            "unauthorized",
        );
    };
    if local && let Some(reason) = security::browser_refusal(headers) {
        return denied(reason);
    }
    let bytes = match source.length {
        Length::Invalid => return malformed("parse error"),
        Length::Negative => return malformed("invalid Content-Length"),
        Length::TooLarge => {
            return fault(
                StatusCode::PAYLOAD_TOO_LARGE,
                protocol::PARSE,
                "payload too large",
            );
        }
        Length::Bytes(0) => Bytes::from_static(b"{}"),
        Length::Bytes(length) => match to_bytes(body, length).await {
            Ok(bytes) => bytes,
            Err(_) => return malformed("parse error"),
        },
    };
    let Ok(text) = str::from_utf8(&bytes) else {
        return malformed("parse error");
    };
    let Ok(body) = web_client::json::parse(text) else {
        return malformed("parse error");
    };
    if !body.is_object() {
        return fault(
            StatusCode::BAD_REQUEST,
            protocol::INVALID,
            "JSON-RPC request must be an object",
        );
    }
    let version = field(headers, "a2a-version");
    service.rpc(body, path, strip(&version), peer).await
}
