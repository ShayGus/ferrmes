//! Secrets in web addresses and in the addresses of databases.

use std::iter;

use caseless::default_case_fold_str;

use super::{
    assign::whole,
    masks::{Mask, token},
    names::is_secret_field,
    patterns::{
        BASIC_PAIR_ASSIGN, BASIC_PAIR_NAME, DB_CONNSTR, DB_URL_QUERY, DSN_PW_PLACEHOLDER,
        FORM_BODY, FORMAT_SLOT, JSON_KEY_NAMES_FULL, JSON_VALUE_SUFFIX, KV_CONNSTR_COMPANION,
        KV_CONNSTR_GATE, KV_CONNSTR_PW, KV_SEMICOLON_FIELD, NETWORK_PATH_USERINFO, QUERY_PW_HEAD,
        QUERY_PW_KEY, QUERY_PW_REST, SIBLING_KEY, STRICT_URL_PARAM, STRICT_URL_USERINFO,
        URL_BARE_TOKEN, URL_USERINFO_PAIR, VERSION_TAG, WEBHOOK_URL, WORD_TAG,
    },
    shapes::kept_lines,
};
use crate::{
    pattern::{Captures, group, place},
    python::strip,
};

const PARAMETERS: [&str; 19] = [
    "access_token",
    "refresh_token",
    "id_token",
    "token",
    "api_key",
    "apikey",
    "client_secret",
    "password",
    "auth",
    "jwt",
    "session",
    "secret",
    "key",
    "code",
    "signature",
    "x-amz-signature",
    "x-goog-signature",
    "sig",
    "usertoken",
];

/// A word that stands for a password in an example. It is `agent.redact_db_url:_is_userinfo_placeholder` of Hermes.
fn is_slot(password: &str) -> bool {
    const WORDS: [&str; 7] = ["password", "passwd", "pass", "pw", "pwd", "secret", "token"];
    (password.starts_with('{') && password.ends_with('}'))
        || DSN_PW_PLACEHOLDER.fits(password).is_some()
        || WORDS.contains(&default_case_fold_str(password).as_str())
}

/// It is `agent.redact_db_url:_is_template_value` of Hermes.
fn is_template(value: &str) -> bool {
    value.starts_with('{') || value.starts_with("${") || is_slot(value)
}

/// It is `agent.redact_db_url:_mask_query_params` of Hermes.
fn hide_parameters(query: &str) -> String {
    let end_of = |found: Option<Captures<'_>>, at| found.map_or(at, |found| place(&found).end);
    let (mut result, mut done) = (String::new(), 0);
    while let Some(key) = QUERY_PW_KEY.find_from(query, done) {
        let head_end = end_of(QUERY_PW_HEAD.fits_at(query, key.end), key.end);
        let head = &query[key.end..head_end];
        result += &query[done..key.end];
        if is_template(head) && SIBLING_KEY.fits_at(query, head_end).is_some() {
            result += head;
            done = head_end;
            continue;
        }
        done = end_of(QUERY_PW_REST.fits_at(query, head_end), head_end);
        if done == head_end && is_template(head) {
            result += head;
        } else if done > key.end {
            result += "***";
        }
    }
    result + &query[done..]
}

/// It is `agent.redact:_redact_userinfo_passwords` of Hermes.
fn hide_logins(text: &str) -> String {
    URL_USERINFO_PAIR.replace(text, |found| match found[2].split_once(':') {
        Some((user, password)) if !password.is_empty() && !is_slot(password) => {
            format!("{}{user}:***@", &found[1])
        }
        _ => whole(found),
    })
}

/// It is `agent.redact:_redact_url_credentials` of Hermes.
pub(super) fn hide_in_urls(text: &str, is_code: bool, mask: Mask<'_>) -> String {
    let text = DB_CONNSTR.replace(text, |found| {
        let (start, password) = (&found[1], &found[2]);
        let is_code_slot = is_code && password.starts_with('{') && password.ends_with('}');
        let is_example = start.ends_with("://:") && DSN_PW_PLACEHOLDER.fits(password).is_some();
        if is_code_slot || is_example {
            return whole(found);
        }
        format!("{start}***{}", &found[3])
    });
    let text = DB_URL_QUERY.replace(&text, |found| hide_parameters(&found[0]));
    let text = WEBHOOK_URL.replace(&text, |found| {
        let pairs = (1..found.len()).step_by(2);
        let mut pairs = pairs.filter_map(|at| Some((group(found, at)?, group(found, at + 1)?)));
        match pairs.next() {
            Some((start, secret)) => format!("{start}{}", mask(secret)),
            None => whole(found),
        }
    });
    let text = URL_BARE_TOKEN.replace(&text, |found| {
        format!("{}{}{}", &found[1], token(&found[2]), &found[3])
    });
    hide_logins(&text)
}

/// It is `agent.redact:_mask_network_path_userinfo` of Hermes.
pub(super) fn hide_network_logins(text: &str) -> String {
    NETWORK_PATH_USERINFO.replace(text, |found| {
        if is_slot(&found[3]) {
            return whole(found);
        }
        format!("{}{}:***@", &found[1], &found[2])
    })
}

/// It is `agent.redact:_is_basic_pair_password` of Hermes.
fn is_password(password: &str) -> bool {
    !VERSION_TAG.is_in(password)
        && WORD_TAG.fits(password).is_none()
        && password.chars().count() >= 8
        && password.contains(char::is_alphabetic)
}

/// `login=user:password`.
pub(super) fn hide_pairs(text: &str) -> String {
    const HASHES: [&str; 15] = [
        "md5",
        "sha1",
        "sha224",
        "sha256",
        "sha384",
        "sha512",
        "sha3-224",
        "sha3-256",
        "sha3-384",
        "sha3-512",
        "blake2b",
        "blake2s",
        "ripemd160",
        "crc32",
        "crc32c",
    ];
    BASIC_PAIR_ASSIGN.replace(text, |found| {
        let (name, quote, user) = (&found[1], &found[2], &found[3]);
        let password = group(found, 4).filter(|password| {
            BASIC_PAIR_NAME.is_in(name)
                && is_password(password)
                && !HASHES.contains(&user.to_lowercase().as_str())
                && !is_slot(password)
        });
        if password.is_none() {
            return whole(found);
        }
        format!("{name}={quote}{user}:***{quote}")
    })
}

/// It is `agent.redact:_redact_query_string` of Hermes.
fn hide_query(query: &str) -> String {
    let pairs = query.split('&').map(|pair| match pair.split_once('=') {
        Some((key, _)) if PARAMETERS.contains(&key.to_lowercase().as_str()) => {
            format!("{key}=***")
        }
        _ => pair.to_owned(),
    });
    pairs.collect::<Vec<_>>().join("&")
}

/// It is `agent.redact:_redact_form_body` of Hermes.
pub(super) fn hide_form(text: String) -> String {
    if text.contains('\n') || !text.contains('&') || FORM_BODY.fits_at(strip(&text), 0).is_none() {
        return text;
    }
    hide_query(strip(&text))
}

/// The name behind up to three layers of `%xx`. It is `agent.redact:_decode_url_param_name` of Hermes.
fn decoded(name: &str) -> String {
    let next = |name: &String| {
        let plain = name.replace('+', " ");
        let plain = percent_encoding::percent_decode_str(&plain);
        Some(plain.decode_utf8_lossy().into_owned())
    };
    let names = iter::successors(Some(name.to_owned()), next).take(4);
    names.last().unwrap_or_default()
}

/// It is `agent.redact:_canonical_url_param_name` of Hermes.
fn canonical(decoded: &str) -> String {
    let folded = default_case_fold_str(decoded);
    if PARAMETERS.contains(&folded.as_str()) {
        return folded;
    }
    folded.replace('-', "_")
}

/// It is `agent.redact:_is_sensitive_url_param` of Hermes.
fn is_secret_parameter(name: &str) -> bool {
    let decoded = decoded(name);
    if PARAMETERS.contains(&canonical(&decoded).as_str()) {
        return true;
    }
    let plain = decoded.replace('-', "_");
    JSON_KEY_NAMES_FULL.fits(&plain).is_some() || is_secret_field(&JSON_VALUE_SUFFIX.remove(&plain))
}

/// It is `agent.redact:_redact_strict_url_credentials` of Hermes.
pub(super) fn hide_strictly(text: &str) -> String {
    let text = STRICT_URL_PARAM.replace(text, |found| {
        if !is_secret_parameter(&found[2]) {
            return whole(found);
        }
        format!("{}{}=***", &found[1], &found[2])
    });
    STRICT_URL_USERINFO.replace(&text, |_| "//***:***@".to_owned())
}

/// Whether a quote at this place ends the text around the connection.
/// It is `agent.redact_connstr:_closes_wrapper` of Hermes.
fn closes(line: &[u8], at: usize) -> bool {
    matches!(line[at], b'"' | b'\'')
        && line
            .get(at + 1)
            .is_none_or(|next| b" \t\r\n,;)]}>/.+&|".contains(next))
}

/// The end of a text in quotes, where the quote is written twice inside.
fn end_of_quoted(line: &[u8], from: usize, quote: u8) -> usize {
    let mut at = from + 1;
    while at < line.len() {
        if line[at] == quote {
            if line.get(at + 1) != Some(&quote) {
                return at + 1;
            }
            at += 1;
        }
        at += 1;
    }
    line.len()
}

/// It is `agent.redact_connstr:_kv_value_end` of Hermes.
fn value_end(line: &[u8], from: usize, has_semicolons: bool) -> usize {
    let Some(first) = line.get(from) else {
        return from;
    };
    if has_semicolons {
        return match first {
            b'{' => end_of_quoted(line, from, b'}'),
            b'"' | b'\'' => end_of_quoted(line, from, *first),
            _ => {
                let is_end = |at: &usize| b";\r\n".contains(&line[*at]) || closes(line, *at);
                let end = (from..line.len()).find(is_end).unwrap_or(line.len());
                let kept = line[from..end].iter();
                let spaces = kept.rev().take_while(|sign| b" \t".contains(sign)).count();
                end - spaces
            }
        };
    }
    let quote = matches!(first, b'"' | b'\'').then_some(*first);
    let mut at = from + usize::from(quote.is_some());
    while at < line.len() {
        match (line[at], quote) {
            (b'\\', _) => at += 1,
            (sign, Some(quote)) if sign == quote => return at + 1,
            (_, Some(_)) => {}
            (b' ' | b'\t' | b'\r' | b'\n', None) => return at,
            _ if closes(line, at) => return at,
            _ => {}
        }
        at += 1;
    }
    line.len()
}

/// It is `agent.redact_connstr:_redact_kv_connection_line` of Hermes.
fn hide_in_line(line: &str, is_code: bool) -> String {
    if !KV_CONNSTR_GATE.is_in(line) || !KV_CONNSTR_COMPANION.is_in(line) {
        return line.to_owned();
    }
    let has_semicolons = KV_SEMICOLON_FIELD.is_in(line);
    let is_blank = |at: usize| matches!(line.as_bytes()[at], b' ' | b'\t');
    let (mut result, mut done, mut scanned) = (String::new(), 0, 0);
    for found in KV_CONNSTR_PW.all(line) {
        let name = place(&found);
        if name.start < scanned {
            continue;
        }
        let end = value_end(line.as_bytes(), name.end, has_semicolons);
        // An escaped sign can have more than one byte.
        let end = (end..=line.len()).find(|at| line.is_char_boundary(*at));
        let end = end.unwrap_or(line.len());
        let value = &line[name.end..end];
        let equals = name.start + found[0].rfind('=').unwrap_or(0);
        let is_sentence = !has_semicolons && is_blank(name.end - 1) && !is_blank(equals - 1);
        if value.is_empty() || is_sentence {
            continue;
        }
        scanned = end;
        let bare = value.trim_matches(['"', '\'']);
        let is_slot = bare.starts_with('{') || bare.starts_with("${");
        if is_code
            && is_slot
            && bare.ends_with('}')
            && (!has_semicolons || bare.starts_with("${") || FORMAT_SLOT.fits(bare).is_some())
            && KV_CONNSTR_PW.first_from(&line[..end], name.end).is_none()
        {
            continue;
        }
        let (quote, inner) = super::assign::unquoted(value);
        result += &line[done..name.end];
        result += &if value.starts_with('{') && has_semicolons {
            "{***}".to_owned()
        } else if inner.len() < value.len() {
            format!("{quote}***{quote}")
        } else {
            "***".to_owned()
        };
        done = end;
    }
    result + &line[done..]
}

/// `host=...;password=...`. It is `agent.redact_connstr:_redact_kv_connection_strings` of Hermes.
pub(super) fn hide_connections(text: String, is_code: bool) -> String {
    if !KV_CONNSTR_GATE.is_in(&text) {
        return text;
    }
    let lines = kept_lines(&text).into_iter();
    lines.map(|line| hide_in_line(line, is_code)).collect()
}
