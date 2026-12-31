//! Conservative heredoc masking for shell-command scanners.
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/shell_heredoc.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::ops::Range;
use std::sync::LazyLock;

use ferrmes_redact::pattern::Flags;
use ferrmes_redact::python::is_space;

use crate::re::Re;

const VALUE_ONLY_WRAPPERS: &str = concat!(
    r"(?:(?:[A-Za-z0-9_./-]+/)?(?:",
    r"timeout(?:\s+(?:-[sk]\s*[\w.]+|--(?:signal|kill-after)=[\w.]+|--?[a-z][-a-z]*))*",
    r"\s+\d+(?:\.\d+)?[smhd]?",
    r"|nice(?:\s+-n\s*-?\d+|\s+-\d+)?|nohup|stdbuf(?:\s+-[ioe]\s*[0-9LKMG]+)*",
    r"|ionice(?:\s+-[cn]\s*\d+)*)\s+)*"
);

fn consumer_re(names: &str) -> Re {
    Re::with(
        &format!(
            r"^\s*(?:[A-Z_][A-Z0-9_]*=\S+\s+)*(?:env\s+)?{VALUE_ONLY_WRAPPERS}(?:[A-Za-z0-9_./-]+/)?{names}(?=\s|$)"
        ),
        Flags::IGNORE_CASE,
    )
}

static INERT_HEREDOC_CONSUMER_RE: LazyLock<Re> =
    LazyLock::new(|| consumer_re(r"(?:python(?:3(?:\.\d+)*)?|osascript|cat)"));

static STRICT_INERT_HEREDOC_CONSUMER_RE: LazyLock<Re> = LazyLock::new(|| consumer_re("cat"));

static PIPE_FILTER_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::new(r"^\s*(?:grep|egrep|fgrep|head|tail|uniq|wc|cut|tr|column|jq|cat)(?=\s|$)")
});

/// The first line of `text` from `from` on that holds only `delimiter`, without its line end.
pub(crate) fn closing_line(
    text: &str,
    from: usize,
    delimiter: &str,
    strip_tabs: bool,
) -> Option<Range<usize>> {
    let mut start = from;
    for line in text[from..].split('\n') {
        let candidate = if strip_tabs {
            line.trim_start_matches('\t')
        } else {
            line
        };
        if candidate == delimiter {
            return Some(start..start + line.len());
        }
        start += line.len() + 1;
    }
    None
}

fn span_end(command: &str, cursor: usize, closer: char) -> usize {
    let mut end = cursor + closer.len_utf8();
    while end < command.len() {
        let Some(ch) = command[end..].chars().next() else {
            break;
        };
        if ch == closer {
            return end + ch.len_utf8();
        }
        if ch == '\\' && end + 1 < command.len() {
            let next_len = command[end + 1..].chars().next().map_or(0, char::len_utf8);
            end += 1 + next_len;
        } else {
            end += ch.len_utf8();
        }
    }
    end
}

fn mask_simple_quotes(command: &str) -> String {
    let mut out = String::with_capacity(command.len());
    let mut cursor = 0usize;
    while cursor < command.len() {
        let Some(ch) = command[cursor..].chars().next() else {
            break;
        };
        if ch == '\'' || ch == '"' {
            let end = if ch == '\'' {
                command[cursor + 1..]
                    .find('\'')
                    .map(|closer| cursor + 1 + closer + 1)
            } else {
                Some(span_end(command, cursor, '"'))
                    .filter(|&end| command[cursor..end].ends_with('"'))
            };
            let Some(end) = end else {
                out.push_str(&command[cursor..]);
                break;
            };
            let segment = &command[cursor..end];
            let keep = ch == '"' && (segment.contains("$(") || segment.contains('`'));
            if keep {
                out.push_str(segment);
            } else {
                out.push(ch);
                out.push(ch);
            }
            cursor = end;
        } else if ch == '`' {
            let end = span_end(command, cursor, '`');
            out.push_str(&command[cursor..end]);
            cursor = end;
        } else {
            out.push(ch);
            cursor += ch.len_utf8();
        }
    }
    out
}

struct HeredocSpec {
    delimiter: String,
    strip_tabs: bool,
    quoted: bool,
    opener_index: usize,
}

fn parse_heredoc_operator(command: &str, index: usize) -> Option<(usize, String, bool, bool)> {
    if !command[index..].starts_with("<<") || command[index..].starts_with("<<<") {
        return None;
    }
    let strip_tabs = command[index + 2..].starts_with('-');
    let mut cursor = if strip_tabs { index + 3 } else { index + 2 };
    while cursor < command.len() && matches!(command.as_bytes()[cursor], b' ' | b'\t') {
        cursor += 1;
    }
    if cursor >= command.len() || matches!(command.as_bytes()[cursor], b'\r' | b'\n') {
        return None;
    }
    let mut delimiter = String::new();
    let mut quoted = false;
    while cursor < command.len() {
        let Some(ch) = command[cursor..].chars().next() else {
            break;
        };
        if is_space(ch) || matches!(ch, ';' | '&' | '|' | '<' | '>' | '(' | ')') {
            break;
        }
        if ch == '$' {
            return None;
        }
        if ch == '\\' {
            let next_ch = command[cursor + 1..].chars().next()?;
            if matches!(next_ch, '\r' | '\n') {
                return None;
            }
            quoted = true;
            delimiter.push(next_ch);
            cursor += 1 + next_ch.len_utf8();
        } else if ch == '\'' || ch == '"' {
            quoted = true;
            cursor += 1;
            let mut closed = false;
            while cursor < command.len() {
                let current = command[cursor..].chars().next()?;
                if current == ch {
                    cursor += 1;
                    closed = true;
                    break;
                }
                if matches!(current, '\r' | '\n') {
                    return None;
                }
                if ch == '"' && current == '\\' {
                    let esc = command[cursor + 1..].chars().next()?;
                    if matches!(esc, '$' | '`' | '"' | '\\' | '\n') {
                        delimiter.push(esc);
                        cursor += 1 + esc.len_utf8();
                    } else {
                        delimiter.push('\\');
                        cursor += 1;
                    }
                } else {
                    delimiter.push(current);
                    cursor += current.len_utf8();
                }
            }
            if !closed {
                return None;
            }
        } else {
            delimiter.push(ch);
            cursor += ch.len_utf8();
        }
    }
    if delimiter.is_empty() && !quoted {
        return None;
    }
    Some((cursor, delimiter, strip_tabs, quoted))
}

fn is_fd_redirect_ampersand(command: &str, index: usize) -> bool {
    let before = if index > 0 {
        command[..index].chars().next_back()
    } else {
        None
    };
    let after = command[index + 1..].chars().next();
    // In Python, `before = ""` when `index == 0`, and `"" in "<>"` is True.
    matches!(before, None | Some('<' | '>')) || after == Some('>')
}

struct CommandUnit {
    end: usize,
    specs: Vec<HeredocSpec>,
    unknown_operator: bool,
    operators: Vec<(usize, &'static str)>,
    owner_start: usize,
}

fn scan_heredoc_command_unit(command: &str, start: usize) -> CommandUnit {
    let mut cursor = start;
    let mut quote: Option<char> = None;
    let mut comment = false;
    let mut specs = Vec::new();
    let mut unknown_operator = false;
    let mut operators: Vec<(usize, &'static str)> = Vec::new();
    let mut owner_start = start;

    while cursor < command.len() {
        let Some(ch) = command[cursor..].chars().next() else {
            break;
        };
        let ch_len = ch.len_utf8();
        if ch == '\n' && (comment || quote.is_none()) {
            break;
        }
        let escaped = ch == '\\' && quote != Some('\'') && !comment && cursor + 1 < command.len();
        if comment || quote.is_some() || escaped {
            if quote == Some(ch) {
                quote = None;
            }
            if escaped {
                let next_len = command[cursor + 1..]
                    .chars()
                    .next()
                    .map_or(0, char::len_utf8);
                cursor += 1 + next_len;
            } else {
                cursor += ch_len;
            }
        } else if matches!(ch, '\'' | '"' | '`') {
            quote = Some(ch);
            cursor += ch_len;
        } else if ch == '#'
            && (cursor == start
                || command[..cursor]
                    .chars()
                    .next_back()
                    .is_some_and(|p| is_space(p) || matches!(p, ';' | '&' | '|' | '(' | ')')))
        {
            comment = true;
            cursor += 1;
        } else if command[cursor..].starts_with("<<<") {
            cursor += 3;
        } else if command[cursor..].starts_with("<<") {
            if let Some((next_cursor, delimiter, strip_tabs, quoted)) =
                parse_heredoc_operator(command, cursor)
            {
                specs.push(HeredocSpec {
                    delimiter,
                    strip_tabs,
                    quoted,
                    opener_index: cursor,
                });
                cursor = next_cursor;
            } else {
                unknown_operator = true;
                cursor += 2;
            }
        } else if matches!(ch, ';' | '|' | '&')
            && !(ch == '&' && is_fd_redirect_ampersand(command, cursor))
        {
            let op: &'static str = if command[cursor..].starts_with("||") {
                "||"
            } else if command[cursor..].starts_with("|&") {
                "|&"
            } else if command[cursor..].starts_with("&&") {
                "&&"
            } else if ch == ';' {
                ";"
            } else if ch == '|' {
                "|"
            } else {
                "&"
            };
            operators.push((cursor, op));
            cursor += op.len();
            if specs.is_empty() {
                owner_start = cursor;
            }
        } else {
            cursor += ch_len;
        }
    }

    CommandUnit {
        end: cursor,
        specs,
        unknown_operator,
        operators,
        owner_start,
    }
}

fn heredoc_feeds_only_inert_owner(
    command: &str,
    start: usize,
    end: usize,
    first_opener: usize,
    operators: &[(usize, &str)],
    consumer_re: &Re,
) -> bool {
    let before_last = operators
        .iter()
        .filter(|&&(i, _)| i < first_opener)
        .map(|&(i, op)| i + op.len())
        .next_back();
    let after: Vec<(usize, &str)> = operators
        .iter()
        .copied()
        .filter(|&(i, _)| i > first_opener)
        .collect();
    if after.iter().any(|&(_, op)| op != "|" && op != "|&") {
        return false;
    }
    let first_bound = after.first().map_or(end, |&(i, _)| i);
    let owner_slice = &command[before_last.unwrap_or(start)..first_bound];
    if !consumer_re.is_match(&mask_simple_quotes(owner_slice)) {
        return false;
    }
    for (k, &(i, op)) in after.iter().enumerate() {
        let next_bound = after.get(k + 1).map_or(end, |&(next_i, _)| next_i);
        let stage = &command[i + op.len()..next_bound];
        if !PIPE_FILTER_RE.is_match(&mask_simple_quotes(stage)) {
            return false;
        }
    }
    true
}

fn find_heredoc_close(
    command: &str,
    body_start: usize,
    delimiter: &str,
    strip_tabs: bool,
    joins_continuations: bool,
) -> Option<usize> {
    let mut cursor = body_start;
    let mut line = String::new();
    loop {
        let newline = command[cursor..].find('\n').map(|off| cursor + off);
        let after = newline.map_or(command.len(), |nl| nl + 1);
        let raw = command[cursor..after]
            .strip_suffix('\n')
            .unwrap_or(&command[cursor..after]);
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        line.push_str(raw);
        cursor = after;
        if joins_continuations && newline.is_some() {
            let bs = line.bytes().rev().take_while(|&b| b == b'\\').count();
            if bs % 2 == 1 {
                line.pop();
                continue;
            }
        }
        let candidate = if strip_tabs {
            line.trim_start_matches('\t')
        } else {
            line.as_str()
        };
        if candidate == delimiter {
            return Some(after);
        }
        newline?;
        line.clear();
    }
}

/// Where the last line of `command[start..end]` starts, which is the line that closes a heredoc.
fn terminator_start(command: &str, start: usize, end: usize) -> usize {
    command
        .as_bytes()
        .get(start..end.saturating_sub(1))
        .and_then(|body| body.iter().rposition(|&byte| byte == b'\n'))
        .map_or(start, |newline| start + newline + 1)
}

/// Yield `(command_unit, body)` per command line that opens heredocs, quoted or not.
///
/// `command_unit` is the opener line from its owning simple command onward; `body` joins that
/// line's heredoc bodies without terminator lines. Stops at the first unparsable or unterminated
/// heredoc.
#[must_use]
pub fn iter_heredoc_bodies(command: &str) -> Vec<(String, String)> {
    if !command.contains("<<") {
        return Vec::new();
    }
    let mut results = Vec::new();
    let mut command_start = 0usize;
    while command_start < command.len() {
        let unit = scan_heredoc_command_unit(command, command_start);
        if unit.unknown_operator {
            return results;
        }
        if unit.specs.is_empty() {
            command_start = unit.end.saturating_add(1);
            continue;
        }
        let mut body_cursor = (unit.end + 1).min(command.len());
        let mut bodies = String::new();
        for spec in &unit.specs {
            let Some(close_end) = find_heredoc_close(
                command,
                body_cursor,
                &spec.delimiter,
                spec.strip_tabs,
                false,
            ) else {
                return results;
            };
            let term_start = terminator_start(command, body_cursor, close_end);
            bodies.push_str(&command[body_cursor..term_start]);
            body_cursor = close_end;
        }
        results.push((command[unit.owner_start..unit.end].to_owned(), bodies));
        command_start = body_cursor;
    }
    results
}

/// `(start, end)` byte offsets of every heredoc body (without terminator line), or `None` if an
/// opener cannot be parsed or a body is unterminated.
#[must_use]
pub(crate) fn heredoc_body_spans(command: &str) -> Option<Vec<(usize, usize)>> {
    let mut spans = Vec::new();
    let mut command_start = if command.contains("<<") {
        0
    } else {
        command.len()
    };
    while command_start < command.len() {
        let unit = scan_heredoc_command_unit(command, command_start);
        if unit.unknown_operator {
            return None;
        }
        let mut body_cursor = (unit.end + 1).min(command.len());
        let had_specs = !unit.specs.is_empty();
        for spec in unit.specs {
            let close_end = find_heredoc_close(
                command,
                body_cursor,
                &spec.delimiter,
                spec.strip_tabs,
                !spec.quoted,
            )?;
            spans.push((
                body_cursor,
                terminator_start(command, body_cursor, close_end),
            ));
            body_cursor = close_end;
        }
        command_start = if had_specs {
            body_cursor
        } else {
            unit.end.saturating_add(1)
        };
    }
    Some(spans)
}

fn inert_heredoc_body_ranges(command: &str, consumer_re: &Re) -> Vec<(usize, usize)> {
    let Some(last_opener_index) = command.rfind("<<") else {
        return Vec::new();
    };
    let mut ranges = Vec::new();
    let mut command_start = 0usize;
    while command_start <= last_opener_index {
        let unit = scan_heredoc_command_unit(command, command_start);
        if unit.unknown_operator {
            return Vec::new();
        }
        if unit.specs.is_empty() {
            if unit.end >= command.len() {
                break;
            }
            command_start = unit.end + 1;
            continue;
        }
        if unit.end >= command.len() {
            return Vec::new();
        }
        let mut body_cursor = unit.end + 1;
        let mut body_ranges = Vec::new();
        let all_quoted = unit.specs.iter().all(|s| s.quoted);
        let first_opener = unit.specs[0].opener_index;
        for spec in &unit.specs {
            let Some(close_end) = find_heredoc_close(
                command,
                body_cursor,
                &spec.delimiter,
                spec.strip_tabs,
                false,
            ) else {
                return Vec::new();
            };
            body_ranges.push((body_cursor, close_end));
            body_cursor = close_end;
        }
        let masked_opener = mask_simple_quotes(&command[command_start..unit.end]);
        let has_unsafe_opener = ["$(", "`", "<(", ">(", "(", ")", "{", "}"]
            .iter()
            .any(|m| masked_opener.contains(m));
        if all_quoted
            && !has_unsafe_opener
            && heredoc_feeds_only_inert_owner(
                command,
                command_start,
                unit.end,
                first_opener,
                &unit.operators,
                consumer_re,
            )
        {
            ranges.extend(body_ranges);
        }
        command_start = body_cursor;
    }
    ranges
}

fn replace_ranges(command: &str, ranges: &[(usize, usize)], keep_newlines: bool) -> String {
    if ranges.is_empty() {
        return command.to_owned();
    }
    let mut out = String::with_capacity(command.len());
    let mut previous = 0usize;
    for &(start, end) in ranges {
        out.push_str(&command[previous..start]);
        if keep_newlines {
            let newlines = command[start..end].bytes().filter(|&b| b == b'\n').count();
            for _ in 0..newlines {
                out.push('\n');
            }
        }
        previous = end;
    }
    out.push_str(&command[previous..]);
    out
}

/// Mask heredoc bodies that are provably inert data, keeping line counts.
#[must_use]
pub fn strip_inert_heredoc_bodies(command: &str, mask_code_consumers: bool) -> String {
    let re = if mask_code_consumers {
        &*INERT_HEREDOC_CONSUMER_RE
    } else {
        &*STRICT_INERT_HEREDOC_CONSUMER_RE
    };
    let ranges = inert_heredoc_body_ranges(command, re);
    replace_ranges(command, &ranges, true)
}

/// Drop provably inert heredoc bodies (keeping terminator lines) for approval scanners.
#[must_use]
pub fn mask_heredoc_bodies_for_shell_scan(command: &str, code_consumers: bool) -> String {
    let re = if code_consumers {
        &*INERT_HEREDOC_CONSUMER_RE
    } else {
        &*STRICT_INERT_HEREDOC_CONSUMER_RE
    };
    let ranges = inert_heredoc_body_ranges(command, re);
    let bodies: Vec<(usize, usize)> = ranges
        .into_iter()
        .map(|(start, end)| (start, terminator_start(command, start, end)))
        .collect();
    replace_ranges(command, &bodies, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iter_heredoc_bodies_matches_hermes() {
        assert_eq!(
            iter_heredoc_bodies("cat > gw.sh <<'EOF'\nhermes gateway restart\nEOF\nbash gw.sh"),
            vec![(
                "cat > gw.sh <<'EOF'".to_owned(),
                "hermes gateway restart\n".to_owned(),
            )]
        );
        assert_eq!(
            iter_heredoc_bodies(
                "echo hi; cat > gw.sh <<'EOF'\nhermes gateway restart\nEOF\nbash gw.sh"
            ),
            vec![(
                " cat > gw.sh <<'EOF'".to_owned(),
                "hermes gateway restart\n".to_owned(),
            )]
        );
        assert_eq!(
            iter_heredoc_bodies("cat <<'A' <<'B'\none\nA\ntwo\nB"),
            vec![("cat <<'A' <<'B'".to_owned(), "one\ntwo\n".to_owned())]
        );
        assert_eq!(
            iter_heredoc_bodies("cat <<''"),
            vec![("cat <<''".to_owned(), String::new())]
        );
        assert_eq!(iter_heredoc_bodies("cat <<'EOF'\nunterminated"), vec![]);
    }

    #[test]
    fn leading_ampersand_does_not_mask_heredoc_body() {
        for cmd in ["& cat <<'EOF'\nhello\nEOF", "&cat <<'EOF'\nhello\nEOF"] {
            assert_eq!(strip_inert_heredoc_bodies(cmd, true), cmd);
        }
    }
}
