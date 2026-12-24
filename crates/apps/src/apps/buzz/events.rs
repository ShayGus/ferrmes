//! An event of the server (Nostr): what its marks say about a thread, about people and about files.

use serde_json::{Map, Value, json};

use super::{
    fact,
    links::{port_or_safe, safe_name},
    names::is_id,
};
use crate::{
    address::Address,
    apps::kit::is_set,
    python::{first_letters, integer, str_of, strip},
    rules::{
        Rule,
        macros::flow,
        values::{Plain, Tuple},
    },
};

pub const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.buzz.adapter:_e_tags",
        |call, event: Plain| {
            let links = links(&event.0).map(|(target, kind)| Tuple {
                items: (target.clone(), kind),
            });
            call.give_all(links.collect::<Vec<_>>())
        }
    ),
    fact!("_event_reply_parent_id", |call, event: Plain| parent(
        &event.0
    )),
    fact!("_p_tagged", |call, event: Plain, pubkey: String| is_for(
        &event.0, &pubkey
    )),
    fact!("BuzzAdapter._extract_thread_root", |call, event: Plain| {
        thread(&event.0)
    }),
    fact!(
        "BuzzAdapter._parse_imeta_attachments",
        |call, event: Plain| {
            let (files, refused) = files(&event.0);
            Tuple {
                items: (files, refused),
            }
        }
    ),
    fact!("BuzzAdapter._imeta_attachments", |call, event: Plain| {
        files(&event.0).0
    }),
    fact!(
        "BuzzAdapter._attachment_rejection_note",
        |call, rejected: usize| refusal_note(rejected)
    ),
];

/// The most files of one event, and the most bytes of all of them.
const MOST_FILES: usize = 4;
const MOST_BYTES: i64 = 20 * 1024 * 1024;

fn tags(event: &Value) -> impl Iterator<Item = &Vec<Value>> {
    let tags = event.get("tags").and_then(Value::as_array);
    tags.into_iter().flatten().filter_map(Value::as_array)
}

/// The links to other events: the id, and what the other event is, such as `root` or `reply` (NIP-10).
fn links(event: &Value) -> impl Iterator<Item = (&Value, String)> {
    tags(event).filter_map(|tag| {
        let [kind, target, more @ ..] = tag.as_slice() else {
            return None;
        };
        let of = more.get(1).map_or_default(str_of);
        (str_of(kind) == "e").then_some((target, of))
    })
}

/// The event that this one answers.
pub(super) fn parent(event: &Value) -> Option<String> {
    let (mut reply, mut root, mut last) = (None, None, None);
    for (target, kind) in links(event) {
        let target = crate::apps::kit::text_of(Some(target));
        let target = strip(&target).to_owned();
        if target.is_empty() {
            continue;
        }
        match kind.as_str() {
            "reply" => reply = Some(target.clone()),
            "root" => root = Some(target.clone()),
            _ => {}
        }
        last = Some(target);
    }
    reply.or(root).or(last)
}

/// The first event of the thread, or `None` when this event is in no thread. The first answer to an event has only the
/// link `reply`, and so that event is the start of the thread.
pub(super) fn thread(event: &Value) -> Option<String> {
    let (mut root, mut reply) = (None, None);
    for (target, kind) in links(event) {
        match kind.to_lowercase().as_str() {
            "root" => root = Some(str_of(target)),
            "reply" => reply = Some(str_of(target)),
            // An old form without a word.
            "" if reply.is_none() => reply = Some(str_of(target)),
            _ => {}
        }
    }
    root.filter(|root| !root.is_empty()).or(reply)
}

/// Whether the event has the mark that it is for this person.
pub(super) fn is_for(event: &Value, id: &str) -> bool {
    tags(event).any(|tag| match tag.as_slice() {
        [kind, other, ..] => kind == "p" && str_of(other).to_lowercase() == id,
        _ => false,
    })
}

/// The files of an event (NIP-94) and the number of those that are wrong or too much.
pub(super) fn files(event: &Value) -> (Vec<Value>, usize) {
    let (mut files, mut refused, mut bytes) = (Vec::new(), 0, 0);
    for tag in tags(event).filter(|tag| tag.first().is_some_and(|kind| kind == "imeta")) {
        let file = (files.len() < MOST_FILES)
            .then(|| file(&tag[1..], MOST_BYTES - bytes))
            .flatten();
        match file {
            Some((file, size)) => {
                bytes += size;
                files.push(file);
            }
            None => refused += 1,
        }
    }
    (files, refused)
}

/// A file and its size. `None` is a file that the bot does not take.
fn file(parts: &[Value], most: i64) -> Option<(Value, i64)> {
    let mut fields = Map::new();
    for part in parts.iter().filter_map(Value::as_str) {
        if let Some((name, value)) = part.split_once(' ') {
            fields.entry(name).or_insert_with(|| strip(value).into());
        }
    }
    let field = |name| fields.get(name).and_then(Value::as_str).unwrap_or_default();
    let (url, sum) = (field("url"), field("x").to_lowercase());
    let size = integer(field("size"))?;
    let address = Address::parse(url)?;
    port_or_safe(&address)?;
    let is_right = address.scheme == "https"
        && address.host().is_some()
        && !address.has_user()
        && address.fragment.is_empty()
        && is_id(&sum)
        && (1..=most).contains(&size);
    let file = is_right.then(|| {
        json!({
            "url": url, "sha256": sum, "size": size, "filename": safe_name(field("filename")),
            "mime_type": first_letters(field("m"), 255),
        })
    })?;
    Some((file, size))
}

/// The line for the agent about files that the bot did not take.
pub(super) fn refusal_note(count: usize) -> String {
    let count = if count <= 999 {
        count.to_string()
    } else {
        "999+".to_owned()
    };
    format!("[{count} Buzz attachment(s) rejected as malformed or over limits.]")
}

/// `int(event.get(name) or 0)`.
pub(super) fn count(event: &Value, name: &str) -> Option<i64> {
    let fields = event.as_object()?;
    if !is_set(fields, name) {
        return Some(0);
    }
    crate::python::whole_number(fields.get(name)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_links_tell_the_thread() {
        let event = |tags| json!({"tags": tags});
        let both = event(json!([
            ["e", "a", "", "root"],
            ["e", "b", "", "reply"],
            ["p", "c"]
        ]));
        assert_eq!(
            (parent(&both).as_deref(), thread(&both).as_deref()),
            (Some("b"), Some("a"))
        );
        let first = event(json!([["e", "a", "", "reply"]]));
        assert_eq!(
            (parent(&first).as_deref(), thread(&first).as_deref()),
            (Some("a"), Some("a"))
        );
        let old = event(json!([["e", "a"], ["e", "b"]]));
        assert_eq!(
            (parent(&old).as_deref(), thread(&old).as_deref()),
            (Some("b"), Some("a"))
        );
        assert_eq!(parent(&event(json!(["e", ["e"], 7]))), None);
        assert!(is_for(&both, "c") && !is_for(&both, "a"));
    }

    #[test]
    fn a_file_must_be_right() {
        let file = |url: &str, size: &str| {
            let sum = "A".repeat(64);
            let tag = json!([
                "imeta",
                format!("url {url}"),
                format!("x {sum}"),
                format!("size {size}"),
                "m image/png"
            ]);
            files(&json!({"tags": [tag]}))
        };
        let (taken, refused) = file("https://a/b", "7");
        assert_eq!((taken.len(), refused), (1, 0));
        assert_eq!(taken[0]["filename"], "attachment.bin");
        for (url, size) in [
            ("http://a/b", "7"),
            ("https://u@a/b", "7"),
            ("https://a/b#c", "7"),
            ("https://a/b", "0"),
            ("https://a:x/b", "7"),
            ("https://a/b", "20971521"),
            ("https://a/b", "x"),
        ] {
            assert_eq!(file(url, size), (vec![], 1), "{url} {size}");
        }
    }
}
