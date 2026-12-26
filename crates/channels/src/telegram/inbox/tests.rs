use std::sync::Arc;

use crate::{
    Attachment, MessageEvent, MessageKind, Platform, RawMessage, SessionSource, TelegramSettings,
    telegram::tests::cases,
};

use super::{Batches, Envelope, Inbox};

fn event(sequence: usize, family: &str, text: &str) -> Envelope {
    let mut event = MessageEvent::new(
        SessionSource::new(Platform::Telegram, "42"),
        text,
        MessageKind::Text,
        RawMessage::Json(serde_json::Value::Null),
    );
    if family != "text" {
        event.kind = MessageKind::Photo;
        event
            .attachments
            .push(Attachment::new(format!("{text}.jpg"), "image/jpeg"));
    }
    Envelope {
        sequence: sequence.try_into().unwrap(),
        event,
    }
}

#[test]
fn only_text_from_the_same_sender_continues_a_split_lobby_command() {
    type Chunk = (bool, usize, i64, Option<String>);
    let timers = TelegramSettings::read(|_| None, |_| None).batching;
    for ((command, length, sender, text), expected) in cases::<Chunk, bool>("lobby_continuation") {
        let mut batches = Batches::new(Arc::default());
        let body = "a".repeat(length);
        let mut pending = event(0, "text", &body);
        pending.event.user_id = Some("7".into());
        if command {
            pending.event.kind = MessageKind::Command;
        }
        assert!(batches.add(pending, None, body, timers).is_none());
        let next = serde_json::json!({"from":{"id":sender},"text":text});
        assert_eq!(batches.continues(&next), expected, "{length} {next}");
    }
}

#[test]
fn delayed_text_bursts_and_albums_keep_arrival_order_during_replacement() {
    type Step = (String, String, bool);
    let timers = TelegramSettings::read(|_| None, |_| None).batching;
    for (steps, expected) in cases::<Vec<Step>, Vec<String>>("held") {
        let first = Arc::<Inbox>::default();
        let second = Arc::<Inbox>::default();
        let batches = first.batches();
        for (sequence, (family, text, stopped)) in steps.iter().enumerate() {
            let album = (family == "album").then(|| "album".to_owned());
            let incoming = event(sequence, family, text);
            assert!(
                first
                    .enqueue(&batches, incoming, album, text.clone(), timers, *stopped)
                    .is_none()
            );
            if family != "text" || *stopped {
                assert!(first.pending());
            }
        }
        // An already fenced update can be held before earlier batches drain.
        second.take_from(&first);
        assert!(batches.lock().unwrap().due().is_none());
        assert!(!first.pending());
        assert!(second.pending());
        // Rolling back a cutover must break the prior successor link.
        first.take_from(&second);
        assert!(!second.pending());
        let held = first.held.lock().unwrap();
        let actual: Vec<_> = held.queue.iter().map(|e| e.event.text.as_str()).collect();
        assert_eq!(actual, expected, "{steps:?}");
    }
}

#[test]
fn a_threadless_opener_holds_the_chat_and_topic_until_the_handler_finishes() {
    use super::{Roots, Routing, Update};
    use serde_json::{Value, json};

    type Lanes = Vec<(i64, Option<String>)>;

    assert!(Update::Inline(json!({"id":"inline"})).lane().is_none());
    assert!(
        Update::Callback(json!({"inline_message_id":"inline"}))
            .lane()
            .is_none()
    );
    let settings = TelegramSettings::read(
        |name| (name == "TELEGRAM_ALLOWED_USERS").then(|| "7".to_string()),
        |_| None,
    );
    for (messages, expected) in cases::<Vec<Value>, Vec<Lanes>>("lanes") {
        let mut routing = Routing::default();
        let mut roots = Roots::default();
        let mut held = Vec::new();
        let mut actual = Vec::new();
        for (seq, body) in messages.into_iter().enumerate() {
            let mut input = json!({"update_id":seq,"message":body});
            let prepared = routing
                .prepare(&settings.gates, &mut input, &|_, _, _, _, _| None)
                .unwrap()
                .unwrap();
            let lane = Update::Message(prepared, std::sync::Arc::new(settings.gates.clone()))
                .lane()
                .unwrap();
            let mut keys = Vec::new();
            if lane.private_root {
                held.push(roots.register(lane.chat));
                if lane.topic.is_some() {
                    keys.push((lane.chat, None));
                }
            }
            keys.push((lane.chat, lane.topic.map(|id| id.to_string())));
            actual.push(keys);
        }
        assert_eq!(actual, expected);
        // Release the handlers one at a time. A topic opener can be
        // waiting for the service message and holding up a later root.
        for pair in held.windows(2) {
            assert!(!pair[1].previous.as_ref().unwrap().is_closed());
        }
        for item in held {
            if let Some(earlier) = item.previous {
                assert!(earlier.is_closed());
            }
        }
    }
}

#[test]
fn hermes_photo_comment_order_and_sender() {
    let timers = TelegramSettings::read(|_| None, |_| None).batching;
    for (sender, caption, expected) in [
        (Some("7"), "before", "compare\n\nbefore"),
        (Some("7"), "/goal", "/goal\n\ncompare"),
        (None, "before", "before"),
    ] {
        let mut batches = Batches::new(Arc::default());
        let mut pending = event(0, "text", "compare");
        pending.event.user_id = sender.map(String::from);
        pending.event.reply_to = Some(crate::RepliedMessage {
            message_id: Some("parent".into()),
            ..Default::default()
        });
        let mut photo = event(1, "photo", caption);
        photo.event.user_id = pending.event.user_id.clone();
        assert!(
            batches
                .add(pending, None, "compare".into(), timers)
                .is_none()
        );
        assert_eq!(batches.absorb(&mut photo, caption.into()), expected);
        assert_eq!(photo.event.text, expected);
        assert_eq!(
            photo.event.reply_to.and_then(|r| r.message_id),
            sender.map(|_| "parent".to_owned())
        );
    }
}

#[tokio::test(start_paused = true)]
async fn hermes_comment_hold_expires_without_stealing_a_command() {
    let timers = TelegramSettings::read(|_| None, |_| None).batching;
    for kind in [MessageKind::Text, MessageKind::Command] {
        let mut batches = Batches::new(Arc::default());
        let mut pending = event(0, "text", "compare");
        pending.event.kind = kind;
        pending.event.user_id = Some("7".into());
        let mut photo = event(1, "photo", "before");
        photo.event.user_id = pending.event.user_id.clone();
        assert!(
            batches
                .add(pending, None, "compare".into(), timers)
                .is_none()
        );
        let deadline = batches.due().unwrap();
        batches.hold_media(&photo.event, None, true);
        assert_eq!(
            batches.ready(deadline).len(),
            usize::from(kind == MessageKind::Command)
        );
        assert_eq!(
            batches
                .ready(deadline + std::time::Duration::from_secs(8))
                .len(),
            usize::from(kind == MessageKind::Text)
        );
        assert_eq!(batches.absorb(&mut photo, "before".into()), "before");
    }
}

#[test]
fn hermes_command_album_keeps_warnings_when_inline_text_is_removed() {
    let timers = TelegramSettings::read(|_| None, |_| None).batching;
    let mut batches = Batches::new(Arc::default());
    let mut text = event(0, "photo", "inlined");
    text.event.media_text_inlined.push(Some(true));
    assert!(
        batches
            .add(text, Some("a".into()), String::new(), timers)
            .is_none()
    );
    let mut command = event(1, "photo", "/read\n\ntoo large");
    command.event.attachments.clear();
    assert!(
        batches
            .add(command, Some("a".into()), "/read".into(), timers)
            .is_none()
    );
    let merged = batches.salvage().next().unwrap().0.event;
    assert_eq!(merged.text, "/read\n\ntoo large");
    assert_eq!(merged.media_text_inlined, [Some(false)]);
}

#[tokio::test(start_paused = true)]
async fn hermes_slow_album_sibling_rearms_and_keeps_each_warning() {
    let timers = TelegramSettings::read(|_| None, |_| None).batching;
    let mut batches = Batches::new(Arc::default());
    for i in 0..2 {
        let mut photo = event(i, "photo", "too large");
        photo.event.attachments.clear();
        if i == 1 {
            let deadline = batches.due().unwrap();
            batches.hold_media(&photo.event, Some("a"), false);
            tokio::time::advance(timers.album).await;
            assert!(batches.ready(deadline).is_empty());
        }
        assert!(
            batches
                .add(photo, Some("a".into()), String::new(), timers)
                .is_none()
        );
    }
    assert_eq!(
        batches.due().unwrap(),
        tokio::time::Instant::now() + timers.album
    );
    assert_eq!(
        batches.salvage().next().unwrap().0.event.text,
        "too large\n\ntoo large"
    );
}

#[test]
fn hermes_permanent_failure_discards_queued_and_late_input() {
    use crate::testing::Log;
    let inbox = Arc::<Inbox>::default();
    let next = Arc::<Inbox>::default();
    Log::start();
    inbox.set_offline(true);
    for i in 0..65 {
        inbox.hold(event(i, "text", "🦊"), true, "text-enqueue");
    }
    inbox.permanent("invalid_token");
    next.take_from(&inbox);
    inbox.hold(event(65, "text", "late"), true, "text-enqueue");
    assert!(!inbox.pending() && !next.pending());
    let log = Log::lines();
    for expected in [
        "[Telegram] Holding inbound (text-enqueue, 1 chars, queue=64) - will redispatch on reconnect",
        "[Telegram] Held-inbound queue full (64); dropping oldest (1 chars)",
        "[Telegram] Non-retryable fatal (invalid_token); discarding 64 held inbound message(s)",
        "[Telegram] Discarding inbound under non-retryable fatal (text-enqueue, 4 chars)",
    ] {
        assert!(
            log.iter().any(|line| line.ends_with(expected)),
            "{expected}"
        );
    }
}

#[tokio::test]
async fn hermes_reconnect_accepts_new_input_without_replaying_discarded_text() {
    let inbox = Inbox::default();
    inbox.hold(event(0, "text", "old"), true, "text-enqueue");
    inbox.permanent("invalid_token");
    inbox.set_offline(false);
    assert!(!inbox.pending());
    let timers = TelegramSettings::read(|_| None, |_| None).batching;
    for (kind, album) in [
        ("text", None),
        ("photo", None),
        ("photo", Some("group".to_owned())),
    ] {
        let batches = inbox.batches();
        inbox.enqueue(
            &batches,
            event(1, kind, "new"),
            album,
            "new".into(),
            timers,
            false,
        );
        assert_eq!(batches.lock().unwrap().salvage().count(), 1);
    }
}

#[tokio::test]
async fn hermes_failed_receipt_write_survives_a_receiver_restart_per_bot() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("unwritable");
    std::fs::write(&home, b"file").unwrap();
    let inbox = Inbox::default();
    let mut tasks = tokio::task::JoinSet::new();
    let receipts = inbox.receipts.open(&home, 1, &mut tasks).await;
    receipts.claim(123).unwrap().complete();
    drop(receipts);
    tasks.join_next().await.unwrap().unwrap();
    assert!(
        inbox
            .receipts
            .open(&home, 1, &mut tasks)
            .await
            .claim(123)
            .is_none()
    );
    assert!(
        inbox
            .receipts
            .open(&home, 2, &mut tasks)
            .await
            .claim(123)
            .is_some()
    );
}

#[test]
fn hermes_reply_precedence_across_batches_and_comments() {
    let timers = TelegramSettings::read(|_| None, |_| None).batching;
    let ranks = [Some(false), None, Some(true)];
    for (i, left) in ranks.into_iter().enumerate() {
        for (j, right) in ranks.into_iter().enumerate() {
            for family in ["text", "photo", "album", "comment"] {
                let mut batches = Batches::new(Arc::default());
                let mut a = event(0, if family == "comment" { "text" } else { family }, "a");
                let mut b = event(1, family, "b");
                a.event.user_id = Some("7".into());
                b.event.user_id = Some("7".into());
                a.event.reply_expected = left;
                b.event.reply_expected = right;
                let album = (family == "album").then(|| "id".to_owned());
                assert!(batches.add(a, album.clone(), "a".into(), timers).is_none());
                let merged = if family == "comment" {
                    batches.absorb(&mut b, "b".into());
                    b
                } else {
                    assert!(batches.add(b, album, "b".into(), timers).is_none());
                    let due = batches.due().unwrap();
                    batches.ready(due).pop().unwrap().1
                };
                assert_eq!(merged.event.reply_expected, ranks[i.max(j)], "{family}");
            }
        }
    }
}

#[test]
fn hermes_photo_and_album_captions_preserve_order_and_whole_captions() {
    let timers = TelegramSettings::read(|_| None, |_| None).batching;
    for album in [None, Some("album".to_owned())] {
        for (captions, expected) in [
            (
                vec!["Meeting agenda", "Meeting"],
                "Meeting agenda\n\nMeeting",
            ),
            (vec!["A", "B", "C", " B "], "A\n\nB\n\nC"),
            (vec!["context", "/goal"], "context\n\n/goal"),
            (vec!["/goal", "context"], "/goal\n\ncontext"),
        ] {
            let mut batches = Batches::new(Arc::default());
            for (i, caption) in captions.into_iter().enumerate() {
                let incoming = event(i, "photo", caption);
                assert!(
                    batches
                        .add(incoming, album.clone(), caption.into(), timers)
                        .is_none()
                );
            }
            let due = batches.due().unwrap();
            assert_eq!(batches.ready(due).pop().unwrap().1.event.text, expected);
        }
    }
}
