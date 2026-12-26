//! Exercise certificate verification through Telegram's real request paths.
//! Every failed handshake happens on loopback. Advance only the retry delay.

use std::{sync::Arc, time::Duration};

use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{net::TcpListener, time};
use tokio_util::sync::CancellationToken;

use super::{cases, peer::Peer, wire};
use crate::{
    Channel, ConnectError, TelegramChannel,
    telegram::{
        api::Api,
        outbound::send_delay,
        runtime::{Link, startup_delay},
    },
    testing::tls::SELF_SIGNED,
};

#[derive(Deserialize)]
struct Expected {
    attempts: usize,
    waits: Vec<(usize, f64)>,
    result: Value,
}

fn retry(input: &Value, attempt: usize) -> Option<Duration> {
    match input["op"].as_str()? {
        "connect" => startup_delay(attempt - 1),
        "send" if input["extra"]["rich_messages"] != true => send_delay(attempt - 1),
        // After three native document attempts the warning caption uses
        // a separate send budget.
        "document" => send_delay((attempt - 1) % 3),
        _ => None,
    }
}

async fn reject(
    listener: &TcpListener,
    stop: &CancellationToken,
    input: &Value,
) -> (usize, Vec<(usize, f64)>) {
    let mut waits = Vec::new();
    let mut attempts = 0;
    while let Some(socket) = stop.run_until_cancelled(listener.accept()).await {
        let (stream, _) = socket.unwrap();
        attempts += 1;
        assert!(
            SELF_SIGNED.accept(stream).await.is_err(),
            "client trusted a self-signed certificate"
        );
        if let Some(delay) = retry(input, attempts) {
            waits.push((attempts, delay.as_secs_f64()));
            tokio::task::yield_now().await;
            time::pause();
            time::advance(delay + Duration::from_millis(5)).await;
            time::resume();
        }
    }
    (attempts, waits)
}

async fn run(channel: &TelegramChannel, peer: &Peer, input: &Value) -> Value {
    if input["op"] == "connect" {
        let Err(ConnectError::Fatal {
            code,
            text,
            is_retryable,
        }) = channel.connect(false).await
        else {
            panic!(
                "Telegram accepted an untrusted certificate or reported a non-fatal startup error"
            );
        };
        return json!([false, code, text, is_retryable]);
    }
    // Simulate a certificate change after a successful startup.
    let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
    channel.live.send_replace(Link::Live(Arc::clone(&api)));
    let output = wire::operate(peer, channel, input).await;
    api.close().await;
    output
}

#[tokio::test]
async fn self_signed_errors_keep_ptb_diagnostics_and_retry_disposition() {
    for (input, expected) in cases::<Value, Expected>("certificate") {
        let peer = Peer::new(&input).await;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("https://{}", listener.local_addr().unwrap());
        let channel = peer.channel_at(&input, wire::recorder(), &endpoint);
        let stop = CancellationToken::new();
        let caller = async {
            let result = Box::pin(run(&channel, &peer, &input)).await;
            stop.cancel();
            result
        };
        let (result, (attempts, waits)) = tokio::join!(caller, reject(&listener, &stop, &input));
        assert_eq!(result, expected.result, "{input}");
        assert_eq!(attempts, expected.attempts, "{input}");
        assert_eq!(waits, expected.waits, "{input}");
        peer.close().await;
    }
}
