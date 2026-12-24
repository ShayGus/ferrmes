//! What the connections to the chat apps share: how a request can fail, and how a person reads it.

use std::{error::Error, fmt, io, time::Duration};

use reqwest::{Client, StatusCode};
use serde_json::Value;

/// Why a chat app did not do what the bot asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// The server answered, and its answer is an error.
    Answer { status: u16, text: String },
    /// The login does not work.
    Login(String),
    /// The server is silent.
    TimeOut,
    /// No answer came, or nobody can read it.
    Connection(String),
    /// The request itself is wrong, so nobody sent it.
    Request(String),
}

impl fmt::Display for Problem {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str(match self {
            Self::TimeOut => "timed out",
            Self::Answer { text, .. }
            | Self::Login(text)
            | Self::Connection(text)
            | Self::Request(text) => text,
        })
    }
}

impl Error for Problem {}

impl From<reqwest::Error> for Problem {
    /// The text has no address, because an address can have a key in it. It has the words of the system, such as
    /// `Connection refused`: they decide whether the gateway tries again.
    fn from(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            return Self::TimeOut;
        }
        let host = error.url().and_then(|url| url.host_str()).unwrap_or("?");
        let start = if error.is_connect() {
            format!("Cannot connect to {host}: ")
        } else {
            String::new()
        };
        let error = error.without_url();
        let mut reason: &dyn Error = &error;
        while let Some(source) = reason.source() {
            reason = source;
        }
        let text = match reason.downcast_ref::<io::Error>().map(io::Error::kind) {
            Some(io::ErrorKind::UnexpectedEof) => "Connection aborted".to_owned(),
            _ => reason.to_string(),
        };
        Self::Connection(format!("{start}{text}"))
    }
}

/// A client that gives up when a server is silent for this time. A long answer that still moves can take longer.
pub fn client(silence: Duration) -> Result<Client, Problem> {
    let client = Client::builder()
        .connect_timeout(silence)
        .read_timeout(silence);
    Ok(client.build()?)
}

/// The words of HTTP for a number, such as `Not Found`.
pub fn words_of(status: StatusCode) -> &'static str {
    status.canonical_reason().unwrap_or_default()
}

/// The text of a field, or an empty text.
pub fn text<'a>(value: &'a Value, name: &str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or_default()
}
