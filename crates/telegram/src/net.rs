//! The connections to the Telegram server.

use std::{net::Ipv4Addr, time::Duration};

use ferrmes_net::{
    body::Body,
    client::{Client, Options, Timeouts},
    connect::{KeepAlive, Lookup},
    error::{Library, WebError},
    proxy::{Proxies, Proxy},
    trust::Trust,
};

use crate::{
    HOST,
    wire::{Answer, Fault, FaultKind, Request, Wire},
};

/// How the connections go out.
#[derive(Clone, Debug, Default)]
pub(crate) struct Route {
    pub(crate) proxy: Option<String>,
    /// Only the older key exchange of TLS.
    pub(crate) is_classic: bool,
    /// The most connections at the same time.
    pub(crate) most: Option<usize>,
    /// The most connections that stay open without a request.
    pub(crate) idle: Option<usize>,
    /// How long such a connection stays.
    pub(crate) expiry: Option<Duration>,
}

/// The connections of one way to the server.
pub(crate) struct Net {
    client: Result<Client, Fault>,
}

/// The library of Hermes sends this name.
const NAME: &str = "python-telegram-bot v22.8 (https://python-telegram-bot.org)";

/// The system asks an idle connection after 30 seconds if the other side is still there.
const KEEP_ALIVE: KeepAlive = KeepAlive {
    idle: Duration::from_secs(30),
    interval: Duration::from_secs(10),
    count: 3,
};

fn fault(error: &WebError) -> Fault {
    let kind = match error.class() {
        "httpx:PoolTimeout" => FaultKind::PoolTimeout,
        "httpx:ConnectTimeout" => FaultKind::ConnectTimeout,
        "httpx:ConnectError" => FaultKind::ConnectError,
        "httpx:WriteTimeout" => FaultKind::WriteTimeout,
        "httpx:WriteError" => FaultKind::WriteError,
        "httpx:ReadTimeout" => FaultKind::ReadTimeout,
        "httpx:ReadError" => FaultKind::ReadError,
        "httpx:ProxyError" => FaultKind::ProxyError,
        "httpx:UnsupportedProtocol" => FaultKind::UnsupportedProtocol,
        _ => FaultKind::RemoteProtocolError,
    };
    Fault::new(kind, error.to_string())
}

impl Net {
    pub(crate) fn new(route: &Route, address: Option<Ipv4Addr>) -> Self {
        let options = Options::new(Library::Httpx);
        let proxy = route.proxy.as_ref();
        let proxy = proxy
            .map(|proxy| Proxy::parse(Library::Httpx, proxy))
            .transpose();
        let client = proxy.map(|proxy| {
            Options {
                // Hermes looks for a proxy itself, also in the environment.
                proxies: proxy.map_or(Proxies::None, Proxies::Of),
                trust: Trust {
                    classic: route.is_classic,
                    ..Trust::default()
                },
                lookup: match address {
                    Some(address) => {
                        Lookup::Fixed([(HOST.to_owned(), vec![address.into()])].into())
                    }
                    None => Lookup::System,
                },
                keep_alive: Some(KEEP_ALIVE),
                max_connections: route.most,
                max_idle: route.idle,
                idle_for: route.expiry,
                has_cookies: false,
                ..options
            }
            .build()
        });
        Self {
            client: client.map_err(|error| fault(&error)),
        }
    }
}

impl Wire for Net {
    async fn send(&self, request: &Request) -> Result<Answer, Fault> {
        let client = self.client.as_ref().map_err(Clone::clone)?;
        let limits = request.limits;
        let own = match &request.form {
            None => client.get(&request.address),
            Some((kind, body)) => {
                let body = Body::Bytes(body.clone());
                let post = client.post(&request.address);
                post.header("Content-Type", kind).body(body)
            }
        };
        let own = own.header("User-Agent", NAME).timeouts(Timeouts {
            total: None,
            pool: limits.pool,
            connect: limits.connect,
            read: limits.read,
            write: limits.write,
        });
        let mut reply = own.send().await.map_err(|error| fault(&error))?;
        let status = reply.status();
        let body = reply.bytes().await.map_err(|error| fault(&error))?;
        Ok(Answer { status, body })
    }
}
