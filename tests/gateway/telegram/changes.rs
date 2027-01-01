//! What a running gateway does when the settings of Telegram change, compared with the answers of Hermes v1.0.8 in
//! `hermes/platform_changes.json`. `test-kit/platform_changes_oracle.py` made them and explains the steps.

use std::{fs, path::Path, sync::Arc, time::Duration};

use axum::http::StatusCode;
use rusqlite::Connection;
use rustix::process::Signal;
use serde_json::{Map, Value, json};
use tokio::{
    sync::Semaphore,
    task::{JoinHandle, JoinSet},
    time::timeout,
};

use super::{BotApi, OWNER, command, requests, start};
use crate::kit::{A_MOMENT, Gateway, Model, PATIENCE, Reply, chat_in};

/// More programs at once make a small computer so slow that a connection misses its time.
const AT_THE_SAME_TIME: usize = 8;
/// The gateway looks at its files for the first time a moment after its start, and names a change that it finds then in
/// another way. The script that made the answers waits as long.
const FIRST_LOOK: Duration = Duration::from_secs(3);
/// The lines about the bot as a whole.
const LOGGERS: [&str; 4] = [
    "gateway.run",
    "gateway.run_platform_reconcile",
    "gateway.config",
    "gateway.platforms._shared",
];
/// The calls that do not depend on the time.
const CALLS: [&str; 4] = ["getMe", "sendMessage", "editMessageText", SIGN];
/// The line that ferrmes does not have: the count of the runs of a chat.
const OTHER_LINE: &str = "Invalidated run generation for ";
/// The call for a sign on a message.
const SIGN: &str = "setMessageReaction";
/// Hermes knows a token by its form, and the one of the cases is too short for it.
const TOKEN: [&str; 2] = ["token `123456:made-up-token`", "token `123456:***`"];

/// What happened since a step began: the lines of the log, the calls of the Bot API and the state of Telegram.
#[derive(Debug, Default, PartialEq)]
struct News {
    log: Vec<String>,
    calls: Vec<[String; 2]>,
    state: Value,
}

struct Run {
    name: String,
    api: BotApi,
    model: Model,
    gateway: Arc<Gateway>,
    /// How many lines and calls belong to the steps before this one.
    past: (usize, usize),
    /// The same numbers one step earlier.
    before: (usize, usize),
    state: Value,
    written: String,
    /// How many turns got an answer because a step said so.
    answered: usize,
    /// Whether the watcher or a question finds a change does not count.
    has_either_finder: bool,
    later: Option<JoinHandle<Value>>,
}

impl Run {
    async fn start(case: &Value) -> Self {
        let steps = case["steps"].as_array().unwrap().iter();
        // The model goes on with each of these turns when a step says so.
        let held = steps.filter(|step| {
            ["answers", "answers once"]
                .map(Value::from)
                .contains(&step["model"])
        });
        let held = held.map(|_| Reply::Held(vec!["Done".to_owned()]));
        let done = (0..9).map(|_| Reply::Text(&["Done"]));
        let titles = (0..9).map(|_| Reply::Calls {
            text: "Done".to_owned(),
            calls: Vec::new(),
        });
        let model = Model::start_for_streams(held.chain(done), titles).await;
        let api = BotApi::start().await;
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().join("home");
        fs::create_dir(&home).unwrap();
        *api.log.lock().unwrap() = home.join("logs/gateway.log");
        save(&home, &model, &api, &json!({"config": ""}));
        save(&home, &model, &api, case);
        api.holds(&case["held"]);
        api.refuses(&case["refused"]);
        let mut process = command(&home);
        for (name, value) in case["variables"].as_object().into_iter().flatten() {
            process.env(name, value.as_str().unwrap());
        }
        for option in case["options"].as_array().into_iter().flatten() {
            process.arg(option.as_str().unwrap());
        }
        let process = process.spawn().unwrap();
        let mut run = Self {
            name: case["name"].as_str().unwrap().to_owned(),
            api,
            model,
            gateway: Arc::new(Gateway::of(folder, home, process)),
            past: (0, 0),
            before: (0, 0),
            state: json!({}),
            written: String::new(),
            answered: 0,
            has_either_finder: case["finder"] == "either",
            later: None,
        };
        for step in case["during_the_start"].as_array().into_iter().flatten() {
            run.step(step).await;
        }
        run.gateway.wait_for_the_start().await;
        tokio::time::sleep(FIRST_LOOK).await;
        run
    }

    fn home(&self) -> &Path {
        self.gateway.home()
    }

    fn log(&self) -> Vec<String> {
        let log = fs::read_to_string(self.home().join("logs/gateway.log")).unwrap_or_default();
        let lines = log.lines().filter_map(line_about_the_bot);
        lines.map(|line| self.without_the_finder(line)).collect()
    }

    fn without_the_finder(&self, line: String) -> String {
        if self.has_either_finder {
            line.replace("reconcile (watcher)", "reconcile (control-socket)")
        } else {
            line
        }
    }

    fn calls(&self) -> Vec<[String; 2]> {
        let script = self.api.script.lock().unwrap();
        let calls = script.calls.iter();
        calls
            .filter(|(method, _)| CALLS.contains(&&**method))
            .map(|(method, fields)| [method.clone(), plain(&told(method, fields))])
            .collect()
    }

    fn news(&self) -> News {
        let state = fs::read(self.home().join("gateway_state.json")).unwrap_or_default();
        let state: Value = serde_json::from_slice(&state).unwrap_or_default();
        let mut shown = Map::new();
        for name in [
            "state",
            "error_code",
            "error_message",
            "needs_attention",
            "retrying_since",
        ] {
            if let Some(value) = state["platforms"]["telegram"].get(name) {
                let is_a_time = name == "retrying_since" && !value.is_null();
                let value = if is_a_time {
                    "TIME".into()
                } else {
                    value.clone()
                };
                shown.insert(name.to_owned(), value);
            }
        }
        News {
            log: self.log().split_off(self.past.0),
            calls: self.calls().split_off(self.past.1),
            state: shown.into(),
        }
    }

    async fn wait(&self, what: &str, is_there: impl Fn(&Self) -> bool) {
        let found = timeout(PATIENCE, async {
            while !is_there(self) {
                tokio::time::sleep(A_MOMENT).await;
            }
        });
        assert!(
            found.await.is_ok(),
            "{}: no {what}\n{}",
            self.name,
            self.whole_log()
        );
    }

    fn whole_log(&self) -> String {
        fs::read_to_string(self.home().join("logs/gateway.log")).unwrap_or_default()
    }

    /// Does one step, and gives what the control socket said.
    async fn step(&mut self, step: &Value) -> Option<Value> {
        save(self.home(), &self.model, &self.api, step);
        let (kind, value) = step.as_object().unwrap().iter().next().unwrap();
        let text = value.as_str().unwrap_or_default();
        match &**kind {
            "ask" => {
                let request =
                    json!({"protocol": 1, "verb": "reconcile-platforms", "params": value});
                let gateway = Arc::clone(&self.gateway);
                let asked = tokio::spawn(async move { gateway.control(&request).await });
                if step["later"] == true {
                    self.later = Some(asked);
                } else {
                    return Some(asked.await.unwrap());
                }
            }
            "answer" => return Some(self.later.take().unwrap().await.unwrap()),
            "refuse" => self.api.refuses(value),
            "hold" => self.api.holds(value),
            "write" => {
                text.clone_into(&mut self.written);
                self.api.write(OWNER, text);
            }
            "model" if text == "works" => {
                let has_turn = |run: &Self| {
                    let requests = run.model.requests();
                    let turns = requests.iter().filter(|request| request["stream"] == true);
                    turns.count() > run.answered
                };
                self.wait("turn", has_turn).await;
            }
            "model" if text.starts_with("answers") => {
                self.answered += 1;
                self.model.go_on();
            }
            "config" | "whole_config" | "env" | "model" => {}
            // Hermes says in its log when the last message arrived. In ferrmes, the message is in the file then.
            "log" if text.ends_with(" chars)") => {
                self.wait("waiting message", |run| run.has_a_row_for(&run.written))
                    .await;
            }
            "log" => {
                let text = in_ferrmes(text);
                let from = self.before.0;
                let has_line =
                    |run: &Self| run.log()[from..].iter().any(|line| line.contains(&text));
                // These lines have other loggers.
                let is_elsewhere = |run: &Self| run.whole_log().contains(&text);
                self.wait(&text, |run| has_line(run) || is_elsewhere(run))
                    .await;
            }
            "call" => {
                let from = self.before.1;
                let is_called = |run: &Self| run.calls()[from..].iter().any(|call| call[0] == text);
                self.wait(text, is_called).await;
            }
            "says" => {
                let from = self.before.1;
                let is_said = |run: &Self| {
                    run.calls()[from..]
                        .iter()
                        .any(|call| call[1].contains(text))
                };
                self.wait(text, is_said).await;
            }
            kind => panic!("{kind} is no step"),
        }
        None
    }

    fn has_a_row_for(&self, text: &str) -> bool {
        let db = Connection::open(self.home().join("state.db")).unwrap();
        let part = format!("%\"{text}\"%");
        db.query_row(
            "SELECT COUNT(*) FROM session_admissions WHERE payload_json LIKE ?1",
            [part],
            |row| row.get::<_, i64>(0),
        )
        .is_ok_and(|rows| rows > 0)
    }

    /// Waits for what Hermes did in this step. ferrmes does the same in the same order, and nothing else. What comes
    /// later is in the news of the next step.
    async fn compare(&mut self, number: usize, said: Option<Value>, expected: &Value) {
        let place = format!("{}, answer {number}", self.name);
        let user = self.home().parent().unwrap().to_str().unwrap().to_owned();
        let said = said.map(|said| plain_answer(&said).replace(&user, "USER"));
        let wanted = expected.get("said").map(plain_answer);
        assert_eq!(said, wanted, "{place}\n{}", self.whole_log());
        if let Some(state) = expected.get("state") {
            self.state = state.clone();
            if let Some(Value::String(text)) = self.state.get_mut("error_message") {
                *text = text.replace(TOKEN[0], TOKEN[1]);
            }
        }
        let lines = expected["log"].as_array().into_iter().flatten();
        let lines = lines.map(|line| plain(line.as_str().unwrap()).replace(TOKEN[0], TOKEN[1]));
        let lines = lines.map(|line| self.without_the_finder(line));
        let is_in_both = |line: &String| !line.contains(OTHER_LINE);
        let calls = expected["calls"].as_array().into_iter().flatten();
        let calls = calls.map(|call| {
            let text = in_ferrmes(call[1].as_str().unwrap());
            [call[0].as_str().unwrap().to_owned(), plain(&text)]
        });
        let mut wanted = News {
            log: lines.filter(is_in_both).collect(),
            calls: calls.collect(),
            state: self.state.clone(),
        };
        in_one_order(&mut wanted.calls);
        let is_complete = timeout(PATIENCE, async {
            loop {
                let mut news = self.news();
                news.log.truncate(wanted.log.len());
                news.calls.truncate(wanted.calls.len());
                // Nothing takes back a line or a call.
                let is_possible = wanted.log.starts_with(&news.log)
                    && news.calls.iter().all(|call| wanted.calls.contains(call));
                in_one_order(&mut news.calls);
                if !is_possible || news == wanted {
                    return is_possible;
                }
                tokio::time::sleep(A_MOMENT).await;
            }
        });
        if is_complete.await != Ok(true) {
            assert_eq!(self.news(), wanted, "{place}\n{}", self.whole_log());
        }
        self.before = self.past;
        self.past.0 += wanted.log.len();
        self.past.1 += wanted.calls.len();
    }

    /// Ends the gateway. Nothing came after the last step but the end of the bot.
    async fn end(self) {
        self.model.go_on();
        let (past, name) = (self.past, self.name.clone());
        self.gateway.send_signal(rustix::process::Signal::TERM);
        let is_there = |run: &Self| run.whole_log().contains("Gateway stopped");
        self.wait("end", is_there).await;
        let rest = self.log().split_off(past.0);
        let ends = ["INFO gateway.run: ✓ telegram disconnected (TIME)"];
        assert!(rest.is_empty() || rest == ends, "{name}: {rest:#?}");
        assert_eq!(
            self.calls().split_off(past.1),
            <[[String; 2]; 0]>::default(),
            "{name}"
        );
    }
}

impl BotApi {
    fn holds(&self, method: &Value) {
        let method = method.as_str().map(|method| {
            assert_eq!(method, "getMe");
            "getMe"
        });
        self.script.lock().unwrap().held = method;
    }

    fn refuses(&self, refused: &Value) {
        self.refuse(refused.as_array().map(|refused| {
            assert_eq!(refused[0], "getMe");
            let status = refused[1].as_u64().unwrap().try_into().unwrap();
            ("getMe", StatusCode::from_u16(status).unwrap())
        }));
    }
}

/// Writes the files of a step in one go, as a program that saves settings does.
fn save(home: &Path, model: &Model, api: &BotApi, step: &Value) {
    for (kind, name) in [
        ("config", "config.yaml"),
        ("whole_config", "config.yaml"),
        ("env", ".env"),
    ] {
        let Some(text) = step.get(kind) else {
            continue;
        };
        let mut text = text.as_str().unwrap().to_owned();
        if kind == "config" {
            text = format!(
                "model:\n  provider: custom\n  base_url: {}\n  default: small\n  api_key: secret-1\nplatforms:\n  \
                 telegram:\n    extra:\n      base_url: {}\n{text}",
                model.base_url(),
                api.base_url
            );
        }
        let new = home.join("new");
        fs::write(&new, text).unwrap();
        fs::rename(new, home.join(name)).unwrap();
    }
}

fn told(method: &str, fields: &Value) -> String {
    match method {
        "getMe" => fields["token"].as_str().unwrap().to_owned(),
        SIGN => {
            let signs = fields["reaction"].as_str().unwrap_or("[]");
            let signs: Vec<Value> = serde_json::from_str(signs).unwrap();
            let signs = signs.iter().map(|sign| sign["emoji"].as_str().unwrap());
            signs.collect()
        }
        _ => fields["text"].as_str().unwrap().replace('\\', ""),
    }
}

/// Hermes ends the work on one message while it begins with the next one, so the signs on two messages that come after
/// each other have no order.
fn in_one_order(calls: &mut [[String; 2]]) {
    let signs = calls.chunk_by_mut(|[one, _], [next, _]| one == SIGN && next == SIGN);
    signs.for_each(<[_]>::sort);
}

/// A line of the log without its time, if the saved answers have such lines.
fn line_about_the_bot(line: &str) -> Option<String> {
    let (level, rest) = line.get(24..)?.split_once(' ')?;
    let rest = match rest.strip_prefix('[') {
        Some(rest) => rest.split_once("] ")?.1,
        None => rest,
    };
    let (logger, text) = rest.split_once(": ")?;
    let is_about_it = LOGGERS.contains(&logger)
        && (text.to_lowercase().contains("telegram") || logger.contains("reconcile"));
    is_about_it.then(|| plain(&format!("{level} {logger}: {text}")))
}

/// A text without what is different in each run: times, the hash of a person, and the address in the text of a new
/// chat. The text of a mistake in YAML is that of the library.
fn plain(text: &str) -> String {
    let text = match text.split_once("until it is fixed: ") {
        Some((_, mistake)) => text.replace(mistake, class_of(mistake)),
        None => text.to_owned(),
    };
    // What a turn says of itself has its own tests.
    let of_a_turn = ["inbound message: ", "response ready: "];
    let text = match text.split_once("platform=telegram") {
        Some((start, _)) if of_a_turn.iter().any(|name| start.ends_with(name)) => start.to_owned(),
        _ => text,
    };
    // ferrmes gives no tips.
    let lines = text.lines().filter(|line| !line.starts_with("✦ Tip: "));
    let lines = lines.map(|line| {
        let name = "◆ Endpoint: ";
        if line.starts_with(name) {
            return name.to_owned();
        }
        let words = line.split(' ').map(|word| {
            let mut changes = ["time=", "user=h:", "chat=h:"].into_iter();
            match changes.find(|start| word.starts_with(start)) {
                Some(start) => start,
                None if is_a_time(word) => "(TIME)",
                None => word,
            }
        });
        words.collect::<Vec<_>>().join(" ")
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// As in `(0.01s)`.
fn is_a_time(word: &str) -> bool {
    let time = word
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix("s)"));
    time.is_some_and(|time| time.parse::<f64>().is_ok())
}

fn class_of(mistake: &str) -> &str {
    mistake.split(':').next().unwrap()
}

fn in_ferrmes(text: &str) -> String {
    text.replace("Hermes", "ferrmes")
}

/// An answer of the control socket. Its keys have an order that a client can see.
fn plain_answer(answer: &Value) -> String {
    let mut answer = answer.clone();
    if let Some(Value::String(error)) = answer.pointer_mut("/result/error") {
        *error = error.replace(
            "`hermes gateway run`, or `hermes gateway install` to run it as a service",
            "`ferrmes gateway run`",
        );
        if let Some((start, mistake)) = error.split_once(" platforms (") {
            *error = format!("{start}: {}", class_of(mistake));
        }
    }
    answer.to_string()
}

async fn play(case: Value) {
    let mut run = Run::start(&case).await;
    let answers = case["answers"].as_array().unwrap();
    run.compare(0, None, &answers[0]).await;
    let steps = case["steps"].as_array().unwrap();
    assert_eq!(answers.len(), steps.len() + 1);
    for (number, (step, answer)) in steps.iter().zip(&answers[1..]).enumerate() {
        let said = run.step(step).await;
        run.compare(number + 1, said, answer).await;
    }
    run.end().await;
}

/// The task: "ferrmes starts or stops that chat app as Hermes v1.0.8 does in `run_platform_reconcile.py`".
#[tokio::test]
async fn the_bot_follows_its_settings_as_in_hermes() {
    let cases = include_str!("../hermes/platform_changes.json");
    let cases: Vec<Value> = serde_json::from_str(cases).unwrap();
    let places = Arc::new(Semaphore::new(AT_THE_SAME_TIME));
    let mut runs = JoinSet::new();
    for case in cases {
        let places = Arc::clone(&places);
        runs.spawn(async move {
            let _place = places.acquire().await.unwrap();
            play(case).await;
        });
    }
    let mut failures = 0;
    while let Some(end) = runs.join_next().await {
        failures += usize::from(end.is_err());
    }
    assert_eq!(failures, 0, "the messages above name the cases");
}

/// The task: "ferrmes starts or stops that chat app as Hermes v1.0.8 does". `_start_connect_pending` of Hermes looks for a
/// stop of the gateway first, so a bot that went down for a new token does not connect again then.
#[tokio::test]
async fn a_gateway_that_stops_does_not_connect_the_bot_again() {
    let model = Model::start([Reply::Held(vec!["Done".to_owned()])]).await;
    let api = BotApi::start().await;
    let mut gateway = start(&model, &api, "agent:\n  restart_drain_timeout: 60\n").await;
    api.write(OWNER, "Hi");
    requests(&model, 1).await;
    let another =
        format!("TELEGRAM_BOT_TOKEN=123456:another-token\nTELEGRAM_ALLOWED_USERS={OWNER}\n");
    fs::write(gateway.home().join(".env"), another).unwrap();
    let request = json!({"verb": "reconcile-platforms"});
    let stop = async {
        gateway
            .wait_for_the_log("waits for 1 in-flight turn(s)")
            .await;
        gateway.send_signal(Signal::TERM);
        gateway.wait_for_the_log("✓ telegram disconnected").await;
        model.go_on();
    };
    tokio::join!(gateway.control(&request), stop);
    gateway.wait().await;
    assert_eq!(
        gateway.state()["platforms"]["telegram"]["state"],
        "disabled"
    );
    let log = fs::read_to_string(gateway.home().join("logs/gateway.log")).unwrap();
    assert_eq!(log.matches("Connecting to telegram...").count(), 1, "{log}");
}

/// As in the case "a command waits and the turn has no time": Hermes ends the work of the connection, and with it the
/// task that takes the first command that waits (`cancel_background_tasks`). So no turn answers this command later.
#[tokio::test]
async fn the_first_command_that_waits_is_lost_when_the_bot_connects_again() {
    let held = Reply::Held(vec!["Done".to_owned()]);
    let model = Model::start([held, Reply::Text(&["Done"])]).await;
    let api = BotApi::start().await;
    let settings = "display:\n  busy_input_mode: queue\n";
    let gateway = start(&model, &api, settings).await;
    api.write(OWNER, "Hi");
    requests(&model, 1).await;
    api.write(OWNER, "/nosuch");
    api.says("Queued for the next turn").await;
    let env = format!(
        "TELEGRAM_BOT_TOKEN={}\nTELEGRAM_ALLOWED_USERS={OWNER}\nTELEGRAM_REPLY_TO_MODE=all\n",
        super::TOKEN
    );
    fs::write(gateway.home().join(".env"), env).unwrap();
    let request = json!({"verb": "reconcile-platforms"});
    gateway.control(&request).await;
    gateway.wait_for_the_log("✓ telegram disconnected").await;
    model.go_on();
    api.write(OWNER, "Again");
    requests(&model, 2).await;
    let chat = chat_in(&model.requests()[1]);
    assert_eq!(chat.last().unwrap()["content"], "Again", "{chat:#?}");
}
