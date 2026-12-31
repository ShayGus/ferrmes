//! Telegram's rich endpoint reads raw Markdown. The size cap applies
//! after normalization, so an apparently short message may need splitting.

use regex::Captures;
use serde_json::{Value, json};

use super::{code, latex, renderable};
use crate::{python::strip, telegram::settings::Rich, text::first_characters};

pub(in crate::telegram) const LOG: &str = "plugins.platforms.telegram.rich_parts";
/// The longest rich message of the Bot API 10.1.
pub(in crate::telegram) const LIMIT: usize = 32_768;

fn separator(line: &str) -> bool {
    re!(r"^\s*\|?\s*:?-+:?\s*(?:\|\s*:?-+:?\s*)+\|?\s*$").is_match(line)
}

pub(in crate::telegram) fn needs_rich(text: &str) -> bool {
    text.contains("$$")
        || text.lines().any(separator)
        || re!(r"(?m)^\s*[-*]\s+\[[ xX]\]\s+|^<(?:details\b|summary\b|/details>|/summary>)")
            .is_match(text)
}

fn safe(text: &str, allow_cjk: bool) -> bool {
    if strip(text).is_empty() {
        return false;
    }
    if !allow_cjk&&re!(r"[\u{3040}-\u{30ff}\u{3400}-\u{4dbf}\u{4e00}-\u{9fff}\u{ac00}-\u{d7af}\u{f900}-\u{faff}\u{20000}-\u{323af}]").is_match(text){return false}
    !re!(r"(?is)<details\b[^>]*>.*?</details>").find_iter(text).any(|block|
        re!(r"(?is)\$\$.*?\$\$|\\\[.*?\\\]|\\\(.*?\\\)|\\(?:sum|frac|alpha|beta|gamma|delta|theta|lambda|mu|pi|sigma|int|prod|sqrt|lim|infty|begin\{(?:equation|align|matrix|cases)\})")
            .is_match(block.as_str()))
}

fn digit(c: char) -> bool {
    c.is_ascii_digit() || !c.is_ascii() && re!(r"^\d$").is_match(c.encode_utf8(&mut [0; 4]))
}

fn amount_formula(body: &str, after: &str) -> bool {
    if after.starts_with(super::is_word) || body.ends_with(['-', '+', '*', '/', '^', '=', '<', '>'])
    {
        return false;
    }
    // A compact number closes tight. Spaced formulas require a symbol
    // and one-letter variables, except inside TeX commands and arguments.
    if re!(r"^\d[\p{L}\p{N}_.,]*$").is_match(body) {
        return !body.ends_with(['.', ',']);
    }
    if re!(r"^\d[\p{L}\p{N}_.,]*(?:[-+*/^=<>]|\\[a-zA-Z]+)(?:[\p{L}\p{N}_.,(){}^+*/=<>-]|\\[a-zA-Z]+)*$").is_match(body) {
        return true;
    }
    if re!(r"^\s?\d").is_match(after) || !re!(r"[^\p{L}\p{N}_\s$.,`]").is_match(body) {
        return false;
    }
    let rest = re!(r"\\(?:[a-zA-Z]+(?:\{[^{}$\n\\]*\})*|[^a-zA-Z\s$])").replace_all(body, " ");
    !re!(r"[\\`]|[\p{L}\p{Nl}\p{No}]{2}").is_match(&rest)
}

pub(super) fn math_span(text: &str, pos: usize, brackets: bool) -> Option<usize> {
    let rest = &text[pos..];
    for (left, right) in [("\\[", "\\]"), ("\\(", "\\)"), ("$$", "$$")] {
        if !brackets && left != "$$" {
            continue;
        }
        if let Some(range) = rest.strip_prefix(left) {
            let end = range.find(right)?;
            if left == "$$" && re!(r"(?:^|[^\\])\$\d|\n[ \t>]*\n|\x60").is_match(&range[..end]) {
                return None;
            }
            return Some(pos + left.len() + end + right.len());
        }
    }
    let range = rest.strip_prefix('$')?;
    let before = &text[..pos];
    if before.ends_with(super::is_word)
        || before.ends_with(['$', '\\'])
        || range.starts_with(super::is_whitespace)
    {
        return None;
    }
    let mut escaped = false;
    for (i, c) in range.char_indices() {
        if c == '\n' {
            return None;
        }
        if !escaped && c == '$' {
            let body = &range[..i];
            let after = &range[i + 1..];
            if body.is_empty()
                || body.ends_with(super::is_whitespace)
                || after.starts_with(digit)
                || after.starts_with('$')
                || body.starts_with(digit) && !amount_formula(body, after)
            {
                return None;
            }
            return Some(pos + i + 2);
        }
        escaped = !escaped && c == '\\';
    }
    None
}

fn math_prose(text: &str, replace: bool) -> String {
    let transform = |part: &str| {
        if replace {
            latex::outside_urls(part, |s| latex::macros(s, false))
        } else {
            part.to_owned()
        }
    };
    let mut output = String::new();
    let mut at = 0;
    for (offset, ch) in text.match_indices(['$', '\\']) {
        if offset < at {
            continue;
        }
        let left = &text[..offset];
        if ch == "$" && left.ends_with('\\') {
            continue;
        }
        let tail = &text[offset + ch.len()..];
        let math = math_span(text, offset, replace);
        let currency = !replace
            && ch == "$"
            && !left.ends_with('$')
            && (tail.starts_with(digit)
                || left.ends_with(|c: char| c.is_ascii_uppercase())
                    && re!(r"^\s?\d").is_match(tail));
        if math.is_none() && !currency {
            continue;
        }
        output.push_str(&transform(&text[at..offset]));
        if let Some(end) = math {
            output.push_str(&text[offset..end]);
            at = end;
        } else {
            output.push_str("\\$");
            at = offset + 1;
        }
    }
    output.push_str(&transform(&text[at..]));
    output
}
fn degrade(output: &str) -> String {
    super::links()
        .replace_all(output, |m: &Captures<'_>| {
            if renderable(&m[2]) {
                m[0].to_owned()
            } else {
                m[1].to_owned()
            }
        })
        .into_owned()
}

fn rendered_line(line: &str, escaped_hash: bool) -> String {
    let mut start = 0;
    let mut result = String::new();
    if escaped_hash
        && let Some(hit) =
            re!(r"^([ \t]*(?:(?:>[ \t]*|[-+*][ \t]+|\d+[.)][ \t]+))*)(#+)[^\s#]").captures(line)
        && let Some(marks) = hit.get(2)
    {
        result.push_str(&line[..marks.start()]);
        result.push_str(&"\\#".repeat(marks.len()));
        start = marks.end();
    }
    result.push_str(&line[start..]);
    result
}

fn fence(line: &str) -> Option<&str> {
    let start = line.trim_start();
    let symbol = start.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let rest = start.trim_start_matches(symbol);
    let width = start.len() - rest.len();
    (width >= 3 && (symbol != '`' || !rest.contains('`'))).then_some(&start[..width])
}

fn closes(line: &str, marker: &str) -> bool {
    let line = strip(line);
    line.starts_with(marker) && line.as_bytes().iter().all(|c| *c == marker.as_bytes()[0])
}

fn normalize(text: &str) -> String {
    let out = code::map(text, |chunk, offset| {
        let mut out = String::with_capacity(chunk.len());
        let mut math = false;
        let normalized = math_prose(chunk, true);
        for (i, line) in normalized.split('\n').enumerate() {
            if i != 0 {
                out.push('\n');
            }
            if line.trim_matches([' ', '\t', '>']).is_empty() {
                math = false;
            }
            let line_start = i > 0 || offset == 0 || text[..offset].ends_with('\n');
            out.push_str(&rendered_line(line, line_start && !math));
            if line.matches("$$").count() % 2 == 1 {
                math = !math;
            }
        }
        out
    });
    code::map(&super::breaks::hard(&out), |part, _| {
        degrade(&math_prose(part, false))
    })
}

pub(in crate::telegram) fn payload(text: &str) -> Value {
    let mut data = json!({"markdown":normalize(text)});
    if re!(r"(?i)[a-z0-9.!#$%&'*+/=?^_`{|}~-]+@[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)+").is_match(text){
        data["skip_entity_detection"]=Value::Bool(true);
    }
    data
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Block<'a> {
    Paragraph,
    Fence(&'a str),
    Details,
    Table,
}

fn classify<'a>(lines: &[&'a str], at: usize) -> Block<'a> {
    let line = lines[at];
    if let Some(marker) = fence(line) {
        Block::Fence(marker)
    } else if line
        .trim_start()
        .to_ascii_lowercase()
        .starts_with("<details")
    {
        Block::Details
    } else if line.trim_start().starts_with('|')
        || line.contains('|') && lines.get(at + 1).is_some_and(|s| separator(s))
    {
        Block::Table
    } else {
        Block::Paragraph
    }
}

fn end(lines: &[&str], start: usize, kind: Block<'_>) -> usize {
    let mut at = start;
    let mut depth = 0_i32;
    let piped = lines[start].trim_start().starts_with('|');
    while let Some(&line) = lines.get(at) {
        let done = match kind {
            Block::Fence(marker) => at > start && closes(line, marker),
            Block::Details => {
                for tag in re!(r"(?i)</?details\b").find_iter(line) {
                    depth += if tag.as_str().starts_with("</") {
                        -1
                    } else {
                        1
                    };
                }
                depth <= 0
            }
            Block::Table => {
                if !line.contains('|') || piped && !line.trim_start().starts_with('|') {
                    break;
                }
                false
            }
            Block::Paragraph => {
                if strip(line).is_empty() || classify(lines, at) != kind {
                    break;
                }
                false
            }
        };
        at += 1;
        if done {
            break;
        }
    }
    at
}

fn greedily(lines: &[&str], limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = Vec::new();
    let mut length = 0;
    for &line in lines {
        let width = line.chars().count();
        if !current.is_empty() && length + 1 + width > limit {
            out.push(current.join("\n"));
            current.clear();
            length = 0;
        }
        if width > limit {
            tracing::warn!(target: LOG, "Telegram rich part: a {width}-char line exceeds the {limit}-char cap; cut mid-line");
            let mut rest = line;
            while !rest.is_empty() {
                let part = first_characters(rest, limit.max(1));
                out.push(part.to_owned());
                rest = &rest[part.len()..];
            }
        } else {
            current.push(line);
            length += width + usize::from(length > 0);
        }
    }
    if !current.is_empty() {
        out.push(current.join("\n"));
    }
    out
}

fn fit(lines: &[&str], kind: Block<'_>, limit: usize, depth: u8) -> Vec<String> {
    let block = lines.join("\n");
    if block.chars().count() <= limit {
        return vec![block];
    }
    match kind {
        Block::Fence(marker) => {
            let closed = lines.len() > 1 && closes(lines[lines.len() - 1], marker);
            let last = lines.len() - usize::from(closed);
            let open = lines[0].trim_end();
            let close = if closed {
                format!("\n{marker}")
            } else {
                String::new()
            };
            let used = open.chars().count() + close.len() + 2;
            if used >= limit {
                return vec![first_characters(&block, limit).to_owned()];
            }
            return greedily(&lines[1..last], limit - used)
                .iter()
                .map(|body| format!("{open}\n{body}{close}"))
                .collect();
        }
        Block::Table => {
            let count = if lines.len() > 2 { 2 } else { 1 };
            let header = lines[..count].join("\n");
            let size = header.chars().count() + 1;
            if lines.len() > count && size < limit {
                return greedily(&lines[count..], limit - size)
                    .iter()
                    .map(|body| format!("{header}\n{body}"))
                    .collect();
            }
        }
        Block::Details if depth < 64 => {
            if let Some(head_end) = re!(r"(?i)</summary\s*>").find(&block)
                && block
                    .trim_end()
                    .to_ascii_lowercase()
                    .ends_with("</details>")
                && head_end.end() + 10 <= block.trim_end().len()
            {
                let head = &block[..head_end.end()];
                let body = block[head.len()..block.trim_end().len() - 10].trim_matches('\n');
                let budget = limit.saturating_sub(head.chars().count() + 14);
                if budget >= 64 && !strip(body).is_empty() && !head[1..].contains("<details") {
                    return blocks(body, budget, depth + 1)
                        .into_iter()
                        .map(|part| format!("{head}\n\n{part}\n\n</details>"))
                        .collect();
                }
            }
        }
        _ => (),
    }
    greedily(lines, limit)
}

fn blocks(text: &str, limit: usize, depth: u8) -> Vec<String> {
    if limit == 0 || text.chars().count() <= limit {
        return vec![text.to_owned()];
    }
    let lines: Vec<_> = text.lines().collect();
    let mut out: Vec<String> = Vec::new();
    let mut at = 0;
    let mut size = 0;
    while at < lines.len() {
        if strip(lines[at]).is_empty() {
            at += 1;
            continue;
        }
        let kind = classify(&lines, at);
        let next = end(&lines, at, kind);
        for part in fit(&lines[at..next], kind, limit, depth) {
            let len = part.chars().count();
            if size + 2 + len <= limit
                && let Some(previous) = out.last_mut()
            {
                previous.push_str("\n\n");
                previous.push_str(&part);
                size += 2 + len;
            } else {
                out.push(part);
                size = len;
            }
        }
        at = next;
    }
    out
}

#[must_use]
pub fn split(text: &str, limit: usize) -> Vec<String> {
    blocks(text, limit, 0)
}

pub(in crate::telegram) fn parts(text: &str, options: Rich, draft: bool) -> Option<Vec<String>> {
    if !options.enabled
        || draft && options.drafts != crate::telegram::settings::Drafts::Rich
        || !draft && !needs_rich(text)
        || !safe(text, options.allow_cjk)
    {
        return None;
    }
    for limit in [LIMIT, LIMIT * 7 / 8, LIMIT * 3 / 4] {
        let parts = split(text, limit);
        if parts
            .iter()
            .all(|part| normalize(part).chars().count() <= LIMIT)
        {
            return (!parts.is_empty()
                && (!draft || parts.len() == 1)
                && parts.iter().all(|part| {
                    let lower = part.to_ascii_lowercase();
                    lower.matches("<details").count() == lower.matches("</details>").count()
                }))
            .then_some(parts);
        }
    }
    None
}

#[test]
fn hermes_warns_when_a_single_line_must_be_cut() {
    crate::testing::Log::start();
    assert_eq!(split("abcdef", 4), ["abcd", "ef"]);
    assert!(crate::testing::Log::lines().iter().any(|line| {
        line.ends_with("Telegram rich part: a 6-char line exceeds the 4-char cap; cut mid-line")
    }));
}

#[test]
fn hermes_prose_resumes_after_prices_and_keeps_paths_and_link_targets() {
    assert_eq!(
        latex::replace(r"Price $5 and $x\leq y$"),
        "Price $5 and x≤ y"
    );
    for input in [r"\alpha\2026", r"[docs](https://e.com/?q=\to)"] {
        assert_eq!(payload(input)["markdown"], input);
        assert_eq!(latex::replace(input), input);
    }
}

#[test]
fn hermes_rich_targets_currency_and_multiline_math() {
    for (input, expected) in [
        ("[report](Report (final))", "report"),
        (
            "[price](https://example.org/$5)",
            r"[price](https://example.org/\$5)",
        ),
        ("$$\n\\alpha + \\beta\n$$", "$$  \n\\alpha + \\beta  \n$$"),
        ("\\[\n\\alpha\n\\] \\beta", "\\[  \n\\alpha  \n\\] β"),
    ] {
        assert_eq!(payload(input)["markdown"], expected);
    }
}

#[test]
fn hermes_literal_continuations_and_container_fence_ends() {
    for text in [
        "Streaming draft\n```text\nLabel\n7. literal",
        "`Label\n7. literal`",
        "$$\nLabel\n7. literal\n$$",
    ] {
        assert!(!payload(text)["markdown"].as_str().unwrap().contains("\n\n"));
    }
    for text in [
        "> ```\n> #inside\n#outside",
        "- ~~~\n  #inside\n#outside",
        "- item\n  ```\n  #inside\n#outside",
        "- item\n\n  ```\n  #inside\n#outside",
        "- \n\n   ```\n#inside\n```\n#outside",
    ] {
        let data = payload(text);
        let md = data["markdown"].as_str().unwrap();
        assert!(
            md.ends_with(r"\#outside") && !md.contains(r"\#inside"),
            "{md}"
        );
    }
}
