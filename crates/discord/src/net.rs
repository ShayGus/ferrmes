//! Web requests and the web socket, with the limits of `discord.py`. This is the only file that knows the web client.

use crate::error::{Answer, Error, Kind, Result};
use bytes::Bytes;
use ferrmes_net::{
    client::{Client, Options},
    error::{Library, WebError},
    proxy::{Proxies, Proxy},
    reply::Reply,
    socket::{self, SocketOptions},
};
use serde_json::Value;
use std::time::Duration;
use tokio::sync::Mutex;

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

#[derive(Clone)]
pub struct Net(Client);

impl Net {
    /// A client that goes through `proxy`, or through no proxy: it does not look at the environment.
    pub fn new(proxy: Option<&str>) -> Result<Self> {
        let library = Library::Aiohttp;
        let proxy = proxy.map(|proxy| Proxy::parse(library, proxy).map(Proxies::Of));
        let proxies = proxy.transpose()?.unwrap_or_default();
        Ok(Self(
            Options {
                proxies,
                ..Options::new(library)
            }
            .build(),
        ))
    }

    /// Closes the connections that wait for a request.
    pub fn close(&self) {
        self.0.close();
    }

    pub async fn send(&self, request: &Request<'_>) -> Result<Answer> {
        let method = request.method.parse();
        let method = method.map_err(|_| Error::new(Kind::Value, "Method is not valid"))?;
        let mut sent = self
            .0
            .request(method, request.url)
            .header("User-Agent", AGENT);
        for (name, value) in &request.headers {
            sent = sent.header(name, value);
        }
        sent = match request.body {
            Body::Empty => sent,
            Body::Json(value) => sent
                .header("Content-Type", "application/json")
                .body(ferrmes_net::body::Body::Bytes(value.to_string().into())),
            Body::Form(parts) => sent.multipart(form(parts)),
        };
        let mut reply = sent.send().await?;
        let text = reply.text().await?;
        let mut answer = about(&reply);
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
        let mut reply = self.0.get(url).send().await?;
        let is_there = reply.status() == 200;
        let content = if is_there {
            reply.bytes().await?
        } else {
            Bytes::new()
        };
        Ok((about(&reply), content))
    }

    pub async fn open_socket(&self, url: &str) -> Result<Socket> {
        let options = SocketOptions {
            max_message: None,
            close_wait: Duration::from_secs(30),
            ..SocketOptions::new(Library::Aiohttp)
        };
        let opening = self.0.socket(url).header("User-Agent", AGENT);
        let socket = opening.options(options).open().await?;
        Ok(Socket {
            sender: socket.sender(),
            frames: Mutex::new(socket),
        })
    }
}

fn about(reply: &Reply) -> Answer {
    let headers = reply.headers().iter().map(|(name, value)| {
        let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
        (name.to_string(), value)
    });
    Answer {
        status: reply.status(),
        reason: reply.reason().to_owned(),
        headers: headers.collect(),
        body: Value::Null,
    }
}

fn form(parts: &[Part]) -> ferrmes_net::body::Form {
    let mut form = ferrmes_net::body::Form::new(Library::Aiohttp).with_plain_names();
    for part in parts {
        let data = part.data.clone();
        let kind = part
            .content_type
            .as_deref()
            .unwrap_or("text/plain; charset=utf-8");
        form = match &part.file_name {
            Some(file) => form.bytes(&part.name, file, data, kind),
            None => form.typed(&part.name, data, kind),
        };
    }
    form
}

impl From<WebError> for Error {
    fn from(error: WebError) -> Self {
        Self::new(Kind::Web(error.class()), error.to_string())
    }
}

#[derive(Debug)]
pub enum Frame {
    Text(String),
    Binary(Bytes),
    /// The other side closed the connection, or it is gone (1006).
    Closed {
        code: u16,
        reason: String,
    },
}

/// An open web socket. One task reads from it, all others can write.
pub struct Socket {
    frames: Mutex<socket::Socket>,
    sender: socket::Sender,
}

impl Socket {
    pub async fn send_text(&self, text: String) -> Result<()> {
        self.send(socket::Frame::Text(text)).await
    }

    pub async fn send_binary(&self, data: Bytes) -> Result<()> {
        self.send(socket::Frame::Binary(data)).await
    }

    async fn send(&self, frame: socket::Frame) -> Result<()> {
        let sent = self.sender.send(frame).await;
        sent.map_err(|_| Error::new(Kind::Connection, "Cannot write to closing transport"))
    }

    /// The next frame. Pings get their answer in the web client.
    pub async fn next(&self) -> Frame {
        match self.frames.lock().await.next().await {
            Some(socket::Frame::Text(text)) => return Frame::Text(text),
            Some(socket::Frame::Binary(data)) => return Frame::Binary(data),
            // Pings and pongs come only when the options ask for them.
            _ => {}
        }
        let end = self.sender.closed().await;
        Frame::Closed {
            code: end.aiohttp_code(),
            reason: end.reason().to_owned(),
        }
    }

    /// Says that it closes, with this code, and waits until the other side closes too.
    pub async fn close(&self, code: u16) {
        self.sender.close(code, "").await;
    }

    /// Drops the connection at once, without a word.
    pub fn abort(&self) {
        self.sender.abort();
    }

    pub fn is_open(&self) -> bool {
        !self.sender.is_closed()
    }
}
