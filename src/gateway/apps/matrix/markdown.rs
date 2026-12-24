//! A text of the agent as a message of Matrix: its plain text, its HTML, and its place in a thread.

use serde_json::{Map, Value, json};

use super::{HERE, html, mentions, words::size_of};
use crate::gateway::{
    apps::text::escape_html,
    commands::{
        function,
        step::{Step, is_a},
    },
    pattern::{Pattern, group},
    python::{is_true, str_of, strip},
    rules::{Rule, live::Live},
};

/// The most bytes for the content of an event. The server adds more to it, and it refuses an event of 65,536 bytes.
pub(super) const MOST_BYTES: usize = 45_000;

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._markdown_to_html",
        |call| {
            let text: Option<String> = call.get("text")?;
            html_of(&Live::argument(&call, "self"), &text.unwrap_or_default()).await
        }
    ),
    Rule::plain(
        "plugins.platforms.matrix.adapter:MatrixAdapter._sanitize_link_url",
        &[],
        |call| Some(address(&call.get::<String>("url")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.matrix.adapter:MatrixAdapter._markdown_to_html_fallback",
        &[],
        |call| Some(simple_html(&call.get::<String>("text")?).into()),
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._build_text_message_content",
        |call| {
            let (text, kind): (String, String) = (call.get("text")?, call.get("msgtype")?);
            message(&Live::argument(&call, "self"), &text, &kind)
                .await
                .map(Value::Object)
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._apply_relation_metadata",
        |call| {
            let (answered, metadata): (Value, Value) =
                (call.get("reply_to")?, call.get("metadata")?);
            let content = Live::argument(&call, "msg_content");
            async {
                let mut own = Map::new();
                let relation = content.make("get", ["m.relates_to"]).await?;
                if let Some(relation) = relation {
                    own.insert("m.relates_to".to_owned(), relation.field("").await?);
                }
                relate(&mut own, &answered, &metadata);
                if let Some(relation) = own.get("m.relates_to") {
                    content.put("", "m.relates_to", relation).await?;
                }
                Step::Ok(Value::Null)
            }
            .await
        }
    ),
    Rule::plain(
        "plugins.platforms.matrix.adapter:MatrixAdapter.format_message",
        &[],
        |call| Some(without_pictures(&call.get::<String>("content")?).into()),
    ),
    function!(
        "plugins.platforms.matrix.adapter:_standalone_payloads",
        |call| {
            payloads(&Live::name(
                &call,
                "plugins.platforms.matrix.adapter:BasePlatformAdapter",
            ))
            .await
        }
    ),
];

/// The text with only the address of each picture, because the bot sends the pictures as files.
pub(super) fn without_pictures(text: &str) -> String {
    static PICTURE: Pattern = Pattern::new(r"!\[([^\]]*)\]\(([^)]+)\)", "");
    PICTURE.replace(text, |found| found[2].to_owned())
}

/// The content of a message with a text.
pub(super) async fn message(me: &Live<'_>, text: &str, kind: &str) -> Step<Map<String, Value>> {
    let mut content = Map::new();
    content.insert("msgtype".to_owned(), kind.into());
    content.insert("body".to_owned(), text.into());
    let mut named = Map::new();
    let people = mentions::people(text);
    if !people.is_empty() {
        named.insert("user_ids".to_owned(), people.into());
    }
    if mentions::names_the_room(text) && me.field("_allow_room_mentions").await? {
        named.insert("room".to_owned(), true.into());
    }
    if !named.is_empty() {
        content.insert("m.mentions".to_owned(), named.into());
    }
    let html = html_of(me, &mentions::with_links(text)).await?;
    if !html.is_empty() && html != text {
        let mut with_html = content.clone();
        with_html.insert("format".to_owned(), "org.matrix.custom.html".into());
        with_html.insert("formatted_body".to_owned(), html.into());
        // A text with many signs can be too large as HTML. Then it goes without it.
        if fits(&with_html) {
            return Ok(with_html);
        }
    }
    Ok(content)
}

pub(super) fn bytes(content: &Map<String, Value>) -> usize {
    size_of(&Value::Object(content.clone())).unwrap_or(usize::MAX)
}

pub(super) fn fits(content: &Map<String, Value>) -> bool {
    bytes(content) <= MOST_BYTES
}

/// Says in a message which message it answers and in which thread it is.
pub(super) fn relate(content: &mut Map<String, Value>, answered: &Value, metadata: &Value) {
    let thread = metadata
        .get("thread_id")
        .filter(|thread| is_true(thread))
        .map_or_default(str_of);
    if is_true(answered) {
        let relation = json!({"m.in_reply_to": {"event_id": answered}});
        content.insert("m.relates_to".to_owned(), relation);
    }
    if thread.is_empty() {
        return;
    }
    let mut relation = match content.get("m.relates_to") {
        Some(Value::Object(relation)) => relation.clone(),
        _ => Map::new(),
    };
    relation.insert("rel_type".to_owned(), "m.thread".into());
    relation.insert("event_id".to_owned(), thread.as_str().into());
    relation.insert("is_falling_back".to_owned(), true.into());
    if !relation.contains_key("m.in_reply_to") {
        // A program without threads shows this message as an answer.
        relation.insert("m.in_reply_to".to_owned(), json!({"event_id": thread}));
    }
    content.insert("m.relates_to".to_owned(), relation.into());
}

/// The HTML of a text in Markdown. Without the library `markdown`, simple rules make it.
async fn html_of(me: &Live<'_>, text: &str) -> Step<String> {
    let (text, formulas) = html::without_formulas(&html::without_scripts(text));
    let named = json!({"extensions": ["fenced_code", "tables", "nl2br", "sane_lists"]});
    let made = match me
        .other("markdown:Markdown")
        .part_of_named("", (), named)
        .await
    {
        Ok(library) => {
            let parts = library.part("preprocessors").await?;
            if parts.call("__contains__", ["html_block"]).await? {
                parts
                    .call::<serde::de::IgnoredAny>("deregister", ["html_block"])
                    .await?;
            }
            let html: String = library.call("convert", [&text]).await?;
            if html.matches("<p>").count() == 1 {
                html.replace("<p>", "").replace("</p>", "")
            } else {
                html
            }
        }
        Err(error) if is_a(me, &error, &["builtins:ImportError"]).await? => simple_html(&text),
        Err(error) => return Err(error),
    };
    me.function(
        &format!("{HERE}_sanitize_matrix_html"),
        (made, html::listed(&formulas)),
    )
    .await
}

/// An address for a link. One that runs a script is empty.
fn address(address: &str) -> String {
    let address = strip(address);
    if let Some((scheme, _)) = address.split_once(':')
        && ["javascript", "data", "vbscript"].contains(&strip(&scheme.to_lowercase()))
    {
        return String::new();
    }
    address.replace('"', "&quot;")
}

/// The HTML of a text in Markdown by simple rules.
fn simple_html(text: &str) -> String {
    static CODE: Pattern = Pattern::new(r"```(\w*)\n(.*?)```", "s");
    static WORDS: Pattern = Pattern::new(r"`([^`\n]+)`", "");
    static LINK: Pattern = Pattern::new(r"\[([^\]]+)\]\(([^)]+)\)", "");
    static KEPT: Pattern = Pattern::new("\0PROTECTED\\d+\0", "");
    let mut kept: Vec<String> = Vec::new();
    let mut keep = |part: String| {
        kept.push(part);
        format!("\0PROTECTED{}\0", kept.len() - 1)
    };
    let text = CODE.replace(text, |found| {
        let code = escape_html(&found[2]);
        keep(match &found[1] {
            "" => format!("<pre><code>{code}</code></pre>"),
            language => format!(
                "<pre><code class=\"language-{}\">{code}</code></pre>",
                escape_html(language)
            ),
        })
    });
    let text = WORDS.replace(&text, |found| {
        keep(format!("<code>{}</code>", escape_html(&found[1])))
    });
    let text = LINK.replace(&text, |found| {
        let (name, target) = (escape_html(&found[1]), address(&found[2]));
        keep(format!("<a href=\"{target}\">{name}</a>"))
    });
    let (mut plain, mut done) = (String::with_capacity(text.len()), 0);
    for found in KEPT.all(&text) {
        let place = crate::gateway::pattern::place(&found);
        plain += &escape_html(&text[done..place.start]);
        plain += &found[0];
        done = place.end;
    }
    plain += &escape_html(&text[done..]);
    let mut html = with_breaks(&styled(&blocks(&plain)));
    for (index, part) in kept.iter().enumerate() {
        html = html.replace(&format!("\0PROTECTED{index}\0"), part);
    }
    html
}

/// Titles, lines, quotes and lists.
fn blocks(text: &str) -> String {
    static RULE: Pattern = Pattern::new(r"^[\s]*([-*_])\s*\1\s*\1[\s\-*_]*$", "");
    static TITLE: Pattern = Pattern::new(r"^(#{1,6})\s+(.+)$", "");
    static POINT: Pattern = Pattern::new(r"^[\s]*[-*+]\s+(.+)$", "");
    static NUMBER: Pattern = Pattern::new(r"^[\s]*\d+[.)]\s+(.+)$", "");
    let quote = |line: &str| -> Option<String> {
        match line {
            "&gt;" | ">" => Some(String::new()),
            line => line
                .strip_prefix("&gt; ")
                .or_else(|| line.strip_prefix("> "))
                .map(str::to_owned),
        }
    };
    let entry = |pattern: &Pattern, line: &str| {
        let found = pattern.fits_at(line, 0)?;
        group(&found, 1).map(|entry| format!("<li>{entry}</li>"))
    };
    let mut result: Vec<String> = Vec::new();
    let mut lines = text.split('\n').peekable();
    while let Some(line) = lines.next() {
        if RULE.fits_at(line, 0).is_some() {
            result.push("<hr>".to_owned());
        } else if let Some(found) = TITLE.fits_at(line, 0) {
            let level = found[1].len();
            result.push(format!("<h{level}>{}</h{level}>", strip(&found[2])));
        } else if let Some(first) = quote(line) {
            let mut quoted = vec![first];
            while let Some(next) = lines.peek().and_then(|line| quote(line)) {
                quoted.push(next);
                lines.next();
            }
            result.push(format!("<blockquote>{}</blockquote>", quoted.join("<br>")));
        } else {
            let list = [(&POINT, "ul"), (&NUMBER, "ol")]
                .into_iter()
                .find_map(|(pattern, tag)| Some((pattern, tag, entry(pattern, line)?)));
            let Some((pattern, tag, mut entries)) = list else {
                result.push(line.to_owned());
                continue;
            };
            while let Some(next) = lines.peek().and_then(|line| entry(pattern, line)) {
                entries += &next;
                lines.next();
            }
            result.push(format!("<{tag}>{entries}</{tag}>"));
        }
    }
    result.join("\n")
}

/// Bold, italic and deleted words.
fn styled(text: &str) -> String {
    static STYLES: [(Pattern, &str); 5] = [
        (Pattern::new(r"\*\*(.+?)\*\*", "s"), "strong"),
        (Pattern::new(r"__(.+?)__", "s"), "strong"),
        (Pattern::new(r"\*(.+?)\*", "s"), "em"),
        (Pattern::new(r"(?<!\w)_(.+?)_(?!\w)", "s"), "em"),
        (Pattern::new(r"~~(.+?)~~", "s"), "del"),
    ];
    let mut text = text.to_owned();
    for (pattern, tag) in &STYLES {
        text = pattern.replace(&text, |found| format!("<{tag}>{}</{tag}>", &found[1]));
    }
    text
}

/// The line breaks of the text, without those beside a block.
fn with_breaks(text: &str) -> String {
    static BEFORE: Pattern = Pattern::new(r"<br>\n(</?(?:pre|blockquote|h[1-6]|ul|ol|li|hr))", "");
    static AFTER: Pattern = Pattern::new(r"(</(?:pre|blockquote|h[1-6]|ul|ol|li)>)<br>", "");
    let text = text.replace('\n', "<br>\n");
    let text = BEFORE.replace(&text, |found| format!("\n{}", &found[1]));
    AFTER.replace(&text, |found| found[1].to_owned())
}

/// The messages for a text that Hermes sends without a running bot, for example of a timed job.
async fn payloads(base: &Live<'_>) -> Step<Value> {
    static TITLE: Pattern = Pattern::new(r"<h[1-6]>(.*?)</h[1-6]>", "");
    let args = (
        base.given("message"),
        base.other(&format!("{HERE}MATRIX_MAX_MESSAGE_LENGTH_CEILING")),
        base.other(&format!("{HERE}_utf8_len")),
    );
    let chunks: Vec<String> = base.call("truncate_message", args).await?;
    let library = match base.other("markdown:markdown").part("").await {
        Ok(library) => Some(library),
        Err(error) if is_a(base, &error, &["builtins:ImportError"]).await? => None,
        Err(error) => return Err(error),
    };
    let mut all: Vec<Value> = Vec::new();
    for chunk in chunks {
        let mut content = Map::new();
        content.insert("msgtype".to_owned(), "m.text".into());
        content.insert("body".to_owned(), chunk.as_str().into());
        if let Some(library) = &library {
            let (text, formulas) = html::without_formulas(&chunk);
            let named = json!({"extensions": ["fenced_code", "tables"]});
            let made: String = library.call_named("", [text], named).await?;
            let made = TITLE.replace(&made, |found| format!("<strong>{}</strong>", &found[1]));
            let args = (made, html::listed(&formulas));
            let made: String = base
                .function(&format!("{HERE}_sanitize_matrix_html"), args)
                .await?;
            let mut with_html = content.clone();
            with_html.insert("format".to_owned(), "org.matrix.custom.html".into());
            with_html.insert("formatted_body".to_owned(), made.into());
            if fits(&with_html) {
                content = with_html;
            }
        }
        all.push(content.into());
    }
    Ok(all.into())
}

#[cfg(test)]
mod tests {
    use serde_json::{Map, json};

    use super::{relate, simple_html, without_pictures};

    /// The results come from `MatrixAdapter._markdown_to_html_fallback` of Hermes with the same texts.
    #[test]
    fn simple_rules_make_html() {
        for (text, html) in [
            (
                "**a** and *b* and _c_ ~~d~~",
                "<strong>a</strong> and <em>b</em> and <em>c</em> <del>d</del>",
            ),
            (
                "# One\ntext\n- a\n- b\n1. c",
                "<h1>One</h1>\ntext\n<ul><li>a</li><li>b</li></ul>\n<ol><li>c</li></ol>",
            ),
            (
                "> a\n>\n> b\n***\nc",
                "<blockquote>a<br><br>b</blockquote>\n<hr><br>\nc",
            ),
            (
                "```py\na<b\n```",
                "<pre><code class=\"language-py\">a&lt;b\n</code></pre>",
            ),
            (
                "[x](javascript:a) [y](https://e.org) `<i>`",
                "<a href=\"\">x</a> <a href=\"https://e.org\">y</a> <code>&lt;i&gt;</code>",
            ),
        ] {
            assert_eq!(simple_html(text), html, "{text}");
        }
    }

    #[test]
    fn a_message_in_a_thread_answers_the_thread() {
        let mut content = Map::new();
        relate(&mut content, &json!(null), &json!({"thread_id": "$1"}));
        assert_eq!(
            content["m.relates_to"],
            json!({
                "rel_type": "m.thread", "event_id": "$1", "is_falling_back": true,
                "m.in_reply_to": {"event_id": "$1"},
            })
        );
        let mut content = Map::new();
        relate(&mut content, &json!("$2"), &json!(null));
        assert_eq!(
            content["m.relates_to"],
            json!({"m.in_reply_to": {"event_id": "$2"}})
        );
        assert_eq!(without_pictures("a ![b](c) d"), "a c d");
    }
}
