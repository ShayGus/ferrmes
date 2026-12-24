//! How `yarl` writes an address. `aiohttp` sends each address in this form, and `url` has other rules.

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_encode_byte, utf8_percent_encode};
use url::Url;

/// The letters that no part of an address changes.
const ANY: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~')
    .remove(b'!')
    .remove(b'$')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')')
    .remove(b'*')
    .remove(b',')
    .remove(b'+')
    .remove(b'&')
    .remove(b'=')
    .remove(b';')
    .remove(b'@')
    .remove(b':')
    .remove(b'/');

const PATH: &Part = &Part {
    encoded: ANY,
    kept: "/+",
};
const QUERY: &Part = &Part {
    encoded: &ANY.remove(b'?').remove(b' '),
    kept: "=+&; ",
};
const FRAGMENT: &Part = &Part {
    encoded: &ANY.remove(b'?'),
    kept: "",
};

struct Part {
    encoded: &'static AsciiSet,
    /// `%2B` and `+` are not the same, so `yarl` does not decode these letters.
    kept: &'static str,
}

impl Part {
    /// `_Quoter` of `yarl`: it encodes what is not safe, and decodes what did not have to be encoded.
    fn write(&self, text: &str) -> String {
        // Only a query has a space that is not encoded yet.
        let encoded = |text: &str| {
            let text = utf8_percent_encode(text, self.encoded).to_string();
            text.replace(' ', "+")
        };
        let mut pieces = text.split('%');
        let mut found = pieces.next().map_or_default(encoded);
        for piece in pieces {
            let Some((code, rest)) = code(piece) else {
                found += "%25";
                found += &encoded(piece);
                continue;
            };
            let letter = char::from(code);
            if code.is_ascii() && !self.kept.contains(letter) {
                found += &encoded(letter.encode_utf8(&mut [0; 4]));
            } else {
                found += percent_encode_byte(code);
            }
            found += &encoded(rest);
        }
        found
    }
}

/// The byte of a `%41`, and the text after it.
fn code(piece: &str) -> Option<(u8, &str)> {
    let (code, rest) = piece.split_at_checked(2)?;
    let is_code = code.bytes().all(|digit| digit.is_ascii_hexdigit());
    let code = u8::from_str_radix(code, 16).ok().filter(|_| is_code)?;
    Some((code, rest))
}

/// The address as `yarl` writes it, or a part of an address as in `Location`. `None` is an address that `yarl` refuses.
pub fn of_yarl(text: &str) -> Option<String> {
    let text = text.trim_start_matches(|letter| letter <= ' ');
    let text = text.replace(['\t', '\r', '\n'], "");
    let host = match text.find("//") {
        Some(0) => 2,
        Some(at) if text[..at].ends_with(':') && !text[..at].contains(['/', '?', '#']) => at + 2,
        _ => 0,
    };
    let path = match text[host..].find(['/', '?', '#']) {
        _ if host == 0 => 0,
        Some(length) => host + length,
        None => text.len(),
    };
    let (before, rest) = text.split_at(path);
    if before.contains('\\') {
        return None;
    }
    let (rest, fragment) = rest.split_once('#').unwrap_or((rest, ""));
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let mut found = before.to_owned() + &PATH.write(path);
    for (sign, part) in [('?', QUERY.write(query)), ('#', FRAGMENT.write(fragment))] {
        if !part.is_empty() {
            found.push(sign);
            found += &part;
        }
    }
    Some(found)
}

/// The address as `aiohttp` shows it in its answers and errors: without the login.
pub fn shown(text: &str) -> String {
    let written = of_yarl(text).unwrap_or_default();
    let Ok(mut url) = Url::parse(&written) else {
        return text.to_owned();
    };
    // Both fail only for an address that cannot have a login.
    url.set_username("").ok();
    url.set_password(None).ok();
    // `url` encodes this letter in a query, `yarl` never does.
    let shown = url.as_str().replace("%27", "'");
    // `url` gives each host a path.
    let is_bare = written.matches('/').count() == 2;
    let bare = shown.strip_suffix('/').filter(|_| is_bare);
    bare.map(str::to_owned).unwrap_or(shown)
}
