//! The two forms of an id in Nostr: `npub1...` is for people, and the 64 hex digits are for programs. It is a part of
//! `gateway/authz_mixin.py` of Hermes. The chat app Buzz has these ids.
//!
//! The first form is `bech32` (BIP 173): five bits for each letter, with a check sum at the end.

use serde::Deserialize;
use serde_json::json;

use crate::gateway::{
    python::strip,
    rules::{
        Rule,
        values::{Set, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain("gateway.authz_mixin:_bech32_polymod", &[], |call| {
        let values: Vec<u32> = call.get("values")?;
        Some(check_sum(&values).into())
    }),
    Rule::plain("gateway.authz_mixin:_bech32_hrp_expand", &[], |call| {
        let name: String = call.get("hrp")?;
        Some(json!(expand(&name)).into())
    }),
    Rule::plain("gateway.authz_mixin:_convertbits", &[], |call| {
        let values: Data = call.get("data")?;
        let (from, to): (u32, u32) = (call.get("frombits")?, call.get("tobits")?);
        // A group of bits must fit into the numbers here. Python has no such limit.
        if !(1..=16).contains(&from) || !(1..=16).contains(&to) {
            return None;
        }
        let answer = regroup(&values.items()?, from, to, call.get("pad")?);
        Some(json!(answer).into())
    }),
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

/// Any list of numbers.
#[derive(Deserialize)]
#[serde(untagged)]
enum Data {
    List(Vec<i64>),
    Tuple(Tuple<Vec<i64>>),
}

impl Data {
    /// `None` is a number that this file cannot hold.
    fn items(self) -> Option<Vec<Result<u32, Negative>>> {
        let (Self::List(items) | Self::Tuple(Tuple { items })) = self;
        let number = |item: i64| match u32::try_from(item) {
            Ok(item) => Some(Ok(item)),
            Err(_) if item < 0 => Some(Err(Negative)),
            Err(_) => None,
        };
        items.into_iter().map(number).collect()
    }
}

struct Negative;

const LETTERS: &str = "qpzry9x8gf2tvdw0s3jn54khce6mua7l";
const GENERATOR: [u32; 5] = [
    0x3B6A_57B2,
    0x2650_8E6D,
    0x1EA1_19FA,
    0x3D42_33DD,
    0x2A14_62B3,
];

fn check_sum(values: &[u32]) -> u32 {
    values.iter().fold(1, |sum, value| {
        let top = sum >> 25;
        let sum = ((sum & 0x01FF_FFFF) << 5) ^ value;
        let parts = GENERATOR.iter().enumerate();
        parts
            .filter(|(bit, _)| (top >> bit) & 1 == 1)
            .fold(sum, |sum, (_, part)| sum ^ part)
    })
}

/// The name before the `1`, for the check sum.
fn expand(name: &str) -> Vec<u32> {
    let letters = || name.chars().map(u32::from);
    letters()
        .map(|letter| letter >> 5)
        .chain([0])
        .chain(letters().map(|letter| letter & 31))
        .collect()
}

/// Groups of `from` bits become groups of `to` bits. `None` means that a value is too big, or that bits are left.
fn regroup(
    values: &[Result<u32, Negative>],
    from: u32,
    to: u32,
    fills_last: bool,
) -> Option<Vec<u64>> {
    let (mut held, mut count) = (0_u64, 0);
    let most = (1 << to) - 1;
    let mut answer = Vec::new();
    for value in values {
        let value = value.as_ref().ok().filter(|value| *value >> from == 0)?;
        held = (held << from) | u64::from(*value);
        count += from;
        while count >= to {
            count -= to;
            answer.push((held >> count) & most);
        }
        held &= (1 << count) - 1;
    }
    let rest = (held << (to - count)) & most;
    if fills_last {
        if count > 0 {
            answer.push(rest);
        }
    } else if count >= from || rest != 0 {
        return None;
    }
    Some(answer)
}

/// The hex digits of `npub1...`. `None` is another text, or one with a wrong letter.
pub(in crate::gateway) fn to_hex(id: &str) -> Option<String> {
    let id = strip(id).to_lowercase();
    let letters = id.strip_prefix("npub1")?;
    let values: Option<Vec<u32>> = letters
        .chars()
        .map(|letter| LETTERS.find(letter)?.try_into().ok())
        .collect();
    let values = values?;
    let all = [expand("npub"), values.clone()].concat();
    if check_sum(&all) != 1 {
        return None;
    }
    let data = values.get(..values.len().saturating_sub(6))?;
    let data: Vec<_> = data.iter().copied().map(Ok).collect();
    let bytes = regroup(&data, 5, 8, false)?;
    let hex = bytes.iter().map(|byte| format!("{byte:02x}"));
    (bytes.len() == 32).then(|| hex.collect())
}

/// The 32 bytes of a key as `npub1...`.
pub(in crate::gateway) fn to_npub(key: &[u8; 32]) -> Option<String> {
    let bytes: Vec<_> = key.iter().map(|byte| Ok(u32::from(*byte))).collect();
    let mut values: Vec<u32> = regroup(&bytes, 8, 5, true)?
        .into_iter()
        .map(|value| value.try_into().ok())
        .collect::<Option<_>>()?;
    let sum = check_sum(&[expand("npub"), values.clone(), vec![0; 6]].concat()) ^ 1;
    values.extend((0..6).map(|place| (sum >> (5 * (5 - place))) & 31));
    let letters = values.into_iter().map(|value| {
        let at = usize::try_from(value).ok()?;
        LETTERS[at..].chars().next()
    });
    Some(format!("npub1{}", letters.collect::<Option<String>>()?))
}

/// Why a private key in the form `nsec1...` is wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gateway) enum WrongKey {
    MixedCase,
    Form,
    Name,
    Letter,
    CheckSum,
    Padding,
    Length,
}

/// The private key in `nsec1...`.
pub(in crate::gateway) fn secret_key(text: &str) -> Result<[u8; 32], WrongKey> {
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
    let value = |letter| LETTERS.find(letter)?.try_into().ok();
    let values: Option<Vec<u32>> = letters.chars().map(value).collect();
    let values = values.ok_or(WrongKey::Letter)?;
    if check_sum(&[expand(name), values.clone()].concat()) != 1 {
        return Err(WrongKey::CheckSum);
    }
    let (mut held, mut count, mut key) = (0_u32, 0, Vec::new());
    for value in &values[..values.len() - 6] {
        held = (held << 5) | value;
        count += 5;
        if count >= 8 {
            count -= 8;
            key.extend(u8::try_from(held >> count));
            held &= (1 << count) - 1;
        }
    }
    if held != 0 {
        return Err(WrongKey::Padding);
    }
    key.try_into().map_err(|_| WrongKey::Length)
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
    fn the_last_group_can_be_filled() {
        let bytes = [Ok(0xFF_u32), Ok(1)];
        assert_eq!(regroup(&bytes, 8, 5, true), Some(vec![31, 28, 0, 16]));
        assert_eq!(regroup(&bytes, 8, 5, false), None);
        assert_eq!(regroup(&[Err(Negative)], 8, 5, true), None);
        assert_eq!(regroup(&[Ok(256)], 8, 5, true), None);
    }
}
