//! A false server of a chat app, and requests to the web hook of a channel, for the tests that compare a channel with
//! the recorded answers of Hermes.

use std::{
    collections::{HashMap, VecDeque},
    io, str,
    sync::{Arc, Mutex as StdMutex},
    time::Duration,
};

use reqwest::StatusCode;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use tokio::{
    io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader},
    net::{TcpListener, TcpStream},
    task::JoinHandle,
    time::sleep,
};

use crate::SendResult;

#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum ServerAnswer {
    Fault(Fault),
    Http(HttpAnswer),
}

#[derive(Deserialize)]
pub(crate) enum Fault {
    #[serde(rename = "hang up")]
    HangUp,
    #[serde(rename = "say nothing")]
    SayNothing,
}

#[derive(Deserialize)]
pub(crate) struct HttpAnswer {
    status: u16,
    #[serde(default)]
    headers: HashMap<String, Option<String>>,
    #[serde(flatten)]
    body: Body,
    then: Option<Fault>,
}

#[derive(Default, Deserialize)]
pub(crate) struct Body {
    hex: Option<String>,
    #[serde(default, rename = "body")]
    text: String,
    #[serde(default)]
    more: usize,
}

impl Body {
    fn bytes(&self) -> Vec<u8> {
        match &self.hex {
            Some(digits) => base16ct::lower::decode_vec(digits).unwrap(),
            None => format!("{}{}", self.text, "x".repeat(self.more)).into_bytes(),
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct Ask {
    method: String,
    path: String,
    #[serde(default)]
    headers: HashMap<String, String>,
    #[serde(default)]
    chunked: bool,
    #[serde(flatten)]
    body: Body,
}

/// The start of a request or of an answer, with its body.
pub(crate) struct HttpMessage {
    first_line: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

impl HttpMessage {
    /// Reads the next message of a connection, if there is one. `HEAD` has an answer without a body.
    async fn read(stream: &mut BufReader<TcpStream>, has_body: bool) -> io::Result<Self> {
        let mut lines = Vec::new();
        loop {
            let mut line = String::new();
            if stream.read_line(&mut line).await? == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            match line.trim_end() {
                "" => break,
                line => lines.push(line.to_owned()),
            }
        }
        let first_line = lines.remove(0);
        let headers: HashMap<_, _> = lines
            .iter()
            .filter_map(|line| line.split_once(": "))
            .map(|(name, value)| (name.to_lowercase(), value.to_owned()))
            .collect();
        let length = headers
            .get("content-length")
            .map_or(0, |length| length.parse().unwrap());
        let mut body = vec![0; if has_body { length } else { 0 }];
        stream.read_exact(&mut body).await?;
        Ok(Self {
            first_line,
            headers,
            body,
        })
    }

    fn kept_headers(&self, names: &[&str]) -> Map<String, Value> {
        let header = |name: &&str| {
            Some((
                (*name).to_owned(),
                json!(self.headers.get(&name.to_lowercase())?),
            ))
        };
        names.iter().filter_map(header).collect()
    }
}

/// A false server of a chat app. It is a proxy too. It gives the answers of the scenario, one after another.
pub(crate) struct FalseServer {
    pub(crate) port: u16,
    pub(crate) requests: Arc<StdMutex<Vec<Value>>>,
    pub(crate) server: JoinHandle<()>,
}

impl FalseServer {
    pub(crate) async fn start(answers: VecDeque<ServerAnswer>) -> Self {
        Self::start_at(|_| answers).await
    }

    /// `answers` gets the port of the server, because an answer can name the server itself.
    pub(crate) async fn start_at(answers: impl FnOnce(u16) -> VecDeque<ServerAnswer>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let answers = answers(port);
        let requests = Arc::default();
        let server = tokio::spawn(Self::serve(listener, answers, Arc::clone(&requests)));
        Self {
            port,
            requests,
            server,
        }
    }

    async fn serve(
        listener: TcpListener,
        mut answers: VecDeque<ServerAnswer>,
        requests: Arc<StdMutex<Vec<Value>>>,
    ) {
        while let Ok((stream, _)) = listener.accept().await {
            let mut stream = BufReader::new(stream);
            while let Ok(request) = HttpMessage::read(&mut stream, true).await {
                requests.lock().unwrap().push(json!({
                    "line": request.first_line,
                    "headers": request.kept_headers(&["accept", "accept-encoding", "authorization", "content-type", "proxy-authorization", "user-agent"]),
                    "body": str::from_utf8(&request.body).unwrap(),
                }));
                match answers.pop_front().unwrap() {
                    ServerAnswer::Fault(Fault::HangUp) => break,
                    ServerAnswer::Fault(Fault::SayNothing) => sleep(Duration::from_hours(1)).await,
                    ServerAnswer::Http(answer) => {
                        stream.write_all(&answer.bytes()).await.unwrap();
                        if let Some(Fault::HangUp) = answer.then {
                            break;
                        }
                    }
                }
            }
        }
    }
}

impl HttpAnswer {
    fn bytes(&self) -> Vec<u8> {
        let status = StatusCode::from_u16(self.status).unwrap();
        let body = self.body.bytes();
        let length = body.len().to_string();
        let usual = [
            ("Content-Type", "application/json"),
            ("Content-Length", length.as_str()),
        ];
        let usual = usual
            .into_iter()
            .filter(|(name, _)| !self.headers.contains_key(*name));
        let own = self
            .headers
            .iter()
            .filter_map(|(name, value)| Some((name.as_str(), value.as_deref()?)));
        let headers: Vec<_> = usual
            .chain(own)
            .map(|(name, value)| format!("{name}: {value}\r\n"))
            .collect();
        let headers = headers.concat();
        [
            format!("HTTP/1.1 {status}\r\n{headers}\r\n").into_bytes(),
            body,
        ]
        .concat()
    }
}

/// Hermes recorded localhost over IPv4. Keep the original name in the Host header.
pub(crate) async fn connect_webhook(address: &str) -> TcpStream {
    match address.strip_prefix("localhost:") {
        Some(port) => TcpStream::connect(format!("127.0.0.1:{port}")).await,
        None => TcpStream::connect(address).await,
    }
    .unwrap()
}

/// Sends a request to the web hook.
pub(crate) async fn ask(address: &str, ask: &Ask) -> Value {
    let body = ask.body.bytes();
    let mut head = format!(
        "{} {} HTTP/1.1\r\nHost: {address}\r\n",
        ask.method, ask.path
    );
    if !ask.headers.contains_key("User-Agent") {
        head += "User-Agent: oracle\r\n";
    }
    for (name, value) in &ask.headers {
        head.extend([name, ": ", value, "\r\n"]);
    }
    let mut request = Vec::new();
    if ask.chunked {
        request.extend(
            format!(
                "{head}Transfer-Encoding: chunked\r\n\r\n{:x}\r\n",
                body.len()
            )
            .bytes(),
        );
        request.extend(body);
        request.extend(b"\r\n0\r\n\r\n");
    } else {
        request.extend(format!("{head}Content-Length: {}\r\n\r\n", body.len()).bytes());
        request.extend(body);
    }
    let mut stream = BufReader::new(connect_webhook(address).await);
    // A server can answer and hang up before it reads a body that is too large.
    if let Err(error) = stream.write_all(&request).await {
        assert_eq!(error.kind(), io::ErrorKind::BrokenPipe, "{error}");
    }
    let answer = HttpMessage::read(&mut stream, ask.method != "HEAD")
        .await
        .unwrap();
    json!({
        "status": answer.first_line.split(' ').nth(1).unwrap().parse::<u16>().unwrap(),
        "headers": answer.kept_headers(&["Content-Type", "Allow", "Server"]),
        "body": String::from_utf8(answer.body).unwrap(),
    })
}

pub(crate) fn shown_result(sent: SendResult) -> Value {
    let mut result = Map::new();
    result.insert("success".to_owned(), sent.is_ok().into());
    match sent {
        Ok(sent) => {
            result.extend(
                sent.message_id
                    .map(|id| ("message_id".to_owned(), id.into())),
            );
        }
        // Hermes raises an error of Python in place of an answer.
        Err(error) if error.is_final => return json!({"raised": error.text}),
        Err(error) => {
            result.insert("error".to_owned(), error.text.into());
            result.extend(error.delivered.map(|delivered| {
                let delivered = json!({
                    "partial_overflow": true,
                    "delivered_chunks": delivered.parts,
                    "total_chunks": delivered.of,
                });
                ("raw_response".to_owned(), delivered)
            }));
        }
    }
    result.into()
}

pub(crate) fn short(text: &str) -> String {
    match text.chars().count() {
        0..=1000 => text.to_owned(),
        length => format!("{}... {length} characters", &text[..10]),
    }
}
