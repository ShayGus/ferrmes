//! A Telegram table is a paragraph per row, with a bold label and bullets.

use super::{inline_regions, strip};

fn row(text: &str) -> Vec<&str> {
    let mut regions = inline_regions(text).into_iter().peekable();
    let mut start = 0;
    let mut cells = Vec::new();
    for (i, _) in text.match_indices('|') {
        while regions.peek().is_some_and(|span| span.3 <= i) {
            regions.next();
        }
        if regions.peek().is_some_and(|span| span.0 < i)
            || text[..i].bytes().rev().take_while(|b| *b == b'\\').count() % 2 == 1
        {
            continue;
        }
        cells.push(strip(&text[start..i]));
        start = i + 1;
    }
    cells.push(strip(&text[start..]));
    if cells.len() > 1 && cells.last() == Some(&"") {
        cells.pop();
    }
    if cells.len() > 1 && cells[0].is_empty() {
        cells.remove(0);
    }
    cells
}

fn bullets(block: &[&str]) -> String {
    let headers = row(block[0]);
    if block.len() < 3 || headers.len() < 2 {
        return block.join("\n");
    }
    let label = row(block[2]).len() == headers.len() + 1;
    let mut groups = Vec::new();
    for (i, line) in block[2..].iter().enumerate() {
        let cells = row(line);
        let heading = if label {
            cells.first().copied().filter(|s| !s.is_empty())
        } else {
            cells.iter().copied().find(|cell| !cell.is_empty())
        };
        let mut group =
            vec![heading.map_or_else(|| format!("**Row {}**", i + 1), |s| format!("**{s}**"))];
        for (n, name) in headers.iter().enumerate() {
            let value = cells
                .get(n + usize::from(label))
                .copied()
                .unwrap_or_default();
            if label || Some(value) != heading {
                group.push(format!("• {name}: {value}"));
            }
        }
        groups.push(group.join("\n"));
    }
    groups.join("\n\n")
}

pub(super) fn to_bullets(text: &str) -> String {
    if !text.contains('|') || !text.contains('-') {
        return text.to_owned();
    }
    let lines: Vec<_> = text.split('\n').collect();
    let (mut i, mut code) = (0, false);
    let mut out = Vec::new();
    while let Some(line) = lines.get(i) {
        let fence = line.trim_start().starts_with("```");
        code ^= fence;
        if !code
            && !fence
            && line.contains('|')
            && lines.get(i + 1).is_some_and(|next| {
                re!(r"^\s*\|?\s*:?-+:?\s*(?:\|\s*:?-+:?\s*)+\|?\s*$").is_match(next)
            })
        {
            let start = i;
            i += 2;
            while lines.get(i).is_some_and(|line| line.contains('|')) {
                i += 1;
            }
            out.push(bullets(&lines[start..i]));
        } else {
            out.push((*line).to_owned());
            i += 1;
        }
    }
    out.join("\n")
}
