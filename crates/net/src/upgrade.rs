//! How a client opens a web socket.

use std::time::Duration;

use hyper::{Method, StatusCode, header};
use tokio::time::{Instant, timeout_at};
use tokio_tungstenite::tungstenite::{
    handshake::{client::generate_key, derive_accept_key},
    protocol::Role,
};

use super::{
    client::{Client, Request, Timeouts},
    deflate,
    error::{ErrorKind, Library, WebError},
    handshake,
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
        let refused = |text: String| {
            WebError::new(library, ErrorKind::Handshake, text).with_status(status.as_u16())
        };
        let is_open = status == StatusCode::SWITCHING_PROTOCOLS;
        let headers = answer.headers();
        let (protocol, deflate) = if library == Library::Websockets {
            if !is_open {
                return Err(refused(format!(
                    "server rejected WebSocket connection: HTTP {}",
                    status.as_u16()
                )));
            }
            handshake::check(headers, &key)
                .and_then(|()| {
                    let deflate = deflate::agree(options.compresses, headers)?;
                    Ok((handshake::protocol(headers, &protocols)?, deflate))
                })
                .map_err(WebError::refused)?
        } else {
            let text_of = |name| {
                let value = headers.get(name).and_then(|value| value.to_str().ok());
                value.unwrap_or_default()
            };
            let wrong = if !is_open {
                Some("Invalid response status")
            } else if !text_of(header::UPGRADE).eq_ignore_ascii_case("websocket") {
                Some("Invalid upgrade header")
            } else if !text_of(header::CONNECTION).eq_ignore_ascii_case("upgrade") {
                Some("Invalid connection header")
            } else if text_of(header::SEC_WEBSOCKET_ACCEPT) != derive_accept_key(key.as_bytes()) {
                Some("Invalid challenge response")
            } else {
                None
            };
            if let Some(why) = wrong {
                return Err(refused(format!("{}, message='{why}'", status.as_u16())));
            }
            // `aiohttp` does not mind a protocol that it did not ask for.
            let mut chosen = text_of(header::SEC_WEBSOCKET_PROTOCOL)
                .split(',')
                .map(str::trim);
            let protocol = chosen.find(|name| protocols.iter().any(|known| known == name));
            (protocol.map(str::to_owned), None)
        };
        let wire = answer
            .upgrade()
            .await
            .map_err(|error| refused("The connection did not switch".to_owned()).because(error))?;
        Ok(Socket::open(Box::new(wire), Role::Client, protocol, options, deflate).await)
    }
}
