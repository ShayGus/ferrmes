use std::{sync::Arc, time::Duration};

use serde_json::{Value, json};
use tokio::time::{sleep, timeout};

use crate::telegram::{api::Api, runtime::Link};
use crate::{
    ApprovalAnswer, Channel, CommandApproval, ConnectError, Proxies, Question, Recipient,
    SendResult, SlashConfirm, TelegramChannel, TelegramRoute,
    testing::{Log, Recorder},
    text::first_characters,
};

use super::{cases, peer::Peer, setting};

pub(super) fn recorder() -> Arc<Recorder> {
    Arc::new(Recorder::new(
        &json!({"gateway":{"trust_env":false}}),
        Proxies::from_variables([]),
    ))
}

/// The log of the connection, without the lines that only the server and the settings of this test cause.
fn lines() -> Vec<String> {
    let mut lines = Log::lines();
    lines.retain(|line| {
        (line.contains(crate::telegram::runtime::LOG) || line.contains(" telegram.ext"))
            && !line.contains("Using custom Telegram base_url")
            && !line.contains("fallback-IP transport disabled via env")
    });
    lines
}

fn recipient(input: &Value) -> Recipient {
    let metadata = &input["metadata"];
    Recipient {
        chat_id: input["chat"].as_str().unwrap_or("-12").to_owned(),
        reply_to: setting(&input["reply"]),
        thread_id: setting(&metadata["thread_id"]),
        notify: metadata["notify"].as_bool(),
        telegram: Some(TelegramRoute {
            hermes_profile: setting(&metadata["hermes_profile"]),
            direct_messages_topic_id: setting(&metadata["direct_messages_topic_id"]),
            reply_to_message_id: setting(&metadata["telegram_reply_to_message_id"]),
            dm_topic_reply_fallback: metadata["telegram_dm_topic_reply_fallback"] == true,
            dm_topic_created_for_send: metadata["telegram_dm_topic_created_for_send"] == true,
            job_id: setting(&metadata["job_id"]),
            expect_edits: metadata["expect_edits"] == true,
        }),
        ..Recipient::default()
    }
}

fn result(result: SendResult) -> Value {
    match result {
        Ok(sent) => {
            json!({"ok":true,"raw":sent.raw_response,"id":sent.message_id,"error":null,"retry":false,"after":sent.retry_after.map(|wait|wait.as_secs_f64())})
        }
        Err(err) => {
            json!({"ok":false,"raw":err.raw_response,"id":err.ids.as_ref().and_then(|ids|ids.message_id.as_deref()),"error":err.text,"retry":err.is_retryable,"after":err.retry_after.map(|wait|wait.as_secs_f64())})
        }
    }
}

fn body(input: &Value) -> String {
    let count = usize::try_from(input["repeat"].as_u64().unwrap_or(1)).unwrap();
    input["text"]
        .as_str()
        .unwrap_or("Hello **world**!")
        .repeat(count)
}

pub(super) async fn card(
    channel: &TelegramChannel,
    to: &Recipient,
    input: &Value,
    op: &str,
    text: String,
) -> SendResult {
    let session_key = "test".to_owned();
    match op {
        "approval" => {
            channel
                .send_command_approval(
                    to,
                    &CommandApproval {
                        timeout_seconds: 300,
                        smart_denied: false,
                        request_id: Some("req-01".to_owned()),
                        session_key,
                        command: text,
                        reason: "Check output".to_owned(),
                        answers: vec![
                            ApprovalAnswer::Once,
                            ApprovalAnswer::Session,
                            ApprovalAnswer::Always,
                            ApprovalAnswer::Deny,
                        ],
                    },
                )
                .await
        }
        "confirm" => {
            channel
                .send_slash_confirm(
                    to,
                    &SlashConfirm {
                        id: "confirm-01".to_owned(),
                        session_key,
                        title: "Clear <this>?".to_owned(),
                        text,
                    },
                )
                .await
        }
        "question" => {
            channel
                .send_question(
                    to,
                    &Question {
                        id: "which".to_owned(),
                        session_key,
                        text,
                        choices: input["choices"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|v| v.as_str().unwrap().to_owned())
                            .collect(),
                        takes_many: input["many"] == true,
                    },
                )
                .await
        }
        _ => panic!("invalid keyboard type {op}"),
    }
}

pub(super) async fn operate(peer: &Peer, channel: &TelegramChannel, input: &Value) -> Value {
    let to = &recipient(input);
    let text = body(input);
    let chat = &to.chat_id;
    let name = input["name"].as_str().unwrap_or("sample.txt");
    let file = peer.home.path().join(name);
    std::fs::write(&file, b"sample bytes").unwrap();
    let path = file.to_str().unwrap();
    let caption = Some(text.as_str());
    let url = "https://example.org/file.gif";
    let delivery = match input["op"].as_str().unwrap() {
        "send" => channel.send(to, &text).await,
        "edit" => {
            channel
                .edit_message(to, "45", &text, input["last"] == true)
                .await
        }
        "draft" => channel.send_draft(to, 51, &text).await,
        "delete" => return json!(channel.delete_message(chat, "45").await),
        "typing" => {
            channel.send_typing(to).await;
            return Value::Null;
        }
        "info" => {
            let info = channel.chat_info(chat).await;
            return if info.error.is_some() {
                json!({"name":info.name,"type":info.kind.as_str(),"error":info.error})
            } else {
                json!({"name":info.name,"type":info.kind.as_str(),"username":info.username,"is_forum":info.is_forum})
            };
        }
        op @ ("approval" | "question" | "confirm") => card(channel, to, input, op, text).await,
        // The Python oracle replaces public URL validation. Exercise exactly
        // the subsequent API operation without real DNS or a public download.
        "image" => {
            channel
                .core
                .image_request(
                    &channel.api().unwrap(),
                    to,
                    url,
                    caption,
                    crate::telegram::outbound::files::ImageStep::Url,
                    crate::telegram::outbound::files::Stage::Initial,
                )
                .await
        }
        "animation" => channel.send_animation(to, url, caption).await,
        "document" => channel.send_document(to, path, None, caption).await,
        "image_file" => channel.send_image_file(to, path, caption).await,
        "video" => channel.send_video(to, path, caption).await,
        "voice" => channel.send_voice(to, path, caption).await,
        unknown => panic!("unhandled Telegram oracle step {unknown}"),
    };
    if input["resume"] == true {
        let error = delivery.unwrap_err();
        return result(channel.resume_partial_send(to, &error).await.unwrap());
    }
    result(delivery)
}

#[tokio::test]
async fn recorded_ptb_requests_and_hermes_delivery_results() {
    for (i, (input, answer)) in cases::<Value, Value>("outgoing").into_iter().enumerate() {
        let peer = Peer::new(&input).await;
        let channel = peer.channel(&input, recorder());
        channel.core.controls.seed(400);
        let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
        channel.live.send_replace(Link::Live(Arc::clone(&api)));
        let output = operate(&peer, &channel, &input).await;
        api.close().await;
        let calls = peer.take();
        assert_eq!(
            calls.len(),
            answer["calls"].as_array().unwrap().len(),
            "step {i} / {input}: {output}"
        );
        for (n, (call, expected)) in calls
            .iter()
            .zip(answer["calls"].as_array().unwrap())
            .enumerate()
        {
            assert_eq!(call, expected, "step {i} / call {n} / {input}");
        }
        assert_eq!(output, answer["result"], "step {i} / {input}");
        let expected = answer["index"].as_array().unwrap();
        for record in expected {
            let chat = record[0].as_str().unwrap();
            let message = record[1].as_str().unwrap();
            let text = record[2].as_str().unwrap();
            let value = channel.core.output.index.lookup(chat, message).await;
            // rich_sent_store keeps a 2,000-character prefix of each entry.
            assert_eq!(
                value.as_deref(),
                Some(first_characters(text, 2000)),
                "step {i} / {input}"
            );
        }
        let index = peer.home.path().join("state/rich_sent_index.json");
        if expected.is_empty() {
            assert!(!index.exists(), "step {i} / {input}");
        }
        peer.close().await;
    }
}

#[tokio::test]
async fn startup_and_final_offset_ack_match_telegram() {
    for (input, answer) in cases::<Value, Value>("connect") {
        Log::start();
        let peer = Peer::new(&input).await;
        let channel = peer.channel(&input, recorder());
        let has_lost_telegram = answer["log"].to_string().contains("in degraded");
        let actual = match channel.connect(input["reconnect"] == true).await {
            Ok(connected) => {
                if connected.listener_url.is_none() && !has_lost_telegram {
                    timeout(Duration::from_secs(3), async {
                        while peer.state.lock().unwrap().polls == 0 {
                            sleep(Duration::from_millis(5)).await;
                        }
                    })
                    .await
                    .unwrap();
                }
                channel.disconnect().await;
                json!([true, null, null, true])
            }
            Err(ConnectError::Fatal {
                code,
                text,
                is_retryable,
            }) => {
                if answer["log"].to_string().contains("Disconnected") {
                    channel.disconnect().await;
                }
                json!([false, code, text, is_retryable])
            }
            Err(err) => panic!("unexpected connect error {err}"),
        };
        assert_eq!(actual, answer["result"], "{input}");
        assert_eq!(json!(peer.take()), answer["calls"], "{input}");
        let mut expected: Vec<String> = serde_json::from_value(answer["log"].clone()).unwrap();
        let mut log = lines();
        if input["reconnect"] == true {
            // The first answer of getUpdates and the end of the connecting race, in Hermes too.
            expected.sort();
            log.sort();
        }
        assert_eq!(log, expected, "{input}");
        peer.close().await;
    }
}

/// Between a failed request for messages and the restart, messages still arrive and answers go out.
#[tokio::test]
async fn messages_arrive_before_the_restart_as_in_hermes() {
    for (input, answer) in cases::<Value, Value>("outage") {
        Log::start();
        let peer = Peer::new(&input).await;
        let gateway = recorder();
        let channel = peer.channel(&input, gateway.clone());
        channel.connect(false).await.unwrap();
        let asked = async |key: &str| {
            let count = input[key].as_u64().unwrap();
            timeout(Duration::from_secs(15), async {
                while (peer.state.lock().unwrap().polls as u64) < count {
                    sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
        };
        asked("until").await;
        timeout(Duration::from_secs(3), async {
            while gateway.events.lock().unwrap().is_empty() {
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let sent = channel.send(&Recipient::chat("7"), "Answer").await;
        asked("end").await;
        channel.disconnect().await;
        let mut calls = peer.take();
        for call in &mut calls {
            if call[0] != "getUpdates" {
                *call = call[0].take();
            }
        }
        assert_eq!(json!(calls), answer["calls"], "{input}");
        let received: Vec<_> = gateway
            .events
            .lock()
            .unwrap()
            .iter()
            .map(|e| e.text.clone())
            .collect();
        assert_eq!(json!(received), answer["received"], "{input}");
        assert_eq!(json!([sent.is_ok(), null]), answer["sent"], "{input}");
        let mut log = lines();
        log.retain(|line| !line.contains("Flushing"));
        log.sort_by_key(|line| line.contains(" telegram.ext"));
        assert_eq!(json!(log), answer["log"], "{input}");
        peer.close().await;
    }
}

#[tokio::test]
async fn polling_settlement_preserves_egress_and_resume_keeps_the_server_queue() {
    for (input, answer) in cases::<Value, Value>("settlement") {
        Log::start();
        let peer = Peer::new(&input).await;
        let channel = peer.channel(&input, recorder());
        channel.connect(false).await.unwrap();
        let mut results = vec![json!(true), Value::Null, Value::Null, json!(true)];
        for action in input["drain"].as_array().unwrap() {
            results.push(match action.as_str().unwrap() {
                "stop" => json!(channel.stop_inbound().await.unwrap()),
                "settle" => json!(channel.settle_inbound_for_restart().await.unwrap()),
                "resume" => json!(channel.resume_inbound_after_restart().await.unwrap()),
                "send" => json!(
                    channel
                        .send(&Recipient::chat("42"), "Drain notice")
                        .await
                        .unwrap()
                        .message_id
                ),
                "poll" => {
                    timeout(Duration::from_secs(3), async {
                        while !lines().last().unwrap().contains("getUpdates progressing") {
                            sleep(Duration::from_millis(5)).await;
                        }
                    })
                    .await
                    .unwrap();
                    continue;
                }
                action => panic!("unrecognized drain action {action}"),
            });
        }
        channel.disconnect().await;
        assert_eq!(json!(results), answer["result"], "{input}");
        assert_eq!(json!(peer.take()), answer["calls"], "{input}");
        assert_eq!(json!(lines()), answer["log"], "{input}");
        peer.close().await;
    }
}

/// Advance only the chat's outstanding penalty. Keep socket I/O on the
/// ordinary clock so a paused timer cannot expire an in-flight request.
async fn finish_upload(channel: &TelegramChannel, api: &Api, chat: &str) {
    let mut done = Box::pin(api.finish_background());
    timeout(Duration::from_secs(50), async {
        loop {
            tokio::select! {
                ()=&mut done=>break,
                ()=sleep(Duration::from_millis(5))=>{
                    if let Some(wait)=channel.core.output.traffic.remaining(chat).await{
                        tokio::time::pause();
                        tokio::time::advance(wait+Duration::from_millis(5)).await;
                        tokio::time::resume();
                    }
                }
            }
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn deferred_media_keeps_the_original_bytes_and_reports_only_a_confirmed_failure() {
    for (input, answer) in cases::<Value, Value>("deferred") {
        let peer = Peer::new(&input).await;
        let channel = peer.channel(&input, recorder());
        let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
        channel.live.send_replace(Link::Live(Arc::clone(&api)));
        let output = operate(&peer, &channel, &input).await;
        std::fs::remove_file(peer.home.path().join(input["name"].as_str().unwrap())).unwrap();
        finish_upload(&channel, &api, &recipient(&input).chat_id).await;
        api.close().await;
        assert_eq!(json!(peer.take()), answer["calls"], "{input}");
        assert_eq!(output, answer["result"], "{input}");
        for row in answer["index"].as_array().unwrap() {
            let saved = channel
                .core
                .output
                .index
                .lookup(row[0].as_str().unwrap(), row[1].as_str().unwrap())
                .await;
            assert_eq!(saved.as_deref(), row[2].as_str(), "{input}");
        }
        peer.close().await;
    }
}

#[tokio::test]
async fn hermes_standalone_split_cap_sends_file_before_rich_or_legacy() {
    let input = json!({"extra":{"rich_messages":false}});
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, recorder());
    let sent = channel
        .standalone_send(&recipient(&input), &"x".repeat(40000), &[], false)
        .await
        .unwrap();
    let calls = peer.take();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0][0], "sendDocument");
    assert_eq!(calls[0][2]["document"][2], "78".repeat(40000));
    assert_eq!(
        sent.raw_response.unwrap()["warnings"][0],
        "Message was longer than the Telegram split cap; sent it as a file"
    );
    peer.close().await;
}

#[tokio::test]
async fn hermes_standalone_rejected_document_keeps_all_text_receipts() {
    let input = json!({"extra":{"rich_messages":false},"errors":[[400,"upload rejected"]]});
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, recorder());
    let sent = channel
        .standalone_send(&recipient(&input), &"x".repeat(40000), &[], false)
        .await
        .unwrap();
    let calls = peer.take();
    assert_eq!(calls[0][0], "sendDocument");
    let calls = &calls[1..];
    assert!(!peer.home.path().join("state/rich_sent_index.json").exists());
    assert!(calls.len() > 8 && calls.iter().all(|c| c[0] == "sendMessage"));
    let ids: Vec<_> = (211..211 + calls.len()).map(|id| id.to_string()).collect();
    assert_eq!(sent.message_id, ids.last().cloned());
    assert_eq!(
        sent.raw_response.unwrap()["delivered_message_ids"],
        json!(ids)
    );
    peer.close().await;
}

#[tokio::test]
async fn hermes_standalone_server_error_then_refusal_cannot_be_replayed() {
    let input =
        json!({"errors":[[500,"Internal Server Error"],[400,"Bad Request: chat not found"]]});
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, recorder());
    let error = channel
        .standalone_send(&recipient(&input), "hello", &[], false)
        .await
        .unwrap_err();
    assert!(!error.is_retryable && error.is_final);
    assert_eq!(error.raw_response.unwrap()["delivery_uncertain"], true);
    assert_eq!(peer.take().len(), 2);
    peer.close().await;
}

#[tokio::test]
async fn hermes_standalone_waits_out_six_second_flood() {
    let input = json!({"errors":[[429,"Retry",6]]});
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, recorder());
    let started = tokio::time::Instant::now();
    let sent = channel
        .standalone_send(&recipient(&input), "hello", &[], false)
        .await
        .unwrap();
    assert!(started.elapsed() >= Duration::from_secs(6));
    assert_eq!(sent.message_id.as_deref(), Some("211"));
    assert_eq!(peer.take().len(), 2);
    peer.close().await;
}

#[tokio::test]
async fn hermes_standalone_lost_second_chunk_keeps_first_id() {
    let input = json!({"errors":[null,[504,"Gateway Timeout"]]});
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, recorder());
    let error = channel
        .standalone_send(&recipient(&input), &"x".repeat(5000), &[], false)
        .await
        .unwrap_err();
    assert!(!error.is_retryable && error.is_final);
    let raw = error.raw_response.unwrap();
    assert_eq!(raw["delivery_uncertain"], true);
    assert_eq!(raw["delivered_message_ids"], json!(["211"]));
    peer.close().await;
}

#[tokio::test]
async fn hermes_standalone_album_500_never_replays_photos() {
    let input = json!({"errors":[[500,"server"],[500,"server"],[500,"server"]]});
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, recorder());
    let file = peer.home.path().join("test.jpg");
    std::fs::write(&file, b"photo").unwrap();
    let files = vec![(file.display().to_string(), false); 2];
    let sent = channel
        .standalone_send(&recipient(&input), "", &files, false)
        .await
        .unwrap();
    let calls = peer.take();
    assert_eq!(calls.len(), 3);
    assert!(calls.iter().all(|c| c[0] == "sendMediaGroup"));
    assert_eq!(sent.raw_response.unwrap()["ambiguous"], true);
    peer.close().await;
}

#[tokio::test]
async fn hermes_standalone_forum_media_clears_missing_thread_once() {
    for count in [1, 12] {
        let input = json!({"chat":"-10042","metadata":{"thread_id":"7"},"errors":[[400,"Bad Request: message thread not found"]]});
        let peer = Peer::new(&input).await;
        let channel = peer.channel(&input, recorder());
        let file = peer
            .home
            .path()
            .join(if count == 1 { "test.pdf" } else { "test.jpg" });
        std::fs::write(&file, b"upload").unwrap();
        let files = vec![(file.display().to_string(), false); count];
        channel
            .standalone_send(&recipient(&input), "", &files, false)
            .await
            .unwrap();
        let calls = peer.take();
        assert_eq!(calls.len(), if count == 1 { 2 } else { 3 });
        assert_eq!(calls[0][1]["message_thread_id"], "7");
        assert!(
            calls[1..]
                .iter()
                .all(|c| c[1].get("message_thread_id").is_none())
        );
        peer.close().await;
    }
}

#[tokio::test]
async fn hermes_standalone_deleted_private_topic_does_not_send_to_root() {
    let input =
        json!({"chat":"1234","metadata":{"thread_id":"7"},"errors":[[400,"TOPIC_DELETED"]]});
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, recorder());
    assert!(
        channel
            .standalone_send(&recipient(&input), "<b>hello</b>", &[], false)
            .await
            .is_err()
    );
    assert_eq!(peer.take().len(), 1);
    peer.close().await;
}

#[tokio::test]
async fn hermes_standalone_html_keeps_receipts_in_memory() {
    let input = json!({});
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, recorder());
    let sent = channel
        .standalone_send(&recipient(&input), "<b>hello</b>", &[], false)
        .await
        .unwrap();
    assert_eq!(sent.message_id.as_deref(), Some("211"));
    assert_eq!(peer.take()[0][1]["parse_mode"], "HTML");
    assert!(!peer.home.path().join("state/rich_sent_index.json").exists());
    peer.close().await;
}

#[tokio::test]
async fn hermes_partial_rich_handoff_replaces_confirmed_parts_only_after_upload() {
    let input = json!({"extra":{"rich_messages":true},"errors":[null,[400,"unsupported"]]});
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, recorder());
    let text = details(4);
    let sent = channel
        .standalone_send(&recipient(&input), &text, &[], false)
        .await
        .unwrap();
    let calls = peer.take();
    assert_eq!(
        calls
            .iter()
            .map(|c| c[0].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "sendRichMessage",
            "sendRichMessage",
            "sendDocument",
            "deleteMessage"
        ]
    );
    assert_eq!(calls[3][1]["message_id"], "211");
    assert_eq!(sent.message_id.as_deref(), Some("212"));
    assert_eq!(
        sent.raw_response.unwrap()["warnings"][0],
        "Message was longer than the Telegram split cap; sent it as a file"
    );
    peer.close().await;
}

#[tokio::test]
async fn hermes_connected_document_reports_the_file_receipt() {
    let input = json!({});
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, recorder());
    let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
    channel.live.send_replace(Link::Live(Arc::clone(&api)));
    let sent = channel
        .send(&recipient(&input), &"x".repeat(40000))
        .await
        .unwrap();
    assert_eq!(
        *sent.raw_response.unwrap(),
        json!({"message_ids":["211"],"sent_as_file":true})
    );
    assert_eq!(peer.take()[0][0], "sendDocument");
    api.close().await;
    peer.close().await;
}

#[tokio::test]
async fn hermes_rich_capability_is_local_to_each_standalone_send() {
    let input = json!({"extra":{"rich_messages":true},"errors":[[400,"no such method"],null,null,[400,"no such method"]]});
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, recorder());
    let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
    channel.live.send_replace(Link::Live(Arc::clone(&api)));
    let to = recipient(&input);
    for (standalone, method) in [
        (true, "sendRichMessage"),
        (true, "sendRichMessage"),
        (false, "sendRichMessage"),
        (false, "sendMessage"),
        (true, "sendRichMessage"),
    ] {
        if standalone {
            channel
                .standalone_send(&to, "- [x] done", &[], false)
                .await
                .unwrap();
        } else {
            channel.send(&to, "- [x] done").await.unwrap();
        }
        assert_eq!(peer.take()[0][0], method);
    }
    api.close().await;
    peer.close().await;
}

#[tokio::test]
async fn hermes_threadless_retry_does_not_cascade_to_plain_text_or_caption() {
    for media in [false, true] {
        let input = json!({"chat":"-10042","metadata":{"thread_id":"7"},"errors":[[400,"message thread not found"],[400,"cannot parse entities"]]});
        let peer = Peer::new(&input).await;
        let channel = peer.channel(&input, recorder());
        let file = peer.home.path().join("test.pdf");
        std::fs::write(&file, b"upload").unwrap();
        let files = vec![(file.display().to_string(), false); usize::from(media)];
        assert!(
            channel
                .standalone_send(&recipient(&input), "hello", &files, false)
                .await
                .is_err()
        );
        let calls = peer.take();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0][1]["message_thread_id"], "7");
        assert!(calls[1][1].get("message_thread_id").is_none());
        peer.close().await;
    }
}

#[tokio::test]
async fn hermes_caption_refusal_retries_plain_only_on_upload() {
    for exists in [false, true] {
        let input = json!({"errors":[[400,if exists {"caption is too long"} else {"cannot parse entities"}]]});
        let peer = Peer::new(&input).await;
        let channel = peer.channel(&input, recorder());
        let file = peer.home.path().join("test.pdf");
        if exists {
            std::fs::write(&file, b"upload").unwrap();
        }
        let result = channel
            .standalone_send(
                &recipient(&input),
                "hello",
                &[(file.display().to_string(), false)],
                false,
            )
            .await;
        let calls = peer.take();
        assert_eq!(result.is_ok(), exists);
        if exists {
            assert_eq!(calls.len(), 2);
            assert_eq!(calls[0][1]["parse_mode"], "MarkdownV2");
            assert!(calls[1][1].get("parse_mode").is_none());
            assert_eq!(calls[1][1]["caption"], "hello");
        } else {
            assert_eq!(calls.len(), 1);
            assert_eq!(calls[0][0], "sendMessage");
        }
        peer.close().await;
    }
}

fn details(count: usize) -> String {
    format!(
        "<details>\n<summary>Example</summary>\n\n{}\n</details>\n\n",
        "x".repeat(18000)
    )
    .repeat(count)
}

#[tokio::test]
async fn hermes_public_retry_resumes_only_the_refused_tail() {
    for (text, method, wait) in [
        ("x".repeat(5000), "sendMessage", 7),
        (details(2), "sendRichMessage", 1),
    ] {
        let input =
            json!({"extra":{"rich_messages":true},"errors":[null,[429,"Too many requests",wait]]});
        let peer = Peer::new(&input).await;
        let channel = peer.channel(&input, recorder());
        let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
        channel.live.send_replace(Link::Live(Arc::clone(&api)));
        let sent = crate::send_with_retry(&channel, &recipient(&input), &text)
            .await
            .unwrap();
        let calls = peer.take();
        assert_eq!(calls.len(), 3);
        assert!(calls.iter().all(|call| call[0] == method));
        assert_eq!(calls[1], calls[2]);
        let raw = if method == "sendMessage" {
            json!({"message_ids":["211","212"], "requested_thread_id":null, "thread_fallback":false})
        } else {
            json!({"message_ids":["211","212"]})
        };
        assert_eq!(
            sent,
            crate::Sent {
                raw_response: Some(Box::new(raw)),
                ..crate::Sent::new("211")
            }
        );
        api.close().await;
        peer.close().await;
    }
}

#[tokio::test]
async fn hermes_public_retry_attempts_oversized_rich_document_once() {
    for rejected in [false, true] {
        let errors = if rejected {
            json!([
                [400, "refused"],
                [429, "Too many requests", 1],
                [400, "unsupported"]
            ])
        } else {
            json!([])
        };
        let input = json!({"extra":{"rich_messages":true},"errors":errors});
        let peer = Peer::new(&input).await;
        let channel = peer.channel(&input, recorder());
        let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
        channel.live.send_replace(Link::Live(Arc::clone(&api)));
        crate::testing::Log::start();
        crate::send_with_retry(&channel, &recipient(&input), &details(9))
            .await
            .unwrap();
        let calls = peer.take();
        assert_eq!(calls[0][0], "sendDocument");
        if rejected {
            let logs = crate::testing::Log::lines();
            assert!(logs.iter().any(|s| s.contains("Long reply file reply-")
                && s.ends_with("was not confirmed delivered: refused")));
            assert!(logs.iter().any(|s| {
                s.ends_with("Long reply could not be sent as a file; sending it as messages")
            }));
            assert_eq!(calls[1][0], "sendRichMessage");
            assert_eq!(calls[2][0], "sendRichMessage");
            assert!(calls.len() > 10 && calls[3..].iter().all(|call| call[0] == "sendMessage"));
        } else {
            assert_eq!(calls.len(), 1);
        }
        api.close().await;
        peer.close().await;
    }
}

#[tokio::test]
async fn hermes_standalone_refused_rich_tail_is_indexed_after_the_first_receipt() {
    let input = json!({"extra":{"rich_messages":true},"errors":[null,[400,"unsupported"]]});
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, recorder());
    let sent = channel
        .standalone_send(&recipient(&input), &details(2), &[], false)
        .await
        .unwrap();
    assert_eq!(sent.message_id.as_deref(), Some("211"));
    assert_eq!(peer.take()[2][0], "sendMessage");
    assert!(
        channel
            .core
            .output
            .index
            .lookup("-12", "212")
            .await
            .is_some()
    );
    peer.close().await;
}

#[tokio::test]
async fn hermes_flooded_image_upload_restarts_with_url_after_animation_refusal() {
    for wait in [1, 7] {
        let input = json!({"allow_private":"true","errors":[[400,"animation refused"],[400,"URL refused"],[429,"Too many requests",wait],[400,"URL refused"]]});
        let peer = Peer::new(&input).await;
        let channel = peer.channel(&input, recorder());
        let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
        channel.live.send_replace(Link::Live(Arc::clone(&api)));
        let url = format!("{}/file/photo.jpg", peer.listener.base_url());
        peer.state
            .lock()
            .unwrap()
            .files
            .extend([b"first".to_vec(), b"next".to_vec()]);
        let result = channel
            .send_animation(&recipient(&input), &url, Some("caption"))
            .await;
        if wait == 7 {
            assert_eq!(
                result.unwrap_err().raw_response.unwrap()["deferred_upload"],
                true
            );
            finish_upload(&channel, &api, "-12").await;
        } else {
            assert_eq!(result.unwrap().message_id.as_deref(), Some("211"));
        }
        let calls = peer.take();
        assert_eq!(calls.len(), 5);
        assert_eq!(calls[0][0], "sendAnimation");
        assert_eq!(calls[1][1]["photo"], url);
        assert_eq!(calls[2][2]["photo"][2], "6669727374");
        assert_eq!(calls[3], calls[1]);
        assert_eq!(calls[4][2]["photo"][2], "6e657874");
        api.close().await;
        peer.close().await;
    }
}

#[tokio::test]
async fn hermes_rich_retry_recounts_a_refused_markdown_tail() {
    for partial in [false, true] {
        let mut errors = vec![json!([429, "Too many requests", 1])];
        if partial {
            errors.push(Value::Null);
        }
        errors.push(json!([400, "unsupported"]));
        let input = json!({"extra":{"rich_messages":true},"errors":errors});
        let peer = Peer::new(&input).await;
        let channel = peer.channel(&input, recorder());
        let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
        channel.live.send_replace(Link::Live(Arc::clone(&api)));
        let sent = crate::send_with_retry(
            &channel,
            &recipient(&input),
            &details(if partial { 4 } else { 2 }),
        )
        .await
        .unwrap();
        let calls = peer.take();
        assert_eq!(calls[errors.len()][0], "sendDocument");
        assert_eq!(sent.continuation_message_ids, Vec::<String>::new());
        assert_eq!(sent.raw_response.unwrap()["sent_as_file"], true);
        if partial {
            assert_eq!(calls.last().unwrap()[0], "deleteMessage");
            assert_eq!(sent.message_id.as_deref(), Some("212"));
        } else {
            assert_eq!(sent.message_id.as_deref(), Some("211"));
        }
        api.close().await;
        peer.close().await;
    }
}

#[tokio::test]
async fn hermes_rich_textual_wait_does_not_prove_the_request_stayed_local() {
    let input =
        json!({"extra":{"rich_messages":true},"errors":[[429,"Too Many Requests: retry in 90"]]});
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, recorder());
    let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
    channel.live.send_replace(Link::Live(Arc::clone(&api)));
    let error = crate::send_with_retry(&channel, &recipient(&input), &details(2))
        .await
        .unwrap_err();
    assert_eq!(error.retry_after, Some(Duration::from_secs(90)));
    assert!(error.raw_response.is_none());
    assert_eq!(peer.take().len(), 1);
    api.close().await;
    peer.close().await;
}

#[tokio::test]
async fn hermes_gif_only_link_fallback_is_distinct_from_photo_failures() {
    for count in [1, 2] {
        let input = json!({"allow_private":"true","errors":[[400,"animation refused"],[400,"URL refused"],[400,"upload refused"]]});
        let peer = Peer::new(&input).await;
        let channel = peer.channel(&input, recorder());
        let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
        channel.live.send_replace(Link::Live(Arc::clone(&api)));
        peer.state.lock().unwrap().files.push_back(b"gif".to_vec());
        let images: Vec<_> = (0..count)
            .map(|index| crate::Image {
                url: format!("{}/file/{index}.gif", peer.listener.base_url()),
                caption: String::new(),
            })
            .collect();
        let sent = channel
            .send_images(&recipient(&input), &images, Duration::ZERO)
            .await;
        assert_eq!(peer.take()[3][0], "sendMessage");
        if count == 1 {
            assert_eq!(
                sent.unwrap_err(),
                crate::SendError {
                    link_fallback: true,
                    ..crate::SendError::new("all images failed to send")
                }
            );
        } else {
            assert_eq!(sent.unwrap(), crate::Sent::default());
        }
        api.close().await;
        peer.close().await;
    }
}

#[tokio::test]
async fn hermes_retired_adapter_waits_only_for_its_own_profile() {
    struct Owner(std::sync::Mutex<Arc<TelegramChannel>>);
    impl crate::Gateway for Owner {
        fn handle_message(&self, _: crate::MessageEvent) {}
        fn await_typed_answer(&self, _: &str) {}
        fn settings(&self) -> crate::ChannelSettings {
            crate::Gateway::settings(recorder().as_ref())
        }
        fn replacement(&self, profile: Option<&str>) -> Option<Arc<dyn Channel>> {
            assert_eq!(profile, Some("secondary"));
            Some(self.0.lock().unwrap().clone())
        }
    }
    let input = json!({"env":{"HERMES_PROFILE":"secondary"},"extra":{"rich_messages":true}});
    let peer = Peer::new(&input).await;
    let primary = peer.channel(&Value::Null, recorder());
    let api = Arc::new(Api::new(&primary.core.settings, None).await.unwrap());
    primary.live.send_replace(Link::Live(Arc::clone(&api)));
    let owner = Arc::new(Owner(std::sync::Mutex::new(Arc::new(primary))));
    let retired = peer.channel(&input, owner.clone());
    assert!(!retired.delete_message("42", "11").await);
    let replacement = peer.channel(&input, recorder());
    replacement.live.send_replace(Link::Live(Arc::clone(&api)));
    let to = Recipient::chat("42");
    let (sent, ()) = tokio::join!(retired.send(&to, "hello"), async {
        tokio::task::yield_now().await;
        assert_eq!(peer.take(), Vec::<Value>::new());
        *owner.0.lock().unwrap() = Arc::new(replacement);
    });
    assert_eq!(sent.unwrap().message_id.as_deref(), Some("211"));
    crate::testing::Log::start();
    retired.send(&to, "already live").await.unwrap();
    assert!(
        !crate::testing::Log::lines()
            .iter()
            .any(|line| line.contains("waiting for reconnection"))
    );
    retired
        .edit_message(&to, "211", "changed", true)
        .await
        .unwrap();
    assert!(retired.delete_message_confirmed("42", "211").await);
    assert!(retired.delete_message("42", "212").await);
    let calls = peer.take();
    assert_eq!(
        calls
            .iter()
            .map(|call| call[0].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "sendMessage",
            "sendMessage",
            "editMessageText",
            "deleteMessage",
            "deleteMessage"
        ]
    );
    for (text, method) in [
        (details(2), "sendRichMessage"),
        ("x".repeat(5000), "sendMessage"),
    ] {
        retired.live.send_replace(Link::Live(Arc::clone(&api)));
        peer.state
            .lock()
            .unwrap()
            .failures
            .extend([Value::Null, json!([429, "Too many requests", 7])]);
        let error = retired.send(&to, &text).await.unwrap_err();
        assert_eq!(error.delivered.as_ref().unwrap().parts, 1);
        retired.live.send_replace(Link::Offline);
        assert!(
            Channel::resume_partial_send(&retired, &to, &error)
                .await
                .is_none()
        );
        let calls = peer.take();
        assert_eq!(calls.len(), 2);
        assert!(calls.iter().all(|call| call[0] == method));
    }
    api.close().await;
    peer.close().await;
}

#[tokio::test]
async fn hermes_edit_continuations_keep_the_last_target_and_rich_wait() {
    let input = json!({"extra":{"rich_messages":true},"errors":[null,[429,"Retry 90"]]});
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, recorder());
    let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
    channel.live.send_replace(Link::Live(Arc::clone(&api)));
    let text = details(2);
    crate::testing::Log::start();
    let error = channel
        .edit_message(&Recipient::chat("-12"), "12", &text, true)
        .await
        .unwrap_err();
    assert_eq!(error.retry_after, Some(Duration::from_secs(90)));
    assert_eq!(error.delivered.as_ref().unwrap().parts, 1);
    assert!(crate::testing::Log::lines().iter().any(|line| {
        line.contains("sendRichMessage transient failure (no legacy resend): Retry 90")
    }));
    let raw = error.raw_response.as_deref().unwrap();
    assert_eq!(raw["delivered_prefix"], details(1).trim_end());
    assert!(raw.get("undelivered_rich_parts").is_none());
    assert!(raw.get("delivered_message_ids").is_none());
    assert!(
        channel
            .resume_partial_send(&Recipient::chat("-12"), &error)
            .await
            .is_none()
    );
    let sent = channel
        .edit_message(&Recipient::chat("-12"), "12", &text, true)
        .await
        .unwrap();
    assert_eq!(sent.continuation_message_ids, ["213"]);
    assert_eq!(sent.message_id.as_deref(), Some("213"));
    api.close().await;
    peer.close().await;
}

#[tokio::test]
async fn hermes_direct_rich_send_skips_retry_preflight() {
    let input = json!({"extra":{"rich_messages":true}});
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, recorder());
    let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
    channel.live.send_replace(Link::Live(Arc::clone(&api)));
    crate::testing::Log::start();
    let sent = channel.send(&recipient(&input), &details(9)).await.unwrap();
    assert_eq!(sent.message_id.as_deref(), Some("211"));
    let calls = peer.take();
    assert_eq!(calls.len(), 9);
    assert!(calls.iter().all(|call| call[0] == "sendRichMessage"));
    assert!(
        crate::testing::Log::lines()
            .iter()
            .any(|line| line.ends_with("delivered an oversized rich message in 9 parts"))
    );
    api.close().await;
    peer.close().await;
}

#[tokio::test]
async fn hermes_refused_rich_edit_tail_returns_only_edit_ids() {
    let input = json!({"extra":{"rich_messages":true},"errors":[null,[400,"unsupported"]]});
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, recorder());
    let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
    channel.live.send_replace(Link::Live(Arc::clone(&api)));
    let text = format!(
        "<details>\n<summary>Head</summary>\n\n{}\n</details>\n\n{}",
        "x".repeat(32000),
        "z".repeat(1000)
    );
    crate::testing::Log::start();
    let sent = channel
        .edit_message(&Recipient::chat("-12"), "12", &text, true)
        .await
        .unwrap();
    assert_eq!(
        sent,
        crate::Sent {
            continuation_message_ids: vec!["212".into()],
            raw_response: Some(Box::new(json!({"message_ids":["12","212"]}))),
            ..crate::Sent::new("212")
        }
    );
    let logs = crate::testing::Log::lines();
    assert!(
        logs.iter()
            .any(|line| line.starts_with("DEBUG ") && line.contains("sendRichMessage rejected"))
    );
    assert!(logs.iter().any(|line| line.starts_with("WARNING ")
        && line.contains("a rich part was refused after 1 part(s) landed")));
    api.close().await;
    peer.close().await;
}

#[tokio::test(start_paused = true)]
async fn hermes_reconnect_deadline_and_permanent_failure() {
    let peer = Peer::new(&Value::Null).await;
    let channel = peer.channel(&Value::Null, recorder());
    for (link, seconds, retryable) in [(Link::Offline, 15, true), (Link::Permanent, 0, false)] {
        channel.live.send_replace(link);
        let start = tokio::time::Instant::now();
        let error = channel
            .send(&Recipient::chat("42"), "hello")
            .await
            .unwrap_err();
        assert_eq!(start.elapsed().as_secs(), seconds);
        assert_eq!(error.text, "Not connected");
        assert_eq!(error.is_retryable, retryable);
    }
    assert_eq!(peer.take(), Vec::<Value>::new());
    peer.close().await;
}

#[tokio::test]
async fn hermes_original_bot_returns_during_send() {
    let peer = Peer::new(&Value::Null).await;
    let channel = peer.channel(&Value::Null, recorder());
    let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
    let to = Recipient::chat("42");
    tokio::time::pause();
    let (result, ()) = tokio::join!(channel.send(&to, "hello"), async {
        sleep(Duration::from_secs(2)).await;
        tokio::time::resume();
        channel.live.send_replace(Link::Live(Arc::clone(&api)));
    });
    assert_eq!(result.unwrap().message_id.as_deref(), Some("211"));
    assert_eq!(peer.take().len(), 1);
    api.close().await;
    peer.close().await;
}
