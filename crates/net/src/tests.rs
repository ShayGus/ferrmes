//! The client against false servers. What it must do comes from the same steps with `aiohttp`, `httpx` and `websockets`.

use std::{collections::HashMap, io::Write as _, net::IpAddr, time::Duration};

use crate::{
    address,
    body::{Body, Form},
    client::{Options, Timeouts},
    connect::Lookup,
    error::{ErrorKind, Library},
    proxy::{Proxies, Proxy, all_in_environment, is_in_no_proxy},
    socket::{Frame, SocketOptions},
};
use serde_json::json;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::sleep,
};

mod extensions;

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

/// A web socket server that sends these bytes after the handshake.
async fn socket_server(first: &'static [u8], then_ends: bool) -> String {
    let head = "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: KEY";
    switching_server(head.to_owned(), first, then_ends).await
}

/// The same with these headers. `KEY` stands for the right answer to the key of the client.
async fn switching_server(head: String, first: &'static [u8], then_ends: bool) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}/", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let request = request(&mut stream).await.unwrap();
        let (_, key) = request.split_once("Sec-Websocket-Key: ").unwrap();
        let key = key.lines().next().unwrap().as_bytes();
        let key = tokio_tungstenite::tungstenite::handshake::derive_accept_key(key);
        let head = head.trim_end().replace("KEY", &key);
        let head = format!("HTTP/1.1 101 Switching Protocols\r\n{head}\r\n\r\n");
        let answer = [head.as_bytes(), first].concat();
        stream.write_all(&answer).await.unwrap();
        if then_ends {
            stream.shutdown().await.unwrap();
        }
        // What the client says does not matter.
        stream.read_to_end(&mut Vec::new()).await.ok();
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
        "received 4004 (private use) bad; then sent 1000 (OK)"
    );
    assert_eq!(socket.send_text("late").await, Err(closed));
}

/// `websockets` 15.0.1 and `aiohttp` 3.14.5 said this about the same bytes: how it ended, and the error with the code.
#[tokio::test]
async fn a_wrong_goodbye_or_text_ends_as_with_the_python_libraries() {
    let bad_text = (Some("Invalid UTF-8 text message"), 1007);
    let cases: [(&'static [u8], _, _); 12] = [
        (
            b"\x88\x02\x03\xec",
            "sent 1002 (protocol error) invalid status code; no close frame received",
            (Some("Invalid close code: 1004"), 1002),
        ),
        (
            b"\x88\x03\x03\xe8\xff",
            "sent 1007 (invalid frame payload data) invalid start byte at position 0; no close frame received",
            bad_text,
        ),
        // Two things are wrong, and each library sees another one first.
        (
            b"\x88\x03\x03\xec\xc3",
            "sent 1007 (invalid frame payload data) unexpected end of data at position 0; no close frame received",
            (Some("Invalid close code: 1004"), 1002),
        ),
        (
            b"\x88\x01'",
            "sent 1002 (protocol error) close frame too short; no close frame received",
            (Some("Invalid close frame: False 8 b\"'\""), 1002),
        ),
        // `tungstenite` does not know this code.
        (
            b"\x88\x04\x03\xf6ok",
            "received 1014 (bad gateway) ok; then sent 1014 (bad gateway) ok",
            (None, 1014),
        ),
        (
            b"\x88\x00",
            "received 1005 (no status received [internal]); then sent 1005 (no status received [internal])",
            (None, 1006),
        ),
        // The two parts of a letter are in two frames, and then comes a wrong byte.
        (
            b"\x01\x02a\xc3\x80\x03\xa9(\xff",
            "sent 1007 (invalid frame payload data) invalid start byte at position 4; no close frame received",
            bad_text,
        ),
        // `websockets` reads the goodbye before it looks at the text.
        (
            b"\x81\x01\xff\x88\x02\x03\xe8",
            "received 1000 (OK); then sent 1000 (OK)",
            bad_text,
        ),
        // The goodbye comes before the end of a message.
        (
            b"\x01\x01a\x88\x02\x03\xe8",
            "received 1000 (OK); then sent 1002 (protocol error) incomplete fragmented message",
            (None, 1000),
        ),
        // The server says goodbye two times.
        (
            b"\x88\x00\x88\x02\x0f\xa0",
            "received 1005 (no status received [internal]); then sent 1005 (no status received [internal])",
            (None, 4000),
        ),
        (
            b"\x81\x03\xc3(a",
            "sent 1007 (invalid frame payload data) invalid continuation byte at position 0; no close frame received",
            bad_text,
        ),
        (
            b"\x01\x01a\x81\x01\xff",
            "sent 1002 (protocol error) expected a continuation frame; no close frame received",
            (
                Some("The opcode in non-fin frame is expected to be zero, got 1"),
                1002,
            ),
        ),
    ];
    for (bytes, of_websockets, of_aiohttp) in cases {
        let end = async |library| {
            let url = socket_server(bytes, true).await;
            let request = plain(library).build().socket(&url);
            let mut socket = request.open().await.unwrap();
            while socket.next().await.is_some() {}
            socket.closed().await
        };
        assert_eq!(end(Library::Websockets).await.to_string(), of_websockets);
        let closed = end(Library::Aiohttp).await;
        assert_eq!((closed.error.as_deref(), closed.aiohttp_code()), of_aiohttp);
    }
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

/// `websockets` 15.0.1 and `aiohttp` 3.14.5 said this about the same answers.
#[tokio::test]
async fn a_wrong_handshake_has_the_error_of_the_python_library() {
    const RIGHT: &str = "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: KEY";
    let mixed =
        "Upgrade: websocket\r\nConnection: keep-alive, Upgrade\r\nSec-WebSocket-Accept: KEY";
    let other = "Upgrade: h2c/2\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: KEY";
    let odd = "Upgrade: (x)\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: KEY";
    let wrong_key = "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: x";
    let no_key = "Upgrade: websocket\r\nConnection: Upgrade";
    let wrong_connection = "101, message='Invalid connection header'";
    let wrong_upgrade = "101, message='Invalid upgrade header'";
    let wrong_answer = "101, message='Invalid challenge response'";
    for (head, more, class, text, of_aiohttp) in [
        (mixed, "", "", "", wrong_connection),
        (
            other,
            "",
            "InvalidUpgrade",
            "invalid Upgrade header: h2c/2",
            wrong_upgrade,
        ),
        (
            odd,
            "",
            "InvalidHeaderFormat",
            "invalid Upgrade header: expected protocol at 0 in (x)",
            wrong_upgrade,
        ),
        (
            wrong_key,
            "",
            "InvalidHeaderValue",
            "invalid Sec-WebSocket-Accept header: x",
            wrong_answer,
        ),
        (
            no_key,
            "",
            "InvalidHeader",
            "missing Sec-WebSocket-Accept header",
            wrong_answer,
        ),
        (
            RIGHT,
            "Sec-WebSocket-Protocol: q",
            "NegotiationError",
            "unsupported subprotocol: q",
            "",
        ),
        (
            RIGHT,
            "Sec-WebSocket-Protocol: a, b",
            "InvalidHeader",
            "invalid Sec-WebSocket-Protocol header: multiple values: a, b",
            "",
        ),
        (
            RIGHT,
            "Sec-WebSocket-Extensions: a b",
            "InvalidHeaderFormat",
            "invalid Sec-WebSocket-Extensions header: expected comma at 2 in a b",
            "",
        ),
    ] {
        let error = async |library| {
            let url = switching_server(format!("{head}\r\n{more}"), b"", true).await;
            let request = plain(library).build().socket(&url).protocols(["a", "b"]);
            let error = request.open().await.err();
            error.map(|error| (error.class().to_owned(), error.to_string()))
        };
        let class = format!("websockets.exceptions:{class}");
        let expected = (!text.is_empty()).then(|| (class, text.to_owned()));
        assert_eq!(error(Library::Websockets).await, expected);
        let class = "aiohttp.client_exceptions:WSServerHandshakeError".to_owned();
        let expected = (!of_aiohttp.is_empty()).then(|| (class, of_aiohttp.to_owned()));
        assert_eq!(error(Library::Aiohttp).await, expected);
    }
}

mod server {
    use std::{sync::Arc, time::Duration};

    use axum::{
        Router,
        body::Body,
        extract::{ConnectInfo, Path, Request},
        response::{IntoResponse, Response},
        routing::{any, get, post},
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpStream,
        sync::Notify,
        time::{sleep, timeout},
    };

    use crate::{
        client::Options,
        error::Library,
        server::{self, Ends, Writer},
        socket::{Frame, SocketOptions},
    };

    async fn echo(mut request: Request) -> Response {
        let opened = server::socket(
            &mut request,
            Some("b"),
            SocketOptions::new(Library::Websockets),
        );
        let (answer, socket) = match opened {
            Ok(opened) => opened,
            Err(answer) => return answer,
        };
        tokio::spawn(async move {
            let mut socket = socket.await.unwrap();
            while let Some(frame @ (Frame::Text(_) | Frame::Binary(_))) = socket.next().await {
                socket.send(frame).await.unwrap();
            }
        });
        answer
    }

    fn app(left: Arc<Notify>) -> Router {
        Router::new()
            .route(
                "/health",
                get(async || server::json(200, &serde_json::json!({"ok": "é"}))),
            )
            .route(
                "/hooks/{name}",
                post(
                    async |Path(name): Path<String>, body: Body| -> Result<Response, Response> {
                        let body = server::read(body, 1000).await?;
                        Ok(format!("{name} {}", body.len()).into_response())
                    },
                ),
            )
            .route(
                "/slow",
                get(async move || {
                    sleep(Duration::from_millis(100)).await;
                    left.notify_one();
                }),
            )
            .route("/fault", get(async || -> &str { panic!("a fault") }))
            .route(
                "/events",
                get(async || {
                    let (writer, body) = Writer::new();
                    tokio::spawn(async move {
                        for number in 0..3 {
                            writer.write(format!("data: {number}\n\n")).await.unwrap();
                        }
                    });
                    body
                }),
            )
            .route("/echo", any(echo))
            .fallback(async || server::plain(404))
            .method_not_allowed_fallback(async || server::plain(405))
    }

    async fn ask(port: u16, request: &str) -> String {
        let mut wire = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        wire.write_all(request.as_bytes()).await.unwrap();
        let mut answer = String::new();
        wire.read_to_string(&mut answer).await.unwrap();
        answer
    }

    async fn get_path(port: u16, path: &str) -> String {
        ask(
            port,
            &format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"),
        )
        .await
    }

    #[tokio::test]
    async fn answers_as_aiohttp_does() {
        let server = server::start(app(Arc::default()), Some("127.0.0.1"), 0)
            .await
            .unwrap();
        let port = server.port();
        let health = get_path(port, "/health").await;
        assert!(health.starts_with("HTTP/1.1 200 OK\r\n"), "{health}");
        assert!(
            health.contains("\r\nserver: Python/3.14 aiohttp/"),
            "{health}"
        );
        assert!(
            health.ends_with("\r\n\r\n{\"ok\": \"\\u00e9\"}"),
            "{health}"
        );
        let missing = get_path(port, "/none").await;
        assert!(
            missing.starts_with("HTTP/1.1 404 ") && missing.ends_with("404: Not Found"),
            "{missing}"
        );
        let wrong = get_path(port, "/hooks/a").await;
        assert!(
            wrong.contains("\r\nallow: POST\r\n") && wrong.ends_with("405: Method Not Allowed"),
            "{wrong}"
        );
        let fault = get_path(port, "/fault").await;
        assert!(
            fault.ends_with("500 Internal Server Error\n\nServer got itself in trouble"),
            "{fault}"
        );
        let events = get_path(port, "/events").await;
        assert!(
            events.contains("data: 0\n\n") && events.contains("data: 2\n\n"),
            "{events}"
        );
        let hook = "POST /hooks/a%20b HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: 3\r\n\r\nabc";
        assert!(ask(port, hook).await.ends_with("a b 3"));
    }

    #[tokio::test]
    async fn an_old_or_a_wrong_request_gets_the_answer_of_uvicorn() {
        let answer = async |ConnectInfo(ends): ConnectInfo<Ends>| {
            let closes = ends
                .is_old()
                .then_some([(axum::http::header::CONNECTION, "close")]);
            (closes, format!("old: {}", ends.is_old())).into_response()
        };
        let listeners = server::listen(Some("127.0.0.1"), 0, true).await.unwrap();
        let server = server::serve_plain(Router::new().fallback(answer), listeners).unwrap();
        // The first line can come in pieces.
        let mut stream = TcpStream::connect(server.addresses()[0]).await.unwrap();
        stream.write_all(b"GET /a HTTP/1").await.unwrap();
        sleep(Duration::from_millis(50)).await;
        stream.write_all(b".0\r\n\r\n").await.unwrap();
        let mut old = String::new();
        stream.read_to_string(&mut old).await.unwrap();
        assert!(old.starts_with("HTTP/1.1 200 OK\r\n"), "{old}");
        assert!(old.contains("\r\nconnection: close\r\n"), "{old}");
        assert!(old.ends_with("\r\n\r\nold: true"), "{old}");
        let new = "GET / HTTP/1.1\r\nhost: a\r\nconnection: close\r\n\r\n";
        assert!(ask(server.port(), new).await.ends_with("old: false"));

        let wrong = ask(server.port(), "NONSENSE\r\n\r\n").await;
        let (head, body) = wrong.split_once("\r\n\r\n").unwrap();
        let lines: Vec<_> = head
            .lines()
            .filter(|line| !line.starts_with("date: "))
            .collect();
        let wanted = [
            "HTTP/1.1 400 Bad Request",
            "server: uvicorn",
            "content-type: text/plain; charset=utf-8",
            "content-length: 30",
            "connection: close",
        ];
        assert_eq!(
            (&lines[..], body),
            (&wanted[..], "Invalid HTTP request received.")
        );
        server.stop().await;
    }

    #[tokio::test]
    async fn a_large_body_gets_its_answer() {
        let server = server::start(app(Arc::default()), Some("127.0.0.1"), 0)
            .await
            .unwrap();
        let client = Options::new(Library::Httpx).build();
        let request = client.post(&format!("http://127.0.0.1:{}/hooks/a", server.port()));
        let mut reply = request
            .body(crate::body::Body::Bytes(vec![b'x'; 8 << 20].into()))
            .send()
            .await
            .unwrap();
        assert_eq!(reply.status(), 413);
        assert_eq!(
            reply.text().await.unwrap(),
            "Maximum request body size 1000 exceeded."
        );
    }

    #[tokio::test]
    async fn the_work_goes_on_without_the_client_and_the_end_waits_for_it() {
        let left = Arc::new(Notify::new());
        let server = server::start(app(Arc::clone(&left)), None, 0)
            .await
            .unwrap();
        let mut wire = TcpStream::connect(("127.0.0.1", server.port()))
            .await
            .unwrap();
        wire.write_all(b"GET /slow HTTP/1.1\r\nHost: x\r\n\r\n")
            .await
            .unwrap();
        sleep(Duration::from_millis(30)).await;
        drop(wire);
        timeout(Duration::from_secs(5), server.stop())
            .await
            .unwrap();
        timeout(Duration::from_millis(10), left.notified())
            .await
            .unwrap();
        assert!(
            TcpStream::connect(("127.0.0.1", server.port()))
                .await
                .is_err()
        );
    }

    /// Asks the echo for a web socket with this extension. The result is the connection and what the server chose.
    async fn compressed(port: u16, extension: &str) -> (TcpStream, String) {
        let mut wire = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let request = format!(
            "GET /echo HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\
             Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: YWFhYWFhYWFhYWFhYWFhYQ==\r\n\
             Sec-WebSocket-Extensions: {extension}\r\n\r\n"
        );
        wire.write_all(request.as_bytes()).await.unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            head.push(wire.read_u8().await.unwrap());
        }
        let head = String::from_utf8(head).unwrap();
        let mut lines = head.lines();
        let chosen = lines.find_map(|line| line.strip_prefix("sec-websocket-extensions: "));
        let is_open = head.starts_with("HTTP/1.1 101 ");
        let chosen = is_open.then(|| chosen.unwrap_or("nothing").to_owned());
        (wire, chosen.unwrap_or(head))
    }

    #[tokio::test]
    async fn a_server_answers_each_offer_of_compression() {
        let server = server::start(app(Arc::default()), Some("127.0.0.1"), 0);
        let server = server.await.unwrap();
        for (offer, answer) in [
            (
                "permessage-deflate; client_max_window_bits",
                "permessage-deflate; server_max_window_bits=12; client_max_window_bits=12",
            ),
            // Firefox
            (
                "permessage-deflate",
                "permessage-deflate; server_max_window_bits=12",
            ),
            (
                "x-other, permessage-deflate;client_no_context_takeover; server_max_window_bits=\"10\"",
                "permessage-deflate; client_no_context_takeover; server_max_window_bits=10",
            ),
            (
                "permessage-deflate; server_max_window_bits=99, permessage-deflate; server_no_context_takeover",
                "permessage-deflate; server_no_context_takeover; server_max_window_bits=12",
            ),
            ("permessage-deflate; client_max_window_bits=010", "nothing"),
            ("x-other", "nothing"),
        ] {
            assert_eq!(compressed(server.port(), offer).await.1, answer, "{offer}");
        }
        let (_, wrong) = compressed(server.port(), "permessage-deflate; =").await;
        assert!(wrong.starts_with("HTTP/1.1 400 "), "{wrong}");
        server.stop().await;
    }

    #[tokio::test]
    async fn compressed_messages_go_both_ways() {
        let server = server::start(app(Arc::default()), Some("127.0.0.1"), 0);
        let server = server.await.unwrap();
        let client = Options::new(Library::Websockets).build();
        let url = format!("ws://127.0.0.1:{}/echo", server.port());
        let request = client.socket(&url).protocols(["b"]);
        let mut socket = request.open().await.unwrap();
        // No two pieces are the same, so it stays large.
        let mut seed = 1_u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed.to_be_bytes()[0]
        };
        let noise: Vec<u8> = (0..300_000).map(|_| noise()).collect();
        for frame in [
            Frame::Text("é".repeat(200_000)),
            Frame::Text(String::new()),
            Frame::Binary(noise.clone().into()),
            Frame::Text("the same words, the same words".to_owned()),
            Frame::Binary(noise.into()),
        ] {
            socket.send(frame.clone()).await.unwrap();
            let got = socket.next().await;
            let is_same = got.as_ref() == Some(&frame);
            assert!(is_same, "{:?}", socket.sender().end());
        }
        // It opens to more than the server takes.
        socket.send_text("a".repeat(2 << 20)).await.unwrap();
        let end = socket.closed().await;
        let why = "frame exceeds limit of 1048576 bytes".to_owned();
        assert_eq!(end.received, Some((1009, why)));
        server.stop().await;
    }

    #[tokio::test]
    async fn a_compressed_message_can_come_in_frames() {
        let server = server::start(app(Arc::default()), Some("127.0.0.1"), 0);
        let server = server.await.unwrap();
        let (mut wire, _) = compressed(server.port(), "permessage-deflate").await;
        // The example of RFC 7692 in two frames, with a ping between them. The mask changes nothing.
        let hello = [0xf2, 0x48, 0xcd, 0xc9, 0xc9, 0x07, 0x00];
        let mut frames = [&[0x41, 0x83, 0, 0, 0, 0], &hello[..3]].concat();
        frames.extend([0x89, 0x80, 0, 0, 0, 0]);
        frames.extend([&[0x80, 0x84, 0, 0, 0, 0], &hello[3..]].concat());
        // Each byte comes alone.
        for byte in frames {
            wire.write_u8(byte).await.unwrap();
            wire.flush().await.unwrap();
        }
        let mut answer = [0; 11];
        wire.read_exact(&mut answer).await.unwrap();
        assert_eq!(answer[..4], [0x8a, 0, 0xc1, 7]);
        assert_eq!(answer[4..], hello);

        // These bytes are not compressed.
        wire.write_all(&[0xc1, 0x82, 0, 0, 0, 0, 0xff, 0xff])
            .await
            .unwrap();
        let mut end = Vec::new();
        timeout(Duration::from_secs(5), wire.read_buf(&mut end))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(&end[2..], b"\x03\xeadecompression failed");
        server.stop().await;
    }

    #[tokio::test]
    async fn a_web_socket_goes_both_ways() {
        let server = server::start(app(Arc::default()), Some("127.0.0.1"), 0)
            .await
            .unwrap();
        let client = Options::new(Library::Websockets).build();
        let request = client.socket(&format!("ws://127.0.0.1:{}/echo", server.port()));
        let mut socket = request.protocols(["a", "b"]).open().await.unwrap();
        assert_eq!(socket.protocol(), Some("b"));
        socket.send_text("hi").await.unwrap();
        assert_eq!(socket.next().await, Some(Frame::Text("hi".to_owned())));
        assert_eq!(socket.close(1000, "").await.code(), 1000);
        assert!(
            get_path(server.port(), "/echo")
                .await
                .starts_with("HTTP/1.1 400 ")
        );
    }
}

/// The answers of `urllib.request` of Python 3.14.
#[test]
fn a_name_without_a_proxy_counts_for_its_lower_names() {
    let lists = [
        "*", "*,z", "a.b", ".a.b", " A.B , z", "a.b:80", "::1", "[::1]", "b", ".", "", ":", "1",
    ];
    let answers: [(&str, &[usize]); 11] = [
        ("a.b", &[0, 2, 3, 4, 8]),
        ("A.b:80", &[0, 2, 3, 4, 5, 8]),
        ("x.a.b", &[0, 2, 3, 4, 8]),
        ("xa.b", &[0, 8]),
        ("::1", &[0, 6, 11]),
        ("[::1]:80", &[0, 7]),
        ("a.b:", &[0, 2, 3, 4, 8]),
        ("a.b:x", &[0]),
        ("b", &[0, 8]),
        ("", &[0, 9]),
        ("a.b.", &[0, 9]),
    ];
    for (host, expected) in answers {
        let is_in = |place: &usize| is_in_no_proxy(host, lists[*place]);
        let found: Vec<_> = (0..lists.len()).filter(is_in).collect();
        assert_eq!(found, expected, "{host}");
    }

    let variables = [
        ("HTTP_PROXY", "of a client"),
        ("REQUEST_METHOD", "GET"),
        ("HTTPS_PROXY", "large"),
        ("https_proxy", ""),
        ("NO_proxy", "mixed"),
        ("FTP_PROXY", "ftp"),
    ];
    let variables = variables.map(|(name, value)| (name.to_owned(), value.to_owned()));
    let found = all_in_environment(&variables);
    let expected = [("no", "mixed"), ("ftp", "ftp")];
    let expected = expected.map(|(name, value)| (name.to_owned(), value.to_owned()));
    assert_eq!(found, expected.into());
}

#[test]
fn an_address_is_written_as_yarl_writes_it() {
    let cases = [
        (" http://h/a b?q=a b", "http://h/a%20b?q=a+b"),
        (
            "http://h/%41%2f%2B+?q=%41%2f%2B+%20",
            "http://h/A%2F%2B+?q=A/%2B+%20",
        ),
        ("http://h/a%zz%?%%41%4", "http://h/a%25zz%25?%25A%254"),
        (
            "http://h/ä%c3%a4[|]?ä=[|]'",
            "http://h/%C3%A4%C3%A4%5B%7C%5D?%C3%A4=%5B%7C%5D'",
        ),
        ("http://u:p@h?#", "http://u:p@h"),
        ("//h/x y", "//h/x%20y"),
        ("x y?z y#a b", "x%20y?z+y#a%20b"),
        ("http://h/x?to=http://a b", "http://h/x?to=http://a+b"),
    ];
    for (text, written) in cases {
        assert_eq!(address::of_yarl(text).as_deref(), Some(written));
    }
    assert_eq!(address::of_yarl("http://a\\@b/"), None);
    assert_eq!(address::shown("http://u:p@h"), "http://h");
    assert_eq!(address::shown("http://u:p@h/a/..#b c"), "http://h/#b%20c");
}
