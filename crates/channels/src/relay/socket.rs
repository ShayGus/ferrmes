//! HTTP/1.1 upgrade and RFC 7692 negotiation. The HTTP client owns dialing,
//! certificate verification and proxies. The upgraded socket is owned by one
//! reader/writer for the lifetime of this connection.

use super::{
    RelaySettings,
    http::{Route, authorize, redirect_url, require_tls, wire_json},
};
use crate::{ConnectError, python::strip, url::SplitUrl};
use futures_util::SinkExt as _;
use http_body_util::Full;
use hyper::{
    Request, Response,
    body::{Bytes, Incoming},
    header::{
        CONNECTION, LOCATION, SEC_WEBSOCKET_ACCEPT, SEC_WEBSOCKET_EXTENSIONS, SEC_WEBSOCKET_KEY,
        SEC_WEBSOCKET_PROTOCOL, SEC_WEBSOCKET_VERSION, UPGRADE, USER_AGENT,
    },
    upgrade::Upgraded,
};
use hyper_util::rt::TokioIo;
use reqwest::Url;
use std::{
    collections::HashSet,
    sync::{LazyLock, Mutex, PoisonError},
    time::Duration,
};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::handshake::{client::generate_key, derive_accept_key};
use yawc::{Frame, Options, Role, WebSocket};

pub(super) type Socket = WebSocket<TokioIo<Upgraded>>;

pub(super) const OFFER: &str = "permessage-deflate; client_max_window_bits";
pub(super) const AGENT: &str = "Python/3.14 websockets/15.0.1";
const MAX_REDIRECTS: usize = 10;
const LIMIT: usize = 1024 * 1024;

// A gateway watcher creates a new adapter for each failed boot. A 4401 when
// no credentials were sent must survive that recreation, until registration.
static REFUSED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

pub(super) fn dial_url(value: &str) -> String {
    let raw = strip(value).trim_end_matches('/');
    let mut url = if let Some(rest) = raw.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = raw.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        raw.to_owned()
    };
    if !url.ends_with("/relay") {
        url.push_str("/relay");
    }
    url
}

impl RelaySettings {
    /// Called on platform registration. Recreating a transport for an ordinary
    /// connection retry must not clear a known unauthenticated refusal.
    pub fn register(&self) -> bool {
        let Some(url) = self.url() else {
            return false;
        };
        REFUSED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&dial_url(&url));
        true
    }

    pub(super) fn credentials_missing(&self, url: &str) -> ConnectError {
        REFUSED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(url.into());
        let mut text="relay not connected: the connector requires per-gateway credentials and none were issued; self-provision keeps retrying".to_owned();
        if let Some(problem) = self.provision_problem() {
            text.push_str(" (last provision error: ");
            text.push_str(&problem);
            text.push(')');
        }
        ConnectError::Fatal {
            code: "relay_credentials_missing",
            text,
            is_retryable: true,
        }
    }
}

/// The time of a dial with its redirects.
const HANDSHAKE: Duration = Duration::from_secs(10);

pub(super) async fn dial(
    settings: &RelaySettings,
    url: &str,
    handshake_seen: bool,
) -> Result<(Socket, bool), ConnectError> {
    let token = settings.credentials().map(|c| c.upgrade_token());
    if token.is_some() {
        require_tls(url).map_err(|message| {
            ConnectError::Connection(format!(
                "relay not dialed with credentials: GATEWAY_RELAY_URL {message}"
            ))
        })?;
    } else if !handshake_seen
        && REFUSED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(url)
    {
        return Err(settings.credentials_missing(url));
    }
    let socket = timeout(HANDSHAKE, upgrade(settings, url, token.as_deref()))
        .await
        .map_err(|_| ConnectError::Connection("timed out during opening handshake".into()))?
        .map_err(ConnectError::Connection)?;
    Ok((socket, token.is_some()))
}

pub(super) fn options() -> Options {
    // yawc rejects len >= limit. Python accepts exactly 1 MiB.
    Options::default()
        .with_balanced_compression()
        .with_utf8()
        .with_limits(LIMIT + 1, LIMIT + 1)
}

enum Upgrade {
    Connected(Box<Socket>),
    Redirect(String),
}

async fn upgrade(
    settings: &RelaySettings,
    url: &str,
    token: Option<&str>,
) -> Result<Socket, String> {
    let mut target = Url::parse(url).map_err(|e| e.to_string())?;
    let route = if token.is_some() {
        Route::AuthenticatedWebSocket
    } else {
        Route::WebSocket
    };
    for _ in 0..MAX_REDIRECTS {
        let secure = match target.scheme() {
            "wss" => true,
            "ws" => false,
            _ => return Err("relay websocket address must use ws:// or wss://".into()),
        };
        if target.fragment().is_some() {
            return Err("relay websocket address must not contain a fragment".into());
        }
        if token.is_some() {
            require_tls(target.as_str())?;
        }
        let mut http = target.clone();
        http.set_scheme(if secure { "https" } else { "http" })
            .map_err(|()| "invalid upgrade scheme")?;
        let key = generate_key();
        let mut request = Request::get(http.as_str())
            .header(CONNECTION, "Upgrade")
            .header(UPGRADE, "websocket")
            .header(SEC_WEBSOCKET_VERSION, "13")
            .header(SEC_WEBSOCKET_KEY, &key)
            .header(SEC_WEBSOCKET_EXTENSIONS, OFFER)
            .header(USER_AGENT, AGENT)
            .body(Full::new(Bytes::new()))
            .map_err(|e| e.to_string())?;
        if let Some(token) = token {
            authorize(request.headers_mut(), token)?;
        }
        let outcome = settings
            .exchange(
                &http,
                route,
                // The limit of the whole handshake ends first, with its own text.
                HANDSHAKE * 2,
                request,
                async |response| upgrade_response(response, &key).await,
            )
            .await
            .map_err(|error| error.text)??;
        let location = match outcome {
            Upgrade::Connected(socket) => return Ok(*socket),
            Upgrade::Redirect(location) => location,
        };
        target = redirected(&target, &location, token.is_some())?;
    }
    Err("more than 10 redirects".into())
}

/// The address that a redirect leads to, with the errors of websockets 15.0.1 and of `_TlsOrLoopbackHops`.
fn redirected(from: &Url, location: &str, has_token: bool) -> Result<Url, String> {
    let uri = redirect_url(from, location, None)?;
    let target = Url::parse(&uri).map_err(|e| e.to_string())?;
    let is_plain = match target.scheme() {
        "wss" => false,
        "ws" => true,
        _ => return Err(format!("{uri} isn't a valid URI: scheme isn't ws or wss")),
    };
    if target.fragment().is_some() {
        return Err(format!(
            "{uri} isn't a valid URI: fragment identifier is meaningless"
        ));
    }
    if is_plain && from.scheme() == "wss" {
        return Err(format!("cannot follow redirect to non-secure URI {uri}"));
    }
    if has_token && require_tls(&uri).is_err() {
        let host = SplitUrl::new(&uri).ok().and_then(|url| url.host());
        let host = host.unwrap_or_default();
        return Err(format!(
            "relay redirect to ws://{host} refused: credentials go only over wss:// or to localhost"
        ));
    }
    Ok(target)
}

async fn upgrade_response(response: Response<Incoming>, key: &str) -> Result<Upgrade, String> {
    let code = response.status().as_u16();
    let location = response.headers().get(LOCATION);
    if matches!(code, 300..=303 | 307 | 308)
        && let Some(location) = location.and_then(|value| value.to_str().ok())
    {
        return Ok(Upgrade::Redirect(location.to_owned()));
    }
    if code != 101 {
        return Err(format!("server rejected WebSocket connection: HTTP {code}"));
    }

    let headers = response.headers();
    let connection = headers
        .get_all(CONNECTION)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|part| part.trim().eq_ignore_ascii_case("upgrade"));
    let upgrade = headers
        .get(UPGRADE)
        .is_some_and(|value| value.as_bytes().eq_ignore_ascii_case(b"websocket"));
    let digest = derive_accept_key(key.as_bytes());
    if !connection
        || !upgrade
        || headers.get_all(UPGRADE).iter().count() != 1
        || headers.get_all(SEC_WEBSOCKET_ACCEPT).iter().count() != 1
        || headers
            .get(SEC_WEBSOCKET_ACCEPT)
            .and_then(|v| v.to_str().ok())
            != Some(digest.as_str())
        || headers.contains_key(SEC_WEBSOCKET_PROTOCOL)
    {
        return Err("invalid relay websocket upgrade".into());
    }
    if headers.get_all(SEC_WEBSOCKET_EXTENSIONS).iter().count() > 1 {
        return Err("duplicate WebSocket extensions".into());
    }
    let extension = headers
        .get(SEC_WEBSOCKET_EXTENSIONS)
        .map(|v| v.to_str().map_err(|_| "invalid WebSocket extensions"))
        .transpose()?;
    let extension = extension.map(validate_extensions).transpose()?;
    let socket = hyper::upgrade::on(response)
        .await
        .map_err(|e| e.to_string())?;
    let socket = WebSocket::from_stream_with_extensions(
        TokioIo::new(socket),
        Role::Client,
        extension.as_deref(),
        options(),
    )
    .map_err(|e| e.to_string())?;
    Ok(Upgrade::Connected(Box::new(socket)))
}

pub(super) fn validate_extensions(value: &str) -> Result<String, String> {
    let value = value.trim_matches([',', ' ', '\t']);
    let mut parameters = value.split(';').map(str::trim);
    if parameters.next() != Some("permessage-deflate") {
        return Err("unoffered WebSocket extension".into());
    }
    let mut seen = HashSet::new();
    let mut negotiated = "permessage-deflate".to_owned();
    for item in parameters {
        let (key, value) = item.split_once('=').map_or((item, None), |(key, value)| {
            let value = value.trim();
            let unquoted = value.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
            (key.trim(), Some(unquoted.unwrap_or(value)))
        });
        let valid = match key {
            "client_no_context_takeover" | "server_no_context_takeover" => value.is_none(),
            // Python zlib accepts an 8-bit decoder but cannot encode the
            // hello with this window. yawc otherwise rounds it up to nine.
            "client_max_window_bits" if value == Some("8") => false,
            "client_max_window_bits" | "server_max_window_bits" => matches!(
                value,
                Some("8" | "9" | "10" | "11" | "12" | "13" | "14" | "15")
            ),
            _ => false,
        };
        if !valid || !seen.insert(key) {
            return Err("invalid permessage-deflate parameters".into());
        }
        negotiated.push_str("; ");
        negotiated.push_str(key);
        if let Some(value) = value {
            negotiated.push('=');
            negotiated.push_str(value);
        }
    }
    Ok(negotiated)
}

pub(super) async fn send(socket: &mut Socket, frame: &serde_json::Value) -> Result<(), String> {
    let mut line = wire_json(frame);
    line.push('\n');
    socket
        .send(Frame::text(line))
        .await
        .map_err(|e| e.to_string())
}

pub(super) async fn close(socket: &mut Socket) {
    let _within_budget = timeout(Duration::from_secs(1), async {
        if socket.send(Frame::close(1000u16.into(), "")).await.is_ok() {
            let _acknowledged = socket.close().await;
        }
    })
    .await;
}
