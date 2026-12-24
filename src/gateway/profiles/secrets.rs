//! Checks of secrets and signatures. A wrong value takes as long as a right one.

use base16ct::lower;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use subtle::ConstantTimeEq;

/// Whether the secret from outside is the expected one. An expected secret that is not set never matches.
pub(in crate::gateway) fn secrets_match(given: &[u8], expected: &[u8]) -> bool {
    !expected.is_empty() && is_same(given, expected)
}

/// Whether both are the same. The time shows only whether the lengths are the same.
pub(in crate::gateway) fn is_same(a: &[u8], b: &[u8]) -> bool {
    a.ct_eq(b).into()
}

/// The HMAC-SHA256 of the parts, one after the other.
pub(in crate::gateway) fn hmac_sha256(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(key) else {
        unreachable!("HMAC takes a key of any length")
    };
    for part in parts {
        mac.update(part);
    }
    mac.finalize().into_bytes().into()
}

/// The same as lower case hexadecimal text.
/// `gateway.platforms.webhook:_hex_hmac` of Hermes.
pub(in crate::gateway) fn hex_hmac(key: &[u8], parts: &[&[u8]]) -> String {
    lower::encode_string(&hmac_sha256(key, parts))
}
