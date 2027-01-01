use futures_util::SinkExt as _;
use serde_json::{Value, json};
use std::{path::Path, time::Duration};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::TcpListener,
    time::sleep,
};
use yawc::{Frame, OpCode};

use super::{
    recorder,
    server::Server,
    settings,
    wire::{close, next, open, put, raw, result},
};
use crate::{
    Attachment, Channel, MessageEvent, MessageKind, Platform, RawMessage, Recipient, RelayChannel,
    RelaySettings, SessionSource,
    relay::media::{self, Media},
    testing::Log,
};

fn profile(home: &Path, server: &Server, proxy: Option<&Server>) -> RelaySettings {
    settings(
        home,
        &Value::Null,
        &json!({
            "GATEWAY_RELAY_URL":server.base,"GATEWAY_RELAY_PLATFORMS":"telegram",
            "GATEWAY_RELAY_ID":"synthetic","GATEWAY_RELAY_SECRET":"fixture-key",
            "TMPDIR":home,"http_proxy":proxy.map(|s|s.base.as_str())
        }),
    )
}

fn message(urls: &[&str]) -> MessageEvent {
    let mut event = MessageEvent::new(
        SessionSource::new(Platform::Telegram, "42"),
        "hello",
        MessageKind::Document,
        RawMessage::None,
    );
    event.attachments = urls
        .iter()
        .map(|url| Attachment::new(*url, "application/pdf"))
        .collect();
    event
}

#[tokio::test]
async fn pending_inbound_media_delays_ack_but_allows_independent_sends_and_pongs() {
    let home = tempfile::tempdir().unwrap();
    let mut server = Server::start(None).await;
    let channel = RelayChannel::new(profile(home.path(), &server, None), recorder());
    let mut peer = open(&channel, &mut server, &["telegram"]).await;
    server.queue(&json!([[200, "document"]]));
    let (started, release) = server.delay_next_http();
    let url = format!("{}/relay/media/one", server.base);
    put(
        &mut peer,
        &json!({"type":"inbound","bufferId":"delayed",
        "event":{"source":{"platform":"telegram","chat_id":"42"},"media_urls":[url]}}),
    )
    .await;
    tokio::time::timeout(Duration::from_secs(3), started)
        .await
        .unwrap()
        .unwrap();
    peer.send(Frame::ping("fixture")).await.unwrap();
    let pong = raw(&mut peer).await;
    assert_eq!(
        (pong.opcode(), pong.payload().as_ref()),
        (OpCode::Pong, &b"fixture"[..])
    );
    let recipient = Recipient::chat("42");
    let (sent, ()) = tokio::join!(channel.send(&recipient, "hello"), async {
        let frame = next(&mut peer).await;
        result(
            &mut peer,
            &frame,
            &json!({"success":true,"message_id":"first"}),
        )
        .await;
        release.send(()).unwrap();
        assert_eq!(
            next(&mut peer).await,
            json!({"type":"inbound_ack","bufferId":"delayed"})
        );
    });
    assert_eq!(sent.unwrap().message_id.as_deref(), Some("first"));
    close(&channel, peer).await;
    server.finish().await;
}

/// Each part of a file can take half a minute, as in urllib.
#[tokio::test(start_paused = true)]
async fn a_slow_download_ends_only_when_nothing_comes() {
    let home = tempfile::tempdir().unwrap();
    for (pause, is_there) in [(20, true), (31, false)] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let config = settings(
            home.path(),
            &Value::Null,
            &json!({"GATEWAY_RELAY_URL":base,"GATEWAY_RELAY_ID":"mock","GATEWAY_RELAY_SECRET":"fake"}),
        );
        let client = Media::new(&config).unwrap();
        let url = format!("{base}/relay/media/slow");
        let connector = async {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = [0; 4096];
            let _size = stream.read(&mut request).await.unwrap();
            let parts = [
                "HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\n",
                "ab",
                "cd",
                "ef",
            ];
            for part in parts {
                sleep(Duration::from_secs(pause)).await;
                // The gateway can be gone.
                stream.write_all(part.as_bytes()).await.ok();
            }
        };
        Log::start();
        let (found, ()) = tokio::join!(client.download(&config, &url, None), connector);
        assert_eq!(found.is_some(), is_there);
        let warning = format!("relay media download failed for {url}: timed out");
        let is_told = Log::lines().iter().any(|line| line.ends_with(&warning));
        assert_eq!(is_told, !is_there);
    }
}

#[tokio::test]
async fn downloaded_suffixes_follow_hermes_names_and_content_types() {
    let home = tempfile::tempdir().unwrap();
    let connector = Server::start(None).await;
    let config = profile(home.path(), &connector, None);
    let client = Media::new(&config).unwrap();
    let url = format!("{}/relay/media/file", connector.base);
    let answers: Value = crate::testing::read_json("mime_answers.json");
    // These types use Python's built-in first extension on every host.
    let mut observed = Vec::new();
    let mut expected = Vec::new();
    for row in answers["downloads"].as_array().unwrap() {
        let mime = row["mime"].as_str().unwrap();
        if matches!(
            mime,
            "text/xml" | "TEXT/PLAIN" | "AUDIO/MPEG" | "image/jpeg"
        ) {
            connector.queue(&json!([[200,"file",{"Content-Type":mime}]]));
            let (path, shown) = client
                .download(&config, &url, row["name"].as_str())
                .await
                .unwrap();
            let ext = path.extension().unwrap().to_str().unwrap();
            observed.push(json!([format!(".{ext}"), shown.unwrap_or_default()]));
            expected.push(json!([row["suffix"], row["shown"]]));
        }
    }
    assert_eq!(observed.len(), 14);
    assert_eq!(observed, expected);
    connector.finish().await;
}

#[tokio::test]
async fn inbound_files_keep_original_names_but_use_distinct_paths_and_only_local_bearers() {
    let home = tempfile::tempdir().unwrap();
    let connector = Server::start(None).await;
    let foreign = Server::start(None).await;
    let config = profile(home.path(), &connector, None);
    let client = Media::new(&config).unwrap();
    let url = format!("{}/relay/media/file", connector.base);
    let external = format!("{}/relay/media/foreign", foreign.base);
    let content = json!([200,"same",{"Content-Disposition":"attachment; filename=\"report.pdf\""}]);
    connector.queue(
        &json!([content,content,[200,"image",{"Content-Type":"image/png"}],[404,"missing"]]),
    );
    foreign.queue(&json!([[403, "no bearer"]]));
    let mut event = message(&[&url, &url, &url, &url, &external]);
    event.attachments[1].original_name = Some("suggested.txt".into());
    event.media_text_inlined = vec![Some(true), Some(false), None, Some(true), Some(false)];
    Log::start();
    media::localize(&config, Some(&client), &mut event).await;
    let warning = format!("relay media: {} serves a /relay/media/ path", foreign.base);
    assert!(Log::lines().iter().any(|line| line.contains(&warning)));
    assert_eq!(event.attachments.len(), 4);
    assert_eq!(
        event.media_text_inlined,
        vec![Some(true), Some(false), None, Some(false)]
    );
    assert_eq!(
        event.attachments[0].original_name.as_deref(),
        Some("report.pdf")
    );
    assert_eq!(
        event.attachments[1].original_name.as_deref(),
        Some("suggested.txt")
    );
    assert_eq!(event.attachments[0].path.extension().unwrap(), "pdf");
    assert_eq!(event.attachments[1].path.extension().unwrap(), "txt");
    assert_eq!(event.attachments[2].path.extension().unwrap(), "png");
    assert_ne!(event.attachments[0].path, event.attachments[1].path);
    assert_eq!(
        tokio::fs::read(&event.attachments[0].path).await.unwrap(),
        b"same"
    );
    assert_eq!(event.attachments[3].path, Path::new(&external));
    assert_eq!(
        event.text,
        "hello\n[The user sent an attachment (file) that could not be retrieved.]"
    );
    for call in connector.calls() {
        assert!(call.header("authorization").unwrap().starts_with("Bearer "));
        assert_eq!(call.header("user-agent"), Some("ferrmes-Relay/1.0"));
    }
    assert!(foreign.calls()[0].header("authorization").is_none());
    connector.finish().await;
    foreign.finish().await;
}

#[tokio::test]
async fn media_redirect_loses_credentials_when_the_proxy_route_changes() {
    let home = tempfile::tempdir().unwrap();
    let connector = Server::start(None).await;
    let proxy = Server::start(None).await;
    let profile = profile(home.path(), &connector, Some(&proxy));
    let client = Media::new(&profile).unwrap();
    let url = format!("{}/relay/media/file", connector.base);
    let dotted = url.replace("127.0.0.1:", "127.0.0.1.:");
    connector.queue(
        &json!([[302,"",{"Location":dotted}],[302,"",{"Location":"/relay/media/next"}],[200,"ok"]]),
    );
    proxy.queue(&json!([[502, "failed"], [502, "failed"]]));
    let mut event = message(&[&url, &dotted, &url]);
    media::localize(&profile, Some(&client), &mut event).await;
    let direct = connector.calls();
    assert_eq!(direct.len(), 3);
    assert!(direct.iter().all(|c| c.header("authorization").is_some()));
    let via_proxy = proxy.calls();
    assert_eq!(via_proxy.len(), 2);
    for call in via_proxy {
        assert!(call.header("authorization").is_none());
        assert!(call.header("host").unwrap().starts_with("127.0.0.1.:"));
    }
    assert_eq!(event.attachments.len(), 2);
    assert_eq!(event.attachments[0].path, Path::new(&dotted));
    assert_eq!(
        tokio::fs::read(&event.attachments[1].path).await.unwrap(),
        b"ok"
    );
    connector.finish().await;
    proxy.finish().await;
}

#[tokio::test]
async fn media_upload_retries_a_transient_hop_then_sends_the_reference_once() {
    let home = tempfile::tempdir().unwrap();
    let mut server = Server::start(None).await;
    let path = home.path().join("report.pdf");
    tokio::fs::write(&path, b"report").await.unwrap();
    let channel = RelayChannel::new(profile(home.path(), &server, None), recorder());
    let mut peer = open(&channel, &mut server, &["telegram"]).await;
    let mut file = Attachment::new(path, "application/pdf");
    file.original_name = Some("display.pdf".into());
    let to = Recipient::chat("42");
    assert!(
        channel
            .send_attachment_for_platform("unknown", &to, &file, MessageKind::Document, None)
            .await
            .is_err()
    );
    assert!(server.calls().is_empty());
    Log::start();
    server.queue(&json!([[403,"transient"],[200,{"id":"file-id"}]]));
    let (sent, ()) = tokio::join!(
        channel.send_attachment_for_platform(
            "telegram",
            &to,
            &file,
            MessageKind::Document,
            Some("caption")
        ),
        async {
            let frame = next(&mut peer).await;
            assert_eq!(frame["platform"], "telegram");
            assert_eq!(
                frame["action"],
                json!({
                    "op":"send_media","chat_id":"42","media_kind":"document","filename":"display.pdf",
                    "source_url":format!("{}/relay/media/file-id",server.base),"content":"caption",
                    "reply_to":null,"metadata":{"user_id":"42"}
                })
            );
            result(
                &mut peer,
                &frame,
                &json!({"success":true,"message_id":"sent"}),
            )
            .await;
        }
    );
    assert_eq!(sent.unwrap().message_id.as_deref(), Some("sent"));
    let success = "relay media upload of display.pdf succeeded on attempt 2";
    assert!(Log::lines().iter().any(|line| line.ends_with(success)));
    let calls = server.calls();
    assert_eq!(calls.len(), 2);
    for call in calls {
        assert_eq!(call.path, "/relay/media");
        assert_eq!(call.header("content-type"), Some("application/pdf"));
        assert_eq!(call.header("x-media-filename"), Some("display.pdf"));
        assert!(call.header("authorization").is_some());
        assert_eq!(call.body, b"report");
    }
    let client = Media::new(channel.settings()).unwrap();
    for (answer, reason) in [
        (json!({}), "connector answered without a media id"),
        (json!("<html>"), "unreadable connector response: "),
    ] {
        server.queue(&json!([[200, answer]]));
        Log::start();
        let path = file.path.to_str().unwrap();
        let refused = client.upload(channel.settings(), path, Some("display.pdf"));
        assert!(refused.await.unwrap_err().starts_with(reason));
        let warning = format!("relay media upload of display.pdf failed (attempt 1/3): {reason}");
        assert!(Log::lines().iter().any(|line| line.contains(&warning)));
    }
    server.calls();
    server.queue(&json!([[200, {"id":"file-id"}]]));
    let path = file.path.to_str().unwrap();
    let sent = client.upload(channel.settings(), path, Some("résumé.pdf"));
    sent.await.unwrap();
    let name = &server.calls()[0].headers["x-media-filename"];
    assert_eq!(name.as_bytes(), b"r\xe9sum\xe9.pdf");
    // Hermes cannot send a name with other letters, and does not try it again.
    let refused = client.upload(channel.settings(), path, Some("דוח.pdf"));
    let reason = "unreadable connector response: 'latin-1' codec can't encode characters in position 0-2: ordinal not in range(256)";
    assert_eq!(refused.await.unwrap_err(), reason);
    assert!(server.calls().is_empty());
    close(&channel, peer).await;
    server.finish().await;
}

#[tokio::test]
async fn failures_send_one_notice_but_a_decline_and_an_ambiguous_result_never_repeat() {
    let home = tempfile::tempdir().unwrap();
    let mut server = Server::start(None).await;
    let file = home.path().join("private.pdf");
    tokio::fs::write(&file, b"report").await.unwrap();
    let channel = RelayChannel::new(profile(home.path(), &server, None), recorder());
    let mut peer = open(&channel, &mut server, &["telegram"]).await;
    let to = Recipient::chat("42");
    server.queue(&json!([[400, "denied fixture-key"]]));
    let (failed, ()) = tokio::join!(
        channel.send_document(&to, file.to_str().unwrap(), Some("name.pdf"), None),
        async {
            let frame = next(&mut peer).await;
            assert_eq!(frame["action"]["op"], "send");
            assert!(!frame.to_string().contains("private.pdf"));
            result(
                &mut peer,
                &frame,
                &json!({"success":true,"message_id":"notice"}),
            )
            .await;
        }
    );
    let error = failed.unwrap_err();
    assert!(!error.text.contains("fixture-key"));
    assert_eq!(error.raw_response.unwrap()["failure_notice_sent"], true);
    assert_eq!(error.ids.unwrap().message_id.as_deref(), Some("notice"));
    assert_eq!(server.calls().len(), 1);
    for answer in [
        json!({"success":false,"code":"egress_declined"}),
        json!({"success":false,"error":"EGRESS DECLINED: no route"}),
    ] {
        let (decline, ()) = tokio::join!(
            channel.send_image(&to, "https://cdn.test/file", None),
            async {
                let frame = next(&mut peer).await;
                assert_eq!(frame["action"]["op"], "send_media");
                result(&mut peer, &frame, &answer).await;
            }
        );
        let error = decline.unwrap_err();
        assert_eq!(*error.raw_response.unwrap(), answer);
        assert!(error.text.to_lowercase().contains("egress declined"));
    }
    let (lost, ()) = tokio::join!(
        channel.send_image(&to, "https://cdn.test/image", None),
        async {
            let frame = next(&mut peer).await;
            assert_eq!(frame["action"]["op"], "send_media");
            peer.send(Frame::close(1000u16.into(), "")).await.unwrap();
        }
    );
    assert_eq!(lost.unwrap().raw_response.unwrap()["ambiguous"], true);
    assert_eq!(channel.write_attempts(), 5);
    channel.disconnect().await;
    drop(peer);
    server.finish().await;
}

#[tokio::test]
async fn unreadable_empty_oversized_and_truncated_files_are_not_delivered() {
    use crate::testing::Log;
    use tokio::{
        io::{AsyncReadExt as _, AsyncWriteExt as _},
        net::TcpListener,
    };
    Log::start();
    let home = tempfile::tempdir().unwrap();
    let server = Server::start(None).await;
    let config = profile(home.path(), &server, None);
    let client = Media::new(&config).unwrap();
    let path = home.path().join("test.pdf");
    let name = path.to_str().unwrap();
    assert_eq!(
        client.upload(&config, name, None).await.unwrap_err(),
        "attachment file is unreadable"
    );
    let file = tokio::fs::File::create(&path).await.unwrap();
    assert!(
        client
            .upload(&config, name, None)
            .await
            .unwrap_err()
            .contains("size 0")
    );
    file.set_len(26_214_401).await.unwrap();
    assert!(
        client
            .upload(&config, name, None)
            .await
            .unwrap_err()
            .contains("size 26214401")
    );
    let logs = Log::lines();
    for reason in [
        format!("cannot read {name}"),
        format!("{name} size 0 outside (0, 26214400]"),
        format!("{name} size 26214401 outside (0, 26214400]"),
    ] {
        assert!(
            logs.iter()
                .any(|s| s.ends_with(&format!("relay media upload: {reason}")))
        );
    }
    assert!(server.calls().is_empty());
    server.queue(&json!([[404, "missing"], [200, ""]]));
    let url = format!("{}/relay/media/{}", server.base, "a".repeat(210));
    Log::start();
    for _ in 0..2 {
        assert!(client.download(&config, &url, None).await.is_none());
    }
    assert_eq!(
        Log::lines()
            .iter()
            .filter(|line| line.ends_with(&format!(
                "relay media download failed for {url}: HTTP Error 404: Not Found"
            )))
            .count(),
        1
    );
    server.finish().await;
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let config = settings(
        home.path(),
        &Value::Null,
        &json!({"GATEWAY_RELAY_URL":base,"GATEWAY_RELAY_ID":"gw","GATEWAY_RELAY_SECRET":"test"}),
    );
    let client = Media::new(&config).unwrap();
    let mut event = message(&[&format!("{base}/relay/media/truncated")]);
    let reply = async {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = [0; 4096];
        let read = socket.read(&mut request).await.unwrap();
        assert!(read > 0);
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 20\r\nConnection: close\r\n\r\ncut")
            .await
            .unwrap();
    };
    tokio::time::timeout(Duration::from_secs(3), async {
        tokio::join!(reply, media::localize(&config, Some(&client), &mut event));
    })
    .await
    .unwrap();
    assert!(Log::lines().iter().any(|s| s.ends_with(&format!(
        "relay media download incomplete: {base}/relay/media/truncated"
    ))));
    assert_eq!(event.attachments, []);
}
