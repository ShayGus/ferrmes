//! What the tests need around the program: a model server, a home, and a client.

use std::{
    collections::VecDeque,
    convert::Infallible,
    fmt::Display,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

use axum::{
    Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use ferrmes_program_folder::Programs;
use futures_util::{SinkExt, StreamExt, stream};
use serde_json::{Value, json};
use socket2::SockRef;
use tempfile::TempDir;
use tokio::{
    io::AsyncReadExt,
    net::{TcpListener, TcpSocket, TcpStream, UnixStream},
    sync::Notify,
    time::timeout,
};
use tokio_tungstenite::{
    WebSocketStream, client_async_with_config,
    tungstenite::{
        self, Message, client::IntoClientRequest, http::HeaderValue, protocol::WebSocketConfig,
    },
};

/// Much more than each step needs, also on a busy computer. A test that waits so long has failed.
pub const PATIENCE: Duration = Duration::from_secs(60);
/// The time between two looks at something that gives no signal.
pub const A_MOMENT: Duration = Duration::from_millis(5);
/// The last line of a start in the log. It comes after the state `running` and after the hooks of the start.
pub const LAST_LINE: &str = "Press Ctrl+C to stop";

/// The end of a test that waits for something that does not come.
pub async fn soon<T>(work: impl Future<Output = T>) -> T {
    timeout(PATIENCE, work).await.expect("this takes too long")
}

pub enum Reply {
    /// The parts of an answer, in the stream form.
    Text(&'static [&'static str]),
    /// An answer of the scripted model in `test-kit/sessions/fake_llm.py`: a text, and calls with their arguments.
    Calls {
        text: String,
        calls: Vec<(String, String)>,
    },
    /// The parts of an answer that ends after [`Model::go_on`].
    Held(Vec<String>),
    /// The start of an answer, and its rest after [`Model::go_on`].
    Halves(&'static str, &'static str),
    /// The chat is too long for the model. It says so after [`Model::go_on`].
    TooLong,
    /// The start of an answer. Then the server closes the connection.
    CutOff(&'static str),
    /// An answer stopped by the output token limit.
    Truncated(&'static str),
    /// The start of an answer. Then nothing more comes.
    Stuck(&'static str),
    /// The `delta` of each chunk of an answer, and how it ends. The first answer begins after [`Model::go_on`].
    Deltas(Vec<Value>, End),
    /// These chunks of a stream. Then the server closes the connection.
    Chunks(&'static [&'static str]),
    /// No answer, but an HTTP status and a reason. The server asks for a short pause.
    Refused(StatusCode, &'static str),
    /// Exactly this body.
    Raw(StatusCode, String, End),
}

/// How an answer ends.
#[derive(Clone, Copy, PartialEq)]
pub enum End {
    /// With this `finish_reason`. It can be `null`.
    With(Option<&'static str>),
    /// The server closes the connection.
    Closed,
    /// The connection breaks.
    Reset,
    /// Nothing more comes.
    Stuck,
}

/// The chunk that says that the answer is complete.
const COMPLETE: &str = "data: {\"choices\": [{\"delta\": {}, \"finish_reason\": \"stop\"}]}\n\n";
const DONE: &str = "data: [DONE]\n\n";

#[derive(Clone)]
struct Script {
    replies: Arc<Mutex<VecDeque<Reply>>>,
    requests: Arc<Mutex<Vec<Value>>>,
    headers: Arc<Mutex<Vec<HeaderMap>>>,
    /// What each answer has in its headers too.
    more_headers: Arc<Mutex<HeaderMap>>,
    go_on: Arc<Notify>,
    /// The replies to requests that want no stream, if they have their own. After the last one, the server has an error.
    whole: Option<Arc<Mutex<VecDeque<Reply>>>>,
    titles: Arc<Mutex<VecDeque<String>>>,
    title_requests: Arc<Mutex<Vec<Value>>>,
    /// The names in the list of the models. `None`: the server has no list.
    models: Arc<Mutex<Option<&'static [&'static str]>>>,
}

impl Script {
    fn next_reply(&self, wants_stream: bool) -> Option<Reply> {
        if let Some(whole) = self.whole.as_ref().filter(|_| !wants_stream) {
            return whole.lock().unwrap().pop_front();
        }
        let reply = self.replies.lock().unwrap().pop_front();
        Some(reply.expect("the model gets more requests than the test wants"))
    }
}

/// A model server that gives the replies of a script and keeps all requests.
pub struct Model {
    base_url: String,
    script: Script,
}

impl Model {
    pub async fn start(replies: impl IntoIterator<Item = Reply>) -> Self {
        Self::start_with(replies, None).await
    }

    /// Starts a server that gives its replies only to requests that want a stream, as the one in
    /// `test-kit/gateway_oracle.py`. The other requests get those in `whole`.
    pub async fn start_for_streams(
        replies: impl IntoIterator<Item = Reply>,
        whole: impl IntoIterator<Item = Reply>,
    ) -> Self {
        Self::start_with(replies, Some(whole.into_iter().collect())).await
    }

    async fn start_with(
        replies: impl IntoIterator<Item = Reply>,
        whole: Option<VecDeque<Reply>>,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}/v1", listener.local_addr().unwrap());
        let script = Script {
            replies: Arc::new(Mutex::new(replies.into_iter().collect())),
            requests: Arc::default(),
            headers: Arc::default(),
            more_headers: Arc::default(),
            go_on: Arc::default(),
            whole: whole.map(|whole| Arc::new(Mutex::new(whole))),
            titles: Arc::default(),
            title_requests: Arc::default(),
            models: Arc::default(),
        };
        let router = Router::new()
            .route("/v1/chat/completions", post(answer_with_headers))
            .route("/v1/models", get(models))
            // A chat can be long.
            .layer(DefaultBodyLimit::disable())
            .with_state(script.clone());
        tokio::spawn(async move { axum::serve(listener, router).await });
        Self { base_url, script }
    }

    /// Lets a [`Reply::Held`] end, or a [`Reply::TooLong`] or [`Reply::Deltas`] begin.
    pub fn go_on(&self) {
        self.script.go_on.notify_one();
    }

    pub fn requests(&self) -> Vec<Value> {
        self.script.requests.lock().unwrap().clone()
    }

    pub fn has_models(&self, names: &'static [&'static str]) {
        *self.script.models.lock().unwrap() = Some(names);
    }

    /// The next question for a title gets this one.
    pub fn give_title(&self, title: &str) {
        self.script
            .titles
            .lock()
            .unwrap()
            .push_back(title.to_owned());
    }

    pub fn title_requests(&self) -> Vec<Value> {
        self.script.title_requests.lock().unwrap().clone()
    }

    /// The header with this name in each request.
    pub fn headers(&self, name: &str) -> Vec<Option<String>> {
        let headers = self.script.headers.lock().unwrap();
        let values = headers.iter().map(|headers| headers.get(name));
        values
            .map(|value| value.map(|value| value.to_str().unwrap().to_owned()))
            .collect()
    }

    /// Puts this header into all answers from now on.
    pub fn adds_header(&self, name: &'static str, value: &'static str) {
        let mut headers = self.script.more_headers.lock().unwrap();
        headers.insert(name, HeaderValue::from_static(value));
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// The messages of the last request as pairs of role and text.
    pub fn last_chat(&self) -> Vec<(String, String)> {
        let text = |value: &Value| value.as_str().unwrap().to_owned();
        let requests = self.requests();
        chat_in(requests.last().unwrap())
            .iter()
            .map(|message| (text(&message["role"]), text(&message["content"])))
            .collect()
    }
}

/// The path of the control socket of a gateway: in the home, or the path that a file in the home names.
fn socket_of(home: &Path) -> PathBuf {
    match std::fs::read_to_string(home.join("gateway.sock.path")) {
        Ok(path) => path.into(),
        Err(_) => home.join("gateway.sock"),
    }
}

/// Sends one line to the control socket of the gateway with this home, and returns the line that comes back.
pub async fn control_line(home: &Path, request: &Value) -> String {
    soon(async {
        // No `await` before the line is sent: the gateway waits only two seconds for it, and the other parts
        // of a test can hold this thread.
        let mut socket = std::os::unix::net::UnixStream::connect(socket_of(home)).unwrap();
        let line = format!("{request}\n");
        std::io::Write::write_all(&mut socket, line.as_bytes()).unwrap();
        socket.set_nonblocking(true).unwrap();
        let mut socket = UnixStream::from_std(socket).unwrap();
        let mut reply = String::new();
        socket.read_to_string(&mut reply).await.unwrap();
        reply
    })
    .await
}

/// The messages of a request without the system text. The scripts that save the answers of Hermes leave it out too.
pub fn chat_in(request: &Value) -> Vec<Value> {
    let messages = request["messages"].as_array().unwrap().iter();
    let messages = messages.filter(|message| message["role"] != "system");
    messages.cloned().collect()
}

/// Whether the request is the one for the title of a chat. It comes beside the turns, so no script of a turn has it.
pub fn wants_title(request: &Value) -> bool {
    request["response_format"]["json_schema"]["name"] == "session_title"
}

/// The answer to a request for a title. Without a title, the chat keeps the one from its first message.
pub fn title_answer(title: Option<&str>) -> axum::Json<Value> {
    let content = title.map_or_else(String::new, |title| json!({"title": title}).to_string());
    axum::Json(json!({
        "choices": [{"message": {"role": "assistant", "content": content}, "finish_reason": "stop"}],
    }))
}

async fn models(State(script): State<Script>) -> Response {
    let Some(names) = *script.models.lock().unwrap() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let names = names.iter().map(|name| json!({"id": name}));
    axum::Json(json!({"object": "list", "data": names.collect::<Vec<_>>()})).into_response()
}

async fn answer_with_headers(
    State(script): State<Script>,
    headers: HeaderMap,
    request: Bytes,
) -> Response {
    let request: Value = serde_json::from_slice(&request).unwrap();
    if wants_title(&request) {
        script.title_requests.lock().unwrap().push(request);
        let title = script.titles.lock().unwrap().pop_front();
        return title_answer(title.as_deref()).into_response();
    }
    script.headers.lock().unwrap().push(headers);
    let more = Arc::clone(&script.more_headers);
    let mut response = answer(script, request).await;
    response.headers_mut().extend(more.lock().unwrap().clone());
    response
}

async fn answer(script: Script, request: Value) -> Response {
    let wants_stream = request["stream"] == true;
    let number = {
        let mut requests = script.requests.lock().unwrap();
        requests.push(request);
        requests.len()
    };
    let Some(reply) = script.next_reply(wants_stream) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let delta = |delta: &Value| chunk(json!({"choices": [{"index": 0, "delta": delta}]}));
    let part = |text: &str| delta(&json!({"content": text}));
    let mut status = StatusCode::OK;
    let (parts, end): (Vec<String>, _) = match reply {
        Reply::Raw(other, body, end) => {
            status = other;
            (vec![body], end)
        }
        Reply::Calls { text, calls } => {
            let whole = whole_answer(number, &text, &calls);
            if !wants_stream {
                return axum::Json(whole).into_response();
            }
            (in_parts(&whole), End::Closed)
        }
        Reply::Refused(status, reason) => {
            let body = json!({"error": {"message": reason}}).to_string();
            return (status, [(header::RETRY_AFTER, "0.05")], body).into_response();
        }
        Reply::TooLong => {
            script.go_on.notified().await;
            let message = "This model's maximum context length is 200000 tokens. However, your messages resulted in 900000 tokens.";
            let body = json!({"error": {"message": message, "code": "context_length_exceeded"}});
            return (StatusCode::PAYLOAD_TOO_LARGE, axum::Json(body)).into_response();
        }
        Reply::Held(texts) => {
            // Many parts at once, because the answer is long.
            let parts: Vec<String> = texts
                .chunks(10)
                .map(|texts| texts.iter().map(|text| part(text)).collect())
                .collect();
            let parts = stream::iter(parts).chain(stream::once(async move {
                script.go_on.notified().await;
                COMPLETE.to_owned() + DONE
            }));
            let body = Body::from_stream(parts.map(Ok::<_, Infallible>));
            return ([(header::CONTENT_TYPE, "text/event-stream")], body).into_response();
        }
        Reply::Halves(start, rest) => {
            let (start, rest) = (part(start), part(rest));
            let parts = stream::once(async { start }).chain(stream::once(async move {
                script.go_on.notified().await;
                rest + COMPLETE + DONE
            }));
            let body = Body::from_stream(parts.map(Ok::<_, Infallible>));
            return ([(header::CONTENT_TYPE, "text/event-stream")], body).into_response();
        }
        Reply::Deltas(deltas, end) => {
            if number == 1 {
                script.go_on.notified().await;
            }
            (deltas.iter().map(delta).collect(), end)
        }
        Reply::Chunks(chunks) => (chunks.iter().copied().map(chunk).collect(), End::Closed),
        Reply::CutOff(text) => (vec![part(text)], End::Closed),
        Reply::Truncated(text) => (
            vec![
                chunk(
                    json!({"choices": [{"delta": {"content": text}, "finish_reason": "length"}]}),
                ),
                DONE.to_owned(),
            ],
            End::Closed,
        ),
        Reply::Stuck(text) => (vec![part(text)], End::Stuck),
        Reply::Text(texts) => {
            let usage = json!({"prompt_tokens": 100, "completion_tokens": 10,
                "prompt_tokens_details": {"cached_tokens": 40}});
            let mut parts: Vec<_> = texts.iter().copied().map(part).collect();
            parts.push(COMPLETE.to_owned());
            parts.push(chunk(json!({"choices": [], "usage": usage})));
            parts.push(DONE.to_owned());
            (parts, End::Closed)
        }
    };
    let kind = if wants_stream {
        "text/event-stream"
    } else {
        "application/json"
    };
    (status, [(header::CONTENT_TYPE, kind)], body_of(parts, end)).into_response()
}

fn body_of(parts: Vec<String>, end: End) -> Body {
    let mut parts: Vec<_> = parts.into_iter().map(Ok).collect();
    match end {
        End::With(reason) => {
            let last = json!({"choices": [{"delta": {}, "finish_reason": reason}]});
            parts.push(Ok(chunk(last) + DONE));
        }
        End::Reset => parts.push(Err(std::io::ErrorKind::ConnectionReset.into())),
        End::Closed | End::Stuck => {}
    }
    let parts = stream::iter(parts).then(async |part: std::io::Result<String>| {
        // A real model also needs time for its answer.
        tokio::time::sleep(Duration::from_millis(1)).await;
        part
    });
    if end == End::Stuck {
        Body::from_stream(parts.chain(stream::pending()))
    } else {
        Body::from_stream(parts)
    }
}

/// The answer to request `number`, as a whole.
fn whole_answer(number: usize, text: &str, calls: &[(String, String)]) -> Value {
    let mut message = json!({"role": "assistant", "content": text});
    let mut reason = "stop";
    if !calls.is_empty() {
        reason = "tool_calls";
        let calls = calls.iter().enumerate();
        let calls = calls.map(|(index, (name, arguments))| {
            json!({"id": format!("call_{number}_{index}"), "type": "function",
                "function": {"name": name, "arguments": arguments}})
        });
        message["tool_calls"] = calls.collect();
    }
    json!({
        "choices": [{"index": 0, "message": message, "finish_reason": reason}],
        "usage": {"prompt_tokens": 100 + number, "completion_tokens": 10, "total_tokens": 110 + number},
    })
}

/// The same answer in the stream form.
fn in_parts(whole: &Value) -> Vec<String> {
    let choice = &whole["choices"][0];
    let message = &choice["message"];
    let mut deltas = vec![json!({"role": "assistant", "content": ""})];
    let text = message["content"].as_str().unwrap();
    let words = text.split(' ').enumerate().map(|(index, word)| {
        let space = if index == 0 { "" } else { " " };
        json!({"content": format!("{space}{word}")})
    });
    deltas.extend(words.filter(|_| !text.is_empty()));
    let calls = message["tool_calls"].as_array().into_iter().flatten();
    for (index, call) in calls.enumerate() {
        let mut start = call.clone();
        start["index"] = index.into();
        let arguments = start["function"]["arguments"].take();
        start["function"]["arguments"] = "".into();
        deltas.push(json!({ "tool_calls": [start] }));
        let arguments: Vec<char> = arguments.as_str().unwrap().chars().collect();
        deltas.extend(arguments.chunks(40).map(|some| {
            let some: String = some.iter().collect();
            json!({"tool_calls": [{"index": index, "function": {"arguments": some}}]})
        }));
    }
    let deltas = deltas.into_iter();
    let parts = deltas.map(|delta| json!({"choices": [{"index": 0, "delta": delta}]}));
    let ends = [
        json!({"choices": [{"index": 0, "delta": {}, "finish_reason": choice["finish_reason"]}]}),
        json!({"choices": [], "usage": whole["usage"]}),
    ];
    let parts = parts.chain(ends).map(chunk);
    parts.chain([DONE.to_owned()]).collect()
}

fn chunk(data: impl Display) -> String {
    format!("data: {data}\n\n")
}

/// A new home and the gateway that serves it. Both go away at the end of the test.
pub struct Gateway {
    /// Removes the home at the end.
    _folder: TempDir,
    home: PathBuf,
    pub process: Child,
}

impl Gateway {
    pub async fn start(model: &Model) -> Self {
        Self::start_with(model, "home", "", &[]).await
    }

    /// Starts the program and waits until its start is over.
    pub async fn start_with(
        model: &Model,
        home: &str,
        more_config: &str,
        options: &[&str],
    ) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().join(home);
        std::fs::create_dir_all(&home).unwrap();
        let config = format!(
            "model:\n  provider: custom\n  base_url: {}\n  default: small\n  api_key: secret-1\n{more_config}",
            model.base_url
        );
        std::fs::write(home.join("config.yaml"), config).unwrap();
        let process = command(&home).args(options).spawn().unwrap();
        let gateway = Self {
            _folder: folder,
            home,
            process,
        };
        gateway.wait_for_the_start().await;
        gateway
    }

    /// Stops the program, and starts it for the same home.
    pub async fn start_again(&mut self) {
        self.start_again_as(command(&self.home)).await;
    }

    /// The same with this command.
    pub async fn start_again_as(&mut self, mut command: Command) {
        self.send_signal(rustix::process::Signal::TERM);
        self.wait().await;
        self.process = command.spawn().unwrap();
        self.wait_for_the_start().await;
    }

    /// The gateway of a test that started the program itself.
    pub fn of(folder: TempDir, home: PathBuf, process: Child) -> Self {
        Self {
            _folder: folder,
            home,
            process,
        }
    }

    /// Waits until the program takes connections and its start is over. The file of the socket exists a moment before
    /// that.
    pub async fn wait_for_the_start(&self) {
        soon(async {
            while UnixStream::connect(self.socket_path()).await.is_err()
                || self.identity().await["state"] != "ready"
            {
                tokio::time::sleep(A_MOMENT).await;
            }
        })
        .await;
    }

    /// Waits until the log of the gateway has this text.
    pub async fn wait_for_the_log(&self, text: &str) {
        let log = self.home.join("logs/gateway.log");
        let found = tokio::time::timeout(PATIENCE, async {
            while !std::fs::read_to_string(&log).is_ok_and(|log| log.contains(text)) {
                tokio::time::sleep(A_MOMENT).await;
            }
        });
        if found.await.is_err() {
            let log = std::fs::read_to_string(&log).unwrap_or_default();
            panic!("the log has no {text}:\n{log}");
        }
    }

    /// Waits until the program takes connections or ends. Returns whether it takes them.
    pub async fn opens_its_socket(&mut self) -> bool {
        // Another program can listen in the same home.
        let process_file = self.home.join("gateway.pid");
        soon(async {
            while self.process.try_wait().unwrap().is_none() {
                if process_file.exists() && UnixStream::connect(self.socket_path()).await.is_ok() {
                    return true;
                }
                tokio::time::sleep(A_MOMENT).await;
            }
            false
        })
        .await
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    pub fn socket_path(&self) -> PathBuf {
        socket_of(&self.home)
    }

    /// Sends one line to the control socket and returns the line that comes back.
    pub async fn control(&self, request: &Value) -> Value {
        serde_json::from_str(&self.control_line(request).await).unwrap()
    }

    /// As [`Self::control`], but the answer is text. It is empty when the gateway ends without one.
    pub async fn control_line(&self, request: &Value) -> String {
        control_line(&self.home, request).await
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
        self.connect_on(TcpSocket::new_v4().unwrap()).await
    }

    /// Opens a WebSocket with small kernel buffers. If the client stops reading, about 72 KB fill the connection. With
    /// the defaults of Linux, it takes more than 4 MB.
    pub async fn connect_with_small_buffers(&self) -> Client {
        let socket = TcpSocket::new_v4().unwrap();
        socket.set_recv_buffer_size(4096).unwrap();
        // The send buffer of the gateway grows with the size of a segment.
        SockRef::from(&socket).set_tcp_mss(536).unwrap();
        self.connect_on(socket).await
    }

    async fn connect_on(&self, socket: TcpSocket) -> Client {
        let identity = self.identity().await;
        let mut reply = self.control(&self.ticket_request().await).await;
        let ticket = reply["result"]["ticket"].take();
        let origin = identity["api_origin"].as_str().unwrap();
        let client = Client::open_on(socket, origin, ticket.as_str(), &[]);
        let mut client = client.await.unwrap();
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
        end_of(&mut self.process).await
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

/// The warnings and errors of these parts in the log, without their time.
pub fn warnings(home: &Path, parts: &[&str]) -> Vec<String> {
    let log = std::fs::read_to_string(home.join("logs/errors.log")).unwrap_or_default();
    let lines = log.lines().filter_map(|line| line.splitn(3, ' ').nth(2));
    let lines = lines.filter(|line| {
        let part = line
            .split(' ')
            .nth(1)
            .and_then(|part| part.strip_suffix(':'));
        ["WARNING ", "ERROR "]
            .iter()
            .any(|level| line.starts_with(level))
            && part.is_some_and(|part| parts.contains(&part))
    });
    lines.map(str::to_owned).collect()
}

/// Waits until a program ends. Kills it when that takes too long.
pub async fn end_of(process: &mut Child) -> ExitStatus {
    let end = Instant::now() + PATIENCE;
    while Instant::now() < end {
        if let Some(status) = process.try_wait().unwrap() {
            return status;
        }
        tokio::time::sleep(A_MOMENT).await;
    }
    process.kill().unwrap();
    panic!("the program does not end");
}

/// Runs a program until it ends, and returns its exit code and its text. Kills it when that takes too long.
pub async fn output_of(command: Command) -> (Option<i32>, String) {
    let mut command = tokio::process::Command::from(command);
    let output = soon(command.kill_on_drop(true).output()).await.unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    (output.status.code(), text)
}

/// The program in a folder with its Python, without which no gateway starts.
pub fn program() -> &'static Path {
    static PROGRAM: LazyLock<PathBuf> = LazyLock::new(|| {
        let programs = Programs {
            ferrmes: env!("CARGO_BIN_EXE_ferrmes").as_ref(),
            python: env!("CARGO_BIN_EXE_ferrmes-python").as_ref(),
        };
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("gateway-program");
        ferrmes_program_folder::make(&folder, programs)
            .unwrap()
            .hermes()
    });
    &PROGRAM
}

/// A library for `LD_PRELOAD`, from a file in `tests/fixtures`. Its functions take the place of those of the C library.
#[cfg(target_os = "linux")]
pub fn compiled(folder: &Path, source: &str) -> PathBuf {
    let library = folder.join(source).with_extension("so");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let compiled = Command::new("cc")
        .args(["-Wall", "-Werror", "-shared", "-fPIC", "-o"])
        .arg(&library)
        .arg(fixtures.join(source))
        .arg("-ldl")
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    library
}

/// The command that starts a gateway for a home, without the settings of the person who runs the tests.
pub fn command(home: &Path) -> Command {
    let mut command = for_home(home, Command::new(program()), true);
    command.arg("--quiet");
    command
}

/// The same command, for a user whose new files have other rights. Hermes uses the profile of the home when the
/// command names none.
pub fn command_with_umask(home: &Path, umask: &str, names_profile: bool) -> Command {
    let mut shell = Command::new("/bin/sh");
    shell.args(["-c", r#"umask "$0" && exec "$@""#, umask]);
    shell.arg(program());
    for_home(home, shell, names_profile)
}

fn for_home(home: &Path, mut command: Command, names_profile: bool) -> Command {
    if names_profile {
        command.args(["--profile", "default"]);
    }
    command
        .args(["gateway", "run"])
        .env_clear()
        .env("HERMES_HOME", home)
        // A home with a long path has its socket there. The folder goes away with the home.
        .env("TMPDIR", home.parent().unwrap())
        // The record of the gateway of this user is there, and no test finds that of another one.
        .env("HOME", home.parent().unwrap())
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    command
}

/// The WebSocket of one client.
pub struct Client {
    socket: WebSocketStream<TcpStream>,
    last_id: u64,
    /// Events that came while the client waited for an answer.
    events: VecDeque<Value>,
    /// The code of the last message, when the gateway closed the connection.
    pub close_code: Option<u16>,
}

impl Client {
    pub async fn open(
        origin: &str,
        ticket: Option<&str>,
        headers: &[(&'static str, &str)],
    ) -> Result<Self, tungstenite::Error> {
        let socket = TcpSocket::new_v4().unwrap();
        Self::open_on(socket, origin, ticket, headers).await
    }

    async fn open_on(
        socket: TcpSocket,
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
        let stream = socket.connect(host.parse().unwrap()).await.unwrap();
        let no_limits = WebSocketConfig::default()
            .max_message_size(None)
            .max_frame_size(None);
        let (socket, _) = soon(client_async_with_config(request, stream, Some(no_limits))).await?;
        Ok(Self {
            socket,
            last_id: 0,
            events: VecDeque::new(),
            close_code: None,
        })
    }

    /// The next frame, or `null` when the gateway closed the connection.
    pub async fn next(&mut self) -> Value {
        match soon(self.socket.next()).await {
            Some(Ok(Message::Text(text))) => serde_json::from_str(&text).unwrap(),
            Some(Ok(Message::Close(close))) => {
                self.close_code = close.map(|close| close.code.into());
                Value::Null
            }
            Some(Err(_)) | None => Value::Null,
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
        self.send(request).await;
        loop {
            let frame = self.next().await;
            if frame["id"] == self.last_id {
                return frame;
            }
            assert_eq!(frame["method"], "event", "{frame}");
            self.events.push_back(frame);
        }
    }

    /// Sends a request like [`Client::call_raw`]. The gateway can close the connection.
    pub async fn try_call(&mut self, request: &str) -> Option<Value> {
        self.send(request).await;
        loop {
            let frame = self.next().await;
            if frame.is_null() {
                return None;
            }
            if frame["id"] == self.last_id {
                return Some(frame);
            }
        }
    }

    /// Sends a request like [`Client::call_raw`], and does not wait for the answer.
    pub async fn send(&mut self, request: &str) {
        self.last_id += 1;
        let request = format!(
            r#"{{"jsonrpc":"2.0","id":{},{}"#,
            self.last_id,
            &request[1..]
        );
        self.socket.send(Message::text(request)).await.unwrap();
    }

    /// Sends a frame that is perhaps no request.
    pub async fn send_frame(&mut self, frame: impl Into<Message>) {
        self.socket.send(frame.into()).await.unwrap();
    }

    /// The `params` of the next event, or `null` when the gateway closed the connection.
    pub async fn event(&mut self) -> Value {
        match self.events.pop_front() {
            Some(mut event) => event["params"].take(),
            None => self.next().await["params"].take(),
        }
    }

    /// The number of events that came while the client waited for an answer.
    pub fn waiting_events(&self) -> usize {
        self.events.len()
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

    pub async fn close(mut self) {
        self.socket.close(None).await.unwrap();
    }

    /// The number of events that a chat had, for a client that does not watch it.
    pub async fn last_sequence(&mut self, chat: &str) -> usize {
        let mut now = self.resume(chat).await;
        let subscription = now["subscription_id"].take();
        let leave = json!({"session_id": chat, "subscription_id": subscription});
        let left = self.call("session.detach", leave).await;
        assert_eq!(left["result"]["detached"], true);
        serde_json::from_value(now["last_sequence"].take()).unwrap()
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

    /// Waits for the end of a turn without watching the chat, and returns the receipt.
    pub async fn receipt_at_the_end(&mut self, chat: &str, admission_id: &Value) -> Value {
        soon(async {
            loop {
                let receipt = self.receipt(chat, admission_id).await;
                if receipt["status"] == "terminal" {
                    return receipt;
                }
                tokio::time::sleep(A_MOMENT).await;
            }
        })
        .await
    }

    pub async fn receipt(&mut self, chat: &str, admission_id: &Value) -> Value {
        let params =
            json!({"session_id": chat, "admission_id": admission_id, "include_result": true});
        self.call("prompt.receipt", params).await["result"].take()
    }
}
