//! Rich messages preserve newlines inside fenced code and pipe tables,
//! even when the opener immediately follows prose on the same line.

fn prose(out: &mut String, text: &str) {
    let mut paragraph = false;
    let mut container = false;
    let mut previous = false;
    let mut lines = text.split('\n').peekable();
    let mut first = true;
    while let Some(line) = lines.next() {
        let ordered = re!(r"^ {0,3}(\d{1,9})[.)][ \t]+\S").captures(line);
        let interrupt = paragraph && ordered.is_some_and(|m| &m[1] != "1");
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
    let area = re!(
        r"(?ms)```[^\n]*\n.*?```|^[^\n]*\|[^\n]*\n[ \t]*\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)+\|?[ \t]*(?:\n[^\n]*\|[^\n]*)*"
    );
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for region in area.find_iter(text) {
        prose(&mut out, &text[at..region.start()]);
        out.push_str(region.as_str());
        at = region.end();
    }
    prose(&mut out, &text[at..]);
    out
}
