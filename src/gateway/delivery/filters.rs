//! Whether an answer goes to the chat at all. It is all of `gateway/response_filters.py` of Hermes.
//!
//! The agent can answer with a mark such as `[SILENT]`, which means that it has nothing to say. Then the chat gets
//! nothing. A text that only talks about such a mark is a normal answer.

use serde_json::{Map, Value, json};
use unicode_normalization::UnicodeNormalization;

use super::{
    pattern::{Pattern, group},
    python_text::{is_blank, len, lines, rstrip, strip, words},
    values::{any, dictionary, is_true},
};
use crate::gateway::rules::{Answer, Call, HermesError, Rule, values::Object};

/// The marks. Models translate the first one, so these forms are marks too.
const MARKS: [&str; 10] = [
    "[SILENT]", "SILENT", "NO_REPLY", "NO REPLY", "[静默]", "静默", "[沉默]", "沉默", "[审核]",
    "审核",
];
/// No mark is longer, also with some signs around it.
const LONGEST_MARK: usize = 64;

const INTERNAL_NOTICE: &str = "internal_notification";
const PRODUCER_NOTICES: [&str; 2] = ["process_complete", "async_delegation_complete"];
/// The agent got a notice and had nothing to add.
const NOTHING_TO_ADD: &str = "notification_no_reply";

pub(super) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.response_filters:storage_failure_reply",
        &[":t", ":TurnExplainersMixin"],
        |call| Box::pin(async move { Some(Answer::result(storage_failure(&call).await?)) }),
    ),
    Rule::plain(
        "gateway.response_filters:_canonical_silence_candidate",
        &[],
        |call| Some(plain_form(&call.get::<String>("text")?).into()),
    ),
    Rule::plain(
        "gateway.response_filters:is_intentional_silence_response",
        &[],
        |call| Some(on_text(&any(call, "response")?, is_mark).into()),
    ),
    Rule::plain(
        "gateway.response_filters:strip_trailing_silence_marker",
        &[],
        |call| {
            Some(match any(call, "response")? {
                Value::String(text) => without_last_mark(&text).into(),
                _ => Answer::of(&Object::argument("response"))?,
            })
        },
    ),
    Rule::plain(
        "gateway.response_filters:ends_with_partial_silence_marker",
        &[],
        |call| Some(on_text(&any(call, "text")?, may_end_with_mark).into()),
    ),
    Rule::plain(
        "gateway.response_filters:is_partial_silence_marker",
        &[],
        |call| Some(on_text(&any(call, "text")?, may_become_mark).into()),
    ),
    Rule::plain(
        "gateway.response_filters:SilenceMarkerStreamHold.__init__",
        &[],
        |_| Some(HeldText::default().after(Value::Null)),
    ),
    Rule::plain(
        "gateway.response_filters:SilenceMarkerStreamHold.feed",
        HELD,
        |call| {
            let mut held = HeldText::of(call)?;
            let text = held.add(&call.get::<String>("delta")?);
            Some(held.after(text))
        },
    ),
    Rule::plain(
        "gateway.response_filters:SilenceMarkerStreamHold.finish",
        HELD,
        |call| {
            let mut held = HeldText::of(call)?;
            let text = held.end();
            Some(held.after(text))
        },
    ),
    Rule::plain(
        "gateway.response_filters:is_autonomous_silence_response",
        &[],
        |call| Some(on_text(&any(call, "response")?, says_nothing_by_itself).into()),
    ),
    Rule::plain(
        "gateway.response_filters:is_intentional_silence_agent_result",
        &[],
        |call| {
            let (result, response) = (any(call, "agent_result")?, any(call, "response")?);
            Some(is_silent_turn(&result, &response).into())
        },
    ),
    Rule::flow(
        "gateway.response_filters:display_kind_for_event",
        EVENT,
        |call| {
            Box::pin(async move {
                let event = Event::of(&call);
                let display = event.display(&call).await?;
                Some(Answer::result(display.map(|display| event.kind(&display))))
            })
        },
    ),
    Rule::plain("gateway.response_filters:_producer_card", EVENT, |call| {
        Some(Event::of(call).card().into())
    }),
    Rule::flow(
        "gateway.response_filters:display_metadata_for_event",
        EVENT,
        |call| {
            Box::pin(async move {
                let event = Event::of(&call);
                let display = event.display(&call).await?;
                Some(Answer::result(display.map(|display| event.shown(&display))))
            })
        },
    ),
    Rule::flow(
        "gateway.response_filters:persisted_user_metadata_for_event",
        EVENT,
        |call| Box::pin(async move { Some(Answer::result(saved_metadata(&call).await?)) }),
    ),
    Rule::plain(
        "gateway.response_filters:is_machinery_display_kind",
        &[],
        |call| Some(is_machine_notice(&any(call, "display_kind")?).into()),
    ),
    Rule::plain("gateway.response_filters:silence_allowed", &[], |call| {
        let [kind, is_expected, may_be_silent, result] = [
            "display_kind",
            "reply_expected",
            "allow_silence",
            "agent_result",
        ]
        .map(|name| any(call, name));
        let is_allowed = is_machine_notice(&kind?)
            || is_expected? == Value::Bool(false)
            || may_be_silent? == Value::Bool(true) && is_healthy(&result?);
        Some(is_allowed.into())
    }),
    Rule::plain(
        "gateway.response_filters:reply_expected_metadata",
        &[],
        |call| {
            Some(match any(call, "reply_expected")? {
                Value::Null => json!({}).into(),
                expected => json!({"reply_expected": expected}).into(),
            })
        },
    ),
];

const HELD: &[&str] = &["_buf", "_sent"];
const DISPLAY: &str = "gateway.session_display:admission_display";
const SUBMISSION: &str = "gateway.session_display:admission_submission";
const EVENT: &[&str] = &[
    ".event.internal",
    ".event.metadata",
    ".event._heartbeat_session_id",
    DISPLAY,
    SUBMISSION,
];

/// `false` for a value that is no text.
fn on_text(value: &Value, is_so: fn(&str) -> bool) -> bool {
    value.as_str().is_some_and(is_so)
}

/// The text for a turn that could not be saved.
async fn storage_failure(call: &Call) -> Option<Result<Value, HermesError>> {
    let result: Value = call.get("result")?;
    let (reason, error): (String, String) = (call.get("reason")?, call.get("error")?);
    if result["tools_may_have_run"] == Value::Bool(true) {
        let detail = reason.split_once(':').map(|(_, detail)| detail);
        let args = json!([
            "session_persistence_failed",
            detail.filter(|detail| !detail.is_empty())
        ]);
        let method = "_format_turn_completion_explanation";
        let named = json!({"tools_may_have_run": true});
        return Some(
            call.python(&Object::need(":TurnExplainersMixin"), method, args, named)
                .await,
        );
    }
    let text = if reason.ends_with(":disk") || error.contains("disk") {
        "gateway.errors.session_storage_unavailable_disk"
    } else {
        "gateway.errors.session_storage_unavailable"
    };
    Some(
        call.python(&Object::need(":t"), "", json!([text]), json!({}))
            .await,
    )
}

/// The text without letters that nobody can see, such as a space without width.
fn without_format_letters(text: &str) -> String {
    static FORMAT: Pattern = Pattern::new(r"\p{Cf}+", "");
    FORMAT.remove(text)
}

/// A short text in the form of a mark: `[ silent ]` is `[SILENT]`.
fn plain_form(text: &str) -> String {
    static OPEN: Pattern = Pattern::new(r"\[\s+", "");
    static CLOSE: Pattern = Pattern::new(r"\s+\]", "");
    let text = without_format_letters(text).to_uppercase();
    let text = words(&text).collect::<Vec<_>>().join(" ");
    let text = OPEN.replace(&text, |_| "[".to_owned());
    CLOSE.replace(&text, |_| "]".to_owned())
}

/// `[SILENT` without its end is no mark, so the square brackets stay.
fn without_edge_signs(text: &str) -> &str {
    static START: Pattern = Pattern::new(r"\A[\p{P}--\[\]]+", "");
    static END: Pattern = Pattern::new(r"[\p{P}--\[\]]+\Z", "");
    let text = &text[START.find(text).map_or(0, |signs| signs.end)..];
    strip(&text[..END.find(text).map_or(text.len(), |signs| signs.start)])
}

/// The forms of a short text that can be a mark.
fn forms(text: &str) -> Vec<String> {
    let text = strip(text);
    if !(1..=LONGEST_MARK).contains(&len(text)) {
        return Vec::new();
    }
    let bare = without_edge_signs(text);
    let mut forms = vec![plain_form(text)];
    if bare != text {
        forms.push(plain_form(bare));
    }
    forms
}

/// Whether the text is a mark and nothing else.
pub(super) fn is_mark(text: &str) -> bool {
    forms(text)
        .iter()
        .any(|form| MARKS.contains(&form.as_str()))
}

/// Whether a text that still grows can become a mark.
pub(super) fn may_become_mark(text: &str) -> bool {
    forms(text)
        .iter()
        .any(|form| !form.is_empty() && MARKS.iter().any(|mark| mark.starts_with(form)))
}

/// The last line, and what comes before it.
fn last_line(text: &str) -> (&str, &str) {
    let text = rstrip(text);
    let (head, line) = text.rsplit_once('\n').unwrap_or(("", text));
    (rstrip(head), line)
}

/// A real answer without the mark that stands alone in its last line.
pub(super) fn without_last_mark(text: &str) -> &str {
    let (head, line) = last_line(text);
    if !is_blank(head) && is_mark(line) {
        head
    } else {
        text
    }
}

/// Whether the last line of an answer that still grows can become a mark.
pub(super) fn may_end_with_mark(text: &str) -> bool {
    let (head, line) = last_line(text);
    !is_blank(head) && may_become_mark(line)
}

/// An answer that arrives in parts. It holds back what can still be a mark.
#[derive(Default)]
struct HeldText {
    text: String,
    /// How many letters the caller has.
    sent: usize,
}

impl HeldText {
    fn of(call: &Call) -> Option<Self> {
        Some(Self {
            text: call.need("_buf")?,
            sent: call.need("_sent")?,
        })
    }

    fn after(self, result: impl Into<Value>) -> Answer {
        Answer::from(result.into())
            .changes("self._buf", self.text)
            .changes("self._sent", self.sent)
    }

    /// Returns the part that the person can see now.
    fn add(&mut self, new: &str) -> String {
        self.text += new;
        if may_become_mark(&self.text) {
            return String::new();
        }
        let end = if may_end_with_mark(&self.text) {
            last_line(&self.text).0.len()
        } else {
            self.text.len()
        };
        self.release(end)
    }

    /// The answer is complete. Returns the rest of it.
    fn end(&mut self) -> String {
        if is_mark(&self.text) {
            return String::new();
        }
        self.release(without_last_mark(&self.text).len())
    }

    fn release(&mut self, end: usize) -> String {
        let text = &self.text[..end];
        let rest: String = text.chars().skip(self.sent).collect();
        self.sent = self.sent.max(len(text));
        rest
    }
}

/// The text inside of a block of code or of `` ` `` signs, if they are around all of it.
fn without_code_signs(text: &str) -> &str {
    let mut text = strip(text);
    if text.len() >= 6
        && let Some(inner) = text
            .strip_prefix("```")
            .and_then(|text| text.strip_suffix("```"))
    {
        // The first line can have the name of a language.
        text = strip(inner.split_once('\n').map_or(inner, |(_, rest)| rest));
    }
    while text.len() >= 2 && text.starts_with('`') && text.ends_with('`') {
        text = strip(text.trim_matches('`'));
    }
    text
}

/// The first part of a line if it is code, such as the mark in `` `[SILENT]` nothing new ``.
fn without_first_code_signs(text: &str) -> &str {
    let rest = text.trim_start_matches('`');
    let signs = &text[..text.len() - rest.len()];
    match rest.find(signs) {
        Some(end) if !signs.is_empty() && !rest[..end].contains('\n') => strip(&rest[..end]),
        _ => text,
    }
}

/// Whether `[SILENT]` came with one wrong letter, or without its end.
fn is_broken_mark(text: &str) -> bool {
    static ONE_WORD: Pattern = Pattern::new(r"\[\s*([^\s\[\]]*)\s*(\]?)", "");
    const LETTERS: &str = "silent";
    let form: String = without_format_letters(text).nfkc().collect();
    let form = form.to_lowercase();
    let form = without_edge_signs(without_code_signs(&form));
    if len(form) > LONGEST_MARK {
        return false;
    }
    let Some(found) = ONE_WORD.fits(form) else {
        return false;
    };
    let word = group(&found, 1).unwrap_or_default();
    let is_open = group(&found, 2).is_none_or(str::is_empty);
    is_open && LETTERS.starts_with(word) || is_one_step_away(word, LETTERS)
}

/// Whether one letter is missing, is too much, is wrong, or changed places with the next one.
fn is_one_step_away(a: &str, b: &str) -> bool {
    let [a, b] = [a, b].map(|text| text.chars().collect::<Vec<_>>());
    if a.len() == b.len() {
        let wrong: Vec<_> = (0..a.len()).filter(|&place| a[place] != b[place]).collect();
        return match wrong[..] {
            [] | [_] => true,
            [first, second] => {
                second == first + 1 && a[first] == b[second] && a[second] == b[first]
            }
            _ => false,
        };
    }
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    long.len() == short.len() + 1
        && (0..long.len())
            .any(|place| long[..place] == short[..place] && long[place + 1..] == short[place..])
}

/// The same question for a job that runs without a person. Models often write a short note after the mark there.
fn says_nothing_by_itself(text: &str) -> bool {
    let text = without_format_letters(text);
    let text = strip(&text);
    let lines: Vec<_> = lines(text)
        .into_iter()
        .filter(|line| !is_blank(line))
        .collect();
    let [Some(first), Some(last)] = [lines.first(), lines.last()] else {
        return false;
    };
    let start = plain_form(without_first_code_signs(text));
    MARKS
        .iter()
        .any(|mark| mark.starts_with('[') && start.starts_with(mark))
        || is_broken_mark(text)
        || [text, first, last]
            .iter()
            .any(|part| is_mark(part) || is_mark(without_code_signs(part)))
}

/// Only a turn without an error can be silent.
pub(in crate::gateway) fn is_silent_turn(result: &Value, response: &Value) -> bool {
    let Some(result) = dictionary(result) else {
        return false;
    };
    let is_field_true = |name| result.get(name).is_some_and(is_true);
    if is_field_true("failed") {
        return false;
    }
    on_text(response, is_mark)
        || result.get("turn_exit_reason").and_then(Value::as_str) == Some(NOTHING_TO_ADD)
            && !on_text(response, |text| !is_blank(text))
}

fn is_healthy(result: &Value) -> bool {
    dictionary(result).is_some_and(|result| {
        !["failed", "partial", "interrupted", "error"]
            .iter()
            .any(|name| result.get(*name).is_some_and(is_true))
            && result.get("completed") != Some(&Value::Bool(false))
    })
}

/// Whether a part of the gateway began the turn, and not a person.
fn is_machine_notice(kind: &Value) -> bool {
    kind.as_str()
        .is_some_and(|kind| kind == INTERNAL_NOTICE || PRODUCER_NOTICES.contains(&kind))
}

/// What began a turn.
struct Event {
    is_internal: bool,
    is_heartbeat: bool,
    metadata: Map<String, Value>,
}

impl Event {
    fn of(call: &Call) -> Self {
        let field = |name| call.need::<Value>(name).unwrap_or_default();
        Self {
            is_internal: is_true(&field(".event.internal")),
            is_heartbeat: is_true(&field(".event._heartbeat_session_id")),
            metadata: dictionary(&field(".event.metadata"))
                .cloned()
                .unwrap_or_default(),
        }
    }

    /// How the client of this very turn wants to show it.
    async fn display(&self, call: &Call) -> Option<Result<Map<String, Value>, HermesError>> {
        let display: Object = call.need(DISPLAY)?;
        let event = Object::argument("event");
        Some(call.python(&display, "", json!([event]), json!({})).await)
    }

    /// The text of a card for a result that arrived later.
    fn card(&self) -> Map<String, Value> {
        let field = |name| self.metadata.get(name).and_then(Value::as_str);
        let mut card = Map::new();
        if self.is_internal
            && field("display_kind").is_some_and(|kind| PRODUCER_NOTICES.contains(&kind))
            && let Some(text) = field("display_text").filter(|text| !is_blank(text))
        {
            card.insert("display_text".to_owned(), text.into());
        }
        card
    }

    fn kind(&self, display: &Map<String, Value>) -> Value {
        match display.get("kind") {
            Some(kind) if is_true(kind) => kind.clone(),
            _ if !self.card().is_empty() => self.metadata["display_kind"].clone(),
            _ if self.is_internal || self.is_heartbeat => INTERNAL_NOTICE.into(),
            _ => Value::Null,
        }
    }

    fn shown(&self, display: &Map<String, Value>) -> Map<String, Value> {
        let mut shown = self.card();
        for name in ["title_preview", "reply_to"] {
            if let Some(value) = display.get(name).filter(|value| is_true(value)) {
                shown.insert(name.to_owned(), value.clone());
            }
        }
        shown
    }
}

async fn saved_metadata(call: &Call) -> Option<Result<Map<String, Value>, HermesError>> {
    let submission: Object = call.need(SUBMISSION)?;
    let event = Event::of(call);
    let mut metadata = match event.display(call).await? {
        Ok(display) => event.shown(&display),
        Err(error) => return Some(Err(error)),
    };
    let args = json!([Object::argument("event")]);
    let submission = call.python::<Map<_, _>>(&submission, "", args, json!({}));
    Some(submission.await.map(|submission| {
        metadata.extend(submission);
        metadata
    }))
}
