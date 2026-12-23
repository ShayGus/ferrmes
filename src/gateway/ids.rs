//! The names and numbers that the wire format and the database use. Each has its own type, so that two of
//! them cannot be swapped by mistake.

use std::{fmt, sync::Arc};

use rusqlite::{
    ToSql,
    types::{Assign, FromSql, FromSqlResult, ValueRef},
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

macro_rules! text_ids {
    ($($(#[$doc:meta])* $name:ident,)*) => {$(
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub(super) struct $name(Arc<str>);

        impl fmt::Display for $name {
            fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
                to.write_str(&self.0)
            }
        }

        impl From<String> for $name {
            fn from(text: String) -> Self {
                Self(text.into())
            }
        }

        impl ToSql for $name {
            fn to_sql(&self, to: Assign<'_>) -> rusqlite::Result<()> {
                self.0.to_sql(to)
            }
        }

        impl FromSql for $name {
            fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
                Ok(Self(value.as_str()?.into()))
            }
        }
    )*};
}

text_ids! {
    /// The full path of a profile home. Hermes names a profile by it.
    ProfileId,
    /// One run of the gateway program.
    InstanceId,
    /// The user who asks. For a client on this computer it is `uid:` and the number of the user.
    PrincipalId,
    /// One chat.
    SessionId,
    /// One connection that watches one chat.
    SubscriptionId,
    /// One message that the gateway accepted.
    AdmissionId,
    /// The name that the client gave to a message, so that it can send the message again safely.
    SubmissionId,
}

impl SessionId {
    pub(super) fn as_str(&self) -> &str {
        &self.0
    }
}

/// 32 hexadecimal digits that nobody can guess: a random UUID from the random numbers of the system.
pub(super) fn random_hex() -> String {
    Uuid::new_v4().simple().to_string()
}

/// A random number from 0 to 1, for a pause that is not the same in each program.
pub(super) fn random_part() -> f64 {
    let (number, ..) = Uuid::new_v4().as_fields();
    f64::from(number) / f64::from(u32::MAX)
}

macro_rules! counters {
    ($($(#[$doc:meta])* $name:ident,)*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub(super) struct $name(i64);

        impl ToSql for $name {
            fn to_sql(&self, to: Assign<'_>) -> rusqlite::Result<()> {
                self.0.to_sql(to)
            }
        }

        impl FromSql for $name {
            fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
                Ok(Self(value.as_i64()?))
            }
        }
    )*};
}

counters! {
    /// The number of gateways that opened the database until now.
    Epoch,
    /// The place of a message in all messages that the gateways of a home accepted.
    Place,
    /// The place of an event in the events of a chat.
    Sequence,
    /// The number of turns that a chat has started.
    Generation,
    /// The number of changes to the text of a chat.
    Revision,
    /// A row of the table `messages`.
    RowId,
}

impl Sequence {
    /// Moves to the next number and returns it.
    pub(super) fn advance(&mut self) -> Self {
        self.0 += 1;
        *self
    }
}

impl Revision {
    pub(super) fn advance(&mut self) {
        self.0 += 1;
    }
}
