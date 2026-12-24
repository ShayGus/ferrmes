use ferrmes_net::server::axum::{self, Router};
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
    World::new(crate::names().chain(ferrmes_stdlib::NAMES.iter().copied()))
}

async fn make(world: &World, name: &str, args: Args) -> Val {
    let class = world.name(name).unwrap();
    world.call(&class, "__call__", args).await.unwrap()
}

/// `await object.name(...)`
async fn wait(world: &World, object: &Val, name: &str, args: Args) -> Result {
    world.wait(world.call(object, name, args).await?).await
}

/// Gives each request back as the text of its answer.
async fn mirror() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = Router::new().fallback(async |body: String| body);
    tokio::spawn(async move { axum::serve(listener, app).await });
    format!("http://{address}/")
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
async fn aiohttp_shows_an_address_without_its_login() {
    let world = world();
    let host = server(MISSING).await.replacen("http://", "", 1);
    let session = make(&world, "aiohttp.client:ClientSession", Args::default()).await;
    let url = format!("http://me:secret@{host}/a b?q=a b#c d");
    let opening = world.call(&session, "get", Args::new([url.into()])).await;
    let response = wait(&world, &opening.unwrap(), "__aenter__", Args::default())
        .await
        .unwrap();
    let url = format!("http://{host}/a%20b?q=a+b");
    assert_eq!(field(&response, "url").to_text(), url);
    let error = world
        .call(&response, "raise_for_status", Args::default())
        .await
        .unwrap_err();
    let shown = format!("404, message='Not Found', url='{url}#c%20d'");
    assert_eq!(error.text(), shown);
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
async fn a_request_takes_an_open_file() {
    let world = world();
    let url = mirror().await;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("note.txt");
    std::fs::write(&path, "in the file").unwrap();
    let open = async || {
        let args = Args::new([path.to_str().unwrap().into(), "rb".into()]);
        let open = world.function("builtins:open");
        world.run(&open, args).await.unwrap()
    };
    let session = make(&world, "aiohttp.client:ClientSession", Args::default()).await;
    let client = make(&world, "httpx:AsyncClient", Args::default()).await;
    let form = make(&world, "aiohttp:FormData", Args::default()).await;
    let field_of_form = Args::new(["file".into(), open().await]).with("filename", "b.txt");
    let added = world.call(&form, "add_field", field_of_form).await;
    added.unwrap();
    let url = || Args::new([url.as_str().into()]);
    let file = open().await;
    let files = [("file", Val::tuple(["b.txt".into(), open().await]))];
    let files: Val = files.into_iter().collect();
    for (client, args, is_form) in [
        (&session, url().with("data", file), false),
        (&session, url().with("data", form), true),
        (&client, url().with("content", open().await), false),
        (&client, url().with("files", files), true),
    ] {
        let answer = wait(&world, client, "post", args).await.unwrap();
        let text = match field(&answer, "text") {
            Val::Text(text) => text.to_string(),
            _ => wait(&world, &answer, "text", Args::default())
                .await
                .unwrap()
                .to_text(),
        };
        assert!(text.contains("in the file"), "{text}");
        assert_eq!(text.contains("filename=\"b.txt\""), is_form, "{text}");
    }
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

/// `utils.url_safety` of Hermes 1.0.8 gives these answers.
#[test]
fn a_link_leads_only_to_public_addresses() {
    for (address, is_public) in [
        ("8.8.8.8", true),
        ("2606:4700::1111", true),
        ("192.0.0.9", true),
        ("0.0.0.0", false),
        ("127.0.0.1", false),
        ("10.0.0.1", false),
        ("169.254.169.254", false),
        ("100.64.0.1", false),
        ("::1", false),
        ("::ffff:10.0.0.1", false),
        ("64:ff9b::a00:1", false),
        ("2002:a00:1::", false),
    ] {
        let refusal = crate::url_safety::refusal(address.parse().unwrap(), false, &[]);
        assert_eq!(refusal.is_none(), is_public, "{address}");
    }
}

/// `utils.url_safety` of Hermes 1.0.8 gives these answers.
#[tokio::test]
async fn an_address_that_can_be_read_in_two_ways_is_not_safe() {
    let world = world();
    for url in [
        "http://a@8.8.8.8/",
        "http://metadata.google.internal/",
        "http:///a",
        "ftp://8.8.8.8/",
        "file:///etc/passwd",
        "",
    ] {
        let args = Args::new([url.into()]);
        let answer = make(&world, "utils.url_safety:is_safe_url", args).await;
        assert!(!answer.is_true(), "{url}");
    }
}

#[tokio::test]
async fn a_stream_reads_and_writes_lines() {
    let world = world();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut wire, _) = listener.accept().await.unwrap();
        let mut line = [0; 6];
        wire.read_exact(&mut line).await.unwrap();
        wire.write_all(&line).await.unwrap();
        wire.write_all(b"end").await.unwrap();
    });
    let open = world.name("asyncio:open_connection").unwrap();
    let args = Args::new(["127.0.0.1".into(), i64::from(port).into()]);
    let ends = wait(&world, &open, "__call__", args).await.unwrap();
    let end = async |place: i64| {
        let args = Args::new([place.into()]);
        world.call(&ends, "__getitem__", args).await.unwrap()
    };
    let (reader, writer) = (end(0).await, end(1).await);
    let line = Args::new([b"NICK\r\n".to_vec().into()]);
    world.call(&writer, "write", line).await.unwrap();
    wait(&world, &writer, "drain", Args::default())
        .await
        .unwrap();
    for text in ["b'NICK\\r\\n'", "b'end'", "b''"] {
        let line = wait(&world, &reader, "readline", Args::default()).await;
        assert_eq!(line.unwrap().repr(), text);
    }
    world.call(&writer, "close", Args::default()).await.unwrap();
}

#[tokio::test]
async fn starlette_makes_an_answer_with_json() {
    let world = world();
    let content = Val::from_iter([("a", 1_i64)]);
    let args = Args::new([content, 403_i64.into()]);
    let page = make(&world, "starlette.responses:JSONResponse", args).await;
    assert_eq!(field(&page, "status_code").int(), Some(403));
    assert_eq!(field(&page, "body").repr(), "b'{\"a\":1}'");
}
