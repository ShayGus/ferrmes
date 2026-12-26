//! Resolve saved IDs against the active profile. Writes touch the smallest
//! possible YAML block and verify the full parsed document before replacement.

mod flow;

use std::{
    fs,
    io::{self, Write},
    ops::Range,
    path::Path,
};

use serde_json::{Value, json};
use tempfile::NamedTempFile;
use tokio::task::spawn_blocking;
use tracing::warn;

use super::Chat;
use crate::python::{as_integer, integer, truth};

pub(in crate::telegram) fn parse(text: &str) -> io::Result<Value> {
    let options = serde_saphyr::options! {
        with_snippet:false,
        duplicate_keys:serde_saphyr::DuplicateKeyPolicy::Error,
        reject_unsupported_tags:true,
    };
    match serde_saphyr::from_str_with_options::<Option<Value>>(text, options) {
        Ok(Some(value @ Value::Object(_))) => Ok(value),
        Ok(None | Some(Value::Null)) => Ok(json!({})),
        _ => Err(io::Error::other("invalid Telegram profile configuration")),
    }
}

pub(super) async fn read(home: &Path) -> Option<Vec<Chat>> {
    let path = home.join("config.yaml");
    match spawn_blocking(move || {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(err),
        };
        let value = parse(&text)?;
        Ok(Chat::parse(
            &value["platforms"]["telegram"]["extra"]["dm_topics"],
        ))
    })
    .await
    {
        Ok(Ok(chats)) => Some(chats),
        Ok(Err(error)) => {
            warn!("Telegram topic lookup failed: {error}");
            None
        }
        Err(error) => {
            warn!("Telegram topic lookup worker failed: {error}");
            None
        }
    }
}

fn invalid() -> io::Error {
    io::Error::other("cannot update Telegram topic without changing other profile settings")
}

fn list<'a>(parent: &'a mut Value, key: &str) -> io::Result<&'a mut Vec<Value>> {
    parent
        .as_object_mut()
        .ok_or_else(invalid)?
        .entry(key)
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or_else(invalid)
}

/// Locate or create a single named topic and return the indices to edit.
fn bind(
    value: &mut Value,
    chat: i64,
    name: &str,
    thread: i64,
    force: bool,
) -> io::Result<Option<(usize, usize)>> {
    let mut parent = value;
    for key in ["platforms", "telegram", "extra"] {
        parent = parent
            .as_object_mut()
            .ok_or_else(invalid)?
            .entry(key)
            .or_insert_with(|| json!({}));
    }
    let rows = list(parent, "dm_topics")?;
    let row = rows
        .iter()
        .position(|v| as_integer(&v["chat_id"]) == Some(chat))
        .unwrap_or_else(|| {
            rows.push(json!({"chat_id":chat}));
            rows.len() - 1
        });
    let topics = list(&mut rows[row], "topics")?;
    let topic = topics
        .iter()
        .position(|v| v["name"] == name)
        .unwrap_or_else(|| {
            topics.push(json!({"name":name}));
            topics.len() - 1
        });
    let old = &mut topics[topic]["thread_id"];
    if (!force && truth(old)) || *old == thread {
        return Ok(None);
    }
    *old = json!(thread);
    Ok(Some((row, topic)))
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn significant(line: &str) -> bool {
    !line.trim_start().starts_with('#') && !line.trim().is_empty()
}

struct Block {
    lines: Range<usize>,
    depth: usize,
}

impl Block {
    fn field(&self, lines: &mut Vec<String>, key: &str) -> Self {
        let prefix = format!("{}{}:", " ".repeat(self.depth), key);
        let Some(index) = self.lines.clone().find(|&i| lines[i].starts_with(&prefix)) else {
            lines.insert(self.lines.end, prefix);
            let after = self.lines.end + 1;
            return Self {
                lines: after..after,
                depth: self.depth + 2,
            };
        };
        let tail = lines[index][prefix.len()..].trim_start();
        if tail == "[]" || tail == "{}" {
            lines[index] = prefix;
        }
        let start = index + 1;
        let end = (start..self.lines.end)
            .find(|&i| {
                let line = &lines[i];
                significant(line)
                    && (indent(line) < self.depth
                        || indent(line) == self.depth && !line.trim_start().starts_with("- "))
            })
            .unwrap_or(self.lines.end);
        // Hermes emits two-space nested sequences, including when the
        // source file used a leading dash aligned with the parent key.
        if let Some(first) = lines[start..end].iter().find(|s| significant(s))
            && indent(first) == self.depth
            && first.trim_start().starts_with("- ")
        {
            for line in &mut lines[start..end] {
                line.insert_str(0, "  ");
            }
        }
        Self {
            lines: start..end,
            depth: self.depth + 2,
        }
    }

    fn item(&self, lines: &mut Vec<String>, index: usize, header: &str) -> Self {
        let prefix = format!("{}- ", " ".repeat(self.depth));
        let mut offsets = self
            .lines
            .clone()
            .filter(|&i| lines[i].starts_with(&prefix));
        let range = if let Some(start) = offsets.nth(index) {
            start..offsets.next().unwrap_or(self.lines.end)
        } else {
            lines.insert(self.lines.end, format!("{prefix}{header}"));
            self.lines.end..self.lines.end + 1
        };
        Self {
            lines: range,
            depth: self.depth + 2,
        }
    }

    fn thread(&self, lines: &mut Vec<String>, id: i64) {
        let prefix = format!("{}thread_id:", " ".repeat(self.depth));
        let value = format!("{prefix} {id}");
        if let Some(i) = self.lines.clone().find(|&i| lines[i].starts_with(&prefix)) {
            let comment = lines[i].split_once(" #").map_or("", |(_, comment)| comment);
            lines[i] = if comment.is_empty() {
                value
            } else {
                format!("{value} #{comment}")
            };
        } else {
            lines.insert(self.lines.end, value);
        }
    }
}

fn yaml_name(name: &str) -> String {
    if !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ' '))
        && serde_saphyr::from_str::<Value>(name).is_ok_and(|v| v == name)
    {
        name.to_owned()
    } else {
        Value::String(name.to_owned()).to_string()
    }
}

fn edit(raw: &str, chat: i64, name: &str, thread: i64, force: bool) -> io::Result<Option<String>> {
    let mut expected = parse(raw)?;
    let Some((row, topic)) = bind(&mut expected, chat, name, thread, force)? else {
        return Ok(None);
    };
    let updated = if raw.trim_start().starts_with('{') && serde_json::from_str::<Value>(raw).is_ok()
    {
        format!("{expected}\n")
    } else {
        let mut lines: Vec<_> = raw.lines().map(str::to_owned).collect();
        let mut block = Block {
            lines: 0..lines.len(),
            depth: 0,
        };
        for key in ["platforms", "telegram", "extra", "dm_topics"] {
            block = block.field(&mut lines, key);
        }
        block
            .item(&mut lines, row, &format!("chat_id: {chat}"))
            .field(&mut lines, "topics")
            .item(&mut lines, topic, &format!("name: {}", yaml_name(name)))
            .thread(&mut lines, thread);
        format!("{}\n", lines.join("\n"))
    };
    let updated = if parse(&updated).is_ok_and(|data| data == expected) {
        updated
    } else {
        flow::edit(raw, &expected, row, topic).ok_or_else(invalid)?
    };
    // The round-trip writer uses canonical spellings for YAML 1.1 booleans.
    // Quoted text and literal blocks must retain their exact value.
    let mut normalized = String::with_capacity(updated.len());
    for line in updated.split_inclusive('\n') {
        let Some((_, tail)) = line
            .split_once(": ")
            .filter(|(key, _)| significant(key) && !key.contains('#'))
        else {
            normalized.push_str(line);
            continue;
        };
        let token = tail.split_whitespace().next().unwrap_or_default();
        let value = match token {
            "yes" | "Yes" | "YES" | "On" | "on" | "ON" | "True" | "TRUE" => "true",
            "no" | "No" | "NO" | "Off" | "off" | "OFF" | "False" | "FALSE" => "false",
            _ => {
                normalized.push_str(line);
                continue;
            }
        };
        let start = line.len() - tail.trim_start().len();
        normalized.push_str(&line[..start]);
        normalized.push_str(value);
        normalized.push_str(&line[start + token.len()..]);
    }
    if normalized != updated && parse(&normalized).is_ok_and(|data| data == expected) {
        return Ok(Some(normalized));
    }
    Ok(Some(updated))
}

fn persist(home: &Path, chat: i64, name: &str, thread: i64, force: bool) -> io::Result<()> {
    let path = fs::canonicalize(home.join("config.yaml"))?;
    let raw = fs::read_to_string(&path)?;
    let Some(updated) = edit(&raw, chat, name, thread, force)? else {
        return Ok(());
    };
    let mut temp = NamedTempFile::new_in(path.parent().ok_or_else(invalid)?)?;
    temp.write_all(updated.as_bytes())?;
    temp.as_file().sync_all()?;
    if fs::read_to_string(&path)? != raw {
        return Err(io::Error::other(
            "Telegram profile changed during topic creation",
        ));
    }
    crate::atomic::replace(temp, &path)?;
    Ok(())
}

pub(super) async fn save(home: &Path, chat: &str, name: &str, thread: i64, force: bool) {
    let Some(chat) = integer(chat) else {
        return;
    };
    let home = home.to_owned();
    let name = name.to_owned();
    match spawn_blocking(move || persist(&home, chat, &name, thread, force)).await {
        Ok(Ok(())) => (),
        Ok(Err(error)) => warn!("Telegram topic persistence failed: {error}"),
        Err(error) => warn!("Telegram topic persistence worker failed: {error}"),
    }
}
