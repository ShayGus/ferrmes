use std::{error::Error, io};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    ConnectTimeout,
    ReadTimeout,
    WriteTimeout,
    PoolTimeout,
    ConnectError,
    ReadError,
    WriteError,
    RemoteProtocolError,
    LocalProtocolError,
    ProxyError,
    InvalidUrl,
    RuntimeError,
    UnsupportedProtocol,
    DecodingError,
}

impl ErrorKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::ConnectTimeout => "ConnectTimeout",
            Self::ReadTimeout => "ReadTimeout",
            Self::WriteTimeout => "WriteTimeout",
            Self::PoolTimeout => "PoolTimeout",
            Self::ConnectError => "ConnectError",
            Self::ReadError => "ReadError",
            Self::WriteError => "WriteError",
            Self::RemoteProtocolError => "RemoteProtocolError",
            Self::LocalProtocolError => "LocalProtocolError",
            Self::ProxyError => "ProxyError",
            Self::InvalidUrl => "InvalidURL",
            Self::RuntimeError => "RuntimeError",
            Self::UnsupportedProtocol => "UnsupportedProtocol",
            Self::DecodingError => "DecodingError",
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{text}")]
pub(crate) struct HttpError {
    pub(crate) kind: ErrorKind,
    pub(crate) text: String,
    source: Option<Box<dyn Error + Send + Sync>>,
}

impl HttpError {
    pub(crate) fn new(kind: ErrorKind, text: impl Into<String>) -> Self {
        Self {
            kind,
            text: text.into(),
            source: None,
        }
    }
    pub(super) fn timeout(kind: ErrorKind) -> Self {
        Self::new(kind, String::new())
    }
    pub(super) fn closed() -> Self {
        Self::new(
            ErrorKind::RuntimeError,
            "Cannot send a request, as the client has been closed.",
        )
    }
    pub(super) fn from_error(kind: ErrorKind, error: impl Error + Send + Sync + 'static) -> Self {
        Self {
            kind,
            text: error.to_string(),
            source: Some(Box::new(error)),
        }
    }
    pub(super) fn invalid(error: impl Error + Send + Sync + 'static) -> Self {
        Self::from_error(ErrorKind::InvalidUrl, error)
    }
    pub(super) fn local(error: impl Error + Send + Sync + 'static) -> Self {
        Self::from_error(ErrorKind::LocalProtocolError, error)
    }
    pub(super) fn remote(error: &hyper::Error, first_line: &[u8]) -> Self {
        if let Some(error) = socket_error(error) {
            return error;
        }
        let message = if error.is_parse() && !first_line.is_empty() {
            let repr = crate::python::str_repr(&String::from_utf8_lossy(first_line));
            format!("illegal status line: bytearray(b{repr})")
        } else if error.is_incomplete_message() || error.is_closed() || error.is_canceled() {
            "Server disconnected without sending a response.".to_owned()
        } else {
            error.to_string()
        };
        Self::new(ErrorKind::RemoteProtocolError, message)
    }
    pub(super) fn truncated(error: &hyper::Error, read: usize, length: Option<u64>) -> Self {
        if let Some(error) = socket_error(error) {
            return error;
        }
        let cause = length.map_or_else(
            || "incomplete chunked read".to_owned(),
            |size| format!("received {read} bytes, expected {size}"),
        );
        Self::new(
            ErrorKind::RemoteProtocolError,
            format!("peer closed connection without sending complete message body ({cause})"),
        )
    }
}

fn socket_error(error: &hyper::Error) -> Option<HttpError> {
    let mut source = error.source();
    while let Some(inner) = source {
        source = inner.source();
        if let Some(cause) = inner.downcast_ref::<io::Error>() {
            match cause.kind() {
                io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted => {
                    return Some(HttpError::new(ErrorKind::ReadError, ""));
                }
                io::ErrorKind::BrokenPipe => {
                    return Some(HttpError::new(ErrorKind::WriteError, ""));
                }
                _ => {}
            }
        }
    }
    None
}
