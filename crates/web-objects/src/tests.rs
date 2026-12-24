use ferrmes_objects::{Args, Result, Val, World};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

use crate::record::field;

/// Gives this answer to each connection, and its request to nobody.
async fn server(answer: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut wire, _)) = listener.accept().await {
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                head.push(wire.read_u8().await.unwrap());
            }
            wire.write_all(answer.as_bytes()).await.unwrap();
        }
    });
    format!("http://{address}/a")
}

fn world() -> World {
    World::new(crate::names())
}

async fn make(world: &World, name: &str, args: Args) -> Val {
    let class = world.name(name).unwrap();
    world.call(&class, "__call__", args).await.unwrap()
}

/// `await object.name(...)`
async fn wait(world: &World, object: &Val, name: &str, args: Args) -> Result {
    world.wait(world.call(object, name, args).await?).await
}

const JSON: &str =
    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 8\r\n\r\n{\"a\": 1}";
const MISSING: &str =
    "HTTP/1.1 404 Not Found\r\nContent-Type: text/html\r\nContent-Length: 2\r\n\r\nno";

#[tokio::test]
async fn aiohttp_reads_json() {
    let world = world();
    let url = server(JSON).await;
    let session = make(&world, "aiohttp.client:ClientSession", Args::default()).await;
    let opening = world
        .call(&session, "get", Args::new([url.into()]))
        .await
        .unwrap();
    let response = wait(&world, &opening, "__aenter__", Args::default())
        .await
        .unwrap();
    assert_eq!(field(&response, "status").int(), Some(200));
    let value = wait(&world, &response, "json", Args::default())
        .await
        .unwrap();
    assert_eq!(value.repr(), "{'a': 1}");
    wait(&world, &opening, "__aexit__", Args::default())
        .await
        .unwrap();
}

#[tokio::test]
async fn aiohttp_refuses_json_of_another_type() {
    let world = world();
    let url = server(MISSING).await;
    let session = make(&world, "aiohttp.client:ClientSession", Args::default()).await;
    let response = wait(&world, &session, "get", Args::new([url.as_str().into()]))
        .await
        .unwrap();
    let error = wait(&world, &response, "json", Args::default())
        .await
        .err()
        .unwrap();
    assert_eq!(error.class(), "aiohttp.client_exceptions:ContentTypeError");
    let error = world
        .call(&response, "raise_for_status", Args::default())
        .await
        .err()
        .unwrap();
    assert_eq!(
        error.text(),
        format!("404, message='Not Found', url='{url}'")
    );
}

#[tokio::test]
async fn httpx_raises_for_a_status() {
    let world = world();
    let url = server(MISSING).await;
    let client = make(&world, "httpx:AsyncClient", Args::default()).await;
    let response = wait(&world, &client, "get", Args::new([url.as_str().into()]))
        .await
        .unwrap();
    assert_eq!(field(&response, "text").text(), Some("no"));
    let error = world
        .call(&response, "raise_for_status", Args::default())
        .await
        .err()
        .unwrap();
    assert!(
        error
            .text()
            .starts_with(&format!("Client error '404 Not Found' for url '{url}'\n"))
    );
    assert_eq!(
        field(&field(&error.into(), "response"), "status_code").int(),
        Some(404)
    );
}

#[tokio::test]
async fn an_error_of_a_hook_stops_the_redirect() {
    let world = world();
    let url = server(
        "HTTP/1.1 302 Found\r\nLocation: http://169.254.169.254/\r\nContent-Length: 0\r\n\r\n",
    )
    .await;
    let hook = Val::object(Refuses);
    let hooks = Val::from_json(serde_json::json!({"response": []}));
    if let Val::Dict(hooks) = &hooks {
        hooks.put("response", Val::tuple([hook]));
    }
    let args = Args::default()
        .with("event_hooks", hooks)
        .with("follow_redirects", true);
    let client = make(&world, "httpx:AsyncClient", args).await;
    let error = wait(&world, &client, "get", Args::new([url.into()]))
        .await
        .err()
        .unwrap();
    assert_eq!(
        (error.class(), error.text().as_str()),
        ("builtins:ValueError", "Blocked redirect")
    );
}

struct Refuses;

impl ferrmes_objects::Object for Refuses {
    fn class(&self) -> &'static str {
        "builtins:function"
    }

    fn call<'a>(
        self: std::sync::Arc<Self>,
        _: &'a str,
        _: Args,
        world: &'a World,
    ) -> futures_util::future::BoxFuture<'a, Result> {
        let refusal = async {
            Err(ferrmes_objects::Error::new(
                "builtins:ValueError",
                "Blocked redirect",
            ))
        };
        Box::pin(async move { Ok(world.later(refusal)) })
    }
}
