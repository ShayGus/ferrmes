use std::sync::Arc;

use serde_json::{Value, json};

use super::{channel, home, read, s, socket};
use crate::{
    Channel as _, ChatKind, Proxies, Question, Recipient, Sent,
    testing::Recorder,
    whatsapp::{WhatsAppChannel, runtime::Running, settings::PREFIX},
};

#[tokio::test(start_paused = true)]
async fn connected_adapter_formats_chunks_and_quotes_once() {
    let home = home();
    let channel = channel(home.path(), &json!({}));
    let to = Recipient::chat("+1 (555) 000-0002");
    assert_eq!(
        channel.send(&to, "hi").await.unwrap_err().text,
        "Not connected"
    );
    let fake = Arc::new(socket::Fake::default());
    let bridge = socket::bridge(&channel, fake.clone());
    *channel.running.lock().await = Some(Running::fixture(&bridge));
    assert!(
        channel
            .send(&to, " \n ")
            .await
            .unwrap()
            .message_id
            .is_none()
    );
    assert_eq!(
        channel.send(&to, "**hi**").await.unwrap(),
        Sent {
            raw_response: Some(Box::new(serde_json::json!({"message_ids":["OUT1"]}))),
            ..Sent::new("OUT1")
        }
    );
    let mut to = to;
    to.reply_to = Some("OUT1".into());
    let sent = channel.send(&to, &"a".repeat(7000)).await.unwrap();
    assert_eq!(sent.message_id.as_deref(), Some("OUT3"));
    assert_eq!(sent.continuation_message_ids, ["OUT2"]);
    assert_eq!(
        sent.raw_response.unwrap()["message_ids"],
        serde_json::json!(["OUT2", "OUT3"])
    );
    let edited = channel
        .edit_message(&to.chat_id, "OUT1", "**edited**", true)
        .await
        .unwrap();
    assert_eq!(edited.message_id.as_deref(), Some("OUT1"));
    let group = channel.chat_info("123@g.us").await;
    assert_eq!(group.kind, ChatKind::Group);
    assert_eq!(group.name, "Group");
    assert_eq!(group.participants.unwrap(), ["15550000002@s.whatsapp.net"]);
    channel.send_typing(&to).await;
    channel.disconnect().await;
    assert!(channel.send(&to, "later").await.is_err());
    let calls = fake.calls.lock().unwrap();
    assert_eq!(
        calls[0],
        json!({"chat":"15550000002@s.whatsapp.net","payload":{"text":format!("{PREFIX}*hi*")}})
    );
    assert_eq!(calls[1]["quoted"], "OUT1");
    assert!(calls[2].get("quoted").is_none());
    for call in &calls[1..=2] {
        let text = s(&call["payload"]["text"]);
        assert!(text.starts_with(PREFIX));
        assert!(text.chars().count() <= 4096);
    }
    assert_eq!(calls[3]["payload"]["text"], format!("{PREFIX}**edited**"));
    assert_eq!(calls[3]["payload"]["edit"]["id"], "OUT1");
    assert_eq!(calls[4]["action"], "composing");
}

#[tokio::test]
async fn native_choices_fall_back_to_typed_answers_only_on_failure() {
    for fail in [false, true] {
        let home = home();
        let gateway = Arc::new(Recorder::new(&Value::Null, Proxies::default()));
        let profile = WhatsAppChannel::new(
            read(home.path(), &json!({"variables":{"WHATSAPP_MODE":"bot"}})),
            gateway.clone(),
        );
        let mut socket = socket::Fake::default();
        socket.fail = fail;
        let socket = Arc::new(socket);
        let bridge = socket::bridge(&profile, socket.clone());
        *profile.running.lock().await = Some(Running::fixture(&bridge));
        let question = Question {
            id: "qid".into(),
            session_key: "session".into(),
            text: " Choose ".into(),
            choices: vec![" Yes ".into(), String::new(), "No".into()],
            takes_many: false,
        };
        profile
            .send_question(&Recipient::chat("123"), &question)
            .await
            .unwrap();
        let calls = socket.calls.lock().unwrap();
        assert_eq!(
            calls[0]["payload"]["poll"],
            json!({"name":"Choose","values":["Yes","No"],"selectableCount":1})
        );
        assert_eq!(calls.len(), 1 + usize::from(fail));
        if fail {
            assert!(s(&calls[1]["payload"]["text"]).contains("Choose"));
            assert_eq!(*gateway.awaited.lock().unwrap(), ["qid"]);
        } else {
            assert!(gateway.awaited.lock().unwrap().is_empty());
        }
    }
}

#[tokio::test]
async fn connected_media_index_and_native_location() {
    let home = home();
    let channel = channel(home.path(), &json!({"variables":{"WHATSAPP_MODE":"bot"}}));
    let fake = Arc::new(socket::Fake::default());
    let bridge = socket::bridge(&channel, fake.clone());
    *channel.running.lock().await = Some(Running::fixture(&bridge));
    let to = Recipient::chat("15550000002");
    let image = home.path().join("image.png");
    let audio = home.path().join("sound.ogg");
    let video = home.path().join("movie.mp4");
    let pdf = home.path().join("sample.pdf");
    let image_id = channel
        .send_image_file(&to, image.to_str().unwrap(), Some("preview"))
        .await
        .unwrap()
        .message_id
        .unwrap();
    channel
        .send_audio(&to, audio.to_str().unwrap(), Some("voice"), true)
        .await
        .unwrap();
    channel
        .send_audio(&to, audio.to_str().unwrap(), Some("as file"), false)
        .await
        .unwrap();
    channel
        .send_video(&to, video.to_str().unwrap(), Some("movie"))
        .await
        .unwrap();
    channel
        .send_document(
            &to,
            pdf.to_str().unwrap(),
            Some("inbox.pdf"),
            Some("document"),
        )
        .await
        .unwrap();
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for (lat, lon) in [(invalid, 12.), (12., invalid)] {
            assert!(
                channel
                    .send_location(&to.chat_id, lat, lon, None, None)
                    .await
                    .is_err()
            );
        }
    }
    channel
        .send_location(&to.chat_id, 12.25, -18.5, Some("Map"), None)
        .await
        .unwrap();
    let raw = json!({
        "chatId":"15550000002@s.whatsapp.net","senderId":"15550000002@s.whatsapp.net",
        "messageId":"reply","body":"what is this?","hasQuotedMessage":true,
        "quotedMessageId":image_id,"quotedParticipant":"15550000001@s.whatsapp.net",
        "botIds":["15550000001:4@s.whatsapp.net"]
    });
    let event = channel.adapter.receive(raw.clone()).await.unwrap();
    assert_eq!(event.raw, crate::RawMessage::Json(raw));
    assert_eq!(
        event.attachments,
        [crate::Attachment::new(image, "image/png")]
    );
    assert!(event.reply_to.unwrap().is_own);
    let calls = fake.calls.lock().unwrap();
    assert_eq!(calls[0]["payload"]["caption"], "preview");
    assert_eq!(calls[1]["payload"]["ptt"], true);
    assert!(calls[1]["payload"].get("caption").is_none());
    assert_eq!(calls[2]["payload"]["fileName"], "sound.ogg");
    assert_eq!(calls[2]["payload"]["caption"], "as file");
    assert_eq!(calls[3]["payload"]["mimetype"], "video/mp4");
    assert_eq!(calls[4]["payload"]["fileName"], "inbox.pdf");
    assert_eq!(
        calls[5]["payload"]["location"],
        json!({"degreesLatitude":12.25,"degreesLongitude":-18.5,"name":"Map"})
    );
}

#[tokio::test]
async fn live_allowlists_are_revocable_and_profile_scoped() {
    use std::{collections::BTreeMap, sync::Mutex};
    let first = home();
    let second = tempfile::tempdir().unwrap();
    let variables = Arc::new(Mutex::new(BTreeMap::from([
        ("WHATSAPP_ALLOWED_USERS", "15550000002".to_owned()),
        ("WHATSAPP_GROUP_ALLOWED_USERS", "allowed@g.us".to_owned()),
        ("WHATSAPP_REPLY_PREFIX", "fixture: ".to_owned()),
        ("WHATSAPP_REQUIRE_MENTION", "true".to_owned()),
    ])));
    let env = variables.clone();
    let config = json!({"dm_policy":"allowlist","group_policy":"allowlist"});
    let a = crate::whatsapp::WhatsAppSettings::read(
        first.path().to_owned(),
        config.as_object().unwrap(),
        move |name| env.lock().unwrap().get(name).cloned(),
    )
    .unwrap();
    assert!(a.direct_allowed("90002@lid").await);
    assert!(a.group_allowed("allowed@g.us").await);
    assert!(!a.group_allowed("ignored@g.us").await);
    assert!(a.require_mention());
    assert_eq!(a.bridge_prefix, "fixture: ");
    let b = read(
        second.path(),
        &json!({"extra":config,"variables":{"WHATSAPP_ALLOWED_USERS":"15550000002"}}),
    );
    assert!(!b.direct_allowed("90002@lid").await);
    assert!(!b.group_allowed("allowed@g.us").await);
    assert!(!b.require_mention());
    assert_ne!(a.bridge_prefix, b.bridge_prefix);
    variables.lock().unwrap().remove("WHATSAPP_ALLOWED_USERS");
    assert!(!a.direct_allowed("90002@lid").await);
    assert!(b.direct_allowed("15550000002@s.whatsapp.net").await);
    let fixed = read(
        first.path(),
        &json!({"extra":{"dm_policy":"allowlist","allow_from":["15550000001"],"group_policy":"allowlist","group_allow_from":["fixed@g.us"]},"variables":{"WHATSAPP_ALLOWED_USERS":"15550000002","WHATSAPP_GROUP_ALLOWED_USERS":"allowed@g.us"}}),
    );
    assert!(!fixed.direct_allowed("90002@lid").await);
    assert!(!fixed.group_allowed("allowed@g.us").await);
    assert!(fixed.group_allowed("fixed@g.us").await);
}

#[derive(Default)]
struct Speech(std::sync::Mutex<Vec<String>>);

#[async_trait::async_trait]
impl crate::whatsapp::WhatsAppTranscriber for Speech {
    async fn transcribe(
        &self,
        source: &crate::SessionSource,
        path: &std::path::Path,
    ) -> Result<Option<String>, String> {
        assert_eq!(source.chat_id, "123@g.us");
        assert_eq!(path.file_name().unwrap(), "a.ogg");
        Ok(Some("hello browser".into()))
    }
    fn remember(&self, _path: &std::path::Path, transcript: &str) {
        self.0.lock().unwrap().push(transcript.to_owned());
    }
}

#[tokio::test]
async fn cache_boundaries_and_spoken_mentions_follow_the_active_profile() {
    let first = home();
    let second = home();
    let cfg = json!({"extra":{"group_policy":"open","require_mention":true,"voice_mention_patterns":true,"mention_patterns":["^hello"]}});
    let speech = Arc::new(Speech::default());
    let listener = channel(first.path(), &cfg).with_transcriber(speech.clone());
    let original = first.path().join("cache/audio/a.ogg");
    let raw = json!({"chatId":"123@g.us","senderId":"15550000002@s.whatsapp.net",
        "isGroup":true,"messageId":"voice","mediaType":"ptt","body":"[PTT received]","hasMedia":true,"mediaUrls":[original]});
    assert!(
        channel(first.path(), &cfg)
            .adapter
            .receive(raw.clone())
            .await
            .is_none()
    );
    let admitted = listener.adapter.receive(raw.clone()).await.unwrap();
    assert_eq!(admitted.text, "");
    assert_eq!(admitted.reply_expected, Some(true));
    assert_eq!(admitted.attachments[0].path, original);
    assert_eq!(*speech.0.lock().unwrap(), ["hello browser"]);
    assert!(
        channel(second.path(), &cfg)
            .with_transcriber(speech.clone())
            .adapter
            .receive(raw.clone())
            .await
            .is_none()
    );
    #[cfg(unix)]
    {
        let link = first.path().join("cache/audio/link.ogg");
        std::os::unix::fs::symlink(second.path().join("cache/audio/a.ogg"), &link).unwrap();
        let mut linked = raw.clone();
        linked["mediaUrls"] = json!([link]);
        assert!(listener.adapter.receive(linked).await.is_none());
    }
    let mut plain = raw;
    plain["body"] = json!("no trigger");
    assert!(listener.adapter.receive(plain).await.is_none());
    assert!(original.exists());
    assert_eq!(*speech.0.lock().unwrap(), ["hello browser"]);
}
