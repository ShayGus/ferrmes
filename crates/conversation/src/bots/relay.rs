//! Messages between bots on different computers: `bots.relay`.
//!
//! An app that is connected to both computers carries them. Here they are files in a folder: the list of the bots on
//! the other computers, the messages that wait for an app, those that an app took, and the answers.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File, FileTimes},
    io,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use indexmap::IndexMap;
use serde_json::{Map, Value, json};

use super::failures::reason_of;
use crate::{
    held::float,
    python::{first_letters, is_true, parse, repr, str_of, strip, whole_number, words},
    rules::{
        Call, HermesError, Rule,
        live::{Live, Scope},
        macros::{inner, plain},
        values::{AnyPath, HermesPath, Plain, PlainRef},
    },
    step::{Step, except, is_a},
};

macro_rules! relay {
    ($name:literal) => {
        concat!("bots.relay:", $name)
    };
}

type Letter = Map<String, Value>;

/// How long the app has for one message: the wait for the bot, two times its turn, and the way back.
const DELIVERY: f64 = 120.0 + 600.0 * 2.0 + 180.0;
/// When a message that an app took can start again.
const AGAIN: f64 = DELIVERY + 60.0;
/// How long the sender waits for the answer. A second delivery fits into it.
const ANSWER: f64 = AGAIN + DELIVERY + 60.0;
/// After this time a file belongs to an app that is gone.
const OLD: u32 = 6 * 3600;
/// How long the list of an app counts after its last word.
const FRESH: f64 = 600.0;

pub const RULES: &[Rule] = &[
    plain!(relay!("relay_root"), &[], |call, root: AnyPath| path(
        folder(&root.0)
    )),
    inner!(relay!("_ensure_dirs"), |call, root: AnyPath| async {
        make(&near(call), &root.0).await.map(path)
    }),
    inner!(
        relay!("_bot_mode_cfg"),
        |call, key: String, loader: String| async {
            setting(&near(call), &key, &loader).await.map(Plain)
        }
    ),
    plain!(relay!("relay_owner"), &[], |call, value: Value| mark(Some(
        &value
    ))),
    inner!(relay!("write_remote_roster"), |call, root: AnyPath| async {
        let rows = call.get::<Plain>("rows").unwrap_or_default().0;
        let owner: Option<Value> = call.get("owner");
        write_list(&near(call), &root.0, rows, &mark(owner.as_ref())).await
    }),
    inner!(relay!("_envelope_ttl_seconds"), |call| async {
        time_to_live(&near(call)).await
    }),
    inner!(
        relay!("claim_pending_envelopes"),
        |call, root: AnyPath| async {
            let near = near(call);
            let owner: Option<Value> = call.get("owner");
            let base = make(&near, &root.0).await?;
            let lock = lock(&near, &base.join("outbox.lock")).await?;
            let desk = Desk {
                near: &near,
                root: &root.0,
                base,
                mine: mark(owner.as_ref()),
                now: now(&near).await?,
            };
            let taken = desk.claim().await;
            let taken = lock.leave(taken).await?;
            Ok(taken.into_iter().map(from_file).collect::<Vec<_>>())
        }
    ),
    inner!(
        relay!("write_reply"),
        |call, root: AnyPath, envelope_id: Value| async {
            let [text, error, reason] =
                ["reply", "error", "reason"].map(|name| or_empty(call.get(name).as_ref()));
            let answer = Answer {
                text,
                error,
                reason,
            };
            write_answer(&near(call), &root.0, &envelope_id, answer)
                .await
                .map(path)
        }
    ),
    inner!(relay!("_sweep_stale"), |call, base: AnyPath| async {
        let now: Option<f64> = call.get("now").flatten();
        sweep(&near(call), &base.0, now).await
    }),
    inner!(relay!("cleanup_bot_relay_artifacts"), |call| async {
        let near = near(call);
        let work = async {
            let home: AnyPath = near.function(relay!("_default_home"), ()).await?;
            let base = folder(&home.0);
            if base.is_dir() {
                sweep(&near, &base, None).await
            } else {
                Ok(0)
            }
        };
        let done = except(work.await)?;
        or_log(&near, "bot_relay artifact sweep failed", done).await
    }),
];

fn near(call: &Call) -> Live<'_> {
    Live::name(call, relay!("logger"))
}

fn path(path: PathBuf) -> HermesPath {
    HermesPath { path }
}

fn from_file(letter: Letter) -> Plain {
    Plain(letter.into())
}

fn folder(root: &Path) -> PathBuf {
    root.join("bot_relay")
}

/// `str(value or "")`.
fn or_empty(value: Option<&Value>) -> String {
    let value = value.filter(|value| is_true(value));
    value.map(str_of).unwrap_or_default()
}

/// The first of these fields that says something, for a line that a person reads.
fn or_unknown(value: Option<&Value>) -> String {
    let text = or_empty(value);
    if text.is_empty() { "?".into() } else { text }
}

/// The result, or its type's empty value and a line in the log.
async fn or_log<T: Default>(near: &Live<'_>, text: &str, done: Step<T>) -> Step<T> {
    match done {
        Ok(done) => Ok(done),
        Err(error) => {
            near.call_named::<Value>("debug", [text], json!({"exc_info": error}))
                .await?;
            Ok(T::default())
        }
    }
}

async fn now(near: &Live<'_>) -> Step<f64> {
    near.function(relay!("time.time"), ()).await
}

/// Makes the folders, but never the home of a profile that somebody deleted.
async fn make(near: &Live<'_>, root: &Path) -> Step<PathBuf> {
    let base = folder(root);
    for name in ["outbox", "claimed", "replies"] {
        let make = "hermes_constants:mkdir_under_hermes_home";
        near.function::<Value>(make, [path(base.join(name))])
            .await?;
    }
    Ok(base)
}

async fn write(near: &Live<'_>, file: &Path, content: &Value, is_sorted: bool) -> Step<()> {
    let named = json!({"indent": null, "sort_keys": is_sorted, "mode": 0o600});
    let args = (path(file.into()), PlainRef(content));
    near.other(relay!("atomic_json_write"))
        .call_named::<Value>("", args, named)
        .await
        .map(drop)
}

/// The lock of the list or of the messages. Another program that holds it too long is an error, because the app asks
/// again anyway.
async fn lock<'a>(near: &Live<'a>, file: &Path) -> Step<Scope<'a>> {
    let most = near.other(relay!("MAILBOX_LOCK_SECONDS"));
    let make = near.other(relay!("_FileLock"));
    let named = json!({"timeout": most});
    let error = match make.open("", [path(file.into())], named).await {
        Ok(lock) => return Ok(lock),
        Err(error) => error,
    };
    if !is_a(near, &error, &["builtins:RuntimeError", "builtins:OSError"]).await? {
        return Err(error);
    }
    let cause = near
        .made_by("builtins:getattr", (&error, "__cause__"))
        .await?;
    let (class, text): (String, String) = match cause {
        Some(cause) => {
            let class = near.other("builtins:type").part_of("", [&cause]).await?;
            let text = near.function("builtins:str", [cause]).await?;
            (class.field("__name__").await?, text)
        }
        None => (error.class_name().to_owned(), error.text()),
    };
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let text = format!("{class} taking {name}: {text}");
    Err(HermesError::new(relay!("MailboxBusyError"), text).because(&error))
}

/// `bot_mode.<key>` of the settings, or nothing when nobody can read them.
async fn setting(near: &Live<'_>, key: &str, loader: &str) -> Step<Value> {
    let load = format!("hermes_cli.config:{loader}");
    let settings = except(near.function::<Option<Plain>>(&load, ()).await)?;
    let settings = match settings {
        Ok(settings) => settings.unwrap_or_default().0,
        Err(error) => {
            let named = json!({"exc_info": error});
            let text = "bot_mode.%s config read failed";
            near.call_named::<Value>("debug", (text, key), named)
                .await?;
            Value::Null
        }
    };
    Ok(settings["bot_mode"][key].clone())
}

/// After how many seconds a message that no app took is too old. Without such a time it is 0 or less.
async fn time_to_live(near: &Live<'_>) -> Step<i64> {
    const DEFAULT: i64 = 900;
    let read = near.other(relay!("_bot_mode_cfg"));
    let named = json!({"loader": "load_config_readonly"});
    let value: Plain = read.call_named("", ["envelope_ttl_seconds"], named).await?;
    if value.0.is_null() {
        return Ok(DEFAULT);
    }
    if let Some(time) = whole_number(&value.0) {
        return Ok(time);
    }
    let text = "Invalid bot_mode.envelope_ttl_seconds %r; using fallback";
    near.call::<Value>("debug", (text, &value)).await?;
    Ok(DEFAULT)
}

/// The mark of an app or of a computer, or an empty text when it has another form.
fn mark(value: Option<&Value>) -> String {
    let text = strip(&or_empty(value)).to_lowercase();
    let is_mark = is_hex(&text);
    if is_mark { text } else { String::new() }
}

fn is_hex(text: &str) -> bool {
    text.len() == 32
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Whether a text has the form that the names of profiles, bots and connections have.
fn is_handle(text: &str) -> bool {
    let is_letter = |byte: u8| byte.is_ascii_alphanumeric();
    text.len() <= 64
        && text.bytes().next().is_some_and(is_letter)
        && text
            .bytes()
            .all(|byte| is_letter(byte) || matches!(byte, b'_' | b'-'))
}

/// A bot on another computer, as the app says it, with known fields only. `owner` is the app that says it now. In the
/// file each bot has the app that said it.
fn known_row(row: &Value, owner: Option<&str>) -> Option<Letter> {
    let row = row.as_object()?;
    let text = |name: &str| strip(&or_empty(row.get(name))).to_owned();
    let (profile, connection) = (text("profile"), text("connection_id"));
    let mut handle = text("handle").trim_start_matches('@').to_owned();
    if handle.is_empty() {
        let own = if profile == "default" {
            "hermes"
        } else {
            &profile
        };
        handle = own.to_owned();
    }
    if ![&handle, &profile, &connection]
        .into_iter()
        .all(|name| is_handle(name))
    {
        return None;
    }
    let desktop = owner.map_or_else(|| mark(row.get("desktop")), str::to_owned);
    let label = text("connection_label");
    let title = text("title");
    let about = or_empty(row.get("description"));
    let about = words(&about).collect::<Vec<_>>().join(" ");
    let mut known = json!({
        "profile": profile, "handle": handle, "connection_id": connection, "desktop": desktop,
        "connection_label": first_letters(&label, 80), "title": first_letters(&title, 120),
        "description": first_letters(&about, 160),
    });
    // Without a word about it, nobody knows whether the bot is there.
    if let Some(online @ Value::Bool(_)) = row.get("online") {
        known["online"] = online.clone();
    }
    let install = mark(row.get("install"));
    if !install.is_empty() {
        known["install"] = install.into();
    }
    match known {
        Value::Object(known) => Some(known),
        _ => None,
    }
}

fn text_of<'a>(row: &'a Letter, name: &str) -> &'a str {
    row.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// Writes what one app says about the bots on its other computers. The bots of another app stay, until that app is
/// silent for too long.
async fn write_list(near: &Live<'_>, root: &Path, rows: Value, mine: &str) -> Step<usize> {
    let base = make(near, root).await?;
    let now = now(near).await?;
    let mut own: IndexMap<(String, String), Letter> = IndexMap::new();
    let rows = rows.as_array().map(Vec::as_slice).unwrap_or_default();
    for row in rows.iter().filter_map(|row| known_row(row, Some(mine))) {
        let key = ["connection_id", "profile"].map(|name| text_of(&row, name).to_owned());
        own.entry(key.into()).or_insert(row);
    }
    let count = own.len();
    let lock = lock(near, &base.join("roster.json.lock")).await?;
    let work = async {
        let (stored, times) = stored_list(near, root).await?;
        let time = |row: &Letter| times.get(text_of(row, "desktop")).copied().unwrap_or(0.0);
        let is_fresh = |row: &Letter| text_of(row, "desktop") != mine && now - time(row) <= FRESH;
        let mut all: Vec<Letter> = stored.into_iter().filter(is_fresh).collect();
        let mut synced: BTreeMap<String, Value> = all
            .iter()
            .map(|row| (text_of(row, "desktop").to_owned(), time(row).into()))
            .collect();
        synced.insert(mine.to_owned(), (now as i64).into());
        all.extend(own.into_values());
        let key = |row: &Letter| {
            ["desktop", "connection_id", "profile"].map(|name| text_of(row, name).to_owned())
        };
        all.sort_by_cached_key(key);
        let content = json!({"updated_at": now as i64, "agents": all, "synced": synced});
        write(near, &base.join("roster.json"), &content, true).await
    };
    let done = work.await;
    lock.leave(done).await?;
    Ok(count)
}

/// All bots of the list, and when each app wrote its bots. Both are empty when nobody can read the file.
async fn stored_list(near: &Live<'_>, root: &Path) -> Step<(Vec<Letter>, HashMap<String, f64>)> {
    let data = match read(&folder(root).join("roster.json")) {
        Ok(data) => data,
        Err(Unread::Missing) => return Ok(Default::default()),
        Err(Unread::Broken(error)) => {
            return or_log(near, "bot_relay roster read failed", Err(error)).await;
        }
    };
    let Some(rows) = data.get("agents").and_then(Value::as_array) else {
        return Ok(Default::default());
    };
    let rows: Vec<_> = rows.iter().filter_map(|row| known_row(row, None)).collect();
    let time = |owner: &str| {
        let synced = data.get("synced").and_then(Value::as_object);
        // An older file has one time for all.
        let own = synced.and_then(|synced| synced.get(owner));
        match own.or_else(|| data.get("updated_at")) {
            Some(Value::Number(time)) => time.as_f64().unwrap_or(0.0),
            Some(Value::Bool(true)) => 1.0,
            _ => 0.0,
        }
    };
    let owners = rows.iter().map(|row| text_of(row, "desktop"));
    let times = owners
        .map(|owner| (owner.to_owned(), time(owner)))
        .collect();
    Ok((rows, times))
}

enum Unread {
    Missing,
    /// The error of Python for it: `OSError` or `ValueError`.
    Broken(HermesError),
}

impl From<io::Error> for Unread {
    fn from(error: io::Error) -> Self {
        if error.kind() == io::ErrorKind::NotFound {
            Self::Missing
        } else {
            Self::Broken(HermesError::os(&error))
        }
    }
}

/// The JSON of a file. An editor can write a mark in front of it.
fn read(file: &Path) -> Result<Value, Unread> {
    let wrong = |text: String| Unread::Broken(HermesError::new("builtins:ValueError", text));
    let text = String::from_utf8(fs::read(file)?).map_err(|error| wrong(error.to_string()))?;
    parse(text.trim_start_matches('\u{feff}')).map_err(|_| wrong("this is no JSON".into()))
}

/// When a file changed.
fn age(file: &Path) -> io::Result<f64> {
    let time = file.metadata()?.modified()?;
    let time = time.duration_since(UNIX_EPOCH).map_err(io::Error::other)?;
    Ok(time.as_secs() as f64 + f64::from(time.subsec_nanos()) * 1e-9)
}

/// The place of a message in the line: the oldest first.
#[derive(Clone, PartialEq, PartialOrd)]
struct Order(f64, String);

impl Order {
    fn of(file: &Path) -> Self {
        let name = file.file_name().unwrap_or_default();
        Self(age(file).unwrap_or(0.0), name.to_string_lossy().into())
    }
}

/// All messages in a folder, the oldest first.
fn in_order(folder: &Path) -> Vec<(Order, PathBuf)> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let files = files.map(|file| file.path());
    let mut files: Vec<_> = files
        .filter(|file| file.to_string_lossy().ends_with(".json"))
        .map(|file| (Order::of(&file), file))
        .collect();
    files.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    files
}

/// Whether this app can carry a message. The name of a connection says something only to the apps that wrote it there.
fn can_carry(letter: Option<&Letter>, mine: &str) -> bool {
    let owners = letter.and_then(|letter| letter.get("target_desktops"));
    match owners.and_then(Value::as_array) {
        Some(owners) if !owners.is_empty() => owners.iter().any(|owner| owner == mine),
        _ => true,
    }
}

/// A message that more apps can carry belongs to the one that took it. The file keeps its time, because the line has
/// the order of the times.
async fn sole(near: &Live<'_>, file: &Path, mut letter: Letter, mine: &str) -> Step<Letter> {
    let owners = letter.get("target_desktops").and_then(Value::as_array);
    if owners.is_none_or(|owners| owners.len() < 2) {
        return Ok(letter);
    }
    let os = |error: io::Error| HermesError::os(&error);
    let before = file.metadata().map_err(os)?;
    letter.insert("target_desktops".into(), json!([mine]));
    write(near, file, &letter.clone().into(), false).await?;
    let set = || {
        let times = FileTimes::new()
            .set_accessed(before.accessed()?)
            .set_modified(before.modified()?);
        File::options().write(true).open(file)?.set_times(times)
    };
    set().map_err(os)?;
    Ok(letter)
}

/// The errors that `suppress(OSError, ValueError)` takes.
async fn or_nothing<T>(near: &Live<'_>, done: Step<T>, classes: &[&str]) -> Step<Option<T>> {
    match done {
        Ok(done) => Ok(Some(done)),
        Err(error) if is_a(near, &error, classes).await? => Ok(None),
        Err(error) => Err(error),
    }
}

const OS: &str = "builtins:OSError";
const VALUE: &str = "builtins:ValueError";

/// One app that asks for its messages. Only one asks at a time.
struct Desk<'a, 'b> {
    near: &'b Live<'a>,
    root: &'b Path,
    base: PathBuf,
    mine: String,
    now: f64,
}

impl Desk<'_, '_> {
    async fn claim(&self) -> Step<Vec<Letter>> {
        sweep(self.near, &self.base, None).await?;
        let most: i64 = self
            .near
            .function(relay!("_envelope_ttl_seconds"), ())
            .await?;
        let mut taken = Vec::new();
        for (_, file) in in_order(&self.base.join("outbox")) {
            if most > 0 && self.is_too_old(&file, most).await? {
                fs::remove_file(&file).ok();
                continue;
            }
            // The owner first: to take a message only to look at it would steal it from another app.
            let letter = match read(&file) {
                Ok(Value::Object(letter)) => Some(letter),
                Err(Unread::Missing) => continue,
                // Nobody can use it. It goes out of the way.
                Ok(_) | Err(Unread::Broken(_)) => None,
            };
            if !can_carry(letter.as_ref(), &self.mine) {
                continue;
            }
            let order = Order::of(&file);
            let to = self
                .base
                .join("claimed")
                .join(file.file_name().unwrap_or_default());
            if fs::rename(&file, &to).is_err() {
                continue;
            }
            if let Some(letter) = letter {
                let letter = sole(self.near, &to, letter, &self.mine).await;
                if let Some(letter) = or_nothing(self.near, letter, &[OS]).await? {
                    taken.push((order, letter));
                }
            }
        }
        let mut seen = HashSet::new();
        for (_, letter) in &taken {
            let id = letter.get("id");
            let id = id.ok_or_else(|| HermesError::new("builtins:KeyError", "id"))?;
            seen.insert(repr(id));
        }
        // A message without an answer is older than those that came later.
        taken.extend(self.again(&seen).await?);
        taken.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        Ok(taken.into_iter().map(|(_, letter)| letter).collect())
    }

    /// Whether a message waited too long. Then the sender gets an answer that says so.
    async fn is_too_old(&self, file: &Path, most: i64) -> Step<bool> {
        let Ok(Value::Object(letter)) = read(file) else {
            return Ok(false);
        };
        let Some(made) = made(&letter, file) else {
            return Ok(false);
        };
        if self.now - made <= most as f64 {
            return Ok(false);
        }
        let error = format!(
            "queued message to {} expired after {most}s waiting for the Desktop to drain it — it was NOT \
             delivered. Resend once the Desktop reconnects.",
            target(&letter)
        );
        self.end(&letter, "queued_expired", error).await?;
        Ok(true)
    }

    /// Writes an answer with an error, if it is possible.
    async fn end(&self, letter: &Letter, reason: &str, error: String) -> Step<()> {
        let answer = Answer {
            text: String::new(),
            error,
            reason: reason.to_owned(),
        };
        let id = or_empty(letter.get("id")).into();
        let done = write_answer(self.near, self.root, &id, answer).await;
        or_nothing(self.near, done, &[OS, VALUE]).await.map(drop)
    }

    /// The messages that an app took and that have no answer yet. The app can lose them, so it gets them again each
    /// time. The gateway of the other bot lets each one in only one time.
    async fn again(&self, seen: &HashSet<String>) -> Step<Vec<(Order, Letter)>> {
        let mut all = Vec::new();
        for (_, file) in in_order(&self.base.join("claimed")) {
            let name = file.file_name().unwrap_or_default();
            if self.base.join("replies").join(name).exists() {
                continue;
            }
            let Ok(Value::Object(letter)) = read(&file) else {
                continue;
            };
            if seen.contains(&repr(letter.get("id").unwrap_or(&Value::Null))) {
                continue;
            }
            let label = target(&letter);
            if letter.get("canonical_delivery_v1") != Some(&true.into()) {
                self.end_older(&file, &letter, &label).await?;
                continue;
            }
            let Some(made) = made(&letter, &file) else {
                continue;
            };
            if self.now - made > ANSWER {
                let error = format!(
                    "no reply from {label} within {ANSWER}s of sending — the Desktop picked the message up but \
                     never reported a delivery. It will not be retried; resend if it matters."
                );
                self.end(&letter, "delivery_timeout", error).await?;
                continue;
            }
            if can_carry(Some(&letter), &self.mine) {
                let order = Order::of(&file);
                let letter = sole(self.near, &file, letter, &self.mine).await;
                if let Some(letter) = or_nothing(self.near, letter, &[OS, VALUE]).await? {
                    all.push((order, letter));
                }
            }
        }
        Ok(all)
    }

    /// A message from an older gateway. Nobody knows whether its turn ran, so it never starts again.
    async fn end_older(&self, file: &Path, letter: &Letter, label: &str) -> Step<()> {
        if age(file).is_ok_and(|age| self.now - age >= AGAIN) {
            let error = format!(
                "the message to {label} was picked up before this gateway was upgraded and its delivery was never \
                 reported — it may or may not have been delivered. It will not be retried; check with the recipient \
                 before resending."
            );
            self.end(letter, "unknown", error).await?;
        }
        Ok(())
    }
}

/// The bot that a message is for, as a person reads it.
fn target(letter: &Letter) -> String {
    let [bot, computer] =
        ["target_handle", "target_connection"].map(|name| or_unknown(letter.get(name)));
    format!("@{bot} on {computer}")
}

/// When a message was made. `None` means that nobody can say it.
fn made(letter: &Letter, file: &Path) -> Option<f64> {
    match letter.get("created_at").filter(|made| is_true(made)) {
        Some(made) => float(Some(made)).ok(),
        None => age(file).ok(),
    }
}

struct Answer {
    text: String,
    error: String,
    reason: String,
}

/// Writes the answer for the sender. The first one stays: a later one is the same answer or the end of a wait.
async fn write_answer(near: &Live<'_>, root: &Path, id: &Value, answer: Answer) -> Step<PathBuf> {
    let base = make(near, root).await?;
    let own = or_empty(Some(id));
    let own = strip(&own);
    if !is_hex(own) {
        let text = format!("invalid envelope id: {}", repr(id));
        return Err(HermesError::new(VALUE, text));
    }
    let file = base.join("replies").join(format!("{own}.json"));
    if file.exists() {
        return Ok(file);
    }
    let reason = if answer.reason.is_empty() && !answer.error.is_empty() {
        reason_of(&answer.error).to_owned()
    } else {
        answer.reason
    };
    let content = json!({
        "id": own, "at": now(near).await? as i64, "reply": answer.text, "error": answer.error, "reason": reason,
    });
    write(near, &file, &content, false).await?;
    Ok(file)
}

/// Deletes the files that nobody asked for in six hours. They have the texts of the messages.
async fn sweep(near: &Live<'_>, base: &Path, now: Option<f64>) -> Step<u64> {
    let remove = near.other(relay!("unlink_files_older_than"));
    let mut count = 0;
    for name in ["claimed", "replies", "outbox"] {
        let args = (path(base.join(name)), "*.json", OLD);
        count += remove
            .call_named::<u64>("", args, json!({"now": now}))
            .await?;
    }
    Ok(count)
}
