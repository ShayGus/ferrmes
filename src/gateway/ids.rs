//! The names and numbers that the wire format uses. Each has its own type, so that two of them
//! cannot be swapped by mistake.

use std::{fmt, sync::Arc};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

macro_rules! text_ids {
    ($($(#[$doc:meta])* $name:ident,)*) => {$(
        $(#[$doc])*
        #[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub(super) struct $name(Arc<str>);

        impl From<String> for $name {
            fn from(text: String) -> Self {
                Self(text.into())
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }
    )*};
}

text_ids! {
    /// The full path of a profile home. Hermes names a profile by it.
    ProfileId,
    /// One run of the gateway program.
    InstanceId,
    /// One chat.
    SessionId,
    /// One connection that watches one chat.
    SubscriptionId,
    /// One message that the gateway accepted.
    AdmissionId,
    /// The name that the client gave to a message, so that it can send the message again safely.
    SubmissionId,
}

/// 32 hexadecimal digits that nobody can guess: a random UUID from the random numbers of the system.
pub(super) fn random_hex() -> String {
    Uuid::new_v4().simple().to_string()
}

macro_rules! counters {
    ($($(#[$doc:meta])* $name:ident,)*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(transparent)]
        pub(super) struct $name(i64);

        impl From<i64> for $name {
            fn from(number: i64) -> Self {
                Self(number)
            }
        }

        impl From<$name> for i64 {
            fn from(number: $name) -> Self {
                number.0
            }
        }
    )*};
}

counters! {
    /// The number of starts of a gateway with this profile. A yes that a person gave to an earlier run never counts for
    /// this one.
    Epoch,
    /// The place of an event in the events of a chat.
    Sequence,
    /// The number of turns that a chat has started.
    Generation,
    /// The number of changes to the text of a chat.
    Revision,
}

impl Sequence {
    /// Moves to the next number and returns it.
    pub(super) fn advance(&mut self) -> Self {
        self.0 += 1;
        *self
    }
}
