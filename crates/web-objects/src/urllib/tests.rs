use std::sync::{Arc, Mutex};

use ferrmes_objects::{Args, Error, Result, Val, World};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

use crate::{common::lock, record::field};

/// A server that answers with a redirect when `place` is there, and keeps the heads of the requests.
async fn server(host: &str, place: Option<String>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let heads = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&heads);
    tokio::spawn(async move {
        while let Ok((mut wire, _)) = listener.accept().await {
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                head.push(wire.read_u8().await.unwrap());
            }
            lock(&kept).push(String::from_utf8(head).unwrap());
            let answer = match &place {
                Some(place) => {
                    format!("HTTP/1.1 302 Found\r\nLocation: {place}\r\nContent-Length: 0\r\n\r\n")
                }
                None => "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok".to_owned(),
            };
            wire.write_all(answer.as_bytes()).await.unwrap();
        }
    });
    (format!("http://{host}:{port}/"), heads)
}

async fn call(world: &World, name: &str, args: Args) -> Result {
    world
        .call(&world.name(name).unwrap(), "__call__", args)
        .await
}

/// Opens an address with a secret in the headers.
async fn open(name: &str, url: &str) -> Result {
    let world = World::new(crate::names());
    let headers = [
        ("Authorization", "Bearer x"),
        ("X-Key", "1"),
        ("Accept", "a/b"),
    ];
    let headers = headers.map(|(name, value)| (name.to_owned(), Val::from(value)));
    let args = Args::new([url.into(), Val::None, headers.into_iter().collect()]);
    let request = call(&world, "urllib.request:Request", args).await?;
    let mut args = Args::new([request]);
    args.named.push(("timeout".to_owned(), 5.into()));
    call(&world, name, args).await
}

fn text(error: &Error) -> String {
    Val::from(error.clone()).to_text()
}

#[tokio::test]
async fn another_server_gets_no_secret() {
    let (last, heads) = server("localhost", None).await;
    let (first, _) = server("127.0.0.1", Some(last.clone())).await;
    let answer = open("hermes_cli.urllib_security:open_credentialed_url", &first).await;
    assert_eq!(field(&answer.unwrap(), "url").to_text(), last);
    let head = lock(&heads)[0].to_lowercase();
    assert!(head.contains("accept: a/b"), "{head}");
    assert!(
        !head.contains("bearer") && !head.contains("x-key"),
        "{head}"
    );
}

#[tokio::test]
async fn a_strict_request_never_leaves_this_computer_without_tls() {
    let (first, _) = server("127.0.0.1", Some("http://example.com/".to_owned())).await;
    let strict = "hermes_cli.urllib_security:open_tls_or_loopback_url";
    for (url, why) in [
        (first.as_str(), "redirect refused: "),
        ("http://example.com/", ""),
    ] {
        let error = open(strict, url).await.unwrap_err();
        assert_eq!(error.class(), "urllib.error:URLError");
        let start = format!("<urlopen error {why}http://example.com must use https://");
        assert!(text(&error).starts_with(&start), "{}", text(&error));
    }
}

#[tokio::test]
async fn an_endless_redirect_ends() {
    let (url, heads) = server("127.0.0.1", Some("/".to_owned())).await;
    let error = open("urllib.request:urlopen", &url).await.unwrap_err();
    assert_eq!(error.class(), "urllib.error:HTTPError");
    assert!(text(&error).contains("infinite loop"));
    assert_eq!(lock(&heads).len(), 5);
}

#[tokio::test]
async fn a_peer_gets_no_redirect() {
    let (last, heads) = server("127.0.0.1", None).await;
    let (first, _) = server("127.0.0.1", Some(last)).await;
    let peer = "tui_gateway.hosted_room_peer_deadline:open_peer_url";
    let error = open(peer, &first).await.unwrap_err();
    assert_eq!(text(&error), "HTTP Error 302: peer request refused");
    assert!(lock(&heads).is_empty());
}

/// `url` takes `\` for `/`, and Python does not. So one of them would see this computer in it, and the other one a server
/// of somebody else.
#[tokio::test]
async fn an_address_that_can_be_read_in_two_ways_gets_no_request() {
    let (url, heads) = server("127.0.0.1", None).await;
    let strict = "hermes_cli.urllib_security:open_tls_or_loopback_url";
    let place = url.trim_start_matches("http://");
    let end = place.trim_end_matches('/');
    for url in [
        format!("http://{end}\\@localhost/"),
        format!("http://person@{place}"),
    ] {
        let error = open(strict, &url).await.unwrap_err();
        let expected = "<urlopen error [Errno -2] Name or service not known>";
        assert_eq!(text(&error), expected, "{url}");
    }
    assert!(lock(&heads).is_empty());
}
