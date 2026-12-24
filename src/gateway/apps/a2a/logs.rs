//! The conversations with other agents, one file for each. They stay after a restart of the bot.
//!
//! The first line of a file can name the owner of the conversation. Another agent cannot use it then.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::LazyLock,
};

use regex::Regex;
use serde_json::{Map, Value, json};

use super::protocol;
use crate::gateway::{
    commands::step::{Step, except},
    delivery::python_text::lines,
    python::{NoValue, parse, pattern, quoted, repr, write_json_line},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{AnyPath, HermesPath, Plain},
    },
};

/// A function of the protocol.
macro_rules! file {
    ($name:literal, |$any:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.a2a.protocol:", $name),
            |call $(, $param: $type)*| async move {
                let $any = &Live::name(call, "builtins:str");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.a2a.protocol:_file_stem",
        &[],
        |call, context_id: String| stem(&context_id)
    ),
    file!("_conv_path", |any, context_id: String| async {
        Ok(HermesPath {
            path: path(any, &context_id).await?,
        })
    }),
    plain!(
        "plugins.platforms.a2a.protocol:is_file_safe_context_id",
        &[],
        |call, context_id: String| is_safe(&context_id)
    ),
    file!(
        "persist_message",
        |any, context_id: String, role: String, text: String, task_id: String, input_id: String| async {
            let message = Message {
                role: &role,
                text: &text,
                task: &task_id,
                input: &input_id,
            };
            // A full disk does not end a conversation.
            except(add(any, &context_id, &message).await)?.ok();
            Ok(())
        }
    ),
    file!(
        "_owner_line",
        |any, owner: String, context_id: String| async {
            owner_line(&owner, &context_id, now(any).await?)
        }
    ),
    file!(
        "stamp_owner",
        |any, context_id: String, owner: String| async {
            let path = path(any, &context_id).await?;
            make_folder(any, &path).await?;
            let line = owner_line(&owner, &context_id, now(any).await?)?;
            stamp(&path, line.into_bytes()).map_err(|error| HermesError::os(&error))
        }
    ),
    file!("context_owner", |any, context_id: String| async {
        owner(&path(any, &context_id).await?, &context_id)
    }),
    file!(
        "logged_input",
        |any, context_id: String, input_id: String| async {
            let entries = messages(&path(any, &context_id).await?, 0)?;
            Ok(entries
                .iter()
                .any(|entry| entry.get("input_id").is_some_and(|id| *id == input_id)))
        }
    ),
    file!("_log_entries", |any, context_id: String| async {
        let entries = entries(&path(any, &context_id).await?)?;
        let entries = entries.map_err(|error| HermesError::os(&error))?;
        Ok(Vec::from_iter(
            entries.into_iter().map(|entry| Plain(entry.into())),
        ))
    }),
    file!(
        "load_conversation",
        |any, context_id: String, limit: usize| async {
            let entries = messages(&path(any, &context_id).await?, limit)?;
            Ok(Vec::from_iter(
                entries.into_iter().map(|entry| Plain(entry.into())),
            ))
        }
    ),
    file!("list_conversations", |any| async {
        let mut names = Vec::new();
        for file in fs::read_dir(folder(any).await?)
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = file.file_name().into_string().map_err(|_| for_python())?;
            if let Some(name) = name.strip_suffix(".jsonl") {
                names.push(if name.is_empty() {
                    ".jsonl".to_owned()
                } else {
                    name.to_owned()
                });
            }
        }
        names.sort_unstable();
        Ok(names)
    }),
];

/// The first letters of the line with the owner.
const OWNER: &str = "{\"owner\": ";

/// The letters of the name that a file name can have.
fn stem(context: &str) -> String {
    static OTHER: LazyLock<Regex> = LazyLock::new(|| pattern(r"[^\p{L}\p{N}_-]"));
    OTHER.replace_all(context, "").into_owned()
}

/// Whether the name of the conversation is the name of its file. Another name would share its file with this one.
pub(super) fn is_safe(context: &str) -> bool {
    context.is_ascii() && stem(context) == context
}

async fn folder(any: &Live<'_>) -> Step<PathBuf> {
    let AnyPath(home) = protocol(any, "get_hermes_home").call("", ()).await?;
    Ok(home.join("a2a_conversations"))
}

async fn path(any: &Live<'_>, context: &str) -> Step<PathBuf> {
    let name = Some(stem(context)).filter(|name| !name.is_empty());
    let name = name.unwrap_or_else(|| "default".to_owned());
    Ok(folder(any).await?.join(format!("{name}.jsonl")))
}

/// Makes the folder of the file. The folder of a profile that somebody deleted stays away.
async fn make_folder(any: &Live<'_>, file: &Path) -> Step<()> {
    let path = file.parent().unwrap_or(file).to_owned();
    let make = protocol(any, "mkdir_under_hermes_home");
    make.call::<Value>("", [HermesPath { path }]).await?;
    Ok(())
}

async fn now(any: &Live<'_>) -> Step<f64> {
    any.function("time:time", ()).await
}

struct Message<'a> {
    role: &'a str,
    text: &'a str,
    task: &'a str,
    /// The number under which another profile got the message.
    input: &'a str,
}

async fn add(any: &Live<'_>, context: &str, message: &Message<'_>) -> Step<()> {
    let path = path(any, context).await?;
    make_folder(any, &path).await?;
    let Message {
        role,
        text,
        task,
        input,
    } = message;
    let mut entry = json!({"ts": now(any).await?, "role": role, "text": text, "task_id": task});
    if !input.is_empty() {
        entry["input_id"] = json!(input);
    }
    let write = || {
        let mut file = OpenOptions::new().append(true).create(true).open(&path)?;
        file.write_all(line(&entry)?.as_bytes())
    };
    write().map_err(|error| HermesError::os(&error))
}

/// One line of a file: `json.dumps(entry, ensure_ascii=False) + "\n"`.
fn line(entry: &Value) -> io::Result<String> {
    let mut line = Vec::new();
    write_json_line(&mut line, entry)?;
    line.push(b'\n');
    String::from_utf8(line).map_err(io::Error::other)
}

/// The owner comes first, so that a line without its end still shows what it was.
fn owner_line(owner: &str, context: &str, now: f64) -> Step<String> {
    line(&json!({"owner": owner, "context_id": context, "ts": now}))
        .map_err(|error| HermesError::os(&error))
}

/// Writes the owner to the disk. The bot must not go on without it.
fn stamp(path: &Path, mut line: Vec<u8>) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .open(path)?;
    // The last line of a computer that stopped can have no end. The owner must not go into it.
    if file.seek(SeekFrom::End(0))? > 0 {
        let mut last = [0];
        file.seek(SeekFrom::End(-1))?;
        file.read_exact(&mut last)?;
        if last != *b"\n" {
            line.insert(0, b'\n');
        }
    }
    file.write_all(&line)?;
    file.sync_all()
}

/// The owner of a conversation, or `None` when no line names one. An owner that nobody can read is an error, and the
/// caller refuses the message then.
fn owner(path: &Path, context: &str) -> Step<Option<String>> {
    let file = match File::open(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        file => file.map_err(|error| HermesError::os(&error))?,
    };
    let wrong = |why: String| HermesError::new("builtins:ValueError", why);
    let log = format!("the log for {}", quoted(context));
    for raw in BufReader::new(file).split(b'\n') {
        let raw = raw.map_err(|error| HermesError::os(&error))?;
        let line = String::from_utf8(raw).map_err(|error| wrong(error.to_string()))?;
        let entry = match parse(&line) {
            Ok(entry) => entry,
            Err(NoValue::OnlyPython) => return Err(for_python()),
            Err(NoValue::Broken) => {
                if line.trim_start_matches('\u{feff}').starts_with(OWNER) {
                    return Err(wrong(format!("owner line in {log} does not parse")));
                }
                continue;
            }
        };
        let Some(owner) = entry.get("owner") else {
            continue;
        };
        let Value::String(owner) = owner else {
            return Err(wrong(format!("owner line in {log} is not an owner record")));
        };
        let named = &entry["context_id"];
        if named != context {
            let context = quoted(context);
            let why = format!("conversation log for {context} belongs to {}", repr(named));
            return Err(wrong(why));
        }
        return Ok(Some(owner.clone()));
    }
    Ok(None)
}

/// All lines of a file. A broken line does not count.
fn entries(path: &Path) -> Step<io::Result<Vec<Map<String, Value>>>> {
    let text = match fs::read(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Ok(Vec::new())),
        Err(error) => return Ok(Err(error)),
        Ok(bytes) => String::from_utf8(bytes),
    };
    let Ok(text) = text else {
        return Err(HermesError::new(
            "builtins:ValueError",
            "the file is no UTF-8 text",
        ));
    };
    let mut entries = Vec::new();
    for line in lines(text.strip_prefix('\u{feff}').unwrap_or(&text)) {
        match parse(line) {
            Ok(Value::Object(entry)) => entries.push(entry),
            Err(NoValue::OnlyPython) => return Err(for_python()),
            Ok(_) | Err(NoValue::Broken) => {}
        }
    }
    Ok(Ok(entries))
}

/// The last messages of a conversation, or all of them with a limit of 0. A file that nobody can read has none.
fn messages(path: &Path, limit: usize) -> Step<Vec<Map<String, Value>>> {
    let mut all = match entries(path) {
        Ok(entries) => entries.unwrap_or_default(),
        Err(error) if error.is("builtins:ValueError") => Vec::new(),
        Err(error) => return Err(error),
    };
    all.retain(|entry| entry.contains_key("role"));
    if limit > 0 {
        all.drain(..all.len().saturating_sub(limit));
    }
    Ok(all)
}
