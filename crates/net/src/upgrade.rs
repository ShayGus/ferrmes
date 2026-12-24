//! How a client opens a web socket.

use std::time::Duration;

use hyper::{
    Method, StatusCode,
    header::{self, HeaderValue},
};
use tokio::time::{Instant, timeout_at};
use tokio_tungstenite::tungstenite::{
    handshake::{client::generate_key, derive_accept_key},
    protocol::Role,
};

use super::{
    client::{Client, Request, Timeouts},
    deflate,
    error::{ErrorKind, Library, WebError},
    socket::{Socket, SocketOptions},
};

/// A web socket before it is open.
pub struct SocketRequest {
    request: Request,
    protocols: Vec<String>,
    options: SocketOptions,
    client: Client,
    wait: Option<Duration>,
}

impl Client {
    /// `ws_connect` of `aiohttp`, or `connect` of `websockets`. The address can begin with `ws`, `wss`, `http` or `https`.
    pub fn socket(&self, url: &str) -> SocketRequest {
        let library = self.library();
        SocketRequest {
            request: self.request(Method::GET, url),
            protocols: Vec::new(),
            options: SocketOptions::new(library),
            wait: match library {
                Library::Websockets => Some(Duration::from_secs(10)),
                Library::Aiohttp | Library::Httpx => self.options().timeouts.total,
            },
            client: self.clone(),
        }
    }
}

impl SocketRequest {
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.request = self.request.header(name, value);
        self
    }

    /// Changes the request of the handshake, for example its proxy.
    pub fn with<E>(
        mut self,
        change: impl FnOnce(Request) -> Result<Request, E>,
    ) -> Result<Self, E> {
        self.request = change(self.request)?;
        Ok(self)
    }

    pub fn protocols<'a>(mut self, names: impl IntoIterator<Item = &'a str>) -> Self {
        self.protocols = names.into_iter().map(str::to_owned).collect();
        self
    }

    pub fn options(mut self, options: SocketOptions) -> Self {
        self.options = options;
        self
    }

    /// `open_timeout`: for all of the way until the web socket is open.
    pub fn wait(mut self, limit: Option<Duration>) -> Self {
        self.wait = limit;
        self
    }

    pub async fn open(self) -> Result<Socket, WebError> {
        let library = self.client.library();
        let deadline = self.wait.map(|wait| Instant::now() + wait);
        let work = Box::pin(self.shake());
        match deadline {
            None => work.await,
            Some(at) => timeout_at(at, work).await.unwrap_or_else(|_| {
                let text = if library == Library::Websockets {
                    "timed out during opening handshake"
                } else {
                    ""
                };
                Err(WebError::new(library, ErrorKind::TotalTimeout, text))
            }),
        }
    }

    async fn shake(self) -> Result<Socket, WebError> {
        let Self {
            request,
            protocols,
            options,
            client,
            ..
        } = self;
        let library = client.library();
        let key = generate_key();
        let mut request = request
            .timeouts(Timeouts {
                connect: client.options().timeouts.connect,
                ..Timeouts::NONE
            })
            .header("Upgrade", "websocket")
            .header("Connection", "Upgrade")
            .header("Sec-WebSocket-Version", "13")
            .header("Sec-WebSocket-Key", &key);
        if options.compresses {
            request = request.header("Sec-WebSocket-Extensions", deflate::OFFER);
        }
        if !protocols.is_empty() {
            let comma = if library == Library::Websockets {
                ", "
            } else {
                ","
            };
            request = request.header("Sec-WebSocket-Protocol", &protocols.join(comma));
        }
        let answer = request.following(true).upgrade().await?;
        let status = answer.status();
        let refused = |aiohttp: &str, websockets: &str| {
            let text = match library {
                Library::Websockets => websockets.to_owned(),
                Library::Aiohttp | Library::Httpx => {
                    format!("{}, message='{aiohttp}'", status.as_u16())
                }
            };
            WebError::new(library, ErrorKind::Handshake, text).with_status(status.as_u16())
        };
        if status != StatusCode::SWITCHING_PROTOCOLS {
            return Err(refused(
                "Invalid response status",
                &format!(
                    "server rejected WebSocket connection: HTTP {}",
                    status.as_u16()
                ),
            ));
        }
        let is = |name, wanted: &str| {
            let value = answer
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok());
            value.is_some_and(|value| {
                value
                    .split(',')
                    .any(|word| word.trim().eq_ignore_ascii_case(wanted))
            })
        };
        if !is(header::UPGRADE, "websocket") {
            return Err(refused("Invalid upgrade header", "missing Upgrade header"));
        }
        if !is(header::CONNECTION, "upgrade") {
            return Err(refused(
                "Invalid connection header",
                "missing Connection header",
            ));
        }
        let accept = answer
            .headers()
            .get(header::SEC_WEBSOCKET_ACCEPT)
            .map(HeaderValue::as_bytes);
        if accept != Some(derive_accept_key(key.as_bytes()).as_bytes()) {
            return Err(refused(
                "Invalid challenge response",
                "invalid Sec-WebSocket-Accept header",
            ));
        }
        let deflate = match library {
            Library::Websockets => deflate::agree(options.compresses, answer.headers()),
            // `aiohttp` asks for nothing, and does not look at it.
            Library::Aiohttp | Library::Httpx => Ok(None),
        };
        let deflate = deflate.map_err(|why| WebError::new(library, ErrorKind::Extension, why))?;
        let chosen = answer
            .headers()
            .get(header::SEC_WEBSOCKET_PROTOCOL)
            .and_then(|value| value.to_str().ok());
        let mut chosen = chosen.unwrap_or_default().split(',').map(str::trim);
        let protocol = chosen
            .find(|name| protocols.iter().any(|known| known == name))
            .map(str::to_owned);
        let wire = answer.upgrade().await.map_err(|error| {
            let why = "The connection did not switch";
            refused(why, why).because(error)
        })?;
        Ok(Socket::open(Box::new(wire), Role::Client, protocol, options, deflate).await)
    }
}
