use futures_util::{StreamExt as _, stream::FuturesUnordered};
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
use crate::{
    certificates, python,
    web_client::{faults, names},
};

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

/// How long an address may take before the next one starts too.
const HEAD_START: Duration = Duration::from_millis(250);

/// The addresses of both families in turn, as `asyncio` takes them with `happy_eyeballs_delay`.
fn in_turn(addresses: &[SocketAddr]) -> Vec<SocketAddr> {
    let is_first = |address: &&SocketAddr| address.is_ipv6() == addresses[0].is_ipv6();
    let (first, second): (Vec<_>, Vec<_>) = addresses.iter().partition(is_first);
    let (mut first, mut second) = (first.into_iter(), second.into_iter());
    std::iter::from_fn(|| Some([first.next(), second.next()]))
        .take(addresses.len())
        .flatten()
        .flatten()
        .copied()
        .collect()
}

/// Connects to the first address that answers, so one that goes nowhere costs no more than [`HEAD_START`]. Otherwise
/// gives the error of each address in their order.
async fn race(addresses: &[SocketAddr]) -> Result<TcpStream, Vec<(SocketAddr, io::Error)>> {
    let mut waiting = in_turn(addresses).into_iter().enumerate();
    let mut tries = FuturesUnordered::new();
    let mut failed = Vec::new();
    loop {
        if let Some((place, address)) = waiting.next() {
            tries.push(async move { (place, address, TcpStream::connect(address).await) });
        }
        let limit = if waiting.len() == 0 {
            Duration::MAX
        } else {
            HEAD_START
        };
        match timeout(limit, tries.next()).await {
            Ok(Some((_, _, Ok(socket)))) => return Ok(socket),
            Ok(Some((place, address, Err(error)))) => failed.push((place, address, error)),
            Ok(None) => break,
            Err(_) => {}
        }
    }
    failed.sort_by_key(|(place, ..)| *place);
    Err(failed
        .into_iter()
        .map(|(_, address, error)| (address, error))
        .collect())
}

/// What `loop.create_connection` says when no address answers.
fn refusal(errors: &[(SocketAddr, io::Error)]) -> String {
    let mut texts: Vec<_> = errors
        .iter()
        .map(|(address, error)| {
            error.raw_os_error().map_or_else(
                || error.to_string(),
                |number| format!("[Errno {number}] {}", faults::refusal(number, &[*address])),
            )
        })
        .collect();
    if texts.iter().all(|text| *text == texts[0]) {
        texts.truncate(1);
    }
    match texts.as_slice() {
        [text] => text.clone(),
        _ => format!("Multiple exceptions: {}", texts.join(", ")),
    }
}

/// Connects as the library of Hermes does, and fails with its words.
async fn reach(addresses: &[SocketAddr], style: Tunnel) -> Result<TcpStream, HttpError> {
    if matches!(style, Tunnel::WebSocket(_)) {
        let failed = |errors: Vec<_>| HttpError::new(ErrorKind::ConnectError, refusal(&errors));
        return race(addresses).await.map_err(failed);
    }
    TcpStream::connect(addresses).await.map_err(|error| {
        let number = error.raw_os_error();
        let mut cause = connect_error(error);
        cause.text = match (style, number) {
            (Tunnel::Urllib, Some(number)) => {
                format!("[Errno {number}] {}", python::os_error_text(number))
            }
            _ => "All connection attempts failed".to_owned(),
        };
        cause
    })
}

async fn tcp(
    url: &Url,
    options: &ClientOptions,
    direct: bool,
    style: Tunnel,
) -> Result<TcpStream, HttpError> {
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
    let socket = reach(&addresses, style).await?;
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
        tcp(route.unwrap_or(url), options, route.is_none(), tunnel_style),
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

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[test]
    fn the_address_families_take_turns() {
        let parse = |text: &&str| text.parse::<SocketAddr>().unwrap();
        let found = ["[::1]:1", "[::2]:1", "[::3]:1", "127.0.0.1:1"].map(|text| parse(&text));
        let expected = ["[::1]:1", "127.0.0.1:1", "[::2]:1", "[::3]:1"].map(|text| parse(&text));
        assert_eq!(in_turn(&found), expected);
    }

    #[tokio::test]
    async fn a_websocket_that_nobody_answers_fails_with_the_words_of_asyncio() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let closed = listener.local_addr().unwrap();
        drop(listener);
        let (one, two) = (
            closed,
            SocketAddr::new([127, 0, 0, 2].into(), closed.port()),
        );
        let text = async |addresses: &[SocketAddr], style| {
            let error = reach(addresses, style).await.map(drop).unwrap_err();
            error.text.replace(&closed.port().to_string(), "1")
        };
        let style = Tunnel::WebSocket("");
        assert_eq!(
            text(&[one], style).await,
            "[Errno 111] Connect call failed ('127.0.0.1', 1)"
        );
        assert_eq!(
            text(&[one, two], style).await,
            "Multiple exceptions: [Errno 111] Connect call failed ('127.0.0.1', 1), \
             [Errno 111] Connect call failed ('127.0.0.2', 1)"
        );
        assert_eq!(
            text(&[one], Tunnel::Urllib).await,
            "[Errno 111] Connection refused"
        );
    }

    #[tokio::test]
    async fn an_address_that_goes_nowhere_does_not_stop_the_next_one() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        // No computer has this address (RFC 5737).
        let nowhere = "192.0.2.1:9".parse().unwrap();
        let began = std::time::Instant::now();
        let socket = race(&[nowhere, listener.local_addr().unwrap()])
            .await
            .unwrap();
        assert_eq!(socket.peer_addr().unwrap(), listener.local_addr().unwrap());
        assert!(began.elapsed() < Duration::from_secs(5));
    }
}
