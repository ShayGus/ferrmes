//! A text that announces work instead of an answer (`looks_like_codex_intermediate_ack` of
//! `agent/agent_runtime_helpers.py`).

use std::{collections::HashSet, sync::LazyLock};

use regex::Regex;

use crate::json_fmt::{compile_regex, strip};

const MOST_CHARS: usize = 1200;
const WORK: [&str; 19] = [
    "look into",
    "look at",
    "inspect",
    "scan",
    "check",
    "analyz",
    "review",
    "explore",
    "read",
    "open",
    "run",
    "test",
    "fix",
    "debug",
    "search",
    "find",
    "walkthrough",
    "report back",
    "summarize",
];
const LAUNCHES: [&str; 5] = [
    "launching",
    "relaunching",
    "starting",
    "restarting",
    "creating",
];
const LOOKS: [&str; 4] = ["checking", "reading", "opening", "inspecting"];

static PROMISE: LazyLock<Regex> = LazyLock::new(|| {
    compile_regex(r"\b(?:i['’]ll|i will|let me|i can do that|i can help with that)\b")
});
/// A clause that begins with its verb: "Brief written. Creating the session now."
static CLAUSE: LazyLock<Regex> = LazyLock::new(|| {
    compile_regex(concat!(
        r"(?:^|[.!…—–]\s+|\n+\s*|,\s+then\s+)(?:then\s+)?",
        r"(?P<verb>(?:re)?launching|(?:re)?starting|creating|",
        r"checking|running|writing|opening|reading|inspecting|reviewing|",
        r"testing|debugging|searching|fixing)\b",
    ))
});
/// A quotation mark after `?` counts only before `]`, as in Hermes.
static QUESTION: LazyLock<Regex> = LazyLock::new(|| compile_regex(r#"\?(?:\s|$|["'’”)\\]\])"#));
static CLAUSE_END: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"(?P<mark>[.!…])(?:\s|$)|(?P<lines>\n+)"));
static LIST_MARK_AT_END: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"(?:^|\n)\s*(?:[-*+]|\d+[.)])\s*$"));
static NUMBERED_ITEM: LazyLock<Regex> = LazyLock::new(|| compile_regex(r"(?:^|\s)\d+[.)]\s"));
/// "Step 2." and "Retry 3." have a number, but are no item of a list.
static COUNTED: LazyLock<Regex> = LazyLock::new(|| {
    compile_regex(r"\b(?P<label>exit\s+code|attempt|step|retry)\s+(?P<number>\d+)[.)](?P<space>\s)")
});

/// What can follow the clause without making the text an answer.
static HARMLESS_REST: LazyLock<Regex> = LazyLock::new(|| {
    compile_regex(concat!(
        r"^\s*(?:(?:will\s+report\s+back|",
        r"then\s+(?:launching|relaunching|starting|restarting|creating)\s+",
        r"(?:it|(?:the\s+)?(?:session|worker|agent|job|process))|",
        r"(?:checking|reading|opening|inspecting)\s+(?:the\s+)?(?:log|output))",
        r"\s*[.!…]?\s*)?$",
    ))
});
static LAUNCH_TAIL: LazyLock<Regex> = LazyLock::new(|| {
    compile_regex(concat!(
        r"^(?:\s+(?:(?:it|(?:the\s+)?(?:session|worker|agent|job|process)|",
        r"(?:the\s+)?migration\s+file\s+in\s+the\s+repo)\s+)?now(?:\s*\([^)]*\))?",
        r"|\s+now\s*[—–-]\s*see\s+https?://\S+(?:\s+for\s+progress)?",
        r"|\s+with\s+(?:(?:corrected|updated|new)\s+(?:arguments?|args?|options?|flags?|parameters?)|",
        r"globals?\s+before\s+(?:the\s+)?agent\s+name))\s*$",
    ))
});
static RUN_TAIL: LazyLock<Regex> = LazyLock::new(|| {
    compile_regex(concat!(
        r"^\s+(?:(?:it|(?:the\s+)?(?:(?:repo\s+)?suite|tests?|job|process|server|service))\s+)?",
        r"now(?:\s*\([^)]*\))?\s*$",
    ))
});
static CHECK_TAIL: LazyLock<Regex> = LazyLock::new(|| {
    compile_regex(concat!(
        r"^(?:\s+(?:the\s+)?(?:log|output|status|service|session|job)\s+now(?:\s*\([^)]*\))?",
        r"|\s+whether\b.*\b(?:healthy|ready|running|available|reachable|working))\s*$",
    ))
});
static LOG_TAIL: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"^\s+(?:the\s+)?actual\s+(?:log|output)\s*$"));

/// "I'll look into the logs." or "Files written. Running the tests now."
pub(super) fn announces_work(text: &str) -> bool {
    let text = strip(text).to_lowercase();
    if text.is_empty() || text.chars().count() > MOST_CHARS {
        return false;
    }
    ends_with_begun_work(&text)
        || PROMISE.is_match(&text) && WORK.iter().any(|work| text.contains(work))
}

/// "Reading the traceback explains the failure" is an answer, so the clause must also say that its work comes now, and
/// it must be the end of the text. Questions and lists are answers too.
fn ends_with_begun_work(text: &str) -> bool {
    !QUESTION.is_match(text)
        && !has_numbered_list(text)
        && CLAUSE.captures_iter(text).any(|clause| {
            let Some(verb) = clause.name("verb") else {
                return false;
            };
            let rest = &text[verb.end()..];
            let end = CLAUSE_END.captures(rest);
            let end = end.and_then(|end| end.name("mark").or_else(|| end.name("lines")));
            let (tail, rest) =
                end.map_or((rest, ""), |end| (&rest[..end.start()], &rest[end.end()..]));
            !LIST_MARK_AT_END.is_match(&text[..verb.start()])
                && HARMLESS_REST.is_match(rest)
                && comes_now(verb.as_str(), tail)
        })
}

fn has_numbered_list(text: &str) -> bool {
    let counted = COUNTED.captures_iter(text);
    let steps: HashSet<_> = counted
        .filter(|counted| &counted["label"] == "step")
        .map(|step| step["number"].to_owned())
        .collect();
    steps.len() >= 2 || NUMBERED_ITEM.is_match(&COUNTED.replace_all(text, "$space"))
}

fn comes_now(verb: &str, tail: &str) -> bool {
    LAUNCHES.contains(&verb) && LAUNCH_TAIL.is_match(tail)
        || verb == "running" && RUN_TAIL.is_match(tail)
        || verb == "checking" && CHECK_TAIL.is_match(tail)
        || LOOKS.contains(&verb) && LOG_TAIL.is_match(tail)
}
