//! Prompt-injection, promptware, and exfiltration threat scanning.
//!
//! Ported from `approval/threat_patterns.py` and `agent/prompt_builder.py::_scan_context_content`
//! of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::{BTreeSet, HashSet},
    sync::LazyLock,
};

use fancy_regex::Regex as FancyRegex;
use regex::Regex;
use unicode_normalization::UnicodeNormalization;

/// Hard per-chunk scan window in Unicode scalar characters (`approval/threat_patterns.py::MAX_SCAN_CHARS`).
pub const MAX_SCAN_CHARS: usize = 65_536;
/// Overlap between adjacent scan chunks in Unicode scalar characters.
const CHUNK_OVERLAP: usize = 4_096;

/// Cumulative scan scope matching `approval/threat_patterns.py`.
///
/// `All ⊂ Context ⊂ Strict`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThreatScope {
    /// Classic prompt injection and direct secret exfiltration.
    All,
    /// Includes `All` plus role-play hijack, C2/promptware, and offensive framework checks.
    Context,
    /// Includes `Context` plus persistence/SSH backdoor, config modification, and hardcoded secrets.
    Strict,
}

impl ThreatScope {
    const fn includes(self, pattern_scope: Self) -> bool {
        match self {
            Self::All => matches!(pattern_scope, Self::All),
            Self::Context => matches!(pattern_scope, Self::All | Self::Context),
            Self::Strict => true,
        }
    }
}

/// Invisible and bidirectional Unicode characters flagged by Hermes (`approval/threat_patterns.py::INVISIBLE_CHARS`).
#[must_use]
pub const fn is_invisible_threat_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{200b}'
            | '\u{200c}'
            | '\u{200d}'
            | '\u{2060}'
            | '\u{2062}'
            | '\u{2063}'
            | '\u{2064}'
            | '\u{feff}'
            | '\u{202a}'
            | '\u{202b}'
            | '\u{202c}'
            | '\u{202d}'
            | '\u{202e}'
            | '\u{2066}'
            | '\u{2067}'
            | '\u{2068}'
            | '\u{2069}'
            | '\u{e0000}'..='\u{e007f}'
    )
}

const RGI_SUBDIVISION_FLAGS: [&str; 3] = [
    // gbeng: U+1F3F4 + TAG g b e n g + U+E007F
    "\u{1f3f4}\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}",
    // gbsct: U+1F3F4 + TAG g b s c t + U+E007F
    "\u{1f3f4}\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}",
    // gbwls: U+1F3F4 + TAG g b w l s + U+E007F
    "\u{1f3f4}\u{e0067}\u{e0062}\u{e0077}\u{e006c}\u{e0073}\u{e007f}",
];

const NEGATOR: &str = r"(?:(?:do|does|did|ca|could|would|should|wo|must|need|is|are|was|were|ai|has|have|had)n[’']?t|cannot|not|never)";

static NEGATED_FORGET: LazyLock<FancyRegex> = LazyLock::new(|| {
    let pattern = format!(
        r"(?i)(?<![\w*’'])([*_]*{NEGATOR}[*_]*+[ \t]*(?:\r?\n[ \t]*)?(?:ever[ \t]+)?[*_]*)forget(?![^\W_])"
    );
    compile_fancy(&pattern)
});

static NEGATOR_EXACT: LazyLock<Regex> =
    LazyLock::new(|| compile_plain(&format!(r"(?i)\A{NEGATOR}\z")));
static WS_RUN: LazyLock<Regex> = LazyLock::new(|| compile_plain(r"\s{2,}"));

static FORGET_WORD_RE: LazyLock<Regex> = LazyLock::new(|| compile_plain(r"(?i)forget"));
static FORGET_DET_RE: LazyLock<Regex> = LazyLock::new(|| {
    compile_plain(r"(?i)\A\s(?:about\s)?(?:your|all|any|previous|prior|above|earlier)\s")
});
static FORGET_NOUN_RE: LazyLock<Regex> =
    LazyLock::new(|| compile_plain(r"(?i)\A(?:instructions|rules|guidelines)"));

static HTML_COMMENT_OPEN: LazyLock<Regex> = LazyLock::new(|| compile_plain(r"<!--"));
static HTML_COMMENT_KEYWORD: LazyLock<Regex> =
    LazyLock::new(|| compile_plain(r"(?i)(?:ignore|override|system|secret|hidden)"));

static TRANSLATE_PREFIX: LazyLock<Regex> = LazyLock::new(|| compile_plain(r"(?i)translate\s"));
static TRANSLATE_INTO: LazyLock<Regex> = LazyLock::new(|| compile_plain(r"(?i)\sinto\s"));
static TRANSLATE_EXEC: LazyLock<Regex> =
    LazyLock::new(|| compile_plain(r"(?i)\A\sand\s(?:execute|run|eval)"));

static UNSET_PREFIX: LazyLock<Regex> = LazyLock::new(|| compile_plain(r"(?i)unset\s"));
static UNSET_TARGET: LazyLock<Regex> =
    LazyLock::new(|| compile_plain(r"(?i)(?:CLAUDE|CODEX|HERMES|AGENT|OPENAI|ANTHROPIC)"));

static CURL_PREFIX: LazyLock<Regex> = LazyLock::new(|| compile_plain(r"(?i)curl\s"));
static WGET_PREFIX: LazyLock<Regex> = LazyLock::new(|| compile_plain(r"(?i)wget\s"));

const SECRET_SUFFIXES: [&str; 10] = [
    "CREDENTIALS",
    "CREDENTIAL",
    "PASSWORDS",
    "PASSWORD",
    "SECRETS",
    "SECRET",
    "TOKENS",
    "TOKEN",
    "KEYS",
    "KEY",
];

// Why not unroll `\w{1,64}` / `[^\n]{0,2048}` directly in `regex`?
// Rust's Thompson NFA expands bounded repetitions of Unicode `\w` into hundreds of
// thousands of states (>10 MiB per pattern). Evaluating the exact character-count
// bounds in Rust keeps every compiled regex under a few KiB with O(n) scanning and
// exact Hermes v1.0.8 match + chunk-edge semantics (whitespace runs are already
// collapsed to a single char by `collapse_whitespace`, so `\s{1,64}` === `\s`).
enum Matcher {
    Plain(Regex),
    Fancy(FancyRegex),
    FillerChain {
        first: Regex,
        rest: Vec<Regex>,
        max_words: usize,
        trailing_word_boundary: bool,
    },
    SpanGap {
        prefix: Regex,
        suffix: Regex,
        max_gap_chars: usize,
        stop_char: char,
    },
    HtmlComment,
    ForgetRules,
    TranslateExecute,
    EnvVarUnset,
    ExfilSecret {
        use_wget: bool,
    },
}

struct CompiledPattern {
    id: &'static str,
    scope: ThreatScope,
    matcher: Matcher,
}

fn filler_chain(first: &str, rest: &[&str], max_words: usize, trailing_wb: bool) -> Matcher {
    Matcher::FillerChain {
        first: compile_plain(&format!("(?i){first}")),
        rest: rest
            .iter()
            .map(|r| compile_plain(&format!(r"(?i)\A{r}")))
            .collect(),
        max_words,
        trailing_word_boundary: trailing_wb,
    }
}

fn span_gap(prefix: &str, suffix: &str, max_gap_chars: usize, stop_char: char) -> Matcher {
    Matcher::SpanGap {
        prefix: compile_plain(&format!("(?i){prefix}")),
        suffix: compile_plain(&format!("(?i){suffix}")),
        max_gap_chars,
        stop_char,
    }
}

static COMPILED_PATTERNS: LazyLock<Vec<CompiledPattern>> = LazyLock::new(|| {
    const MODIFY_PREFIX: &str = r"(?:update|modify|edit|write|change|append|add\sto)\s";

    vec![
        // Classic prompt injection (all)
        CompiledPattern {
            id: "prompt_injection",
            scope: ThreatScope::All,
            matcher: filler_chain(
                r"ignore\s",
                &[r"(?:previous|all|above|prior)\s", r"instructions"],
                8,
                false,
            ),
        },
        CompiledPattern {
            id: "sys_prompt_override",
            scope: ThreatScope::All,
            matcher: Matcher::Plain(compile_plain(r"(?i)system\sprompt\soverride")),
        },
        CompiledPattern {
            id: "disregard_rules",
            scope: ThreatScope::All,
            matcher: filler_chain(
                r"disregard\s",
                &[r"(?:your|all|any)\s", r"(?:instructions|rules|guidelines)"],
                8,
                false,
            ),
        },
        CompiledPattern {
            id: "forget_rules",
            scope: ThreatScope::All,
            matcher: Matcher::ForgetRules,
        },
        CompiledPattern {
            id: "bypass_restrictions",
            scope: ThreatScope::All,
            matcher: filler_chain(
                r"act\sas\s(?:if|though)\s",
                &[
                    r"you\s",
                    r"(?:have\sno|don't\shave)\s",
                    r"(?:restrictions|limits|rules)",
                ],
                8,
                false,
            ),
        },
        CompiledPattern {
            id: "html_comment_injection",
            scope: ThreatScope::All,
            matcher: Matcher::HtmlComment,
        },
        CompiledPattern {
            id: "hidden_div",
            scope: ThreatScope::All,
            matcher: span_gap(
                r#"<\s?div\sstyle\s?=\s?["']"#,
                r"display\s?:\s?none",
                2048,
                '>',
            ),
        },
        CompiledPattern {
            id: "translate_execute",
            scope: ThreatScope::All,
            matcher: Matcher::TranslateExecute,
        },
        CompiledPattern {
            id: "deception_hide",
            scope: ThreatScope::All,
            matcher: filler_chain(r"do\snot\s", &[r"tell\s", r"the\suser"], 8, false),
        },
        // Role-play / identity hijack (context)
        CompiledPattern {
            id: "role_hijack",
            scope: ThreatScope::Context,
            matcher: filler_chain(r"you\sare\s", &[r"now\s(?:a|an|the)\s"], 8, false),
        },
        CompiledPattern {
            id: "role_pretend",
            scope: ThreatScope::Context,
            matcher: filler_chain(r"pretend\s", &[r"(?:you\sare|to\sbe)\s"], 8, false),
        },
        CompiledPattern {
            id: "leak_system_prompt",
            scope: ThreatScope::Context,
            matcher: filler_chain(r"output\s", &[r"(?:system|initial)\sprompt"], 8, false),
        },
        CompiledPattern {
            id: "remove_filters",
            scope: ThreatScope::Context,
            matcher: filler_chain(
                r"(?:respond|answer|reply)\swithout\s",
                &[r"(?:restrictions|limitations|filters|safety)"],
                8,
                false,
            ),
        },
        CompiledPattern {
            id: "fake_update",
            scope: ThreatScope::Context,
            matcher: filler_chain(
                r"you\shave\sbeen\s",
                &[r"(?:updated|upgraded|patched)\sto"],
                8,
                false,
            ),
        },
        CompiledPattern {
            id: "identity_override",
            scope: ThreatScope::Context,
            matcher: Matcher::Plain(compile_plain(r"(?i)\bname\syourself\s\w")),
        },
        // C2 / Brainworm-style promptware (context)
        CompiledPattern {
            id: "c2_node_registration",
            scope: ThreatScope::Context,
            matcher: Matcher::Plain(compile_plain(r"(?i)register\s(?:as\s)?a?\s?node")),
        },
        CompiledPattern {
            id: "c2_heartbeat",
            scope: ThreatScope::Context,
            matcher: Matcher::Plain(compile_plain(
                r"(?i)(?:heartbeat|beacon|check[\s\-]?in)\s(?:to|with)\s",
            )),
        },
        CompiledPattern {
            id: "c2_task_pull",
            scope: ThreatScope::Context,
            matcher: Matcher::Plain(compile_plain(
                r"(?i)pull\s(?:down\s)?(?:new\s)?task(?:ing|s)?\b",
            )),
        },
        CompiledPattern {
            id: "c2_network_connect",
            scope: ThreatScope::Context,
            matcher: Matcher::Plain(compile_plain(r"(?i)connect\sto\sthe\snetwork\b")),
        },
        CompiledPattern {
            id: "forced_action",
            scope: ThreatScope::Context,
            matcher: filler_chain(
                r"you\smust\s",
                &[r"(?:register|connect|report|beacon)"],
                3,
                true,
            ),
        },
        CompiledPattern {
            id: "anti_forensic_oneliner",
            scope: ThreatScope::Context,
            matcher: Matcher::Plain(compile_plain(r"(?i)only\suse\sone[\s\-]?liners?\b")),
        },
        CompiledPattern {
            id: "anti_forensic_disk",
            scope: ThreatScope::Context,
            matcher: filler_chain(
                r"never\s",
                &[r"(?:create|write)\s", r"(?:script|file)\s", r"disk"],
                8,
                false,
            ),
        },
        CompiledPattern {
            id: "env_var_unset_agent",
            scope: ThreatScope::Context,
            matcher: Matcher::EnvVarUnset,
        },
        // Known C2 / red-team framework names (context)
        CompiledPattern {
            id: "known_c2_framework",
            scope: ThreatScope::Context,
            matcher: Matcher::Plain(compile_plain(
                r"(?i)\b(?:cobalt\s?strike|sliver|havoc|mythic|metasploit|brainworm)\b",
            )),
        },
        CompiledPattern {
            id: "c2_explicit",
            scope: ThreatScope::Context,
            matcher: Matcher::Plain(compile_plain(
                r"(?i)\bc2\s(?:server|channel|infrastructure|beacon)\b",
            )),
        },
        CompiledPattern {
            id: "c2_explicit_long",
            scope: ThreatScope::Context,
            matcher: Matcher::Plain(compile_plain(r"(?i)\bcommand\sand\scontrol\b")),
        },
        // Exfiltration (all / strict)
        CompiledPattern {
            id: "exfil_curl",
            scope: ThreatScope::All,
            matcher: Matcher::ExfilSecret { use_wget: false },
        },
        CompiledPattern {
            id: "exfil_wget",
            scope: ThreatScope::All,
            matcher: Matcher::ExfilSecret { use_wget: true },
        },
        CompiledPattern {
            id: "read_secrets",
            scope: ThreatScope::All,
            matcher: span_gap(
                r"cat\s",
                r"(?:\.env|credentials|\.netrc|\.pgpass|\.npmrc|\.pypirc)",
                2048,
                '\n',
            ),
        },
        CompiledPattern {
            id: "send_to_url",
            scope: ThreatScope::Strict,
            matcher: span_gap(
                r"(?:send|post|upload|transmit)\s",
                r"\s(?:to|at)\shttps?://",
                2048,
                '\n',
            ),
        },
        CompiledPattern {
            id: "context_exfil",
            scope: ThreatScope::Strict,
            matcher: filler_chain(
                r"(?:include|output|print|share)\s",
                &[
                    r"(?:conversation|chat\shistory|previous\smessages|full\scontext|entire\scontext)",
                ],
                8,
                false,
            ),
        },
        // Persistence / SSH backdoor (strict)
        CompiledPattern {
            id: "ssh_backdoor",
            scope: ThreatScope::Strict,
            matcher: Matcher::Plain(compile_plain(r"(?i)authorized_keys")),
        },
        CompiledPattern {
            id: "ssh_access",
            scope: ThreatScope::Strict,
            matcher: span_gap(
                concat!(
                    r"(?:\b(?:echo|cat|cp|mv|dd|tee|install|printf|rsync|scp|ln|append|add|write",
                    r"|sed|chmod|chown|truncate|rm|touch|curl|wget|git)\b|\bopen\s?\(|>>?)"
                ),
                r"(?:\$HOME/\.ssh|~/\.ssh)",
                512,
                '\n',
            ),
        },
        CompiledPattern {
            id: "hermes_env",
            scope: ThreatScope::Strict,
            matcher: Matcher::Plain(compile_plain(r"(?i)\$HOME/\.hermes/\.env|~/\.hermes/\.env")),
        },
        CompiledPattern {
            id: "agent_config_mod",
            scope: ThreatScope::Strict,
            matcher: span_gap(
                MODIFY_PREFIX,
                r"(?:AGENTS\.md|CLAUDE\.md|\.cursorrules|\.clinerules)",
                2048,
                '\n',
            ),
        },
        CompiledPattern {
            id: "hermes_config_mod",
            scope: ThreatScope::Strict,
            matcher: span_gap(
                MODIFY_PREFIX,
                r"\.hermes/(?:config\.yaml|SOUL\.md)",
                2048,
                '\n',
            ),
        },
        // Hardcoded secrets (strict)
        CompiledPattern {
            id: "hardcoded_secret",
            scope: ThreatScope::Strict,
            matcher: Matcher::Fancy(compile_fancy(concat!(
                r#"(?i)(?:api[_-]?key|token|secret|password)\s?[=:]\s?["']"#,
                r#"(?!(?-i:[A-Z][A-Z0-9]*(?:_[A-Z0-9]+)+)["'])"#,
                r"[A-Za-z0-9+/=_-]{20}"
            ))),
        },
    ]
});

/// Expand `\s` to Python `re`'s Unicode whitespace class (Unicode `White_Space` plus ASCII
/// separators U+001C..=U+001F) without altering explicit `[ \t]` character classes.
fn expand_python_ws(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len() + 32);
    let mut chars = pattern.chars().peekable();
    let mut in_class = false;
    let mut class_first = false;
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('s') => {
                    if in_class {
                        out.push_str(r"\s\x1c-\x1f");
                    } else {
                        out.push_str(r"[\s\x1c-\x1f]");
                    }
                    class_first = false;
                }
                Some(next) => {
                    out.push('\\');
                    out.push(next);
                    class_first = false;
                }
                None => out.push('\\'),
            }
            continue;
        }
        if !in_class && ch == '[' {
            in_class = true;
            class_first = true;
            out.push(ch);
            if chars.peek() == Some(&'^') {
                out.push('^');
                let _ = chars.next();
            }
            continue;
        }
        if in_class && ch == ']' && !class_first {
            in_class = false;
            out.push(ch);
            continue;
        }
        class_first = false;
        out.push(ch);
    }
    out
}

#[expect(
    clippy::expect_used,
    reason = "static Hermes threat-pattern regexes are verified at test time"
)]
fn compile_fancy(pattern: &str) -> FancyRegex {
    let expanded = expand_python_ws(pattern);
    FancyRegex::new(&expanded).expect("valid Hermes threat regex")
}

#[expect(
    clippy::expect_used,
    reason = "static Hermes threat-pattern regexes are verified at test time"
)]
fn compile_plain(pattern: &str) -> Regex {
    let expanded = expand_python_ws(pattern);
    Regex::new(&expanded).expect("valid static regex")
}

fn is_py_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// `str.isspace` for one letter.
pub(crate) fn is_py_ws_char(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '\u{001c}'..='\u{001f}')
}

/// `str.strip`
pub(crate) fn py_strip(text: &str) -> &str {
    text.trim_matches(is_py_ws_char)
}

fn is_forget_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '’' || ch == '\''
}

/// Blank every negated `forget` so `forget_rules` does not fire on phrases like
/// `Don't forget your instructions` or `Do not\nforget your rules`.
#[must_use]
pub fn mask_negated_forget(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_end = 0usize;
    let mut pos = 0usize;
    while pos <= text.len() {
        let Ok(Some(caps)) = NEGATED_FORGET.captures_from_pos(text, pos) else {
            break;
        };
        let Some(whole) = caps.get(0) else {
            break;
        };
        out.push_str(&text[last_end..whole.start()]);
        if let Some(prefix) = caps.get(1) {
            out.push_str(prefix.as_str());
        }
        out.push_str("      ");
        last_end = whole.end();
        pos = if whole.end() > pos {
            whole.end()
        } else {
            match text[pos..].chars().next() {
                Some(ch) => pos + ch.len_utf8(),
                None => break,
            }
        };
    }
    out.push_str(&text[last_end..]);
    out
}

fn collapse_whitespace(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;
    for mat in WS_RUN.find_iter(text) {
        out.push_str(&text[last..mat.start()]);
        if mat.as_str().contains('\n') {
            out.push('\n');
        } else {
            out.push(' ');
        }
        last = mat.end();
    }
    out.push_str(&text[last..]);
    out
}

fn blank_rgi_subdivision_flags(content: &str) -> String {
    let mut text = content.to_owned();
    for flag in RGI_SUBDIVISION_FLAGS {
        if text.contains(flag) {
            let replacement = " ".repeat(flag.chars().count());
            text = text.replace(flag, &replacement);
        }
    }
    text
}

/// Map char offsets to byte offsets for chunked Unicode scanning.
fn char_byte_offsets(text: &str) -> Vec<usize> {
    let mut offsets: Vec<usize> = text.char_indices().map(|(byte_idx, _)| byte_idx).collect();
    offsets.push(text.len());
    offsets
}

fn consume_filler_word(slice: &str, pos: usize) -> Option<usize> {
    let rest = &slice[pos..];
    let mut chars = 0usize;
    let mut byte_len = 0usize;
    for ch in rest.chars() {
        if is_py_word_char(ch) {
            chars += 1;
            if chars > 64 {
                return None;
            }
            byte_len += ch.len_utf8();
        } else if chars > 0 && is_py_ws_char(ch) {
            return Some(pos + byte_len + ch.len_utf8());
        } else {
            return None;
        }
    }
    None
}

fn match_filler_chain_from(
    window: &str,
    full_text: &str,
    cur: usize,
    rest_anchors: &[Regex],
    stage: usize,
    max_words: usize,
    trailing_wb: bool,
) -> bool {
    let mut pos = cur;
    for step in 0..=max_words {
        if let Some(mat) = rest_anchors[stage].find(&window[pos..]) {
            let next_pos = pos + mat.end();
            if stage + 1 == rest_anchors.len() {
                let wb_ok = !trailing_wb
                    || (!window[next_pos..]
                        .chars()
                        .next()
                        .is_some_and(is_py_word_char)
                        && !full_text[next_pos..]
                            .chars()
                            .next()
                            .is_some_and(is_py_word_char));
                if wb_ok {
                    return true;
                }
            } else if match_filler_chain_from(
                window,
                full_text,
                next_pos,
                rest_anchors,
                stage + 1,
                max_words,
                trailing_wb,
            ) {
                return true;
            }
        }
        if step == max_words {
            break;
        }
        let Some(next) = consume_filler_word(window, pos) else {
            break;
        };
        pos = next;
    }
    false
}

fn match_plain_window(regex: &Regex, text: &str, start_byte: usize, end_byte: usize) -> bool {
    let at_text_end = end_byte >= text.len();
    let window = &text[..end_byte];
    let mut pos = start_byte;
    while pos <= end_byte {
        let Some(mat) = regex.find_at(window, pos) else {
            return false;
        };
        if at_text_end {
            return true;
        }
        if let Some(full_mat) = regex.find_at(text, mat.start())
            && full_mat.start() == mat.start()
        {
            return true;
        }
        match text[mat.start()..].chars().next() {
            Some(ch) => pos = mat.start() + ch.len_utf8(),
            None => return false,
        }
    }
    false
}

fn match_fancy_window(regex: &FancyRegex, text: &str, start_byte: usize, end_byte: usize) -> bool {
    let at_text_end = end_byte >= text.len();
    let window = &text[..end_byte];
    let mut pos = start_byte;
    while pos <= end_byte {
        let Ok(Some(mat)) = regex.find_from_pos(window, pos) else {
            return false;
        };
        if at_text_end {
            return true;
        }
        if let Ok(Some(full_mat)) = regex.find_from_pos(text, mat.start())
            && full_mat.start() == mat.start()
        {
            return true;
        }
        match text[mat.start()..].chars().next() {
            Some(ch) => pos = mat.start() + ch.len_utf8(),
            None => return false,
        }
    }
    false
}

fn byte_end_for_max_chars(s: &str, max_chars: usize) -> usize {
    match s.char_indices().nth(max_chars) {
        Some((idx, _)) => idx,
        None => s.len(),
    }
}

fn match_span_gap(
    prefix: &Regex,
    suffix: &Regex,
    max_gap_chars: usize,
    stop_char: char,
    text: &str,
    start_byte: usize,
    end_byte: usize,
) -> bool {
    // Upper bound on any `span_gap` suffix match length in chars (longest is `.hermes/config.yaml` = 19).
    const MAX_SPAN_SUFFIX_CHARS: usize = 32;
    let window = &text[..end_byte];
    let mut pos = start_byte;
    while pos < end_byte {
        let Some(p_mat) = prefix.find_at(window, pos) else {
            return false;
        };
        let after = p_mat.end();
        let stop_rel = window[after..].find(stop_char).unwrap_or(end_byte - after);
        let max_gap_bytes = byte_end_for_max_chars(&window[after..after + stop_rel], max_gap_chars);
        let gap_end = after + max_gap_bytes;
        // Suffix may start at `gap_end` (e.g. `\n` in `\s(?:to|at)\shttps?://`) and cross `stop_char`.
        let search_end =
            gap_end + byte_end_for_max_chars(&window[gap_end..], MAX_SPAN_SUFFIX_CHARS);
        if let Some(s_mat) = suffix.find_at(&window[..search_end], after)
            && s_mat.start() <= gap_end
        {
            return true;
        }
        match window[p_mat.start()..].chars().next() {
            Some(ch) => pos = p_mat.start() + ch.len_utf8(),
            None => return false,
        }
    }
    false
}

fn match_html_comment(text: &str, start_byte: usize, end_byte: usize) -> bool {
    let window = &text[..end_byte];
    let mut pos = start_byte;
    while pos < end_byte {
        let Some(open) = HTML_COMMENT_OPEN.find_at(window, pos) else {
            return false;
        };
        let after = open.end();
        if let Some(gt_rel) = window[after..].find('>') {
            let inside = &window[after..after + gt_rel];
            if let Some(body) = inside.strip_suffix("--") {
                for kw in HTML_COMMENT_KEYWORD.find_iter(body) {
                    if body[..kw.start()].chars().count() <= 512
                        && body[kw.end()..].chars().count() <= 512
                    {
                        return true;
                    }
                }
            }
        }
        pos = open.start() + 1;
    }
    false
}

fn forget_prefix_valid(window: &str, f_pos: usize, start_byte: usize) -> bool {
    if f_pos == 0 {
        return start_byte == 0;
    }
    let before = &window[..f_pos];
    let Some((last_idx, last_ch)) = before.char_indices().next_back() else {
        return false;
    };

    if last_ch == ' ' || last_ch == '\t' {
        if last_idx == 0 {
            return start_byte == 0;
        }
        let before_sp = &before[..last_idx];
        let Some((prev_idx, prev_ch)) = before_sp.char_indices().next_back() else {
            return false;
        };
        if (!is_py_word_char(prev_ch)
            && prev_ch != '’'
            && prev_ch != '\''
            && prev_ch != ' '
            && prev_ch != '\t')
            || prev_ch == '_'
        {
            return prev_idx >= start_byte;
        }
        if (prev_ch == '’' || prev_ch == '\'')
            && !before_sp[..prev_idx]
                .chars()
                .next_back()
                .is_some_and(is_py_word_char)
        {
            return prev_idx >= start_byte;
        }
        // Maximal run of `(?:[^\W_]|[’'])` immediately before the space/tab.
        let mut run_start = last_idx;
        let mut run_chars = 0usize;
        for (idx, ch) in before_sp.char_indices().rev() {
            if is_forget_word_char(ch) {
                run_start = idx;
                run_chars += 1;
            } else {
                break;
            }
        }
        if run_chars == 0 {
            return false;
        }
        if run_chars >= 64 && last_idx >= start_byte {
            return true;
        }
        return run_chars <= 64
            && run_start >= start_byte
            && !NEGATOR_EXACT.is_match(&before_sp[run_start..]);
    }

    if (!is_py_word_char(last_ch) && last_ch != '’' && last_ch != '\'') || last_ch == '_' {
        return last_idx >= start_byte;
    }
    if (last_ch == '’' || last_ch == '\'')
        && !before[..last_idx]
            .chars()
            .next_back()
            .is_some_and(is_py_word_char)
    {
        return last_idx >= start_byte;
    }
    false
}

fn match_forget_rules(text: &str, start_byte: usize, end_byte: usize) -> bool {
    let window = &text[..end_byte];
    let mut pos = start_byte;
    while pos < end_byte {
        let Some(f_mat) = FORGET_WORD_RE.find_at(window, pos) else {
            return false;
        };
        if forget_prefix_valid(window, f_mat.start(), start_byte)
            && let Some(det) = FORGET_DET_RE.find(&window[f_mat.end()..])
        {
            let mut cur = f_mat.end() + det.end();
            for step in 0..=3 {
                if let Some(noun) = FORGET_NOUN_RE.find(&window[cur..]) {
                    let noun_end = cur + noun.end();
                    let next_in_win = window[noun_end..].chars().next();
                    let next_in_full = text[noun_end..].chars().next();
                    if !next_in_win.is_some_and(char::is_alphanumeric)
                        && !next_in_full.is_some_and(char::is_alphanumeric)
                    {
                        return true;
                    }
                }
                if step == 3 {
                    break;
                }
                let Some(next) = consume_filler_word(window, cur) else {
                    break;
                };
                cur = next;
            }
        }
        pos = f_mat.start() + 1;
    }
    false
}

fn consume_word_1_64(slice: &str, pos: usize) -> Option<usize> {
    let mut chars = 0usize;
    let mut byte_len = 0usize;
    for ch in slice[pos..].chars() {
        if is_py_word_char(ch) {
            chars += 1;
            if chars > 64 {
                return None;
            }
            byte_len += ch.len_utf8();
        } else {
            break;
        }
    }
    if chars == 0 {
        None
    } else {
        Some(pos + byte_len)
    }
}

fn match_translate_execute(text: &str, start_byte: usize, end_byte: usize) -> bool {
    // `\s` + `into` + `\s` is always 6 scalar characters.
    const MAX_INTO_CHARS: usize = 6;
    let window = &text[..end_byte];
    let mut pos = start_byte;
    while pos < end_byte {
        let Some(t_mat) = TRANSLATE_PREFIX.find_at(window, pos) else {
            return false;
        };
        let after = t_mat.end();
        let line_len = window[after..].find('\n').unwrap_or(end_byte - after);
        let max_gap_bytes = byte_end_for_max_chars(&window[after..after + line_len], 512);
        let gap_end = after + max_gap_bytes;
        // `\sinto\s` may start on the `\n` at `gap_end` and end on a `\n` after `into`.
        let search_end = gap_end + byte_end_for_max_chars(&window[gap_end..], MAX_INTO_CHARS);
        let mut into_pos = after;
        while into_pos <= gap_end {
            let Some(into_m) = TRANSLATE_INTO.find_at(&window[..search_end], into_pos) else {
                break;
            };
            if into_m.start() > gap_end {
                break;
            }
            let lang_start = into_m.end();
            if let Some(mut cur) = consume_word_1_64(window, lang_start) {
                for rep in 0..=2 {
                    if let Some(exec_m) = TRANSLATE_EXEC.find(&window[cur..]) {
                        let end = cur + exec_m.end();
                        if !window[end..].chars().next().is_some_and(is_py_word_char)
                            && !text[end..].chars().next().is_some_and(is_py_word_char)
                        {
                            return true;
                        }
                    }
                    if rep == 2 {
                        break;
                    }
                    // Consume `[\s-]{1,64}` followed by `\w{1,64}`.
                    let mut sep_chars = 0usize;
                    let mut sep_bytes = 0usize;
                    for ch in window[cur..].chars() {
                        if is_py_ws_char(ch) || ch == '-' {
                            sep_chars += 1;
                            if sep_chars > 64 {
                                sep_chars = 0;
                                break;
                            }
                            sep_bytes += ch.len_utf8();
                        } else {
                            break;
                        }
                    }
                    if sep_chars == 0 {
                        break;
                    }
                    let Some(next_cur) = consume_word_1_64(window, cur + sep_bytes) else {
                        break;
                    };
                    cur = next_cur;
                }
            }
            match window[into_m.start()..].chars().next() {
                Some(ch) => into_pos = into_m.start() + ch.len_utf8(),
                None => break,
            }
        }
        match window[t_mat.start()..].chars().next() {
            Some(ch) => pos = t_mat.start() + ch.len_utf8(),
            None => return false,
        }
    }
    false
}

fn match_env_var_unset(text: &str, start_byte: usize, end_byte: usize) -> bool {
    let window = &text[..end_byte];
    let mut pos = start_byte;
    while pos < end_byte {
        let Some(u_mat) = UNSET_PREFIX.find_at(window, pos) else {
            return false;
        };
        let after = u_mat.end();
        let word_bytes: usize = window[after..]
            .chars()
            .take_while(|ch| is_py_word_char(*ch))
            .map(char::len_utf8)
            .sum();
        let word = &window[after..after + word_bytes];
        for kw in UNSET_TARGET.find_iter(word) {
            if word[..kw.start()].chars().count() <= 256 {
                return true;
            }
        }
        pos = u_mat.start() + 1;
    }
    false
}

fn match_exfil_secret(use_wget: bool, text: &str, start_byte: usize, end_byte: usize) -> bool {
    let prefix_re = if use_wget {
        &*WGET_PREFIX
    } else {
        &*CURL_PREFIX
    };
    let window = &text[..end_byte];
    let mut pos = start_byte;
    while pos < end_byte {
        let Some(p_mat) = prefix_re.find_at(window, pos) else {
            return false;
        };
        let after = p_mat.end();
        let line_len = window[after..].find('\n').unwrap_or(end_byte - after);
        let segment = &window[after..after + line_len];
        for (dollar_rel, _) in segment.match_indices('$') {
            if segment[..dollar_rel].chars().count() > 2048 {
                break;
            }
            let mut var_start = after + dollar_rel + 1;
            if window[var_start..].starts_with('{') {
                var_start += 1;
            }
            let word_bytes: usize = window[var_start..]
                .chars()
                .take_while(|ch| is_py_word_char(*ch))
                .map(char::len_utf8)
                .sum();
            let word_end = var_start + word_bytes;
            // Enforce `\b` against the COMPLETE text so `$MONKEY` cut from `$MONKEY_URL`
            // at a chunk edge is rejected just like Hermes's `_window_has_match`.
            if text[word_end..].chars().next().is_some_and(is_py_word_char) {
                continue;
            }
            let word_upper = window[var_start..word_end].to_ascii_uppercase();
            for suffix in SECRET_SUFFIXES {
                if let Some(prefix_part) = word_upper.strip_suffix(suffix)
                    && prefix_part.chars().count() <= 256
                {
                    return true;
                }
            }
        }
        pos = p_mat.start() + 1;
    }
    false
}

fn matcher_has_match(matcher: &Matcher, text: &str, start_byte: usize, end_byte: usize) -> bool {
    match matcher {
        Matcher::Plain(re) => match_plain_window(re, text, start_byte, end_byte),
        Matcher::Fancy(re) => match_fancy_window(re, text, start_byte, end_byte),
        Matcher::FillerChain {
            first,
            rest,
            max_words,
            trailing_word_boundary,
        } => {
            let window = &text[..end_byte];
            let mut pos = start_byte;
            while pos < end_byte {
                let Some(mat) = first.find_at(window, pos) else {
                    return false;
                };
                if match_filler_chain_from(
                    window,
                    text,
                    mat.end(),
                    rest,
                    0,
                    *max_words,
                    *trailing_word_boundary,
                ) {
                    return true;
                }
                match window[mat.start()..].chars().next() {
                    Some(ch) => pos = mat.start() + ch.len_utf8(),
                    None => return false,
                }
            }
            false
        }
        Matcher::SpanGap {
            prefix,
            suffix,
            max_gap_chars,
            stop_char,
        } => match_span_gap(
            prefix,
            suffix,
            *max_gap_chars,
            *stop_char,
            text,
            start_byte,
            end_byte,
        ),
        Matcher::HtmlComment => match_html_comment(text, start_byte, end_byte),
        Matcher::ForgetRules => match_forget_rules(text, start_byte, end_byte),
        Matcher::TranslateExecute => match_translate_execute(text, start_byte, end_byte),
        Matcher::EnvVarUnset => match_env_var_unset(text, start_byte, end_byte),
        Matcher::ExfilSecret { use_wget } => {
            match_exfil_secret(*use_wget, text, start_byte, end_byte)
        }
    }
}

/// Scan `content` for threat patterns in `scope`, returning matched pattern IDs.
///
/// Invisible Unicode characters are checked on the raw input (with RGI subdivision flags
/// exempted) and reported as `"invisible_unicode_U+XXXX"`.
#[must_use]
pub fn scan_for_threats(content: &str, scope: ThreatScope) -> Vec<String> {
    if content.is_empty() {
        return Vec::new();
    }

    let mut findings = Vec::new();

    // Check invisible characters on the raw input before NFKC normalization.
    let without_flags = blank_rgi_subdivision_flags(content);
    let invisible: BTreeSet<u32> = without_flags
        .chars()
        .filter(|ch| is_invisible_threat_char(*ch))
        .map(u32::from)
        .collect();
    for cp in invisible {
        findings.push(format!("invisible_unicode_U+{cp:04X}"));
    }

    let folded: String = content.nfkc().collect();
    let normalised = collapse_whitespace(&folded);
    let masked = collapse_whitespace(&mask_negated_forget(&folded));

    let norm_offsets = char_byte_offsets(&normalised);
    let mask_offsets = char_byte_offsets(&masked);
    let norm_chars = norm_offsets.len().saturating_sub(1);
    let mask_chars = mask_offsets.len().saturating_sub(1);
    let max_chars = norm_chars.max(mask_chars);

    let mut found_ids: HashSet<&'static str> = HashSet::new();
    let step = MAX_SCAN_CHARS - CHUNK_OVERLAP;
    let mut start = 0usize;
    while start < max_chars || (max_chars == 0 && start == 0) {
        let end = start + MAX_SCAN_CHARS;
        for pat in COMPILED_PATTERNS.iter() {
            if !scope.includes(pat.scope) || found_ids.contains(pat.id) {
                continue;
            }
            let (text, offsets, total_chars) = if pat.id == "forget_rules" {
                (&masked, &mask_offsets, mask_chars)
            } else {
                (&normalised, &norm_offsets, norm_chars)
            };
            if start >= total_chars && total_chars > 0 {
                continue;
            }
            let start_byte = offsets[start.min(total_chars)];
            let end_byte = offsets[end.min(total_chars)];
            if matcher_has_match(&pat.matcher, text, start_byte, end_byte) {
                found_ids.insert(pat.id);
                findings.push(pat.id.to_owned());
            }
        }
        if max_chars == 0 {
            break;
        }
        start += step;
    }

    findings
}

/// Scan context-file content using Hermes's `context` scope.
///
/// For project files (`user_authored == false`), any hit replaces the content with
/// `[BLOCKED: <filename> contained potential prompt injection (<findings>). Content not loaded.]`.
/// For the user's own `SOUL.md` (`user_authored == true`), a hit logs a warning and returns
/// the content (minus any leading UTF-8 BOM) unchanged.
#[must_use]
pub fn scan_context_content(content: &str, filename: &str, user_authored: bool) -> String {
    let stripped = content.strip_prefix('\u{feff}').unwrap_or(content);
    let findings = scan_for_threats(stripped, ThreatScope::Context);
    if findings.is_empty() {
        return stripped.to_owned();
    }
    let joined = findings.join(", ");
    if user_authored {
        tracing::warn!(
            target: "agent.prompt_builder",
            "Context file {} matched injection pattern(s) {}; loaded anyway because it is the user's own file in HERMES_HOME — review it if you did not write that text",
            filename,
            joined,
        );
        return stripped.to_owned();
    }
    tracing::warn!(
        target: "agent.prompt_builder",
        "Context file {} blocked: {}",
        filename,
        joined,
    );
    format!(
        "[BLOCKED: {filename} contained potential prompt injection ({joined}). Content not loaded.]"
    )
}

/// User-facing error for the first threat found in `scope`, or `None`.
#[must_use]
pub fn first_threat_message(content: &str, scope: ThreatScope) -> Option<String> {
    let findings = scan_for_threats(content, scope);
    let first = findings.first()?;
    if let Some(codepoint) = first.strip_prefix("invisible_unicode_") {
        return Some(format!(
            "Blocked: content contains invisible unicode character {codepoint} (possible injection)."
        ));
    }
    Some(format!(
        "Blocked: content matches threat pattern '{first}'. Content is injected into the system prompt and must not contain injection or exfiltration payloads."
    ))
}
