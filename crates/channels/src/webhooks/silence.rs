//! Autonomous replies use the loose silence rule from `gateway/response_filters.py`.
//! A marker on its own first or last line suppresses the whole delivery.

use crate::python::{is_whitespace, lines, strip};
use icu_normalizer::ComposingNormalizer;
use unicode_general_category::{GeneralCategory, get_general_category};

const MARKERS: [&str; 10] = [
    "[SILENT]", "SILENT", "NO_REPLY", "NO REPLY", "[静默]", "静默", "[沉默]", "沉默", "[审核]",
    "审核",
];

fn canonical(s: &str) -> String {
    s.split(is_whitespace)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .to_uppercase()
        .replace("[ ", "[")
        .replace(" ]", "]")
}

fn punctuation(ch: char) -> bool {
    !matches!(ch, '[' | ']')
        && matches!(
            get_general_category(ch),
            GeneralCategory::ConnectorPunctuation
                | GeneralCategory::DashPunctuation
                | GeneralCategory::OpenPunctuation
                | GeneralCategory::ClosePunctuation
                | GeneralCategory::InitialPunctuation
                | GeneralCategory::FinalPunctuation
                | GeneralCategory::OtherPunctuation
        )
}

fn bare(s: &str) -> bool {
    let s = strip(s);
    if s.is_empty() || s.chars().take(65).count() > 64 {
        return false;
    }
    [s, s.trim_matches(punctuation)]
        .iter()
        .any(|s| MARKERS.contains(&canonical(s).as_str()))
}

fn unwrap_code(s: &str) -> &str {
    let mut s = strip(s);
    if let Some(inner) = s
        .strip_prefix("\x60\x60\x60")
        .and_then(|s| s.strip_suffix("\x60\x60\x60"))
    {
        s = strip(inner.split_once('\n').map_or(inner, |(_, rest)| rest));
    }
    while s.len() >= 2 && s.starts_with('\x60') && s.ends_with('\x60') {
        s = strip(s.trim_matches('\x60'));
    }
    s
}

fn leading_span(s: &str) -> &str {
    let len = s.len() - s.trim_start_matches('\x60').len();
    if len != 0
        && let Some((span, _)) = s[len..].split_once(&s[..len])
        && !span.contains('\n')
    {
        return strip(span);
    }
    s
}

fn damaged(s: &str) -> bool {
    let normal = ComposingNormalizer::new_nfkc().normalize(s).to_lowercase();
    let form = strip(unwrap_code(&normal).trim_matches(punctuation));
    let Some(token) = form.strip_prefix('[') else {
        return false;
    };
    if form.chars().take(65).count() > 64 {
        return false;
    }
    let letters = strip(token.strip_suffix(']').unwrap_or(token));
    if letters.contains(['[', ']']) || letters.contains(is_whitespace) {
        return false;
    }
    if !token.ends_with(']') && "silent".starts_with(letters) {
        return true;
    }
    let chars: Vec<_> = letters.chars().collect();
    let target = ['s', 'i', 'l', 'e', 'n', 't'];
    let (short, long) = if chars.len() <= 6 {
        (chars.as_slice(), target.as_slice())
    } else {
        (target.as_slice(), chars.as_slice())
    };
    match long.len() - short.len() {
        0 => {
            let mut diffs = (0..6).filter(|&i| short[i] != long[i]);
            match (diffs.next(), diffs.next(), diffs.next()) {
                (_, None, _) => true,
                (Some(i), Some(j), None) if i + 1 == j => {
                    short[i] == long[j] && short[j] == long[i]
                }
                _ => false,
            }
        }
        1 => (0..long.len()).any(|i| short[..i] == long[..i] && short[i..] == long[i + 1..]),
        _ => false,
    }
}

pub(super) fn silent(s: &str) -> bool {
    let cleaned: String = s
        .chars()
        .filter(|ch| get_general_category(*ch) != GeneralCategory::Format)
        .collect();
    let s = strip(&cleaned);
    if s.is_empty() {
        return false;
    }
    let lead = canonical(leading_span(s));
    if MARKERS
        .iter()
        .any(|m| m.starts_with('[') && lead.starts_with(m))
        || damaged(s)
    {
        return true;
    }
    let mut nonempty = lines(s).filter(|s| !strip(s).is_empty());
    let first = nonempty.next().unwrap_or(s);
    [s, first, nonempty.last().unwrap_or(first)]
        .iter()
        .any(|s| bare(s) || bare(unwrap_code(s)))
}
