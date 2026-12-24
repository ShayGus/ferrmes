//! An open web socket, for a client and for a server.

use std::{fmt, io, time::Duration};

use futures_util::{SinkExt, StreamExt};
use hyper::body::Bytes;
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::{mpsc, oneshot, watch},
    time::{Instant, sleep_until, timeout},
};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{
        Error, Message,
        error::{CapacityError, ProtocolError},
        protocol::{
            CloseFrame, Role, WebSocketConfig,
            frame::coding::{CloseCode, OpCode},
        },
    },
};
use tokio_util::sync::{CancellationToken, DropGuard};

use super::{
    deflate::{Deflate, Zip},
    error::Library,
    frames::{self, Fault, Goodbye},
};

pub(super) trait Wire: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Wire for T {}
pub(super) type BoxedWire = Box<dyn Wire>;

/// So many frames wait for a slow reader. Then the other side has to wait too.
const WAITING: usize = 16;

/// The limits and the pings of a web socket.
#[derive(Clone, Copy, Debug)]
pub struct SocketOptions {
    /// The bytes of the largest message. A larger one ends the connection with the code 1009.
    pub max_message: Option<usize>,
    /// `websockets` pings always after this time. `aiohttp` (`heartbeat`) pings when nothing came for this time.
    pub ping_after: Option<Duration>,
    /// So long the other side can take for its answer to a ping.
    pub ping_wait: Option<Duration>,
    /// So many pings in a row can stay without an answer. Then the connection ends.
    pub lost_pings: u8,
    /// So long the other side can take to close.
    pub close_wait: Duration,
    /// Give the pings and pongs to the reader too. Each ping gets its answer without that.
    pub shows_pings: bool,
    /// Tell the other side why its text is not UTF-8. `uvicorn` only sends the code.
    pub explains_bad_text: bool,
    /// Compress the messages, if the other side can do it too. `aiohttp` never asks for it.
    pub compresses: bool,
    pub library: Library,
}

impl SocketOptions {
    pub fn new(library: Library) -> Self {
        let is_aiohttp = library == Library::Aiohttp;
        let pings = (!is_aiohttp).then_some(Duration::from_secs(20));
        Self {
            max_message: Some(if is_aiohttp { 4 << 20 } else { 1 << 20 }),
            ping_after: pings,
            ping_wait: pings,
            lost_pings: 1,
            close_wait: Duration::from_secs(10),
            shows_pings: false,
            explains_bad_text: true,
            compresses: library == Library::Websockets,
            library,
        }
    }

    /// `heartbeat=` of `aiohttp`: half of the time is for the answer.
    pub fn heartbeat(mut self, after: Duration) -> Self {
        self.ping_after = Some(after);
        self.ping_wait = Some(after / 2);
        self
    }
}

/// What comes and goes on a web socket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Frame {
    Text(String),
    Binary(Bytes),
    Ping(Bytes),
    Pong(Bytes),
    /// The other side closes. It is the last frame.
    Close(Option<(u16, String)>),
}

/// How a web socket ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Closed {
    /// The code and the reason of the other side. The code 1005 means that it gave none.
    pub received: Option<(u16, String)>,
    pub sent: Option<(u16, String)>,
    /// The other side was first.
    pub by_other: bool,
    /// Why the connection broke, if it did.
    pub error: Option<String>,
}

impl Closed {
    /// Both sides said that all is well: `ConnectionClosedOK` of `websockets`.
    pub fn is_ok(&self) -> bool {
        let is_fine = |end: &Option<(u16, String)>| {
            end.as_ref()
                .is_some_and(|(code, _)| matches!(code, 1000 | 1001 | 1005))
        };
        is_fine(&self.received) && is_fine(&self.sent)
    }

    /// `close_code` of `websockets`: 1006 when the other side did not close.
    pub fn code(&self) -> u16 {
        self.received.as_ref().map_or(1006, |(code, _)| *code)
    }

    /// `close_code` of `aiohttp`: also the own code after a wrong frame. When the other side gave no code, it is 1006 or,
    /// after an own goodbye, 0.
    pub fn aiohttp_code(&self) -> u16 {
        match (&self.received, &self.sent) {
            (Some((1005, _)), _) if self.by_other => 1006,
            (Some((1005, _)), _) => 0,
            (Some((code, _)), _) => *code,
            (None, Some((code, _))) if self.error.is_some() => *code,
            (None, _) => 1006,
        }
    }

    pub fn reason(&self) -> &str {
        self.received.as_ref().map_or("", |(_, reason)| reason)
    }

    /// The Python class of the error that `websockets` raises.
    pub fn class(&self) -> &'static str {
        if self.is_ok() {
            "websockets.exceptions:ConnectionClosedOK"
        } else {
            "websockets.exceptions:ConnectionClosedError"
        }
    }
}

/// The text of `ConnectionClosed` of `websockets`.
impl fmt::Display for Closed {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        let shown = |(code, reason): &(u16, String)| {
            let known = match code {
                1000 => "OK",
                1001 => "going away",
                1002 => "protocol error",
                1003 => "unsupported data",
                1005 => "no status received [internal]",
                1006 => "abnormal closure [internal]",
                1007 => "invalid frame payload data",
                1008 => "policy violation",
                1009 => "message too big",
                1010 => "mandatory extension",
                1011 => "internal error",
                1012 => "service restart",
                1013 => "try again later",
                1014 => "bad gateway",
                1015 => "TLS handshake failure [internal]",
                3000..4000 => "registered",
                4000..5000 => "private use",
                _ => "unknown",
            };
            let space = if reason.is_empty() { "" } else { " " };
            format!("{code} ({known}){space}{reason}")
        };
        match (&self.received, &self.sent) {
            (None, None) => to.write_str("no close frame received or sent"),
            (None, Some(sent)) => write!(to, "sent {}; no close frame received", shown(sent)),
            (Some(received), None) => {
                write!(to, "received {}; no close frame sent", shown(received))
            }
            (Some(received), Some(sent)) if self.by_other => {
                write!(
                    to,
                    "received {}; then sent {}",
                    shown(received),
                    shown(sent)
                )
            }
            (Some(received), Some(sent)) => write!(
                to,
                "sent {}; then received {}",
                shown(sent),
                shown(received)
            ),
        }
    }
}

impl std::error::Error for Closed {}

enum Order {
    Send(Message, oneshot::Sender<bool>),
    Close(u16, String),
}

/// A web socket. It answers pings also when nobody reads. The connection ends at once when this object goes away; use
/// [`Sender::close`] before that to say goodbye.
#[derive(Debug)]
pub struct Socket {
    frames: mpsc::Receiver<Frame>,
    sender: Sender,
    protocol: Option<String>,
    _connection: DropGuard,
}

/// The way out of a web socket. Several tasks can have one.
#[derive(Clone, Debug)]
pub struct Sender {
    orders: mpsc::Sender<Order>,
    end: watch::Receiver<Option<Closed>>,
    stop: CancellationToken,
}

impl Socket {
    /// For a connection that has the handshake behind it.
    pub(super) async fn open(
        wire: BoxedWire,
        role: Role,
        protocol: Option<String>,
        options: SocketOptions,
        deflate: Option<Deflate>,
    ) -> Self {
        let limits = WebSocketConfig::default()
            .max_message_size(options.max_message)
            .max_frame_size(options.max_message)
            .read_buffer_size(16 * 1024)
            // Each message goes out at once.
            .write_buffer_size(0);
        let wire = frames::open(wire, role, options.library, deflate, options.max_message);
        let stream = WebSocketStream::from_raw_socket(wire, role, Some(limits)).await;
        let (to_reader, frames) = mpsc::channel(WAITING);
        let (orders, of_senders) = mpsc::channel(1);
        let (tell_end, end) = watch::channel(None);
        let stop = CancellationToken::new();
        let worker = Worker {
            stream,
            orders: of_senders,
            options,
            stop: stop.clone(),
            closed: Closed::default(),
            zip: deflate.map(Zip::new),
        };
        tokio::spawn(async move {
            // The end must be known before the reader sees that no frame comes any more.
            tell_end.send_replace(Some(worker.run(&to_reader).await));
            drop(to_reader);
        });
        let sender = Sender {
            orders,
            end,
            stop: stop.clone(),
        };
        Self {
            frames,
            sender,
            protocol,
            _connection: stop.drop_guard(),
        }
    }

    /// The protocol that both sides chose.
    pub fn protocol(&self) -> Option<&str> {
        self.protocol.as_deref()
    }

    pub fn sender(&self) -> Sender {
        self.sender.clone()
    }

    /// The next frame. `None` means that the connection ended, and [`Sender::closed`] says how. A caller can give up
    /// waiting without losing a frame.
    pub async fn next(&mut self) -> Option<Frame> {
        self.frames.recv().await
    }

    pub async fn send(&self, frame: Frame) -> Result<(), Closed> {
        self.sender.send(frame).await
    }

    pub async fn send_text(&self, text: impl Into<String>) -> Result<(), Closed> {
        self.sender.send(Frame::Text(text.into())).await
    }

    /// See [`Sender::close`].
    pub async fn close(&self, code: u16, reason: &str) -> Closed {
        self.sender.close(code, reason).await
    }

    /// Waits for the end of the connection.
    pub async fn closed(&self) -> Closed {
        self.sender.closed().await
    }
}

impl Sender {
    /// Sends one frame, and waits until it is out.
    pub async fn send(&self, frame: Frame) -> Result<(), Closed> {
        let message = match frame {
            Frame::Text(text) => Message::text(text),
            Frame::Binary(bytes) => Message::Binary(bytes),
            Frame::Ping(bytes) => Message::Ping(bytes),
            Frame::Pong(bytes) => Message::Pong(bytes),
            Frame::Close(end) => {
                let (code, reason) = end.unwrap_or((1000, String::new()));
                self.close(code, &reason).await;
                return Ok(());
            }
        };
        let (done, is_out) = oneshot::channel();
        if self.orders.send(Order::Send(message, done)).await.is_ok() && is_out.await == Ok(true) {
            return Ok(());
        }
        Err(self.closed().await)
    }

    /// Says goodbye, and does not wait for the other side.
    pub async fn say_goodbye(&self, code: u16, reason: &str) {
        // An error means that the connection is already at its end.
        let order = Order::Close(code, reason.to_owned());
        self.orders.send(order).await.ok();
    }

    /// Says goodbye, and waits until the other side does too, for not longer than `close_wait`.
    pub async fn close(&self, code: u16, reason: &str) -> Closed {
        self.say_goodbye(code, reason).await;
        self.closed().await
    }

    /// Ends the connection at once, without a goodbye.
    pub fn abort(&self) {
        self.stop.cancel();
    }

    pub fn is_closed(&self) -> bool {
        self.end.borrow().is_some()
    }

    /// How the connection ended, if it did.
    pub fn end(&self) -> Option<Closed> {
        self.end.borrow().clone()
    }

    /// Waits for the end of the connection.
    pub async fn closed(&self) -> Closed {
        let mut end = self.end.clone();
        let closed = end.wait_for(Option::is_some).await;
        closed
            .ok()
            .and_then(|closed| closed.clone())
            .unwrap_or_default()
    }
}

struct Worker {
    stream: WebSocketStream<BoxedWire>,
    orders: mpsc::Receiver<Order>,
    options: SocketOptions,
    stop: CancellationToken,
    closed: Closed,
    /// For messages that go out compressed.
    zip: Option<Zip>,
}

impl Worker {
    async fn run(mut self, frames: &mpsc::Sender<Frame>) -> Closed {
        let stop = self.stop.clone();
        tokio::select! {
            () = self.work(frames) => {}
            () = stop.cancelled() => {}
        }
        self.closed
    }

    async fn work(&mut self, frames: &mpsc::Sender<Frame>) {
        let after = self.options.ping_after;
        let pings_when_quiet = self.options.library == Library::Aiohttp;
        let mut ping_at = after.map(|after| Instant::now() + after);
        // Until then, the answer to a ping must come.
        let mut pong_by: Option<Instant> = None;
        let mut lost_pings = 0;
        // Until then, the other side must close too.
        let mut end_by: Option<Instant> = None;
        // The reader has no room for this frame yet.
        let mut held: Option<Frame> = None;
        loop {
            let is_closing = end_by.is_some();
            tokio::select! {
                order = self.orders.recv(), if !is_closing => match order {
                    Some(Order::Send(message, done)) => {
                        let is_out = self.write(message).await;
                        // The sender may be gone already.
                        done.send(is_out).ok();
                        if !is_out {
                            return;
                        }
                    }
                    Some(Order::Close(code, reason)) => {
                        self.say_goodbye(code, &reason).await;
                        end_by = Some(Instant::now() + self.options.close_wait);
                    }
                    // Nobody can send any more, but the reader is still there.
                    None => std::future::pending().await,
                },
                room = frames.reserve(), if held.is_some() => {
                    let Ok(room) = room else { return };
                    if let Some(frame) = held.take() {
                        room.send(frame);
                    }
                }
                next = self.stream.next(), if held.is_none() || is_closing => {
                    let Some(next) = next else { break };
                    let Some(message) = self.message_of(next).await else { return };
                    if pings_when_quiet || matches!(message, Message::Pong(_)) {
                        pong_by = None;
                        lost_pings = 0;
                    }
                    if pings_when_quiet {
                        ping_at = after.map(|after| Instant::now() + after);
                    }
                    let frame = match message {
                        Message::Text(text) => Frame::Text(text.as_str().to_owned()),
                        Message::Binary(bytes) => Frame::Binary(bytes),
                        Message::Ping(bytes) => Frame::Ping(bytes),
                        Message::Pong(bytes) => Frame::Pong(bytes),
                        Message::Close(end) => {
                            let end = end.map(|end| (u16::from(end.code), end.reason.as_str().to_owned()));
                            let wait = self.hear_goodbye(end.clone());
                            end_by.get_or_insert(Instant::now() + wait);
                            Frame::Close(end)
                        }
                        Message::Frame(_) => continue,
                    };
                    if !self.options.shows_pings && matches!(frame, Frame::Ping(_) | Frame::Pong(_)) {
                        continue;
                    }
                    if self.closed.sent.is_some() && !matches!(frame, Frame::Close(_)) {
                        // Who says goodbye does not have to read any more.
                        frames.try_send(frame).ok();
                    } else if held.is_none() {
                        held = Some(frame);
                    }
                }
                () = until(ping_at), if !is_closing => {
                    if pong_by.is_none() {
                        // `websockets` gives each ping its own number, and nobody looks at it here.
                        if !self.write(Message::Ping(Bytes::new())).await {
                            return;
                        }
                        pong_by = self.options.ping_wait.map(|wait| Instant::now() + wait);
                    }
                    ping_at = after.map(|after| Instant::now() + after);
                }
                () = until(pong_by), if !is_closing => {
                    lost_pings += 1;
                    if lost_pings < self.options.lost_pings {
                        // A computer that slept answers this one.
                        if !self.write(Message::Ping(Bytes::new())).await {
                            return;
                        }
                        pong_by = self.options.ping_wait.map(|wait| Instant::now() + wait);
                        continue;
                    }
                    if pings_when_quiet {
                        let wait = self.options.ping_wait.unwrap_or_default().as_secs_f64();
                        self.closed.error = Some(format!("No PONG received after {wait:?} seconds"));
                        return;
                    }
                    self.closed.error = Some("keepalive ping timeout".to_owned());
                    return self.say_goodbye(1011, "keepalive ping timeout").await;
                }
                () = until(end_by) => break,
            }
        }
        // The reader still gets the last frame.
        if let Some(frame) = held {
            frames.send(frame).await.ok();
        }
    }

    /// Answers a goodbye that `tungstenite` cannot answer. After each other error the connection is at its end.
    async fn message_of(&mut self, next: Result<Message, Error>) -> Option<Message> {
        let error = match next {
            Ok(message) => return Some(message),
            Err(error) => error,
        };
        let Some(Goodbye(end)) = goodbye_of(&error).cloned() else {
            self.breaks(error).await;
            return None;
        };
        self.closed.by_other = self.closed.sent.is_none();
        match &end {
            Some((code, reason)) if self.options.library != Library::Aiohttp => {
                self.say_goodbye(*code, reason).await;
            }
            _ => self.say_goodbye(1000, "").await,
        }
        Some(Message::Close(end.map(|(code, reason)| CloseFrame {
            code: code.into(),
            reason: reason.into(),
        })))
    }

    /// The other side says goodbye. The result is the time that it has to go.
    fn hear_goodbye(&mut self, end: Option<(u16, String)>) -> Duration {
        let known = end.unwrap_or((1005, String::new()));
        if self.closed.sent.is_none() {
            // The library sends the same code back.
            self.closed.sent = Some(known.clone());
            self.closed.by_other = true;
        }
        self.closed.received = Some(known);
        if self.options.library == Library::Aiohttp {
            // `aiohttp` does not wait for the server to go.
            Duration::ZERO
        } else {
            self.options.close_wait
        }
    }

    /// Whether the message is out.
    async fn write(&mut self, message: Message) -> bool {
        let message = match &mut self.zip {
            Some(zip) => zip.frame(message),
            None => Ok(message),
        };
        let stream = &mut self.stream;
        let sending = async { stream.send(message?).await };
        // A connection that takes no bytes does not answer a ping either.
        let limit = self
            .options
            .ping_after
            .zip(self.options.ping_wait)
            .map(|(after, wait)| after + wait);
        let result = match limit {
            Some(limit) => timeout(limit, sending)
                .await
                .unwrap_or(Err(Error::ConnectionClosed)),
            None => sending.await,
        };
        if let Err(error) = result {
            // What the other side said before it went away tells more than this error.
            while let Ok(Some(next)) = timeout(Duration::from_millis(100), self.stream.next()).await
            {
                match next {
                    Ok(Message::Close(Some(end))) => {
                        self.closed.received =
                            Some((u16::from(end.code), end.reason.as_str().to_owned()));
                    }
                    Ok(_) => {}
                    Err(error) => {
                        if let Some(Goodbye(Some(end))) = goodbye_of(&error) {
                            self.closed.received = Some(end.clone());
                        }
                        break;
                    }
                }
            }
            self.closed.error.get_or_insert(error.to_string());
            return false;
        }
        true
    }

    async fn say_goodbye(&mut self, code: u16, reason: &str) {
        if self.closed.sent.is_some() {
            return;
        }
        let frame = CloseFrame {
            code: CloseCode::from(code),
            reason: short(reason).into(),
        };
        let sending = self.stream.close(Some(frame));
        match timeout(self.options.close_wait, sending).await {
            Ok(Ok(())) => self.closed.sent = Some((code, short(reason).to_owned())),
            Ok(Err(error)) => self.closed.error = Some(error.to_string()),
            Err(_) => {}
        }
    }

    /// The connection cannot go on.
    async fn breaks(&mut self, error: Error) {
        let is_aiohttp = self.options.library == Library::Aiohttp;
        if is_aiohttp && self.closed.sent.is_some() {
            return;
        }
        let (code, why) = match error {
            Error::Io(ref error) if let Some(fault) = fault_of(error) => match fault {
                Fault::Broken | Fault::WrongGoodbye(_) => (1002, fault.to_string()),
                Fault::TooLarge { .. } => (1009, fault.to_string()),
                Fault::NoText { is_goodbye, .. }
                    if !is_goodbye && !self.options.explains_bad_text =>
                {
                    (1007, String::new())
                }
                Fault::NoText { .. } => (1007, fault.to_string()),
            },
            // The other side is gone, or both sides closed.
            Error::ConnectionClosed
            | Error::AlreadyClosed
            | Error::Io(_)
            | Error::Protocol(ProtocolError::ResetWithoutClosingHandshake) => return,
            Error::Capacity(CapacityError::MessageTooLong { size, max_size }) if is_aiohttp => (
                1009,
                format!("Message size {size} exceeds limit {max_size}"),
            ),
            Error::Capacity(CapacityError::MessageTooLong { size, max_size }) => (
                1009,
                format!("frame with {size} bytes exceeds limit of {max_size} bytes"),
            ),
            Error::Protocol(ProtocolError::InvalidOpcode(code)) if is_aiohttp => {
                (1002, format!("Unexpected opcode={code}"))
            }
            Error::Protocol(ProtocolError::InvalidOpcode(_)) => (1002, "invalid opcode".to_owned()),
            Error::Protocol(
                ProtocolError::MaskedFrameFromServer | ProtocolError::UnmaskedFrameFromClient,
            ) => (1002, "incorrect masking".to_owned()),
            Error::Protocol(error) => (1002, wrong_frame(&error, is_aiohttp)),
            error => (1002, error.to_string()),
        };
        // `aiohttp` does not tell the other side what is wrong.
        self.say_goodbye(code, if is_aiohttp { "" } else { &why })
            .await;
        self.closed.error = Some(why);
    }
}

/// The words of the Python library for a wrong frame.
fn wrong_frame(error: &ProtocolError, is_aiohttp: bool) -> String {
    let [websockets, aiohttp] = match error {
        ProtocolError::NonZeroReservedBits => [
            "reserved bits must be 0",
            "Received frame with non-zero reserved bits",
        ],
        ProtocolError::FragmentedControlFrame => [
            "fragmented control frame",
            "Received fragmented control frame",
        ],
        ProtocolError::ControlFrameTooBig => [
            "control frame too long",
            "Control frame payload cannot be larger than 125 bytes",
        ],
        ProtocolError::UnexpectedContinueFrame => [
            "unexpected continuation frame",
            "Continuation frame for non started message",
        ],
        ProtocolError::ExpectedFragment(_) if !is_aiohttp => ["expected a continuation frame"; 2],
        ProtocolError::ExpectedFragment(kind) => {
            let code = u8::from(OpCode::Data(*kind));
            return format!("The opcode in non-fin frame is expected to be zero, got {code}");
        }
        error => return error.to_string(),
    };
    if is_aiohttp { aiohttp } else { websockets }.to_owned()
}

/// What was wrong with a frame.
fn fault_of(error: &io::Error) -> Option<&Fault> {
    error.get_ref()?.downcast_ref()
}

fn goodbye_of(error: &Error) -> Option<&Goodbye> {
    match error {
        Error::Io(error) => error.get_ref()?.downcast_ref(),
        _ => None,
    }
}

async fn until(at: Option<Instant>) {
    match at {
        Some(at) => sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// The reason has at most 123 bytes.
fn short(reason: &str) -> &str {
    let mut end = reason.len().min(123);
    while !reason.is_char_boundary(end) {
        end -= 1;
    }
    &reason[..end]
}
