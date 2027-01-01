//! The relay uses urllib's redirects, proxy ordering and credential rules.
//! Hermes Agent v1.0.8, `hermes_cli/urllib_security.py` (MIT, see `hermes/relay_LICENSE`).

use std::{fmt::Write as _, net::IpAddr, time::Duration};

use encoding_rs::mem::encode_latin1_lossy;
use http_body_util::{BodyExt as _, Full};
use hyper::{
    Request as HttpRequest, Response,
    body::{Body as _, Bytes, Incoming},
    client::conn::http1,
    header::{
        ACCEPT, AUTHORIZATION, CONTENT_TYPE, HOST, HeaderMap, HeaderValue, LOCATION,
        PROXY_AUTHORIZATION, USER_AGENT,
    },
};
use hyper_util::rt::TokioIo;
use reqwest::Url;
use serde_json::Value;

use super::RelaySettings;
use crate::{
    httpx::{ErrorKind, HttpError, Progress, Timeouts, Tunnel, open_stream, proxy_authorization},
    python::{self, strip},
    url::SplitUrl,
};

const MEDIA_AGENT: &str = "ferrmes-Relay/1.0";
pub(super) const MEDIA_LIMIT: usize = 25 * 1024 * 1024;
const REDIRECT_LIMIT: usize = 10;

pub(super) fn wire_json(value: &Value) -> String {
    // json.dumps defaults to ensure_ascii=True and spaces after delimiters.
    let raw = value.to_string();
    let mut out = String::with_capacity(raw.len());
    let (mut quoted, mut escape) = (false, false);
    for ch in raw.chars() {
        if ch >= '\u{7f}' {
            for unit in ch.encode_utf16(&mut [0; 2]) {
                let _written = write!(out, "\\u{unit:04x}");
            }
            continue;
        }
        out.push(ch);
        if escape {
            escape = false;
        } else if ch == '\\' {
            escape = true;
        } else if ch == '"' {
            quoted = !quoted;
        } else if !quoted && matches!(ch, ':' | ',') {
            out.push(' ');
        }
    }
    out
}

pub(super) fn loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.to_canonical().is_loopback())
}

pub(super) fn require_tls(url: &str) -> Result<(), String> {
    let parsed = SplitUrl::new(url).map_err(|error| error.to_string())?;
    let host = parsed.host().unwrap_or_default();
    let scheme = parsed.scheme.as_str();
    if matches!(scheme, "wss" | "https")
        || (matches!(scheme, "ws" | "http") && loopback(&host) && !parsed.authority.contains('\\'))
    {
        return Ok(());
    }
    let scheme = if scheme.is_empty() {
        "(no scheme)"
    } else {
        scheme
    };
    Err(format!(
        "{scheme}://{host} must use https:// or wss:// (plaintext http:// and ws:// are accepted only for localhost)"
    ))
}

/// Translate a relay dial URL to the connector's media origin.
///
/// # Errors
/// Rejects plaintext connections outside loopback.
pub fn media_base(url: &str) -> Result<String, String> {
    let raw = strip(url).trim_end_matches('/');
    let raw = raw.strip_suffix("/relay").unwrap_or(raw);
    let base = if let Some(rest) = raw.strip_prefix("ws://") {
        format!("http://{rest}")
    } else if let Some(rest) = raw.strip_prefix("wss://") {
        format!("https://{rest}")
    } else {
        raw.to_owned()
    };
    require_tls(&base)?;
    Ok(base)
}

#[derive(Hash, PartialEq, Eq)]
pub(super) struct Origin {
    scheme: String,
    host: String,
    port: Option<u16>,
    direct: bool,
}

impl Origin {
    pub fn of(url: &SplitUrl) -> Option<Self> {
        let host = url.host()?;
        let default = match url.scheme.as_str() {
            "http" => 80,
            "https" => 443,
            _ => return None,
        };
        Some(Self {
            scheme: url.scheme.clone(),
            host: host.trim_end_matches('.').to_owned(),
            port: url.port().ok()?.or(Some(default)),
            direct: default == 80 && (host == "localhost." || loopback(&host)),
        })
    }
}

/// Keep the supplied authority until the TLS and bearer-scope checks have
/// run. The URL parser normalizes numeric hostnames before exposing them.
pub(super) fn redirect_url(
    base: &Url,
    location: &str,
    authority: Option<&str>,
) -> Result<String, String> {
    let joined = base.join(location).map_err(|e| e.to_string())?;
    Ok(if location.starts_with("//") {
        format!("{}:{location}", base.scheme())
    } else if location.contains("://") && Url::parse(location).is_ok() {
        location.to_owned()
    } else if let Some(authority) = authority {
        let suffix = joined.query().map_or_else(String::new, |q| format!("?{q}"));
        format!("{}://{authority}{}{suffix}", joined.scheme(), joined.path())
    } else {
        joined.to_string()
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Route {
    Connector,
    WebSocket,
    AuthenticatedWebSocket,
    Identity,
}

impl RelaySettings {
    fn proxy_env(&self, scheme: &str) -> Option<String> {
        self.variable(&format!("{scheme}_proxy"))
            .or_else(|| {
                if scheme == "http" && self.variable("REQUEST_METHOD").is_some() {
                    return None;
                }
                self.variable(&format!("{}_PROXY", scheme.to_ascii_uppercase()))
            })
            .filter(|s| !s.is_empty())
    }

    pub(super) fn proxy(&self, url: &Url, route: Route) -> Option<String> {
        let host = url.host_str()?.trim_matches(['[', ']']);
        let secure = url.scheme() == "https";
        let direct = match route {
            Route::AuthenticatedWebSocket => !secure,
            Route::Connector => host == "localhost." || loopback(host),
            Route::Identity | Route::WebSocket => false,
        };
        if direct {
            return None;
        }
        if let Some(no) = self.proxy_env("no") {
            let target = format!("{host}:{}", url.port_or_known_default()?);
            if no == "*"
                || no.split(',').any(|entry| {
                    let entry = strip(entry).trim_start_matches('.').to_ascii_lowercase();
                    !entry.is_empty()
                        && [host, &target].iter().any(|s| {
                            s.strip_suffix(&entry)
                                .is_some_and(|prefix| prefix.is_empty() || prefix.ends_with('.'))
                        })
                })
            {
                return None;
            }
        }
        let schemes: &[&str] = match route {
            Route::WebSocket | Route::AuthenticatedWebSocket if secure => {
                &["wss", "socks", "https"]
            }
            Route::WebSocket | Route::AuthenticatedWebSocket => &["ws", "socks", "https", "http"],
            _ if secure => &["https"],
            _ => &["http"],
        };
        schemes.iter().find_map(|scheme| {
            let value = self.proxy_env(scheme)?;
            if *scheme == "socks"
                && let Some(rest) = value.strip_prefix("http://")
            {
                return Some(format!("socks5h://{rest}"));
            }
            Some(value)
        })
    }

    /// One HTTP/1 exchange. Polling the driver here keeps a cancelled
    /// request from leaving a proxy connection or an upload running.
    /// `limit` counts for each wait on the connection, as in urllib.
    pub(super) async fn exchange<T>(
        &self,
        url: &Url,
        route: Route,
        limit: Duration,
        mut request: HttpRequest<Full<Bytes>>,
        receive: impl AsyncFnOnce(Response<Incoming>) -> T,
    ) -> Result<T, HttpError> {
        let local = |reason: String| HttpError::new(ErrorKind::LocalProtocolError, reason);
        let style = match route {
            Route::WebSocket | Route::AuthenticatedWebSocket => {
                Tunnel::WebSocket(super::socket::AGENT)
            }
            Route::Connector | Route::Identity => Tunnel::Urllib,
        };
        let proxy = self
            .proxy(url, route)
            .map(|address| {
                if address.contains("://") {
                    Url::parse(&address)
                } else {
                    Url::parse(&format!("http://{address}"))
                }
            })
            .transpose()
            .map_err(|error| local(error.to_string()))?;
        #[cfg(test)]
        if !proxy
            .as_ref()
            .unwrap_or(url)
            .host_str()
            .is_some_and(loopback)
        {
            return Err(local("test relay is restricted to loopback".into()));
        }

        let authority = request
            .uri()
            .authority()
            .and_then(|authority| authority.as_str().rsplit('@').next())
            .ok_or_else(|| local("missing host".into()))?;
        let host = HeaderValue::from_str(authority).map_err(|e| local(e.to_string()))?;
        request.headers_mut().entry(HOST).or_insert(host);
        if let Some(proxy) = proxy.as_ref()
            && matches!(style, Tunnel::Urllib)
            && url.scheme() == "http"
            && matches!(proxy.scheme(), "http" | "https")
        {
            if let Some(auth) = proxy_authorization(proxy) {
                request.headers_mut().insert(PROXY_AUTHORIZATION, auth);
            }
        } else {
            *request.uri_mut() = request
                .uri()
                .path_and_query()
                .ok_or_else(|| local("missing path".into()))?
                .clone()
                .into();
        }
        let stream = open_stream(url, proxy.as_ref(), limit, style)
            .await
            .map_err(|error| local(named(error.text, "timed out")))?;
        let (progress, stream) = Progress::new(stream);
        let (mut sender, driver) = http1::handshake(TokioIo::new(stream))
            .await
            .map_err(|e| local(e.to_string()))?;
        let work = async move {
            let sent = sender.send_request(request).await;
            let response = sent.map_err(|error| unanswered(&error))?;
            Ok(receive(response).await)
        };
        let exchange = async move {
            tokio::pin!(work);
            tokio::select! {
                result = &mut work => result,
                closed = driver.with_upgrades() => {
                    closed.map_err(|error| unanswered(&error))?;
                    work.await
                }
            }
        };
        let done = progress.limit(Timeouts::all(limit), None, exchange).await;
        done.map_err(|mut error| {
            error.text = named(
                error.text,
                match (url.scheme(), error.kind) {
                    ("https", ErrorKind::ReadTimeout) => "The read operation timed out",
                    ("https", ErrorKind::WriteTimeout) => "The write operation timed out",
                    _ => "timed out",
                },
            );
            error
        })
    }
}

/// An error of the connection is nameless when a limit of time ended the wait.
fn named(text: String, otherwise: &str) -> String {
    if text.is_empty() {
        otherwise.to_owned()
    } else {
        text
    }
}

/// What Python says when a request gets no answer.
fn unanswered(error: &hyper::Error) -> HttpError {
    let causes = std::iter::successors(std::error::Error::source(error), |cause| cause.source());
    let number = causes
        .filter_map(|cause| cause.downcast_ref::<std::io::Error>())
        .find_map(std::io::Error::raw_os_error);
    if let Some(number) = number {
        let kind = if number == rustix::io::Errno::PIPE.raw_os_error() {
            ErrorKind::WriteError
        } else {
            ErrorKind::ReadError
        };
        let reason = python::os_error_text(number);
        return HttpError::new(kind, format!("[Errno {number}] {reason}"));
    }
    let text = if error.is_incomplete_message() || error.is_closed() || error.is_canceled() {
        "Remote end closed connection without response".to_owned()
    } else {
        error.to_string()
    };
    HttpError::new(ErrorKind::RemoteProtocolError, text)
}

pub(super) fn authorize(headers: &mut HeaderMap, token: &str) -> Result<(), String> {
    let mut value = HeaderValue::from_str(&format!("Bearer {token}")).map_err(|e| e.to_string())?;
    value.set_sensitive(true);
    headers.insert(AUTHORIZATION, value);
    Ok(())
}

pub(super) enum Body<'a> {
    Get,
    Form(String),
    Json(&'a Value),
    Upload {
        data: Bytes,
        name: &'a str,
        mime: &'a str,
    },
}

impl Body<'_> {
    fn build(self, url: &Url) -> Result<HttpRequest<Full<Bytes>>, String> {
        let post = || HttpRequest::post(url.as_str());
        let (request, data) = match self {
            Body::Get => (HttpRequest::get(url.as_str()), Bytes::new()),
            Body::Form(form) => (
                post().header(CONTENT_TYPE, "application/x-www-form-urlencoded"),
                form.into(),
            ),
            Body::Json(value) => (
                post().header(CONTENT_TYPE, "application/json"),
                wire_json(value).into(),
            ),
            Body::Upload { data, name, mime } => (
                post()
                    .header(CONTENT_TYPE, mime)
                    .header("X-Media-Filename", &*encode_latin1_lossy(name)),
                data,
            ),
        };
        request.body(Full::new(data)).map_err(|e| e.to_string())
    }
}

pub(super) enum Api {
    Identity,
    Provision,
    Link,
    Media,
}

impl Api {
    fn timeout(&self) -> Duration {
        Duration::from_secs(match self {
            Self::Identity | Self::Provision => 15,
            Self::Link => 10,
            Self::Media => 30,
        })
    }
}

pub(super) struct Request<'a> {
    pub url: &'a str,
    pub bearer: Option<&'a str>,
    pub body: Body<'a>,
    pub api: Api,
}

/// A URL parser can normalize a dotted numeric host to a loopback literal.
/// Retain the original HTTP authority when determining the proxy and auth scope.
struct Target {
    url: Url,
    scope: Origin,
    authority: Option<String>,
}

impl Target {
    fn new(raw: &str) -> Result<Self, String> {
        let url = Url::parse(raw).map_err(|e| e.to_string())?;
        let parsed = SplitUrl::new(raw).map_err(|e| e.to_string())?;
        let scope = Origin::of(&parsed).ok_or("unsupported HTTP address")?;
        let canonical = SplitUrl::new(url.as_str()).map_err(|e| e.to_string())?;
        if parsed.authority.contains('\\') {
            return Err("invalid HTTP authority".into());
        }
        let authority = (parsed.authority != canonical.authority
            && !parsed.authority.contains('@')
            && parsed.authority.is_ascii())
        .then_some(parsed.authority);
        Ok(Self {
            url,
            scope,
            authority,
        })
    }

    fn route(&self, route: Route) -> Route {
        if route == Route::Connector && self.scope.scheme == "http" && !self.scope.direct {
            Route::Identity
        } else {
            route
        }
    }

    fn redirect(&self, location: &str, strict: bool) -> Result<Self, String> {
        let raw = redirect_url(&self.url, location, self.authority.as_deref())?;
        let next = Self::new(&raw)?;
        if strict {
            require_tls(&raw).map_err(|message| format!("redirect refused: {message}"))?;
            if self.url.scheme() == "https" && next.url.scheme() != "https" {
                return Err(format!(
                    "redirect refused: http://{} leaves https://",
                    next.url.host_str().unwrap_or_default()
                ));
            }
        }
        Ok(next)
    }
}

impl Request<'_> {
    pub async fn send(self, settings: &RelaySettings) -> Result<Reply, String> {
        let route = if matches!(self.api, Api::Identity) {
            Route::Identity
        } else {
            Route::Connector
        };
        let strict =
            matches!(self.api, Api::Provision | Api::Link) && matches!(self.body, Body::Json(_));
        let media = matches!(self.api, Api::Media);
        let mut post = !matches!(self.body, Body::Get);
        // urllib callers that inspect URLError.reason omit the enclosing
        // "urlopen error" from the diagnostic, even after a redirect.
        let reason_only = matches!(self.api, Api::Provision) || (media && post);
        let mut data = Some(self.body);
        let mut bearer = self.bearer;
        let mut target = Target::new(self.url)?;
        if strict {
            require_tls(self.url)?;
        }
        let mut visited = std::collections::HashMap::new();
        loop {
            let mut request = data.take().unwrap_or(Body::Get).build(&target.url)?;
            let headers = request.headers_mut();
            if let Some(host) = &target.authority {
                headers.insert(
                    HOST,
                    HeaderValue::from_str(host).map_err(|e| e.to_string())?,
                );
            }
            if media {
                headers.insert(USER_AGENT, HeaderValue::from_static(MEDIA_AGENT));
            } else {
                headers.insert(USER_AGENT, HeaderValue::from_static("Python-urllib/3.14"));
                headers.insert(
                    ACCEPT,
                    HeaderValue::from_static(if route == Route::Identity && !post {
                        "application/json, text/plain"
                    } else {
                        "application/json"
                    }),
                );
            }
            if let Some(token) = bearer {
                authorize(headers, token)?;
            }
            let exchange = settings.exchange(
                &target.url,
                target.route(route),
                self.api.timeout(),
                request,
                async |response| Reply::read(response, media && !post).await,
            );
            // Keep the HTTP driver out of the state of every inbound frame.
            let reply = Box::pin(exchange).await.map_err(|error| {
                // urllib gives an error of its own only to what fails before the answer.
                let is_late = matches!(
                    error.kind,
                    ErrorKind::ReadTimeout | ErrorKind::ReadError | ErrorKind::RemoteProtocolError
                );
                if reason_only || is_late {
                    error.text
                } else {
                    format!("<urlopen error {}>", error.text)
                }
            })??;
            let code = reply.status;
            let location = reply
                .headers
                .get(LOCATION)
                .and_then(|value| value.to_str().ok());
            let Some(location) = location
                .filter(|_| matches!(code, 301..=303) || (!post && matches!(code, 307 | 308)))
            else {
                return Ok(reply);
            };
            let next = target.redirect(location, strict)?;
            if visited.len() >= REDIRECT_LIMIT {
                return Ok(reply);
            }
            let repeats = visited.entry(next.url.clone()).or_insert(0);
            if *repeats >= 4 {
                return Ok(reply);
            }
            *repeats += 1;
            if target.scope != next.scope {
                bearer = None;
            }
            post = false;
            target = next;
        }
    }
}

pub(super) struct Reply {
    pub status: u16,
    pub headers: HeaderMap,
    pub data: Vec<u8>,
}

impl Reply {
    async fn read(mut response: Response<Incoming>, download: bool) -> Result<Self, String> {
        let status = response.status().as_u16();
        let success = response.status().is_success();
        let declared = response.body().size_hint().exact();
        if download && success && declared.is_some_and(|size| size > MEDIA_LIMIT as u64) {
            return Err("relay media download too large".into());
        }
        let mut data = Vec::new();
        let limit = if success {
            if download {
                MEDIA_LIMIT + 1
            } else {
                usize::MAX
            }
        } else {
            4096
        };
        while data.len() < limit {
            match response.body_mut().frame().await {
                Some(Ok(frame)) => {
                    let Ok(chunk) = frame.into_data() else {
                        continue;
                    };
                    data.extend_from_slice(&chunk[..chunk.len().min(limit - data.len())]);
                }
                None => break,
                Some(Err(_)) if download && success && declared.is_some() => break,
                Some(Err(error)) if success => return Err(error.to_string()),
                Some(Err(_)) => {
                    data.clear();
                    break;
                }
            }
        }
        if download && success && declared.is_some_and(|n| n != data.len() as u64) {
            return Err("relay media download incomplete".into());
        }
        if download && success && data.len() > MEDIA_LIMIT {
            data.clear();
        }
        Ok(Self {
            status,
            headers: std::mem::take(response.headers_mut()),
            data,
        })
    }

    pub fn success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn header(&self, key: &str) -> Option<&str> {
        self.headers
            .get(key)
            .and_then(|h| h.to_str().ok())
            .filter(|s| !s.is_empty())
    }

    pub fn json(&self) -> Result<Value, String> {
        crate::web_client::json::parse(
            std::str::from_utf8(&self.data).map_err(|error| error.to_string())?,
        )
    }
}
