//! The form of a text in Slack ("mrkdwn").

use std::iter::repeat_n;

use crate::gateway::{
    access::app_text::width as columns,
    apps::text::{strip_end, strip_start},
    pattern::{Captures, Pattern, group, place},
    python::strip,
    rules::Rule,
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.slack.adapter:_is_table_row",
        &[],
        |call| Some(is_row(&call.get::<String>("line")?).into()),
    ),
    Rule::plain("plugins.platforms.slack.adapter:_disp_width", &[], |call| {
        Some(columns(&call.get::<String>("s")?).into())
    }),
    Rule::plain("plugins.platforms.slack.adapter:_pad", &[], |call| {
        Some(pad(&call.get::<String>("cell")?, call.get("width")?).into())
    }),
    Rule::plain(
        "plugins.platforms.slack.adapter:_split_table_row",
        &[],
        |call| Some(cells(&call.get::<String>("line")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_align_table",
        &[],
        |call| {
            let rows: Vec<String> = call.get("rows")?;
            Some(aligned(&rows.iter().map(String::as_str).collect::<Vec<_>>()).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_wrap_markdown_tables",
        &[],
        |call| Some(with_tables(&call.get::<String>("text")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter.format_message",
        &[],
        |call| Some(format(&call.get::<String>("content")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter.format_tool_preview",
        &[".preview.text"],
        |call| {
            // A sign that ends the code would let Slack read the rest as Markdown.
            Some(
                format!(
                    "`{}`",
                    call.need::<String>(".preview.text")?.replace('`', "ˋ")
                )
                .into(),
            )
        },
    ),
];

static SEPARATOR: Pattern = Pattern::new(r"^\s*\|?\s*:?-+:?\s*(?:\|\s*:?-+:?\s*){1,}\|?\s*$", "");

fn is_row(line: &str) -> bool {
    line.contains('|')
}

/// The text with space at its end until it has this width.
fn pad(cell: &str, width: i64) -> String {
    let missing = usize::try_from(width - columns(cell)).unwrap_or_default();
    cell.chars().chain(repeat_n(' ', missing)).collect()
}

fn cells(line: &str) -> Vec<String> {
    let line = strip(line);
    let line = line.strip_prefix('|').unwrap_or(line);
    let line = line.strip_suffix('|').unwrap_or(line);
    line.split('|').map(|cell| strip(cell).to_owned()).collect()
}

/// The rows of a table with columns of the same width. The second row is the line below the titles.
fn aligned(rows: &[&str]) -> Vec<String> {
    if rows.len() < 2 {
        return rows.iter().map(|row| (*row).to_owned()).collect();
    }
    let mut table: Vec<_> = rows.iter().map(|row| cells(row)).collect();
    let count = table.iter().map(Vec::len).max().unwrap_or_default();
    for row in &mut table {
        row.resize(count, String::new());
    }
    table[1] = vec!["---".to_owned(); count];
    let width = |column: usize| {
        table
            .iter()
            .map(|row| columns(&row[column]))
            .max()
            .unwrap_or_default()
    };
    let widths: Vec<_> = (0..count).map(width).collect();
    let line = |(index, row): (usize, &Vec<String>)| {
        let cells = row.iter().zip(&widths).map(|(cell, width)| {
            if index == 1 {
                "-".repeat(usize::try_from(*width).unwrap_or_default())
            } else {
                pad(cell, *width)
            }
        });
        format!("| {} |", cells.collect::<Vec<_>>().join(" | "))
    };
    table.iter().enumerate().map(line).collect()
}

/// Slack shows a table of Markdown as plain signs. As code, its columns stay in line.
pub(super) fn with_tables(text: &str) -> String {
    if !text.contains('|') || !text.contains('-') {
        return text.to_owned();
    }
    let lines: Vec<_> = text.split('\n').collect();
    let mut result: Vec<String> = Vec::with_capacity(lines.len());
    let (mut index, mut is_code) = (0, false);
    while let Some(line) = lines.get(index) {
        if strip_start(line).starts_with("```") {
            is_code = !is_code;
        } else if !is_code
            && line.contains('|')
            && lines
                .get(index + 1)
                .is_some_and(|next| SEPARATOR.fits_at(next, 0).is_some())
        {
            let more = lines[index + 2..]
                .iter()
                .take_while(|line| is_row(line))
                .count();
            let end = index + 2 + more;
            result.push("```".to_owned());
            result.extend(aligned(&lines[index..end]));
            result.push("```".to_owned());
            index = end;
            continue;
        }
        result.push((*line).to_owned());
        index += 1;
    }
    result.join("\n")
}

/// The parts of a text that a later step must not change. A sign stands for each of them.
struct Kept(Vec<String>);

impl Kept {
    fn keep(&mut self, part: String) -> String {
        self.0.push(part);
        format!("\0SL{}\0", self.0.len() - 1)
    }

    /// The text with the parts in place of their signs. A part can have signs of older parts in it.
    fn put_back(&self, text: &str) -> String {
        static SIGN: Pattern = Pattern::new("\0SL([0-9]+)\0", "");
        fn fill(kept: &[String], text: &str) -> String {
            SIGN.replace(text, |found| {
                let index =
                    group(found, 1).filter(|number| *number == "0" || !number.starts_with('0'));
                let index = index.and_then(|number| number.parse::<usize>().ok());
                match index.and_then(|index| Some((index, kept.get(index)?))) {
                    Some((index, part)) => fill(&kept[..index], part),
                    None => found[0].to_owned(),
                }
            })
        }
        fill(&self.0, text)
    }
}

/// Turns Markdown into the form of Slack. A mention of a whole channel stays text, because it would call everybody.
pub(super) fn format(content: &str) -> String {
    static EVERYBODY: Pattern = Pattern::new(r"<!(?:everyone|channel|here)(?:\|[^>\n]*)?>", "i");
    static FENCE: Pattern = Pattern::new(r"(```(?:[^\n]*\n)?[\s\S]*?```)", "");
    static LANGUAGE: Pattern = Pattern::new(r"\A```[^\s`]+[ \t]*(\r?\n)", "");
    static CODE: Pattern = Pattern::new(r"(`[^`]+`)", "");
    static LINK: Pattern = Pattern::new(r"(?<!!)\[([^\]]+)\]\(([^()]*(?:\([^()]*\)[^()]*)*)\)", "");
    static TOKEN: Pattern = Pattern::new(r"(<(?:[@#!]|(?:https?|mailto|tel):)[^>\n]+>)", "");
    static QUOTE: Pattern = Pattern::new(r"^(>+\s)", "m");
    static TITLE: Pattern = Pattern::new(r"^#{1,6}\s+(.+)$", "m");
    static STRONG: Pattern = Pattern::new(r"\*\*\*(.+?)\*\*\*", "");
    static BOLD: Pattern = Pattern::new(r"\*\*(.+?)\*\*", "");
    static ITALIC: Pattern = Pattern::new(r"(?<!\*)\*(\S(?:[^*\n]*?\S)?)\*(?!\*)", "");
    static STRUCK: Pattern = Pattern::new(r"~~(.+?)~~", "");
    static LETTER: Pattern = Pattern::new(r"\w", "");

    if content.is_empty() {
        return String::new();
    }
    let inner = |found: &Captures<'_>| group(found, 1).unwrap_or_default().to_owned();
    let mut kept = Kept(Vec::new());
    let text = EVERYBODY.replace(&with_tables(content), |found| {
        found[0].replacen('<', "&lt;", 1)
    });
    let text = FENCE.replace(&text, |found| {
        let start = place(found).start;
        // Slack shows the name of the language as text.
        let is_fence = start == 0 || text.as_bytes()[start - 1] == b'\n';
        kept.keep(if is_fence {
            LANGUAGE.replace(&found[0], |found| format!("```{}", inner(found)))
        } else {
            found[0].to_owned()
        })
    });
    let text = CODE.replace(&text, |found| kept.keep(found[0].to_owned()));
    let text = LINK.replace(&text, |found| {
        let address = strip(group(found, 2).unwrap_or_default());
        let bare = address
            .strip_prefix('<')
            .and_then(|address| address.strip_suffix('>'));
        kept.keep(format!(
            "<{}|{}>",
            bare.map_or(address, strip),
            inner(found)
        ))
    });
    let text = TOKEN.replace(&text, |found| kept.keep(inner(found)));
    let text = QUOTE.replace(&text, |found| kept.keep(found[0].to_owned()));
    let text = super::blocks::unescape(&text);
    let text = text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let text = TITLE.replace(&text, |found| {
        let title = BOLD.replace(strip(group(found, 1).unwrap_or_default()), inner);
        kept.keep(format!("*{title}*"))
    });
    let text = STRONG.replace(&text, |found| kept.keep(format!("*_{}_*", inner(found))));
    let text = BOLD.replace(&text, |found| {
        let words = inner(found);
        // Slack does not see the last star after such a sign, and cuts the message there.
        let is_letter = words
            .chars()
            .next_back()
            .is_some_and(|last| LETTER.is_in(last.encode_utf8(&mut [0; 4])));
        kept.keep(format!(
            "*{words}{}*",
            if is_letter { "" } else { "\u{200b}" }
        ))
    });
    let text = ITALIC.replace(&text, |found| kept.keep(format!("_{}_", inner(found))));
    let text = STRUCK.replace(&text, |found| kept.keep(format!("~{}~", inner(found))));
    kept.put_back(&text)
}

/// The text without the sign that the live text has at its end.
pub(super) fn without_cursor(text: &str) -> &str {
    let bare = strip_end(text);
    let without = ['\u{2589}', '▍', '▌', '…']
        .into_iter()
        .find_map(|sign| bare.strip_suffix(sign));
    without.map_or(text, strip_end)
}

#[cfg(test)]
mod tests {
    use super::{format, with_tables};

    #[test]
    fn a_table_becomes_code_with_columns() {
        let table = "| a | long |\n|--|--|\n| 表 | b |\nend";
        assert_eq!(
            with_tables(table),
            "```\n| a   | long |\n| --- | ---- |\n| 表  | b    |\n```\nend"
        );
    }

    #[test]
    fn markdown_gets_the_form_of_slack() {
        for (markdown, slack) in [
            ("**bold** *soft* ~~old~~", "*bold* _soft_ ~old~"),
            ("# A **title**\n> quote", "*A title*\n> quote"),
            (
                "[label](<https://a.b/c(d)>) & <!channel>",
                "<https://a.b/c(d)|label> &amp; &lt;!channel&gt;",
            ),
            (
                "```rust\nlet a = `b`;\n``` **note:**",
                "```\nlet a = `b`;\n``` *note:\u{200b}*",
            ),
        ] {
            assert_eq!(format(markdown), slack, "{markdown}");
        }
    }
}
