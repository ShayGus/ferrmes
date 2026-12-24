//! `aiohttp`, the client part.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};

use ferrmes_net::{
    address,
    body::{Body, Form},
    client::{Client, Options, Request, Timeouts, basic_login},
    error::Library,
    proxy::Proxies,
    reply::Reply,
    socket::SocketOptions,
    trust::Trust,
};
use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use hyper::Method;
use url::Url;

use crate::{
    common::{
        as_pairs, body_of, bytes_of, content_type, decoded, from_json, given, is_encoding, itself,
        lock, lost, no_field, pairs, proxy_of, seconds, text_of, to_json,
    },
    headers::Headers,
    reader::{Content, Reader},
    record::{Record, field},
    ssl::trust_of,
    websockets::aiohttp_socket,
};

const LIBRARY: Library = Library::Aiohttp;

pub(crate) const NAMES: Names = &[
    (
        "aiohttp.client:ClientSession",
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { Session::make(&args) }),
        },
    ),
    (
        "aiohttp.client:ClientTimeout",
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { Ok(client_timeout(&args)) }),
        },
    ),
    (
        "aiohttp.client_ws:ClientWSTimeout",
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { Ok(socket_timeout(&args)) }),
        },
    ),
    (
        "aiohttp.formdata:FormData",
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { Ok(FormData::make(&args)) }),
        },
    ),
    (
        "aiohttp.connector:TCPConnector",
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { Ok(connector(&args)) }),
        },
    ),
    (
        "aiohttp.helpers:BasicAuth",
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { Ok(login(&args)) }),
        },
    ),
    (
        "aiohttp_socks.connector:ProxyConnector.from_url",
        Native::Function(|args, _| Box::pin(async move { socks_connector(&args) })),
    ),
    (
        "aiohttp._websocket.models:WSMsgType.CONTINUATION",
        Native::Value(|| 0.into()),
    ),
    (
        "aiohttp._websocket.models:WSMsgType.TEXT",
        Native::Value(|| 1.into()),
    ),
    (
        "aiohttp._websocket.models:WSMsgType.BINARY",
        Native::Value(|| 2.into()),
    ),
    (
        "aiohttp._websocket.models:WSMsgType.CLOSE",
        Native::Value(|| 8.into()),
    ),
    (
        "aiohttp._websocket.models:WSMsgType.PING",
        Native::Value(|| 9.into()),
    ),
    (
        "aiohttp._websocket.models:WSMsgType.PONG",
        Native::Value(|| 10.into()),
    ),
    (
        "aiohttp._websocket.models:WSMsgType.CLOSING",
        Native::Value(|| 256.into()),
    ),
    (
        "aiohttp._websocket.models:WSMsgType.CLOSED",
        Native::Value(|| 257.into()),
    ),
    (
        "aiohttp._websocket.models:WSMsgType.ERROR",
        Native::Value(|| 258.into()),
    ),
    (
        "aiohttp.client_reqrep:ClientResponse",
        Native::Class {
            bases: &[],
            make: |_, _| Box::pin(async { Err(only_inside("ClientResponse")) }),
        },
    ),
    (
        "aiohttp.client_ws:ClientWebSocketResponse",
        Native::Class {
            bases: &[],
            make: |_, _| Box::pin(async { Err(only_inside("ClientWebSocketResponse")) }),
        },
    ),
];

/// Hermes only asks if something is an object of this class.
fn only_inside(name: &str) -> Error {
    Error::new("builtins:TypeError", format!("only aiohttp makes a {name}"))
}

fn taken(args: &Args, place: usize, name: &'static str) -> (&'static str, Val) {
    (name, args.get(place, name).cloned().unwrap_or_default())
}

fn client_timeout(args: &Args) -> Val {
    let names = ["total", "connect", "sock_read", "sock_connect"];
    Record::of(
        "aiohttp.client:ClientTimeout",
        names
            .into_iter()
            .enumerate()
            .map(|(place, name)| taken(args, place, name)),
    )
}

fn socket_timeout(args: &Args) -> Val {
    let close = given(args, "ws_close").cloned().unwrap_or(Val::Float(10.0));
    Record::of(
        "aiohttp.client_ws:ClientWSTimeout",
        [taken(args, 0, "ws_receive"), ("ws_close", close)],
    )
}

fn connector(args: &Args) -> Val {
    let ssl = given(args, "ssl").cloned().unwrap_or(Val::Bool(true));
    let limit = given(args, "limit").cloned().unwrap_or_else(|| 100.into());
    Record::of(
        "aiohttp.connector:TCPConnector",
        [
            ("ssl", ssl),
            ("limit", limit),
            ("proxy", Val::None),
            ("closed", false.into()),
        ],
    )
}

/// `ProxyConnector.from_url(url, rdns=True)`. The proxy always finds the address of the server.
fn socks_connector(args: &Args) -> Result {
    let url = args.need(0, "url")?;
    proxy_of(LIBRARY, Some(url))?;
    let fields = [
        ("ssl", true.into()),
        ("limit", 100.into()),
        ("proxy", url.clone()),
        ("closed", false.into()),
    ];
    Ok(Record::of("aiohttp_socks.connector:ProxyConnector", fields))
}

fn login(args: &Args) -> Val {
    let password = args
        .get(1, "password")
        .cloned()
        .unwrap_or_else(|| "".into());
    Record::of(
        "aiohttp.helpers:BasicAuth",
        [taken(args, 0, "login"), ("password", password)],
    )
}

/// The value of `Authorization` for a `BasicAuth`.
fn authorization(value: &Val) -> String {
    basic_login(
        &text_of(&field(value, "login")),
        &text_of(&field(value, "password")),
    )
}

/// `timeout=`. `None` means that the caller gave none.
fn timeouts(value: Option<&Val>) -> Option<Timeouts> {
    let value = value.filter(|value| !value.is_none())?;
    if value.number().is_some() {
        return Some(Timeouts {
            total: seconds(value),
            ..Timeouts::NONE
        });
    }
    let limit = |name| seconds(&field(value, name));
    let (connect, first) = (limit("connect"), limit("sock_connect"));
    Some(Timeouts {
        total: limit("total"),
        pool: connect,
        connect: [connect, first].into_iter().flatten().min(),
        read: limit("sock_read"),
        write: None,
    })
}

/// `aiohttp.ClientSession`
struct Session {
    headers: Vec<(String, String)>,
    login: Option<String>,
    timeouts: Timeouts,
    /// `None` for a session that looks for a proxy in the environment.
    proxies: Option<Proxies>,
    trust: Trust,
    limit: Option<usize>,
    base: Option<Url>,
    /// `raise_for_status=True`
    is_strict: bool,
    fields: Vec<(&'static str, Val)>,
    /// One client for each kind of trust, because a request can have its own.
    clients: Mutex<Vec<(Trust, Client)>>,
    is_closed: AtomicBool,
}

impl Session {
    fn make(args: &Args) -> Result {
        let named = |name| args.named(name);
        let headers = named("headers").map_or_default(pairs);
        let connector = named("connector").cloned().unwrap_or_default();
        let trusts_environment = named("trust_env").is_some_and(Val::is_true);
        let own = named("proxy")
            .cloned()
            .unwrap_or_else(|| field(&connector, "proxy"));
        let proxies = match proxy_of(LIBRARY, Some(&own))? {
            None if trusts_environment => None,
            None => Some(Proxies::None),
            some => some,
        };
        let limit = match field(&connector, "limit").int() {
            None => Some(100),
            Some(limit) => usize::try_from(limit).ok().filter(|limit| *limit > 0),
        };
        let base = args
            .get(0, "base_url")
            .map(|url| Url::parse(&text_of(url)))
            .transpose();
        let base = base.map_err(|error| Error::new("builtins:ValueError", error.to_string()))?;
        let default = Timeouts {
            connect: Some(Duration::from_secs(30)),
            ..Timeouts::total(Duration::from_mins(5))
        };
        let shown = named("timeout").cloned().unwrap_or_else(|| {
            client_timeout(
                &Args::default()
                    .with("total", 300.0)
                    .with("sock_connect", 30.0),
            )
        });
        Ok(Val::object(Self {
            login: named("auth").map(authorization),
            timeouts: timeouts(named("timeout")).unwrap_or(default),
            proxies,
            trust: trust_of(Some(&field(&connector, "ssl"))).unwrap_or_default(),
            limit,
            base,
            is_strict: named("raise_for_status").is_some_and(Val::is_true),
            fields: vec![
                (
                    "headers",
                    Val::object(Headers::new("multidict:CIMultiDict", headers.clone())),
                ),
                ("trust_env", trusts_environment.into()),
                (
                    "_default_proxy",
                    named("proxy").cloned().unwrap_or_default(),
                ),
                ("connector", connector),
                ("timeout", shown),
            ],
            headers,
            clients: Mutex::default(),
            is_closed: AtomicBool::new(false),
        }))
    }

    fn client(&self, trust: Trust) -> Result<Client> {
        if self.is_closed.load(Relaxed) {
            return Err(Error::new("builtins:RuntimeError", "Session is closed"));
        }
        let mut clients = lock(&self.clients);
        if let Some((_, client)) = clients.iter().find(|(known, _)| *known == trust) {
            return Ok(client.clone());
        }
        let client = Options {
            timeouts: self.timeouts,
            max_connections: self.limit,
            trust: trust.clone(),
            proxies: self.proxies.clone().unwrap_or(Proxies::Environment),
            ..Options::new(LIBRARY).following()
        }
        .build();
        clients.push((trust, client.clone()));
        Ok(client)
    }

    fn client_for(&self, args: &Args) -> Result<Client> {
        self.client(trust_of(args.named("ssl")).unwrap_or_else(|| self.trust.clone()))
    }

    fn address(&self, args: &Args, place: usize) -> Result<String> {
        let url = text_of(args.need(place, "url")?);
        match &self.base {
            Some(base) if !url.contains("://") => {
                let url = address::of_yarl(&url).unwrap_or(url);
                let joined = base.join(&url).map_err(|error| {
                    Error::new("aiohttp.client_exceptions:InvalidURL", error.to_string())
                })?;
                Ok(joined.into())
            }
            _ => Ok(url),
        }
    }

    /// What all requests have, also the one for a web socket.
    fn prepare(&self, mut request: Request, args: &Args) -> Result<Request> {
        let own = args.named("headers").map_or_default(pairs);
        request = request
            .headers(as_pairs(&self.headers))
            .headers(as_pairs(&own));
        if let Some(login) = args
            .named("auth")
            .map(authorization)
            .or_else(|| self.login.clone())
        {
            request = request.header("Authorization", &login);
        }
        if let Some(cookies) = args.named("cookies") {
            let cookies: Vec<_> = pairs(cookies)
                .into_iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect();
            request = request.header("Cookie", &cookies.join("; "));
        }
        match args.named("params") {
            Some(Val::Text(text)) => request = request.query_text(text),
            Some(params) => request = request.query(as_pairs(&pairs(params))),
            None => {}
        }
        if let Some(mut proxies) = proxy_of(LIBRARY, args.named("proxy"))? {
            if let Some(login) = args.named("proxy_auth") {
                proxies = proxies.with_login(
                    &text_of(&field(login, "login")),
                    &text_of(&field(login, "password")),
                );
            }
            request = request.proxies(proxies);
        }
        Ok(request)
    }

    async fn send(
        self: Arc<Self>,
        method: Method,
        url: String,
        args: Args,
        world: World,
    ) -> Result {
        let request = self.client_for(&args)?.request(method.clone(), &url);
        let mut request = self.prepare(request, &args)?;
        if let Some(value) = args.named("json") {
            let text = to_json(value, false, &world).await?;
            request = request.typed("application/json", Body::Bytes(text.into()));
        } else if let Some(data) = args.named("data") {
            request = with_data(request, data, &world).await?;
        }
        if let Some(limits) = timeouts(args.named("timeout")) {
            request = request.timeouts(limits);
        }
        if given(&args, "allow_redirects").is_some_and(|follows| !follows.is_true()) {
            request = request.following(false);
        }
        let reply = request
            .send()
            .await
            .map_err(|error| lost(&error, LIBRARY, &url))?;
        let response = Arc::new(Response::new(reply, &method, &url));
        if args
            .named("raise_for_status")
            .map_or(self.is_strict, Val::is_true)
        {
            response.check()?;
        }
        Ok(Val::Object(response))
    }

    fn close(&self) {
        self.is_closed.store(true, Relaxed);
        for (_, client) in lock(&self.clients).drain(..) {
            client.close();
        }
    }
}

/// `data=`
async fn with_data(request: Request, data: &Val, world: &World) -> Result<Request> {
    if let Some(form) = data.as_object::<FormData>() {
        return form.give(request, world).await;
    }
    Ok(match data {
        Val::Dict(_) | Val::List(_) | Val::Tuple(_) => request.form(as_pairs(&pairs(data))),
        Val::Text(text) => request.typed(
            "text/plain; charset=utf-8",
            Body::Bytes(text.as_bytes().to_vec().into()),
        ),
        data => request.body(body_of(world, data).await?),
    })
}

impl Object for Session {
    fn class(&self) -> &'static str {
        "aiohttp.client:ClientSession"
    }

    fn get(&self, name: &str) -> Option<Val> {
        if name == "closed" {
            return Some(self.is_closed.load(Relaxed).into());
        }
        self.fields
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, value)| value.clone())
    }

    fn has(&self, name: &str) -> bool {
        [
            "get",
            "post",
            "put",
            "patch",
            "delete",
            "head",
            "options",
            "request",
            "ws_connect",
            "close",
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
            Ok(match name {
                "__aenter__" => {
                    let this = itself(&self);
                    world.later(async move { Ok(this) })
                }
                "close" | "__aexit__" => world.later(async move {
                    self.close();
                    Ok(Val::None)
                }),
                "ws_connect" => {
                    let url = self.address(&args, 0)?;
                    Opening::of(world.clone(), async move { self.socket(&url, &args).await })
                }
                "get" | "post" | "put" | "patch" | "delete" | "head" | "options" | "request" => {
                    let is_named = name == "request";
                    let method = if is_named {
                        args.text(0, "method")?.to_uppercase()
                    } else {
                        name.to_uppercase()
                    };
                    let method = method.parse().map_err(|_| {
                        Error::new("builtins:ValueError", format!("Method cannot be {method}"))
                    })?;
                    let url = self.address(&args, usize::from(is_named))?;
                    let near = world.clone();
                    Opening::of(world.clone(), self.send(method, url, args, near))
                }
                _ => return Err(no_field("ClientSession", name)),
            })
        })
    }
}

impl Session {
    async fn socket(&self, url: &str, args: &Args) -> Result {
        let mut options = SocketOptions::new(LIBRARY);
        if let Some(most) = given(args, "max_msg_size").and_then(Val::int) {
            options.max_message = usize::try_from(most).ok().filter(|most| *most > 0);
        }
        if let Some(heartbeat) = args.named("heartbeat").and_then(seconds) {
            options = options.heartbeat(heartbeat);
        }
        options.shows_pings = given(args, "autoping").is_some_and(|answers| !answers.is_true());
        let limit = args.named("timeout").cloned().unwrap_or_default();
        let of_close = if limit.number().is_some() {
            limit.clone()
        } else {
            field(&limit, "ws_close")
        };
        options.close_wait = seconds(&of_close).unwrap_or(options.close_wait);
        let of_receive = args
            .named("receive_timeout")
            .cloned()
            .unwrap_or_else(|| field(&limit, "ws_receive"));
        let protocols = args.named("protocols").map_or_default(texts);
        let request = self
            .client_for(args)?
            .socket(url)
            .options(options)
            .protocols(protocols.iter().map(String::as_str));
        let request = request.with(|request| self.prepare(request, args))?;
        let socket = request
            .open()
            .await
            .map_err(|error| lost(&error, LIBRARY, url))?;
        Ok(aiohttp_socket(socket, seconds(&of_receive)))
    }
}

/// A list of texts.
pub(crate) fn texts(value: &Val) -> Vec<String> {
    match value {
        Val::List(list) => list.items().iter().map(text_of).collect(),
        Val::Tuple(items) => items.iter().map(text_of).collect(),
        value => vec![text_of(value)],
    }
}

/// What a request gives before it goes out: `await` sends it, and `async with` also closes its answer at the end.
pub(crate) struct Opening {
    work: Mutex<Option<BoxFuture<'static, Result>>>,
    opened: Mutex<Val>,
    world: World,
    is_async: bool,
}

impl Opening {
    pub(crate) fn of(world: World, work: impl Future<Output = Result> + Send + 'static) -> Val {
        Self::make(world, Box::pin(work), true)
    }

    /// The same for `with` in the place of `async with`.
    pub(crate) fn plain(world: World, work: impl Future<Output = Result> + Send + 'static) -> Val {
        Self::make(world, Box::pin(work), false)
    }

    fn make(world: World, work: BoxFuture<'static, Result>, is_async: bool) -> Val {
        Val::object(Self {
            work: Mutex::new(Some(work)),
            opened: Mutex::default(),
            world,
            is_async,
        })
    }

    pub(crate) async fn open(&self) -> Result {
        let work = lock(&self.work).take();
        let work = work.ok_or_else(|| {
            Error::new(
                "builtins:RuntimeError",
                "cannot reuse already awaited coroutine",
            )
        })?;
        let opened = work.await?;
        *lock(&self.opened) = opened.clone();
        Ok(opened)
    }

    pub(crate) async fn close(&self) -> Result {
        let opened = std::mem::take(&mut *lock(&self.opened));
        if let Val::Object(object) = &opened {
            let name = if self.is_async && object.has("aclose") {
                "aclose"
            } else {
                "close"
            };
            let closing = self.world.call(&opened, name, Args::default()).await?;
            self.world.wait(closing).await?;
        }
        Ok(Val::None)
    }
}

impl Object for Opening {
    fn class(&self) -> &'static str {
        "aiohttp.client:_BaseRequestContextManager"
    }

    fn has(&self, name: &str) -> bool {
        let names: &[_] = if self.is_async {
            &["__await__", "__aenter__", "__aexit__"]
        } else {
            &["__enter__", "__exit__"]
        };
        names.contains(&name)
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
                "__enter__" => self.open().await?,
                "__exit__" => self.close().await?,
                "__aexit__" => world.later(async move { self.close().await }),
                _ => return Err(no_field("_RequestContextManager", name)),
            })
        })
    }
}

fn without_fragment(url: &str) -> &str {
    url.split_once('#').map_or(url, |(url, _)| url)
}

/// `aiohttp.ClientResponse`
struct Response {
    status: u16,
    reason: String,
    /// With the part after `#`.
    real_url: String,
    method: String,
    headers: Arc<Headers>,
    kind: String,
    charset: Option<String>,
    history: Val,
    reader: Arc<Reader>,
    /// The whole body, once somebody read it.
    body: tokio::sync::Mutex<Option<Vec<u8>>>,
    is_closed: AtomicBool,
}

impl Response {
    fn new(reply: Reply, method: &Method, asked: &str) -> Self {
        let headers = Headers::of("multidict:CIMultiDictProxy", reply.headers());
        let (kind, charset) = content_type(headers.value("content-type").as_deref());
        let history = reply.history().iter().map(|(status, url)| {
            let fields = [
                ("status", usize::from(status.as_u16()).into()),
                (
                    "url",
                    without_fragment(&address::shown(url.as_str())).into(),
                ),
            ];
            Record::of("aiohttp.client_reqrep:ClientResponse", fields)
        });
        let asked = address::shown(asked);
        let mut real_url = address::shown(reply.url().as_str());
        if real_url.strip_suffix('/') == Some(&asked) {
            real_url = asked;
        }
        Self {
            status: reply.status(),
            reason: reply.reason().to_owned(),
            real_url,
            method: method.to_string(),
            headers: Arc::new(headers),
            kind: if kind.is_empty() {
                "application/octet-stream".to_owned()
            } else {
                kind
            },
            charset,
            history: Val::tuple(history),
            reader: Arc::new(Reader::new(LIBRARY, reply)),
            body: tokio::sync::Mutex::default(),
            is_closed: AtomicBool::new(false),
        }
    }

    fn is_ok(&self) -> bool {
        self.status < 400
    }

    fn url(&self) -> &str {
        without_fragment(&self.real_url)
    }

    fn info(&self) -> Val {
        Record::of(
            "aiohttp.client_reqrep:RequestInfo",
            [
                ("url", self.url().into()),
                ("real_url", self.real_url.as_str().into()),
                ("method", self.method.as_str().into()),
            ],
        )
    }

    fn error(&self, class: &str, message: &str) -> Error {
        let shown = (
            Val::from(message).repr(),
            Val::from(self.real_url.as_str()).repr(),
        );
        let error = Error::new(
            class,
            format!("{}, message={}, url={}", self.status, shown.0, shown.1),
        );
        let headers = Val::Object(Arc::clone(&self.headers) as Arc<dyn Object>);
        let error = error
            .with("status", usize::from(self.status))
            .with("message", message)
            .with("headers", headers);
        error
            .with("request_info", self.info())
            .with("history", self.history.clone())
    }

    /// `raise_for_status`
    fn check(&self) -> Result<()> {
        if self.is_ok() {
            Ok(())
        } else {
            Err(self.error(
                "aiohttp.client_exceptions:ClientResponseError",
                &self.reason,
            ))
        }
    }

    fn encoding(&self) -> &str {
        match &self.charset {
            Some(name) if is_encoding(name) => name,
            _ => "utf-8",
        }
    }

    async fn read(&self) -> Result<Vec<u8>> {
        let mut body = self.body.lock().await;
        if body.is_none() {
            if self.is_closed.load(Relaxed) {
                return Err(Error::new(
                    "aiohttp.client_exceptions:ClientConnectionError",
                    "Connection closed",
                ));
            }
            *body = Some(self.reader.all().await?);
        }
        Ok(body.clone().unwrap_or_default())
    }

    async fn text(&self, args: &Args) -> Result<String> {
        let encoding = args
            .get(0, "encoding")
            .map_or_else(|| self.encoding().to_owned(), text_of);
        let replaces = args
            .get(1, "errors")
            .and_then(Val::text)
            .is_some_and(|errors| errors != "strict");
        decoded(&self.read().await?, &encoding, replaces)
    }

    async fn json(&self, args: &Args) -> Result {
        let bytes = self.read().await?;
        let wanted = given(args, "content_type")
            .cloned()
            .unwrap_or_else(|| "application/json".into());
        let is_wanted = match wanted.text() {
            None => true,
            Some("application/json") => self
                .kind
                .strip_prefix("application/")
                .is_some_and(|kind| kind.starts_with("json") || kind.contains("+json")),
            Some(wanted) => self.kind.contains(&wanted.to_lowercase()),
        };
        if !is_wanted {
            let kind = self.headers.value("content-type").unwrap_or_default();
            let message = format!("Attempt to decode JSON with unexpected mimetype: {kind}");
            return Err(self.error("aiohttp.client_exceptions:ContentTypeError", &message));
        }
        let text = decoded(
            &bytes,
            args.named("encoding")
                .and_then(Val::text)
                .unwrap_or(self.encoding()),
            false,
        )?;
        if text.trim().is_empty() {
            Ok(Val::None)
        } else {
            from_json(&text)
        }
    }
}

impl Object for Response {
    fn class(&self) -> &'static str {
        "aiohttp.client_reqrep:ClientResponse"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "status" => usize::from(self.status).into(),
            "reason" => self.reason.as_str().into(),
            "ok" => self.is_ok().into(),
            "url" => self.url().into(),
            "real_url" => self.real_url.as_str().into(),
            "method" => self.method.as_str().into(),
            "host" => Url::parse(&self.real_url).ok()?.host_str()?.into(),
            "headers" => Val::Object(Arc::clone(&self.headers) as Arc<dyn Object>),
            "content_type" => self.kind.as_str().into(),
            "charset" => self.charset.clone().into(),
            "content_length" => self
                .headers
                .value("content-length")
                .and_then(|length| length.parse::<usize>().ok())
                .into(),
            "content" => Val::object(Content(Arc::clone(&self.reader))),
            "history" => self.history.clone(),
            "request_info" => self.info(),
            "closed" => (self.is_closed.load(Relaxed) || self.reader.is_at_end()).into(),
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        [
            "read",
            "text",
            "json",
            "raise_for_status",
            "release",
            "close",
            "get_encoding",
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
            Ok(match name {
                "read" => world.later(async move { Ok(self.read().await?.into()) }),
                "text" => world.later(async move { Ok(self.text(&args).await?.into()) }),
                "json" => world.later(async move { self.json(&args).await }),
                "raise_for_status" => {
                    self.check()?;
                    Val::None
                }
                "get_encoding" => self.encoding().into(),
                "__aenter__" => {
                    let this = itself(&self);
                    world.later(async move { Ok(this) })
                }
                "release" | "close" => {
                    self.is_closed.store(true, Relaxed);
                    self.reader.close().await;
                    Val::None
                }
                "__aexit__" => world.later(async move {
                    self.is_closed.store(true, Relaxed);
                    self.reader.close().await;
                    Ok(Val::None)
                }),
                _ => return Err(no_field("ClientResponse", name)),
            })
        })
    }

    fn repr(&self) -> Option<String> {
        Some(format!(
            "<ClientResponse({}) [{} {}]>",
            self.url(),
            self.status,
            self.reason
        ))
    }
}

/// `aiohttp.FormData`
struct FormData {
    fields: Mutex<Vec<Field>>,
    has_plain_names: bool,
}

#[derive(Clone)]
struct Field {
    name: String,
    value: Val,
    file: Option<String>,
    kind: Option<String>,
}

impl FormData {
    fn make(args: &Args) -> Val {
        let fields = args.get(0, "fields").map_or_default(pairs);
        let fields = fields.into_iter().map(|(name, value)| Field {
            name,
            value: value.into(),
            file: None,
            kind: None,
        });
        let has_plain_names = given(args, "quote_fields").is_some_and(|quotes| !quotes.is_true());
        Val::object(Self {
            fields: Mutex::new(fields.collect()),
            has_plain_names,
        })
    }

    fn add(&self, args: &Args) -> Result {
        let value = args
            .items
            .get(1)
            .or_else(|| args.named("value"))
            .cloned()
            .unwrap_or_default();
        let text = |name| args.named(name).map(text_of);
        // An open file has its own name.
        let own = field(&value, "name")
            .text()
            .and_then(|path| path.rsplit('/').next())
            .map(str::to_owned);
        let file = text("filename").or(own);
        lock(&self.fields).push(Field {
            name: args.text(0, "name")?.to_owned(),
            value,
            file,
            kind: text("content_type"),
        });
        Ok(Val::None)
    }

    async fn give(&self, request: Request, world: &World) -> Result<Request> {
        let fields = lock(&self.fields).clone();
        let is_plain = |field: &Field| {
            matches!(field.value, Val::Text(_) | Val::Int(_))
                && field.file.is_none()
                && field.kind.is_none()
        };
        if fields.iter().all(is_plain) {
            let pairs: Vec<_> = fields
                .iter()
                .map(|field| (field.name.clone(), field.value.to_text()))
                .collect();
            return Ok(request.form(as_pairs(&pairs)));
        }
        let mut form = Form::new(LIBRARY);
        if self.has_plain_names {
            form = form.with_plain_names();
        }
        for field in fields {
            let bytes = bytes_of(world, &field.value).await?;
            let is_text = matches!(field.value, Val::Text(_));
            form = match (field.file, field.kind) {
                (Some(file), kind) => form.bytes(
                    &field.name,
                    &file,
                    bytes,
                    kind.as_deref().unwrap_or("application/octet-stream"),
                ),
                (None, Some(kind)) if is_text => form.typed(&field.name, bytes, &kind),
                (None, None) if is_text => form.text(&field.name, field.value.to_text()),
                // A part of bytes always has a name of a file.
                (None, kind) => form.bytes(
                    &field.name,
                    &field.name,
                    bytes,
                    kind.as_deref().unwrap_or("application/octet-stream"),
                ),
            };
        }
        Ok(request.multipart(form))
    }
}

impl Object for FormData {
    fn class(&self) -> &'static str {
        "aiohttp.formdata:FormData"
    }

    fn has(&self, name: &str) -> bool {
        name == "add_field"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "add_field" => self.add(&args),
                _ => Err(no_field("FormData", name)),
            }
        })
    }
}
