//! The two forms of an id in Nostr: `npub1...` is for people, and the 64 hex digits are for programs. It is a part of
//! `gateway/authz_mixin.py` of Hermes. The chat app Buzz has these ids.
//!
//! The first form is `bech32` (BIP 173). The library `bech32` does the work of `gateway.authz_mixin:_bech32_polymod` of
//! Hermes, of `gateway.authz_mixin:_bech32_hrp_expand` of Hermes and of `gateway.authz_mixin:_convertbits` of Hermes.

use base16ct::lower::encode_string;
use bech32::{
    Bech32, Hrp,
    primitives::decode::{CheckedHrpstring, CheckedHrpstringError},
};
use serde_json::json;

use crate::{
    python::strip,
    rules::{Rule, values::Set},
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain("gateway.authz_mixin:_npub_to_hex", &[], |call| {
        let id: String = call.get("npub")?;
        Some(to_hex(&id).into())
    }),
    Rule::plain(
        "gateway.authz_mixin:_normalize_nostr_allow_entries",
        &[],
        |call| {
            let Set { mut items, .. }: Set<String> = call.get("entries")?;
            items.extend(hex_forms(&items));
            let is_frozen = false;
            Some(json!(Set { items, is_frozen }).into())
        },
    ),
];

/// The hex digits of `npub1...`. `None` is another text, or one with a wrong letter.
pub fn to_hex(id: &str) -> Option<String> {
    let id = strip(id).to_lowercase();
    let found = CheckedHrpstring::new::<Bech32>(&id).ok()?;
    let key: [u8; 32] = found.byte_iter().collect::<Vec<_>>().try_into().ok()?;
    // The library does not look at the bits that fill the last letter.
    (to_npub(&key)? == id).then(|| encode_string(&key))
}

/// The 32 bytes of a key as `npub1...`.
pub fn to_npub(key: &[u8; 32]) -> Option<String> {
    encoded("npub", key)
}

fn encoded(name: &str, key: &[u8; 32]) -> Option<String> {
    bech32::encode::<Bech32>(Hrp::parse(name).ok()?, key).ok()
}

/// Why a private key in the form `nsec1...` is wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrongKey {
    MixedCase,
    Form,
    Name,
    Letter,
    CheckSum,
    Padding,
    Length,
}

/// The private key in `nsec1...`.
pub fn secret_key(text: &str) -> Result<[u8; 32], WrongKey> {
    let lower = text.to_lowercase();
    if lower != text && text.to_uppercase() != text {
        return Err(WrongKey::MixedCase);
    }
    let (name, letters) = lower.rsplit_once('1').ok_or(WrongKey::Form)?;
    if name.is_empty() || letters.chars().count() < 6 {
        return Err(WrongKey::Form);
    }
    if name != "nsec" {
        return Err(WrongKey::Name);
    }
    let found = CheckedHrpstring::new::<Bech32>(&lower).map_err(|error| match error {
        CheckedHrpstringError::Checksum(_) => WrongKey::CheckSum,
        _ => WrongKey::Letter,
    })?;
    let key: Vec<u8> = found.byte_iter().collect();
    let key = key.try_into().map_err(|_| WrongKey::Length)?;
    if encoded(name, &key).is_none_or(|text| text != lower) {
        return Err(WrongKey::Padding);
    }
    Ok(key)
}

/// The hex form of each `npub1...` in a list. An entry with a mistake stays as it is, and it never fits an id.
pub(super) fn hex_forms<'a>(entries: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    let is_npub = |entry: &&String| entry.to_lowercase().starts_with("npub1");
    let entries = entries.into_iter().filter(is_npub);
    entries.filter_map(|entry| to_hex(entry)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example of NIP-19.
    const NPUB: &str = "npub180cvv07tjdrrgpa0j7j7tmnyl2yr6yr7l8j4s3evf6u64th6gkwsyjh6w6";
    const HEX: &str = "3bf0c63fcb93463407af97a5e5ee64fa883d107ef9e558472c4eb9aaaefa459d";

    #[test]
    fn both_forms_are_the_same_person() {
        assert_eq!(to_hex(NPUB).as_deref(), Some(HEX));
        assert_eq!(
            to_hex(&format!(" {} ", NPUB.to_uppercase())).as_deref(),
            Some(HEX)
        );
    }

    #[test]
    fn a_wrong_letter_is_no_id() {
        let mut wrong = NPUB.to_owned();
        wrong.replace_range(20..21, "q");
        let bytes: [u8; 32] = std::array::from_fn(|at| {
            u8::from_str_radix(&HEX[2 * at..2 * at + 2], 16).unwrap_or_default()
        });
        assert_eq!(to_npub(&bytes).as_deref(), Some(NPUB));
        for id in [wrong.as_str(), "npub1", "npub1b", HEX, ""] {
            assert_eq!(to_hex(id), None, "{id}");
        }
    }

    #[test]
    fn a_list_keeps_its_entries() {
        let list = [NPUB.to_owned(), HEX.to_owned(), "npub1wrong".to_owned()];
        assert_eq!(hex_forms(&list), [HEX]);
    }

    #[test]
    fn a_wrong_private_key_says_what_is_wrong() {
        let key = encoded("nsec", &[7; 32]).unwrap_or_default();
        assert_eq!(secret_key(&key), Ok([7; 32]));
        assert_eq!(secret_key(&key.to_uppercase()), Ok([7; 32]));
        let short = bech32::encode::<Bech32>(Hrp::parse_unchecked("nsec"), &[7; 31]);
        for (text, wrong) in [
            (key.replacen('n', "N", 1), WrongKey::MixedCase),
            (key.replace('1', ""), WrongKey::Form),
            ("nsec1qqq".to_owned(), WrongKey::Form),
            (key.replacen("nsec", "npub", 1), WrongKey::Name),
            (format!("{}b", &key[..key.len() - 1]), WrongKey::Letter),
            (format!("{key}q"), WrongKey::CheckSum),
            (short.unwrap_or_default(), WrongKey::Length),
        ] {
            assert_eq!(secret_key(&text), Err(wrong), "{text}");
        }
    }
}
