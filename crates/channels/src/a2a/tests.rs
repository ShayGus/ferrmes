//! Exercise the actual adapter over HTTP/1.1 with an HTTP/1.0 response.
//! Requests, response bytes, headers, task IDs, callback signatures and
//! persisted transcripts come from test-kit/a2a_oracle.py.
use super::*;
mod lifecycle;
mod rules;
mod transport;
use crate::{
    ChannelSettings, Proxies,
    testing::{Recorder, read_branded_json, read_json},
    wire_json,
};
use serde_json::{Map, Value, json};
use std::{
    fmt::Write as _,
    fs,
    path::Path,
    sync::{OnceLock, Weak, atomic::AtomicU64},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    time::timeout,
};
use tokio_util::sync::CancellationToken;

struct Runtime {
    base: Recorder,
    channel: OnceLock<Weak<A2aChannel>>,
    request: Mutex<Value>,
    calls: Mutex<Vec<Value>>,
    case: Value,
}
impl Runtime {
    fn new(case: &Value) -> Arc<Self> {
        Arc::new(Self {
            base: Recorder::new(&Value::Null, Proxies::default()),
            channel: OnceLock::new(),
            request: Mutex::default(),
            calls: Mutex::default(),
            case: case.clone(),
        })
    }
    fn open(self: &Arc<Self>, home: &Path) -> Arc<A2aChannel> {
        let settings = settings(&self.case, home);
        assert!(settings.enabled());
        let channel = Arc::new(A2aChannel::with_wire(
            settings,
            self.clone(),
            Wire::Recorded(AtomicU64::new(1)),
        ));
        assert!(self.channel.set(Arc::downgrade(&channel)).is_ok());
        channel
    }
    fn events(&self) -> Value {
        self.base.events.lock().unwrap().iter().map(|ev|{
            let src=&ev.source;
            json!({"id":ev.message_id,"text":ev.text,"chat_id":src.chat_id,
                "chat_name":src.chat_name,"chat_type":src.chat_kind.as_str(),"user_id":src.user_id,
                "user_name":src.user_name,"platform":src.platform.as_str(),"message_type":ev.kind.as_str()})
        }).collect()
    }
}

fn settings(case: &Value, home: &Path) -> A2aSettings {
    let variables = case["env"].clone();
    A2aSettings::read(
        home.to_owned(),
        "default",
        &case["extra"],
        &case["config"],
        move |key| {
            variables[key]
                .as_str()
                .map(str::to_owned)
                .or_else(|| match key {
                    "A2A_PORT" => Some("0".to_owned()),
                    "A2A_AGENT_NAME" => Some("Ada".to_owned()),
                    "A2A_REPLY_TIMEOUT" => Some("2".to_owned()),
                    _ => None,
                })
        },
    )
    .unwrap()
}

impl Gateway for Runtime {
    fn settings(&self) -> ChannelSettings {
        self.base.settings()
    }
    fn await_typed_answer(&self, _: &str) {
        panic!("A2A has no question buttons")
    }
    fn handle_message(&self, event: MessageEvent) {
        self.base.handle_message(event.clone());
        let request = self.request.lock().unwrap().clone();
        if request["hold"] == true {
            return;
        }
        let channel = self.channel.get().unwrap().upgrade().unwrap();
        tokio::spawn(async move {
            let mut target = Recipient::chat(&event.source.chat_id);
            channel.send(&target, "progress").await.unwrap();
            if let Some(outcome) = request["outcome"].as_str() {
                let outcome = match outcome {
                    "SUCCESS" => ProcessingOutcome::Success,
                    "FAILURE" => ProcessingOutcome::Failure,
                    "CANCELLED" => ProcessingOutcome::Cancelled,
                    _ => panic!("unknown processing outcome {outcome}"),
                };
                channel
                    .on_processing_complete(&event, outcome, request["streamed"].as_str())
                    .await;
            } else {
                target.notify = Some(true);
                let reply = request["reply"].as_str().unwrap_or("reply");
                channel.send(&target, reply).await.unwrap();
            }
        });
    }
}

#[async_trait]
impl A2aRuntime for Runtime {
    fn ready(&self) -> bool {
        self.case["ready"] != false
    }
    fn toolsets(&self) -> BTreeMap<String, Vec<String>> {
        self.case.get("tools").map_or_else(BTreeMap::new, |value| {
            serde_json::from_value(value.clone()).unwrap()
        })
    }
    fn redact_for_egress(&self, text: &str) -> String {
        text.to_owned()
    }
    fn url_policy(&self) -> UrlPolicy {
        UrlPolicy::default()
    }
    async fn forward_to_owner(&self, req: A2aForward) -> A2aReceipt {
        self.calls.lock().unwrap().push(json!({"agent":req.agent,"tenant":req.tenant,"peer":req.peer,
            "context_id":req.context_id,"input_id":req.input_id,"text":req.text,"timeout":req.timeout}));
        let request = self.request.lock().unwrap();
        let reply = request["reply"]
            .as_str()
            .unwrap_or("profile reply")
            .to_owned();
        if request["timeout"] == true {
            A2aReceipt::TimedOut
        } else if let Some(error) = request["error"].as_str() {
            A2aReceipt::Unverified(error.to_owned())
        } else if request["failed"] == true {
            A2aReceipt::Failed(reply)
        } else {
            A2aReceipt::Completed(reply)
        }
    }
}

async fn connect(channel: &A2aChannel) -> String {
    let connected = channel.connect(false).await.unwrap();
    let base = connected.listener_url.unwrap();
    base.strip_prefix("http://").unwrap().to_owned()
}
async fn request(address: &str, case: &Value, callback: &str) -> TcpStream {
    let mut socket = TcpStream::connect(address).await.unwrap();
    let verb = case["method"].as_str().unwrap_or("POST");
    let path = case["path"].as_str().unwrap_or("/");
    let mut headers = json!({"Host":"localhost:9900"});
    if verb == "POST" {
        headers["Content-Type"] = json!("application/json");
    }
    let body = if let Some(rpc) = case.get("rpc") {
        wire_json::utf8(rpc, false).replace("$callback", callback)
    } else {
        case["body"].as_str().unwrap_or_default().to_owned()
    };
    if !body.is_empty() {
        headers["Content-Length"] = json!(body.len().to_string());
    }
    if let Some(specific) = case["headers"].as_object() {
        headers.as_object_mut().unwrap().extend(specific.clone());
    }
    let mut head = format!("{verb} {path} HTTP/1.1\r\n");
    for (key, value) in headers.as_object().unwrap() {
        if let Some(value) = value.as_str() {
            write!(head, "{key}: {value}\r\n").unwrap();
        }
    }
    write!(head, "\r\n{body}").unwrap();
    socket.write_all(head.as_bytes()).await.unwrap();
    socket
}
async fn response(mut socket: TcpStream) -> Value {
    let mut output = String::new();
    timeout(Duration::from_secs(12), socket.read_to_string(&mut output))
        .await
        .unwrap()
        .unwrap();
    let (head, data) = output
        .split_once("\r\n\r\n")
        .unwrap_or_else(|| panic!("no response: {output:?}"));
    let mut lines = head.lines();
    let status = lines.next().unwrap();
    let mut headers = Map::new();
    for line in lines {
        let (key, value) = line.split_once(": ").unwrap();
        if !key.eq_ignore_ascii_case("date") {
            assert!(headers.insert(key.to_owned(), json!(value)).is_none());
        }
    }
    json!({"status":status,"headers":headers,"body":data})
}

async fn callback_server(listener: TcpListener, stop: CancellationToken) -> Vec<Value> {
    let mut callbacks = Vec::new();
    while let Some(result) = stop.run_until_cancelled(listener.accept()).await {
        let (mut socket, _) = result.unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            head.push(socket.read_u8().await.unwrap());
        }
        let header = String::from_utf8(head).unwrap();
        let mut lines = header.lines();
        let request = lines.next().unwrap();
        let mut headers = Map::new();
        for line in lines.filter(|line| !line.is_empty()) {
            let (key, value) = line.split_once(": ").unwrap();
            headers.insert(key.to_ascii_lowercase(), json!(value));
        }
        let size = headers["content-length"].as_str().unwrap().parse().unwrap();
        let mut body = vec![0; size];
        socket.read_exact(&mut body).await.unwrap();
        callbacks.push(
            json!({"request":request,"content_type":headers["content-type"],
            "signature":headers.get("x-a2a-signature"),"body":String::from_utf8(body).unwrap()}),
        );
        let status = if request.contains("/redirect ") {
            "302 Found"
        } else {
            "200 OK"
        };
        socket
            .write_all(
                format!(
                    "HTTP/1.1 {status}\r\nLocation: /unexpected\r\nContent-Length: 999999\r\n\r\n"
                )
                .as_bytes(),
            )
            .await
            .unwrap();
    }
    callbacks
}

fn files(home: &Path) -> Value {
    let mut files = Map::new();
    for dir in [home.to_owned(), home.join("a2a_conversations")] {
        if dir.is_dir() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_file() {
                    let name = path.strip_prefix(home).unwrap().to_str().unwrap();
                    files.insert(name.to_owned(), json!(fs::read_to_string(path).unwrap()));
                }
            }
        }
    }
    Value::Object(files)
}

async fn replay(case: &Value, answer: &Value) {
    let home = tempfile::tempdir().unwrap();
    if let Some(seed) = case["files"].as_object() {
        let logs = home.path().join("a2a_conversations");
        fs::create_dir(&logs).unwrap();
        for (name, contents) in seed {
            fs::write(logs.join(name), contents.as_str().unwrap()).unwrap();
        }
    }
    let runtime = Runtime::new(case);
    let channel = runtime.open(home.path());
    assert_eq!(channel.platform(), Platform::A2A);
    assert!(channel.authorization_is_upstream());
    assert_eq!(
        channel.chat_info("c").await,
        ChatInfo::new("a2a:c", ChatKind::Direct)
    );
    let address = connect(&channel).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let callback = format!("http://{}", listener.local_addr().unwrap());
    let stop = CancellationToken::new();
    let sink = tokio::spawn(callback_server(listener, stop.clone()));
    let requests = case["requests"].as_array().unwrap();
    assert_eq!(
        requests.len(),
        answer["responses"].as_array().unwrap().len()
    );
    for (index, item) in requests.iter().enumerate() {
        *runtime.request.lock().unwrap() = item.clone();
        let actual = response(request(&address, item, &callback).await).await;
        pretty_assertions::assert_eq!(
            answer["responses"][index],
            actual,
            "{} request {index} {item}",
            case["name"]
        );
    }
    channel.disconnect().await;
    stop.cancel();
    pretty_assertions::assert_eq!(answer["callbacks"], json!(sink.await.unwrap()));
    pretty_assertions::assert_eq!(answer["events"], runtime.events());
    pretty_assertions::assert_eq!(answer["forwarded"], json!(*runtime.calls.lock().unwrap()));
    pretty_assertions::assert_eq!(answer["files"], files(home.path()));
}

#[tokio::test]
async fn hermes_http_events_and_transcripts() {
    let cases: Vec<Value> = read_json("a2a_cases.json");
    let mut answers: Vec<Value> = read_branded_json("a2a_answers.json");
    for answer in &mut answers {
        if let Some(responses) = answer.get_mut("responses").and_then(Value::as_array_mut) {
            for resp in responses {
                let body_len = resp.get("body").and_then(Value::as_str).map(str::len);
                if let Some(len) = body_len
                    && len > 0
                    && let Some(headers) = resp.get_mut("headers").and_then(Value::as_object_mut)
                    && headers.contains_key("Content-Length")
                {
                    headers.insert("Content-Length".to_owned(), Value::String(len.to_string()));
                }
            }
        }
    }
    assert_eq!(cases.len(), answers.len());
    let mut replays = tokio::task::JoinSet::new();
    for (case, answer) in cases.into_iter().zip(answers) {
        assert_eq!(case["name"], answer["name"]);
        replays.spawn(async move {
            replay(&case, &answer).await;
        });
    }
    let mut failures = Vec::new();
    while let Some(outcome) = replays.join_next().await {
        if let Err(error) = outcome {
            failures.push(error.to_string());
        }
    }
    assert!(failures.is_empty(), "{} replays failed", failures.len());
}
