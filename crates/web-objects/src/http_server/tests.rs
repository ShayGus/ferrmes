use std::sync::Mutex;

use ferrmes_net::{body::Body, client::Options, error::Library};
use ferrmes_objects::{Args, Names, Native, Result, Val, World};
use hyper::Method;
use tokio::time::{Duration, sleep};

use crate::common::lock;

/// What the handlers saw at their end.
static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

async fn tell(world: &World, on: &Val, path: &str, args: Args) -> Result {
    let (owner, name) = path.rsplit_once('.').unwrap_or(("", path));
    let owner = if owner.is_empty() {
        on.clone()
    } else {
        world.get(on, owner).await?
    };
    world.call(&owner, name, args).await
}

/// The methods that a class of Hermes adds.
const METHODS: Names = &[
    (
        "http.server:BaseHTTPRequestHandler.log_message",
        Native::Function(|args, _| {
            Box::pin(async move {
                let line = args.items[1..].iter().map(Val::to_text).collect::<Vec<_>>();
                lock(&SEEN).push(line.join("|"));
                Ok(Val::None)
            })
        }),
    ),
    (
        "http.server:BaseHTTPRequestHandler.do_POST",
        Native::Function(|args, world| {
            Box::pin(async move {
                let me = &args.items[0];
                let kind = Args::new(["content-TYPE".into()]);
                let kind = tell(world, me, "headers.get", kind).await?.to_text();
                let first = tell(world, me, "rfile.read", Args::new([3.into()])).await?;
                let rest = tell(world, me, "rfile.read", Args::default()).await?;
                let path = world.get(me, "path").await?.to_text();
                let text = format!("{path} {kind} {} {}", first.repr(), rest.repr());
                tell(world, me, "send_response", Args::new([201.into()])).await?;
                let length = ["Content-Length".into(), text.len().to_string().into()];
                tell(world, me, "send_header", Args::new(length)).await?;
                tell(world, me, "end_headers", Args::default()).await?;
                let text = Val::Bytes(text.as_bytes().into());
                tell(world, me, "wfile.write", Args::new([text])).await
            })
        }),
    ),
    (
        "http.server:BaseHTTPRequestHandler.do_GET",
        Native::Function(|args, world| {
            Box::pin(async move {
                let me = &args.items[0];
                tell(world, me, "send_response", Args::new([200.into()])).await?;
                tell(world, me, "end_headers", Args::default()).await?;
                loop {
                    let piece = Args::new([Val::Bytes((*b": alive\n\n").into())]);
                    if let Err(error) = tell(world, me, "wfile.write", piece).await {
                        lock(&SEEN).push(error.class().to_owned());
                        return Ok(Val::None);
                    }
                    sleep(Duration::from_millis(5)).await;
                }
            })
        }),
    ),
];

#[tokio::test]
async fn a_handler_reads_a_request_and_writes_its_answer() {
    let names = ferrmes_stdlib::NAMES.iter().copied().chain([METHODS]);
    let world = World::new(crate::names().chain(names));
    let handler = world.function("http.server:BaseHTTPRequestHandler");
    let address = Val::tuple(["127.0.0.1".into(), 0.into()]);
    let class = world.function("http.server:ThreadingHTTPServer");
    let server = world
        .run(&class, Args::new([address, handler]))
        .await
        .unwrap();
    let Val::Tuple(address) = world.get(&server, "server_address").await.unwrap() else {
        panic!("an address has two parts");
    };
    let url = format!("http://127.0.0.1:{}/a/%20?b=c", address[1].to_text());
    let (own, there) = (server.clone(), world.clone());
    let work =
        tokio::spawn(async move { tell(&there, &own, "serve_forever", Args::default()).await });

    let client = Options::new(Library::Websockets).build();
    let ask = async |method: Method, body: &str| {
        let body = Body::Bytes(body.to_owned().into());
        let request = client.request(method, &url).header("Content-Type", "x/y");
        request.body(body).send().await.unwrap()
    };
    let mut reply = ask(Method::POST, "question").await;
    assert_eq!(reply.status(), 201);
    let text = reply.text().await.unwrap();
    assert_eq!(text, "/a/%20?b=c x/y b'que' b'stion'");
    let mut reply = ask(Method::PUT, "").await;
    assert_eq!(reply.status(), 501);
    let page = reply.text().await.unwrap();
    assert!(
        page.contains("<p>Message: Unsupported method ('PUT').</p>"),
        "{page}"
    );

    // The handler hears that the client left.
    let reply = ask(Method::GET, "").await;
    drop(reply);
    let is_gone = || {
        lock(&SEEN)
            .last()
            .is_some_and(|last| last == "builtins:BrokenPipeError")
    };
    while !is_gone() {
        sleep(Duration::from_millis(5)).await;
    }
    tell(&world, &server, "shutdown", Args::default())
        .await
        .unwrap();
    work.await.unwrap().unwrap();
    tell(&world, &server, "server_close", Args::default())
        .await
        .unwrap();
    let sent = client.get(&url).send().await;
    assert!(sent.is_err());
    let line = r#""%s" %s %s|POST /a/%20?b=c HTTP/1.1|201|-"#;
    assert_eq!(lock(&SEEN)[0], line);
}
