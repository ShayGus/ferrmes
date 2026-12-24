//! The text of the news about a task.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

use super::KEPT;
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    delivery::objects::translated,
    python::{first_letters, pattern, str_of, strip, whole_number, words},
    rules::{Rule, live::Live, macros::flow, values::Tuple},
    turn::tools::{attributes, some},
};

/// The kinds that hand a decision back to the chat, so its agent must read them. The order is the order in the text.
pub(super) const WAKES: [&str; 8] = [
    "completed",
    "gave_up",
    "crashed",
    "timed_out",
    "blocked",
    "review_requested",
    "changes_requested",
    "block_loop_detected",
];
static LOCAL_PATH: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(^|[^\w:/])(?:/(?:Users|home|private|tmp|var|etc|workspace)/[^\s,;]+|[A-Za-z]:\\[^\s,;]+)",
    )
});

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.kanban_watchers_notifier:diagnostic_event",
        |call| async {
            Ok(Event::of(&Live::argument(call, "ev"))
                .await?
                .is_diagnostic())
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.kanban_watchers_notifier:_safe_review_reason",
        |call, value: Value, limit: usize| async {
            let near = Live::name(call, "gateway.kanban_watchers_notifier:t");
            safe_reason(&near, &value, limit).await
        }
    ),
    flow!(
        "gateway.kanban_watchers_notifier:_payload",
        |call, key: String| async {
            let event = Event::of(&Live::argument(call, "ev")).await?;
            Ok(event.payload.some(&key).cloned())
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.kanban_watchers_notifier:_clip",
        |call, key: String, msg_key: String, limit: usize| async {
            let live = Live::argument(call, "ev");
            clip(&live, &Event::of(&live).await?, &key, &msg_key, limit).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.kanban_watchers_notifier:_first_line",
        |_call, text: String, limit: usize| async { Ok(first_line(&text, limit)) }
    ),
    flow!(
        "gateway.kanban_watchers_notifier:_fmt_completed",
        |call| async {
            let (event, task) = given(call).await?;
            completed(&task, &event).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.kanban_watchers_notifier:_fmt_review_requested",
        |call| async {
            let (event, task) = given(call).await?;
            review_requested(&task, &event).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.kanban_watchers_notifier:_fmt_changes_requested",
        |call| async {
            let (event, task) = given(call).await?;
            changes_requested(&task, &event).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.kanban_watchers_notifier:_fmt_block_loop_detected",
        |call| async {
            let (event, task) = given(call).await?;
            blocked_again(&task, &event).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.kanban_watchers_notifier:_fmt_gave_up",
        |call| async {
            let (event, task) = given(call).await?;
            gave_up(&task, &event).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.kanban_watchers_notifier:_fmt_timed_out",
        |call| async {
            let (event, task) = given(call).await?;
            timed_out(&task, &event).await
        }
    )
    .keeps(KEPT),
];

/// Something that happened to a task.
pub(super) struct Event {
    pub(super) kind: String,
    pub(super) payload: Dictionary,
}

impl Event {
    pub(super) async fn of(live: &Live<'_>) -> Done<Self> {
        let [kind, payload] = attributes(live, ["kind", "payload"]).await?;
        Ok(Self {
            kind: kind.as_str().unwrap_or_default().to_owned(),
            payload: Dictionary::or_empty(Some(&payload)),
        })
    }

    /// Whether something is wrong with the program, and not with the task.
    pub(super) fn is_diagnostic(&self) -> bool {
        let is = |key: &str, words: &[&str]| {
            let value = self.payload.value(key);
            value.as_str().is_some_and(|value| words.contains(&value))
        };
        match self.kind.as_str() {
            "crashed" | "timed_out" | "gave_up" => true,
            "blocked" | "block_loop_detected" => !is("kind", &["needs_input"]),
            "status" => is("status", &["blocked", "triage"]),
            _ => false,
        }
    }

    pub(super) fn is_wake(&self) -> bool {
        WAKES.contains(&self.kind.as_str())
    }

    fn text(&self, key: &str) -> Option<String> {
        self.payload.some(key).map(str_of)
    }
}

/// The message for the chat, what the worker says for the next one, and what a reviewer wants to have changed.
pub(super) type Words = Tuple<(String, Option<String>, Option<String>)>;

const fn only(message: String) -> Words {
    Tuple {
        items: (message, None, None),
    }
}

/// The parts of a message that are the same for all events of a task.
struct Task<'a> {
    live: Live<'a>,
    head: Value,
    title: Value,
    board: Value,
    id: Value,
}

impl<'a> Task<'a> {
    async fn of(live: Live<'a>) -> Done<Self> {
        let names = ["head", "title", "board_tag", "task_id"];
        let [head, title, board, id] = attributes(&live, names).await?;
        Ok(Self {
            live,
            head,
            title,
            board,
            id,
        })
    }

    async fn say(&self, key: &str, values: Value) -> Done<String> {
        translated(&self.live, &format!("gateway.kanban.ping.{key}"), values).await
    }

    async fn clip(&self, event: &Event, key: &str, name: &str, limit: usize) -> Done<String> {
        let name = format!("gateway.kanban.ping.{name}");
        clip(&self.live, event, key, &name, limit).await
    }

    async fn ends(&self, key: &str, end: Option<&str>) -> Done<String> {
        let end = end.map_or_default(|end| format!("\n{end}"));
        let values = json!({"head": self.head, "title": self.title, "handoff": end});
        self.say(key, values).await
    }
}

async fn given(call: &crate::gateway::rules::Call) -> Done<(Event, Task<'_>)> {
    let event = Event::of(&Live::argument(call, "ev")).await?;
    Ok((event, Task::of(Live::argument(call, "n")).await?))
}

/// The words for an event. Some kinds are quiet.
pub(super) async fn words_of(event: &Event, news: &Live<'_>) -> Done<Option<Words>> {
    let task = Task::of(news.clone()).await?;
    Ok(Some(match event.kind.as_str() {
        "completed" => completed(&task, event).await?,
        "blocked" => {
            let reason = task.clip(event, "reason", "reason_suffix", 160).await?;
            let values = json!({"head": task.head, "reason": reason});
            only(task.say("blocked", values).await?)
        }
        "gave_up" => gave_up(&task, event).await?,
        "crashed" => only(task.say("crashed", json!({"head": task.head})).await?),
        "timed_out" => timed_out(&task, event).await?,
        "status" => {
            let status = event.payload.some("status").cloned();
            let status = status.unwrap_or_else(|| "".into());
            let values = json!({"head": task.head, "status": status});
            only(task.say("status", values).await?)
        }
        "review_requested" => review_requested(&task, event).await?,
        "changes_requested" => changes_requested(&task, event).await?,
        "block_loop_detected" => blocked_again(&task, event).await?,
        _ => return Ok(None),
    }))
}

async fn clip(near: &Live<'_>, event: &Event, key: &str, name: &str, limit: usize) -> Done<String> {
    match event.text(key) {
        Some(text) => {
            let value = first_letters(&text, limit);
            translated(near, name, json!({"value": value})).await
        }
        None => Ok(String::new()),
    }
}

/// The first line of `text.splitlines()`.
fn first_line(text: &str, limit: usize) -> String {
    let is_end = |letter| {
        matches!(
            letter,
            '\n' | '\r' | '\x0b' | '\x0c' | '\x1c'..='\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}'
        )
    };
    let line = strip(text).split(is_end).next().unwrap_or_default();
    let line = if line.is_empty() { text } else { line };
    first_letters(line, limit).to_owned()
}

async fn completed(task: &Task<'_>, event: &Event) -> Done<Words> {
    let mut end = event.text("summary").map(|text| first_line(&text, 200));
    if end.is_none()
        && let Some(row) = task.live.child("task").await?
    {
        let [result] = attributes(&row, ["result"]).await?;
        end = some(&result).map(|result| first_line(&str_of(result), 160));
    }
    let message = task.ends("completed", end.as_deref()).await?;
    Ok(Tuple {
        items: (message, end, None),
    })
}

/// The work is done and waits for a reviewer.
async fn review_requested(task: &Task<'_>, event: &Event) -> Done<Words> {
    let summary = event.text("summary");
    let end = summary.as_deref().map(|text| first_letters(text, 200));
    let message = task.ends("review_requested", end).await?;
    let end = summary.map(|text| first_line(&text, 200));
    Ok(Tuple {
        items: (message, end, None),
    })
}

async fn changes_requested(task: &Task<'_>, event: &Event) -> Done<Words> {
    let near = &task.live;
    let safe = async |key: &str, limit| {
        let value = event.payload.value(key);
        safe_reason(near, &value, limit).await
    };
    let mut reason = safe("reason", 160).await?;
    let reviewer = safe("reviewer", 48).await?;
    let worker = safe("implementer", 48).await?;
    if reason.is_empty() {
        reason = task.say("changes_default_reason", json!({})).await?;
    }
    let mut people = String::new();
    if !reviewer.is_empty() {
        people += &task
            .say("reviewer_suffix", json!({"reviewer": reviewer}))
            .await?;
    }
    if !worker.is_empty() {
        people += &task
            .say("implementer_suffix", json!({"implementer": worker}))
            .await?;
    }
    let values = json!({
        "board_tag": task.board, "task_id": task.id, "reason": reason, "provenance": people,
    });
    let message = task.say("changes_requested", values).await?;
    Ok(Tuple {
        items: (message, None, Some(reason)),
    })
}

/// The task stopped again and again for the same reason. Only a question for the owner says that a person must decide.
async fn blocked_again(task: &Task<'_>, event: &Event) -> Done<Words> {
    let is_question = event.payload.value("kind") == "needs_input";
    let why = if is_question {
        "triage_decision"
    } else {
        "triage_attention"
    };
    let why = task.say(why, json!({})).await?;
    let count = task.clip(event, "recurrences", "triage_recurrences", 200);
    let count = count.await?;
    let reason = task.clip(event, "reason", "reason_suffix", 160).await?;
    let values = json!({"head": task.head, "why": why, "recurrences": count, "reason": reason});
    Ok(only(task.say("triage", values).await?))
}

/// No worker could do the task, and it waits for a person.
async fn gave_up(task: &Task<'_>, event: &Event) -> Done<Words> {
    let count = match event.payload.some("failures") {
        Some(count) => {
            let values = json!({"count": whole_number(count)});
            task.say("failed_n_times", values).await?
        }
        None => task.say("kept_failing", json!({})).await?,
    };
    let last = task.clip(event, "error", "last_error", 160).await?;
    let values = json!({"head": task.head, "count": count, "last": last, "task_id": task.id});
    Ok(only(task.say("gave_up", values).await?))
}

async fn timed_out(task: &Task<'_>, event: &Event) -> Done<Words> {
    let limit = event.payload.some("limit_seconds").and_then(whole_number);
    let span = match limit.map(minutes) {
        Some(minutes) if minutes > 0 => {
            task.say("limit_minutes", json!({"minutes": minutes}))
                .await?
        }
        _ => task.say("limit_generic", json!({})).await?,
    };
    let values = json!({"head": task.head, "span": span});
    Ok(only(task.say("timed_out", values).await?))
}

/// `round(seconds / 60)`, and 1 for a short time. Python rounds a half to the even number.
fn minutes(seconds: i64) -> i64 {
    if seconds == 0 {
        return 0;
    }
    let (whole, rest) = (seconds.div_euclid(60), seconds.rem_euclid(60));
    let is_up = rest > 30 || rest == 30 && whole % 2 != 0;
    (whole + i64::from(is_up)).max(1)
}

/// The words of a reviewer without secrets and without the paths of this computer.
async fn safe_reason(near: &Live<'_>, value: &Value, limit: usize) -> Done<String> {
    let text = if value.is_null() {
        String::new()
    } else {
        str_of(value)
    };
    let hide = near.other("agent.redact:redact_sensitive_text");
    let named = json!({"force": true, "redact_url_credentials": true});
    let text: String = hide.call_named("", [text], named).await?;
    Ok(short_reason(&text, limit))
}

fn short_reason(text: &str, limit: usize) -> String {
    let text = LOCAL_PATH.replace_all(text, "${1}[local path]");
    let text = words(&text).collect::<Vec<_>>().join(" ");
    if text.chars().count() <= limit {
        return text;
    }
    let start = first_letters(&text, limit.saturating_sub(1));
    start.trim_end().to_owned() + "…"
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn event(kind: &str, payload: &Value) -> Event {
        Event {
            kind: kind.to_owned(),
            payload: Dictionary::or_empty(Some(payload)),
        }
    }

    #[test]
    fn a_question_for_the_owner_is_no_trouble_of_the_program() {
        assert!(event("crashed", &json!(null)).is_diagnostic());
        assert!(event("blocked", &json!({"kind": "transient"})).is_diagnostic());
        assert!(!event("blocked", &json!({"kind": "needs_input"})).is_diagnostic());
        assert!(event("status", &json!({"status": "triage"})).is_diagnostic());
        assert!(!event("completed", &json!({})).is_diagnostic());
    }

    #[test]
    fn a_reason_has_no_path_of_this_computer() {
        let text = "see /home/anna/a.txt, (/tmp/b) and\nhttps://a.org/home/c C:\\x\\y";
        assert_eq!(
            short_reason(text, 160),
            "see [local path], ([local path] and https://a.org/home/c [local path]"
        );
        assert_eq!(short_reason("a bcd", 3), "a…");
    }

    #[test]
    fn a_time_is_at_least_one_minute() {
        let found = [0, 20, 90, 150, 600].map(minutes);
        assert_eq!(found, [0, 1, 2, 2, 10]);
    }

    #[test]
    fn a_text_gives_its_first_line() {
        assert_eq!(first_line("\n one\r\ntwo", 200), "one");
        assert_eq!(first_line("abc", 2), "ab");
        assert_eq!(first_line("  ", 1), " ");
    }
}
