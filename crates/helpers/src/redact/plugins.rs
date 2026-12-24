//! Kinds of keys that a plugin adds. It is the last part of `agent.redact`.

use std::sync::Arc;

use serde_json::{Value, json};

use super::{
    redact,
    tokens::{self, Kinds, literal_start},
};
use crate::{
    python::strip,
    rules::{HermesError, Rule, live::Live, macros::flow},
    step::Step,
};

const PLUGINS: &str = redact!("_PLUGIN_PREFIX_PATTERNS");
const LOCK: &str = redact!("_registry_lock");
const LOG: &str = redact!("logger");

pub(super) const RULES: &[Rule] = &[
    flow!(redact!("_plugin_patterns"), |call| async {
        of_plugins(&Live::name(call, PLUGINS)).await
    })
    .alone(),
    flow!(redact!("_rebuild_prefix_matcher"), |call| async {
        rebuild(&Live::name(call, PLUGINS)).await
    })
    .alone(),
    flow!(redact!("_reset_plugin_redaction_patterns"), |call| async {
        let plugins = Live::name(call, PLUGINS);
        let work = async {
            plugins.call::<Value>("clear", ()).await?;
            rebuild(&plugins).await
        };
        plugins.other(LOCK).hold("", work).await
    })
    .alone(),
    flow!(
        redact!("register_redaction_patterns"),
        |call, patterns: Option<Vec<Value>>, source: String| async move {
            add(
                &Live::name(call, PLUGINS),
                patterns.unwrap_or_default(),
                &source,
            )
            .await
        }
    )
    .alone(),
];

async fn of_plugins(near: &Live<'_>) -> Step<Vec<String>> {
    let plugins = near.other(PLUGINS);
    if plugins.length().await? == 0 {
        return Ok(Vec::new());
    }
    let all = near.other("builtins:list");
    let all = all.call::<Vec<Vec<String>>>("", [plugins.part_of("values", ()).await?]);
    Ok(all.await?.concat())
}

/// All kinds of keys that Hermes and its plugins know.
pub(crate) async fn kinds(near: &Live<'_>) -> Step<Arc<Kinds>> {
    Ok(tokens::kinds(of_plugins(near).await?))
}

/// Python code reads these names of the module too.
async fn rebuild(near: &Live<'_>) -> Step<()> {
    let more = of_plugins(near).await?;
    let module = near.other(super::MODULE);
    let starts = json!({"$tuple": Kinds::starts(&more)});
    module.put("", "_PREFIX_SUBSTRINGS", starts).await?;
    let compile = near.other("re:compile");
    for (name, source) in ["_PREFIX_RE", "_PREFIX_SUB_RE"]
        .into_iter()
        .zip(Kinds::sources(&more))
    {
        module
            .put("", name, compile.part_of("", [source]).await?)
            .await?;
    }
    Ok(())
}

/// Whether the pattern has a choice outside of brackets, and whether it has a repetition inside of a repetition.
/// It is `agent.redact_pattern_shape:_pattern_structure` of Hermes. It is also `agent.redact:_has_top_level_alternation`
/// of Hermes and `agent.redact:_has_nested_unbounded_repeat` of Hermes.
fn structure(pattern: &str) -> (bool, bool) {
    let signs = pattern.as_bytes();
    let (mut has_choice, mut is_nested) = (false, false);
    let mut open = vec![false];
    let mut at = 0;
    while at < signs.len() {
        match signs[at] {
            b'\\' => {
                at += 2;
                continue;
            }
            b'[' => at = end_of_set(signs, at),
            b'(' => open.push(false),
            b')' => {
                let inner = open.len() > 1 && open.pop() == Some(true);
                is_nested |= inner && repeats(signs, at + 1);
                if let Some(last) = open.last_mut() {
                    *last |= inner;
                }
            }
            b'|' if open.len() == 1 => has_choice = true,
            sign if repeats(signs, at) => {
                if let Some(last) = open.last_mut() {
                    *last = true;
                }
                if sign == b'{' {
                    at += signs[at..]
                        .iter()
                        .position(|sign| *sign == b'}')
                        .unwrap_or(0);
                }
            }
            _ => {}
        }
        at += 1;
    }
    (has_choice, is_nested)
}

/// It is `agent.redact_pattern_shape:_skip_char_class` of Hermes.
fn end_of_set(signs: &[u8], from: usize) -> usize {
    let mut at = from
        + if signs.get(from + 1) == Some(&b']') {
            2
        } else {
            1
        };
    while at < signs.len() && signs[at] != b']' {
        at += if signs[at] == b'\\' { 2 } else { 1 };
    }
    at
}

/// Whether `*`, `+` or `{3,}` is at this place.
/// It is `agent.redact_pattern_shape:_unbounded_quantifier_follows` of Hermes.
fn repeats(signs: &[u8], at: usize) -> bool {
    match signs.get(at) {
        Some(b'*' | b'+') => true,
        Some(b'{') => {
            let body = signs[at + 1..].split(|sign| *sign == b'}').next();
            let number = body.and_then(|body| body.strip_suffix(b","));
            let is_closed = signs[at + 1..].contains(&b'}');
            is_closed
                && number.is_some_and(|number| {
                    !number.is_empty() && number.iter().all(u8::is_ascii_digit)
                })
        }
        _ => false,
    }
}

/// Why Hermes does not take a pattern.
fn refusal(pattern: &str) -> Option<&'static str> {
    let (has_choice, is_nested) = structure(pattern);
    if has_choice {
        Some(
            "%s: skipping redaction pattern %r — top-level alternation escapes the literal-prefix guarantee (in 'ab|.*' the prefix binds only the first branch); wrap alternation in a group after the prefix, e.g. 'ab(?:x|y)'",
        )
    } else if is_nested {
        Some(
            "%s: skipping redaction pattern %r — nested unbounded quantifiers (e.g. '(a+)+') can backtrack catastrophically, and registered patterns run on every log line and tool output",
        )
    } else if literal_start(pattern).chars().count() < 2 {
        Some(
            "%s: skipping redaction pattern %r — must start with at least 2 literal characters (needed for the pre-screen substring gate)",
        )
    } else {
        None
    }
}

async fn add(plugins: &Live<'_>, patterns: Vec<Value>, source: &str) -> Step<usize> {
    let log = plugins.other(LOG);
    let known = of_plugins(plugins).await?;
    let mut accepted: Vec<String> = Vec::new();
    for pattern in patterns {
        let Some(pattern) = pattern.as_str().map(strip).filter(|text| !text.is_empty()) else {
            let text = "%s: skipping empty/non-string redaction pattern";
            log.call::<Value>("warning", (text, source)).await?;
            continue;
        };
        if let Err(error) = plugins.other("re:compile").part_of("", [pattern]).await {
            if !crate::step::is_a(plugins, &error, &["re:error"]).await? {
                return Err(error);
            }
            let text = "%s: skipping invalid redaction pattern %r (%s)";
            log.call::<Value>("warning", (text, source, pattern, error))
                .await?;
            continue;
        }
        if let Some(text) = refusal(pattern) {
            log.call::<Value>("warning", (text, source, pattern))
                .await?;
            continue;
        }
        let is_known = |list: &[String]| list.iter().any(|known| known == pattern);
        if super::patterns::KEYS.contains(&pattern) || is_known(&known) || is_known(&accepted) {
            let text = "%s: redaction pattern %r already registered";
            log.call::<Value>("debug", (text, source, pattern)).await?;
            continue;
        }
        accepted.push(pattern.to_owned());
    }
    if accepted.is_empty() {
        return Ok(0);
    }
    let count = accepted.len();
    let empty = plugins.other("builtins:list").part_of("", ()).await?;
    let work = async {
        let list = plugins.part_of("setdefault", (source, empty)).await?;
        list.call::<Value>("extend", [accepted]).await?;
        rebuild(plugins).await
    };
    plugins.other(LOCK).hold("", work).await?;
    let text = "%s: registered %d redaction pattern(s)";
    log.call::<Value>("info", (text, source, count)).await?;
    Ok::<_, HermesError>(count)
}
