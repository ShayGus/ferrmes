//! Programs talk with the API server. `test-kit/api_talks_oracle.py` recorded the talks with the whole gateway of Hermes
//! v1.0.8 and explains their steps.

use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    fs,
    os::unix::fs::PermissionsExt as _,
    panic::AssertUnwindSafe,
    path::{Path, PathBuf},
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread::available_parallelism,
    time::{Duration, Instant},
};

use assert_json_diff::{CompareMode, Config, assert_json_matches_no_panic};
use axum::{
    Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse as _, Response},
    routing::post,
};
use futures_util::{FutureExt as _, StreamExt as _, stream};
use regex::{Captures, Regex};
use rusqlite::{Connection, types::ValueRef};
use rustix::process::Signal;
use serde_json::{Map, Value, json};
use tokio::{
    net::TcpListener,
    sync::{mpsc, watch},
    task::JoinHandle,
    time::{sleep, timeout},
};

use ferrmes_types::Json;

use crate::{
    brand_oracle,
    kit::{A_MOMENT, Gateway, LAST_LINE, PATIENCE, command},
    port,
};

const KEY: &str = "a-key-for-the-tests-0123456789abcdef";
/// The heads that say nothing about the answer.
const DULL: [&str; 5] = [
    "date",
    "server",
    "content-length",
    "connection",
    "transfer-encoding",
];
/// The heads of each answer that is no stream.
const SECURE: [(&str, &str); 7] = [
    (
        "content-security-policy",
        "default-src 'none'; frame-ancestors 'none'",
    ),
    (
        "permissions-policy",
        "camera=(), microphone=(), geolocation=()",
    ),
    ("referrer-policy", "no-referrer"),
    (
        "strict-transport-security",
        "max-age=31536000; includeSubDomains",
    ),
    ("x-content-type-options", "nosniff"),
    ("x-frame-options", "DENY"),
    ("x-xss-protection", "0"),
];
/// Hermes writes its own words for a refused request of the model into the log, and ferrmes other ones. It counts the
/// requests that got no answer, which ferrmes does not do yet. The other lines are about its own parts in Python.
const NOT_COMPARED: [&str; 14] = [
    "WARNING agent.relay_runtime: ",
    "WARNING gateway.session_authority: ",
    "Interrupted provider wait counted as stale ",
    "ERROR asyncio: ",
    "hermes_cli.plugins: Hook '",
    "Shutdown context",
    "Streaming failed before delivery",
    "API call failed (attempt ",
    "Non-retryable client error",
    "Retrying API call in ",
    "gateway.lifecycle_ledger: ",
    "hermes_state_lockowners: ",
    "in-process writer mutex unavailable",
    "Wedged-turn stack dump",
];
/// So long nothing more happens before the next step.
const A_PAUSE: Duration = Duration::from_millis(250);

/// The value behind a path, or null.
fn at(answer: &Value, path: &str) -> Value {
    let found = path.split('.').try_fold(answer, |value, name| match value {
        Value::Array(values) => values.get(name.parse::<usize>().ok()?),
        value => value.get(name),
    });
    found.cloned().unwrap_or_default()
}

/// The same for the whole answer: the status and the heads stand beside the body.
fn part_of(answer: &Value, path: &str) -> Value {
    let is_outside = path == "status" || path.starts_with("heads.");
    at(if is_outside { answer } else { &answer["body"] }, path)
}

fn text_of(content: &Value) -> String {
    let text = content.as_str().map(str::to_owned);
    text.unwrap_or_else(|| content.to_string())
}

/// The stand-in for the model server.
struct Brain {
    case: Value,
    folder: String,
    /// The answers that go one after the other.
    lists: Mutex<HashMap<String, VecDeque<Value>>>,
    asked: Mutex<Vec<Value>>,
    /// How often the model ended the answers that it held.
    freed: watch::Sender<usize>,
    /// How many answers the model holds.
    held: AtomicUsize,
}

impl Brain {
    async fn hold(&self) {
        let mut freed = self.freed.subscribe();
        let before = *freed.borrow();
        self.held.fetch_add(1, Ordering::Relaxed);
        freed.wait_for(|freed| *freed > before).await.ok();
        self.held.fetch_sub(1, Ordering::Relaxed);
    }

    fn asked(&self) -> usize {
        self.asked.lock().unwrap().len()
    }

    /// The entry of the case for a question.
    fn entry(&self, question: &str) -> Value {
        let answers = self.case["answers"].as_object().into_iter().flatten();
        let mut answers = answers.filter(|(end, _)| question.ends_with(*end));
        match answers.next() {
            None => "Fine".into(),
            Some((end, Value::Array(_))) => {
                let mut lists = self.lists.lock().unwrap();
                let list = lists.get_mut(end).unwrap();
                let next = list.pop_front().unwrap();
                if list.is_empty() {
                    list.push_back(next.clone());
                }
                next
            }
            Some((_, answer)) => answer.clone(),
        }
    }

    fn note(&self, body: &Value, chat: &[&Value]) {
        let seen = chat.iter().map(|message| {
            let content = Some(&message["content"]).filter(|content| !content.is_null());
            let mut seen = vec![
                message["role"].clone(),
                content.map_or_else(String::new, text_of).into(),
            ];
            let calls = message["tool_calls"].as_array().into_iter().flatten();
            let calls: Vec<_> = calls
                .map(|call| json!([call["function"]["name"], call["function"]["arguments"]]))
                .collect();
            if !calls.is_empty() {
                seen.push(calls.into());
            }
            Value::from(seen)
        });
        let mut asked = json!({"chat": Vec::from_iter(seen)});
        for (name, value) in body.as_object().unwrap() {
            if !["messages", "tools", "stream", "stream_options"].contains(&name.as_str()) {
                asked[name] = value.clone();
            }
        }
        self.asked.lock().unwrap().push(asked);
    }

    /// The parts of an answer, and why it ends.
    fn deltas(&self, entry: &Value) -> (Vec<Value>, &'static str) {
        let calls = entry["calls"].as_array().into_iter().flatten().enumerate();
        let calls: Vec<_> = calls
            .map(|(place, call)| {
                let arguments = Json::from(call[1].clone());
                let arguments = arguments.as_str().replace("HOME", &self.folder);
                json!({
                    "index": place, "id": format!("call_{place}"), "type": "function",
                    "function": {"name": call[0], "arguments": arguments},
                })
            })
            .collect();
        let mut deltas = vec![json!({"role": "assistant", "content": ""})];
        if let Some(thoughts) = entry.get("thinks") {
            deltas.push(json!({"reasoning_content": thoughts}));
        }
        let says = [entry["says"].clone()];
        let parts = entry["parts"].as_array().map_or(&says[..], Vec::as_slice);
        let parts = parts
            .iter()
            .filter(|part| part.as_str().is_some_and(|part| !part.is_empty()));
        deltas.extend(parts.map(|part| json!({"content": part})));
        if calls.is_empty() {
            return (deltas, "stop");
        }
        deltas.push(json!({"tool_calls": calls}));
        (deltas, "tool_calls")
    }
}

async fn think(State(brain): State<Arc<Brain>>, body: Bytes) -> Response {
    let body: Value = serde_json::from_slice(&body).unwrap();
    let chat = body["messages"].as_array().unwrap().iter();
    let has_rules = body["messages"][0]["role"] == "system";
    let chat: Vec<_> = chat.skip(has_rules.into()).collect();
    let mut persons = chat
        .iter()
        .rev()
        .filter(|message| message["role"] == "user");
    let question = text_of(&persons.next().unwrap()["content"]);
    let mut entry = brain.entry(&question);
    brain.note(&body, &chat);
    if chat.last().unwrap()["role"] == "tool" && entry.get("then").is_some() {
        entry = entry["then"].take();
    }
    if entry.is_string() {
        entry = json!({"parts": [entry]});
    }
    if let Some(status) = entry["status"].as_u64() {
        let status = StatusCode::from_u16(u16::try_from(status).unwrap()).unwrap();
        return (status, axum::Json(json!({"error": entry["error"]}))).into_response();
    }
    let (deltas, reason) = brain.deltas(&entry);
    let holds = brain.case["holds"].as_array().into_iter().flatten();
    let is_held = holds
        .into_iter()
        .any(|end| question.ends_with(end.as_str().unwrap()));
    let usage = json!({"prompt_tokens": 100, "completion_tokens": 20, "total_tokens": 120});
    let whole =
        json!({"id": "1", "object": "chat.completion.chunk", "model": body["model"], "created": 1});
    if body["stream"] != true {
        let mut message = json!({});
        let texts = deltas.iter().filter_map(|delta| delta["content"].as_str());
        let text = String::from_iter(texts);
        for delta in &deltas {
            let fields = delta.as_object().unwrap().clone();
            message.as_object_mut().unwrap().extend(fields);
        }
        message["content"] = text.into();
        if is_held {
            brain.hold().await;
        }
        let mut whole = whole;
        whole["object"] = "chat.completion".into();
        whole["choices"] = json!([{"index": 0, "message": message, "finish_reason": reason}]);
        whole["usage"] = usage;
        return axum::Json(whole).into_response();
    }
    let (parts, answer) = mpsc::unbounded_channel::<String>();
    tokio::spawn(async move {
        let row = |more: Value| {
            let mut chunk = whole.clone();
            chunk
                .as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            format!("data: {chunk}\n\n")
        };
        let last = deltas.len() - 1;
        for (place, delta) in deltas.into_iter().enumerate() {
            if is_held && place == last {
                parts.send(": wait\n\n".to_owned()).ok();
                brain.hold().await;
            }
            let choice = json!({"index": 0, "delta": delta, "finish_reason": null});
            parts.send(row(json!({"choices": [choice]}))).ok();
        }
        let choice = json!({"index": 0, "delta": {}, "finish_reason": reason});
        parts.send(row(json!({"choices": [choice]}))).ok();
        parts
            .send(row(json!({"choices": [], "usage": usage})) + "data: [DONE]\n\n")
            .ok();
    });
    let answer = stream::unfold(answer, async |mut answer| {
        let part = answer.recv().await?;
        Some((Ok::<_, std::convert::Infallible>(part), answer))
    });
    (
        [(header::CONTENT_TYPE, "text/event-stream")],
        Body::from_stream(answer),
    )
        .into_response()
}

/// What came back of a request so far.
#[derive(Default)]
struct Seen {
    head: Option<(StatusCode, HeaderMap)>,
    read: Vec<u8>,
    is_broken: bool,
}

struct Request {
    began: Instant,
    seen: Arc<Mutex<Seen>>,
    work: JoinHandle<()>,
}

impl Request {
    fn send(request: reqwest::RequestBuilder) -> Self {
        let seen = Arc::<Mutex<Seen>>::default();
        let kept = Arc::clone(&seen);
        let work = tokio::spawn(async move {
            let Ok(mut answer) = request.send().await else {
                kept.lock().unwrap().is_broken = true;
                return;
            };
            kept.lock().unwrap().head = Some((answer.status(), answer.headers().clone()));
            loop {
                match answer.chunk().await {
                    Ok(Some(part)) => kept.lock().unwrap().read.extend_from_slice(&part),
                    Ok(None) => break,
                    Err(_) => {
                        kept.lock().unwrap().is_broken = true;
                        break;
                    }
                }
            }
        });
        Self {
            began: Instant::now(),
            seen,
            work,
        }
    }

    async fn end(&mut self) {
        timeout(PATIENCE * 2, &mut self.work).await.unwrap().ok();
    }

    /// The answer as it is in the file.
    fn answer(&self, is_raw: bool) -> Value {
        let seen = self.seen.lock().unwrap();
        let text = String::from_utf8(seen.read.clone()).unwrap();
        let mut answer = json!({});
        let mut kind = String::new();
        if let Some((status, heads)) = &seen.head {
            let is_secure = SECURE
                .iter()
                .all(|(name, value)| heads.get(*name).is_some_and(|found| found == value));
            let heads = heads.iter().filter(|(name, _)| {
                let is_known = SECURE.iter().any(|(known, _)| name == known);
                !(DULL.contains(&name.as_str()) || is_secure && is_known)
            });
            let heads: BTreeMap<_, _> = heads
                .map(|(name, value)| {
                    (
                        name.as_str(),
                        value
                            .as_bytes()
                            .iter()
                            .copied()
                            .map(char::from)
                            .collect::<String>(),
                    )
                })
                .collect();
            kind = heads.get("content-type").cloned().unwrap_or_default();
            answer = json!({"status": status.as_u16(), "secure": is_secure, "heads": heads});
        }
        if seen.is_broken {
            answer["broken"] = true.into();
        }
        if is_raw {
            answer["text"] = text.into();
        } else if kind.starts_with("text/event-stream") {
            answer["body"] = text.split("\n\n").filter_map(event).collect();
        } else if !text.is_empty() {
            answer["body"] = serde_json::from_str(&text).unwrap_or_else(|_| text.into());
        }
        answer
    }
}

/// An event of a stream. A sign that the server still works is none.
fn event(block: &str) -> Option<Value> {
    let fields = block.split('\n').filter_map(|line| line.split_once(": "));
    let (mut event, mut data) = (Map::new(), Vec::new());
    for (name, value) in fields {
        match name {
            "" => {}
            "data" => data.push(value),
            name => {
                event.insert(name.to_owned(), value.into());
            }
        }
    }
    let data = data.join("\n");
    let data = serde_json::from_str(&data).unwrap_or_else(|_| data.into());
    if event.is_empty() && data == "" {
        return None;
    }
    event.insert("data".to_owned(), data);
    Some(event.into())
}

fn without(value: Value, names: &[Value]) -> Value {
    match value {
        Value::Array(values) => values.into_iter().map(|one| without(one, names)).collect(),
        Value::Object(fields) => {
            let fields = fields
                .into_iter()
                .filter(|(name, _)| !names.iter().any(|drop| drop == name));
            let fields: Map<_, _> = fields
                .map(|(name, one)| (name, without(one, names)))
                .collect();
            fields.into()
        }
        value => value,
    }
}

/// Takes what is different in each run out of the texts.
#[derive(Clone)]
struct Cleaner {
    /// Texts, and what stands for them.
    known: Vec<(Regex, &'static str)>,
    names: HashMap<&'static str, Vec<String>>,
    /// The `api-` names of the case do not come from the texts alone.
    has_random_ids: bool,
}

impl Cleaner {
    fn fixed(text: &str) -> Regex {
        Regex::new(text).unwrap()
    }

    fn text(&mut self, text: &str) -> String {
        static DATE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?(\+00:00|Z)?").unwrap()
        });
        static TIMES: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"\b(api_\d{10}_[0-9a-f]{8}|1[78]\d{8}\.\d+|(\d+(\.\d+)?s))\b").unwrap()
        });
        static PROGRAM: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r#"\bproc_[0-9a-f]{12}\b|"pid": \d+"#).unwrap());
        static RANDOM: LazyLock<Regex> = LazyLock::new(|| {
            let keep = r"(?P<keep>api-[0-9a-f]{16}\b)";
            let uuid = "(?P<uuid>[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12})";
            let chat = r"(?P<chat>\d{8}_\d{6}_[0-9a-f]{6,8})";
            let hex = r"(?P<before>^|[^0-9A-Za-z])(?P<hex>[0-9a-f]{16,64})\b";
            Regex::new(&format!("{keep}|{uuid}|{chat}|{hex}")).unwrap()
        });
        let mut text = text.to_owned();
        for (from, to) in &self.known {
            text = from.replace_all(&text, *to).into_owned();
        }
        let text = DATE.replace_all(&text, "DATE");
        let text = TIMES.replace_all(&text, |found: &Captures<'_>| {
            let (is_id, is_span) = (found[0].starts_with("api_"), found[0].ends_with('s'));
            if is_id {
                "api_NEW"
            } else if is_span {
                "SECONDS"
            } else {
                "TIME"
            }
        });
        let text = PROGRAM.replace_all(&text, |found: &Captures<'_>| {
            if found[0].starts_with('p') {
                "proc_NEW"
            } else {
                "\"pid\": NEW"
            }
        });
        let label = |found: &Captures<'_>| {
            if found.name("keep").is_some() && !self.has_random_ids {
                return found[0].to_owned();
            }
            let mut kinds = ["keep", "uuid", "chat", "hex"].into_iter();
            let (kind, value) = kinds
                .find_map(|kind| Some((kind, found.name(kind)?.as_str())))
                .unwrap();
            let names = self.names.entry(kind).or_default();
            let place = names
                .iter()
                .position(|name| name == value)
                .unwrap_or_else(|| {
                    names.push(value.to_owned());
                    names.len() - 1
                });
            let before = found.name("before").map_or("", |before| before.as_str());
            let kind = if kind == "keep" { "api" } else { kind };
            format!("{before}{kind}-{}", place + 1)
        };
        RANDOM.replace_all(&text, label).into_owned()
    }

    fn all(&mut self, value: &Value) -> Value {
        match value {
            Value::String(text) => self.text(text).into(),
            Value::Array(values) => values.iter().map(|one| self.all(one)).collect(),
            Value::Object(fields) => {
                let fields = fields
                    .iter()
                    .map(|(name, one)| (self.text(name), self.all(one)));
                Map::from_iter(fields).into()
            }
            Value::Number(number) if (1.7e9..2.5e9).contains(&number.as_f64().unwrap()) => {
                if number.is_f64() { "TIME.0" } else { "TIME" }.into()
            }
            value => value.clone(),
        }
    }
}

struct Talk<'c> {
    case: &'c Value,
    brain: Arc<Brain>,
    gateway: Gateway,
    port: u16,
    model_port: String,
    client: reqwest::Client,
    saved: HashMap<String, String>,
    requests: HashMap<String, (Request, &'c Value)>,
    cleaner: Cleaner,
    /// Another program that writes to a database.
    lock: Option<Connection>,
}

impl<'c> Talk<'c> {
    async fn start(case: &'c Value) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let (home, shown) = (
            folder.path().join("home"),
            folder.path().to_str().unwrap().to_owned(),
        );
        fs::create_dir(&home).unwrap();
        let lists = case["answers"].as_object().into_iter().flatten();
        let lists = lists.filter_map(|(end, answers)| {
            let answers = answers.as_array()?.iter().cloned();
            Some((end.clone(), answers.collect()))
        });
        let brain = Arc::new(Brain {
            lists: Mutex::new(lists.collect()),
            case: case.clone(),
            folder: shown.clone(),
            asked: Mutex::default(),
            freed: watch::Sender::new(0),
            held: AtomicUsize::new(0),
        });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let model = listener.local_addr().unwrap().port();
        let router = Router::new()
            .route("/v1/chat/completions", post(think))
            .layer(DefaultBodyLimit::disable())
            .with_state(Arc::clone(&brain));
        tokio::spawn(async move { axum::serve(listener, router).await });
        let config = case["config"].as_str().unwrap_or_default();
        let config = format!(
            "model: {{default: small, provider: custom, base_url: 'http://127.0.0.1:{model}/v1', api_key: test-key, \
             context_length: 200000}}\nauxiliary: {{title_generation: {{enabled: false}}}}\n{}",
            config.replace("MODEL", &model.to_string())
        );
        fs::write(home.join("config.yaml"), config).unwrap();
        let port = port::free_port();
        let mut variables = json!({
            "API_SERVER_ENABLED": "true", "API_SERVER_KEY": KEY, "API_SERVER_PORT": port.to_string(),
        });
        crate::talks::replace(&mut variables, &case["env"]);
        fs::write(home.join(".env"), crate::talks::env_file(&variables)).unwrap();
        let process = Self::command(&home).spawn().unwrap();
        let gateway = Gateway::of(folder, home, process);
        let talk = Self {
            case,
            brain,
            gateway,
            port,
            model_port: model.to_string(),
            client: reqwest::Client::builder().no_proxy().build().unwrap(),
            saved: HashMap::new(),
            requests: HashMap::new(),
            lock: None,
            cleaner: Cleaner {
                known: vec![
                    (Cleaner::fixed(&regex::escape(&shown)), "HOME"),
                    // A random name can have the same digits.
                    (Cleaner::fixed(&format!(r"\b{port}\b")), "PORT"),
                    (Cleaner::fixed(&format!(r":{model}\b")), ":MODEL"),
                ],
                names: HashMap::new(),
                has_random_ids: case["random_ids"] == true,
            },
        };
        talk.has_begun(0).await;
        talk
    }

    fn command(home: &Path) -> std::process::Command {
        let mut command = command(home);
        command.env(
            "HERMES_GATEWAY_LOCK_DIR",
            home.parent().unwrap().join("locks"),
        );
        command.env("TZ", "UTC");
        command
    }

    fn log(&self) -> PathBuf {
        self.gateway.home().join("logs/gateway.log")
    }

    /// Waits for the end of a start. The log had this length before it.
    async fn has_begun(&self, before: usize) {
        let has = |text: &str| {
            fs::read_to_string(self.log()).is_ok_and(|log| log[before..].contains(text))
        };
        let begins = async {
            while !has("✓ api_server connected") || !has(LAST_LINE) {
                sleep(A_MOMENT).await;
            }
        };
        assert!(
            timeout(PATIENCE, begins).await.is_ok(),
            "{}:\n{}",
            self.case["name"],
            fs::read_to_string(self.log()).unwrap()
        );
    }

    fn fill(&self, text: &str) -> String {
        let saved = self.saved.iter();
        saved.fold(text.to_owned(), |text, (name, value)| {
            text.replace(&format!("{{{name}}}"), value)
        })
    }

    fn send(&self, step: &Value) -> Request {
        let call = self.fill(step["call"].as_str().unwrap());
        let (method, path) = call.split_once(' ').unwrap();
        let url = format!("http://127.0.0.1:{}{path}", self.port);
        let mut heads = json!({
            "Authorization": format!("Bearer {KEY}"), "Content-Type": "application/json",
        });
        crate::talks::replace(&mut heads, &step["heads"]);
        let mut request = self.client.request(method.parse().unwrap(), url);
        for (name, value) in heads.as_object().unwrap() {
            if let Some(value) = value.as_str() {
                // The one byte of each letter, as the recorded program sends them.
                let value: Vec<_> = self
                    .fill(value)
                    .chars()
                    .map(|letter| letter as u8)
                    .collect();
                request = request.header(name, value);
            }
        }
        let body = step["text"].as_str().map(str::to_owned);
        if let Some(body) = body.or_else(|| step.get("body").map(Value::to_string)) {
            request = request.body(self.fill(&body));
        }
        Request::send(request)
    }

    /// The parts of an answer that the step asks for.
    fn shown(&mut self, request: &Request, steps: [&Value; 2]) -> Value {
        let asked = |name: &str| steps.iter().find_map(|step| step.get(name));
        let mut answer = request.answer(asked("raw").is_some());
        for (name, path) in asked("saves")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            let value = part_of(&answer, path.as_str().unwrap());
            self.saved.insert(name.clone(), text_of(&value));
        }
        if asked("signs").is_some() {
            let text = String::from_utf8(request.seen.lock().unwrap().read.clone()).unwrap();
            let mut signs: Vec<_> = text.lines().filter(|line| line.starts_with(':')).collect();
            // A slow computer has time for more of them, but never for more than one in ten seconds.
            let kept_open = signs.iter().filter(|sign| **sign == ": keepalive").count();
            let most = request.began.elapsed().as_secs() / 10;
            assert!(
                kept_open as u64 <= most,
                "{kept_open} signs, {most} at most"
            );
            signs.dedup();
            answer["signs"] = signs.into();
        }
        let drops = asked("drops").and_then(Value::as_array);
        let answer = without(answer, drops.map_or(&[], Vec::as_slice));
        let Some(only) = asked("only") else {
            return answer;
        };
        let only = only.as_array().unwrap().iter().map(|path| {
            let path = path.as_str().unwrap();
            (path.to_owned(), part_of(&answer, path))
        });
        Map::from_iter(only).into()
    }

    async fn call(&mut self, step: &'c Value) -> Option<Value> {
        let asked = self.brain.asked();
        let mut request = self.send(step);
        if let Some(name) = step["as"].as_str() {
            let is_read = step["call"].as_str().unwrap().starts_with("GET ");
            if is_read || step["queues"] == true {
                let has_head = || request.seen.lock().unwrap().head.is_some();
                while is_read && !has_head() && !request.work.is_finished() {
                    sleep(A_MOMENT).await;
                }
                sleep(Duration::from_secs(1)).await;
            } else {
                let begins = async {
                    while self.brain.asked() == asked && !request.work.is_finished() {
                        sleep(A_MOMENT).await;
                    }
                };
                timeout(PATIENCE, begins).await.unwrap();
            }
            self.requests.insert(name.to_owned(), (request, step));
            return None;
        }
        request.end().await;
        let began = Instant::now();
        let until = || step["until"].as_object().into_iter().flatten();
        while until().any(|(path, value)| at(&request.answer(false)["body"], path) != *value)
            && began.elapsed() < PATIENCE
        {
            sleep(A_MOMENT * 20).await;
            request = self.send(step);
            request.end().await;
        }
        if began.elapsed() >= PATIENCE {
            eprintln!(
                "{}: {step} ends with {}",
                self.case["name"],
                request.answer(false)
            );
        }
        Some(self.shown(&request, [step, step]))
    }

    fn rows(&self, step: &Value) -> Option<Value> {
        let file = step["file"].as_str().unwrap_or("state.db");
        let db = Connection::open(self.gateway.home().join(file)).unwrap();
        db.busy_timeout(Duration::from_secs(20)).unwrap();
        if let Some(sql) = step["sql"].as_str() {
            db.execute(&self.fill(sql), []).unwrap();
            return None;
        }
        let mut query = db
            .prepare(&self.fill(step["rows"].as_str().unwrap()))
            .unwrap();
        let count = query.column_count();
        let rows = query.query_map([], |row| {
            let cells = (0..count).map(|place| {
                Ok(match row.get_ref(place)? {
                    ValueRef::Null | ValueRef::Blob(_) => Value::Null,
                    ValueRef::Integer(number) => number.into(),
                    ValueRef::Real(number) => number.into(),
                    ValueRef::Text(text) => str::from_utf8(text).unwrap().into(),
                })
            });
            cells.collect::<rusqlite::Result<Value>>()
        });
        Some(rows.unwrap().map(Result::unwrap).collect())
    }

    /// Does a step. Gives its answer.
    async fn act(&mut self, step: &'c Value) -> Option<Value> {
        if step.get("call").is_some() {
            return self.call(step).await;
        }
        if let Some(name) = step["ends"].as_str() {
            let (mut request, call) = self.requests.remove(name).unwrap();
            request.end().await;
            return Some(self.shown(&request, [step, call]));
        }
        if let Some(name) = step["reads"].as_str() {
            let (request, _) = self.requests.remove(name).unwrap();
            self.shown(&request, [step, step]);
            let call = self.case["steps"].as_array().unwrap();
            let call = call.iter().find(|step| step["as"] == name).unwrap();
            self.requests.insert(name.to_owned(), (request, call));
        } else if let Some(name) = step["leaves"].as_str() {
            self.requests[name].0.work.abort();
        } else if step.get("model").is_some() {
            let holds = async {
                while self.brain.held.load(Ordering::Relaxed) == 0 {
                    sleep(A_MOMENT).await;
                }
            };
            timeout(PATIENCE, holds)
                .await
                .expect("the model holds nothing");
            if step["model"] == "answers" {
                self.brain.freed.send_modify(|freed| *freed += 1);
                sleep(Duration::from_millis(500)).await;
            }
        } else if step.get("rows").is_some() || step.get("sql").is_some() {
            let began = Instant::now();
            let until = || step["until"].as_object().into_iter().flatten();
            loop {
                let rows = self.rows(step);
                let is_there = |(path, value): (&String, &Value)| {
                    rows.as_ref().is_some_and(|rows| at(rows, path) == *value)
                };
                if until().all(is_there) || began.elapsed() > PATIENCE {
                    return rows;
                }
                sleep(A_MOMENT * 20).await;
            }
        } else if let Some(file) = step.get("locks") {
            self.lock = file.as_str().map(|file| {
                let db = Connection::open(self.gateway.home().join(file)).unwrap();
                db.busy_timeout(Duration::from_secs(20)).unwrap();
                db.execute_batch("BEGIN IMMEDIATE").unwrap();
                db
            });
        } else if let Some(files) = step["modes"].as_array() {
            let home = self.gateway.home();
            let modes = files.iter().map(|file| {
                let file = fs::metadata(home.join(file.as_str().unwrap())).ok();
                file.map(|file| format!("0o{:o}", file.permissions().mode() & 0o777))
            });
            return Some(modes.collect());
        } else if let Some(files) = step["writes"].as_object() {
            for (file, text) in files {
                let file = self.gateway.home().join(file);
                if let Some(text) = text.as_str() {
                    fs::write(file, text.replace("MODEL", &self.model_port)).unwrap();
                } else {
                    fs::remove_file(&file).ok();
                    fs::create_dir_all(file).unwrap();
                }
            }
        } else if let Some(file) = step["grows"].as_str() {
            let file = self.gateway.home().join(file);
            let size = || fs::metadata(&file).ok().map(|file| file.len());
            let began = Instant::now();
            while size().is_none() && began.elapsed() < PATIENCE {
                sleep(A_MOMENT).await;
            }
            let before = size().expect("the file never came");
            sleep(Duration::from_secs(1)).await;
            return Some((size() > Some(before)).into());
        } else if let Some(seconds) = step["waits"].as_f64() {
            sleep(Duration::from_secs_f64(seconds)).await;
        } else if step.get("start").is_some() {
            let before = fs::read_to_string(self.log()).unwrap().len();
            self.gateway.process = Self::command(self.gateway.home()).spawn().unwrap();
            self.has_begun(before).await;
        } else {
            match step["stop"].as_str() {
                Some("KILL") => self.gateway.send_signal(Signal::KILL),
                Some("ends") => {}
                _ => self.gateway.send_signal(Signal::TERM),
            }
            if step["stop"] == "begins" {
                sleep(Duration::from_secs(1)).await;
            } else {
                self.gateway.wait().await;
            }
        }
        None
    }

    /// Whether a step only looks at what is there.
    fn is_read(step: &Value) -> bool {
        let is_get = |call: &str| call.starts_with("GET ") && step.get("as").is_none();
        step.get("rows").is_some() || step["call"].as_str().is_some_and(is_get)
    }

    /// Does a read after a wait. What it shows comes by itself, and on a slow computer later than in Hermes.
    async fn read(&mut self, step: &'c Value, found: &[Option<Value>]) -> Option<Value> {
        let wanted = &self.case["expected"][found.len()];
        let began = Instant::now();
        loop {
            let answer = self.act(step).await;
            let all: Value = found.iter().chain([&answer]).cloned().collect();
            let shown = self.cleaner.clone().all(&all);
            if shown[found.len()] == *wanted || began.elapsed() > PATIENCE {
                return answer;
            }
            sleep(A_MOMENT * 20).await;
        }
    }

    /// Does the steps, and says what is not as in Hermes.
    async fn run(mut self) -> Option<String> {
        let mut found = Vec::new();
        let steps = self.case["steps"].as_array().unwrap();
        let mut is_late = false;
        for step in steps {
            let began = Instant::now();
            is_late = step.get("waits").is_some() || is_late && Self::is_read(step);
            let answer = if is_late && Self::is_read(step) {
                self.read(step, &found).await
            } else {
                self.act(step).await
            };
            found.push(answer);
            if began.elapsed() > Duration::from_secs(5) {
                eprintln!("{}: {step} took {:?}", self.case["name"], began.elapsed());
            }
            sleep(A_PAUSE).await;
        }
        let began = Instant::now();
        self.gateway.send_signal(Signal::TERM);
        self.gateway.wait().await;
        eprintln!("{}: the stop took {:?}", self.case["name"], began.elapsed());
        let found = self.cleaner.all(&found.into());
        let asked = Value::from(self.brain.asked.lock().unwrap().clone());
        let asked = self.cleaner.all(&asked);
        let log = fs::read_to_string(self.gateway.home().join("logs/errors.log"));
        let log = log.unwrap_or_default();
        let log = log.lines().filter_map(|line| line.splitn(3, ' ').nth(2));
        let log = log.filter(|line| line.starts_with("WARNING ") || line.starts_with("ERROR "));
        let log = log.filter(|line| !NOT_COMPARED.iter().any(|part| line.contains(part)));
        let log: Vec<_> = log.map(|line| self.cleaner.text(line)).collect();
        let name = &self.case["name"];
        let mut differences = Vec::new();
        let wanted = self.case["expected"].as_array().unwrap();
        let whole = json!("what the model got");
        let steps = steps.iter().zip(found.as_array().unwrap()).zip(wanted);
        for ((step, found), wanted) in steps.chain([((&whole, &asked), &self.case["asked"])]) {
            let strict = || Config::new(CompareMode::Strict);
            if let Err(text) = assert_json_matches_no_panic(found, wanted, strict()) {
                differences.push(format!("{name}: {step}\n{text}"));
                continue;
            }
            // A program can show the fields in their order.
            let (found, wanted) = (found.to_string(), wanted.to_string());
            if found != wanted {
                differences.push(format!("{name}: {step}\nthe order:\n{found}\n{wanted}"));
            }
        }
        // A line can name a command of the program.
        let wanted = self.case["log"]
            .to_string()
            .replace("'hermes ", "'ferrmes ");
        let wanted: Value = serde_json::from_str(&wanted).unwrap();
        if json!(log) != wanted {
            differences.push(format!("{name}: the log\n{log:#?}\n{wanted:#}"));
        }
        (!differences.is_empty()).then(|| differences.join("\n\n"))
    }
}

/// Programs get the same answers, the model the same chats, and the log the same warnings as in Hermes.
#[tokio::test(flavor = "multi_thread")]
async fn programs_talk_as_with_hermes() {
    let file = std::env::var("API_TALKS").ok();
    let saved = file.map_or_else(
        || include_str!("hermes/api_talks.json").to_owned(),
        |file| fs::read_to_string(file).unwrap(),
    );
    let cases = brand_oracle::apply_json(serde_json::from_str(&saved).unwrap());
    // The steps have their times, so the talks must not take the processors from each other.
    let at_once = available_parallelism().map_or(4, |count| (count.get() * 2).min(12));
    let differences: Vec<_> = stream::iter(cases.as_array().unwrap())
        .map(|case| async {
            let talk = AssertUnwindSafe(async { Talk::start(case).await.run().await });
            let end = talk.catch_unwind().await;
            end.unwrap_or_else(|_| Some(format!("{} broke off", case["name"])))
        })
        .buffer_unordered(at_once)
        .filter_map(async |difference| difference)
        .collect()
        .await;
    assert!(differences.is_empty(), "{}", differences.join("\n\n"));
}

/// With a damaged file of the API server, the gateway does not run at all. Hermes ends with the same code and the same
/// last line, because the error comes out of the start of its API server.
#[tokio::test]
async fn a_damaged_file_ends_the_start() {
    for name in ["response_store.db", "runs_idempotency.db"] {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().join("home");
        fs::create_dir(&home).unwrap();
        fs::write(home.join("config.yaml"), "model: {default: small}\n").unwrap();
        let variables = format!(
            "API_SERVER_ENABLED=true\nAPI_SERVER_KEY={KEY}\nAPI_SERVER_PORT={}\n",
            port::free_port()
        );
        fs::write(home.join(".env"), variables).unwrap();
        fs::write(home.join(name), "this is only a text, ".repeat(200)).unwrap();
        let mut command = tokio::process::Command::from(Talk::command(&home));
        let output = timeout(PATIENCE, command.kill_on_drop(true).output()).await;
        let output = output.expect(name).unwrap();
        assert_eq!(output.status.code(), Some(1), "{name}");
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(text.contains("file is not a database"), "{name}: {text}");
    }
}
