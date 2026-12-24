//! What can go wrong with a call to Slack.

use crate::client::Answer;

/// The kind of an [`Error`]. Each one is a class of errors of the Python libraries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Slack said no, or its answer has another form than an answer of Slack.
    Api,
    /// The call itself is wrong, and never left.
    Request,
    /// Slack took too long.
    TimeLimit,
    /// No connection to the server.
    Connect,
    /// The name of the server is not known.
    Name,
    /// The server is not the one that it says.
    Certificate,
    /// The proxy did not answer.
    Proxy,
    /// The proxy answered, and did not let the call through.
    ProxyRefused,
    /// The server ended the connection before its answer.
    Disconnected,
    /// The connection broke.
    Broken,
    /// The answer ended too early.
    Cut,
    /// The answer is not HTTP.
    NoHttp,
    /// The address is wrong.
    Address,
    /// A file is not there, or the bot may not read it.
    File(FileProblem),
    /// Python gives this one for an answer that is no dictionary.
    NoDictionary,
    /// Python gives this one for an answer without the list of files.
    NoList,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileProblem {
    Missing,
    NotAllowed,
    Folder,
    Other,
}

impl Kind {
    /// The module and the class in Python.
    #[must_use]
    pub const fn class(self) -> &'static str {
        match self {
            Self::Api => "slack_sdk.errors:SlackApiError",
            Self::Request => "slack_sdk.errors:SlackRequestError",
            Self::TimeLimit => "builtins:TimeoutError",
            Self::Connect => "aiohttp.client_exceptions:ClientConnectorError",
            Self::Name => "aiohttp.client_exceptions:ClientConnectorDNSError",
            Self::Certificate => "aiohttp.client_exceptions:ClientConnectorCertificateError",
            Self::Proxy => "aiohttp.client_exceptions:ClientProxyConnectionError",
            Self::ProxyRefused => "aiohttp.client_exceptions:ClientHttpProxyError",
            Self::Disconnected => "aiohttp.client_exceptions:ServerDisconnectedError",
            Self::Broken => "aiohttp.client_exceptions:ClientOSError",
            Self::Cut => "aiohttp.client_exceptions:ClientPayloadError",
            Self::NoHttp => "aiohttp.client_exceptions:ClientResponseError",
            Self::Address => "aiohttp.client_exceptions:InvalidUrlClientError",
            Self::File(FileProblem::Missing) => "builtins:FileNotFoundError",
            Self::File(FileProblem::NotAllowed) => "builtins:PermissionError",
            Self::File(FileProblem::Folder) => "builtins:IsADirectoryError",
            Self::File(FileProblem::Other) => "builtins:OSError",
            Self::NoDictionary => "builtins:AttributeError",
            Self::NoList => "builtins:TypeError",
        }
    }

    /// Whether the library makes the same call one more time.
    pub(crate) const fn is_worth_another_try(self) -> bool {
        matches!(
            self,
            Self::Connect
                | Self::Name
                | Self::Certificate
                | Self::Proxy
                | Self::Disconnected
                | Self::Broken
        )
    }
}

/// Why a call to Slack did not work. Its text is that of `str(error)` in Python.
#[derive(Clone, Debug, thiserror::Error)]
#[error("{text}")]
pub struct Error {
    pub kind: Kind,
    text: String,
    answer: Option<Box<Answer>>,
}

impl Error {
    pub(crate) fn new(kind: Kind, text: impl Into<String>) -> Self {
        Self {
            kind,
            text: text.into(),
            answer: None,
        }
    }

    pub(crate) fn of_answer(message: &str, answer: Answer) -> Self {
        let text = format!("{message}\nThe server responded with: {answer}");
        Self {
            kind: Kind::Api,
            text,
            answer: Some(Box::new(answer)),
        }
    }

    /// The answer of Slack that has the reason. Errors of the connection have none.
    #[must_use]
    pub fn answer(&self) -> Option<&Answer> {
        self.answer.as_deref()
    }

    /// The short name that Slack gives its reason, for example `channel_not_found`.
    #[must_use]
    pub fn code(&self) -> Option<&str> {
        self.answer()?.get("error")?.as_str()
    }
}
