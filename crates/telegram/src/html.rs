//! `Message.text_html`: the text of a message with its marks, such as bold words, as HTML.
//!
//! `teloxide` 0.17 can do this too, but it writes other tags than the Python library for a spoiler and for a program with
//! the name of its language, and it leaves quotes as they are.

use html_escape::encode_quoted_attribute;
use serde_json::{Map, Value};

/// A marked part of a text. Telegram counts in UTF-16.
struct Mark<'a> {
    kind: &'a str,
    start: usize,
    end: usize,
    data: &'a Map<String, Value>,
}

impl<'a> Mark<'a> {
    fn new(data: &'a Value) -> Option<Self> {
        let data = data.as_object()?;
        let number = |name| usize::try_from(data.get(name)?.as_u64()?).ok();
        let start = number("offset")?;
        Some(Self {
            kind: data.get("type")?.as_str()?,
            start,
            end: start.checked_add(number("length")?)?,
            data,
        })
    }

    fn is_same(&self, other: &Self) -> bool {
        (self.kind, self.start, self.end) == (other.kind, other.start, other.end)
    }

    fn holds(&self, other: &Self) -> bool {
        other.start >= self.start && other.end <= self.end && !self.is_same(other)
    }

    /// The tags around the text of this mark.
    fn tags(&self, text: &str) -> String {
        let own = |name| match self.data.get(name) {
            Some(Value::String(text)) => text.clone(),
            Some(other) if !other.is_null() => other.to_string(),
            _ => String::new(),
        };
        let around = |tag: &str| format!("<{tag}>{text}</{tag}>");
        match self.kind {
            "text_link" => format!(r#"<a href="{}">{text}</a>"#, own("url")),
            "text_mention"
                if let Some(id) = self.data.get("user").and_then(|user| user.get("id")) =>
            {
                format!(r#"<a href="tg://user?id={id}">{text}</a>"#)
            }
            "blockquote" => around("blockquote"),
            "expandable_blockquote" => format!("<blockquote expandable>{text}</blockquote>"),
            "bold" => around("b"),
            "italic" => around("i"),
            "code" => around("code"),
            "pre" => match &*own("language") {
                "" => around("pre"),
                name => format!(r#"<pre><code class="{name}">{text}</code></pre>"#),
            },
            "underline" => around("u"),
            "strikethrough" => around("s"),
            "spoiler" => format!(r#"<span class="tg-spoiler">{text}</span>"#),
            "custom_emoji" => {
                let id = own("custom_emoji_id");
                format!(r#"<tg-emoji emoji-id="{id}">{text}</tg-emoji>"#)
            }
            "date_time" => {
                let form = match &*own("date_time_format") {
                    "" => String::new(),
                    form => format!(r#" format="{form}""#),
                };
                format!(
                    r#"<tg-time unix="{}"{form}>{text}</tg-time>"#,
                    own("unix_time")
                )
            }
            _ => text.to_owned(),
        }
    }
}

/// The text with its marks as HTML.
pub fn with_tags(text: &str, marks: &[Value]) -> String {
    let text: Vec<u16> = text.encode_utf16().collect();
    let mut marks: Vec<_> = marks.iter().filter_map(Mark::new).collect();
    marks.sort_by_key(|mark| mark.start);
    part(&text, 0, text.len(), &marks.iter().collect::<Vec<_>>())
}

/// The part of the text from `start` to `end`. All `marks` are in it.
fn part(text: &[u16], start: usize, end: usize, marks: &[&Mark<'_>]) -> String {
    let plain = |start: usize, end: usize| {
        let units = text.get(start..end.min(text.len())).unwrap_or_default();
        encode_quoted_attribute(&String::from_utf16_lossy(units)).into_owned()
    };
    let mut result = String::new();
    let mut place = start;
    let mut done: Vec<&Mark<'_>> = Vec::new();
    for mark in marks {
        if done.iter().any(|one| one.is_same(mark)) {
            continue;
        }
        let inside = marks.iter().copied().filter(|other| mark.holds(other));
        let inside: Vec<_> = inside.collect();
        result += &plain(place, mark.start);
        result += &mark.tags(&part(text, mark.start, mark.end, &inside));
        place = mark.end;
        done.push(mark);
        done.extend(inside);
    }
    result + &plain(place, end)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The expected texts are from `python-telegram-bot`.
    #[test]
    fn marks_become_tags() {
        let mark = |kind: &str, offset: u32, length: u32| json!({"type": kind, "offset": offset, "length": length});
        let marks = [
            mark("bold", 3, 6),
            mark("italic", 3, 6),
            mark("code", 5, 2),
            json!({"type": "pre", "offset": 10, "length": 5, "language": "sh"}),
            json!({"type": "text_link", "offset": 16, "length": 4, "url": "https://a.b/?c&d"}),
        ];
        assert_eq!(
            with_tags("\u{1f600} <\"a'b&> l'<s> link end", &marks),
            EXPECTED
        );
        assert_eq!(with_tags("a > b", &[]), "a &gt; b");
    }

    const EXPECTED: &str = r#"😀 <b><i>&lt;&quot;<code>a&#x27;</code>b&amp;</i></b>&gt;<pre><code class="sh"> l&#x27;&lt;s</code></pre>&gt;<a href="https://a.b/?c&d"> lin</a>k end"#;
}
