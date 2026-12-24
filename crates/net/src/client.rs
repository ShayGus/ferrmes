//! The HTTP client, with the behavior of `aiohttp.ClientSession` or `httpx.AsyncClient`.

use std::{
    collections::HashMap,
    env, fs,
    path::PathBuf,
    sync::{Arc, LazyLock, Mutex, PoisonError},
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use cookie_store::{CookieStore, RawCookie};
use futures_util::future::BoxFuture;
use hyper::{
    HeaderMap, Method, StatusCode, Uri,
    body::Incoming,
    client::conn::http1,
    ext::ReasonPhrase,
    header::{self, HeaderName, HeaderValue},
};
use hyper_util::rt::TokioIo;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use serde::Serialize;
use tokio::time::{Instant, timeout, timeout_at};
use tokio_util::task::AbortOnDropHandle;
use url::{Host, Position, Url};

use super::{
    activity::{Activity, Watched, of_hyper},
    body::{Body, Form, Frames},
    connect::{Dial, KeepAlive, Lookup, Refusal, Target, late},
    environment::var,
    error::{ErrorKind, Library, WebError},
    pool::{Connection, Key, Lease, Pool},
    proxy::{Proxies, Proxy},
    reply::Reply,
    trust::Trust,
};
use ferrmes_base::python::{json_compact_line, json_dumps};

/// The time limits of a request. `None` is no limit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Timeouts {
    /// For all of the request, until the last byte of the answer.
    pub total: Option<Duration>,
    /// Until the client has a place for the request.
    pub pool: Option<Duration>,
    pub connect: Option<Duration>,
    /// Until the next bytes come.
    pub read: Option<Duration>,
    /// Until the server takes the next bytes.
    pub write: Option<Duration>,
}

impl Timeouts {
    pub const NONE: Self = Self {
        total: None,
        pool: None,
        connect: None,
        read: None,
        write: None,
    };

    /// `httpx.Timeout(limit)`: the same limit for each step.
    pub const fn each(limit: Duration) -> Self {
        let limit = Some(limit);
        Self {
            total: None,
            pool: limit,
            connect: limit,
            read: limit,
            write: limit,
        }
    }

    /// `aiohttp.ClientTimeout(total=limit)`
    pub const fn total(limit: Duration) -> Self {
        Self {
            total: Some(limit),
            ..Self::NONE
        }
    }
}

/// An answer that sends the client to another address.
#[derive(Clone, Debug)]
pub struct Redirect {
    pub status: StatusCode,
    pub reason: String,
    pub headers: HeaderMap,
    pub url: Url,
    pub next: Url,
}

/// Looks at a redirect before the client follows it. An error stops the request, and it is the source of the error that
/// the caller gets.
pub type OnRedirect =
    Arc<dyn Fn(Redirect) -> BoxFuture<'static, Result<(), Refusal>> + Send + Sync>;

/// How a client works. Begin with [`Options::new`], which has the defaults of the Python library.
#[derive(Clone)]
pub struct Options {
    pub library: Library,
    pub timeouts: Timeouts,
    /// For each request, below the headers of the request itself.
    pub headers: HeaderMap,
    pub proxies: Proxies,
    /// How many redirects a request follows. With 0 the caller gets the redirect.
    pub redirects: usize,
    pub on_redirect: Option<OnRedirect>,
    pub trust: Trust,
    pub lookup: Lookup,
    pub keep_alive: Option<KeepAlive>,
    /// The most requests at the same time.
    pub max_connections: Option<usize>,
    /// The most connections that wait for a request.
    pub max_idle: Option<usize>,
    /// So long a connection waits for its next request.
    pub idle_for: Option<Duration>,
    /// Send the cookies of a server back to it.
    pub has_cookies: bool,
}

/// `httpx` and `aiohttp` stop here on their own.
const MOST_REDIRECTS_OF_HTTPX: usize = 20;
const MOST_REDIRECTS_OF_AIOHTTP: usize = 10;

impl Options {
    pub fn new(library: Library) -> Self {
        let is_httpx = library == Library::Httpx;
        let seconds = Duration::from_secs;
        Self {
            library,
            timeouts: match library {
                Library::Httpx => Timeouts::each(seconds(5)),
                Library::Aiohttp => Timeouts {
                    connect: Some(seconds(30)),
                    ..Timeouts::total(seconds(300))
                },
                Library::Websockets => Timeouts::NONE,
            },
            headers: HeaderMap::new(),
            // Only `aiohttp` needs a yes of the caller to read the environment.
            proxies: if library == Library::Aiohttp {
                Proxies::None
            } else {
                Proxies::Environment
            },
            redirects: if is_httpx {
                0
            } else {
                MOST_REDIRECTS_OF_AIOHTTP
            },
            on_redirect: None,
            trust: Trust::default(),
            lookup: Lookup::System,
            keep_alive: None,
            max_connections: Some(100),
            max_idle: is_httpx.then_some(20),
            idle_for: Some(seconds(if is_httpx { 5 } else { 15 })),
            has_cookies: library != Library::Websockets,
        }
    }

    /// `follow_redirects=True` or `allow_redirects=True`.
    pub fn following(mut self) -> Self {
        self.redirects = most_redirects(self.library);
        self
    }

    pub fn build(self) -> Client {
        let pool = Pool::new(self.max_connections, self.max_idle, self.idle_for);
        Client(Arc::new(Inner {
            cookies: Mutex::default(),
            pool,
            options: self,
        }))
    }
}

fn most_redirects(library: Library) -> usize {
    if library == Library::Httpx {
        MOST_REDIRECTS_OF_HTTPX
    } else {
        MOST_REDIRECTS_OF_AIOHTTP
    }
}

/// A client with its open connections. A copy of it is the same client. Requests that run still end after the last copy
/// is gone.
#[derive(Clone)]
pub struct Client(Arc<Inner>);

struct Inner {
    options: Options,
    pool: Arc<Pool>,
    cookies: Mutex<CookieStore>,
}

impl Client {
    pub fn library(&self) -> Library {
        self.0.options.library
    }

    pub fn options(&self) -> &Options {
        &self.0.options
    }

    pub fn get(&self, url: &str) -> Request {
        self.request(Method::GET, url)
    }

    pub fn post(&self, url: &str) -> Request {
        self.request(Method::POST, url)
    }

    pub fn request(&self, method: Method, url: &str) -> Request {
        let library = self.library();
        Request {
            url: read_url(library, url),
            client: self.clone(),
            method,
            headers: HeaderMap::new(),
            body: Body::None,
            kind: None,
            timeouts: self.0.options.timeouts,
            redirects: self.0.options.redirects,
            proxies: None,
        }
    }

    fn too_many(&self, redirects: usize, next: &Url) -> WebError {
        let text = match self.library() {
            Library::Aiohttp => {
                let origin = next.origin().ascii_serialization();
                format!("0, message='', url='{origin}'")
            }
            Library::Httpx => "Exceeded maximum allowed redirects.".to_owned(),
            Library::Websockets => format!("more than {redirects} redirects"),
        };
        self.error(ErrorKind::TooManyRedirects, text)
    }

    /// Closes the connections that no request uses.
    pub fn close(&self) {
        self.0.pool.close();
    }

    pub(super) fn dial(&self) -> Dial {
        let options = &self.0.options;
        Dial {
            library: options.library,
            trust: options.trust.clone(),
            lookup: options.lookup.clone(),
            keep_alive: options.keep_alive,
        }
    }

    fn error(&self, kind: ErrorKind, text: impl Into<String>) -> WebError {
        WebError::new(self.library(), kind, text)
    }

    /// The cookies for this address. `aiohttp` has none for a server without a name.
    fn cookies(&self, url: &Url) -> Option<HeaderValue> {
        if !self.has_cookies(url) {
            return None;
        }
        let known = self
            .0
            .cookies
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let pairs: Vec<_> = known
            .get_request_values(url)
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        let line = (!pairs.is_empty()).then(|| pairs.join("; "))?;
        HeaderValue::from_str(&line).ok()
    }

    fn has_cookies(&self, url: &Url) -> bool {
        let is_name = matches!(url.host(), Some(Host::Domain(_)));
        self.0.options.has_cookies && (is_name || self.library() == Library::Httpx)
    }

    fn save_cookies(&self, url: &Url, headers: &HeaderMap) {
        if !headers.contains_key(header::SET_COOKIE) || !self.has_cookies(url) {
            return;
        }
        let lines = headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|line| line.to_str().ok());
        let cookies: Vec<_> = lines
            .filter_map(|line| RawCookie::parse(line.to_owned()).ok())
            .collect();
        let mut known = self
            .0
            .cookies
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        known.store_response_cookies(cookies.into_iter(), url);
    }

    /// Opens a connection that no other request uses.
    pub(super) async fn open(&self, key: &Key, limits: &Timeouts) -> Result<Connection, WebError> {
        let (target, proxy) = key;
        let shown = shown(target);
        let wire = self
            .dial()
            .open(target, proxy.as_ref(), limits, &shown)
            .await?;
        let activity = Activity::new();
        let wire = TokioIo::new(Watched::new(wire, Arc::clone(&activity)));
        let shaken = http1::Builder::new()
            .title_case_headers(true)
            .handshake(wire)
            .await;
        let (sender, connection) =
            shaken.map_err(|error| of_hyper(self.library(), &error, None).because(error))?;
        let runs = tokio::spawn(async move {
            // An error also comes to the request itself, which tells it.
            if let Err(error) = connection.with_upgrades().await {
                tracing::trace!("A connection ended: {error}");
            }
        });
        Ok(Connection {
            sender,
            activity,
            runs: AbortOnDropHandle::new(runs),
        })
    }

    /// One request and the head of its answer, without redirects.
    async fn once(&self, ask: &Ask<'_>) -> Result<(hyper::Response<Incoming>, Lease), WebError> {
        let library = self.library();
        let limits = ask.timeouts;
        let key: Key = match false_host(ask.url) {
            Some(place) => {
                let place = target_of(library, &place)?;
                let is_false = true;
                (Target { is_false, ..place }, None)
            }
            None => (
                target_of(library, ask.url)?,
                ask.proxies.find(library, ask.url)?,
            ),
        };
        let place = match &self.0.pool.places {
            Some(places) => {
                let place = Arc::clone(places).acquire_owned();
                let place = match limits.pool {
                    Some(limit) => timeout(limit, place).await.map_err(|_| {
                        self.error(
                            ErrorKind::PoolTimeout,
                            late(library, ErrorKind::PoolTimeout, ""),
                        )
                    })?,
                    None => place.await,
                };
                Some(place.map_err(|error| {
                    self.error(ErrorKind::Other, "The client is closed")
                        .because(error)
                })?)
            }
            None => None,
        };
        // A stream cannot go out a second time, so it does not take a connection that the server may have closed.
        let mut may_reuse = !matches!(ask.body, Body::Stream(_));
        loop {
            let kept = if may_reuse {
                self.0.pool.take(&key)
            } else {
                None
            };
            let is_kept = kept.is_some();
            let mut connection = match kept {
                Some(connection) => connection,
                None => self.open(&key, limits).await?,
            };
            connection.activity.begin();
            let request = self.message(ask, &key, &connection.activity).await?;
            let sending = connection.sender.try_send_request(request);
            let stopped = connection.activity.stops(limits.read, limits.write);
            let sent = tokio::select! {
                sent = sending => sent,
                kind = stopped => return Err(self.error(kind, late(library, kind, ""))),
            };
            let mut failed = match sent {
                Ok(answer) => {
                    return Ok((
                        answer,
                        Lease {
                            pool: Arc::clone(&self.0.pool),
                            key,
                            connection,
                            _place: place,
                        },
                    ));
                }
                Err(failed) => failed,
            };
            // The server closed the old connection at the same moment, and the request never went out.
            let was_not_sent = failed.take_message().is_some();
            let error = failed.into_error();
            let known = of_hyper(library, &error, Some(&connection.activity)).because(error);
            // `aiohttp` also repeats a request that changes nothing.
            let is_harmless = library == Library::Aiohttp
                && ask.method.is_idempotent()
                && matches!(known.kind(), ErrorKind::Disconnected | ErrorKind::Read);
            if is_kept && (was_not_sent || is_harmless) {
                may_reuse = was_not_sent;
                continue;
            }
            return Err(known);
        }
    }

    async fn message(
        &self,
        ask: &Ask<'_>,
        (target, proxy): &Key,
        activity: &Arc<Activity>,
    ) -> Result<hyper::Request<Frames>, WebError> {
        let wrong = |error: &dyn std::error::Error| {
            self.error(ErrorKind::Address, format!("Invalid URL: {error}"))
        };
        let forward = proxy
            .as_ref()
            .filter(|proxy| !proxy.is_socks() && !target.needs_tunnel(self.library()));
        // A proxy without a tunnel wants to know the server.
        let from = if forward.is_some() {
            Position::BeforeScheme
        } else {
            Position::BeforePath
        };
        let mut url = ask.url.clone();
        // The login goes into a header.
        if url
            .set_username("")
            .and_then(|()| url.set_password(None))
            .is_err()
        {
            return Err(self.error(ErrorKind::Address, "Invalid URL"));
        }
        let place: Uri = url[from..Position::AfterQuery]
            .parse()
            .map_err(|error| wrong(&error))?;
        let frames = ask.body.frames(Arc::clone(activity)).await;
        let frames = frames.map_err(|error| {
            self.error(ErrorKind::Other, error.to_string())
                .because(error)
        })?;
        let frames = frames.ok_or_else(|| {
            self.error(ErrorKind::Other, "The body of the request was sent before")
        })?;
        let mut request = hyper::Request::new(frames);
        *request.method_mut() = ask.method.clone();
        *request.uri_mut() = place;
        let headers = request.headers_mut();
        let host = &url[Position::BeforeHost..Position::AfterPort];
        headers.insert(
            header::HOST,
            HeaderValue::from_str(host).map_err(|error| wrong(&error))?,
        );
        if let Some(login) = forward.and_then(Proxy::authorization) {
            headers.insert(header::PROXY_AUTHORIZATION, self.value(&login)?);
        }
        for (name, value) in ask.headers {
            headers.append(name, value.clone());
        }
        if let Some(cookies) = self.cookies(ask.url) {
            headers.entry(header::COOKIE).or_insert(cookies);
        }
        Ok(request)
    }

    pub(super) fn value(&self, text: &str) -> Result<HeaderValue, WebError> {
        HeaderValue::from_bytes(text.as_bytes()).map_err(|error| {
            self.error(ErrorKind::Other, "Invalid header value")
                .because(error)
        })
    }
}

/// What goes to a server in one step.
struct Ask<'a> {
    method: &'a Method,
    url: &'a Url,
    headers: &'a HeaderMap,
    body: &'a Body,
    timeouts: &'a Timeouts,
    proxies: &'a Proxies,
}

/// A request before it goes out.
pub struct Request {
    client: Client,
    method: Method,
    /// An error of an earlier step comes back from [`Request::send`].
    url: Result<Url, WebError>,
    headers: HeaderMap,
    body: Body,
    /// `Content-Type` of the body, for a caller that gave no header for it.
    kind: Option<HeaderValue>,
    timeouts: Timeouts,
    redirects: usize,
    proxies: Option<Proxies>,
}

impl Request {
    /// The same request for one more time. `None` for a request that has an error.
    pub fn copy(&self) -> Option<Self> {
        Some(Self {
            client: self.client.clone(),
            method: self.method.clone(),
            url: Ok(self.url.as_ref().ok()?.clone()),
            headers: self.headers.clone(),
            body: self.body.clone(),
            kind: self.kind.clone(),
            timeouts: self.timeouts,
            redirects: self.redirects,
            proxies: self.proxies.clone(),
        })
    }

    pub fn content(&self) -> &Body {
        &self.body
    }

    /// The headers of the caller, with the type of the body.
    pub fn all_headers(&self) -> HeaderMap {
        let mut headers = self.headers.clone();
        if let Some(kind) = &self.kind {
            headers.entry(header::CONTENT_TYPE).or_insert(kind.clone());
        }
        headers
    }

    fn fails(mut self, error: WebError) -> Self {
        if self.url.is_ok() {
            self.url = Err(error);
        }
        self
    }

    pub fn header(mut self, name: &str, value: &str) -> Self {
        let found = HeaderName::from_bytes(name.as_bytes());
        match (found, self.client.value(value)) {
            (Ok(name), Ok(value)) => {
                self.headers.insert(name, value);
                self
            }
            (Err(error), _) => {
                let error = self
                    .client
                    .error(ErrorKind::Other, "Invalid header name")
                    .because(error);
                self.fails(error)
            }
            (_, Err(error)) => self.fails(error),
        }
    }

    pub fn headers<'a>(self, headers: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        headers
            .into_iter()
            .fold(self, |request, (name, value)| request.header(name, value))
    }

    /// `Authorization: Basic`
    pub fn login(self, user: &str, password: &str) -> Self {
        self.header("Authorization", &basic_login(user, password))
    }

    /// The values after the `?`. `httpx` puts them in the place of those in the address, `aiohttp` adds them.
    pub fn query<'a>(mut self, pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let library = self.client.library();
        if let Ok(url) = &mut self.url {
            let more = pairs_text(library, pairs);
            let old = url
                .query()
                .filter(|old| !old.is_empty() && library != Library::Httpx);
            let query = match old {
                Some(old) if more.is_empty() => old.to_owned(),
                Some(old) => format!("{old}&{more}"),
                None => more,
            };
            url.set_query((!query.is_empty()).then_some(query.as_str()));
        }
        self
    }

    /// The same for a text such as `a=1&b=2`, whose values are safe for an address already.
    pub fn query_text(mut self, text: &str) -> Self {
        if let Ok(url) = &mut self.url {
            let old = url.query().filter(|old| !old.is_empty());
            let query = old.map_or_else(|| text.to_owned(), |old| format!("{old}&{text}"));
            url.set_query(Some(&query));
        }
        self
    }

    /// JSON with the spaces and the letters of the Python library.
    pub fn json(self, value: &impl Serialize) -> Self {
        let text = match self.client.library() {
            Library::Httpx => json_compact_line(value),
            Library::Aiohttp | Library::Websockets => json_dumps(value).map(Into::into),
        };
        match text {
            Ok(text) => self.typed("application/json", Body::Bytes(text.into())),
            Err(error) => {
                let error = self.client.error(ErrorKind::Other, error.to_string());
                self.fails(error)
            }
        }
    }

    /// The fields of a web form.
    pub fn form<'a>(self, pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let text = form_text(pairs);
        self.typed(
            "application/x-www-form-urlencoded",
            Body::Bytes(text.into()),
        )
    }

    /// A form with files.
    pub fn multipart(self, form: Form) -> Self {
        let kind = form.content_type();
        self.typed(&kind, Body::Form(Arc::new(form)))
    }

    /// Any body. `httpx` says nothing about its type, and `aiohttp` calls it `application/octet-stream`.
    pub fn body(mut self, body: Body) -> Self {
        self.body = body;
        self
    }

    /// The body, and its type if no header names one.
    pub fn typed(mut self, kind: &str, body: Body) -> Self {
        self.body = body;
        self.kind = self.client.value(kind).ok();
        self
    }

    pub fn timeouts(mut self, timeouts: Timeouts) -> Self {
        self.timeouts = timeouts;
        self
    }

    /// Follow redirects or not, whatever the client does.
    pub fn following(mut self, yes: bool) -> Self {
        self.redirects = if yes {
            most_redirects(self.client.library())
        } else {
            0
        };
        self
    }

    /// Another proxy than the one of the client.
    pub fn proxies(mut self, proxies: Proxies) -> Self {
        self.proxies = Some(proxies);
        self
    }

    /// Sends the request, and waits for the head of the answer.
    pub async fn send(self) -> Result<Reply, WebError> {
        let deadline = self
            .timeouts
            .total
            .filter(|limit| !limit.is_zero())
            .map(|limit| Instant::now() + limit);
        let client = self.client.clone();
        let work = Box::pin(self.follow(deadline));
        match deadline {
            None => work.await,
            Some(at) => timeout_at(at, work)
                .await
                .unwrap_or_else(|_| Err(client.error(ErrorKind::TotalTimeout, String::new()))),
        }
    }

    async fn follow(self, deadline: Option<Instant>) -> Result<Reply, WebError> {
        let library = self.client.library();
        let timeouts = self.timeouts;
        let last = self.steps(deadline).await?;
        Ok(Reply::new(library, last, &timeouts, deadline))
    }

    /// The answer after all redirects, for a caller that takes the connection.
    pub(super) async fn upgrade(self) -> Result<(hyper::Response<Incoming>, Lease), WebError> {
        let last = self.steps(None).await?;
        Ok((last.answer, last.lease))
    }

    async fn steps(self, deadline: Option<Instant>) -> Result<Last, WebError> {
        let Self {
            client,
            mut method,
            url,
            mut headers,
            mut body,
            mut kind,
            timeouts,
            redirects,
            proxies,
        } = self;
        let library = client.library();
        let mut url = url?;
        let options = client.options();
        let proxies = proxies.as_ref().unwrap_or(&options.proxies);
        for (name, value) in &options.headers {
            if !headers.contains_key(name) {
                headers.append(name, value.clone());
            }
        }
        if let Some(login) = login_of(&url).or_else(|| netrc(library, proxies, &url)) {
            let login = client.value(&login)?;
            headers.entry(header::AUTHORIZATION).or_insert(login);
        }
        let mut history = Vec::new();
        loop {
            let own = headers.clone();
            if let Some(kind) = &kind {
                headers.entry(header::CONTENT_TYPE).or_insert(kind.clone());
            }
            with_defaults(library, &method, &body, &mut headers);
            let ask = Ask {
                method: &method,
                url: &url,
                headers: &headers,
                body: &body,
                timeouts: &timeouts,
                proxies,
            };
            let (answer, lease) = client.once(&ask).await?;
            client.save_cookies(&url, answer.headers());
            let next = next_address(library, &url, &answer)?;
            if let (Some(next), Some(look)) = (&next, &options.on_redirect) {
                let redirect = Redirect {
                    status: answer.status(),
                    reason: reason(&answer),
                    headers: answer.headers().clone(),
                    url: url.clone(),
                    next: next.clone(),
                };
                look(redirect).await.map_err(|why| {
                    client
                        .error(ErrorKind::Blocked, why.to_string())
                        .because(why)
                })?;
            }
            let status = answer.status();
            let last = Last {
                url: url.clone(),
                method: method.clone(),
                answer,
                lease,
                history: Vec::new(),
            };
            let Some(next) = next.filter(|_| redirects > 0) else {
                return Ok(Last { history, ..last });
            };
            history.push((status, url.clone()));
            if history.len() >= redirects + usize::from(library == Library::Httpx) {
                return Err(client.too_many(redirects, &next));
            }
            // The rest of the redirect is not interesting, but the connection is.
            Reply::new(library, last, &timeouts, deadline).skip().await;
            let is_get = match status {
                StatusCode::SEE_OTHER => method != Method::HEAD,
                StatusCode::FOUND if library == Library::Httpx => method != Method::HEAD,
                StatusCode::FOUND | StatusCode::MOVED_PERMANENTLY => method == Method::POST,
                _ => false,
            };
            headers = own;
            if is_get && method != Method::GET {
                method = Method::GET;
                body = Body::None;
                headers.remove(header::CONTENT_LENGTH);
                headers.remove(header::TRANSFER_ENCODING);
                // `httpx` leaves the type of the old body in the request.
                kind = kind.filter(|_| library == Library::Httpx);
            }
            if !keeps_login(library, &url, &next) {
                headers.remove(header::AUTHORIZATION);
                headers.remove(header::PROXY_AUTHORIZATION);
                headers.remove(header::COOKIE);
            }
            if let Some(login) = login_of(&next) {
                headers.insert(header::AUTHORIZATION, client.value(&login)?);
            }
            url = next;
        }
    }
}

/// The last answer of a request, and how the client came to it.
pub(super) struct Last {
    pub(super) url: Url,
    pub(super) method: Method,
    pub(super) answer: hyper::Response<Incoming>,
    pub(super) lease: Lease,
    pub(super) history: Vec<(StatusCode, Url)>,
}

/// `urllib.parse.unquote`
pub fn unquote(text: &str) -> String {
    percent_decode_str(text).decode_utf8_lossy().into_owned()
}

/// The value of `Authorization` for a name and a password.
pub fn basic_login(user: &str, password: &str) -> String {
    format!("Basic {}", STANDARD.encode(format!("{user}:{password}")))
}

/// The headers that the library adds on its own.
fn with_defaults(library: Library, method: &Method, body: &Body, headers: &mut HeaderMap) {
    let is_httpx = library == Library::Httpx;
    let mut add = |name, value| {
        headers
            .entry(name)
            .or_insert(HeaderValue::from_static(value));
    };
    if library == Library::Websockets {
        return add(header::USER_AGENT, "Python/3.14 websockets/15.0.1");
    }
    add(header::ACCEPT, "*/*");
    add(
        header::ACCEPT_ENCODING,
        if is_httpx {
            "gzip, deflate, br"
        } else {
            "gzip, deflate, br, zstd"
        },
    );
    add(
        header::USER_AGENT,
        if is_httpx {
            "python-httpx/0.28.1"
        } else {
            "Python/3.14 aiohttp/3.14.5"
        },
    );
    if is_httpx {
        add(header::CONNECTION, "keep-alive");
    }
    let has_body = !matches!(
        method,
        &Method::GET | &Method::HEAD | &Method::OPTIONS | &Method::TRACE
    );
    match body {
        // `httpx` says nothing about the body of a DELETE.
        Body::None if has_body && !(is_httpx && method == Method::DELETE) => {
            add(header::CONTENT_LENGTH, "0");
            if !is_httpx && method != Method::DELETE {
                add(header::CONTENT_TYPE, "application/octet-stream");
            }
        }
        Body::Bytes(_) | Body::Stream(_) if !is_httpx => {
            add(header::CONTENT_TYPE, "application/octet-stream");
        }
        _ => {}
    }
}

/// Where a redirect leads. `None` is another answer.
fn next_address(
    library: Library,
    url: &Url,
    answer: &hyper::Response<Incoming>,
) -> Result<Option<Url>, WebError> {
    let is_socket = matches!(url.scheme(), "ws" | "wss");
    // `urllib` has the errors of Python too, and the caller follows its redirects.
    let is_urllib = library == Library::Websockets && !is_socket;
    if is_urllib || !matches!(answer.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
        return Ok(None);
    }
    let place = answer.headers().get(header::LOCATION);
    let place = place.or_else(|| {
        answer
            .headers()
            .get("uri")
            .filter(|_| library == Library::Aiohttp)
    });
    let Some(place) = place else { return Ok(None) };
    let place = String::from_utf8_lossy(place.as_bytes());
    let wrong = |kind, text: &str| WebError::new(library, kind, text);
    let mut next = url.join(&place).map_err(|error| {
        wrong(
            ErrorKind::Protocol,
            &format!("Invalid URL in location header: {error}."),
        )
    })?;
    if !(matches!(next.scheme(), "http" | "https")
        || is_socket && matches!(next.scheme(), "ws" | "wss"))
    {
        return Err(wrong(ErrorKind::Scheme, "The redirect is not for HTTP"));
    }
    if next.fragment().is_none() {
        next.set_fragment(url.fragment());
    }
    Ok(Some(next))
}

/// Another server must not get the login. `httpx` keeps it for the step from HTTP to HTTPS of the same host.
fn keeps_login(library: Library, from: &Url, to: &Url) -> bool {
    let is_upgrade = from.host() == to.host()
        && (from.scheme(), from.port_or_known_default()) == ("http", Some(80))
        && (to.scheme(), to.port_or_known_default()) == ("https", Some(443));
    from.origin() == to.origin() || (library == Library::Httpx && is_upgrade)
}

pub(super) fn read_url(library: Library, text: &str) -> Result<Url, WebError> {
    let wrong = || match library {
        Library::Httpx => {
            let scheme = text.split_once("://").map(|(scheme, _)| scheme);
            match scheme.filter(|scheme| !scheme.is_empty() && !matches!(*scheme, "http" | "https"))
            {
                Some(scheme) => (
                    ErrorKind::Scheme,
                    format!("Request URL has an unsupported protocol '{scheme}://'."),
                ),
                None if scheme.is_some_and(|scheme| !scheme.is_empty()) && !without_host(text) => {
                    (ErrorKind::Address, "Invalid URL".to_owned())
                }
                None => (
                    ErrorKind::Scheme,
                    "Request URL is missing an 'http://' or 'https://' protocol.".to_owned(),
                ),
            }
        }
        Library::Aiohttp | Library::Websockets => (ErrorKind::Address, "Invalid URL".to_owned()),
    };
    let error = |(kind, text)| WebError::new(library, kind, text);
    if without_host(text) {
        // `url` would take `http:///x` as the host `x`.
        return Err(error(wrong()));
    }
    let url = Url::parse(text.trim()).map_err(|cause| error(wrong()).because(cause))?;
    let is_known = match url.scheme() {
        "http" | "https" => true,
        "ws" | "wss" => library != Library::Httpx,
        _ => false,
    };
    if !is_known {
        let (_, text) = wrong();
        return Err(error((ErrorKind::Scheme, text)));
    }
    Ok(url)
}

fn without_host(text: &str) -> bool {
    let rest = text.split_once("://").map(|(_, rest)| rest);
    rest.is_none_or(|rest| rest.is_empty() || rest.starts_with(['/', '?', '#']))
}

pub(super) fn target_of(library: Library, url: &Url) -> Result<Target, WebError> {
    let wrong = || WebError::new(library, ErrorKind::Address, "Invalid URL");
    Ok(Target {
        is_tls: matches!(url.scheme(), "https" | "wss"),
        host: url.host_str().ok_or_else(wrong)?.to_owned(),
        port: url.port_or_known_default().ok_or_else(wrong)?,
        is_false: false,
    })
}

static FALSE_HOSTS: LazyLock<HashMap<String, Url>> = LazyLock::new(|| {
    let hosts = env::var("FERRMES_FALSE_HOSTS").unwrap_or_default();
    serde_json::from_str(&hosts).unwrap_or_default()
});

/// For the tests: `FERRMES_FALSE_HOSTS={"slack.com": "http://127.0.0.1:1234"}` sends what goes to a host to a false
/// server. A released ferrmes does not have this.
fn false_host(url: &Url) -> Option<Url> {
    if !cfg!(debug_assertions) {
        return None;
    }
    FALSE_HOSTS.get(url.host_str()?).cloned()
}

/// A false server can be in the private network.
pub fn is_false_host(host: &str) -> bool {
    cfg!(debug_assertions) && FALSE_HOSTS.contains_key(host)
}

/// The server without the rest of the address, because a token can be in it.
fn shown(target: &Target) -> String {
    let scheme = if target.is_tls { "https" } else { "http" };
    format!("{scheme}://{}:{}", target.host, target.port)
}

/// The words of the server for its status.
pub(super) fn reason<T>(answer: &hyper::Response<T>) -> String {
    match answer.extensions().get::<ReasonPhrase>() {
        Some(reason) => String::from_utf8_lossy(reason.as_bytes()).into_owned(),
        None => answer
            .status()
            .canonical_reason()
            .unwrap_or_default()
            .to_owned(),
    }
}

/// `http://user:password@host`
fn login_of(url: &Url) -> Option<String> {
    let decoded = |text| percent_decode_str(text).decode_utf8_lossy().into_owned();
    let (user, password) = (
        decoded(url.username()),
        decoded(url.password().unwrap_or_default()),
    );
    let has_login = !url.username().is_empty() || url.password().is_some();
    has_login.then(|| format!("Basic {}", STANDARD.encode(format!("{user}:{password}"))))
}

/// With `trust_env=True`, `aiohttp` looks for a login in `~/.netrc`.
fn netrc(library: Library, proxies: &Proxies, url: &Url) -> Option<String> {
    if library != Library::Aiohttp || !matches!(proxies, Proxies::Environment) {
        return None;
    }
    let path = var("NETRC").map(PathBuf::from);
    let path = path.or_else(|| Some(env::home_dir()?.join(".netrc")))?;
    let (user, password) = in_netrc(&fs::read_to_string(path).ok()?, url.host_str()?)?;
    Some(format!(
        "Basic {}",
        STANDARD.encode(format!("{user}:{password}"))
    ))
}

/// The login for this host, or the one of `default`.
fn in_netrc(text: &str, host: &str) -> Option<(String, String)> {
    let mut words = text.lines().flat_map(|line| {
        let words = line.split_whitespace();
        words.take_while(|word| !word.starts_with('#'))
    });
    let mut is_ours = false;
    let mut is_default = false;
    let mut found: [Option<(String, String)>; 2] = [None, None];
    while let Some(word) = words.next() {
        match word {
            "machine" => {
                is_ours = words.next() == Some(host);
                is_default = false;
            }
            "default" => (is_ours, is_default) = (false, true),
            "login" | "user" | "account" | "password" => {
                let value = words.next()?.trim_matches('"').to_owned();
                if is_ours || is_default {
                    let entry = found[usize::from(is_default)].get_or_insert_default();
                    match word {
                        "password" => entry.1 = value,
                        "account" => {}
                        _ => entry.0 = value,
                    }
                }
            }
            _ => {}
        }
    }
    let [ours, default] = found;
    ours.or(default)
}

/// `urllib.parse.urlencode`
const FORM: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'_')
    .remove(b'.')
    .remove(b'-')
    .remove(b'~')
    .remove(b' ');
/// The query of `yarl` keeps more letters.
const QUERY_OF_AIOHTTP: &AsciiSet = &FORM
    .remove(b'!')
    .remove(b'$')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')')
    .remove(b'*')
    .remove(b',')
    .remove(b'/')
    .remove(b':')
    .remove(b'?')
    .remove(b'@');

pub fn form_text<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    encoded(FORM, pairs)
}

fn pairs_text<'a>(library: Library, pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    encoded(
        if library == Library::Httpx {
            FORM
        } else {
            QUERY_OF_AIOHTTP
        },
        pairs,
    )
}

fn encoded<'a>(
    set: &'static AsciiSet,
    pairs: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> String {
    let one = |text| utf8_percent_encode(text, set).to_string().replace(' ', "+");
    let pairs = pairs
        .into_iter()
        .map(|(name, value)| format!("{}={}", one(name), one(value)));
    pairs.collect::<Vec<_>>().join("&")
}
