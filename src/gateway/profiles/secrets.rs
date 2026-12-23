//! Checks of secrets and signatures. A wrong value takes as long as a right one.

use base16ct::lower;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use subtle::ConstantTimeEq;

/// Whether the secret from outside is the expected one. An expected secret that is not set never matches.
pub(super) fn secrets_match(given: &[u8], expected: &[u8]) -> bool {
    !expected.is_empty() && bool::from(given.ct_eq(expected))
}

/// The HMAC-SHA256 of the parts, one after the other.
pub(super) fn hmac_sha256(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(key) else {
        unreachable!("HMAC takes a key of any length")
    };
    for part in parts {
        mac.update(part);
    }
    mac.finalize().into_bytes().into()
}

/// The same as lower case hexadecimal text.
pub(super) fn hex_hmac(key: &[u8], parts: &[&[u8]]) -> String {
    lower::encode_string(&hmac_sha256(key, parts))
}
