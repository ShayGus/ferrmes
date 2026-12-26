//! Private keys: PEM, PGP, `PuTTY` and age.

use std::{collections::BTreeSet, sync::LazyLock};

use base64::{
    Engine as _, alphabet,
    engine::{GeneralPurpose, GeneralPurposeConfig, general_purpose::NO_PAD},
};

use crate::{
    mask::HIDDEN_PRIVATE_KEY,
    pattern::{Flags, Pattern, Result, anywhere, whole},
};

/// Like `base64` of Python, it does not look at the last bits.
pub(crate) const LENIENT: GeneralPurposeConfig = NO_PAD.with_decode_allow_trailing_bits(true);

static PEM: LazyLock<Pattern> = LazyLock::new(|| {
    anywhere(
        r"-----BEGIN[A-Z ]*PRIVATE KEY-----[\s\S]*?-----END[A-Z ]*PRIVATE KEY-----",
        Flags::NONE,
    )
});
static PEM_IN_BASE64: LazyLock<Pattern> =
    LazyLock::new(|| anywhere(r"LS0tLS1CRUdJTi[A-Za-z0-9+/=]{60,}", Flags::NONE));
static PGP: LazyLock<Pattern> = LazyLock::new(|| {
    anywhere(
        r"-----BEGIN PGP PRIVATE KEY BLOCK-----[\s\S]*?-----END PGP PRIVATE KEY BLOCK-----",
        Flags::NONE,
    )
});
/// The end of a line can also be written as `\n`, and a line can have its number in front.
static PUTTY: LazyLock<Pattern> = LazyLock::new(|| {
    const END: &str = r"(?:\r?\n|\\r\\n|\\n)";
    const NUMBER: &str = r"[ \t]*+(?:[0-9]++(?:[|:]|\t)[ \t]*+)?";
    anywhere(
        &format!(
            r"(?<![\w-])(Private-Lines:[ \t]*+[0-9]++[ \t]*+(?P<eol>{END}))(?:{NUMBER}[A-Za-z0-9+/=]{{16,}}+[ \t]*+{END}?)++"
        ),
        Flags::NONE,
    )
});
static AGE: LazyLock<Pattern> =
    LazyLock::new(|| anywhere(r"AGE-SECRET-KEY-1[0-9A-Z]{20,}", Flags::NONE));

/// Hides whole keys. The other rules stop at a space, so they would leave a part of the key.
pub(crate) fn redact(mut text: String) -> Result<String> {
    let hidden = || Ok(Some(HIDDEN_PRIVATE_KEY.to_owned()));
    // Without its end there is no match, and the search is slow.
    if text.contains("-----BEGIN") && text.contains("-----END") {
        text = PEM.replace(text, |_| hidden())?;
    }
    if text.contains("PRIVATE KEY-----") {
        text = redact_parts(text)?;
    }
    if text.contains("LS0tLS1CRUdJTi") {
        text = PEM_IN_BASE64.replace(text, |found| {
            if is_pem_in_base64(found.group(0)) {
                hidden()
            } else {
                Ok(None)
            }
        })?;
    }
    if text.contains("END PGP PRIVATE KEY BLOCK") {
        text = PGP.replace(text, |_| hidden())?;
    }
    if text.contains("Private-Lines:") {
        text = PUTTY.replace(text, |found| {
            Ok(Some(
                [found.group(1), HIDDEN_PRIVATE_KEY, found.group(2)].concat(),
            ))
        })?;
    }
    if text.contains("AGE-SECRET-KEY-1") {
        text = AGE.replace(text, |_| hidden())?;
    }
    Ok(text)
}

/// If the text is a private key. Python 3.14, which Hermes installs, passes over a `=` inside, but the last ones must
/// fill up the key. Python 3.12 stopped at the first `=` that did so.
fn is_pem_in_base64(text: &str) -> bool {
    let missing = text.len().next_multiple_of(4) - text.len();
    let at_end = text.len() - text.trim_end_matches('=').len() + missing;
    let letters = text.replace('=', "");
    let in_last_group = letters.len() % 4;
    if in_last_group > 0 && in_last_group + at_end < 4 {
        return false;
    }
    let engine = GeneralPurpose::new(&alphabet::STANDARD, LENIENT);
    engine.decode(letters).is_ok_and(|bytes| {
        let start = &bytes[..bytes.len().min(64)];
        start.starts_with(b"-----BEGIN") && start.windows(11).any(|part| part == b"PRIVATE KEY")
    })
}

/// Hides the lines after a start without an end, and the lines before an end without a start. `head` and `tail` show
/// such parts of a file.
fn redact_parts(text: String) -> Result<String> {
    static START_OR_END: LazyLock<Pattern> =
        LazyLock::new(|| anywhere(r"-----(BEGIN|END)[A-Z ]*PRIVATE KEY-----", Flags::NONE));
    /// A line with only hexadecimal digits is a checksum.
    static LINE: LazyLock<Pattern> = LazyLock::new(|| {
        whole(
            r"[ \t]*(?![0-9A-Fa-f]++[ \t]*$)[A-Za-z0-9+/=]{16,}+[ \t]*",
            Flags::NONE,
        )
    });
    static LAST_LINE: LazyLock<Pattern> = LazyLock::new(|| {
        whole(
            r"[ \t]*(?:[A-Za-z0-9+/]{1,15}={0,2}|==?)[ \t]*",
            Flags::NONE,
        )
    });
    let mut lines: Vec<&str> = text.split('\n').collect();
    let is_line = |lines: &[&str], at: usize| LINE.is_match(lines[at].trim_end_matches('\r'));
    let is_last = |lines: &[&str], at: usize| LAST_LINE.is_match(lines[at].trim_end_matches('\r'));
    let mut hidden = BTreeSet::new();
    for at in 0..lines.len() {
        let Some(found) = START_OR_END.find(lines[at], 0)? else {
            continue;
        };
        let is_part;
        if found.group(1) == "BEGIN" {
            let mut next = at + 1;
            while next < lines.len() && !hidden.contains(&next) && is_line(&lines, next)? {
                hidden.insert(next);
                next += 1;
            }
            is_part = next > at + 1;
            // Only a line that ends with `=`. A short word can be the answer of the next command.
            if is_part
                && next < lines.len()
                && is_last(&lines, next)?
                && lines[next].trim_end().ends_with('=')
            {
                hidden.insert(next);
            }
        } else {
            let mut rest = at;
            if rest > 1 && is_last(&lines, rest - 1)? && is_line(&lines, rest - 2)? {
                rest -= 1;
                hidden.insert(rest);
            }
            while rest > 0 && !hidden.contains(&(rest - 1)) && is_line(&lines, rest - 1)? {
                rest -= 1;
                hidden.insert(rest);
            }
            is_part = rest < at;
        }
        if is_part {
            lines[at] = HIDDEN_PRIVATE_KEY;
        }
    }
    if hidden.is_empty() {
        return Ok(text);
    }
    let kept: Vec<&str> = lines
        .iter()
        .enumerate()
        .filter(|(at, _)| !hidden.contains(at))
        .map(|(_, line)| *line)
        .collect();
    Ok(kept.join("\n"))
}
