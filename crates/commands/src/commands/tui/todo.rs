//! The list of tasks of the agent, the work of its helpers, and the result of a tool, in the form that a client shows.

use std::collections::HashSet;

use serde_json::{Map, Value, json};

use super::super::{
    command::whole_number,
    loose::{Items, text, to_text},
    step::{Step, except, is_a, new},
};
use crate::{
    python::strip,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{PlainRef, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.tool_progress:_normalize_todo_state", |call| {
        let value: Value = call.get("value")?;
        Step::Ok(tasks(&value))
    }),
    function!(
        "tui_gateway.tool_progress:_todo_state_from_history",
        |call| {
            let any = Live::name(&call, "tools.todo_tool:__dict__");
            let history: Value = call.get("history")?;
            of_history(&any, &history).await
        }
    ),
    function!("tui_gateway.tool_progress:_todo_state_from_db", |call| {
        let store = Live::argument(&call, "db");
        of_store(&store, call.get("session_id")?).await
    }),
    function!("tui_gateway.tool_progress:_tool_result_text", |call| {
        let result = Live::argument(&call, "result");
        result_text(&result).await
    }),
    function!("tui_gateway.tool_progress:_cap_tui_verbose_text", |call| {
        let text: String = call.get("text")?;
        Step::Ok(end_of(&text))
    }),
    function!("tui_gateway.tool_progress:_subagent_payload", |call| {
        let helper = Helper {
            event: call.get("event_type")?,
            tool: call.get("name")?,
            words: call.get("preview")?,
            fields: call.get("kw")?,
            is_reasoning_shown: call.get("show_reasoning")?,
        };
        helper.shown()
    }),
];

/// The most letters that a stored list of tasks can have.
const LONGEST: usize = 512_000;

/// The list of tasks and its number. `None` when it is no such list, or when the agent never wrote one.
fn tasks(value: &Value) -> Option<Value> {
    let tasks = value.get("todos")?.as_array()?;
    let number = Some(&value["revision"]).filter(|number| is_true(number));
    let number = number.map_or(Some(0), whole)?.max(0);
    (!tasks.is_empty() || number != 0).then(
        || json!({"todos": tasks.iter().map(PlainRef).collect::<Vec<_>>(), "revision": number}),
    )
}

/// The number of `int(value)`.
fn whole(value: &Value) -> Option<i64> {
    match value {
        Value::Bool(is_one) => Some(i64::from(*is_one)),
        #[expect(
            clippy::cast_possible_truncation,
            reason = "Python cuts the number in the same way"
        )]
        Value::Number(number) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|number| number as i64)),
        Value::String(text) => whole_number(text),
        _ => None,
    }
}

/// The newest list of tasks in the messages of a chat.
async fn of_history(any: &Live<'_>, history: &Value) -> Step<Option<Value>> {
    let rows = history.as_array().into_iter().flatten();
    let calls = rows
        .clone()
        .filter_map(|row| row.get("tool_calls")?.as_array());
    let mut ids = HashSet::new();
    let mut unsure = Vec::new();
    for call in calls.flatten().filter(|call| is_true(&call["id"])) {
        let function = &call["function"];
        match function["name"].as_str() {
            Some("todo_list" | "todo") => {
                ids.insert(call["id"].to_string());
            }
            // One tool can call another one, and Python reads the name of that one.
            Some("tool_call") if function["arguments"].to_string().contains("todo") => {
                unsure.push(call);
            }
            _ => {}
        }
    }
    if !unsure.is_empty() {
        let is_list = any.other("tools.todo_tool:is_todo_tool_call");
        let all = new("builtins:map", (is_list, &unsure), json!({}));
        let all = any.function::<Vec<bool>>("builtins:list", [all]).await;
        let all = match except(all)? {
            Ok(all) => all,
            Err(error) => {
                tracing::debug!("failed to derive todo state from history: {}", error.text());
                return Ok(None);
            }
        };
        let lists = unsure.iter().zip(all).filter(|(_, is_list)| *is_list);
        ids.extend(lists.map(|(call, _)| call["id"].to_string()));
    }
    if ids.is_empty() {
        return Ok(None);
    }
    let results = rows.rev().filter(|row| {
        row["role"] == "tool"
            && row
                .get("tool_call_id")
                .is_some_and(|id| ids.contains(&id.to_string()))
    });
    let texts = results.filter_map(|row| row.get("content")?.as_str());
    let mut texts = texts.filter(|text| text.contains("\"todos\"") && !is_too_long(text));
    // A result that is no JSON does not count, and an older one can be right.
    let newest = texts.find_map(|text| serde_json::from_str::<Value>(text).ok());
    Ok(newest.as_ref().and_then(tasks))
}

fn is_too_long(text: &str) -> bool {
    text.len() > LONGEST && text.chars().count() > LONGEST
}

/// The newest list of tasks in the database. It reads only the one message with the list.
async fn of_store(store: &Live<'_>, id: Value) -> Step<Option<Value>> {
    if !store
        .is_one_of(&["persistence_assembly:Persistence"])
        .await?
    {
        return Ok(None);
    }
    let read = async {
        let most = store.other("tools.todo_tool:MAX_TODO_RESULT_CHARS");
        let named = json!({"max_chars": most});
        let read = "messages.latest_todo_result";
        store.call_named::<Value>(read, [id], named).await
    };
    match except(read.await)? {
        Ok(content) => {
            let text = content.as_str().filter(|text| !is_too_long(text));
            let state: Option<Value> = text.and_then(|text| serde_json::from_str(text).ok());
            Ok(state.as_ref().and_then(tasks))
        }
        Err(error) => {
            if !is_a(
                store,
                &error,
                &["builtins:TypeError", "builtins:ValueError"],
            )
            .await?
            {
                tracing::debug!("failed to read persisted todo state: {}", error.text());
            }
            Ok(None)
        }
    }
}

/// The end of the result of a tool, without secrets.
async fn result_text(result: &Live<'_>) -> Step<String> {
    let summary = "session_rules.turns:_multimodal_text_summary";
    let text = match except(result.function::<Value>(summary, [result]).await)? {
        Ok(text) => text,
        Err(_) => result.function("builtins:str", [result]).await?,
    };
    let redact = result.other("agent.redact:redact_sensitive_text");
    let text = redact.call_named::<String>("", [text], json!({"force": true}));
    // Without this step the text can have a secret, so the client gets none.
    Ok(except(text.await)?.map_or_default(|text| end_of(&text)))
}

/// The last lines of a long text, with a note about the lines before them.
pub(super) fn end_of(text: &str) -> String {
    const LETTERS: usize = 1000;
    const LINES: usize = 16;
    let length = text.chars().count();
    if length <= LETTERS && text.matches('\n').count() < LINES {
        return text.to_owned();
    }
    let first_line = text.rmatch_indices('\n').nth(LINES - 1);
    let first_line = first_line.map_or(0, |(end, _)| end + 1);
    let first_letter = text.char_indices().nth_back(LETTERS - 1);
    let first_letter = first_letter.map_or(0, |(at, _)| at);
    let mut start = first_line.max(first_letter);
    if start > first_line
        && let Some(end) = text[start..].find('\n').map(|end| start + end)
        && end + 1 < text.len()
    {
        start = end + 1;
    }
    let end = text[start..].trim_start_matches(crate::python::is_space);
    let letters = length - end.chars().count();
    let left_out = match text[..start].matches('\n').count() {
        0 => format!("{letters} chars"),
        lines => format!("{lines} lines / {letters} chars"),
    };
    format!("[showing verbose tail; omitted {left_out}]\n{end}")
}

/// An event of a helper of the agent.
struct Helper {
    event: String,
    tool: Value,
    words: Value,
    fields: Map<String, Value>,
    is_reasoning_shown: bool,
}

impl Helper {
    fn shown(self) -> Step<Value> {
        let field = |name: &str| match name {
            "tool_name" => &self.tool,
            "text" => &self.words,
            name => self.fields.get(name).unwrap_or(&Value::Null),
        };
        let number = |name: &str, without: i64| {
            let value = Some(field(name)).filter(|value| is_true(value));
            value.map_or(Ok(without), must_be_whole)
        };
        let mut shown = json!({
            "goal": text(field("goal")), "task_count": number("task_count", 1)?,
            "task_index": number("task_index", 0)?,
        });
        for (name, kind) in FIELDS {
            let value = field(name);
            let is_there = match kind {
                Kind::Text | Kind::Texts | Kind::List => is_true(value),
                Kind::Whole | Kind::MaybeWhole | Kind::Number => !value.is_null(),
            };
            if !is_there {
                continue;
            }
            shown[*name] = match kind {
                Kind::Text => to_text(value).into(),
                Kind::Texts => items(value).iter().map(to_text).collect(),
                Kind::List => items(value).into(),
                Kind::Whole => must_be_whole(value)?.into(),
                Kind::MaybeWhole => match whole(value) {
                    Some(number) => number.into(),
                    None => continue,
                },
                Kind::Number => must_be_number(value)?.into(),
            };
        }
        let has_words = is_true(&self.words);
        if self.event == "subagent.thinking"
            && !self.is_reasoning_shown
            && let Value::Object(shown) = &mut shown
        {
            // The person does not want to see what the agent thinks.
            shown.shift_remove("text");
        }
        if has_words && self.event == "subagent.tool" {
            shown["tool_preview"] = to_text(&self.words).into();
            shown["text"] = to_text(&self.words).into();
        }
        Ok(shown)
    }
}

/// How the server changes a field, or none for another value.
/// It is `tui_gateway.tool_progress:_not_none` of Hermes, `tui_gateway.tool_progress:_str_list` of Hermes and
/// `tui_gateway.tool_progress:_int_or_skip` of Hermes.
enum Kind {
    Text,
    Texts,
    List,
    Whole,
    /// Older programs can send something else here, and then the client gets nothing.
    MaybeWhole,
    Number,
}

const FIELDS: &[(&str, Kind)] = &[
    ("subagent_id", Kind::Text),
    ("parent_id", Kind::Text),
    ("child_session_id", Kind::Text),
    ("delegation_id", Kind::Text),
    ("depth", Kind::Whole),
    ("model", Kind::Text),
    ("tool_count", Kind::Whole),
    ("toolsets", Kind::Texts),
    ("input_tokens", Kind::MaybeWhole),
    ("output_tokens", Kind::MaybeWhole),
    ("reasoning_tokens", Kind::MaybeWhole),
    ("api_calls", Kind::MaybeWhole),
    ("files_read", Kind::Texts),
    ("files_written", Kind::Texts),
    ("output_tail", Kind::List),
    ("tool_name", Kind::Text),
    ("text", Kind::Text),
    ("status", Kind::Text),
    ("summary", Kind::Text),
    ("duration_seconds", Kind::Number),
];

fn items(value: &Value) -> Vec<Value> {
    serde_json::from_value::<Items<Value>>(value.clone()).map_or_default(Items::into_vec)
}

fn must_be_whole(value: &Value) -> Step<i64> {
    whole(value).ok_or_else(|| no_number(value))
}

fn must_be_number(value: &Value) -> Step<f64> {
    let number = match value {
        Value::Bool(is_one) => Some(f64::from(u8::from(*is_one))),
        Value::String(text) => strip(text).parse().ok(),
        value => value.as_f64(),
    };
    number.ok_or_else(|| no_number(value))
}

fn no_number(value: &Value) -> HermesError {
    let class = if value.is_string() {
        "builtins:ValueError"
    } else {
        "builtins:TypeError"
    };
    HermesError::new(class, format!("this is no number: {value}"))
}

#[cfg(test)]
mod tests {
    use super::end_of;

    /// The texts come from `_cap_tui_verbose_text` of Hermes v1.0.8.
    #[test]
    fn a_long_result_shows_its_end() {
        assert_eq!(end_of("one\ntwo"), "one\ntwo");
        let lines: Vec<_> = (0..20).map(|line| line.to_string()).collect();
        let shown = format!(
            "[showing verbose tail; omitted 4 lines / 8 chars]\n{}",
            lines[4..].join("\n")
        );
        assert_eq!(end_of(&lines.join("\n")), shown);
        let shown = format!(
            "[showing verbose tail; omitted 500 chars]\n{}",
            "é".repeat(1000)
        );
        assert_eq!(end_of(&"é".repeat(1500)), shown);
    }
}
