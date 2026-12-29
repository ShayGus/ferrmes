//! `wmic ... shadowcopy ... delete` matcher for the approval gate.
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/wmic.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::sync::LazyLock;

use ferrmes_redact::pattern::Flags;
use ferrmes_redact::python::is_space;

use crate::detection::parser_budget::BudgetResult;
use crate::detection::patterns::{
    deobfuscate_shell_word_for_detection, iter_shell_command_word_spans, shell_command_segment,
};
use crate::re::Re;

static WMIC_DELETE_IN_SEGMENT_RE: LazyLock<Re> =
    LazyLock::new(|| Re::with(r"\sshadowcopy\b.*\sdelete\b", Flags::IGNORE_CASE_DOT_ALL));

static CARRIER_SWITCHES_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::with(
        concat!(
            r#"(?:\s*+(?:/\w++(?::\S*+)?|-(?:ExecutionPolicy|ep|ex|WindowStyle|w|Version|v|WorkingDirectory|wd"#,
            r#"|ConfigurationName|config|SettingsFile|settings|OutputFormat|of|InputFormat|inp|if|u|p|i|o|l|J|F|a)"#,
            r#"\s++(?:"[^"\n]*+"|'[^'\n]*+'|[^\s;&|]++)|--?\w*+))*+"#,
        ),
        Flags::IGNORE_CASE,
    )
});

static START_TITLE_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r#"\s*+"[^"\\\n]*+"(?=\s*+["\w\\/])"#));

static SSH_HOST_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"^[^\s;&|]+"));

static COMMAND_FLAG_RE: LazyLock<Re> =
    LazyLock::new(|| Re::with(r"^-(?:Command|c)\b\s*", Flags::IGNORE_CASE));

const CARRIERS: &[&str] = &[
    "cmd",
    "pwsh",
    "powershell",
    "start",
    "call",
    "doas",
    "wsl",
    "xargs",
    "ssh",
];
const MAX_DEPTH: usize = 3;

/// `re.sub("", text, count=1)`
fn without_first(re: &Re, text: &str) -> String {
    let mut text = text.to_owned();
    if let Some(place) = re.find(&text, 0).map(|found| found.place(0)) {
        text.replace_range(place, "");
    }
    text
}

fn carrier_script(name: &str, rest: &str) -> Vec<String> {
    let mut rest = without_first(&CARRIER_SWITCHES_RE, rest);
    if name == "start" {
        rest = without_first(&CARRIER_SWITCHES_RE, &without_first(&START_TITLE_RE, &rest));
    }
    let mut script = rest.trim_start_matches(is_space);
    if name == "ssh" {
        rest = without_first(&CARRIER_SWITCHES_RE, &without_first(&SSH_HOST_RE, script));
        script = rest.trim_start_matches(is_space);
    }
    let script = without_first(&COMMAND_FLAG_RE, script)
        .trim_end_matches(is_space)
        .replace("\\\"", "\"");
    let Some(quote) = script.chars().next().filter(|c| matches!(c, '\'' | '"')) else {
        return vec![script];
    };
    let inner = &script[1..];
    let unquoted = inner.strip_suffix(quote).unwrap_or(inner).to_owned();
    vec![script, unquoted]
}

/// True when `text` executes `wmic ... shadowcopy ... delete`, directly or via a bounded carrier chain.
pub(crate) fn matches_wmic_shadow_delete(text: &str) -> BudgetResult<bool> {
    search_wmic(text, 0)
}

fn search_wmic(text: &str, depth: usize) -> BudgetResult<bool> {
    if !text.to_lowercase().contains("wmic") {
        return Ok(false);
    }
    for word in iter_shell_command_word_spans(text) {
        let (_, end, word) = word?;
        let last_seg = word.rsplit(['/', '\\']).next().unwrap_or(word);
        let deob = deobfuscate_shell_word_for_detection(last_seg)?;
        let name = deob.trim_matches(['"', '\'']).to_lowercase();
        let name = name.strip_suffix(".exe").unwrap_or(&name);
        if name == "wmic" {
            let seg = format!(" {}", shell_command_segment(text, end)?);
            if WMIC_DELETE_IN_SEGMENT_RE.is_match(&seg) {
                return Ok(true);
            }
        } else if CARRIERS.contains(&name) && depth < MAX_DEPTH {
            let seg = shell_command_segment(text, end)?;
            for script in carrier_script(name, &seg) {
                if search_wmic(&script, depth + 1)? {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}
