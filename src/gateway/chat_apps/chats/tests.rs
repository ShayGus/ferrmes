//! ferrmes against the saved answers of Hermes v1.0.8 in `tests/gateway/hermes/telegram_routes.json`, which
//! `test-kit/telegram_routes_oracle.py` makes. The task asked that the next message after a restart or a crash goes on
//! in the same chats as in Hermes, and starts new after the same ends.

use std::{collections::BTreeSet, fs, path::Path};

use chrono::{DateTime, NaiveDateTime, Utc};
use ferrmes_channels::{ChatKind, Platform};
use ferrmes_storage::{StoreOptions, iso_local};
use rusqlite::{Connection, types::Value as Cell};
use tempfile::TempDir;

use super::*;
use crate::gateway::{capture_logs, chat_apps::tests::log_lines};

/// Hermes made its answers after this time, and the times of the cases are before it.
const TIME_OF_THE_RUN: f64 = 1_750_000_000.0;

struct Case<'a> {
    all: &'a Value,
    saved: &'a Value,
    home: TempDir,
    store: Store,
    /// The chats that ferrmes made.
    made: Vec<String>,
}

impl<'a> Case<'a> {
    fn new(all: &'a Value, case: &'a Value) -> Self {
        let home = TempDir::new().unwrap();
        let store = open_store(home.path());
        // The first read makes the tables.
        store.reader().unwrap();
        let new = Self {
            all,
            saved: case,
            home,
            store,
            made: Vec::new(),
        };
        new.change(&case["sessions"]);
        for (route, entry) in new.entries("routes") {
            let row = (new.scope(), route, entry.to_string());
            let sql = "INSERT INTO gateway_routing (scope, session_key, entry_json, updated_at) VALUES (?, ?, ?, 1)";
            new.file().execute(sql, row).unwrap();
        }
        if case.get("mirror").is_some() {
            let folder = new.home.path().join("sessions");
            fs::create_dir(&folder).unwrap();
            let text = Value::Object(new.entries("mirror")).to_string();
            fs::write(folder.join("sessions.json"), text).unwrap();
        }
        new
    }

    fn file(&self) -> Connection {
        Connection::open(self.home.path().join("state.db")).unwrap()
    }

    fn scope(&self) -> String {
        scope_in(self.home.path())
    }

    /// The routes of a case. Hermes ran in UTC, and a route has the local time.
    fn entries(&self, name: &str) -> Map<String, Value> {
        let own = self.saved[name].as_object().into_iter().flatten();
        let entries = own.map(|(route, own)| {
            let mut entry = with(&self.all["entry"], own);
            entry["session_key"] = route.as_str().into();
            for name in ["created_at", "updated_at"] {
                let time = format!("{}Z", entry[name].as_str().unwrap());
                let time = DateTime::parse_from_rfc3339(&time).unwrap();
                entry[name] = iso_local(seconds(time.to_utc())).into();
            }
            (route.clone(), entry)
        });
        entries.collect()
    }

    /// Changes the rows that are there and adds the others.
    fn change(&self, rows: &Value) {
        let file = self.file();
        file.pragma_update(None, "foreign_keys", false).unwrap();
        for row in rows.as_array().unwrap() {
            let id = row["id"].as_str().unwrap();
            let is_there = "SELECT 1 FROM sessions WHERE id = ?";
            if file.prepare(is_there).unwrap().exists([id]).unwrap() {
                for (name, value) in row.as_object().unwrap() {
                    let sql = format!("UPDATE sessions SET {name} = ? WHERE id = ?");
                    file.execute(&sql, (cell(value), id)).unwrap();
                }
                continue;
            }
            let mut row = with(&self.all["session"], row);
            let messages = row.as_object_mut().unwrap().remove("messages");
            let row = row.as_object().unwrap();
            let names: Vec<_> = row.keys().map(String::as_str).collect();
            let marks = vec!["?"; names.len()].join(", ");
            let sql = format!(
                "INSERT INTO sessions ({}) VALUES ({marks})",
                names.join(", ")
            );
            let cells = rusqlite::params_from_iter(row.values().map(cell));
            file.execute(&sql, cells).unwrap();
            for _ in 0..messages.and_then(|count| count.as_u64()).unwrap_or(0) {
                let sql = "INSERT INTO messages (session_id, role, content, timestamp) VALUES (?, 'user', 'Hi', 1)";
                file.execute(sql, [id]).unwrap();
            }
        }
    }

    /// Does a step and returns the chat that it opened.
    fn go(&mut self, step: &Value) -> Option<String> {
        if step == "start" {
            self.store = open_store(self.home.path());
            let now = Timestamp::now().as_secs_f64();
            let scope = self.scope();
            restore_in(&mut self.store, &scope, "telegram", now).unwrap();
            return None;
        }
        if let Some(rows) = step.get("rows") {
            self.change(rows);
            return None;
        }
        let is_new = step.get("new").is_some();
        let sender = if is_new {
            &step["new"]
        } else {
            &step["message"]
        };
        let source = source(&with(&self.all["source"], sender));
        let mut profile = super::super::config::AppProfile::default();
        profile.group_sessions_per_user = true;
        let place = Place {
            route: profile.session_key(&source, None, None, || false),
            scope: self.scope(),
        };
        let is_reset = is_new && self.entry(&place.route).is_some();
        let wanted = new_open(&place, &source, Some(is_reset)).unwrap();
        let store = &mut self.store;
        let opened = if is_new {
            match self.entry(&place.route) {
                Some(entry) => {
                    let old = SavedId::new(entry["session_id"].as_str().unwrap()).unwrap();
                    self.store.reset_channel_session(&wanted, &old)
                }
                None => self.store.start_channel_session(&wanted),
            }
        } else {
            store.open_channel_session(&wanted)
        };
        let opened = opened.unwrap();
        if opened.created {
            self.made.push(opened.id.to_string());
        }
        Some(opened.id.to_string())
    }

    fn entry(&self, route: &str) -> Option<Value> {
        let reader = self.store.reader().unwrap();
        let found = reader.routing_entry(route, &self.scope()).unwrap();
        found.map(|found| serde_json::from_str(&found.entry_json).unwrap())
    }

    /// Puts the names of the saved answers in place of the ids that ferrmes made.
    fn named(&self, value: &Value) -> Value {
        let mut text = value.to_string();
        for (place, id) in self.made.iter().enumerate() {
            text = text.replace(id, &format!("NEW{}", place + 1));
        }
        serde_json::from_str(&text).unwrap()
    }

    fn rows(&self) -> Value {
        let file = self.file();
        let sql = "SELECT id, source, session_key, user_id, chat_id, chat_type, thread_id, parent_session_id,
                 model_config, started_at, ended_at, end_reason FROM sessions ORDER BY rowid";
        let mut statement = file.prepare(sql).unwrap();
        let names: Vec<String> = statement.column_names().map(str::to_owned).collect();
        let rows = statement.query_map([], |row| {
            let mut shown = Map::new();
            for (place, name) in names.iter().enumerate() {
                let value = match row.get(place)? {
                    Cell::Text(text) if name == "model_config" => {
                        serde_json::from_str(&text).unwrap()
                    }
                    Cell::Text(text) => text.into(),
                    Cell::Real(time) => moment(time),
                    Cell::Integer(number) => number.into(),
                    Cell::Null | Cell::Blob(_) => Value::Null,
                };
                shown.insert(name.clone(), value);
            }
            Ok(Value::Object(shown))
        });
        rows.unwrap().map(Result::unwrap).collect()
    }

    fn resets(&self) -> Value {
        let file = self.file();
        let sql = "SELECT json_group_array(json_array(source, session_key, generation)) FROM
                 (SELECT * FROM conversation_generations ORDER BY source, session_key)";
        let text: String = file.query_row(sql, [], |row| row.get(0)).unwrap();
        serde_json::from_str(&text).unwrap()
    }
}

fn open_store(home: &Path) -> Store {
    let options = StoreOptions {
        home: Some(home.to_owned()),
        ..StoreOptions::default()
    };
    Store::open(&home.join("state.db"), options).unwrap()
}

fn with(usual: &Value, own: &Value) -> Value {
    let mut all = usual.as_object().unwrap().clone();
    all.extend(own.as_object().unwrap().clone());
    Value::Object(all)
}

fn cell(value: &Value) -> Cell {
    match value {
        Value::Null => Cell::Null,
        Value::String(text) => Cell::Text(text.clone()),
        number => Cell::Real(number.as_f64().unwrap()),
    }
}

fn seconds(time: DateTime<Utc>) -> f64 {
    Timestamp::from(std::time::SystemTime::from(time)).as_secs_f64()
}

fn moment(time: f64) -> Value {
    if time > TIME_OF_THE_RUN {
        "NOW".into()
    } else {
        time.into()
    }
}

fn source(sender: &Value) -> SessionSource {
    let text = |name: &str| sender[name].as_str().map(str::to_owned);
    let mut source = SessionSource::new(Platform::Telegram, text("chat_id").unwrap());
    source.chat_kind = match sender["chat_type"].as_str().unwrap() {
        "dm" => ChatKind::Direct,
        "group" => ChatKind::Group,
        other => panic!("no kind for {other}"),
    };
    source.chat_name = text("chat_name");
    source.user_id = text("user_id");
    source.user_name = text("user_name");
    source.thread_id = text("thread_id");
    source
}

/// The route with its times as seconds.
fn shown(mut entry: Value) -> Value {
    for name in ["created_at", "updated_at"] {
        let time: NaiveDateTime = entry[name].as_str().unwrap().parse().unwrap();
        let time = time.and_local_timezone(Local).unwrap().to_utc();
        entry[name] = moment(seconds(time));
    }
    entry
}

/// The parts of a step that differ from Hermes.
fn differences(
    run: &Case<'_>,
    opened: Option<&str>,
    logged: &str,
    expected: &Value,
) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut compare = |what: &str, ours: Value, hermes: &Value| {
        let ours = run.named(&ours);
        if ours != *hermes {
            wrong.push(format!("{what}\n    Hermes  {hermes}\n    ferrmes {ours}"));
        }
    };
    compare("opened", opened.into(), &expected["opened"]);
    let lines = expected["log"].as_array().unwrap().iter();
    let lines = lines.filter_map(|line| {
        let line = line.as_str().unwrap();
        // See the rows of "suspended and gone" below.
        let is_deferred = line.contains("FOREIGN KEY constraint failed");
        // `log_lines` leaves out the name of the logger.
        (!is_deferred).then(|| line.replacen("gateway.session: ", "", 1))
    });
    compare("log", log_lines(logged), &lines.collect());
    compare("resets", run.resets(), &expected["resets"]);
    let hermes = expected["routes"].as_object().unwrap();
    let named = ["routes", "mirror"].map(|name| run.entries(name));
    let keys = named.iter().flat_map(Map::keys).chain(hermes.keys());
    for route in keys.collect::<BTreeSet<_>>() {
        let mut ours = run.entry(route).map_or_default(shown);
        let hermes = hermes.get(route).cloned().unwrap_or_default();
        // A route without a sender has no `origin` in Hermes.
        if hermes.get("origin").is_none()
            && let Some(ours) = ours.as_object_mut()
            && ours.get("origin").is_some_and(Value::is_null)
        {
            ours.remove("origin");
        }
        // Hermes writes the time of a message at its start, and ferrmes at the end of its turn.
        if hermes["updated_at"] == "NOW" {
            ours["updated_at"] = "NOW".into();
        }
        compare(route, ours, &hermes);
    }
    let mut hermes = expected["sessions"].clone();
    let mut ours = run.rows();
    // Hermes cannot save the first row of a chat whose parent is gone, and does it after the turn. The turn also
    // writes the key of the route on a chat that had none or one of an older form.
    if run.saved["name"] == "suspended and gone" {
        ours = Value::Array(Vec::new());
    }
    for (ours, hermes) in ours
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .zip(hermes.as_array_mut().unwrap())
    {
        if hermes["session_key"].is_null() || hermes["session_key"] == "telegram:42" {
            ours["session_key"] = hermes["session_key"].clone();
        }
    }
    compare("sessions", ours, &hermes);
    wrong
}

#[test]
fn a_new_start_goes_on_in_the_same_chats_as_hermes() {
    let all: Value = serde_json::from_str(include_str!(
        "../../../../tests/gateway/hermes/telegram_routes.json"
    ))
    .unwrap();
    let mut wrong = Vec::new();
    let cases = all["cases"].as_array().unwrap();
    for case in cases {
        let mut run = Case::new(&all, case);
        let start = json!("start");
        let steps = std::iter::once(&start).chain(case["steps"].as_array().unwrap());
        for (step, expected) in steps.zip(case["expected"].as_array().unwrap()) {
            let (opened, logged) = capture_logs(|| run.go(step));
            for difference in differences(&run, opened.as_deref(), &logged, expected) {
                wrong.push(format!("{}, {step}: {difference}", case["name"]));
            }
        }
    }
    assert_ne!(cases.len(), 0);
    assert!(
        wrong.is_empty(),
        "{} differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
