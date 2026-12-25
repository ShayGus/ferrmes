//! Provider authentication. Return only the identity covered by the selected
//! scheme. An unsigned id is retained solely for pre-upgrade receipt lookup.

use axum::http::HeaderMap;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use hmac::{Hmac, KeyInit as _, Mac as _};
use sha2::{Digest as _, Sha256};
use std::borrow::Cow;
use subtle::ConstantTimeEq as _;
use tracing::{debug, warn};

use super::{LOG, settings::LOCAL};
use crate::python::{is_whitespace, parse_int};

pub(super) struct Identity {
    pub id: String,
    pub previous: Option<String>,
}

#[derive(Clone, Copy)]
enum Scheme<'a> {
    Standard {
        id: &'a str,
        timestamp: &'a str,
        signatures: &'a str,
    },
    Linear,
    Github,
    Gitlab,
    Generic,
    Legacy,
}

impl Scheme<'_> {
    fn name(self) -> &'static str {
        match self {
            Self::Standard { .. } => "standard",
            Self::Linear => "linear",
            Self::Github => "github",
            Self::Gitlab => "gitlab",
            Self::Generic => "v2",
            Self::Legacy => "v1",
        }
    }
    fn pinned(self, pin: &str) -> bool {
        matches!(
            (self, pin),
            (Self::Standard { .. }, "generic" | "gitlab")
                | (Self::Generic, "generic")
                | (Self::Linear, "linear")
                | (Self::Github, "github")
                | (Self::Gitlab, "gitlab")
        )
    }
}

pub(super) fn sha256(data: &[u8]) -> String {
    base16ct::lower::encode_string(&Sha256::digest(data))
}

pub(super) fn digest(key: &[u8], pieces: &[&[u8]]) -> Option<[u8; 32]> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).ok()?;
    for part in pieces {
        mac.update(part);
    }
    Some(mac.finalize().into_bytes().into())
}

fn matches(provided: &str, expected: &str) -> bool {
    !expected.is_empty() && provided.as_bytes().ct_eq(expected.as_bytes()).into()
}

fn fresh(stamp: &str, now: f64, route: Option<&str>) -> bool {
    let Some(number) = parse_int(stamp).ok().and_then(|s| s.parse::<f64>().ok()) else {
        return false;
    };
    if (now - number).abs() <= 300.0 {
        return true;
    }
    if let Some(name) = route {
        warn!(target:LOG,"[webhook] Route '{name}' generic HMAC V2 timestamp outside replay window");
    } else {
        warn!(target:LOG,"[webhook] Svix signature timestamp outside replay window");
    }
    false
}

fn verify_standard(
    signed: &[u8],
    secret: &str,
    id: &str,
    stamp: &str,
    signatures: &str,
    now: f64,
) -> Option<Identity> {
    if id.is_empty() || stamp.is_empty() || signatures.is_empty() || !fresh(stamp, now, None) {
        return None;
    }
    let key = if let Some(encoded) = secret.strip_prefix("whsec_") {
        let Ok(bytes) = STANDARD.decode(encoded) else {
            debug!(target:LOG,"[webhook] Invalid whsec_ Svix signing secret");
            return None;
        };
        if bytes.iter().all(|b| matches!(*b, 0 | b' ' | b'\t'..=b'\r')) {
            return None;
        }
        Cow::Owned(bytes)
    } else {
        debug!(target:LOG,"[webhook] Validating Svix-style signature with raw secret");
        Cow::Borrowed(secret.as_bytes())
    };
    let expected = STANDARD.encode(digest(
        &key,
        &[id.as_bytes(), b".", stamp.as_bytes(), b".", signed],
    )?);
    signatures
        .split(is_whitespace)
        .filter_map(|s| s.strip_prefix("v1,"))
        .any(|s| matches(s, &expected))
        .then(|| Identity {
            id: id.to_owned(),
            previous: None,
        })
}

fn header<'a>(headers: &'a HeaderMap, key: &str) -> &'a str {
    headers.get(key).map_or("", |v| {
        std::str::from_utf8(v.as_bytes()).unwrap_or("\u{fffd}")
    })
}

fn scheme(headers: &HeaderMap) -> Option<Scheme<'_>> {
    for prefix in ["svix", "webhook"] {
        let id = header(headers, &format!("{prefix}-id"));
        let timestamp = header(headers, &format!("{prefix}-timestamp"));
        let signatures = header(headers, &format!("{prefix}-signature"));
        if !signatures.is_empty() || prefix == "svix" && (!id.is_empty() || !timestamp.is_empty()) {
            return Some(Scheme::Standard {
                id,
                timestamp,
                signatures,
            });
        }
    }
    [
        (Scheme::Linear, "linear-signature"),
        (Scheme::Github, "x-hub-signature-256"),
        (Scheme::Gitlab, "x-gitlab-token"),
        (Scheme::Generic, "x-webhook-signature-v2"),
        (Scheme::Legacy, "x-webhook-signature"),
    ]
    .into_iter()
    .find_map(|(kind, key)| (!header(headers, key).is_empty()).then_some(kind))
}

fn first_id(headers: &HeaderMap) -> Option<String> {
    ["x-github-delivery", "svix-id", "webhook-id", "x-request-id"]
        .iter()
        .find_map(|name| {
            headers
                .get(*name)
                .map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned())
        })
}

pub(super) struct Signature<'a> {
    pub name: &'a str,
    pub headers: &'a HeaderMap,
    pub body: &'a [u8],
    pub secret: &'a str,
    pub pin: Option<&'a str>,
    pub now: f64,
}

impl Signature<'_> {
    pub(super) fn verify(&self, warn_once: impl FnOnce() -> bool) -> Option<Identity> {
        let headers = self.headers;
        let name = self.name;
        if self.secret == LOCAL {
            return Some(Identity {
                id: first_id(headers).unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string()),
                previous: None,
            });
        }
        let Some(kind) = scheme(headers) else {
            debug!(target:LOG,"[webhook] Secret configured but no signature header found");
            return None;
        };
        if matches!(kind, Scheme::Legacy) {
            if warn_once() {
                warn!(target:LOG,"[webhook] Route '{name}' sent legacy body-only HMAC, which is rejected because it is replayable. Add an 'X-Webhook-Timestamp' header and switch to 'X-Webhook-Signature-V2' (HMAC-SHA256 of '<timestamp>.<body>').");
            }
            return None;
        }
        if let Some(pin) = self.pin
            && !kind.pinned(pin)
        {
            warn!(target:LOG,"[webhook] Route '{name}' is pinned to signature '{pin}'; rejecting a {} signature",kind.name());
            return None;
        }
        let key = self.secret.as_bytes();
        let body = self.body;
        let mut signed = Sha256::new();
        let valid = match kind {
            Scheme::Legacy => false,
            Scheme::Standard {
                id,
                timestamp,
                signatures,
            } => return verify_standard(body, self.secret, id, timestamp, signatures, self.now),
            Scheme::Linear => matches(
                header(headers, "linear-signature"),
                &base16ct::lower::encode_string(&digest(key, &[body])?),
            ),
            Scheme::Github => matches(
                header(headers, "x-hub-signature-256"),
                &format!(
                    "sha256={}",
                    base16ct::lower::encode_string(&digest(key, &[body])?)
                ),
            ),
            Scheme::Gitlab => headers
                .get("x-gitlab-token")
                .is_some_and(|value| bool::from(value.as_bytes().ct_eq(key))),
            Scheme::Generic => {
                let stamp = header(headers, "x-webhook-timestamp");
                if stamp.is_empty() {
                    warn!(target:LOG,"[webhook] Route '{name}' sent X-Webhook-Signature-V2 with no X-Webhook-Timestamp — rejecting rather than falling back to legacy V1");
                    return None;
                }
                if !fresh(stamp, self.now, Some(name)) {
                    return None;
                }
                signed.update(stamp.as_bytes());
                signed.update(b".");
                matches(
                    header(headers, "x-webhook-signature-v2"),
                    &base16ct::lower::encode_string(&digest(key, &[stamp.as_bytes(), b".", body])?),
                )
            }
        };
        if !valid {
            return None;
        }
        signed.update(body);
        Some(Identity {
            id: format!(
                "sha256:{}",
                base16ct::lower::encode_string(&signed.finalize())
            ),
            previous: first_id(headers).filter(|s| !s.is_empty()),
        })
    }
}
