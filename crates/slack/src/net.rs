//! HTTP and web sockets, with the errors of `aiohttp`.

use std::{error::Error as _, io, time::Duration};

use reqwest::{
    Method, Response, StatusCode, Url,
    header::{
        CONNECTION, HeaderMap, SEC_WEBSOCKET_ACCEPT, SEC_WEBSOCKET_KEY, SEC_WEBSOCKET_VERSION,
        UPGRADE,
    },
};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{
        handshake::{client::generate_key, derive_accept_key},
        protocol::Role,
    },
};

use crate::error::{Error, Kind};

/// Where `aiohttp` stops to look for a server. The library of Slack does not change it for the live connection.
const TIME_TO_CONNECT: Duration = Duration::from_secs(30);

pub(crate) type WebSocket = WebSocketStream<reqwest::Upgraded>;

/// An HTTP client. It takes a proxy only from its owner, and never from the environment.
#[derive(Clone, Debug)]
pub(crate) struct Net {
    http: reqwest::Client,
    proxy: Option<Url>,
}

/// An answer of a server.
#[derive(Debug)]
pub(crate) struct Reply {
    pub(crate) status: StatusCode,
    pub(crate) headers: HeaderMap,
    pub(crate) body: Vec<u8>,
}

pub(crate) struct Request<'a> {
    pub(crate) method: Method,
    pub(crate) address: &'a Url,
    pub(crate) headers: HeaderMap,
    pub(crate) body: Vec<u8>,
    pub(crate) limit: Duration,
}

impl Net {
    pub(crate) fn new(proxy: Option<&str>) -> Result<Self, Error> {
        let wrong = |error: String| Error::new(Kind::Address, error);
        let proxy = proxy
            .map(|proxy| Url::parse(proxy).map_err(|_| wrong(proxy.to_owned())))
            .transpose()?;
        let builder = reqwest::Client::builder()
            .no_proxy()
            // The live connection needs HTTP 1, and `aiohttp` has nothing else.
            .http1_only();
        let builder = match &proxy {
            Some(proxy) => builder.proxy(
                reqwest::Proxy::all(proxy.clone()).map_err(|error| wrong(error.to_string()))?,
            ),
            None => builder,
        };
        let http = builder.build().map_err(|error| wrong(error.to_string()))?;
        Ok(Self { http, proxy })
    }

    pub(crate) async fn send(&self, request: Request<'_>) -> Result<Reply, Error> {
        let address = request.address;
        let work = async {
            let mut answer = self
                .http
                .request(request.method, address.clone())
                .headers(request.headers)
                .body(request.body)
                .send()
                .await
                .map_err(|error| self.problem(&error, address))?;
            let (status, headers) = (answer.status(), answer.headers().clone());
            let length = answer.content_length();
            let mut body = Vec::new();
            loop {
                match answer.chunk().await {
                    Ok(Some(part)) => body.extend(part),
                    Ok(None) => break,
                    Err(error) => return Err(cut(&error, body.len(), length)),
                }
            }
            Ok(Reply {
                status,
                headers,
                body,
            })
        };
        let done = tokio::time::timeout(request.limit, work).await;
        done.unwrap_or_else(|_| Err(Error::new(Kind::TimeLimit, "")))
    }

    /// Opens a web socket. The address has a secret behind its `?`, so no error has that part.
    pub(crate) async fn socket(&self, address: &str) -> Result<WebSocket, SocketError> {
        let address = address.replacen("ws", "http", 1); // `wss` becomes `https`
        let shown = address.split('?').next().unwrap_or_default();
        let address = Url::parse(&address).map_err(|_| Error::new(Kind::Address, shown))?;
        let mut shown = address.clone();
        shown.set_query(None);
        let key = generate_key();
        let ask = self
            .http
            .get(address.clone())
            .header(CONNECTION, "Upgrade")
            .header(UPGRADE, "websocket")
            .header(SEC_WEBSOCKET_VERSION, "13")
            .header(SEC_WEBSOCKET_KEY, &key)
            .send();
        let answer = tokio::time::timeout(TIME_TO_CONNECT, ask)
            .await
            .map_err(|_| Error::new(Kind::TimeLimit, ""))?
            .map_err(|error| self.problem(&error, &shown))?;
        if !is_socket(&answer, &key) {
            return Err(SocketError::Refused(answer.status()));
        }
        let stream = answer
            .upgrade()
            .await
            .map_err(|error| self.problem(&error, &shown))?;
        Ok(WebSocketStream::from_raw_socket(stream, Role::Client, None).await)
    }

    /// The error that `aiohttp` has for this problem.
    fn problem(&self, error: &reqwest::Error, address: &Url) -> Error {
        let place = |address: &Url| {
            let host = address.host_str().unwrap_or_default();
            let port = address.port_or_known_default().unwrap_or_default();
            format!("Cannot connect to host {host}:{port} ssl:default")
        };
        let causes: Vec<_> =
            std::iter::successors(error.source(), |&error| error.source()).collect();
        let texts: Vec<_> = causes.iter().map(ToString::to_string).collect();
        let has = |part: &str| texts.iter().any(|text| text.contains(part));
        let last = texts.last().map_or("", String::as_str);
        let system = causes
            .iter()
            .filter_map(|cause| cause.downcast_ref::<io::Error>())
            .find(|error| error.raw_os_error().is_some());
        if error.is_timeout() {
            return Error::new(Kind::TimeLimit, "");
        }
        if error.is_connect() {
            if let Some(proxy) = &self.proxy
                && let Some(status) = refused_by_proxy(&texts)
            {
                let reason = status.canonical_reason().unwrap_or_default();
                let text = format!(
                    "{}, message='{reason}', url='{}'",
                    status.as_u16(),
                    without_secrets(proxy)
                );
                return Error::new(Kind::ProxyRefused, text);
            }
            let near = self.proxy.as_ref().unwrap_or(address);
            if has("certificate") {
                let text = format!("{} [{last}]", place(address));
                return Error::new(Kind::Certificate, text);
            }
            let reason = match system {
                Some(error) => reason_of(error),
                None => last.to_owned(),
            };
            let kind = match self.proxy {
                Some(_) => Kind::Proxy,
                None if error.is_dns() => Kind::Name,
                None => Kind::Connect,
            };
            let reason = if error.is_dns() {
                "Name or service not known".to_owned()
            } else {
                reason
            };
            return Error::new(kind, format!("{} [{reason}]", place(near)));
        }
        if let Some(error) = system {
            let number = error.raw_os_error().unwrap_or_default();
            return Error::new(
                Kind::Broken,
                format!("[Errno {number}] {}", reason_of(error)),
            );
        }
        if has("before message completed") || has("connection closed") {
            return Error::new(Kind::Disconnected, "Server disconnected");
        }
        Error::new(
            Kind::NoHttp,
            format!("400, message='{last}', url='{address}'"),
        )
    }
}

/// The error for an answer that ended too early.
fn cut(error: &reqwest::Error, received: usize, length: Option<u64>) -> Error {
    let why = match length {
        Some(length) => format!(
            "<ContentLengthError: 400, message='Not enough data to satisfy content length header (received {received} of {length} bytes).'>"
        ),
        None => error.to_string(),
    };
    Error::new(
        Kind::Cut,
        format!("Response payload is not completed: {why}"),
    )
}

/// Why there is no web socket.
#[derive(Debug, thiserror::Error)]
pub(crate) enum SocketError {
    #[error(transparent)]
    Net(#[from] Error),
    /// The server answered, and does not want this connection.
    #[error("{}, message='Invalid response status'", .0.as_u16())]
    Refused(StatusCode),
}

fn is_socket(answer: &Response, key: &str) -> bool {
    let accepted = answer.headers().get(SEC_WEBSOCKET_ACCEPT);
    answer.status() == StatusCode::SWITCHING_PROTOCOLS
        && accepted
            .is_some_and(|given| given.as_bytes() == derive_accept_key(key.as_bytes()).as_bytes())
}

/// The text of the system, without the number that Rust adds.
fn reason_of(error: &io::Error) -> String {
    let text = error.to_string();
    match text.split_once(" (os error") {
        Some((text, _)) => text.to_owned(),
        None => text,
    }
}

/// `hyper-util` has no type for this error that others can use.
fn refused_by_proxy(texts: &[String]) -> Option<StatusCode> {
    let is = |part: &str| texts.iter().any(|text| text.contains(part));
    if is("proxy authorization required") || is("proxy authentication required") {
        Some(StatusCode::PROXY_AUTHENTICATION_REQUIRED)
    } else if is("tunnel error: unsuccessful") || is("unsuccessful tunnel") {
        Some(StatusCode::BAD_GATEWAY)
    } else {
        None
    }
}

fn without_secrets(address: &Url) -> Url {
    let mut address = address.clone();
    // Only an address without a host refuses this, and such an address has no secrets.
    address.set_username("").ok();
    address.set_password(None).ok();
    address
}
