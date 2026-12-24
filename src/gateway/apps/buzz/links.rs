//! Web addresses: from which computers the bot takes files, and where the files of the own server are in a text.

use std::{cmp::Reverse, ops::Range, sync::LazyLock};

use serde_json::Value;

use super::fact;
use crate::gateway::{
    address::Address,
    apps::kit::ending,
    pattern::{Captures, Pattern, group, place},
    python::{str_of, strip},
    rules::{
        Rule,
        values::{Tuple, is_true},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    fact!("_safe_attachment_filename", |call, value: Value| {
        safe_name(&if is_true(&value) {
            str_of(&value)
        } else {
            String::new()
        })
    }),
    fact!("_attachment_origin", |call, value: Value| {
        let text = if is_true(&value) {
            str_of(&value)
        } else {
            String::new()
        };
        origin(&text).map(|items| Tuple { items })
    }),
    fact!(
        "_is_relay_media_url",
        |call, url: String, relay_url: String| { is_file_of(&url, &Address::parse(&relay_url)?)? }
    ),
    fact!(
        "_find_relay_media_refs",
        |call, text: String, relay_url: String| {
            let (urls, places) = files_in(&text, &relay_url)?;
            let letters = |at: usize| text[..at].chars().count();
            let places = places.into_iter().map(|(place, new)| Tuple {
                items: (letters(place.start), letters(place.end), new),
            });
            Tuple {
                items: (urls, places.collect::<Vec<_>>()),
            }
        }
    ),
    fact!("_replace_media_refs", |call,
                                  text: String,
                                  replacements: Vec<
        Tuple<(usize, usize, String)>,
    >| {
        let byte = |letter: usize| {
            text.char_indices()
                .nth(letter)
                .map_or(text.len(), |(at, _)| at)
        };
        let places = replacements.into_iter().map(
            |Tuple {
                 items: (start, end, new),
             }| (byte(start)..byte(end), new),
        );
        without(&text, places.collect())
    }),
];

/// The longest name of a file, in bytes, and the longest ending that still counts as one.
const LONGEST_NAME: usize = 120;
const LONGEST_ENDING: usize = 20;

/// The name of a file without folders and without signs that nobody sees. It is safe for the disk and for the agent.
pub(super) fn safe_name(name: &str) -> String {
    let name = name.replace('\\', "/");
    let name = name.rsplit('/').next().unwrap_or_default();
    let name: String = name
        .chars()
        .filter(|letter| *letter >= ' ' && *letter != '\u{7f}')
        .collect();
    let name = strip(&name);
    if matches!(name, "" | "." | "..") {
        return "attachment.bin".to_owned();
    }
    let ending = Some(ending(name))
        .filter(|ending| ending.len() <= LONGEST_ENDING)
        .unwrap_or_default();
    let start = name.strip_suffix(&ending).unwrap_or(name);
    let start = &start[..start.floor_char_boundary(LONGEST_NAME - ending.len())];
    let start = start.trim_end_matches([' ', '.']);
    let start = if start.is_empty() {
        "attachment"
    } else {
        start
    };
    format!("{start}{ending}")
}

/// The computer and its port in an address, or in a name such as `files.example.com:8443`. Only a safe connection
/// counts.
pub(super) fn origin(text: &str) -> Option<(String, u16)> {
    let text = strip(text);
    let address = if text.contains("://") {
        Address::parse(text)
    } else {
        Address::parse(&format!("//{text}"))
    }?;
    let port = port_or_safe(&address)?;
    let host = address.host()?;
    let host = host.trim_end_matches('.');
    let is_safe = matches!(address.scheme.as_str(), "" | "https" | "wss");
    (is_safe && !host.is_empty()).then(|| (host.to_owned(), port))
}

/// The port, or the usual one of a safe connection. `None` is a wrong port.
pub(super) fn port_or_safe(address: &Address) -> Option<u16> {
    let port = address.port().ok()?;
    Some(port.filter(|port| *port != 0).unwrap_or(443))
}

/// The port that a program really uses. It is `plugins.platforms.buzz.adapter:_effective_port` of Hermes.
fn port_of(address: &Address) -> Option<u16> {
    address.port().ok()?.or(match address.scheme.as_str() {
        "https" | "wss" => Some(443),
        "http" | "ws" => Some(80),
        _ => None,
    })
}

const FILE_ADDRESS: &str =
    r"https?://[^\s<>\[\]()]+/media/[0-9a-f]{64}(?:\.[a-z0-9]{1,10})?(?:\?[^\s<>\[\]()]*)?";
/// A picture in Markdown: `![words](address "title")`.
static PICTURE: LazyLock<Pattern> = LazyLock::new(|| {
    Pattern::built(
        format!(r#"!\[([^\]]*)\]\(\s*({FILE_ADDRESS})(?:\s+["'][^"']*["'])?\s*\)"#),
        "i",
    )
});
static ADDRESS: Pattern = Pattern::new(FILE_ADDRESS, "i");
static FILE_PATH: Pattern = Pattern::new(r"/media/([0-9a-f]{64})(\.[a-z0-9]{1,10})?/?", "i");

/// The check sum in the path of a file on the server, and its ending.
pub(super) fn file_path(path: &str) -> Option<Captures<'_>> {
    FILE_PATH.fits(path)
}

/// Whether the address is a file on the server of the community. `None` is an address that Python refuses.
fn is_file_of(url: &str, server: &Address) -> Option<bool> {
    let url = Address::parse(url)?;
    let is_web = matches!(url.scheme.as_str(), "http" | "https");
    let is_same =
        url.host().is_some() && url.host() == server.host() && port_of(&url) == port_of(server);
    Some(is_web && is_same && file_path(&url.path).is_some())
}

/// A part of a text and what comes in its place.
type Change = (Range<usize>, String);

/// The files of the own server in a text, each one time, and where they are. In the place of a picture comes its
/// description.
pub(super) fn files_in(text: &str, server: &str) -> Option<(Vec<String>, Vec<Change>)> {
    let (mut urls, mut places) = (Vec::<String>::new(), Vec::new());
    let server = Address::parse(server);
    let mut add = |url: &str, place: Range<usize>, new: &str| {
        if is_file_of(url, server.as_ref()?)? {
            places.push((place, new.to_owned()));
            if !urls.iter().any(|other| other == url) {
                urls.push(url.to_owned());
            }
        }
        Some(())
    };
    let mut pictures = Vec::new();
    for found in PICTURE.all(text) {
        let url = group(&found, 2).unwrap_or_default();
        pictures.push((url, place(&found)));
        add(
            url,
            place(&found),
            strip(group(&found, 1).unwrap_or_default()),
        )?;
    }
    // Only a picture that counts hides its address.
    let is_hidden = |at: &Range<usize>| {
        let mut all = pictures
            .iter()
            .filter(|(_, picture)| picture.start <= at.start && at.end <= picture.end);
        all.any(|(url, _)| server.as_ref().and_then(|server| is_file_of(url, server)) == Some(true))
    };
    for found in ADDRESS.all(text) {
        let at = place(&found);
        if !is_hidden(&at) {
            add(&text[at.clone()], at, "")?;
        }
    }
    Some((urls, places))
}

/// The text with the changes, without empty lines that nobody needs.
pub(super) fn without(text: &str, mut changes: Vec<Change>) -> String {
    static LINE_END: Pattern = Pattern::new(r"[ \t]+\n", "");
    static EMPTY_LINES: Pattern = Pattern::new(r"\n{3,}", "");
    changes.sort_by_key(|(place, _)| Reverse((place.start, place.end)));
    let mut text = text.to_owned();
    for (place, new) in changes {
        text.replace_range(place, &new);
    }
    let text = LINE_END.replace(&text, |_| "\n".to_owned());
    strip(&EMPTY_LINES.replace(&text, |_| "\n\n".to_owned())).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_safe_for_the_disk() {
        for (name, safe) in [
            ("..\\a/b c.PDF", "b c.PDF"),
            ("\u{1}..", "attachment.bin"),
            ("a.0123456789012345678901", "a.0123456789012345678901"),
            (". .txt", "attachment.txt"),
        ] {
            assert_eq!(safe_name(name), safe);
        }
        assert_eq!(safe_name(&format!("{}.txt", "é".repeat(80))).len(), 120);
    }

    #[test]
    fn an_origin_needs_a_safe_connection() {
        let is = |host: &str, port| Some((host.to_owned(), port));
        assert_eq!(origin("Files.Example.com."), is("files.example.com", 443));
        assert_eq!(origin("https://a:8443/x"), is("a", 8443));
        assert_eq!(origin("http://a"), None);
        assert_eq!(origin("a:x"), None);
    }

    #[test]
    fn the_files_of_the_server_leave_the_text() {
        let file = format!("https://relay.example/media/{}.png", "a".repeat(64));
        let text =
            format!("See ![ a dog ]({file}) and {file}  \n\n\n\nhttps://other.example/media/x");
        let (urls, places) = files_in(&text, "wss://relay.example").unwrap_or_default();
        assert_eq!(urls, [file]);
        assert_eq!(
            without(&text, places),
            "See a dog and\n\nhttps://other.example/media/x"
        );
    }
}
