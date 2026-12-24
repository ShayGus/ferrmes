//! `httpx`, with and without `async`.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};

use ferrmes_net::{
    body::{Body, Form},
    client::{self, OnRedirect, Options, Redirect, Request as Sending, Timeouts, basic_login},
    connect::{Guard, Lookup},
    error::{Library, WebError},
    proxy::Proxies,
    reply::Reply,
};
use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use hyper::Method;
use url::{Position, Url};

use crate::{
    aiohttp::Opening,
    common::{
        answer, as_pairs, body_of, bytes_of, content_type, decoded, from_json, given, is_encoding,
        itself, lock, lost, no_field, pairs, proxy_of, seconds, text_of, to_json,
    },
    headers::Headers,
    reader::{Cut, Letters, Lines, Pieces, Reader},
    record::{Record, field},
    ssl::trust_of,
};

const LIBRARY: Library = Library::Httpx;
pub(crate) const HEADERS: &str = "httpx:Headers";

/// `httpx.get(...)` and so on: a client for one request.
macro_rules! once {
    ($method:ident) => {
        Native::Function(|args, world| {
            Box::pin(async move {
                Client::make(&args, world, false)?
                    .send(Method::$method, 0, args, world, false)
                    .await
            })
        })
    };
}

pub(crate) const NAMES: Names = &[
    (
        "httpx:AsyncClient",
        Native::Class {
            bases: &[],
            make: |args, world| {
                Box::pin(async move { Ok(Val::Object(Client::make(&args, world, true)?)) })
            },
        },
    ),
    (
        "httpx:Client",
        Native::Class {
            bases: &[],
            make: |args, world| {
                Box::pin(async move { Ok(Val::Object(Client::make(&args, world, false)?)) })
            },
        },
    ),
    (
        "httpx:Timeout",
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { Ok(timeout(&args)) }),
        },
    ),
    (
        "httpx:Limits",
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { Ok(limits(&args)) }),
        },
    ),
    (
        "httpx:Proxy",
        Native::Class {
            bases: &[],
            make: |args, _| {
                Box::pin(async move {
                    Ok(Record::of(
                        "httpx:Proxy",
                        [("url", args.need(0, "url")?.clone())],
                    ))
                })
            },
        },
    ),
    (
        "httpx:URL",
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { Address::make(&text_of(args.need(0, "url")?)) }),
        },
    ),
    (
        "httpx:Headers",
        Native::Class {
            bases: &[],
            make: |args, _| {
                Box::pin(async move {
                    Ok(Val::object(Headers::new(
                        HEADERS,
                        args.get(0, "headers").map_or_default(pairs),
                    )))
                })
            },
        },
    ),
    (
        "httpx:Request",
        Native::Class {
            bases: &[],
            make: |args, world| Box::pin(async move { Request::make(&args, world).await }),
        },
    ),
    (
        "httpx:Response",
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { Response::make(&args) }),
        },
    ),
    ("httpx:get", once!(GET)),
    ("httpx:post", once!(POST)),
    ("httpx:put", once!(PUT)),
    ("httpx:patch", once!(PATCH)),
    ("httpx:delete", once!(DELETE)),
    ("httpx:head", once!(HEAD)),
];

const STEPS: [&str; 4] = ["connect", "read", "write", "pool"];

fn timeout(args: &Args) -> Val {
    let first = args
        .items
        .first()
        .or_else(|| given(args, "timeout"))
        .cloned()
        .unwrap_or_default();
    let own = |name| {
        given(args, name).cloned().unwrap_or_else(|| match &first {
            Val::Object(_) => field(&first, name),
            first => first.clone(),
        })
    };
    Record::of("httpx:Timeout", STEPS.map(|name| (name, own(name))))
}

fn limits(args: &Args) -> Val {
    let own = |name: &str| given(args, name).cloned();
    Record::of(
        "httpx:Limits",
        [
            (
                "max_connections",
                own("max_connections").unwrap_or_default(),
            ),
            (
                "max_keepalive_connections",
                own("max_keepalive_connections").unwrap_or_default(),
            ),
            (
                "keepalive_expiry",
                own("keepalive_expiry").unwrap_or(Val::Float(5.0)),
            ),
        ],
    )
}

fn timeouts(value: &Val) -> Timeouts {
    match value {
        Val::None => Timeouts::NONE,
        Val::Object(_) => {
            let limit = |name| seconds(&field(value, name));
            Timeouts {
                total: None,
                pool: limit("pool"),
                connect: limit("connect"),
                read: limit("read"),
                write: limit("write"),
            }
        }
        value => seconds(value).map_or(Timeouts::NONE, Timeouts::each),
    }
}

/// `auth=`: a name and a password.
fn authorization(value: &Val) -> Option<String> {
    match value {
        Val::Tuple(pair) => Some(basic_login(&text_of(pair.first()?), &text_of(pair.get(1)?))),
        _ => None,
    }
}

/// A client of Hermes that goes only where the guard lets it.
pub(crate) fn guarded_client(
    args: &Args,
    world: &World,
    is_async: bool,
    guard: Arc<dyn Guard>,
) -> Result {
    let client = Client::with(args, world, is_async, Lookup::Guarded(guard))?;
    Ok(Val::Object(client))
}

/// `httpx.AsyncClient` and `httpx.Client`
struct Client {
    is_async: bool,
    net: client::Client,
    base: Option<String>,
    headers: Arc<Headers>,
    login: Option<String>,
    params: Vec<(String, String)>,
    cookies: Vec<(String, String)>,
    on_request: Vec<Val>,
    on_response: Vec<Val>,
    timeout: Val,
    is_closed: AtomicBool,
}

impl Client {
    fn make(args: &Args, world: &World, is_async: bool) -> Result<Arc<Self>> {
        Self::with(args, world, is_async, Lookup::System)
    }

    fn with(args: &Args, world: &World, is_async: bool, lookup: Lookup) -> Result<Arc<Self>> {
        let named = |name| args.named(name);
        let hooks = |name| match named("event_hooks") {
            Some(Val::Dict(hooks)) => match hooks.get(name) {
                Some(Val::List(hooks)) => hooks.items().clone(),
                Some(Val::Tuple(hooks)) => hooks.to_vec(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        let on_response: Vec<Val> = hooks("response");
        let environment = given(args, "trust_env").is_none_or(Val::is_true);
        let environment = if environment {
            Proxies::Environment
        } else {
            Proxies::None
        };
        let limits = named("limits").cloned();
        let limit = |name, default| match &limits {
            Some(limits) => field(limits, name)
                .int()
                .and_then(|limit| usize::try_from(limit).ok()),
            None => Some(default),
        };
        let shown = given(args, "timeout")
            .cloned()
            .unwrap_or_else(|| timeout(&Args::new([Val::Float(5.0)])));
        let mut options = Options::new(LIBRARY);
        if named("follow_redirects").is_some_and(Val::is_true) {
            options = options.following();
        }
        if options.redirects > 0
            && let Some(most) = named("max_redirects").and_then(Val::int)
        {
            options.redirects = usize::try_from(most).unwrap_or_default();
        }
        let client = Options {
            timeouts: timeouts(&shown),
            proxies: proxy_of(LIBRARY, named("proxy"))?.unwrap_or(environment),
            trust: trust_of(named("verify")).unwrap_or_default(),
            lookup,
            max_connections: limit("max_connections", 100),
            max_idle: limit("max_keepalive_connections", 20),
            idle_for: limits.map_or(Some(Duration::from_secs(5)), |limits| {
                seconds(&field(&limits, "keepalive_expiry"))
            }),
            on_redirect: (!on_response.is_empty())
                .then(|| see_redirects(world.clone(), on_response.clone())),
            ..options
        };
        Ok(Arc::new(Self {
            is_async,
            net: client.build(),
            base: named("base_url")
                .map(text_of)
                .filter(|base| !base.is_empty()),
            headers: Arc::new(Headers::new(
                HEADERS,
                named("headers").map_or_default(pairs),
            )),
            login: named("auth").and_then(authorization),
            params: named("params").map_or_default(pairs),
            cookies: named("cookies").map_or_default(pairs),
            on_request: hooks("request"),
            on_response,
            timeout: shown,
            is_closed: AtomicBool::new(false),
        }))
    }

    /// The request of the arguments of `client.post(url, ...)`. `place` is the place of the address.
    async fn build(
        &self,
        method: Method,
        place: usize,
        args: &Args,
        world: &World,
    ) -> Result<Arc<Request>> {
        let mut url = text_of(args.need(place, "url")?);
        if let Some(base) = self.base.as_ref().filter(|_| !url.contains("://")) {
            url = format!(
                "{}/{}",
                base.trim_end_matches('/'),
                url.trim_start_matches('/')
            );
        }
        let own = args.named("headers").map_or_default(pairs);
        let mut request = self.net.request(method.clone(), &url);
        request = request
            .headers(as_pairs(&self.headers.pairs()))
            .headers(as_pairs(&own));
        if let Some(login) = args
            .named("auth")
            .and_then(authorization)
            .or_else(|| self.login.clone())
        {
            request = request.header("Authorization", &login);
        }
        let cookies = args.named("cookies").map_or_default(pairs);
        let cookies: Vec<_> = self
            .cookies
            .iter()
            .chain(&cookies)
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        if !cookies.is_empty() {
            request = request.header("Cookie", &cookies.join("; "));
        }
        let params = args.named("params").cloned();
        if let Some(Val::Text(text)) = &params {
            request = request.query_text(text);
        } else if params.is_some() || !self.params.is_empty() {
            let own = params.as_ref().map_or_default(pairs);
            let all: Vec<_> = self
                .params
                .iter()
                .filter(|(name, _)| own.iter().all(|(other, _)| other != name))
                .chain(&own)
                .cloned()
                .collect();
            request = request.query(as_pairs(&all));
        }
        if let Some(value) = args.named("json") {
            request = request.json(&to_json(value)?);
        } else if let Some(files) = args.named("files") {
            request = request.multipart(form_of(args.named("data"), files, world).await?);
        } else if let Some(data) = args.named("content").or_else(|| args.named("data")) {
            request = match data {
                Val::Dict(_) => request.form(as_pairs(&pairs(data))),
                data => request.body(body_of(world, data).await?),
            };
        }
        if let Some(limit) = given(args, "timeout") {
            request = request.timeouts(timeouts(limit));
        }
        if let Some(follows) = args.named("follow_redirects") {
            request = request.following(follows.is_true());
        }
        let headers = Arc::new(Headers::of(HEADERS, &request.all_headers()));
        let content = match request.content() {
            Body::Bytes(bytes) => bytes.to_vec(),
            _ => Vec::new(),
        };
        let content = content.into();
        Ok(Arc::new(Request {
            method: method.to_string(),
            url,
            headers,
            content,
            sending: Mutex::new(Some(request)),
        }))
    }

    async fn send(
        self: Arc<Self>,
        method: Method,
        place: usize,
        args: Args,
        world: &World,
        is_stream: bool,
    ) -> Result {
        let request = self.build(method, place, &args, world).await?;
        self.go(request, world, is_stream).await
    }

    async fn go(&self, request: Arc<Request>, world: &World, is_stream: bool) -> Result {
        if self.is_closed.load(Relaxed) {
            return Err(Error::new(
                "builtins:RuntimeError",
                "Cannot send a request, as the client has been closed.",
            ));
        }
        let shown = Val::Object(Arc::clone(&request) as Arc<dyn Object>);
        for hook in &self.on_request {
            world.run(hook, Args::new([shown.clone()])).await?;
        }
        let sending = {
            let mut sending = lock(&request.sending);
            let copy = sending.as_ref().and_then(Sending::copy);
            std::mem::replace(&mut *sending, copy)
        };
        let sending = sending
            .ok_or_else(|| Error::new("httpx:StreamConsumed", "The request was sent before"))?;
        let problem =
            |error: WebError| lost(&error, LIBRARY, &request.url).with("request", shown.clone());
        let reply = sending.send().await.map_err(problem)?;
        let response = Arc::new(Response::new(reply, shown.clone()));
        for hook in &self.on_response {
            world
                .run(
                    hook,
                    Args::new([Val::Object(Arc::clone(&response) as Arc<dyn Object>)]),
                )
                .await?;
        }
        if !is_stream {
            response.read().await?;
        }
        Ok(Val::Object(response))
    }

    fn close(&self) {
        self.is_closed.store(true, Relaxed);
        self.net.close();
    }
}

/// The hooks for an answer also see each redirect, before the client follows it.
fn see_redirects(world: World, hooks: Vec<Val>) -> OnRedirect {
    Arc::new(move |redirect: Redirect| {
        let (world, hooks) = (world.clone(), hooks.clone());
        Box::pin(async move {
            let response = Val::object(Response::of_redirect(redirect));
            for hook in &hooks {
                world.run(hook, Args::new([response.clone()])).await?;
            }
            Ok(())
        })
    })
}

/// `files=`, with the fields of `data=` before them.
async fn form_of(data: Option<&Val>, files: &Val, world: &World) -> Result<Form> {
    let mut form = Form::new(LIBRARY);
    for (name, value) in data.map_or_default(pairs) {
        form = form.text(&name, value);
    }
    let files: Vec<(Val, Val)> = match files {
        Val::Dict(files) => files
            .items()
            .iter()
            .map(|(name, file)| (name.0.clone(), file.clone()))
            .collect(),
        Val::List(files) => files.items().iter().filter_map(two).collect(),
        Val::Tuple(files) => files.iter().filter_map(two).collect(),
        _ => Vec::new(),
    };
    for (name, file) in files {
        let name = text_of(&name);
        let (file, content, kind) = match &file {
            Val::Tuple(parts) => {
                let file = parts.first().filter(|file| !file.is_none()).map(text_of);
                (
                    file,
                    parts.get(1).cloned().unwrap_or_default(),
                    parts.get(2).filter(|kind| !kind.is_none()).map(text_of),
                )
            }
            content => {
                let own = field(content, "name")
                    .text()
                    .and_then(|path| path.rsplit('/').next())
                    .map(str::to_owned);
                (
                    Some(own.unwrap_or_else(|| "upload".to_owned())),
                    content.clone(),
                    None,
                )
            }
        };
        let bytes = bytes_of(world, &content).await?;
        form = match file {
            Some(file) => {
                let kind = kind.unwrap_or_else(|| guessed_type(&file).to_owned());
                form.bytes(&name, &file, bytes, &kind)
            }
            None => match kind {
                Some(kind) => form.typed(&name, bytes, &kind),
                None => form.text(&name, String::from_utf8_lossy(&bytes)),
            },
        };
    }
    Ok(form)
}

fn two(item: &Val) -> Option<(Val, Val)> {
    match item {
        Val::Tuple(pair) => Some((pair.first()?.clone(), pair.get(1)?.clone())),
        _ => None,
    }
}

/// `mimetypes.guess_type` for the files that chat apps send.
fn guessed_type(file: &str) -> &'static str {
    let ending = file
        .rsplit_once('.')
        .map_or_default(|(_, ending)| ending.to_ascii_lowercase());
    match ending.as_str() {
        "jpg" | "jpeg" | "jpe" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "heic" => "image/heic",
        "mp3" => "audio/mpeg",
        "ogg" | "opus" | "oga" => "audio/ogg",
        "wav" => "audio/x-wav",
        "aac" => "audio/aac",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4a-latm",
        "mp4" => "video/mp4",
        "mov" | "qt" => "video/quicktime",
        "webm" => "video/webm",
        "avi" => "video/x-msvideo",
        "txt" | "log" | "ini" | "conf" => "text/plain",
        "md" | "markdown" => "text/markdown",
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "csv" => "text/csv",
        "xml" => "text/xml",
        "py" => "text/x-python",
        "js" | "mjs" => "text/javascript",
        "json" => "application/json",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "gz" => "application/gzip",
        "tar" => "application/x-tar",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}

impl Object for Client {
    fn class(&self) -> &'static str {
        if self.is_async {
            "httpx:AsyncClient"
        } else {
            "httpx:Client"
        }
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "is_closed" => self.is_closed.load(Relaxed).into(),
            "headers" => Val::Object(Arc::clone(&self.headers) as Arc<dyn Object>),
            "timeout" => self.timeout.clone(),
            "base_url" => self.base.clone().unwrap_or_default().into(),
            "follow_redirects" => (self.net.options().redirects > 0).into(),
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        let own = if self.is_async {
            ["aclose", "__aenter__", "__aexit__"]
        } else {
            ["close", "__enter__", "__exit__"]
        };
        own.contains(&name)
            || [
                "get",
                "post",
                "put",
                "patch",
                "delete",
                "head",
                "options",
                "request",
                "stream",
                "build_request",
                "send",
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
            let is_async = self.is_async;
            let near = world.clone();
            match name {
                "aclose" | "close" | "__aexit__" | "__exit__" => {
                    answer(is_async, world, async move {
                        self.close();
                        Ok(Val::None)
                    })
                    .await
                }
                "__aenter__" | "__enter__" => {
                    let this = itself(&self);
                    answer(is_async, world, async move { Ok(this) }).await
                }
                "request" | "stream" | "build_request" => {
                    let method = args.text(0, "method")?.to_uppercase();
                    let method = method
                        .parse()
                        .map_err(|_| Error::new("httpx:LocalProtocolError", "Illegal method"))?;
                    match name {
                        "stream" => {
                            let work = async move { self.send(method, 1, args, &near, true).await };
                            Ok(if is_async {
                                Opening::of(world.clone(), work)
                            } else {
                                Opening::plain(world.clone(), work)
                            })
                        }
                        "request" => {
                            answer(is_async, world, async move {
                                self.send(method, 1, args, &near, false).await
                            })
                            .await
                        }
                        _ => Ok(Val::Object(self.build(method, 1, &args, world).await?)),
                    }
                }
                "send" => {
                    let request = args.need(0, "request")?.as_object::<Request>();
                    let request = request.ok_or_else(|| {
                        Error::new("builtins:TypeError", "send needs a httpx.Request")
                    })?;
                    let is_stream = args.named("stream").is_some_and(Val::is_true);
                    answer(is_async, world, async move {
                        if lock(&request.sending).is_none() {
                            let again = Args::new([request.url.as_str().into()]);
                            let again = again
                                .with("headers", request.headers_value())
                                .with("content", request.content.clone());
                            let method = request.method.parse().unwrap_or_default();
                            let again = self.build(method, 0, &again, &near).await?;
                            *lock(&request.sending) = lock(&again.sending).take();
                        }
                        self.go(request, &near, is_stream).await
                    })
                    .await
                }
                "get" | "post" | "put" | "patch" | "delete" | "head" | "options" => {
                    let method = name.to_uppercase().parse().unwrap_or_default();
                    answer(is_async, world, async move {
                        self.send(method, 0, args, &near, false).await
                    })
                    .await
                }
                _ => Err(Error::new(
                    "builtins:AttributeError",
                    format!(
                        "'{}' object has no attribute '{name}'",
                        self.class().trim_start_matches("httpx:")
                    ),
                )),
            }
        })
    }
}

/// `httpx.URL`
struct Address(Url);

impl Address {
    fn make(text: &str) -> Result {
        let url =
            Url::parse(text).map_err(|error| Error::new("httpx:InvalidURL", error.to_string()))?;
        Ok(Val::object(Self(url)))
    }
}

impl Object for Address {
    fn class(&self) -> &'static str {
        "httpx:URL"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "scheme" => self.0.scheme().into(),
            "host" => self
                .0
                .host_str()
                .unwrap_or_default()
                .trim_matches(['[', ']'])
                .into(),
            "port" => self.0.port().map(usize::from).into(),
            "path" => percent_encoding_off(self.0.path()).into(),
            "query" => self
                .0
                .query()
                .unwrap_or_default()
                .as_bytes()
                .to_vec()
                .into(),
            "fragment" => self.0.fragment().unwrap_or_default().into(),
            "raw_path" => self.0[Position::BeforePath..Position::AfterQuery]
                .as_bytes()
                .to_vec()
                .into(),
            "netloc" => self.0[Position::BeforeHost..Position::AfterPort]
                .as_bytes()
                .to_vec()
                .into(),
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        name == "join"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "join" {
                return Err(no_field("URL", name));
            }
            let joined = self.0.join(&text_of(args.need(0, "url")?));
            Ok(Val::object(Self(joined.map_err(|error| {
                Error::new("httpx:InvalidURL", error.to_string())
            })?)))
        })
    }

    fn text(&self) -> Option<String> {
        // `httpx` writes no `/` that the caller did not write.
        let text = self.0.as_str();
        Some(text.to_owned())
    }

    fn repr(&self) -> Option<String> {
        Some(format!("URL({})", Val::from(self.0.as_str()).repr()))
    }

    fn key(&self) -> Option<Val> {
        Some(self.0.as_str().into())
    }
}

fn percent_encoding_off(path: &str) -> String {
    ferrmes_net::client::unquote(path)
}

/// `httpx.Request`
struct Request {
    method: String,
    url: String,
    headers: Arc<Headers>,
    content: Val,
    /// What goes out. It is gone after that.
    sending: Mutex<Option<Sending>>,
}

impl Request {
    async fn make(args: &Args, world: &World) -> Result {
        let headers = Arc::new(Headers::new(
            HEADERS,
            args.named("headers").map_or_default(pairs),
        ));
        let content = match args.named("content") {
            Some(content) => bytes_of(world, content).await?.to_vec().into(),
            None => Val::None,
        };
        let (method, url) = (
            args.text(0, "method")?.to_uppercase(),
            text_of(args.need(1, "url")?),
        );
        Ok(Val::object(Self {
            method,
            url,
            headers,
            content,
            sending: Mutex::default(),
        }))
    }

    fn headers_value(&self) -> Val {
        Val::Object(Arc::clone(&self.headers) as Arc<dyn Object>)
    }
}

impl Object for Request {
    fn class(&self) -> &'static str {
        "httpx:Request"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "method" => self.method.as_str().into(),
            "url" => Address::make(&self.url).unwrap_or_else(|_| self.url.as_str().into()),
            "headers" => self.headers_value(),
            "content" => self.content.clone(),
            _ => return None,
        })
    }

    fn repr(&self) -> Option<String> {
        Some(format!("<Request('{}', '{}')>", self.method, self.url))
    }
}

/// `httpx.Response`
struct Response {
    status: u16,
    reason: String,
    url: String,
    headers: Arc<Headers>,
    encoding: Mutex<String>,
    request: Val,
    next_request: Val,
    history: Val,
    reader: Arc<Reader>,
    /// The whole body, once somebody read it.
    body: Mutex<Option<Arc<[u8]>>>,
    is_closed: AtomicBool,
}

/// What an answer says about itself.
struct Head {
    status: u16,
    reason: String,
    url: String,
    headers: Headers,
}

impl Response {
    fn with(head: Head, request: Val, history: Val, reader: Reader) -> Self {
        let (_, charset) = content_type(head.headers.value("content-type").as_deref());
        let location = head
            .headers
            .value("location")
            .filter(|_| (300..400).contains(&head.status));
        let next = location.and_then(|location| Url::parse(&head.url).ok()?.join(&location).ok());
        let next_request = next.map_or(Val::None, |url| {
            let headers = Arc::new(Headers::new(HEADERS, Vec::new()));
            let method = text_of(&field(&request, "method"));
            Val::object(Request {
                method,
                url: url.into(),
                headers,
                content: Val::None,
                sending: Mutex::default(),
            })
        });
        Self {
            status: head.status,
            reason: head.reason,
            url: head.url,
            headers: Arc::new(head.headers),
            encoding: Mutex::new(
                charset
                    .filter(|name| is_encoding(name))
                    .unwrap_or_else(|| "utf-8".to_owned()),
            ),
            request,
            next_request,
            history,
            reader: Arc::new(reader),
            body: Mutex::default(),
            is_closed: AtomicBool::new(false),
        }
    }

    fn new(reply: Reply, request: Val) -> Self {
        let history = reply.history().iter().map(|(status, url)| {
            let head = Head {
                status: status.as_u16(),
                reason: status.canonical_reason().unwrap_or_default().to_owned(),
                url: url.to_string(),
                headers: Headers::new(HEADERS, Vec::new()),
            };
            Val::object(Self::with(
                head,
                request.clone(),
                Val::None,
                Reader::empty(),
            ))
        });
        let history = history.collect();
        let head = Head {
            status: reply.status(),
            reason: reply.reason().to_owned(),
            url: reply.url().to_string(),
            headers: Headers::of(HEADERS, reply.headers()),
        };
        Self::with(head, request, history, Reader::new(LIBRARY, reply))
    }

    fn of_redirect(redirect: Redirect) -> Self {
        let head = Head {
            status: redirect.status.as_u16(),
            reason: redirect.reason,
            url: redirect.url.into(),
            headers: Headers::of(HEADERS, &redirect.headers),
        };
        Self::with(head, Val::None, Val::None, Reader::empty())
    }

    /// `httpx.Response(200, json={...})`
    fn make(args: &Args) -> Result {
        let status = args
            .need(0, "status_code")?
            .int()
            .and_then(|status| u16::try_from(status).ok());
        let status =
            status.ok_or_else(|| Error::new("builtins:TypeError", "status_code is no number"))?;
        let mut headers = args.named("headers").map_or_default(pairs);
        let mut typed = |kind: &str| {
            if headers
                .iter()
                .all(|(name, _)| !name.eq_ignore_ascii_case("content-type"))
            {
                headers.push(("Content-Type".to_owned(), kind.to_owned()));
            }
        };
        let body = if let Some(value) = args.named("json") {
            typed("application/json");
            to_json(value)?.to_string().into_bytes()
        } else if let Some(text) = args.named("text") {
            typed("text/plain; charset=utf-8");
            text_of(text).into_bytes()
        } else {
            let content = args.named("content").cloned().unwrap_or_default();
            content
                .bytes()
                .map(<[u8]>::to_vec)
                .or_else(|| content.text().map(|text| text.as_bytes().to_vec()))
                .unwrap_or_default()
        };
        let request = args.named("request").cloned().unwrap_or_default();
        let head = Head {
            status,
            reason: hyper::StatusCode::from_u16(status)
                .ok()
                .and_then(|status| status.canonical_reason())
                .unwrap_or_default()
                .to_owned(),
            url: field(&request, "url").to_text(),
            headers: Headers::new(HEADERS, headers),
        };
        let response = Self::with(head, request, Val::None, Reader::empty());
        *lock(&response.body) = Some(body.into());
        Ok(Val::object(response))
    }

    async fn read(&self) -> Result<Arc<[u8]>> {
        if let Some(body) = lock(&self.body).clone() {
            return Ok(body);
        }
        if self.is_closed.load(Relaxed) {
            return Err(Error::new(
                "httpx:StreamClosed",
                "Attempted to read or stream content, but the stream has been closed.",
            ));
        }
        let body = self
            .reader
            .all()
            .await
            .map_err(|error| error.with("request", self.request.clone()))?;
        let body: Arc<[u8]> = body.into();
        *lock(&self.body) = Some(Arc::clone(&body));
        self.is_closed.store(true, Relaxed);
        Ok(body)
    }

    fn content(&self) -> Result<Arc<[u8]>> {
        let missing = || {
            Error::new(
                "httpx:ResponseNotRead",
                "Attempted to access streaming response content, without having called `read()`.",
            )
        };
        lock(&self.body).clone().ok_or_else(missing)
    }

    fn text(&self) -> Result<String> {
        decoded(&self.content()?, &lock(&self.encoding), true)
    }

    /// Where the pieces for a loop come from: what is there already, or the connection.
    fn source(&self) -> Arc<Reader> {
        match &*lock(&self.body) {
            Some(body) => Arc::new(Reader::of_bytes(body)),
            None => Arc::clone(&self.reader),
        }
    }

    fn check(self: &Arc<Self>) -> Result {
        let this = itself(self);
        if (200..300).contains(&self.status) {
            return Ok(this);
        }
        let kind = match self.status / 100 {
            1 => "Informational response",
            3 => "Redirect response",
            4 => "Client error",
            5 => "Server error",
            _ => "Invalid status code",
        };
        let (status, reason, url) = (self.status, &self.reason, &self.url);
        let location = self
            .headers
            .value("location")
            .filter(|_| matches!(status, 301 | 302 | 303 | 307 | 308));
        let location = location.map_or_else(String::new, |location| {
            format!("Redirect location: '{location}'\n")
        });
        let more = format!(
            "For more information check: https://developer.mozilla.org/en-US/docs/Web/HTTP/Status/{status}"
        );
        let text = format!("{kind} '{status} {reason}' for url '{url}'\n{location}{more}");
        Err(Error::new("httpx:HTTPStatusError", text)
            .with("request", self.request.clone())
            .with("response", this))
    }
}

impl Object for Response {
    fn class(&self) -> &'static str {
        "httpx:Response"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let status = self.status;
        Some(match name {
            "status_code" => usize::from(status).into(),
            "reason_phrase" => self.reason.as_str().into(),
            "url" => Address::make(&self.url).unwrap_or_else(|_| self.url.as_str().into()),
            "headers" => Val::Object(Arc::clone(&self.headers) as Arc<dyn Object>),
            "content" => self.content().ok()?.to_vec().into(),
            "text" => self.text().ok()?.into(),
            "encoding" => lock(&self.encoding).as_str().into(),
            "request" => self.request.clone(),
            "next_request" => self.next_request.clone(),
            "history" => {
                if self.history.is_none() {
                    Val::List(Arc::default())
                } else {
                    self.history.clone()
                }
            }
            "is_informational" => (100..200).contains(&status).into(),
            "is_success" => (200..300).contains(&status).into(),
            "is_redirect" => (300..400).contains(&status).into(),
            "is_client_error" => (400..500).contains(&status).into(),
            "is_server_error" => (500..600).contains(&status).into(),
            "is_error" => (400..600).contains(&status).into(),
            "has_redirect_location" => (!self.next_request.is_none()
                && matches!(status, 301 | 302 | 303 | 307 | 308))
            .into(),
            "is_closed" => (self.is_closed.load(Relaxed) || self.reader.is_at_end()).into(),
            "http_version" => "HTTP/1.1".into(),
            _ => return None,
        })
    }

    fn set(&self, name: &str, value: Val) -> bool {
        if name == "encoding" {
            *lock(&self.encoding) = value.to_text();
        }
        name == "encoding"
    }

    fn has(&self, name: &str) -> bool {
        [
            "json",
            "raise_for_status",
            "read",
            "aread",
            "close",
            "aclose",
            "iter_bytes",
            "aiter_bytes",
            "iter_raw",
            "aiter_raw",
            "iter_text",
            "aiter_text",
            "iter_lines",
            "aiter_lines",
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
            let letters = || Letters::new(&lock(&self.encoding));
            let is_async = name.starts_with('a');
            match name {
                "raise_for_status" => self.check(),
                "json" => from_json(&decoded(&self.content()?, "utf-8", false)?),
                "read" | "aread" => {
                    answer(is_async, world, async move {
                        Ok(self.read().await?.to_vec().into())
                    })
                    .await
                }
                "close" | "aclose" => {
                    answer(is_async, world, async move {
                        self.is_closed.store(true, Relaxed);
                        self.reader.close().await;
                        Ok(Val::None)
                    })
                    .await
                }
                "iter_bytes" | "aiter_bytes" | "iter_raw" | "aiter_raw" => {
                    if name.ends_with("raw") {
                        self.reader.leave_packed().await;
                    }
                    let size = args
                        .get(0, "chunk_size")
                        .and_then(Val::int)
                        .and_then(|size| usize::try_from(size).ok());
                    Ok(Pieces::of(
                        self.source(),
                        size.map_or(Cut::Any, Cut::Exactly),
                        is_async,
                    ))
                }
                "iter_text" | "aiter_text" => {
                    Ok(Pieces::of(self.source(), Cut::Text(letters()), is_async))
                }
                "iter_lines" | "aiter_lines" => Ok(Pieces::of(
                    self.source(),
                    Cut::Lines(letters(), Lines::default()),
                    is_async,
                )),
                _ => Err(no_field("Response", name)),
            }
        })
    }

    fn repr(&self) -> Option<String> {
        Some(format!("<Response [{} {}]>", self.status, self.reason))
    }
}
