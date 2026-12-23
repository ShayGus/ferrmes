//! What the tests need around the program: a home, a client, and an agent that follows a script.

use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpStream, UnixStream},
    time::timeout,
};
use tokio_tungstenite::{
    WebSocketStream, client_async_with_config,
    tungstenite::{
        self, Message, client::IntoClientRequest, http::HeaderValue, protocol::WebSocketConfig,
    },
};

/// Much more than each step needs. A test that waits so long has failed.
const PATIENCE: Duration = Duration::from_secs(20);
/// The time between two looks at something that gives no signal.
pub const A_MOMENT: Duration = Duration::from_millis(5);

/// Takes the place of Hermes. The text of a message says what it does.
const AGENT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/gateway/agent.py");

/// The end of a test that waits for something that does not come.
pub async fn soon<T>(work: impl Future<Output = T>) -> T {
    timeout(PATIENCE, work).await.expect("this takes too long")
}

/// A new home and the gateway that serves it. Both go away at the end of the test.
pub struct Gateway {
    /// Removes the home at the end.
    _folder: TempDir,
    home: PathBuf,
    pub process: Child,
}

impl Gateway {
    pub async fn start() -> Self {
        Self::start_with("home", "", &[]).await
    }

    /// Starts the program and waits until the control socket answers.
    pub async fn start_with(home: &str, config: &str, options: &[&str]) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().join(home);
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("config.yaml"), config).unwrap();
        let process = command(&home).args(options).spawn().unwrap();
        let gateway = Self {
            _folder: folder,
            home,
            process,
        };
        gateway.wait_for_the_socket().await;
        gateway
    }

    /// Waits until the program takes connections. The file of the socket exists a moment before that.
    pub async fn wait_for_the_socket(&self) {
        soon(async {
            while UnixStream::connect(self.socket_path()).await.is_err() {
                tokio::time::sleep(A_MOMENT).await;
            }
        })
        .await;
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// The path of the control socket: in the home, or the path that a file in the home names.
    pub fn socket_path(&self) -> PathBuf {
        match std::fs::read_to_string(self.home.join("gateway.sock.path")) {
            Ok(path) => path.into(),
            Err(_) => self.home.join("gateway.sock"),
        }
    }

    /// Sends one line to the control socket and returns the line that comes back.
    pub async fn control(&self, request: &Value) -> Value {
        soon(async {
            let mut socket = UnixStream::connect(self.socket_path()).await.unwrap();
            socket
                .write_all(format!("{request}\n").as_bytes())
                .await
                .unwrap();
            let mut reply = String::new();
            socket.read_to_string(&mut reply).await.unwrap();
            serde_json::from_str(&reply).unwrap()
        })
        .await
    }

    pub async fn identity(&self) -> Value {
        self.control(&json!({"protocol": 1, "verb": "identify"}))
            .await["result"]
            .take()
    }

    /// The request for a ticket, as `hermes` sends it.
    pub async fn ticket_request(&self) -> Value {
        let identity = self.identity().await;
        json!({"protocol": 1, "id": 1, "verb": "session-ticket", "params": {
            "profile_id": identity["served_profiles"][0]["profile_id"],
            "instance_id": identity["instance_id"],
            "purpose": "interactive",
        }})
    }

    /// Asks for a ticket and opens the WebSocket with it.
    pub async fn connect(&self) -> Client {
        let identity = self.identity().await;
        let mut reply = self.control(&self.ticket_request().await).await;
        let ticket = reply["result"]["ticket"].take();
        let origin = identity["api_origin"].as_str().unwrap();
        let mut client = Client::open(origin, ticket.as_str(), &[]).await.unwrap();
        assert_eq!(client.next().await["params"]["type"], "gateway.ready");
        client
    }

    pub fn send_signal(&self, signal: rustix::process::Signal) {
        let pid = self.process.id().try_into().unwrap();
        rustix::process::kill_process(rustix::process::Pid::from_raw(pid).unwrap(), signal)
            .unwrap();
    }

    /// Waits until the program ends.
    pub async fn wait(&mut self) -> ExitStatus {
        soon(async {
            loop {
                if let Some(status) = self.process.try_wait().unwrap() {
                    return status;
                }
                tokio::time::sleep(A_MOMENT).await;
            }
        })
        .await
    }

    /// The content of `gateway_state.json`.
    pub fn state(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.home.join("gateway_state.json")).unwrap())
            .unwrap()
    }
}

impl Drop for Gateway {
    fn drop(&mut self) {
        // It fails only when the program has ended.
        self.process.kill().ok();
        self.process.wait().ok();
    }
}

/// The command that starts a gateway for a home, without the settings of the person who runs the tests.
pub fn command(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ferrmes"));
    command
        .args(["--profile", "default", "gateway", "run", "--quiet"])
        .env_clear()
        .env("HERMES_HOME", home)
        .env("FERRMES_AGENT", AGENT)
        // A home with a long path has its socket there. The folder goes away with the home.
        .env("TMPDIR", home.parent().unwrap())
        .stdin(Stdio::null());
    command
}

/// The WebSocket of one client.
pub struct Client {
    socket: WebSocketStream<TcpStream>,
    last_id: u64,
    /// Events that came while the client waited for an answer.
    events: VecDeque<Value>,
}

impl Client {
    pub async fn open(
        origin: &str,
        ticket: Option<&str>,
        headers: &[(&'static str, &str)],
    ) -> Result<Self, tungstenite::Error> {
        let host = origin.strip_prefix("http://").unwrap();
        let mut request = format!("ws://{host}/api/ws").into_client_request().unwrap();
        if let Some(ticket) = ticket {
            let protocols = format!("hermes-gateway-v1, hermes-gateway-ticket.{ticket}");
            let protocols = HeaderValue::from_str(&protocols).unwrap();
            request
                .headers_mut()
                .insert("sec-websocket-protocol", protocols);
        }
        for &(name, value) in headers {
            request
                .headers_mut()
                .insert(name, HeaderValue::from_str(value).unwrap());
        }
        let stream = TcpStream::connect(host).await.unwrap();
        let no_limits = WebSocketConfig::default()
            .max_message_size(None)
            .max_frame_size(None);
        let (socket, _) = soon(client_async_with_config(request, stream, Some(no_limits))).await?;
        Ok(Self {
            socket,
            last_id: 0,
            events: VecDeque::new(),
        })
    }

    /// The next frame, or `null` when the gateway closed the connection.
    async fn next(&mut self) -> Value {
        match soon(self.socket.next()).await {
            Some(Ok(Message::Text(text))) => serde_json::from_str(&text).unwrap(),
            Some(Ok(Message::Close(_)) | Err(_)) | None => Value::Null,
            Some(Ok(other)) => panic!("not a text frame: {other:?}"),
        }
    }

    /// Sends a request and returns the whole answer.
    pub async fn call(&mut self, method: &str, params: Value) -> Value {
        let mut request = json!({"method": method});
        request["params"] = params;
        self.call_raw(&request.to_string()).await
    }

    /// Sends a request as text. The text is a JSON object without an `id`.
    pub async fn call_raw(&mut self, request: &str) -> Value {
        self.last_id += 1;
        let request = format!(
            r#"{{"jsonrpc":"2.0","id":{},{}"#,
            self.last_id,
            &request[1..]
        );
        self.socket.send(Message::text(request)).await.unwrap();
        loop {
            let frame = self.next().await;
            if frame["id"] == self.last_id {
                return frame;
            }
            assert_eq!(frame["method"], "event", "{frame}");
            self.events.push_back(frame);
        }
    }

    /// The `params` of the next event, or `null` when the gateway closed the connection.
    pub async fn event(&mut self) -> Value {
        match self.events.pop_front() {
            Some(mut event) => event["params"].take(),
            None => self.next().await["params"].take(),
        }
    }

    /// Reads the events until the gateway closes the connection.
    pub async fn read_to_the_end(&mut self) {
        while !self.event().await.is_null() {}
    }

    /// Waits for an event of this type and returns its `payload`.
    pub async fn event_of_type(&mut self, kind: &str) -> Value {
        loop {
            let mut event = self.event().await;
            assert!(!event.is_null(), "the connection closed before `{kind}`");
            if event["type"] == kind {
                return event["payload"].take();
            }
        }
    }

    /// Opens a chat and returns its name.
    pub async fn new_chat(&mut self) -> String {
        self.new_chat_of("request-1", "cli").await
    }

    /// Opens a chat for one kind of `hermes` command and returns its name.
    pub async fn new_chat_of(&mut self, request_id: &str, source: &str) -> String {
        let params = json!({"request_id": request_id, "source": source, "cwd": "/"});
        let answer = self.call("session.create", params).await;
        answer["result"]["session_id"].as_str().unwrap().to_owned()
    }

    /// Watches a chat that exists. Returns all that the client needs to show it.
    pub async fn resume(&mut self, chat: &str) -> Value {
        let params = json!({"session_id": chat});
        self.call("session.resume", params).await["result"].take()
    }

    /// Sends a message, and returns the answer to the request.
    pub async fn send(&mut self, chat: &str, id: &str, text: &str) -> Value {
        let params = json!({"session_id": chat, "input_id": id, "text": text});
        self.call("prompt.submit", params).await
    }

    /// Sends a message, waits for the end of its turn, and returns the receipt with the result.
    pub async fn ask(&mut self, chat: &str, text: &str) -> Value {
        let id = format!("message-{}", self.last_id);
        let params = json!({"session_id": chat, "submission_id": id, "text": text});
        let accepted = self.call("prompt.submit", params).await;
        let done = self.event_of_type("message.complete").await;
        assert_eq!(done["admission_id"], accepted["result"]["admission_id"]);
        self.receipt(chat, &done["admission_id"]).await
    }

    pub async fn receipt(&mut self, chat: &str, admission_id: &Value) -> Value {
        let params =
            json!({"session_id": chat, "admission_id": admission_id, "include_result": true});
        self.call("prompt.receipt", params).await["result"].take()
    }
}
