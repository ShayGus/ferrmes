//! What can go wrong with a connection, in the words of the Python libraries that Hermes uses.

use std::{error::Error, fmt, io, iter::successors};

use super::handshake::Refusal;

/// The Python library whose behavior a client has: its headers, time limits, redirects and errors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Library {
    /// `aiohttp.ClientSession`
    Aiohttp,
    /// `httpx.AsyncClient`
    Httpx,
    /// `websockets.connect`. It is only for web sockets.
    Websockets,
}

/// At which point a request failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// The address has a mistake.
    Address,
    /// The address is not for HTTP.
    Scheme,
    /// No place in the pool in time.
    PoolTimeout,
    ConnectTimeout,
    WriteTimeout,
    ReadTimeout,
    /// The limit for all of the request.
    TotalTimeout,
    /// Nobody knows the name of the server.
    Resolve,
    Connect,
    /// TLS did not start, for another reason than the certificate.
    Tls,
    Certificate,
    /// No connection to the proxy.
    ProxyConnect,
    /// The proxy refused.
    Proxy,
    /// No connection to a SOCKS proxy.
    SocksConnect,
    /// The SOCKS proxy refused, or it does not reach the server.
    Socks,
    /// The guard of the client does not allow this server.
    Blocked,
    Write,
    Read,
    /// The server closed the connection without an answer.
    Disconnected,
    /// The answer is not HTTP.
    Protocol,
    /// The body stopped before its end.
    Incomplete,
    /// The body has another encoding than it says.
    Decode,
    /// The body is larger than the caller takes.
    TooLarge,
    TooManyRedirects,
    /// The server did not switch to the web socket.
    Handshake,
    /// Something else, for example a file of the request that cannot be read.
    Other,
}

impl ErrorKind {
    /// The server has not seen the request, so it is safe to send it again on another way.
    pub fn is_before_sending(self) -> bool {
        matches!(
            self,
            Self::Address
                | Self::Scheme
                | Self::PoolTimeout
                | Self::ConnectTimeout
                | Self::Resolve
                | Self::Connect
                | Self::Tls
                | Self::Certificate
                | Self::ProxyConnect
                | Self::Proxy
                | Self::SocksConnect
                | Self::Socks
                | Self::Blocked
        )
    }

    pub fn is_timeout(self) -> bool {
        matches!(
            self,
            Self::PoolTimeout
                | Self::ConnectTimeout
                | Self::WriteTimeout
                | Self::ReadTimeout
                | Self::TotalTimeout
        )
    }

    fn class(self, library: Library) -> &'static str {
        match library {
            Library::Httpx => match self {
                Self::Address => "httpx:InvalidURL",
                Self::Scheme => "httpx:UnsupportedProtocol",
                Self::PoolTimeout => "httpx:PoolTimeout",
                Self::ConnectTimeout => "httpx:ConnectTimeout",
                Self::WriteTimeout => "httpx:WriteTimeout",
                Self::ReadTimeout | Self::TotalTimeout => "httpx:ReadTimeout",
                Self::Resolve
                | Self::Connect
                | Self::Tls
                | Self::Certificate
                | Self::ProxyConnect
                | Self::SocksConnect
                | Self::Blocked => "httpx:ConnectError",
                Self::Proxy | Self::Socks => "httpx:ProxyError",
                Self::Write => "httpx:WriteError",
                Self::Read => "httpx:ReadError",
                Self::Disconnected | Self::Protocol | Self::Incomplete | Self::Handshake => {
                    "httpx:RemoteProtocolError"
                }
                Self::Decode => "httpx:DecodingError",
                Self::TooManyRedirects => "httpx:TooManyRedirects",
                Self::TooLarge | Self::Other => "builtins:ValueError",
            },
            Library::Aiohttp => match self {
                Self::Address => "aiohttp.client_exceptions:InvalidUrlClientError",
                Self::Scheme => "aiohttp.client_exceptions:NonHttpUrlClientError",
                Self::PoolTimeout | Self::ConnectTimeout => {
                    "aiohttp.client_exceptions:ConnectionTimeoutError"
                }
                Self::WriteTimeout | Self::ReadTimeout => {
                    "aiohttp.client_exceptions:SocketTimeoutError"
                }
                Self::TotalTimeout => "builtins:TimeoutError",
                Self::Resolve => "aiohttp.client_exceptions:ClientConnectorDNSError",
                Self::Connect | Self::Blocked => "aiohttp.client_exceptions:ClientConnectorError",
                Self::Tls => "aiohttp.client_exceptions:ClientConnectorSSLError",
                Self::Certificate => "aiohttp.client_exceptions:ClientConnectorCertificateError",
                Self::ProxyConnect => "aiohttp.client_exceptions:ClientProxyConnectionError",
                Self::Proxy => "aiohttp.client_exceptions:ClientHttpProxyError",
                Self::SocksConnect => "aiohttp_socks._errors:ProxyConnectionError",
                Self::Socks => "aiohttp_socks._errors:ProxyError",
                Self::Write | Self::Read => "aiohttp.client_exceptions:ClientOSError",
                Self::Disconnected => "aiohttp.client_exceptions:ServerDisconnectedError",
                Self::Protocol => "aiohttp.client_exceptions:ClientResponseError",
                Self::Incomplete | Self::Decode => "aiohttp.client_exceptions:ClientPayloadError",
                Self::TooManyRedirects => "aiohttp.client_exceptions:TooManyRedirects",
                Self::Handshake => "aiohttp.client_exceptions:WSServerHandshakeError",
                Self::TooLarge | Self::Other => "builtins:ValueError",
            },
            Library::Websockets => match self {
                Self::Address | Self::Scheme => "websockets.exceptions:InvalidURI",
                Self::PoolTimeout
                | Self::ConnectTimeout
                | Self::WriteTimeout
                | Self::ReadTimeout
                | Self::TotalTimeout => "builtins:TimeoutError",
                Self::Resolve => "socket:gaierror",
                Self::Connect | Self::ProxyConnect | Self::SocksConnect | Self::Blocked => {
                    "builtins:ConnectionRefusedError"
                }
                Self::Tls => "ssl:SSLError",
                Self::Certificate => "ssl:SSLCertVerificationError",
                Self::Proxy => "websockets.exceptions:InvalidProxyStatus",
                Self::Socks => "websockets.exceptions:ProxyError",
                Self::Write | Self::Read => "builtins:ConnectionResetError",
                Self::Disconnected | Self::Protocol | Self::Incomplete | Self::Decode => {
                    "websockets.exceptions:InvalidMessage"
                }
                Self::TooLarge => "websockets.exceptions:PayloadTooBig",
                Self::TooManyRedirects => "websockets.exceptions:SecurityError",
                Self::Handshake => "websockets.exceptions:InvalidStatus",
                Self::Other => "builtins:ValueError",
            },
        }
    }
}

/// A request without an answer. The text is the one of the Python library, and it never has the address of the request,
/// because a token can be in it. Only `aiohttp` itself names an address: that of the server or of the proxy.
#[derive(Debug)]
pub struct WebError {
    kind: ErrorKind,
    library: Library,
    text: String,
    status: Option<u16>,
    /// What `websockets` calls a wrong handshake.
    refusal: Option<&'static str>,
    source: Option<Box<dyn Error + Send + Sync>>,
}

impl WebError {
    pub(super) fn new(library: Library, kind: ErrorKind, text: impl Into<String>) -> Self {
        Self {
            kind,
            library,
            text: text.into(),
            status: None,
            refusal: None,
            source: None,
        }
    }

    /// The answer of the server is not the one of a web socket.
    pub(super) fn refused(refusal: Refusal) -> Self {
        Self {
            refusal: Some(refusal.class),
            ..Self::new(Library::Websockets, ErrorKind::Handshake, refusal.text)
        }
    }

    pub(super) fn because(mut self, source: impl Into<Box<dyn Error + Send + Sync>>) -> Self {
        self.source = Some(source.into());
        self
    }

    pub(super) fn with_status(mut self, status: u16) -> Self {
        self.status = Some(status);
        self
    }

    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// The status that the proxy or the server of a web socket refused with.
    pub fn status(&self) -> Option<u16> {
        self.status
    }

    /// The number of the system for this error (`errno`).
    pub fn number(&self) -> Option<i32> {
        causes(self).find_map(|cause| cause.downcast_ref::<io::Error>()?.raw_os_error())
    }

    /// The Python class of this error, such as `httpx:ConnectError`.
    pub fn class(&self) -> &'static str {
        if let Some(refusal) = self.refusal {
            return refusal;
        }
        match (self.library, self.kind) {
            (
                Library::Websockets,
                ErrorKind::Connect | ErrorKind::ProxyConnect | ErrorKind::SocksConnect,
            ) => match self.number() {
                Some(111) | None => "builtins:ConnectionRefusedError",
                Some(110) => "builtins:TimeoutError",
                Some(_) => "builtins:OSError",
            },
            _ => self.kind.class(self.library),
        }
    }
}

impl fmt::Display for WebError {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str(&self.text)
    }
}

impl Error for WebError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&**self.source.as_ref()?)
    }
}

/// The error and what is behind it.
pub(super) fn causes<'a>(
    error: &'a (dyn Error + 'static),
) -> impl Iterator<Item = &'a (dyn Error + 'static)> {
    successors(Some(error), |&error| {
        // An error of the system hides the one that it carries.
        let inner = error
            .downcast_ref::<io::Error>()
            .and_then(io::Error::get_ref);
        inner.map_or_else(|| error.source(), |inner| Some(inner))
    })
}
