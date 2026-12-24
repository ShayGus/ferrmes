//! `websockets`, with and without `async`, and the web socket object of `aiohttp`.

use std::{
    hash::{BuildHasher, Hasher, RandomState},
    net::IpAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU16, Ordering::Relaxed},
    },
    time::Duration,
};

use ferrmes_net::{
    client::{OnRedirect, Options, Redirect},
    error::Library,
    proxy::Proxies,
    socket::{Closed, Frame, Sender, Socket, SocketOptions},
};
use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use hyper::body::Bytes;
use tokio::{sync::Mutex as Turn, time::timeout};

use crate::{
    aiohttp::texts,
    common::{
        answer, as_pairs, from_json, given, itself, lock, lost, no_field, pairs, proxy_of, raise,
        seconds, text_of, to_json,
    },
    record::{Record, field},
    ssl::trust_of,
};

const LIBRARY: Library = Library::Websockets;

/// The number of `websockets.protocol.State.OPEN`. `CLOSED` is 3.
const OPEN: i64 = 1;

pub(crate) const NAMES: Names = &[
    (
        "websockets.asyncio.client:connect",
        Native::Class {
            bases: &[],
            make: |args, world| Box::pin(async move { Ok(Dial::of(args, world, false)) }),
        },
    ),
    // The relay asks for a proxy only for `wss`. Its first address is on this computer.
    (
        "gateway.relay.ws_transport:_LoopbackConnect",
        Native::Class {
            bases: &["websockets.asyncio.client:connect"],
            make: |args, world| Box::pin(async move { Ok(Dial::of(args, world, true)) }),
        },
    ),
    // Hermes gives this class as `create_connection=`: no login goes out without TLS.
    (
        "gateway.relay.ws_transport:_TlsOrLoopbackHops",
        Native::Class {
            bases: &["websockets.asyncio.client:ClientConnection"],
            make: only_connect,
        },
    ),
    (
        "websockets.asyncio.client:ClientConnection",
        Native::Class {
            bases: &[],
            make: only_connect,
        },
    ),
    // Hermes only asks if a connection is open.
    (
        "websockets.protocol:State",
        Native::Class {
            bases: &["enum:IntEnum"],
            make: |args, _| Box::pin(async move { args.need(0, "value").cloned() }),
        },
    ),
    (
        "websockets.protocol:State.OPEN",
        Native::Value(|| OPEN.into()),
    ),
    (
        "websockets.sync.client:connect",
        Native::Function(|args, _| Box::pin(async move { open(&args, false, false).await })),
    ),
];

/// `connect(uri, ...)`
async fn open(args: &Args, is_async: bool, only_secure_proxy: bool) -> Result {
    let url = text_of(args.need(0, "uri")?);
    let limit = |name| given(args, name).map(seconds);
    let mut options = SocketOptions::new(LIBRARY);
    if let Some(most) = given(args, "max_size") {
        options.max_message = most.int().and_then(|most| usize::try_from(most).ok());
    }
    options.compresses = given(args, "compression").is_none_or(|way| !way.is_none());
    options.ping_after = limit("ping_interval").unwrap_or(options.ping_after);
    options.ping_wait = limit("ping_timeout").unwrap_or(options.ping_wait);
    // `None` waits without an end. A day is as good, because the caller has its own limit.
    options.close_wait = limit("close_timeout").map_or(options.close_wait, |wait| {
        wait.unwrap_or(Duration::from_hours(24))
    });
    let proxies = match given(args, "proxy") {
        _ if only_secure_proxy => Proxies::SecureOnly,
        None | Some(Val::Bool(true)) => Proxies::Environment,
        proxy => proxy_of(LIBRARY, proxy)?.unwrap_or(Proxies::None),
    };
    let client = Options {
        proxies,
        trust: trust_of(args.named("ssl")).unwrap_or_default(),
        on_redirect: args.named("create_connection").map(|_| only_with_tls()),
        ..Options::new(LIBRARY)
    }
    .build();
    let protocols = args.named("subprotocols").map_or_default(texts);
    let mut request = client
        .socket(&url)
        .options(options)
        .protocols(protocols.iter().map(String::as_str));
    if let Some(wait) = limit("open_timeout") {
        request = request.wait(wait);
    }
    if let Some(origin) = args.named("origin") {
        request = request.header("Origin", &text_of(origin));
    }
    if let Some(agent) = args.named("user_agent_header") {
        request = request.header("User-Agent", &text_of(agent));
    }
    for (name, value) in as_pairs(&args.named("additional_headers").map_or_default(pairs)) {
        request = request.header(name, value);
    }
    let socket = request
        .open()
        .await
        .map_err(|error| lost(&error, LIBRARY, &url))?;
    Ok(Val::object(Connection::new(socket, is_async)))
}

/// The constructor of a class that Hermes only names.
fn only_connect(_: Args, _: &World) -> BoxFuture<'_, Result> {
    Box::pin(async {
        Err(raise(
            "builtins:TypeError",
            "only connect makes a connection",
        ))
    })
}

/// The check of the relay: no redirect to an address without TLS, except on this computer.
fn only_with_tls() -> OnRedirect {
    Arc::new(|redirect: Redirect| {
        Box::pin(async move {
            let host = redirect
                .next
                .host_str()
                .unwrap_or_default()
                .trim_matches(['[', ']']);
            let is_here = host.eq_ignore_ascii_case("localhost")
                || host
                    .parse::<IpAddr>()
                    .is_ok_and(|address| address.is_loopback());
            if matches!(redirect.next.scheme(), "wss" | "https") || is_here {
                return Ok(());
            }
            let text = format!(
                "relay redirect to ws://{host} refused: credentials go only over wss:// or to localhost"
            );
            Err(Error::new("builtins:ConnectionError", text).into())
        })
    })
}

/// `websockets.connect(...)`: `await`, `async with`, or `async for`, which connects again and again.
struct Dial {
    args: Args,
    world: World,
    only_secure_proxy: bool,
    current: Mutex<Val>,
    /// The wait before the next try of `async for`. `None` after a connection that was open.
    wait: Mutex<Option<Duration>>,
}

impl Dial {
    fn of(args: Args, world: &World, only_secure_proxy: bool) -> Val {
        Val::object(Self {
            args,
            world: world.clone(),
            only_secure_proxy,
            current: Mutex::default(),
            wait: Mutex::default(),
        })
    }

    async fn open(&self) -> Result {
        let connection = open(&self.args, true, self.only_secure_proxy).await?;
        *lock(&self.current) = connection.clone();
        Ok(connection)
    }

    async fn close(&self) {
        let connection = std::mem::take(&mut *lock(&self.current));
        if let Some(connection) = connection.as_object::<Connection>() {
            connection.sender.close(1000, "").await;
        }
    }

    /// The next connection of `async for`.
    async fn again(&self) -> Result {
        self.close().await;
        loop {
            let error = match self.open().await {
                Ok(connection) => {
                    *lock(&self.wait) = None;
                    return Ok(connection);
                }
                Err(error) => error,
            };
            if !self.can_retry(&error) {
                return Err(error);
            }
            let now = self.next_wait();
            tokio::time::sleep(now).await;
        }
    }

    /// `websockets.client.backoff`: a random wait first, then from 3.1 to 90 seconds.
    fn next_wait(&self) -> Duration {
        const LEAST: Duration = Duration::from_millis(3100);
        const MOST: Duration = Duration::from_secs(90);
        let mut wait = lock(&self.wait);
        let now = wait.unwrap_or_else(|| Duration::from_secs(5).mul_f64(random_part()));
        *wait = Some(wait.map_or(LEAST, |last| last.mul_f64(1.618).min(MOST)));
        now
    }

    /// `websockets.asyncio.client.process_exception`
    fn can_retry(&self, error: &Error) -> bool {
        let is = |class| self.world.comes_from(error.class(), class);
        let status = field(&field(&error.clone().into(), "response"), "status_code").int();
        is("builtins:OSError")
            || is("websockets.exceptions:InvalidMessage")
            || matches!(status, Some(500 | 502 | 503 | 504))
    }
}

/// A number from 0 to 1.
fn random_part() -> f64 {
    let number = RandomState::new().build_hasher().finish() >> 32;
    f64::from(u32::try_from(number).unwrap_or_default()) / f64::from(u32::MAX)
}

impl Object for Dial {
    fn class(&self) -> &'static str {
        "websockets.asyncio.client:connect"
    }

    fn has(&self, name: &str) -> bool {
        [
            "__await__",
            "__aenter__",
            "__aexit__",
            "__aiter__",
            "__anext__",
        ]
        .contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "__await__" | "__aenter__" => world.later(async move { self.open().await }),
                "__aexit__" => world.later(async move {
                    self.close().await;
                    Ok(Val::None)
                }),
                "__aiter__" => itself(&self),
                "__anext__" => world.later(async move { self.again().await }),
                _ => return Err(no_field("websockets.asyncio.client:connect", name)),
            })
        })
    }
}

/// `ConnectionClosed` of `websockets`
fn ended(closed: &Closed) -> Error {
    let frame = |end: &Option<(u16, String)>| {
        end.as_ref().map_or(Val::None, |(code, reason)| {
            Record::of(
                "websockets.frames:Close",
                [
                    ("code", usize::from(*code).into()),
                    ("reason", reason.as_str().into()),
                ],
            )
        })
    };
    let error = Error::new(closed.class(), closed.to_string());
    let error = error
        .with("rcvd", frame(&closed.received))
        .with("sent", frame(&closed.sent));
    error
        .with("code", usize::from(closed.code()))
        .with("reason", closed.reason())
}

/// A message of Python as a frame.
fn frame_of(value: &Val) -> Result<Frame> {
    match value {
        Val::Text(text) => Ok(Frame::Text(text.to_string())),
        value => {
            let bytes = value.bytes().ok_or_else(|| {
                Error::new("builtins:TypeError", "data must be str, bytes, or iterable")
            })?;
            Ok(Frame::Binary(Bytes::copy_from_slice(bytes)))
        }
    }
}

/// The text or the bytes of a ping or a pong.
fn payload(args: &Args, name: &str) -> Bytes {
    let value = args.get(0, name).cloned().unwrap_or_default();
    match value.bytes() {
        Some(bytes) => Bytes::copy_from_slice(bytes),
        None if value.is_none() => Bytes::new(),
        None => value.to_text().into(),
    }
}

/// `code=1000, reason=""` of `close`, and `message=` of `aiohttp`.
fn goodbye(args: &Args, name: &str) -> (u16, String) {
    let code = args
        .get(0, "code")
        .and_then(Val::int)
        .and_then(|code| u16::try_from(code).ok());
    let reason = args.get(1, name).map(|reason| match reason.bytes() {
        Some(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        None => reason.to_text(),
    });
    (code.unwrap_or(1000), reason.unwrap_or_default())
}

/// `websockets.asyncio.client.ClientConnection` and the one of `websockets.sync.client`
struct Connection {
    is_async: bool,
    socket: Turn<Socket>,
    sender: Sender,
    protocol: Option<String>,
}

impl Connection {
    fn new(socket: Socket, is_async: bool) -> Self {
        Self {
            is_async,
            sender: socket.sender(),
            protocol: socket.protocol().map(str::to_owned),
            socket: Turn::new(socket),
        }
    }

    async fn receive(&self) -> Result {
        let busy = || {
            Error::new(
                "websockets.exceptions:ConcurrencyError",
                "cannot call recv while another coroutine is already running recv or recv_streaming",
            )
        };
        let mut socket = self.socket.try_lock().map_err(|_| busy())?;
        loop {
            match socket.next().await {
                Some(Frame::Text(text)) => return Ok(text.into()),
                Some(Frame::Binary(bytes)) => return Ok(bytes.to_vec().into()),
                Some(Frame::Ping(_) | Frame::Pong(_)) => {}
                Some(Frame::Close(_)) | None => return Err(ended(&self.sender.closed().await)),
            }
        }
    }

    /// `recv(timeout=)`, which only the connection without `async` has.
    async fn receive_within(&self, limit: Option<Duration>) -> Result {
        let Some(limit) = limit else {
            return self.receive().await;
        };
        let late = || {
            Error::new(
                "builtins:TimeoutError",
                format!("timed out in {:.1}s", limit.as_secs_f64()),
            )
        };
        timeout(limit, self.receive())
            .await
            .unwrap_or_else(|_| Err(late()))
    }

    async fn next(&self) -> Result {
        let end = if self.is_async {
            "builtins:StopAsyncIteration"
        } else {
            "builtins:StopIteration"
        };
        self.receive().await.map_err(|error| {
            if error.class() == "websockets.exceptions:ConnectionClosedOK" {
                Error::new(end, "")
            } else {
                error
            }
        })
    }

    async fn work(self: Arc<Self>, name: &str, args: Args) -> Result {
        let sent = |result: std::result::Result<(), Closed>| {
            result.map(|()| Val::None).map_err(|closed| ended(&closed))
        };
        match name {
            "recv" => {
                let limit = if self.is_async {
                    None
                } else {
                    args.get(0, "timeout").and_then(seconds)
                };
                self.receive_within(limit).await
            }
            "send" => sent(self.sender.send(frame_of(args.need(0, "message")?)?).await),
            "ping" => sent(self.sender.send(Frame::Ping(payload(&args, "data"))).await),
            "pong" => sent(self.sender.send(Frame::Pong(payload(&args, "data"))).await),
            "close" => {
                let (code, reason) = goodbye(&args, "reason");
                self.sender.close(code, &reason).await;
                Ok(Val::None)
            }
            "wait_closed" => {
                self.sender.closed().await;
                Ok(Val::None)
            }
            "__anext__" | "__next__" => self.next().await,
            "__aenter__" | "__enter__" => Ok(itself(&self)),
            // `__aexit__` and `__exit__`
            _ => {
                self.sender.close(1000, "").await;
                Ok(Val::None)
            }
        }
    }
}

impl Object for Connection {
    fn class(&self) -> &'static str {
        if self.is_async {
            "websockets.asyncio.client:ClientConnection"
        } else {
            "websockets.sync.client:ClientConnection"
        }
    }

    fn get(&self, name: &str) -> Option<Val> {
        let closed = || self.sender.end();
        Some(match name {
            "subprotocol" => self.protocol.clone().into(),
            "close_code" => closed().map(|closed| usize::from(closed.code())).into(),
            "close_reason" => closed().map(|closed| closed.reason().to_owned()).into(),
            "state" => if self.sender.is_closed() { 3 } else { OPEN }.into(),
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        let own: &[_] = if self.is_async {
            &[
                "__aiter__",
                "__anext__",
                "__aenter__",
                "__aexit__",
                "wait_closed",
            ]
        } else {
            &["__iter__", "__next__", "__enter__", "__exit__"]
        };
        own.contains(&name) || ["recv", "send", "ping", "pong", "close"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name.trim_start_matches("__a").trim_start_matches("__") == "iter__" {
                return Ok(itself(&self));
            }
            if !self.has(name) {
                return Err(no_field(self.class(), name));
            }
            let name = name.to_owned();
            answer(
                self.is_async,
                world,
                async move { self.work(&name, args).await },
            )
            .await
        })
    }
}

/// `WSMessage` of `aiohttp`
struct Message {
    kind: u16,
    data: Val,
    extra: Val,
}

const TEXT: u16 = 1;
const BINARY: u16 = 2;
const CLOSE: u16 = 8;
const PING: u16 = 9;
const PONG: u16 = 10;
const CLOSED: u16 = 257;
const ERROR: u16 = 258;

impl Message {
    fn of(kind: u16, data: Val, extra: Val) -> Arc<Self> {
        Arc::new(Self { kind, data, extra })
    }
}

impl Object for Message {
    fn class(&self) -> &'static str {
        "aiohttp._websocket.models:WSMessage"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "type" => Some(usize::from(self.kind).into()),
            "data" => Some(self.data.clone()),
            "extra" => Some(self.extra.clone()),
            _ => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        name == "json"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, _: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name == "json" {
                from_json(&text_of(&self.data))
            } else {
                Err(no_field("aiohttp._websocket.models:WSMessage", name))
            }
        })
    }
}

/// `aiohttp.ClientWebSocketResponse`
struct AiohttpSocket {
    socket: Turn<Socket>,
    sender: Sender,
    protocol: Option<String>,
    /// `ws_receive` of `ClientWSTimeout`
    limit: Option<Duration>,
    /// The other side said goodbye, or this side did.
    is_closing: AtomicBool,
    /// 0 is none.
    code: AtomicU16,
    problem: Mutex<Val>,
}

pub(crate) fn aiohttp_socket(socket: Socket, limit: Option<Duration>) -> Val {
    Val::object(AiohttpSocket {
        sender: socket.sender(),
        protocol: socket.protocol().map(str::to_owned),
        socket: Turn::new(socket),
        limit,
        is_closing: AtomicBool::new(false),
        code: AtomicU16::new(0),
        problem: Mutex::default(),
    })
}

impl AiohttpSocket {
    async fn receive(&self, limit: Option<Duration>) -> Result<Arc<Message>> {
        let gone = || Message::of(CLOSED, Val::None, Val::None);
        if self.is_closing.load(Relaxed) {
            return Ok(gone());
        }
        let busy = || {
            Error::new(
                "builtins:RuntimeError",
                "Concurrent call to receive() is not allowed",
            )
        };
        let mut socket = self.socket.try_lock().map_err(|_| busy())?;
        let next = match limit.or(self.limit) {
            None => socket.next().await,
            Some(limit) => timeout(limit, socket.next()).await.map_err(|_| {
                self.code.store(1006, Relaxed);
                Error::new("builtins:TimeoutError", "")
            })?,
        };
        Ok(match next {
            Some(Frame::Text(text)) => Message::of(TEXT, text.into(), "".into()),
            Some(Frame::Binary(bytes)) => Message::of(BINARY, bytes.to_vec().into(), "".into()),
            Some(Frame::Ping(bytes)) => Message::of(PING, bytes.to_vec().into(), "".into()),
            Some(Frame::Pong(bytes)) => Message::of(PONG, bytes.to_vec().into(), "".into()),
            Some(Frame::Close(end)) => {
                self.is_closing.store(true, Relaxed);
                let (code, reason) = end.unwrap_or_default();
                self.code
                    .store(self.sender.closed().await.aiohttp_code(), Relaxed);
                Message::of(CLOSE, usize::from(code).into(), reason.into())
            }
            None => {
                let was_closing = self.is_closing.swap(true, Relaxed);
                let closed = self.sender.closed().await;
                if was_closing {
                    return Ok(gone());
                }
                self.code.store(closed.aiohttp_code(), Relaxed);
                match (&closed.error, &closed.sent) {
                    // A wrong frame came, and this side said so.
                    (Some(text), Some((code, _))) => {
                        let error =
                            Error::new("aiohttp._websocket.models:WebSocketError", text.as_str())
                                .with("code", usize::from(*code));
                        let error = Val::from(error);
                        *lock(&self.problem) = error.clone();
                        Message::of(ERROR, error, Val::None)
                    }
                    _ => gone(),
                }
            }
        })
    }

    async fn close(&self, code: u16, reason: &str) -> bool {
        let was_open = !self.is_closing.swap(true, Relaxed) && !self.sender.is_closed();
        let closed = self.sender.close(code, reason).await;
        if was_open {
            self.code.store(
                closed
                    .received
                    .map_or(1006, |(code, _)| if code == 1005 { 1000 } else { code }),
                Relaxed,
            );
        }
        was_open
    }

    async fn send(&self, frame: Frame) -> Result {
        let lost = |_| {
            Error::new(
                "aiohttp.client_exceptions:ClientConnectionResetError",
                "Cannot write to closing transport",
            )
        };
        self.sender
            .send(frame)
            .await
            .map(|()| Val::None)
            .map_err(lost)
    }

    async fn typed(&self, args: &Args, kind: u16, name: &str) -> Result {
        let message = self
            .receive(args.named("timeout").and_then(seconds))
            .await?;
        if message.kind == kind {
            return Ok(message.data.clone());
        }
        let text = format!(
            "Received message {}:{} is not WSMsgType.{name}",
            message.kind,
            message.data.repr()
        );
        Err(Error::new(
            "aiohttp.client_exceptions:WSMessageTypeError",
            text,
        ))
    }

    async fn work(self: Arc<Self>, name: &str, args: Args, world: &World) -> Result {
        match name {
            "receive" => Ok(Val::Object(
                self.receive(args.get(0, "timeout").and_then(seconds))
                    .await?,
            )),
            "receive_str" => self.typed(&args, TEXT, "TEXT").await,
            "receive_bytes" => self.typed(&args, BINARY, "BINARY").await,
            "receive_json" => from_json(&text_of(&self.typed(&args, TEXT, "TEXT").await?)),
            "send_str" => {
                self.send(Frame::Text(args.text(0, "data")?.to_owned()))
                    .await
            }
            "send_bytes" => self.send(frame_of(args.need(0, "data")?)?).await,
            "send_json" => {
                let data = args
                    .items
                    .first()
                    .or_else(|| given(&args, "data"))
                    .cloned()
                    .unwrap_or_default();
                let text = to_json(&data, false, world).await?;
                self.send(Frame::Text(text)).await
            }
            "ping" => self.send(Frame::Ping(payload(&args, "message"))).await,
            "pong" => self.send(Frame::Pong(payload(&args, "message"))).await,
            "close" => {
                let (code, reason) = goodbye(&args, "message");
                Ok(self.close(code, &reason).await.into())
            }
            "__aenter__" => Ok(itself(&self)),
            "__anext__" => {
                let message = self.receive(None).await?;
                if matches!(message.kind, CLOSE | CLOSED) {
                    return Err(Error::new("builtins:StopAsyncIteration", ""));
                }
                Ok(Val::Object(message))
            }
            // `__aexit__`
            _ => {
                self.close(1000, "").await;
                Ok(Val::None)
            }
        }
    }
}

impl Object for AiohttpSocket {
    fn class(&self) -> &'static str {
        "aiohttp.client_ws:ClientWebSocketResponse"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "closed" => (self.is_closing.load(Relaxed) || self.sender.is_closed()).into(),
            "close_code" => Some(self.code.load(Relaxed))
                .filter(|code| *code > 0)
                .map(usize::from)
                .into(),
            "protocol" => self.protocol.clone().into(),
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        [
            "receive",
            "receive_str",
            "receive_bytes",
            "receive_json",
            "send_str",
            "send_bytes",
            "send_json",
            "ping",
            "pong",
            "close",
            "exception",
            "__aiter__",
            "__anext__",
            "__aenter__",
            "__aexit__",
        ]
        .contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "__aiter__" => Ok(itself(&self)),
                "exception" => Ok(lock(&self.problem).clone()),
                name if self.has(name) => {
                    let name = name.to_owned();
                    let own = world.clone();
                    Ok(world.later(async move { self.work(&name, args, &own).await }))
                }
                name => Err(no_field("aiohttp.client_ws:ClientWebSocketResponse", name)),
            }
        })
    }
}
