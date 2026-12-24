//! The signature of the card of another agent. A card without a right signature can come from anybody.
//!
//! Without trusted keys in the settings, nothing is checked. The library of Python does the cryptography.

use std::{fs, path::Path};

use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use serde_json::{Map, Value};

use crate::gateway::{
    commands::step::{Step, except, log_error},
    python::{
        NoValue, is_true, json_compact_line, json_dumps, parse, quoted, repr, sorted, str_of, strip,
    },
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Bytes, Plain, Tuple},
    },
};

const MODULE: &str = "plugins.platforms.a2a.card_signature";

pub(in crate::gateway) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.a2a.card_signature:_b64url_decode",
        &[],
        |call, data: String| Bytes(decoded(&data)?)
    ),
    plain!(
        "plugins.platforms.a2a.card_signature:_b64url_encode",
        &[],
        |call, data: Bytes| BASE64_URL_SAFE_NO_PAD.encode(data.0)
    ),
    flow!(
        "plugins.platforms.a2a.card_signature:_reject_floats",
        |call, obj: Plain| async { refuse_fractions(&obj.0) }
    ),
    flow!(
        "plugins.platforms.a2a.card_signature:canonicalize",
        |call, card: Plain| async { signed_bytes(card.0).map(Bytes) }
    ),
    flow!(
        "plugins.platforms.a2a.card_signature:_verify_one",
        |call, entry: Plain, payload_b64: String, trusted: Plain| async {
            let any = Live::name(call, "builtins:str");
            is_right(&any, &entry.0, &payload_b64, &trusted.0).await
        }
    ),
    flow!(
        "plugins.platforms.a2a.card_signature:verify_card_signatures",
        |call, card: Plain, trusted_signers: Plain, require: bool| async {
            let any = Live::name(call, "builtins:str");
            let items = check(&any, card.0, &trusted_signers.0, require).await?;
            Ok(Tuple { items })
        }
    ),
    flow!(
        "plugins.platforms.a2a.card_signature:load_trusted_signers",
        |call, raw: Option<String>| async { keys(&raw.unwrap_or_default()) }
    ),
];

/// The kinds of a signature with a public key. With a shared secret, everybody who knows the public key could sign.
const KINDS: [&str; 11] = [
    "RS256", "RS384", "RS512", "PS256", "PS384", "PS512", "ES256", "ES256K", "ES384", "ES512",
    "EdDSA",
];

/// `None` is a text with other signs. Python leaves them out or refuses them.
fn decoded(text: &str) -> Option<Vec<u8>> {
    BASE64_URL_SAFE_NO_PAD.decode(text).ok()
}

/// The standard for signed JSON writes a fraction in its own way. No card has one.
fn refuse_fractions(value: &Value) -> Step<()> {
    match value {
        Value::Number(number) if number.is_f64() => {
            let why = "card contains a floating-point value";
            Err(HermesError::new("builtins:ValueError", why))
        }
        Value::Array(items) => items.iter().try_for_each(refuse_fractions),
        Value::Object(map) => map.values().try_for_each(refuse_fractions),
        _ => Ok(()),
    }
}

/// The bytes that the owner of a card signs: RFC 8785, without the signatures.
fn signed_bytes(mut card: Value) -> Step<Vec<u8>> {
    let map = card.as_object_mut().ok_or_else(for_python)?;
    map.shift_remove("signatures");
    refuse_fractions(&card)?;
    json_compact_line(&sorted(card)).map_err(|_| for_python())
}

/// Whether one signature comes from a trusted key.
async fn is_right(any: &Live<'_>, entry: &Value, payload: &str, trusted: &Value) -> Step<bool> {
    let text = |name| entry.get(name).and_then(Value::as_str);
    let (Some(protected), Some(signature)) = (text("protected"), text("signature")) else {
        return Ok(false);
    };
    let header = decoded(protected).and_then(|header| String::from_utf8(header).ok());
    let header = match parse(&header.ok_or_else(for_python)?) {
        Ok(header) => header,
        Err(NoValue::Broken) => return Ok(false),
        Err(NoValue::OnlyPython) => return Err(for_python()),
    };
    let signature = decoded(signature).ok_or_else(for_python)?;
    let kind = header.get("alg").and_then(Value::as_str);
    let Some(kind) = kind.filter(|kind| KINDS.contains(kind)) else {
        return Ok(false);
    };
    let known = any
        .other("jwt.algorithms:get_default_algorithms")
        .part_of("", ())
        .await?;
    let Some(algorithm) = known.make("get", [kind]).await? else {
        return Ok(false);
    };
    let trusted = trusted.as_object().ok_or_else(for_python)?;
    let name = header.get("kid").and_then(Value::as_str);
    // The writer of the card chose the name of the key. So it only says which key to try first.
    let first = name.and_then(|name| trusted.get(name));
    let others = trusted
        .iter()
        .filter(|(other, _)| Some(other.as_str()) != name);
    let signed = Bytes(format!("{protected}.{payload}").into_bytes());
    for key in first.into_iter().chain(others.map(|(_, key)| key)) {
        let is_other = |key: &Map<String, Value>| {
            key.get("alg")
                .and_then(Value::as_str)
                .is_some_and(|other| other != kind)
        };
        if key.as_object().is_none_or(is_other) {
            continue;
        }
        let key = json_dumps(key).map_err(|_| for_python())?;
        let check = async {
            let key = algorithm.part_of("from_jwk", [key]).await?;
            algorithm
                .call("verify", (&signed, key, Bytes(signature.clone())))
                .await
        };
        match except(check.await)? {
            Ok(true) => return Ok(true),
            Ok(false) => {}
            // The owner wrote this key into the settings, so a key that does not work belongs into the log.
            Err(error) => {
                let name = repr(header.get("kid").unwrap_or(&Value::Null));
                let text =
                    format!("A2A: trusted signer {name} could not verify the card signature");
                log_error(any, MODULE, "warning", &text, &error).await?;
            }
        }
    }
    Ok(false)
}

/// Whether the bot may use the card, and why.
async fn check(
    any: &Live<'_>,
    card: Value,
    trusted: &Value,
    is_needed: bool,
) -> Step<(bool, String)> {
    let no = |why: &str| Ok((false, why.to_owned()));
    let yes = |why: &str| Ok((true, why.to_owned()));
    if !card.is_object() {
        let why = "the Agent Card could not be fetched, so no signature can be verified";
        return Ok((!is_needed, why.to_owned()));
    }
    let signatures = card
        .get("signatures")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if !is_true(trusted) {
        if is_needed {
            return no(
                "A2A_REQUIRE_CARD_SIGNATURE is set but no A2A_TRUSTED_SIGNERS are configured",
            );
        }
        if signatures.is_empty() {
            return yes("no signature to verify");
        }
        tracing::warn!(
            "A2A: peer Agent Card carries a signature but A2A_TRUSTED_SIGNERS is not configured; the signature was \
             not verified"
        );
        return yes("unverified: no trusted signers configured");
    }
    if signatures.is_empty() {
        return if is_needed {
            no("card has no signatures and A2A_TRUSTED_SIGNERS is configured")
        } else {
            yes("unsigned card accepted (A2A_REQUIRE_CARD_SIGNATURE is off)")
        };
    }
    let payload = match signed_bytes(card) {
        Ok(bytes) => BASE64_URL_SAFE_NO_PAD.encode(bytes),
        Err(error) if error.is("builtins:ValueError") => {
            return no(&format!(
                "card could not be canonicalised: {}",
                error.text()
            ));
        }
        Err(error) => return Err(error),
    };
    for entry in signatures.iter().filter(|entry| entry.is_object()) {
        if is_right(any, entry, &payload, trusted).await? {
            return yes("signature verified against a trusted signer");
        }
    }
    no("no signature verified against a trusted signer (forged card or unknown key)")
}

/// The trusted keys: a JSON text, or the path of a file with it. A broken text gives none.
fn keys(raw: &str) -> Step<Plain> {
    let raw = strip(raw);
    let none = || Ok(Plain(Map::new().into()));
    if raw.is_empty() {
        return none();
    }
    let text = if raw.starts_with('{') {
        raw.to_owned()
    } else {
        match fs::read(Path::new(raw)) {
            Ok(text) => String::from_utf8(text).map_err(|_| for_python())?,
            Err(error) => {
                let error = HermesError::os(&error).with("filename", raw).text();
                tracing::warn!(
                    "A2A: A2A_TRUSTED_SIGNERS path {} could not be read: {error}",
                    quoted(raw)
                );
                return none();
            }
        }
    };
    let Ok(mut keys) = parse(&text) else {
        // Python writes into the log where the text breaks.
        return Err(for_python());
    };
    let Some(Value::Array(keys)) = keys.get_mut("keys").map(Value::take) else {
        tracing::warn!("A2A: A2A_TRUSTED_SIGNERS must be a JWKS object with a 'keys' array");
        return none();
    };
    let keys = keys
        .into_iter()
        .enumerate()
        .filter(|(_, key)| key.is_object());
    let keys = keys.map(|(index, key)| {
        let name = key.get("kid").filter(|name| is_true(name));
        (name.map_or_else(|| format!("__nokid_{index}"), str_of), key)
    });
    Ok(Plain(keys.collect::<Map<_, _>>().into()))
}
