//! The requests to Microsoft, with the texts of the Python libraries for a problem.

use std::time::Duration;

use ferrmes_net::{
    client::{Client, Options, Timeouts},
    error::{Library, WebError},
    proxy::Proxies,
    reply::Reply,
};
use thiserror::Error;

/// Why there is no good answer.
#[derive(Debug, Error)]
pub enum Problem {
    /// The server refused the request.
    #[error("{text}")]
    Answer { status: u16, text: String },
    /// The bot gets no key.
    #[error("{0}")]
    Login(String),
    #[error("{0}")]
    Web(#[from] WebError),
    /// The request itself has a mistake.
    #[error("{0}")]
    Request(String),
}

/// A client with one time limit for each step. The Teams SDK has no limit for its messages.
pub(crate) fn client(limit: Option<Duration>) -> Client {
    Options {
        proxies: Proxies::Environment,
        timeouts: limit.map_or(Timeouts::NONE, Timeouts::each),
        ..Options::new(Library::Httpx)
    }
    .build()
}

/// `raise_for_status` of `httpx`.
pub(crate) fn good(reply: Reply) -> Result<Reply, Problem> {
    if reply.is_ok() {
        return Ok(reply);
    }
    let status = reply.status();
    let kind = match status {
        100..200 => "Informational response",
        300..400 => "Redirect response",
        400..500 => "Client error",
        _ => "Server error",
    };
    let (reason, address) = (reply.reason(), reply.url());
    let to = reply
        .header("location")
        .filter(|_| (300..400).contains(&status));
    let to = to.map_or_else(String::new, |to| format!("\nRedirect location: '{to}'"));
    Err(Problem::Answer {
        status,
        text: format!(
            "{kind} '{status} {reason}' for url '{address}'{to}\nFor more information check: \
             https://developer.mozilla.org/en-US/docs/Web/HTTP/Status/{status}"
        ),
    })
}
