mod body;
#[cfg(test)]
mod tests;

use std::{
    error::Error,
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    pin::pin,
    sync::{Mutex, PoisonError},
    time::Duration,
};

use axum::{
    Router,
    body::{Body, HttpBody as _},
    extract::{ConnectInfo, Request},
    http::{
        HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Version,
        header::{CONNECTION, REFERER, SERVER, USER_AGENT},
    },
    middleware::{self, Next},
    response::{IntoResponse as _, Response},
};
use chrono::Local;
use hyper::{body::Incoming, server::conn::http1, service::service_fn};
use hyper_util::rt::TokioIo;
use socket2::{Domain, Protocol, Socket, Type};
use tokio::{
    net::{TcpListener, TcpStream, lookup_host},
    task::AbortHandle,
    time::timeout,
};
use tokio_util::{
    sync::{CancellationToken, DropGuard},
    task::TaskTracker,
};
use tower::ServiceExt as _;
use tracing::{error, info};

use crate::python;
pub(crate) use body::{ReadError, read_body};

/// How many connections can wait.
const BACKLOG: i32 = 128;
/// How long an open request can go on after the listener closes.
const LAST_REQUESTS: Duration = Duration::from_mins(1);

/// A web server that waits for the messages of a chat app. It stops when nobody has it any more.
#[derive(Debug)]
pub(crate) struct Listener {
    base_url: String,
    stop: DropGuard,
    /// Each open port, and each open connection.
    tasks: TaskTracker,
}

/// The listener cannot open. The texts are the ones of Python.
#[derive(Debug, thiserror::Error)]
pub enum ListenError {
    #[error("bind(): port must be 0-65535.")]
    Port,
    #[error("[Errno {number}] {reason}")]
    Lookup { number: i32, reason: String },
    #[error(
        "[Errno {number}] error while attempting to bind on address {address}: [errno {number}] {}",
        python::os_error_text(*.number).to_lowercase()
    )]
    Address { number: i32, address: String },
    #[error("could not bind on any address out of [{0}]")]
    NoAddress(String),
    #[error(transparent)]
    Io(#[from] io::Error),
}

impl ListenError {
    pub(crate) fn in_use(&self) -> bool {
        match self {
            Self::Address { number, .. } => {
                io::Error::from_raw_os_error(*number).kind() == io::ErrorKind::AddrInUse
            }
            Self::Io(error) => error.kind() == io::ErrorKind::AddrInUse,
            _ => false,
        }
    }
}

async fn refused(addrs: &[SocketAddr]) -> bool {
    matches!(timeout(Duration::from_secs(1),TcpStream::connect(addrs)).await,
        Ok(Err(error)) if error.kind()==io::ErrorKind::ConnectionRefused)
}

impl Listener {
    /// Opens the port on each address of the host. An empty host is each address of the computer.
    pub(crate) async fn open(app: Router, host: &str, port: &str) -> Result<Self, ListenError> {
        let app = app
            .fallback(async || (StatusCode::NOT_FOUND, "404: Not Found"))
            .method_not_allowed_fallback(async || {
                (StatusCode::METHOD_NOT_ALLOWED, "405: Method Not Allowed")
            });
        Self::start(app, host, port, None).await
    }

    /// As in `gateway/platforms/tcp_site.py`, webhooks and the API server
    /// keep their own router, including its treatment of unknown methods.
    pub(crate) async fn site(
        app: Router,
        host: &str,
        port: &str,
        tag: &str,
    ) -> Result<Self, ListenError> {
        Self::start(app, host, port, Some(tag)).await
    }

    async fn start(
        app: Router,
        host: &str,
        port: &str,
        site: Option<&str>,
    ) -> Result<Self, ListenError> {
        let port = port.parse().map_err(|_| ListenError::Port)?;
        let addrs = addresses(host, port).await?;
        let exclusive = site.is_some() && cfg!(target_os = "macos");
        let sockets = match bind(&addrs, !exclusive) {
            Err(error)
                if exclusive
                    && error.in_use()
                    && !matches!(python::strip(host), "" | "0.0.0.0" | "::" | "*")
                    && refused(&addrs).await =>
            {
                let tag = site.unwrap_or_default();
                info!(target:"gateway.platforms.tcp_site","[{tag}] {host}:{port} busy without a live listener (TIME_WAIT from the previous gateway); rebinding with SO_REUSEADDR");
                bind(&addrs, true)?
            }
            result => result?,
        };
        let bound = match sockets.first() {
            Some(socket) => socket.local_addr()?.port(),
            None => port,
        };
        let app = app.into_service::<Body>();
        // Around the whole router, so that the log sees each header of the answer.
        let app = Router::new()
            .fallback_service(app)
            .layer(middleware::from_fn(log_access));
        let stop = CancellationToken::new();
        let tasks = TaskTracker::new();
        for socket in sockets {
            tasks.spawn(serve(
                socket,
                app.clone(),
                stop.clone(),
                tasks.clone(),
                site == Some("webhook"),
            ));
        }
        Ok(Self {
            base_url: base_url(host, bound),
            stop: stop.drop_guard(),
            tasks,
        })
    }

    /// The address of the listener for programs on this computer.
    pub(crate) fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Closes the port, and waits for the open requests.
    pub(crate) async fn close(self) {
        drop(self.stop);
        self.tasks.close();
        self.tasks.wait().await;
    }
}

/// Takes the connections of one port. `axum::serve` does this too, but when it stops it waits for each connection that
/// has not sent a request yet, and a client can keep such a connection open for hours.
async fn serve(
    mut port: TcpListener,
    app: Router,
    stop: CancellationToken,
    tasks: TaskTracker,
    preserve_names: bool,
) {
    while let Some((stream, client)) = stop
        .run_until_cancelled(axum::serve::Listener::accept(&mut port))
        .await
    {
        tasks.spawn(serve_connection(
            stream,
            client,
            app.clone(),
            stop.clone(),
            preserve_names,
        ));
    }
}

#[derive(Clone)]
pub(crate) struct HeaderNames(pub Vec<String>);

async fn serve_connection(
    stream: TcpStream,
    client: SocketAddr,
    app: Router,
    stop: CancellationToken,
    preserve_names: bool,
) {
    let captured = Mutex::new((Vec::<u8>::new(), 0usize));
    let (read, write) = stream.into_split();
    let reader = tokio_util::io::InspectReader::new(read, |data: &[u8]| {
        if preserve_names {
            let mut bytes = captured.lock().unwrap_or_else(PoisonError::into_inner);
            let skipped = bytes.1.min(data.len());
            bytes.1 -= skipped;
            bytes.0.extend_from_slice(&data[skipped..]);
            let excess = bytes.0.len().saturating_sub(512 * 1024);
            bytes.0.drain(..excess);
        }
    });
    let stream = tokio::io::join(reader, write);
    let open = Mutex::new(None::<AbortHandle>);
    let service = service_fn(|mut request: hyper::Request<Incoming>| {
        request.extensions_mut().insert(ConnectInfo(client));
        if preserve_names {
            let mut bytes = captured.lock().unwrap_or_else(PoisonError::into_inner);
            let start = format!(
                "{} {} {:?}\r\n",
                request.method(),
                request.uri(),
                request.version()
            );
            if let Some(offset) = bytes
                .0
                .windows(start.len())
                .position(|part| part == start.as_bytes())
            {
                let head = &bytes.0[offset + start.len()..];
                if let Some(end) = head.windows(4).position(|part| part == b"\r\n\r\n") {
                    let names = head[..end]
                        .split(|&ch| ch == b'\n')
                        .filter_map(|line| {
                            let colon = line.iter().position(|&ch| ch == b':')?;
                            let name = std::str::from_utf8(&line[..colon]).ok()?;
                            Some(name.to_owned())
                        })
                        .collect();
                    request.extensions_mut().insert(HeaderNames(names));
                    let length = request
                        .headers()
                        .get(axum::http::header::CONTENT_LENGTH)
                        .and_then(|s| s.to_str().ok()?.parse::<usize>().ok())
                        .unwrap_or_default();
                    let consumed = (offset + start.len() + end + 4).saturating_add(length);
                    let buffered = bytes.0.len();
                    bytes.1 = consumed.saturating_sub(buffered);
                    bytes.0.drain(..consumed.min(buffered));
                }
            }
        }
        // The request goes on when its client leaves, as with `aiohttp`.
        let answer = tokio::spawn(app.clone().oneshot(request));
        *open.lock().unwrap_or_else(PoisonError::into_inner) = Some(answer.abort_handle());
        async { answer.await.map(|Ok(response)| response) }
    });
    let connection = http1::Builder::new().serve_connection(TokioIo::new(stream), service);
    let mut connection = pin!(connection);
    // A connection that fails has no one who can hear about it. `aiohttp` is silent too.
    if stop
        .run_until_cancelled(connection.as_mut())
        .await
        .is_some()
    {
        return;
    }
    let answer = open.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(answer) = answer {
        connection.as_mut().graceful_shutdown();
        if timeout(LAST_REQUESTS, connection).await.is_err() {
            answer.abort();
        }
    }
}

fn base_url(host: &str, port: u16) -> String {
    let host = match python::strip(host) {
        "" | "0.0.0.0" | "::" | "*" => "127.0.0.1",
        _ => host,
    };
    if host.contains(':') && !host.starts_with('[') {
        format!("http://[{host}]:{port}")
    } else {
        format!("http://{host}:{port}")
    }
}

async fn addresses(host: &str, port: u16) -> Result<Vec<SocketAddr>, ListenError> {
    if host.is_empty() {
        return Ok(vec![
            (Ipv4Addr::UNSPECIFIED, port).into(),
            (Ipv6Addr::UNSPECIFIED, port).into(),
        ]);
    }
    let found = lookup_host((host, port)).await;
    let mut addresses: Vec<_> = found.map_err(|error| lookup_error(&error))?.collect();
    addresses.dedup();
    Ok(addresses)
}

/// The error of the system has the text, but not the number that Python shows.
fn lookup_error(error: &io::Error) -> ListenError {
    let text = error.to_string();
    let reason = text.rsplit(": ").next().unwrap_or_default();
    let is_temporary = reason.starts_with("Temporary failure");
    ListenError::Lookup {
        number: if is_temporary { -3 } else { -2 },
        reason: reason.to_owned(),
    }
}

/// Opens a socket for each address. An address that this computer does not have is left out.
fn bind(addresses: &[SocketAddr], reuse: bool) -> Result<Vec<TcpListener>, ListenError> {
    let mut listeners = Vec::new();
    for address in addresses {
        // The computer can be without IPv6.
        let Ok(socket) = Socket::new(
            Domain::for_address(*address),
            Type::STREAM,
            Some(Protocol::TCP),
        ) else {
            continue;
        };
        socket.set_reuse_address(reuse)?;
        if address.is_ipv6() {
            // IPv4 has a socket of its own.
            socket.set_only_v6(true)?;
        }
        match socket.bind(&(*address).into()) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AddrNotAvailable => continue,
            Err(error) => {
                return Err(match error.raw_os_error() {
                    Some(number) => ListenError::Address {
                        number,
                        address: python::address_repr(*address),
                    },
                    None => error.into(),
                });
            }
        }
        listeners.push(socket);
    }
    if listeners.is_empty() {
        let addresses: Vec<_> = addresses
            .iter()
            .copied()
            .map(python::address_repr)
            .collect();
        return Err(ListenError::NoAddress(addresses.join(", ")));
    }
    let open = |socket: Socket| {
        socket.listen(BACKLOG)?;
        socket.set_nonblocking(true)?;
        TcpListener::from_std(socket.into())
    };
    Ok(listeners.into_iter().map(open).collect::<io::Result<_>>()?)
}

/// Marks an answer to a client that is gone.
#[derive(Clone, Copy)]
pub(crate) struct ClientIsGone;

/// Writes a line for each request, as `aiohttp` does.
async fn log_access(
    ConnectInfo(client): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    let time = Local::now().format("%d/%b/%Y:%H:%M:%S %z");
    let path = request
        .uri()
        .path_and_query()
        .map_or("/", |path| path.as_str());
    let first_line = format!("{} {path} {:?}", request.method(), request.version());
    let is_head = request.method() == Method::HEAD;
    let closes = request.version() == Version::HTTP_11
        && request
            .headers()
            .get(CONNECTION)
            .is_some_and(|value| value.as_bytes().eq_ignore_ascii_case(b"close"));
    let referer = header(request.headers(), &REFERER);
    let agent = header(request.headers(), &USER_AGENT);
    let mut response = next.run(request).await;
    let program = HeaderValue::from_static(python::PROGRAM);
    response.headers_mut().insert(SERVER, program);
    let size = if response.extensions().get::<ClientIsGone>().is_some() {
        0
    } else {
        size(&response, is_head, closes)
    };
    info!(
        target: "aiohttp.access",
        "{} [{time}] \"{first_line}\" {} {size} \"{referer}\" \"{agent}\"",
        client.ip(),
        response.status().as_u16(),
    );
    response
}

fn header(headers: &HeaderMap, name: &HeaderName) -> String {
    headers.get(name).map_or_else(
        || "-".to_owned(),
        |value| String::from_utf8_lossy(value.as_bytes()).into_owned(),
    )
}

/// The number of bytes that the client gets, with the headers.
fn size(response: &Response, is_head: bool, closes: bool) -> u64 {
    let line = |name: usize, value: usize| name + ": ".len() + value + "\r\n".len();
    let status = response.status();
    let headers = response.headers();
    let body = response.body().size_hint().exact().unwrap_or_default();
    let mut size = "HTTP/1.1 000 \r\n\r\n".len() + status.canonical_reason().map_or(0, str::len);
    size += headers
        .iter()
        .map(|(name, value)| line(name.as_str().len(), value.len()))
        .sum::<usize>();
    // The server adds these headers later.
    size += line("Date".len(), "Fri, 25 Dec 2026 08:37:40 GMT".len());
    if closes && !headers.contains_key(CONNECTION) {
        size += line("Connection".len(), "close".len());
    }
    size as u64 + if is_head { 0 } else { body }
}

/// The answer when the program has a fault, as `aiohttp` gives it for an error of Python.
pub(crate) fn fault(client: IpAddr, error: &(dyn Error + Sync)) -> Response {
    fault_of(client, "ValueError", error)
}

/// The answer when the program has a fault, naming the Python error class.
pub(crate) fn fault_of(client: IpAddr, kind: &str, error: &(dyn Error + Sync)) -> Response {
    error!(target: "aiohttp.server", "Error handling request from {client}\n{kind}: {error}");
    let text = "500 Internal Server Error\n\nServer got itself in trouble";
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        [(CONNECTION, "close")],
        text,
    )
        .into_response()
}
