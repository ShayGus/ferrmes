use std::sync::{Arc, Mutex};

use ferrmes_net::{
    body::Body,
    client::{Client, Options},
    error::Library,
    server::{
        self,
        axum::{self, Router, body::to_bytes, extract::Request, response::IntoResponse as _},
    },
    socket::{Frame, Socket, SocketOptions},
};
use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpStream, UnixListener},
};

use super::{message, part, proxies};
use crate::common::lock;

/// What the application got at the end of its connections.
type Seen = Arc<Mutex<Vec<String>>>;

/// An application of Python with some addresses.
struct App(Seen);

impl App {
    async fn answer(&self, world: &World, args: Args) -> Result {
        let [scope, receive, send] = [0, 1, 2].map(|place| args.items[place].clone());
        let receive = async || world.run(&receive, Args::default()).await;
        let send = async |message: Val| world.run(&send, Args::new([message])).await;
        let start = || message("http.response.start", [("status", 200.into())]);
        let piece = |text: &str, more: bool| {
            let body = Val::Bytes(text.as_bytes().into());
            let fields = [("body", body), ("more_body", more.into())];
            message("http.response.body", fields)
        };
        let path = part(&scope, "path").unwrap_or_default().to_text();
        match path.as_str() {
            "/client" => {
                let shown = ["client", "scheme"].map(|name| part(&scope, name).unwrap_or_default());
                send(start()).await?;
                send(piece(&Val::tuple(shown).repr(), false)).await
            }
            "/body" => {
                send(start()).await?;
                loop {
                    let next = receive().await?;
                    let is_last = !part(&next, "more_body").is_some_and(|more| more.is_true());
                    let body = part(&next, "body").unwrap_or_default().repr();
                    send(piece(&body, !is_last)).await?;
                    if is_last {
                        return Ok(Val::None);
                    }
                }
            }
            "/fault" => Err(Error::new("builtins:ValueError", "no")),
            "/fault/late" => {
                send(start()).await?;
                send(piece("half", true)).await?;
                Err(Error::new("builtins:ValueError", "no"))
            }
            "/refuse" => send(message("websocket.close", [])).await,
            "/sleep" => {
                send(start()).await?;
                send(piece("first", true)).await?;
                let sleep = world.function("asyncio:sleep");
                let result = world.run(&sleep, Args::new([60.into()])).await;
                let end = result
                    .as_ref()
                    .map_or_else(|error| error.class().to_owned(), Val::repr);
                lock(&self.0).push(end);
                result
            }
            _ => {
                receive().await?;
                send(message("websocket.accept", [])).await?;
                loop {
                    let next = receive().await?;
                    let Some(text) = part(&next, "text") else {
                        lock(&self.0).push(next.repr());
                        return Ok(Val::None);
                    };
                    send(message("websocket.send", [("text", text)])).await?;
                }
            }
        }
    }
}

impl Object for App {
    fn class(&self) -> &'static str {
        "builtins:function"
    }

    fn call<'a>(
        self: Arc<Self>,
        _: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        let own = world.clone();
        let work = world.later(async move { self.answer(&own, args).await });
        Box::pin(async move { Ok(work) })
    }
}

/// The web app of the Python program.
struct Remote;

impl Object for Remote {
    fn class(&self) -> &'static str {
        "fastapi.applications:FastAPI"
    }

    fn is_outside(&self) -> bool {
        true
    }
}

/// The server that the Python program starts for its app. It says what it hears of a request, or gives the text of a web
/// socket back.
const AGENT: Names = &[(
    "ferrmes_agent:serve_dashboard",
    Native::Function(|args, world| {
        Box::pin(async move {
            let listener = UnixListener::bind(args.text(0, "path")?).unwrap();
            let answer = async |mut request: Request| {
                if !server::wants_socket(&request) {
                    let about = request.headers().get_all("x-ferrmes-scope").iter();
                    let about: Vec<_> = about.map(|about| about.to_str().unwrap()).collect();
                    let about = format!("{} {}", request.uri(), about.join(" and "));
                    let body = to_bytes(request.into_body(), usize::MAX).await.unwrap();
                    let body = String::from_utf8_lossy(&body);
                    return format!("{about} {body}").into_response();
                }
                let options = SocketOptions::new(Library::Websockets);
                let (answer, opening) = server::socket(&mut request, None, options).unwrap();
                tokio::spawn(async move {
                    let mut socket = opening.await.unwrap();
                    while let Some(frame) = socket.next().await {
                        match frame {
                            Frame::Text(text) if text == "end" => {
                                socket.close(4002, "over").await;
                            }
                            frame => socket.send(frame).await.unwrap(),
                        }
                    }
                });
                answer
            };
            let app = Router::new().fallback(answer);
            tokio::spawn(async move { axum::serve(listener, app).await });
            Ok(world.later(async { Ok(Val::None) }))
        })
    }),
)];

/// A running listener.
struct Listener {
    world: World,
    server: Val,
    sockets: Val,
    place: String,
    seen: Seen,
}

impl Listener {
    async fn start(is_behind_proxy: bool) -> Self {
        let seen = Seen::default();
        let app = Val::object(App(Arc::clone(&seen)));
        Self::of(app, seen, is_behind_proxy).await
    }

    async fn of(app: Val, seen: Seen, is_behind_proxy: bool) -> Self {
        let names = ferrmes_stdlib::NAMES.iter().copied().chain([AGENT]);
        let world = World::new(crate::names().chain(names));
        let socket = world.function("socket:socket");
        let socket = world.run(&socket, Args::default()).await.unwrap();
        let host = || Val::from("127.0.0.1");
        let address = Args::new([Val::tuple([host(), 0.into()])]);
        world.call(&socket, "bind", address).await.unwrap();
        let address = world.call(&socket, "getsockname", Args::default()).await;
        let Val::Tuple(address) = address.unwrap() else {
            panic!("an address has two parts");
        };
        let args = Args::new([app, host(), 0.into()])
            .with("auth_required", is_behind_proxy)
            .with("timeout_graceful_shutdown", 0.2);
        let build = world.function("hermes_cli.web_server_lifecycle:build_listener_server");
        let Val::Tuple(made) = world.run(&build, args).await.unwrap() else {
            panic!("the function gives the settings and the server");
        };
        world.call(&made[0], "load", Args::default()).await.unwrap();
        let listener = Self {
            world,
            server: made[1].clone(),
            sockets: [socket].into_iter().collect(),
            place: format!("127.0.0.1:{}", address[1].to_text()),
            seen,
        };
        listener.tell("startup").await;
        listener
    }

    async fn tell(&self, what: &str) {
        let args = Args::default().with("sockets", self.sockets.clone());
        let work = self.world.call(&self.server, what, args).await.unwrap();
        self.world.wait(work).await.unwrap();
    }

    async fn get(&self, path: &str) -> (u16, String) {
        let mut reply = client()
            .post(&format!("http://{}{path}", self.place))
            .header("X-Forwarded-For", "9.9.9.9, 127.0.0.1")
            .header("X-Forwarded-Proto", "https")
            .header("X-Ferrmes-Scope", r#"{"client": ["127.0.0.1", 1]}"#)
            .body(Body::Bytes("question".into()))
            .send()
            .await
            .unwrap();
        (reply.status(), reply.text().await.unwrap())
    }

    async fn socket(&self) -> Socket {
        let url = format!("ws://{}/talk", self.place);
        client().socket(&url).open().await.unwrap()
    }
}

fn client() -> Client {
    Options::new(Library::Websockets).build()
}

#[tokio::test]
async fn an_application_answers_in_pieces() {
    let listener = Listener::start(false).await;
    let (status, text) = listener.get("/body").await;
    assert_eq!(status, 200);
    assert!(text.starts_with("b'question'"), "{text}");
    // Only the listener that asks for a sign-in can stand behind a proxy.
    let (_, client) = listener.get("/client").await;
    assert!(
        client.starts_with("(('127.0.0.1', ") && client.ends_with("'http')"),
        "{client}"
    );
    let listener = Listener::start(true).await;
    let client = (200, "(('9.9.9.9', 0), 'https')".to_owned());
    assert_eq!(listener.get("/client").await, client);
}

#[tokio::test]
async fn an_error_never_looks_like_a_whole_answer() {
    let listener = Listener::start(false).await;
    let fault = (500, "Internal Server Error".to_owned());
    assert_eq!(listener.get("/fault").await, fault);
    let url = format!("http://{}/fault/late", listener.place);
    let mut reply = client().get(&url).send().await.unwrap();
    assert!(reply.text().await.is_err());
}

#[tokio::test]
async fn a_web_socket_talks_until_one_side_says_goodbye() {
    let listener = Listener::start(false).await;
    let mut socket = listener.socket().await;
    socket.send_text("hello").await.unwrap();
    assert!(matches!(socket.next().await, Some(Frame::Text(text)) if text == "hello"));
    socket.close(4001, "enough").await;
    listener.tell("shutdown").await;
    let end = "{'type': 'websocket.disconnect', 'code': 4001, 'reason': 'enough'}";
    assert_eq!(*lock(&listener.seen), [end]);
    let url = format!("ws://{}/refuse", listener.place);
    assert!(client().socket(&url).open().await.is_err());
}

#[tokio::test]
async fn an_old_request_gets_an_answer_and_the_connection_closes() {
    let listener = Listener::start(false).await;
    let mut wire = TcpStream::connect(&listener.place).await.unwrap();
    let request = b"POST /body HTTP/1.0\r\nContent-Length: 1\r\n\r\na";
    wire.write_all(request).await.unwrap();
    let mut answer = String::new();
    wire.read_to_string(&mut answer).await.unwrap();
    assert!(answer.starts_with("HTTP/1.1 200 OK\r\n"), "{answer}");
    assert!(answer.contains("\r\nconnection: close\r\n"), "{answer}");
}

#[tokio::test]
async fn only_a_web_socket_with_a_login_is_compressed() {
    for must_sign_in in [false, true] {
        let listener = Listener::start(must_sign_in).await;
        let mut wire = TcpStream::connect(&listener.place).await.unwrap();
        let request = "GET /talk HTTP/1.1\r\nHost: a\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\
                       Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: YWFhYWFhYWFhYWFhYWFhYQ==\r\n\
                       Sec-WebSocket-Extensions: permessage-deflate\r\n\r\n";
        wire.write_all(request.as_bytes()).await.unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            head.push(wire.read_u8().await.unwrap());
        }
        let head = String::from_utf8(head).unwrap();
        let chosen = "sec-websocket-extensions: permessage-deflate; server_max_window_bits=12";
        assert_eq!(head.contains(chosen), must_sign_in, "{head}");
        // This text is not UTF-8. The client gets the code 1007 and no reason.
        let wrong = [0x81, 0x82, 0, 0, 0, 0, 0xff, 0xff];
        wire.write_all(&wrong).await.unwrap();
        let mut end = Vec::new();
        wire.read_to_end(&mut end).await.unwrap();
        assert_eq!(end, [0x88, 2, 0x03, 0xef]);
        listener.tell("shutdown").await;
        let end = "{'type': 'websocket.disconnect', 'code': 1007, 'reason': ''}";
        assert_eq!(*lock(&listener.seen), [end]);
    }
}

#[tokio::test]
async fn the_end_of_the_server_ends_all_work() {
    let listener = Listener::start(false).await;
    let socket = listener.socket().await;
    let url = format!("http://{}/sleep", listener.place);
    let _reply = client().get(&url).send().await.unwrap();
    listener.tell("shutdown").await;
    assert_eq!(socket.closed().await.code(), 1012);
    let mut seen = lock(&listener.seen).clone();
    seen.sort();
    let gone = "{'type': 'websocket.disconnect', 'code': 1012}";
    assert_eq!(seen, ["asyncio.exceptions:CancelledError", gone]);
}

#[tokio::test]
async fn the_app_of_the_agent_gets_each_request_as_it_is() {
    let listener = Listener::of(Val::object(Remote), Seen::default(), true).await;
    let (status, text) = listener.get("/a//b%2Fc?x=%20").await;
    assert_eq!(status, 200);
    // The client cannot say who it is.
    let (address, about) = text.split_once(' ').unwrap();
    assert_eq!(address, "/a//b%2Fc?x=%20");
    let about = about.strip_suffix(" question").unwrap();
    let about: serde_json::Value = serde_json::from_str(about).unwrap();
    assert_eq!(about["client"], serde_json::json!(["9.9.9.9", 0]));
    assert_eq!(about["scheme"], "https");
    // Most clients do not send such an address, and the app itself must see it.
    let mut stream = TcpStream::connect(&listener.place).await.unwrap();
    let request = b"GET /a/../b HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n";
    stream.write_all(request).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    assert!(answer.contains("\r\n/a/../b {"), "{answer}");
    let mut socket = listener.socket().await;
    socket.send_text("hello").await.unwrap();
    assert!(matches!(socket.next().await, Some(Frame::Text(text)) if text == "hello"));
    socket.send_text("end").await.unwrap();
    let end = socket.closed().await;
    assert_eq!((end.code(), end.reason()), (4002, "over"));
}

#[test]
fn a_proxy_is_an_address_or_a_part_of_the_network() {
    let shown = |text| proxies::network(text).map(|net| net.to_string());
    assert_eq!(shown("10.1.2.3").as_deref(), Some("10.1.2.3/32"));
    assert_eq!(shown("10.0.0.0/255.0.0.0").as_deref(), Some("10.0.0.0/8"));
    assert_eq!(shown("fd00::/8").as_deref(), Some("fd00::/8"));
    for wrong in ["*", "0.0.0.0/0", "::/0", "proxy.example", "10.0.0.0/33"] {
        assert_eq!(shown(wrong), None, "{wrong}");
    }
}
