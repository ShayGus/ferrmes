//! The HTTP/1.1 client used where Hermes calls httpx 0.28.1.
//!
//! Its four timeouts, request encoding, proxy rules and errors differ from
//! the aiohttp client used for SMS. It leaves redirects to its caller.

mod connect;
mod decode;
mod error;
mod payload;
mod pool;
mod progress;
mod proxy;
mod response;
#[cfg(test)]
pub(crate) mod tests;

use std::{net::IpAddr, sync::Arc, time::Duration};

use http_body_util::Full;
use hyper::{Request, body::Bytes};
use reqwest::{
    Method, Url,
    cookie::{CookieStore as _, Jar},
    header::{
        ACCEPT, ACCEPT_ENCODING, AUTHORIZATION, COOKIE, HOST, HeaderMap, HeaderValue,
        PROXY_AUTHORIZATION, SET_COOKIE, USER_AGENT,
    },
};
use tokio::{sync::Semaphore, time::timeout};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

use crate::{Proxies, python, url::SplitUrl};
pub(crate) use connect::Tunnel;
use decode::Receive;
pub(crate) use decode::SizeLimit;
pub(crate) use error::{ErrorKind, HttpError};
pub(crate) use payload::{Body, Field};
use pool::{Connection, Pool};
pub(crate) use progress::{Progress, Stream};
pub(crate) use proxy::authorization as proxy_authorization;
pub(crate) use response::Response;

/// Share DNS, proxy negotiation and TLS with the webhook CLI and Relay.
/// Each client retains its own CONNECT and response rules.
pub(crate) async fn open_stream(
    url: &Url,
    proxy: Option<&Url>,
    limit: Duration,
    style: Tunnel,
) -> Result<Stream, HttpError> {
    connect::open(
        url,
        proxy,
        &ClientOptions::default(),
        Timeouts::all(limit),
        style,
    )
    .await
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Timeouts {
    pub(crate) connect: Duration,
    pub(crate) read: Duration,
    pub(crate) write: Duration,
    pub(crate) pool: Duration,
}

impl Timeouts {
    pub(crate) fn all(limit: Duration) -> Self {
        Self {
            connect: limit,
            read: limit,
            write: limit,
            pool: limit,
        }
    }
}
impl Default for Timeouts {
    fn default() -> Self {
        Self::all(Duration::from_secs(5))
    }
}

#[derive(Clone)]
pub(crate) struct ClientOptions {
    pub(crate) timeouts: Timeouts,
    pub(crate) max_connections: usize,
    pub(crate) max_idle: usize,
    pub(crate) keep_alive: Duration,
    pub(crate) tcp_keepalive: bool,
    pub(crate) proxies: Option<Proxies>,
    pub(crate) proxy: Option<String>,
    pub(crate) resolve: Option<(String, IpAddr)>,
    pub(crate) classic_key_exchange: bool,
    pub(crate) url_policy: Option<crate::UrlPolicy>,
}
impl Default for ClientOptions {
    fn default() -> Self {
        Self {
            timeouts: Timeouts::default(),
            max_connections: 100,
            max_idle: 20,
            keep_alive: Duration::from_secs(5),
            tcp_keepalive: false,
            proxies: None,
            proxy: None,
            resolve: None,
            classic_key_exchange: false,
            url_policy: None,
        }
    }
}

/// How many idle connections a client of a chat app keeps, and for how long (`platform_httpx_limits`).
pub(crate) fn platform_limits(variable: impl Fn(&str) -> Option<String>) -> (usize, Duration) {
    let max_idle = variable("HERMES_GATEWAY_HTTPX_MAX_KEEPALIVE")
        .and_then(|s| python::parse_int(&s).ok()?.parse().ok());
    let keep_alive = variable("HERMES_GATEWAY_HTTPX_KEEPALIVE_EXPIRY")
        .and_then(|s| python::float(&s))
        .filter(|v| v.is_finite() && *v > 0.)
        .map(|seconds| Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX));
    (
        max_idle.unwrap_or(10),
        keep_alive.unwrap_or(Duration::from_secs(2)),
    )
}

struct Client {
    options: ClientOptions,
    routes: proxy::Routes,
    cookies: Jar,
    slots: Semaphore,
    pool: Pool,
    active: TaskTracker,
    drivers: TaskTracker,
    closed: CancellationToken,
}
#[derive(Clone)]
pub(crate) struct HttpClient(Arc<Client>);

impl HttpClient {
    pub(crate) fn new(mut options: ClientOptions) -> Result<Self, HttpError> {
        let routes = proxy::Routes::new(options.proxies.take(), options.proxy.take().as_deref())?;
        let count = options.max_connections.min(Semaphore::MAX_PERMITS);
        let pool = Pool::new(options.max_idle.min(count), options.keep_alive);
        Ok(Self(Arc::new(Client {
            options,
            routes,
            pool,
            cookies: Jar::default(),
            slots: Semaphore::new(count),
            active: TaskTracker::new(),
            drivers: TaskTracker::new(),
            closed: CancellationToken::new(),
        })))
    }

    pub(crate) async fn close(&self) {
        let client = &self.0;
        client.closed.cancel();
        client.slots.close();
        client.active.close();
        client.active.wait().await;
        client.pool.clear();
        client.drivers.close();
        client.drivers.wait().await;
    }

    pub(crate) async fn request_limited(
        &self,
        method: Method,
        url: &str,
        headers: HeaderMap,
        body: Body,
        timeouts: Option<Timeouts>,
        limit: Option<SizeLimit>,
    ) -> Result<Response, HttpError> {
        self.request(
            method,
            url,
            headers,
            body,
            timeouts,
            Receive::Buffered(limit),
        )
        .await
    }

    /// The A2A callback is complete when the response headers arrive. Never
    /// consume, buffer or reuse a connection with an unread callback body.
    pub(crate) async fn post_callback(
        &self,
        url: &str,
        headers: HeaderMap,
        body: Vec<u8>,
    ) -> Result<u16, HttpError> {
        self.request(
            Method::POST,
            url,
            headers,
            Body::Json(body),
            None,
            Receive::Headers,
        )
        .await
        .map(|answer| answer.status)
    }

    /// A streaming download follows the headers before reading any bytes.
    /// Rejected and redirected responses can have arbitrarily long bodies.
    pub(crate) async fn download(
        &self,
        url: &str,
        headers: HeaderMap,
        limit: Option<SizeLimit>,
    ) -> Result<Response, HttpError> {
        self.request(
            Method::GET,
            url,
            headers,
            Body::Empty,
            None,
            Receive::Media(limit),
        )
        .await
    }

    pub(crate) async fn raw_download(
        &self,
        url: &str,
        headers: HeaderMap,
        limit: u64,
    ) -> Result<Response, HttpError> {
        self.request(
            Method::GET,
            url,
            headers,
            Body::Empty,
            None,
            Receive::Raw(limit),
        )
        .await
    }

    async fn request(
        &self,
        method: Method,
        url: &str,
        headers: HeaderMap,
        body: Body,
        timeouts: Option<Timeouts>,
        receive: Receive,
    ) -> Result<Response, HttpError> {
        let client = &self.0;
        let _active = client.active.token();
        let limits = timeouts.unwrap_or(client.options.timeouts);
        tokio::select! {
            biased;
            ()=client.closed.cancelled()=>Err(HttpError::closed()),
            result=client.run(method,url,headers,body,limits,receive)=>result,
        }
    }
}
impl Client {
    async fn run(
        &self,
        method: Method,
        url: &str,
        headers: HeaderMap,
        body: Body,
        limits: Timeouts,
        receive: Receive,
    ) -> Result<Response, HttpError> {
        let url = web_url(url)?;
        let route = self.routes.for_url(&url);
        let request = prepare(method, &url, headers, body, route, &self.cookies).await?;
        let _slot = timeout(limits.pool, self.slots.acquire())
            .await
            .map_err(|_| HttpError::timeout(ErrorKind::PoolTimeout))?
            .map_err(|_| HttpError::closed())?;
        let origin = url.origin().ascii_serialization();
        let mut connection = if let Some(ready) =
            self.pool.take(&origin, self.slots.available_permits())
        {
            ready
        } else {
            let stream = connect::open(&url, route, &self.options, limits, Tunnel::Httpx).await?;
            Connection::new(stream, &self.drivers).await?
        };
        let response = connection.send(request, limits, receive).await?;
        self.cookies
            .set_cookies(&mut response.headers.get_all(SET_COOKIE).iter(), &url);
        if receive.read_body(response.status) {
            self.pool.put(origin, connection);
        }
        Ok(response)
    }
}

fn web_url(address: &str) -> Result<Url, HttpError> {
    let parts = SplitUrl::new(address).map_err(HttpError::invalid)?;
    match parts.scheme.as_str() {
        "http" | "https" => {}
        "" => {
            return Err(HttpError::new(
                ErrorKind::UnsupportedProtocol,
                "Request URL is missing an 'http://' or 'https://' protocol.",
            ));
        }
        scheme => {
            return Err(HttpError::new(
                ErrorKind::UnsupportedProtocol,
                format!("Request URL has an unsupported protocol '{scheme}://'."),
            ));
        }
    }
    let mut url = Url::parse(address).map_err(HttpError::invalid)?;
    url.set_fragment(None);
    Ok(url)
}

async fn prepare(
    method: Method,
    url: &Url,
    mut headers: HeaderMap,
    body: Body,
    route: Option<&Url>,
    jar: &Jar,
) -> Result<Request<Full<Bytes>>, HttpError> {
    let host = url.host_str().unwrap_or_default();
    let authority = url
        .port()
        .map_or_else(|| host.to_owned(), |port| format!("{host}:{port}"));
    let mut path = url.path().to_owned();
    if let Some(query) = url.query() {
        path.push('?');
        path.push_str(query);
    }
    if connect::is_forward(url, route) {
        if let Some(auth) = route.and_then(proxy_authorization) {
            headers.entry(PROXY_AUTHORIZATION).or_insert(auth);
        }
        path = format!("{}://{authority}{path}", url.scheme());
    }
    if let Some(auth) = proxy_authorization(url) {
        headers.entry(AUTHORIZATION).or_insert(auth);
    }
    if let Some(cookies) = jar.cookies(url) {
        headers.entry(COOKIE).or_insert(cookies);
    }
    headers
        .entry(HOST)
        .or_insert(HeaderValue::from_str(&authority).map_err(HttpError::local)?);
    headers
        .entry(ACCEPT)
        .or_insert(HeaderValue::from_static("*/*"));
    headers
        .entry(ACCEPT_ENCODING)
        .or_insert(HeaderValue::from_static("gzip, deflate, br"));
    headers
        .entry(USER_AGENT)
        .or_insert(HeaderValue::from_static("python-httpx/0.28.1"));
    let bytes = body
        .encode(
            &mut headers,
            matches!(method, Method::POST | Method::PUT | Method::PATCH),
        )
        .await?;
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .body(Full::new(Bytes::from(bytes)))
        .map_err(HttpError::local)?;
    *request.headers_mut() = headers;
    Ok(request)
}
