//! Connector upgrade authentication, as in `gateway/relay/auth.py`.
//! Hermes Agent v1.0.8, MIT (see `hermes/relay_LICENSE`).

use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine as _};
use chrono::Utc;
use hmac::{Hmac, KeyInit as _, Mac as _};
use serde_json::Value;
use sha2::Sha256;

use crate::wire_json;

#[derive(Clone)]
pub(super) struct Credentials {
    pub gateway_id: String,
    pub secret: String,
    pub delivery_key: String,
}

impl Credentials {
    pub fn new(gateway_id: String, secret: String, delivery_key: String) -> Option<Self> {
        if gateway_id.is_empty() || secret.is_empty() {
            return None;
        }
        Some(Self {
            gateway_id,
            secret,
            delivery_key,
        })
    }

    pub fn upgrade_token(&self) -> String {
        token(&self.gateway_id, &self.secret, Utc::now().timestamp(), 300)
    }

    /// The signature of a value that the gateway saves and checks again after a restart.
    pub fn sign(&self, value: Value) -> String {
        sign(&self.secret, &wire_json::canonical(value))
    }
}

pub(super) fn token(payload: &str, secret: &str, now: i64, ttl: i64) -> String {
    let expiry = if ttl > 0 { now.saturating_add(ttl) } else { 0 };
    let signed = format!("{payload}:{expiry}");
    let signature = sign(secret, &signed);
    BASE64_URL_SAFE_NO_PAD.encode(format!("{signed}:{signature}"))
}

#[expect(clippy::expect_used, reason = "HMAC accepts keys of every length")]
fn sign(secret: &str, text: &str) -> String {
    // The HMAC constructor accepts any key length, including long UTF-8 keys.
    let mut mac =
        Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC accepts every key length");
    mac.update(text.as_bytes());
    base16ct::lower::encode_string(&mac.finalize().into_bytes())
}
