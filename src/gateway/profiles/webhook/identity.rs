//! Which delivery a request is. A service sends the same delivery again when it gets no answer.
//!
//! The name of a delivery comes only from what the signature covers. Otherwise somebody could send an old request again
//! under a new name.

use base16ct::lower;
use base64::{
    Engine, alphabet,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
    prelude::BASE64_URL_SAFE_NO_PAD,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::signature::Family;
use crate::gateway::{
    profiles::{
        headers::{HeaderText, Headers},
        http::{Halt, or_python},
    },
    rules::{
        Answer, Rule,
        values::{Bytes, Record},
    },
};

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain("gateway.platforms.webhook:_delivery_id", &[], |call| {
        let Bytes(body) = call.get("body")?;
        let family = family(call.get("family")?).ok()?;
        Some(delivery_id(family, &call.get("headers")?, &body)?.into())
    }),
    Rule::plain(
        "gateway.platforms.webhook:_header_delivery_id",
        &[],
        |call| Some(delivery_id(None, &call.get("headers")?, &[])?.into()),
    ),
    Rule::plain(
        "gateway.platforms.webhook:_pre_upgrade_delivery_id",
        &[],
        |call| {
            let family = family(call.get("family")?).ok()?;
            Some(old_delivery_id(family, &call.get("headers")?).ok()?.into())
        },
    ),
    Rule::plain(
        "gateway.platforms.webhook:_WebhookDeliveryIdentity.from_parts",
        &[],
        |call| {
            let profile: Option<String> = call.get("profile")?;
            Answer::of(&Record {
                class: "gateway.platforms.webhook:_WebhookDeliveryIdentity".to_owned(),
                fields: Delivery::new(
                    profile.as_deref(),
                    &call.get::<String>("route")?,
                    &call.get::<String>("delivery_id")?,
                ),
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.webhook:_WebhookDeliveryIdentity.session_chat_id",
        &[],
        |call| {
            let Record::<Delivery> { fields, .. } = call.get("self")?;
            Some(fields.chat_id().into())
        },
    ),
    Rule::plain(
        "gateway.platforms.webhook:_WebhookDeliveryIdentity.route_from_chat_id",
        &[],
        |call| Some(route_of_chat(&call.get::<String>("chat_id")?)?.into()),
    ),
];

/// The kind of the signature with this name.
fn family(name: Option<String>) -> Result<Option<Family>, Halt> {
    name.map(|name| or_python(Family::of(&name))).transpose()
}

/// Services put the name of a delivery into one of these headers. The first one counts.
const NAMES: [&str; 4] = ["X-GitHub-Delivery", "svix-id", "webhook-id", "X-Request-ID"];

fn named(headers: &Headers) -> Option<&HeaderText> {
    NAMES.iter().find_map(|name| headers.get(name))
}

/// The name of a delivery. A route without a signature check has no `family`, and there the header counts.
///
/// `None` means that the header is no text.
pub(super) fn delivery_id(
    family: Option<Family>,
    headers: &Headers,
    body: &[u8],
) -> Option<String> {
    // `gateway.platforms.webhook:_signed_content_id` of Hermes.
    let sum = |parts: &[&[u8]]| {
        let sum = parts.iter().fold(Sha256::new(), Sha256::chain_update);
        format!("sha256:{}", lower::encode_string(&sum.finalize()))
    };
    match family {
        // The time is signed too. It is good for 10 minutes, and the name of the delivery is kept for an hour.
        Some(Family::V2) => {
            let time = headers.get("X-Webhook-Timestamp")?;
            Some(sum(&[time.bytes(), b".", body]))
        }
        Some(Family::Standard) => ["svix-id", "webhook-id"]
            .iter()
            .find_map(|name| headers.filled(name))?
            .text()
            .map(str::to_owned),
        Some(Family::GitHub | Family::Linear | Family::GitLab) => Some(sum(&[body])),
        None => match named(headers) {
            Some(name) => name.text().map(str::to_owned),
            None => Some(Uuid::new_v4().simple().to_string()),
        },
    }
}

/// The name that an earlier version of Hermes gave to this delivery. It is only good to find what that version saved.
pub(super) fn old_delivery_id(
    family: Option<Family>,
    headers: &Headers,
) -> Result<Option<String>, Halt> {
    if family.is_none_or(|family| family == Family::Standard) {
        return Ok(None);
    }
    let name = named(headers).filter(|name| !name.bytes().is_empty());
    let name = name.map(|name| or_python(name.text()).map(str::to_owned));
    name.transpose()
}

/// One delivery to one route of one profile. Two services can use the same name for a delivery.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
pub(super) struct Delivery {
    pub(super) profile: String,
    pub(super) route: String,
    #[serde(rename = "delivery_id")]
    pub(super) id: String,
}

const CHAT: &str = "webhook:v2:";

impl Delivery {
    pub(super) fn new(profile: Option<&str>, route: &str, id: &str) -> Self {
        let profile = profile.filter(|profile| !profile.is_empty());
        Self {
            profile: profile.unwrap_or("default").to_owned(),
            route: route.to_owned(),
            id: id.to_owned(),
        }
    }

    /// The chat of this delivery. Its name cannot be mixed up with another one, also when a part has a `:`.
    pub(super) fn chat_id(&self) -> String {
        let parts = serde_json::json!([self.profile, self.route, self.id]).to_string();
        format!("{CHAT}{}", BASE64_URL_SAFE_NO_PAD.encode(parts))
    }
}

/// The route in the name of a chat. An earlier version of Hermes wrote `webhook:<route>:<delivery>`.
pub(super) fn route_of_chat(chat: &str) -> Option<String> {
    const AS_PYTHON: GeneralPurpose = GeneralPurpose::new(
        &alphabet::URL_SAFE,
        GeneralPurposeConfig::new()
            .with_decode_allow_trailing_bits(true)
            .with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    let Some(token) = chat.strip_prefix(CHAT) else {
        return chat.split(':').nth(1).map(str::to_owned);
    };
    let parts = AS_PYTHON.decode(token).ok()?;
    let (_, route, _): (String, String, String) = serde_json::from_slice(&parts).ok()?;
    Some(route)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chat_names_its_route() {
        let delivery = Delivery::new(None, "a:b", "é/1");
        assert_eq!(delivery.profile, "default");
        assert_eq!(route_of_chat(&delivery.chat_id()).unwrap(), "a:b");
        assert_eq!(route_of_chat("webhook:old:d:1").unwrap(), "old");
        for broken in ["webhook", "webhook:v2:%%", "webhook:v2:W10"] {
            assert_eq!(route_of_chat(broken), None, "{broken}");
        }
    }
}
