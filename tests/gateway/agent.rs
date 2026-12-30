//! Plays chats whose model uses tools, also over a restart of the gateway. Compares all of it with Hermes v1.0.8: what
//! a client sees and gets, what the model gets, the rows in `state.db`, and the files. The steps are the same as in
//! `test-kit/agent_oracle.py`.

use std::{
    collections::HashMap,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

use assert_json_diff::{CompareMode, Config, assert_json_matches_no_panic};
use futures_util::{StreamExt, stream};
use regex::{Captures, Regex};
use rusqlite::Connection;
use rustix::process::Signal;
use serde_json::{Map, Value, json};

use crate::{
    chats::rows,
    hermes::as_str,
    kit::{self, A_MOMENT, Client, End, Gateway, Model, Reply, soon},
};

/// A command of a tool needs a processor too, and a turn has a limit for the answer of a person.
const AT_THE_SAME_TIME: usize = 8;

/// The script has the same list.
const NOT_SHOWN: [&str; 8] = [
    "thinking.delta",
    "session.usage",
    "session.info",
    "reaction",
    "gateway.ready",
    "sessions.changed",
    "platforms.changed",
    "projects.changed",
];
/// The script has the same list.
const OF_RESULT: [&str; 15] = [
    "final_response",
    "completed",
    "failed",
    "partial",
    "interrupted",
    "error",
    "failure_reason",
    "api_calls",
    "history_offset",
    "messages",
    "persisted_turn",
    "turn_exit_reason",
    "input_tokens",
    "output_tokens",
    "total_tokens",
];
/// The script has the same list.
const OF_PENDING: [&str; 9] = [
    "admission_id",
    "authority_epoch",
    "execution_generation",
    "input_id",
    "outcome",
    "ref",
    "sequence",
    "status",
    "text",
];
/// The script has the same list.
const TIMES: [&str; 14] = [
    "timestamp",
    "created_at",
    "deadline_at",
    "started_at",
    "remaining_s",
    "duration_s",
    "last_sequence",
    "sequence",
    "duration",
    "elapsed",
    "ts",
    "time",
    "avg_latency_s",
    "avg_tps",
];

/// The task: files and commands run only with a permission, clients and the model see the tools as in Hermes, and a stop
/// leaves no call without a result.
#[tokio::test]
async fn a_chat_with_tools_goes_as_in_hermes() {
    compare(|name| !name.contains("restart")).await;
}

/// The task: a chat with calls of tools goes on after a restart of the gateway.
#[tokio::test]
async fn a_chat_with_tools_goes_on_after_a_restart_as_in_hermes() {
    compare(|name| name.contains("restart")).await;
}

/// File tools forget per-turn state at `end_turn`, so a `write_file` in turn 2 on a file only read in turn 1
/// is refused just like Hermes v1.0.8 (`clear_file_ops_cache` in `agent/turn_finalizer.py`).
#[tokio::test]
async fn file_tools_forget_task_at_end_of_turn() {
    let case = json!({
        "name": "file tools forget task at end of turn",
        "files": {"work/a.txt": "one\n"},
        "replies": [
            {"text": null, "calls": [["read_file", "{\"path\": \"a.txt\"}"]]},
            {"text": "read it"},
            {"text": null, "calls": [["write_file", "{\"path\": \"a.txt\", \"content\": \"two\\n\"}"]]},
            {"text": "tried to write"},
        ],
        "do": [
            {"ask": "Read"},
            {"until_done": true},
            {"result": true},
            {"ask": "Write"},
            {"until_done": true},
            {"result": true},
        ],
    });
    let found = play(&case).await;
    assert_eq!(
        found["files"]["a.txt"], "one\n",
        "a.txt must not be overwritten"
    );
    let turn2_messages = found["answers"][1]["result"]["messages"]
        .as_array()
        .unwrap();
    let write_result = turn2_messages
        .iter()
        .find(|m| m.get("role").and_then(Value::as_str) == Some("tool"))
        .and_then(|m| m.get("content"))
        .and_then(Value::as_str)
        .unwrap();
    assert!(
        write_result.contains("Refusing to overwrite a.txt"),
        "expected Hermes overwrite refusal, got: {write_result}"
    );
}

/// The summary request at `max_turns` strips `"reasoning"` while keeping `"reasoning_content"`
/// (`_SUMMARY_FOREIGN_MESSAGE_KEYS` in `agent/chat_completion_helpers.py`).
#[tokio::test]
async fn summary_request_at_round_limit_omits_reasoning_field() {
    let case = json!({
        "name": "summary request omits reasoning",
        "config": {"agent": {"max_turns": 2}},
        "replies": [
            {
                "deltas": [
                    {"reasoning_content": "A."},
                    {"tool_calls": [{"index": 0, "id": "c0", "type": "function", "function": {"name": "terminal", "arguments": "{\"command\": \"echo 1\"}"}}]}
                ],
                "end": "tool_calls"
            },
            {
                "deltas": [
                    {"reasoning_content": "B."},
                    {"tool_calls": [{"index": 0, "id": "c1", "type": "function", "function": {"name": "terminal", "arguments": "{\"command\": \"echo 2\"}"}}]}
                ],
                "end": "tool_calls"
            },
            {"text": "Summary."},
        ],
        "do": [
            {"ask": "Go"},
            {"until_done": true},
            {"result": true},
        ],
    });
    let found = play(&case).await;
    let requests = found["requests"].as_array().unwrap();
    let summary_req = requests.last().unwrap();
    let messages = summary_req["messages"].as_array().unwrap();
    let assistants: Vec<_> = messages
        .iter()
        .filter(|m| m.get("role").and_then(Value::as_str) == Some("assistant"))
        .collect();
    assert!(
        !assistants.is_empty(),
        "expected assistant messages in summary request: {summary_req}"
    );
    for msg in assistants {
        assert!(
            msg.get("reasoning").is_none(),
            "summary request must omit 'reasoning': {msg}"
        );
        assert!(
            msg.get("reasoning_content").is_some(),
            "summary request must keep 'reasoning_content': {msg}"
        );
    }
}

/// A saved chat from `tui` or `gui` (which Hermes maps to platform `desktop`) keeps its platform after a
/// gateway restart and does not inject a "different interface: cli" surface-switch note; sending an explicit
/// `surface: "cli"` on a `tui`/`desktop` chat injects the Hermes surface-switch note.
#[tokio::test]
async fn tui_and_gui_chats_keep_their_platform_after_restart() {
    for (created_source, platform) in [("tui", "tui"), ("gui", "desktop")] {
        let case = json!({
            "name": format!("{created_source} restart"),
            "replies": [{"text": "first"}, {"text": "second"}, {"text": "third"}],
        });
        let folder = tempfile::Builder::new()
            .prefix("chat-")
            .rand_bytes(8)
            .tempdir_in("/tmp")
            .unwrap();
        let places = Places::prepare(&case, &folder.path().canonicalize().unwrap());
        let replies = case["replies"].as_array().unwrap().iter();
        let model = Model::start(replies.map(|reply| places.reply(reply))).await;
        model.go_on();
        let config = config_of(&case, &model);
        std::fs::write(places.home.join("config.yaml"), with_spaces(&config)).unwrap();
        let mut gateway = Gateway::of(
            folder,
            places.home.clone(),
            places.command().spawn().unwrap(),
        );
        gateway.wait_for_the_start().await;
        let mut client = gateway.connect().await;
        let made = client
            .call(
                "session.create",
                json!({"request_id": "1", "source": "cli", "cwd": places.work}),
            )
            .await;
        let chat = as_str(&made["result"]["session_id"]).to_owned();
        let _ = client
            .call(
                "prompt.submit",
                json!({"session_id": chat, "input_id": "1", "text": "One?"}),
            )
            .await;
        loop {
            let event = client.event().await;
            if event["type"] == "message.complete" {
                break;
            }
        }
        gateway.send_signal(Signal::INT);
        gateway.wait().await;
        // Rewrite the saved session row and deduplicated system prompt as Hermes v1.0.8 writes them:
        // `created_source = "gui"` has `Platform: desktop` in `system_prompts`.
        {
            let db = Connection::open(places.home.join("state.db")).unwrap();
            db.execute(
                "UPDATE sessions SET created_source = ?1 WHERE id = ?2",
                [created_source, &chat],
            )
            .unwrap();
            db.execute(
                "UPDATE system_prompts SET prompt = REPLACE(prompt, 'Platform: cli', 'Platform: ' || ?1)",
                [platform],
            )
            .unwrap();
        }
        gateway.process = places.command().spawn().unwrap();
        gateway.wait_for_the_start().await;
        let mut client = gateway.connect().await;
        let _ = client
            .call("session.resume", json!({"session_id": chat}))
            .await;
        let _ = client
            .call(
                "prompt.submit",
                json!({"session_id": chat, "input_id": "2", "text": "Two?"}),
            )
            .await;
        loop {
            let event = client.event().await;
            if event["type"] == "message.complete" {
                break;
            }
        }
        let requests = model.requests();
        let second_user = requests.last().unwrap()["messages"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["content"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(
            second_user, "Two?",
            "{created_source}->{platform}: unexpected surface-switch note: {second_user}"
        );
        let _ = client
            .call(
                "prompt.submit",
                json!({"session_id": chat, "input_id": "3", "text": "Three?", "surface": "cli"}),
            )
            .await;
        loop {
            let event = client.event().await;
            if event["type"] == "message.complete" {
                break;
            }
        }
        gateway.send_signal(Signal::INT);
        gateway.wait().await;
        let requests = model.requests();
        let third_user = requests.last().unwrap()["messages"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["content"]
            .as_str()
            .unwrap();
        assert!(
            third_user.contains("different interface: cli"),
            "{created_source}->{platform}: expected cli surface-switch note, got: {third_user}"
        );
    }
}

/// Refusing replayed reasoning emits `agent.print` without `status.update` (`_vlines` in `agent/turn_recovery.py`).
#[tokio::test]
async fn refused_reasoning_emits_agent_print_without_status_update() {
    let case = json!({
        "name": "refused reasoning emits agent.print only",
        "replies": [
            {
                "deltas": [
                    {"reasoning_content": "Think."},
                    {"tool_calls": [{"index": 0, "id": "c0", "type": "function", "function": {"name": "terminal", "arguments": "{\"command\": \"echo 1\"}"}}]}
                ],
                "end": "tool_calls"
            },
            {"status": 400, "message": "messages.2.reasoning: Extra inputs are not permitted", "headers": {}},
            {"text": "Recovered."},
        ],
        "do": [
            {"ask": "Go"},
            {"until_done": true},
            {"result": true},
        ],
    });
    let found = play(&case).await;
    let events = found["events"].as_array().unwrap();
    let has_print = events.iter().any(|e| {
        e[0] == "agent.print"
            && e[1]["text"]
                .as_str()
                .is_some_and(|t| t.contains("rejected replayed"))
    });
    let has_status = events.iter().any(|e| {
        e[0] == "status.update"
            && e[1]["text"]
                .as_str()
                .is_some_and(|t| t.contains("rejected replayed"))
    });
    assert!(
        has_print,
        "expected agent.print for rejected replayed reasoning"
    );
    assert!(
        !has_status,
        "must not emit status.update for rejected replayed reasoning"
    );
}

async fn compare(is_wanted: impl Fn(&str) -> bool) {
    let read = |text| -> Vec<Value> { serde_json::from_str(text).unwrap() };
    let cases = read(include_str!("agent/cases.json"));
    let answers = read(include_str!("agent/answers.json"));
    let names = |list: &[Value]| -> Vec<_> { list.iter().map(|one| one["name"].clone()).collect() };
    assert_eq!(names(&cases), names(&answers));
    let wanted = cases.iter().zip(&answers);
    let wanted: Vec<_> = wanted
        .filter(|(case, _)| is_wanted(as_str(&case["name"])))
        .collect();
    assert_ne!(wanted.len(), 0);
    let compared = wanted.into_iter().map(async |(case, expected)| {
        let found = play(case).await;
        let expected = without_compression(expected.clone());
        let config = Config::new(CompareMode::Strict);
        let difference = assert_json_matches_no_panic(&found, &expected, config).err();
        difference.map_or_else(String::new, |difference| {
            format!("{}: {difference}\n\n", case["name"])
        })
    });
    let compared = stream::iter(compared).buffer_unordered(AT_THE_SAME_TIME);
    let different: String = compared.collect().await;
    assert!(different.is_empty(), "{different}");
}

/// ferrmes does not compress a chat, so `/context` does not say when it will (ferrmes-9ac.16).
fn without_compression(expected: Value) -> Value {
    match expected {
        Value::String(text) => {
            let lines = text.split_inclusive('\n');
            let lines = lines.filter(|line| !line.starts_with("Auto-compresses at: "));
            lines.collect::<String>().into()
        }
        Value::Array(items) => items.into_iter().map(without_compression).collect(),
        Value::Object(values) => {
            let values = values.into_iter();
            Value::Object(
                values
                    .map(|(name, value)| (name, without_compression(value)))
                    .collect(),
            )
        }
        other => other,
    }
}

/// Plays one chat to its end.
async fn play(case: &Value) -> Value {
    // Hermes cuts some texts with a path in them, so the script has a folder of this length too.
    let mut folder = tempfile::Builder::new();
    let folder = folder.prefix("chat-").rand_bytes(8);
    let folder = folder.tempdir_in("/tmp").unwrap();
    let places = Places::prepare(case, &folder.path().canonicalize().unwrap());
    let replies = case["replies"].as_array().unwrap().iter();
    let model = Model::start(replies.map(|reply| places.reply(reply))).await;
    model.go_on();
    let config = config_of(case, &model);
    std::fs::write(places.home.join("config.yaml"), with_spaces(&config)).unwrap();
    let process = places.command().spawn().unwrap();
    let gateway = Gateway::of(folder, places.home.clone(), process);
    gateway.wait_for_the_start().await;
    let mut player = Player {
        client: gateway.connect().await,
        places: &places,
        gateway,
        chat: String::new(),
        admission: Value::Null,
        prompt: Value::Null,
        lost: Value::Null,
        events: Vec::new(),
        answers: Vec::new(),
    };
    player.open(case).await;
    for (number, step) in case["do"].as_array().unwrap().iter().enumerate() {
        player.step(number, step).await;
    }
    let config = case.get("shows_config").map(|_| {
        let config = std::fs::read_to_string(places.home.join("config.yaml"));
        config.unwrap()
    });
    let found = json!({
        "name": case["name"],
        "events": player.events,
        "answers": player.answers,
        "requests": without_repeats(&model.requests()),
        "rows": places.rows(case.get("shows_queue").is_some()),
        "config": config,
        "files": places.files(),
    });
    Cleaner::new(&places, &model).clean("", found)
}

fn config_of(case: &Value, model: &Model) -> Value {
    let mut config = json!({
        "model": {"provider": "custom", "default": "fake", "base_url": model.base_url(), "context_length": 200_000},
        "platform_toolsets": {"cli": ["file", "terminal_tools"]},
        "auxiliary": {"title_generation": {"enabled": false}},
        "gateway": {"multiplex_profiles": false},
    });
    for (name, value) in case["config"].as_object().into_iter().flatten() {
        config[name] = value.clone();
    }
    config
}

/// JSON as Python writes it. Hermes saves a file in this form, and ferrmes keeps the form of the person.
fn with_spaces(value: &Value) -> String {
    let all = |items: Vec<String>| items.join(", ");
    match value {
        Value::Object(values) => {
            let values = values.iter();
            let values =
                values.map(|(name, value)| format!("{}: {}", json!(name), with_spaces(value)));
            format!("{{{}}}", all(values.collect()))
        }
        Value::Array(items) => format!("[{}]", all(items.iter().map(with_spaces).collect())),
        other => other.to_string(),
    }
}

/// The folders of one case.
struct Places {
    folder: PathBuf,
    user: PathBuf,
    home: PathBuf,
    work: PathBuf,
}

impl Places {
    fn prepare(case: &Value, folder: &Path) -> Self {
        let places = Self {
            folder: folder.to_owned(),
            user: folder.join("user"),
            home: folder.join("home"),
            work: folder.join("work"),
        };
        for path in [&places.user, &places.home, &places.work] {
            std::fs::create_dir(path).unwrap();
        }
        std::fs::set_permissions(&places.home, PermissionsExt::from_mode(0o700)).unwrap();
        for (name, text) in case["files"].as_object().into_iter().flatten() {
            let path = folder.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, as_str(text)).unwrap();
        }
        places
    }

    fn reply(&self, reply: &Value) -> Reply {
        if let Some(status) = reply["status"].as_u64() {
            let status = reqwest::StatusCode::from_u16(u16::try_from(status).unwrap()).unwrap();
            let message = reply["message"].as_str().unwrap_or("error");
            let body = json!({"error": {"message": message}}).to_string();
            return Reply::Raw(status, body, End::With(None));
        }
        if let Some(deltas) = reply["deltas"].as_array() {
            let end = match &reply["end"] {
                Value::Null => None,
                end if end == "length" => Some("length"),
                end if end == "tool_calls" => Some("tool_calls"),
                end if end == "stop" => Some("stop"),
                end => panic!("the script has no end {end}"),
            };
            return Reply::Deltas(deltas.clone(), End::With(end));
        }
        let calls = reply["calls"].as_array().into_iter().flatten();
        Reply::Calls {
            text: reply["text"].as_str().unwrap_or_default().to_owned(),
            calls: calls
                .map(|call| {
                    let arguments = as_str(&call[1])
                        .replace("HOME/", &format!("{}/", self.home.display()))
                        .replace("USER/", &format!("{}/", self.user.display()));
                    (as_str(&call[0]).to_owned(), arguments)
                })
                .collect(),
        }
    }

    fn command(&self) -> Command {
        let mut command = kit::command(&self.home);
        command
            .env("HOME", &self.user)
            .env("TMPDIR", &self.user)
            .env("PATH", "/usr/bin:/bin")
            .env("LANG", "C.UTF-8")
            // A zone that no computer of a test has by itself.
            .env("TZ", "Asia/Tokyo")
            .env("OPENAI_API_KEY", "no-key")
            .current_dir(&self.user);
        command
    }

    fn rows(&self, with_queue: bool) -> Value {
        let file = Connection::open(self.home.join("state.db")).unwrap();
        let chat =
            "SELECT message_count, tool_call_count, api_call_count, end_reason FROM sessions";
        let mut messages = rows(&file, "SELECT * FROM messages ORDER BY id");
        let values = messages.iter_mut().filter_map(Value::as_object_mut);
        for value in values.flat_map(Map::values_mut) {
            if let Some(bytes) = value.get("bytes").and_then(Value::as_array) {
                *value = format!("<{} bytes>", bytes.len()).into();
            }
        }
        let mut found = json!({"chat": rows(&file, chat)[0], "messages": messages});
        if with_queue {
            found["queue"] = rows(&file, "SELECT * FROM session_admissions ORDER BY seq").into();
        }
        found
    }

    /// The files in the folder of the chat.
    fn files(&self) -> Value {
        let mut found = Map::new();
        let mut folders = vec![self.work.clone()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.is_file() {
                    let name = path.strip_prefix(&self.work).unwrap().to_str().unwrap();
                    let text = std::fs::read(&path).unwrap();
                    let text = String::from_utf8_lossy(&text).into_owned();
                    found.insert(name.to_owned(), text.into());
                }
            }
        }
        found.into()
    }
}

struct Player<'a> {
    places: &'a Places,
    gateway: Gateway,
    client: Client,
    chat: String,
    /// The name of the last question.
    admission: Value,
    /// The last question of a tool.
    prompt: Value,
    /// The last turn that a kill ended.
    lost: Value,
    events: Vec<Value>,
    answers: Vec<Value>,
}

impl Player<'_> {
    async fn open(&mut self, case: &Value) {
        let mut request = json!({"request_id": "1", "source": "cli", "cwd": self.places.work});
        for (name, value) in case["create"].as_object().into_iter().flatten() {
            request[name] = value.clone();
        }
        let made = self.call("session.create", request).await;
        self.chat = as_str(&made["session_id"]).to_owned();
    }

    async fn step(&mut self, number: usize, step: &Value) {
        let (kind, value) = step.as_object().unwrap().iter().next().unwrap();
        let answer = match kind.as_str() {
            "ask" => {
                let mut request = json!({"session_id": self.chat, "input_id": number.to_string()});
                match value {
                    Value::Object(options) => {
                        let options = options.clone();
                        request.as_object_mut().unwrap().extend(options);
                    }
                    text => request["text"] = text.clone(),
                }
                let mut answer = self.call("prompt.submit", request).await;
                self.admission = answer["admission_id"].take();
                return;
            }
            "wait_for" => return self.wait_for(as_str(value)).await,
            "wait_for_file" => {
                let path = self.places.work.join(as_str(value));
                return soon(async {
                    while !path.exists() {
                        tokio::time::sleep(A_MOMENT).await;
                    }
                })
                .await;
            }
            "until_done" => return self.wait_for_the_end().await,
            "result" => {
                let mut receipt = self.client.receipt(&self.chat, &self.admission).await;
                let result = receipt["result"].as_object_mut().unwrap();
                result.retain(|name, _| OF_RESULT.contains(&name.as_str()));
                json!({"outcome": receipt["outcome"], "result": receipt["result"]})
            }
            "resume" | "come_back" => self.look().await,
            "waiting" => self.waiting().await,
            "discard" => self.discard(value).await,
            "close" => return self.close(value).await,
            "respond" => {
                let mut request = json!({
                    "session_id": self.chat,
                    "prompt_id": self.prompt["prompt_id"],
                    "execution_generation": self.prompt["execution_generation"],
                });
                let changes = value.as_object().unwrap().clone();
                request.as_object_mut().unwrap().extend(changes);
                self.call("approval.respond", request).await
            }
            "slash" => {
                let request = json!({"session_id": self.chat, "command": value});
                self.call("slash.exec", request).await
            }
            "call" => {
                let mut request = value[1].clone();
                for value in request.as_object_mut().unwrap().values_mut() {
                    if *value == "CHAT" {
                        *value = self.chat.clone().into();
                    }
                }
                self.call(as_str(&value[0]), request).await
            }
            "interrupt" => {
                let now = self.resume().await;
                let turn = &now["execution_generation"];
                let request = json!({"session_id": self.chat, "execution_generation": turn});
                self.call("session.interrupt", request).await;
                return;
            }
            "edit" => {
                let path = self.places.home.join("config.yaml");
                let text = std::fs::read_to_string(&path).unwrap();
                let [old, new] = [&value[0], &value[1]].map(as_str);
                assert!(text.contains(old), "{old} is not in {text}");
                return std::fs::write(path, text.replace(old, new)).unwrap();
            }
            "leave" => {
                let next = self.gateway.connect().await;
                return std::mem::replace(&mut self.client, next).close().await;
            }
            "restart" => self.restart(as_str(value)).await,
            other => panic!("unknown step: {other}"),
        };
        self.answers.push(answer);
    }

    /// Discards the turn that a kill ended. `changes` replace fields of the request.
    async fn discard(&mut self, changes: &Value) -> Value {
        let now = self.waiting().await;
        let pending = now["pending"].as_array().unwrap().iter();
        for turn in pending.filter(|turn| turn["status"] == "unknown") {
            self.lost = json!({
                "session_id": self.chat,
                "admission_id": turn["admission_id"],
                "execution_generation": turn["execution_generation"],
            });
        }
        let mut request = self.lost.clone();
        let changes = changes.as_object().unwrap().clone();
        request.as_object_mut().unwrap().extend(changes);
        self.call("prompt.resolve_unknown", request).await
    }

    async fn close(&mut self, reason: &Value) {
        let now = self.resume().await;
        let request = json!({
            "session_id": self.chat,
            "subscription_id": now["subscription_id"],
            "end_reason": reason,
        });
        self.call("session.detach", request).await;
        soon(async {
            while self.places.rows(false)["chat"]["end_reason"] != *reason {
                tokio::time::sleep(A_MOMENT).await;
            }
        })
        .await;
    }

    async fn restart(&mut self, signal: &str) -> Value {
        self.gateway.send_signal(match signal {
            "INT" => Signal::INT,
            "KILL" => Signal::KILL,
            other => panic!("no signal of a case: {other}"),
        });
        self.gateway.wait().await;
        self.gateway.process = self.places.command().spawn().unwrap();
        self.gateway.wait_for_the_start().await;
        self.client = self.gateway.connect().await;
        self.look().await
    }

    /// Sends a request and returns its result, or an object with the error.
    async fn call(&mut self, method: &str, params: Value) -> Value {
        let mut answer = self.client.call(method, params).await;
        while self.client.waiting_events() > 0 {
            self.see_next().await;
        }
        match answer.get("error") {
            Some(error) => json!({ "error": error }),
            None => answer["result"].take(),
        }
    }

    async fn resume(&mut self) -> Value {
        let request = json!({"session_id": self.chat});
        self.call("session.resume", request).await
    }

    /// What a client gets to show the chat.
    async fn look(&mut self) -> Value {
        let now = self.resume().await;
        let names = ["messages", "prompts", "running", "error"];
        let shown = names.map(|name| (name.to_owned(), now[name].clone()));
        Value::Object(Map::from_iter(shown))
    }

    /// What waits for its turn, and what a kill left.
    async fn waiting(&mut self) -> Value {
        let now = self.resume().await;
        let pending = now["pending"].as_array().unwrap().iter();
        let pending: Value = pending
            .map(|one| {
                let shown = OF_PENDING.map(|name| (name.to_owned(), one[name].clone()));
                Value::Object(Map::from_iter(shown))
            })
            .collect();
        json!({"execution_generation": now["execution_generation"], "pending": pending})
    }

    async fn wait_for(&mut self, kind: &str) {
        while self.see_next().await != kind {}
    }

    async fn wait_for_the_end(&mut self) {
        self.wait_for("message.complete").await;
        loop {
            let now = self.resume().await;
            if now["running"] == false && now["pending"] == json!([]) {
                return;
            }
            tokio::time::sleep(A_MOMENT).await;
        }
    }

    /// Writes down the next event and returns its type.
    async fn see_next(&mut self) -> String {
        let mut event = self.client.event().await;
        assert!(!event.is_null(), "the gateway closed the connection");
        let kind = as_str(&event["type"]).to_owned();
        let payload = event["payload"].take();
        if kind == "approval.request" {
            self.prompt = payload.clone();
        }
        if !NOT_SHOWN.contains(&kind.as_str()) {
            self.events.push(json!([kind, payload]));
        }
        kind
    }
}

/// The requests to the model. A part that is the same as in the request before is not there again.
fn without_repeats(requests: &[Value]) -> Value {
    let nothing = json!({"messages": []});
    let before = std::iter::once(&nothing).chain(requests);
    let shown = requests.iter().zip(before).map(|(request, before)| {
        let mut new = request.as_object().unwrap().clone();
        for name in ["model", "stream", "stream_options", "tools"] {
            if request.get(name) == before.get(name) {
                new.remove(name);
            }
        }
        if let Some(tools) = new.get_mut("tools") {
            let names = tools.as_array().unwrap().iter();
            *tools = names.map(|tool| tool["function"]["name"].clone()).collect();
        }
        let [old, all] =
            [before, request].map(|request| request["messages"].as_array().unwrap().iter());
        let count = old.zip(all).take_while(|(old, new)| old == new).count();
        if count > 0 {
            let first = format!("<the first {count} messages of the request before>");
            let messages = new["messages"].as_array_mut().unwrap();
            messages.splice(..count, [first.into()]);
        }
        Value::Object(new)
    });
    shown.collect()
}

/// Puts words in the place of what changes with each run or tells about the computer. The script does the same.
struct Cleaner {
    texts: [(String, &'static str); 5],
    names: Regex,
    known: HashMap<String, String>,
    patterns: [(Regex, &'static str); 5],
}

impl Cleaner {
    fn new(places: &Places, model: &Model) -> Self {
        let as_text = |path: &Path| path.to_str().unwrap().to_owned();
        let pattern = |pattern: &str| Regex::new(pattern).unwrap();
        Self {
            texts: [
                (as_text(&places.work), "WORK"),
                (as_text(&places.home), "HOME"),
                (as_text(&places.user), "USER"),
                (as_text(&places.folder), "FOLDER"),
                (model.base_url().to_owned(), "MODEL"),
            ],
            names: pattern(
                r"\b(?:[0-9a-f]{64}|[0-9a-f]{32}|[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}|\d{8}_\d{6}_[0-9a-f]{6,8})\b",
            ),
            known: HashMap::new(),
            patterns: [
                (pattern(r"after \d+(?:\.\d+)?s"), "after <time>s"),
                (
                    pattern(r"Conversation started: \w+, \w+ \d+, \d+"),
                    "Conversation started: <day>",
                ),
                (
                    pattern(r#"("(?:duration|duration_s|duration_seconds)": )[\d.]+"#),
                    "$1<time>",
                ),
                (
                    pattern(r"(?m)^(?:Python toolchain: |Host: |You are running inside ).*\n+"),
                    "",
                ),
                (
                    pattern(r"(?m)^(. (?:System prompt|Rules|Free space) +)~ .*$"),
                    "$1<count>",
                ),
            ],
        }
    }

    fn clean(&mut self, name: &str, value: Value) -> Value {
        match value {
            Value::Number(_) if TIMES.contains(&name) => "<time>".into(),
            Value::Object(mut values) => {
                // These lines tell about the computer, and `session.context_breakdown` counts them.
                let is_of_computer = ["system_prompt", "rules"].map(Value::from);
                let is_counted = |id: &Value| is_of_computer.contains(id);
                if values.get("id").is_some_and(is_counted) {
                    values.insert("tokens".to_owned(), "<count>".into());
                }
                if let Some(total) = values.get_mut("estimated_total")
                    && *total != 0
                {
                    *total = "<count>".into();
                }
                let mut values: Vec<_> = values.into_iter().collect();
                values.sort_by(|(one, _), (other, _)| one.cmp(other));
                let values = values.into_iter().map(|(name, value)| {
                    let value = self.clean(&name, value);
                    (name, value)
                });
                Value::Object(values.collect())
            }
            Value::Array(items) => items.into_iter().map(|item| self.clean("", item)).collect(),
            Value::String(mut text) => {
                for (found, word) in &self.texts {
                    text = text.replace(found, word);
                }
                let known = &mut self.known;
                let named = self.names.replace_all(&text, |found: &Captures<'_>| {
                    let next = format!("<name {}>", known.len());
                    known.entry(found[0].to_owned()).or_insert(next).clone()
                });
                let mut text = named.into_owned();
                for (pattern, word) in &self.patterns {
                    text = pattern.replace_all(&text, *word).into_owned();
                }
                text.into()
            }
            other => other,
        }
    }
}
