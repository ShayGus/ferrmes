//! The private key of the bot, and its signature for the login (NIP-42). The signature is Schnorr on the curve
//! secp256k1, as BIP 340 says.
//!
//! `access::nostr` does the work of `plugins.platforms.buzz.nostr_auth:_bech32_hrp_expand` of Hermes and of
//! `plugins.platforms.buzz.nostr_auth:_bech32_polymod` of Hermes. The library `k256` does the work of `plugins.platforms.buzz.nostr_auth:_point_add` of Hermes, of
//! `plugins.platforms.buzz.nostr_auth:_point_multiply` of Hermes and of
//! `plugins.platforms.buzz.nostr_auth:_tagged_hash` of Hermes.

use base16ct::lower::encode_string;
use chrono::Utc;
use k256::schnorr::SigningKey;
use rustix::rand::{GetRandomFlags, getrandom};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::gateway::{
    access::nostr::{WrongKey, secret_key},
    commands::step::new,
    python::{NoValue, parse, strip},
    rules::{
        Answer, HermesError, Rule,
        macros::for_python,
        values::{Bytes, Plain},
    },
};

/// A function of the file with the signature. It can give an error.
macro_rules! rule {
    ($name:literal, |$($param:ident: $type:ty),*| $work:expr) => {
        Rule::plain(concat!("plugins.platforms.buzz.nostr_auth:", $name), &[], |call| {
            $(let $param: $type = call.get(stringify!($param))?;)*
            match $work {
                Err(error) if error.is("ferrmes:for_python") => None,
                result => Some(Answer::result(result.map(Value::from))),
            }
        })
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    rule!("_decode_nsec", |value: String| {
        let key = secret_key(&value).map_err(wrong_key);
        key.map(|key| json!(Bytes(key.to_vec())))
    }),
    rule!("decode_private_key", |value: String| {
        // Of the two keys with the same public key, `k256` can hold the other one.
        let key = signer(&value).and_then(|_| key_bytes(&value));
        let hex = key.map(|key| encode_string(&key));
        hex.map(|hex| new("builtins:int", (hex, 16), json!({})))
    }),
    rule!("public_key_hex", |private_key: String| signer(&private_key)
        .map(|key| public(&key))),
    rule!(
        "schnorr_sign",
        |message: Bytes, private_key: String, auxiliary_randomness: Option<Bytes>| {
            let random = auxiliary_randomness.map(|Bytes(bytes)| bytes);
            sign(&message.0, &private_key, random).map(|bytes| json!(Bytes(bytes)))
        }
    ),
    rule!("parse_auth_tag", |raw: Plain, label: String| owner_tag(
        raw.0, &label
    )
    .map(|tag| json!(tag))),
    rule!(
        "build_auth_event",
        |private_key: String,
         challenge: String,
         relay_url: String,
         auth_tag_json: String,
         created_at: Option<i64>,
         auxiliary_randomness: Option<Bytes>| {
            let login = Login {
                key: &private_key,
                challenge: &challenge,
                server: &relay_url,
                owner: &auth_tag_json,
            };
            let random = auxiliary_randomness.map(|Bytes(bytes)| bytes);
            login.event(created_at.unwrap_or_else(|| Utc::now().timestamp()), random)
        }
    ),
];

/// The kind of an event that is a login.
const LOGIN: u16 = 22242;

fn wrong(text: impl Into<String>) -> HermesError {
    HermesError::new("builtins:ValueError", text.into())
}

fn wrong_key(reason: WrongKey) -> HermesError {
    wrong(match reason {
        WrongKey::MixedCase => "nsec cannot mix upper- and lowercase",
        WrongKey::Form => "invalid nsec encoding",
        WrongKey::Name => "private key must use the nsec prefix",
        WrongKey::Letter => "invalid character in nsec",
        WrongKey::CheckSum => "invalid nsec checksum",
        WrongKey::Padding => "non-zero nsec padding",
        WrongKey::Length => "nsec must encode exactly 32 bytes",
    })
}

/// `bytes.fromhex(text)`. White space between two bytes is allowed.
pub(super) fn from_hex(text: &str) -> Option<Vec<u8>> {
    let mut letters = text.chars().peekable();
    let mut bytes = Vec::with_capacity(text.len() / 2);
    let digit = |letter: Option<char>| letter?.to_digit(16)?.try_into().ok();
    loop {
        while letters
            .next_if(|letter| letter.is_ascii_whitespace() || *letter == '\u{b}')
            .is_some()
        {}
        let Some(first) = letters.next() else {
            return Some(bytes);
        };
        let (high, low): (u8, u8) = (digit(Some(first))?, digit(letters.next())?);
        bytes.push(high << 4 | low);
    }
}

/// The private key from `nsec1...` or from 64 hex digits.
fn key_bytes(text: &str) -> Result<Vec<u8>, HermesError> {
    let text = strip(text);
    if text.to_lowercase().starts_with("nsec1") {
        return Ok(secret_key(text).map_err(wrong_key)?.to_vec());
    }
    let bytes =
        from_hex(text).ok_or_else(|| wrong("private key must be 64 hex characters or nsec"))?;
    if bytes.len() != 32 {
        return Err(wrong("private key must be 32 bytes"));
    }
    Ok(bytes)
}

/// The key that signs.
fn signer(text: &str) -> Result<SigningKey, HermesError> {
    SigningKey::from_slice(&key_bytes(text)?)
        .map_err(|_| wrong("private key is outside the secp256k1 range"))
}

/// The public key: the id of the bot.
fn public(key: &SigningKey) -> String {
    encode_string(&key.verifying_key().to_bytes())
}

fn sign(message: &[u8], key: &str, random: Option<Vec<u8>>) -> Result<Vec<u8>, HermesError> {
    if message.len() != 32 {
        return Err(wrong("BIP-340 signs a 32-byte message"));
    }
    let key = signer(key)?;
    let mut bytes = [0; 32];
    if let Some(random) = random {
        bytes = random
            .try_into()
            .map_err(|_| wrong("auxiliary randomness must be 32 bytes"))?;
    } else {
        getrandom(&mut bytes, GetRandomFlags::empty())
            .map_err(|error| HermesError::os(&error.into()))?;
    }
    // Only a number that is zero stops this, and nobody ever sees one.
    let signature = key.sign_raw(message, &bytes);
    let signature = signature
        .map_err(|_| HermesError::new("builtins:RuntimeError", "BIP-340 produced a zero nonce"))?;
    Ok(signature.to_bytes().to_vec())
}

/// The mark with which an owner says that the bot is theirs (NIP-OA): `["auth", a, b, c]`.
pub(super) fn owner_tag(raw: Value, label: &str) -> Result<Vec<String>, HermesError> {
    let raw = match raw {
        Value::String(text) => match parse(&text) {
            Ok(value) => value,
            Err(NoValue::Broken) => return Err(wrong(format!("{label} is not valid JSON"))),
            Err(NoValue::OnlyPython) => return Err(for_python()),
        },
        raw => raw,
    };
    let tag = serde_json::from_value::<Vec<String>>(raw).ok();
    let tag = tag.filter(|tag| tag.len() == 4 && tag[0] == "auth");
    tag.ok_or_else(|| wrong(format!("{label} must be a four-string auth tag")))
}

/// What the bot answers when the server asks who it is.
pub(super) struct Login<'a> {
    pub(super) key: &'a str,
    /// The word of the server that the bot signs.
    pub(super) challenge: &'a str,
    pub(super) server: &'a str,
    /// `owner_tag` as a text, or an empty text.
    pub(super) owner: &'a str,
}

impl Login<'_> {
    pub(super) fn event(&self, time: i64, random: Option<Vec<u8>>) -> Result<Value, HermesError> {
        let mut tags = vec![
            json!(["relay", self.server]),
            json!(["challenge", self.challenge]),
        ];
        if !strip(self.owner).is_empty() {
            tags.push(json!(owner_tag(self.owner.into(), "BUZZ_AUTH_TAG")?));
        }
        let id = public(&signer(self.key)?);
        let signed = json!([0, id, time, LOGIN, tags, ""]).to_string();
        let hash = Sha256::digest(signed.as_bytes());
        Ok(json!({
            "id": encode_string(&hash), "pubkey": id, "created_at": time, "kind": LOGIN, "tags": tags, "content": "",
            "sig": encode_string(&sign(&hash, self.key, random)?),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The key 3 of the examples of BIP 340.
    const KEY: &str = "0000000000000000000000000000000000000000000000000000000000000003";

    #[test]
    fn the_first_example_of_the_standard() {
        let bytes = sign(&[0; 32], KEY, Some(vec![0; 32])).unwrap_or_default();
        let right = "e907831f80848d1069a5371b402410364bdf1c5f8307b0084c55f1ce2dca821525f66a4a85ea8b71e482a74f382d2ce5\
                     ebeee8fdb2172f477df4900d310536c0";
        assert_eq!(encode_string(&bytes), right);
    }

    #[test]
    fn a_wrong_key_says_what_is_wrong() {
        let text = |key: &str| signer(key).map(|_| ()).map_err(|error| error.text());
        let is = |text: &str| Err(text.to_owned());
        assert_eq!(
            text("no"),
            is("private key must be 64 hex characters or nsec")
        );
        assert_eq!(text("00"), is("private key must be 32 bytes"));
        assert_eq!(
            text(&"00".repeat(32)),
            is("private key is outside the secp256k1 range")
        );
        assert_eq!(text("nsec1qqqqqqqq"), is("invalid nsec checksum"));
        assert_eq!(text(&format!(" {} ", KEY.replace("00", "00 "))), Ok(()));
    }
}
