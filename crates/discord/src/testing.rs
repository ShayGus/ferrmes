//! A false Discord for the tests: a small web server and one live connection.

use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use std::fmt::Write;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::Role;
use tokio_tungstenite::tungstenite::protocol::frame::CloseFrame;
use zstd::stream::raw::{InBuffer, Operation, OutBuffer};

#[derive(Debug, Clone)]
pub struct Seen {
    /// The method and the address: `GET /users/@me`.
    pub line: String,
    headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Seen {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

pub struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

impl Reply {
    pub fn json(status: u16, body: &Value) -> Self {
        Self::text(status, &body.to_string()).header("Content-Type", "application/json")
    }

    pub fn text(status: u16, body: &str) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: body.to_owned(),
        }
    }

    pub fn empty(status: u16) -> Self {
        Self::text(status, "")
    }

    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }
}

pub struct Server {
    pub address: String,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl Server {
    /// `answer` gets the line of the request and how many requests came before it.
    pub async fn start(answer: impl Fn(&str, usize) -> Reply + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let seen: Arc<Mutex<Vec<Seen>>> = Arc::default();
        let (all, answer) = (Arc::clone(&seen), Arc::new(answer));
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let (all, answer) = (Arc::clone(&all), Arc::clone(&answer));
                tokio::spawn(async move {
                    let mut stream = BufReader::new(stream);
                    while let Some(seen) = read(&mut stream).await {
                        let reply = {
                            let mut all = all.lock().unwrap();
                            let reply = answer(&seen.line, all.len());
                            all.push(seen);
                            reply
                        };
                        let mut head = format!(
                            "HTTP/1.1 {} {}\r\nContent-Length: {}\r\n",
                            reply.status,
                            reason(reply.status),
                            reply.body.len()
                        );
                        for (name, value) in &reply.headers {
                            write!(head, "{name}: {value}\r\n").unwrap();
                        }
                        stream
                            .write_all(format!("{head}\r\n{}", reply.body).as_bytes())
                            .await
                            .unwrap();
                    }
                });
            }
        });
        Self { address, seen }
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        404 => "Not Found",
        429 => "Too Many Requests",
        _ => "X",
    }
}

async fn read(stream: &mut BufReader<TcpStream>) -> Option<Seen> {
    let mut lines = Vec::new();
    loop {
        let mut line = String::new();
        if stream.read_line(&mut line).await.ok()? == 0 {
            return None;
        }
        match line.trim_end() {
            "" => break,
            line => lines.push(line.to_owned()),
        }
    }
    let line = lines.first()?.strip_suffix(" HTTP/1.1")?.to_owned();
    let headers = lines[1..].iter().filter_map(|line| line.split_once(": "));
    let mut seen = Seen {
        line,
        headers: headers
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect(),
        body: Vec::new(),
    };
    if seen.header("transfer-encoding") == Some("chunked") {
        loop {
            let mut size = String::new();
            stream.read_line(&mut size).await.ok()?;
            let size = usize::from_str_radix(size.trim_end(), 16).ok()?;
            let mut chunk = vec![0; size + 2];
            stream.read_exact(&mut chunk).await.ok()?;
            if size == 0 {
                break;
            }
            seen.body.extend_from_slice(&chunk[..size]);
        }
    } else if let Some(length) = seen
        .header("content-length")
        .and_then(|length| length.parse().ok())
    {
        seen.body = vec![0; length];
        stream.read_exact(&mut seen.body).await.ok()?;
    }
    Some(seen)
}

enum Order {
    Text(String),
    Packed(Vec<u8>),
    Close(u16),
}

/// The live connection of a false Discord, for one client.
pub struct Gateway {
    pub address: String,
    line: Arc<Mutex<String>>,
    orders: mpsc::UnboundedSender<Order>,
    frames: mpsc::UnboundedReceiver<Result<Value, Option<u16>>>,
    pack: zstd::stream::raw::Encoder<'static>,
}

impl Gateway {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("ws://{}", listener.local_addr().unwrap());
        let (orders, mut to_send) = mpsc::unbounded_channel();
        let (received, frames) = mpsc::unbounded_channel();
        let line: Arc<Mutex<String>> = Arc::default();
        let seen_line = Arc::clone(&line);
        tokio::spawn(async move {
            let mut stream = BufReader::new(listener.accept().await.unwrap().0);
            let seen = read(&mut stream).await.unwrap();
            let key = derive_accept_key(seen.header("sec-websocket-key").unwrap().as_bytes());
            let answer = format!(
                "HTTP/1.1 101 X\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {key}\r\n\r\n"
            );
            stream.write_all(answer.as_bytes()).await.unwrap();
            *seen_line.lock().unwrap() = seen.line;
            let mut socket = WebSocketStream::from_raw_socket(stream, Role::Server, None).await;
            loop {
                tokio::select! {
                    order = to_send.recv() => match order {
                        Some(Order::Text(text)) => socket.send(Message::text(text)).await.unwrap(),
                        Some(Order::Packed(data)) => socket.send(Message::binary(data)).await.unwrap(),
                        Some(Order::Close(code)) => {
                            let frame = CloseFrame { code: code.into(), reason: "".into() };
                            socket.close(Some(frame)).await.unwrap();
                        }
                        None => return,
                    },
                    frame = socket.next() => {
                        let frame = match frame {
                            Some(Ok(Message::Text(text))) => Ok(serde_json::from_str(&text).unwrap()),
                            Some(Ok(Message::Close(frame))) => Err(frame.map(|frame| u16::from(frame.code))),
                            Some(Ok(_)) => continue,
                            Some(Err(_)) | None => Err(None),
                        };
                        let end = frame.is_err();
                        if received.send(frame).is_err() || end {
                            return;
                        }
                    }
                }
            }
        });
        Self {
            address,
            line,
            orders,
            frames,
            pack: zstd::stream::raw::Encoder::new(3).unwrap(),
        }
    }

    pub fn line(&self) -> String {
        self.line.lock().unwrap().clone()
    }

    fn order(&self, order: Order) {
        assert!(self.orders.send(order).is_ok());
    }

    pub fn send(&mut self, frame: &Value) {
        self.order(Order::Text(frame.to_string()));
    }

    /// Sends a frame as the next piece of one zstd stream, as Discord does.
    pub fn send_packed(&mut self, frame: &Value) {
        let text = frame.to_string();
        let mut packed = vec![0; text.len() + 1024];
        let mut output = OutBuffer::around(packed.as_mut_slice());
        let mut input = InBuffer::around(text.as_bytes());
        while input.pos() < text.len() {
            self.pack.run(&mut input, &mut output).unwrap();
        }
        assert_eq!(self.pack.flush(&mut output).unwrap(), 0);
        let length = output.pos();
        packed.truncate(length);
        self.order(Order::Packed(packed));
    }

    pub fn close(&self, code: u16) {
        self.order(Order::Close(code));
    }

    /// The next frame of the client.
    pub async fn received(&mut self) -> Value {
        self.frames.recv().await.unwrap().unwrap()
    }

    /// The code with which the client closed, or `None` when it was just gone.
    pub async fn closed(&mut self) -> Option<u16> {
        loop {
            if let Err(code) = self.frames.recv().await.unwrap() {
                return code;
            }
        }
    }
}
