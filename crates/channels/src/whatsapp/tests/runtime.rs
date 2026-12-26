use serde_json::json;
use std::fs;

use super::*;
use crate::{
    Proxies,
    testing::{Log, Recorder},
    whatsapp::{
        WhatsAppChannel,
        tests::{answers, cases, home, read, socket},
        transport::Stored,
    },
};

#[tokio::test(start_paused = true)]
async fn batches_by_sender_receipts_and_redacted_logs_match_hermes() {
    let data = cases();
    let expected = answers();
    for (index, case) in data["batch"].as_array().unwrap().iter().enumerate() {
        let home = home();
        let gateway = Arc::new(Recorder::new(&Value::Null, Proxies::default()));
        let profile = WhatsAppChannel::new(read(home.path(), case), gateway.clone());
        let socket = Arc::new(socket::Fake::default());
        let bridge = socket::bridge(&profile, socket.clone());
        let mut dispatcher = Dispatcher::new(profile.adapter.clone(), Endpoint::Local(bridge));
        let messages = case["messages"].as_array().unwrap();
        for raw in messages {
            let event = profile.adapter.receive(raw.clone()).await.unwrap();
            dispatcher.ready(event).await;
        }
        while let Some(answer) = dispatcher.tasks.join_next().await {
            let (chat, event) = answer.unwrap();
            assert!(chat.is_none() && event.is_none());
        }
        if index == 0 {
            assert_eq!(
                *socket.calls.lock().unwrap(),
                [json!({"read":[messages[0]["readReceiptKey"]]})]
            );
        } else {
            assert!(socket.calls.lock().unwrap().is_empty());
        }
        let batches = expected["batch"][index].as_array().unwrap();
        assert_eq!(dispatcher.pending.len(), batches.len());
        let now = Instant::now();
        for batch in batches {
            let (deadline, event) = &dispatcher.pending[s(&batch["key"])];
            assert_eq!(event.source.user_id.as_deref(), batch["sender"].as_str());
            assert_eq!(event.text, batch["text"]);
            assert_eq!(event.message_id, batch["messageId"]);
            assert_eq!((*deadline - now).as_secs_f64(), batch["seconds"]);
        }
        Log::start();
        dispatcher.flush(now).await;
        assert!(gateway.events.lock().unwrap().is_empty());
        dispatcher.flush(now + Duration::from_secs(5)).await;
        assert_eq!(gateway.events.lock().unwrap().len(), batches.len());
        let lines = Log::lines();
        for batch in batches {
            let digest = s(&batch["digest"]);
            assert!(
                lines
                    .iter()
                    .any(|line| line.contains(&format!("Flushing text batch {digest} ("))),
                "{lines:?}"
            );
            assert!(!lines.iter().any(|line| line.contains(s(&batch["sender"]))));
        }
        assert!(dispatcher.pending.is_empty());
    }
}

#[tokio::test(start_paused = true)]
async fn last_chunk_controls_deadline_and_rejected_input_gets_no_receipt() {
    let home = home();
    let cfg = json!({"extra":{"send_read_receipts":true}});
    let gateway = Arc::new(Recorder::new(&Value::Null, Proxies::default()));
    let profile = WhatsAppChannel::new(read(home.path(), &cfg), gateway.clone());
    let socket = Arc::new(socket::Fake::default());
    let bridge = socket::bridge(&profile, socket.clone());
    let mut dispatcher = Dispatcher::new(profile.adapter.clone(), Endpoint::Local(bridge));
    let denied = json!({"isGroup":true,"chatId":"closed@g.us","senderId":"1@s.whatsapp.net",
        "readReceiptKey":{"id":"X","remoteJid":"closed@g.us"},"body":"ignored"});
    dispatcher.inbound(denied).await;
    assert!(dispatcher.tasks.is_empty() && dispatcher.pending.is_empty());
    assert!(socket.calls.lock().unwrap().is_empty());
    let mut event=profile.adapter.receive(json!({"chatId":"1@s.whatsapp.net","senderId":"1@s.whatsapp.net","body":"🎶".repeat(6000)})).await.unwrap();
    let now = Instant::now();
    dispatcher.ready(event.clone()).await;
    dispatcher.flush(now + Duration::from_millis(999)).await;
    assert!(gateway.events.lock().unwrap().is_empty());
    event.text = "last".into();
    dispatcher.ready(event).await;
    dispatcher.flush(now + Duration::from_millis(300)).await;
    let events = gateway.events.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].text, format!("{}\nlast", "🎶".repeat(6000)));
}

#[tokio::test]
async fn owned_receipts_and_poll_votes_remain_distinct_from_inbound_chats() {
    let home = home();
    let profile = crate::whatsapp::tests::channel(home.path(), &json!({}));
    let bridge = socket::bridge(&profile, Arc::default());
    let chat = "123@g.us";
    let member = "123@s.whatsapp.net";
    let mut vote = crate::whatsapp::transport::Vote::default();
    let raw = json!({"vote":{"selectedOptions":["hash"]}});
    vote.aggregation
        .push(json!({"name":"Unknown","voters":[member]}));
    vote.select(&raw);
    assert_eq!(vote.selected, ["hash"]);
    for name in ["one", "", "two"] {
        vote.aggregation
            .push(json!({"name":name,"voters":[member]}));
    }
    vote.select(&raw);
    bridge.delivery("outside", chat, "read", 10, Some(member), None);
    bridge.enqueue_vote("outside", chat, member, &vote, 10);
    bridge.state().track(
        Stored {
            id: "first".into(),
            original: None,
        },
        true,
    );
    bridge.delivery("first", chat, "read", 10, Some(member), None);
    bridge.delivery("first", chat, "error", 11, None, Some("fixture error"));
    bridge.enqueue_vote("first", chat, member, &vote, 12);
    bridge.enqueue_vote("first", chat, member, &vote, 13);
    assert_eq!(bridge.health()["queueLength"], 1);
    let records = bridge.state().drain();
    assert_eq!(records.len(), 4);
    assert_eq!(records[0]["body"], "one, two");
    assert_eq!(records[0]["quotedMessageId"], "first");
    assert_eq!(
        records[0]["nativeMetadata"]["pollUpdate"]["selectedOptions"],
        json!(["one", "two"])
    );
    Log::start();
    Bridge::log_delivery(&records[1]);
    Bridge::log_delivery(&records[2]);
    let lines = Log::lines();
    assert!(lines.iter().any(|line|line.ends_with("WhatsApp delivery status: message=first chat=123@g.us status=read recipient=123@s.whatsapp.net at=10")));
    assert!(lines.iter().any(|line|line.ends_with("WhatsApp delivery status: message=first chat=123@g.us status=error at=11 error=fixture error")));
    assert_eq!(records[3]["event"], "session_health");
    assert_eq!(
        fs::read_to_string(
            profile
                .adapter
                .settings
                .session
                .with_file_name("bridge.log")
        )
        .unwrap(),
        ""
    );
}

#[tokio::test]
async fn terminal_failures_and_stopped_sends_are_reported() {
    use crate::{Channel as _, Recipient};
    let home = home();
    let profile = crate::whatsapp::tests::channel(home.path(), &json!({}));
    let bridge = socket::bridge(&profile, Arc::default());
    for (failure, wanted, retry) in [
        (native::exited(), "whatsapp_bridge_exited", true),
        (
            native::passkey_required(),
            "whatsapp_passkey_required",
            false,
        ),
    ] {
        let mut active = Running::fixture(&bridge);
        active.stop = CancellationToken::new();
        assert!(
            matches!(&failure,ConnectError::Fatal{code,is_retryable,..} if *code==wanted && *is_retryable==retry)
        );
        active.failure.set(failure.to_string()).unwrap();
        active.stop.cancel();
        *profile.running.lock().await = Some(active);
        let error = profile
            .send(&Recipient::chat("123"), "stopped")
            .await
            .unwrap_err();
        assert_eq!(error.text, failure.to_string());
        profile.disconnect().await;
        assert_eq!(
            profile
                .send(&Recipient::chat("123"), "after")
                .await
                .unwrap_err()
                .text,
            "Not connected"
        );
    }
}

#[tokio::test]
async fn hermes_control_commands_follow_ordinary_whatsapp_text() {
    let home = home();
    let profile = crate::whatsapp::tests::channel(home.path(), &json!({}));
    for command in ["/stop", "/approve", "/deny"] {
        let mut dispatcher = Dispatcher::new(
            profile.adapter.clone(),
            Endpoint::Local(socket::bridge(&profile, Arc::default())),
        );
        for (id, body) in [("a", "first"), ("b", command)] {
            dispatcher.inbound(json!({"chatId":"1@s.whatsapp.net","senderId":"1@s.whatsapp.net","messageId":id,"body":body})).await;
        }
        let (_, held) = dispatcher.pending.values().next().unwrap();
        assert_eq!(held.text, format!("first\n{command}"));
        assert_eq!(held.message_id, "a");
    }
}

fn adoption_router(
    bridge: Arc<Bridge>,
    selected: Arc<std::sync::atomic::AtomicU8>,
) -> axum::Router {
    bridge::router(bridge).layer(axum::middleware::from_fn(
        move |request: axum::extract::Request, next: axum::middleware::Next| {
            use axum::response::IntoResponse as _;
            let mode = selected.load(std::sync::atomic::Ordering::Relaxed);
            async move {
                if request.uri().path().starts_with("/chat/") {
                    return "malformed".into_response();
                }
                if request.uri().path() == "/messages" {
                    match mode {
                        1 => return axum::http::StatusCode::SERVICE_UNAVAILABLE.into_response(),
                        2 => return "malformed".into_response(),
                        _ => (),
                    }
                }
                next.run(request).await
            }
        },
    ))
}

#[tokio::test]
async fn hermes_reuses_matching_bridge_and_rejects_unverified_restart() {
    use crate::Channel as _;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let home = tempfile::tempdir().unwrap();
    let profile =
        crate::whatsapp::tests::channel(home.path(), &json!({"extra":{"bridge_port":port}}));
    let cfg = profile.adapter.settings.clone();
    let files = Files::start(&cfg, port).unwrap();
    let socket = Arc::new(socket::Fake::default());
    let bridge = Arc::new(Bridge::new(cfg.clone(), socket.clone(), files));
    bridge.state().status = Status::Connected;
    fs::write(cfg.session.join(session::DATABASE), b"x").unwrap();
    fs::write(cfg.session.join("creds.json"), r#"{"me":{"id":"test"}}"#).unwrap();
    let stop = bridge.stopping.clone();
    let mode = Arc::new(std::sync::atomic::AtomicU8::new(0));
    let app = adoption_router(bridge.clone(), mode.clone());
    let service = tokio::spawn(
        axum::serve(listener, app)
            .with_graceful_shutdown(stop.cancelled_owned())
            .into_future(),
    );
    #[cfg(unix)]
    let log = cfg.session.with_file_name("bridge.log");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&log, fs::Permissions::from_mode(0o644)).unwrap();
    }
    profile.connect(false).await.unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(
            log.metadata().unwrap().permissions().mode() & 0o777,
            if session::private(&cfg) { 0o600 } else { 0o644 }
        );
    }
    profile
        .send(&crate::Recipient::chat("15550000002"), "test")
        .await
        .unwrap();
    assert_eq!(socket.calls.lock().unwrap().len(), 1);
    let fallback = profile.chat_info("15550000002").await;
    assert_eq!(fallback.name, "15550000002");
    assert!(fallback.participants.is_none());
    profile.disconnect().await;
    assert!(cfg.session.join("bridge.pid").exists());
    let probe = || {
        super::super::standalone::Sender::adopt(
            &cfg,
            port,
            ConnectError::Connection("foreign".into()),
        )
    };
    let (sender, _) = probe().await.unwrap().unwrap();
    assert!(
        sender
            .request("shutdown", Some(&json!({"session":cfg.session})))
            .await
            .is_err()
    );
    assert!(!bridge.stopping.is_cancelled());
    bridge
        .state()
        .enqueue(json!({"event":"delivery_status","messageId":"first","status":"read"}));
    for i in 0..5 {
        bridge
            .state()
            .health
            .failed("chat", &i.to_string(), "bad mac", 0);
    }
    let mut dispatcher =
        Dispatcher::new(profile.adapter.clone(), Endpoint::Adopted(Arc::new(sender)));
    Log::start();
    assert_eq!(dispatcher.poll().await, Duration::from_secs(1));
    let logs = Log::lines();
    let position = |needle: &str| logs.iter().position(|l| l.contains(needle)).unwrap();
    assert!(position("cannot decrypt") < position("delivery status"));
    mode.store(1, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(dispatcher.poll().await, Duration::from_secs(1));
    mode.store(2, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(dispatcher.poll().await, Duration::from_secs(6));
    fs::write(cfg.session.join("bridge.env-fingerprint"), "stale").unwrap();
    assert!(probe().await.is_err());
    bridge.stopping.cancel();
    service.await.unwrap().unwrap();
    assert!(TcpListener::bind(("127.0.0.1", port)).await.is_ok());
}

#[test]
fn hermes_allowlist_collapses_devices_and_phone_aliases() {
    let entries = ["+1555", "1555@s.whatsapp.net", "222:1@lid", "+"]
        .map(str::to_owned)
        .into();
    assert_eq!(
        crate::whatsapp::identity::bridge_ids(&entries)
            .into_iter()
            .collect::<Vec<_>>(),
        ["1555", "222"]
    );
}

#[tokio::test(start_paused = true)]
async fn hermes_unresponsive_holder_is_retryable_and_released_port_can_restart() {
    let home = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let cfg = Arc::new(read(home.path(), &json!({"extra":{"bridge_port":port}})));
    fs::create_dir_all(&cfg.session).unwrap();
    fs::write(cfg.session.join(session::TOKEN_FILE), "synthetic").unwrap();
    let probe = || {
        super::super::standalone::Sender::adopt(
            &cfg,
            port,
            ConnectError::Connection("foreign".into()),
        )
    };
    assert!(matches!(
        probe().await,
        Err(ConnectError::Fatal {
            code: "whatsapp_bridge_unresponsive",
            is_retryable: true,
            ..
        })
    ));
    drop(listener);
    assert!(probe().await.unwrap().is_none());
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn hermes_legacy_bridge_requires_matching_start_and_session_before_retirement() {
    use tokio::io::{AsyncBufReadExt as _, BufReader};
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let cfg = Arc::new(read(dir.path(), &json!({"extra":{"bridge_port":port}})));
    fs::create_dir_all(&cfg.session).unwrap();
    fs::write(cfg.session.join(session::TOKEN_FILE), "synthetic").unwrap();
    let script = dir.path().join("whatsapp-bridge/bridge.js");
    fs::create_dir(script.parent().unwrap()).unwrap();
    fs::write(&script,r#"
const http = require("node:http");
const crypto = require("node:crypto");
http.createServer((req,res) => {
  const proof = req.headers["x-hermes-bridge-challenge"];
  if(req.url==="/auth-proof") res.end(JSON.stringify({authProof: crypto.createHmac("sha256","synthetic").update(proof).digest("hex")}));
  else if(req.url==="/health") res.end(JSON.stringify({session: process.argv[5],status:"connected",scriptHash:process.argv[6],sendReadReceipts:process.argv[7]==="true"}));
  else {res.statusCode=404;res.end();}
}).listen(Number(process.argv[3]),"127.0.0.1",()=>console.log("ready"));
"#).unwrap();
    drop(listener);
    let mut child = tokio::process::Command::new("node")
        .arg(script)
        .arg("--port")
        .arg(port.to_string())
        .arg("--session")
        .arg(&cfg.session)
        .arg(bridge::SCRIPT_HASH)
        .arg(cfg.receipts.to_string())
        .kill_on_drop(true)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    assert_eq!(lines.next_line().await.unwrap().as_deref(), Some("ready"));
    let id = child.id().unwrap();
    let stat = fs::read_to_string(format!("/proc/{id}/stat")).unwrap();
    let started_ticks = stat
        .rsplit_once(") ")
        .unwrap()
        .1
        .split_whitespace()
        .nth(19)
        .unwrap();
    let pidfile = cfg.session.join("bridge.pid");
    let probe = || {
        super::super::standalone::Sender::adopt(
            &cfg,
            port,
            ConnectError::Connection("foreign".into()),
        )
    };
    fs::write(&pidfile, format!("{id}\n0\n{port}")).unwrap();
    assert!(probe().await.is_err());
    assert!(child.try_wait().unwrap().is_none());
    fs::write(&pidfile, format!("{id}\n{started_ticks}\n{port}")).unwrap();
    assert!(probe().await.unwrap().is_none());
    child.wait().await.unwrap();
    assert!(!pidfile.exists());
}

#[tokio::test]
async fn hermes_disconnected_receipt_never_reaches_the_socket() {
    let home = home();
    let case = &cases()["batch"][0];
    let profile = crate::whatsapp::tests::channel(home.path(), case);
    let fake = Arc::new(socket::Fake::default());
    let bridge = socket::bridge(&profile, fake.clone());
    let event = profile
        .adapter
        .receive(case["messages"][0].clone())
        .await
        .unwrap();
    bridge.state().status = Status::Disconnected;
    let mut dispatcher = Dispatcher::new(profile.adapter.clone(), Endpoint::Local(bridge));
    dispatcher.ready(event).await;
    dispatcher.tasks.join_next().await.unwrap().unwrap();
    assert!(fake.calls.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn hermes_batch_deadline_fires_while_waiting_for_input() {
    let home = home();
    let gateway = Arc::new(Recorder::new(&Value::Null, Proxies::default()));
    let profile = WhatsAppChannel::new(
        read(
            home.path(),
            &json!({"extra":{"text_batch_delay_seconds":1.5}}),
        ),
        gateway.clone(),
    );
    let mut dispatcher = Dispatcher::new(
        profile.adapter.clone(),
        Endpoint::Local(socket::bridge(&profile, Arc::default())),
    );
    let message =
        |text: &str| json!({"chatId":"1@s.whatsapp.net","senderId":"1@s.whatsapp.net","body":text});
    dispatcher.inbound(message("first")).await;
    dispatcher
        .wait(tokio::time::sleep(Duration::from_secs(2)))
        .await;
    assert_eq!(gateway.events.lock().unwrap()[0].text, "first");
    dispatcher.inbound(message("second")).await;
    assert_eq!(dispatcher.pending.values().next().unwrap().1.text, "second");
}
