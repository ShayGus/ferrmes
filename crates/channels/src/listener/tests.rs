use axum::routing::get;
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    sync::Notify,
    time::{Instant, sleep},
};

use super::*;

/// Opens a connection, and sends this text.
async fn connect(address: &str, text: &str) -> TcpStream {
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream.write_all(text.as_bytes()).await.unwrap();
    stream
}

/// What the server still sends until it closes the connection.
async fn rest(mut stream: TcpStream) -> String {
    let mut rest = String::new();
    let read = timeout(Duration::from_secs(5), stream.read_to_string(&mut rest));
    read.await.expect("the connection is still open").unwrap();
    rest
}

#[tokio::test]
async fn closing_waits_for_an_open_request_and_for_nothing_else() {
    static STARTED: Notify = Notify::const_new();
    let app = Router::new().route("/fast", get(async || "fast")).route(
        "/slow",
        get(async || {
            STARTED.notify_one();
            sleep(Duration::from_millis(500)).await;
            "slow"
        }),
    );
    let listener = Listener::open(app, "127.0.0.1", "0").await.unwrap();
    let address = listener
        .base_url()
        .strip_prefix("http://")
        .unwrap()
        .to_owned();
    let silent = connect(&address, "").await;
    let half = connect(&address, "GET /fast HT").await;
    let mut idle = connect(&address, "GET /fast HTTP/1.1\r\nHost: x\r\n\r\n").await;
    let mut start = [0; 12];
    idle.read_exact(&mut start).await.unwrap();
    assert_eq!(&start, b"HTTP/1.1 200");

    let begin = Instant::now();
    let slow = connect(&address, "GET /slow HTTP/1.1\r\nHost: x\r\n\r\n").await;
    STARTED.notified().await;
    listener.close().await;
    let waited = begin.elapsed();
    assert!(
        (Duration::from_millis(500)..Duration::from_secs(5)).contains(&waited),
        "{waited:?}"
    );
    assert!(rest(slow).await.ends_with("slow"));
    assert!(rest(idle).await.ends_with("fast"));
    assert_eq!(rest(silent).await, "");
    assert_eq!(rest(half).await, "");
    // The port is free again.
    TcpStream::connect(&address).await.unwrap_err();
    std::net::TcpListener::bind(&address).unwrap();
}

#[tokio::test]
async fn a_request_goes_on_when_its_client_leaves() {
    static STARTED: Notify = Notify::const_new();
    static ENDED: Notify = Notify::const_new();
    let app = Router::new().route(
        "/slow",
        get(async || {
            STARTED.notify_one();
            sleep(Duration::from_millis(100)).await;
            ENDED.notify_one();
        }),
    );
    let listener = Listener::open(app, "127.0.0.1", "0").await.unwrap();
    let address = listener.base_url().strip_prefix("http://").unwrap();
    let client = connect(address, "GET /slow HTTP/1.1\r\nHost: x\r\n\r\n").await;
    STARTED.notified().await;
    drop(client);
    let ended = timeout(Duration::from_secs(5), ENDED.notified()).await;
    ended.expect("the request ended with its client");
}

#[tokio::test]
async fn a_listener_that_nobody_has_is_closed() {
    let listener = Listener::open(Router::new(), "127.0.0.1", "0")
        .await
        .unwrap();
    let address = listener
        .base_url()
        .strip_prefix("http://")
        .unwrap()
        .to_owned();
    let silent = connect(&address, "").await;
    drop(listener);
    assert_eq!(rest(silent).await, "");
    TcpStream::connect(&address).await.unwrap_err();
}

#[test]
fn a_host_without_an_address_has_the_text_of_python() {
    for (error, text) in [
        (
            "failed to lookup address information: Name or service not known",
            "[Errno -2] Name or service not known",
        ),
        (
            "failed to lookup address information: Temporary failure in name resolution",
            "[Errno -3] Temporary failure in name resolution",
        ),
    ] {
        assert_eq!(lookup_error(&io::Error::other(error)).to_string(), text);
    }
}

#[tokio::test]
async fn sites_preserve_the_router_and_distinguish_a_busy_port() {
    let router = Router::new().fallback(async || (StatusCode::FORBIDDEN, "refused"));
    let first = Listener::site(router.clone(), "127.0.0.1", "0", "test")
        .await
        .unwrap();
    let addr = first.base_url().strip_prefix("http://").unwrap().to_owned();
    let port = addr.rsplit_once(':').unwrap().1;
    let error = Listener::site(router.clone(), "127.0.0.1", port, "test")
        .await
        .unwrap_err();
    assert!(error.in_use());
    let connection = connect(
        &addr,
        "GET /missing HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\r\n",
    )
    .await;
    let answer = rest(connection).await;
    assert!(answer.starts_with("HTTP/1.1 403"));
    assert!(answer.ends_with("refused"));
    first.close().await;
    Listener::site(router, "127.0.0.1", port, "test")
        .await
        .unwrap()
        .close()
        .await;
    assert!(!ListenError::Port.in_use());
}
