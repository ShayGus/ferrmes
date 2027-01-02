//! Conversations through Relay. `test-kit/relay_talks_oracle.py` recorded them with a stand-in for the connector, and here
//! is the same one.

use std::{
    collections::{HashMap, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, LazyLock, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use axum::{
    Router,
    body::{Body, Bytes},
    extract::{
        State, WebSocketUpgrade,
        ws::{CloseFrame, Message, WebSocket},
    },
    http::{HeaderMap, Method, Response, Uri, header},
    response::IntoResponse,
    routing::any,
};
use openssl::base64;
use regex::Regex;
use serde_json::{Map, Value, json};
use tokio::{net::TcpListener, sync::mpsc, time::sleep};

use crate::{
    kit::{A_MOMENT, PATIENCE, control_line},
    talks::{self, Servers},
};

const SAVED: &str = include_str!("hermes/relay_talks.json");
const ID: &str = "gateway-1";

/// What the connector says about a chat app.
fn app(name: &str) -> Value {
    let ops = |more: &[&str]| {
        let usual = [
            "send",
            "edit",
            "typing",
            "send_media",
            "prompt",
            "get_chat_info",
        ];
        json!([&usual, more].concat())
    };
    match name {
        "discord" => {
            json!({"label": "Discord", "max_message_length": 2000, "supports_draft_streaming": false, "supports_edit": true,
                "supports_threads": true, "markdown_dialect": "discord", "len_unit": "utf16",
                "supported_ops": ops(&["react", "delete", "thread_create", "thread_rename", "follow_up"])})
        }
        "slack" => {
            json!({"label": "Slack", "max_message_length": 4000, "supports_draft_streaming": true, "supports_edit": true,
                "supports_threads": true, "markdown_dialect": "slack_mrkdwn", "len_unit": "chars", "supports_context": true,
                "supported_ops": ops(&["react", "draft", "task_card"])})
        }
        "whatsapp" => {
            json!({"label": "WhatsApp", "max_message_length": 4096, "supports_draft_streaming": false, "supports_edit": false,
                "supports_threads": false, "markdown_dialect": "whatsapp", "len_unit": "chars",
                "supported_ops": ["send", "typing"]})
        }
        _ => {
            json!({"label": "Telegram", "max_message_length": 4096, "supports_draft_streaming": false, "supports_edit": true,
                "supports_threads": true, "markdown_dialect": "markdown_v2", "len_unit": "utf16", "pii_safe": true,
                "supported_ops": ops(&["react", "delete"])})
        }
    }
}

/// Puts `over` on a value, also for the values inside.
fn merge(under: &mut Value, over: &Value) {
    for (name, value) in over.as_object().into_iter().flatten() {
        match under.get_mut(name) {
            Some(own) if own.is_object() && value.is_object() => merge(own, value),
            _ => under[name] = value.clone(),
        }
    }
}

/// The next results of an operation with a text that begins with this, and the next answers to a request for this path.
type Results = Vec<(String, VecDeque<Value>)>;

fn results(case: &Value) -> Results {
    let results = case.as_object().into_iter().flatten();
    let results = results.map(|(start, results)| {
        let results = results.as_array().unwrap().iter().cloned();
        (start.clone(), results.collect())
    });
    results.collect()
}

fn next_of(results: &mut Results, is_for: impl Fn(&str) -> bool) -> Option<Value> {
    let mut results = results.iter_mut();
    results.find_map(|(start, results)| is_for(start).then(|| results.pop_front())?)
}

#[derive(Default)]
struct Seen {
    /// The operations and the other frames of the agent.
    frames: Vec<Value>,
    typing: Vec<Value>,
    /// The requests outside of the connection, and the first frames.
    calls: Vec<Value>,
    fails: Results,
    http: Results,
    /// The ID of the last question with buttons.
    prompt: Value,
}

struct Connector {
    case: Value,
    apps: Map<String, Value>,
    home: PathBuf,
    port: u16,
    seen: Mutex<Seen>,
    sockets: Mutex<HashMap<u32, mpsc::UnboundedSender<Message>>>,
    last_socket: AtomicU32,
    last_id: AtomicU32,
    last_message: AtomicU32,
    is_away: AtomicBool,
    refuses: AtomicBool,
}

fn closing(code: u16, reason: &str) -> Message {
    let reason = reason.into();
    Message::Close(Some(CloseFrame { code, reason }))
}

impl Connector {
    fn seen(&self) -> MutexGuard<'_, Seen> {
        self.seen.lock().unwrap()
    }

    fn next(counter: &AtomicU32) -> u32 {
        counter.fetch_add(1, Ordering::Relaxed) + 1
    }

    fn say(&self, message: &Message) {
        for socket in self.sockets.lock().unwrap().values() {
            socket.send(message.clone()).ok();
        }
    }

    fn tell(&self, frame: &Value) {
        self.say(&Message::text(format!("{frame}\n")));
    }

    async fn serve(self: Arc<Self>, mut socket: WebSocket, has_login: bool) {
        let needs_login = self.case["needs_login"] == true && !has_login;
        let refuses = self.refuses.load(Ordering::Relaxed) || needs_login;
        if refuses || self.is_away.load(Ordering::Relaxed) {
            // After the first word of the agent. Before it, only the faster side decides what the agent sees.
            socket.recv().await;
            let end = if refuses {
                closing(4401, "unauthorized")
            } else {
                closing(1000, "")
            };
            socket.send(end).await.ok();
            return;
        }
        let (own, mut says) = mpsc::unbounded_channel();
        let number = Self::next(&self.last_socket);
        self.sockets.lock().unwrap().insert(number, own);
        loop {
            tokio::select! {
                Some(message) = says.recv() => {
                    if socket.send(message).await.is_err() {
                        break;
                    }
                }
                message = socket.recv() => match message {
                    Some(Ok(Message::Text(text))) => {
                        for answer in text.lines().filter_map(|line| self.answer(&serde_json::from_str(line).unwrap())) {
                            socket.send(answer).await.ok();
                        }
                    }
                    Some(Ok(_)) => {}
                    _ => break,
                },
            }
        }
        self.sockets.lock().unwrap().remove(&number);
    }

    /// How many calls Hermes makes before the next step that shows them.
    fn calls_of_hermes(&self) -> usize {
        fn calls(frame: &Value) -> Option<usize> {
            frame["calls"].as_array().map(Vec::len)
        }
        let shown_before = self.seen().frames.iter().filter_map(calls).count();
        let parts = self.case["expected"].as_array().unwrap().iter();
        let frames = parts.flat_map(|part| part["frames"].as_array().unwrap());
        frames.filter_map(calls).nth(shown_before).unwrap()
    }

    /// Notes a frame of the agent and says what comes back.
    fn answer(&self, frame: &Value) -> Option<Message> {
        let text = |answer: Value| Some(Message::text(format!("{answer}\n")));
        let mut seen = self.seen();
        match frame["type"].as_str() {
            Some("hello") => {
                let mut shown = frame.clone();
                let manifest = shown
                    .as_object_mut()
                    .unwrap()
                    .shift_remove("command_manifest");
                if let Some(Value::Array(commands)) = manifest.filter(|all| *all != json!([])) {
                    shown["commands"] = commands.len().into();
                }
                seen.calls.push(shown);
                let app = self.apps.get(frame["platform"].as_str().unwrap())?;
                text(json!({"type": "descriptor", "descriptor": app}))
            }
            Some("going_idle") => {
                seen.frames.push(frame.clone());
                text(json!({"type": "going_idle_ack"}))
            }
            Some("outbound") => {
                let result = self.do_it(&mut seen, frame)?;
                if result == "lost" {
                    return Some(closing(1000, ""));
                }
                text(
                    json!({"type": "outbound_result", "requestId": frame["requestId"], "result": result}),
                )
            }
            _ => {
                seen.frames.push(frame.clone());
                None
            }
        }
    }

    /// The result of an operation.
    fn do_it(&self, seen: &mut Seen, frame: &Value) -> Option<Value> {
        let action = &frame["action"];
        let mut shown = frame.clone();
        merge(&mut shown, action);
        let fields = shown.as_object_mut().unwrap();
        fields.retain(|name, _| !["type", "requestId", "action"].contains(&&**name));
        if let Some(id) = action.get("prompt_id") {
            seen.prompt = id.clone();
            shown["prompt_id"] = "PROMPT".into();
        }
        if action.get("draft_id").is_some() {
            shown["draft_id"] = "DRAFT".into();
        }
        let op = action["op"].as_str().unwrap();
        if op != "typing" {
            seen.frames.push(shown);
        } else if !seen.typing.contains(&shown) {
            seen.typing.push(shown);
        }
        let text = action["content"].as_str().unwrap_or_default();
        let result = next_of(&mut seen.fails, |start| text.starts_with(start));
        if let Some(result) = result {
            return Some(result).filter(|result| result != "nothing");
        }
        let mut result = json!({"success": true});
        let has_id = ["send", "prompt", "send_media", "follow_up", "thread_create"].contains(&op)
            || (op == "draft" && action["final"] == true);
        if has_id {
            result["message_id"] = format!("m{}", Self::next(&self.last_id)).into();
        }
        merge(&mut result, &self.case["results"][op]);
        Some(result)
    }

    /// The answer to a request outside of the connection.
    fn respond(
        &self,
        method: &Method,
        uri: &Uri,
        headers: &HeaderMap,
        body: &[u8],
    ) -> Response<Body> {
        let path = uri.path();
        let login = headers
            .get(header::AUTHORIZATION)
            .map(|login| match login.to_str().unwrap() {
                "Bearer user-token" => "identity",
                _ => "upgrade",
            });
        let mut shown = json!({"path": path, "login": login});
        let text = || std::str::from_utf8(body).unwrap();
        if !body.is_empty() && path != "/relay/media" {
            let is_form = headers
                .get(header::CONTENT_TYPE)
                .is_some_and(|kind| kind == "application/x-www-form-urlencoded");
            shown["body"] = if is_form {
                text().into()
            } else {
                serde_json::from_slice(body).unwrap()
            };
        }
        let mut seen = self.seen();
        seen.calls.push(shown);
        let answer = |status: u64, answer: Value| {
            let response = Response::builder()
                .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
                .header(header::SERVER, "made-up");
            let response = response.status(u16::try_from(status).unwrap());
            response.body(answer.to_string().into()).unwrap()
        };
        if let Some(saved) = next_of(&mut seen.http, |own| own == path) {
            return answer(saved[0].as_u64().unwrap(), saved[1].clone());
        }
        let kept = &self.case["media"][path];
        match path {
            "/token" => answer(200, json!({"access_token": "user-token"})),
            "/relay/provision" => {
                let asked: Value = serde_json::from_slice(body).unwrap();
                let keys = asked.get("routeKeys").cloned().unwrap_or(json!([]));
                answer(
                    200,
                    json!({"secret": "5".repeat(64), "deliveryKey": "d".repeat(64), "tenant": "tenant-1",
                        "gatewayId": asked["gatewayId"], "routeKeys": keys}),
                )
            }
            _ if method == Method::GET && kept.is_array() => {
                let content = base16ct::lower::decode_vec(kept[1].as_str().unwrap()).unwrap();
                let response =
                    Response::builder().header(header::CONTENT_TYPE, kept[0].as_str().unwrap());
                response.body(content.into()).unwrap()
            }
            "/relay/media" => answer(201, json!({"id": "media-1", "size": body.len()})),
            _ => answer(200, json!({"ok": true})),
        }
    }

    /// The home channels in `config.yaml` and `.env`.
    fn homes(&self) -> Value {
        let read = |name| fs::read_to_string(self.home.join(name)).unwrap();
        let settings: Value = ferrmes_yaml::safe_load(&read("config.yaml"))
            .unwrap()
            .to_json();
        let blocks = [
            &settings,
            &settings["platforms"],
            &settings["gateway"]["platforms"],
        ];
        let mut with_home = json!({});
        for (name, block) in blocks.into_iter().filter_map(Value::as_object).flatten() {
            if block.get("home_channel").is_some() {
                with_home[name] = block.clone();
            }
        }
        let variables = read(".env");
        let variables: Vec<_> = variables
            .lines()
            .filter(|line| line.contains("_HOME_"))
            .collect();
        json!({"config": with_home, "env": variables})
    }
}

async fn upgrade(
    State(connector): State<Arc<Connector>>,
    headers: HeaderMap,
    socket: WebSocketUpgrade,
) -> impl IntoResponse {
    let has_login = headers.contains_key(header::AUTHORIZATION);
    socket.on_upgrade(move |socket| connector.serve(socket, has_login))
}

async fn request(
    State(connector): State<Arc<Connector>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    connector.respond(&method, &uri, &headers, &body)
}

struct Relay(Arc<Connector>);

impl Relay {
    fn event(&self, step: &Value) -> Value {
        let mut event = json!({"message_type": "text", "text": "", "source": {
            "platform": "telegram", "chat_id": "100", "chat_type": "dm", "user_id": "100", "user_name": "Ann"}});
        merge(&mut event, &step["event"]);
        if let Some(option) = step.get("press") {
            let prompt = step.get("prompt").cloned();
            let prompt = prompt.unwrap_or_else(|| self.0.seen().prompt.clone());
            event["prompt_response"] = json!({"prompt_id": prompt, "option_id": option});
        }
        let number = Connector::next(&self.0.last_message);
        if event.get("message_id").is_none() {
            event["message_id"] = format!("e{number}").into();
        }
        event
    }
}

impl Servers for Relay {
    const APP: &'static str = "relay";
    const SENT: &'static str = "frames";
    const LOGGERS: &'static [&'static str] = &[
        "gateway.relay",
        "gateway.relay.adapter",
        "gateway.relay.ws_transport",
        "gateway.relay.adapter_inbound_media",
    ];

    async fn start(case: &Value, folder: &Path) -> Self {
        let port = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let usual = json!({"telegram": {}});
        let apps = case.get("apps").unwrap_or(&usual).as_object().unwrap();
        let apps = apps.iter().map(|(name, more)| {
            let mut descriptor = json!({"contract_version": 1, "platform": name});
            merge(&mut descriptor, &app(name));
            merge(&mut descriptor, more);
            (name.clone(), descriptor)
        });
        let connector = Arc::new(Connector {
            case: case.clone(),
            apps: apps.collect(),
            home: folder.join("home"),
            port: port.local_addr().unwrap().port(),
            seen: Mutex::new(Seen {
                fails: results(&case["fails"]),
                http: results(&case["http"]),
                ..Seen::default()
            }),
            sockets: Mutex::default(),
            last_socket: AtomicU32::default(),
            last_id: AtomicU32::default(),
            last_message: AtomicU32::default(),
            is_away: AtomicBool::default(),
            refuses: AtomicBool::new(case["refuses"] == true),
        });
        let router = Router::new()
            .route("/relay", any(upgrade))
            .fallback(request)
            .with_state(Arc::clone(&connector));
        tokio::spawn(async move { axum::serve(port, router).await });
        Self(connector)
    }

    fn address(&self) -> Option<(&'static str, String)> {
        Some(("CONNECTOR", format!("127.0.0.1:{}", self.0.port)))
    }

    fn variables(&self) -> Value {
        let apps = || self.0.apps.keys();
        let bots: Map<_, _> = apps()
            .map(|app| (app.clone(), json!({"botId": format!("bot-{app}")})))
            .collect();
        json!({
            "GATEWAY_RELAY_URL": format!("ws://127.0.0.1:{}/relay", self.0.port),
            "GATEWAY_RELAY_ID": ID,
            "GATEWAY_RELAY_SECRET": "5".repeat(64),
            "GATEWAY_RELAY_DELIVERY_KEY": "d".repeat(64),
            "GATEWAY_RELAY_PLATFORMS": apps().cloned().collect::<Vec<_>>().join(","),
            "GATEWAY_RELAY_BOT_IDS": Value::Object(bots).to_string(),
        })
    }

    fn environment(&self) -> Vec<(&'static str, String)> {
        vec![("NO_PROXY", "127.0.0.1,localhost".to_owned())]
    }

    async fn act(&self, step: &Value) {
        let connector = &self.0;
        let with_buffer = |mut frame: Value| {
            if let Some(id) = step.get("buffer") {
                frame["bufferId"] = id.clone();
            }
            frame
        };
        if step.get("event").is_some() || step.get("press").is_some() {
            let event = self.event(step);
            connector.tell(&with_buffer(json!({"type": "inbound", "event": event})));
        } else if let Some(more) = step.get("forward") {
            let mut forward = json!({"platform": "discord", "botId": "bot-discord", "method": "POST", "path": "/", "headers": []});
            merge(&mut forward, more);
            let body = forward.as_object_mut().unwrap().shift_remove("body");
            forward["bodyB64"] = base64::encode_block(body.unwrap().to_string().as_bytes()).into();
            connector.tell(&with_buffer(
                json!({"type": "passthrough_forward", "forward": forward}),
            ));
        } else if let Some(frame) = step.get("frame") {
            connector.tell(frame);
        } else if step.get("calls").is_some() {
            // The first frame of a slow bot can come later.
            let wanted = connector.calls_of_hermes();
            let began = Instant::now();
            while connector.seen().calls.len() < wanted && began.elapsed() < PATIENCE {
                sleep(A_MOMENT).await;
            }
            let mut seen = connector.seen();
            let calls = std::mem::take(&mut seen.calls);
            seen.frames.push(json!({"calls": calls}));
        } else if step.get("homes").is_some() {
            let homes = connector.homes();
            connector.seen().frames.push(homes);
        } else if let Some(params) = step.get("link") {
            let request = json!({"protocol": 1, "verb": "relay-link", "params": params});
            let answer: Value =
                serde_json::from_str(&control_line(&connector.home, &request).await).unwrap();
            let linked = json!({"link": answer["result"]});
            connector.seen().frames.push(linked);
        } else if let Some(close) = step.get("close") {
            let code = u16::try_from(close[0].as_u64().unwrap()).unwrap();
            connector.say(&closing(code, close[1].as_str().unwrap()));
        } else if let Some(state) = step.get("relay") {
            connector.is_away.store(state == "goes", Ordering::Relaxed);
            connector
                .refuses
                .store(state == "refuses", Ordering::Relaxed);
            if state == "goes" {
                connector.say(&closing(1001, ""));
            }
        }
        // Nothing may come in this time.
        if let Some(seconds) = step["waits"].as_u64() {
            sleep(Duration::from_secs(seconds)).await;
        }
    }

    fn sent(&self) -> Vec<Value> {
        self.0.seen().frames.clone()
    }

    fn sent_count(&self) -> usize {
        self.0.seen().frames.len()
    }

    /// Each sign that the agent typed. The time decides which one comes first.
    fn more(&self, case: &Value) -> Value {
        let mut typing = self.0.seen().typing.clone();
        if let Some(by_chance) = case["by_chance"].as_array() {
            let folder = self.0.home.parent().unwrap().to_str().unwrap();
            let text = |own: &Value| Some(own["content"].as_str()?.replace(folder, "HOME"));
            typing.retain(|own| !by_chance.contains(&text(own).into()));
        }
        let wanted = case["typing"].as_array().unwrap();
        typing.sort_by_key(|own| wanted.iter().position(|other| other == own));
        json!({"typing": typing})
    }

    fn clean(&self, mut text: String) -> String {
        static RANDOM: LazyLock<[(Regex, &str); 5]> = LazyLock::new(|| {
            [
                (r#"relay_media_\w+?(?P<end>[."_]|$)"#, "relay_media_0$end"),
                (r"\b\d{8}_\d{6}_[0-9a-f]{8}\b", "SESSION"),
                (r"\b\d{4}-\d\d-\d\d \d\d:\d\d\b", "TIME"),
                (r"(?P<start>retrying in )\d+\.\d", "${start}0.0"),
                // The stand-in for the model numbers the requests, and the one of Hermes does not.
                (r"^call_\d+_(?P<place>\d+)$", "call_$place"),
            ]
            .map(|(changing, same)| (Regex::new(changing).unwrap(), same))
        });
        for (changing, same) in &*RANDOM {
            text = changing.replace_all(&text, *same).into_owned();
        }
        text.replace(&self.0.port.to_string(), "PORT")
    }
}

/// The connector gets the same frames, the model the same texts, and the log the same warnings as with Hermes.
#[tokio::test(flavor = "multi_thread")]
async fn a_talk_through_relay_goes_as_with_hermes() {
    talks::go_as_with_hermes::<Relay>(SAVED, 78).await;
}

/// The differences that are still there. Each step with one says what it is.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "in Slack, the words of the agent can come after the card with its tools"]
async fn an_open_difference_is_gone() {
    talks::have_no_open_difference::<Relay>(SAVED).await;
}
