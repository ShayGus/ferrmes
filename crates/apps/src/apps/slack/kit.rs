//! An answer in Markdown as the blocks of Slack ("Block Kit"), with real lists, tables and titles.
//!
//! It is off by default. A message always has its plain text too, so a text that does not fit into blocks has none.

use serde_json::{Map, Value, json};

use crate::{
    apps::text::{length, strip_end, strip_start},
    commands::{
        function,
        loose::dict,
        step::{Step, each},
    },
    pattern::{Captures, Pattern, group, place},
    python::{first_letters, is_true, strip},
    rules::{Answer, Rule, live::Live, values::Tuple},
};

const MOST_BLOCKS: usize = 50;
const MOST_IN_A_SECTION: usize = 3000;
const MOST_IN_A_TITLE: usize = 150;
const MOST_ROWS: usize = 100;
const MOST_COLUMNS: usize = 20;
const MOST_IN_A_TABLE: usize = 10_000;
/// Python ends a function that calls itself more often, and then the message has no blocks.
const MOST_DEPTH: usize = 900;

pub(super) const RULES: &[Rule] = &[
    function!("plugins.platforms.slack.block_kit:render_blocks", |call| {
        let text: Option<String> = call.get("markdown")?;
        let text = text.unwrap_or_default();
        match Live::optional(&call, "mrkdwn_fn") {
            Some(format) => with_python(&format, &text).await,
            None => Ok(render(&text, &mut str::to_owned)),
        }
        .map(Value::from)
    }),
    Rule::plain(
        "plugins.platforms.slack.block_kit:sanitize_blocks",
        &[],
        |call| {
            let blocks: Option<Vec<Value>> = call.get("blocks")?;
            Some(blocks.and_then(within_limits).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.block_kit:_split_text",
        &[],
        |call| Some(split(&call.get::<String>("text")?, call.get("limit")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.block_kit:_list_block",
        &[],
        |call| {
            let items: Vec<Tuple<(usize, bool, String)>> = call.get("items")?;
            let items = items.into_iter().map(|item| {
                let (depth, is_numbered, text) = item.items;
                Item {
                    depth,
                    is_numbered,
                    text,
                }
            });
            Some(list(&items.collect::<Vec<_>>())?.into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.block_kit:_is_list_line",
        &[],
        |call| Some(is_item(&call.get::<String>("line")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.block_kit:_indent_level",
        &[],
        |call| Some(depth(&call.get::<String>("spaces")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.block_kit:_mention_element",
        &[],
        |call| Some(mention(&call.get::<String>("body")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.block_kit:_inline_elements",
        &[],
        |call| elements(&call.get::<String>("text")?).map(Answer::from),
    ),
    Rule::plain(
        "plugins.platforms.slack.block_kit:_nonempty_elements",
        &[],
        |call| Some(not_empty(call.get("elements")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.block_kit:_header_block",
        &[],
        |call| Some(title(&call.get::<String>("text")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.block_kit:_divider_block",
        &[],
        |_| Some(json!({"type": "divider"}).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.block_kit:_rich_text_block",
        &[],
        |call| Some(rich(&call.get::<String>("kind")?, call.get("children")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.block_kit:_preformatted_block",
        &[],
        |call| Some(code(&call.get::<String>("text")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.block_kit:_quote_block",
        &[],
        |call| quote(&call.get::<Vec<String>>("lines")?).map(Answer::from),
    ),
    Rule::plain(
        "plugins.platforms.slack.block_kit:_section_block",
        &[],
        |call| Some(section(&call.get::<String>("text")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.block_kit:_parse_alignment",
        &[],
        |call| Some(sides(&call.get::<String>("sep_line")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.block_kit:_split_row",
        &[],
        |call| Some(cells(&call.get::<String>("row")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.block_kit:_rich_text_cell",
        &[],
        |call| Some(rich("rich_text_section", elements(&call.get::<String>("text")?)?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.block_kit:_table_block",
        &[],
        |call| {
            let rows: Vec<String> = call.get("rows")?;
            let table = table(
                &rows.iter().map(String::as_str).collect::<Vec<_>>(),
                &call.get::<String>("sep_line")?,
            )?;
            Some(table.into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.block_kit:_render_table",
        &[],
        |call| {
            let rows: Vec<String> = call.get("rows")?;
            Some(plain_table(&rows.iter().map(String::as_str).collect::<Vec<_>>()).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.block_kit:_clamp_text_obj",
        &[],
        |call| {
            let text: Value = call.get("text_obj")?;
            clamped(dict(&text)?, call.get("limit")?).map(|new| Answer::from(new.unwrap_or(text)))
        },
    ),
];

/// Renders with a function of Python for the text of a paragraph. The first round finds the paragraphs.
async fn with_python(format: &Live<'_>, text: &str) -> Step<Option<Vec<Value>>> {
    let mut found = Vec::new();
    render(text, &mut |paragraph| {
        found.push(paragraph.to_owned());
        paragraph.to_owned()
    });
    if found.is_empty() {
        return Ok(render(text, &mut str::to_owned));
    }
    let texts = match each(format, found).await {
        Ok(texts) => texts.field::<Vec<String>>("").await,
        Err(error) => Err(error),
    };
    match texts {
        Ok(texts) => {
            let mut texts = texts.into_iter();
            Ok(render(text, &mut |_| texts.next().unwrap_or_default()))
        }
        Err(error) if error.is_cancel() => Err(error),
        Err(_) => Ok(None),
    }
}

static RULER: Pattern = Pattern::new(r"^\s{0,3}([-*_])(?:\s*\1){2,}\s*$", "");
static TITLE: Pattern = Pattern::new(r"^\s{0,3}(#{1,6})\s+(.+?)\s*#*\s*$", "");
static FENCE: Pattern = Pattern::new(r"^\s*(`{3,}|~{3,})(.*)$", "");
static NUMBERED: Pattern = Pattern::new(r"^(\s*)(\d+)[.)]\s+(.*)$", "");
static BULLET: Pattern = Pattern::new(r"^(\s*)[-*+]\s+(.*)$", "");
static QUOTE: Pattern = Pattern::new(r"^\s{0,3}>\s?(.*)$", "");
static SEPARATOR: Pattern = Pattern::new(r"^\s*\|?\s*:?-{1,}:?\s*(\|\s*:?-{1,}:?\s*)+\|?\s*$", "");

/// The blocks of a text, or nothing when it does not fit. `format` gives the text of a paragraph the form of Slack.
pub(super) fn render(markdown: &str, format: &mut dyn FnMut(&str) -> String) -> Option<Vec<Value>> {
    fn end_paragraph(
        paragraph: &mut Vec<&str>,
        blocks: &mut Vec<Value>,
        format: &mut dyn FnMut(&str) -> String,
    ) {
        let text = std::mem::take(paragraph).join("\n");
        let text = strip(&text);
        if !text.is_empty() {
            blocks.extend(
                split(&format(text), MOST_IN_A_SECTION)
                    .iter()
                    .map(|part| section(part)),
            );
        }
    }

    let markdown = markdown.replace("\r\n", "\n");
    let lines: Vec<_> = markdown.split('\n').collect();
    let (mut blocks, mut paragraph, mut index) = (Vec::new(), Vec::new(), 0);
    while let Some(line) = lines.get(index) {
        let rest = &lines[index..];
        let (block, used) = if strip(line).is_empty() {
            (None, 1)
        } else if let Some(fence) = FENCE.fits_at(line, 0) {
            let marker = group(&fence, 1).unwrap_or_default();
            let is_code = |line: &&&str| !strip_start(line).starts_with(marker);
            let body: Vec<_> = rest[1..].iter().take_while(is_code).copied().collect();
            (Some(code(&body.join("\n"))), body.len() + 2)
        } else if RULER.fits_at(line, 0).is_some() {
            (Some(json!({"type": "divider"})), 1)
        } else if let Some(found) = TITLE.fits_at(line, 0) {
            (title(group(&found, 2).unwrap_or_default()), 1)
        } else if line.contains('|')
            && rest
                .get(1)
                .is_some_and(|next| SEPARATOR.fits_at(next, 0).is_some())
        {
            let more = rest[2..].iter().take_while(|line| line.contains('|'));
            let rows: Vec<_> = std::iter::once(line).chain(more).copied().collect();
            let table = table(&rows, rest[1])?.unwrap_or_else(|| code(&plain_table(&rows)));
            (Some(table), rows.len() + 1)
        } else if QUOTE.fits_at(line, 0).is_some() {
            let quoted = |line: &&str| Some(group(&QUOTE.fits_at(line, 0)?, 1)?.to_owned());
            let quoted: Vec<_> = rest.iter().map_while(quoted).collect();
            (Some(quote(&quoted)?), quoted.len())
        } else if is_item(line) {
            let (items, used) = items(rest);
            (Some(list(&items)?), used)
        } else {
            paragraph.push(*line);
            index += 1;
            continue;
        };
        end_paragraph(&mut paragraph, &mut blocks, format);
        blocks.extend(block);
        index += used;
    }
    end_paragraph(&mut paragraph, &mut blocks, format);
    Some(blocks).filter(|blocks| (1..=MOST_BLOCKS).contains(&blocks.len()))
}

/// Parts of at most `limit` letters. A part ends at the end of a line when it can. When code is cut, each part of it is
/// code.
fn split(text: &str, limit: usize) -> Vec<String> {
    if length(text) <= limit {
        return vec![text.to_owned()];
    }
    let has_code = text.contains("```");
    let most = if has_code {
        limit.saturating_sub(8).max(limit / 2).max(1)
    } else {
        limit
    };
    let (mut parts, mut rest) = (Vec::new(), text);
    while length(rest) > most {
        let first = first_letters(rest, most);
        let cut = first
            .rfind('\n')
            .filter(|cut| *cut > 0)
            .unwrap_or(first.len());
        parts.push(rest[..cut].to_owned());
        rest = rest[cut..].trim_start_matches('\n');
    }
    if !rest.is_empty() {
        parts.push(rest.to_owned());
    }
    if parts.len() > 1 && has_code {
        let mut is_open = false;
        for part in &mut parts {
            if is_open {
                part.insert_str(0, "```\n");
            }
            is_open = part.matches("```").count() % 2 == 1;
            if is_open {
                part.push_str("\n```");
            }
        }
    }
    parts
}

fn section(text: &str) -> Value {
    json!({"type": "section", "text": {"type": "mrkdwn", "text": text}})
}

/// The title has only plain text. One that has only signs of Markdown has no block.
fn title(text: &str) -> Option<Value> {
    let text = text.replace(['*', '_', '~', '`'], "");
    let mut text = strip(&text).to_owned();
    if length(&text) > MOST_IN_A_TITLE {
        text = first_letters(&text, MOST_IN_A_TITLE - 1).to_owned() + "…";
    }
    (!text.is_empty()).then(
        || json!({"type": "header", "text": {"type": "plain_text", "text": text, "emoji": true}}),
    )
}

/// Slack refuses a part without elements or with an empty text, and then the whole message.
fn not_empty(mut elements: Vec<Value>) -> Vec<Value> {
    elements
        .retain(|element| element["type"] != "text" || element.get("text").is_some_and(is_true));
    if elements.is_empty() {
        elements.push(json!({"type": "text", "text": " "}));
    }
    elements
}

fn rich(kind: &str, elements: Vec<Value>) -> Value {
    json!({"type": "rich_text", "elements": [{"type": kind, "elements": not_empty(elements)}]})
}

fn code(text: &str) -> Value {
    rich(
        "rich_text_preformatted",
        vec![json!({"type": "text", "text": text.trim_end_matches('\n')})],
    )
}

fn quote(lines: &[String]) -> Option<Value> {
    let mut all = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if index != 0 {
            all.push(json!({"type": "text", "text": "\n"}));
        }
        all.extend(elements(line)?);
    }
    Some(rich("rich_text_quote", all))
}

struct Item {
    depth: usize,
    is_numbered: bool,
    text: String,
}

fn is_item(line: &str) -> bool {
    BULLET.fits_at(line, 0).is_some() || NUMBERED.fits_at(line, 0).is_some()
}

/// Two spaces or one tab are one level. Slack has five.
fn depth(spaces: &str) -> usize {
    let width: usize = spaces
        .chars()
        .map(|letter| if letter == '\t' { 4 } else { 1 })
        .sum();
    (width / 2).min(5)
}

/// The items of a list that begins at the first line, and the number of its lines. An empty line between two items
/// does not end the list, or Slack would begin each part of it with 1.
fn items(lines: &[&str]) -> (Vec<Item>, usize) {
    let (mut items, mut index) = (Vec::<Item>::new(), 0);
    while let Some(line) = lines.get(index) {
        let of = |found: &Captures<'_>, is_numbered: bool| Item {
            depth: depth(group(found, 1).unwrap_or_default()),
            is_numbered,
            text: group(found, if is_numbered { 3 } else { 2 })
                .unwrap_or_default()
                .to_owned(),
        };
        if let Some(found) = BULLET.fits_at(line, 0) {
            items.push(of(&found, false));
        } else if let Some(found) = NUMBERED.fits_at(line, 0) {
            items.push(of(&found, true));
        } else if strip(line).is_empty() {
            let next = lines[index..]
                .iter()
                .position(|line| !strip(line).is_empty());
            let Some(next) = next.filter(|next| is_item(lines[index + next])) else {
                break;
            };
            index += next;
            continue;
        } else if line.starts_with([' ', '\t'])
            && let Some(last) = items.last_mut()
        {
            last.text.push(' ');
            last.text.push_str(strip(line));
        } else {
            break;
        }
        index += 1;
    }
    (items, index)
}

/// One block for the whole list. Items of the same depth and kind that follow each other are one part of it.
fn list(items: &[Item]) -> Option<Value> {
    let mut parts = Vec::new();
    for run in items.chunk_by(|a, b| (a.depth, a.is_numbered) == (b.depth, b.is_numbered)) {
        let rows = run.iter().map(|item| {
            Some(json!({"type": "rich_text_section", "elements": not_empty(elements(&item.text)?)}))
        });
        parts.push(json!({
            "type": "rich_text_list", "style": if run[0].is_numbered { "ordered" } else { "bullet" },
            "indent": run[0].depth, "elements": rows.collect::<Option<Vec<_>>>()?,
        }));
    }
    Some(json!({"type": "rich_text", "elements": parts}))
}

fn sides(separator: &str) -> Vec<&'static str> {
    let cells = strip(separator).trim_matches('|').split('|').map(strip);
    let side = |cell: &str| match (cell.starts_with(':'), cell.ends_with(':')) {
        (true, true) => "center",
        (false, true) => "right",
        _ => "left",
    };
    cells.map(side).collect()
}

/// The cells of a row. The sign `\|` is a part of a cell.
fn cells(row: &str) -> Vec<String> {
    let row = strip(row).trim_matches('|').replace(r"\|", "\0PIPE\0");
    row.split('|')
        .map(|cell| strip(cell).replace("\0PIPE\0", "|"))
        .collect()
}

/// The rows with the same number of cells, and that number.
fn grid<'a>(rows: impl Iterator<Item = &'a str>) -> (Vec<Vec<String>>, usize) {
    let mut rows: Vec<_> = rows.map(cells).collect();
    let count = rows.iter().map(Vec::len).max().unwrap_or_default();
    for row in &mut rows {
        row.resize(count, String::new());
    }
    (rows, count)
}

/// A table of Slack. The outer `None` means a text that Python cannot show, and the inner one a table that is too large
/// for Slack.
#[expect(clippy::option_option, reason = "each of the two has its meaning")]
fn table(rows: &[&str], separator: &str) -> Option<Option<Value>> {
    let (rows, count) = grid(rows.iter().copied().filter(|row| !strip(row).is_empty()));
    let size: usize = rows.iter().flatten().map(|cell| length(cell)).sum();
    if rows.is_empty() || rows.len() > MOST_ROWS || count > MOST_COLUMNS || size > MOST_IN_A_TABLE {
        return Some(None);
    }
    let cell = |cell: &String| Some(rich("rich_text_section", elements(cell)?));
    let row = |row: &Vec<String>| row.iter().map(cell).collect::<Option<Vec<_>>>();
    let mut table =
        json!({"type": "table", "rows": rows.iter().map(row).collect::<Option<Vec<_>>>()?});
    // Slack wants an object for each column up to the last one that is not at the left.
    let mut sides = sides(separator);
    sides.truncate(count);
    let used = sides
        .iter()
        .rposition(|side| *side != "left")
        .map_or(0, |last| last + 1);
    if used != 0 {
        table["column_settings"] = sides[..used]
            .iter()
            .map(|side| json!({"align": side}))
            .collect();
    }
    Some(Some(table))
}

/// The table as text with columns.
fn plain_table(rows: &[&str]) -> String {
    let (rows, count) = grid(rows.iter().copied());
    let width = |column: usize| {
        rows.iter()
            .map(|row| length(&row[column]))
            .max()
            .unwrap_or_default()
    };
    let widths: Vec<_> = (0..count).map(width).collect();
    let mut lines = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let cells = row
            .iter()
            .zip(widths.iter().copied())
            .map(|(cell, width)| format!("{cell:<width$}"));
        lines.push(strip_end(&cells.collect::<Vec<_>>().join(" | ")).to_owned());
        if index == 0 {
            let line = widths.iter().map(|width| "-".repeat(*width));
            lines.push(line.collect::<Vec<_>>().join("-+-"));
        }
    }
    lines.join("\n")
}

static INLINE_CODE: Pattern = Pattern::new("`([^`]+)`", "");
static LINK: Pattern = Pattern::new(
    r"(?<!!)\[([^\]]+)\]\(([^()\s]+(?:\([^()]*\)[^()\s]*)*)\)",
    "",
);
static SLACK_LINK: Pattern = Pattern::new(r"<([a-zA-Z][a-zA-Z0-9+.\-]*:[^>|]+)(?:\|([^>]+))?>", "");
/// Blocks do not read such a sign in a text, so it needs its own element.
static MENTION: Pattern = Pattern::new(
    r"<(@[A-Z0-9]+|#[A-Z0-9]+|!subteam\^[A-Z0-9]+|!(?:here|channel|everyone))(?:\|[^>]*)?>",
    "",
);
static BOLD: Pattern = Pattern::new(r"(?:\*\*|__)(.+?)(?:\*\*|__)", "");
static ITALIC: Pattern = Pattern::new(
    r"(?<![\*_])(?:\*|_)(?![\*_\s])(.+?)(?<![\*_\s])(?:\*|_)(?![\*_])",
    "",
);
static STRUCK: Pattern = Pattern::new(r"~~(.+?)~~", "");

fn mention(body: &str) -> Option<Value> {
    if let Some(user) = body.strip_prefix('@') {
        Some(json!({"type": "user", "user_id": user}))
    } else if let Some(channel) = body.strip_prefix('#') {
        Some(json!({"type": "channel", "channel_id": channel}))
    } else if let Some(group) = body.strip_prefix("!subteam^") {
        Some(json!({"type": "usergroup", "usergroup_id": group}))
    } else {
        body.strip_prefix('!')
            .map(|range| json!({"type": "broadcast", "range": range}))
    }
}

type Style = Map<String, Value>;

/// The parts of a line: text with its style, links and mentions. A sign without a partner stays text.
fn elements(text: &str) -> Option<Vec<Value>> {
    let mut parts = Parts(Vec::new());
    let mut done = 0;
    for found in INLINE_CODE.all(text) {
        let whole = place(&found);
        parts.links(&text[done..whole.start])?;
        parts.text(
            group(&found, 1).unwrap_or_default(),
            &with_style(&Style::new(), "code"),
        );
        done = whole.end;
    }
    parts.links(&text[done..])?;
    if parts.0.is_empty() {
        parts.0.push(json!({"type": "text", "text": text}));
    }
    Some(parts.0)
}

fn with_style(style: &Style, name: &str) -> Style {
    let mut style = style.clone();
    style.insert(name.to_owned(), true.into());
    style
}

struct Parts(Vec<Value>);

impl Parts {
    fn text(&mut self, text: &str, style: &Style) {
        if !text.is_empty() {
            let mut element = json!({"type": "text", "text": text});
            if !style.is_empty() {
                element["style"] = style.clone().into();
            }
            self.0.push(element);
        }
    }

    fn link(&mut self, address: &str, text: &str) {
        self.0
            .push(json!({"type": "link", "url": address, "text": text}));
    }

    fn links(&mut self, text: &str) -> Option<()> {
        let mut done = 0;
        for found in LINK.all(text) {
            let whole = place(&found);
            self.slack_links(&text[done..whole.start])?;
            self.link(
                group(&found, 2).unwrap_or_default(),
                group(&found, 1).unwrap_or_default(),
            );
            done = whole.end;
        }
        self.slack_links(&text[done..])
    }

    fn slack_links(&mut self, text: &str) -> Option<()> {
        // The label of a mention can have signs of Markdown, and Slack does not need it.
        let text = MENTION.replace(text, |found| {
            format!("<{}>", group(found, 1).unwrap_or_default())
        });
        let mut done = 0;
        for found in SLACK_LINK.all(&text) {
            let whole = place(&found);
            self.styled(&text[done..whole.start], &Style::new(), 0)?;
            let address = group(&found, 1).unwrap_or_default();
            self.link(address, group(&found, 2).unwrap_or(address));
            done = whole.end;
        }
        self.styled(&text[done..], &Style::new(), 0)
    }

    fn styled(&mut self, mut text: &str, style: &Style, mut depth: usize) -> Option<()> {
        while !text.is_empty() {
            let patterns = [(&BOLD, "bold"), (&STRUCK, "strike"), (&ITALIC, "italic")];
            let found = patterns
                .into_iter()
                .find_map(|(pattern, name)| Some((pattern.first_from(text, 0)?, name)));
            let Some((found, name)) = found else {
                self.mentions(text, style);
                break;
            };
            depth += 1;
            if depth > MOST_DEPTH {
                return None;
            }
            let whole = place(&found);
            self.styled(&text[..whole.start], style, depth)?;
            self.styled(
                group(&found, 1).unwrap_or_default(),
                &with_style(style, name),
                depth,
            )?;
            text = &text[whole.end..];
        }
        Some(())
    }

    /// Slack refuses a mention with a style.
    fn mentions(&mut self, text: &str, style: &Style) {
        let mut done = 0;
        for found in MENTION.all(text) {
            let whole = place(&found);
            self.text(&text[done..whole.start], style);
            match mention(group(&found, 1).unwrap_or_default()) {
                Some(element) => self.0.push(element),
                None => self.text(&found[0], style),
            }
            done = whole.end;
        }
        self.text(&text[done..], style);
    }
}

/// The same object with a shorter text, or nothing when its text is short enough. The outer `None` is a text that is no
/// text.
#[expect(clippy::option_option, reason = "each of the two has its meaning")]
fn clamped(object: &Map<String, Value>, limit: usize) -> Option<Option<Value>> {
    let text = match object.get("text") {
        Some(text) if is_true(text) => text.as_str()?,
        _ => "",
    };
    if length(text) <= limit {
        return Some(None);
    }
    let mut new = object.clone();
    let short = strip_end(first_letters(text, limit - 1)).to_owned() + "…";
    new.insert("text".to_owned(), short.into());
    Some(Some(new.into()))
}

/// The blocks as an argument for Slack.
pub(super) fn for_slack(blocks: Vec<Value>) -> Value {
    within_limits(blocks).into()
}

/// The blocks inside the limits of Slack. One wrong block would make Slack refuse the whole message.
pub(super) fn within_limits(blocks: Vec<Value>) -> Option<Vec<Value>> {
    fn has(block: &Value, name: &str) -> bool {
        block.get(name).is_some_and(is_true)
    }

    /// `None` is a block that Python cannot read. Then no block is sent.
    #[expect(clippy::option_option, reason = "each of the two has its meaning")]
    fn checked(mut block: Value) -> Option<Option<Value>> {
        let text = |block: &Value| match block["text"].get("text") {
            Some(text) if is_true(text) => text.as_str().map(|text| !strip(text).is_empty()),
            _ => Some(false),
        };
        if dict(&block).is_none() || !has(&block, "type") {
            return Some(None);
        }
        let kind = block["type"].as_str().unwrap_or_default().to_owned();
        let is_good = match kind.as_str() {
            "section" | "header" => {
                let is_section = kind == "section";
                let has_body = is_section && (has(&block, "fields") || has(&block, "accessory"));
                match dict(&block["text"]) {
                    Some(object) => {
                        let has_text = text(&block)?;
                        let most = if is_section {
                            MOST_IN_A_SECTION
                        } else {
                            MOST_IN_A_TITLE
                        };
                        if let Some(new) = clamped(object, most)? {
                            block["text"] = new;
                        }
                        has_text || has_body
                    }
                    None => has_body,
                }
            }
            "context" if has(&block, "elements") => {
                for element in block["elements"].as_array_mut()? {
                    let is_text = element["type"] == "mrkdwn" || element["type"] == "plain_text";
                    if is_text && let Some(new) = clamped(dict(element)?, MOST_IN_A_SECTION)? {
                        *element = new;
                    }
                }
                true
            }
            "rich_text" | "actions" | "context_actions" => has(&block, "elements"),
            "table" if has(&block, "rows") => {
                let settings = block["column_settings"].as_array();
                if let Some(settings) =
                    settings.filter(|settings| settings.iter().any(|one| dict(one).is_none()))
                {
                    let object = |one: &Value| dict(one).cloned().unwrap_or_default();
                    let mut settings: Vec<_> = settings.iter().map(object).collect();
                    let used = settings
                        .iter()
                        .rposition(|one| !one.is_empty())
                        .map_or(0, |last| last + 1);
                    settings.truncate(used);
                    if settings.is_empty() {
                        block.as_object_mut()?.shift_remove("column_settings");
                    } else {
                        block["column_settings"] = settings.into();
                    }
                }
                true
            }
            "context" | "table" => false,
            _ => true,
        };
        Some(is_good.then_some(block))
    }

    let blocks: Option<Vec<_>> = blocks.into_iter().map(checked).collect();
    let mut blocks: Vec<_> = blocks?.into_iter().flatten().collect();
    blocks.truncate(MOST_BLOCKS);
    Some(blocks).filter(|blocks| !blocks.is_empty())
}
