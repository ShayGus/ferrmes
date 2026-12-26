//! Rich messages preserve newlines inside fenced code and pipe tables,
//! even when the opener immediately follows prose on the same line.

fn prose(out: &mut String, text: &str, mut offset: usize, literals: &[std::ops::Range<usize>]) {
    let mut paragraph = false;
    let mut container = false;
    let mut previous = false;
    let mut lines = text.split('\n').peekable();
    let mut first = true;
    while let Some(line) = lines.next() {
        let ordered = re!(r"^ {0,3}(\d{1,9})[.)][ \t]+\S").captures(line);
        let protected = literals
            .get(literals.partition_point(|span| span.end <= offset))
            .is_some_and(|span| span.start < offset);
        offset += line.len() + 1;
        let interrupt = !protected && paragraph && ordered.is_some_and(|m| &m[1] != "1");
        if !first {
            if interrupt {
                out.push('\n');
            } else if !previous && (!line.is_empty() || lines.peek().is_none()) {
                out.push_str("  ");
            }
            out.push('\n');
        }
        previous = !first && line.is_empty();
        first = false;
        if protected {
            out.push_str(line);
            continue;
        }
        if line.trim().is_empty() {
            paragraph = false;
            container = false;
        } else if re!(r"^ {0,3}(?:>|[-+*][ \t]|\d{1,9}[.)][ \t])").is_match(line) {
            paragraph = false;
            container = true;
        } else if !line.starts_with(char::is_whitespace) {
            if re!(r"^(?:[-*_][ \t]*){3,}$").is_match(line.trim()) {
                paragraph = false;
                container = false;
            } else {
                paragraph = !container;
            }
        }
        out.push_str(line);
    }
}

pub(super) fn hard(text: &str) -> String {
    let mut literals = Vec::new();
    let mut start = 0;
    for span in super::code::spans(text, true)
        .into_iter()
        .chain(std::iter::once(text.len()..text.len()))
    {
        let part = &text[start..span.start];
        let mut end = 0;
        for (pos, _) in part.match_indices(['$', '\\']) {
            if pos >= end
                && let Some(to) = super::rich::math_span(part, pos, true)
            {
                literals.push(start + pos..start + to);
                end = to;
            }
        }
        start = span.end;
        literals.push(span);
    }
    let area = re!(
        r"(?ms)```[^\n]*\n.*?```|^[^\n]*\|[^\n]*\n[ \t]*\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)+\|?[ \t]*(?:\n[^\n]*\|[^\n]*)*"
    );
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for region in area.find_iter(text) {
        prose(&mut out, &text[at..region.start()], at, &literals);
        out.push_str(region.as_str());
        at = region.end();
    }
    prose(&mut out, &text[at..], at, &literals);
    out
}
