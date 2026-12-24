//! The live connection does what `slack_bolt` did with the same messages of a server. The results of `slack_bolt` are
//! saved. `test-kit/slack/live.py` makes them, and tells what the steps mean.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use crate::{
    app::{App, Message as Heard, Name, Problem, Wants},
    client::{Client, Settings, TIME_LIMIT},
    socket::Socket,
};
use futures_util::{SinkExt, StreamExt, future::join_all};
use serde_json::{Map, Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{Notify, mpsc},
    time::{sleep, timeout},
};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{Message, handshake::derive_accept_key, protocol::Role},
};

const RECORDED: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../test-kit/slack/live.json"
);

const INTERVAL: Duration = Duration::from_secs(1);

#[tokio::test(flavor = "multi_thread")]
async fn the_live_connection_is_that_of_the_python_library() {
    let recorded = std::fs::read_to_string(RECORDED).unwrap();
    let recorded: Value = serde_json::from_str(&recorded).unwrap();
    let cases = recorded.as_object().unwrap();
    let all = cases.iter().map(|(name, case)| async move {
        let seen = play(case).await;
        let mut wanted = case["result"].clone();
        if case["auth"].is_null() {
            // `slack_bolt` asks for each message until the first answer is there. One time is enough.
            let calls = wanted["calls"].as_array_mut().unwrap();
            calls.dedup_by(|next, call| next == call && next[0] == "auth.test");
        }
        (seen != wanted).then(|| format!("{name}\n  Hermes: {wanted}\n  Rust:   {seen}"))
    });
    let wrong: Vec<_> = join_all(all).await.into_iter().flatten().collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(cases.len() > 50, "only {} cases", cases.len());
}

/// Slack takes an address one time. `slack_sdk` tries the same one again and again.
#[tokio::test]
async fn a_refused_connection_gets_a_new_address() {
    let server = Server::start(json!({"refuse": 1})).await;
    let socket = Socket::start(
        client(&server, "xoxb-1"),
        "xapp-1",
        Arc::new(App::new(client(&server, "xoxb-1"))),
        INTERVAL,
    );
    server.until(|seen| !seen.connections.is_empty()).await;
    let calls = server.seen.lock().unwrap().calls.len();
    assert_eq!(calls, 2);
    socket.close().await;
    assert!(socket.is_finished() && !socket.is_connected());
}

#[derive(Default)]
pub(super) struct Seen {
    calls: Vec<Value>,
    pub(super) connections: Vec<Connection>,
    heard: Vec<Value>,
}

pub(super) struct Connection {
    ticket: String,
    pub(super) frames: Vec<Value>,
    pings: u32,
    pub(super) orders: mpsc::UnboundedSender<Order>,
}

pub(super) enum Order {
    Send(String),
    Close,
    Drop,
    Mute,
}

pub(super) struct Server {
    pub(super) host: String,
    script: Mutex<Value>,
    pub(super) seen: Mutex<Seen>,
    changed: Notify,
}

async fn play(case: &Value) -> Value {
    let server = Server::start(json!({"open": case["open"], "auth": case["auth"]})).await;
    let token = case["token"].as_str().unwrap_or("xoxb-1");
    let client = client(&server, token);
    let app = App::new(client.clone());
    for listener in case["listeners"].as_array().unwrap() {
        listen(&app, listener, &server);
    }
    let socket = Socket::start(client, "xapp-1", Arc::new(app), INTERVAL);
    let mut connected = Vec::new();
    let mut here = 0;
    let steps = ["steps", "after"]
        .into_iter()
        .filter_map(|name| case[name].as_array());
    for step in steps.flatten() {
        let what = &step[1];
        let count = usize::try_from(what.as_u64().unwrap_or_default()).unwrap();
        let order = |order| {
            let seen = server.seen.lock().unwrap();
            seen.connections[here - 1].orders.send(order).ok();
        };
        match step[0].as_str().unwrap() {
            "connect" => {
                here += 1;
                server.until(|seen| seen.connections.len() >= here).await;
            }
            "send" => order(Order::Send(
                what.as_str()
                    .map_or_else(|| what.to_string(), str::to_owned),
            )),
            "frames" => {
                let is_ready = |seen: &Seen| seen.connections[here - 1].frames.len() >= count;
                server.until(is_ready).await;
            }
            "heard" => server.until(|seen| seen.heard.len() >= count).await,
            "close" => order(Order::Close),
            "drop" => order(Order::Drop),
            "mute" => order(Order::Mute),
            "rest" => sleep(Duration::from_secs_f64(what.as_f64().unwrap())).await,
            "connected" => connected.push(socket.is_connected()),
            "stop" => socket.close().await,
            other => panic!("no step {other}"),
        }
    }
    let seen = server.seen.lock().unwrap();
    let connections = seen.connections.iter();
    let connections: Vec<_> = connections
        .map(|one| json!({"ticket": one.ticket, "frames": one.frames}))
        .collect();
    let mut result = json!({
        "calls": seen.calls,
        "connections": connections,
        "heard": seen.heard,
        "connected": connected,
    });
    if case["result"].get("pings").is_some() {
        result["pings"] = (seen.connections[0].pings >= 3).into();
    }
    result
}

fn client(server: &Server, token: &str) -> Client {
    Client::new(Settings {
        token,
        agent: "HermesAgent/1.0.8",
        proxy: None,
        base: &format!("http://{}/api/", server.host),
        limit: TIME_LIMIT,
    })
    .unwrap()
}

fn listen(app: &App, listener: &Value, server: &Arc<Server>) {
    let name = match listener["is"].as_str() {
        Some(name) => Name::Is(name.to_owned()),
        None => Name::Has(listener["has"].as_str().unwrap().parse().unwrap()),
    };
    let wants = match listener["wants"].as_str().unwrap() {
        "event" => Wants::Event(name),
        "command" => Wants::Command(name),
        "action" => Wants::Action(name),
        _ => Wants::View(name),
    };
    let own = listener["name"].as_str().unwrap().to_owned();
    let does = listener["does"].as_str().unwrap().to_owned();
    let server = Arc::clone(server);
    app.listen(&own.clone(), wants, move |heard| {
        let heard_this = json!([own, heard.payload()]);
        server.change(|seen| seen.heard.push(heard_this));
        act(does.clone(), heard)
    });
}

async fn act(does: String, mut heard: Heard) -> Result<(), Problem> {
    let mut say = |answer: Value| match answer {
        Value::Object(answer) => heard.ack.send(answer),
        _ => heard.ack.send(Map::new()),
    };
    let rest = |seconds| sleep(Duration::from_secs_f64(seconds));
    match does.as_str() {
        "ack" => say(json!({})),
        "text" => say(json!({"text": "only you", "response_type": "ephemeral"})),
        "text_text" => {
            say(json!({"text": "one"}));
            rest(0.2).await;
            say(json!({"text": "two"}));
        }
        "errors" => say(json!({"response_action": "errors", "errors": {"code": "wrong"}})),
        "late" | "late_fail" => {
            rest(0.5).await;
            say(json!({}));
            if does == "late_fail" {
                rest(0.2).await;
                return Err("no".into());
            }
        }
        "slow" => {
            rest(1.5).await;
            say(json!({}));
        }
        "too_late" => {
            rest(3.5).await;
            say(json!({}));
        }
        "fail" => return Err("no".into()),
        _ => {}
    }
    Ok(())
}

impl Server {
    pub(super) async fn start(script: Value) -> Arc<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = Arc::new(Self {
            host: listener.local_addr().unwrap().to_string(),
            script: Mutex::new(script),
            seen: Mutex::default(),
            changed: Notify::new(),
        });
        tokio::spawn({
            let server = Arc::clone(&server);
            async move {
                loop {
                    let (socket, _) = listener.accept().await.unwrap();
                    tokio::spawn(Arc::clone(&server).talk(socket));
                }
            }
        });
        server
    }

    fn change<T>(&self, change: impl FnOnce(&mut Seen) -> T) -> T {
        let done = change(&mut self.seen.lock().unwrap());
        self.changed.notify_waiters();
        done
    }

    pub(super) async fn until(&self, is_ready: impl Fn(&Seen) -> bool) {
        let wait = async {
            loop {
                let changed = self.changed.notified();
                if is_ready(&self.seen.lock().unwrap()) {
                    return;
                }
                changed.await;
            }
        };
        timeout(Duration::from_secs(20), wait).await.unwrap();
    }

    /// The next answer of a list, if the case has one.
    fn scripted(&self, list: &str) -> Option<Value> {
        let mut script = self.script.lock().unwrap();
        let answers = script[list].as_array_mut()?;
        (!answers.is_empty()).then(|| answers.remove(0))
    }

    async fn talk(self: Arc<Self>, mut socket: TcpStream) {
        loop {
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                let Ok(byte) = socket.read_u8().await else {
                    return;
                };
                head.push(byte);
            }
            let head = String::from_utf8(head).unwrap();
            let target = head.split(' ').nth(1).unwrap();
            let target = url::Url::parse(&format!("http://x{target}")).unwrap();
            let query: HashMap<_, _> = target.query_pairs().into_owned().collect();
            let header = |wanted: &str| {
                let mut lines = head.lines().filter_map(|line| line.split_once(": "));
                let line = lines.find(|(name, _)| name.eq_ignore_ascii_case(wanted));
                line.map(|(_, value)| value.to_owned())
            };
            if target.path() == "/link" {
                let refuse = self.script.lock().unwrap()["refuse"].take();
                if refuse.is_null() {
                    let accept = derive_accept_key(header("Sec-WebSocket-Key").unwrap().as_bytes());
                    let answer = format!(
                        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
                    );
                    socket.write_all(answer.as_bytes()).await.unwrap();
                    return self.link(socket, query["ticket"].clone()).await;
                }
                let answer = "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n";
                socket.write_all(answer.as_bytes()).await.unwrap();
                continue;
            }
            let method = target.path().trim_start_matches("/api/");
            let call = json!([method, header("Authorization"), query]);
            let is_open = method == "apps.connections.open";
            let ticket = self.change(|seen| {
                seen.calls.push(call);
                seen.connections.len() + 1
            });
            let host = &self.host;
            let answer = self.scripted(if is_open { "open" } else { "auth" });
            let answer = answer.unwrap_or_else(|| {
                if is_open {
                    json!({"ok": true, "url": format!("ws://{host}/link?ticket={ticket}")})
                } else {
                    json!({"ok": true, "user_id": "U_BOT", "bot_id": "B_BOT", "team_id": "T1", "user": "hermes"})
                }
            });
            let (status, more, answer) = match answer.as_str() {
                Some("drop") => return,
                Some(error) => (
                    "429 Too Many Requests",
                    "Retry-After: 1\r\n",
                    json!({"ok": false, "error": error}),
                ),
                None => ("200 OK", "", answer),
            };
            let answer = answer.to_string();
            let length = answer.len();
            let answer = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n{more}Content-Length: {length}\r\n\r\n{answer}"
            );
            socket.write_all(answer.as_bytes()).await.unwrap();
        }
    }

    async fn link(&self, socket: TcpStream, ticket: String) {
        let mut socket = WebSocketStream::from_raw_socket(socket, Role::Server, None).await;
        let (orders, mut todo) = mpsc::unbounded_channel();
        let here = self.change(|seen| {
            let (frames, pings) = (Vec::new(), 0);
            seen.connections.push(Connection {
                ticket,
                frames,
                pings,
                orders,
            });
            seen.connections.len() - 1
        });
        loop {
            tokio::select! {
                order = todo.recv() => match order {
                    Some(Order::Send(text)) => socket.send(Message::text(text)).await.unwrap(),
                    Some(Order::Close) => socket.close(None).await.unwrap(),
                    Some(Order::Drop) | None => return,
                    // The connection stays open, and nobody reads it.
                    Some(Order::Mute) => std::future::pending().await,
                },
                word = socket.next() => match word {
                    Some(Ok(Message::Text(text))) => {
                        let frame = serde_json::from_str(&text).unwrap();
                        self.change(|seen| seen.connections[here].frames.push(frame));
                    }
                    Some(Ok(Message::Ping(_))) => self.change(|seen| seen.connections[here].pings += 1),
                    Some(Ok(_)) => {}
                    Some(Err(_)) | None => return,
                }
            }
        }
    }
}
