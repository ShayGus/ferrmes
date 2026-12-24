//! The way to a server: its address, a proxy, and TLS.

use std::{
    collections::HashMap,
    fmt, io,
    net::{IpAddr, SocketAddr},
    pin::Pin,
    sync::Arc,
    time::Duration,
};

use futures_util::{StreamExt, future::BoxFuture, stream::FuturesUnordered};
use http_body_util::Empty;
use hyper::{Method, Request, body::Bytes, client::conn::http1, header};
use hyper_util::{
    client::legacy::connect::proxy::{SocksV4, SocksV5},
    rt::TokioIo,
};
use socket2::{SockRef, TcpKeepalive};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::{TcpStream, lookup_host},
    time::{sleep, timeout},
};
use tokio_rustls::{
    TlsConnector,
    rustls::{self, CertificateError, pki_types::ServerName},
};
use tower_service::Service;

use super::{
    activity::{Activity, Watched, of_hyper},
    client::{Timeouts, reason},
    error::{ErrorKind, Library, WebError},
    proxy::{Kind, Proxy},
    trust::{Trust, is_for_signing},
};

/// After this time a second address of the server gets its chance, beside the first one (RFC 8305).
const NEXT_ADDRESS: Duration = Duration::from_millis(250);

pub(super) trait Wire: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Wire for T {}
pub(super) type BoxedWire = Box<dyn Wire>;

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
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Target {
    pub(super) is_tls: bool,
    pub(super) host: String,
    pub(super) port: u16,
    /// A server of a test. The guard does not know it.
    pub(super) is_false: bool,
}

impl Target {
    /// The host without the brackets of IPv6.
    fn name(&self) -> &str {
        self.host.trim_start_matches('[').trim_end_matches(']')
    }

    fn scheme(&self) -> &'static str {
        if self.is_tls { "https" } else { "http" }
    }

    /// A proxy takes a request without TLS itself. The library `websockets` asks it for a tunnel also then.
    pub(super) fn needs_tunnel(&self, library: Library) -> bool {
        self.is_tls || library == Library::Websockets
    }

    pub(super) fn authority(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

#[derive(Clone, Debug)]
pub(super) struct Dial {
    pub(super) library: Library,
    pub(super) trust: Trust,
    pub(super) lookup: Lookup,
    pub(super) keep_alive: Option<KeepAlive>,
}

impl Dial {
    fn error(&self, kind: ErrorKind, text: impl Into<String>) -> WebError {
        WebError::new(self.library, kind, text)
    }

    /// The text of `aiohttp` for a server without a connection.
    fn no_connection(&self, target: &Target, kind: ErrorKind, why: &str) -> WebError {
        let text = match self.library {
            Library::Aiohttp => {
                // The word for the TLS setting: `True` once TLS started.
                let tls = if matches!(kind, ErrorKind::Tls | ErrorKind::Certificate) {
                    "True"
                } else {
                    "default"
                };
                format!(
                    "Cannot connect to host {}:{} ssl:{tls} [{why}]",
                    target.name(),
                    target.port
                )
            }
            Library::Httpx | Library::Websockets => why.to_owned(),
        };
        self.error(kind, text)
    }

    /// Connects to the server, and starts TLS if its address wants it. An answer of a proxy has the limit for reading.
    pub(super) async fn open(
        &self,
        target: &Target,
        proxy: Option<&Proxy>,
        limits: &Timeouts,
        shown: &str,
    ) -> Result<BoxedWire, WebError> {
        let plain = match proxy {
            None => self.in_time(limits, shown, self.direct(target)).await?,
            Some(proxy) => {
                let to_proxy = Target {
                    is_tls: proxy.kind == Kind::Https,
                    host: proxy.host.clone(),
                    port: proxy.port,
                    is_false: false,
                };
                if proxy.is_socks() {
                    self.in_time(limits, shown, self.by_socks(target, proxy, &to_proxy))
                        .await?
                } else {
                    let first = self
                        .in_time(limits, shown, self.to_proxy(&to_proxy))
                        .await?;
                    let first = if to_proxy.is_tls {
                        self.in_time(limits, shown, self.start_tls(first, &to_proxy))
                            .await?
                    } else {
                        first
                    };
                    if !target.needs_tunnel(self.library) {
                        // The proxy takes the request itself, with the whole address in it.
                        return Ok(first);
                    }
                    let tunnel = self.tunnel(first, target, proxy);
                    match limits.read {
                        Some(limit) => timeout(limit, tunnel).await.map_err(|_| {
                            self.error(
                                ErrorKind::ReadTimeout,
                                late(self.library, ErrorKind::ReadTimeout, shown),
                            )
                        })??,
                        None => tunnel.await?,
                    }
                }
            }
        };
        if target.is_tls {
            self.in_time(limits, shown, self.start_tls(plain, target))
                .await
        } else {
            Ok(plain)
        }
    }

    async fn in_time(
        &self,
        limits: &Timeouts,
        shown: &str,
        work: impl Future<Output = Result<BoxedWire, WebError>>,
    ) -> Result<BoxedWire, WebError> {
        let Some(limit) = limits.connect else {
            return work.await;
        };
        timeout(limit, work).await.unwrap_or_else(|_| {
            let kind = ErrorKind::ConnectTimeout;
            Err(self.error(kind, late(self.library, kind, shown)))
        })
    }

    async fn direct(&self, target: &Target) -> Result<BoxedWire, WebError> {
        let addresses = self.addresses(target).await?;
        let stream = self.first_of(&addresses).await.map_err(|error| {
            let why = match self.library {
                Library::Httpx => "All connection attempts failed".to_owned(),
                Library::Aiohttp | Library::Websockets => {
                    let shown = addresses.first().map_or_else(String::new, python_address);
                    match (self.library, error.raw_os_error()) {
                        (Library::Websockets, Some(number)) => {
                            format!("[Errno {number}] Connect call failed {shown}")
                        }
                        _ => format!("Connect call failed {shown}"),
                    }
                }
            };
            self.no_connection(target, ErrorKind::Connect, &why)
                .because(error)
        })?;
        Ok(Box::new(stream))
    }

    async fn to_proxy(&self, proxy: &Target) -> Result<BoxedWire, WebError> {
        // The guard is for the servers of the requests. The person chose the proxy.
        let open = Self {
            lookup: Lookup::System,
            ..self.clone()
        };
        let stream = open.direct(proxy).await;
        stream.map_err(|error| {
            let text = error.to_string();
            self.error(ErrorKind::ProxyConnect, text).because(error)
        })
    }

    async fn addresses(&self, target: &Target) -> Result<Vec<SocketAddr>, WebError> {
        let (name, port) = (target.name(), target.port);
        let unknown = |error: io::Error| {
            let why = match self.library {
                Library::Aiohttp => "Name or service not known",
                Library::Httpx | Library::Websockets => "[Errno -2] Name or service not known",
            };
            self.no_connection(target, ErrorKind::Resolve, why)
                .because(error)
        };
        let found: Vec<_> = match &self.lookup {
            Lookup::Fixed(hosts) if hosts.contains_key(name) => hosts[name]
                .iter()
                .map(|ip| SocketAddr::new(*ip, port))
                .collect(),
            Lookup::Guarded(guard) if !target.is_false => {
                let allowed = guard.addresses(target.scheme(), name, port).await;
                let allowed = allowed.map_err(|why| {
                    self.no_connection(target, ErrorKind::Blocked, &why.to_string())
                        .because(why)
                })?;
                allowed
                    .into_iter()
                    .map(|ip| SocketAddr::new(ip, port))
                    .collect()
            }
            Lookup::System | Lookup::Fixed(_) | Lookup::Guarded(_) => {
                lookup_host((name, port)).await.map_err(unknown)?.collect()
            }
        };
        if found.is_empty() {
            return Err(unknown(io::ErrorKind::NotFound.into()));
        }
        Ok(in_turns(found))
    }

    /// Tries the addresses one after the other. The next one also starts when the one before it is slow.
    async fn first_of(&self, addresses: &[SocketAddr]) -> io::Result<TcpStream> {
        let mut rest = addresses.iter();
        let mut running = FuturesUnordered::new();
        let mut last = io::Error::from(io::ErrorKind::AddrNotAvailable);
        running.extend(rest.next().map(|address| TcpStream::connect(*address)));
        loop {
            let next = rest.len() > 0;
            let result = tokio::select! {
                result = running.next() => result,
                () = sleep(NEXT_ADDRESS), if next => {
                    running.extend(rest.next().map(|address| TcpStream::connect(*address)));
                    continue;
                }
            };
            match result {
                Some(Ok(stream)) => {
                    self.prepare(&stream)?;
                    return Ok(stream);
                }
                Some(Err(error)) => last = error,
                None => {}
            }
            match rest.next() {
                Some(address) => running.push(TcpStream::connect(*address)),
                None if running.is_empty() => return Err(last),
                None => {}
            }
        }
    }

    fn prepare(&self, stream: &TcpStream) -> io::Result<()> {
        stream.set_nodelay(true)?;
        let Some(keep) = self.keep_alive else {
            return Ok(());
        };
        let keep = TcpKeepalive::new()
            .with_time(keep.idle)
            .with_interval(keep.interval)
            .with_retries(keep.count);
        SockRef::from(stream).set_tcp_keepalive(&keep)
    }

    async fn by_socks(
        &self,
        target: &Target,
        proxy: &Proxy,
        to_proxy: &Target,
    ) -> Result<BoxedWire, WebError> {
        // The connection comes first, because an error of it has another class than a refusal.
        let stream = self.to_proxy(to_proxy).await.map_err(|error| {
            let text = match self.library {
                Library::Aiohttp => {
                    let why = error.to_string();
                    let why = why
                        .split_once(" ssl:default ")
                        .map_or(why.as_str(), |(_, why)| why);
                    format!(
                        "Couldn't connect to proxy {}:{} {why}",
                        proxy.host, proxy.port
                    )
                }
                Library::Httpx | Library::Websockets => error.to_string(),
            };
            self.error(ErrorKind::SocksConnect, text).because(error)
        })?;
        let refused = |why: String| {
            let why = if why.contains("support user/pass authentication") {
                match self.library {
                    Library::Httpx => "Requested NO AUTHENTICATION REQUIRED from proxy server, but got NO ACCEPTABLE METHODS.",
                    Library::Aiohttp | Library::Websockets => "No acceptable authentication methods were offered",
                }
                .to_owned()
            } else {
                why
            };
            self.error(ErrorKind::Socks, why)
        };
        let address = |text: String| {
            text.parse::<hyper::Uri>()
                .map_err(|error| refused(error.to_string()))
        };
        let (at, to) = (
            address(format!("http://{}", to_proxy.authority()))?,
            address(format!("http://{}", target.authority()))?,
        );
        let ready = Ready(Some(TokioIo::new(stream)));
        let result = if proxy.kind == Kind::Socks4 {
            SocksV4::new(at, ready)
                .local_dns(false)
                .call(to)
                .await
                .map_err(|error| refused(error.to_string()))
        } else {
            let mut socks = SocksV5::new(at, ready).local_dns(false);
            if let Some((user, password)) = &proxy.login {
                socks = socks.with_auth(user.clone(), password.clone());
            }
            socks
                .call(to)
                .await
                .map_err(|error| refused(error.to_string()))
        };
        Ok(result?.into_inner())
    }

    /// `CONNECT host:port`.
    async fn tunnel(
        &self,
        stream: BoxedWire,
        target: &Target,
        proxy: &Proxy,
    ) -> Result<BoxedWire, WebError> {
        let activity = Activity::new();
        let failed =
            |error: hyper::Error| of_hyper(self.library, &error, Some(&activity)).because(error);
        let (mut sender, connection) = http1::Builder::new()
            .title_case_headers(true)
            .handshake(TokioIo::new(Watched::new(stream, Arc::clone(&activity))))
            .await
            .map_err(failed)?;
        let running = tokio::spawn(connection.with_upgrades());
        let mut request = Request::builder()
            .method(Method::CONNECT)
            .uri(target.authority())
            .header(header::HOST, target.authority());
        if let Some(login) = proxy.authorization() {
            request = request.header(header::PROXY_AUTHORIZATION, login);
        }
        let request = request.body(Empty::<Bytes>::new()).map_err(|error| {
            self.error(ErrorKind::Address, "Invalid proxy request")
                .because(error)
        })?;
        let answer = sender.send_request(request).await.map_err(failed)?;
        let status = answer.status();
        if !status.is_success() {
            running.abort();
            let reason = reason(&answer);
            let text = match self.library {
                Library::Aiohttp => format!(
                    "{}, message='{reason}', url='{}'",
                    status.as_u16(),
                    proxy.shown()
                ),
                Library::Httpx => format!("{} {reason}", status.as_u16()),
                Library::Websockets => {
                    format!("proxy rejected connection: HTTP {}", status.as_u16())
                }
            };
            return Err(self
                .error(ErrorKind::Proxy, text)
                .with_status(status.as_u16()));
        }
        let through = hyper::upgrade::on(answer).await.map_err(failed)?;
        Ok(Box::new(TokioIo::new(through)))
    }

    async fn start_tls(&self, stream: BoxedWire, target: &Target) -> Result<BoxedWire, WebError> {
        let name = ServerName::try_from(target.name().to_owned()).map_err(|error| {
            self.error(ErrorKind::Address, "Invalid server name")
                .because(error)
        })?;
        let trust = self.trust.clone();
        // The first time, this reads the certificates of the system.
        let config = tokio::task::spawn_blocking(move || trust.config())
            .await
            .map_err(|error| {
                self.error(ErrorKind::Other, "The certificates were not read")
                    .because(error)
            })?
            .map_err(|error| self.error(ErrorKind::Tls, error.to_string()).because(error))?;
        match TlsConnector::from(config).connect(name, stream).await {
            Ok(stream) => Ok(Box::new(stream)),
            Err(error) => {
                let (kind, why) = python_tls(&error, target.name());
                let why = match (self.library, kind) {
                    (Library::Aiohttp, ErrorKind::Certificate) => {
                        format!("SSLCertVerificationError: (1, '{why}')")
                    }
                    _ => why,
                };
                Err(self.no_connection(target, kind, &why).because(error))
            }
        }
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

/// The kind of the first address, then the other kind, and so on.
fn in_turns(found: Vec<SocketAddr>) -> Vec<SocketAddr> {
    let first = found.first().is_some_and(SocketAddr::is_ipv6);
    let (some, others): (Vec<_>, Vec<_>) = found
        .into_iter()
        .partition(|address| address.is_ipv6() == first);
    let longest = some.len().max(others.len());
    (0..longest)
        .flat_map(|at| [some.get(at), others.get(at)])
        .flatten()
        .copied()
        .collect()
}

/// The words of OpenSSL for an error of TLS. Hermes looks for some of them, such as `CERTIFICATE_VERIFY_FAILED`.
fn python_tls(error: &io::Error, host: &str) -> (ErrorKind, String) {
    let inner = error
        .get_ref()
        .and_then(|error| error.downcast_ref::<rustls::Error>());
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
            format!("Hostname mismatch, certificate is not valid for '{host}'.")
        }
        CertificateError::Other(why) if is_for_signing(why) => "self-signed certificate".to_owned(),
        CertificateError::Revoked => "certificate revoked".to_owned(),
        other => other.to_string(),
    };
    let text =
        format!("[SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed: {why} (_ssl.c:1082)");
    (ErrorKind::Certificate, text)
}

/// Gives a connection that is there already to the code for SOCKS.
struct Ready(Option<TokioIo<BoxedWire>>);

impl Service<hyper::Uri> for Ready {
    type Response = TokioIo<BoxedWire>;
    type Error = io::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(
        &mut self,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        std::task::Poll::Ready(Ok(()))
    }

    fn call(&mut self, _: hyper::Uri) -> Self::Future {
        let stream = self
            .0
            .take()
            .ok_or_else(|| io::ErrorKind::NotConnected.into());
        Box::pin(async { stream })
    }
}
