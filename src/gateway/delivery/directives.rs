//! Holds back the start of an attachment in live text. It is all of `gateway/stream_consumer_directives.py` of Hermes.
//!
//! The agent names a file with `MEDIA:<path>` or an image with a tag of Markdown or HTML. The chat gets the file and
//! not this text. While the text still arrives, its end can be the start of such a name.

use std::collections::HashSet;

use super::{
    pattern::{Captures, Pattern, group},
    python_text::strip,
};
use crate::gateway::rules::{Answer, Rule, values::Tuple};

/// `MEDIA:` with the start of a path, or the start of the word. "social media: Twitter" is not a path.
static MEDIA: Pattern = Pattern::new(
    r#"MEDIA:\s*(?:$|[`"'~/\\]|[A-Za-z](?::|$))|(?<![A-Za-z0-9])[`"'*_]{0,3}M(?:E(?:D(?:I(?:A)?)?)?)?$"#,
    "i",
);
static FLAG: Pattern = Pattern::new(r"\[\[?[A-Za-z_]*\]?$", "");
const FLAGS: [&str; 2] = ["[[audio_as_voice]]", "[[as_document]]"];
/// The start of an image tag. A `!` after a word is the end of a sentence and goes to the chat.
static IMAGE: Pattern = Pattern::new(
    concat!(
        r#"!\[[^\]]*(?:\](?:\([^)\s]*)?)?\Z|(?<![\w)\]"'”’!?.*_~`])!\Z"#,
        r#"|<(?:i(?:m(?:g(?:\s+(?:s(?:r(?:c(?:=["']?[^\s"'<>]*["']?\s*/?)?)?)?)?)?)?)?)?\Z"#,
        r"|</(?:i(?:m(?:g)?)?)?\Z",
    ),
    "",
);

macro_rules! markdown_image {
    () => {
        r"!\[([^\]]*)\]\((https?://[^\s\)]+)\)"
    };
}
macro_rules! html_image {
    () => {
        r#"<img\s+src=["']?(https?://[^\s"'<>]+)["']?\s*/?>\s*(?:</img>)?"#
    };
}
static MARKDOWN_IMAGE: Pattern = Pattern::new(markdown_image!(), "");
static HTML_IMAGE: Pattern = Pattern::new(html_image!(), "");
/// The same with the empty line after the tag.
static MARKDOWN_IMAGE_LINE: Pattern =
    Pattern::new(concat!("(?:", markdown_image!(), r")(?:\r?\n){0,2}"), "");
static HTML_IMAGE_LINE: Pattern =
    Pattern::new(concat!("(?:", html_image!(), r")(?:\r?\n){0,2}"), "");
/// An address of Markdown is an image only with one of these.
const IMAGE_ADDRESSES: [&str; 8] = [
    ".png",
    ".jpg",
    ".jpeg",
    ".gif",
    ".webp",
    "fal.media",
    "fal-cdn",
    "replicate.delivery",
];

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.stream_consumer_directives:strip_image_tags_for_display",
        &[],
        |call| Some(without_images(call.get("text")?).into()),
    ),
    Rule::plain(
        "gateway.stream_consumer_directives:has_pending_media_directive",
        &[],
        |call| Some(may_become_file(&call.get::<String>("cleaned")?).into()),
    ),
    Rule::plain(
        "gateway.platforms.base:BasePlatformAdapter.extract_images",
        &[],
        |call| {
            let (images, rest) = take_images(call.get("content")?);
            let items: Vec<_> = images.into_iter().map(|items| Tuple { items }).collect();
            Answer::of(&Tuple {
                items: (items, rest),
            })
        },
    ),
];

/// The address and the text of each image.
fn images(text: &str) -> Vec<(String, String)> {
    let part = |found: &Captures<'_>, number| group(found, number).unwrap_or_default().to_owned();
    let markdown = MARKDOWN_IMAGE.all(text).filter_map(|found| {
        let address = part(&found, 2);
        let lower = address.to_lowercase();
        let is_image = IMAGE_ADDRESSES.iter().any(|sign| lower.contains(sign));
        is_image.then(|| (address, part(&found, 1)))
    });
    let html = HTML_IMAGE.all(text);
    markdown
        .chain(html.map(|found| (part(&found, 1), String::new())))
        .collect()
}

fn remove(text: &str, tags: &Pattern, address: usize, images: &HashSet<&str>) -> String {
    tags.replace(text, |found| {
        let is_image = group(found, address).is_some_and(|address| images.contains(address));
        let all = if is_image { None } else { group(found, 0) };
        all.unwrap_or_default().to_owned()
    })
}

/// The images, and the text without their tags.
pub(super) fn take_images(text: String) -> (Vec<(String, String)>, String) {
    static EMPTY_LINES: Pattern = Pattern::new(r"\n{3,}", "");
    let images = images(&text);
    if images.is_empty() {
        return (images, text);
    }
    let addresses = images.iter().map(|(address, _)| address.as_str()).collect();
    let text = remove(&text, &MARKDOWN_IMAGE, 2, &addresses);
    let text = remove(&text, &HTML_IMAGE, 1, &addresses);
    let text = EMPTY_LINES.replace(&text, |_| "\n\n".to_owned());
    (images, strip(&text).to_owned())
}

/// The text without the tags of images. The rest stays as it is, because the chat already shows a part of it.
pub(super) fn without_images(text: String) -> String {
    if !text.contains("![") && !text.contains("<img") {
        return text;
    }
    let images = images(&text);
    if images.is_empty() {
        return text;
    }
    let addresses = images.iter().map(|(address, _)| address.as_str()).collect();
    let text = remove(&text, &MARKDOWN_IMAGE_LINE, 2, &addresses);
    remove(&text, &HTML_IMAGE_LINE, 1, &addresses)
}

/// Whether the end of the text can still become the name of a file.
pub(super) fn may_become_file(text: &str) -> bool {
    let line = text.rsplit('\n').next().unwrap_or_default();
    let is_flag = |place: std::ops::Range<usize>| {
        let start = &line[place];
        FLAGS.iter().any(|flag| flag.starts_with(start))
    };
    MEDIA.is_in(line) || IMAGE.is_in(text) || FLAG.find(line).is_some_and(is_flag)
}
