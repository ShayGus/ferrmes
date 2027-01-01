//! The start of a long tool result, for a program that wants to show a chat quickly.
//!
//! `SQLite` cuts the text, so the whole text of a large result never leaves the file. A result that a program draws as a
//! card stays whole. The rules are those of `tool_preview.py` of Hermes (MIT, see `test-kit/HERMES-LICENSE`).

use rusqlite::Connection;

/// The tools that answer with a JSON object, its long texts, and its short values.
const OBJECTS: [(&str, &[&str], &[&str]); 3] = [
    (
        "'terminal', 'execute_code'",
        &["output", "stdout", "stderr"],
        &[
            "exit_code",
            "success",
            "ok",
            "status",
            "duration_s",
            "duration_seconds",
        ],
    ),
    (
        "'read_file'",
        &["content"],
        &[
            "total_lines",
            "file_size",
            "path",
            "truncated",
            "next_offset",
            "is_binary",
        ],
    ),
    (
        "'search_files', 'browser_snapshot'",
        &["matches_text", "snapshot"],
        &["total_count", "count", "truncated", "url", "title"],
    ),
];

/// The columns of the table with the name `message`. With `is_cut`, the statement has the value `:preview`: the
/// characters that a long result keeps.
pub(super) fn columns(conn: &Connection, is_cut: bool) -> rusqlite::Result<String> {
    if !is_cut {
        return Ok("message.*".to_owned());
    }
    let condition = condition();
    let names = conn
        .prepare_cached("SELECT name FROM pragma_table_info('messages')")?
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    let columns = names.into_iter().map(|name| {
        if name == "content" {
            let start = start();
            format!("CASE WHEN {condition} THEN {start} ELSE message.content END AS content")
        } else {
            format!("message.{name}")
        }
    });
    let columns = columns.collect::<Vec<_>>().join(", ");
    Ok(format!(
        "{columns}, CASE WHEN {condition} THEN 1 ELSE 0 END AS _content_truncated,
         CASE WHEN {condition} THEN length(CAST(message.content AS BLOB)) END AS _content_bytes,
         CASE WHEN {condition} THEN length(message.content) END AS _content_chars"
    ))
}

/// Whether the result is long, and no card.
fn condition() -> String {
    let of_call = ["call_id", "id", "response_item_id"]
        .map(|key| {
            ids(&format!(
                "json_extract(answer.tool_calls, call.fullkey || '.{key}')"
            ))
        })
        .join(", ");
    include_str!("preview_is_cut.sql")
        .replace("/*ids of the call*/", &of_call)
        .replace("/*ids of the result*/", &ids("message.tool_call_id"))
}

/// An id, and both halves of it if a provider joined two ids with `|`.
fn ids(id: &str) -> String {
    format!(
        "{id}, CASE WHEN instr({id}, '|') > 0 THEN substr({id}, 1, instr({id}, '|') - 1) END, \
         CASE WHEN instr({id}, '|') > 0 THEN substr({id}, instr({id}, '|') + 1) END"
    )
}

/// The first characters. A JSON object stays one, with its texts cut.
fn start() -> String {
    let start = "substr(message.content, 1, :preview)";
    let cases = OBJECTS.map(|(tools, texts, values)| {
        let has_text = texts
            .iter()
            .map(|name| format!("json_type(message.content, '$.{name}') = 'text'"))
            .collect::<Vec<_>>()
            .join(" OR ");
        let members = texts
            .iter()
            .map(|name| format!("'{name}', {}", text(name)))
            .chain([format!("'error', {}", value("error", ":preview"))])
            .chain(values.iter().map(|name| format!("'{name}', {}", value(name, "256"))))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "WHEN COALESCE(message.tool_name, '') IN ({tools}) AND substr(ltrim(message.content), 1, 1) = '{{' \
             AND json_valid(message.content) THEN CASE WHEN ({has_text}) \
             THEN json_patch('{{}}', json_object({members})) ELSE {start} END "
        )
    });
    format!("CASE {}ELSE {start} END", cases.concat())
}

/// A long text of an object. The two outputs of a command share the characters.
fn text(name: &str) -> String {
    let other = match name {
        "stdout" => Some("stderr"),
        "stderr" => Some("stdout"),
        _ => None,
    };
    let length = other.map_or_else(
        || ":preview".to_owned(),
        |other| {
            format!(
                "CASE WHEN json_type(message.content, '$.{other}') = 'text' THEN MAX(:preview / 2, 1) ELSE :preview END"
            )
        },
    );
    format!(
        "CASE WHEN json_type(message.content, '$.{name}') = 'text' \
         THEN substr(json_extract(message.content, '$.{name}'), 1, {length}) END"
    )
}

/// A short value of an object.
fn value(name: &str, longest: &str) -> String {
    let value = format!("json_extract(message.content, '$.{name}')");
    format!(
        "CASE json_type(message.content, '$.{name}') WHEN 'true' THEN json('true') WHEN 'false' THEN json('false') \
         WHEN 'integer' THEN {value} WHEN 'real' THEN {value} WHEN 'text' THEN substr({value}, 1, {longest}) END"
    )
}
