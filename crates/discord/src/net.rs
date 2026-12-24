//! Web requests and web sockets. This is the only file that knows `reqwest` and `tungstenite`.

use crate::error::{Answer, Error, Kind, Result};
use bytes::Bytes;
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use reqwest::multipart;
use serde_json::Value;
use std::time::Duration;
use tokio::sync::{Mutex, watch};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::handshake::client::generate_key;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::frame::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};
use tokio_tungstenite::tungstenite::{self, Message};

/// The limits of `aiohttp` for a whole request and for a new connection.
const WHOLE_REQUEST: Duration = Duration::from_mins(5);
const NEW_CONNECTION: Duration = Duration::from_secs(30);

/// The name of this client, in the form that Discord asks for.
const AGENT: &str = concat!(
    "DiscordBot (https://github.com/ShayGus/ferrmes, ",
    env!("CARGO_PKG_VERSION"),
    ")"
);

/// One field of a form.
#[derive(Debug, Clone)]
pub struct Part {
    pub name: String,
    pub file_name: Option<String>,
    pub content_type: Option<String>,
    pub data: Bytes,
}

#[derive(Debug, Clone, Default)]
pub enum Body {
    #[default]
    Empty,
    Json(Value),
    Form(Vec<Part>),
}

pub struct Request<'a> {
    pub method: &'a str,
    pub url: &'a str,
    pub headers: Vec<(&'static str, String)>,
    pub body: &'a Body,
}

#[derive(Debug, Clone)]
pub struct Net {
    web: reqwest::Client,
}

impl Net {
    /// A client that goes through `proxy`, or through no proxy: it does not look at the environment.
    pub fn new(proxy: Option<&str>) -> Result<Self> {
        let mut web = reqwest::Client::builder()
            .http1_only()
            .user_agent(AGENT)
            .referer(false)
            .timeout(WHOLE_REQUEST)
            .connect_timeout(NEW_CONNECTION)
            .no_proxy();
        if let Some(proxy) = proxy {
            web = web.proxy(reqwest::Proxy::all(names_through_proxy(proxy)).map_err(failure)?);
        }
        Ok(Self {
            web: web.build().map_err(failure)?,
        })
    }

    pub async fn send(&self, request: &Request<'_>) -> Result<Answer> {
        let method = request
            .method
            .parse()
            .map_err(|_| Error::new(Kind::Value, "Method is not valid"))?;
        let mut sent = self.web.request(method, request.url);
        for (name, value) in &request.headers {
            sent = sent.header(*name, value);
        }
        sent = match request.body {
            Body::Empty => sent,
            Body::Json(value) => sent
                .header("Content-Type", "application/json")
                .body(value.to_string()),
            Body::Form(parts) => sent.multipart(form(parts)?),
        };
        let answer = sent.send().await.map_err(failure)?;
        let status = answer.status();
        let headers: Vec<_> = answer
            .headers()
            .iter()
            .map(|(name, value)| {
                (
                    name.to_string(),
                    String::from_utf8_lossy(value.as_bytes()).into_owned(),
                )
            })
            .collect();
        let text = String::from_utf8_lossy(&answer.bytes().await.map_err(failure)?).into_owned();
        let mut answer = Answer {
            status: status.as_u16(),
            reason: status.canonical_reason().unwrap_or_default().to_owned(),
            headers,
            body: Value::Null,
        };
        answer.body = if answer.header("content-type") == Some("application/json") {
            serde_json::from_str(&text)
                .map_err(|error| Error::new(Kind::Value, error.to_string()))?
        } else {
            Value::String(text)
        };
        Ok(answer)
    }

    /// The content of a file, for the status 200. Another status comes without its content.
    pub async fn load(&self, url: &str) -> Result<(Answer, Bytes)> {
        let answer = self.web.get(url).send().await.map_err(failure)?;
        let status = answer.status();
        let about = Answer {
            status: status.as_u16(),
            reason: status.canonical_reason().unwrap_or_default().to_owned(),
            ..Answer::default()
        };
        let content = if about.status == 200 {
            answer.bytes().await.map_err(failure)?
        } else {
            Bytes::new()
        };
        Ok((about, content))
    }

    pub async fn open_socket(&self, url: &str) -> Result<Socket> {
        let url = match url.split_once("://") {
            Some(("wss", rest)) => format!("https://{rest}"),
            Some(("ws", rest)) => format!("http://{rest}"),
            _ => url.to_owned(),
        };
        let key = generate_key();
        let answer = self
            .web
            .get(url)
            .header("Connection", "Upgrade")
            .header("Upgrade", "websocket")
            .header("Sec-WebSocket-Version", "13")
            .header("Sec-WebSocket-Key", &key)
            .send()
            .await
            .map_err(failure)?;
        let status = answer.status().as_u16();
        if status != 101 {
            return Err(Error::new(
                Kind::Connection,
                format!("{status}, message='Invalid response status'"),
            ));
        }
        let accepted = answer
            .headers()
            .get("Sec-WebSocket-Accept")
            .map(reqwest::header::HeaderValue::as_bytes);
        if accepted != Some(derive_accept_key(key.as_bytes()).as_bytes()) {
            return Err(Error::new(
                Kind::Connection,
                format!("{status}, message='Invalid challenge response'"),
            ));
        }
        let config = WebSocketConfig::default()
            .max_message_size(None)
            .max_frame_size(None);
        let stream = answer.upgrade().await.map_err(failure)?;
        let (sink, stream) = WebSocketStream::from_raw_socket(stream, Role::Client, Some(config))
            .await
            .split();
        Ok(Socket {
            sink: Mutex::new(Some(sink)),
            stream: Mutex::new(Some(stream)),
            aborted: watch::channel(false).0,
        })
    }
}

/// `aiohttp_socks` gives the names to the proxy and does not look them up here.
fn names_through_proxy(proxy: &str) -> String {
    match proxy.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("socks5") => {
            format!("socks5h://{rest}")
        }
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("socks4") => {
            format!("socks4a://{rest}")
        }
        _ => proxy.to_owned(),
    }
}

fn form(parts: &[Part]) -> Result<multipart::Form> {
    let mut form = multipart::Form::new().percent_encode_noop();
    for part in parts {
        let content_type = part
            .content_type
            .as_deref()
            .unwrap_or("text/plain; charset=utf-8");
        let mut field =
            multipart::Part::stream_with_length(part.data.clone(), part.data.len() as u64);
        if let Some(name) = &part.file_name {
            field = field.file_name(name.clone());
        }
        form = form.part(
            part.name.clone(),
            field.mime_str(content_type).map_err(failure)?,
        );
    }
    Ok(form)
}

/// The text has no address, because the address of an interaction or of a webhook has a secret in it.
fn failure(error: reqwest::Error) -> Error {
    if error.is_timeout() && !error.is_connect() {
        return Error::new(Kind::Timeout, "");
    }
    let error = error.without_url();
    let mut text = error.to_string();
    let mut inner = std::error::Error::source(&error);
    while let Some(cause) = inner {
        text = format!("{text}: {cause}");
        inner = cause.source();
    }
    Error::new(Kind::Connection, text)
}

#[derive(Debug)]
pub enum Frame {
    Text(String),
    Binary(Bytes),
    /// The other side closed the connection, or it is gone.
    Closed {
        code: Option<u16>,
        reason: String,
    },
}

type Stream = WebSocketStream<reqwest::Upgraded>;

/// An open web socket. One task reads from it, all others can write.
pub struct Socket {
    sink: Mutex<Option<SplitSink<Stream, Message>>>,
    stream: Mutex<Option<SplitStream<Stream>>>,
    aborted: watch::Sender<bool>,
}

impl Socket {
    pub async fn send_text(&self, text: String) -> Result<()> {
        self.send(Message::text(text)).await
    }

    async fn send(&self, message: Message) -> Result<()> {
        let mut sink = self.sink.lock().await;
        let Some(open) = sink.as_mut() else {
            return Err(closing());
        };
        let mut aborted = self.aborted.subscribe();
        tokio::select! {
            sent = open.send(message) => sent.map_err(|_| closing()),
            _ = aborted.wait_for(|aborted| *aborted) => Err(closing()),
        }
    }

    /// The next frame. Pings get their answer here.
    pub async fn next(&self) -> Frame {
        let mut stream = self.stream.lock().await;
        let mut aborted = self.aborted.subscribe();
        loop {
            let Some(open) = stream.as_mut() else {
                return gone();
            };
            let frame = tokio::select! {
                frame = open.next() => frame,
                _ = aborted.wait_for(|aborted| *aborted) => None,
            };
            return match frame {
                Some(Ok(Message::Text(text))) => Frame::Text(text.as_str().to_owned()),
                Some(Ok(Message::Binary(data))) => Frame::Binary(data),
                Some(Ok(Message::Close(frame))) => {
                    let (code, reason) = frame.map_or((None, String::new()), |frame| {
                        (
                            Some(u16::from(frame.code)),
                            frame.reason.as_str().to_owned(),
                        )
                    });
                    Frame::Closed { code, reason }
                }
                Some(Ok(_)) => continue,
                Some(Err(_)) | None => {
                    *stream = None;
                    gone()
                }
            };
        }
    }

    /// Says that it closes, with this code, and closes. It does not wait for the other side.
    pub async fn close(&self, code: u16) {
        let frame = CloseFrame {
            code: code.into(),
            reason: tungstenite::Utf8Bytes::default(),
        };
        // The other side can be gone already, and then nobody has to hear it.
        let told = tokio::time::timeout(
            Duration::from_secs(30),
            self.send(Message::Close(Some(frame))),
        )
        .await;
        if !matches!(told, Ok(Ok(()))) {
            tracing::debug!("The connection to Discord was gone before it was closed.");
        }
        self.abort();
    }

    /// Drops the connection at once, without a word.
    pub fn abort(&self) {
        self.aborted.send_replace(true);
        if let Ok(mut sink) = self.sink.try_lock() {
            *sink = None;
        }
        if let Ok(mut stream) = self.stream.try_lock() {
            *stream = None;
        }
    }

    pub fn is_open(&self) -> bool {
        !*self.aborted.borrow()
    }
}

fn gone() -> Frame {
    Frame::Closed {
        code: None,
        reason: String::new(),
    }
}

/// The error of `aiohttp` for a connection that is not open any more.
fn closing() -> Error {
    Error::new(Kind::Connection, "Cannot write to closing transport")
}
