//! The HTTP server, for the messages that chat apps send and for the API of the gateway. It is [`axum`] with the rules
//! that Hermes knows from the server of `aiohttp`: which ports it opens, the texts for a wrong address or a body that
//! is too large, work that goes on when the client leaves, and an end that waits for the last answers.
//!
//! ```no_run
//! # async fn example() -> std::io::Result<()> {
//! use axum::{Router, body::Body, extract::Path, response::{IntoResponse, Response}, routing::{get, post}};
//! use ferrmes_net::server;
//!
//! let app = Router::new()
//!     .route("/health", get(async || server::json(200, &serde_json::json!({"ok": true}))))
//!     .route("/hooks/{name}", post(async |Path(name): Path<String>, body: Body| -> Result<Response, Response> {
//!         let body = server::read(body, 1 << 20).await?;
//!         Ok(format!("{} bytes for {name}", body.len()).into_response())
//!     }));
//! let server = server::start(app, Some("127.0.0.1"), 8644).await?;
//! println!("{:?}", server.addresses());
//! server.stop().await;
//! # Ok(())
//! # }
//! ```

use std::{
    io,
    net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

pub use axum;
use axum::{
    Router,
    body::{Body, BodyDataStream, Bytes},
    extract::{ConnectInfo, Request, connect_info::Connected},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::{Next, from_fn},
    response::{IntoResponse, Response},
    serve::{IncomingStream, Listener},
};
use futures_util::{StreamExt, future::BoxFuture, stream};
use hyper::{ext::ReasonPhrase, upgrade::OnUpgrade};
use hyper_util::rt::TokioIo;
use serde::Serialize;
use socket2::{Domain, Socket as RawSocket, Type};
use tokio::{net::TcpStream, sync::mpsc, time::timeout};
use tokio_tungstenite::tungstenite::{handshake::derive_accept_key, protocol::Role};
use tokio_util::{
    sync::{CancellationToken, DropGuard},
    task::TaskTracker,
};
use tower_http::{services::ServeFile, set_header::SetResponseHeaderLayer};
use tracing::error;

use super::{
    connect::python_address,
    deflate,
    plain::Plain,
    socket::{Socket, SocketOptions},
};

/// The name of the server in each answer.
const NAME: HeaderValue = HeaderValue::from_static("Python/3.14 aiohttp/3.14.5");
/// So long the server reads the rest of a body that is too large.
const REST: Duration = Duration::from_secs(10);
/// So many clients can wait for a connection.
const WAITING: i32 = 128;

/// Listens on this address, see [`listen`]. The peer is there as `ConnectInfo<SocketAddr>`.
pub async fn start(app: Router, host: Option<&str>, port: u16) -> io::Result<Server> {
    serve(app, listen(host, port, true).await?)
}

/// The same for ports that are open already.
pub fn serve(app: Router, listeners: Vec<TcpListener>) -> io::Result<Server> {
    let server = Server::new();
    let (work, stop) = (server.tasks.clone(), server.end.clone());
    // The work goes on when the client leaves, as in `aiohttp`.
    let detached = from_fn(move |mut request: Request, next: Next| {
        let ends = request.extensions().get::<ConnectInfo<Ends>>();
        if let Some(client) = ends.map(|ConnectInfo(ends)| ends.client) {
            request.extensions_mut().insert(ConnectInfo(client));
        }
        let accept = request.headers().get(header::ACCEPT).cloned();
        let answer = work.spawn(stop.clone().run_until_cancelled_owned(next.run(request)));
        async move {
            let mut answer = answer.await.ok().flatten().unwrap_or_else(|| {
                error!("a request to the web server got no answer");
                problem(accept.as_ref())
            });
            let words = ReasonPhrase::from_static(reason(answer.status().as_u16()).as_bytes());
            answer.extensions_mut().get_or_insert(words);
            answer
        }
    });
    let app = app
        .layer(detached)
        .layer(SetResponseHeaderLayer::if_not_present(header::SERVER, NAME));
    server.open(app, listeners, |port| port)
}

/// The same with the rules of `uvicorn` in the place of those of `aiohttp`: the handler stops when its client leaves, and
/// nobody adds a header. The two ends of the connection are there as `ConnectInfo<Ends>`.
pub fn serve_plain(app: Router, listeners: Vec<TcpListener>) -> io::Result<Server> {
    Server::new().open(app, listeners, PlainPort)
}

/// The two ends of a connection.
#[derive(Clone, Debug)]
pub struct Ends {
    /// The address of the client.
    pub client: SocketAddr,
    /// The address that the client asked. `None` when the connection has ended already.
    pub own: Option<SocketAddr>,
    old: Arc<AtomicBool>,
}

impl Ends {
    /// The client speaks HTTP/1.0. With [`serve_plain`] its request looks like one of HTTP/1.1, and the answer must close
    /// the connection.
    pub fn is_old(&self) -> bool {
        self.old.load(Ordering::Relaxed)
    }
}

impl Connected<IncomingStream<'_, Port>> for Ends {
    fn connect_info(stream: IncomingStream<'_, Port>) -> Self {
        Self {
            client: *stream.remote_addr(),
            own: stream.io().local_addr().ok(),
            old: Arc::default(),
        }
    }
}

impl Connected<IncomingStream<'_, PlainPort>> for Ends {
    fn connect_info(stream: IncomingStream<'_, PlainPort>) -> Self {
        Self {
            client: *stream.remote_addr(),
            own: stream.io().wire().local_addr().ok(),
            old: stream.io().is_old(),
        }
    }
}

/// A server that runs. It stops when nobody has it any more.
#[derive(Debug)]
pub struct Server {
    addresses: Vec<SocketAddr>,
    /// No new connection, and no new request on the old ones.
    quiet: CancellationToken,
    /// The end of the work that is not ready.
    end: CancellationToken,
    tasks: TaskTracker,
    _guards: [DropGuard; 2],
}

impl Server {
    fn new() -> Self {
        let (quiet, end) = (CancellationToken::new(), CancellationToken::new());
        Self {
            addresses: Vec::new(),
            tasks: TaskTracker::new(),
            _guards: [quiet.clone().drop_guard(), end.clone().drop_guard()],
            quiet,
            end,
        }
    }

    fn open<L>(
        mut self,
        app: Router,
        listeners: Vec<TcpListener>,
        wrap: impl Fn(Port) -> L,
    ) -> io::Result<Self>
    where
        L: Listener<Addr = SocketAddr>,
        for<'a> Ends: Connected<IncomingStream<'a, L>>,
    {
        let app = app.into_make_service_with_connect_info::<Ends>();
        for listener in listeners {
            listener.set_nonblocking(true)?;
            self.addresses.push(listener.local_addr()?);
            let listener = wrap(Port(tokio::net::TcpListener::from_std(listener)?));
            let server = axum::serve(listener, app.clone())
                .with_graceful_shutdown(self.quiet.clone().cancelled_owned());
            let end = self.end.clone();
            self.tasks
                .spawn(end.run_until_cancelled_owned(server.into_future()));
        }
        Ok(self)
    }

    pub fn addresses(&self) -> &[SocketAddr] {
        &self.addresses
    }

    /// The port of the first address, for a server that asked for any port.
    pub fn port(&self) -> u16 {
        self.addresses.first().map_or(0, SocketAddr::port)
    }

    /// Takes no new request, and waits up to a minute for the answers that are not ready.
    pub async fn stop(&self) {
        self.stop_within(Duration::from_mins(1)).await;
    }

    pub async fn stop_within(&self, limit: Duration) {
        self.quiet.cancel();
        self.tasks.close();
        if timeout(limit, self.tasks.wait()).await.is_err() {
            self.end.cancel();
            self.tasks.wait().await;
        }
    }
}

/// A port whose connections send each piece at once.
#[derive(Debug)]
struct Port(tokio::net::TcpListener);

impl Listener for Port {
    type Io = TcpStream;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (TcpStream, SocketAddr) {
        let (wire, client) = Listener::accept(&mut self.0).await;
        wire.set_nodelay(true).ok();
        (wire, client)
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.0.local_addr()
    }
}

/// The same for connections that follow the rules of `uvicorn`.
#[derive(Debug)]
struct PlainPort(Port);

impl Listener for PlainPort {
    type Io = Plain;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Plain, SocketAddr) {
        let (wire, client) = self.0.accept().await;
        (Plain::new(wire), client)
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.0.local_addr()
    }
}

/// Opens the port. No host means each address of this computer, with IPv4 and IPv6. `reuse` takes a port over that an
/// earlier program left a moment ago.
pub async fn listen(host: Option<&str>, port: u16, reuse: bool) -> io::Result<Vec<TcpListener>> {
    let mut addresses: Vec<SocketAddr> = match host.filter(|host| !host.is_empty()) {
        None => vec![
            (Ipv4Addr::UNSPECIFIED, port).into(),
            (Ipv6Addr::UNSPECIFIED, port).into(),
        ],
        Some(host) => tokio::net::lookup_host((host.trim_matches(['[', ']']), port))
            .await?
            .collect(),
    };
    addresses.sort_unstable();
    addresses.dedup();
    let mut listeners = Vec::new();
    for address in &addresses {
        match bind(*address, reuse) {
            Ok(listener) => listeners.extend(listener),
            Err(problem) if problem.kind() == io::ErrorKind::AddrNotAvailable => {}
            Err(problem) => {
                let address = *address;
                return Err(io::Error::new(problem.kind(), NotFree { address, problem }));
            }
        }
    }
    if listeners.is_empty() {
        let shown: Vec<_> = addresses.iter().map(python_address).collect();
        let text = format!(
            "could not bind on any address out of [{}]",
            shown.join(", ")
        );
        return Err(io::Error::new(io::ErrorKind::AddrNotAvailable, text));
    }
    Ok(listeners)
}

/// The computer does not give the port. It is inside the error of [`listen`].
#[derive(Debug, thiserror::Error)]
#[error("error while attempting to bind on address {}: {}", python_address(.address), os_text(.problem))]
pub struct NotFree {
    address: SocketAddr,
    problem: io::Error,
}

impl NotFree {
    /// The number of the error, such as `EADDRINUSE`.
    pub fn number(&self) -> Option<i32> {
        self.problem.raw_os_error()
    }
}

/// `[errno 98] address already in use`
fn os_text(problem: &io::Error) -> String {
    let text = problem.to_string().to_lowercase();
    match (problem.raw_os_error(), text.split_once(" (os error")) {
        (Some(number), Some((text, _))) => format!("[errno {number}] {text}"),
        _ => text,
    }
}

/// `None` is a computer without IPv6, or without IPv4.
fn bind(address: SocketAddr, reuse: bool) -> io::Result<Option<TcpListener>> {
    let Ok(socket) = RawSocket::new(Domain::for_address(address), Type::STREAM, None) else {
        return Ok(None);
    };
    // On Windows this would take the port from a program that still runs.
    if reuse && !cfg!(windows) {
        socket.set_reuse_address(true)?;
    }
    if address.is_ipv6() {
        socket.set_only_v6(true)?;
    }
    socket.bind(&address.into())?;
    socket.listen(WAITING)?;
    Ok(Some(socket.into()))
}

/// The whole body. The error is the answer for a body with more than `most` bytes (413), or for one that broke.
pub async fn read(body: Body, most: usize) -> Result<Bytes, Response> {
    let mut pieces = body.into_data_stream();
    let mut all = Vec::new();
    while let Some(piece) = pieces.next().await {
        all.extend_from_slice(&piece.map_err(|problem| text(400, problem.to_string()))?);
        if all.len() > most {
            drop_rest(pieces);
            return Err(text(
                413,
                format!("Maximum request body size {most} exceeded."),
            ));
        }
    }
    Ok(all.into())
}

/// Reads the rest of a body that is too large, for a while. Without it the client could miss the answer.
pub fn drop_rest(mut pieces: BodyDataStream) {
    tokio::spawn(timeout(REST, async move {
        while let Some(Ok(_)) = pieces.next().await {}
    }));
}

/// The content of a file, or the part of it that the request asks for.
pub async fn file(path: &Path, request: &HeaderMap) -> Response {
    let mut wanted = Request::new(Body::empty());
    request.clone_into(wanted.headers_mut());
    match ServeFile::new(path).try_call(wanted).await {
        Ok(answer) => answer.map(Body::new),
        Err(why) => {
            error!("a file cannot go out: {why}");
            problem(request.get(header::ACCEPT))
        }
    }
}

pub fn text(status: u16, text: String) -> Response {
    (status_of(status), text).into_response()
}

fn status_of(status: u16) -> StatusCode {
    StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
}

/// The text of the answer is the one of `json.dumps`.
pub fn json(status: u16, value: &impl Serialize) -> Response {
    let kind = [(header::CONTENT_TYPE, "application/json; charset=utf-8")];
    match ferrmes_base::python::json_dumps(value) {
        Ok(text) => (status_of(status), kind, text).into_response(),
        Err(why) => {
            error!("an answer is no JSON: {why}");
            problem(None)
        }
    }
}

/// The status with its usual text, as `404: Not Found`. A [`Router`] gives it with
/// `.fallback(async || server::plain(404)).method_not_allowed_fallback(async || server::plain(405))`.
pub fn plain(status: u16) -> Response {
    text(status, format!("{status}: {}", reason(status)))
}

/// The words of Python for a status.
pub fn reason(status: u16) -> &'static str {
    match status {
        413 => "Content Too Large",
        422 => "Unprocessable Content",
        status => status_of(status).canonical_reason().unwrap_or_default(),
    }
}

/// The answer after a time limit inside of a handler.
pub fn too_late() -> Response {
    let headers = [
        (header::CONTENT_TYPE, "text/plain"),
        (header::CONNECTION, "close"),
    ];
    (StatusCode::GATEWAY_TIMEOUT, headers).into_response()
}

/// The answer after a fault of this program. `accept` is the header of the request.
pub fn problem(accept: Option<&HeaderValue>) -> Response {
    let title = "500 Internal Server Error";
    let why = "Server got itself in trouble";
    let (kind, text) = if accept.is_some_and(|accept| {
        accept
            .to_str()
            .is_ok_and(|accept| accept.contains("text/html"))
    }) {
        let page = format!(
            "<html><head><title>{title}</title></head><body>\n<h1>{title}</h1>\n{why}\n</body></html>\n"
        );
        ("text/html; charset=utf-8", page)
    } else {
        ("text/plain; charset=utf-8", format!("{title}\n\n{why}"))
    };
    let headers = [(header::CONTENT_TYPE, kind), (header::CONNECTION, "close")];
    (StatusCode::INTERNAL_SERVER_ERROR, headers, text).into_response()
}

/// Writes a body piece by piece. The body ends when nobody has the writer any more.
#[derive(Clone, Debug)]
pub struct Writer(mpsc::Sender<io::Result<Bytes>>);

/// The client went away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gone;

impl Writer {
    /// A body whose bytes come later, such as events (`text/event-stream`).
    pub fn new() -> (Self, Body) {
        let (writer, written) = mpsc::channel(1);
        let pieces = stream::unfold(written, async |mut written: mpsc::Receiver<_>| {
            Some((written.recv().await?, written))
        });
        (Self(writer), Body::from_stream(pieces))
    }

    /// Waits as long as the client is slow.
    pub async fn write(&self, bytes: impl Into<Bytes>) -> Result<(), Gone> {
        self.0.send(Ok(bytes.into())).await.map_err(|_| Gone)
    }

    /// Breaks the connection, so that the client does not take the body for a whole one.
    pub async fn fail(&self) {
        let why = io::Error::other("the body has no end");
        self.0.send(Err(why)).await.ok();
    }

    /// Ends when the client goes away.
    pub async fn gone(&self) {
        self.0.closed().await;
    }
}

fn has(request: &Request, name: header::HeaderName, wanted: &str) -> bool {
    let value = request
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok());
    value.is_some_and(|value| {
        value
            .split(',')
            .any(|word| word.trim().eq_ignore_ascii_case(wanted))
    })
}

pub fn wants_socket(request: &Request) -> bool {
    request.method() == Method::GET
        && has(request, header::CONNECTION, "upgrade")
        && has(request, header::UPGRADE, "websocket")
}

/// Switches to a web socket. The handler gives the answer back, and the socket opens after that, so the work with it must
/// be in an own task. Without a request for a web socket the error is the answer.
pub fn socket(
    request: &mut Request,
    protocol: Option<&str>,
    options: SocketOptions,
) -> Result<(Response, BoxFuture<'static, io::Result<Socket>>), Response> {
    let key = request
        .headers()
        .get(header::SEC_WEBSOCKET_KEY)
        .filter(|_| wants_socket(request));
    let accept = key.map(|key| derive_accept_key(key.as_bytes()));
    let (Some(accept), Some(upgrade)) = (accept, request.extensions_mut().remove::<OnUpgrade>())
    else {
        return Err(text(
            400,
            "No WebSocket UPGRADE hdr: None\n Can \"Upgrade\" only to \"WebSocket\".".to_owned(),
        ));
    };
    let headers = [
        (header::UPGRADE, "websocket"),
        (header::CONNECTION, "Upgrade"),
        (header::SEC_WEBSOCKET_ACCEPT, &accept),
    ];
    let deflate = if options.compresses {
        deflate::accept(request.headers())
    } else {
        Ok(None)
    };
    let deflate = deflate.map_err(|why| {
        let headers = [(header::CONNECTION, "close")];
        let why = format!("Failed to open a WebSocket connection: {}.\n", why.text);
        (StatusCode::BAD_REQUEST, headers, why).into_response()
    })?;
    let mut answer = (StatusCode::SWITCHING_PROTOCOLS, headers).into_response();
    let deflate = deflate.map(|(extensions, deflate)| {
        let headers = answer.headers_mut();
        headers.insert(header::SEC_WEBSOCKET_EXTENSIONS, extensions);
        deflate
    });
    if let Some(protocol) = protocol.and_then(|protocol| HeaderValue::from_str(protocol).ok()) {
        answer
            .headers_mut()
            .insert(header::SEC_WEBSOCKET_PROTOCOL, protocol);
    }
    let protocol = protocol.map(str::to_owned);
    let socket = async move {
        let wire = upgrade.await.map_err(io::Error::other)?;
        Ok(Socket::open(
            Box::new(TokioIo::new(wire)),
            Role::Server,
            protocol,
            options,
            deflate,
        )
        .await)
    };
    Ok((answer, Box::pin(socket)))
}
