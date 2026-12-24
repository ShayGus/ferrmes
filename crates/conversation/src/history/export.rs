//! The command `/save` and the export of a chat: `hermes_cli.session_export`.

use chrono::SecondsFormat;
use serde_json::{Map, Value, json};

use super::{page, times};
use crate::{
    loose::{dict, split_lines, to_text},
    python::{is_true, json_dumps_utf8, repr, sorted, strip, title, write_pretty_json},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{inner, plain},
        values::Plain,
    },
    step::{Step, each},
};

macro_rules! here {
    ($name:literal) => {
        concat!("hermes_cli.session_export:", $name)
    };
}

const STORE: &str = "persistence.housekeeping.maintenance";

type Row = Map<String, Value>;

pub const RULES: &[Rule] = &[
    plain!(here!("export_projection"), &[], |call, transcript: bool| {
        projection(transcript)
    }),
    inner!(
        here!("export_timings"),
        |call, messages: Vec<Value>| async {
            let chat: Option<Value> = call.get("session_id");
            timings(&near(call), &messages, chat.as_ref()).await
        }
    ),
    inner!(here!("to_legacy_export_dict"), |call| async {
        let export = Live::argument(call, "export");
        let chat: Option<Value> = call.get("session_id");
        as_old(&export, chat).await
    }),
    inner!(here!("drop_undone_rows"), |call| async {
        let export = Live::argument(call, "export");
        let row: Value = export.field("").await?;
        let row = without_undone(&export, dict(&row).cloned().unwrap_or_default()).await?;
        for name in ["messages", "timings"] {
            export.put("", name, &row[name]).await?;
        }
        Ok(export)
    }),
    inner!(
        here!("load_save_snapshot"),
        |call, session_id: String, fmt: String| async {
            let is_text = matches!(fmt.as_str(), "md" | "html");
            let db = Live::argument(call, "db");
            let export = match Live::optional(call, "persistence") {
                Some(store) => {
                    let store = store.part("maintenance").await?;
                    if !is_text {
                        refuse_large(&store, &session_id).await?;
                    }
                    let make =
                        store.make_named("export_session", [&session_id], projection(is_text));
                    match make.await? {
                        Some(export) => Some(as_old(&export, None).await?),
                        None => None,
                    }
                }
                None => {
                    if !is_text {
                        db.call::<Value>("assert_export_safe", [&session_id])
                            .await?;
                    }
                    db.call_named("export_session", [&session_id], projection(is_text))
                        .await?
                }
            };
            match export {
                Some(Value::Object(export)) if !is_text && !export.is_empty() => {
                    without_undone(&db, export)
                        .await
                        .map(Value::Object)
                        .map(Some)
                }
                export => Ok(export),
            }
        }
    ),
    inner!(here!("normalize_save_format"), |call| async {
        let given: Option<String> = call.get("fmt").flatten();
        let given = given.filter(|given| !given.is_empty());
        let word = strip(given.as_deref().unwrap_or("json")).to_lowercase();
        Ok(match word.as_str() {
            "json" | "snapshot" => "json",
            "md" | "markdown" => "md",
            "html" => "html",
            _ => {
                let text = format!(
                    "Unknown format {} — expected one of: json, md, html",
                    repr(&word.into())
                );
                return Err(HermesError::new("builtins:ValueError", text));
            }
        })
    }),
    inner!(
        here!("render_session_for_save"),
        |call, fmt: String| async {
            let near = near(call);
            if fmt == "json" {
                return match call.get::<Plain>("session") {
                    Some(session) => pretty(&session.0),
                    // It has an object of Python in it.
                    None => {
                        let text = near.other("builtins:str");
                        let named = json!({"indent": 2, "ensure_ascii": false, "default": text});
                        let session = Live::argument(call, "session");
                        near.other("json:dumps")
                            .call_named("", [session], named)
                            .await
                    }
                };
            }
            let session: Value = call.get("session").unwrap_or_default();
            let session = dict(&session).cloned().unwrap_or_default();
            match fmt.as_str() {
                "md" => {
                    Text {
                        near,
                        session: &session,
                        chat: id_of(&session),
                    }
                    .whole()
                    .await
                }
                "html" => page::page(&near, &session).await,
                _ => {
                    let text = format!("Unknown save format: {}", repr(&fmt.into()));
                    Err(HermesError::new("builtins:ValueError", text))
                }
            }
        }
    ),
    plain!(
        here!("default_save_filename"),
        &[],
        |call, session_id: String, fmt: String| {
            let id: String = session_id
                .chars()
                .filter(|letter| letter.is_alphanumeric() || matches!(letter, '-' | '_'))
                .collect();
            let id = if id.is_empty() { "session" } else { &id };
            format!("hermes_session_{id}.{fmt}")
        }
    ),
];

fn near(call: &crate::rules::Call) -> Live<'_> {
    Live::name(call, here!("SAVE_USAGE"))
}

fn pretty(value: &Value) -> Step<String> {
    let mut text = Vec::new();
    write_pretty_json(&mut text, value).map_err(|error| HermesError::os(&error))?;
    Ok(String::from_utf8_lossy(&text).into_owned())
}

/// What an export takes with it. A text has what the person saw, also the turns that a summary replaced. A copy as
/// JSON has each stored row with its marks, because an import puts them back as they were.
fn projection(is_text: bool) -> Value {
    if is_text {
        json!({"include_compacted": true})
    } else {
        json!({"include_inactive": true})
    }
}

/// Refuses a chat that has more messages than `sessions.max_export_messages`. Zero is no limit.
async fn refuse_large(store: &Live<'_>, chat: &str) -> Step<()> {
    let most: i64 = store
        .function(here!("resolved_max_export_messages"), ())
        .await?;
    if most != 0 {
        store
            .call::<Value>("assert_export_safe", (chat, most))
            .await?;
    }
    Ok(())
}

/// The rows of the messages as the store has them.
async fn rows(export: &Live<'_>) -> Step<Vec<Value>> {
    let read = export
        .other("operator:methodcaller")
        .part_of("", ["as_wire_row"])
        .await?;
    let messages = export.part("messages").await?;
    each(&read, [messages]).await?.field("").await
}

/// The dictionary of one stored chat, or of a chat with its continuations as one chat.
async fn as_old(export: &Live<'_>, chat: Option<Value>) -> Step<Value> {
    if export
        .is_one_of(&[&format!("{STORE}:SessionExport")])
        .await?
    {
        return one(export).await.map(Value::Object);
    }
    let parts = export.part("segments").await?;
    let mut segments = Vec::new();
    for index in 0..parts.length().await? {
        if let Some(part) = parts.item(index).await? {
            segments.push(one(&part).await?);
        }
    }
    let mut whole = segments.last().cloned().unwrap_or_default();
    let messages = rows(export).await?;
    let ids: crate::rules::values::Items<Value> = export.field("lineage_session_ids").await?;
    let count: Value = export.field("message_count").await?;
    let timings = timings(export, &messages, chat.as_ref()).await?;
    whole.extend([
        ("segments".to_owned(), json!(segments)),
        ("lineage_session_ids".to_owned(), json!(ids.0)),
        ("message_count".to_owned(), count),
        ("messages".to_owned(), messages.into()),
        ("timings".to_owned(), timings),
    ]);
    Ok(whole.into())
}

async fn one(export: &Live<'_>) -> Step<Row> {
    let session = export.part("session").await?;
    let mut row: Row = session.call("as_dict", ()).await?;
    let messages = rows(export).await?;
    let id: Value = session.field("id").await?;
    let timings = timings(export, &messages, Some(&id)).await?;
    row.insert("messages".to_owned(), messages.into());
    row.insert("timings".to_owned(), timings);
    Ok(row)
}

/// Leaves out the rows that `/undo` or an edit took away. The rows that a summary replaced stay.
async fn without_undone(near: &Live<'_>, mut export: Row) -> Step<Row> {
    let mut messages = match export.get_mut("messages").map(Value::take) {
        Some(Value::Array(messages)) => messages,
        _ => Vec::new(),
    };
    messages.retain(|message| is_true(&message["active"]) || is_true(&message["compacted"]));
    let timings = timings(near, &messages, export.get("id")).await?;
    export.insert("messages".to_owned(), messages.into());
    export.insert("timings".to_owned(), timings);
    Ok(export)
}

/// How long each step took, without a word of the chat. Hermes stores no time of a model or of a tool, so these are
/// the times between the messages, and `complete` is always false.
async fn timings(near: &Live<'_>, messages: &[Value], chat: Option<&Value>) -> Step<Value> {
    let mut timed = Vec::new();
    let mut roles = Map::new();
    let mut calls = 0;
    for message in messages {
        if let Some(time) = times::known(near, &message["timestamp"], chat, "timestamp").await? {
            timed.push((message, time));
        }
        let role = &message["role"];
        let role = if is_true(role) {
            to_text(role)
        } else {
            "unknown".to_owned()
        };
        let count = roles.entry(role).or_insert_with(|| 0.into());
        *count = (count.as_u64().unwrap_or_default() + 1).into();
        calls += match &message["tool_calls"] {
            Value::Array(calls) => calls.len(),
            calls => usize::from(is_true(calls)),
        };
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "The times are between 1970 and 2103"
    )]
    let gap = |from: f64, to: f64| (((to - from) * 1000.0).round_ties_even() as i64).max(0);
    let steps: Vec<_> = timed
        .windows(2)
        .map(|pair| {
            let [(before, from), (after, to)] = [pair[0], pair[1]];
            json!({
                "from_message_id": before["id"], "to_message_id": after["id"],
                "from_role": before["role"], "to_role": after["role"], "gap_ms": gap(from, to),
            })
        })
        .collect();
    let (first, last) = (
        timed.first().map(|row| row.1),
        timed.last().map(|row| row.1),
    );
    let iso = |time: f64| {
        let time = times::moment(time);
        let is_whole = time.timestamp_subsec_micros() == 0;
        time.to_rfc3339_opts(
            if is_whole {
                SecondsFormat::Secs
            } else {
                SecondsFormat::Micros
            },
            false,
        )
    };
    Ok(json!({
        "source": "message_timestamps",
        "available": !timed.is_empty(),
        "complete": false,
        "unavailable_reason": timed.is_empty().then_some("no_timestamped_messages"),
        "message_timestamps": {"available": timed.len(), "missing": messages.len() - timed.len()},
        "first_message_at": first.map(iso),
        "last_message_at": last.map(iso),
        "wall_clock_ms": first.zip(last).map(|(first, last)| gap(first, last)),
        "largest_gap_ms": steps.iter().filter_map(|step| step["gap_ms"].as_i64()).max(),
        "tool_result_count": roles.get("tool").cloned().unwrap_or_else(|| 0.into()),
        "role_counts": roles,
        "tool_calls_emitted": calls,
        "intervals": steps,
    }))
}

fn id_of(session: &Row) -> String {
    let id = ["id", "session_id"].map(|name| session.get(name));
    let id = id.into_iter().flatten().find(|id| is_true(id));
    id.map_or_else(|| "unknown".to_owned(), to_text)
}

/// A text in one line.
fn line(text: &str) -> String {
    let line = split_lines(text).join(" ");
    strip(&line).to_owned()
}

fn heading(text: &str) -> String {
    let text = line(text);
    if text.is_empty() {
        "unknown".to_owned()
    } else {
        text
    }
}

/// The text of a message. A part that has no text stays as JSON.
fn content(content: &Value) -> String {
    match content {
        Value::Null => String::new(),
        Value::Array(parts) => {
            let parts: Vec<_> = parts
                .iter()
                .map(part)
                .filter(|part| !part.is_empty())
                .collect();
            parts.join("\n")
        }
        content => part(content),
    }
}

fn part(value: &Value) -> String {
    let Some(fields) = dict(value) else {
        return to_text(value);
    };
    let text = ["text", "content"]
        .into_iter()
        .find_map(|name| fields.get(name)?.as_str());
    match text {
        Some(text) => text.to_owned(),
        None => json_dumps_utf8(&sorted(value.clone())).unwrap_or_default(),
    }
}

/// A text in a box. The box has more signs than the longest one in the text.
fn fenced(text: &str) -> String {
    let mut fence = "```".to_owned();
    while text.contains(&fence) {
        fence.push('`');
    }
    format!("{fence}text\n{text}\n{fence}")
}

/// `html.escape(text)`.
fn escape(text: &str) -> String {
    let text = text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    text.replace('"', "&quot;").replace('\'', "&#x27;")
}

/// A chat as a Markdown text.
struct Text<'s, 'a> {
    near: Live<'a>,
    session: &'s Row,
    chat: String,
}

impl Text<'_, '_> {
    async fn time(&self, value: Option<&Value>) -> Step<Option<String>> {
        let Some(value) = value.filter(|value| !value.is_null()) else {
            return Ok(None);
        };
        let chat = json!(self.chat);
        let time = times::known(&self.near, value, Some(&chat), "timestamp").await?;
        // A damaged time looks odd, but it does not stop the export.
        let time = time.map(|time| times::moment(time).to_rfc3339_opts(SecondsFormat::Secs, true));
        Ok(Some(time.unwrap_or_else(|| to_text(value))))
    }

    async fn whole(&self) -> Step<String> {
        let mut lines = self.top().await?;
        lines.push(String::new());
        let messages = self.session.get("messages").and_then(Value::as_array);
        let messages: Vec<_> = messages.into_iter().flatten().filter_map(dict).collect();
        let mut shown = Vec::new();
        for message in messages {
            if message.get("role").is_none_or(|role| role != "system") {
                shown.push(message);
            }
        }
        if shown.is_empty() {
            lines.extend(["_No messages found._".to_owned(), String::new()]);
        }
        for message in shown {
            self.message(&mut lines, message).await?;
        }
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        Ok(lines.join("\n") + "\n")
    }

    async fn top(&self) -> Step<Vec<String>> {
        let field = |name: &str| {
            self.session
                .get(name)
                .filter(|value| is_true(value))
                .map(to_text)
        };
        let name = field("title")
            .map(|title| strip(&title).to_owned())
            .filter(|title| !title.is_empty());
        let name = heading(name.as_deref().unwrap_or(&self.chat));
        let mut lines = vec![
            format!("# Session: {name}"),
            format!("- Session ID: `{}`", self.chat),
        ];
        lines.extend(field("source").map(|source| format!("- Source: `{source}`")));
        lines.extend(field("model").map(|model| format!("- Model: `{model}`")));
        lines.extend(field("title").map(|title| format!("- Title: {}", line(&title))));
        let started = self.time(self.session.get("started_at")).await?;
        lines.extend(
            started
                .filter(|text| !text.is_empty())
                .map(|started| format!("- Started: {started}")),
        );
        let count = self
            .session
            .get("message_count")
            .filter(|count| !count.is_null());
        lines.extend(count.map(|count| format!("- Messages: {}", to_text(count))));
        Ok(lines)
    }

    async fn message(&self, lines: &mut Vec<String>, message: &Row) -> Step<()> {
        let field = |name: &str| {
            message
                .get(name)
                .filter(|value| is_true(value))
                .map(to_text)
        };
        let role = field("role").unwrap_or_else(|| "unknown".to_owned());
        let time = self
            .time(message.get("timestamp"))
            .await?
            .filter(|time| !time.is_empty());
        let end = time.map_or_default(|time| format!(" - {time}"));
        let text = content(message.get("content").unwrap_or(&Value::Null));
        if role == "tool" {
            let tool = field("tool_name").or_else(|| field("name")).unwrap_or(role);
            lines.extend([
                format!("## Tool: {}{end}", heading(&tool)),
                String::new(),
                format!("<details><summary>{}</summary>", escape(&tool)),
                String::new(),
                fenced(&text),
                String::new(),
                "</details>".to_owned(),
            ]);
        } else {
            lines.extend([format!("## {}{end}", title(&role)), String::new(), text]);
        }
        lines.push(String::new());
        Ok(())
    }
}
