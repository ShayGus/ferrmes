//! An isolated connector. HTTP and WebSocket routes share the same origin.

use crate::relay::{http::wire_json, socket::options};
use axum::{
    Router,
    body::{Body, to_bytes},
    extract::{Request, State},
    http::{
        HeaderMap, Response,
        header::{AUTHORIZATION, SEC_WEBSOCKET_KEY},
    },
};
use hyper::upgrade::{OnUpgrade, Upgraded};
use hyper_util::rt::TokioIo;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    net::TcpListener,
    sync::{mpsc, oneshot},
    task::JoinHandle,
    time::timeout,
};
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use yawc::{Role, WebSocket};

pub(super) type Peer = WebSocket<TokioIo<Upgraded>>;

pub(super) struct Call {
    pub method: String,
    pub path: String,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Call {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(|value| value.to_str().unwrap())
    }

    pub fn project(&self, token: &str) -> Value {
        let credential = match self.header(AUTHORIZATION.as_str()) {
            Some(value) if value == format!("Bearer {token}") => "identity",
            Some(value) if value.starts_with("Bearer ") => "upgrade",
            Some(_) => panic!("unexpected authentication type"),
            None => "none",
        };
        json!({
            "method":self.method,"path":self.path,"credential":credential,"accept":self.header("accept"),
            "content_type":self.header("content-type"),"body":String::from_utf8_lossy(&self.body)
        })
    }
}

struct Connector {
    replies: Mutex<VecDeque<Value>>,
    calls: Mutex<Vec<Call>>,
    upgrades: mpsc::UnboundedSender<(Call, OnUpgrade)>,
    extension: Option<String>,
    delayed: Mutex<Option<(oneshot::Sender<()>, oneshot::Receiver<()>)>>,
}

async fn handle(State(state): State<Arc<Connector>>, mut request: Request) -> Response<Body> {
    let upgrade = request.headers().get(SEC_WEBSOCKET_KEY).cloned();
    let socket = upgrade.as_ref().map(|_| hyper::upgrade::on(&mut request));
    let (parts, body) = request.into_parts();
    let call = Call {
        method: parts.method.to_string(),
        path: parts.uri.path().into(),
        headers: parts.headers,
        body: to_bytes(body, 27 * 1024 * 1024).await.unwrap().to_vec(),
    };
    if let (Some(key), Some(socket)) = (upgrade, socket)
        && call.path == "/relay"
    {
        let mut response = Response::builder()
            .status(101)
            .header("Connection", "Upgrade")
            .header("Upgrade", "websocket")
            .header("Sec-WebSocket-Accept", derive_accept_key(key.as_bytes()));
        if let Some(extension) = &state.extension {
            response = response.header("Sec-WebSocket-Extensions", extension);
        }
        let _delivered = state.upgrades.send((call, socket));
        return response.body(Body::empty()).unwrap();
    }
    state.calls.lock().unwrap().push(call);
    let delayed = state.delayed.lock().unwrap().take();
    if let Some((arrived, release)) = delayed {
        arrived.send(()).unwrap();
        release.await.unwrap();
    }
    let reply = state
        .replies
        .lock()
        .unwrap()
        .pop_front()
        .unwrap_or_else(|| json!([500, "unexpected request"]));
    let code: u16 = serde_json::from_value(reply[0].clone()).unwrap();
    let text = reply[1]
        .as_str()
        .map_or_else(|| wire_json(&reply[1]), str::to_owned);
    let mut builder = Response::builder().status(code);
    if let Some(headers) = reply[2].as_object() {
        for (key, value) in headers {
            builder = builder.header(key.as_str(), value.as_str().unwrap());
        }
    }
    builder.body(Body::from(text)).unwrap()
}

pub(super) struct Server {
    pub base: String,
    state: Arc<Connector>,
    upgrades: mpsc::UnboundedReceiver<(Call, OnUpgrade)>,
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl Server {
    pub async fn start(extension: Option<&str>) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (stop, closed) = oneshot::channel();
        let (events, upgrades) = mpsc::unbounded_channel();
        let state = Arc::new(Connector {
            replies: Mutex::default(),
            calls: Mutex::default(),
            upgrades: events,
            extension: extension.map(str::to_owned),
            delayed: Mutex::default(),
        });
        let app = Router::new()
            .fallback(handle)
            .with_state(Arc::clone(&state));
        let task = tokio::spawn(async move {
            axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _stopped = closed.await;
                })
                .await
                .unwrap();
        });
        Self {
            base,
            state,
            upgrades,
            stop,
            task,
        }
    }

    pub fn queue(&self, replies: &Value) {
        let mut queue = self.state.replies.lock().unwrap();
        for reply in replies.as_array().into_iter().flatten() {
            queue.push_back(reply.clone());
        }
    }

    pub fn calls(&self) -> Vec<Call> {
        std::mem::take(&mut *self.state.calls.lock().unwrap())
    }

    pub fn delay_next_http(&self) -> (oneshot::Receiver<()>, oneshot::Sender<()>) {
        let (arrived, requested) = oneshot::channel();
        let (resume, release) = oneshot::channel();
        *self.state.delayed.lock().unwrap() = Some((arrived, release));
        (requested, resume)
    }

    pub async fn accept(&mut self) -> (Call, Peer) {
        let (call, upgrade) = timeout(Duration::from_secs(5), self.upgrades.recv())
            .await
            .unwrap()
            .unwrap();
        let stream = TokioIo::new(upgrade.await.unwrap());
        let socket = WebSocket::from_stream_with_extensions(
            stream,
            Role::Server,
            self.state.extension.as_deref(),
            options(),
        )
        .unwrap();
        (call, socket)
    }

    pub async fn finish(self) {
        self.stop.send(()).unwrap();
        self.task.await.unwrap();
        assert!(
            self.state.replies.lock().unwrap().is_empty(),
            "unused connector responses"
        );
    }
}
