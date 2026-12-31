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
    observed: Mutex<Vec<(Value, SessionSource)>>,
    accepting: AtomicBool,
    /// The topic for a message of the main chat.
    last_topic: Mutex<Option<String>>,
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
            observed: Mutex::default(),
            accepting: AtomicBool::new(true),
            last_topic: Mutex::default(),
        })
    }
}

impl Gateway for Profile {
    fn platform_event(&self, event: Value, source: SessionSource) -> bool {
        self.observed.lock().unwrap().push((event, source));
        true
    }
    fn telegram_menu_commands(&self, limit: usize) -> Option<Vec<(String, String)>> {
        (limit == usize::MAX).then(|| {
            vec![
                ("other".into(), "plan".into()),
                ("my_plan".into(), "second".into()),
                ("plan".into(), "first".into()),
                ("plan".into(), "duplicate".into()),
            ]
        })
    }

    fn telegram_topic_transfer<'a>(
        &'a self,
        _source: &'a SessionSource,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Option<(String, bool)>> + Send + 'a>>
    {
        Box::pin(async { Some(("77".into(), true)) })
    }

    fn telegram_topic_recovery<'a>(
        &'a self,
        _source: &'a SessionSource,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Option<String>> + Send + 'a>> {
        Box::pin(async { self.last_topic.lock().unwrap().clone() })
    }

    fn transcribe_telegram_voice<'a>(
        &'a self,
        source: &'a SessionSource,
        path: &'a std::path::Path,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Option<String>> + Send + 'a>> {
        Box::pin(async move {
            assert_eq!(source.chat_id, "-200");
            tokio::fs::read_to_string(path).await.ok()
        })
    }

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
        channel.core.attach(&api, &mut event).await;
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
    response: Result<Option<String>, String>,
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
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<Option<String>, String>> + Send + 'a>> {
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
            response: Ok((input["response"]["success"] == true).then(|| {
                input["response"]["analysis"]
                    .as_str()
                    .unwrap_or("a sticker")
                    .to_owned()
            })),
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
            channel.core.attach(&api, &mut event).await;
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

fn check_private_inline_answers(peer: &Peer) {
    let replies: Vec<_> = peer
        .take()
        .into_iter()
        .filter(|c| c[0] == "answerInlineQuery")
        .map(|c| c[1].clone())
        .collect();
    for reply in &replies {
        assert_eq!(reply["cache_time"], "10");
        assert_eq!(reply["is_personal"], "true");
    }
    assert_eq!(replies[0]["results"], "[]");
    assert_eq!(replies[3]["results"], "[]");
    assert_eq!(replies[1]["results"], replies[2]["results"]);
    let page: Vec<Value> = serde_json::from_str(replies[1]["results"].as_str().unwrap()).unwrap();
    assert_eq!(page.len(), 3);
    assert_eq!(
        page[0],
        json!({"id":"0:plan","type":"article","title":"/plan","description":"first","input_message_content":{"message_text":"/plan migrate auth"}})
    );
    assert_eq!(page[1]["title"], "/my_plan");
}

#[tokio::test]
async fn hermes_live_allowlist_refusals_are_receipted_and_inline_answers_are_private() {
    let input = json!({"owned":true,"extra":{"allow_from":["111"]}});
    let peer = Peer::new(&input).await;
    let gateway = Profile::new("en", true);
    let channel = peer.channel(&input, gateway.clone());
    let inline = |id: i64| json!({"update_id":id,"inline_query":{"id":id.to_string(),"from":{"id":42},"query":"plan migrate auth","offset":"-1"}});
    let path = peer.home.path().join("config.yaml");
    std::fs::write(&path, "telegram: {allow_from: [111]}").unwrap();
    crate::testing::Log::start();
    peer.state.lock().unwrap().fail_inline = true;
    peer.state.lock().unwrap().updates.push_back(vec![update(31,"blocked"),inline(32),json!({"update_id":33,"message":{"message_id":33,"date":1,"chat":{"id":42,"type":"private"},"new_chat_title":"unmatched"}})]);
    channel.connect(false).await.unwrap();
    let answered = || {
        peer.state
            .lock()
            .unwrap()
            .calls
            .iter()
            .filter(|c| c[0] == "answerInlineQuery")
            .count()
    };
    until(|| answered() == 1 && channel.core.inbox.dispatched.load(Ordering::Acquire) >= 3).await;
    std::fs::write(&path, "telegram: {allow_from: [42]}").unwrap();
    peer.state.lock().unwrap().updates.push_back(vec![
        update(31, "blocked"),
        inline(32),
        inline(34),
        update(35, "fresh"),
    ]);
    until(|| answered() == 2).await;
    std::fs::write(&path, "telegram: [").unwrap();
    peer.state
        .lock()
        .unwrap()
        .updates
        .push_back(vec![inline(34), inline(36)]);
    until(|| answered() == 3).await;
    std::fs::write(
        &path,
        "telegram: {allow_from: [111]}\nplatforms: {discord: {home_channel: {name: x}}}",
    )
    .unwrap();
    assert!(
        channel
            .core
            .control_authorized("42", crate::ChatKind::Direct, "42", None, false)
            .await
    );
    std::fs::write(&path, "telegram: {allow_from: [42]}").unwrap();
    std::fs::write(
        peer.home.path().join("managed.yaml"),
        "telegram: {allow_from: [111, 222]}",
    )
    .unwrap();
    peer.state
        .lock()
        .unwrap()
        .updates
        .push_back(vec![inline(37)]);
    until(|| answered() == 4 && !gateway.arrivals.lock().unwrap().is_empty()).await;
    channel.disconnect().await;
    check_private_inline_answers(&peer);
    let receipts: Value = serde_json::from_slice(
        &std::fs::read(
            peer.home
                .path()
                .join("telegram_update_receipts_123456.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(receipts["update_ids"]["31"].is_number());
    assert!(receipts["update_ids"]["32"].is_number());
    assert!(receipts["update_ids"]["34"].is_number());
    assert!(receipts["update_ids"]["33"].is_null());
    let logs = crate::testing::Log::lines();
    assert!(
        logs.iter()
            .any(|line| line.ends_with("Blocked unauthorized user 42 in chat 42"))
    );
    assert!(logs.iter().any(|line|line.ends_with("Update 33 matched no core handler; not receipted (fields: message(chat,date,message_id,new_chat_title), update_id)")));
    assert_eq!(gateway.arrivals.lock().unwrap()[0].text, "fresh");
    peer.close().await;
}

#[tokio::test]
async fn hermes_spoken_wake_reuses_only_the_matching_voice_note() {
    let input = json!({"extra":{"require_mention":true,"voice_mention_patterns":true,"mention_patterns":["hermes"],"allowed_topics":[5]}});
    let peer = Peer::new(&input).await;
    let gateway = Profile::new("en", true);
    let channel = peer.channel(&input, gateway.clone());
    let voice = |id, topic| json!({"update_id":id,"message":{"message_id":id,"date":1_700_000_000,"chat":{"id":-200,"type":"supergroup","is_forum":true,"title":"group"},"from":{"id":42,"first_name":"Ada","is_bot":false},"message_thread_id":topic,"is_topic_message":true,"voice":{"file_id":"clip","file_unique_id":"abc","duration":2}}});
    {
        let mut script = peer.state.lock().unwrap();
        script
            .files
            .extend([b"quiet".to_vec(), b"hello hermes".to_vec()]);
        script
            .updates
            .push_back(vec![voice(1, 1), voice(2, 1), voice(3, 5), voice(4, 5)]);
    }
    crate::testing::Log::start();
    channel.connect(false).await.unwrap();
    until(|| !gateway.arrivals.lock().unwrap().is_empty()).await;
    channel.disconnect().await;
    assert_eq!(peer.take().iter().filter(|c| c[0] == "getFile").count(), 2);
    let events = gateway.arrivals.lock().unwrap().clone();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].reply_expected, Some(true));
    assert_eq!(events[0].message_id, "4");
    assert_eq!(
        std::fs::read(&events[0].attachments[0].path).unwrap(),
        b"hello hermes"
    );
    assert_eq!(
        crate::testing::Log::lines()
            .iter()
            .filter(|s| s
                .contains("Ignoring messages in chat -200 topic 1: not in allowed_topics ['5']"))
            .count(),
        1
    );
    peer.close().await;
}

#[tokio::test]
async fn hermes_unowned_profile_ignores_disk_grants_and_transfers_only_root_turns() {
    let input = json!({"extra":{"allow_from":[42],"dm_topic_auto_transfer":true,"channel_prompts":{"77":"topic","42":"lobby"}}});
    let peer = Peer::new(&input).await;
    let gateway = Profile::new("en", true);
    let channel = peer.channel(&input, gateway.clone());
    std::fs::write(
        peer.home.path().join("config.yaml"),
        "telegram: {allow_from: [222]}",
    )
    .unwrap();
    peer.state
        .lock()
        .unwrap()
        .updates
        .push_back(vec![update(81, "hello")]);
    channel.connect(false).await.unwrap();
    until(|| !gateway.arrivals.lock().unwrap().is_empty()).await;
    channel.disconnect().await;
    let event = gateway.arrivals.lock().unwrap().pop().unwrap();
    assert_eq!(
        event.timestamp,
        std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000)
    );
    assert!(event.received_at > event.timestamp);
    assert_eq!(event.source.thread_id.as_deref(), Some("77"));
    assert_eq!(event.source.message_id, None);
    assert_eq!(event.reply_anchor_override.as_deref(), Some(""));
    assert_eq!(event.channel_prompt.as_deref(), Some("topic"));
    peer.close().await;
}

/// `apply_topic_recovery_with_inputs`: a message from outside the topics takes all inputs of its topic, and a message
/// in a topic stays there. It keeps its id, because the answer can still point at it.
#[tokio::test]
async fn a_message_of_the_main_chat_goes_on_in_the_last_topic() {
    let input = json!({"extra":{"allow_from":[42],"channel_prompts":{"77":"topic","42":"lobby"}}});
    let peer = Peer::new(&input).await;
    std::fs::write(
        peer.home.path().join("config.yaml"),
        "platforms: {telegram: {extra: {dm_topics: [{chat_id: 42, topics: [{name: Work, thread_id: 77, skill: plan}]}]}}}",
    )
    .unwrap();
    let gateway = Profile::new("en", true);
    *gateway.last_topic.lock().unwrap() = Some("77".to_owned());
    let channel = peer.channel(&input, gateway.clone());
    let mut in_topic = update(92, "/help");
    in_topic["message"]["message_thread_id"] = json!(5);
    in_topic["message"]["is_topic_message"] = json!(true);
    let arrivals = || gateway.arrivals.lock().unwrap().len();
    peer.state
        .lock()
        .unwrap()
        .updates
        .push_back(vec![update(91, "hello"), in_topic]);
    channel.connect(false).await.unwrap();
    until(|| arrivals() == 2).await;
    channel.disconnect().await;
    let mut events = gateway.arrivals.lock().unwrap().clone();
    events.sort_by_key(|event| event.message_id.clone());
    let seen: Vec<_> = events
        .iter()
        .map(|event| {
            let source = &event.source;
            json!([
                event.message_id,
                source.thread_id,
                source.chat_topic,
                event.auto_skill.is_some(),
                event.channel_prompt,
                source.message_id
            ])
        })
        .collect();
    assert_eq!(
        seen,
        [
            json!(["91", "77", "Work", true, "topic", "91"]),
            json!(["92", "5", null, false, "lobby", "92"]),
        ]
    );
    peer.close().await;
}

#[tokio::test]
async fn hermes_commands_bypass_pending_private_and_group_vault_prompts() {
    let input = json!({"env":{"TELEGRAM_ALLOWED_USERS":"42"}});
    let gateway = Profile::new("en", true);
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, gateway.clone());
    channel.connect(false).await.unwrap();
    for (id, chat) in [(100, 42), (200, -12)] {
        let values = Arc::new(Mutex::new(Vec::new()));
        let capture = values.clone();
        let prompt = channel
            .send_vault_code_prompt(
                &crate::Recipient::chat(chat.to_string()),
                "example.test",
                "",
                "42",
                move |s| {
                    capture.lock().unwrap().push(s.to_owned());
                    true
                },
                Duration::from_secs(60),
            )
            .await
            .unwrap()
            .message_id
            .unwrap()
            .parse::<i64>()
            .unwrap();
        let mut command = update(id, "/help");
        command["message"]["entities"] = json!([{"type":"bot_command","offset":0,"length":5}]);
        let mut code = update(id + 1, "synthetic");
        if chat < 0 {
            let group = json!({"id":-12,"type":"supergroup","title":"Test"});
            for msg in [&mut command, &mut code] {
                msg["message"]["chat"] = group.clone();
                msg["message"]["reply_to_message"] = json!({"message_id":prompt,"date":1_700_000_000,"chat":group,"from":{"id":123_456,"is_bot":true,"first_name":"Example"},"text":"Prompt"});
            }
        }
        peer.state
            .lock()
            .unwrap()
            .updates
            .push_back(vec![command, code]);
        until(|| !values.lock().unwrap().is_empty()).await;
        assert_eq!(*values.lock().unwrap(), ["synthetic"]);
        until(|| !gateway.arrivals.lock().unwrap().is_empty()).await;
        let event = gateway.arrivals.lock().unwrap().remove(0);
        assert_eq!(event.kind, MessageKind::Command);
        assert_eq!(event.text, "/help");
    }
    channel.disconnect().await;
    peer.close().await;
}

#[tokio::test]
async fn hermes_sticker_logs_distinguish_analysis_hits_and_redacted_failures() {
    use crate::testing::Log;
    let input = json!({});
    let peer = Peer::new(&input).await;
    for response in [
        Err("vision failed for 123456:made-up".to_owned()),
        Ok(Some("cat".to_owned())),
    ] {
        let failed = response.is_err();
        let gateway = Arc::new(Vision {
            prompts: Mutex::default(),
            response,
        });
        let channel = peer.channel(&input, gateway);
        let api = Api::new(&channel.core.settings, None).await.unwrap();
        peer.state
            .lock()
            .unwrap()
            .files
            .push_back(b"RIFF0000WEBPSAMPLE".to_vec());
        let mut event = MessageEvent::new(
            SessionSource::new(Platform::Telegram, "42"),
            "",
            MessageKind::Sticker,
            RawMessage::Json(json!({"sticker":{"file_id":"test","file_unique_id":"sample"}})),
        );
        Log::start();
        channel.core.attach(&api, &mut event).await;
        let lines = Log::lines();
        let prefix = "INFO plugins.platforms.telegram.adapter: [Telegram] Analyzing sticker at ";
        assert!(
            lines.iter().any(|line| line
                .strip_prefix(prefix)
                .is_some_and(|path| std::path::Path::new(path).is_file())),
            "{lines:?}"
        );
        if failed {
            assert!(lines.contains(&"WARNING plugins.platforms.telegram.adapter: [Telegram] Sticker analysis error: vision failed for 123456:***".to_owned()),"{lines:?}");
        } else {
            Log::start();
            channel.core.attach(&api, &mut event).await;
            assert_eq!(
                Log::lines(),
                ["INFO plugins.platforms.telegram.adapter: [Telegram] Sticker cache hit: sample"]
            );
        }
        api.close().await;
    }
    peer.close().await;
}

#[tokio::test]
async fn hermes_platform_observer_preserves_edits_and_requires_reaction_actor() {
    let input = json!({});
    let peer = Peer::new(&input).await;
    let gateway = Profile::new("en", true);
    let channel = peer.channel(&input, gateway.clone());
    let reaction = json!({"update_id":1,"message_reaction":{"chat":{"id":42,"type":"private"},"message_id":9,"actor_chat":{"id":75,"title":"Ada"},"new_reaction":[{"emoji":"👍"},{"custom_emoji_id":"123"}]}});
    let mut invalid = reaction.clone();
    invalid["update_id"] = json!(2);
    invalid["message_reaction"]["actor_chat"] = Value::Null;
    let mut edit = update(3, "edited")["message"].take();
    edit["edit_date"] = json!(1_700_000_000);
    peer.state.lock().unwrap().updates.push_back(vec![
        reaction.clone(),
        reaction,
        invalid,
        json!({"update_id":3,"edited_message":edit}),
    ]);
    channel.connect(false).await.unwrap();
    until(|| !gateway.arrivals.lock().unwrap().is_empty()).await;
    channel.disconnect().await;
    assert_eq!(gateway.arrivals.lock().unwrap()[0].text, "edited");
    let events = std::mem::take(&mut *gateway.observed.lock().unwrap());
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].1.user_id.as_deref(), Some("75"));
    assert_eq!(
        events[0].0,
        json!({"platform":"telegram","event_type":"reaction","payload":{"chat_id":"42","message_id":"9","thread_id":null,"emojis":["👍"],"custom_emoji_ids":["123"]}})
    );
    assert_eq!(events[1].0["event_type"], "message_edited");
    assert_eq!(
        events[1].0["payload"]["edited_at"],
        "2023-11-14T22:13:20+00:00"
    );
    peer.close().await;
}

#[tokio::test]
async fn hermes_observed_and_replied_files_are_bounded_and_never_inlined() {
    let input = json!({});
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, Profile::new("en", true));
    let api = Api::new(&channel.core.settings, None).await.unwrap();
    for key in [
        "photo",
        "video",
        "video_note",
        "voice",
        "audio",
        "document",
        "sticker",
    ] {
        let item = json!({"file_id":"abc"});
        let mut event = attachment("attachment");
        event.raw = RawMessage::Json(json!({(key):if key=="photo"{json!([item])}else{item}}));
        channel.core.context_media(&api, &mut event, false).await;
        assert_eq!(event.text.contains("unverifiable"), key != "sticker");
    }
    assert_eq!(peer.take(), Vec::<Value>::new());
    peer.state.lock().unwrap().files.extend([
        b"secret".to_vec(),
        b"OggS".to_vec(),
        b"movie".to_vec(),
    ]);
    let mut event = attachment("attachment");
    channel.core.context_media(&api, &mut event, false).await;
    assert!(event.text.contains("not attached inline") && !event.text.contains("secret"));
    assert_eq!(event.media_text_inlined, [Some(false)]);
    let meta = event.telegram_observed_media.unwrap();
    assert_eq!(meta.kind, crate::FileKind::Document);
    assert_eq!(meta.name, "sample.txt");
    assert_eq!(
        meta.length,
        event
            .text
            .strip_prefix("Requested content\n\n")
            .unwrap()
            .chars()
            .count()
    );
    for (key, kind) in [
        ("voice", MessageKind::Command),
        ("video_note", MessageKind::Video),
    ] {
        let mut event = attachment("attachment");
        event.kind = MessageKind::Command;
        event.raw =
            RawMessage::Json(json!({"reply_to_message":{(key):{"file_id":"abc","file_size":5}}}));
        channel.core.context_media(&api, &mut event, true).await;
        assert_eq!(event.kind, kind);
        assert_eq!(event.telegram_replied_voice, key == "voice");
        assert_eq!(event.attachments.len(), 1);
        assert!(event.text.contains("[Replied-to "));
    }
    api.close().await;
    peer.close().await;
}

#[tokio::test]
async fn hermes_reply_download_does_not_delay_an_earlier_text() {
    let input = json!({"env":{"HERMES_TELEGRAM_TEXT_BATCH_DELAY_SECONDS":"0.2"}});
    let peer = Peer::new(&input).await;
    let gateway = Profile::new("en", true);
    let channel = peer.channel(&input, gateway.clone());
    let gate = Arc::new(tokio::sync::Notify::new());
    let mut reply = update(3, "later");
    let mut parent = update(1, "")["message"].take();
    parent["photo"] =
        json!([{"file_id":"a","file_unique_id":"b","width":1,"height":1,"file_size":6}]);
    reply["message"]["reply_to_message"] = parent;
    {
        let mut script = peer.state.lock().unwrap();
        script.file_gate = Some(gate.clone());
        script.files.push_back(b"GIF89a".to_vec());
        script.updates.push_back(vec![update(2, "first"), reply]);
    }
    crate::testing::Log::start();
    channel.connect(false).await.unwrap();
    until(|| peer.state.lock().unwrap().file_gate.is_none()).await;
    until(|| !gateway.arrivals.lock().unwrap().is_empty()).await;
    assert_eq!(gateway.arrivals.lock().unwrap()[0].text, "first");
    assert!(
        crate::testing::Log::lines()
            .iter()
            .any(|line| line.contains("Flushing text batch h:") && line.ends_with("(5 chars)"))
    );
    gate.notify_one();
    until(|| gateway.arrivals.lock().unwrap().len() == 2).await;
    channel.disconnect().await;
    assert_eq!(gateway.arrivals.lock().unwrap()[1].attachments.len(), 1);
    peer.close().await;
}

#[tokio::test]
async fn hermes_spoken_wake_retries_transient_failure_and_redacts_token() {
    let input = json!({"extra":{"require_mention":true,"voice_mention_patterns":true,"mention_patterns":["hermes"],"allowed_topics":[5]}});
    let peer = Peer::new(&input).await;
    let gateway = Profile::new("en", true);
    let channel = peer.channel(&input, gateway.clone());
    {
        let mut script = peer.state.lock().unwrap();
        script
            .file_errors
            .push_back(json!([504, "Timed out 123456:made-up"]));
        script.files.push_back(b"hello hermes".to_vec());
        script.updates.push_back(vec![json!({"update_id":1,"message":{"message_id":1,"date":1_700_000_000,"chat":{"id":-200,"type":"supergroup","is_forum":true,"title":"group"},"from":{"id":42,"first_name":"Ada","is_bot":false},"message_thread_id":5,"is_topic_message":true,"voice":{"file_id":"clip","file_unique_id":"abc","duration":2}}})]);
    }
    crate::testing::Log::start();
    channel.connect(false).await.unwrap();
    until(|| !gateway.arrivals.lock().unwrap().is_empty()).await;
    channel.disconnect().await;
    assert_eq!(
        peer.take()
            .iter()
            .filter(|call| call[0] == "getFile")
            .count(),
        2
    );
    let lines = crate::testing::Log::lines();
    let retry = lines
        .iter()
        .find(|line| line.contains("user voice: fetch failed on attempt 1/3"))
        .unwrap();
    assert!(retry.ends_with("retrying in 2s") && !retry.contains("made-up"));
    assert_eq!(gateway.arrivals.lock().unwrap()[0].attachments.len(), 1);
    peer.close().await;
}

#[tokio::test]
async fn hermes_generic_video_document_keeps_its_event_kind_and_inline_flag() {
    let input = json!({});
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, Profile::new("en", true));
    let api = Api::new(&channel.core.settings, None).await.unwrap();
    for (name, kind, flags) in [
        ("clip.bin", MessageKind::Document, vec![Some(false)]),
        ("clip.mp4", MessageKind::Video, vec![]),
    ] {
        peer.state
            .lock()
            .unwrap()
            .files
            .push_back(b"video".to_vec());
        let mut event = attachment("attachment");
        event.raw = RawMessage::Json(
            json!({"document":{"file_id":"a","file_size":5,"file_name":name,"mime_type":"video/mp4"}}),
        );
        crate::testing::Log::start();
        channel.core.attach(&api, &mut event).await;
        assert_eq!(event.kind, kind);
        assert_eq!(event.media_text_inlined, flags);
        assert_eq!(event.attachments[0].media_type, "video/mp4");
        if kind == MessageKind::Document {
            assert!(crate::testing::Log::lines().iter().any(|line| {
                line.contains("Cached user video at ") && line.ends_with("(video/mp4)")
            }));
        }
    }
    api.close().await;
    peer.close().await;
}

#[tokio::test]
async fn hermes_failed_retry_notice_includes_telegram_and_redacted_cause() {
    let input = json!({"errors":[[400,"Bad Request: file refused"],[400,"Bad Request: notice failed 123456:made-up"]]});
    let peer = Peer::new(&input).await;
    let channel = peer.channel(&input, Profile::new("en", true));
    let api = Api::new(&channel.core.settings, None).await.unwrap();
    let mut event = attachment("photo");
    crate::testing::Log::start();
    channel.core.attach(&api, &mut event).await;
    assert!(crate::testing::Log::lines().iter().any(|line| {
        line.contains("[Telegram] Failed to notify user about photo cache failure:")
            && line.ends_with("Notice failed 123456:***")
            && !line.contains("made-up")
    }));
    api.close().await;
    peer.close().await;
}

#[tokio::test]
async fn hermes_photo_burst_logs_the_sender_lane_and_preserves_command_order() {
    let input = json!({});
    let peer = Peer::new(&input).await;
    let gateway = Profile::new("en", true);
    let channel = peer.channel(&input, gateway.clone());
    let photo = |id, caption: &str| {
        let mut value = update(id, "");
        let msg = &mut value["message"];
        msg.as_object_mut().unwrap().remove("text");
        msg["caption"] = json!(caption);
        msg["photo"] =
            json!([{"file_id":"a","file_unique_id":"b","width":1,"height":1,"file_size":6}]);
        value
    };
    {
        let mut script = peer.state.lock().unwrap();
        script
            .files
            .extend([b"GIF89a".to_vec(), b"GIF89a".to_vec()]);
        script
            .updates
            .push_back(vec![photo(1, "context"), photo(2, "/goal")]);
    }
    crate::testing::Log::start();
    channel.connect(false).await.unwrap();
    until(|| !gateway.arrivals.lock().unwrap().is_empty()).await;
    channel.disconnect().await;
    assert_eq!(gateway.arrivals.lock().unwrap()[0].text, "context\n\n/goal");
    assert!(crate::testing::Log::lines().iter().any(|line|line.ends_with("[Telegram] Flushing photo batch agent:main:telegram:dm:42:from:42:photo-burst with 2 image(s)")));
    peer.close().await;
}

#[tokio::test]
async fn hermes_media_handler_cleans_commands_before_document_injection() {
    for (caption, album, expected) in [
        ("@ExampleBot /goal inspect", false, "/goal inspect"),
        ("", false, "[Content of note.txt]:\nexample"),
        (
            "",
            true,
            "[Content of note.txt]:\nexample\n\n[Content of next.txt]:\nexample",
        ),
    ] {
        let input = json!({"extra":{"require_mention":true}});
        let peer = Peer::new(&input).await;
        let gateway = Profile::new("en", true);
        let channel = peer.channel(&input, gateway.clone());
        let document = |id, name: &str| {
            let mut update = update(id, "");
            let msg = &mut update["message"];
            msg.as_object_mut().unwrap().remove("text");
            if !caption.is_empty() {
                msg["chat"] = json!({"id":-200,"type":"supergroup","title":"group"});
                msg["caption"] = json!(caption);
                msg["caption_entities"] = json!([{"type":"mention","offset":0,"length":11}]);
            }
            if album {
                msg["media_group_id"] = json!("group");
            }
            msg["document"] = json!({"file_id":name,"file_unique_id":name,"file_size":7,"file_name":name,"mime_type":"text/plain"});
            update
        };
        {
            let mut script = peer.state.lock().unwrap();
            let mut updates = vec![document(1, "note.txt")];
            if album {
                updates.push(document(2, "next.txt"));
            }
            script
                .files
                .extend(updates.iter().map(|_| b"example".to_vec()));
            script.updates.push_back(updates);
        }
        channel.connect(false).await.unwrap();
        until(|| !gateway.arrivals.lock().unwrap().is_empty()).await;
        channel.disconnect().await;
        let event = gateway.arrivals.lock().unwrap().pop().unwrap();
        assert_eq!(event.text, expected);
        assert_eq!(event.attachments.len(), if album { 2 } else { 1 });
        peer.close().await;
    }
}
