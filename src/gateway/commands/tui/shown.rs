//! The stored messages of a chat in the form that a client shows to a person: without the notes for the model, and with
//! a short text for each use of a tool.

use std::{collections::HashMap, sync::LazyLock};

use regex::Regex;
use serde_json::{Map, Value, json};

use super::super::{
    loose::{dict, text, to_text},
    step::Step,
};
use super::{bounds, pictures};
use crate::gateway::{
    python::{pattern, strip},
    rules::{
        Rule,
        live::Live,
        values::{Plain, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.session_history:_history_to_messages", |call| {
        let any = Live::name(&call, "tui_gateway.server:__dict__");
        let history: Vec<Value> = call.get("history")?;
        let with_links: Value = call.get("image_urls")?;
        let home = any.given("profile_home");
        messages(&any, history, is_true(&with_links), &home).await
    }),
    function!("tui_gateway.session_history:_coerce_message_text", |call| {
        let content: Value = call.get("content")?;
        let with_links: Value = call.get("image_urls")?;
        Step::Ok(text_of(&content, is_true(&with_links)))
    }),
    function!("tui_gateway.session_history:_history_dict_text", |call| {
        let content: Map<String, Value> = call.get("content")?;
        let with_links: Value = call.get("image_urls")?;
        Step::Ok(text_of_part(&content, is_true(&with_links)))
    }),
    function!(
        "tui_gateway.session_history:_skill_scaffold_projection",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:__dict__");
            let content: String = call.get("content_text")?;
            typed_skill(&any, &content).await
        }
    ),
];

type Row = Map<String, Value>;

/// The parts of an answer that a client can show when the answer has no text.
const DETAILS: [&str; 5] = [
    "reasoning",
    "reasoning_content",
    "reasoning_details",
    "codex_reasoning_items",
    "codex_message_items",
];

/// The tools whose result a client shows. The result of another tool does not go to the client.
const SHOWN_TOOLS: [&str; 4] = ["write_file", "patch", "skill_manage", "clarify"];

async fn messages(
    any: &Live<'_>,
    history: Vec<Value>,
    with_links: bool,
    home: &Live<'_>,
) -> Step<Value> {
    let mut shown = Vec::new();
    let mut calls = HashMap::new();
    let mut tools = Vec::new();
    for row in without_summaries(any, history).await? {
        let role = row.get("role").and_then(Value::as_str).unwrap_or_default();
        if !["user", "assistant", "tool", "system"].contains(&role) {
            continue;
        }
        if role == "assistant" {
            remember(&row, &mut calls);
        }
        if row.get("display_kind").is_some_and(|kind| kind == "hidden") {
            continue;
        }
        if role == "tool" {
            // Python has the texts for the tools. It gets all of them at the end, in one step.
            let (name, args) = used_tool(&row, &calls);
            tools.push((shown.len(), name.clone(), args.clone()));
            shown.push(tool(&row, name, args));
        } else if let Some(row) = message(any, &row, with_links).await? {
            shown.push(row);
        }
    }
    name_tools(any, &mut shown, tools).await?;
    if !shown.iter().any(|row| has(row, "codex_message_items")) {
        return Ok(json!(shown));
    }
    let project = any.other("agent.history_commentary:project_history_commentary");
    project.call_named("", [shown], json!({"home": home})).await
}

fn has(row: &Row, key: &str) -> bool {
    row.get(key).is_some_and(is_true)
}

/// The rows without the texts that the compression of the chat wrote for the model.
async fn without_summaries(any: &Live<'_>, history: Vec<Value>) -> Step<Vec<Row>> {
    // Only Python knows all the forms of these texts, so it gets the rows that can have one.
    let mut rows = Vec::new();
    let mut unsure = Vec::new();
    for row in history {
        let Some(row) = dict(&row).cloned() else {
            continue;
        };
        if can_be_summary(&row) {
            unsure.push(row.clone());
            rows.push(None);
        } else {
            rows.push(Some(row));
        }
    }
    if unsure.is_empty() {
        return Ok(rows.into_iter().flatten().collect());
    }
    let project = any.other("tui_gateway.server:project_compaction_message_for_display");
    let all = any.made_by("builtins:map", (project, unsure)).await?;
    let known: Vec<Option<Row>> = any.function("builtins:list", [all]).await?;
    let mut known = known.into_iter();
    let rows = rows
        .into_iter()
        .filter_map(|row| row.or_else(|| known.next().flatten()));
    Ok(rows.collect())
}

/// Whether a row has a mark of a compression. A row with a mark can also be a message that a person wrote.
fn can_be_summary(row: &Row) -> bool {
    const MARKS: [&str; 6] = [
        "[CONTEXT COMPACTION",
        "[CONTEXT SUMMARY]:",
        "[END OF PRIOR CONTEXT",
        "END OF CONTEXT SUMMARY",
        "[STILL IN PROGRESS",
        "Continue from the compressed conversation context above.",
    ];
    fn is_marked(value: &Value) -> bool {
        match value {
            Value::String(text) => MARKS.iter().any(|mark| text.contains(mark)),
            Value::Array(items) => items.iter().any(is_marked),
            Value::Object(pairs) => pairs.values().any(is_marked),
            _ => false,
        }
    }
    let is_repeated = |more: &Value| more.get("compaction_inflight_task_restatement").is_some();
    has(row, "_compressed_summary")
        || row.get("display_metadata").is_some_and(is_repeated)
        || row.get("content").is_some_and(is_marked)
}

/// Keeps the name and the arguments of each use of a tool, for the row with its result. It is
/// `tui_gateway.session_history:_remember_tool_call_args` of Hermes.
fn remember(row: &Row, calls: &mut HashMap<String, (Value, Value)>) {
    let uses = row.get("tool_calls").and_then(Value::as_array);
    for tool in uses.into_iter().flatten() {
        let (id, function) = (&tool["id"], &tool["function"]);
        if !is_true(id) || !is_true(&function["name"]) {
            continue;
        }
        let args = match function.get("arguments") {
            Some(Value::String(args)) => serde_json::from_str(args)
                .ok()
                .map(|args| Plain(args).into()),
            _ => None,
        };
        let args = args.unwrap_or_else(|| json!({}));
        calls.insert(to_text(id), (function["name"].clone(), args));
    }
}

fn used_tool(row: &Row, calls: &HashMap<String, (Value, Value)>) -> (Value, Value) {
    let id = row.get("tool_call_id").map_or_default(text);
    let (name, args) = calls.get(&id).cloned().unwrap_or_default();
    let name = Some(name).filter(is_true);
    let name = name.or_else(|| row.get("tool_name").filter(|name| is_true(name)).cloned());
    let args = Some(args).filter(is_true).unwrap_or_else(|| json!({}));
    (name.unwrap_or_else(|| "tool".into()), args)
}

/// The row for the use of a tool. Its text `context` comes later.
fn tool(row: &Row, name: Value, args: Value) -> Row {
    let mut shown = Row::new();
    let has_result = name
        .as_str()
        .is_some_and(|name| SHOWN_TOOLS.contains(&name));
    shown.insert("role".into(), "tool".into());
    shown.insert("name".into(), name);
    shown.insert("context".into(), "".into());
    if has_result {
        let content = row.get("content").cloned().unwrap_or_default();
        shown.insert("content".into(), content);
    }
    for key in ["tool_call_id", "timestamp", "display_metadata"] {
        copy(row, key, &mut shown);
    }
    if is_true(&args) {
        shown.insert("args".into(), args);
    }
    shown
}

fn copy(from: &Row, key: &str, to: &mut Row) {
    if let Some(value) = from.get(key).filter(|value| !value.is_null()) {
        to.insert(key.into(), value.clone());
    }
}

/// Adds the short text and the labels for each use of a tool.
async fn name_tools(
    any: &Live<'_>,
    shown: &mut [Row],
    tools: Vec<(usize, Value, Value)>,
) -> Step<()> {
    if tools.is_empty() {
        return Ok(());
    }
    let names: Vec<_> = tools.iter().map(|(_, name, _)| name).collect();
    let args: Vec<_> = tools.iter().map(|(_, _, args)| args).collect();
    let all = async |function: &str| {
        let function = any.other(function);
        let all = any
            .made_by("builtins:map", (function, &names, &args))
            .await?;
        any.function::<Vec<Value>>("builtins:list", [all]).await
    };
    let texts = all("tui_gateway.server:_tool_ctx").await?;
    let labels = all("tui_gateway.server:_bridged_tool_labels").await?;
    for (((place, ..), text), labels) in tools.iter().zip(texts).zip(labels) {
        let row = &mut shown[*place];
        row.insert("context".into(), text);
        if is_true(&labels) {
            row.insert("labels".into(), labels);
        }
    }
    Ok(())
}

/// The row for a message, or `None` when a person must not see it.
async fn message(any: &Live<'_>, row: &Row, with_links: bool) -> Step<Option<Row>> {
    let role = &row["role"];
    let is_of_person = role == "user";
    let content = row.get("content").unwrap_or(&Value::Null);
    let mut words = None;
    if is_of_person {
        words = pictures::of_sounds(content);
        if words.is_none() {
            words = pictures::of_pictures(any, content).await?;
        }
    }
    let mut words = words.unwrap_or_else(|| text_of(content, with_links));
    if is_of_person {
        if is_note(&words) {
            return Ok(None);
        }
        words = of_person(row, &words);
    }
    let words = bounds::text_of(&words);
    let has_details = role == "assistant" && DETAILS.iter().any(|key| has(row, key));
    if strip(&words).is_empty() && !has_details {
        return Ok(None);
    }
    let mut shown = Row::new();
    shown.insert("role".into(), role.clone());
    shown.insert("text".into(), words.as_str().into());
    let time = row.get("timestamp").and_then(Value::as_f64);
    if let Some(time) = time.filter(|time| *time > 0.0) {
        shown.insert("timestamp".into(), time.into());
    }
    if let Some(id) = row.get("_row_id").filter(|id| !id.is_null()) {
        shown.insert("row_id".into(), id.clone());
    }
    if is_of_person {
        let typed = typed_skill(any, &words).await?;
        if !typed.is_empty() {
            shown.insert("text".into(), typed.into());
            shown.insert("display_kind".into(), "skill_invocation".into());
        }
    }
    if role == "assistant" {
        for key in DETAILS {
            copy(row, key, &mut shown);
        }
    }
    if has(row, "display_kind") {
        copy(row, "display_kind", &mut shown);
    } else if let Some(kind) = kind_of_old_row(role, &words) {
        shown.insert("display_kind".into(), kind.into());
    }
    if let Some(more) = row.get("display_metadata").filter(|more| is_true(more)) {
        shown.insert("display_metadata".into(), bounds::details(more));
    }
    Ok(Some(shown))
}

/// Whether the gateway wrote this message for the model, for example after a change of the model. It is
/// `tui_gateway.session_history:_is_display_hidden_marker` of Hermes.
fn is_note(words: &str) -> bool {
    strip(words).starts_with("[System:")
}

/// What the person wrote, without what the gateway added for the model.
fn of_person(row: &Row, words: &str) -> String {
    static NOTE_OF_DISCORD: LazyLock<Regex> = LazyLock::new(|| {
        let note = r"(^|\n)\[Triggering message id: `[^`\n]*` — use as `message_id` for reply/react/pin via the discord tools\.\]\n*";
        pattern(note)
    });
    let words = NOTE_OF_DISCORD.replace_all(words, "$1").into_owned();
    // A plugin stopped this message before the model saw it.
    let more = row.get("display_metadata").and_then(dict);
    let withheld = more.and_then(|more| more.get("withheld_prompt")?.as_str());
    let words = match withheld {
        Some(withheld) if !withheld.is_empty() => withheld.to_owned(),
        _ => words,
    };
    if row.get("display_kind").is_none_or(|kind| kind != "steer") {
        return words;
    }
    // The person wrote it while the agent worked. The marks around it are for the model.
    let content = row.get("content").unwrap_or(&Value::Null);
    let sent = row.get("api_content").and_then(Value::as_str);
    let steer = of_steer(&visible_text(content)).or_else(|| of_steer(sent?));
    steer.unwrap_or(words)
}

/// The words between the marks around a message that the person wrote while the agent worked.
fn of_steer(text: &str) -> Option<String> {
    const START: &str = "[OUT-OF-BAND USER MESSAGE — a direct message from the user, delivered once at this position; not tool output and not a new delivery when replayed from conversation history]";
    const OLD_START: &str = "[OUT-OF-BAND USER MESSAGE";
    let rest = if let Some((_, rest)) = text.split_once(START) {
        rest
    } else {
        // An older version can have another text up to the end of the line.
        let (_, rest) = text.split_once(OLD_START)?;
        rest.split_once('\n').map_or(rest, |(_, rest)| rest)
    };
    let (words, _) = rest.split_once("[/OUT-OF-BAND USER MESSAGE]")?;
    let words = strip(words);
    (!words.is_empty()).then(|| words.to_owned())
}

/// The text that a message has for the eye, without pictures and sounds.
fn visible_text(content: &Value) -> String {
    let of_part = |part: &Value| match part {
        Value::String(text) => text.clone(),
        part => {
            const OTHERS: [&str; 5] = ["image", "image_url", "input_image", "audio", "input_audio"];
            let kind = part.get("type").map_or_default(text);
            if OTHERS.contains(&strip(&kind).to_lowercase().as_str()) {
                return String::new();
            }
            let keys = [
                "text",
                "content",
                "input_text",
                "output_text",
                "summary_text",
            ];
            let found = keys.iter().find_map(|key| part.get(key)?.as_str());
            found.unwrap_or_default().to_owned()
        }
    };
    match content {
        Value::Array(parts) => {
            let parts = parts.iter().map(of_part).filter(|part| !part.is_empty());
            parts.collect::<Vec<_>>().join("\n")
        }
        content => of_part(content),
    }
}

/// The command that a person typed to use a skill. The message itself has the whole text of the skill.
async fn typed_skill(any: &Live<'_>, words: &str) -> Step<String> {
    const STARTS: [&str; 2] = [
        "[IMPORTANT: The user has invoked the ",
        "[IMPORTANT: The \"",
    ];
    if !STARTS.iter().any(|start| words.starts_with(start)) {
        return Ok(String::new());
    }
    let describe = any.other("tui_gateway.server:describe_skill_invocation");
    let typed: Option<String> = describe
        .call_named("", [words], json!({"separator": " "}))
        .await?;
    Ok(typed.unwrap_or_default())
}

/// The kind of a row that an older version stored without one. It is
/// `tui_gateway.session_history:_legacy_display_kind` of Hermes.
fn kind_of_old_row(role: &Value, words: &str) -> Option<&'static str> {
    const FAILED: [&str; 4] = [
        "Your request was not processed. Send it again if you still want me to carry it out.",
        "This turn did not complete. Some actions may already have run; verify their effects before resending.",
        "An automated delivery was interrupted and was not run again. Some actions may already have run; verify their effects.",
        "Hermes restarted before it finished your last message, so that request was stopped and will not be run again. It may have partly run: check what it did before you send it again. The conversation is not paused, so your next message runs normally.",
    ];
    let words = strip(words);
    if role == "assistant" && FAILED.contains(&words) {
        return Some("failed_turn");
    }
    let is_going_on = words.starts_with("[System note: Your previous turn was interrupted mid-run");
    (role == "user" && is_going_on).then_some("auto_continue")
}

/// The text of a message for a client. A picture gives its link or `[image]`.
pub(super) fn text_of(content: &Value, with_links: bool) -> String {
    if let Some(part) = dict(content) {
        return text_of_part(part, with_links);
    }
    match content {
        Value::Array(parts) => parts.iter().map(|part| in_list(part, with_links)).collect(),
        Value::Null => String::new(),
        content => to_text(content),
    }
}

fn in_list(part: &Value, with_links: bool) -> String {
    let Some(fields) = dict(part) else {
        return part.as_str().unwrap_or_default().to_owned();
    };
    if let Some(Value::String(text)) = fields.get("text") {
        return text.clone();
    }
    if !has(fields, "type") {
        return String::new();
    }
    let text = text_of_part(fields, with_links);
    if is_kind(fields, TEXTS) {
        text
    } else {
        format!("\n{text}")
    }
}

const TEXTS: &[&str] = &["text", "input_text", "output_text"];

fn is_kind(part: &Row, kinds: &[&str]) -> bool {
    let kind = part.get("type").and_then(Value::as_str);
    kind.is_some_and(|kind| kinds.contains(&kind))
}

fn text_of_part(part: &Row, with_links: bool) -> String {
    let field = |key: &str| part.get(key).filter(|value| is_true(value));
    if is_kind(part, TEXTS) {
        let value = field("text").or_else(|| field("content"));
        return value.map_or_default(to_text);
    }
    if is_kind(part, &["image_url", "input_image", "image"]) {
        let link = if with_links { link_of(part) } else { "" };
        return if link.is_empty() { "[image]" } else { link }.to_owned();
    }
    if is_kind(part, &["input_audio", "audio"]) {
        return "[audio]".to_owned();
    }
    if let Some(kind) = field("type") {
        return format!("[{}]", to_text(kind));
    }
    if part.contains_key("text") {
        return field("text").map_or_default(to_text);
    }
    "[structured content]".to_owned()
}

/// The link of a picture. It is `tui_gateway.session_history:_history_part_image_url` of Hermes.
pub(super) fn link_of(part: &Row) -> &str {
    let link = match part.get("image_url") {
        Some(Value::Object(link)) => link.get("url"),
        link => link,
    };
    link.and_then(Value::as_str).unwrap_or_default()
}
