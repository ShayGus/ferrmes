//! The way to a server: its address, a proxy, and TLS. `reqwest` opens the connections. The parts here tell it what
//! depends on the request, and turn its errors into those of Python.

use std::{
    collections::HashMap,
    error::Error,
    fmt, io,
    net::{IpAddr, SocketAddr},
    sync::{Arc, OnceLock},
    task::{Context, Poll},
    time::Duration,
};

use futures_util::future::BoxFuture;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use tokio::{
    net::lookup_host,
    time::{error::Elapsed, timeout},
};
use tokio_rustls::rustls::{self, CertificateError};
use tower_service::Service;

use super::{
    activity::Activity,
    error::{ErrorKind, Library, WebError, causes},
    proxy::Proxy,
    reply::{without_answer, without_url},
    trust::is_for_signing,
};

/// Why a client may not go to an address.
pub type Refusal = Box<dyn std::error::Error + Send + Sync>;

/// Which addresses a client may use for a server. It can refuse, for example to protect the private network.
pub trait Guard: Send + Sync {
    /// The addresses for this connection. An error is the reason of the refusal.
    fn addresses<'a>(
        &'a self,
        scheme: &'a str,
        host: &'a str,
        port: u16,
    ) -> BoxFuture<'a, Result<Vec<IpAddr>, Refusal>>;
}

/// How a client finds the address of a server.
#[derive(Clone, Default)]
pub enum Lookup {
    #[default]
    System,
    /// These hosts have these addresses, whatever the name server says. TLS still checks the name.
    Fixed(HashMap<String, Vec<IpAddr>>),
    Guarded(Arc<dyn Guard>),
}

impl fmt::Debug for Lookup {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::System => to.write_str("System"),
            Self::Fixed(hosts) => to.debug_tuple("Fixed").field(hosts).finish(),
            Self::Guarded(_) => to.write_str("Guarded"),
        }
    }
}

/// The system looks if the other side is still there.
#[derive(Clone, Copy, Debug)]
pub struct KeepAlive {
    pub idle: Duration,
    pub interval: Duration,
    pub count: u32,
}

/// The server at the other end.
#[derive(Clone, Debug)]
pub(super) struct Target {
    pub(super) is_tls: bool,
    /// Without the brackets of IPv6.
    pub(super) host: String,
    pub(super) port: u16,
    /// A server of a test. The guard does not know it.
    pub(super) is_false: bool,
}

impl Target {
    fn scheme(&self) -> &'static str {
        if self.is_tls { "https" } else { "http" }
    }

    /// The server without the rest of the address, because a token can be in it.
    pub(super) fn shown(&self) -> String {
        let (scheme, port) = (self.scheme(), self.port);
        match self.host.parse() {
            Ok(IpAddr::V6(host)) => format!("{scheme}://[{host}]:{port}"),
            _ => format!("{scheme}://{}:{port}", self.host),
        }
    }
}

tokio::task_local! {
    /// The request that needs a connection. `reqwest` asks for the addresses and starts the connection on the task of
    /// the request, but it does not say for which one.
    pub(super) static WAY: Arc<Way>;
}

/// The way of one request to its server.
#[derive(Debug)]
pub(super) struct Way {
    pub(super) library: Library,
    pub(super) target: Target,
    pub(super) proxy: Option<Proxy>,
    /// For the whole connection, with the proxy and with TLS.
    pub(super) limit: Option<Duration>,
    pub(super) activity: Arc<Activity>,
    /// The first address that the client tried.
    pub(super) tried: OnceLock<IpAddr>,
}

/// The guard said no.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
struct Blocked(Refusal);

impl Lookup {
    /// The addresses of a server without a name come from here too, because `reqwest` does not ask for them.
    pub(super) async fn allows(&self, way: &Way) -> Result<(), WebError> {
        let Self::Guarded(guard) = self else {
            return Ok(());
        };
        let target = &way.target;
        if target.host.parse::<IpAddr>().is_err() || way.proxy.is_some() || target.is_false {
            return Ok(());
        }
        let allowed = guard.addresses(target.scheme(), &target.host, target.port);
        let allowed = allowed.await.map(drop);
        allowed.map_err(|why| {
            way.no_connection(ErrorKind::Blocked, &why.to_string())
                .because(why)
        })
    }
}

impl Resolve for Lookup {
    fn resolve(&self, name: Name) -> Resolving {
        let way = WAY.try_with(Arc::clone);
        let lookup = self.clone();
        Box::pin(async move {
            let (way, name) = (way?, name.as_str());
            let system =
                async || io::Result::Ok(lookup_host((name, 0)).await?.map(|at| at.ip()).collect());
            // The guard is for the servers of the requests. The person chose the proxy.
            let is_server = way.proxy.is_none() && !way.target.is_false;
            let found: Vec<_> = match &lookup {
                Self::Fixed(hosts) if hosts.contains_key(name) => hosts[name].clone(),
                Self::Guarded(guard) if is_server => {
                    let allowed = guard.addresses(way.target.scheme(), name, way.target.port);
                    allowed.await.map_err(Blocked)?
                }
                Self::System | Self::Fixed(_) | Self::Guarded(_) => system().await?,
            };
            let first = found
                .first()
                .ok_or(io::Error::from(io::ErrorKind::NotFound))?;
            way.tried.get_or_init(|| *first);
            let found = found.into_iter().map(|ip| SocketAddr::new(ip, 0));
            Ok(Box::new(found) as Addrs)
        })
    }
}

/// Holds the time limit of each request for a new connection. `reqwest` itself has one limit for all requests.
#[derive(Clone, Debug)]
pub(super) struct Connector<S>(S);

impl<S> Connector<S> {
    pub(super) fn new(service: S) -> Self {
        Self(service)
    }
}

impl<R, S> Service<R> for Connector<S>
where
    S: Service<R, Error = Refusal, Future: Send + 'static>,
{
    type Response = S::Response;
    type Error = Refusal;
    type Future = BoxFuture<'static, Result<S::Response, Refusal>>;

    fn poll_ready(&mut self, context: &mut Context<'_>) -> Poll<Result<(), Refusal>> {
        self.0.poll_ready(context)
    }

    fn call(&mut self, request: R) -> Self::Future {
        let work = self.0.call(request);
        let way = WAY.try_with(Arc::clone);
        if let Ok(way) = &way {
            way.activity.connects();
        }
        Box::pin(async move {
            let way = way?;
            let result = match way.limit {
                Some(limit) => timeout(limit, work).await?,
                None => work.await,
            };
            way.activity.is_connected();
            result
        })
    }
}

impl Way {
    /// A proxy takes a request without TLS itself. The library `websockets` asks this one for a tunnel also then.
    pub(super) fn needs_tunnel(&self) -> Option<&Proxy> {
        let is_open = !self.target.is_tls && self.library == Library::Websockets;
        self.proxy
            .as_ref()
            .filter(|proxy| is_open && !proxy.is_socks())
    }

    pub(super) fn error(&self, kind: ErrorKind, text: impl Into<String>) -> WebError {
        WebError::new(self.library, kind, text)
    }

    /// The text of `aiohttp` for a server without a connection.
    fn no_connection(&self, kind: ErrorKind, why: &str) -> WebError {
        let text = match self.library {
            Library::Aiohttp => {
                // The word for the TLS setting: `True` once TLS started.
                let tls = if matches!(kind, ErrorKind::Tls | ErrorKind::Certificate) {
                    "True"
                } else {
                    "default"
                };
                let (host, port) = self.next();
                format!("Cannot connect to host {host}:{port} ssl:{tls} [{why}]")
            }
            Library::Httpx | Library::Websockets => why.to_owned(),
        };
        self.error(kind, text)
    }

    /// The proxy, or the server without one.
    fn next(&self) -> (&str, u16) {
        match &self.proxy {
            Some(proxy) => (&proxy.host, proxy.port),
            None => (&self.target.host, self.target.port),
        }
    }

    /// Why there is no connection.
    pub(super) fn failed(&self, error: impl Into<Refusal>) -> WebError {
        let error = error.into();
        let is_socks = self.proxy.as_ref().is_some_and(Proxy::is_socks);
        let causes = || causes(&*error);
        let texts: Vec<_> = causes().map(ToString::to_string).collect();
        let after = |start| texts.iter().find_map(|text| text.strip_prefix(start));
        // `reqwest` does not show the types of these errors.
        let (socks, tunnel) = (after("SOCKS error: "), after("tunnel error: "));
        let is_unknown = texts.iter().any(|text| text == "dns error");
        let no_proxy = "failed to create underlying connection";
        let is_blocked = causes().find_map(|cause| cause.downcast_ref::<Blocked>());
        let system = causes()
            .filter_map(|cause| cause.downcast_ref::<io::Error>())
            .last();
        let known = if let Some(why) = is_blocked {
            self.no_connection(ErrorKind::Blocked, &why.to_string())
        } else if causes().any(<dyn Error>::is::<Elapsed>) {
            let kind = ErrorKind::ConnectTimeout;
            self.error(kind, late(self.library, kind, &self.target.shown()))
        } else if let Some(why) = socks.filter(|why| *why != no_proxy) {
            self.error(ErrorKind::Socks, self.refused_by_socks(why))
        } else if tunnel.is_some_and(|why| {
            matches!(
                why,
                "unexpected end of file" | "io error establishing tunnel"
            )
        }) {
            return without_answer(self.library, error);
        } else if let Some(why) = tunnel.filter(|why| *why != no_proxy) {
            let status = (why == "proxy authorization required").then_some(407);
            self.refused_by_proxy(status, "Proxy Authentication Required")
        } else if is_unknown || texts.iter().any(|text| text.starts_with("tcp ")) || socks.is_some()
        {
            let (kind, why) = if is_unknown {
                let why = match self.library {
                    Library::Aiohttp => "Name or service not known",
                    Library::Httpx | Library::Websockets => "[Errno -2] Name or service not known",
                };
                (ErrorKind::Resolve, why.to_owned())
            } else {
                (ErrorKind::Connect, self.not_reached(system))
            };
            match &self.proxy {
                Some(proxy) if is_socks && self.library == Library::Aiohttp => {
                    let (host, port) = (&proxy.host, proxy.port);
                    let text = format!("Couldn't connect to proxy {host}:{port} [{why}]");
                    self.error(ErrorKind::SocksConnect, text)
                }
                Some(_) if is_socks => self.error(ErrorKind::SocksConnect, why),
                Some(_) => self.no_connection(ErrorKind::ProxyConnect, &why),
                None => self.no_connection(kind, &why),
            }
        } else if let Some(cause) = causes().find_map(|cause| cause.downcast_ref()) {
            let (kind, why) = python_tls(cause, &self.target.host);
            let why = match (self.library, kind) {
                (Library::Aiohttp, ErrorKind::Certificate) => {
                    format!("SSLCertVerificationError: (1, '{why}')")
                }
                _ => why,
            };
            self.no_connection(kind, &why)
        } else {
            self.error(
                ErrorKind::Connect,
                texts.last().cloned().unwrap_or_default(),
            )
        };
        known.because(without_url(error))
    }

    fn not_reached(&self, error: Option<&io::Error>) -> String {
        if self.library == Library::Httpx {
            return "All connection attempts failed".to_owned();
        }
        let (host, port) = self.next();
        let tried = self.tried.get().copied().or_else(|| host.parse().ok());
        let shown = tried.map(|ip| python_address(&SocketAddr::new(ip, port)));
        let shown = shown.unwrap_or_default();
        match (self.library, error.and_then(io::Error::raw_os_error)) {
            (Library::Websockets, Some(number)) => {
                format!("[Errno {number}] Connect call failed {shown}")
            }
            _ => format!("Connect call failed {shown}"),
        }
    }

    fn refused_by_socks(&self, why: &str) -> String {
        if !why.contains("support user/pass authentication") {
            return format!("SOCKS error: {why}");
        }
        match self.library {
            Library::Httpx => {
                "Requested NO AUTHENTICATION REQUIRED from proxy server, but got NO ACCEPTABLE METHODS."
            }
            Library::Aiohttp | Library::Websockets => {
                "No acceptable authentication methods were offered"
            }
        }
        .to_owned()
    }

    /// The proxy did not make the tunnel.
    pub(super) fn refused_by_proxy(&self, status: Option<u16>, reason: &str) -> WebError {
        let shown = self.proxy.as_ref().map_or_default(Proxy::shown);
        let Some(status) = status else {
            return self.error(ErrorKind::Proxy, "The proxy made no tunnel");
        };
        let text = match self.library {
            Library::Aiohttp => format!("{status}, message='{reason}', url='{shown}'"),
            Library::Httpx => format!("{status} {reason}"),
            Library::Websockets => format!("proxy rejected connection: HTTP {status}"),
        };
        self.error(ErrorKind::Proxy, text).with_status(status)
    }
}

/// The text of a time limit. `httpx` has none.
pub(super) fn late(library: Library, kind: ErrorKind, shown: &str) -> String {
    match (library, kind) {
        (Library::Aiohttp, ErrorKind::ConnectTimeout) => {
            format!("Connection timeout to host {shown}")
        }
        (Library::Aiohttp, ErrorKind::ReadTimeout) => {
            "Timeout on reading data from socket".to_owned()
        }
        (Library::Websockets, _) => "timed out during opening handshake".to_owned(),
        _ => String::new(),
    }
}

/// `('127.0.0.1', 80)`, as Python shows the address of a socket.
pub(super) fn python_address(address: &SocketAddr) -> String {
    match address {
        SocketAddr::V4(address) => format!("('{}', {})", address.ip(), address.port()),
        SocketAddr::V6(address) => {
            format!(
                "('{}', {}, {}, {})",
                address.ip(),
                address.port(),
                address.flowinfo(),
                address.scope_id()
            )
        }
    }
}

/// The error of TLS on another protocol, such as mail, with the class and the text of Python.
pub fn tls_error(error: io::Error, host: &str) -> WebError {
    let (kind, why) = python_tls(&error, host);
    WebError::new(Library::Websockets, kind, why).because(error)
}

/// The error of a connection for another protocol. Without an address, nobody knows the host.
pub fn connect_error(error: io::Error, address: Option<&SocketAddr>) -> WebError {
    let (kind, why) = match (address, error.raw_os_error()) {
        (None, _) => (
            ErrorKind::Resolve,
            "[Errno -2] Name or service not known".to_owned(),
        ),
        (Some(at), Some(number)) => {
            let at = python_address(at);
            (
                ErrorKind::Connect,
                format!("[Errno {number}] Connect call failed {at}"),
            )
        }
        (Some(_), None) => (ErrorKind::Connect, error.to_string()),
    };
    WebError::new(Library::Websockets, kind, why).because(error)
}

/// The words of OpenSSL for an error of TLS. Hermes looks for some of them, such as `CERTIFICATE_VERIFY_FAILED`.
fn python_tls(error: &io::Error, host: &str) -> (ErrorKind, String) {
    let inner = causes(error).find_map(|cause| cause.downcast_ref::<rustls::Error>());
    let certificate = match inner {
        Some(rustls::Error::InvalidCertificate(certificate)) => certificate,
        Some(rustls::Error::InvalidMessage(_)) => {
            return (
                ErrorKind::Tls,
                "[SSL: WRONG_VERSION_NUMBER] wrong version number (_ssl.c:1082)".to_owned(),
            );
        }
        Some(rustls::Error::AlertReceived(alert)) => {
            return (ErrorKind::Tls, format!("[SSL] {alert:?} (_ssl.c:1082)"));
        }
        Some(other) => return (ErrorKind::Tls, format!("[SSL] {other} (_ssl.c:1082)")),
        None if error.kind() == io::ErrorKind::UnexpectedEof => {
            return (ErrorKind::Tls, "[SSL: UNEXPECTED_EOF_WHILE_READING] EOF occurred in violation of protocol (_ssl.c:1082)".to_owned());
        }
        None => return (ErrorKind::Tls, error.to_string()),
    };
    let why = match certificate {
        CertificateError::UnknownIssuer => "unable to get local issuer certificate".to_owned(),
        CertificateError::Expired | CertificateError::ExpiredContext { .. } => {
            "certificate has expired".to_owned()
        }
        CertificateError::NotValidYet | CertificateError::NotValidYetContext { .. } => {
            "certificate is not yet valid".to_owned()
        }
        CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
            let is_address = host.trim_matches(['[', ']']).parse::<IpAddr>().is_ok();
            let part = if is_address { "IP address" } else { "Hostname" };
            format!("{part} mismatch, certificate is not valid for '{host}'.")
        }
        CertificateError::Other(why) if is_for_signing(why) => "self-signed certificate".to_owned(),
        CertificateError::Revoked => "certificate revoked".to_owned(),
        other => other.to_string(),
    };
    let text =
        format!("[SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed: {why} (_ssl.c:1082)");
    (ErrorKind::Certificate, text)
}
