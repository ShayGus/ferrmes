//! Exercise task lifetimes while HTTP clients, the listener, and gateway
//! replies can finish in different orders.
use super::*;
use crate::a2a::{rpc::Dispatch, store::Scope};
use futures_util::StreamExt as _;
use tokio_util::task::TaskTracker;

fn reference() -> Value {
    read_json("a2a_lifecycle.json")
}

fn paused_gateway(seconds: &str) -> Arc<Runtime> {
    let runtime =
        Runtime::new(&json!({"env":{"A2A_BEARER_TOKEN":"test","A2A_REPLY_TIMEOUT":seconds}}));
    *runtime.request.lock().unwrap() = json!({"hold":true});
    runtime
}

fn message(method: &str, params: &Value) -> Value {
    json!({"headers":{"Authorization":"Bearer test"},"rpc":{"jsonrpc":"2.0","id":7,"method":method,"params":params}})
}

fn turn(method: &str) -> Value {
    message(
        method,
        &json!({"message":{"contextId":"chat","parts":[{"text":"request"}]}}),
    )
}

async fn event_id(runtime: &Runtime, index: usize) -> String {
    timeout(Duration::from_secs(5), async {
        loop {
            if let Some(event) = runtime.base.events.lock().unwrap().get(index) {
                break event.message_id.clone();
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap()
}

async fn reply(socket: TcpStream) -> Value {
    let reply = response(socket).await;
    assert_eq!(reply["status"], "HTTP/1.0 200 OK");
    let body: Value = serde_json::from_str(reply["body"].as_str().unwrap()).unwrap();
    assert_eq!(body["id"], 7);
    assert!(body.get("error").is_none(), "{body}");
    body["result"].clone()
}

fn outcome(task: &Value) -> Value {
    let status = &task["status"];
    json!([
        status["state"],
        status["message"]["parts"][0]["text"].as_str().unwrap_or("")
    ])
}

async fn negative_length_rejected(address: &str, body: &str, padding: usize) -> bool {
    use std::io::ErrorKind;

    let mut socket = TcpStream::connect(address).await.unwrap();
    let mut request = format!(
        "POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer test\r\n\
         Content-Type: application/json\r\nContent-Length: -1\r\nConnection: close\r\n\r\n{body}"
    )
    .into_bytes();
    request.resize(request.len() + padding, b' ');
    let mut response = Vec::new();
    // The listener can close with unread bytes while we are still sending.
    // Keep any response already received even if a later read gets a reset.
    let result = async {
        socket.write_all(&request).await?;
        socket.shutdown().await?;
        socket.read_to_end(&mut response).await
    }
    .await;
    if let Err(error) = &result {
        assert!(
            matches!(
                error.kind(),
                ErrorKind::ConnectionReset
                    | ErrorKind::ConnectionAborted
                    | ErrorKind::BrokenPipe
                    | ErrorKind::NotConnected
            ),
            "{error}"
        );
    }
    if response.is_empty() {
        return result.is_err();
    }
    let mut status = str::from_utf8(&response).unwrap().split_ascii_whitespace();
    status.next().is_some_and(|s| s.starts_with("HTTP/")) && status.next() == Some("400")
}

#[tokio::test]
async fn negative_length_rejects_buffered_and_oversized_rpc_without_dispatch() {
    let home = tempfile::tempdir().unwrap();
    let runtime = Runtime::new(&json!({"env":{"A2A_BEARER_TOKEN":"test"}}));
    let channel = runtime.open(home.path());
    let address = connect(&channel).await;
    let expected = &reference()["negative_lengths"];
    let body = expected["body"].as_str().unwrap();
    let cases = expected["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 2);
    for case in cases {
        let padding = usize::try_from(case["padding"].as_u64().unwrap()).unwrap();
        let rejected = timeout(
            Duration::from_secs(15),
            negative_length_rejected(&address, body, padding),
        )
        .await
        .unwrap();
        assert_eq!(json!(rejected), case["rejected"], "{padding} padding bytes");
    }
    channel.disconnect().await;
    assert_eq!(
        json!(runtime.base.events.lock().unwrap().len()),
        expected["dispatches"]
    );
    assert!(runtime.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn shutdown_finishes_pending_http_then_reopens() {
    let home = tempfile::tempdir().unwrap();
    let runtime = paused_gateway("60");
    let channel = runtime.open(home.path());
    let address = connect(&channel).await;
    let client = request(&address, &turn("message/send"), "").await;
    let id = event_id(&runtime, 0).await;
    let mut stalled = TcpStream::connect(&address).await.unwrap();
    stalled.write_all(b"POST / HTTP/1.1\r\nHo").await.unwrap();
    timeout(Duration::from_secs(4), channel.disconnect())
        .await
        .unwrap();
    let result = reply(client).await;
    assert_eq!(result["id"], id);
    assert_eq!(outcome(&result), reference()["pending"]["replies"][6]);
    let reopened = connect(&channel).await;
    let get = message("GetTask", &json!({"id":id}));
    let task = reply(request(&reopened, &get, "").await).await;
    assert_eq!(outcome(&task), outcome(&result));
    channel.disconnect().await;
}

#[tokio::test]
async fn cancel_wakes_the_http_request_and_its_subscriber() {
    let home = tempfile::tempdir().unwrap();
    let runtime = paused_gateway("60");
    let channel = runtime.open(home.path());
    let address = connect(&channel).await;
    let client = request(&address, &turn("message/send"), "").await;
    let id = event_id(&runtime, 0).await;
    let params = json!({"taskId":id});
    let sub = request(&address, &message("SubscribeToTask", &params), "").await;
    let mut buf = [0; 512];
    let size = timeout(Duration::from_secs(3), sub.peek(&mut buf))
        .await
        .unwrap()
        .unwrap();
    assert!(size > 0, "subscription closed early");
    let cancel = reply(request(&address, &message("CancelTask", &params), "").await).await;
    let task = reply(client).await;
    let stream = response(sub).await;
    assert_eq!(task, cancel);
    assert_eq!(outcome(&task), reference()["pending"]["replies"][5]);
    assert_eq!(stream["headers"]["Content-Type"], "text/event-stream");
    let events = stream["body"].as_str().unwrap();
    assert!(events.ends_with(": done\n\n"));
    assert!(events.contains("TASK_STATE_CANCELED"));
    assert_eq!(
        channel.core.store().turn("chat", channel.core.wire.time()),
        1
    );
    channel.disconnect().await;
}

#[tokio::test]
async fn abandoning_plain_http_does_not_cancel_a_gateway_turn() {
    let home = tempfile::tempdir().unwrap();
    let runtime = paused_gateway("60");
    let channel = runtime.open(home.path());
    let address = connect(&channel).await;
    let client = request(&address, &turn("message/send"), "").await;
    let id = event_id(&runtime, 0).await;
    drop(client);
    let scope = Scope::new(&channel.core.settings.root, "");
    let mut watch = channel
        .core
        .store()
        .subscribe(&id, &scope)
        .unwrap()
        .receiver
        .unwrap();
    let mut to = Recipient::chat("chat");
    to.notify = Some(true);
    channel.send(&to, "first").await.unwrap();
    timeout(Duration::from_secs(3), watch.changed())
        .await
        .unwrap()
        .unwrap();
    let get = message("GetTask", &json!({"id":id}));
    let task = reply(request(&address, &get, "").await).await;
    assert_eq!(outcome(&task), reference()["pending"]["replies"][0]);
    channel.disconnect().await;
}

#[tokio::test]
async fn stream_uses_keepalive_and_distinguishes_disconnect_from_timeout() {
    let expected = reference();
    for mode in ["closed", "stream"] {
        let home = tempfile::tempdir().unwrap();
        let runtime = paused_gateway("6");
        let channel = runtime.open(home.path());
        let core = &channel.core;
        let service = Dispatch {
            core: Arc::clone(core),
            stop: CancellationToken::new(),
            jobs: TaskTracker::new(),
        };
        let body = turn("message/stream")["rpc"].take();
        let response = service.rpc(body, "/", "", "ip:127.0.0.1".to_owned()).await;
        let mut stream = response.into_body().into_data_stream();
        let first = stream.next().await.unwrap().unwrap();
        let next = stream.next().await.unwrap().unwrap();
        assert!(
            str::from_utf8(&first)
                .unwrap()
                .contains("TASK_STATE_SUBMITTED")
        );
        assert!(
            str::from_utf8(&next)
                .unwrap()
                .contains("TASK_STATE_WORKING")
        );
        let id = event_id(&runtime, 0).await;
        let answer = &expected["waits"][mode];
        let scope = Scope::new(&core.settings.root, "");
        let mut watch = core
            .store()
            .subscribe(&id, &scope)
            .unwrap()
            .receiver
            .unwrap();
        tokio::time::pause();
        if mode == "closed" {
            drop(stream);
        } else {
            let keepalive = stream.next().await.unwrap().unwrap();
            assert_eq!(str::from_utf8(&keepalive).unwrap(), answer["data"]);
            let terminal = stream.next().await.unwrap().unwrap();
            let text = str::from_utf8(&terminal).unwrap();
            assert!(text.contains(answer["reply"][1].as_str().unwrap()));
            assert!(text.ends_with(": done\n\n"));
            assert!(stream.next().await.is_none());
        }
        service.jobs.close();
        service.jobs.wait().await;
        watch.changed().await.unwrap();
        let actual = watch.borrow_and_update();
        assert_eq!(json!([actual.state.name(), actual.reply]), answer["reply"]);
        tokio::time::resume();
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn occupied_port_is_retryable() {
    let home = tempfile::tempdir().unwrap();
    let busy = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = busy.local_addr().unwrap().port();
    let runtime = Runtime::new(&json!({"env":{"A2A_PORT":port.to_string()}}));
    let channel = runtime.open(home.path());
    let error = channel.connect(false).await.unwrap_err();
    let ConnectError::Fatal {
        code,
        text,
        is_retryable,
    } = error
    else {
        panic!("{error:?}")
    };
    assert_eq!(json!([code, text, is_retryable]), reference()["bind"]);
    drop(busy);
    let address = channel.connect(true).await.unwrap().listener_url.unwrap();
    assert_eq!(address, format!("http://127.0.0.1:{port}"));
    channel.disconnect().await;
}

#[tokio::test]
async fn hermes_ipv6_wildcard_keeps_ipv4_peer_identity() {
    if TcpListener::bind("[::]:0").await.is_err() {
        return;
    }
    let home = tempfile::tempdir().unwrap();
    let runtime = Runtime::new(
        &json!({"env":{"A2A_HOST":"::","A2A_BEARER_TOKEN":"test","A2A_TRUSTED_PEERS":"ip:127.0.0.1"}}),
    );
    let channel = runtime.open(home.path());
    let addr = connect(&channel)
        .await
        .parse::<std::net::SocketAddr>()
        .unwrap();
    assert_eq!(addr.ip(), std::net::Ipv6Addr::UNSPECIFIED);
    let port = addr.port();
    let card = json!({"method":"GET","path":"/.well-known/agent-card.json"});
    for host in ["[::1]", "127.0.0.1"] {
        let resp = response(request(&format!("{host}:{port}"), &card, "").await).await;
        let body: Value = serde_json::from_str(resp["body"].as_str().unwrap()).unwrap();
        assert!(body.get("capabilities").is_some(), "{body}");
    }
    reply(
        request(
            &format!("127.0.0.1:{port}"),
            &message("tasks/list", &json!({})),
            "",
        )
        .await,
    )
    .await;
    channel.disconnect().await;
}
