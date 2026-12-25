use std::{
    collections::HashMap,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde_json::{Value, json};
use tower::ServiceExt as _;

use super::{answers, cases, channel, home, localized, project, recorded, s};
use crate::testing::read_json;
use crate::whatsapp::{
    bridge::{self, Bridge, Status},
    session::Files,
    transport::{Input, MediaKind, Payload, Stored, Transport, Vote},
};

#[derive(Default)]
pub(in crate::whatsapp) struct Fake {
    pub(in crate::whatsapp) calls: Mutex<Vec<Value>>,
    pub(super) fail: bool,
    stamp: AtomicUsize,
    media: Mutex<HashMap<String, Vec<u8>>>,
}

fn coordinate(f: f64) -> Value {
    serde_json::from_str(&f.to_string()).unwrap()
}

fn operation(chat: &str, message: Payload, mentions: &[String], quote: Option<&Stored>) -> Value {
    let mut payload = match message {
        Payload::Text { body, edit } => {
            let mut value = json!({"text":body});
            if let Some(id) = edit {
                value["edit"] = json!({"remoteJid":chat,"fromMe":true,"id":id});
            }
            value
        }
        Payload::Location {
            latitude,
            longitude,
            name,
            address,
        } => {
            let mut location = json!({"degreesLatitude":coordinate(latitude),"degreesLongitude":coordinate(longitude)});
            if let Some(name) = name {
                location["name"] = json!(name);
            }
            if let Some(address) = address {
                location["address"] = json!(address);
            }
            json!({"location":location})
        }
        Payload::Media(file) => {
            let mut value = json!({"mimetype":file.mime});
            let label = match file.kind {
                MediaKind::Video { animated } => {
                    if animated {
                        value["gifPlayback"] = json!(true);
                    }
                    "video"
                }
                MediaKind::Audio { voice } => {
                    value["ptt"] = json!(voice);
                    "audio"
                }
                MediaKind::Image => "image",
                MediaKind::Document { name } => {
                    value["fileName"] = json!(name);
                    "document"
                }
            };
            value[label] = json!({"type":"Buffer","data":file.bytes});
            if let Some(caption) = file.caption {
                value["caption"] = json!(caption);
            }
            value
        }
        Payload::Poll {
            name,
            options,
            count,
        } => json!({"poll":{"name":name,"values":options,"selectableCount":count}}),
    };
    if !mentions.is_empty() {
        payload["mentions"] = json!(mentions);
    }
    let mut result = json!({"chat":chat,"payload":payload});
    if let Some(quote) = quote {
        result["quoted"] = json!(quote.id);
    }
    result
}

#[async_trait]
impl Transport for Fake {
    async fn send(
        &self,
        chat: &str,
        message: Payload,
        mentions: &[String],
        quote: Option<&Stored>,
    ) -> Result<Stored, String> {
        let number = self.stamp.fetch_add(1, Ordering::Relaxed) + 1;
        let poll = matches!(&message, Payload::Poll { .. });
        self.calls
            .lock()
            .unwrap()
            .push(operation(chat, message, mentions, quote));
        if chat == "refuse@g.us" || self.fail && poll {
            return Err("synthetic refusal".into());
        }
        if chat == "slow@g.us" {
            tokio::time::sleep(Duration::from_secs(120)).await;
        }
        Ok(Stored {
            id: format!("OUT{number}"),
            original: None,
        })
    }
    async fn group(&self, chat: &str) -> Result<(String, Vec<String>), String> {
        if chat == "unknown@g.us" {
            return Err("unknown".into());
        }
        Ok(("Group".into(), vec!["15550000002@s.whatsapp.net".into()]))
    }
    async fn typing(&self, chat: &str) -> Result<(), String> {
        self.calls
            .lock()
            .unwrap()
            .push(json!({"action":"composing","chat":chat}));
        Ok(())
    }
    async fn read(&self, key: &Value) -> Result<(), String> {
        self.calls.lock().unwrap().push(json!({"read":[key]}));
        Ok(())
    }
    async fn download(&self, input: &Input) -> Result<Vec<u8>, String> {
        self.media
            .lock()
            .unwrap()
            .remove(s(&input.key["id"]))
            .ok_or_else(|| "synthetic file unavailable".into())
    }
    async fn vote(&self, _creation: &Stored, _input: &Input) -> Result<Vote, String> {
        Ok(Vote::default())
    }
}

pub(in crate::whatsapp) fn bridge(
    profile: &crate::whatsapp::WhatsAppChannel,
    fake: Arc<Fake>,
) -> Arc<Bridge> {
    let cfg = profile.adapter.settings.clone();
    let mut files = Files::start(&cfg, cfg.port).unwrap();
    files.token = "synthetic-bridge-token".into();
    let bridge = Arc::new(Bridge::new(cfg, fake, files));
    bridge.state().status = Status::Connected;
    bridge
}

async fn upsert(bridge: &Bridge, fake: &Fake, event: &Value) {
    for msg in event["payload"]["messages"].as_array().unwrap() {
        if let Some(bytes) = msg["fixtureBytes"].as_str() {
            fake.media
                .lock()
                .unwrap()
                .insert(s(&msg["key"]["id"]).into(), bytes.as_bytes().to_vec());
        }
        let input = Input {
            key: msg["key"].clone(),
            name: s(&msg["pushName"]).into(),
            timestamp: msg["messageTimestamp"].as_i64().unwrap(),
            content: msg["message"].clone(),
            bot_ids: vec!["15550000001@s.whatsapp.net".into(), "90001@lid".into()],
            original: None,
        };
        bridge.accept(input).await;
    }
}

async fn request(router: axum::Router, step: &Value) -> (StatusCode, Value) {
    let mut request = Request::builder().uri(s(&step["route"]));
    if step["headers"].get("Host").is_none() {
        request = request.header("Host", "127.0.0.1:3333");
    }
    if let Some(headers) = step["headers"].as_object() {
        for (key, value) in headers {
            request = request.header(key, s(value));
        }
    } else {
        request = request.header("Authorization", "Bearer synthetic-bridge-token");
    }
    let request = if let Some(body) = step.get("body") {
        request
            .method("POST")
            .header("Content-Type", "application/json")
            .body(Body::from(body.to_string()))
    } else {
        request.body(Body::empty())
    }
    .unwrap();
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn scenario(home: &Path, case: &Value, expected: &Value) {
    let mut cfg = case.clone();
    cfg["extra"]["web_version"] = json!("2.3000.1");
    let profile = channel(home, &cfg);
    let fake = Arc::new(Fake::default());
    let bridge = bridge(&profile, fake.clone());
    let router = bridge::router(bridge.clone());
    let mut index = 0;
    for step in case["steps"].as_array().unwrap() {
        if step["event"] == "messages.upsert" {
            upsert(&bridge, &fake, step).await;
            continue;
        }
        let (status, mut data) = request(router.clone(), &localized(step, home)).await;
        if step["route"] == "/health" && status.is_success() {
            assert!(data["uptime"].as_f64().unwrap() >= 0.);
            let hash = s(&data["scriptHash"]);
            assert!(hash.len() == 16 && hash.bytes().all(|c| c.is_ascii_hexdigit()));
            let map = data.as_object_mut().unwrap();
            map.remove("uptime");
            map.remove("scriptHash");
        }
        let mut result = json!({"status":status.as_u16(),"body":data});
        if step["route"] == "/messages" && status.is_success() {
            let mut events = Vec::new();
            for record in data
                .as_array()
                .unwrap()
                .iter()
                .filter(|v| v.get("event").is_none())
            {
                events.push(project(
                    profile.adapter.receive(record.clone()).await.as_ref(),
                ));
            }
            result["events"] = json!(events);
        }
        pretty_assertions::assert_eq!(
            recorded(&result, home),
            expected["answers"][index],
            "bridge request {index}: {step}"
        );
        index += 1;
    }
    assert_eq!(index, expected["answers"].as_array().unwrap().len());
    pretty_assertions::assert_eq!(json!(*fake.calls.lock().unwrap()), expected["operations"]);
}

#[tokio::test]
async fn loopback_contract_matches_real_hermes_bridge_with_fake_socket() {
    let data = cases();
    let expected = answers();
    for (i, case) in data["bridge"].as_array().unwrap().iter().enumerate() {
        let dir = home();
        scenario(dir.path(), case, &expected["bridge"][i]).await;
    }
}

fn conversion_files(home: &Path) -> (Vec<Value>, Value) {
    let mut input = read_json::<Value>("whatsapp_conversion_cases.json");
    let fixtures: Vec<Value> = serde_json::from_value(input["conversions"].take()).unwrap();
    for fixture in &fixtures {
        let path = home.join(s(&fixture["name"]));
        std::fs::write(path, BASE64_STANDARD.decode(s(&fixture["bytes"])).unwrap()).unwrap();
    }
    (fixtures, read_json("whatsapp_conversion_answers.json"))
}

#[tokio::test]
async fn failed_conversion_preserves_original_audio_and_gif_bytes() {
    let dir = home();
    let (fixtures, expected) = conversion_files(dir.path());
    let mut seen = 0;
    for (index, fixture) in fixtures.iter().enumerate() {
        if fixture["mode"] == "fallback" {
            let body = localized(&fixture["body"], dir.path());
            let media = crate::whatsapp::media::upload(&body).await.unwrap();
            let actual = operation(s(&body["chatId"]), Payload::Media(media), &[], None);
            assert_eq!(actual, expected["operations"][index]);
            seen += 1;
        }
    }
    assert_eq!(seen, 2);
}

fn check_container(mode: &str, payload: &mut Value) {
    match mode {
        "opus" => {
            let bytes: Vec<u8> = serde_json::from_value(payload["audio"]["data"].take()).unwrap();
            assert!(bytes.starts_with(b"OggS"));
            let head = bytes.windows(8).position(|row| row == b"OpusHead").unwrap();
            assert_eq!(bytes[head + 9], 1);
            assert_eq!(&bytes[head + 12..head + 16], &48000_u32.to_le_bytes());
            payload["audio"] = json!("OggS/OpusHead");
        }
        "mp4" => {
            let bytes: Vec<u8> = serde_json::from_value(payload["video"]["data"].take()).unwrap();
            assert_eq!(&bytes[4..8], b"ftyp");
            let marker = |name: &[u8]| bytes.windows(4).position(|row| row == name).unwrap();
            assert!(marker(b"moov") < marker(b"mdat"));
            payload["video"] = json!("ftyp/moov/mdat");
        }
        "fallback" => {}
        other => panic!("unknown conversion mode {other}"),
    }
}

#[tokio::test]
#[ignore = "requires ffmpeg with Opus and MP4 support"]
async fn voice_and_gif_conversion_match_the_reference_bridge() {
    let dir = home();
    let (fixtures, expected) = conversion_files(dir.path());
    let profile = channel(dir.path(), &Value::Null);
    let fake = Arc::new(Fake::default());
    let router = bridge::router(bridge(&profile, fake.clone()));
    for (index, fixture) in fixtures.iter().enumerate() {
        let body = localized(&fixture["body"], dir.path());
        let step = json!({"route":"/send-media","body":body});
        let (status, answer) = request(router.clone(), &step).await;
        assert_eq!(
            json!({"status":status.as_u16(),"body":answer}),
            expected["answers"][index]
        );
        let mut operation = fake.calls.lock().unwrap().pop().unwrap();
        check_container(s(&fixture["mode"]), &mut operation["payload"]);
        assert_eq!(operation, expected["operations"][index]);
    }
}
