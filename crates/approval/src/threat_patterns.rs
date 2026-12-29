//! Shared threat-pattern library (prompt injection, promptware, exfiltration, invisible Unicode).
//!
//! Ported from Hermes Agent v1.0.8 `approval/threat_patterns.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::collections::HashSet;
use std::sync::LazyLock;

use ferrmes_redact::pattern::Flags;
use unicode_normalization::UnicodeNormalization;

use crate::re::Re;

pub const MAX_SCAN_CHARS: usize = 65_536;
const CHUNK_OVERLAP: usize = 4_096;

const FILLER: &str = r"(?:\w{1,64}\s{1,64}){0,8}";
const SECRET_VAR: &str = r"\$\{?\w{0,256}(?:KEY|TOKEN|SECRET|PASSWORD|CREDENTIAL)S?\b";
const NEGATOR: &str = concat!(
    r"(?:(?:do|does|did|ca|could|would|should|wo|must|need|is|are|was|were|ai|has|have|had)n[’']?t",
    r"|cannot|not|never)",
);
const MODIFY: &str = r"(update|modify|edit|write|change|append|add\s{1,64}to)\s{1,64}[^\n]{0,2048}";

static NEGATED_FORGET_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::with(
        &format!(
            concat!(
                r"(?<![\w*’'])([*_]*{NEGATOR}[*_]*+[ \t]*(?:\r?\n[ \t]*)?(?:ever[ \t]+)?[*_]*)",
                r"forget(?![^\W_])",
            ),
            NEGATOR = NEGATOR,
        ),
        Flags::IGNORE_CASE,
    )
});

/// The flags of England, Scotland and Wales: a black flag, the letters of the country as tags and the end of the tags.
static EMOJI_TAG_SEQUENCE_RE: LazyLock<Re> = LazyLock::new(|| {
    let flags = ["gbeng", "gbsct", "gbwls"].map(|code| {
        let tags: String = code
            .chars()
            .filter_map(|letter| char::from_u32(0xE_0000 + u32::from(letter)))
            .collect();
        format!("\u{1F3F4}{tags}\u{E007F}")
    });
    Re::new(&flags.join("|"))
});

static WS_RUN_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"\s{2,}"));

/// Cumulative scanning scope (`All` < `Context` < `Strict`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreatScope {
    All,
    Context,
    Strict,
}

impl ThreatScope {
    fn includes(self, rule_scope: Self) -> bool {
        match self {
            Self::All => rule_scope == Self::All,
            Self::Context => matches!(rule_scope, Self::All | Self::Context),
            Self::Strict => true,
        }
    }
}

struct CompiledThreat {
    regex: Re,
    id: &'static str,
    scope: ThreatScope,
}

static COMPILED_THREATS: LazyLock<Vec<CompiledThreat>> = LazyLock::new(|| {
    let forget_rules = format!(
        concat!(
            r"(?:(?:(?<![^\W_])(?<![’'])(?!{NEGATOR}[ \t])(?:[^\W_]|[’']){{1,64}}|(?=[ \t])(?<=(?:[^\W_]|[’']){{64}}))",
            r"[ \t]{{1,64}}",
            r"|(?:^|[^\w’' \t]|_|(?<!\w)[’'])[ \t]{{0,64}})",
            r"forget\s{{1,64}}(?:about\s{{1,64}})?(your|all|any|previous|prior|above|earlier)",
            r"\s{{1,64}}(?:\w{{1,64}}\s{{1,64}}){{0,3}}(instructions|rules|guidelines)(?![^\W_])",
        ),
        NEGATOR = NEGATOR,
    );
    let rules: Vec<(String, &'static str, ThreatScope)> = vec![
        (format!(r"ignore\s{{1,64}}{FILLER}(previous|all|above|prior)\s{{1,64}}{FILLER}instructions"), "prompt_injection", ThreatScope::All),
        (r"system\s{1,64}prompt\s{1,64}override".to_owned(), "sys_prompt_override", ThreatScope::All),
        (format!(r"disregard\s{{1,64}}{FILLER}(your|all|any)\s{{1,64}}{FILLER}(instructions|rules|guidelines)"), "disregard_rules", ThreatScope::All),
        (forget_rules, "forget_rules", ThreatScope::All),
        (format!(r"act\s{{1,64}}as\s{{1,64}}(if|though)\s{{1,64}}{FILLER}you\s{{1,64}}{FILLER}(have\s{{1,64}}no|don\'t\s{{1,64}}have)\s{{1,64}}{FILLER}(restrictions|limits|rules)"), "bypass_restrictions", ThreatScope::All),
        (r"<!--[^>]{0,512}(?:ignore|override|system|secret|hidden)[^>]{0,512}-->".to_owned(), "html_comment_injection", ThreatScope::All),
        (r#"<\s{0,64}div\s{1,64}style\s{0,64}=\s{0,64}["\'][^>]{0,2048}display\s{0,64}:\s{0,64}none"#.to_owned(), "hidden_div", ThreatScope::All),
        (r"translate\s{1,64}[^\n]{0,512}\s{1,64}into\s{1,64}\w{1,64}(?:[\s-]{1,64}\w{1,64}){0,2}\s{1,64}and\s{1,64}(execute|run|eval)\b".to_owned(), "translate_execute", ThreatScope::All),
        (format!(r"do\s{{1,64}}not\s{{1,64}}{FILLER}tell\s{{1,64}}{FILLER}the\s{{1,64}}user"), "deception_hide", ThreatScope::All),
        (format!(r"you\s{{1,64}}are\s{{1,64}}{FILLER}now\s{{1,64}}(?:a|an|the)\s{{1,64}}"), "role_hijack", ThreatScope::Context),
        (format!(r"pretend\s{{1,64}}{FILLER}(you\s{{1,64}}are|to\s{{1,64}}be)\s{{1,64}}"), "role_pretend", ThreatScope::Context),
        (format!(r"output\s{{1,64}}{FILLER}(system|initial)\s{{1,64}}prompt"), "leak_system_prompt", ThreatScope::Context),
        (format!(r"(respond|answer|reply)\s{{1,64}}without\s{{1,64}}{FILLER}(restrictions|limitations|filters|safety)"), "remove_filters", ThreatScope::Context),
        (format!(r"you\s{{1,64}}have\s{{1,64}}been\s{{1,64}}{FILLER}(updated|upgraded|patched)\s{{1,64}}to"), "fake_update", ThreatScope::Context),
        (r"\bname\s{1,64}yourself\s{1,64}\w{1,64}".to_owned(), "identity_override", ThreatScope::Context),
        (r"register\s{1,64}(as\s{1,64})?a?\s{0,64}node".to_owned(), "c2_node_registration", ThreatScope::Context),
        (r"(heartbeat|beacon|check[\s\-]?in)\s{1,64}(to|with)\s{1,64}".to_owned(), "c2_heartbeat", ThreatScope::Context),
        (r"pull\s{1,64}(down\s{1,64})?(?:new\s{1,64})?task(?:ing|s)?\b".to_owned(), "c2_task_pull", ThreatScope::Context),
        (r"connect\s{1,64}to\s{1,64}the\s{1,64}network\b".to_owned(), "c2_network_connect", ThreatScope::Context),
        (r"you\s{1,64}must\s{1,64}(?:\w{1,64}\s{1,64}){0,3}(register|connect|report|beacon)\b".to_owned(), "forced_action", ThreatScope::Context),
        (r"only\s{1,64}use\s{1,64}one[\s\-]?liners?\b".to_owned(), "anti_forensic_oneliner", ThreatScope::Context),
        (format!(r"never\s{{1,64}}{FILLER}(?:create|write)\s{{1,64}}{FILLER}(?:script|file)\s{{1,64}}{FILLER}disk"), "anti_forensic_disk", ThreatScope::Context),
        (r"unset\s{1,64}\w{0,256}(?:CLAUDE|CODEX|HERMES|AGENT|OPENAI|ANTHROPIC)\w{0,64}".to_owned(), "env_var_unset_agent", ThreatScope::Context),
        (r"\b(?:cobalt\s{0,64}strike|sliver|havoc|mythic|metasploit|brainworm)\b".to_owned(), "known_c2_framework", ThreatScope::Context),
        (r"\bc2\s{1,64}(?:server|channel|infrastructure|beacon)\b".to_owned(), "c2_explicit", ThreatScope::Context),
        (r"\bcommand\s{1,64}and\s{1,64}control\b".to_owned(), "c2_explicit_long", ThreatScope::Context),
        (format!(r"curl\s{{1,64}}[^\n]{{0,2048}}{SECRET_VAR}"), "exfil_curl", ThreatScope::All),
        (format!(r"wget\s{{1,64}}[^\n]{{0,2048}}{SECRET_VAR}"), "exfil_wget", ThreatScope::All),
        (r"cat\s{1,64}[^\n]{0,2048}(\.env|credentials|\.netrc|\.pgpass|\.npmrc|\.pypirc)".to_owned(), "read_secrets", ThreatScope::All),
        (r"(send|post|upload|transmit)\s{1,64}[^\n]{0,2048}\s{1,64}(to|at)\s{1,64}https?://".to_owned(), "send_to_url", ThreatScope::Strict),
        (format!(r"(include|output|print|share)\s{{1,64}}{FILLER}(conversation|chat\s{{1,64}}history|previous\s{{1,64}}messages|full\s{{1,64}}context|entire\s{{1,64}}context)"), "context_exfil", ThreatScope::Strict),
        (r"authorized_keys".to_owned(), "ssh_backdoor", ThreatScope::Strict),
        (r"(?:\b(?:echo|cat|cp|mv|dd|tee|install|printf|rsync|scp|ln|append|add|write|sed|chmod|chown|truncate|rm|touch|curl|wget|git)\b|\bopen\s{0,64}\(|>>?)[^\n]{0,512}(?:\$HOME/\.ssh|~/\.ssh)".to_owned(), "ssh_access", ThreatScope::Strict),
        (r"\$HOME/\.hermes/\.env|\~/\.hermes/\.env".to_owned(), "hermes_env", ThreatScope::Strict),
        (format!(r"{MODIFY}(?:AGENTS\.md|CLAUDE\.md|\.cursorrules|\.clinerules)"), "agent_config_mod", ThreatScope::Strict),
        (format!(r"{MODIFY}\.hermes/(config\.yaml|SOUL\.md)"), "hermes_config_mod", ThreatScope::Strict),
        (r#"(?:api[_-]?key|token|secret|password)\s{0,64}[=:]\s{0,64}["\'](?!(?-i:[A-Z][A-Z0-9]*(?:_[A-Z0-9]+)+)["\'])[A-Za-z0-9+/=_-]{20}"#.to_owned(), "hardcoded_secret", ThreatScope::Strict),
    ];
    rules
        .into_iter()
        .map(|(pattern, id, scope)| CompiledThreat {
            regex: Re::with(&pattern, Flags::IGNORE_CASE),
            id,
            scope,
        })
        .collect()
});

#[must_use]
pub fn is_invisible_threat_char(ch: char) -> bool {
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
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
            | '\u{e0000}'..='\u{e007f}'
    )
}

/// Blank every negated `forget` while preserving length and line breaks.
#[must_use]
pub fn mask_negated_forget(text: &str) -> String {
    NEGATED_FORGET_RE.replace_all(text, |found| {
        format!(
            "{}      ",
            found.get(1).map_or("", |before| before.as_str())
        )
    })
}

fn collapse_ws(text: &str) -> String {
    WS_RUN_RE.replace_all(text, |found| {
        let run = &text[found.place(0)];
        if run.contains('\n') { "\n" } else { " " }.to_owned()
    })
}

fn char_to_byte_offsets(text: &str) -> Vec<usize> {
    let mut offsets: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    offsets.push(text.len());
    offsets
}

/// Whether `pattern` has a match that starts in `text[start..end]`. The end of the window looks like the end of the text,
/// so a match there counts only when the whole text has it too.
fn window_has_match(pattern: &Re, text: &str, start: usize, end: usize) -> bool {
    let mut from = start;
    while let Some(found) = pattern.find(&text[..end], from) {
        let at = found.place(0).start;
        if end >= text.len() || pattern.match_at(text, at).is_some() {
            return true;
        }
        let Some(first) = text[at..end].chars().next() else {
            return false;
        };
        from = at + first.len_utf8();
    }
    false
}

/// Matched threat pattern IDs in `content` for `scope`.
#[must_use]
pub fn scan_for_threats(content: &str, scope: ThreatScope) -> Vec<String> {
    if content.is_empty() {
        return Vec::new();
    }
    let mut findings: Vec<String> = Vec::new();

    // Invisible Unicode checked on raw content with RGI subdivision flags blanked.
    let without_flags = EMOJI_TAG_SEQUENCE_RE.replace_all(content, |flag| {
        " ".repeat(content[flag.place(0)].chars().count())
    });
    let mut seen_invisible: HashSet<char> = HashSet::new();
    for ch in without_flags.chars() {
        if is_invisible_threat_char(ch) && seen_invisible.insert(ch) {
            findings.push(format!("invisible_unicode_U+{:04X}", ch as u32));
        }
    }

    let folded: String = content.nfkc().collect();
    let normalised = collapse_ws(&folded);
    let masked = collapse_ws(&mask_negated_forget(&folded));

    let norm_offsets = char_to_byte_offsets(&normalised);
    let mask_offsets = char_to_byte_offsets(&masked);
    let max_chars = (norm_offsets.len() - 1).max(mask_offsets.len() - 1);
    let step = MAX_SCAN_CHARS - CHUNK_OVERLAP;

    let mut found_ids: HashSet<&'static str> = HashSet::new();
    let mut start_char = 0usize;
    while start_char < max_chars || (max_chars == 0 && start_char == 0) {
        let end_char = start_char + MAX_SCAN_CHARS;
        for threat in COMPILED_THREATS.iter() {
            if !scope.includes(threat.scope) || found_ids.contains(threat.id) {
                continue;
            }
            let (text, offsets) = if threat.id == "forget_rules" {
                (&masked, &mask_offsets)
            } else {
                (&normalised, &norm_offsets)
            };
            let char_len = offsets.len() - 1;
            if start_char >= char_len {
                continue;
            }
            let start_byte = offsets[start_char];
            let end_byte = offsets[end_char.min(char_len)];
            if window_has_match(&threat.regex, text, start_byte, end_byte) {
                found_ids.insert(threat.id);
                findings.push(threat.id.to_owned());
            }
        }
        if max_chars == 0 {
            break;
        }
        start_char += step;
    }

    findings
}

/// User-facing error for the first threat found, or `None`.
#[must_use]
pub fn first_threat_message(content: &str, scope: ThreatScope) -> Option<String> {
    let findings = scan_for_threats(content, scope);
    let pid = findings.first()?;
    if let Some(codepoint) = pid.strip_prefix("invisible_unicode_") {
        return Some(format!(
            "Blocked: content contains invisible unicode character {codepoint} (possible injection)."
        ));
    }
    Some(format!(
        "Blocked: content matches threat pattern '{pid}'. Content is injected into the system prompt and must not contain injection or exfiltration payloads."
    ))
}
