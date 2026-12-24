//! What points at a chat, a message or a tool call. Each id has its own type, so that two of them cannot be swapped.

use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// An id without text points at nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("an id must not be empty")]
pub struct EmptyIdError;

macro_rules! non_empty_ids {
    ($($(#[$doc:meta])* $name:ident,)*) => {$(
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String")]
        pub struct $name(String);

        impl $name {
            /// # Errors
            ///
            /// If the text is empty.
            pub fn new(text: impl Into<String>) -> Result<Self, EmptyIdError> {
                let text = text.into();
                if text.is_empty() { Err(EmptyIdError) } else { Ok(Self(text)) }
            }

            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = EmptyIdError;

            fn try_from(text: String) -> Result<Self, Self::Error> {
                Self::new(text)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    )*};
}

non_empty_ids! {
    /// A chat. Hermes calls a chat a session.
    SessionId,
    /// Where a chat comes from, for example `cli` or `telegram`.
    Source,
    /// The id of a message that stays the same when Hermes copies the message to another row.
    MessageUid,
    /// The id of a tool call that stays the same. Two calls never share one, unlike a [`ToolCallId`].
    ToolCallUid,
    /// The id that a chat app gave to a message.
    PlatformMessageId,
}

impl Source {
    /// Hermes uses this source for a chat when it does not know the real one.
    #[must_use]
    pub fn unknown() -> Self {
        Self("unknown".to_owned())
    }
}

impl MessageUid {
    #[must_use]
    pub fn random() -> Self {
        Self(random_id())
    }
}

impl ToolCallUid {
    #[must_use]
    pub fn random() -> Self {
        Self(random_id())
    }
}

/// 32 hexadecimal digits that nobody can guess.
fn random_id() -> String {
    Uuid::new_v4().simple().to_string()
}

/// The id that a model provider gave to a tool call. A provider can use it again for a later call, or leave it empty.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ToolCallId(String);

impl ToolCallId {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<T: Into<String>> From<T> for ToolCallId {
    fn from(text: T) -> Self {
        Self(text.into())
    }
}

/// The row of a message in the database. A later message has a higher number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MessageId(i64);

impl MessageId {
    #[must_use]
    pub fn new(row: i64) -> Self {
        Self(row)
    }

    #[must_use]
    pub fn get(self) -> i64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_cannot_be_empty() {
        assert_eq!(SessionId::new(""), Err(EmptyIdError));
        assert!(serde_json::from_str::<MessageUid>(r#""""#).is_err());
        assert_eq!(
            serde_json::from_str::<MessageUid>(r#""a""#).unwrap(),
            MessageUid::new("a").unwrap()
        );
    }

    #[test]
    fn random_ids_differ() {
        let ids = [MessageUid::random(), MessageUid::random()];
        assert_ne!(ids[0], ids[1]);
        assert!(ids.iter().all(|id| id.as_str().len() == 32));
    }
}
