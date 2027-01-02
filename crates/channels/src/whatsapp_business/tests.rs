//! The same steps on Hermes and on this channel must give the same answers, requests, events and log lines.
//!
//! `test-kit/channel_oracle.py` does the steps of `hermes/whatsapp_business_scenarios.json` on Hermes v1.0.8. This test
//! does them here, with a false Graph API too.

use std::{
    collections::{HashMap, VecDeque},
    fs,
    os::unix::fs::PermissionsExt as _,
    path::PathBuf,
    sync::{LazyLock, Mutex as StdMutex},
    thread,
};

use hmac::{Hmac, KeyInit as _, Mac as _};
use pretty_assertions::assert_eq;
use regex::Regex;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sha2::Sha256;
use tokio::runtime;

use super::*;
use crate::{
    ApprovalAnswer, ChannelSettings, CommandApproval, MessageEvent, MessageKind, Proxies,
    RawMessage,
    testing::{
        Log, Recorder,
        http::{Ask, FalseServer, ServerAnswer, ask, short, shown_result},
        port::free_port,
        read_json,
    },
};

/// The separator of the parts of an upload is random.
static BOUNDARY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("(boundary=|--)[0-9a-f]{32}").unwrap());

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scenario {
    name: String,
    env: HashMap<String, String>,
    extra: Map<String, Value>,
    #[serde(default)]
    config: Value,
    /// The files in the home of the user.
    #[serde(default)]
    files: HashMap<String, String>,
    graph: VecDeque<Value>,
    /// What the gateway answers to a tap on a card.
    #[serde(default)]
    taps: Map<String, Value>,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Step {
    Connect {},
    Ask(Map<String, Value>),
    Send {
        chat_id: String,
        content: String,
        reply_to: Option<String>,
    },
    SendTyping(String),
    ChatInfo(String),
    SupportsExecApprovalButtons {},
    SendClarify {
        chat_id: String,
        question: String,
        choices: Vec<String>,
    },
    SendSlashConfirm {
        chat_id: String,
        title: String,
        message: String,
        confirm_id: String,
    },
    SendImage {
        chat_id: String,
        image_url: String,
        caption: Option<String>,
    },
    SendAnimation {
        chat_id: String,
        animation_url: String,
        caption: Option<String>,
    },
    SendImageFile {
        chat_id: String,
        image_path: String,
        caption: Option<String>,
    },
    SendVideo {
        chat_id: String,
        video_path: String,
        caption: Option<String>,
    },
    SendVoice {
        chat_id: String,
        audio_path: String,
    },
    SendDocument {
        chat_id: String,
        file_path: String,
        file_name: Option<String>,
        caption: Option<String>,
    },
}

/// What a scenario did.
#[derive(Debug, Default, Deserialize, PartialEq)]
struct Outcome {
    name: String,
    steps: Vec<Value>,
    events: Vec<Value>,
    taps: Vec<Value>,
    requests: Vec<Value>,
    log: Vec<String>,
}

/// A gateway that keeps the events and each answer to a card.
struct Taps {
    recorder: Recorder,
    answers: Map<String, Value>,
    seen: StdMutex<Vec<Value>>,
}

impl Taps {
    fn answer(&self, name: &str) -> &Value {
        &self.answers[name]
    }

    fn note(&self, tap: Value) {
        self.seen.lock().unwrap().push(tap);
    }
}

impl Gateway for Taps {
    fn handle_message(&self, event: MessageEvent) {
        self.recorder.handle_message(event);
    }

    fn await_typed_answer(&self, question_id: &str) {
        self.recorder.await_typed_answer(question_id);
    }

    fn try_await_typed_answer(&self, id: &str) -> bool {
        self.note(json!(["awaiting", id]));
        self.answer("awaiting") == true
    }

    fn resolve_question(&self, _session_key: &str, id: &str, _actor: &str, answer: &str) -> bool {
        self.note(json!(["clarify", id, answer]));
        self.answer("clarify") == true
    }

    fn resolve_approval(
        &self,
        session_key: &str,
        request_id: Option<&str>,
        actor: &str,
        answer: ApprovalAnswer,
    ) -> Result<bool, String> {
        let choice = if answer == ApprovalAnswer::Deny {
            "deny"
        } else {
            "approve"
        };
        self.note(json!(["approval", session_key, choice, request_id, actor]));
        Ok(self.answer("approval") != 0)
    }

    fn resolve_slash_confirm(
        &self,
        session_key: &str,
        id: &str,
        _actor: &str,
        answer: ApprovalAnswer,
    ) -> Result<Option<String>, String> {
        let choice = match answer {
            ApprovalAnswer::Always => "always",
            ApprovalAnswer::Deny => "cancel",
            _ => "once",
        };
        self.note(json!(["slash", session_key, id, choice]));
        Ok(self.answer("slash").as_str().map(str::to_owned))
    }

    fn settings(&self) -> ChannelSettings {
        self.recorder.settings()
    }
}

fn shown_event(event: &MessageEvent) -> Value {
    let source = &event.source;
    assert_eq!(source.message_id, None);
    let RawMessage::Json(raw) = &event.raw else {
        panic!("a message of Meta comes with its JSON")
    };
    let reply = event.reply_to.clone().unwrap_or_default();
    let paths = event.attachments.iter().map(|file| file.path.to_str());
    json!({
        "text": short(&event.text),
        "kind": event.kind.as_str(),
        "message_id": Some(&event.message_id).filter(|id| !id.is_empty()),
        "raw": raw,
        "source": {
            "platform": source.platform.as_str(),
            "chat_id": source.chat_id,
            "chat_name": source.chat_name,
            "chat_type": source.chat_kind.as_str(),
            "user_id": source.user_id,
            "user_name": source.user_name,
            "thread_id": source.thread_id,
            "chat_topic": source.chat_topic,
            "is_bot": source.is_bot,
        },
        "media_urls": paths.collect::<Vec<_>>(),
        "media_types": event.attachments.iter().map(|file| &file.media_type).collect::<Vec<_>>(),
        "media_text_inlined": event.media_text_inlined,
        "reply_to_message_id": reply.message_id,
        "reply_to_text": reply.text,
        "reply_to_is_own_message": reply.is_own,
    })
}

/// Changes each text of a value.
fn walk(value: Value, change: &impl Fn(String) -> String) -> Value {
    match value {
        Value::String(text) => change(text).into(),
        Value::Array(items) => items.into_iter().map(|item| walk(item, change)).collect(),
        Value::Object(fields) => fields
            .into_iter()
            .map(|(name, value)| (name, walk(value, change)))
            .collect(),
        other => other,
    }
}

impl Scenario {
    async fn run(self) -> Outcome {
        Log::start();
        let home = tempfile::tempdir().unwrap();
        for (name, text) in &self.files {
            fs::write(home.path().join(name), text).unwrap();
        }
        let home = home.path().to_str().unwrap().to_owned();
        let graph = FalseServer::start_at(|graph| {
            let answers = self.graph.iter().map(|answer| {
                let answer = answer.to_string().replace("$GRAPH", &graph.to_string());
                serde_json::from_str::<ServerAnswer>(&answer).unwrap()
            });
            answers.collect()
        })
        .await;
        let ports = [("$PORT", free_port()), ("$GRAPH", graph.port)];
        let filled = |text: &str| {
            let text = text.replace("$HOME", &home);
            ports.iter().fold(text, |text, (name, port)| {
                text.replace(name, &port.to_string())
            })
        };
        // The digits of a port can stand in a phone number too.
        let hidden = |text: String| {
            let text = ports
                .iter()
                .fold(text.replace(&home, "$HOME"), |text, (name, port)| {
                    let port = Regex::new(&format!(r"(^|\D){port}(\D|$)")).unwrap();
                    let name = name.replace('$', "$$");
                    port.replace_all(&text, format!("${{1}}{name}${{2}}"))
                        .into_owned()
                });
            BOUNDARY.replace_all(&text, "${1}BOUNDARY").into_owned()
        };
        let variables: HashMap<_, _> = self
            .env
            .clone()
            .into_iter()
            .chain([("HOME".to_owned(), home.clone())])
            .collect();
        let mut answers =
            json!({"approval": 1, "clarify": true, "awaiting": true, "slash": "Done."});
        answers.as_object_mut().unwrap().extend(self.taps.clone());
        let gateway = Arc::new(Taps {
            recorder: Recorder::new(&self.config, Proxies::from_variables(variables.clone())),
            answers: answers.as_object().unwrap().clone(),
            seen: StdMutex::default(),
        });
        let extra = walk(Value::Object(self.extra.clone()), &|text| filled(&text));
        let extra = extra.as_object().unwrap();
        let mut outcome = Outcome {
            name: self.name.clone(),
            ..Outcome::default()
        };
        let variable = move |name: &str| variables.get(name).cloned();
        match WhatsAppBusinessSettings::read(home.clone().into(), extra, variable) {
            Ok(mut settings) => {
                settings.graph = format!("http://127.0.0.1:{}", graph.port);
                settings.ffmpeg = None;
                let channel = WhatsAppBusinessChannel::new(settings, gateway.clone());
                let mut address = String::new();
                let secret = extra
                    .get("app_secret")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                for step in &self.steps {
                    let shown = step.run(&channel, &mut address, secret, &filled).await;
                    outcome.steps.push(shown);
                }
                let lines = Log::lines().len();
                channel.disconnect().await;
                outcome.log = Log::lines();
                outcome.log.truncate(lines);
            }
            Err(error) => outcome.steps.push(json!({"raised": error.to_string()})),
        }
        graph.server.abort();
        let events = gateway.recorder.events.lock().unwrap();
        outcome.events = events.iter().map(shown_event).collect();
        outcome.taps = gateway.seen.lock().unwrap().clone();
        outcome.requests = graph.requests.lock().unwrap().clone();
        let walk = |values: Vec<Value>| -> Vec<Value> {
            values
                .into_iter()
                .map(|value| walk(value, &hidden))
                .collect()
        };
        Outcome {
            name: outcome.name,
            steps: walk(outcome.steps),
            events: walk(outcome.events),
            taps: walk(outcome.taps),
            requests: walk(outcome.requests),
            log: outcome.log.into_iter().map(&hidden).collect(),
        }
    }
}

impl Step {
    #[expect(
        clippy::too_many_lines,
        reason = "it is a list with an entry for each kind of step"
    )]
    async fn run(
        &self,
        channel: &WhatsAppBusinessChannel,
        address: &mut String,
        secret: &str,
        filled: &impl Fn(&str) -> String,
    ) -> Value {
        let to = |chat_id: &str| Recipient::chat(chat_id);
        let path = |path: &str| filled(path);
        let sent = match self {
            Self::Connect {} => {
                return match channel.connect(false).await {
                    Ok(connected) => {
                        let url = connected.listener_url.unwrap();
                        *address = url.strip_prefix("http://").unwrap().to_owned();
                        json!({"connected": true, "listener": url})
                    }
                    Err(ConnectError::Fatal {
                        code,
                        text,
                        is_retryable,
                    }) => {
                        json!({"connected": false, "fatal": code, "message": text, "retryable": is_retryable})
                    }
                    Err(error) => json!({"raised": error.to_string()}),
                };
            }
            Self::Ask(request) => {
                let mut request = request.clone();
                if request.shift_remove("signed") == Some(Value::Bool(true)) {
                    let body = request["body"].as_str().unwrap_or_default();
                    let mut signer = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
                    signer.update(body.as_bytes());
                    let digest = signer.finalize().into_bytes();
                    let digest = base16ct::lower::encode_string(&digest);
                    request["headers"]["X-Hub-Signature-256"] = format!("sha256={digest}").into();
                }
                let request: Ask = serde_json::from_value(Value::Object(request)).unwrap();
                return ask(address, &request).await;
            }
            Self::SendTyping(chat_id) => {
                channel.send_typing(&to(chat_id)).await;
                return Value::Null;
            }
            Self::ChatInfo(chat_id) => {
                let info = channel.chat_info(chat_id).await;
                return json!({"name": info.name, "type": info.kind.as_str()});
            }
            Self::SupportsExecApprovalButtons {} => return channel.has_approval_buttons().into(),
            Self::Send {
                chat_id,
                content,
                reply_to,
            } => {
                let to = Recipient {
                    reply_to: reply_to.clone(),
                    ..to(chat_id)
                };
                channel.send(&to, content).await
            }
            Self::SendClarify {
                chat_id,
                question,
                choices,
            } => {
                let question = Question {
                    id: "id".to_owned(),
                    session_key: "key".to_owned(),
                    text: question.clone(),
                    choices: choices.clone(),
                    takes_many: false,
                };
                channel.send_question(&to(chat_id), &question).await
            }
            Self::SendSlashConfirm {
                chat_id,
                title,
                message,
                confirm_id,
            } => {
                let request = SlashConfirm {
                    id: confirm_id.clone(),
                    session_key: "key".to_owned(),
                    title: title.clone(),
                    text: message.clone(),
                };
                channel.send_slash_confirm(&to(chat_id), &request).await
            }
            Self::SendImage {
                chat_id,
                image_url,
                caption,
            } => {
                channel
                    .send_image(&to(chat_id), image_url, caption.as_deref())
                    .await
            }
            Self::SendAnimation {
                chat_id,
                animation_url,
                caption,
            } => {
                channel
                    .send_animation(&to(chat_id), animation_url, caption.as_deref())
                    .await
            }
            Self::SendImageFile {
                chat_id,
                image_path,
                caption,
            } => {
                channel
                    .send_image_file(&to(chat_id), &path(image_path), caption.as_deref())
                    .await
            }
            Self::SendVideo {
                chat_id,
                video_path,
                caption,
            } => {
                channel
                    .send_video(&to(chat_id), &path(video_path), caption.as_deref())
                    .await
            }
            Self::SendVoice {
                chat_id,
                audio_path,
            } => {
                channel
                    .send_voice(&to(chat_id), &path(audio_path), None)
                    .await
            }
            Self::SendDocument {
                chat_id,
                file_path,
                file_name,
                caption,
            } => {
                channel
                    .send_document(
                        &to(chat_id),
                        &path(file_path),
                        file_name.as_deref(),
                        caption.as_deref(),
                    )
                    .await
            }
        };
        shown_result(sent)
    }
}

#[test]
fn the_channel_does_what_hermes_does() {
    let scenarios: Vec<Scenario> = read_json("whatsapp_business_scenarios.json");
    let answers: Vec<Outcome> = read_json("whatsapp_business_answers.json");
    assert_eq!(scenarios.len(), answers.len());
    let pairs = StdMutex::new(scenarios.into_iter().zip(answers));
    let next = || pairs.lock().unwrap().next();
    // Each thread has its own log.
    thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                let runtime = runtime::Builder::new_current_thread().enable_all().build();
                let runtime = runtime.unwrap();
                while let Some((scenario, answer)) = next() {
                    assert_eq!(runtime.block_on(scenario.run()), answer);
                }
            });
        }
    });
}

type ResolvedApproval = (String, Option<String>, String, ApprovalAnswer);
type ResolvedConfirm = (String, String, String, ApprovalAnswer);
type DenyOnlyMark = (String, String, bool);

/// A small gateway double for approval, clarify and intake parity tests.
struct MockGateway {
    recorder: Recorder,
    refusal: StdMutex<Option<String>>,
    slash_refusal: StdMutex<Option<String>>,
    expected_request: StdMutex<Option<String>>,
    deny_only_marks: StdMutex<Vec<DenyOnlyMark>>,
    resolved: StdMutex<Vec<ResolvedApproval>>,
    slash_resolved: StdMutex<Vec<ResolvedConfirm>>,
    clarified: StdMutex<Vec<(String, String)>>,
}

impl MockGateway {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            recorder: Recorder::new(&Value::Null, Proxies::from_variables(HashMap::new())),
            refusal: StdMutex::default(),
            slash_refusal: StdMutex::default(),
            expected_request: StdMutex::default(),
            deny_only_marks: StdMutex::default(),
            resolved: StdMutex::default(),
            slash_resolved: StdMutex::default(),
            clarified: StdMutex::default(),
        })
    }
}

impl Gateway for MockGateway {
    fn handle_message(&self, event: MessageEvent) {
        self.recorder.handle_message(event);
    }

    fn await_typed_answer(&self, question_id: &str) {
        self.recorder.await_typed_answer(question_id);
    }

    fn set_approval_card_deny_only(&self, session_key: &str, request_id: &str, restricted: bool) {
        self.deny_only_marks.lock().unwrap().push((
            session_key.to_owned(),
            request_id.to_owned(),
            restricted,
        ));
    }

    fn approval_refusal(
        &self,
        _session_key: &str,
        _request_id: Option<&str>,
        _actor: &str,
        _answer: ApprovalAnswer,
    ) -> Option<String> {
        self.refusal.lock().unwrap().clone()
    }

    fn slash_confirm_refusal(&self, _session_key: &str, _id: &str, _actor: &str) -> Option<String> {
        self.slash_refusal.lock().unwrap().clone()
    }

    fn resolve_approval(
        &self,
        session_key: &str,
        request_id: Option<&str>,
        actor: &str,
        answer: ApprovalAnswer,
    ) -> Result<bool, String> {
        self.resolved.lock().unwrap().push((
            session_key.to_owned(),
            request_id.map(str::to_owned),
            actor.to_owned(),
            answer,
        ));
        let expected = self.expected_request.lock().unwrap();
        Ok(expected
            .as_deref()
            .is_none_or(|wanted| request_id == Some(wanted)))
    }

    fn resolve_slash_confirm(
        &self,
        session_key: &str,
        id: &str,
        actor: &str,
        answer: ApprovalAnswer,
    ) -> Result<Option<String>, String> {
        self.slash_resolved.lock().unwrap().push((
            session_key.to_owned(),
            id.to_owned(),
            actor.to_owned(),
            answer,
        ));
        Ok(Some("Confirmed.".to_owned()))
    }

    fn resolve_question(&self, _session_key: &str, id: &str, _actor: &str, answer: &str) -> bool {
        self.clarified
            .lock()
            .unwrap()
            .push((id.to_owned(), answer.to_owned()));
        true
    }

    fn settings(&self) -> ChannelSettings {
        self.recorder.settings()
    }
}

fn graph_ok(wamid: &str) -> ServerAnswer {
    serde_json::from_value(json!({
        "status": 200,
        "headers": {"content-type": "application/json"},
        "body": format!("{{\"messages\":[{{\"id\":\"{wamid}\"}}]}}"),
    }))
    .unwrap()
}

fn graph_upload_ok(media_id: &str) -> ServerAnswer {
    serde_json::from_value(json!({
        "status": 200,
        "headers": {"content-type": "application/json"},
        "body": format!("{{\"id\":\"{media_id}\"}}"),
    }))
    .unwrap()
}

fn graph_media_download(port: u16, mime: &str, body: &str) -> [ServerAnswer; 2] {
    [
        serde_json::from_value(json!({
            "status": 200,
            "headers": {"content-type": "application/json"},
            "body": format!("{{\"url\":\"http://127.0.0.1:{port}/blob\",\"mime_type\":\"{mime}\"}}"),
        }))
        .unwrap(),
        serde_json::from_value(json!({
            "status": 200,
            "headers": {"content-type": mime},
            "body": body,
        }))
        .unwrap(),
    ]
}

fn webhook_envelope(message: &Value, display_phone: &str) -> Value {
    json!({
        "object": "whatsapp_business_account",
        "entry": [{
            "id": "waba-1",
            "changes": [{
                "field": "messages",
                "value": {
                    "messaging_product": "whatsapp",
                    "metadata": {
                        "phone_number_id": "1234567890",
                        "display_phone_number": display_phone,
                    },
                    "contacts": [{"profile": {"name": "Alice"}, "wa_id": message["from"]}],
                    "messages": [message],
                }
            }]
        }]
    })
}

fn button_tap(sender: &str, wamid: &str, button_id: &str, title: &str) -> Value {
    webhook_envelope(
        &json!({
            "from": sender,
            "id": wamid,
            "timestamp": "0",
            "type": "interactive",
            "interactive": {
                "type": "button_reply",
                "button_reply": {"id": button_id, "title": title},
            }
        }),
        "15550000000",
    )
}

fn last_request_json(graph: &FalseServer) -> Value {
    serde_json::from_str(
        graph.requests.lock().unwrap().last().unwrap()["body"]
            .as_str()
            .unwrap(),
    )
    .unwrap()
}

fn allow_all_env() -> Arc<StdMutex<HashMap<String, String>>> {
    Arc::new(StdMutex::new(HashMap::from([(
        "WHATSAPP_ALLOW_ALL_USERS".to_owned(),
        "true".to_owned(),
    )])))
}

fn base_approval() -> CommandApproval {
    CommandApproval {
        request_id: Some("req-1".to_owned()),
        session_key: "sess-1".to_owned(),
        command: "rm -rf /tmp/foo".to_owned(),
        reason: "cleanup script".to_owned(),
        answers: vec![ApprovalAnswer::Once, ApprovalAnswer::Deny],
        timeout_seconds: 300,
        smart_denied: false,
    }
}

async fn connected_channel(
    home: &std::path::Path,
    extra: Value,
    env: Arc<StdMutex<HashMap<String, String>>>,
    graph_answers: Vec<ServerAnswer>,
    gateway: Arc<MockGateway>,
) -> (WhatsAppBusinessChannel, FalseServer, String) {
    let graph = FalseServer::start_at(move |_| graph_answers.into()).await;
    let mut map = extra.as_object().unwrap().clone();
    map.entry("phone_number_id").or_insert("1234567890".into());
    map.entry("access_token").or_insert("test-token".into());
    map.entry("webhook_host").or_insert("127.0.0.1".into());
    map.entry("webhook_port").or_insert(free_port().into());
    let reader = move |name: &str| env.lock().unwrap().get(name).cloned();
    let mut settings = WhatsAppBusinessSettings::read(home.to_path_buf(), &map, reader).unwrap();
    settings.graph = format!("http://127.0.0.1:{}", graph.port);
    let channel = WhatsAppBusinessChannel::new(settings, gateway);
    let connected = channel.connect(false).await.unwrap();
    let address = connected
        .listener_url
        .unwrap()
        .strip_prefix("http://")
        .unwrap()
        .to_owned();
    (channel, graph, address)
}

#[tokio::test]
async fn verify_rejects_non_ascii_token_without_raising() {
    let home = tempfile::tempdir().unwrap();
    let env = Arc::new(StdMutex::new(HashMap::new()));
    let gateway = MockGateway::new();
    let (channel, graph, address) = connected_channel(
        home.path(),
        json!({"verify_token": "shared-secret-123"}),
        env,
        vec![],
        gateway,
    )
    .await;
    let request: Ask = serde_json::from_value(json!({
        "method": "GET",
        "path": "/whatsapp/webhook?hub.mode=subscribe&hub.verify_token=sk%C3%A9-not-the-secret&hub.challenge=abc-12345",
        "headers": {},
        "body": "",
    }))
    .unwrap();
    let response = ask(&address, &request).await;
    assert_eq!(response["status"], 403);
    channel.disconnect().await;
    graph.server.abort();
}

#[test]
fn null_yaml_secrets_stay_empty_and_bounded_caches_evict_oldest() {
    let home = tempfile::tempdir().unwrap();
    let extra = json!({"app_secret": null, "verify_token": null});
    let settings = WhatsAppBusinessSettings::read(
        home.path().to_path_buf(),
        extra.as_object().unwrap(),
        |_| None,
    )
    .unwrap();
    assert_eq!(settings.app_secret, "");
    assert_eq!(settings.verify_token, "");

    let mut seen = Newest::with_limit(MOST_SEEN);
    for i in 0..(MOST_SEEN + 5) {
        assert!(!seen.is_repeat(&format!("wamid_{i}")));
    }
    assert_eq!(seen.entries.len(), MOST_SEEN);
    assert!(seen.is_repeat("wamid_5"));
    assert!(seen.is_repeat(&format!("wamid_{}", MOST_SEEN + 4)));
    assert!(!seen.is_repeat("wamid_0"));
    assert!(!seen.is_repeat("wamid_4"));

    let mut kept = Newest::default();
    for i in 0..(MOST_KEPT + 10) {
        kept.put(format!("id-{i}"), i);
    }
    assert_eq!(kept.entries.len(), MOST_KEPT);
    assert!(kept.get("id-0").is_none());
    assert_eq!(
        kept.get(&format!("id-{}", MOST_KEPT + 9)),
        Some(&(MOST_KEPT + 9))
    );
}

fn first_button_id(graph: &FalseServer) -> String {
    last_request_json(graph)["interactive"]["action"]["buttons"][0]["reply"]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn approval_card_refusal_matches_hermes() {
    let home = tempfile::tempdir().unwrap();
    let gateway = MockGateway::new();
    let answers = (1..=3).map(|i| graph_ok(&format!("wamid.a{i}"))).collect();
    let (channel, graph, _) = connected_channel(
        home.path(),
        json!({}),
        allow_all_env(),
        answers,
        gateway.clone(),
    )
    .await;

    let mut to = Recipient::chat("15551234567");
    to.metadata
        .insert("reply_to_message_id".to_owned(), "wamid.in1".into());
    channel
        .send_command_approval(&to, &base_approval())
        .await
        .unwrap();
    assert_eq!(
        gateway.deny_only_marks.lock().unwrap().as_slice(),
        &[("sess-1".to_owned(), "req-1".to_owned(), false)]
    );
    let first = last_request_json(&graph);
    assert_eq!(first["context"]["message_id"], "wamid.in1");
    let buttons = first["interactive"]["action"]["buttons"]
        .as_array()
        .unwrap();
    assert_eq!(buttons.len(), 2);
    let approve_id = buttons[0]["reply"]["id"].as_str().unwrap().to_owned();
    assert!(approve_id.starts_with("appr:") && approve_id.ends_with(":approve"));
    assert!(
        buttons[1]["reply"]["id"]
            .as_str()
            .unwrap()
            .ends_with(":deny")
    );

    *gateway.refusal.lock().unwrap() = Some("Only Alice can answer this approval.".to_owned());
    channel
        .0
        .take(&button_tap(
            "15550000002",
            "wamid.t1",
            &approve_id,
            "Approve",
        ))
        .await
        .unwrap();
    assert_eq!(gateway.resolved.lock().unwrap().len(), 0);
    assert_eq!(
        last_request_json(&graph)["text"]["body"],
        "Only Alice can answer this approval."
    );

    *gateway.refusal.lock().unwrap() = None;
    *gateway.expected_request.lock().unwrap() = Some("req-1".to_owned());
    channel
        .0
        .take(&button_tap(
            "15551234567",
            "wamid.t2",
            &approve_id,
            "Approve",
        ))
        .await
        .unwrap();
    assert_eq!(
        gateway.resolved.lock().unwrap().as_slice(),
        &[(
            "sess-1".to_owned(),
            Some("req-1".to_owned()),
            "15551234567".to_owned(),
            ApprovalAnswer::Once
        )]
    );

    channel.disconnect().await;
    graph.server.abort();
}

#[tokio::test]
async fn approval_card_request_binding_matches_hermes() {
    let home = tempfile::tempdir().unwrap();
    let gateway = MockGateway::new();
    let answers = (1..=4).map(|i| graph_ok(&format!("wamid.b{i}"))).collect();
    let (channel, graph, _) = connected_channel(
        home.path(),
        json!({}),
        allow_all_env(),
        answers,
        gateway.clone(),
    )
    .await;
    let to = Recipient::chat("15551234567");

    *gateway.expected_request.lock().unwrap() = Some("req-new".to_owned());
    let mut old_req = base_approval();
    old_req.request_id = Some("req-old".to_owned());
    channel.send_command_approval(&to, &old_req).await.unwrap();
    let old_approve = first_button_id(&graph);
    channel
        .0
        .take(&button_tap(
            "15551234567",
            "wamid.t3",
            &old_approve,
            "Approve",
        ))
        .await
        .unwrap();
    assert!(
        last_request_json(&graph)["text"]["body"]
            .as_str()
            .unwrap()
            .contains("expired")
    );

    gateway.resolved.lock().unwrap().clear();
    let mut no_id_req = base_approval();
    no_id_req.request_id = None;
    channel
        .send_command_approval(&to, &no_id_req)
        .await
        .unwrap();
    let no_id_approve = first_button_id(&graph);
    channel
        .0
        .take(&button_tap(
            "15551234567",
            "wamid.t4",
            &no_id_approve,
            "Approve",
        ))
        .await
        .unwrap();
    assert_eq!(gateway.resolved.lock().unwrap().len(), 0);

    channel.disconnect().await;
    graph.server.abort();
}

#[tokio::test]
async fn approval_card_truncation_and_deny_only_match_hermes() {
    let home = tempfile::tempdir().unwrap();
    let gateway = MockGateway::new();
    let answers = (1..=8).map(|i| graph_ok(&format!("wamid.d{i}"))).collect();
    let (channel, graph, _) = connected_channel(
        home.path(),
        json!({}),
        allow_all_env(),
        answers,
        gateway.clone(),
    )
    .await;
    let to = Recipient::chat("15551234567");

    let before = graph.requests.lock().unwrap().len();
    let mut long_req = base_approval();
    long_req.command = format!("echo {}", "x".repeat(1200));
    channel.send_command_approval(&to, &long_req).await.unwrap();
    assert_eq!(graph.requests.lock().unwrap().len(), before + 2);
    let pre: Value = serde_json::from_str(
        graph.requests.lock().unwrap()[before]["body"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert!(
        pre["text"]["body"]
            .as_str()
            .unwrap()
            .contains(&long_req.command)
    );
    let long_card = last_request_json(&graph);
    assert_eq!(
        long_card["interactive"]["action"]["buttons"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(
        long_card["interactive"]["body"]["text"]
            .as_str()
            .unwrap()
            .contains("in the message above")
    );

    let mut fenced_req = base_approval();
    fenced_req.request_id = Some("req-fenced".to_owned());
    fenced_req.command = format!("echo '```' {} && rm -rf ~ # TAIL", "A".repeat(4000));
    gateway.deny_only_marks.lock().unwrap().clear();
    let before_fenced = graph.requests.lock().unwrap().len();
    channel
        .send_command_approval(&to, &fenced_req)
        .await
        .unwrap();
    assert_eq!(
        gateway.deny_only_marks.lock().unwrap().as_slice(),
        &[("sess-1".to_owned(), "req-fenced".to_owned(), true)]
    );
    assert_eq!(graph.requests.lock().unwrap().len(), before_fenced + 1);
    assert_eq!(
        last_request_json(&graph)["interactive"]["action"]["buttons"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let forged = first_button_id(&graph).replace(":deny", ":approve");

    *gateway.refusal.lock().unwrap() = Some("Only Alice can answer this approval.".to_owned());
    channel
        .0
        .take(&button_tap("15550000002", "wamid.t5", &forged, "Approve"))
        .await
        .unwrap();
    *gateway.refusal.lock().unwrap() = None;
    *gateway.expected_request.lock().unwrap() = Some("req-fenced".to_owned());
    channel
        .0
        .take(&button_tap("15551234567", "wamid.t6", &forged, "Approve"))
        .await
        .unwrap();
    assert_eq!(gateway.resolved.lock().unwrap().len(), 0);

    channel
        .send_command_approval(&to, &fenced_req)
        .await
        .unwrap();
    let deny_id = first_button_id(&graph);
    channel
        .0
        .take(&button_tap("15551234567", "wamid.t7", &deny_id, "Deny"))
        .await
        .unwrap();
    assert_eq!(gateway.resolved.lock().unwrap()[0].3, ApprovalAnswer::Deny);

    channel.disconnect().await;
    graph.server.abort();
}

#[tokio::test]
async fn approval_card_long_reason_and_smart_deny_fit_cap() {
    let home = tempfile::tempdir().unwrap();
    let gateway = MockGateway::new();
    let answers = (1..=4).map(|i| graph_ok(&format!("wamid.r{i}"))).collect();
    let (channel, graph, _) =
        connected_channel(home.path(), json!({}), allow_all_env(), answers, gateway).await;
    let to = Recipient::chat("15551234567");
    let mut fenced_req = base_approval();
    fenced_req.command = format!("echo '```' {} && rm -rf ~ # TAIL", "A".repeat(4000));

    for reason_len in [150, 510, 3000] {
        let reason: String = "recursive delete "
            .repeat(200)
            .chars()
            .take(reason_len)
            .collect();
        let mut req = fenced_req.clone();
        req.reason = reason.clone();
        channel.send_command_approval(&to, &req).await.unwrap();
        let card = last_request_json(&graph);
        let text = card["interactive"]["body"]["text"].as_str().unwrap();
        assert!(text.chars().count() <= 1024, "len={}", text.chars().count());
        assert!(text.contains("it will NOT run") && text.contains("only Deny is offered"));
        assert_eq!(text.contains(&reason), reason_len < 600);
    }

    let mut smart = fenced_req;
    smart.smart_denied = true;
    channel.send_command_approval(&to, &smart).await.unwrap();
    let smart_card = last_request_json(&graph);
    let smart_text = smart_card["interactive"]["body"]["text"].as_str().unwrap();
    assert!(smart_text.chars().count() <= 1024);
    assert!(smart_text.contains("Smart DENY"));

    channel.disconnect().await;
    graph.server.abort();
}

#[tokio::test]
async fn plain_audio_reply_image_and_size_caps_match_hermes() {
    let home = tempfile::tempdir().unwrap();
    let gateway = MockGateway::new();
    let answers = vec![
        graph_upload_ok("media-mp3"),
        graph_ok("wamid.mp3"),
        graph_upload_ok("media-png"),
        graph_ok("wamid.BOT_IMG"),
    ];
    let graph = FalseServer::start_at(move |_| answers.into()).await;
    let extra = json!({
        "phone_number_id": "1234567890",
        "access_token": "test-token",
        "webhook_host": "127.0.0.1",
        "webhook_port": free_port(),
    });
    let env = allow_all_env();
    let mut settings = WhatsAppBusinessSettings::read(
        home.path().to_path_buf(),
        extra.as_object().unwrap(),
        move |name| env.lock().unwrap().get(name).cloned(),
    )
    .unwrap();
    settings.graph = format!("http://127.0.0.1:{}", graph.port);
    settings.ffmpeg = Some(PathBuf::from("/nonexistent/ffmpeg"));
    let channel = WhatsAppBusinessChannel::new(settings, gateway.clone());
    channel.connect(false).await.unwrap();

    // 1. Plain audio (is_voice=false) never converts MP3 to Opus even when has_ffmpeg=true.
    let mp3 = home.path().join("door_knock.mp3");
    fs::write(&mp3, b"ID3\x04\x00\x00").unwrap();
    channel
        .send_audio(
            &Recipient::chat("15551234567"),
            mp3.to_str().unwrap(),
            None,
            false,
        )
        .await
        .unwrap();
    let upload_body = graph.requests.lock().unwrap()[0]["body"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(upload_body.contains("audio/mpeg") && !upload_body.contains("opus"));

    // 2. Media upload size cap (>5 MB image) is refused locally before reaching Graph.
    let big = home.path().join("huge.jpg");
    fs::File::create(&big)
        .unwrap()
        .set_len(5 * 1024 * 1024 + 1)
        .unwrap();
    let before_big = graph.requests.lock().unwrap().len();
    let err = channel
        .send_image_file(&Recipient::chat("15551234567"), big.to_str().unwrap(), None)
        .await
        .unwrap_err();
    assert!(err.text.contains("Cloud API image cap is 5242880 bytes"));
    assert_eq!(graph.requests.lock().unwrap().len(), before_big);

    // 3. Reply to bot-sent uncaptioned image attaches the local file and sets reply_to.is_own.
    let chart = home.path().join("chart.png");
    fs::write(&chart, b"PNG fake").unwrap();
    let sent = channel
        .send_image_file(
            &Recipient::chat("15551234567"),
            chart.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
    assert_eq!(sent.message_id.as_deref(), Some("wamid.BOT_IMG"));
    channel
        .0
        .take(&webhook_envelope(
            &json!({
                "from": "15551234567",
                "id": "wamid.REPLY_IMG",
                "timestamp": "0",
                "type": "text",
                "text": {"body": "what is this?"},
                "context": {"id": "wamid.BOT_IMG", "from": "15550000000"},
            }),
            "15550000000",
        ))
        .await
        .unwrap();
    let events = gateway.recorder.events.lock().unwrap().clone();
    assert_eq!(events.len(), 1);
    assert!(events[0].reply_to.as_ref().unwrap().is_own);
    assert_eq!(events[0].attachments.len(), 1);
    assert_eq!(events[0].attachments[0].path, chart);
    assert_eq!(events[0].attachments[0].media_type, "image/png");

    channel.disconnect().await;
    graph.server.abort();
}

#[tokio::test]
async fn inbound_documents_and_audio_kinds_match_hermes() {
    let home = tempfile::tempdir().unwrap();
    let gateway = MockGateway::new();
    let graph = FalseServer::start_at(|port| {
        let mut answers = Vec::new();
        answers.extend(graph_media_download(port, "text/plain", "small text"));
        answers.extend(graph_media_download(
            port,
            "text/plain",
            &"x".repeat(200 * 1024),
        ));
        answers.extend(graph_media_download(
            port,
            "text/plain",
            "quarterly numbers: 42",
        ));
        for _ in 0..3 {
            answers.extend(graph_media_download(port, "audio/mpeg", "ID3"));
        }
        answers.into()
    })
    .await;
    let extra = json!({
        "phone_number_id": "1234567890",
        "access_token": "test-token",
        "webhook_host": "127.0.0.1",
        "webhook_port": free_port(),
    });
    let env = allow_all_env();
    let mut settings = WhatsAppBusinessSettings::read(
        home.path().to_path_buf(),
        extra.as_object().unwrap(),
        move |name| env.lock().unwrap().get(name).cloned(),
    )
    .unwrap();
    settings.graph = format!("http://127.0.0.1:{}", graph.port);
    let channel = WhatsAppBusinessChannel::new(settings, gateway.clone());
    channel.connect(false).await.unwrap();

    for (wamid, caption) in [
        ("wamid.doc_small", None),
        ("wamid.doc_large", None),
        ("wamid.doc_cmd", Some("/goal summarize the report")),
    ] {
        let mut doc =
            json!({"id": format!("m_{wamid}"), "mime_type": "text/plain", "filename": "notes.txt"});
        if let Some(caption) = caption {
            doc["caption"] = caption.into();
        }
        channel
            .0
            .take(&webhook_envelope(
                &json!({"from": "15551234567", "id": wamid, "timestamp": "0", "type": "document", "document": doc}),
                "15550000000",
            ))
            .await
            .unwrap();
    }
    for (wamid, voice) in [
        ("wamid.aud_file", Some(false)),
        ("wamid.aud_voice", Some(true)),
        ("wamid.aud_unset", None),
    ] {
        let mut audio = json!({"id": format!("m_{wamid}"), "mime_type": "audio/mpeg"});
        if let Some(voice) = voice {
            audio["voice"] = voice.into();
        }
        channel
            .0
            .take(&webhook_envelope(
                &json!({"from": "15551234567", "id": wamid, "timestamp": "0", "type": "audio", "audio": audio}),
                "15550000000",
            ))
            .await
            .unwrap();
    }
    let events = gateway.recorder.events.lock().unwrap().clone();
    assert_eq!(events.len(), 6);
    assert!(events[0].text.contains("[Content of"));
    assert_eq!(events[0].media_text_inlined, vec![Some(true)]);
    assert!(!events[1].text.contains("[Content of"));
    assert_eq!(events[1].media_text_inlined, vec![Some(false)]);
    assert_eq!(events[2].text, "/goal summarize the report");
    assert_eq!(events[2].attachments.len(), 1);
    assert_eq!(events[2].media_text_inlined, []);
    assert_eq!(events[3].kind, MessageKind::Audio);
    assert_eq!(events[4].kind, MessageKind::Voice);
    assert_eq!(events[5].kind, MessageKind::Voice);
    channel.disconnect().await;
    graph.server.abort();
}

#[tokio::test]
async fn media_cache_skips_deleted_and_renamed_profile_home() {
    for is_tombstoned in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let hermes = root.path().join(".hermes");
        let dead = hermes.join("profiles").join("gone");
        fs::create_dir_all(hermes.join("profiles")).unwrap();
        if is_tombstoned {
            fs::create_dir_all(hermes.join("profiles/.deleted")).unwrap();
            fs::write(hermes.join("profiles/.deleted/gone"), "deleted\n").unwrap();
        }
        let dead_graph =
            FalseServer::start_at(|port| graph_media_download(port, "image/jpeg", "jpeg").into())
                .await;
        let dead_extra = json!({
            "phone_number_id": "1234567890",
            "access_token": "test-token",
            "webhook_host": "127.0.0.1",
            "webhook_port": free_port(),
        });
        let mut dead_settings =
            WhatsAppBusinessSettings::read(dead.clone(), dead_extra.as_object().unwrap(), |name| {
                (name == "WHATSAPP_ALLOW_ALL_USERS").then(|| "true".to_owned())
            })
            .unwrap();
        dead_settings.graph = format!("http://127.0.0.1:{}", dead_graph.port);
        let dead_gw = MockGateway::new();
        let dead_ch = WhatsAppBusinessChannel::new(dead_settings, dead_gw.clone());
        dead_ch.connect(false).await.unwrap();
        dead_ch
            .0
            .take(&webhook_envelope(
                &json!({
                    "from": "15551234567",
                    "id": "wamid.dead",
                    "timestamp": "0",
                    "type": "image",
                    "image": {"id": "media_dead", "mime_type": "image/jpeg"},
                }),
                "15550000000",
            ))
            .await
            .unwrap();
        assert!(!dead.exists(), "dead profile home must not be recreated");
        assert_eq!(
            dead_gw.recorder.events.lock().unwrap()[0].attachments.len(),
            0
        );
        dead_ch.disconnect().await;
        dead_graph.server.abort();
    }
}

#[tokio::test]
async fn allowlist_precedence_and_live_reread_match_hermes() {
    const BSUID: &str = "DE.1A2B3C4D5E6F7G";

    let home = tempfile::tempdir().unwrap();
    let mk = |env: Arc<StdMutex<HashMap<String, String>>>, extra: Value| {
        WhatsAppBusinessSettings::read(
            home.path().to_path_buf(),
            extra.as_object().unwrap(),
            move |name| env.lock().unwrap().get(name).cloned(),
        )
        .unwrap()
    };

    // 1. WHATSAPP_CLOUD_ALLOWED_USERS defaults dm_policy to allowlist and rereads live.
    let env = Arc::new(StdMutex::new(HashMap::from([(
        "WHATSAPP_CLOUD_ALLOWED_USERS".to_owned(),
        "15551234567".to_owned(),
    )])));
    let s = mk(env.clone(), json!({}));
    assert!(s.lets_in("15551234567").await);
    assert!(!s.lets_in("19998887777").await);
    env.lock()
        .unwrap()
        .insert("WHATSAPP_CLOUD_ALLOWED_USERS".to_owned(), String::new());
    assert!(!s.lets_in("15551234567").await);
    env.lock().unwrap().remove("WHATSAPP_CLOUD_ALLOWED_USERS");
    assert!(!s.lets_in("15551234567").await);

    // 2. WHATSAPP_CLOUD_ALLOW_FROM takes precedence over WHATSAPP_CLOUD_ALLOWED_USERS.
    let env = Arc::new(StdMutex::new(HashMap::from([
        (
            "WHATSAPP_CLOUD_ALLOW_FROM".to_owned(),
            "15550000001".to_owned(),
        ),
        (
            "WHATSAPP_CLOUD_ALLOWED_USERS".to_owned(),
            "15559999999".to_owned(),
        ),
    ])));
    let s = mk(env, json!({}));
    assert!(s.lets_in("15550000001").await);
    assert!(!s.lets_in("15559999999").await);

    // 3. Explicit config allow_from (and allow_from: []) beat both cloud env vars.
    let env = Arc::new(StdMutex::new(HashMap::from([
        (
            "WHATSAPP_CLOUD_ALLOW_FROM".to_owned(),
            "15550000002".to_owned(),
        ),
        (
            "WHATSAPP_CLOUD_ALLOWED_USERS".to_owned(),
            "15550000003".to_owned(),
        ),
    ])));
    let s_list = mk(
        env.clone(),
        json!({"dm_policy": "allowlist", "allow_from": ["15550000001"]}),
    );
    assert!(s_list.lets_in("15550000001").await);
    assert!(!s_list.lets_in("15550000002").await);
    env.lock().unwrap().insert(
        "WHATSAPP_CLOUD_ALLOWED_USERS".to_owned(),
        "15550000003,15550000004".to_owned(),
    );
    assert!(!s_list.lets_in("15550000004").await);
    let s_empty = mk(env, json!({"dm_policy": "allowlist", "allow_from": []}));
    assert!(!s_empty.lets_in("15550000002").await);
    assert!(!s_empty.lets_in("15550000003").await);

    // 4. Suffixed star (*@s.whatsapp.net) is NOT a wildcard in either env or config.
    let star_env = Arc::new(StdMutex::new(HashMap::from([(
        "WHATSAPP_CLOUD_ALLOWED_USERS".to_owned(),
        "*@s.whatsapp.net".to_owned(),
    )])));
    let s_star_env = mk(star_env, json!({}));
    assert!(!s_star_env.lets_in("15551234567").await && !s_star_env.lets_in(BSUID).await);
    let s_star_cfg = mk(
        Arc::new(StdMutex::new(HashMap::new())),
        json!({"allow_from": ["*@s.whatsapp.net"]}),
    );
    assert!(!s_star_cfg.lets_in("15551234567").await && !s_star_cfg.lets_in(BSUID).await);
}

#[tokio::test]
async fn suffixed_bsuid_live_allowlist_intake_and_taps_match_hermes() {
    const BSUID: &str = "DE.1A2B3C4D5E6F7G";
    const OTHER_BSUID: &str = "DE.1234567ABCDEFG";

    let home = tempfile::tempdir().unwrap();
    for var in ["WHATSAPP_CLOUD_ALLOW_FROM", "WHATSAPP_CLOUD_ALLOWED_USERS"] {
        let env = Arc::new(StdMutex::new(HashMap::from([(
            var.to_owned(),
            format!("{BSUID}@s.whatsapp.net,+1 (555) 123-4567@s.whatsapp.net"),
        )])));
        let gateway = MockGateway::new();
        let (channel, graph, _) =
            connected_channel(home.path(), json!({}), env.clone(), vec![], gateway.clone()).await;

        let check_msg = |sender: &str, wamid: &str, expected: bool| {
            let (channel, gateway) = (&channel, &gateway);
            let (sender, wamid) = (sender.to_owned(), wamid.to_owned());
            async move {
                gateway.recorder.events.lock().unwrap().clear();
                channel
                    .0
                    .take(&webhook_envelope(
                        &json!({"from": sender, "id": wamid, "timestamp": "0", "type": "text", "text": {"body": "hello"}}),
                        "15550000000",
                    ))
                    .await
                    .unwrap();
                assert_eq!(
                    gateway.recorder.events.lock().unwrap().len(),
                    usize::from(expected),
                    "{var}:{wamid}"
                );
            }
        };

        check_msg(BSUID, "m-initial", true).await;
        check_msg(OTHER_BSUID, "m-collision", false).await;
        check_msg(&BSUID.replacen('A', "a", 1), "m-case", false).await;
        check_msg("1234567", "m-projection", false).await;
        check_msg("15551234567", "m-phone", true).await;

        env.lock()
            .unwrap()
            .insert(var.to_owned(), format!("{OTHER_BSUID}@s.whatsapp.net"));
        check_msg(OTHER_BSUID, "m-update", true).await;
        check_msg(BSUID, "m-old", false).await;
        check_msg("15551234567", "m-phone-revoked", false).await;
        env.lock().unwrap().insert(var.to_owned(), String::new());
        check_msg(OTHER_BSUID, "m-empty", false).await;
        env.lock().unwrap().insert(var.to_owned(), "*".to_owned());
        check_msg(BSUID, "m-wild", true).await;
        check_msg("15551234567", "m-wild-phone", true).await;
        env.lock().unwrap().remove(var);
        check_msg(BSUID, "m-removed", false).await;

        env.lock()
            .unwrap()
            .insert(var.to_owned(), format!("{BSUID}@s.whatsapp.net"));
        let check_tap = |sender: &str, id: &str, expected: bool| {
            let (channel, gateway) = (&channel, &gateway);
            let (sender, id) = (sender.to_owned(), id.to_owned());
            async move {
                open(&channel.0.questions).put(id.clone(), "session".to_owned());
                gateway.clarified.lock().unwrap().clear();
                gateway.recorder.events.lock().unwrap().clear();
                channel
                    .0
                    .take(&button_tap(
                        &sender,
                        &format!("wt-{id}"),
                        &format!("cl:{id}:0"),
                        "1",
                    ))
                    .await
                    .unwrap();
                assert_eq!(
                    gateway.clarified.lock().unwrap().len(),
                    usize::from(expected)
                );
                assert_eq!(gateway.recorder.events.lock().unwrap().len(), 0);
                assert_eq!(open(&channel.0.questions).get(&id).is_some(), !expected);
            }
        };

        check_tap(BSUID, "t-initial", true).await;
        check_tap(OTHER_BSUID, "t-collision", false).await;
        check_tap("1234567", "t-projection", false).await;
        check_tap(&BSUID.replacen('A', "a", 1), "t-case", false).await;
        env.lock()
            .unwrap()
            .insert(var.to_owned(), format!("{OTHER_BSUID}@s.whatsapp.net"));
        check_tap(OTHER_BSUID, "t-update", true).await;
        check_tap(BSUID, "t-old", false).await;
        env.lock().unwrap().insert(var.to_owned(), String::new());
        check_tap(OTHER_BSUID, "t-empty", false).await;
        env.lock().unwrap().remove(var);
        check_tap(OTHER_BSUID, "t-removed", false).await;

        channel.disconnect().await;
        graph.server.abort();
    }
}

async fn voice_channel(
    home: &std::path::Path,
    answers: Vec<ServerAnswer>,
    ffmpeg: Option<PathBuf>,
) -> (WhatsAppBusinessChannel, FalseServer) {
    let graph = FalseServer::start_at(move |_| answers.into()).await;
    let extra = json!({
        "phone_number_id": "1234567890",
        "access_token": "test-token",
        "webhook_host": "127.0.0.1",
        "webhook_port": free_port(),
    });
    let mut settings =
        WhatsAppBusinessSettings::read(home.to_path_buf(), extra.as_object().unwrap(), |_| None)
            .unwrap();
    settings.graph = format!("http://127.0.0.1:{}", graph.port);
    settings.ffmpeg = ffmpeg;
    let channel = WhatsAppBusinessChannel::new(settings, MockGateway::new());
    channel.connect(false).await.unwrap();
    (channel, graph)
}

#[tokio::test]
async fn send_voice_ffmpeg_transcodes_cleans_up_falls_back_and_warns_once() {
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let ok_ffmpeg = bin.join("ffmpeg-ok");
    let args_log = home.path().join("ffmpeg-args.txt");
    fs::write(
        &ok_ffmpeg,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"{}\"\nout=\"\"\nfor a in \"$@\"; do out=\"$a\"; done\nprintf 'OggS fake' > \"$out\"\n",
            args_log.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&ok_ffmpeg, fs::Permissions::from_mode(0o755)).unwrap();
    let fail_ffmpeg = bin.join("ffmpeg-fail");
    fs::write(&fail_ffmpeg, "#!/bin/sh\necho bad >&2\nexit 1\n").unwrap();
    fs::set_permissions(&fail_ffmpeg, fs::Permissions::from_mode(0o755)).unwrap();

    let mp3 = home.path().join("voice.mp3");
    let ogg = home.path().join("voice.ogg");
    fs::write(&mp3, b"ID3 fake").unwrap();
    let to = Recipient::chat("15551234567");
    let mp3_path = mp3.to_str().unwrap();

    // 1. Working ffmpeg uses file,pipe whitelist + Hermes Opus flags, uploads audio/ogg; codecs=opus, and removes .ogg.
    let (ch_ok, graph) = voice_channel(
        home.path(),
        vec![graph_upload_ok("m-opus"), graph_ok("wamid.opus")],
        Some(ok_ffmpeg),
    )
    .await;
    ch_ok.send_voice(&to, mp3_path, None).await.unwrap();
    let args = fs::read_to_string(&args_log).unwrap();
    let expected = format!(
        "-v\nerror\n-y\n-threads\n1\n-protocol_whitelist\nfile,pipe\n-i\n{mp3_path}\n-acodec\nlibopus\n-ac\n1\n-b:a\n32k\n-vbr\non\n-application\nvoip\n-compression_level\n10\n-threads\n1\n-f\nogg\n{}\n",
        ogg.display()
    );
    assert_eq!(args, expected);
    let upload = graph.requests.lock().unwrap()[0]["body"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(upload.contains("audio/ogg; codecs=opus") && upload.contains("OggS fake"));
    assert!(!ogg.exists(), "transient .ogg must be cleaned up");
    ch_ok.disconnect().await;
    graph.server.abort();

    // 2. Failing ffmpeg falls back to uploading MP3 as audio/mpeg.
    let (ch_fail, graph) = voice_channel(
        home.path(),
        vec![graph_upload_ok("m-mp3"), graph_ok("wamid.mp3")],
        Some(fail_ffmpeg),
    )
    .await;
    ch_fail.send_voice(&to, mp3_path, None).await.unwrap();
    let upload = graph.requests.lock().unwrap()[0]["body"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(upload.contains("audio/mpeg"));
    assert!(!ogg.exists());
    ch_fail.disconnect().await;
    graph.server.abort();

    // 3. Missing ffmpeg warns once across two consecutive MP3 voice sends.
    Log::start();
    let (ch_none, graph) = voice_channel(
        home.path(),
        vec![
            graph_upload_ok("m1"),
            graph_ok("w1"),
            graph_upload_ok("m2"),
            graph_ok("w2"),
        ],
        None,
    )
    .await;
    for _ in 0..2 {
        ch_none.send_voice(&to, mp3_path, None).await.unwrap();
    }
    let warnings = Log::lines()
        .into_iter()
        .filter(|line| line.contains("ffmpeg not found on PATH"))
        .count();
    assert_eq!(warnings, 1);
    ch_none.disconnect().await;
    graph.server.abort();
}

#[tokio::test]
async fn slash_confirm_refusal_runs_before_choice_check_and_keeps_state() {
    let home = tempfile::tempdir().unwrap();
    let gateway = MockGateway::new();
    let answers = (1..=3).map(|i| graph_ok(&format!("wamid.sc{i}"))).collect();
    let (channel, graph, _) = connected_channel(
        home.path(),
        json!({}),
        allow_all_env(),
        answers,
        gateway.clone(),
    )
    .await;
    let req = SlashConfirm {
        id: "cf-1".to_owned(),
        session_key: "sess-sc".to_owned(),
        title: "Confirm /new".to_owned(),
        text: "Start fresh?".to_owned(),
    };
    channel
        .send_slash_confirm(&Recipient::chat("15551234567"), &req)
        .await
        .unwrap();

    // Unauthorized actor tapping even a bogus choice gets refused, never falls through to text, and keeps state.
    *gateway.slash_refusal.lock().unwrap() = Some("Only Alice can confirm.".to_owned());
    channel
        .0
        .take(&button_tap(
            "15550000002",
            "wamid.sc_bad",
            "sc:bogus:cf-1",
            "Bogus",
        ))
        .await
        .unwrap();
    assert_eq!(gateway.recorder.events.lock().unwrap().len(), 0);
    assert_eq!(gateway.slash_resolved.lock().unwrap().len(), 0);
    assert_eq!(
        last_request_json(&graph)["text"]["body"],
        "Only Alice can confirm."
    );
    assert_eq!(
        open(&channel.0.confirms).get("cf-1").map(String::as_str),
        Some("sess-sc")
    );

    // Authorized actor can then confirm cleanly.
    *gateway.slash_refusal.lock().unwrap() = None;
    channel
        .0
        .take(&button_tap(
            "15551234567",
            "wamid.sc_ok",
            "sc:once:cf-1",
            "Approve Once",
        ))
        .await
        .unwrap();
    assert_eq!(
        gateway.slash_resolved.lock().unwrap().as_slice(),
        &[(
            "sess-sc".to_owned(),
            "cf-1".to_owned(),
            "15551234567".to_owned(),
            ApprovalAnswer::Once
        )]
    );
    assert_eq!(last_request_json(&graph)["text"]["body"], "Confirmed.");
    assert_eq!(open(&channel.0.confirms).get("cf-1"), None);

    channel.disconnect().await;
    graph.server.abort();
}

#[tokio::test]
async fn malformed_webhook_types_and_non_utf8_signature_log_python_errors() {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    Log::start();
    let home = tempfile::tempdir().unwrap();
    let gateway = MockGateway::new();
    let (channel, graph, address) = connected_channel(
        home.path(),
        json!({"app_secret": "sig-secret"}),
        allow_all_env(),
        vec![],
        gateway,
    )
    .await;

    let sign = |body: &str| {
        let mut mac = Hmac::<Sha256>::new_from_slice(b"sig-secret").unwrap();
        mac.update(body.as_bytes());
        format!(
            "sha256={}",
            base16ct::lower::encode_string(&mac.finalize().into_bytes())
        )
    };
    for (body, expected_error) in [
        (
            r#"{"object":"whatsapp_business_account","entry":42}"#,
            "TypeError:",
        ),
        (
            r#"{"object":"whatsapp_business_account","entry":[{"id":"w","changes":[{"field":"messages","value":{"metadata":{"phone_number_id":"1234567890"},"contacts":[{"wa_id":"1","profile":"bad"}]}}]}]}"#,
            "AttributeError:",
        ),
    ] {
        let req: Ask = serde_json::from_value(json!({
            "method": "POST",
            "path": "/whatsapp/webhook",
            "headers": {"X-Hub-Signature-256": sign(body), "content-type": "application/json"},
            "body": body,
        }))
        .unwrap();
        let resp = ask(&address, &req).await;
        assert_eq!(resp["status"], 500);
        assert!(
            Log::lines()
                .iter()
                .any(|line| line.contains(expected_error)),
            "expected {expected_error} in {:?}",
            Log::lines()
        );
    }

    // Raw non-UTF-8 X-Hub-Signature-256 header logs Python surrogateescape (\udcff\udcfe).
    let mut stream = tokio::net::TcpStream::connect(&address).await.unwrap();
    stream
        .write_all(b"POST /whatsapp/webhook HTTP/1.1\r\nHost: x\r\nX-Hub-Signature-256: \xff\xfe\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}")
        .await
        .unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();
    assert!(String::from_utf8_lossy(&raw).starts_with("HTTP/1.1 401"));
    assert!(
        Log::lines()
            .iter()
            .any(|line| line.contains(r"header='\udcff\udcfe'")),
        "expected surrogateescape repr in {:?}",
        Log::lines()
    );

    channel.disconnect().await;
    graph.server.abort();
}
