//! HTTP and web sockets for Slack, on [`ferrmes_net`] with the ways of `aiohttp`.

use std::time::Duration;

use ferrmes_net::{
    body::Body,
    client::{self, Options, Timeouts},
    error::{ErrorKind, Library, WebError},
    proxy::{Proxies, Proxy},
    socket::{Socket, SocketOptions},
};
use hyper::{HeaderMap, Method};
use url::Url;

use crate::error::Error;

/// Where `aiohttp` stops to look for a server. The library of Slack does not change it for the live connection.
const TIME_TO_CONNECT: Duration = Duration::from_secs(30);

/// An HTTP client. It takes a proxy only from its owner, and never from the environment. A copy is the same client.
#[derive(Clone)]
pub(crate) struct Net(client::Client);

/// An answer of a server.
#[derive(Debug)]
pub(crate) struct Reply {
    pub(crate) status: u16,
    pub(crate) headers: HeaderMap,
    pub(crate) body: Vec<u8>,
}

pub(crate) struct Request<'a> {
    pub(crate) method: Method,
    pub(crate) address: &'a Url,
    pub(crate) headers: &'a [(&'static str, String)],
    pub(crate) body: Vec<u8>,
}

impl Net {
    pub(crate) fn new(proxy: Option<&str>, limit: Duration) -> Result<Self, Error> {
        let proxies = match proxy {
            Some(proxy) => Proxies::Of(Proxy::parse(Library::Aiohttp, proxy)?),
            None => Proxies::None,
        };
        let options = Options {
            proxies,
            timeouts: Timeouts::total(limit),
            ..Options::new(Library::Aiohttp)
        };
        Ok(Self(options.build()))
    }

    pub(crate) async fn send(&self, request: Request<'_>) -> Result<Reply, Error> {
        let headers = request.headers.iter();
        let mut reply = self
            .0
            .request(request.method, request.address.as_str())
            .headers(headers.map(|(name, value)| (*name, value.as_str())))
            .body(Body::Bytes(request.body.into()))
            .send()
            .await?;
        Ok(Reply {
            status: reply.status(),
            headers: reply.headers().clone(),
            body: reply.bytes().await?.into(),
        })
    }

    /// Opens a web socket. The address has a secret behind its `?`, and no error shows that part.
    pub(crate) async fn socket(&self, address: &str) -> Result<Socket, WebError> {
        let options = SocketOptions {
            shows_pings: true,
            ..SocketOptions::new(Library::Aiohttp)
        };
        let socket = self.0.socket(address).options(options);
        socket.wait(Some(TIME_TO_CONNECT)).open().await
    }
}

/// Whether the library of Slack makes the same call one more time after this error.
pub(crate) const fn is_worth_another_try(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::Resolve
            | ErrorKind::Connect
            | ErrorKind::Tls
            | ErrorKind::Certificate
            | ErrorKind::ProxyConnect
            | ErrorKind::Blocked
            | ErrorKind::Write
            | ErrorKind::Read
            | ErrorKind::Disconnected
    )
}
