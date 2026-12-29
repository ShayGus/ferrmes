use http_body_util::Empty;
use hyper::{Request, body::Bytes, client::conn::http1, ext::ReasonPhrase};
use hyper_util::{client::legacy::connect::proxy::SocksV5, rt::TokioIo};
use reqwest::{
    Url,
    header::{ACCEPT, HOST, PROXY_AUTHORIZATION, USER_AGENT},
};
use rustls::pki_types::ServerName;
use std::{future::ready, io, net::SocketAddr, time::Duration};
use tokio::{net::TcpStream, time::timeout};
use tower::{ServiceExt as _, service_fn};

use super::{
    ClientOptions, ErrorKind, HttpError, Timeouts,
    progress::{Progress, Stream},
    proxy,
};
use crate::{certificates, web_client::names};

fn connect_error(error: impl std::error::Error + Send + Sync + 'static) -> HttpError {
    HttpError::from_error(ErrorKind::ConnectError, error)
}

async fn connecting<T>(
    limit: Duration,
    work: impl Future<Output = Result<T, HttpError>>,
) -> Result<T, HttpError> {
    timeout(limit, work)
        .await
        .map_err(|_| HttpError::timeout(ErrorKind::ConnectTimeout))?
}

fn hostname(url: &Url) -> &str {
    url.host_str().unwrap_or_default().trim_matches(['[', ']'])
}

async fn tcp(url: &Url, options: &ClientOptions, direct: bool) -> Result<TcpStream, HttpError> {
    let name = hostname(url);
    let port = url.port_or_known_default().unwrap_or(1080);
    let addresses = if direct && let Some(policy) = &options.url_policy {
        policy
            .addresses(url)
            .await
            .map_err(|e| HttpError::new(ErrorKind::RuntimeError, e))?
    } else if direct
        && let Some((override_name, addr)) = &options.resolve
        && name.eq_ignore_ascii_case(override_name)
    {
        vec![SocketAddr::new(*addr, port)]
    } else {
        let mut found = names::look_up(name).await.map_err(|error| {
            let words = error.to_string();
            let reason = words
                .strip_prefix("failed to lookup address information: ")
                .unwrap_or(&words);
            HttpError::new(ErrorKind::ConnectError, format!("[Errno -2] {reason}"))
        })?;
        for address in &mut found {
            address.set_port(port);
        }
        found
    };
    #[cfg(test)]
    assert!(
        addresses.iter().all(|addr| addr.ip().is_loopback()),
        "test tried to leave loopback"
    );
    let socket = TcpStream::connect(addresses.as_slice())
        .await
        .map_err(|error| {
            let mut cause = connect_error(error);
            "All connection attempts failed".clone_into(&mut cause.text);
            cause
        })?;
    socket.set_nodelay(true).map_err(connect_error)?;
    if options.tcp_keepalive {
        use std::time::Duration;
        let settings = socket2::TcpKeepalive::new()
            .with_time(Duration::from_secs(30))
            .with_interval(Duration::from_secs(10))
            .with_retries(3);
        socket2::SockRef::from(&socket)
            .set_tcp_keepalive(&settings)
            .map_err(connect_error)?;
    }
    Ok(socket)
}

async fn secure(
    stream: Stream,
    url: &Url,
    classic: bool,
    limit: Duration,
) -> Result<Stream, HttpError> {
    let report = certificates::Report::default();
    let connector = certificates::connector(classic)
        .await
        .map_err(connect_error)?;
    let name = ServerName::try_from(hostname(url).to_owned()).map_err(HttpError::invalid)?;
    let tls = connecting(limit, async {
        report
            .scope(connector.connect(name, stream))
            .await
            .map_err(|error| {
                let mut failure = connect_error(error);
                if let Some(text) = report.diagnostic() {
                    failure.text = text;
                }
                failure
            })
    })
    .await?;
    Ok(Box::new(tls))
}

pub(super) fn is_forward(url: &Url, route: Option<&Url>) -> bool {
    url.scheme() == "http" && route.is_some_and(|route| matches!(route.scheme(), "http" | "https"))
}

#[derive(Clone, Copy)]
pub(crate) enum Tunnel {
    Httpx,
    Urllib,
    WebSocket(&'static str),
}

impl Tunnel {
    fn invalid_response() -> HttpError {
        HttpError::new(
            ErrorKind::ProxyError,
            "did not receive a valid HTTP response from proxy",
        )
    }

    fn check(self, answer: &hyper::Response<hyper::body::Incoming>) -> Result<(), HttpError> {
        let code = answer.status();
        if matches!(self, Self::WebSocket(_)) {
            if answer.version() != hyper::Version::HTTP_11 {
                return Err(Self::invalid_response());
            }
            if !code.is_success() {
                return Err(HttpError::new(
                    ErrorKind::ProxyError,
                    format!("proxy rejected connection: HTTP {}", code.as_u16()),
                ));
            }
            return Ok(());
        }
        // http.client._tunnel requires 200 even when another 2xx would
        // count as a successful CONNECT for httpcore.
        if code == 200 || (matches!(self, Self::Httpx) && code.is_success()) {
            return Ok(());
        }
        let reason = answer.extensions().get::<ReasonPhrase>().map_or_else(
            || code.canonical_reason().unwrap_or_default().to_owned(),
            |phrase| String::from_utf8_lossy(phrase.as_bytes()).into_owned(),
        );
        let status = code.as_u16();
        let text = if matches!(self, Self::Urllib) {
            format!("Tunnel connection failed: {status} {}", reason.trim())
        } else {
            format!("{status} {reason}")
        };
        Err(HttpError::new(ErrorKind::ProxyError, text))
    }
}

pub(super) async fn open(
    url: &Url,
    route: Option<&Url>,
    options: &ClientOptions,
    limits: Timeouts,
    tunnel_style: Tunnel,
) -> Result<Stream, HttpError> {
    let socket = connecting(
        limits.connect,
        tcp(route.unwrap_or(url), options, route.is_none()),
    )
    .await?;
    let mut stream: Stream = match route {
        Some(route) if matches!(route.scheme(), "socks5" | "socks5h") => {
            Box::new(connecting(limits.connect, socks(socket, route, url)).await?)
        }
        Some(route) => {
            let mut stream: Stream = Box::new(socket);
            if route.scheme() == "https" {
                stream = secure(stream, route, false, limits.connect).await?;
            }
            if url.scheme() == "https" || matches!(tunnel_style, Tunnel::WebSocket(_)) {
                stream = tunnel(stream, route, url, limits, tunnel_style).await?;
            }
            stream
        }
        None => Box::new(socket),
    };
    if url.scheme() == "https" {
        stream = secure(stream, url, options.classic_key_exchange, limits.connect).await?;
    }
    Ok(stream)
}

async fn socks(stream: TcpStream, route: &Url, url: &Url) -> Result<TcpStream, HttpError> {
    let mut stream = Some(TokioIo::new(stream));
    let connector = service_fn(move |_| {
        ready(
            stream
                .take()
                .ok_or_else(|| io::Error::other("SOCKS stream already consumed")),
        )
    });
    let mut proxy = SocksV5::new(
        route.as_str().parse().map_err(HttpError::invalid)?,
        connector,
    );
    if let Some((user, password)) = proxy::credentials(route) {
        proxy = proxy.with_auth(user, password);
    }
    let result = proxy
        .oneshot(url.as_str().parse().map_err(HttpError::invalid)?)
        .await
        .map_err(|error| HttpError::new(ErrorKind::ProxyError, error.to_string()))?;
    Ok(result.into_inner())
}

async fn tunnel(
    stream: Stream,
    route: &Url,
    url: &Url,
    limits: Timeouts,
    style: Tunnel,
) -> Result<Stream, HttpError> {
    let target = format!(
        "{}:{}",
        url.host_str().unwrap_or_default(),
        url.port_or_known_default().unwrap_or(443)
    );
    let connect = Request::connect(&target);
    let mut request = match style {
        Tunnel::Httpx => connect.header(HOST, &target).header(ACCEPT, "*/*"),
        Tunnel::Urllib => connect.header(HOST, &target),
        Tunnel::WebSocket(agent) => {
            let host = if url.port().is_none() {
                url.host_str().unwrap_or_default()
            } else {
                &target
            };
            connect.header(HOST, host).header(USER_AGENT, agent)
        }
    };
    if let Some(auth) = proxy::authorization(route) {
        request = request.header(PROXY_AUTHORIZATION, auth);
    }
    let request = request
        .body(Empty::<Bytes>::new())
        .map_err(HttpError::local)?;
    let (progress, measured) = Progress::new(stream);
    let (mut sender, connection) = http1::handshake(TokioIo::new(measured))
        .await
        .map_err(HttpError::local)?;
    let exchange = async {
        let answer = sender.send_request(request).await.map_err(|error| {
            if matches!(style, Tunnel::WebSocket(_)) {
                Tunnel::invalid_response()
            } else {
                progress.error(&error)
            }
        })?;
        style.check(&answer)
    };
    let driver = async {
        connection
            .without_shutdown()
            .await
            .map_err(|error| progress.error(&error))
    };
    let ((), parts) = progress
        .limit(limits, None, async { tokio::try_join!(exchange, driver) })
        .await?;
    Ok(parts.io.into_inner().unmetered())
}
