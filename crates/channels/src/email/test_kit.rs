//! Conversions for the email calls of the Hermes test bridge.

use super::{
    identity::{self, Authentication},
    parts::Part,
};
use base64::prelude::{BASE64_STANDARD, Engine as _};

pub use super::{
    address::of_sender as address,
    decode::{header, html},
};

/// The test kit puts a Python byte string in a base64 envelope.
/// The bytes inside have already had any MIME transfer encoding removed.
#[must_use]
pub fn decode(payload: &str, charset: Option<&str>) -> Option<String> {
    let bytes = BASE64_STANDARD.decode(payload).ok()?;
    Some(super::decode::text(&bytes, charset))
}

/// The reference test has already parsed the message. Keep every header
/// in its original position so the normal field lookup chooses the result.
#[must_use]
pub fn authentication(headers: &[(String, String)], sender: &str, pin: &str) -> (bool, String) {
    let part = Part {
        fields: headers
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_bytes()))
            .collect(),
        body: &[],
        mime: String::new(),
    };
    let first = part
        .field("Authentication-Results")
        .map(String::from_utf8_lossy);
    let auth = identity::authenticate(sender, first.as_deref(), pin);
    (
        !matches!(auth, Authentication::Failed(_)),
        auth.reason().to_owned(),
    )
}
