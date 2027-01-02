//! Talks with other agents over `Agent2Agent`, as the whole gateway of Hermes v1.0.8 had them.
//! `test-kit/a2a_talks_oracle.py` recorded them, and this does the same steps.

use std::{
    collections::BTreeMap,
    fs,
    net::{Ipv4Addr, TcpListener},
    path::Path,
    sync::{Arc, LazyLock, Mutex, PoisonError},
    time::Duration,
};

use axum::{Json, Router, extract::State, http::HeaderMap, http::Uri, routing::post};
use futures_util::{StreamExt as _, stream};
use regex::{Captures, Regex};
use rusqlite::{Connection, OpenFlags};
use rustix::process::Signal;
use serde_json::{Value, json};
use tokio::time::{sleep, timeout};

use crate::{
    brand_oracle,
    kit::A_MOMENT,
    port::free_port,
    talks::{PARTS, PATIENCE, Servers, Talk, difference},
};

const ADAPTER: &str = "hermes_plugins.platforms__a2a.adapter";
const SECURITY: &str = "hermes_plugins.platforms__a2a.security";
/// Drain elapsed wall-clock seconds (`2.0s` vs `2.1s`) jitter under CPU load (see `agent.rs`).
static DRAIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"Gateway drain timed out after \d+(?:\.\d+)?s").unwrap());
const A_PAUSE: Duration = Duration::from_millis(300);
/// The toolsets that ferrmes does not have yet are not on the card.
const ON_THE_CARD: [&str; 2] = ["toolset.file", "toolset.terminal"];
/// A tool that ferrmes does not have yet.
const NOT_BUILT_YET: &str = "process_manage";
/// ferrmes does not write this line of the start yet, for no app.
const ABOUT_KEYS: &str = "WARNING gateway.run: Secret redaction: DISABLED";

/// What another agent got, in the order in which it came: the number of the request, the status, and what it says.
type Replies = Arc<Mutex<Vec<(usize, Option<u16>, Value)>>>;
type Calls = Arc<Mutex<Vec<Value>>>;

/// The numbers of the random names, for tasks, contexts and callbacks.
#[derive(Default)]
struct Names([Vec<String>; 3]);

impl Names {
    const KINDS: [(&'static str, &'static str); 3] =
        [("task", "TASK"), ("ctx", "CONTEXT"), ("cfg", "CONFIG")];

    fn number(&mut self, name: &str) -> String {
        let is_it = |(start, _): &(&str, _)| name.starts_with(start);
        let kind = Self::KINDS.iter().position(is_it).unwrap();
        let known = &mut self.0[kind];
        let place = known.iter().position(|one| one == name);
        let place = place.unwrap_or_else(|| {
            known.push(name.to_owned());
            known.len() - 1
        });
        format!("{}{}", Self::KINDS[kind].1, place + 1)
    }

    /// The text with the real names in place of the numbers.
    fn put_back(&self, text: &str) -> String {
        static NUMBER: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"\b(TASK|CONTEXT|CONFIG)(\d+)\b").unwrap());
        let name = |found: &Captures<'_>| {
            let is_it = |(_, kind): &(_, &str)| *kind == &found[1];
            let kind = Self::KINDS.iter().position(is_it).unwrap();
            self.0[kind][found[2].parse::<usize>().unwrap() - 1].clone()
        };
        NUMBER.replace_all(text, name).into_owned()
    }
}

/// The port of the agent, and a server that it can call when a task ends.
struct Peers {
    port: u16,
    calls_at: String,
    calls: Calls,
    names: Mutex<Names>,
    variables: Value,
    config: String,
    /// Another program that listens at the address.
    _other: Option<TcpListener>,
}

impl Servers for Peers {
    const APP: &'static str = "a2a";
    const SENT: &'static str = "calls";

    async fn start(case: &Value, _folder: &Path) -> Self {
        let port = free_port();
        let other = || TcpListener::bind((Ipv4Addr::LOCALHOST, port)).unwrap();
        let other = (case["taken"] == true).then(other);
        let calls = Calls::default();
        let take = async |State(calls): State<Calls>,
                          to: Uri,
                          head: HeaderMap,
                          Json(says): Json<Value>| {
            let is_signed = head.contains_key("X-A2A-Signature");
            let call = json!({"to": to.path(), "says": says, "signed": is_signed});
            lock(&calls).push(call);
        };
        let server = Router::new().route("/{*path}", post(take));
        let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await;
        let listener = listener.unwrap();
        let calls_at = format!("http://{}", listener.local_addr().unwrap());
        let server = server.with_state(Arc::clone(&calls));
        tokio::spawn(axum::serve(listener, server).into_future());
        let (variables, config) = match case.get("settings") {
            Some(settings) => {
                let settings = settings.to_string().replace("\"PORT\"", &port.to_string());
                (json!({}), format!("\nplatforms: {{a2a: {settings}}}\n"))
            }
            None => (json!({"A2A_PORT": port.to_string()}), String::new()),
        };
        Self {
            port,
            calls_at,
            calls,
            names: Mutex::default(),
            variables,
            config,
            _other: other,
        }
    }

    fn variables(&self) -> Value {
        self.variables.clone()
    }

    fn config(&self) -> String {
        self.config.clone()
    }

    async fn act(&self, _step: &Value) {}

    fn sent(&self) -> Vec<Value> {
        lock(&self.calls).clone()
    }

    fn sent_count(&self) -> usize {
        lock(&self.calls).len()
    }

    fn clean(&self, text: String) -> String {
        static NAME: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"\b(?:task|ctx|cfg)-(?:[0-9a-f]{16}|[0-9a-f]{12})\b").unwrap()
        });
        static TIME: LazyLock<Regex> = LazyLock::new(|| {
            let time = r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?(?:Z|\+00:00)?";
            Regex::new(time).unwrap()
        });
        let text = text.replace(&self.port.to_string(), "PORT");
        let text = text.replace(
            &*rustix::system::uname().nodename().to_string_lossy(),
            "HOST",
        );
        let mut names = lock(&self.names);
        let text = NAME.replace_all(&text, |found: &Captures<'_>| names.number(&found[0]));
        TIME.replace_all(&text, "TIME").into_owned()
    }
}

fn lock<T>(value: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Asks, and keeps what comes. An answer that is a stream has its events one by one.
async fn ask(number: usize, request: reqwest::RequestBuilder, replies: Replies) {
    let keep = |status, value| lock(&replies).push((number, status, value));
    let Ok(answer) = request.send().await else {
        return keep(None, Value::Null);
    };
    let status = Some(answer.status().as_u16());
    if answer.headers()["Content-Type"] != "text/event-stream" {
        return match answer.json().await {
            Ok(value) => keep(status, value),
            Err(_) => keep(None, Value::Null),
        };
    }
    let (mut parts, mut text) = (answer.bytes_stream(), Vec::new());
    while let Some(part) = parts.next().await {
        let Ok(part) = part else {
            return keep(None, Value::Null);
        };
        text.extend_from_slice(&part);
        while let Some(end) = text.iter().position(|byte| *byte == b'\n') {
            let line: Vec<_> = text.drain(..=end).collect();
            let line = str::from_utf8(&line).unwrap().trim();
            if let Some(event) = line.strip_prefix("data: ") {
                keep(status, serde_json::from_str(event).unwrap());
            } else if !line.is_empty() && !line.starts_with(':') {
                keep(status, line.into());
            }
        }
    }
    keep(status, Value::Null);
}

/// The same talk with the names numbered in the order in which one reads it. Two tasks at once get their names at any
/// time.
fn in_order(talk: &Value) -> Value {
    static NUMBER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\b(TASK|CONTEXT|CONFIG)\d+\b").unwrap());
    fn read<'t>(value: &'t Value, names: &mut Vec<&'t str>) {
        match value {
            Value::String(text) => {
                for name in NUMBER.find_iter(text) {
                    if !names.contains(&name.as_str()) {
                        names.push(name.as_str());
                    }
                }
            }
            Value::Array(values) => values.iter().for_each(|value| read(value, names)),
            Value::Object(fields) => {
                let fields: BTreeMap<_, _> = fields.iter().collect();
                for value in fields.values() {
                    read(value, names);
                }
            }
            _ => {}
        }
    }
    let mut names = Vec::new();
    for part in ["expected", "rows", "chats", "kept", "log", "reads"] {
        talk.get(part)
            .into_iter()
            .for_each(|part| read(part, &mut names));
    }
    let text = talk.to_string();
    let text = NUMBER.replace_all(&text, |found: &Captures<'_>| {
        let (name, kind) = (&found[0], &found[1]);
        let names = names.iter().filter(|name| name.starts_with(kind));
        match names.clone().position(|one| *one == name) {
            Some(place) => format!("{kind}{}", place + 1),
            None => name.to_owned(),
        }
    });
    serde_json::from_str(&text).unwrap()
}

struct Agents<'c> {
    case: &'c Value,
    talk: Talk<Peers>,
    client: reqwest::Client,
    replies: Replies,
    requests: usize,
}

impl Agents<'_> {
    fn ask(&mut self, step: &Value) {
        self.requests += 1;
        let peers = &self.talk.servers;
        let path = step["get"].as_str().or_else(|| step["path"].as_str());
        let url = format!("http://127.0.0.1:{}{}", peers.port, path.unwrap_or("/"));
        let request = match step.get("post") {
            Some(asked) => {
                let mut body = json!({"jsonrpc": "2.0", "id": self.requests});
                for (name, value) in asked.as_object().unwrap() {
                    body[name] = value.clone();
                }
                let private = peers.calls_at.replace("127.0.0.1", "2130706433");
                let body = body
                    .to_string()
                    .replace("CALLS_PRIVATE", &private)
                    .replace("CALLS", &peers.calls_at);
                let body = lock(&peers.names).put_back(&body);
                let request = self.client.post(url).body(body);
                request.header("Content-Type", "application/json")
            }
            None => self.client.get(url),
        };
        let fields = step["fields"].as_object().into_iter().flatten();
        let request = fields.fold(request, |request, (name, value)| {
            request.header(name, value.as_str().unwrap())
        });
        let request = match step["token"].as_str() {
            Some(token) => request.bearer_auth(token),
            None => request,
        };
        tokio::spawn(ask(self.requests, request, Arc::clone(&self.replies)));
    }

    async fn act(&mut self, step: &Value) {
        if let Some(parts) = step.as_array() {
            for part in parts {
                Box::pin(self.act(part)).await;
                sleep(A_PAUSE).await;
            }
        } else if step.get("post").is_some() || step.get("get").is_some() {
            self.ask(step);
        } else if step.get("kill").is_some() {
            self.talk.gateway.send_signal(Signal::KILL);
            self.talk.gateway.wait().await;
        } else if step.get("start").is_some() {
            let step = json!({"start": true, "until": "✓ a2a connected"});
            self.talk.act(&step).await;
        } else {
            self.talk.act(step).await;
        }
        if step.get("model").is_some() {
            let all_ended = async {
                while self.has_open_turns() {
                    sleep(A_MOMENT).await;
                }
            };
            timeout(PATIENCE, all_ended).await.ok();
        }
    }

    fn has_open_turns(&self) -> bool {
        let path = self.talk.gateway.home().join("state.db");
        let database = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        database.busy_timeout(PATIENCE).unwrap();
        let has_row = |query: &str| {
            database
                .prepare(query)
                .ok()
                .and_then(|mut stmt| stmt.exists([]).ok())
                .unwrap_or(false)
        };
        has_row("SELECT 1 FROM session_admissions WHERE status != 'terminal'")
            || has_row(
                "SELECT 1 FROM gateway_routing WHERE json_extract(entry_json, '$.active_turn_token') IS NOT NULL",
            )
            || has_row(
                "SELECT 1 FROM delivery_obligations WHERE state IN ('pending', 'attempting')",
            )
    }

    fn said(&self, value: &Value) -> Value {
        static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b[0-9a-f]{32}\b").unwrap());
        let text = self.talk.clean(&value.to_string());
        serde_json::from_str(&ID.replace_all(&text, "ID")).unwrap()
    }

    /// The chats, each with why it ended, its messages and what became of its turns.
    fn chats(&self) -> Vec<Value> {
        let path = self.talk.gateway.home().join("state.db");
        let database = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        database.busy_timeout(PATIENCE).unwrap();
        let pairs = |question: &str, chat: &str| -> Vec<Value> {
            let mut question = database.prepare(question).unwrap();
            let pairs = question.query_map([chat], |row| {
                let text: Option<String> = row.get(1)?;
                let text = text.map(|text| self.talk.clean(&text));
                Ok(json!([row.get::<_, String>(0)?, text]))
            });
            pairs.unwrap().map(Result::unwrap).collect()
        };
        let mut chats = database
            .prepare("SELECT id, source, session_key, end_reason FROM sessions ORDER BY started_at, rowid")
            .unwrap();
        let chats = chats.query_map([], |row| {
            let id: String = row.get(0)?;
            let said = "SELECT role, coalesce(content, '') FROM messages \
                        WHERE session_id = ? AND role != 'session_meta' ORDER BY id";
            let turns = "SELECT status, outcome FROM session_admissions WHERE target_session_id = ? ORDER BY seq";
            let key: Option<String> = row.get(2)?;
            Ok(json!({
                "source": row.get::<_, String>(1)?,
                "key": key.map(|key| self.talk.clean(&key)),
                "end": row.get::<_, Option<String>>(3)?,
                "messages": pairs(said, &id),
                "turns": pairs(turns, &id),
            }))
        });
        chats.unwrap().map(Result::unwrap).collect()
    }

    /// The files about the talks of other agents.
    fn kept(&self) -> Value {
        let home = self.talk.gateway.home();
        let talks = fs::read_dir(home.join("a2a_conversations"));
        let talks = talks.into_iter().flatten().map(|file| file.unwrap().path());
        let mut files: Vec<_> = talks.collect();
        files.push(home.join("a2a_audit.jsonl"));
        files.retain(|path| path.exists());
        files.sort();
        let read = |path: &Path| {
            let text = fs::read_to_string(path).unwrap();
            let lines = text.lines().map(|line| {
                let mut line: Value = serde_json::from_str(&self.talk.clean(line)).unwrap();
                if line["ts"].is_f64() {
                    line["ts"] = "TIME".into();
                }
                line
            });
            lines.collect::<Value>()
        };
        let files = files.iter().map(|path| {
            let name = path.strip_prefix(home).unwrap().to_str().unwrap();
            (self.talk.clean(name), read(path))
        });
        files.collect()
    }

    /// The warnings and errors, and each line of `Agent2Agent`.
    fn log(&self) -> Vec<String> {
        let log = fs::read_to_string(self.talk.gateway.home().join("logs/gateway.log")).unwrap();
        let lines = log.lines().filter_map(|line| line.splitn(3, ' ').nth(2));
        let lines = lines.filter(|line| {
            let mut words = line.split(' ');
            let (level, part) = (words.next(), words.next());
            let part = part.and_then(|part| part.strip_suffix(':'));
            match level {
                Some("WARNING" | "ERROR") => part.is_some_and(|part| {
                    part == ADAPTER || part == SECURITY || PARTS.contains(&part)
                }),
                Some("INFO") => part == Some(ADAPTER) || part == Some(SECURITY),
                _ => false,
            }
        });
        let lines = lines.filter(|line| !line.contains("Shutdown context"));
        lines.map(|line| self.talk.clean(line)).collect()
    }

    /// What the model reads about its chat and about the app in the last question.
    fn read(&self) -> (Value, Value) {
        let requests = self.talk.model.requests();
        let Some(last) = requests.last() else {
            return (Value::Null, Value::Null);
        };
        let text = last["messages"][0]["content"].as_str().unwrap();
        let about = text.find("## Current Session Context");
        let about = about.map(|start| self.talk.clean(&text[start..]));
        let hint = text
            .lines()
            .find(|line| line.starts_with("You are reachable over"));
        (about.into(), hint.into())
    }

    /// Does the steps, and says what is not as in Hermes.
    async fn run(mut self) -> Option<String> {
        let (mut calls, mut asked, mut seen) = (0, 0, 0);
        let mut found = Vec::new();
        let steps = self.case["steps"].as_array().unwrap();
        for (step, wanted) in steps.iter().zip(self.case["expected"].as_array().unwrap()) {
            self.act(step).await;
            let count = |name: &str| wanted[name].as_array().unwrap().len();
            let goal = (
                calls + count("calls"),
                asked + count("model"),
                seen + count("replies"),
            );
            let done = timeout(PATIENCE, async {
                while self.talk.servers.sent_count() < goal.0
                    || self.talk.model.requests().len() < goal.1
                    || lock(&self.replies).len() < goal.2
                {
                    sleep(A_MOMENT).await;
                }
            });
            done.await.ok();
            sleep(A_PAUSE).await;
            // The recorder gives the numbers to the names in this order too.
            let called: Vec<_> = self
                .talk
                .sent()
                .iter()
                .map(|call| self.said(call))
                .collect();
            let gets = self.talk.asked();
            let mut replies = lock(&self.replies)[seen..].to_vec();
            seen += replies.len();
            replies.sort_by_key(|(number, ..)| *number);
            let replies = replies
                .iter()
                .map(|(number, status, value)| json!([number, status, self.said(value)]));
            let replies: Vec<_> = replies.collect();
            found.push(
                json!({"calls": called[calls..], "model": gets[asked..], "replies": replies}),
            );
            (calls, asked) = (called.len(), gets.len());
        }
        let has_rows = self.case.get("rows").is_some();
        // The last turn can still go on after its question to the model.
        let all_ended = timeout(PATIENCE, async {
            while Value::from(self.chats()) != self.case["chats"]
                || has_rows && self.talk.rows() != self.case["rows"]
            {
                sleep(A_PAUSE).await;
            }
        });
        all_ended.await.ok();
        let now = self.talk.gateway.state();
        let exit = if self.case["fails_to_start"] == true {
            json!([self.talk.gateway.wait().await.code(), now["gateway_state"]])
        } else {
            Value::Null
        };
        let now = &now["platforms"]["a2a"];
        let state = ["state", "error_code", "error_message"];
        let state = state.map(|name| now[name].as_str().map(|text| self.talk.clean(text)));
        let (reads, hint) = self.read();
        let mut found = json!({
            "expected": found, "log": self.log(), "state": state, "hint": hint, "chats": self.chats(),
            "kept": self.kept(), "exit": exit, "reads": reads,
        });
        if has_rows {
            found["rows"] = self.talk.rows();
        }
        let mut case = self.case.clone();
        let card = case.pointer_mut("/expected/0/replies/0/2");
        if let Some(card) = card.filter(|card| card.get("skills").is_some()) {
            let skills = card["skills"].as_array_mut().unwrap();
            skills.retain(|skill| ON_THE_CARD.iter().any(|name| skill["id"] == *name));
            for skill in skills {
                let tools = skill["tags"].as_array_mut().unwrap();
                tools.retain(|tool| tool != NOT_BUILT_YET);
            }
            // `brand_decisions.json` has this name only together with its field.
            let line = format!("\"organization\": {}", card["provider"]["organization"]);
            let line = format!("{{{}}}", brand_oracle::apply_str(&line));
            let line: Value = serde_json::from_str(&line).unwrap();
            card["provider"]["organization"] = line["organization"].clone();
        }
        let log = case["log"].as_array_mut().unwrap();
        log.retain(|line| !line.as_str().unwrap().starts_with(ABOUT_KEYS));
        for entry in [&mut case, &mut found] {
            for line in entry["log"].as_array_mut().unwrap() {
                let text = line.as_str().unwrap();
                *line = DRAIN
                    .replace_all(text, "Gateway drain timed out after <time>s")
                    .into_owned()
                    .into();
            }
        }
        difference(&in_order(&case), in_order(&found))
    }
}

/// What is not as in Hermes in one talk.
async fn run(case: &Value) -> Option<String> {
    let agents = Agents {
        case,
        talk: Talk::start(case).await,
        client: reqwest::Client::builder().no_proxy().build().unwrap(),
        replies: Replies::default(),
        requests: 0,
    };
    agents.run().await
}

/// Another agent gets the same progress and answers, the model the same questions, and the chats, the log and the files
/// are the same as in Hermes.
#[tokio::test(flavor = "multi_thread")]
async fn a_talk_with_another_agent_goes_as_with_hermes() {
    let cases = include_str!("hermes/a2a_talks.json");
    let cases = brand_oracle::apply_json(serde_json::from_str(cases).unwrap());
    let cases = cases.as_array().unwrap();
    assert_eq!(cases.len(), 52);
    let jobs = std::thread::available_parallelism().map_or(4, |cpus| (cpus.get() * 2).min(12));
    let differences: Vec<_> = stream::iter(cases)
        .map(run)
        .buffer_unordered(jobs)
        .filter_map(async |difference| difference)
        .collect()
        .await;
    assert!(differences.is_empty(), "{}", differences.join("\n\n"));
}
