//! One web socket.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use ferrmes_net::{
    server::{
        self,
        axum::{
            body::Body,
            extract::Request,
            http::{HeaderMap, HeaderValue, StatusCode, header},
            response::{IntoResponse, Response},
        },
    },
    socket::{Frame, Sender, Socket, SocketOptions},
};
use ferrmes_objects::{Error, Result, Val};
use futures_util::future::BoxFuture;
use hyper::body::Bytes;
use tokio::sync::{Mutex as Turn, oneshot};
use tokio_util::sync::CancellationToken;
use tracing::error;

use super::{
    Exchange, LOG, add_headers, broken, gone, kind_of, message, own_headers, part, start_of,
    unexpected,
};
use crate::common::lock;

type Opening = BoxFuture<'static, std::io::Result<Socket>>;

/// The web socket has no code of the client.
const NO_CODE: u16 = 1005;
/// The web socket never opened.
const NOT_OPEN: u16 = 1006;
/// The gateway stops.
const RESTART: u16 = 1012;

/// A web socket, from the request of the client on.
pub(super) struct Line {
    /// What the client sends.
    reader: Turn<Reader>,
    state: Mutex<State>,
    /// The code and the reason of this side.
    said: Mutex<Option<(u16, Option<String>)>>,
    /// The application just learned that this side ended the web socket, because the client sent something wrong.
    has_fault: AtomicBool,
    /// This side said goodbye, or the client left before the web socket opened.
    over: CancellationToken,
}

enum Reader {
    New(oneshot::Receiver<Socket>),
    Waits(oneshot::Receiver<Socket>),
    Open(Socket),
    /// The last message comes again and again. The web socket stays here until both sides said goodbye.
    End(Val, Option<Socket>),
}

struct Asked {
    /// The answer that opens the web socket.
    answer: Response,
    opening: Opening,
    way: oneshot::Sender<Response>,
    reader: oneshot::Sender<Socket>,
}

enum State {
    New(Box<Asked>),
    Open(Sender),
    /// This side said goodbye.
    Closes(Sender),
    /// The client gets a page and no web socket.
    Refused {
        answer: Box<Response<()>>,
        body: Vec<u8>,
        way: oneshot::Sender<Response>,
    },
    Done,
}

/// The web socket, and the answer that opens it or not. The error is the answer for a wrong request.
pub(super) fn open(
    mut request: Request,
    options: SocketOptions,
) -> std::result::Result<(Arc<Line>, impl Future<Output = Response> + Send), Response> {
    if let Some(why) = fault(request.headers()) {
        let text = format!("Failed to open a WebSocket connection: {why}.\n");
        let headers = [(header::CONNECTION, "close")];
        return Err((StatusCode::BAD_REQUEST, headers, text).into_response());
    }
    let (answer, opening) = server::socket(&mut request, None, options)?;
    let (way, coming) = oneshot::channel();
    let (reader, socket) = oneshot::channel();
    let over = CancellationToken::new();
    // The server drops the answer when the client is gone, and the guard with it.
    let guard = over.clone().drop_guard();
    let asked = Asked {
        answer,
        opening,
        way,
        reader,
    };
    let line = Line {
        reader: Turn::new(Reader::New(socket)),
        state: Mutex::new(State::New(Box::new(asked))),
        said: Mutex::default(),
        has_fault: AtomicBool::default(),
        over,
    };
    let answer = async move {
        let answer = coming.await.unwrap_or_else(|_| broken());
        if answer.status() == StatusCode::SWITCHING_PROTOCOLS {
            // From here on the web socket itself says when the client is gone.
            guard.disarm();
        }
        answer
    };
    Ok((Arc::new(line), answer))
}

/// What is wrong with a request for a web socket.
fn fault(headers: &HeaderMap) -> Option<String> {
    let is_key = |key: &[u8]| STANDARD.decode(key).is_ok_and(|key| key.len() == 16);
    [
        (header::SEC_WEBSOCKET_KEY, "Sec-WebSocket-Key"),
        (header::SEC_WEBSOCKET_VERSION, "Sec-WebSocket-Version"),
    ]
    .into_iter()
    .find_map(|(name, shown)| {
        let is_right = |value: &[u8]| match name {
            header::SEC_WEBSOCKET_KEY => is_key(value),
            _ => value == b"13",
        };
        let Some(value) = headers.get(&name) else {
            return Some(format!("missing {shown} header"));
        };
        let value = value.as_bytes();
        let text = String::from_utf8_lossy(value);
        (!is_right(value)).then(|| format!("invalid {shown} header: {text}"))
    })
}

/// The client is gone.
fn lost() -> Error {
    Error::with_args("uvicorn.protocols.utils:ClientDisconnected", Vec::new())
}

fn incoming(name: &'static str, data: Val) -> Val {
    message("websocket.receive", [(name, data)])
}

impl Exchange for Line {
    async fn receive(&self) -> Result {
        let mut reader = self.reader.lock().await;
        loop {
            match &mut *reader {
                Reader::New(_) => {
                    if let Reader::New(socket) =
                        std::mem::replace(&mut *reader, Reader::End(Val::None, None))
                    {
                        *reader = Reader::Waits(socket);
                    }
                    return Ok(message("websocket.connect", []));
                }
                Reader::Waits(socket) => {
                    let opened = tokio::select! {
                        biased;
                        socket = socket => socket.ok(),
                        () = self.over.cancelled() => None,
                    };
                    *reader = match opened {
                        Some(socket) => Reader::Open(socket),
                        None => Reader::End(gone(NOT_OPEN, None), None),
                    };
                }
                Reader::Open(socket) => {
                    let frame = tokio::select! {
                        biased;
                        () = self.over.cancelled() => None,
                        frame = socket.next() => frame,
                    };
                    let last = match frame {
                        Some(Frame::Text(text)) => return Ok(incoming("text", text.into())),
                        Some(Frame::Binary(bytes)) => {
                            return Ok(incoming("bytes", Val::Bytes(bytes.as_ref().into())));
                        }
                        Some(Frame::Ping(_) | Frame::Pong(_)) => continue,
                        Some(Frame::Close(end)) => {
                            let (code, reason) = end.unwrap_or((NO_CODE, String::new()));
                            gone(code, Some(&reason))
                        }
                        None => match (lock(&self.said).clone(), socket.sender().end()) {
                            (Some((code, reason)), _) => gone(code, reason.as_deref()),
                            // The client sent something wrong or too large.
                            (None, Some(end)) => match (end.received, end.sent) {
                                (Some((code, reason)), _) => gone(code, Some(&reason)),
                                (None, Some((code @ (1002 | 1007 | 1009), reason))) => {
                                    self.has_fault.store(true, Ordering::Relaxed);
                                    gone(code, Some(&reason))
                                }
                                _ => gone(NO_CODE, None),
                            },
                            (None, None) => gone(NO_CODE, None),
                        },
                    };
                    if let Reader::Open(socket) =
                        std::mem::replace(&mut *reader, Reader::End(last, None))
                        && let Reader::End(_, place) = &mut *reader
                    {
                        *place = Some(socket);
                    }
                }
                Reader::End(last, _) => return Ok(last.clone()),
            }
        }
    }

    async fn send(&self, message: Val) -> Result<()> {
        let kind = kind_of(&message);
        if self.has_fault.swap(false, Ordering::Relaxed) {
            // The connection is still there for `uvicorn` at this time. After it, the client is gone.
            return Err(unexpected(format!(
                "Unexpected ASGI message '{kind}', after sending 'websocket.close'."
            )));
        }
        let sender = {
            let mut state = lock(&self.state);
            match &mut *state {
                State::New(_) if self.over.is_cancelled() => return Err(lost()),
                State::New(_) => None,
                State::Open(sender) => Some(sender.clone()),
                State::Closes(sender) if sender.is_closed() => return Err(lost()),
                State::Closes(_) | State::Done => return Ok(()),
                State::Refused { body, .. } => {
                    if kind != "websocket.http.response.body" {
                        let text = format!(
                            "Expected ASGI message 'websocket.http.response.body' but got '{kind}'."
                        );
                        return Err(unexpected(text));
                    }
                    if let Some(Val::Bytes(more)) = part(&message, "body") {
                        body.extend_from_slice(&more);
                    }
                    if !part(&message, "more_body").is_some_and(|more| more.is_true()) {
                        Self::refuse(std::mem::replace(&mut *state, State::Done));
                    }
                    return Ok(());
                }
            }
        };
        let Some(sender) = sender else {
            return self.answer(&kind, &message).await;
        };
        match kind.as_str() {
            "websocket.send" => {
                let frame = match (part(&message, "bytes"), part(&message, "text")) {
                    (Some(Val::Bytes(bytes)), _) => Frame::Binary(Bytes::copy_from_slice(&bytes)),
                    (_, Some(text)) => Frame::Text(text.to_text()),
                    _ => return Ok(()),
                };
                sender.send(frame).await.map_err(|_| lost())
            }
            "websocket.close" => {
                let (code, reason) = end_of(&message);
                self.say(&sender, code, Some(reason)).await;
                Ok(())
            }
            _ => Err(unexpected(format!(
                "Expected ASGI message 'websocket.send' or 'websocket.close', but got '{kind}'."
            ))),
        }
    }
}

/// The code and the reason of a goodbye.
pub(super) fn end_of(message: &Val) -> (u16, String) {
    let code = part(message, "code").and_then(|code| code.int());
    let code = code.and_then(|code| u16::try_from(code).ok());
    let reason = part(message, "reason").map_or_default(|reason| reason.to_text());
    (code.unwrap_or(1000), reason)
}

impl Line {
    /// The first message of the application decides if the web socket opens.
    async fn answer(&self, kind: &str, message: &Val) -> Result<()> {
        let known = [
            "websocket.accept",
            "websocket.close",
            "websocket.http.response.start",
        ];
        if !known.contains(&kind) {
            return Err(unexpected(format!(
                "Expected ASGI message 'websocket.accept', 'websocket.close' or \
                 'websocket.http.response.start' but got '{kind}'."
            )));
        }
        let page = (kind == known[2]).then(|| start_of(message, HeaderMap::new()));
        let page = page.transpose()?;
        let asked = {
            let mut state = lock(&self.state);
            match std::mem::replace(&mut *state, State::Done) {
                State::New(asked) => *asked,
                other => {
                    *state = other;
                    return Ok(());
                }
            }
        };
        let Asked {
            mut answer,
            opening,
            way,
            reader,
        } = asked;
        if let Some((status, headers)) = page {
            let mut answer = Response::new(());
            (*answer.status_mut(), *answer.headers_mut()) = (status, headers);
            *lock(&self.state) = State::Refused {
                answer: Box::new(answer),
                body: Vec::new(),
                way,
            };
            return Ok(());
        }
        if kind == known[1] {
            let headers = [
                (header::CONNECTION, "close"),
                (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            ];
            way.send((StatusCode::FORBIDDEN, headers).into_response())
                .ok();
            return Ok(());
        }
        let headers = answer.headers_mut();
        headers.extend(own_headers());
        add_headers(headers, message);
        let protocol = part(message, "subprotocol").map(|name| name.to_text());
        if let Some(Ok(protocol)) = protocol.map(HeaderValue::try_from) {
            headers.insert(header::SEC_WEBSOCKET_PROTOCOL, protocol);
        }
        let is_sent = way.send(answer).is_ok();
        let socket = if is_sent { opening.await.ok() } else { None };
        let Some(socket) = socket else {
            return Err(lost());
        };
        *lock(&self.state) = State::Open(socket.sender());
        reader.send(socket).ok();
        Ok(())
    }

    /// The page for a client that gets no web socket.
    fn refuse(state: State) {
        let State::Refused { answer, body, way } = state else {
            return;
        };
        let (mut parts, ()) = answer.into_parts();
        let usual = [
            (header::CONNECTION, "close"),
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
        ];
        for (name, value) in usual {
            let value = HeaderValue::from_static(value);
            parts.headers.entry(name).or_insert(value);
        }
        way.send(Response::from_parts(parts, Body::from(body))).ok();
    }

    /// Says goodbye. The client can take its time for the answer.
    async fn say(&self, sender: &Sender, code: u16, reason: Option<String>) {
        *lock(&self.said) = Some((code, reason.clone()));
        *lock(&self.state) = State::Closes(sender.clone());
        sender
            .say_goodbye(code, reason.as_deref().unwrap_or_default())
            .await;
        self.over.cancel();
    }

    /// The server stops.
    pub(super) async fn stop(&self) {
        let sender = {
            let mut state = lock(&self.state);
            match &*state {
                State::Open(sender) => Some(sender.clone()),
                State::Closes(sender) => {
                    sender.abort();
                    return;
                }
                State::New(_) => {
                    *state = State::Done;
                    return;
                }
                _ => return,
            }
        };
        if let Some(sender) = sender {
            self.say(&sender, RESTART, None).await;
        }
    }

    /// The application ended.
    pub(super) async fn end(&self, is_failed: bool) {
        let state = std::mem::replace(&mut *lock(&self.state), State::Done);
        match state {
            State::New(_) => {
                if !is_failed && !self.over.is_cancelled() {
                    error!(target: LOG, "ASGI callable returned without completing handshake.");
                }
            }
            State::Open(sender) => {
                // After the goodbye of the client only the answer is missing. Without it, nobody waits.
                if matches!(*self.reader.lock().await, Reader::End(..)) {
                    sender.closed().await;
                }
                sender.abort();
            }
            State::Closes(sender) => {
                sender.closed().await;
            }
            State::Refused { .. } | State::Done => {}
        }
    }
}
