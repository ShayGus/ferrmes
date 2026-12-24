//! `http.server`, for the app that talks with other agents (A2A). The network is [`ferrmes_net::server`]. The server
//! makes an object of the handler class for each request, and runs it on a thread of its own.

#[cfg(test)]
mod tests;

use std::{
    net::TcpListener,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

use ferrmes_net::server::{
    self, Ends, Server as Ports,
    axum::{
        Router,
        extract::{ConnectInfo, Request},
        http::{HeaderValue, header},
        response::Response,
    },
};
use ferrmes_objects::{Args, Dict, Error, Names, Native, Object, Result, Val, World};
use ferrmes_stdlib::socket;
use futures_util::future::BoxFuture;
use tokio::sync::Mutex as Turn;
use tokio_util::sync::CancellationToken;
use tracing::error;

use crate::{
    asgi::{Exchange as _, Http, kind_of, message, part},
    common::{itself, lock, no_field, raise},
    headers::Headers,
};

const SERVER: &str = "http.server:ThreadingHTTPServer";
const HANDLER: &str = "http.server:BaseHTTPRequestHandler";
const VERSION: HeaderValue = HeaderValue::from_static("BaseHTTP/0.6 Python/3.14");
/// So many connections can wait for the server.
const WAITING: i32 = 5;
/// An answer that is on its way at the end of the server has so long.
const LAST_ANSWERS: Duration = Duration::from_mins(1);

pub(crate) const NAMES: Names = &[
    (
        SERVER,
        Native::Class {
            bases: &[],
            make: |args, world| {
                Box::pin(async move {
                    let server = Server::open(&args, world).await?;
                    server.owner.set(itself(&server)).ok();
                    Ok(Val::Object(server))
                })
            },
        },
    ),
    (
        "http.server:ThreadingHTTPServer.__init__",
        Native::Function(|mut args, world| {
            Box::pin(async move {
                let owner = args.items.remove(0);
                let server = Server::open(&args, world).await?;
                server.owner.set(owner.clone()).ok();
                world.fill(&owner, Val::Object(server));
                Ok(Val::None)
            })
        }),
    ),
    (
        HANDLER,
        Native::Class {
            bases: &[],
            // The server gives the object as the connection.
            make: |args, _| Box::pin(async move { args.need(0, "request").cloned() }),
        },
    ),
    (
        "http.server:BaseHTTPRequestHandler.parse_request",
        // The server read the lines of the request already.
        Native::Function(|_, _| Box::pin(async { Ok(true.into()) })),
    ),
];

struct Server {
    /// The object for the handlers. It can be of a class of Hermes.
    owner: OnceLock<Val>,
    socket: Val,
    address: Val,
    handler: Val,
    listener: Mutex<Option<TcpListener>>,
    fields: Dict,
    stop: CancellationToken,
    has_stopped: CancellationToken,
}

impl Server {
    /// `ThreadingHTTPServer((host, port), handler)`. With an address of version 6, clients of version 4 come in too.
    async fn open(args: &Args, world: &World) -> Result<Arc<Self>> {
        let address = args.need(0, "server_address")?;
        let is_wide = match address {
            Val::Tuple(parts) => parts
                .first()
                .and_then(Val::text)
                .is_some_and(|host| host.contains(':')),
            _ => false,
        };
        let name = |name: &str| world.name(&format!("socket:{name}"));
        let family = name(if is_wide { "AF_INET6" } else { "AF_INET" })?;
        let socket = Args::new([family, name("SOCK_STREAM")?]);
        let socket = world.run(&world.function("socket:socket"), socket).await?;
        let set = async |level: &str, option: &str, value: i64| {
            let args = Args::new([name(level)?, name(option)?, value.into()]);
            world.call(&socket, "setsockopt", args).await
        };
        set("SOL_SOCKET", "SO_REUSEADDR", 1).await?;
        if is_wide {
            // Without it, only clients of version 6 come in.
            set("IPPROTO_IPV6", "IPV6_V6ONLY", 0).await.ok();
        }
        world
            .call(&socket, "bind", Args::new([address.clone()]))
            .await?;
        let listener = socket::listener(&socket, WAITING)?;
        Ok(Arc::new(Self {
            owner: OnceLock::new(),
            address: world.call(&socket, "getsockname", Args::default()).await?,
            socket,
            handler: args.need(1, "RequestHandlerClass")?.clone(),
            listener: Mutex::new(Some(listener)),
            fields: Dict::default(),
            stop: CancellationToken::new(),
            has_stopped: CancellationToken::new(),
        }))
    }

    async fn serve(self: Arc<Self>, world: World) -> Result {
        let listener = lock(&self.listener).take();
        let own = Arc::clone(&self);
        let answer = move |ConnectInfo(ends): ConnectInfo<Ends>, request: Request| {
            let (own, world) = (Arc::clone(&own), world.clone());
            async move { own.answer(&ends, request, &world).await }
        };
        let app = Router::new().fallback(answer);
        let ports = server::serve_plain(app, listener.into_iter().collect());
        let ports = ports.map_err(|error| raise("builtins:OSError", &error.to_string()))?;
        self.stop.cancelled().await;
        tokio::spawn(end(ports, self.has_stopped.clone()));
        Ok(Val::None)
    }

    async fn answer(&self, ends: &Ends, request: Request, world: &World) -> Response {
        let (parts, body) = request.into_parts();
        let own = [(header::SERVER, VERSION)].into_iter().collect();
        let (exchange, answer) = Http::open(body, own);
        let client = [
            ends.client.ip().to_string().into(),
            ends.client.port().into(),
        ];
        let method = parts.method.as_str();
        let handler = Arc::new(Handler {
            owner: Mutex::default(),
            server: self.owner.get().cloned().unwrap_or_default(),
            client: Val::tuple(client),
            line: format!("{method} {} {:?}", parts.uri, parts.version),
            path: parts.uri.to_string(),
            method: method.to_owned(),
            headers: Val::object(Headers::of("http.client:HTTPMessage", &parts.headers)),
            fields: Dict::default(),
            reader: Arc::new(Reader {
                exchange: Arc::clone(&exchange),
                rest: Turn::default(),
            }),
            start: Mutex::default(),
            exchange,
        });
        let args = [
            itself(&handler),
            handler.client.clone(),
            handler.server.clone(),
        ];
        let work = Val::object(Work(self.handler.clone(), args, handler));
        let thread = world.function("threading:Thread");
        let args = Args::default().with("target", work).with("daemon", true);
        let started = async {
            let thread = world.run(&thread, args).await?;
            world.call(&thread, "start", Args::default()).await
        };
        if let Err(error) = started.await {
            error!("a request got no thread: {error}");
        }
        answer.await
    }
}

/// The port closes at once, and the answers on their way get some time.
async fn end(ports: Ports, has_stopped: CancellationToken) {
    let stop = ports.stop_within(LAST_ANSWERS);
    has_stopped.cancel();
    stop.await;
}

impl Object for Server {
    fn class(&self) -> &'static str {
        SERVER
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "server_address" => Some(self.address.clone()),
            "socket" => Some(self.socket.clone()),
            "RequestHandlerClass" => Some(self.handler.clone()),
            _ => self.fields.get(name),
        }
    }

    fn set(&self, name: &str, value: Val) -> bool {
        self.fields.put(name, value);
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
                "serve_forever" => self.serve(world.clone()).await,
                "shutdown" => {
                    self.stop.cancel();
                    self.has_stopped.cancelled().await;
                    Ok(Val::None)
                }
                "server_close" => world.call(&self.socket, "close", Args::default()).await,
                _ => Err(no_field(SERVER, name)),
            }
        })
    }
}

/// What the thread of a request does.
struct Work(Val, [Val; 3], Arc<Handler>);

impl Work {
    async fn run(&self, world: &World) -> Result<()> {
        let Self(class, args, handler) = self;
        let owner = world.run(class, Args::new(args.clone())).await?;
        *lock(&handler.owner) = Some(owner.clone());
        let parsed = world.call(&owner, "parse_request", Args::default()).await?;
        if !parsed.is_true() {
            return Ok(());
        }
        let name = format!("do_{}", handler.method);
        if world.has(&owner, &name).await {
            return world.call(&owner, &name, Args::default()).await.map(drop);
        }
        let text = format!(
            "Unsupported method ({})",
            Val::from(&*handler.method).repr()
        );
        handler.refuse(&text, world).await
    }
}

impl Object for Work {
    fn class(&self) -> &'static str {
        "builtins:function"
    }

    fn call<'a>(self: Arc<Self>, _: &'a str, _: Args, world: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let result = self.run(world).await;
            let handler = &self.2;
            match &result {
                Ok(()) => {
                    let last = message("http.response.body", []);
                    handler.exchange.send(last).await?;
                }
                Err(error) => {
                    let client = handler.client.repr();
                    error!(
                        "Exception occurred during processing of request from {client}: {error}"
                    );
                }
            }
            handler.exchange.end(result.is_err()).await;
            // The object of Hermes has this one, and this one has the object of Hermes.
            *lock(&handler.owner) = None;
            Ok(Val::None)
        })
    }
}

/// `BaseHTTPRequestHandler`
struct Handler {
    /// The object of the class of Hermes.
    owner: Mutex<Option<Val>>,
    server: Val,
    client: Val,
    /// The first line of the request.
    line: String,
    path: String,
    method: String,
    headers: Val,
    fields: Dict,
    reader: Arc<Reader>,
    /// The status and the headers until the body begins.
    start: Mutex<(u16, Vec<Val>)>,
    exchange: Arc<Http>,
}

impl Handler {
    async fn log(&self, args: impl IntoIterator<Item = Val>, world: &World) -> Result<()> {
        let owner = lock(&self.owner).clone().unwrap_or_default();
        world
            .call(&owner, "log_message", Args::new(args))
            .await
            .map(drop)
    }

    async fn begin(&self, status: u16, world: &World) -> Result<()> {
        let line = [r#""%s" %s %s"#, &self.line, &status.to_string(), "-"];
        self.log(line.map(Val::from), world).await?;
        lock(&self.start).0 = status;
        Ok(())
    }

    fn add(&self, name: &str, value: &str) {
        let pair = [name, value].map(|text| Val::Bytes(text.as_bytes().into()));
        lock(&self.start).1.push(Val::tuple(pair));
    }

    async fn end_headers(&self) -> Result<()> {
        let (status, headers) = std::mem::take(&mut *lock(&self.start));
        let headers: Val = headers.into_iter().collect();
        let fields = [("status", status.into()), ("headers", headers)];
        self.exchange
            .send(message("http.response.start", fields))
            .await
    }

    async fn write(&self, bytes: Val) -> Result<()> {
        if self.exchange.is_over() {
            let error = [32.into(), "Broken pipe".into()];
            return Err(Error::with_args("builtins:BrokenPipeError", error.into()));
        }
        let fields = [("body", bytes), ("more_body", true.into())];
        self.exchange
            .send(message("http.response.body", fields))
            .await
    }

    /// `send_error(501, ...)`, for a method that the class does not have.
    async fn refuse(&self, text: &str, world: &World) -> Result<()> {
        let line: [Val; 3] = ["code %d, message %s".into(), 501.into(), text.into()];
        self.log(line, world).await?;
        self.begin(501, world).await?;
        let page = include_str!("refused.html").replace("{message}", text);
        self.add("Connection", "close");
        self.add("Content-Type", "text/html;charset=utf-8");
        self.add("Content-Length", &page.len().to_string());
        self.end_headers().await?;
        if self.method == "HEAD" {
            return Ok(());
        }
        self.write(Val::Bytes(page.as_bytes().into())).await
    }
}

impl Object for Handler {
    fn class(&self) -> &'static str {
        HANDLER
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "server" => self.server.clone(),
            "client_address" => self.client.clone(),
            "requestline" => self.line.as_str().into(),
            "path" => self.path.as_str().into(),
            "command" => self.method.as_str().into(),
            "headers" => self.headers.clone(),
            "rfile" => Val::Object(Arc::clone(&self.reader) as _),
            _ => return self.fields.get(name),
        })
    }

    fn look<'a>(
        self: Arc<Self>,
        name: &'a str,
        _: &'a World,
    ) -> BoxFuture<'a, Result<Option<Val>>> {
        Box::pin(async move {
            Ok(match name {
                "wfile" => Some(Val::object(Writer(self))),
                _ => self.get(name),
            })
        })
    }

    fn set(&self, name: &str, value: Val) -> bool {
        // `close_connection` changes nothing: each request has its own object.
        self.fields.put(name, value);
        true
    }

    fn has(&self, name: &str) -> bool {
        ["send_response", "send_header", "end_headers"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "send_response" => {
                    let code = args.need(0, "code")?.int();
                    let code = code.and_then(|code| u16::try_from(code).ok());
                    self.begin(code.unwrap_or_default(), world).await?;
                }
                "send_header" => {
                    let value = args.need(1, "value")?.to_text();
                    self.add(args.text(0, "keyword")?, &value);
                }
                "end_headers" => self.end_headers().await?,
                _ => return Err(no_field(HANDLER, name)),
            }
            Ok(Val::None)
        })
    }
}

/// `rfile`: the body of the request.
struct Reader {
    exchange: Arc<Http>,
    /// What came and is not read yet. `None` after the end.
    rest: Turn<(Vec<u8>, bool)>,
}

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
            let most = args.get(0, "size").and_then(Val::int);
            let most = most.and_then(|most| usize::try_from(most).ok());
            let most = most.unwrap_or(usize::MAX);
            let mut rest = self.rest.lock().await;
            let (bytes, is_whole) = &mut *rest;
            while bytes.len() < most && !*is_whole {
                let piece = self.exchange.receive().await?;
                if let Some(Val::Bytes(more)) = part(&piece, "body") {
                    bytes.extend_from_slice(&more);
                }
                *is_whole = kind_of(&piece) != "http.request"
                    || !part(&piece, "more_body").is_some_and(|more| more.is_true());
            }
            let read: Vec<u8> = bytes.drain(..most.min(bytes.len())).collect();
            Ok(read.into())
        })
    }
}

/// `wfile`: the body of the answer. Each piece goes out at once.
struct Writer(Arc<Handler>);

impl Object for Writer {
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
                    let bytes = args.need(0, "b")?.clone();
                    let count = bytes.bytes().map_or(0, <[u8]>::len);
                    self.0.write(bytes).await?;
                    Ok(count.into())
                }
                "flush" => Ok(Val::None),
                _ => Err(no_field(self.class(), name)),
            }
        })
    }
}
