//! The classes of the errors, and an error of [`ferrmes_net`] as one of them.

use std::error::Error as _;

use ferrmes_net::error::{ErrorKind, Library, WebError};
use ferrmes_objects::{Error, Names, Native, Val};

use crate::record::Record;

/// The error as the library raises it. `url` is the address of the request, which some texts of `aiohttp` have.
pub(crate) fn raised(error: &WebError, library: Library, url: &str) -> Error {
    // An own check of Hermes stopped the request, and its error comes back as it is.
    let mut next = error.source();
    while let Some(inner) = next {
        if let Some(own) = inner.downcast_ref::<Error>() {
            return own.clone();
        }
        next = inner.source();
    }
    let kind = error.kind();
    let text = error.to_string();
    let status = error.status();
    let (text, message) = match (library, kind) {
        (Library::Aiohttp, ErrorKind::Address | ErrorKind::Scheme) => (url.to_owned(), None),
        (Library::Aiohttp, ErrorKind::ConnectTimeout) if !text.is_empty() => {
            (format!("Connection timeout to host {url}"), None)
        }
        (Library::Aiohttp, ErrorKind::TooManyRedirects) => (
            format!("0, message='', url={}", Val::from(url).repr()),
            Some(String::new()),
        ),
        (Library::Aiohttp, ErrorKind::Protocol | ErrorKind::Handshake | ErrorKind::Proxy) => {
            let message = text
                .split_once("message=")
                .map_or("", |(_, message)| message);
            let message = message.trim_matches(['\'', '"']).to_owned();
            (
                format!("{text}, url={}", Val::from(url).repr()),
                Some(message),
            )
        }
        (Library::Websockets, ErrorKind::Address | ErrorKind::Scheme) => (
            format!("{url} isn't a valid URI: scheme isn't ws or wss"),
            None,
        ),
        _ => (text, None),
    };
    let mut raised = Error::new(error.class(), text);
    if let Some(number) = error.number() {
        raised = raised.with("errno", Val::Int(number.into()));
    }
    if let Some(message) = message {
        raised = raised
            .with("message", message)
            .with("status", usize::from(status.unwrap_or(0)))
            .with("headers", Val::None);
    }
    if let (Library::Websockets, Some(status)) = (library, status) {
        let status = ("status_code", usize::from(status).into());
        raised = raised.with(
            "response",
            Record::of("websockets.http11:Response", [status]),
        );
    }
    raised
}

/// One class with the classes that it comes from.
macro_rules! errors {
    ($module:literal: $($name:literal of $($base:literal),+;)+) => {
        &[$((concat!($module, ":", $name), Native::Error(&[$($base),+]))),+]
    };
}

const AIOHTTP: Names = errors! { "aiohttp":
    "ClientError" of "builtins:Exception";
    "ClientResponseError" of "aiohttp:ClientError";
    "ContentTypeError" of "aiohttp:ClientResponseError";
    "WSServerHandshakeError" of "aiohttp:ClientResponseError";
    "ClientHttpProxyError" of "aiohttp:ClientResponseError";
    "TooManyRedirects" of "aiohttp:ClientResponseError";
    "ClientConnectionError" of "aiohttp:ClientError";
    "ClientConnectionResetError" of "aiohttp:ClientConnectionError", "builtins:ConnectionResetError";
    "ClientOSError" of "aiohttp:ClientConnectionError", "builtins:OSError";
    "ClientConnectorError" of "aiohttp:ClientOSError";
    "ClientConnectorDNSError" of "aiohttp:ClientConnectorError";
    "ClientProxyConnectionError" of "aiohttp:ClientConnectorError";
    "ServerConnectionError" of "aiohttp:ClientConnectionError";
    "ServerDisconnectedError" of "aiohttp:ServerConnectionError";
    "ServerTimeoutError" of "aiohttp:ServerConnectionError", "builtins:TimeoutError";
    "ConnectionTimeoutError" of "aiohttp:ServerTimeoutError";
    "SocketTimeoutError" of "aiohttp:ServerTimeoutError";
    "ClientPayloadError" of "aiohttp:ClientError";
    "InvalidURL" of "aiohttp:ClientError", "builtins:ValueError";
    "InvalidUrlClientError" of "aiohttp:InvalidURL";
    "NonHttpUrlClientError" of "aiohttp:ClientError";
    "ClientSSLError" of "aiohttp:ClientConnectorError";
    "ClientConnectorSSLError" of "aiohttp:ClientSSLError", "ssl:SSLError";
    "ClientConnectorCertificateError" of "aiohttp:ClientSSLError", "ssl:CertificateError";
    "WSMessageTypeError" of "builtins:TypeError";
};

const SOCKS: Names = errors! { "aiohttp_socks":
    "ProxyError" of "builtins:Exception";
    "ProxyConnectionError" of "builtins:OSError";
    "ProxyTimeoutError" of "builtins:TimeoutError";
};

const HTTPX: Names = errors! { "httpx":
    "HTTPError" of "builtins:Exception";
    "RequestError" of "httpx:HTTPError";
    "HTTPStatusError" of "httpx:HTTPError";
    "TransportError" of "httpx:RequestError";
    "TimeoutException" of "httpx:TransportError";
    "ConnectTimeout" of "httpx:TimeoutException";
    "ReadTimeout" of "httpx:TimeoutException";
    "WriteTimeout" of "httpx:TimeoutException";
    "PoolTimeout" of "httpx:TimeoutException";
    "NetworkError" of "httpx:TransportError";
    "ReadError" of "httpx:NetworkError";
    "WriteError" of "httpx:NetworkError";
    "ConnectError" of "httpx:NetworkError";
    "CloseError" of "httpx:NetworkError";
    "ProxyError" of "httpx:TransportError";
    "UnsupportedProtocol" of "httpx:TransportError";
    "ProtocolError" of "httpx:TransportError";
    "LocalProtocolError" of "httpx:ProtocolError";
    "RemoteProtocolError" of "httpx:ProtocolError";
    "DecodingError" of "httpx:RequestError";
    "TooManyRedirects" of "httpx:RequestError";
    "InvalidURL" of "builtins:Exception";
    "StreamError" of "builtins:RuntimeError";
    "StreamConsumed" of "httpx:StreamError";
    "StreamClosed" of "httpx:StreamError";
    "ResponseNotRead" of "httpx:StreamError";
};

const WEBSOCKETS: Names = errors! { "websockets.exceptions":
    "WebSocketException" of "builtins:Exception";
    "ConnectionClosed" of "websockets.exceptions:WebSocketException";
    "ConnectionClosedOK" of "websockets.exceptions:ConnectionClosed";
    "ConnectionClosedError" of "websockets.exceptions:ConnectionClosed";
    "InvalidURI" of "websockets.exceptions:WebSocketException";
    "InvalidProxy" of "websockets.exceptions:WebSocketException";
    "InvalidHandshake" of "websockets.exceptions:WebSocketException";
    "SecurityError" of "websockets.exceptions:InvalidHandshake";
    "ProxyError" of "websockets.exceptions:InvalidHandshake";
    "InvalidProxyStatus" of "websockets.exceptions:ProxyError";
    "InvalidMessage" of "websockets.exceptions:InvalidHandshake";
    "InvalidStatus" of "websockets.exceptions:InvalidHandshake";
    "InvalidHeader" of "websockets.exceptions:InvalidHandshake";
    "InvalidUpgrade" of "websockets.exceptions:InvalidHeader";
    "NegotiationError" of "websockets.exceptions:InvalidHandshake";
    "ProtocolError" of "websockets.exceptions:WebSocketException";
    "PayloadTooBig" of "websockets.exceptions:WebSocketException";
    "InvalidState" of "websockets.exceptions:WebSocketException", "builtins:AssertionError";
    "ConcurrencyError" of "websockets.exceptions:WebSocketException", "builtins:RuntimeError";
};

const SSL: Names = errors! { "ssl":
    "SSLError" of "builtins:OSError";
    "SSLCertVerificationError" of "ssl:SSLError", "builtins:ValueError";
    // The same class with its old name.
    "CertificateError" of "ssl:SSLCertVerificationError";
    "SSLEOFError" of "ssl:SSLError";
    "SSLZeroReturnError" of "ssl:SSLError";
};

pub(crate) const NAMES: [Names; 5] = [AIOHTTP, SOCKS, HTTPX, WEBSOCKETS, SSL];
