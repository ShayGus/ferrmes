use std::{sync::Arc, time::Duration};

use futures_util::SinkExt as _;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::TcpListener,
    time::{advance, pause, resume, timeout},
};
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use yawc::{Frame, OpCode};

use super::{
    cases, recorder,
    server::{Peer, Server},
    settings,
    wire::{GatewayProbe, close, descriptors, next, open, put, raw, result},
};
use crate::{
    Channel, ConnectError, Recipient, RelayChannel, RelaySettings,
    relay::transport::{Progress, Status},
    testing::{Log, read_json},
};

fn socket_lines() -> Vec<String> {
    let mut lines = Log::lines();
    lines.retain(|line| line.contains(" gateway.relay.ws_transport: "));
    lines
}

fn check_socket_log(case: &str) {
    let recorded = read_json::<Value>("relay_answers.json")["transport_logs"][case].take();
    check_socket_lines(case, socket_lines(), &recorded);
}

fn check_socket_lines(case: &str, mut lines: Vec<String>, recorded: &Value) {
    // The Python recorder draws zero jitter. Only the delay varies here.
    let delay = regex::Regex::new(r"re-dialing in (\d+\.\d)s").unwrap();
    for line in &mut lines {
        if let Some(values) = delay.captures(line) {
            let is_later = case == "busy" || line.contains("(attempt 2)");
            let max = if is_later { 10.0 } else { 5.0 };
            assert!((0.0..=max).contains(&values[1].parse().unwrap()));
            *line = delay.replace(line, "re-dialing in 0.0s").into_owned();
        }
    }
    assert_eq!(&json!(lines), recorded, "{case}");
}

#[test]
fn missing_mime_diagnostics_include_the_count_and_skip_legacy_events() {
    let logs = read_json::<Value>("relay_answers.json")["transport_logs"]["media"].take();
    let events = cases("event");
    assert_eq!(events.len(), logs.as_array().unwrap().len());
    for ((event, _), expected) in events.iter().zip(logs.as_array().unwrap()) {
        Log::start();
        let _inbound = super::Incoming::decode(event);
        assert_eq!(&json!(Log::lines()), expected);
    }
}

fn configured(home: &std::path::Path, server: &Server) -> RelaySettings {
    settings(
        home,
        &Value::Null,
        &json!({"GATEWAY_RELAY_URL":server.base,
        "GATEWAY_RELAY_PLATFORMS":"telegram","GATEWAY_RELAY_ID":"mock","GATEWAY_RELAY_SECRET":"fake"}),
    )
}

async fn disconnect_with(peer: &mut Peer, code: u16, reason: &str) {
    peer.send(Frame::close(code.into(), reason)).await.unwrap();
}

async fn phase(channel: &RelayChannel, expected: Status) {
    let mut progress = channel.wire().unwrap().progress;
    let _observed = timeout(
        Duration::from_secs(2),
        progress.wait_for(|state| state.status == expected),
    )
    .await
    .unwrap()
    .unwrap();
}

async fn refused(channel: &RelayChannel) {
    let error = timeout(Duration::from_secs(3), channel.connect(false))
        .await
        .unwrap()
        .unwrap_err();
    let ConnectError::Fatal {
        code,
        is_retryable,
        text,
    } = error
    else {
        panic!("expected a credential refusal")
    };
    assert_eq!(code, "relay_credentials_missing");
    assert!(is_retryable);
    assert!(text.contains("per-gateway credentials"));
}

#[tokio::test]
async fn unauthenticated_4401_is_remembered_across_adapters_until_registration() {
    Log::start();
    let home = tempfile::tempdir().unwrap();
    let mut server = Server::start(None).await;
    let profile = settings(
        home.path(),
        &Value::Null,
        &json!({"GATEWAY_RELAY_URL":server.base}),
    );
    assert!(profile.register());
    let channel = RelayChannel::new(profile.clone(), recorder());
    tokio::join!(refused(&channel), async {
        let (call, mut peer) = server.accept().await;
        assert!(call.header("authorization").is_none());
        assert_eq!(next(&mut peer).await["type"], "hello");
        disconnect_with(&mut peer, 4401, "").await;
    });
    assert!(
        !Log::lines()
            .iter()
            .any(|line| line.contains("relay handshake failed:"))
    );
    check_socket_log("missing");
    channel.disconnect().await;
    let other = RelayChannel::new(profile.clone(), recorder());
    refused(&other).await;
    assert!(profile.register());
    let peer = open(&other, &mut server, &["relay"]).await;
    close(&other, peer).await;
    server.finish().await;
}

#[tokio::test]
async fn only_a_repeat_4401_on_the_fresh_socket_revokes_a_live_connection() {
    Log::start();
    let home = tempfile::tempdir().unwrap();
    let mut server = Server::start(None).await;
    let probe = GatewayProbe::new();
    let channel = RelayChannel::new(configured(home.path(), &server), probe.clone());
    let mut peer = open(&channel, &mut server, &["telegram"]).await;
    disconnect_with(&mut peer, 4401, "").await;
    let (call, mut retry) = server.accept().await;
    assert!(call.header("authorization").unwrap().starts_with("Bearer "));
    assert_eq!(next(&mut retry).await["platform"], "telegram");
    descriptors(&mut retry, &["telegram"]).await;
    disconnect_with(&mut retry, 4401, "revoked").await;
    phase(&channel, Status::Revoked).await;
    check_socket_log("revoked");
    assert_eq!(channel.write_attempts(), 2);
    assert!(matches!(
        probe.errors.lock().unwrap().as_slice(),
        [ConnectError::Fatal {
            code: "relay_disabled",
            is_retryable: false,
            ..
        }]
    ));
    let error = channel
        .send(&Recipient::chat("id"), "later")
        .await
        .unwrap_err();
    assert_eq!(error.text, "relay transport not connected");
    channel.disconnect().await;
    server.finish().await;
}

/// A connector that ends connection `short` with `code`, in the packet that accepts it.
async fn end_at_once(server: TcpListener, code: u16, short: usize) {
    let end = [&[0x88, 2][..], &code.to_be_bytes()].concat();
    let descriptor = json!({"type": "descriptor", "descriptor": cases("descriptor")[0].0});
    let descriptor = format!("{descriptor}\n");
    let size = u16::try_from(descriptor.len()).unwrap().to_be_bytes();
    let descriptor = [&[0x81, 126][..], &size, descriptor.as_bytes()].concat();
    let mut peers = Vec::new();
    loop {
        let (mut peer, _) = server.accept().await.unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            request.push(peer.read_u8().await.unwrap());
        }
        let request = String::from_utf8(request).unwrap();
        let headers = request.lines().filter_map(|line| line.split_once(": "));
        let mut keys = headers.filter(|(name, _)| name.eq_ignore_ascii_case("sec-websocket-key"));
        let accept = derive_accept_key(keys.next().unwrap().1.as_bytes());
        let mut answer = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Accept: {accept}\r\n\r\n"
        )
        .into_bytes();
        peers.push(peer);
        let (number, peer) = (peers.len(), peers.last_mut().unwrap());
        if number == short {
            answer.extend(&end);
            peer.write_all(&answer).await.unwrap();
            continue;
        }
        peer.write_all(&answer).await.unwrap();
        peer.read_u8().await.unwrap();
        peer.write_all(&descriptor).await.unwrap();
        if number < short {
            peer.write_all(&end).await.unwrap();
        }
    }
}

/// Waits for a line that says when the next dial comes, as line `count`, and lets that time pass.
async fn pass_the_delay(count: usize) {
    wait_for_lines(count).await;
    assert!(socket_lines()[count - 1].contains("re-dialing in"));
    pause();
    advance(Duration::from_secs(11)).await;
    resume();
}

async fn wait_for_lines(count: usize) {
    let wait = async {
        while socket_lines().len() < count {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    };
    timeout(Duration::from_secs(5), wait).await.unwrap();
}

#[tokio::test]
async fn an_end_that_comes_with_the_acceptance_is_told_as_on_hermes() {
    let home = tempfile::tempdir().unwrap();
    for (case, code, short) in [
        ("gone at once", 1000, 2),
        ("revoked at once", 4401, 2),
        ("gone at the start", 1000, 1),
    ] {
        Log::start();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let env = json!({
            "GATEWAY_RELAY_URL": format!("ws://{}", listener.local_addr().unwrap()),
            "GATEWAY_RELAY_PLATFORMS": "telegram", "GATEWAY_RELAY_ID": "mock", "GATEWAY_RELAY_SECRET": "fake"
        });
        let channel = RelayChannel::new(settings(home.path(), &Value::Null, &env), recorder());
        let connector = tokio::spawn(end_at_once(listener, code, short));
        let connected = channel.connect(false).await;
        let mut recorded = read_json::<Value>("relay_answers.json")["transport_logs"][case].take();
        let recorded_lines = recorded.as_array_mut().unwrap();
        let mut lines = match connected {
            Ok(_) => {
                if code == 1000 {
                    pass_the_delay(1).await;
                    pass_the_delay(3).await;
                } else {
                    // The dial that Hermes still makes comes after a random time here.
                    recorded_lines.truncate(4);
                }
                wait_for_lines(4).await;
                socket_lines()
            }
            Err(error) => [socket_lines(), vec![error.to_string()]].concat(),
        };
        lines.truncate(recorded_lines.len());
        check_socket_lines(case, lines, &recorded);
        channel.disconnect().await;
        connector.abort();
    }
}

async fn release_outage(channel: &RelayChannel) {
    phase(channel, Status::Down).await;
    pause();
    advance(Duration::from_secs(6)).await;
    tokio::task::yield_now().await;
    resume();
    assert!(channel.release_redial());
}

#[tokio::test]
async fn expired_credentials_take_normal_redial_and_sends_wait_for_their_own_descriptor() {
    Log::start();
    let home = tempfile::tempdir().unwrap();
    let mut server = Server::start(None).await;
    let profile = settings(
        home.path(),
        &Value::Null,
        &json!({"GATEWAY_RELAY_URL":server.base,"GATEWAY_RELAY_PLATFORMS":"slack,telegram","GATEWAY_RELAY_ID":"mock","GATEWAY_RELAY_SECRET":"fixture"}),
    );
    let probe = GatewayProbe::new();
    let channel = RelayChannel::new(profile, probe.clone());
    let mut peer = open(&channel, &mut server, &["slack", "telegram"]).await;
    put(&mut peer,&json!({"type":"inbound","event":{"text":"hello","source":{"platform":"telegram","chat_id":"42"}},"bufferId":"ok"})).await;
    assert_eq!(next(&mut peer).await["bufferId"], "ok");
    assert_eq!(*probe.ready.lock().unwrap(), ["slack", "telegram"]);
    assert!(channel.hold_redial());
    disconnect_with(&mut peer, 4401, "expired").await;
    release_outage(&channel).await;
    let (_, mut redial) = server.accept().await;
    for platform in ["slack", "telegram"] {
        assert_eq!(next(&mut redial).await["platform"], platform);
    }
    descriptors(&mut redial, &["slack", "slack", "extra"]).await;
    let to = Recipient::chat("42");
    let (sent, ()) = tokio::join!(channel.send(&to, "delayed"), async {
        assert!(
            timeout(Duration::from_millis(25), redial.next_frame())
                .await
                .is_err()
        );
        assert!(channel.is_platform_ready("slack"));
        assert!(!channel.is_platform_ready("telegram"));
        descriptors(&mut redial, &["telegram"]).await;
        let action = next(&mut redial).await;
        assert_eq!(action["platform"], "telegram");
        result(
            &mut redial,
            &action,
            &json!({"success":true,"message_id":"done"}),
        )
        .await;
    });
    assert_eq!(sent.unwrap().message_id.as_deref(), Some("done"));
    assert_eq!(
        *probe.ready.lock().unwrap(),
        ["slack", "telegram", "slack", "telegram"]
    );
    check_socket_log("expired");
    close(&channel, redial).await;
    server.finish().await;
}

#[tokio::test]
async fn malformed_frame_is_skipped_and_busy_close_advances_the_redial_attempt() {
    let home = tempfile::tempdir().unwrap();
    let mut server = Server::start(None).await;
    let channel = RelayChannel::new(configured(home.path(), &server), recorder());
    let mut peer = open(&channel, &mut server, &["telegram"]).await;
    Log::start();
    peer.send(Frame::text("{broken\n")).await.unwrap();
    put(
        &mut peer,
        &json!({"type":"inbound","event":{"text":"after"},"bufferId":"one"}),
    )
    .await;
    assert_eq!(next(&mut peer).await["bufferId"], "one");
    check_socket_log("malformed");
    Log::start();
    assert!(channel.hold_redial());
    disconnect_with(&mut peer, 1013, "busy").await;
    phase(&channel, Status::Down).await;
    pause();
    advance(Duration::from_secs(11)).await;
    tokio::task::yield_now().await;
    resume();
    assert!(channel.release_redial());
    let (_, mut redial) = server.accept().await;
    assert_eq!(next(&mut redial).await["platform"], "telegram");
    descriptors(&mut redial, &["telegram"]).await;
    check_socket_log("busy");
    close(&channel, redial).await;
    server.finish().await;
}

#[tokio::test]
async fn malformed_descriptor_before_first_hello_keeps_one_waiting_handshake() {
    let home = tempfile::tempdir().unwrap();
    let mut server = Server::start(None).await;
    let channel = RelayChannel::new(configured(home.path(), &server), recorder());
    let (connected, peer) = tokio::join!(channel.connect(false), async {
        let (_, mut first) = server.accept().await;
        assert_eq!(next(&mut first).await["type"], "hello");
        assert!(channel.hold_redial());
        put(
            &mut first,
            &json!({"type":"descriptor","descriptor":{"platform":"telegram"}}),
        )
        .await;
        release_outage(&channel).await;
        let (_, mut second) = server.accept().await;
        assert_eq!(next(&mut second).await["type"], "hello");
        descriptors(&mut second, &["telegram"]).await;
        second
    });
    connected.unwrap();
    assert_eq!(channel.write_attempts(), 2);
    close(&channel, peer).await;
    server.finish().await;
}

#[tokio::test]
async fn dormant_wake_waits_for_ack_and_uses_the_same_route_after_redial() {
    let home = tempfile::tempdir().unwrap();
    let mut server = Server::start(None).await;
    let channel = RelayChannel::new(configured(home.path(), &server), recorder());
    let mut peer = open(&channel, &mut server, &["telegram"]).await;
    let (slept, ()) = tokio::join!(channel.go_dormant(), async {
        assert_eq!(next(&mut peer).await["type"], "going_idle");
        put(&mut peer, &json!({"type":"going_idle_ack"})).await;
        assert_eq!(raw(&mut peer).await.opcode(), OpCode::Close);
    });
    assert!(slept);
    let to = Recipient::chat("42");
    let (sent, redial) = tokio::join!(channel.send(&to, "wake"), async {
        let (_, mut peer) = server.accept().await;
        assert_eq!(next(&mut peer).await["type"], "hello");
        descriptors(&mut peer, &["telegram"]).await;
        let frame = next(&mut peer).await;
        result(&mut peer, &frame, &json!({"success":true})).await;
        peer
    });
    sent.unwrap();
    close(&channel, redial).await;
    server.finish().await;
}

#[tokio::test]
async fn request_ids_correlate_out_of_order_replies_and_isolate_lost_writes() {
    let home = tempfile::tempdir().unwrap();
    let mut server = Server::start(None).await;
    let channel = RelayChannel::new(configured(home.path(), &server), recorder());
    let mut peer = open(&channel, &mut server, &["telegram"]).await;
    let to = Recipient::chat("42");
    let (a, b, ()) = tokio::join!(channel.send(&to, "one"), channel.send(&to, "two"), async {
        let first = next(&mut peer).await;
        let second = next(&mut peer).await;
        assert_ne!(first["requestId"], second["requestId"]);
        for frame in [second, first] {
            result(
                &mut peer,
                &frame,
                &json!({"success":true,"message_id":frame["action"]["content"]}),
            )
            .await;
        }
    });
    assert_eq!(a.unwrap().message_id.as_deref(), Some("one"));
    assert_eq!(b.unwrap().message_id.as_deref(), Some("two"));
    let chat = Recipient::chat("42");
    let (late, ()) = tokio::join!(channel.edit_message(&chat, "mid", "edit", false), async {
        assert_eq!(next(&mut peer).await["action"]["op"], "edit");
        pause();
        advance(Duration::from_secs(31)).await;
        tokio::task::yield_now().await;
        resume();
    });
    let late = late.unwrap_err();
    assert_eq!(late.text, "relay outbound timed out");
    assert_eq!(late.raw_response.unwrap()["ambiguous"], true);
    let (lost, ()) = tokio::join!(
        channel.edit_message(&chat, "mid", "another edit", true),
        async {
            let mut frame = raw(&mut peer).await;
            if frame.opcode() == OpCode::Ping {
                frame = raw(&mut peer).await;
            }
            assert_eq!(frame.opcode(), OpCode::Text);
            disconnect_with(&mut peer, 1000, "").await;
        }
    );
    let lost = lost.unwrap_err();
    assert_eq!(lost.text, "relay transport connection lost");
    assert!(lost.raw_response.unwrap().get("ambiguous").is_none());
    channel.disconnect().await;
    server.finish().await;
}

/// The times are those of the library of Hermes: a ping after 30 seconds, and 60 seconds for its answer.
#[tokio::test]
async fn a_connector_that_answers_no_ping_is_told_so() {
    let home = tempfile::tempdir().unwrap();
    let mut server = Server::start(None).await;
    let channel = RelayChannel::new(configured(home.path(), &server), recorder());
    let mut peer = open(&channel, &mut server, &["telegram"]).await;
    Log::start();
    pause();
    for seconds in [31, 61] {
        advance(Duration::from_secs(seconds)).await;
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
    }
    resume();
    assert_eq!(raw(&mut peer).await.opcode(), OpCode::Ping);
    let goodbye = raw(&mut peer).await;
    assert_eq!(goodbye.close_code().map(u16::from), Some(1011));
    assert_eq!(
        goodbye.close_reason().unwrap(),
        Some("keepalive ping timeout")
    );
    drop(peer);
    wait_for_lines(1).await;
    let end = "relay ws read loop ended: sent 1011 (internal error) keepalive ping timeout; no close frame received";
    assert!(Log::lines().iter().any(|line| line.contains(end)));
    channel.disconnect().await;
    server.finish().await;
}

#[tokio::test]
async fn disconnect_drains_inflight_replies_and_a_silent_connector_cannot_strand_callers() {
    let home = tempfile::tempdir().unwrap();
    for reply in [true, false] {
        let mut server = Server::start(None).await;
        let channel = Arc::new(RelayChannel::new(
            configured(home.path(), &server),
            recorder(),
        ));
        let mut peer = open(&channel, &mut server, &["telegram"]).await;
        let pending = channel.clone();
        let sent = tokio::spawn(async move { pending.send(&Recipient::chat("42"), "last").await });
        let message = next(&mut peer).await;
        tokio::join!(channel.disconnect(), async {
            assert_eq!(next(&mut peer).await["type"], "going_idle");
            if reply {
                put(&mut peer, &json!({"type":"going_idle_ack"})).await;
                result(
                    &mut peer,
                    &message,
                    &json!({"success":true,"message_id":"late"}),
                )
                .await;
            } else {
                pause();
                advance(Duration::from_secs(3)).await;
                tokio::task::yield_now().await;
                resume();
            }
            assert_eq!(raw(&mut peer).await.opcode(), OpCode::Close);
        });
        assert_eq!(
            channel
                .edit_message(&Recipient::chat("42"), "1", "final", true)
                .await
                .unwrap_err()
                .text,
            "relay transport closed"
        );
        let outcome = timeout(Duration::from_secs(1), sent)
            .await
            .unwrap()
            .unwrap();
        if reply {
            assert_eq!(outcome.unwrap().message_id.as_deref(), Some("late"));
        } else {
            assert_eq!(outcome.unwrap_err().text, "relay transport connection lost");
        }
        server.finish().await;
    }
}

#[tokio::test]
async fn credentialed_redirects_stay_on_tls_or_loopback() {
    let home = tempfile::tempdir().unwrap();
    let mut server = Server::start(None).await;
    let mut route = server.base.clone();
    route.push_str("/prefix");
    server.queue(
        &json!([[302,"",{"Location":"/relay"}],[302,"",{"Location":"ws://outside.test/relay"}],
            [302,"",{"Location":"//127.0.0.1.:8901/relay"}],[302,"",{"Location":"http://localhost/relay"}],
            [302,"",{}]]),
    );
    let profile = settings(
        home.path(),
        &Value::Null,
        &json!({"GATEWAY_RELAY_URL":route,"GATEWAY_RELAY_ID":"mock","GATEWAY_RELAY_SECRET":"fixture","ws_proxy":"http://foreign.test"}),
    );
    let channel = RelayChannel::new(profile, recorder());
    let peer = open(&channel, &mut server, &["relay"]).await;
    close(&channel, peer).await;
    for error in [
        "relay redirect to ws://outside.test refused: credentials go only over wss:// or to localhost",
        "relay redirect to ws://127.0.0.1. refused: credentials go only over wss:// or to localhost",
        "http://localhost/relay isn't a valid URI: scheme isn't ws or wss",
        "server rejected WebSocket connection: HTTP 302",
    ] {
        assert_eq!(channel.connect(true).await.unwrap_err().to_string(), error);
    }
    let calls = server.calls();
    assert_eq!(calls.len(), 5);
    for call in calls {
        assert!(call.header("authorization").is_some());
    }
    server.finish().await;
}

#[tokio::test]
async fn cancelled_disconnect_drains_written_requests_like_hermes() {
    let home = tempfile::tempdir().unwrap();
    for (case, expected) in cases("disconnect") {
        let mut server = Server::start(None).await;
        let profile = settings(
            home.path(),
            &Value::Null,
            &json!({
                "GATEWAY_RELAY_URL":server.base,"GATEWAY_RELAY_PLATFORMS":"telegram",
                "HERMES_GATEWAY_ADAPTER_DISCONNECT_TIMEOUT": if case=="late_reply" {"5"} else {"0.5"}
            }),
        );
        let channel = Arc::new(RelayChannel::new(profile, recorder()));
        let mut peer = open(&channel, &mut server, &["telegram"]).await;
        let mut progress = channel.wire().unwrap().progress;
        let sending = channel.clone();
        let writes = tokio::spawn(async move {
            tokio::join!(
                sending.request(json!({"op":"edit"}), None),
                sending.request(json!({"op":"send_media"}), None),
            )
        });
        let requests = [next(&mut peer).await, next(&mut peer).await];
        let shutdown = tokio::spawn(async move { channel.disconnect().await });
        assert_eq!(next(&mut peer).await, json!({"type":"going_idle"}));
        if case == "unanswered" {
            put(&mut peer, &json!({"type":"going_idle_ack"})).await;
            shutdown.await.unwrap();
        } else {
            shutdown.abort();
            assert!(shutdown.await.unwrap_err().is_cancelled());
        }
        if case == "late_reply" {
            drop(
                timeout(Duration::from_secs(1), progress.wait_for(Progress::closed))
                    .await
                    .unwrap()
                    .unwrap(),
            );
            for frame in requests {
                result(
                    &mut peer,
                    &frame,
                    &json!({
                        "success":true,"message_id":frame["action"]["op"]
                    }),
                )
                .await;
            }
        }
        let (edit, media) = timeout(Duration::from_secs(2), writes)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(json!({"edit":edit,"send_media":media}), expected, "{case}");
        assert_eq!(raw(&mut peer).await.opcode(), OpCode::Close);
        server.finish().await;
    }
}

#[tokio::test]
async fn hermes_missing_descriptor_warns_on_handshake_timeout() {
    let home = tempfile::tempdir().unwrap();
    let mut server = Server::start(None).await;
    let channel = RelayChannel::new(configured(home.path(), &server), recorder());
    Log::start();
    let (result, peer) = tokio::join!(channel.connect(false), async {
        let (_, mut peer) = server.accept().await;
        assert_eq!(next(&mut peer).await["type"], "hello");
        pause();
        advance(Duration::from_secs(31)).await;
        resume();
        peer
    });
    assert!(matches!(result, Err(ConnectError::Connection(_))));
    assert!(
        Log::lines()
            .iter()
            .any(|line| line.contains("gateway.relay.adapter: relay handshake failed:"))
    );
    drop(peer);
    channel.disconnect().await;
    server.finish().await;
}
