//! `http.server`, the server of the standard library of Python, on [`ferrmes_net::server`]. The A2A app uses it.
//!
//! Each request has a thread of its own, and the connection ends after the answer.

#[cfg(test)]
mod tests;

use std::{
    io,
    net::{SocketAddr, TcpListener, ToSocketAddrs},
    sync::{Arc, Mutex},
    time::Duration,
};

use ferrmes_net::server::{
    self, Writer,
    axum::{
        Router,
        body::{Body, BodyDataStream},
        extract::{ConnectInfo, Request as Wire},
        http::{HeaderValue, Method, Response as Head, StatusCode, Version, header},
        response::Response,
    },
};
use ferrmes_objects::{Args, Error, Key, Names, Native, Object, Result, Table, Val, World};
use futures_util::{StreamExt, future::BoxFuture};
use tokio::sync::{Mutex as Turn, oneshot};
use tokio_util::sync::CancellationToken;

use crate::{
    common::{lock, no_field, raise},
    headers::Headers,
};

pub(crate) const NAMES: Names = &[
    (
        "http.server:ThreadingHTTPServer",
        Native::Class {
            bases: &["http.server:HTTPServer", "socketserver:TCPServer"],
            make: |args, _| Box::pin(async move { Httpd::open(&args).map(Val::object) }),
        },
    ),
    (
        "http.server:BaseHTTPRequestHandler",
        Native::Class {
            bases: &["socketserver:StreamRequestHandler"],
            make: |args, _| {
                Box::pin(async move {
                    let exchange = args.need(0, "request")?.as_object::<Exchange>();
                    let exchange =
                        exchange.ok_or_else(|| raise("builtins:TypeError", "no connection"))?;
                    let server = args.need(2, "server")?.clone();
                    Ok(Val::object(Handler::of(exchange, server)))
                })
            },
        },
    ),
    // The first lines are read already. Hermes calls it from its own function with this name.
    (
        "http.server:BaseHTTPRequestHandler.parse_request",
        Native::Function(|_, _| Box::pin(async { Ok(true.into()) })),
    ),
    (
        "http.server:BaseHTTPRequestHandler.send_response",
        Native::Function(|args, world| {
            Box::pin(async move {
                let own = args.need(0, "self")?;
                let line = world.get(own, "requestline").await?;
                let code = args.need(1, "code")?;
                // Hermes has its own function for the lines of the log.
                let line = Args::new(["\"%s\" %s %s".into(), line, code.clone(), "-".into()]);
                world.call(own, "log_message", line).await?;
                let args = Args::new(args.items.iter().skip(1).cloned());
                world.call(own, "send_response_only", args).await
            })
        }),
    ),
];

/// The names of the server in an answer.
const NAME: HeaderValue = HeaderValue::from_static("BaseHTTP/0.6 Python/3.14.6");
/// So long an answer can go on after the end of the server.
const LAST_ANSWERS: Duration = Duration::from_hours(1);

/// `ThreadingHTTPServer`.
struct Httpd {
    address: SocketAddr,
    handler: Val,
    listener: Mutex<Option<TcpListener>>,
    /// `shutdown` ends `serve_forever`, and waits for it.
    quiet: CancellationToken,
    done: CancellationToken,
    /// What Hermes gives to its handlers.
    fields: Mutex<Table>,
}

impl Httpd {
    fn open(args: &Args) -> Result<Self> {
        let place = match args.need(0, "server_address")? {
            Val::Tuple(place) => place.to_vec(),
            _ => Vec::new(),
        };
        let (Some(host), Some(port)) = (
            place.first().and_then(Val::text),
            place.get(1).and_then(whole),
        ) else {
            return Err(raise("builtins:TypeError", "an address and a port"));
        };
        let port = u16::try_from(port)
            .map_err(|_| raise("builtins:OverflowError", "bind(): port must be 0-65535."))?;
        let listener = listen(host, port).map_err(|error| os_error(&error))?;
        Ok(Self {
            address: listener.local_addr().map_err(|error| os_error(&error))?,
            handler: args.need(1, "RequestHandlerClass")?.clone(),
            listener: Mutex::new(Some(listener)),
            quiet: CancellationToken::new(),
            done: CancellationToken::new(),
            fields: Mutex::default(),
        })
    }

    /// Takes requests until [`Self::quiet`]. The answers that are not ready go on after that.
    async fn serve(self: Arc<Self>, world: &World) -> Result {
        let _done = self.done.clone().drop_guard();
        let Some(listener) = lock(&self.listener).take() else {
            return Err(raise("builtins:ValueError", "Invalid file descriptor: -1"));
        };
        let (own, world) = (Arc::clone(&self), world.clone());
        let app = Router::new().fallback(move |ConnectInfo(client), wire: Wire| {
            let (own, world) = (Arc::clone(&own), world.clone());
            async move { own.take(client, wire, &world).await }
        });
        let server = server::serve(app, vec![listener]).map_err(|error| os_error(&error))?;
        self.quiet.cancelled().await;
        tokio::spawn(async move { server.stop_within(LAST_ANSWERS).await });
        Ok(Val::None)
    }

    /// Gives a request to a handler of Hermes, on a thread of its own.
    async fn take(self: Arc<Self>, client: SocketAddr, wire: Wire, world: &World) -> Response {
        let (exchange, answer) = Exchange::of(client, wire);
        let method = exchange.method.clone();
        let args = Args::new([
            Val::object(exchange),
            address(client),
            Val::Object(Arc::clone(&self) as _),
        ]);
        let (handler, own) = (self.handler.clone(), world.clone());
        let work = Work::new(async move {
            let handler = own.run(&handler, args).await?;
            let is_good = own.call(&handler, "parse_request", Args::default()).await?;
            if own.is_true(&is_good).await? {
                let name = format!("do_{method}");
                if own.has(&handler, &name).await {
                    own.call(&handler, &name, Args::default()).await?;
                } else {
                    let what = format!("Unsupported method ('{method}')");
                    refuse(&own, &handler, 501, &what).await?;
                }
            }
            Ok(Val::None)
        });
        if let Err(error) = start(work, world).await {
            tracing::error!(target: "http.server", "a request has no thread: {error}");
        }
        // Without an answer the connection only ends.
        answer.await.unwrap_or_else(|_| {
            let (writer, body) = Writer::new();
            tokio::spawn(async move { writer.fail().await });
            Response::new(body)
        })
    }
}

impl Object for Httpd {
    fn class(&self) -> &'static str {
        "http.server:ThreadingHTTPServer"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "server_address" => Some(address(self.address)),
            "server_port" => Some(usize::from(self.address.port()).into()),
            "RequestHandlerClass" => Some(self.handler.clone()),
            name => lock(&self.fields).get(&Key::from(Val::from(name))).cloned(),
        }
    }

    fn set(&self, name: &str, value: Val) -> bool {
        lock(&self.fields).insert(Val::from(name).into(), value);
        true
    }

    fn has(&self, name: &str) -> bool {
        ["serve_forever", "shutdown", "server_close"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "serve_forever" => return self.serve(world).await,
                "shutdown" => {
                    self.quiet.cancel();
                    self.done.cancelled().await;
                }
                "server_close" => drop(lock(&self.listener).take()),
                name => return Err(no_field(self.class(), name)),
            }
            Ok(Val::None)
        })
    }
}

fn whole(value: &Val) -> Option<i128> {
    match value {
        Val::Int(number) => Some(*number),
        _ => None,
    }
}

/// The port on one address. An address of IPv6 takes the connections of IPv4 too.
fn listen(host: &str, port: u16) -> io::Result<TcpListener> {
    let is_v6 = host.contains(':');
    let host = if host.is_empty() { "0.0.0.0" } else { host };
    let mut addresses = (host, port).to_socket_addrs()?;
    let address = addresses.find(|address| address.is_ipv6() == is_v6);
    TcpListener::bind(address.ok_or_else(|| io::Error::from(io::ErrorKind::AddrNotAvailable))?)
}

fn os_error(error: &io::Error) -> Error {
    let text = error.to_string();
    let text = text.split(" (os error").next().unwrap_or_default();
    match error.raw_os_error() {
        Some(number) => Error::new("builtins:OSError", format!("[Errno {number}] {text}"))
            .with("errno", i64::from(number))
            .with("strerror", text),
        None => Error::new("builtins:OSError", text),
    }
}

/// An address as Python shows it.
fn address(address: SocketAddr) -> Val {
    let (host, port) = (address.ip().to_string(), usize::from(address.port()));
    match address {
        SocketAddr::V4(_) => Val::tuple([host.into(), port.into()]),
        SocketAddr::V6(address) => Val::tuple([
            host.into(),
            port.into(),
            i64::from(address.flowinfo()).into(),
            i64::from(address.scope_id()).into(),
        ]),
    }
}

/// Starts the work on a thread of Python.
async fn start(work: Work, world: &World) -> Result<()> {
    let args = Args::default()
        .with("target", Val::object(work))
        .with("daemon", true);
    let thread = world.run(&world.name("threading:Thread")?, args).await?;
    world.call(&thread, "start", Args::default()).await?;
    Ok(())
}

/// The function of a thread.
struct Work(Mutex<Option<BoxFuture<'static, Result>>>);

impl Work {
    fn new(work: impl Future<Output = Result> + Send + 'static) -> Self {
        Self(Mutex::new(Some(Box::pin(work))))
    }
}

impl Object for Work {
    fn class(&self) -> &'static str {
        "builtins:method"
    }

    fn call<'a>(self: Arc<Self>, _: &'a str, _: Args, _: &'a World) -> BoxFuture<'a, Result> {
        let work = lock(&self.0).take();
        Box::pin(async move {
            if let Some(work) = work
                && let Err(error) = work.await
            {
                tracing::error!(target: "http.server", "Exception occurred during processing of request: {error}");
            }
            Ok(Val::None)
        })
    }
}

/// A request, and the way of its answer.
struct Exchange {
    method: Method,
    /// The address as it came.
    path: String,
    line: String,
    client: SocketAddr,
    headers: Arc<Headers>,
    body: Mutex<Option<Body>>,
    way: Mutex<Option<oneshot::Sender<Response>>>,
}

impl Exchange {
    fn of(client: SocketAddr, wire: Wire) -> (Self, oneshot::Receiver<Response>) {
        let (way, answer) = oneshot::channel();
        let (head, body) = wire.into_parts();
        let path = head.uri.to_string();
        // Otherwise a client could take the path for the address of another server.
        let path = match path.strip_prefix("//") {
            Some(rest) => format!("/{}", rest.trim_start_matches('/')),
            None => path,
        };
        let line = format!("{} {} {:?}", head.method, head.uri, head.version);
        let own = Self {
            method: head.method,
            path,
            line,
            client,
            headers: Arc::new(Headers::of("http.client:HTTPMessage", &head.headers)),
            body: Mutex::new(Some(body)),
            way: Mutex::new(Some(way)),
        };
        (own, answer)
    }
}

impl Object for Exchange {
    fn class(&self) -> &'static str {
        "socket:socket"
    }
}

/// `BaseHTTPRequestHandler`: what a class of Hermes gets from it.
struct Handler {
    exchange: Arc<Exchange>,
    server: Val,
    reader: Arc<Reader>,
    writer: Arc<Answer>,
    /// The status and the headers until they go out.
    head: Mutex<Head<()>>,
    fields: Mutex<Table>,
}

impl Handler {
    fn of(exchange: Arc<Exchange>, server: Val) -> Self {
        let body = lock(&exchange.body).take().unwrap_or_default();
        Self {
            exchange,
            server,
            reader: Arc::new(Reader(Turn::new((body.into_data_stream(), Vec::new())))),
            writer: Arc::default(),
            head: Mutex::default(),
            fields: Mutex::default(),
        }
    }

    fn header(&self, args: &Args) -> Result<()> {
        let (name, value) = (args.text(0, "keyword")?, args.need(1, "value")?.to_text());
        let wrong = || raise("builtins:ValueError", "a header with a wrong letter");
        let name = header::HeaderName::from_bytes(name.as_bytes()).map_err(|_| wrong())?;
        let value = HeaderValue::from_bytes(value.as_bytes()).map_err(|_| wrong())?;
        lock(&self.head).headers_mut().append(name, value);
        Ok(())
    }

    /// Sends the status and the headers. The body comes piece by piece, and the connection ends after it.
    fn answer(&self) {
        let (writer, body) = Writer::new();
        let (mut head, ()) = std::mem::take(&mut *lock(&self.head)).into_parts();
        head.version = Version::HTTP_10;
        head.headers.insert(header::SERVER, NAME);
        head.headers
            .insert(header::CONNECTION, HeaderValue::from_static("close"));
        *lock(&self.writer.0) = Some(writer);
        if let Some(way) = lock(&self.exchange.way).take() {
            // The client is gone when nobody takes it.
            way.send(Head::from_parts(head, body)).ok();
        }
    }
}

impl Object for Handler {
    fn class(&self) -> &'static str {
        "http.server:BaseHTTPRequestHandler"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let exchange = &self.exchange;
        Some(match name {
            "command" => exchange.method.as_str().into(),
            "path" => exchange.path.as_str().into(),
            "requestline" => exchange.line.as_str().into(),
            "client_address" => address(exchange.client),
            "headers" => Val::Object(Arc::clone(&exchange.headers) as _),
            "server" => self.server.clone(),
            "rfile" => Val::Object(Arc::clone(&self.reader) as _),
            "wfile" => Val::Object(Arc::clone(&self.writer) as _),
            name => return lock(&self.fields).get(&Key::from(Val::from(name))).cloned(),
        })
    }

    fn set(&self, name: &str, value: Val) -> bool {
        lock(&self.fields).insert(Val::from(name).into(), value);
        true
    }

    fn has(&self, name: &str) -> bool {
        ["send_response_only", "send_header", "end_headers"].contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "send_response_only" => {
                    let code =
                        whole(args.need(0, "code")?).and_then(|code| u16::try_from(code).ok());
                    let code = code.and_then(|code| StatusCode::from_u16(code).ok());
                    let code =
                        code.ok_or_else(|| raise("builtins:ValueError", "no HTTP status"))?;
                    *lock(&self.head).status_mut() = code;
                }
                "send_header" => self.header(&args)?,
                "end_headers" => self.answer(),
                name => return Err(no_field(self.class(), name)),
            }
            Ok(Val::None)
        })
    }
}

/// `send_error`: a page that says what is wrong.
async fn refuse(world: &World, handler: &Val, code: u16, what: &str) -> Result<()> {
    let page = format!(
        r#"<!DOCTYPE HTML>
<html lang="en">
    <head>
        <meta charset="utf-8">
        <style type="text/css">
            :root {{
                color-scheme: light dark;
            }}
        </style>
        <title>Error response</title>
    </head>
    <body>
        <h1>Error response</h1>
        <p>Error code: {code}</p>
        <p>Message: {what}.</p>
        <p>Error code explanation: {code} - Server does not support this operation.</p>
    </body>
</html>
"#
    );
    let call = async |name: &str, args: Vec<Val>| world.call(handler, name, Args::new(args)).await;
    call("send_response", vec![usize::from(code).into(), what.into()]).await?;
    let kind = "text/html;charset=utf-8";
    call("send_header", vec!["Content-Type".into(), kind.into()]).await?;
    let size = page.len().to_string();
    call("send_header", vec!["Content-Length".into(), size.into()]).await?;
    call("end_headers", Vec::new()).await?;
    let file = world.get(handler, "wfile").await?;
    let body = Args::new([page.into_bytes().into()]);
    world.call(&file, "write", body).await?;
    Ok(())
}

/// `rfile`: the body of the request, with the bytes that came and that nobody took.
struct Reader(Turn<(BodyDataStream, Vec<u8>)>);

impl Object for Reader {
    fn class(&self) -> &'static str {
        "_io:BufferedReader"
    }

    fn has(&self, name: &str) -> bool {
        name == "read"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "read" {
                return Err(no_field(self.class(), name));
            }
            // A number below zero means all bytes.
            let most = args.get(0, "size").and_then(whole);
            let most = most.and_then(|most| usize::try_from(most).ok());
            let most = most.unwrap_or(usize::MAX);
            let mut own = self.0.lock().await;
            let (pieces, waiting) = &mut *own;
            // A client that leaves early only sent less.
            while waiting.len() < most
                && let Some(Ok(piece)) = pieces.next().await
            {
                waiting.extend_from_slice(&piece);
            }
            let rest = waiting.split_off(most.min(waiting.len()));
            Ok(std::mem::replace(waiting, rest).into())
        })
    }
}

/// `wfile`: the body of the answer.
#[derive(Default)]
struct Answer(Mutex<Option<Writer>>);

impl Object for Answer {
    fn class(&self) -> &'static str {
        "socketserver:_SocketWriter"
    }

    fn has(&self, name: &str) -> bool {
        ["write", "flush"].contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "write" => {
                    let Some(Val::Bytes(bytes)) = args.items.first() else {
                        return Err(raise(
                            "builtins:TypeError",
                            "a bytes-like object is required",
                        ));
                    };
                    let writer = lock(&self.0).clone();
                    let gone = || {
                        Error::new("builtins:BrokenPipeError", "[Errno 32] Broken pipe")
                            .with("errno", 32_i64)
                    };
                    let writer = writer.ok_or_else(gone)?;
                    writer.write(bytes.to_vec()).await.map_err(|_| gone())?;
                    Ok(bytes.len().into())
                }
                "flush" => Ok(Val::None),
                name => Err(no_field(self.class(), name)),
            }
        })
    }
}
