//! Command-position normalization for the hardline floor (detection-only rewrites).
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/wrappers.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::cell::Cell;
use std::collections::HashSet;
use std::sync::LazyLock;

use ferrmes_redact::pattern::Flags;
use ferrmes_redact::python::is_space;

use crate::detection::DetectionEnv;
use crate::detection::env_split::env_split_payload;
use crate::detection::parser_budget::{BudgetResult, ScanOptions, StepKind, Visit, scan_shell};
use crate::detection::patterns::{
    RM_FLAG_PREFIX_RE, basename_posix, command_detection_variants,
    deobfuscate_shell_word_for_detection, execution_flag_findings, is_env_assignment,
    iter_shell_command_starts, iter_shell_command_word_spans, iter_top_level_shell_segments,
    read_shell_word, shell_command_segment, shell_segment_tokens, splice, strip_shell_word_syntax,
};
use crate::detection::quoted_newlines::mask_quoted_newlines;
use crate::detection::shell_heredoc::closing_line;
use crate::re::Re;

const WRAPPER_WORDS: &[&str] = &[
    "sudo", "doas", "env", "exec", "nohup", "setsid", "time", "command", "builtin", "nice",
    "ionice", "stdbuf", "timeout", "xargs", "prlimit", "flock", "unbuffer", "screen",
];

const MULTI_CALL_WORDS: &[&str] = &["busybox", "toybox"];

fn wrapper_leading_positionals(base: &str) -> usize {
    usize::from(base == "flock")
}

fn wrapper_str_operands(base: &str) -> &'static [&'static str] {
    match base {
        "sudo" => &[
            "-u",
            "-g",
            "-h",
            "-p",
            "-U",
            "-D",
            "-R",
            "-T",
            "-a",
            "-c",
            "-r",
            "-t",
            "--user",
            "--group",
            "--host",
            "--prompt",
            "--chdir",
            "--auth-type",
            "--login-class",
            "--role",
            "--type",
            "--chroot",
            "--command-timeout",
            "--other-user",
        ],
        "doas" => &["-u", "-C"],
        "env" => &[
            "-u",
            "-C",
            "-a",
            "-S",
            "--unset",
            "--chdir",
            "--argv0",
            "--split-string",
        ],
        "exec" => &["-a"],
        "flock" => &["-w", "-E", "--wait", "--timeout", "--conflict-exit-code"],
        "prlimit" => &["-p", "--pid", "-o", "--output"],
        "screen" => &["-S", "-c", "-e", "-h", "-p", "-s", "-t", "-T"],
        "ionice" => &["-c", "-p", "--class", "--pid"],
        "stdbuf" => &["-i", "-o", "-e", "--input", "--output", "--error"],
        "time" => &["-f", "-o", "--format", "--output"],
        "timeout" => &["-s", "-k", "--signal", "--kill-after"],
        "xargs" => &[
            "-a",
            "-d",
            "-E",
            "-I",
            "-L",
            "-n",
            "-P",
            "-s",
            "--arg-file",
            "--delimiter",
            "--max-args",
            "--max-procs",
            "--max-chars",
            "--process-slot-var",
        ],
        _ => &[],
    }
}

fn wrapper_num_operands(base: &str) -> &'static [&'static str] {
    match base {
        "sudo" => &["-C", "--close-from"],
        "nice" => &["-n", "--adjustment"],
        "ionice" => &["-n", "--classdata"],
        _ => &[],
    }
}

fn wrapper_query_options(base: &str) -> &'static [&'static str] {
    match base {
        "command" => &["-v", "-V"],
        "ionice" => &["-p", "--pid", "--pgid", "--uid"],
        "screen" => &["-r", "-x"],
        "sudo" => &[
            "-l",
            "--list",
            "-v",
            "--validate",
            "-K",
            "--remove-timestamp",
        ],
        _ => &[],
    }
}

const SUDO_LONG_FLAGS: &[&str] = &[
    "--askpass",
    "--background",
    "--bell",
    "--preserve-env",
    "--edit",
    "--set-home",
    "--help",
    "--login",
    "--reset-timestamp",
    "--non-interactive",
    "--preserve-groups",
    "--stdin",
    "--shell",
    "--version",
];

static SCREEN_LIST_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::whole(
        r"-(?:(?![ScehpstT])[A-Za-z])*?l[si][A-Za-z]*|-wipe",
        Flags::NONE,
    )
});

static LEADING_REDIRECT_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"[^\S\n]*+(?:\d+|&)?(?:>>|>&|>\||<>|<&|<<<|>|<)(?![<(])"));

static WRAPPER_DURATION_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::whole(
        r"\+?(?:(?i:inf(?:inity)?)|0[xX][0-9a-fA-F]+|(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?)[smhd]?",
        Flags::NONE,
    )
});

static WRAPPER_NUMBER_RE: LazyLock<Re> = LazyLock::new(|| Re::whole(r"[+-]?\d+", Flags::NONE));

const SU_VALUE_SHORT: &str = "sgGwu";
const SU_VALUE_LONG: &[&str] = &[
    "--shell",
    "--group",
    "--supp-group",
    "--whitelist-environment",
    "--user",
];
const SU_COMMAND_LONG: &[&str] = &["--command", "--session-command"];

const MAX_CARRIER_DEPTH: usize = 3;
const MAX_RM_OPERANDS: usize = 64;
const RM_OPERAND_SYNTAX: &str = ";|&()<>`";

static QUOTED_HEREDOC_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r#"<<-?[ \t]*(['"])([A-Za-z0-9_.-]+)\1([^\n]*)\n"#));

const LITERAL_HEREDOC_READERS: &[&str] = &["cat", "tee"];
const MAX_HEADER_CONTINUATIONS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OptionKind {
    Str,
    Num,
}

/// Getopt walk of a short-option bundle: `(leading_flags, first_valued_opt, attached_value)`.
pub(crate) fn short_bundle<'a>(base: &str, word: &'a str) -> (&'a str, Option<String>, &'a str) {
    let str_ops = wrapper_str_operands(base);
    let num_ops = wrapper_num_operands(base);
    let mut iter = word.char_indices();
    let Some((_, first)) = iter.next() else {
        return ("", None, "");
    };
    let after_first = first.len_utf8();
    for (byte_idx, ch) in iter {
        let opt = format!("-{ch}");
        if str_ops.contains(&opt.as_str()) || num_ops.contains(&opt.as_str()) {
            let next_idx = byte_idx + ch.len_utf8();
            return (&word[after_first..byte_idx], Some(opt), &word[next_idx..]);
        }
    }
    (&word[after_first..], None, "")
}

/// Full name of an abbreviated `sudo` long option (`--chd=x` -> `--chdir=x`).
#[must_use]
pub(crate) fn long_option(base: &str, word: &str) -> String {
    let (name, equals, value) = match word.find('=') {
        Some(pos) => (&word[..pos], "=", &word[pos + 1..]),
        None => (word, "", ""),
    };
    if base != "sudo" || !name.starts_with("--") {
        return word.to_owned();
    }
    let known: Vec<&str> = wrapper_str_operands("sudo")
        .iter()
        .chain(wrapper_num_operands("sudo"))
        .chain(wrapper_query_options("sudo"))
        .chain(SUDO_LONG_FLAGS)
        .copied()
        .filter(|o| o.starts_with("--"))
        .collect();
    if known.contains(&name) {
        return word.to_owned();
    }
    let mut hit: Option<&str> = None;
    for opt in known {
        if opt.starts_with(name) {
            if let Some(prev) = hit {
                if prev != opt {
                    return word.to_owned();
                }
            } else {
                hit = Some(opt);
            }
        }
    }
    if let Some(resolved) = hit {
        format!("{resolved}{equals}{value}")
    } else {
        word.to_owned()
    }
}

/// Offset after any leading redirections (operator and target word) at `pos`.
pub(crate) fn skip_redirects(command: &str, mut pos: usize) -> BudgetResult<usize> {
    while let Some(redirect) = LEADING_REDIRECT_RE.match_at(command, pos) {
        let (ws, we, _) = read_shell_word(command, redirect.place(0).end)?;
        if ws == we {
            return Ok(pos);
        }
        pos = we;
    }
    Ok(pos)
}

/// Whether `word` is an option of `base` owning the NEXT word.
#[must_use]
pub(crate) fn option_kind(base: &str, word: &str) -> Option<OptionKind> {
    let owned_opt: String;
    let opt = if word.starts_with("--") {
        word
    } else {
        let (_, maybe_opt, attached) = short_bundle(base, word);
        if !attached.is_empty() {
            return None;
        }
        owned_opt = maybe_opt?;
        owned_opt.as_str()
    };
    if wrapper_str_operands(base).contains(&opt) {
        Some(OptionKind::Str)
    } else if wrapper_num_operands(base).contains(&opt) {
        Some(OptionKind::Num)
    } else {
        None
    }
}

#[must_use]
pub(crate) fn is_query_option(base: &str, word: &str) -> bool {
    if base == "screen" && SCREEN_LIST_RE.is_match(word) {
        return true;
    }
    let queries = wrapper_query_options(base);
    if word.starts_with("--") {
        let head = word.split('=').next().unwrap_or(word);
        return queries.contains(&head);
    }
    let (flags, opt, _) = short_bundle(base, word);
    if let Some(ref o) = opt
        && queries.contains(&o.as_str())
    {
        return true;
    }
    flags.chars().any(|ch| {
        let s = format!("-{ch}");
        queries.contains(&s.as_str())
    })
}

fn is_env_split_option(base: &str, word: &str) -> bool {
    if base != "env" {
        return false;
    }
    if word.starts_with("--") {
        return word.split('=').next().unwrap_or(word) == "--split-string";
    }
    short_bundle(base, word).1.as_deref() == Some("-S")
}

fn program_after_double_dash(
    command: &str,
    base: &str,
    mut pos: usize,
    positionals: usize,
) -> BudgetResult<usize> {
    if base == "timeout" {
        let (_, end, word) = read_shell_word(command, pos)?;
        return Ok(if WRAPPER_DURATION_RE.is_match(word) {
            end
        } else {
            pos
        });
    }
    for _ in 0..positionals {
        let next_pos = skip_redirects(command, pos)?;
        pos = read_shell_word(command, next_pos)?.1;
    }
    Ok(pos)
}

fn is_leading_positional(base: &str, word: &str, remaining: usize) -> bool {
    remaining > 0 || (base == "timeout" && WRAPPER_DURATION_RE.is_match(word))
}

/// `re.split(r"[\\/]", path)[-1].lower()`
pub(crate) fn program_name(path: &str) -> String {
    path.rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_lowercase()
}

/// Offset where the real program after any leading wrappers begins (`start` when none).
pub(crate) fn wrapper_prefix_end(
    command: &str,
    start: usize,
    mut wrappers: Option<&mut Vec<usize>>,
) -> BudgetResult<usize> {
    let mut pos = start;
    let mut seen_prefix = false;

    loop {
        let after = skip_redirects(command, pos)?;
        if after != pos {
            pos = after;
            seen_prefix = true;
        }
        let (ws, we, word) = read_shell_word(command, pos)?;
        if ws == we {
            return Ok(start);
        }
        if is_env_assignment(word) {
            pos = we;
            seen_prefix = true;
            continue;
        }
        let base = program_name(&deobfuscate_shell_word_for_detection(word)?);
        if MULTI_CALL_WORDS.contains(&base.as_str()) {
            let (nws, nwe, nword) = read_shell_word(command, we)?;
            if nws == nwe || nword.starts_with('-') {
                return Ok(if seen_prefix { ws } else { start });
            }
            seen_prefix = true;
            pos = we;
            continue;
        }
        if !WRAPPER_WORDS.contains(&base.as_str()) {
            return Ok(if seen_prefix { ws } else { start });
        }
        let wrapper_start = if seen_prefix { ws } else { start };
        seen_prefix = true;
        pos = we;
        if let Some(ref mut list) = wrappers {
            list.push(ws);
        }
        let mut positionals = wrapper_leading_positionals(&base);
        loop {
            pos = skip_redirects(command, pos)?;
            let (ows, owe, raw_oword) = read_shell_word(command, pos)?;
            let oword = long_option(&base, raw_oword);
            if ows == owe || oword == "--" {
                pos = if ows == owe {
                    owe
                } else {
                    program_after_double_dash(command, &base, owe, positionals)?
                };
                break;
            }
            if oword.starts_with('-') && oword != "-" {
                if is_query_option(&base, &oword) {
                    return Ok(start);
                }
                if is_env_split_option(&base, &oword) {
                    return Ok(wrapper_start);
                }
                if oword.contains('=') {
                    pos = owe;
                    continue;
                }
                let Some(kind) = option_kind(&base, &oword) else {
                    pos = owe;
                    continue;
                };
                let (vws, vwe, value) = read_shell_word(command, owe)?;
                if vws == vwe {
                    pos = owe;
                    continue;
                }
                if kind == OptionKind::Num && !WRAPPER_NUMBER_RE.is_match(value) {
                    return Ok(start);
                }
                pos = vwe;
                continue;
            }
            if base == "env" && is_env_assignment(&oword) {
                pos = owe;
                continue;
            }
            if is_leading_positional(&base, &oword, positionals) {
                positionals = positionals.saturating_sub(1);
                pos = owe;
                continue;
            }
            break;
        }
    }
}

/// Blank every leading wrapper chain so the real verb sits at the `_CMDPOS` anchor.
pub(crate) fn strip_wrapper_prefixes(command: &str) -> BudgetResult<String> {
    let mut cuts = Vec::new();
    for start in iter_shell_command_starts(command) {
        let start = start?;
        let end = wrapper_prefix_end(command, start, None)?;
        if end > start {
            cuts.push((start, end, " "));
        }
    }
    cuts.sort_unstable();
    let mut last_end = 0;
    cuts.retain(|&(start, end, _)| {
        let keep = start >= last_end;
        if keep {
            last_end = end;
        }
        keep
    });
    Ok(splice(command, &cuts))
}

fn su_command_payload(args: &[String]) -> Option<String> {
    let mut index = 0usize;
    while index < args.len() {
        let token = &args[index];
        index += 1;
        if token == "--" {
            return None;
        }
        let (option, equals, value) = match token.find('=') {
            Some(pos) => (&token[..pos], true, &token[pos + 1..]),
            None => (token.as_str(), false, ""),
        };
        if SU_COMMAND_LONG.contains(&option) {
            return if equals {
                Some(value.to_owned())
            } else {
                args.get(index).cloned()
            };
        }
        if SU_VALUE_LONG.contains(&option) {
            if !equals {
                index += 1;
            }
            continue;
        }
        let mut chars = token.char_indices();
        let Some((_, '-')) = chars.next() else {
            continue;
        };
        let Some((_, second)) = chars.next() else {
            continue;
        };
        if !second.is_ascii_alphabetic() || token[2..].contains('\n') {
            continue;
        }
        for (byte_idx, ch) in token.char_indices().skip(1) {
            let next_idx = byte_idx + ch.len_utf8();
            if ch == 'c' {
                if next_idx < token.len() {
                    return Some(token[next_idx..].to_owned());
                }
                return args.get(index).cloned();
            }
            if SU_VALUE_SHORT.contains(ch) {
                if next_idx == token.len() {
                    index += 1;
                }
                break;
            }
        }
    }
    None
}

/// Gives each literal command string that `env -S`, `su -c`, `runuser -c` or a shell `-c` would run to `visit`.
fn carried_payloads(command: &str, visit: Visit<'_>) -> BudgetResult<()> {
    execution_flag_findings(command, &mut |_, payload| match payload {
        Some(payload) if !payload.is_empty() => visit(payload),
        _ => Ok(()),
    })?;
    for segment in iter_top_level_shell_segments(command) {
        let segment = segment?;
        for word in iter_shell_command_word_spans(segment) {
            let (start, _, word) = word?;
            let name = program_name(&deobfuscate_shell_word_for_detection(word)?);
            if !matches!(name.as_str(), "env" | "su" | "runuser") {
                continue;
            }
            let carrier = shell_command_segment(segment, start)?;
            let Some(tokens) = shell_segment_tokens(&carrier, 0) else {
                continue;
            };
            let payload = if name == "env" {
                env_split_payload(&tokens, 0, false, None)?
            } else {
                su_command_payload(tokens.get(1..).unwrap_or_default())
            };
            if let Some(payload) = payload
                && !payload.is_empty()
            {
                visit(&payload)?;
            }
        }
    }
    Ok(())
}

/// Gives the detection variants of the literal command strings that `command` carries to `visit`, down to a limited
/// depth.
pub(crate) fn carried_command_variants(
    command: &str,
    env: &DetectionEnv,
    capped: Option<&Cell<bool>>,
    visit: Visit<'_>,
) -> BudgetResult<()> {
    let mut seen = HashSet::from([command.to_owned()]);
    let mut frontier = vec![command.to_owned()];
    for _ in 0..MAX_CARRIER_DEPTH {
        let mut nested = Vec::new();
        for source in &frontier {
            carried_payloads(source, &mut |payload| {
                if !seen.insert(payload.to_owned()) {
                    return Ok(());
                }
                command_detection_variants(payload, env, 0, capped, true, visit)?;
                let payload = blank_literal_heredoc_bodies(payload);
                let peeled = strip_wrapper_prefixes(&payload)?;
                nested.push(payload);
                command_detection_variants(&peeled, env, 0, capped, true, visit)?;
                if seen.insert(peeled.clone()) {
                    nested.push(peeled);
                }
                Ok(())
            })?;
        }
        frontier = nested;
    }
    Ok(())
}

/// Gives the shared detection variants, and the hardline-only wrapper-peeling and carried-payload projections, to
/// `visit`.
pub(crate) fn hardline_detection_variants(
    command: &str,
    env: &DetectionEnv,
    capped: Option<&Cell<bool>>,
    visit: Visit<'_>,
) -> BudgetResult<()> {
    let mut seen: HashSet<String> = HashSet::new();
    let masked = blank_literal_heredoc_bodies(&mask_quoted_newlines(command)?);
    let stripped = strip_wrapper_prefixes(&masked)?;

    let mut with_dequoted = |variant: &str| {
        let dequoted = if variant.to_lowercase().contains("rm") {
            Some(dequote_rm_operands(variant)?)
        } else {
            None
        };
        for candidate in [Some(variant), dequoted.as_deref()].into_iter().flatten() {
            if seen.insert(candidate.to_owned()) {
                visit(candidate)?;
            }
        }
        Ok(())
    };
    command_detection_variants(command, env, 0, capped, true, &mut with_dequoted)?;
    if stripped != masked {
        command_detection_variants(&stripped, env, 0, capped, true, &mut with_dequoted)?;
        carried_command_variants(&stripped, env, capped, &mut with_dequoted)?;
    }
    carried_command_variants(
        &blank_literal_heredoc_bodies(command),
        env,
        capped,
        &mut with_dequoted,
    )
}

fn blank_literal_heredoc_bodies(command: &str) -> String {
    let spans = literal_heredoc_bodies(command);
    if spans.is_empty() {
        return command.to_owned();
    }
    let mut result = command.to_owned();
    for (start, end) in spans.into_iter().rev() {
        let replacement: String = result[start..end]
            .chars()
            .map(|c| if c == '\n' { '\n' } else { ' ' })
            .collect();
        result.replace_range(start..end, &replacement);
    }
    result
}

/// `variant` with each quoted operand word of an `rm` command quote-removed.
pub(crate) fn dequote_rm_operands(variant: &str) -> BudgetResult<String> {
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut cursor = 0usize;
    for prefix in RM_FLAG_PREFIX_RE.find_all(variant) {
        let mut pos = prefix.place(0).end;
        if pos < cursor {
            continue;
        }
        for _ in 0..MAX_RM_OPERANDS {
            let (word_start, word_end, word) = read_shell_word(variant, pos)?;
            if word_start == word_end {
                break;
            }
            if word.contains(['\'', '"']) && !has_quoted_glob(word)? {
                let plain = strip_shell_word_syntax(word)?;
                if !plain.is_empty()
                    && !plain.contains(|c| is_space(c) || RM_OPERAND_SYNTAX.contains(c))
                {
                    edits.push((word_start, word_end, plain));
                }
            }
            pos = word_end;
        }
        cursor = pos;
    }
    let edits: Vec<(usize, usize, &str)> = edits
        .iter()
        .map(|(start, end, text)| (*start, *end, text.as_str()))
        .collect();
    Ok(splice(variant, &edits))
}

/// A quoted glob character is a literal name (`"$HOME"/"*"`): without its quotes it would be a glob.
fn has_quoted_glob(word: &str) -> BudgetResult<bool> {
    for step in scan_shell(word, 0, None, ScanOptions::default()) {
        let step = step?;
        if step.kind == StepKind::Char
            && step.quote.is_some()
            && word[step.start..].starts_with(['*', '?', '['])
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn continues(line: &str) -> bool {
    let trimmed = line.trim_end_matches('\\');
    (line.len() - trimmed.len()) % 2 == 1
}

/// Spans of quoted-delimiter heredoc bodies that a literal reader (`cat`/`tee`) only copies.
#[must_use]
pub(crate) fn literal_heredoc_bodies(command: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut cursor = 0usize;
    for heredoc in QUOTED_HEREDOC_RE.find_all(command) {
        let whole = heredoc.place(0);
        if whole.start < cursor {
            continue;
        }
        let line_start = command[..whole.start].rfind('\n').map_or(0, |p| p + 1);
        let reader = command[line_start..whole.start]
            .rsplit([';', '&', '|', '('])
            .next()
            .and_then(|stage| stage.split(is_space).find(|word| !word.is_empty()))
            .map(|word| basename_posix(word).to_lowercase());
        if !reader.is_some_and(|name| LITERAL_HEREDOC_READERS.contains(&name.as_str())) {
            continue;
        }
        let mut header = heredoc.get(3).map_or("", |m| m.as_str()).to_owned();
        let mut body_start = whole.end;
        for _ in 0..=MAX_HEADER_CONTINUATIONS {
            if !continues(&header) || header.contains(['|', ';', '&']) {
                break;
            }
            // After a continuation on the last line of the command the body starts past its end.
            let rest = command.get(body_start..).unwrap_or("");
            let line = rest.split('\n').next().unwrap_or(rest);
            header.pop();
            header.push_str(line);
            body_start = body_start.min(command.len()) + line.len() + 1;
        }
        if header.contains(['|', ';', '&']) || continues(&header) || body_start > command.len() {
            continue;
        }
        let delimiter = heredoc.get(2).map_or("", |m| m.as_str());
        let strip_tabs = command[whole].starts_with("<<-");
        let closer = closing_line(command, body_start, delimiter, strip_tabs);
        cursor = closer.as_ref().map_or(command.len(), |line| line.end);
        spans.push((body_start, closer.map_or(cursor, |line| line.start)));
    }
    spans
}
