//! What `reqwest` does alone, and what the extensions in this package add. Each test first shows the difference to
//! `aiohttp` or `httpx` with plain `reqwest`, and then that a client of this package does what the Python library does.

use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use crate::{
    body::{Body, Form},
    client::{Options, Timeouts},
    connect::{Guard, Lookup, Refusal},
    error::{ErrorKind, Library},
    proxy::{Proxies, Proxy, in_environment},
};
use futures_util::{FutureExt, future::BoxFuture};
use reqwest::{ClientBuilder, NoProxy, cookie::Jar};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::sleep,
};

const SHORT: Duration = Duration::from_millis(100);
const LONG: Duration = Duration::from_secs(10);
const OK: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";

type Seen = Arc<Mutex<Vec<String>>>;

/// Reads one request.
async fn read(stream: &mut TcpStream) -> Option<String> {
    let mut seen = Vec::new();
    loop {
        let text = String::from_utf8_lossy(&seen).into_owned();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let head = head.to_lowercase();
            let length = head.split_once("content-length: ");
            let length = length.and_then(|(_, rest)| rest.lines().next()?.parse().ok());
            if body.len() >= length.unwrap_or(0) {
                return Some(text);
            }
        }
        if stream.read_buf(&mut seen).await.ok()? == 0 {
            return None;
        }
    }
}

/// A server that gives `answer` for the path of a request, and notes the requests. An empty answer closes the
/// connection.
async fn server(answer: impl Fn(&str) -> Vec<u8> + Clone + Send + 'static) -> (SocketAddr, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (address, seen) = (listener.local_addr().unwrap(), Seen::default());
    let notes = Arc::clone(&seen);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let (answer, notes) = (answer.clone(), Arc::clone(&notes));
            tokio::spawn(async move {
                while let Some(request) = read(&mut stream).await {
                    let answer = answer(request.split(' ').nth(1).unwrap_or_default());
                    notes.lock().unwrap().push(request);
                    if answer.is_empty() {
                        return;
                    }
                    stream.write_all(&answer).await.unwrap();
                }
            });
        }
    });
    (address, seen)
}

/// A server that takes connections and nothing else.
async fn silent() -> (SocketAddr, TcpListener) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    (listener.local_addr().unwrap(), listener)
}

fn plain() -> ClientBuilder {
    reqwest::Client::builder().no_proxy()
}

fn options(library: Library) -> Options {
    Options {
        proxies: Proxies::None,
        ..Options::new(library)
    }
}

fn taken(seen: &Seen) -> Vec<String> {
    std::mem::take(&mut seen.lock().unwrap())
}

#[tokio::test]
async fn each_time_limit_has_its_own_error() {
    let (silent, _listener) = silent().await;
    let (secure, open) = (format!("https://{silent}/"), format!("http://{silent}/"));
    let client = plain().read_timeout(SHORT).build().unwrap();
    let error = client.get(&secure).send().await.unwrap_err();
    // The server did not get the request, and `reqwest` does not say so.
    assert!(error.is_timeout() && !error.is_connect());

    let all = Timeouts::each(LONG);
    let large = || Body::Bytes(vec![b'x'; 30_000_000].into());
    let client = options(Library::Httpx).build();
    let before = Instant::now();
    for (url, body, limits, kind) in [
        (
            &secure,
            Body::None,
            Timeouts {
                connect: Some(SHORT),
                ..all
            },
            ErrorKind::ConnectTimeout,
        ),
        (
            &open,
            Body::None,
            Timeouts {
                read: Some(SHORT),
                ..all
            },
            ErrorKind::ReadTimeout,
        ),
        (
            &open,
            Body::Bytes("x".into()),
            Timeouts {
                read: Some(SHORT),
                ..all
            },
            ErrorKind::ReadTimeout,
        ),
        (
            &open,
            large(),
            Timeouts {
                write: Some(SHORT),
                ..all
            },
            ErrorKind::WriteTimeout,
        ),
        (
            &open,
            large(),
            Timeouts {
                total: Some(SHORT),
                ..all
            },
            ErrorKind::TotalTimeout,
        ),
    ] {
        let error = client.post(url).body(body).timeouts(limits).send().await;
        assert_eq!(error.unwrap_err().kind(), kind);
    }
    assert!(
        before.elapsed() < Duration::from_secs(3),
        "{:?}",
        before.elapsed()
    );
}

#[tokio::test]
async fn a_slow_connection_costs_no_time_of_the_answer() {
    // The proxy takes 300 ms for the tunnel, and then the server needs 100 ms.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            read(&mut stream).await.unwrap();
            sleep(3 * SHORT).await;
            stream.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
        }
    });
    let limits = Timeouts {
        read: Some(2 * SHORT),
        ..Timeouts::each(LONG)
    };
    let error = Options {
        proxies: Proxies::Of(Proxy::parse(Library::Httpx, &format!("http://{address}")).unwrap()),
        ..options(Library::Httpx)
    }
    .build()
    .get("https://example.org/")
    .timeouts(limits)
    .send()
    .await
    .unwrap_err();
    // TLS begins after the tunnel, so the read limit did not stop the request.
    assert_eq!(error.kind(), ErrorKind::Tls, "{error:?}");
}

#[tokio::test]
async fn aiohttp_repeats_a_request_that_changes_nothing() {
    // The server closes a used connection only after it has the next request.
    let count = Arc::new(Mutex::new(0));
    let answer = move |_: &str| {
        let mut count = count.lock().unwrap();
        *count += 1;
        if *count == 2 { Vec::new() } else { OK.to_vec() }
    };
    let (address, _) = server(answer.clone()).await;
    let url = format!("http://{address}/");
    let client = plain().build().unwrap();
    assert_eq!(
        client.get(&url).send().await.unwrap().text().await.unwrap(),
        "ok"
    );
    assert!(client.get(&url).send().await.is_err());

    let (address, seen) = server({
        let count = Arc::new(Mutex::new(0));
        move |_: &str| {
            let mut count = count.lock().unwrap();
            *count += 1;
            if *count == 2 { Vec::new() } else { OK.to_vec() }
        }
    })
    .await;
    let url = format!("http://{address}/");
    let client = options(Library::Aiohttp).build();
    for _ in 0..2 {
        let mut reply = client.get(&url).send().await.unwrap();
        assert_eq!(reply.text().await.unwrap(), "ok");
        sleep(SHORT / 10).await;
    }
    assert_eq!(taken(&seen).len(), 3);
}

#[tokio::test]
async fn a_packed_answer_keeps_its_headers() {
    let pack = |bytes: &[u8]| {
        // One block without packing is right for `deflate`: 1, the length, its opposite, the bytes.
        let length = u16::try_from(bytes.len()).unwrap();
        let mut packed = vec![1];
        packed.extend(length.to_le_bytes());
        packed.extend((!length).to_le_bytes());
        packed.extend(bytes);
        packed
    };
    let body = pack(b"hello");
    let answer = move |_: &str| {
        let mut answer = format!(
            "HTTP/1.1 200 OK\r\nContent-Encoding: deflate\r\nContent-Length: {}\r\n\r\n",
            body.len()
        )
        .into_bytes();
        answer.extend(&body);
        answer
    };
    let (address, _) = server(answer).await;
    let url = format!("http://{address}/");
    let answer = plain().build().unwrap().get(&url).send().await.unwrap();
    assert!(!answer.headers().contains_key("content-length"));
    assert!(!answer.headers().contains_key("content-encoding"));
    // It has no frame of `zlib`, as some servers do it.
    assert!(answer.text().await.is_err());

    let mut reply = options(Library::Httpx)
        .build()
        .get(&url)
        .send()
        .await
        .unwrap();
    assert_eq!(reply.header("content-length").as_deref(), Some("10"));
    assert_eq!(reply.header("content-encoding").as_deref(), Some("deflate"));
    assert_eq!(reply.text().await.unwrap(), "hello");
}

#[tokio::test]
async fn a_hook_looks_at_each_redirect() {
    let (address, seen) = server(|path| match path {
        "/a" => b"HTTP/1.1 301 X\r\nLocation: /b\r\nContent-Length: 0\r\n\r\n".to_vec(),
        _ => OK.to_vec(),
    })
    .await;
    let url = format!("http://{address}/a");
    let client = plain().build().unwrap();
    client.put(&url).body("x").send().await.unwrap();
    assert!(taken(&seen)[1].starts_with("PUT /b"));
    // `reqwest::redirect::Policy` can look at a redirect too, but it cannot wait for the address of the next server.
    let options = Options {
        on_redirect: Some(Arc::new(|redirect| {
            async move {
                sleep(SHORT / 10).await;
                Err::<(), Refusal>(format!("not to {}", redirect.next.path()).into())
            }
            .boxed()
        })),
        ..options(Library::Httpx).following()
    };
    let error = options.build().get(&url).send().await.unwrap_err();
    assert_eq!(
        (error.kind(), error.to_string().as_str()),
        (ErrorKind::Blocked, "not to /b")
    );
    assert_eq!(taken(&seen).len(), 1);
}

#[tokio::test]
async fn aiohttp_has_no_cookies_for_a_server_without_a_name() {
    let answer = b"HTTP/1.1 200 OK\r\nSet-Cookie: a=b\r\nContent-Length: 0\r\n\r\n";
    let (address, seen) = server(|_| answer.to_vec()).await;
    let url = format!("http://{address}/");
    let client = plain()
        .cookie_provider(Arc::new(Jar::default()))
        .build()
        .unwrap();
    for _ in 0..2 {
        client.get(&url).send().await.unwrap();
    }
    assert!(taken(&seen)[1].contains("a=b"));
    for (library, has_cookies) in [(Library::Aiohttp, false), (Library::Httpx, true)] {
        let client = options(library).build();
        for _ in 0..2 {
            client.get(&url).send().await.unwrap();
        }
        assert_eq!(taken(&seen)[1].contains("a=b"), has_cookies);
    }
}

struct Nobody;

impl Guard for Nobody {
    fn addresses<'a>(
        &'a self,
        scheme: &'a str,
        host: &'a str,
        port: u16,
    ) -> BoxFuture<'a, Result<Vec<IpAddr>, Refusal>> {
        async move { Err(format!("not to {scheme}, {host}, {port}").into()) }.boxed()
    }
}

impl reqwest::dns::Resolve for Nobody {
    fn resolve(&self, _: reqwest::dns::Name) -> reqwest::dns::Resolving {
        async { Err("no".into()) }.boxed()
    }
}

#[tokio::test]
async fn a_guard_sees_each_server() {
    let (address, seen) = server(|_| OK.to_vec()).await;
    let port = address.port();
    // `reqwest` asks for a name only.
    let client = plain().dns_resolver(Nobody).build().unwrap();
    assert!(
        client
            .get(format!("http://{address}/"))
            .send()
            .await
            .is_ok()
    );
    assert!(
        client
            .get(format!("http://localhost:{port}/"))
            .send()
            .await
            .unwrap_err()
            .is_dns()
    );
    taken(&seen);
    let client = Options {
        lookup: Lookup::Guarded(Arc::new(Nobody)),
        ..options(Library::Httpx)
    }
    .build();
    for host in ["127.0.0.1", "localhost"] {
        let error = client
            .get(&format!("http://{host}:{port}/"))
            .send()
            .await
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Blocked);
        assert_eq!(error.to_string(), format!("not to http, {host}, {port}"));
    }
    assert_eq!(taken(&seen).len(), 0);
}

#[tokio::test]
async fn a_proxy_says_why_it_refuses() {
    let (address, _) =
        server(|_| b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n".to_vec()).await;
    let proxy = format!("http://{address}");
    let client = plain()
        .proxy(reqwest::Proxy::all(&proxy).unwrap())
        .build()
        .unwrap();
    let error = client.get("https://example.org/").send().await.unwrap_err();
    assert!(error.is_connect() && !format!("{error:?}").contains("502"));
    let client = Options {
        proxies: Proxies::Of(Proxy::parse(Library::Httpx, &proxy).unwrap()),
        ..options(Library::Httpx)
    }
    .build();
    let error = client.get("https://example.org/").send().await.unwrap_err();
    assert_eq!(
        (error.kind(), error.status()),
        (ErrorKind::Proxy, Some(502))
    );
    assert_eq!(error.to_string(), "502 Bad Gateway");
}

#[tokio::test]
async fn a_proxy_makes_a_tunnel_for_a_web_socket_without_tls() {
    let (address, seen) =
        server(|_| b"HTTP/1.1 403 No\r\nContent-Length: 0\r\n\r\n".to_vec()).await;
    let proxy = format!("http://{address}");
    let client = plain()
        .proxy(reqwest::Proxy::all(&proxy).unwrap())
        .build()
        .unwrap();
    client.get("http://example.org/ws").send().await.unwrap();
    assert!(taken(&seen)[0].starts_with("GET http://example.org/ws HTTP/1.1\r\n"));
    let client = Options {
        proxies: Proxies::Of(Proxy::parse(Library::Websockets, &proxy).unwrap()),
        ..options(Library::Websockets)
    }
    .build();
    let error = client
        .socket("ws://example.org/ws")
        .open()
        .await
        .unwrap_err();
    assert!(taken(&seen)[0].starts_with("CONNECT example.org:80 HTTP/1.1\r\n"));
    assert_eq!(error.to_string(), "proxy rejected connection: HTTP 403");
}

#[tokio::test]
async fn no_proxy_has_the_rules_of_python() {
    // `reqwest` knows networks here. `urllib`, which `aiohttp` asks, compares the text only.
    let (address, seen) = server(|_| OK.to_vec()).await;
    let proxy = reqwest::Proxy::all("http://127.0.0.1:1").unwrap();
    let client = plain().proxy(proxy.no_proxy(NoProxy::from_string("127.0.0.0/8")));
    assert!(
        client
            .build()
            .unwrap()
            .get(format!("http://{address}/"))
            .send()
            .await
            .is_ok()
    );
    assert_eq!(taken(&seen).len(), 1);
    let url = format!("http://{address}/").parse().unwrap();
    let found = in_environment(Library::Aiohttp, &url, |name| match name {
        "http_proxy" => Some("http://127.0.0.1:1".to_owned()),
        "no_proxy" => Some("127.0.0.0/8".to_owned()),
        _ => None,
    });
    assert_eq!(found.as_deref(), Some("http://127.0.0.1:1"));
}

#[tokio::test]
async fn a_line_break_in_the_name_of_a_file_makes_no_header() {
    use reqwest::multipart;

    let name = "a\"b\r\nX-Bad: 1 ü.txt";
    let (address, seen) = server(|_| OK.to_vec()).await;
    let url = format!("http://{address}/");
    let part = multipart::Part::bytes(b"x".to_vec()).file_name(name);
    let form = multipart::Form::new()
        .percent_encode_noop()
        .part("file", part);
    plain()
        .build()
        .unwrap()
        .post(&url)
        .multipart(form)
        .send()
        .await
        .unwrap();
    assert!(taken(&seen)[0].contains("\nX-Bad: 1"));
    let form = Form::new(Library::Httpx).bytes("file", name, "x", "text/plain");
    options(Library::Httpx)
        .build()
        .post(&url)
        .multipart(form)
        .send()
        .await
        .unwrap();
    let sent = taken(&seen).remove(0);
    assert!(
        sent.contains("name=\"file\"; filename=\"a%22b%0D%0AX-Bad: 1 ü.txt\"\r\n"),
        "{sent}"
    );
}

#[tokio::test]
async fn what_plain_reqwest_has_already() {
    let (address, seen) =
        server(|_| b"HTTP/1.1 200 Very Fine\r\nContent-Length: 0\r\n\r\n".to_vec()).await;
    let fixed = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
    let client = plain()
        .http1_title_case_headers()
        .resolve_to_addrs("api.example.org", &[fixed])
        .build()
        .unwrap();
    // A fixed address, the letters of the headers, and the words of the status.
    let url = format!("http://api.example.org:{}/", address.port());
    let answer = client.get(url).header("x-a", "1").send().await.unwrap();
    let reason = answer
        .extensions()
        .get::<hyper::ext::ReasonPhrase>()
        .unwrap();
    assert_eq!(reason.as_bytes(), b"Very Fine");
    assert!(taken(&seen)[0].contains("\r\nX-A: 1\r\n"));
    // Nobody listens there, and `reqwest` knows that nothing went out.
    let error = client
        .post("http://127.0.0.1:1/")
        .body("x")
        .send()
        .await
        .unwrap_err();
    assert!(error.is_connect());
}
