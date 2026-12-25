use futures_util::SinkExt as _;
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::time::timeout;
use yawc::{Frame, OpCode};

use super::{
    cases, recorder,
    server::{Peer, Server},
    settings,
};
use crate::{
    Admission, Channel, ChannelSettings, ChatKind, ConnectError, Gateway, MessageEvent, Recipient,
    RelayChannel, testing::Recorder,
};

pub(super) async fn raw(peer: &mut Peer) -> Frame {
    timeout(Duration::from_secs(5), peer.next_frame())
        .await
        .unwrap()
        .unwrap()
}

pub(super) async fn next(peer: &mut Peer) -> Value {
    let frame = raw(peer).await;
    assert_eq!(frame.opcode(), OpCode::Text);
    assert!(frame.payload().ends_with(b"\n"));
    serde_json::from_slice(frame.payload()).unwrap()
}

pub(super) async fn put(peer: &mut Peer, value: &Value) {
    peer.send(Frame::text(format!("{value}\n"))).await.unwrap();
}

pub(super) async fn result(peer: &mut Peer, frame: &Value, answer: &Value) {
    assert_eq!(frame["type"], "outbound");
    assert_eq!(frame["requestId"].as_str().unwrap().len(), 32);
    put(
        peer,
        &json!({"type":"outbound_result","requestId":frame["requestId"],"result":answer}),
    )
    .await;
}

pub(super) async fn descriptors(peer: &mut Peer, platforms: &[&str]) {
    let mut descriptor = cases("descriptor")[1].0.clone();
    for platform in platforms {
        descriptor["platform"] = json!(platform);
        put(peer, &json!({"type":"descriptor","descriptor":descriptor})).await;
    }
}

pub(super) async fn open(channel: &RelayChannel, server: &mut Server, platforms: &[&str]) -> Peer {
    let (connected, peer) = tokio::join!(channel.connect(false), async {
        let (_, mut peer) = server.accept().await;
        for platform in platforms {
            let hello = next(&mut peer).await;
            assert_eq!(hello["type"], "hello");
            assert_eq!(&hello["platform"], platform);
        }
        descriptors(&mut peer, platforms).await;
        peer
    });
    connected.unwrap();
    peer
}

pub(super) async fn close(channel: &RelayChannel, mut peer: Peer) {
    tokio::join!(channel.disconnect(), async {
        assert_eq!(next(&mut peer).await, json!({"type":"going_idle"}));
        put(&mut peer, &json!({"type":"going_idle_ack"})).await;
        assert_eq!(raw(&mut peer).await.opcode(), OpCode::Close);
    });
}

#[tokio::test]
async fn negotiated_compression_fragmentation_and_ping_match_python() {
    let home = tempfile::tempdir().unwrap();
    for (_, expected) in cases("compression") {
        let mut server = Server::start(expected["accepted"].as_str()).await;
        let profile = settings(
            home.path(),
            &Value::Null,
            &json!({
                "GATEWAY_RELAY_URL":server.base,"GATEWAY_RELAY_PLATFORMS":"telegram",
                "GATEWAY_RELAY_BOT_IDS":"{\"telegram\":{\"botId\":\"fixture\"}}"
            }),
        );
        let channel = RelayChannel::new(profile, recorder());
        let (connected, mut peer) = tokio::join!(channel.connect(false), async {
            let (call, mut peer) = server.accept().await;
            assert_eq!(call.path, expected["path"]);
            assert_eq!(call.header("user-agent"), expected["agent"].as_str());
            assert_eq!(
                call.header("sec-websocket-extensions"),
                expected["offer"].as_str()
            );
            assert_eq!(
                raw(&mut peer).await.payload().as_ref(),
                expected["hello"].as_str().unwrap().as_bytes()
            );
            put(
                &mut peer,
                &json!({"type":"descriptor","descriptor":cases("descriptor")[0].0}),
            )
            .await;
            peer
        });
        connected.unwrap();
        let mut observed = Vec::new();
        let target = Recipient::chat("42");
        for n in 0..5 {
            let text = format!("{n}/{}", "abc-fake-xyz".repeat(1024));
            let (reply, ()) = tokio::join!(
                channel.send_for_platform("telegram", &target, &text, json!({}), false),
                async {
                    let frame = next(&mut peer).await;
                    assert_eq!(frame["action"]["content"], text);
                    observed.push(json!([
                        frame["type"],
                        frame["platform"],
                        frame["botId"],
                        text.len()
                    ]));
                    let response = json!({"type":"outbound_result","requestId":frame["requestId"],"result":{"success":true,"echo":text}});
                    let line = format!("{response}\n");
                    if n % 2 == 1 {
                        let (start, end) = line.split_at(120);
                        peer.send(Frame::text(start.to_owned()).with_fin(false))
                            .await
                            .unwrap();
                        peer.send(Frame::continuation(end.to_owned()))
                            .await
                            .unwrap();
                    } else {
                        peer.send(Frame::text(line)).await.unwrap();
                    }
                }
            );
            assert_eq!(reply.unwrap().raw_response.unwrap()["echo"], text);
        }
        assert_eq!(json!(observed), expected["messages"]);
        peer.send(Frame::ping("fixture")).await.unwrap();
        let pong = raw(&mut peer).await;
        assert_eq!(pong.opcode(), OpCode::Pong);
        assert_eq!(pong.payload().as_ref(), b"fixture");
        close(&channel, peer).await;
        server.finish().await;
    }
}

async fn exercise_actions(channel: &RelayChannel, case: &Value) {
    let mut to = Recipient::chat("42");
    to.reply_to = case["reply"].as_str().map(str::to_owned);
    channel
        .send_with_metadata(&to, "hello", case["metadata"].clone())
        .await
        .unwrap();
    channel
        .edit_with_metadata("42", "mid", "new", case["metadata"].clone())
        .await
        .unwrap();
    channel.send_typing(&to).await;
    channel.stop_typing(&to).await;
    assert!(channel.delete_message("42", "mid").await);
    let info = channel.chat_info("42").await;
    assert_eq!(info.kind, ChatKind::Group);
    assert_eq!(info.name, "discussion");
    channel
        .send_follow_up("agent:main~:relay:42", "slack.status", "ready", json!({}))
        .await
        .unwrap();
    let telegram = Recipient::chat("234");
    channel
        .send_for_platform("telegram", &telegram, "there", json!({}), false)
        .await
        .unwrap();
    channel
        .send_for_platform("telegram", &telegram, "replay", json!({}), true)
        .await
        .unwrap();
    channel
        .send_image(&to, "https://media.test/image", Some("picture"))
        .await
        .unwrap();
}

#[tokio::test]
async fn routed_actions_formatting_and_followups_match_the_adapter() {
    let home = tempfile::tempdir().unwrap();
    for (case, expected) in cases("actions") {
        let mut server = Server::start(None).await;
        let profile = settings(
            home.path(),
            &json!({"relay":{"extra":case["extra"]}}),
            &json!({
                "GATEWAY_RELAY_URL":server.base,"GATEWAY_RELAY_PLATFORMS":"slack,telegram",
                "GATEWAY_RELAY_BOT_IDS":"{\"slack\":{\"botId\":\"one\"},\"telegram\":{\"botId\":\"two\"}}"
            }),
        );
        let gateway = recorder();
        let channel = RelayChannel::new(profile, gateway.clone());
        let mut peer = open(&channel, &mut server, &["slack", "telegram"]).await;
        assert!(channel.authorization_is_upstream());
        put(
            &mut peer,
            &json!({"type":"inbound","event":case["event"],"bufferId":"b1"}),
        )
        .await;
        assert_eq!(
            next(&mut peer).await,
            json!({"type":"inbound_ack","bufferId":"b1"})
        );
        let event = gateway.events.lock().unwrap()[0].clone();
        assert_eq!(json!(event.source.thread_id), expected["thread"]);
        assert_eq!(channel.descriptor_for_chat("42").message_length("☃🦀"), 3);
        let mut calls = Vec::new();
        tokio::join!(exercise_actions(&channel, &case), async {
            for _ in expected["calls"].as_array().unwrap() {
                let frame = next(&mut peer).await;
                let action = &frame["action"];
                calls.push(json!({"action":action,"platform":frame["platform"]}));
                let response = match action["op"].as_str().unwrap() {
                    "get_chat_info" => {
                        json!({"success":true,"chat_info":{"name":"discussion","type":"group"}})
                    }
                    "send" => {
                        json!({"success":true,"message_id":"sent","thread_id":"T","auto_thread_name":"thread"})
                    }
                    _ => json!({"success":true,"message_id":"sent"}),
                };
                result(&mut peer, &frame, &response).await;
            }
        });
        assert_eq!(json!(calls), expected["calls"]);
        assert_eq!(
            channel.auto_thread_info_for_chat("42"),
            Some(("T".to_owned(), "thread".to_owned()))
        );
        assert!(
            channel
                .send_for_platform("unknown", &Recipient::chat("x"), "", Value::Null, false)
                .await
                .is_err()
        );
        close(&channel, peer).await;
        server.finish().await;
    }
}

pub(super) struct GatewayProbe {
    pub recorder: Arc<Recorder>,
    pub errors: Mutex<Vec<ConnectError>>,
    pub interrupts: Mutex<Vec<(String, String)>>,
    pub ready: Mutex<Vec<String>>,
}

impl GatewayProbe {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            recorder: recorder(),
            errors: Mutex::default(),
            interrupts: Mutex::default(),
            ready: Mutex::default(),
        })
    }
}

impl Gateway for GatewayProbe {
    fn settings(&self) -> ChannelSettings {
        self.recorder.settings()
    }
    fn await_typed_answer(&self, id: &str) {
        self.recorder.await_typed_answer(id);
    }
    fn handle_message(&self, event: MessageEvent) {
        self.recorder.handle_message(event);
    }
    fn notify_fatal_error(&self, error: ConnectError) {
        self.errors.lock().unwrap().push(error);
    }
    fn interrupt_relay(&self, key: &str, chat: &str) {
        self.interrupts
            .lock()
            .unwrap()
            .push((key.into(), chat.into()));
    }
    fn relay_platform_ready(&self, platform: &str) {
        self.ready.lock().unwrap().push(platform.to_owned());
    }
    fn admit_message(&self, event: MessageEvent) -> Admission {
        if event.text == "retry" {
            return Admission::Retry;
        }
        self.handle_message(event);
        Admission::Accepted
    }
}

#[tokio::test]
async fn buffered_frames_retry_deduplicate_ack_interrupts_and_preserve_discord_authority() {
    let home = tempfile::tempdir().unwrap();
    let mut server = Server::start(None).await;
    let profile = settings(
        home.path(),
        &Value::Null,
        &json!({"GATEWAY_RELAY_URL":server.base,"GATEWAY_RELAY_PLATFORMS":"discord"}),
    );
    let probe = GatewayProbe::new();
    let channel = RelayChannel::new(profile, probe.clone());
    let mut peer = open(&channel, &mut server, &["discord"]).await;
    let mut event = json!({"message_id":"m","source":{"platform":"discord","chat_id":"44","user_id":"55","chat_name":"name","chat_topic":"topic"},"text":"retry"});
    let rejected = json!({"type":"inbound","event":event,"bufferId":"retry"});
    event["text"] = json!("ready");
    let accepted = json!({"type":"inbound","event":event,"bufferId":"accepted"});
    let first = format!("not-json\n{rejected}\n{accepted}\n{accepted}\n");
    let (a, b) = first.split_at(21);
    peer.send(Frame::binary(a.to_owned())).await.unwrap();
    peer.send(Frame::text(b.to_owned())).await.unwrap();
    for _ in 0..2 {
        assert_eq!(next(&mut peer).await["bufferId"], "accepted");
    }
    put(
        &mut peer,
        &json!({"type":"interrupt_inbound","session_key":"s","chat_id":"44"}),
    )
    .await;
    let mut payload = cases("discord")[1].0.clone();
    for user in ["unseen", "55"] {
        payload["body"]["user"]["id"] = json!(user);
        put(
            &mut peer,
            &json!({"type":"passthrough_forward","forward":super::forward(&payload)}),
        )
        .await;
    }
    event["message_id"] = json!("button");
    event["prompt_response"] = json!({"prompt_id":"foreign"});
    put(
        &mut peer,
        &json!({"type":"inbound","event":event,"bufferId":"prompt"}),
    )
    .await;
    assert_eq!(next(&mut peer).await["bufferId"], "prompt");
    let events = probe.recorder.events.lock().unwrap().clone();
    assert_eq!(events.len(), 2);
    assert_eq!(events[1].text, "/help");
    assert_eq!(events[1].source.chat_name.as_deref(), Some("name"));
    assert_eq!(events[1].source.chat_topic.as_deref(), Some("topic"));
    assert_eq!(events[1].message_id, "d");
    assert_eq!(probe.interrupts.lock().unwrap().len(), 1);
    let (sent, frame) = tokio::join!(channel.send_interrupt("s", Some("manual")), next(&mut peer));
    assert!(sent);
    assert_eq!(
        frame,
        json!({"type":"interrupt","session_key":"s","reason":"manual"})
    );
    close(&channel, peer).await;
    server.finish().await;
}
