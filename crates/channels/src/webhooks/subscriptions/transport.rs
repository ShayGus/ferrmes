//! The webhook commands use Python urllib. Reuse the channel socket and
//! TLS implementation while keeping urllib's proxy and redirect rules.

mod ftp;

use super::config::Proxies;
use crate::{
    httpx::{Tunnel, open_stream, proxy_authorization},
    python::{os_error, utf8_error},
};
use axum::{
    body::Body,
    http::{
        HeaderMap, HeaderValue, Method, Request, StatusCode,
        header::{CONTENT_LENGTH, CONTENT_TYPE, HOST, PROXY_AUTHORIZATION},
    },
};
use http_body_util::BodyExt as _;
use hyper_util::rt::TokioIo;
use reqwest::Url;
use std::{collections::HashMap, error::Error, io, time::Duration};
use tokio_io_timeout::TimeoutStream;

const LIMIT: Duration = Duration::from_secs(10);

fn transport(error: &(dyn Error + 'static)) -> String {
    let mut source = Some(error);
    while let Some(cause) = source {
        if cause
            .downcast_ref::<io::Error>()
            .is_some_and(|e| e.kind() == io::ErrorKind::TimedOut)
        {
            return "timed out".into();
        }
        if let Some(number) = cause
            .downcast_ref::<io::Error>()
            .and_then(io::Error::raw_os_error)
        {
            return format!("<urlopen error {}>", os_error(number));
        }
        source = cause.source();
    }
    format!("<urlopen error {error}>")
}

fn through(proxies: &Proxies, url: &Url, authority: &str) -> Result<Option<Url>, String> {
    let raw = match url.scheme() {
        "ftp" => &proxies.ftp,
        "https" => &proxies.web.https,
        _ => &proxies.web.http,
    };
    let Some(raw) = raw else { return Ok(None) };
    // urllib checks host:port as well as the host alone.
    if proxies.web.is_direct(url)
        || proxies.web.no.as_deref().is_some_and(|names| {
            let authority = authority.to_lowercase();
            names
                .split(',')
                .map(|s| s.trim().trim_start_matches('.').to_lowercase())
                .any(|name| {
                    !name.is_empty()
                        && authority
                            .strip_suffix(&name)
                            .is_some_and(|prefix| prefix.is_empty() || prefix.ends_with('.'))
                })
        })
    {
        return Ok(None);
    }
    let parsed = if raw.contains("://") {
        Url::parse(raw)
    } else {
        Url::parse(&format!("{}://{raw}", url.scheme()))
    };
    let mut proxy = parsed.map_err(|e| e.to_string())?;
    if !(matches!(proxy.scheme(), "http" | "https")
        || (url.scheme() == "ftp" && proxy.scheme() == "ftp"))
    {
        return Err(format!(
            "<urlopen error unknown url type: {}>",
            proxy.scheme()
        ));
    }
    if proxy.username().is_empty() || proxy.password().is_none_or(str::is_empty) {
        proxy.set_password(None).map_err(|()| "invalid proxy")?;
        proxy.set_username("").map_err(|()| "invalid proxy")?;
    }
    Ok(Some(proxy))
}

struct Reply {
    status: StatusCode,
    reason: String,
    location: Option<String>,
    body: Vec<u8>,
}

async fn exchange(
    mut request: Request<Body>,
    url: &Url,
    proxy: Option<&Url>,
) -> Result<Reply, String> {
    let authority = request
        .uri()
        .authority()
        .ok_or("no host given")?
        .as_str()
        .to_owned();
    let socket = open_stream(url, proxy, LIMIT, Tunnel::Urllib)
        .await
        .map_err(|e| transport(&e))?;
    request.headers_mut().insert(
        HOST,
        HeaderValue::from_str(&authority).map_err(|e| e.to_string())?,
    );
    if url.scheme() != "https"
        && let Some(route) = proxy
    {
        if let Some(auth) = proxy_authorization(route) {
            request.headers_mut().insert(PROXY_AUTHORIZATION, auth);
        }
    } else {
        *request.uri_mut() = request
            .uri()
            .path_and_query()
            .ok_or("missing path")?
            .clone()
            .into();
    }
    let mut socket = TimeoutStream::new(socket);
    socket.set_read_timeout(Some(LIMIT));
    socket.set_write_timeout(Some(LIMIT));
    let socket = Box::pin(socket);
    let (mut sender, driver) = hyper::client::conn::http1::handshake(TokioIo::new(socket))
        .await
        .map_err(|e| transport(&e))?;
    let work = async {
        let response = sender
            .send_request(request)
            .await
            .map_err(|e| transport(&e))?;
        let status = response.status();
        let reason = response
            .extensions()
            .get::<hyper::ext::ReasonPhrase>()
            .and_then(|r| std::str::from_utf8(r.as_bytes()).ok())
            .or_else(|| status.canonical_reason())
            .unwrap_or("Unknown Status")
            .to_owned();
        let location = response
            .headers()
            .get("location")
            .or_else(|| response.headers().get("uri"))
            .map(|v| v.as_bytes().iter().copied().map(char::from).collect());
        let body = response
            .into_body()
            .collect()
            .await
            .map_err(|e| transport(&e))?
            .to_bytes()
            .to_vec();
        Ok::<_, String>(Reply {
            status,
            reason,
            location,
            body,
        })
    };
    let (answer, ()) = tokio::try_join!(work, async { driver.await.map_err(|e| transport(&e)) })?;
    Ok(answer)
}

fn redirect(
    reply: &Reply,
    post: bool,
    url: &Url,
    headers: &HeaderMap,
    visits: &mut HashMap<String, usize>,
) -> Result<Request<Body>, String> {
    let code = reply.status.as_u16();
    let reason = &reply.reason;
    let message = format!("HTTP Error {code}: {reason}");
    let Some(location) = reply
        .location
        .as_deref()
        .filter(|_| matches!(code, 301 | 302 | 303 | 307 | 308))
    else {
        return Err(message);
    };
    let mut next = url.join(location).map_err(|e| e.to_string())?;
    if !matches!(next.scheme(), "http" | "https" | "ftp") {
        return Err(format!(
            "{message} - Redirection to url '{location}' is not allowed"
        ));
    }
    if post && matches!(code, 307 | 308) {
        return Err(message);
    }
    if visits.len() >= 10 || visits.get(next.as_str()).is_some_and(|count| *count >= 4) {
        return Err(format!(
            "HTTP Error {code}: The HTTP server returned a redirect error that would lead to an infinite loop.\nThe last 30x error message was:\n{reason}"
        ));
    }
    *visits.entry(next.to_string()).or_default() += 1;
    next.set_fragment(None);
    let target = if next.scheme() == "ftp" {
        ftp::location(location, &next)
    } else {
        next.into()
    };
    let mut request = Request::get(target)
        .body(Body::empty())
        .map_err(|e| e.to_string())?;
    request.headers_mut().clone_from(headers);
    Ok(request)
}

pub(super) async fn send(
    mut request: Request<Body>,
    proxies: &Proxies,
) -> Result<(Option<u16>, String), String> {
    let mut visits = HashMap::new();
    let mut headers = request.headers().clone();
    headers.remove(CONTENT_LENGTH);
    headers.remove(CONTENT_TYPE);
    loop {
        let post = request.method() == Method::POST;
        let url = Url::parse(&request.uri().to_string()).map_err(|e| e.to_string())?;
        let authority = request.uri().authority().ok_or("no host given")?.as_str();
        let proxy = through(proxies, &url, authority)?;
        if url.scheme() == "ftp" && proxy.as_ref().is_none_or(|route| route.scheme() == "ftp") {
            let body = ftp::fetch(&url, request.uri(), proxy.as_ref()).await?;
            return Ok((None, body));
        }
        let reply = exchange(request, &url, proxy.as_ref()).await?;
        if reply.status.is_success() {
            let body = String::from_utf8(reply.body)
                .map_err(|e| utf8_error(e.as_bytes(), e.utf8_error()))?;
            return Ok((Some(reply.status.as_u16()), body));
        }
        request = redirect(&reply, post, &url, &headers, &mut visits)?;
    }
}

#[tokio::test]
async fn hermes_http_timeout_resets_on_body_progress() {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
    let request = Request::get(url.as_str())
        .header("connection", "close")
        .body(Body::empty())
        .unwrap();
    let server = async {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = [0; 4096];
        let _read = socket.read(&mut request).await.unwrap();
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\na")
            .await
            .unwrap();
        for byte in b"bc" {
            tokio::time::sleep(Duration::from_secs(6)).await;
            socket.write_all(&[*byte]).await.unwrap();
        }
    };
    let (reply, ()) = tokio::join!(exchange(request, &url, None), server);
    assert_eq!(reply.unwrap().body, b"abc");
}
