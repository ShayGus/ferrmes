//! The errors of the Telegram interface, with the classes and the texts of the Python library that Hermes uses.
//! Hermes compares these texts, and shows them in its log.

use std::fmt;

use super::wire::Fault;

/// The class of an error. `EndPointNotFound` is a request that this server does not know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Telegram,
    Forbidden,
    InvalidToken,
    EndPointNotFound,
    Network,
    BadRequest,
    TimedOut,
    Conflict,
    /// The group has a new number.
    ChatMigrated(i64),
    /// Telegram wants a pause of this many seconds.
    RetryAfter(i64),
}

impl Kind {
    pub const fn class(self) -> &'static str {
        match self {
            Self::Telegram => "TelegramError",
            Self::Forbidden => "Forbidden",
            Self::InvalidToken => "InvalidToken",
            Self::EndPointNotFound => "EndPointNotFound",
            Self::Network => "NetworkError",
            Self::BadRequest => "BadRequest",
            Self::TimedOut => "TimedOut",
            Self::Conflict => "Conflict",
            Self::ChatMigrated(_) => "ChatMigrated",
            Self::RetryAfter(_) => "RetryAfter",
        }
    }
}

/// An error of a request to Telegram.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TelegramError {
    pub kind: Kind,
    text: String,
    /// What the connection says, when there was no answer.
    pub cause: Option<Fault>,
}

impl TelegramError {
    pub(crate) fn new(kind: Kind, text: &str) -> Self {
        Self {
            kind,
            text: own_text(text),
            cause: None,
        }
    }

    pub(crate) fn chat_migrated(chat: i64) -> Self {
        let text = format!("Group migrated to supergroup. New chat id: {chat}");
        Self::new(Kind::ChatMigrated(chat), &text)
    }

    pub(crate) fn retry_after(seconds: i64) -> Self {
        let text = format!("Flood control exceeded. Retry in {seconds} seconds");
        Self::new(Kind::RetryAfter(seconds), &text)
    }
}

impl From<Fault> for TelegramError {
    fn from(fault: Fault) -> Self {
        const NO_PLACE: &str = "Pool timeout: All connections in the connection pool are occupied. Request was *not* \
             sent to Telegram. Consider adjusting the connection pool size or the pool timeout.";
        let mut error = match fault.kind {
            kind if kind.is_no_place() => Self::new(Kind::TimedOut, NO_PLACE),
            kind if kind.is_timeout() => Self::new(Kind::TimedOut, "Timed out"),
            _ => Self::new(Kind::Network, &fault.to_string()),
        };
        error.cause = Some(fault);
        error
    }
}

impl fmt::Display for TelegramError {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str(&self.text)
    }
}

impl std::error::Error for TelegramError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.cause.as_ref().map(|cause| cause as _)
    }
}

/// The text without the first words that say nothing. Then the first letter is a large one, and all others are small.
fn own_text(text: &str) -> String {
    let short = text.strip_prefix("Error: ").unwrap_or(text);
    let short = short.strip_prefix("[Error]: ").unwrap_or(short);
    let short = short.strip_prefix("Bad Request: ").unwrap_or(short);
    if short == text {
        return text.to_owned();
    }
    let mut letters = short.chars();
    letters.next().map_or_else(String::new, |first| {
        first
            .to_uppercase()
            .chain(letters.as_str().to_lowercase().chars())
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::{super::wire::FaultKind, *};

    #[test]
    fn a_refusal_loses_its_first_words_and_its_large_letters() {
        let error = TelegramError::new(
            Kind::BadRequest,
            "Bad Request: can't parse entities: Tag <B>",
        );
        assert_eq!(error.to_string(), "Can't parse entities: tag <b>");
        let error = TelegramError::new(Kind::Forbidden, "Forbidden: bot was blocked by the User");
        assert_eq!(error.to_string(), "Forbidden: bot was blocked by the User");
        assert_eq!(own_text("Bad Request: "), "");
    }

    #[test]
    fn a_fault_of_the_connection_stays_behind_the_error() {
        let fault = Fault::new(FaultKind::ConnectError, "All connection attempts failed");
        let error = TelegramError::from(fault.clone());
        assert_eq!(error.kind.class(), "NetworkError");
        assert_eq!(
            error.to_string(),
            "httpx.ConnectError: All connection attempts failed"
        );
        assert_eq!(error.cause, Some(fault));
        let error = TelegramError::from(Fault::new(FaultKind::ReadTimeout, ""));
        assert_eq!(
            (error.kind, error.text.as_str()),
            (Kind::TimedOut, "Timed out")
        );
        let error = TelegramError::from(Fault::new(FaultKind::PoolTimeout, ""));
        assert!(error.text.starts_with("Pool timeout: All connections"));
    }
}
