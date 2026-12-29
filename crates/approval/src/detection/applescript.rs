//! `AppleScript` / JXA (`osascript` / `osacompile`) classification for the approval gate.
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/applescript.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::collections::BTreeSet;
use std::sync::LazyLock;

use ferrmes_redact::pattern::Flags;
use ferrmes_redact::python::is_space;

use crate::detection::ansi_c::expand_ansi_c_quotes;
use crate::detection::parser_budget::{BudgetResult, ScanOptions, StepKind, scan_shell};
use crate::detection::patterns::{
    deobfuscate_shell_word_for_detection, interpreter_family, iter_shell_command_word_spans,
    shell_command_segment, shell_segment_tokens,
};
use crate::detection::shell_heredoc::closing_line;
use crate::re::Re;

pub const OSASCRIPT_RISKY_DESCRIPTION: &str = "AppleScript can close or quit apps without saving, delete or move files, send keystrokes, or run shell commands (osascript)";
pub const OSASCRIPT_OPAQUE_DESCRIPTION: &str =
    "osascript program comes from a script file, pipe, carrier or expansion and cannot be reviewed";

static RISKY_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::with(
        concat!(
            r"\b(?:close|quit|delete|erase|trash|move|write|save|revert|empty|keystroke|click|restart|eject|kill)\b",
            r"|\bset\s+(?:the\s+)?(?:(?:every|first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth",
            r"|last|front|back|middle|some|-?\d+(?:st|nd|rd|th))\s+)?",
            r"(?:contents|text|value|data|paragraphs?|words?|characters?|attribute\s+runs?)\b",
            r"|\bshut\s*down\b|\blog\s*out\b|\bkey\s*code\b|\bperform\s+action\b|\bdon.?t\s+save\b",
            r"|\bdo\s+(?:shell\s+)?script\b|\b(?:run|load|store)\s+script\b|\bdo\s+javascript\b|\bexecute\b",
            r"|\bopen\s+for\s+access\b|\bset\s+eof\b|\breplacing\b|\bsaving\s+no\b|\bwithout\s+saving\b",
            r"|«",
        ),
        Flags::IGNORE_CASE,
    )
});

const CARRIERS: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "ksh",
    "dash",
    "fish",
    "csh",
    "tcsh",
    "ash",
    "eval",
    "source",
    ".",
    "xargs",
    "parallel",
    "ssh",
    "doas",
    "su",
    "watch",
    "script",
    "launchctl",
    "caffeinate",
    "arch",
    "sandbox-exec",
    "unbuffer",
    "perl",
    "ruby",
    "php",
    "node",
    "nodejs",
    "automator",
];

static HEREDOC_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::new(r#"<<(?P<dash>-?)[ \t]*(?P<q>['\"]?)(?P<delim>[^\s'\"<>;&|()]+)(?P=q)(?=[\s;&|<>)]|$)"#)
});

static OSASCRIPT_WORD_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::with(
        r"(?<![\w.-])osa(?:script|compile)(?![\w-]|\.(?!exe\b)\w)",
        Flags::IGNORE_CASE,
    )
});

static LAYOUT_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::with(
        r#""(?:\\.|[^"\\])*"?|\|[^|]*\|?|\(\*|--[^\n]*|#[^\n]*|¬"#,
        Flags::DOT_ALL,
    )
});

static BLOCK_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"\(\*|\*\)"));

static FIND_EXEC_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"(?:^|\s)-(?:exec|execdir|ok|okdir)\b"));

static ENV_SPLIT_FLAG_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"(?:^|\s)(?:-\w*S|--split-string)"));

static UNESCAPED_EXPAND_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"(?<!\\)(?:\\\\)*[$`]"));

static LINE_CONT_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"\\\r?\n"));

fn value_options_for(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "osascript" => Some(&["-l", "-s"]),
        "osacompile" => Some(&["-l", "-o", "-r", "-t", "-c"]),
        _ => None,
    }
}

fn program_name(word: &str) -> BudgetResult<String> {
    let last_seg = word.rsplit(['/', '\\']).next().unwrap_or(word);
    let a = deobfuscate_shell_word_for_detection(last_seg)?
        .trim_matches(['"', '\''])
        .to_lowercase();
    let a = a.strip_suffix(".exe").unwrap_or(&a).to_owned();
    let b_full = deobfuscate_shell_word_for_detection(word)?;
    let b = b_full
        .rsplit('/')
        .next()
        .unwrap_or(&b_full)
        .trim_matches(['"', '\''])
        .to_lowercase();
    let b = b.strip_suffix(".exe").unwrap_or(&b).to_owned();
    let mut names = vec![a, b];
    names.sort();
    names.dedup();
    if let Some(hit) = names.iter().find(|n| value_options_for(n).is_some()) {
        return Ok(hit.clone());
    }
    Ok(names.into_iter().next().unwrap_or_default())
}

fn mentions_osascript(text: &str) -> bool {
    let cleaned: String = text
        .chars()
        .filter(|&c| c != '"' && c != '\'' && c != '\\')
        .collect();
    OSASCRIPT_WORD_RE.is_match(&cleaned)
}

fn strip_layout(program: &str) -> String {
    let mut pieces = String::with_capacity(program.len());
    let mut i = 0usize;
    while let Some(place) = LAYOUT_RE.find(program, i).map(|found| found.place(0)) {
        pieces.push_str(&program[i..place.start]);
        let token = &program[place.clone()];
        i = place.end;
        if token.starts_with(['"', '|']) {
            pieces.push_str(token);
            continue;
        }
        pieces.push(' ');
        let mut depth = usize::from(token == "(*");
        while depth > 0 {
            let Some(place) = BLOCK_RE.find(program, i).map(|found| found.place(0)) else {
                return pieces;
            };
            if &program[place.clone()] == "(*" {
                depth += 1;
            } else {
                depth -= 1;
            }
            i = place.end;
        }
    }
    pieces.push_str(&program[i..]);
    pieces
}

fn runs_its_arguments(name: &str, args: &str) -> bool {
    if name == "find" {
        return FIND_EXEC_RE.is_match(args);
    }
    if name == "env" {
        return ENV_SPLIT_FLAG_RE.is_match(args);
    }
    CARRIERS.contains(&name) || interpreter_family(name).is_some()
}

fn expands(raw: &str) -> BudgetResult<bool> {
    for step in scan_shell(raw, 0, None, ScanOptions::default()) {
        let step = step?;
        if step.kind != StepKind::Quote
            && step.quote != Some('\'')
            && matches!(raw.as_bytes()[step.start], b'$' | b'`')
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn mask_redirect_targets(args: &str) -> BudgetResult<String> {
    let steps =
        scan_shell(args, 0, None, ScanOptions::default()).collect::<BudgetResult<Vec<_>>>()?;
    let mut masked_spans: Vec<(usize, usize)> = Vec::new();
    let mut k = 0usize;
    while k < steps.len() {
        let i = steps[k].start;
        let quote = steps[k].quote;
        k += 1;
        if quote.is_some() || args.as_bytes()[i] != b'>' {
            continue;
        }
        while k < steps.len()
            && steps[k].quote.is_none()
            && matches!(args.as_bytes()[steps[k].start], b'>' | b'|' | b'&')
        {
            k += 1;
        }
        while k < steps.len()
            && steps[k].quote.is_none()
            && matches!(args.as_bytes()[steps[k].start], b' ' | b'\t')
        {
            k += 1;
        }
        let first = k;
        while k < steps.len()
            && !(steps[k].quote.is_none()
                && matches!(
                    args.as_bytes()[steps[k].start],
                    b' ' | b'\t' | b'\n' | b';' | b'&' | b'|' | b'<' | b'>' | b'(' | b')'
                ))
        {
            k += 1;
        }
        if first == k {
            continue;
        }
        let start = steps[first].start;
        let end = steps[k - 1].end.unwrap_or(args.len());
        let word_end = (end + 1).min(args.len());
        let word_end = if args.is_char_boundary(word_end) {
            word_end
        } else {
            end
        };
        let word = &args[start..word_end];
        if !word.contains("$(") && !word.contains('`') {
            masked_spans.push((start, end));
        }
    }
    if masked_spans.is_empty() {
        return Ok(args.to_owned());
    }
    let mut out = String::with_capacity(args.len());
    let mut prev = 0usize;
    for (s, e) in masked_spans {
        if s >= prev {
            out.push_str(&args[prev..s]);
            for _ in args[s..e].chars() {
                out.push(' ');
            }
            prev = e;
        }
    }
    out.push_str(&args[prev..]);
    Ok(out)
}

fn heredoc_operator(args: &str) -> BudgetResult<Option<(String, bool, bool)>> {
    for step in scan_shell(args, 0, None, ScanOptions::default()) {
        let step = step?;
        let i = step.start;
        if step.kind == StepKind::Char
            && step.quote.is_none()
            && args[i..].starts_with("<<")
            && !args[i..].starts_with("<<<")
            && (i == 0 || args.as_bytes()[i - 1] != b'<')
        {
            let Some(operator) = HEREDOC_RE.match_at(args, i) else {
                return Ok(None);
            };
            let part = |name| operator.named(name).map_or("", |part| part.as_str());
            return Ok(Some((
                part("delim").to_owned(),
                !part("q").is_empty(),
                !part("dash").is_empty(),
            )));
        }
    }
    Ok(None)
}

fn heredoc_body(
    text: &str,
    after: usize,
    delim: &str,
    strip_tabs: bool,
) -> (String, (usize, usize)) {
    let Some(newline) = text[after..].find('\n') else {
        return (String::new(), (text.len(), text.len()));
    };
    let start = after + newline + 1;
    match closing_line(text, start, delim, strip_tabs) {
        Some(line) => (text[start..line.start].to_owned(), (start, line.end)),
        None => (text[start..].to_owned(), (start, text.len())),
    }
}

struct OsascriptProgram {
    text: String,
    opaque: bool,
    jxa: bool,
    heredoc: Option<(String, bool, bool)>,
}

#[expect(
    clippy::too_many_lines,
    reason = "direct 1-for-1 port of Hermes _osascript_program option parser"
)]
fn osascript_program(args: &str, value_options: &[&str]) -> BudgetResult<OsascriptProgram> {
    let Some(tokens) = shell_segment_tokens(args, 0) else {
        return Ok(OsascriptProgram {
            text: String::new(),
            opaque: true,
            jxa: false,
            heredoc: None,
        });
    };
    let mut pieces: Vec<String> = Vec::new();
    let mut heredoc: Option<(String, bool, bool)> = None;
    let mut jxa = false;
    let mut opaque = false;
    for step in scan_shell(args, 0, None, ScanOptions::default()) {
        let step = step?;
        let i = step.start;
        if step.kind == StepKind::Char
            && step.quote.is_none()
            && args.as_bytes()[i] == b'<'
            && !args[i..].starts_with("<<")
            && (i == 0 || args.as_bytes()[i - 1] != b'<')
        {
            opaque = true;
            break;
        }
    }

    let mut i = 0usize;
    while i < tokens.len() {
        let token = tokens[i].as_str();
        let nxt = tokens.get(i + 1).map_or("", String::as_str);
        if token.chars().all(is_space) {
            i += 1;
            continue;
        }
        if matches!(token, ">" | ">>" | ">|" | ">&")
            || ((token.bytes().all(|b| b.is_ascii_digit()) || token == "&") && nxt.starts_with('>'))
        {
            i += if token.starts_with('>') {
                if nxt == "&" || nxt == "|" { 3 } else { 2 }
            } else {
                1
            };
            continue;
        }
        if token == "<<<" {
            pieces.push(nxt.to_owned());
            i += 2;
            continue;
        }
        if token == "<<" {
            if heredoc.is_some() {
                opaque = true;
            }
            heredoc = heredoc_operator(args)?;
            if heredoc.is_none() {
                opaque = true;
            }
            i += if nxt == "-" { 3 } else { 2 };
            continue;
        }
        if token == "<" || token == "<>" {
            return Ok(OsascriptProgram {
                text: pieces.join(" "),
                opaque: true,
                jxa,
                heredoc,
            });
        }
        if token == "-e"
            || value_options.contains(&token)
            || (token.starts_with("-l") && token.len() > 2)
        {
            if token == "-e" {
                pieces.push(nxt.to_owned());
            }
            let language = if token == "-l" {
                nxt
            } else {
                token.strip_prefix("-l").unwrap_or_default()
            };
            if !language.is_empty() && !language.eq_ignore_ascii_case("applescript") {
                jxa = true;
            }
            i += if token.len() > 2 { 1 } else { 2 };
            continue;
        }
        if let Some(rest) = token.strip_prefix("-e")
            && !rest.is_empty()
        {
            pieces.push(rest.to_owned());
        } else if !token.starts_with('-') && (!pieces.is_empty() || heredoc.is_some()) {
            break;
        } else if token.starts_with("-i") || token == "-" || !token.starts_with('-') {
            return Ok(OsascriptProgram {
                text: pieces.join(" "),
                opaque: true,
                jxa,
                heredoc,
            });
        }
        i += 1;
    }
    if pieces.is_empty() && heredoc.is_none() {
        opaque = true;
    }
    Ok(OsascriptProgram {
        text: pieces.join("\n"),
        opaque,
        jxa,
        heredoc,
    })
}

fn classify_one(text: &str) -> BudgetResult<BTreeSet<&'static str>> {
    let mut found = BTreeSet::new();
    if !mentions_osascript(text) {
        return Ok(found);
    }
    let mut body_span: Option<(usize, usize)> = None;
    for word in iter_shell_command_word_spans(text) {
        let (start, end, word) = word?;
        if let Some((bs, be)) = body_span
            && start >= bs
            && start < be
        {
            continue;
        }
        let name = program_name(word)?;
        let segment = shell_command_segment(text, start)?;
        let args = segment.get(end - start..).unwrap_or("");
        let Some(val_opts) = value_options_for(&name) else {
            let opaque_match = (expands(word)?
                && (mentions_osascript(&segment)
                    || word.starts_with('$')
                    || word.starts_with('`')))
                || (mentions_osascript(args) && runs_its_arguments(&name, args));
            if opaque_match {
                found.insert(OSASCRIPT_OPAQUE_DESCRIPTION);
            }
            continue;
        };

        let mut prog = osascript_program(args, val_opts)?;
        if let Some((delim, quoted, strip_tabs)) = prog.heredoc {
            let (body, span) = heredoc_body(text, start + segment.len(), &delim, strip_tabs);
            body_span = Some(span);
            if !quoted && UNESCAPED_EXPAND_RE.is_match(&body) {
                prog.opaque = true;
            }
            prog.text.push('\n');
            prog.text.push_str(&body);
        }
        if prog.opaque || expands(&mask_redirect_targets(args)?)? {
            found.insert(OSASCRIPT_OPAQUE_DESCRIPTION);
        }
        if prog.jxa || RISKY_RE.is_match(&prog.text) || RISKY_RE.is_match(&strip_layout(&prog.text))
        {
            found.insert(OSASCRIPT_RISKY_DESCRIPTION);
        }
    }
    Ok(found)
}

/// Descriptions that apply to `text` (sorted); empty when every `osascript` run is visible & read-only.
pub(crate) fn classify_osascript(text: &str) -> BudgetResult<Vec<&'static str>> {
    let mut readings = Vec::new();
    let expanded = expand_ansi_c_quotes(text);
    for base in [text.to_owned(), expanded] {
        let joined = LINE_CONT_RE.replace_all(&base, |_| String::new());
        if !readings.contains(&base) {
            readings.push(base);
        }
        if !readings.contains(&joined) {
            readings.push(joined);
        }
    }
    let mut found = BTreeSet::new();
    for r in &readings {
        found.extend(classify_one(r)?);
    }
    Ok(found.into_iter().collect())
}
