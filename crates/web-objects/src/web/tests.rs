use std::sync::{Arc, Mutex};

use ferrmes_net::{body::Body, client::Options, error::Library};
use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use hyper::Method;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

use crate::{common::lock, record::field};

type Work = BoxFuture<'static, Result>;
type Code = fn(World, Val, Val) -> Work;

/// A function of Hermes: the store, its first argument and its `handler=`.
struct Function(Code);

impl Object for Function {
    fn class(&self) -> &'static str {
        "builtins:function"
    }

    fn call<'a>(
        self: Arc<Self>,
        _: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        let next = args.named("handler").cloned().unwrap_or_default();
        let work = (self.0)(world.clone(), args.items[0].clone(), next);
        Box::pin(async move { Ok(world.later(work)) })
    }
}

async fn make(world: &World, name: &str, args: Args) -> Result {
    let class = world.name(&format!("aiohttp.web:{name}"))?;
    world.call(&class, "__call__", args).await
}

async fn wait(world: &World, object: &Val, name: &str, args: Args) -> Result {
    world.wait(world.call(object, name, args).await?).await
}

/// An application with these addresses, and what answers from it.
async fn app(between: &[Code], routes: &[(&str, &str, Code)]) -> (World, Val, String) {
    let world = World::new(crate::names());
    let between: Val = between
        .iter()
        .map(|function| Val::object(Function(*function)))
        .collect();
    let args = Args::default()
        .with("client_max_size", 9)
        .with("middlewares", between);
    let app = make(&world, "Application", args).await.unwrap();
    for (method, path, handler) in routes {
        let args = [
            (*method).into(),
            (*path).into(),
            Val::object(Function(*handler)),
        ];
        world
            .call(&field(&app, "router"), "add_route", Args::new(args))
            .await
            .unwrap();
    }
    let runner = make(&world, "AppRunner", Args::new([app])).await.unwrap();
    wait(&world, &runner, "setup", Args::default())
        .await
        .unwrap();
    let args = Args::new([runner.clone(), "127.0.0.1".into(), 0.into()]);
    let site = make(&world, "TCPSite", args).await.unwrap();
    wait(&world, &site, "start", Args::default()).await.unwrap();
    let port = field(&site, "port").to_text();
    (world, runner, format!("http://127.0.0.1:{port}"))
}

/// The status, the text and the header `X-Seen` of the answer.
async fn ask(method: Method, url: &str, body: &str) -> (u16, String, bool) {
    let client = Options::new(Library::Aiohttp).build();
    let request = client
        .request(method, url)
        .body(Body::Bytes(body.to_owned().into()));
    let mut reply = request.send().await.unwrap();
    let seen = reply.headers().contains_key("x-seen");
    let text = reply.text().await.unwrap();
    (reply.status(), text, seen)
}

fn echo(world: World, request: Val, _: Val) -> Work {
    Box::pin(async move {
        let body = wait(&world, &request, "text", Args::default()).await?;
        let parts = field(&request, "match_info");
        let answer: Val = [("body", body), ("parts", parts)].into_iter().collect();
        make(
            &world,
            "json_response",
            Args::new([answer]).with("status", 201),
        )
        .await
    })
}

#[tokio::test]
async fn the_nearest_route_answers() {
    let seen = |world: World, request: Val, next: Val| -> Work {
        Box::pin(async move {
            // Two keys with the same name are two places.
            let class = world.name("aiohttp.web_request:RequestKey")?;
            let key = Args::new(["seen".into()]);
            let (key, other) = (key.clone(), world.run(&class, key).await?);
            let key = world.run(&class, key).await?;
            let args = Args::new([key.clone(), "yes".into()]);
            world.call(&request, "__setitem__", args).await?;
            let args = Args::new([other, "no".into()]);
            assert_eq!(world.call(&request, "get", args).await?.to_text(), "no");
            let kept = world.call(&request, "get", Args::new([key])).await?;

            let answer = world.run(&next, Args::new([request])).await?;
            let args = Args::new(["X-Seen".into(), kept]);
            world
                .call(&field(&answer, "headers"), "setdefault", args)
                .await?;
            Ok(answer)
        })
    };
    let routes = [
        ("POST", "/hooks/{name}", echo as _),
        ("*", "/{profile}/{tail:.*}", echo as _),
    ];
    let (_world, _runner, url) = app(&[seen], &routes).await;
    let named = r#"{"body": "hi", "parts": {"name": "a b"}}"#.to_owned();
    assert_eq!(
        ask(Method::POST, &format!("{url}/hooks/a%20b"), "hi").await,
        (201, named, true)
    );
    let rest = r#"{"body": "", "parts": {"profile": "hooks", "tail": "x/y"}}"#.to_owned();
    assert_eq!(
        ask(Method::PUT, &format!("{url}/hooks/x/y"), "").await,
        (201, rest, true)
    );
    let missing = (404, "404: Not Found".to_owned(), false);
    assert_eq!(
        ask(Method::POST, &format!("{url}/hooks"), "").await,
        missing
    );
}

#[tokio::test]
async fn a_large_body_is_an_error_that_hermes_can_catch() {
    let catches = |world: World, request: Val, next: Val| -> Work {
        Box::pin(async move {
            let error = world.run(&next, Args::new([request])).await.err().unwrap();
            assert!(world.comes_from(error.class(), "aiohttp.web_exceptions:HTTPException"));
            let text = field(&error.into(), "text");
            make(
                &world,
                "Response",
                Args::default().with("status", 413).with("text", text),
            )
            .await
        })
    };
    let (_world, _runner, url) = app(&[catches], &[("POST", "/", echo)]).await;
    let text = "Maximum request body size 9 exceeded.".to_owned();
    assert_eq!(
        ask(Method::POST, &url, "0123456789").await,
        (413, text, false)
    );
}

/// What a handler saw after its client went away.
static SEEN: Mutex<Option<Error>> = Mutex::new(None);

#[tokio::test]
async fn a_handler_sees_that_the_client_left() {
    let events = |world: World, request: Val, _: Val| -> Work {
        Box::pin(async move {
            let answer = make(&world, "StreamResponse", Args::default()).await?;
            wait(&world, &answer, "prepare", Args::new([request])).await?;
            loop {
                let piece = Args::new([b"data: 1\n\n".to_vec().into()]);
                if let Err(error) = wait(&world, &answer, "write", piece).await {
                    *lock(&SEEN) = Some(error);
                    return Ok(answer);
                }
            }
        })
    };
    let (world, runner, url) = app(&[], &[("GET", "/", events)]).await;
    let client = Options::new(Library::Aiohttp).build();
    let mut reply = client.get(&url).send().await.unwrap();
    assert!(
        reply
            .chunk()
            .await
            .unwrap()
            .unwrap()
            .starts_with(b"data: 1")
    );
    drop((reply, client));
    wait(&world, &runner, "cleanup", Args::default())
        .await
        .unwrap();
    let error = lock(&SEEN).take().unwrap();
    assert_eq!(
        error.class(),
        "aiohttp.client_exceptions:ClientConnectionResetError"
    );
}

#[tokio::test]
async fn a_client_sends_all_of_a_body_that_nobody_reads() {
    let refuse = |world: World, _: Val, _: Val| -> Work {
        Box::pin(async move { make(&world, "Response", Args::default().with("status", 401)).await })
    };
    let (_world, _runner, url) = app(&[], &[("POST", "/", refuse)]).await;
    let mut wire = TcpStream::connect(&url["http://".len()..]).await.unwrap();
    let body = vec![b'a'; 20_000_000];
    let head = format!(
        "POST / HTTP/1.1\r\nHost: a\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    wire.write_all(head.as_bytes()).await.unwrap();
    wire.write_all(&body).await.unwrap();
    let mut answer = String::new();
    wire.read_to_string(&mut answer).await.unwrap();
    assert!(answer.starts_with("HTTP/1.1 401"));
}
