//! Names that must not be empty. Each has its own type, so that two of them cannot be swapped by mistake.

use std::{borrow::Cow, fmt};

use rusqlite::{
    ToSql,
    types::{Assign, FromSql, FromSqlResult, ValueRef},
};
use uuid::Uuid;

/// A new name of 32 hexadecimal digits that nobody can guess.
pub(crate) fn random_name() -> String {
    Uuid::new_v4().simple().to_string()
}

/// A name without a letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a chat, its source and the role of a message need a name")]
pub struct EmptyName;

macro_rules! names {
    ($($(#[$doc:meta])* $name:ident,)*) => {$(
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash)]
        pub struct $name(Cow<'static, str>);

        impl $name {
            /// # Errors
            ///
            /// If the text is empty.
            pub fn new(text: impl Into<Cow<'static, str>>) -> Result<Self, EmptyName> {
                let text = text.into();
                if text.is_empty() { Err(EmptyName) } else { Ok(Self(text)) }
            }

            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl ToSql for $name {
            fn to_sql(&self, to: Assign<'_>) -> rusqlite::Result<()> {
                self.as_str().to_sql(to)
            }
        }

        /// A stored name stays as it is, also if it is empty.
        impl FromSql for $name {
            fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
                String::column_result(value).map(|text| Self(text.into()))
            }
        }
    )*};
}

names! {
    /// The name of a chat. Hermes calls a chat a session.
    SessionId,
    /// Where a chat comes from, for example `cli` or `telegram`.
    Source,
    /// Who speaks in a message.
    Role,
}

impl Role {
    pub const SYSTEM: Self = Self(Cow::Borrowed("system"));
    pub const USER: Self = Self(Cow::Borrowed("user"));
    pub const ASSISTANT: Self = Self(Cow::Borrowed("assistant"));
    pub const TOOL: Self = Self(Cow::Borrowed("tool"));
}
