//! What points at a chat, a message or a tool call. Each id has its own type, so that two of them cannot be swapped.

use std::fmt;

use rustpython_wtf8::{Wtf8, Wtf8Buf};
use uuid::Uuid;

/// An id without text points at nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("an id must not be empty")]
pub struct EmptyIdError;

macro_rules! non_empty_ids {
    ($storage:ty, $view:ty, $access:ident; $($(#[$doc:meta])* $name:ident,)*) => {$(
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash)]
        pub struct $name($storage);

        impl $name {
            /// # Errors
            ///
            /// If the text is empty.
            pub fn new(text: impl Into<$storage>) -> Result<Self, EmptyIdError> {
                let text = text.into();
                if text.is_empty() { Err(EmptyIdError) } else { Ok(Self(text)) }
            }

            #[must_use]
            pub fn $access(&self) -> &$view {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = EmptyIdError;

            fn try_from(text: String) -> Result<Self, Self::Error> {
                Self::new(text)
            }
        }
    )*};
}

non_empty_ids! {
    String, str, as_str;
    /// A chat. Hermes calls a chat a session.
    SessionId,
    /// Where a chat comes from, for example `cli` or `telegram`.
    Source,
    /// The id that a chat app gave to a message.
    PlatformMessageId,
}

non_empty_ids! {
    Wtf8Buf, Wtf8, as_wtf8;
    /// The id of a message that stays the same when Hermes copies the message to another row.
    MessageUid,
    /// The id of a tool call that stays the same. Two calls never share one, unlike a [`ToolCallId`].
    ToolCallUid,
}

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl MessageUid {
    #[must_use]
    pub fn random() -> Self {
        Self(Uuid::new_v4().simple().to_string().into())
    }
}

impl ToolCallUid {
    #[must_use]
    pub fn random() -> Self {
        Self(Uuid::new_v4().simple().to_string().into())
    }
}

/// The id that a model provider gave to a tool call. A provider can use it again for a later call, or leave it empty.
///
/// It comes from JSON, so it can have half of a surrogate pair.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ToolCallId(Wtf8Buf);

impl ToolCallId {
    #[must_use]
    pub fn as_wtf8(&self) -> &Wtf8 {
        &self.0
    }
}

impl<T: Into<Wtf8Buf>> From<T> for ToolCallId {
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

/// A legacy database can store a decimal ID as text, beyond the range of a SQLite row number.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StoredMessageId(StoredRow);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum StoredRow {
    Sqlite(MessageId),
    Decimal(Box<str>),
}

impl StoredMessageId {
    /// Accepts the canonical decimal form of an integer, with no leading zero or plus sign.
    #[must_use]
    pub fn from_decimal(decimal: &str) -> Option<Self> {
        if let Ok(row) = decimal.parse::<i64>()
            && decimal == row.to_string()
        {
            return Some(MessageId::new(row).into());
        }
        let digits = decimal.strip_prefix('-').unwrap_or(decimal);
        if (19..=4300).contains(&digits.len())
            && !digits.starts_with('0')
            && digits.bytes().all(|byte| byte.is_ascii_digit())
            && decimal.parse::<i64>().is_err()
        {
            return Some(Self(StoredRow::Decimal(decimal.into())));
        }
        None
    }

    #[must_use]
    pub fn sqlite_id(&self) -> Option<MessageId> {
        match self.0 {
            StoredRow::Sqlite(id) => Some(id),
            StoredRow::Decimal(_) => None,
        }
    }
}

impl From<MessageId> for StoredMessageId {
    fn from(id: MessageId) -> Self {
        Self(StoredRow::Sqlite(id))
    }
}

impl fmt::Display for StoredMessageId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            StoredRow::Sqlite(id) => id.get().fmt(formatter),
            StoredRow::Decimal(text) => formatter.write_str(text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_cannot_be_empty() {
        assert_eq!(SessionId::new(""), Err(EmptyIdError));
        assert_eq!(MessageUid::try_from(String::new()), Err(EmptyIdError));
        assert_eq!(MessageUid::new("a").unwrap().as_wtf8(), Wtf8::new("a"));
    }

    #[test]
    fn random_ids_differ() {
        let ids = [MessageUid::random(), MessageUid::random()];
        assert_ne!(ids[0], ids[1]);
        assert!(ids.iter().all(|id| id.as_wtf8().len() == 32));
    }
}
