//! What the Telegram interface needs from the connection: one request, its answer, and what can go wrong.

use std::{fmt, time::Duration};

use crate::form::Form;

/// What went wrong with the connection, with the names of the Python library that Hermes uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaultKind {
    /// There was no free place, so nothing left.
    PoolTimeout,
    ConnectTimeout,
    ConnectError,
    WriteTimeout,
    WriteError,
    ReadTimeout,
    ReadError,
    RemoteProtocolError,
    ProxyError,
    UnsupportedProtocol,
}

impl FaultKind {
    pub const fn class(self) -> &'static str {
        match self {
            Self::PoolTimeout => "PoolTimeout",
            Self::ConnectTimeout => "ConnectTimeout",
            Self::ConnectError => "ConnectError",
            Self::WriteTimeout => "WriteTimeout",
            Self::WriteError => "WriteError",
            Self::ReadTimeout => "ReadTimeout",
            Self::ReadError => "ReadError",
            Self::RemoteProtocolError => "RemoteProtocolError",
            Self::ProxyError => "ProxyError",
            Self::UnsupportedProtocol => "UnsupportedProtocol",
        }
    }

    pub(crate) const fn is_no_place(self) -> bool {
        matches!(self, Self::PoolTimeout)
    }

    pub(crate) const fn is_timeout(self) -> bool {
        matches!(
            self,
            Self::PoolTimeout | Self::ConnectTimeout | Self::WriteTimeout | Self::ReadTimeout
        )
    }

    /// Whether Telegram did not get the request. So another try cannot send a message two times.
    pub(crate) const fn is_not_sent(self) -> bool {
        matches!(
            self,
            Self::PoolTimeout | Self::ConnectTimeout | Self::ConnectError
        )
    }

    /// Whether Telegram can have the request. The old connections must not serve another one.
    pub(crate) const fn is_maybe_sent(self) -> bool {
        matches!(
            self,
            Self::ReadTimeout
                | Self::WriteTimeout
                | Self::WriteError
                | Self::ReadError
                | Self::RemoteProtocolError
        )
    }
}

/// A fault of the connection. Its text never holds the address of the request, because the token is in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub kind: FaultKind,
    pub text: String,
}

impl Fault {
    pub fn new(kind: FaultKind, text: impl Into<String>) -> Self {
        Self {
            kind,
            text: text.into(),
        }
    }

    /// The error as the Python library shows it in a log line.
    pub(crate) fn shown(&self) -> String {
        let text = ferrmes_base::python::quoted(&self.text);
        format!("{}({text})", self.kind.class())
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(to, "httpx.{}: {}", self.kind.class(), self.text)
    }
}

impl std::error::Error for Fault {}

/// How long each step of a request may take. `None` is no limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub connect: Option<Duration>,
    pub read: Option<Duration>,
    pub write: Option<Duration>,
    pub pool: Option<Duration>,
}

/// One request.
#[derive(Clone, Debug)]
pub struct Request {
    pub address: String,
    /// `None` is a request that only reads.
    pub form: Option<Form>,
    pub limits: Limits,
}

/// The answer to a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    pub body: bytes::Bytes,
}

/// Connections that carry requests.
pub trait Wire: Send + Sync {
    fn send(&self, request: &Request) -> impl Future<Output = Result<Answer, Fault>> + Send;
}
