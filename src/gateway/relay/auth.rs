//! The proof that this gateway gives to the connector. The connector checks the same bytes.

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::gateway::rules::{Call, Rule, macros::plain};

const TIME: &str = "gateway.relay.auth:time.time()";

pub(in crate::gateway) const RULES: &[Rule] = &[
    plain!(
        "gateway.relay.auth:sign",
        &[],
        |call, payload: String, secret: String| sign(&payload, &secret)?
    ),
    plain!(
        "gateway.relay.auth:make_token",
        &[TIME],
        |call, payload: String, secret: String, ttl_seconds: i64| {
            token(call, &payload, &secret, ttl_seconds)?
        }
    ),
    plain!(
        "gateway.relay.auth:make_upgrade_token",
        &[TIME],
        |call, gateway_id: String, secret: String, ttl_seconds: i64| {
            token(call, &gateway_id, &secret, ttl_seconds)?
        }
    ),
];

/// `HMAC-SHA256` as text.
fn sign(text: &str, secret: &str) -> Option<String> {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).ok()?;
    mac.update(text.as_bytes());
    Some(base16ct::lower::encode_string(&mac.finalize().into_bytes()))
}

/// The text, the second at which it ends, and the proof for both. Zero seconds mean that it never ends.
fn token(call: &Call, text: &str, secret: &str, seconds: i64) -> Option<String> {
    let end = if seconds > 0 {
        let now: f64 = call.need(TIME)?;
        format!("{now:.0}").parse::<i64>().ok()? + seconds
    } else {
        0
    };
    let signed = format!("{text}:{end}");
    let proof = sign(&signed, secret)?;
    Some(URL_SAFE_NO_PAD.encode(format!("{signed}:{proof}")))
}
