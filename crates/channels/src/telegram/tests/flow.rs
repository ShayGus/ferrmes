//! Route updates through the adapter with two distinct gateway profiles.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use serde_json::{Value, json};
use std::time::Duration;
use tokio::time::{sleep, timeout};

use crate::{
    Admission, Channel, ChannelSettings, Gateway, MessageEvent, MessageKind, Notices, Platform,
    RawMessage, SessionSource, telegram::api::Api,
};

use super::{cases, peer::Peer};

struct Profile {
    routed: ChannelSettings,
    arrivals: Mutex<Vec<MessageEvent>>,
    accepting: AtomicBool,
}

impl Profile {
    fn new(language: &str, warnings: bool) -> Arc<Self> {
        Arc::new(Self {
            routed: ChannelSettings {
                notices: Notices::in_language(language).unwrap(),
                shows_warnings: warnings,
                proxies: None,
            },
            arrivals: Mutex::default(),
            accepting: AtomicBool::new(true),
        })
    }
}

impl Gateway for Profile {
    fn handle_message(&self, event: MessageEvent) {
        self.arrivals.lock().unwrap().push(event);
    }

    fn admit_message(&self, event: MessageEvent) -> Admission {
        if self.accepting.load(Ordering::Relaxed) {
            self.handle_message(event);
            Admission::Accepted
        } else {
            Admission::Retry
        }
    }

    fn settings(&self) -> ChannelSettings {
        ChannelSettings {
            notices: Notices::in_language("en").unwrap(),
            shows_warnings: !self.routed.shows_warnings,
            proxies: None,
        }
    }

    fn settings_for_source(&self, source: &SessionSource) -> ChannelSettings {
        assert_eq!(source.platform, Platform::Telegram);
        assert_eq!(source.chat_id, "42");
        self.routed.clone()
    }

    fn await_typed_answer(&self, _: &str) {}
}

fn attachment(label: &str) -> MessageEvent {
    let (key, kind) = match label {
        "attachment" => ("document", MessageKind::Document),
        "photo" => ("photo", MessageKind::Photo),
        "voice message" => ("voice", MessageKind::Voice),
        "audio file" => ("audio", MessageKind::Audio),
        "video note" => ("video_note", MessageKind::Video),
        unknown => panic!("unknown Telegram file type {unknown}"),
    };
    let mut file = json!({"file_id":"file","file_size":12,"file_unique_id":"aa"});
    if key == "document" {
        file["file_name"] = json!("sample.txt");
        file["mime_type"] = json!("text/plain");
    } else if key == "photo" {
        file = json!([file]);
    }
    let raw = RawMessage::Json(json!({(key):file}));
    MessageEvent::new(
        SessionSource::new(Platform::Telegram, "42"),
        "Requested content",
        kind,
        raw,
    )
}

#[tokio::test]
async fn failed_download_keeps_the_caption_and_uses_the_receiving_profile() {
    for (input, expected) in cases::<Value, Value>("failed_download") {
        let peer = Peer::new(&json!({"errors":[[400,"Bad Request: file refused"]]})).await;
        let profile = Profile::new(
            input["language"].as_str().unwrap(),
            input["shows_warnings"].as_bool().unwrap(),
        );
        let channel = peer.channel(&input, profile);
        let api = Api::new(&channel.core.settings, None).await.unwrap();
        let mut event = attachment(input["kind"].as_str().unwrap());
        channel.core.attach(&api, &mut event, false).await;
        api.close().await;
        assert_eq!(event.attachments.len(), 0);
        let mut calls = peer.take().into_iter();
        assert_eq!(
            calls.next().unwrap(),
            json!(["getFile",{"file_id":"file"},{}])
        );
        let warnings: Vec<_> = calls
            .map(|call| {
                assert_eq!(call[0], "sendMessage");
                assert_eq!(call[1]["chat_id"], "42");
                call[1]["text"].clone()
            })
            .collect();
        assert_eq!(
            json!({"event":event.text,"warnings":warnings}),
            expected,
            "{input}"
        );
        peer.close().await;
    }
}

fn update(id: i64, text: &str) -> Value {
    json!({"update_id":id,"message":{
        "message_id":id,"date":1_700_000_000,
        "chat":{"id":42,"type":"private","first_name":"Ada"},
        "from":{"id":42,"first_name":"Ada","is_bot":false},
        "text":text,
    }})
}

async fn until(ready: impl Fn() -> bool) {
    timeout(Duration::from_secs(4), async {
        while !ready() {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn denied_admission_survives_a_restart_and_duplicate_updates() {
    let input = json!({});
    let peer = Peer::new(&input).await;
    let gateway = Profile::new("en", true);
    gateway.accepting.store(false, Ordering::Release);
    let old = peer.channel(&input, gateway.clone());
    let first = update(30, "first");
    let second = update(31, "second");
    peer.state.lock().unwrap().updates.push_back(vec![
        first.clone(),
        first.clone(),
        second.clone(),
    ]);
    old.connect(false).await.unwrap();
    until(|| old.holds_unadmitted_input()).await;
    old.disconnect().await;
    assert_eq!(gateway.arrivals.lock().unwrap().len(), 0);
    let receipts: Value = serde_json::from_slice(
        &std::fs::read(
            peer.home
                .path()
                .join("telegram_update_receipts_123456.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let ids = receipts["update_ids"].as_object().unwrap();
    assert_eq!(ids.len(), 2);
    assert!(ids["30"].is_number() && ids["31"].is_number());
    let calls = peer.take();
    let last = calls.last().unwrap();
    assert_eq!(last[0], "getUpdates");
    assert_eq!(last[1]["timeout"], "0");
    assert_eq!(last[1]["offset"], "32");

    // A duplicate of either source update is still suppressed after a rebuild.
    let next = peer.channel(&input, gateway.clone());
    gateway.accepting.store(true, Ordering::Release);
    next.adopt_held_inbound(&old);
    peer.state
        .lock()
        .unwrap()
        .updates
        .push_back(vec![first, second, update(32, "third")]);
    next.connect(true).await.unwrap();
    until(|| gateway.arrivals.lock().unwrap().len() >= 2).await;
    next.disconnect().await;
    assert!(!old.holds_unadmitted_input());
    assert!(!next.holds_unadmitted_input());
    let texts: Vec<_> = gateway
        .arrivals
        .lock()
        .unwrap()
        .iter()
        .map(|msg| msg.text.clone())
        .collect();
    assert_eq!(texts, ["first\nsecond", "third"]);
    peer.close().await;
}

#[tokio::test]
async fn webhook_accepts_only_authenticated_json_and_suppresses_retries() {
    let input = json!({"env":{
        "TELEGRAM_WEBHOOK_URL":"https://example.org/local",
        "TELEGRAM_WEBHOOK_HOST":"127.0.0.1","TELEGRAM_WEBHOOK_PORT":"0",
        "TELEGRAM_WEBHOOK_SECRET":"test-only"
    }});
    let gateway = Profile::new("en", true);
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, gateway.clone());
    let base = channel.connect(false).await.unwrap().listener_url.unwrap();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let data = update(302, "incoming").to_string();
    for (path, media, token, body, status) in [
        (
            "other",
            "application/json",
            Some("test-only"),
            data.as_str(),
            404,
        ),
        ("local", "text/plain", Some("test-only"), &data, 403),
        ("local", "application/json", None, &data, 403),
        ("local", "application/json", Some("invalid"), &data, 403),
        ("local", "application/json", Some("test-only"), "{", 500),
        ("local", "application/json", Some("test-only"), &data, 200),
        ("local/", "application/json", Some("test-only"), &data, 200),
    ] {
        let mut request = client
            .post(format!("{base}/{path}"))
            .header("content-type", media);
        if let Some(value) = token {
            request = request.header("x-telegram-bot-api-secret-token", value);
        }
        let result = request.body(body.to_owned()).send().await.unwrap();
        assert_eq!(result.status().as_u16(), status);
    }
    until(|| !gateway.arrivals.lock().unwrap().is_empty()).await;
    channel.disconnect().await;
    {
        let messages = gateway.arrivals.lock().unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].text, "incoming");
    }
    peer.close().await;
}

#[tokio::test]
async fn settlement_waits_for_batched_text_and_rolls_back_a_denied_handoff() {
    let input = json!({});
    let peer = Peer::new(&input).await;
    let gateway = Profile::new("en", true);
    gateway.accepting.store(false, Ordering::Release);
    let channel = peer.channel(&input, gateway.clone());
    peer.state
        .lock()
        .unwrap()
        .updates
        .push_back(vec![update(41, "one"), update(42, "two")]);
    channel.connect(false).await.unwrap();
    let err = channel.settle_inbound_for_restart().await.unwrap_err();
    assert_eq!(
        err.to_string(),
        "Telegram still holds unadmitted input after settlement"
    );
    assert!(channel.holds_unadmitted_input());
    gateway.accepting.store(true, Ordering::Release);
    until(|| !channel.core.degraded.load(Ordering::Acquire)).await;
    assert!(channel.settle_inbound_for_restart().await.unwrap());
    assert!(!channel.holds_unadmitted_input());
    channel.disconnect().await;
    let arrivals = std::mem::take(&mut *gateway.arrivals.lock().unwrap());
    assert_eq!(arrivals.len(), 1);
    assert_eq!(arrivals[0].text, "one\ntwo");
    peer.close().await;
}

struct Vision {
    prompts: Mutex<Vec<String>>,
    response: Option<String>,
}

impl Gateway for Vision {
    fn handle_message(&self, _: MessageEvent) {}
    fn settings(&self) -> ChannelSettings {
        Profile::new("en", true).routed.clone()
    }
    fn await_typed_answer(&self, _: &str) {}
    fn describe_sticker<'a>(
        &'a self,
        path: &'a std::path::Path,
        prompt: &'a str,
    ) -> std::pin::Pin<Box<dyn Future<Output = Option<String>> + Send + 'a>> {
        Box::pin(async move {
            assert_eq!(path.extension().unwrap(), "webp");
            assert_eq!(tokio::fs::read(path).await.unwrap(), b"RIFF0000WEBPSAMPLE");
            self.prompts.lock().unwrap().push(prompt.to_owned());
            self.response.clone()
        })
    }
}

#[tokio::test]
async fn sticker_analysis_caches_only_successful_descriptions_and_quotes_them_as_data() {
    for (input, expected) in cases::<Value, Value>("stickers") {
        let peer = Peer::new(&input).await;
        let gateway = Arc::new(Vision {
            prompts: Mutex::default(),
            response: (input["response"]["success"] == true).then(|| {
                input["response"]["analysis"]
                    .as_str()
                    .unwrap_or("a sticker")
                    .to_owned()
            }),
        });
        let channel = peer.channel(&input, gateway.clone());
        let api = Api::new(&channel.core.settings, None).await.unwrap();
        let path = peer.home.path().join("sticker_cache.json");
        if input["cached"].is_object() {
            let mut data = json!({"sample":input["cached"]});
            data["sample"]["cached_at"] = json!(1);
            std::fs::write(&path, format!("\u{feff}{data}")).unwrap();
        }
        let mut events = Vec::new();
        for fields in input["items"].as_array().unwrap() {
            let mut sticker = fields.clone();
            sticker["file_id"] = json!("test");
            sticker["file_unique_id"] = json!("sample");
            peer.state
                .lock()
                .unwrap()
                .files
                .push_back(b"RIFF0000WEBPSAMPLE".to_vec());
            let mut event = MessageEvent::new(
                SessionSource::new(Platform::Telegram, "42"),
                "",
                MessageKind::Sticker,
                RawMessage::Json(json!({"sticker":sticker})),
            );
            channel.core.attach(&api, &mut event, false).await;
            events.push(event.text);
        }
        let mut entry = Value::Null;
        if path.exists() {
            let raw = std::fs::read_to_string(&path).unwrap();
            let mut data =
                serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')).unwrap();
            entry = data["sample"].take();
            assert!(
                entry
                    .as_object_mut()
                    .unwrap()
                    .remove("cached_at")
                    .unwrap()
                    .as_f64()
                    .unwrap()
                    > 0.
            );
        }
        let calls = peer.take();
        assert!(
            calls
                .iter()
                .all(|call| call[0] == "getFile" && call[1]["file_id"] == "test")
        );
        let actual = json!({"events":events,"downloads":calls.len(),"prompts":*gateway.prompts.lock().unwrap(),"cache":entry});
        assert_eq!(actual, expected, "{input}");
        api.close().await;
        peer.close().await;
    }
}
