//! The client against false servers. What it must do comes from the same steps with `aiohttp`, `httpx` and `websockets`.

use std::{collections::HashMap, io::Write as _, net::IpAddr, time::Duration};

use crate::{
    body::{Body, Form},
    client::{Options, Timeouts},
    connect::Lookup,
    error::{ErrorKind, Library},
    proxy::{Proxies, Proxy},
    socket::{Frame, SocketOptions},
};
use serde_json::json;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::sleep,
};

const OK: &str = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";

/// Reads one request. `None` is a connection without one more.
async fn request(stream: &mut TcpStream) -> Option<String> {
    let mut seen = Vec::new();
    loop {
        let text = String::from_utf8_lossy(&seen).into_owned();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let head = head.to_lowercase();
            let length = head
                .split_once("content-length: ")
                .map(|(_, rest)| rest.lines().next().unwrap_or_default());
            if body.len() >= length.map_or(0, |length| length.parse().unwrap()) {
                return Some(text);
            }
        }
        if stream.read_buf(&mut seen).await.ok()? == 0 {
            return None;
        }
    }
}

/// A server that gives each request to `answer`. An empty answer closes the connection. It returns its port.
async fn server(answer: impl Fn(String) -> String + Clone + Send + 'static) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let answer = answer.clone();
            tokio::spawn(async move {
                while let Some(request) = request(&mut stream).await {
                    let text = answer(request);
                    if text.is_empty() {
                        return;
                    }
                    stream.write_all(text.as_bytes()).await.unwrap();
                }
            });
        }
    });
    port
}

/// A server that answers with the request itself.
async fn echo() -> u16 {
    server(|request| {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{request}",
            request.len()
        )
    })
    .await
}

fn plain(library: Library) -> Options {
    Options {
        proxies: Proxies::None,
        ..Options::new(library)
    }
}

#[tokio::test]
async fn json_has_the_spaces_of_each_library() {
    let port = echo().await;
    for (library, body) in [
        (Library::Aiohttp, r#"{"a": "\u00fc", "b": [1, 2.0]}"#),
        (Library::Httpx, r#"{"a":"ü","b":[1,2.0]}"#),
    ] {
        let request = plain(library)
            .build()
            .post(&format!("http://127.0.0.1:{port}/x"));
        let seen = request
            .json(&json!({"a": "ü", "b": [1, 2.0]}))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(
            seen.starts_with("POST /x HTTP/1.1\r\n")
                && seen.contains("Content-Type: application/json\r\n"),
            "{seen}"
        );
        assert_eq!(seen.split_once("\r\n\r\n").unwrap().1, body);
    }
}

#[tokio::test]
async fn files_have_the_names_of_the_caller() {
    let port = echo().await;
    let form = Form::new(Library::Aiohttp).with_plain_names();
    let form = form.typed("payload_json", "{}", "application/json").bytes(
        "files[0]",
        "ü.png",
        "abc",
        "image/png",
    );
    let request = plain(Library::Aiohttp)
        .build()
        .post(&format!("http://127.0.0.1:{port}/"));
    let seen = request
        .multipart(form)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(seen.contains(r#"name="payload_json""#), "{seen}");
    assert!(
        seen.contains(r#"name="files[0]"; filename="ü.png""#),
        "{seen}"
    );
}

#[tokio::test]
async fn each_error_says_how_far_the_request_came() {
    let silent = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let silent = (silent.local_addr().unwrap().port(), silent);
    let gone = server(|_| String::new()).await;
    let cut = server(|_| "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nabc".to_owned()).await;
    let free = {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        listener.local_addr().unwrap().port()
    };
    let limit = Timeouts::each(Duration::from_millis(200));
    for (port, kind, class, is_before) in [
        (free, ErrorKind::Connect, "httpx:ConnectError", true),
        (silent.0, ErrorKind::ReadTimeout, "httpx:ReadTimeout", false),
        (
            gone,
            ErrorKind::Disconnected,
            "httpx:RemoteProtocolError",
            false,
        ),
    ] {
        let request = plain(Library::Httpx)
            .build()
            .get(&format!("http://127.0.0.1:{port}/bot123:SECRET/getMe"));
        let error = request.timeouts(limit).send().await.unwrap_err();
        assert_eq!(
            (
                error.kind(),
                error.class(),
                error.kind().is_before_sending()
            ),
            (kind, class, is_before)
        );
        assert!(
            !format!("{error} {error:?}").contains("SECRET"),
            "{error:?}"
        );
    }
    let mut reply = plain(Library::Httpx)
        .build()
        .get(&format!("http://127.0.0.1:{cut}/"))
        .timeouts(limit)
        .send()
        .await
        .unwrap();
    assert_eq!(
        reply.bytes().await.unwrap_err().kind(),
        ErrorKind::ReadTimeout
    );
}

#[tokio::test]
async fn a_full_client_makes_the_next_request_wait() {
    let silent = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", silent.local_addr().unwrap());
    let client = Options {
        max_connections: Some(1),
        ..plain(Library::Httpx)
    }
    .build();
    let first = tokio::spawn(client.get(&url).send());
    sleep(Duration::from_millis(50)).await;
    let error = client
        .get(&url)
        .timeouts(Timeouts::each(Duration::from_millis(50)))
        .send()
        .await
        .unwrap_err();
    assert_eq!(
        (error.kind(), error.class()),
        (ErrorKind::PoolTimeout, "httpx:PoolTimeout")
    );
    first.abort();
}

#[tokio::test]
async fn a_closed_connection_costs_no_request() {
    // The server closes each connection after its first answer, without a word about it.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            request(&mut stream).await;
            stream.write_all(OK.as_bytes()).await.unwrap();
        }
    });
    let client = plain(Library::Httpx).build();
    for _ in 0..5 {
        assert_eq!(
            client
                .post(&url)
                .body(Body::Bytes("x".into()))
                .send()
                .await
                .unwrap()
                .text()
                .await
                .unwrap(),
            "ok"
        );
    }
}

#[tokio::test]
async fn a_redirect_to_another_server_loses_the_login() {
    let last = echo().await;
    let first = server(move |request| {
        let host = if request.starts_with("GET /same") {
            "127.0.0.1"
        } else {
            "localhost"
        };
        format!(
            "HTTP/1.1 302 Found\r\nLocation: http://{host}:{last}/end\r\nContent-Length: 0\r\n\r\n"
        )
    })
    .await;
    let request = plain(Library::Httpx)
        .following()
        .build()
        .get(&format!("http://127.0.0.1:{first}/other"));
    let mut reply = request
        .header("Authorization", "Bearer SECRET")
        .header("X-Other", "1")
        .send()
        .await
        .unwrap();
    assert_eq!(reply.history().len(), 1);
    let seen = reply.text().await.unwrap();
    assert!(
        seen.starts_with("GET /end ") && seen.contains("X-Other: 1") && !seen.contains("SECRET"),
        "{seen}"
    );
}

#[tokio::test]
async fn a_body_can_be_too_large() {
    let port = echo().await;
    let mut reply = plain(Library::Aiohttp)
        .build()
        .get(&format!("http://127.0.0.1:{port}/"))
        .send()
        .await
        .unwrap();
    assert_eq!(
        reply.bytes_up_to(10).await.unwrap_err().kind(),
        ErrorKind::TooLarge
    );
}

#[tokio::test]
async fn a_client_can_have_fixed_addresses() {
    let port = echo().await;
    let here: IpAddr = "127.0.0.1".parse().unwrap();
    let hosts = HashMap::from([("api.example.org".to_owned(), vec![here])]);
    let client = Options {
        lookup: Lookup::Fixed(hosts),
        ..plain(Library::Httpx)
    }
    .build();
    let seen = client
        .get(&format!("http://api.example.org:{port}/"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        seen.contains(&format!("Host: api.example.org:{port}\r\n")),
        "{seen}"
    );
}

#[tokio::test]
async fn a_proxy_gets_the_whole_address_or_makes_a_tunnel() {
    let proxy = echo().await;
    let proxy = Proxy::parse(
        Library::Httpx,
        &format!("http://user:pass@127.0.0.1:{proxy}"),
    )
    .unwrap();
    let client = Options {
        proxies: Proxies::Of(proxy),
        ..Options::new(Library::Httpx)
    }
    .build();
    let seen = client
        .get("http://example.org/a?b")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        seen.starts_with("GET http://example.org/a?b HTTP/1.1\r\n"),
        "{seen}"
    );
    assert!(
        seen.contains("Proxy-Authorization: Basic dXNlcjpwYXNz\r\n"),
        "{seen}"
    );

    let refuses = server(|request| {
        assert!(
            request.starts_with("CONNECT example.org:443 HTTP/1.1\r\n"),
            "{request}"
        );
        "HTTP/1.1 407 Proxy Authentication Required\r\nContent-Length: 0\r\n\r\n".to_owned()
    })
    .await;
    let proxy = Proxy::parse(Library::Httpx, &format!("http://127.0.0.1:{refuses}")).unwrap();
    let error = client
        .get("https://example.org/")
        .proxies(Proxies::Of(proxy))
        .send()
        .await
        .unwrap_err();
    assert_eq!(
        (error.kind(), error.class(), error.status()),
        (ErrorKind::Proxy, "httpx:ProxyError", Some(407))
    );
    assert_eq!(error.to_string(), "407 Proxy Authentication Required");
}

#[tokio::test]
async fn an_unknown_certificate_stops_the_request() {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(b"no certificate").unwrap();
    let mut options = plain(Library::Httpx);
    options.trust.only = Some(file.path().to_owned());
    // No server here speaks TLS, so this shows only that the client wants TLS before it says a word.
    let port = server(|request| panic!("{request}")).await;
    let error = options
        .build()
        .get(&format!("https://127.0.0.1:{port}/"))
        .timeouts(Timeouts::each(Duration::from_millis(300)));
    let error = error.send().await.unwrap_err();
    assert!(error.kind().is_before_sending(), "{error:?}");
}

/// A web socket server that sends these bytes after the handshake, and then what it gets.
async fn socket_server(first: &'static [u8], then_ends: bool) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}/", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let head = request(&mut stream).await.unwrap();
        let key = head
            .split_once("Sec-Websocket-Key: ")
            .unwrap()
            .1
            .lines()
            .next()
            .unwrap();
        let accept = tokio_tungstenite::tungstenite::handshake::derive_accept_key(key.as_bytes());
        let answer = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
        );
        stream
            .write_all(&[answer.as_bytes(), first].concat())
            .await
            .unwrap();
        if !then_ends {
            sleep(Duration::from_secs(5)).await;
        }
    });
    url
}

#[tokio::test]
async fn a_web_socket_gives_each_frame_and_says_how_it_ended() {
    // A text, a ping, a binary frame, and the end with 4004.
    let url = socket_server(b"\x81\x02hi\x89\x01p\x82\x01b\x88\x05\x0f\xa4bad", false).await;
    let options = SocketOptions {
        shows_pings: true,
        ..SocketOptions::new(Library::Aiohttp)
    };
    let mut socket = plain(Library::Aiohttp)
        .build()
        .socket(&url)
        .options(options)
        .open()
        .await
        .unwrap();
    let mut frames = Vec::new();
    while let Some(frame) = socket.next().await {
        frames.push(frame);
    }
    let end = (4004, "bad".to_owned());
    let all = [
        Frame::Text("hi".to_owned()),
        Frame::Ping("p".into()),
        Frame::Binary("b".into()),
        Frame::Close(Some(end.clone())),
    ];
    assert_eq!(frames, all);
    let closed = socket.closed().await;
    assert_eq!(
        (closed.received.clone(), closed.is_ok()),
        (Some(end), false)
    );
    assert_eq!(
        closed.to_string(),
        "received 4004 (private use) bad; then sent 4004 (private use) bad"
    );
    assert_eq!(socket.send_text("late").await, Err(closed));
}

#[tokio::test]
async fn a_web_socket_can_break() {
    let url = socket_server(b"\x81\x02hi", true).await;
    let mut socket = plain(Library::Websockets)
        .build()
        .socket(&url)
        .open()
        .await
        .unwrap();
    assert_eq!(socket.next().await, Some(Frame::Text("hi".to_owned())));
    assert_eq!(socket.next().await, None);
    let closed = socket.closed().await;
    assert_eq!(
        (closed.code(), closed.to_string().as_str()),
        (1006, "no close frame received or sent")
    );
}

#[tokio::test]
async fn a_web_socket_notices_that_the_other_side_is_silent() {
    let url = socket_server(b"", false).await;
    let short = Duration::from_millis(100);
    let options = SocketOptions {
        ping_after: Some(short),
        ping_wait: Some(short),
        close_wait: short,
        ..SocketOptions::new(Library::Websockets)
    };
    let mut socket = plain(Library::Websockets)
        .build()
        .socket(&url)
        .options(options)
        .open()
        .await
        .unwrap();
    assert_eq!(socket.next().await, None);
    let closed = socket.closed().await.to_string();
    assert_eq!(
        closed,
        "sent 1011 (internal error) keepalive ping timeout; no close frame received"
    );
}

#[tokio::test]
async fn a_refused_web_socket_has_the_status() {
    let port = server(|_| "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n".to_owned()).await;
    let opened = plain(Library::Websockets)
        .build()
        .socket(&format!("ws://127.0.0.1:{port}/"))
        .open()
        .await;
    let error = opened.unwrap_err();
    assert_eq!(
        (error.kind(), error.status()),
        (ErrorKind::Handshake, Some(403))
    );
    assert_eq!(
        error.to_string(),
        "server rejected WebSocket connection: HTTP 403"
    );
}
