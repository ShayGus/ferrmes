//! Capture effective request budgets at dispatch and drain the real multipart
//! payload on loopback without keeping a second copy of large documents.

use std::{
    cell::RefCell,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{Json, Router, body::Body, extract::State, http::Uri, routing::post};
use base64::prelude::{BASE64_STANDARD, Engine as _};
use futures_util::StreamExt as _;
use serde_json::{Value, json};

use super::{cases, peer::Peer, wire::recorder};
use crate::{
    Channel, Recipient,
    httpx::Timeouts,
    listener::Listener,
    telegram::{api::Api, runtime::Link},
};

tokio::task_local! {
    static BUDGETS: RefCell<Vec<Value>>;
}

pub(in crate::telegram) fn observe_budget(
    method: &str,
    limits: Timeouts,
    deadline: Option<Duration>,
) {
    let _captured = BUDGETS.try_with(|budgets| {
        budgets.borrow_mut().push(json!([
            method,
            limits.read.as_secs_f64(),
            limits.write.as_secs_f64(),
            deadline.map(|duration| duration.as_secs_f64())
        ]));
    });
}

struct Upload {
    operation: String,
    length: usize,
    duration: Option<u64>,
}

type Uploads = Arc<Mutex<Vec<Upload>>>;

async fn receive(State(calls): State<Uploads>, uri: Uri, body: Body) -> Json<Value> {
    let mut stream = body.into_data_stream();
    let mut head = Vec::new();
    let mut length = 0;
    while let Some(bytes) = stream.next().await {
        let bytes = bytes.unwrap();
        length += bytes.len();
        head.extend(bytes.iter().take(8192 - head.len()));
    }
    let header = String::from_utf8_lossy(&head);
    let duration = header
        .split_once("name=\"duration\"\r\n\r\n")
        .and_then(|(_, tail)| tail.lines().next()?.parse().ok());
    calls.lock().unwrap().push(Upload {
        operation: uri.path().rsplit('/').next().unwrap().to_owned(),
        length,
        duration,
    });
    Json(json!({"ok":true,"result":{"message_id":7}}))
}

async fn send(peer: &Peer, endpoint: &str, input: &Value) -> Vec<Value> {
    let channel = peer.channel_at(input, recorder(), endpoint);
    let file = peer.home.path().join(input["name"].as_str().unwrap());
    let path = file.to_str().unwrap();
    if let Some(bytes) = input["bytes"].as_str() {
        std::fs::write(&file, BASE64_STANDARD.decode(bytes).unwrap()).unwrap();
    } else {
        std::fs::File::create(&file)
            .unwrap()
            .set_len(input["size"].as_u64().unwrap())
            .unwrap();
    }
    let to = Recipient::chat("123");
    BUDGETS
        .scope(RefCell::default(), async {
            if input["standalone"] == true {
                let files = [(path.to_owned(), input["voice"] == true)];
                channel
                    .standalone_send(&to, "", &files, false)
                    .await
                    .unwrap();
            } else {
                let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
                channel.live.send_replace(Link::Live(Arc::clone(&api)));
                if input["test"] == "budget" {
                    channel.send_document(&to, path, None, None).await.unwrap();
                } else {
                    channel.send_voice(&to, path, None).await.unwrap();
                }
                api.close().await;
            }
            BUDGETS.with(RefCell::take)
        })
        .await
}

#[tokio::test]
async fn media_requests_forward_hermes_budgets_and_audio_durations() {
    let calls = Uploads::default();
    let router = Router::new()
        .route("/{*path}", post(receive))
        .with_state(Arc::clone(&calls));
    let listener = Listener::open(router, "127.0.0.1", "0").await.unwrap();
    for (input, expected) in cases::<Value, Value>("media_upload") {
        if !matches!(input["test"].as_str(), Some("budget" | "audio")) {
            continue;
        }
        let peer = Peer::new(&input).await;
        let budgets = Box::pin(send(&peer, listener.base_url(), &input)).await;
        let requests = std::mem::take(&mut *calls.lock().unwrap());
        assert_eq!(requests.len(), 1);
        let request = &requests[0];
        if input["test"] == "budget" {
            assert_eq!(request.operation, "sendDocument");
            assert!(request.length > usize::try_from(input["size"].as_u64().unwrap()).unwrap());
            assert_eq!(json!(budgets), expected, "{input}");
        } else {
            assert_eq!(
                json!([[request.operation, request.duration]]),
                expected,
                "{}",
                input["name"]
            );
        }
        peer.close().await;
    }
    listener.close().await;
}

#[tokio::test]
async fn standalone_caption_respects_source_and_formatted_limits() {
    for (input, expected) in cases::<Value, Value>("media_upload") {
        if input["test"] != "caption" {
            continue;
        }
        let peer = Peer::new(&input).await;
        let channel = peer.channel(&input, recorder());
        let path = peer.home.path().join("image.png");
        if input["missing"] != true {
            std::fs::write(&path, b"photo").unwrap();
        }
        let count = usize::try_from(input["repeat"].as_u64().unwrap()).unwrap();
        let text = input["template"]
            .as_str()
            .unwrap()
            .replace("{}", &input["char"].as_str().unwrap_or("a").repeat(count));
        let files = [(path.display().to_string(), false)];
        channel
            .standalone_send(&Recipient::chat("123"), &text, &files, false)
            .await
            .unwrap();
        let calls: Vec<_> = peer
            .take()
            .into_iter()
            .map(|call| json!([call[0], call[1]["text"], call[1]["caption"]]))
            .collect();
        assert_eq!(json!(calls), expected, "{input}");
        peer.close().await;
    }
}
