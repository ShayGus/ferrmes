//! The summaries of older messages. When a chat gets too long, the agent puts a summary in place of its older
//! messages. A page shows each summary once, as a line of its own.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use super::super::step::{Step, each};
use crate::gateway::{
    python::json_dumps,
    rules::{
        live::Live,
        values::{Set, Tuple, is_true},
    },
};

/// A message, or a line of a page.
pub(super) type Row = Map<String, Value>;

/// The id and the content of a summary. A copy of the summary in a later part of the chat has the same ones.
pub(super) type Occurrence = Tuple<(Option<String>, String)>;

/// The place of a summary while Hermes makes the lines of a page from the messages.
const MARK_KEY: &str = "__session_transcript_handoff__";
const MARK_TEXT: &str = "compaction handoff";

/// The mark for the summary with this number.
pub(super) fn mark(index: usize) -> Value {
    json!({"role": "system", "content": MARK_TEXT, "display_metadata": {MARK_KEY: index}})
}

/// Which summary belongs in this line.
pub(super) fn marked(line: &Row) -> Option<usize> {
    let get = |name: &str| line.get(name);
    let is_mark = get("role")? == "system" && get("text")? == MARK_TEXT;
    let index = get("display_metadata")?.get(MARK_KEY)?.as_u64()?;
    usize::try_from(index).ok().filter(|_| is_mark)
}

fn occurrence(message: &Row) -> Occurrence {
    let id = message.get("message_uid").and_then(Value::as_str);
    let content = message.get("content").unwrap_or(&Value::Null);
    let items = (
        id.filter(|id| !id.is_empty()).map(str::to_owned),
        json_dumps(content).unwrap_or_default(),
    );
    Tuple { items }
}

/// The text of the summary and the number of its messages. `None` is a message that is no summary.
async fn summary(any: &Live<'_>, message: &Row) -> Step<Option<Row>> {
    let read = "agent.compaction_display:compaction_summary";
    any.function(read, [message]).await
}

/// Which of the messages are a summary.
pub(super) async fn shown(any: &Live<'_>, messages: Vec<Row>) -> Step<Set<Occurrence>> {
    let mut items = HashSet::new();
    for message in messages {
        if summary(any, &message).await?.is_some() {
            items.insert(occurrence(&message));
        }
    }
    Ok(Set {
        items: items.into_iter().collect(),
        is_frozen: false,
    })
}

/// Rows of the database as plain dictionaries.
pub(super) async fn wire_rows(rows: &Live<'_>) -> Step<Vec<Row>> {
    let as_row = rows.other("operator:methodcaller");
    let as_row = as_row.part_of("", ["as_wire_row"]).await?;
    each(&as_row, rows).await?.field("").await
}

/// The rows that can hold a summary, for each of these messages.
pub(super) async fn stored(
    store: &Live<'_>,
    ids: &[i64],
    segments: &Value,
) -> Step<Vec<(i64, Vec<Row>)>> {
    let find = "messages.transcript_handoff_rows";
    let found = store.part_of(find, (ids, segments)).await?;
    let ids: Vec<i64> = store.function("builtins:list", [&found]).await?;
    let mut all = Vec::with_capacity(ids.len());
    for id in ids {
        let rows = found.part_of("__getitem__", [id]).await?;
        all.push((id, wire_rows(&rows).await?));
    }
    Ok(all)
}

fn line(message: &Row, mut summary: Row) -> Row {
    let mut take = |name: &str| summary.remove(name).unwrap_or_default();
    let time = message.get("timestamp").and_then(Value::as_f64);
    let mut line = Row::from_iter([
        ("row_kind".to_owned(), "compaction".into()),
        ("role".to_owned(), "system".into()),
        ("text".to_owned(), take("summary")),
        ("compacted_messages".to_owned(), take("compacted_messages")),
        (
            "row_id".to_owned(),
            message.get("id").cloned().unwrap_or_default(),
        ),
    ]);
    if let Some(time) = time.filter(|time| *time > 0.0) {
        line.insert("timestamp".to_owned(), time.into());
    }
    line
}

/// The summaries to show just before each of the messages. `earlier` is a function of Python that says which of them a
/// message before this page has already.
pub(super) async fn of_page(
    store: &Live<'_>,
    rows: &[Row],
    segments: &Value,
    earlier: &Live<'_>,
) -> Step<Vec<Vec<Row>>> {
    let id = |row: &Row| row.get("_row_id").and_then(Value::as_i64);
    let ids: Vec<i64> = rows.iter().filter_map(id).collect();
    let found = stored(store, &ids, segments).await?;
    let candidates: Vec<&Row> = found.iter().flat_map(|(_, rows)| rows).collect();
    let mut seen: HashSet<Occurrence> = if candidates.is_empty() {
        HashSet::new()
    } else {
        let seen: Set<Occurrence> = earlier.call("", [candidates]).await?;
        seen.items.into_iter().collect()
    };
    let found: HashMap<i64, Vec<Row>> = found.into_iter().collect();
    let mut all = Vec::with_capacity(rows.len());
    for row in rows {
        let mut lines = Vec::new();
        for message in id(row).and_then(|id| found.get(&id)).into_iter().flatten() {
            let occurrence = occurrence(message);
            if seen.contains(&occurrence) {
                continue;
            }
            if let Some(summary) = summary(store, message).await? {
                seen.insert(occurrence);
                lines.push(line(message, summary));
            }
        }
        all.push(lines);
    }
    Ok(all)
}

/// The messages in the form that the database compares: their id and their content.
pub(super) fn wanted(messages: &[Row]) -> Vec<Tuple<(Value, Value)>> {
    let part = |message: &Row, name: &str| message.get(name).cloned().unwrap_or_default();
    let pair = |message: &Row| (part(message, "message_uid"), part(message, "content"));
    let pairs = messages.iter().map(pair);
    pairs.map(|items| Tuple { items }).collect()
}

/// Whether the value is there and counts as `true`.
pub(super) fn has(row: &Row, name: &str) -> bool {
    row.get(name).is_some_and(is_true)
}
