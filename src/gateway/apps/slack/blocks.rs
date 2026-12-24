//! Reading the blocks of a message of Slack ("Block Kit"): the text that a person sees, the mentions and the links.
//!
//! `None` means that a part does not have the form that Slack sends. Then Python reads it, and fails as in Hermes.

use std::collections::HashSet;

use serde_json::{Map, Value};

use super::forwards::{is_forward, sections};
use crate::gateway::{
    apps::text::{elide, length, strip_end},
    commands::loose::{Items, dict},
    pattern::{Captures, Pattern, group},
    python::{first_letters, is_true, repr, str_of, strip, words, write_pretty_json},
    rules::{Answer, Rule},
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.slack.adapter:_collect_slack_block_mentions",
        &[],
        |call| Some(mentions(&call.get::<Value>("blocks")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_slack_mention_detection_text",
        &[],
        |call| text_for_mentions(&call.get("event")?).map(Answer::from),
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_slack_permalink_path",
        &[],
        |call| Some(permalink(&call.get("channel_id")?, &call.get("message_ts")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_slack_str_field",
        &[],
        |call| {
            let element: Value = call.get("el")?;
            let name: String = call.get("name")?;
            Some(field(dict(&element)?, &name).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_render_slack_inline_element",
        &[],
        |call| element(&call.get("el")?).map(Answer::from),
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_render_inline_elements",
        &[],
        |call| line(&call.get::<Vec<Value>>("elements")?).map(Answer::from),
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_extract_text_from_slack_blocks",
        &[],
        |call| text(&call.get("blocks")?).map(Answer::from),
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_collect_slack_table_cell_text",
        &[],
        |call| Some(cell(&call.get("value")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_render_slack_table_block",
        &[],
        |call| {
            let most = call.get::<usize>("max_chars").filter(|most| *most >= 20)?;
            Some(table(&call.get("block")?, most).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_extract_text_from_slack_attachments",
        &[],
        |call| {
            let own = call.get::<Items<String>>("own_ids")?.into_vec();
            text_of_attachments(
                &call.get("attachments")?,
                &own,
                &call.get::<String>("seen_text")?,
            )
            .map(Answer::from)
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_unescape_slack_entities",
        &[],
        |call| Some(unescape(&call.get::<Option<String>>("text")?.unwrap_or_default()).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_normalize_slack_text_for_dedupe",
        &[],
        |call| {
            let text: Option<String> = call.get("text")?;
            Some(plain(&text.unwrap_or_default(), &call.get::<String>("bot_uid")?).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_extract_additional_text_from_slack_blocks",
        &[],
        |call| {
            let known: Option<String> = call.get("primary_text")?;
            more_text(
                &call.get("blocks")?,
                &known.unwrap_or_default(),
                &call.get::<String>("bot_uid")?,
            )
            .map(Answer::from)
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_serialize_slack_blocks_for_agent",
        &[],
        |call| payload(&call.get("blocks")?, call.get("max_chars")?).map(Answer::from),
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_extract_urls_from_slack_blocks",
        &[],
        |call| Some(links(&call.get("blocks")?).into()),
    ),
];

/// The members of a list. A missing one is empty, and another kind of value is none.
fn list(value: Option<&Value>) -> Option<&[Value]> {
    match value {
        None => Some(&[]),
        Some(value) => value.as_array().map(Vec::as_slice),
    }
}

/// The same for `value or []`.
fn list_or_nothing(value: &Value) -> Option<&[Value]> {
    if is_true(value) {
        list(Some(value))
    } else {
        Some(&[])
    }
}

/// The text of a field, or nothing when it is no text.
fn field<'a>(element: &'a Map<String, Value>, name: &str) -> &'a str {
    element
        .get(name)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// The kind of a block. An empty place has none.
fn kind(block: &Value) -> Option<&str> {
    if is_true(block) {
        dict(block).map(|block| field(block, "type"))
    } else {
        Some("")
    }
}

/// The mentions `<@U1>` that a person wrote in the blocks. One in a quote counts as text of another person.
fn mentions(blocks: &Value) -> Vec<String> {
    fn walk(node: &Value, is_quoted: bool, found: &mut Vec<String>) {
        if let Some(items) = node.as_array() {
            for item in items {
                walk(item, is_quoted, found);
            }
        }
        let Some(node) = dict(node) else { return };
        let kind = field(node, "type");
        let is_quoted = is_quoted || kind == "rich_text_quote";
        if kind == "user"
            && !is_quoted
            && let Some(user) = node.get("user_id").filter(|user| is_true(user))
        {
            found.push(format!("<@{}>", str_of(user)));
        }
        for name in ["elements", "element"] {
            if let Some(inner) = node.get(name) {
                walk(inner, is_quoted, found);
            }
        }
    }

    let mut found = Vec::new();
    walk(blocks, false, &mut found);
    found
}

/// The text of a message with the mentions that only its blocks have.
pub(super) fn text_for_mentions(event: &Value) -> Option<String> {
    let event = dict(event)?;
    let flat = match event.get("text") {
        Some(text) if is_true(text) => text.as_str()?,
        _ => "",
    };
    let mut more = event
        .get("blocks")
        .filter(|blocks| is_true(blocks))
        .map_or_default(mentions);
    more.retain(|mention| !flat.contains(mention));
    Some(if more.is_empty() {
        flat.to_owned()
    } else {
        strip(&format!("{}\n{}", strip(flat), more.join(" "))).to_owned()
    })
}

/// The end of the address of a message. The other parts of an address differ from one place to the next.
pub(super) fn permalink(channel: &Value, time: &Value) -> String {
    if !is_true(channel) || !is_true(time) {
        return String::new();
    }
    format!(
        "archives/{}/p{}",
        str_of(channel),
        str_of(time).replace('.', "")
    )
}

/// A part of a line. Slack adds new kinds at any time, so an unknown one shows the text that it has.
fn element(element: &Value) -> Option<String> {
    let element = dict(element)?;
    let part = |name| field(element, name);
    let or = |name, default: &str| element.get(name).map_or_else(|| default.to_owned(), str_of);
    let kind = part("type");
    let shown = match kind {
        "text" => part("text").to_owned(),
        "color" => part("value").to_owned(),
        "channel" => format!("<#{}>", or("channel_id", "")),
        "user" => format!("<@{}>", or("user_id", "")),
        "usergroup" => format!("<!subteam^{}>", or("usergroup_id", "")),
        "team" => format!("<!team^{}>", or("team_id", "")),
        "emoji" => format!(":{}:", or("name", "")),
        "broadcast" => format!("<!{}>", or("range", "here")),
        "date" if !part("fallback").is_empty() => part("fallback").to_owned(),
        _ => {
            let label = Some(part("text"))
                .filter(|text| !text.is_empty())
                .unwrap_or_else(|| part("fallback"));
            let mut address = part("url").to_owned();
            if address.is_empty() && kind == "message_mention" {
                let of = |name| element.get(name).unwrap_or(&Value::Null);
                address = permalink(of("channel_id"), of("message_ts"));
            }
            match (label, address) {
                (label, address) if address.is_empty() => label.to_owned(),
                (label, address) if label.is_empty() || label == address => address,
                (label, address) => format!("{label} ({address})"),
            }
        }
    };
    Some(shown)
}

fn line(elements: &[Value]) -> Option<String> {
    elements.iter().map(element).collect()
}

/// The text of the blocks with its quotes, lists, code and tables. The flat text of a message has no quotes and no
/// tables.
pub(super) fn text(blocks: &Value) -> Option<String> {
    let mut lines = Lines(Vec::new());
    for block in list_or_nothing(blocks)? {
        match kind(block)? {
            "rich_text" => lines.add_all(list(block.get("elements"))?, 0, "")?,
            "table" => lines
                .0
                .extend(Some(table(block, MOST_OF_A_TABLE)).filter(|text| !text.is_empty())),
            _ => {}
        }
    }
    Some(lines.0.join("\n"))
}

struct Lines(Vec<String>);

impl Lines {
    fn add(&mut self, text: &str, quotes: usize, bullet: &str) {
        if strip(text).is_empty() {
            return;
        }
        let quote = if quotes == 0 {
            String::new()
        } else {
            ">".repeat(quotes) + " "
        };
        self.0
            .push(strip_end(&format!("{quote}{bullet}{text}")).to_owned());
    }

    fn add_all(&mut self, elements: &[Value], quotes: usize, bullet: &str) -> Option<()> {
        for element in elements {
            let parts = || list(dict(element)?.get("elements"));
            match field(dict(element)?, "type") {
                "rich_text_section" => self.add(&line(parts()?)?, quotes, bullet),
                "rich_text_quote" => self.add_all(parts()?, quotes + 1, "")?,
                "rich_text_list" => {
                    for (index, item) in parts()?.iter().enumerate() {
                        let number = format!("{}. ", index + 1);
                        let bullet = if element["style"] == "bullet" {
                            "• "
                        } else {
                            &number
                        };
                        self.add_all(std::slice::from_ref(item), quotes, bullet)?;
                    }
                }
                "rich_text_preformatted" => {
                    let mut code = Vec::new();
                    for part in parts()? {
                        let inner = dict(part)?;
                        code.push(if field(inner, "type") == "rich_text_section" {
                            line(list(inner.get("elements"))?)?
                        } else {
                            line(std::slice::from_ref(part))?
                        });
                    }
                    code.retain(|line| !line.is_empty());
                    if !code.is_empty() {
                        let language = element.get("language").map_or_else(String::new, str_of);
                        let code = format!("```{language}\n{}\n```", code.join("\n"));
                        self.add(&code, quotes, bullet);
                    }
                }
                _ => self.add(&line(std::slice::from_ref(element))?, quotes, bullet),
            }
        }
        Some(())
    }
}

/// A person can paste a very long table. The most letters of one.
const MOST_OF_A_TABLE: usize = 20_000;
pub(super) const MOST_IN_A_PAYLOAD: usize = 6000;

/// All texts in a cell of a table. Their depth depends on the form of the cell.
fn cell(value: &Value) -> String {
    fn walk<'a>(node: &'a Value, found: &mut Vec<&'a str>) {
        if let Some(items) = node.as_array() {
            for item in items {
                walk(item, found);
            }
        } else if let Some(node) = node.as_object() {
            found.extend(node.get("text").and_then(Value::as_str));
            node.values().for_each(|inner| walk(inner, found));
        }
    }

    let mut found = Vec::new();
    walk(value, &mut found);
    found.retain(|text| !text.is_empty());
    strip(&found.join(" ")).to_owned()
}

/// A table that a person pasted, with one line for each row.
fn table(block: &Value, most: usize) -> String {
    let rows = block
        .get("rows")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    let rows = rows.filter_map(Value::as_array).map(|row| {
        let cells: Vec<_> = row.iter().map(cell).collect();
        cells.join(" | ")
    });
    let rows: Vec<_> = rows
        .filter(|row| !row.trim_matches([' ', '|']).is_empty())
        .collect();
    let text = rows.join("\n");
    if length(&text) <= most {
        return text;
    }
    format!(
        "{}\n[table truncated]",
        strip_end(first_letters(&text, most - 20))
    )
}

/// The text of the older attachments. Programs that send alarms put their whole text there.
pub(super) fn text_of_attachments(
    attachments: &Value,
    own: &[String],
    seen: &str,
) -> Option<String> {
    let attachments = list_or_nothing(attachments)?;
    if attachments.is_empty() {
        return Some(String::new());
    }
    let mut lines = sections(attachments, own, seen, &mut |block| {
        text(&Value::Array(vec![block.clone()]))
    })?;
    for attachment in attachments {
        let Some(fields) = dict(attachment) else {
            continue;
        };
        if fields.get("is_msg_unfurl").is_some_and(is_true) || is_forward(attachment) {
            continue;
        }
        let texts = |of: &Map<String, Value>, names: &[&str]| -> Vec<String> {
            let texts = names.iter().filter_map(|name| of.get(*name));
            texts.filter(|text| is_true(text)).map(str_of).collect()
        };
        let mut own = texts(fields, &["pretext", "title", "text"]);
        for entry in list_or_nothing(fields.get("fields").unwrap_or(&Value::Null))? {
            own.extend(
                dict(entry)
                    .map(|entry| texts(entry, &["title", "value"]))
                    .into_iter()
                    .flatten(),
            );
        }
        own.extend(
            fields
                .get("blocks")
                .map_or(Some(String::new()), text)
                .filter(|text| !text.is_empty()),
        );
        if own.is_empty() {
            own = texts(fields, &["fallback"]);
        }
        lines.extend(own);
    }
    lines.retain(|line| !line.is_empty());
    Some(strip(&lines.join("\n")).to_owned())
}

/// `<scheme:target|label>`, for any scheme.
static LINK: Pattern = Pattern::new(r"<([a-zA-Z][a-zA-Z0-9+.\-]*:[^>|]+)(?:\|([^>]+))?>", "");
/// The label of a mention. The flat text has it, and the blocks do not.
static LABEL: Pattern = Pattern::new(r"<([@#!][^>|]*)\|[^>]*>", "");
static FENCED: Pattern = Pattern::new(r"(?<!`)\n*```[ \t]*\n?(.*?)\n?[ \t]*```\n*(?!`)", "s");
static CODE: Pattern = Pattern::new(r"`([^`\n]+)`", "");
static DATE: Pattern = Pattern::new(r"<!date\^([^>|]*)(?:\|([^>]*))?>", "");
/// The address of a message. Its end is the form of [`permalink`].
static PERMALINK: Pattern = Pattern::new(
    r"https?://[^\s/]+/(archives/[A-Za-z0-9]+/p\d+)(?:\?[^\s)]*)?",
    "",
);
static STYLE: Pattern = Pattern::new(r"([*_~])([^\n]+?)\1", "");
static ENTITY: Pattern = Pattern::new(r"&(amp|lt|gt);", "");

/// The text without the signs `&amp;`, `&lt;` and `&gt;`, which Slack writes only in the flat text.
pub(super) fn unescape(text: &str) -> String {
    ENTITY.replace(text, |found| {
        let sign = match group(found, 1) {
            Some("amp") => "&",
            Some("lt") => "<",
            _ => ">",
        };
        sign.to_owned()
    })
}

fn first(found: &Captures<'_>) -> String {
    group(found, 1).unwrap_or_default().to_owned()
}

/// The words of a text without its form. So the flat text and the blocks of one message are equal.
fn plain(text: &str, bot: &str) -> String {
    let text = LINK.replace(&unescape(text), |found| {
        let address = first(found);
        match group(found, 2) {
            Some(label) if label != address => format!("{label} ({address})"),
            _ => address,
        }
    });
    let text = DATE.replace(&text, |found| match group(found, 2) {
        Some(shown) if !shown.is_empty() => shown.to_owned(),
        // `ts^format^url`
        _ => first(found)
            .split('^')
            .nth(2)
            .unwrap_or_default()
            .to_owned(),
    });
    let text = PERMALINK.replace(&text, first);
    let mut text = LABEL.replace(&text, |found| format!("<{}>", first(found)));
    if !bot.is_empty() {
        text = text.replace(&format!("<@{bot}>"), "");
    }
    text = CODE.replace(&FENCED.replace(&text, first), first);
    loop {
        let next = STYLE.replace(&text, |found| {
            group(found, 2).unwrap_or_default().to_owned()
        });
        if next == text {
            break;
        }
        text = next;
    }
    words(&text).collect::<Vec<_>>().join(" ")
}

/// The text of the blocks that the flat text does not have, such as a quote or a table.
pub(super) fn more_text(blocks: &Value, known: &str, bot: &str) -> Option<String> {
    let flat = plain(known, bot);
    let code: HashSet<_> = FENCED
        .all(known)
        .map(|found| plain(&found[0], bot))
        .collect();
    let mut parts = Vec::new();
    for block in list_or_nothing(blocks)? {
        match kind(block)? {
            "table" => {
                parts.extend(Some(table(block, MOST_OF_A_TABLE)).filter(|text| !text.is_empty()));
            }
            "rich_text" => {
                for element in list(block.get("elements"))? {
                    let mut lines = Lines(Vec::new());
                    lines.add_all(std::slice::from_ref(element), 0, "")?;
                    let shown = lines.0.join("\n");
                    let shown = strip(&shown);
                    let words = plain(shown, bot);
                    let is_known = if element["type"] == "rich_text_preformatted" {
                        code.contains(&words)
                    } else {
                        flat.contains(&words)
                    };
                    if !shown.is_empty() && (words.is_empty() || !is_known) {
                        parts.push(shown.to_owned());
                    }
                }
            }
            _ => {}
        }
    }
    Some(parts.join("\n"))
}

/// The blocks that are no text, as short JSON for the agent. Addresses are not in it, see [`links`].
pub(super) fn payload(blocks: &Value, most: usize) -> Option<String> {
    const SIMPLE: &[&str] = &[
        "type",
        "block_id",
        "action_id",
        "style",
        "dispatch_action",
        "optional",
        "multiple",
        "emoji",
    ];
    const INNER: &[&str] = &[
        "text",
        "title",
        "description",
        "label",
        "placeholder",
        "accessory",
        "fields",
        "elements",
        "options",
        "option_groups",
        "confirm",
        "submit",
        "close",
        "hint",
    ];

    fn is_nothing(value: &Value) -> bool {
        match value {
            Value::Null => true,
            Value::String(text) => text.is_empty(),
            Value::Array(items) => items.is_empty(),
            Value::Object(pairs) => pairs.is_empty(),
            _ => false,
        }
    }

    fn clean(value: &Value) -> Option<Value> {
        Some(match value {
            Value::Array(items) => {
                let items: Option<Vec<_>> = items.iter().map(clean).collect();
                Value::Array(
                    items?
                        .into_iter()
                        .filter(|item| !is_nothing(item))
                        .collect(),
                )
            }
            Value::Object(_) => {
                let mut kept = Map::new();
                for (name, value) in dict(value)? {
                    if SIMPLE.contains(&name.as_str()) {
                        kept.insert(name.clone(), value.clone());
                    } else if INNER.contains(&name.as_str()) {
                        let value = clean(value)?;
                        if !is_nothing(&value) {
                            kept.insert(name.clone(), value);
                        }
                    }
                }
                Value::Object(kept)
            }
            value => value.clone(),
        })
    }

    let mut others = Vec::new();
    for block in list_or_nothing(blocks)? {
        if !["rich_text", "table"].contains(&kind(block)?) {
            others.push(block.clone());
        }
    }
    if others.is_empty() {
        return Some(String::new());
    }
    let others = Value::Array(others);
    let mut shown = Vec::new();
    let is_written = write_pretty_json(&mut shown, &clean(&others)?).is_ok();
    let shown = String::from_utf8(shown)
        .ok()
        .filter(|_| is_written)
        .unwrap_or_else(|| repr(&others));
    let shown = elide(&shown, most);
    Some(format!(
        "[Slack Block Kit payload for this message]\n```json\n{shown}\n```"
    ))
}

/// The addresses in the blocks, each one time.
pub(super) fn links(blocks: &Value) -> Vec<String> {
    fn walk(node: &Value, found: &mut Vec<String>) {
        if let Some(items) = node.as_array() {
            for item in items {
                walk(item, found);
            }
        } else if let Some(node) = node.as_object() {
            for name in ["url", "image_url", "external_url"] {
                let address = node.get(name).and_then(Value::as_str);
                let address = address.filter(|address| {
                    ["http://", "https://"]
                        .iter()
                        .any(|start| address.starts_with(start))
                });
                if let Some(address) =
                    address.filter(|address| !found.iter().any(|known| known == address))
                {
                    found.push(address.to_owned());
                }
            }
            node.values().for_each(|inner| walk(inner, found));
        }
    }

    let mut found = Vec::new();
    walk(blocks, &mut found);
    found
}
