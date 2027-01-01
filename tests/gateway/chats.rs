//! Plays whole chats, also over a restart of the gateway. Compares all of it with Hermes: what a client sees, the
//! rows in `state.db`, and what the model gets. The steps are the same as in `test-kit/gateway_oracle.py`.

use std::{
    collections::HashMap,
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
    thread::sleep,
    time::{Duration, Instant, SystemTime},
};

use assert_json_diff::{CompareMode, Config, assert_json_matches_no_panic};
use futures_util::{StreamExt, stream};
use regex::{Captures, Regex};
use rusqlite::{Connection, types::ValueRef};
use rustix::process::Signal;
use serde_json::{Map, Value, json};
use tokio::task::spawn_blocking;

use crate::{
    hermes::{CONFIG, Case, as_str, cases, model_of},
    kit::{A_MOMENT, Client, Gateway, Model, PATIENCE, chat_in, soon},
};

/// What a row or a message has from parts that ferrmes does not have yet. The script has the same list.
const OF_OTHER_PARTS: [&str; 12] = [
    "_db_row_snapshot",
    "context_max",
    "display_identity",
    "git_metadata_generation",
    "last_activity_at",
    "last_activity_description",
    "last_activity_provenance",
    "prompt_cache_clock",
    "system_prompt_hash",
    "title",
    "title_source",
    "tool_names",
];

/// Some steps must come while a turn waits. With all chats at once, this program is too slow for that.
const AT_THE_SAME_TIME: usize = 16;

/// So many seconds too early a program can seem to start: Linux gives the start of the computer in whole seconds, and
/// the start of a program in hundredths.
const SEEMS_EARLIER: f64 = 1.01;

#[tokio::test]
async fn a_chat_is_saved_as_in_hermes() {
    let cases = cases("chats", include_str!("hermes/chats.json"));
    // A case can wait for the part of the port that it `needs`. It names the task in Beads.
    let cases = cases.iter().filter(|(case, _)| case.get("needs").is_none());
    let compared = cases.map(async |(case, expected)| {
        let found = play(case).await;
        let parts = ["steps", "rows", "requests"].into_iter();
        let different = parts.filter_map(|part| {
            let config = Config::new(CompareMode::Strict);
            let equal = assert_json_matches_no_panic(&found[part], &expected[part], config);
            let difference = equal.err()?;
            Some(format!("{}, {part}: {difference}\n\n", case["name"]))
        });
        different.collect::<String>()
    });
    let compared = stream::iter(compared).buffered(AT_THE_SAME_TIME);
    let different: String = compared.collect().await;
    assert!(different.is_empty(), "{different}");
}

/// Plays one chat to its end.
async fn play(case: &Value) -> Value {
    let started = now() - SEEMS_EARLIER;
    let model = model_of(case).await;
    let folder = tempfile::tempdir().unwrap();
    let mut settings = case.clone();
    let agent = case.get("agent").cloned().unwrap_or(json!({}));
    let more = case["settings"].as_str().unwrap_or_default();
    settings["config"] = format!("{}agent: {agent}\n{more}", config_for(&model)).into();
    let prepared = Case::prepare(&settings, folder.path());
    let options = json!(["--sessions-only"]);
    let process = prepared.command(Some(&options), None).spawn().unwrap();
    let as_text = |path: &Path| path.to_str().unwrap().to_owned();
    let user = as_text(folder.path());
    let gateway = Gateway::of(folder, prepared.home.clone(), process);
    gateway.wait_for_the_start().await;
    let client = gateway.connect().await;
    let mut player = Player {
        prepared: &prepared,
        model: &model,
        gateway,
        client,
        chat: None,
        asked: Vec::new(),
        found: Vec::new(),
    };
    for step in case["do"].as_array().unwrap() {
        player.step(step).await;
    }
    player.gateway.send_signal(Signal::TERM);
    player.gateway.wait().await;
    let address = model.base_url().trim_start_matches("http://");
    let mut names = Names {
        started,
        numbers: [
            (r"\d+\.\ds elapsed", "SECONDS elapsed"),
            (r"uid:\d+", "uid:N"),
        ]
        .map(|(pattern, name)| (Regex::new(pattern).unwrap(), name)),
        texts: [
            (as_text(&prepared.home), "HERMES_HOME"),
            ("~/home".to_owned(), "HERMES_HOME"),
            (user, "USER_HOME"),
            (address.trim_end_matches("/v1").to_owned(), "ADDRESS"),
        ],
        kinds: [
            ("CHAT", r"local-[0-9a-f]{64}"),
            ("PART", r"\d{8}_\d{6}_[0-9a-f]{8}"),
            ("OWNER", r"[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}"),
            ("ID", r"\b[0-9a-f]{32}\b"),
        ]
        .map(|(kind, pattern)| (kind, Regex::new(pattern).unwrap(), HashMap::new())),
    };
    let requests = model.requests();
    // The other requests ask again for the whole answer at once, or for something else.
    let requests = requests.iter().filter(|request| request["stream"] == true);
    names.settle(json!({
        "steps": player.found,
        "rows": saved_rows(&prepared.home.join("state.db")),
        "requests": requests.map(chat_of).collect::<Vec<_>>(),
    }))
}

fn now() -> f64 {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    now.unwrap().as_secs_f64()
}

fn config_for(model: &Model) -> String {
    CONFIG.replace("http://127.0.0.1:9/v1", model.base_url())
}

/// The role and the text of each message of a request, and what it says about tools.
fn chat_of(request: &Value) -> Value {
    chat_in(request)
        .iter()
        .map(|message| {
            let text = message["content"].as_str().map(|text| {
                let length = text.chars().count();
                if length < 2000 {
                    return text.to_owned();
                }
                let start: String = text.chars().take(20).collect();
                format!("{start} and so on, {length} characters")
            });
            let of_tools = ["tool_calls", "tool_call_id"].into_iter();
            let of_tools =
                of_tools.filter_map(|name| Some((name.to_owned(), message.get(name)?.clone())));
            let of_tools: Map<_, _> = of_tools.collect();
            if of_tools.is_empty() {
                json!([message["role"], text])
            } else {
                json!([message["role"], text, of_tools])
            }
        })
        .collect()
}

/// The rows that a query finds. A value that is NULL is left out.
pub fn rows(file: &Connection, query: &str) -> Vec<Value> {
    let mut statement = file.prepare(query).unwrap();
    let names: Vec<String> = statement.column_names().map(str::to_owned).collect();
    let rows = statement.query_map([], |row| {
        let mut found = Map::new();
        for (index, name) in names.iter().enumerate() {
            let value = match row.get_ref(index)? {
                ValueRef::Null => continue,
                ValueRef::Blob(bytes) => json!({ "bytes": bytes }),
                ValueRef::Integer(number) => number.into(),
                ValueRef::Real(number) => number.into(),
                ValueRef::Text(text) => String::from_utf8_lossy(text).into(),
            };
            found.insert(name.clone(), value);
        }
        Ok(found.into())
    });
    rows.unwrap().map(Result::unwrap).collect()
}

/// The chats and the messages as they are in the file.
fn saved_rows(path: &Path) -> Value {
    let file = Connection::open(path).unwrap();
    let rows = |query| rows(&file, query);
    let mut chats = rows("SELECT * FROM sessions ORDER BY started_at, rowid");
    for chat in chats.iter_mut().filter_map(Value::as_object_mut) {
        // The other settings of the model are from another part.
        if let Some(config) = chat.remove("model_config") {
            let config: Value = serde_json::from_str(as_str(&config)).unwrap();
            if let Some(before) = config.get("_reset_from") {
                chat.insert("model_config".to_owned(), json!({"_reset_from": before}));
            }
        }
    }
    let mut saved =
        json!({"sessions": chats, "messages": rows("SELECT * FROM messages ORDER BY rowid")});
    let resets = rows("SELECT * FROM conversation_generations");
    if !resets.is_empty() {
        saved["conversation_generations"] = resets.into();
    }
    saved
}

/// Replaces what is different in each run. The names of chats and messages keep their order of appearance.
struct Names {
    started: f64,
    numbers: [(Regex, &'static str); 2],
    texts: [(String, &'static str); 4],
    kinds: [(&'static str, Regex, HashMap<String, String>); 4],
}

impl Names {
    fn settle(&mut self, value: Value) -> Value {
        match value {
            Value::Object(values) => {
                let mut values: Vec<_> = values.into_iter().collect();
                values.sort_by(|(one, _), (other, _)| one.cmp(other));
                // The saved answers leave out that a message has no thoughts. `agent/answers.json` has it.
                values.retain(|(name, value)| {
                    let is_no_thought = name == "reasoning" && value.is_null();
                    !OF_OTHER_PARTS.contains(&name.as_str()) && !is_no_thought
                });
                let settled = values
                    .into_iter()
                    .map(|(name, value)| (name, self.settle(value)));
                Value::Object(settled.collect())
            }
            Value::Array(items) => items.into_iter().map(|item| self.settle(item)).collect(),
            Value::Number(number) if number.is_f64() => {
                let is_now = |time: &f64| (self.started..=now() + 1.0).contains(time);
                match number.as_f64().filter(is_now) {
                    Some(_) => "now".into(),
                    None => number.into(),
                }
            }
            Value::String(text) => self.settle_text(text).into(),
            other => other,
        }
    }

    fn settle_text(&mut self, mut text: String) -> String {
        for (found, name) in &self.texts {
            text = text.replace(found, name);
        }
        for (pattern, name) in &self.numbers {
            text = pattern.replace_all(&text, *name).into_owned();
        }
        for (kind, pattern, known) in &mut self.kinds {
            let name = |found: &Captures<'_>| {
                let next = format!("{kind}{}", known.len() + 1);
                known.entry(found[0].to_owned()).or_insert(next).clone()
            };
            text = pattern.replace_all(&text, name).into_owned();
        }
        text
    }
}

struct Player<'a> {
    prepared: &'a Case<'a>,
    model: &'a Model,
    gateway: Gateway,
    client: Client,
    chat: Option<String>,
    /// What the gateway said to each question.
    asked: Vec<Value>,
    /// What the client saw in each step.
    found: Vec<Value>,
}

impl Player<'_> {
    async fn step(&mut self, step: &Value) {
        let (kind, value) = step.as_object().unwrap().iter().next().unwrap();
        match kind.as_str() {
            "create" => {
                let mut request = json!({"request_id": "1", "source": "cli"});
                for (name, value) in value.as_object().unwrap() {
                    request[name] = value.clone();
                }
                let answer = self.client.call("session.create", request).await;
                self.show(answer);
            }
            "resume" => {
                let chat = self.chat.as_deref().unwrap_or_default();
                let name = match value.as_str() {
                    None => chat,
                    Some("short") => &chat[..22],
                    Some("shorter") => &chat[..21],
                    Some(name) => name,
                };
                let request = json!({"session_id": name});
                let answer = self.client.call("session.resume", request).await;
                self.show(answer);
            }
            "ask" => {
                let answer = self.submit(step, value).await;
                let found = if answer["error"].is_null() {
                    self.end_of(&answer).await
                } else {
                    json!({"error": answer["error"]})
                };
                self.found.push(found);
            }
            "ask_both" => {
                let mut answers = Vec::new();
                for text in value.as_array().unwrap() {
                    answers.push(self.submit(step, text).await);
                }
                for answer in answers {
                    let end = self.end_of(&answer).await;
                    self.found.push(end);
                }
            }
            "ask_beside" => self.ask_beside(step, value).await,
            "stop" => self.ask_and_stop(step, value).await,
            "end_in" => {
                self.begin(step, value).await;
                let signal = match step["signal"].as_str() {
                    Some("SIGUSR1") => Signal::USR1,
                    _ => Signal::TERM,
                };
                self.gateway.send_signal(signal);
                let event = self.last_event().await;
                self.found.push(json!({"event": event}));
                self.start_after_the_end().await;
            }
            "reset" => {
                // The gateway does this a moment after the end of the turn.
                let request = json!({"session_id": self.chat});
                soon(async {
                    while self.count_messages(&request).await > 0 {
                        tokio::time::sleep(A_MOMENT).await;
                    }
                })
                .await;
            }
            "restart" => self.start_again().await,
            "settings" => {
                let (old, new) = (as_str(&value[0]), as_str(&value[1]));
                let config = config_for(self.model).replace(old, new);
                std::fs::write(self.prepared.home.join("config.yaml"), config).unwrap();
            }
            "profile" => {
                std::fs::write(self.prepared.home.join("active_profile"), as_str(value)).unwrap();
            }
            "sql" => self.change_the_file(step, as_str(value)),
            "receipt" => {
                let warning = self.warning_of(value.as_u64().unwrap()).await;
                self.found.push(warning);
            }
            "log" => {
                let line = self.line_of_the_log(as_str(value)).await;
                self.found.push(line.into());
            }
            other => panic!("unknown step: {other}"),
        }
    }

    /// Asks a question while the turn of another chat waits for the model.
    async fn ask_beside(&mut self, step: &Value, text: &Value) {
        let requests = self.model.requests().len() + 1;
        let request = json!({"request_id": "other", "source": "cli", "cwd": "/"});
        let other = self.client.call("session.create", request).await;
        let other = &other["result"]["session_id"];
        let request = json!({"session_id": other, "input_id": "1", "text": step["other"]});
        self.client.call("prompt.submit", request).await;
        soon(async {
            while self.model.requests().len() < requests {
                tokio::time::sleep(A_MOMENT).await;
            }
        })
        .await;
        let path = self.prepared.home.join("runtime/active_sessions.json");
        let leases: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let mut leases = leases["entries"].clone();
        for lease in leases.as_array_mut().unwrap() {
            lease["pid"] = (lease["pid"] == self.gateway.process.id()).into();
        }
        let mode = std::fs::metadata(&path).unwrap().mode() & 0o777;
        self.found
            .push(json!({"leases": leases, "mode": format!("{mode:o}")}));
        let answer = self.submit(step, text).await;
        let end = self.end_of(&answer).await;
        self.found.push(end);
    }

    /// Asks a question, and stops its turn.
    async fn ask_and_stop(&mut self, step: &Value, text: &Value) {
        let answer = self.begin(step, text).await;
        let request = json!({"session_id": self.chat});
        let now = self.client.call("session.resume", request).await;
        let turn = &now["result"]["execution_generation"];
        let request = json!({"session_id": self.chat, "execution_generation": turn});
        self.client.call("session.interrupt", request).await;
        self.show(now);
        let end = self.end_of(&answer).await;
        self.found.push(end);
    }

    /// The warning that the receipt of an older question has now.
    async fn warning_of(&mut self, question: u64) -> Value {
        let place = usize::try_from(question).unwrap() - 1;
        let admission = &self.asked[place]["result"]["admission_id"];
        let chat = self.chat.as_deref().unwrap_or_default();
        let receipt = self.client.receipt(chat, admission).await;
        receipt["result"]["storage_warning"].clone()
    }

    /// Changes the file as another program: now, or after some seconds, or when the log has a text.
    fn change_the_file(&self, step: &Value, statements: &str) {
        let chat = self.chat.as_deref().unwrap_or_default();
        let statements = statements.replace("CHAT", chat);
        let file = self.open_the_file();
        let is_later = ["in_seconds", "after_log"]
            .iter()
            .any(|name| step.get(name).is_some());
        if is_later {
            let pause = Duration::from_secs(step["in_seconds"].as_u64().unwrap_or(0));
            let after = step["after_log"].as_str().unwrap_or_default().to_owned();
            let log = self.log();
            // A thread of its own is on time, also while the other chats keep this one busy.
            spawn_blocking(move || {
                sleep(pause);
                let end = Instant::now() + PATIENCE;
                while !std::fs::read_to_string(&log).unwrap().contains(&after) {
                    assert!(Instant::now() < end, "the log does not say: {after}");
                    sleep(A_MOMENT);
                }
                file.execute_batch(&statements).unwrap();
            });
        } else {
            file.execute_batch(&statements).unwrap();
        }
    }

    /// The first line with this text, without its time. The gateway writes it a moment after the answer.
    async fn line_of_the_log(&self, text: &str) -> String {
        soon(async {
            loop {
                let log = std::fs::read_to_string(self.log()).unwrap();
                if let Some(line) = log.lines().find(|line| line.contains(text)) {
                    break line[24..].to_owned();
                }
                tokio::time::sleep(A_MOMENT).await;
            }
        })
        .await
    }

    fn log(&self) -> PathBuf {
        self.prepared.home.join("logs/agent.log")
    }

    fn open_the_file(&self) -> Connection {
        let file = Connection::open(self.prepared.home.join("state.db")).unwrap();
        file.busy_timeout(Duration::from_secs(20)).unwrap();
        // As in the Python of `gateway_oracle.py`: a chat can go away while the row of its turn stays.
        file.pragma_update(None, "foreign_keys", false).unwrap();
        file
    }

    /// Writes down what a client gets to show a chat, and stays in that chat.
    fn show(&mut self, mut answer: Value) {
        if !answer["error"].is_null() {
            return self.found.push(answer["error"].take());
        }
        let chat = &mut answer["result"];
        self.chat = Some(as_str(&chat["session_id"]).to_owned());
        let names = ["source", "model", "provider", "cwd", "started_at", "usage"];
        let mut info = part_of(&chat["info"], &names);
        remove_times(&mut info["usage"]);
        let mut found = json!({"info": info});
        for name in [
            "session_id",
            "message_count",
            "running",
            "revision",
            "execution_generation",
            "messages",
        ] {
            found[name] = chat[name].take();
        }
        self.found.push(found);
    }

    async fn submit(&mut self, step: &Value, text: &Value) -> Value {
        let id = (self.asked.len() + 1).to_string();
        let mut request = json!({"session_id": self.chat, "input_id": id, "text": text});
        for name in ["api_text", "finite"] {
            if let Some(value) = step.get(name) {
                request[name] = value.clone();
            }
        }
        let mut request = json!({"method": "prompt.submit", "params": request}).to_string();
        if step.get("escaped").is_some() {
            request = request.replace(r"\\u", r"\u");
        }
        let answer = self.client.call_raw(&request).await;
        self.asked.push(answer.clone());
        answer
    }

    /// Asks a question whose answer does not end by itself.
    async fn begin(&mut self, step: &Value, text: &Value) -> Value {
        let more = step["requests"].as_u64().unwrap_or(1);
        let requests = self.model.requests().len() + usize::try_from(more).unwrap();
        let answer = self.submit(step, text).await;
        soon(async {
            while self.model.requests().len() < requests {
                tokio::time::sleep(A_MOMENT).await;
            }
        })
        .await;
        if step.get("sees_text").is_some() {
            self.client.event_of_type("message.delta").await;
        }
        if let Some(text) = step["after_log"].as_str() {
            self.line_of_the_log(text).await;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        answer
    }

    async fn count_messages(&mut self, chat: &Value) -> u64 {
        let now = self.client.call("session.resume", chat.clone()).await;
        now["result"]["message_count"].as_u64().unwrap()
    }

    /// How a turn ends for its client.
    async fn last_event(&mut self) -> Value {
        let mut event = self.client.event_of_type("message.complete").await;
        let names = [
            "text",
            "outcome",
            "status",
            "usage",
            "failure_reason",
            "error_surface",
            "warning",
            "unsaved",
            "persisted_turn",
        ];
        event = part_of(&event, &names);
        event
            .as_object_mut()
            .unwrap()
            .retain(|_, value| !value.is_null());
        if let Some(usage) = event.get_mut("usage") {
            remove_times(usage);
        }
        event
    }

    /// How a turn ends for its client, and in its receipt.
    async fn end_of(&mut self, accepted: &Value) -> Value {
        let event = self.last_event().await;
        let chat = self.chat.clone().unwrap();
        let admission = &accepted["result"]["admission_id"];
        let receipt = self.client.receipt(&chat, admission).await;
        let names = [
            "final_response",
            "completed",
            "failed",
            "interrupted",
            "error",
            "failure_reason",
            "history_offset",
            "persisted_turn",
            "messages",
            "session_id",
            "_messages_are_turn_suffix",
        ];
        let mut result = part_of(&receipt["result"], &names);
        for name in ["storage_warning", "_turn_user_row"] {
            if let Some(value) = receipt["result"].get(name) {
                result[name] = value.clone();
            }
        }
        json!({
            "event": event,
            "outcome": receipt["outcome"],
            "execution_generation": receipt["execution_generation"],
            "result": result,
        })
    }

    async fn start_again(&mut self) {
        self.gateway.send_signal(Signal::TERM);
        self.start_after_the_end().await;
    }

    async fn start_after_the_end(&mut self) {
        self.gateway.wait().await;
        let options = json!(["--sessions-only"]);
        let process = self.prepared.command(Some(&options), None).spawn();
        self.gateway.process = process.unwrap();
        self.gateway.wait_for_the_start().await;
        self.client = self.gateway.connect().await;
    }
}

/// The time of an answer is different in each run.
fn remove_times(usage: &mut Value) {
    let usage = usage.as_object_mut().unwrap();
    usage.retain(|name, _| !["avg_latency_s", "avg_tps"].contains(&name.as_str()));
}

/// These values of an object. One that is not there is `null`.
fn part_of(value: &Value, names: &[&str]) -> Value {
    let part = names
        .iter()
        .map(|&name| (name.to_owned(), value[name].clone()));
    Value::Object(part.collect())
}
