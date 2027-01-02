//! Conversations in a chat app, as the whole gateway of Hermes v1.0.8 had them. A script in `test-kit/` recorded them with
//! stand-ins for the servers of the app, and each app has the same stand-ins here.

use std::{
    collections::BTreeSet, fs, path::Path, process::Command, sync::LazyLock, time::Duration,
};

use axum::http::StatusCode;
use futures_util::{StreamExt as _, stream};
use regex::{Captures, Regex};
use rusqlite::Connection;
use rustix::process::Signal;
use serde_json::{Value, json};
use tokio::time::{sleep, timeout};

use crate::{
    brand_oracle, chats,
    kit::{A_MOMENT, End, Gateway, Model, Reply, chat_in, command, warnings},
};

/// The parts of the log that the saved answers have, beside the part of the app.
pub const PARTS: [&str; 4] = [
    "gateway.run",
    "gateway.platforms.base",
    "gateway.platform_registry",
    "gateway.run_platform_reconcile",
];
/// What is missing shows in the comparison.
pub const PATIENCE: Duration = Duration::from_secs(20);
/// A step that shows nothing is over after this time: an agent looks at its mailbox each second.
const A_LONG_PAUSE: Duration = Duration::from_millis(2500);
const A_PAUSE: Duration = Duration::from_millis(250);
/// The agent connects again half a minute after it lost a server, and looks for new settings as often.
const A_LONG_TIME: Duration = Duration::from_secs(90);
/// It stands in the saved answers for a question that the model server refused.
pub const REFUSED: &str = "breaks";

/// What a talk with `shows_rows` compares of `state.db`. `email_talks_oracle.py` reads it too, and says what is not in it.
const ROWS: &str = include_str!("hermes/rows_of_a_talk.json");

/// Stand-ins for the servers of a chat app.
pub trait Servers: Sized {
    /// The name of the app in the settings and in the log.
    const APP: &'static str;
    /// What the saved answers call the messages to a person.
    const SENT: &'static str;
    /// The parts of the log that only this app has, beside the one with its name.
    const LOGGERS: &'static [&'static str] = &[];

    /// Starts them for a talk. `folder` is the home folder of the user.
    async fn start(case: &Value, folder: &Path) -> Self;

    /// The variables in `.env` of an agent that uses them.
    fn variables(&self) -> Value;

    /// More of `config.yaml`.
    fn config(&self) -> String {
        String::new()
    }

    /// The name that the saved talks have for the address of these servers, and the address.
    fn address(&self) -> Option<(&'static str, String)> {
        None
    }

    /// The variables that only the process of the agent has.
    fn environment(&self) -> Vec<(&'static str, String)> {
        Vec::new()
    }

    /// Does the part of a step that is theirs: a message comes, or a server goes away.
    async fn act(&self, step: &Value);

    /// What the persons got.
    fn sent(&self) -> Vec<Value>;

    fn sent_count(&self) -> usize;

    /// What else the saved answers of this app have.
    fn more(&self, _case: &Value) -> Value {
        json!({})
    }

    /// The text without what is different in each run and only these servers know.
    fn clean(&self, text: String) -> String {
        text
    }
}

/// Puts these variables in place of the ones with the same name.
pub fn replace(variables: &mut Value, others: &Value) {
    for (name, value) in others.as_object().into_iter().flatten() {
        variables[name] = value.clone();
    }
}

/// The text of `.env`. A variable that is null is not there.
pub fn env_file(variables: &Value) -> String {
    let variables = variables.as_object().unwrap().iter();
    let variables = variables.filter_map(|(name, value)| Some((name, value.as_str()?)));
    let lines: Vec<_> = variables
        .map(|(name, value)| format!("{name}={value}\n"))
        .collect();
    lines.concat()
}

fn texts(value: &Value) -> Vec<&str> {
    let texts = value.as_array().into_iter().flatten();
    texts.map(|text| text.as_str().unwrap()).collect()
}

pub struct Talk<S> {
    case: Value,
    pub servers: S,
    variables: Value,
    pub model: Model,
    command: Command,
    pub gateway: Gateway,
}

impl<S: Servers> Talk<S> {
    /// What the model says to each question that Hermes sent to it.
    fn replies(case: &Value, folder: &str) -> Vec<Reply> {
        let steps = case["expected"].as_array().unwrap().iter();
        let asked = steps.flat_map(|step| step["model"].as_array().unwrap());
        let mut with_result = BTreeSet::new();
        let reply = |asked: &Value| {
            let text = asked[1].as_str().unwrap();
            if text == REFUSED {
                let page = "<html><title>Error response</title></html>".to_owned();
                return Reply::Raw(StatusCode::BAD_REQUEST, page, End::Closed);
            }
            let answers = case["answers"].as_object().into_iter().flatten();
            let mut answers = answers.filter(|(end, _)| text.ends_with(*end));
            let answer = answers
                .next()
                .map_or(&json!("Fine"), |(_, answer)| answer)
                .clone();
            let whole = |text: &Value| text.as_str().unwrap().replace("HOME", folder);
            let mut waits = ["holds", "grows"]
                .iter()
                .flat_map(|kind| texts(&case[*kind]));
            if waits.any(|end| text.ends_with(end)) {
                return Reply::Held(vec![whole(&answer)]);
            }
            if let Some(status) = answer["refused"].as_u64() {
                let status = u16::try_from(status).unwrap();
                let status = StatusCode::from_u16(status).unwrap();
                return Reply::Refused(status, "The key is wrong");
            }
            let calls = answer["calls"].as_array();
            let Some(calls) = calls.filter(|_| with_result.insert(text.to_owned())) else {
                let answer = answer.get("then").unwrap_or(&answer);
                return Reply::Calls {
                    text: whole(answer),
                    calls: Vec::new(),
                };
            };
            let says = answer.get("says").map(whole);
            let calls = calls.iter().map(|call| {
                let arguments = call[1].to_string().replace("HOME", folder);
                (call[0].as_str().unwrap().to_owned(), arguments)
            });
            Reply::Calls {
                text: says.unwrap_or_default(),
                calls: calls.collect(),
            }
        };
        asked.map(reply).collect()
    }

    pub async fn start(case: &Value) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().join("home");
        fs::create_dir(&home).unwrap();
        let servers = S::start(case, folder.path()).await;
        let case = match servers.address() {
            Some((name, address)) => {
                serde_json::from_str(&case.to_string().replace(name, &address)).unwrap()
            }
            None => case.clone(),
        };
        let model = Model::start(Self::replies(&case, folder.path().to_str().unwrap())).await;
        let config = format!(
            "model: {{default: small, provider: custom, base_url: '{}', api_key: test-key, context_length: 200000}}\n\
             auxiliary: {{title_generation: {{enabled: false}}}}\n{}{}",
            model.base_url(),
            case["config"].as_str().unwrap_or_default(),
            servers.config()
        );
        fs::write(home.join("config.yaml"), config).unwrap();
        for (name, content) in case["files"].as_object().into_iter().flatten() {
            let content = base16ct::lower::decode_vec(content.as_str().unwrap()).unwrap();
            let path = folder.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        let mut variables = servers.variables();
        replace(&mut variables, &case["env"]);
        fs::write(home.join(".env"), env_file(&variables)).unwrap();
        let mut command = command(&home);
        command
            .env("HERMES_GATEWAY_LOCK_DIR", folder.path().join("locks"))
            .envs(servers.environment());
        let gateway = Gateway::of(folder, home, command.spawn().unwrap());
        let is_on = case["log_of_start"].as_str();
        let is_on = is_on.map_or_else(|| format!("✓ {} connected", S::APP), str::to_owned);
        gateway.wait_for_the_log(&is_on).await;
        Self {
            case,
            servers,
            variables,
            model,
            command,
            gateway,
        }
    }

    /// The text without what is different in each run.
    pub fn clean(&self, text: &str) -> String {
        static RANDOM: LazyLock<Regex> = LazyLock::new(|| {
            let ids = "(?P<id>(?:hermes-|doc_|img_|image_|audio_|video_))[0-9a-f]{12}";
            let hash = "(?P<hash>native-inputs/)[0-9a-f]{64}";
            let port = r"(?P<port>(?:127\.0\.0\.1|localhost):)\d+";
            let code = "(?P<code>pairing code: `?|approve [a-z]+ )[A-Z2-9]{8}";
            let sender = "(?P<sender>sender h:)[0-9a-f]{10}";
            Regex::new(&format!("{ids}|{hash}|{port}|{code}|{sender}")).unwrap()
        });
        let folder = self.gateway.home().parent().unwrap();
        let text = text.replace(folder.to_str().unwrap(), "HOME");
        let text = self.servers.clean(text);
        let same = |found: &Captures<'_>| {
            let (zeros, port, code) = (|count| "0".repeat(count), "PORT".into(), "CODE".into());
            let kinds = [
                ("id", zeros(12)),
                ("hash", zeros(64)),
                ("sender", zeros(10)),
                ("port", port),
                ("code", code),
            ];
            let mut kinds = kinds.into_iter();
            kinds
                .find_map(|(kind, now)| Some(format!("{}{now}", found.name(kind)?.as_str())))
                .unwrap()
        };
        RANDOM.replace_all(&text, same).into_owned()
    }

    /// The same for each text in a value.
    fn clean_all(&self, value: &mut Value) {
        match value {
            Value::String(text) => *text = self.clean(text),
            Value::Array(values) => values.iter_mut().for_each(|value| self.clean_all(value)),
            Value::Object(values) => values
                .iter_mut()
                .for_each(|(_, value)| self.clean_all(value)),
            _ => {}
        }
    }

    pub fn sent(&self) -> Vec<Value> {
        let mut sent = self.servers.sent();
        for message in &mut sent {
            self.clean_all(message);
        }
        sent
    }

    /// How many messages the model got each time, and the last one of the person.
    pub fn asked(&self) -> Vec<Value> {
        let requests = self.model.requests();
        let asked = requests.iter().map(|request| {
            let chat = chat_in(request);
            let mut persons = chat
                .iter()
                .rev()
                .filter(|message| message["role"] == "user");
            let last = persons.next().unwrap()["content"].as_str().unwrap();
            json!([chat.len(), self.clean(last)])
        });
        asked.collect()
    }

    /// What `state.db` has of this talk. Each random name gets a number.
    pub fn rows(&self) -> Value {
        static RANDOM: LazyLock<Regex> = LazyLock::new(|| {
            let time = r"(?P<time>\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?)";
            let chat = r"\d{8}_\d{6}_[0-9a-f]{8}";
            let other = r"[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}|[0-9a-f]{64}|[0-9a-f]{32}";
            Regex::new(&format!(r"{time}|\b(?:{chat}|{other})\b")).unwrap()
        });
        let file = Connection::open(self.gateway.home().join("state.db")).unwrap();
        let mut rows: Value = serde_json::from_str(ROWS).unwrap();
        for query in rows.as_object_mut().unwrap().values_mut() {
            let text = query.as_str().unwrap();
            // ferrmes makes the table of the answers with its first answer.
            let found = file.prepare(text).map(|_| chats::rows(&file, text));
            *query = found.unwrap_or_default().into();
        }
        self.clean_all(&mut rows);
        let mut known = Vec::new();
        let text = rows.to_string();
        let text = RANDOM.replace_all(&text, |found: &Captures<'_>| {
            if found.name("time").is_some() {
                return "TIME".to_owned();
            }
            let name = found[0].to_owned();
            let place = known.iter().position(|one| *one == name);
            let place = place.unwrap_or_else(|| {
                known.push(name);
                known.len() - 1
            });
            format!("RANDOM{}", place + 1)
        });
        serde_json::from_str(&text).unwrap()
    }

    pub async fn act(&mut self, step: &Value) {
        let path = self.gateway.home().join("logs/gateway.log");
        let log = || fs::read_to_string(&path).unwrap();
        let before = log().len();
        self.servers.act(step).await;
        if step.get("model").is_some() {
            self.model.go_on();
        } else if step.get("env").is_some() {
            replace(&mut self.variables, &step["env"]);
            fs::write(self.gateway.home().join(".env"), env_file(&self.variables)).unwrap();
        } else if step.get("stop").is_some() {
            self.gateway.send_signal(Signal::TERM);
            self.gateway.wait().await;
        } else if step.get("start").is_some() {
            self.gateway.process = self.command.spawn().unwrap();
        }
        if let Some(text) = step["until"].as_str() {
            let is_there = async {
                while !log()[before..].contains(text) {
                    sleep(A_MOMENT).await;
                }
            };
            timeout(A_LONG_TIME, is_there).await.ok();
        }
    }

    /// Does the steps, and says what is not as in Hermes.
    async fn run(mut self) -> Option<String> {
        let (mut told, mut asked) = (0, 0);
        let case = self.case.clone();
        let steps = case["steps"].as_array().unwrap().clone();
        let mut found = Vec::new();
        for (step, wanted) in steps.iter().zip(case["expected"].as_array().unwrap()) {
            self.act(step).await;
            let count = |name: &str| wanted[name].as_array().unwrap().len();
            let (sent, questions) = (count(S::SENT), count("model"));
            let done = timeout(PATIENCE, async {
                while self.servers.sent_count() < told + sent
                    || self.model.requests().len() < asked + questions
                {
                    sleep(A_MOMENT).await;
                }
            });
            done.await.ok();
            sleep(if sent == 0 { A_LONG_PAUSE } else { A_PAUSE }).await;
            let (says, gets) = (self.sent(), self.asked());
            found.push(json!({S::SENT: says[told..], "model": gets[asked..]}));
            (told, asked) = (says.len(), gets.len());
        }
        let rows = &self.case["rows"];
        // The last row can come a moment after the message to the person.
        timeout(PATIENCE, async {
            while !rows.is_null() && self.rows() != *rows {
                sleep(A_PAUSE).await;
            }
        })
        .await
        .ok();
        let state = &self.gateway.state()["platforms"][S::APP];
        let state = ["state", "error_code", "error_message"].map(|name| {
            let text = state[name].as_str();
            text.map(|text| self.clean(text))
        });
        let requests = self.model.requests();
        let hint = requests.first().and_then(|request| {
            let instructions = request["messages"][0]["content"].as_str().unwrap();
            let mut lines = instructions.lines();
            lines.find(|line| line.starts_with("You are communicating via"))
        });
        let adapter = format!("hermes_plugins.platforms__{}.adapter", S::APP);
        let log = warnings(
            self.gateway.home(),
            &[&PARTS[..], S::LOGGERS, &[&adapter]].concat(),
        );
        let log = log.iter().filter(|line| !line.contains("Shutdown context"));
        let log: Vec<_> = log.map(|line| self.clean(line)).collect();
        let mut found = json!({"expected": found, "log": log, "state": state, "hint": hint});
        if !rows.is_null() {
            found["rows"] = self.rows();
        }
        let mut more = self.servers.more(&case);
        self.clean_all(&mut more);
        replace(&mut found, &more);
        let mut wanted = case;
        for (place, step) in steps.iter().enumerate() {
            for talk in [&mut found, &mut wanted] {
                in_any_order(&mut talk["expected"][place][S::SENT], step);
            }
        }
        difference(&wanted, found)
    }
}

/// What is not as in the saved answers of Hermes. `found` has only the parts of `case` to compare.
pub fn difference(case: &Value, mut found: Value) -> Option<String> {
    let mut wanted = case.clone();
    let name = wanted["name"].take();
    let given = wanted.as_object_mut().unwrap();
    given.retain(|name, _| found.get(name).is_some());
    let found_parts = found.as_object_mut().unwrap();
    found_parts.retain(|name, _| given.contains_key(name));
    let differs = assert_json_diff::assert_json_matches_no_panic(
        &found,
        &wanted,
        assert_json_diff::Config::new(assert_json_diff::CompareMode::Strict),
    );
    differs.err().map(|text| format!("{name}:\n{text}"))
}

/// Puts messages in one order when the time decides which of them is first.
fn in_any_order(sent: &mut Value, step: &Value) {
    let sent = sent.as_array_mut().unwrap();
    if step["at_once"] == true {
        // Two things end: each message and sign belongs to one of them.
        sent.sort_by_key(|own| {
            let place = ["message_id", "reply_to"].map(|name| own[name].as_str());
            place.into_iter().flatten().next().map(str::to_owned)
        });
    } else if step.get("open").is_some() {
        sent.sort_by_key(|own| own["op"].to_string());
    }
}

/// Has each saved talk with ferrmes, and compares.
pub async fn go_as_with_hermes<S: Servers>(saved: &str, count: usize) {
    let cases = brand_oracle::apply_json(serde_json::from_str(saved).unwrap());
    let cases = cases.as_array().unwrap();
    assert_eq!(cases.len(), count);
    compare::<S>(cases).await;
}

/// Compares the talks with an open difference, and nothing about them is excused.
pub async fn have_no_open_difference<S: Servers>(saved: &str) {
    let mut cases = brand_oracle::apply_json(serde_json::from_str(saved).unwrap());
    let cases = cases.as_array_mut().unwrap();
    cases.retain_mut(|case| {
        let steps = case["steps"].as_array_mut().unwrap().iter_mut();
        let open = steps.filter_map(|step| step.as_object_mut().unwrap().shift_remove("open"));
        open.count() > 0
    });
    assert_ne!(cases.len(), 0);
    compare::<S>(cases).await;
}

async fn compare<S: Servers>(cases: &[Value]) {
    let differences: Vec<_> = stream::iter(cases)
        .map(|case| async { Talk::<S>::start(case).await.run().await })
        .buffer_unordered(12)
        .filter_map(async |difference| difference)
        .collect()
        .await;
    assert!(differences.is_empty(), "{}", differences.join("\n\n"));
}
