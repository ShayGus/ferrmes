//! `base64`, `binascii`, `codecs` and `zlib.crc32`.

use base64::{
    Engine as _,
    alphabet::STANDARD,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
    prelude::BASE64_STANDARD,
};
use ferrmes_objects::codec::Codec;

use crate::prelude::*;

/// Python does not look at the bits after the last byte.
const READER: GeneralPurpose = GeneralPurpose::new(
    &STANDARD,
    GeneralPurposeConfig::new()
        .with_decode_allow_trailing_bits(true)
        .with_decode_padding_mode(DecodePaddingMode::RequireNone),
);

fn wrong(text: impl Into<Val>) -> Error {
    Error::new("binascii:Error", text)
}

/// `binascii.a2b_base64`. The crate `base64` refuses what Python skips, and it has other errors. So this
/// looks at the letters first.
fn read(text: &[u8], is_strict: bool) -> Result<Vec<u8>> {
    let is_letter = |letter: u8| letter.is_ascii_alphanumeric() || matches!(letter, b'+' | b'/');
    let (mut good, mut pads) = (Vec::with_capacity(text.len()), 0);
    for (place, letter) in text.iter().copied().enumerate() {
        let after = good.len() % 4;
        if letter == b'=' {
            pads += 1;
            if !is_strict {
                continue;
            }
            if after == 0 {
                return Err(wrong(if good.is_empty() {
                    "Leading padding not allowed"
                } else {
                    "Excess padding not allowed"
                }));
            }
            let rest = &text[place + 1..];
            if after >= 2 && after + pads >= 4 && !rest.is_empty() {
                return Err(wrong(if rest.iter().all(|letter| *letter == b'=') {
                    "Excess padding not allowed"
                } else {
                    "Excess data after padding"
                }));
            }
        } else if is_letter(letter) {
            if is_strict && pads > 0 {
                return Err(wrong("Discontinuous padding not allowed"));
            }
            pads = 0;
            good.push(letter);
        } else if is_strict {
            return Err(wrong("Only base64 data is allowed"));
        }
    }
    match good.len() % 4 {
        1 => {
            let count = good.len();
            return Err(wrong(format!(
                "Invalid base64-encoded string: number of data characters ({count}) cannot be 1 more than a multiple of 4"
            )));
        }
        after @ 2.. if after + pads < 4 => return Err(wrong("Incorrect padding")),
        _ => {}
    }
    READER
        .decode(good)
        .map_err(|error| wrong(error.to_string()))
}

/// The letters of an argument that is a text of ASCII or bytes.
fn letters(args: &Args) -> Result<Vec<u8>> {
    let given = args.need(0, "s")?;
    if let Some(text) = text_of(given) {
        let text = text.is_ascii().then(|| text.into_bytes());
        return text
            .ok_or_else(|| value_error("string argument should contain only ASCII characters"));
    }
    bytes(given).map_err(|_| {
        let class = crate::arguments::class_name(given);
        type_error(format!(
            "argument should be a bytes-like object or ASCII string, not '{class}'"
        ))
    })
}

fn bytes(value: &Val) -> Result<Vec<u8>> {
    value.bytes().map(<[u8]>::to_vec).ok_or_else(|| {
        let class = crate::arguments::class_name(value);
        type_error(format!("a bytes-like object is required, not '{class}'"))
    })
}

/// Other letters for `+` and `/`.
fn others(args: &Args) -> Option<[u8; 2]> {
    let given = args.given(1, "altchars")?;
    let given = given.bytes().map(<[u8]>::to_vec);
    given?.try_into().ok()
}

fn swap(text: &mut [u8], from: [u8; 2], to: [u8; 2]) {
    for letter in text {
        if let Some(place) = from.iter().position(|known| known == letter) {
            *letter = to[place];
        }
    }
}

fn encode(args: &Args, others: Option<[u8; 2]>) -> Result<Vec<u8>> {
    let mut text = BASE64_STANDARD
        .encode(bytes(args.need(0, "s")?)?)
        .into_bytes();
    if let Some(others) = others {
        swap(&mut text, *b"+/", others);
    }
    Ok(text)
}

fn decode(args: &Args, others: Option<[u8; 2]>, is_strict: bool) -> Result<Vec<u8>> {
    let mut text = letters(args)?;
    if let Some(others) = others {
        swap(&mut text, others, *b"+/");
    }
    read(&text, is_strict)
}

fn unhexlify(args: &Args) -> Result<Vec<u8>> {
    let text = letters(args)?;
    if !text.len().is_multiple_of(2) {
        return Err(wrong("Odd-length string"));
    }
    base16ct::mixed::decode_vec(&text).map_err(|_| wrong("Non-hexadecimal digit found"))
}

/// `binascii.a2b_uu`: one line of `uuencode`. The crate `uuencoding` reads only whole files without a fault.
fn read_uu(line: &[u8]) -> Result<Vec<u8>> {
    let Some((first, letters)) = line.split_first() else {
        return Ok(vec![0; 32]);
    };
    let count = usize::from(first.wrapping_sub(b' ') & 63);
    let used = letters.len().min((count * 8).div_ceil(6));
    let (used, others) = letters.split_at(used);
    let six = |letter: &u8| match letter {
        b'\n' | b'\r' => Ok(0),
        b' '..=b'`' => Ok((letter - b' ') & 63),
        _ => Err(wrong("Illegal char")),
    };
    let sixes = used.iter().map(six).collect::<Result<Vec<u8>>>()?;
    if others.iter().any(|letter| !b" `\n\r".contains(letter)) {
        return Err(wrong("Trailing garbage"));
    }
    let bit = |place: usize| {
        let six = sixes.get(place / 6).copied().unwrap_or_default();
        six >> (5 - place % 6) & 1
    };
    let byte = |start: usize| (start..start + 8).fold(0, |byte, place| byte << 1 | bit(place));
    Ok((0..count).map(|index| byte(index * 8)).collect())
}

/// `quopri.decodestring`. The crate `quoted_printable` reads broken text in another way than Python.
fn read_quoted(args: &Args) -> Result<Vec<u8>> {
    let text = letters(args)?;
    let is_header = args.flag(1, "header", false);
    let (mut bytes, mut rest) = (Vec::with_capacity(text.len()), &*text);
    while let [letter, after @ ..] = rest {
        rest = after;
        match (letter, after) {
            (b'_', _) if is_header => bytes.push(b' '),
            (b'=', []) => {}
            // The line goes on.
            (b'=', [b'\n' | b'\r', ..]) => {
                let end = after.iter().position(|letter| *letter == b'\n');
                rest = end.map_or(&[], |end| &after[end + 1..]);
            }
            (b'=', [b'=', others @ ..]) => {
                bytes.push(b'=');
                rest = others;
            }
            (b'=', [first, second, others @ ..]) => {
                if let Ok(byte) = base16ct::mixed::decode_vec([*first, *second]) {
                    bytes.extend(byte);
                    rest = others;
                } else {
                    bytes.push(b'=');
                }
            }
            _ => bytes.push(*letter),
        }
    }
    Ok(bytes)
}

/// The encoding and the way with errors of `codecs.encode` and `codecs.decode`.
fn coding(args: &Args) -> Result<(Codec, String)> {
    let name = args.maybe_text(1, "encoding");
    let errors = args.maybe_text(2, "errors");
    Ok((
        Codec::named(name.as_deref().unwrap_or("utf-8"))?,
        errors.unwrap_or_else(|| "strict".to_owned()),
    ))
}

pub(crate) static NAMES: Names = &[
    ("binascii:Error", Native::Error(&["builtins:ValueError"])),
    (
        "zlib:crc32",
        quick!(
            |args: &Args| Ok::<_, Error>(i128::from(crc32fast::hash(&bytes(
                args.need(0, "data")?
            )?)))
        ),
    ),
    (
        "binascii:hexlify",
        quick!(|args: &Args| Ok::<_, Error>(
            base16ct::lower::encode_string(&bytes(args.need(0, "data")?)?).into_bytes()
        )),
    ),
    ("binascii:b2a_hex", Native::Same("binascii:hexlify")),
    ("binascii:unhexlify", quick!(unhexlify)),
    ("binascii:a2b_hex", Native::Same("binascii:unhexlify")),
    (
        "binascii:a2b_base64",
        quick!(|args: &Args| read(&letters(args)?, args.flag(9, "strict_mode", false))),
    ),
    (
        "binascii:b2a_base64",
        quick!(|args: &Args| {
            let mut text = encode(args, None)?;
            text.extend(args.flag(9, "newline", true).then_some(b'\n'));
            Ok::<_, Error>(text)
        }),
    ),
    (
        "binascii:a2b_uu",
        quick!(|args: &Args| read_uu(&letters(args)?)),
    ),
    ("quopri:decodestring", quick!(read_quoted)),
    (
        "base64:b64encode",
        quick!(|args: &Args| encode(args, others(args))),
    ),
    (
        "base64:b64decode",
        quick!(|args: &Args| decode(args, others(args), args.flag(2, "validate", false))),
    ),
    (
        "base64:standard_b64encode",
        quick!(|args: &Args| encode(args, None)),
    ),
    (
        "base64:standard_b64decode",
        quick!(|args: &Args| decode(args, None, false)),
    ),
    (
        "base64:urlsafe_b64encode",
        quick!(|args: &Args| encode(args, Some(*b"-_"))),
    ),
    (
        "base64:urlsafe_b64decode",
        quick!(|args: &Args| decode(args, Some(*b"-_"), false)),
    ),
    (
        "codecs:decode",
        quick!(|args: &Args| {
            let (codec, errors) = coding(args)?;
            codec.decode(&bytes(args.need(0, "obj")?)?, &errors)
        }),
    ),
    (
        "codecs:encode",
        quick!(|args: &Args| {
            let (codec, errors) = coding(args)?;
            let text = codec.encode(args.text(0, "obj")?, &errors)?;
            Ok::<_, Error>(text.into_owned())
        }),
    ),
    ("codecs:BOM_UTF8", value!(b"\xef\xbb\xbf".to_vec())),
];
