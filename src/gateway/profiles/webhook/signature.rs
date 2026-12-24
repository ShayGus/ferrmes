//! Who sent a request.
//!
//! Each service signs its requests in its own way. The first kind of signature in a request counts, and a wrong one is
//! never tried again as another kind.

use base64::{
    Engine, alphabet,
    engine::{GeneralPurpose, GeneralPurposeConfig},
    prelude::BASE64_STANDARD,
};
use serde::Deserialize;
use serde_json::json;

use crate::gateway::{
    profiles::{
        headers::{HeaderText, Headers},
        http::{ask, tell},
        secrets::{hex_hmac, hmac_sha256, secrets_match},
    },
    python::{integer, strip, words},
    rules::{Answer, Call, HermesError, Rule, values::Bytes},
};

/// How far the time of a signature can be from now, in seconds. A person who has an old request cannot use it later.
const REPLAY_WINDOW: f64 = 300.0;

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[Rule::flow(
    "gateway.platforms.webhook:WebhookAdapter._validate_signature",
    &[HEADERS, ROUTE],
    |call| {
        Box::pin(async move {
            #[derive(Deserialize)]
            struct Route {
                #[serde(default)]
                route_name: String,
            }
            let Bytes(body) = call.get("body")?;
            let secret: String = call.get("secret")?;
            let pin: Option<String> = call.get("scheme")?;
            let Route { route_name: route } = call.need(ROUTE)?;
            let lock = Lock {
                route: &route,
                secret: &secret,
                pin: pin.as_deref(),
            };
            let headers = call.need(HEADERS)?;
            let family = authenticate(&call, "self", &headers, &body, &lock).await;
            Some(Answer::result(
                family.map(|family| family.map(Family::name)),
            ))
        })
    },
)];

const HEADERS: &str = ".request.headers";
const ROUTE: &str = ".request.match_info";

/// What a request must match.
pub(super) struct Lock<'a> {
    pub(super) route: &'a str,
    pub(super) secret: &'a str,
    /// The kind of signature that the route takes. `None` is every kind that is safe.
    pub(super) pin: Option<&'a str>,
}

/// Checks the signature of a request. The result is its kind, or `None` for a request that is refused. The reason goes
/// only into the log.
pub(super) async fn authenticate(
    call: &Call,
    adapter: &str,
    headers: &Headers,
    body: &[u8],
    lock: &Lock<'_>,
) -> Result<Option<Family>, HermesError> {
    let now = ask(call, "time:time", json!([])).await?;
    let refusal = match check(headers, body, lock.secret, lock.pin, now) {
        Ok(family) => return Ok(Some(family)),
        Err(refusal) => refusal,
    };
    let route = lock.route;
    match refusal {
        Refusal::NoSignature => {
            tracing::debug!("[webhook] Secret configured but no signature header found");
        }
        Refusal::BodyOnly => {
            // One line for each route is enough.
            let warned = &format!("{adapter}._v1_signature_warned");
            if !tell(call, warned, "__contains__", json!([route])).await? {
                let () = tell(call, warned, "add", json!([route])).await?;
                tracing::warn!(
                    "[webhook] Route '{route}' sent legacy body-only HMAC, which is rejected because it is \
                     replayable. Add an 'X-Webhook-Timestamp' header and switch to 'X-Webhook-Signature-V2' \
                     (HMAC-SHA256 of '<timestamp>.<body>')."
                );
            }
        }
        Refusal::OtherFamily(family) => tracing::warn!(
            "[webhook] Route '{route}' is pinned to signature '{}'; rejecting a {} signature",
            lock.pin.unwrap_or("None"),
            family.name()
        ),
        Refusal::NoTimestamp => tracing::warn!(
            "[webhook] Route '{route}' sent X-Webhook-Signature-V2 with no X-Webhook-Timestamp — rejecting rather \
             than falling back to legacy V1"
        ),
        Refusal::Old(Family::Standard) => {
            tracing::warn!("[webhook] Svix signature timestamp outside replay window");
        }
        Refusal::Old(_) => tracing::warn!(
            "[webhook] Route '{route}' generic HMAC V2 timestamp outside replay window"
        ),
        Refusal::Wrong => {}
    }
    Ok(None)
}

/// A kind of signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Family {
    /// Standard Webhooks, which are the same as Svix: the time and a name are signed too.
    Standard,
    Linear,
    GitHub,
    /// GitLab sends the secret itself.
    GitLab,
    /// The generic kind, with the time in the signature.
    V2,
}

impl Family {
    /// The name for the log and for Python.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Linear => "linear",
            Self::GitHub => "github",
            Self::GitLab => "gitlab",
            Self::V2 => "v2",
        }
    }

    pub(super) fn of(name: &str) -> Option<Self> {
        [
            Self::Standard,
            Self::Linear,
            Self::GitHub,
            Self::GitLab,
            Self::V2,
        ]
        .into_iter()
        .find(|family| family.name() == name)
    }

    /// Whether a route with this `signature` in its settings takes this kind.
    fn is_allowed(self, pin: Option<&str>) -> bool {
        match pin {
            None => true,
            Some("generic") => matches!(self, Self::V2 | Self::Standard),
            Some("github") => self == Self::GitHub,
            Some("gitlab") => matches!(self, Self::GitLab | Self::Standard),
            Some("linear") => self == Self::Linear,
            Some(_) => false,
        }
    }
}

/// The values that a route can have as its `signature`.
pub(super) const SCHEMES: [&str; 4] = ["generic", "github", "gitlab", "linear"];

/// Why a request is refused. The sender never learns it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refusal {
    NoSignature,
    /// The old generic kind signs only the body, so an old request would stay valid without end.
    BodyOnly,
    OtherFamily(Family),
    NoTimestamp,
    /// The signature has a time that is too far from now.
    Old(Family),
    Wrong,
}

/// Checks the signature of a request, and returns its kind. `now` is the time in seconds.
fn check(
    headers: &Headers,
    body: &[u8],
    secret: &str,
    pin: Option<&str>,
    now: f64,
) -> Result<Family, Refusal> {
    let svix = ["svix-id", "svix-timestamp", "svix-signature"].map(|name| headers.filled(name));
    let has_svix = svix.iter().any(Option::is_some);
    // GitLab sends the first two with each request, and the signature only if somebody set it up.
    let signed = if !has_svix && headers.filled("webhook-signature").is_some() {
        ["webhook-id", "webhook-timestamp", "webhook-signature"].map(|name| headers.filled(name))
    } else {
        svix
    };
    let secret = secret.as_bytes();
    let (family, given) = if signed.iter().any(Option::is_some) {
        (Family::Standard, None)
    } else if let Some(given) = headers.filled("linear-signature") {
        (Family::Linear, Some(given))
    } else if let Some(given) = headers.filled("X-Hub-Signature-256") {
        (Family::GitHub, Some(given))
    } else if let Some(given) = headers.filled("X-Gitlab-Token") {
        (Family::GitLab, Some(given))
    } else if let Some(given) = headers.filled("X-Webhook-Signature-V2") {
        (Family::V2, Some(given))
    } else if headers.filled("X-Webhook-Signature").is_some() {
        return Err(Refusal::BodyOnly);
    } else {
        return Err(Refusal::NoSignature);
    };
    if !family.is_allowed(pin) {
        return Err(Refusal::OtherFamily(family));
    }
    let given = given.map_or_default(HeaderText::bytes);
    let is_right = match family {
        Family::Standard => return check_standard(signed, body, secret, now),
        Family::Linear => secrets_match(given, hex_hmac(secret, &[body]).as_bytes()),
        Family::GitHub => {
            let expected = format!("sha256={}", hex_hmac(secret, &[body]));
            secrets_match(given, expected.as_bytes())
        }
        Family::GitLab => secrets_match(given, secret),
        Family::V2 => {
            let Some(time) = headers.filled("X-Webhook-Timestamp") else {
                return Err(Refusal::NoTimestamp);
            };
            check_time(time, now, family)?;
            secrets_match(
                given,
                hex_hmac(secret, &[time.bytes(), b".", body]).as_bytes(),
            )
        }
    };
    is_right.then_some(family).ok_or(Refusal::Wrong)
}

/// The time must be close to now.
/// `gateway.platforms.webhook:_timestamp_fresh` of Hermes.
fn check_time(time: &HeaderText, now: f64, family: Family) -> Result<(), Refusal> {
    let time = time.text().and_then(integer).ok_or(Refusal::Wrong)?;
    #[expect(
        clippy::cast_precision_loss,
        reason = "a time that needs more than 52 bits is not close to now"
    )]
    let distance = (now - time as f64).abs();
    (distance <= REPLAY_WINDOW)
        .then_some(())
        .ok_or(Refusal::Old(family))
}

/// Standard Webhooks and Svix: a signature of `id.time.body`. While a secret changes, there is one for each secret.
/// `gateway.platforms.webhook:_validate_svix_signature` of Hermes.
fn check_standard(
    [id, time, signatures]: [Option<&HeaderText>; 3],
    body: &[u8],
    secret: &[u8],
    now: f64,
) -> Result<Family, Refusal> {
    let (Some(id), Some(time), Some(signatures)) = (id, time, signatures) else {
        return Err(Refusal::Wrong);
    };
    check_time(time, now, Family::Standard)?;
    let key = match secret.strip_prefix(b"whsec_") {
        Some(text) => signing_key(text).ok_or(Refusal::Wrong)?,
        None => secret.to_vec(),
    };
    let mac = hmac_sha256(&key, &[id.bytes(), b".", time.bytes(), b".", body]);
    let expected = BASE64_STANDARD.encode(mac);
    // A signature is plain text. A value with other bytes can only be wrong.
    words(signatures.text().unwrap_or_default())
        .filter_map(|part| part.strip_prefix("v1,"))
        .any(|given| secrets_match(given.as_bytes(), expected.as_bytes()))
        .then_some(Family::Standard)
        .ok_or(Refusal::Wrong)
}

/// The key in a secret with `whsec_`. A key of zeros signs like no key at all, so everybody could use it.
fn signing_key(text: &[u8]) -> Option<Vec<u8>> {
    /// Python takes a last sign with more bits than the key needs.
    const AS_PYTHON: GeneralPurpose = GeneralPurpose::new(
        &alphabet::STANDARD,
        GeneralPurposeConfig::new().with_decode_allow_trailing_bits(true),
    );
    let key = AS_PYTHON.decode(text).ok()?;
    let is_blank = key.iter().all(|byte| b"\0 \t\r\n\x0b\x0c".contains(byte));
    (!is_blank).then_some(key)
}

/// Whether a secret in the settings is a real one. A value of only spaces is what a missing setting looks like.
pub(super) fn is_usable_secret(secret: &serde_json::Value) -> bool {
    secret
        .as_str()
        .is_some_and(|secret| !strip(secret).is_empty())
}
