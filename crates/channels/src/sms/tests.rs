//! The same steps on Hermes and on this channel must give the same answers, requests, events and log lines.
//!
//! `test-kit/channel_oracle.py` does the steps of `hermes/sms_scenarios.json` on Hermes v1.0.8. This test does them here,
//! with a false Twilio server too.

use std::{
    collections::{HashMap, VecDeque},
    fs, mem,
    net::TcpListener as StdListener,
    str,
    sync::Mutex as StdMutex,
    thread,
    time::Duration,
};

use pretty_assertions::assert_eq;
use reqwest::StatusCode;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use tokio::{io::AsyncWriteExt as _, runtime, time::sleep};

use super::*;
use crate::{
    Image, MessageEvent, Proxies, Question, RawMessage, SlashConfirm, send_with_retry,
    testing::{
        Log, Recorder,
        http::{Ask, FalseServer, ServerAnswer, ask, connect_webhook, short, shown_result},
        port::free_port,
        read_json,
    },
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scenario {
    name: String,
    env: HashMap<String, String>,
    #[serde(default)]
    config: Value,
    #[serde(default)]
    extra: Extra,
    /// The files in the home of the user.
    #[serde(default)]
    files: HashMap<String, String>,
    #[serde(default)]
    port_is_taken: bool,
    #[serde(default)]
    twilio_is_down: bool,
    twilio_url: Option<String>,
    seconds: Option<f64>,
    #[serde(default)]
    twilio: VecDeque<ServerAnswer>,
    steps: Vec<Step>,
}

#[derive(Default, Deserialize)]
struct Extra {
    #[serde(default)]
    bot_users: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Step {
    Connect {},
    Disconnect {},
    Ask(Ask),
    AskHalf(String),
    Send {
        chat_id: String,
        content: String,
    },
    SendWithRetry {
        chat_id: String,
        content: String,
    },
    /// The channel disconnects while Twilio has this request and says nothing.
    SendAndDisconnect {
        chat_id: String,
        content: String,
        request: usize,
    },
    EditMessage {
        chat_id: String,
        message_id: String,
        content: String,
    },
    DeleteMessage {
        chat_id: String,
        message_id: String,
    },
    SendTyping(String),
    ChatInfo(String),
    SupportsExecApprovalButtons {},
    SendSlashConfirm {
        chat_id: String,
        title: String,
        message: String,
        session_key: String,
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
    SendVoice {
        chat_id: String,
        audio_path: String,
        caption: Option<String>,
    },
    SendVideo {
        chat_id: String,
        video_path: String,
        caption: Option<String>,
    },
    SendImageFile {
        chat_id: String,
        image_path: String,
        caption: Option<String>,
    },
    SendDocument {
        chat_id: String,
        file_path: String,
        file_name: Option<String>,
        caption: Option<String>,
    },
    SendMultipleImages {
        chat_id: String,
        images: Vec<(String, String)>,
    },
    SendClarify {
        chat_id: String,
        question: String,
        choices: Option<Vec<String>>,
        #[serde(default)]
        multi_select: bool,
    },
}

/// What a scenario did.
#[derive(Debug, Default, Deserialize, PartialEq)]
struct Outcome {
    name: String,
    steps: Vec<Value>,
    events: Vec<Value>,
    requests: Vec<Value>,
    log: Vec<String>,
}

async fn send_and_disconnect(
    channel: &SmsChannel,
    to: &Recipient,
    text: &str,
    twilio: &FalseServer,
    request: usize,
) -> SendResult {
    let disconnect = async {
        while twilio.requests.lock().unwrap().len() < request {
            sleep(Duration::from_millis(1)).await;
        }
        channel.disconnect().await;
    };
    tokio::time::timeout(Duration::from_secs(5), async {
        tokio::join!(channel.send(to, text), disconnect).0
    })
    .await
    .unwrap()
}

fn shown_event(event: &MessageEvent) -> Value {
    let source = &event.source;
    let RawMessage::Form(raw) = &event.raw else {
        panic!("SMS events must carry the original form")
    };
    let raw: Map<_, _> = raw
        .iter()
        .map(|(name, values)| {
            (
                name.clone(),
                values.iter().map(|value| short(value)).collect(),
            )
        })
        .collect();
    let mut shown = json!({
        "text": short(&event.text),
        "kind": event.kind.as_str(),
        "message_id": event.message_id,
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
    });
    if let Some(id) = &source.message_id {
        shown["source"]["message_id"] = json!(id);
    }
    assert!(event.attachments.is_empty() && event.reply_to.is_none());
    shown
}

impl Scenario {
    async fn run(mut self) -> Outcome {
        Log::start();
        let twilio = FalseServer::start(std::mem::take(&mut self.twilio)).await;
        let (port, closed) = (free_port(), free_port());
        let ports = [
            ("$PORT", port),
            ("$TWILIO", twilio.port),
            ("$CLOSED", closed),
        ];
        let home = tempfile::tempdir().unwrap();
        for (name, text) in &self.files {
            fs::write(home.path().join(name), text).unwrap();
        }
        let home = home.path().to_str().unwrap();
        let filled = |text: &str| {
            let text = text.replace("$HOME", home);
            ports.iter().fold(text, |text, (name, port)| {
                text.replace(name, &port.to_string())
            })
        };
        // The digits of a port can stand in a phone number too.
        let hide = |text: String, name: &str, port: u16| {
            let port = port.to_string();
            let mut shown = String::new();
            let mut rest = text.as_str();
            while let Some((before, after)) = rest.split_once(&port) {
                let is_whole = !before.ends_with(|ch: char| ch.is_ascii_digit())
                    && !after.starts_with(|ch: char| ch.is_ascii_digit());
                shown += before;
                shown += if is_whole { name } else { &port };
                rest = after;
            }
            shown + rest
        };
        let hidden = |text: String| {
            ports
                .iter()
                .fold(text.replace(home, "$HOME"), |text, (name, port)| {
                    hide(text, name, *port)
                })
        };
        let taken = self
            .port_is_taken
            .then(|| StdListener::bind(("127.0.0.1", port)).unwrap());

        let variables: HashMap<_, _> = self
            .env
            .iter()
            .map(|(name, value)| (name.clone(), filled(value)))
            .chain([("HOME".to_owned(), home.to_owned())])
            .collect();
        let recorder = Arc::new(Recorder::new(
            &self.config,
            Proxies::from_variables(variables.clone()),
        ));
        let mut outcome = Outcome {
            name: self.name.clone(),
            ..Outcome::default()
        };
        match SmsSettings::read(|name| variables.get(name).cloned(), &self.extra.bot_users) {
            Ok(settings) => {
                let mut channel = SmsChannel::new(settings, recorder.clone());
                let address = if self.twilio_is_down {
                    "$CLOSED"
                } else {
                    "$TWILIO"
                };
                let usual = format!("http://127.0.0.1:{address}/2010-04-01/Accounts");
                channel.twilio.accounts_url = filled(self.twilio_url.as_deref().unwrap_or(&usual));
                if let Some(seconds) = self.seconds {
                    channel.twilio.timeout = Duration::from_secs_f64(seconds);
                }
                let mut address = String::new();
                for step in &self.steps {
                    outcome
                        .steps
                        .push(step.run(&channel, &recorder, &twilio, &mut address).await);
                }
            }
            Err(error) => outcome.steps.push(json!({"raised": error.to_string()})),
        }
        drop(taken);
        twilio.server.abort();
        outcome.events = recorder
            .events
            .lock()
            .unwrap()
            .iter()
            .map(shown_event)
            .collect();
        outcome.requests = twilio.requests.lock().unwrap().clone();
        outcome.log = Log::lines();
        outcome.shown(hidden)
    }
}

impl Outcome {
    /// Changes each text.
    fn shown(self, change: impl Fn(String) -> String) -> Self {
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
        let walk = |values: Vec<Value>| {
            values
                .into_iter()
                .map(|value| walk(value, &change))
                .collect()
        };
        Self {
            name: self.name,
            steps: walk(self.steps),
            events: walk(self.events),
            requests: walk(self.requests),
            log: self.log.into_iter().map(&change).collect(),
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
        channel: &SmsChannel,
        recorder: &Recorder,
        twilio: &FalseServer,
        address: &mut String,
    ) -> Value {
        let to = |chat_id: &str| Recipient::chat(chat_id);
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
            Self::Disconnect {} => {
                channel.disconnect().await;
                return Value::Null;
            }
            Self::Ask(request) => return ask(address, request).await,
            Self::AskHalf(request) => {
                let mut stream = connect_webhook(address).await;
                stream.write_all(request.as_bytes()).await.unwrap();
                drop(stream);
                sleep(Duration::from_millis(100)).await;
                return Value::Null;
            }
            Self::DeleteMessage {
                chat_id,
                message_id,
            } => {
                return channel.delete_message(chat_id, message_id).await.into();
            }
            Self::SendTyping(chat_id) => {
                channel.send_typing(&to(chat_id)).await;
                channel.stop_typing(&to(chat_id)).await;
                return Value::Null;
            }
            Self::ChatInfo(chat_id) => {
                let info = channel.chat_info(chat_id).await;
                return json!({"name": info.name, "type": info.kind.as_str()});
            }
            Self::SupportsExecApprovalButtons {} => return channel.has_approval_buttons().into(),
            Self::Send { chat_id, content } => channel.send(&to(chat_id), content).await,
            Self::SendWithRetry { chat_id, content } => {
                send_with_retry(channel, &to(chat_id), content).await
            }
            Self::SendAndDisconnect {
                chat_id,
                content,
                request,
            } => send_and_disconnect(channel, &to(chat_id), content, twilio, *request).await,
            Self::EditMessage {
                chat_id,
                message_id,
                content,
            } => {
                channel
                    .edit_message(&to(chat_id), message_id, content, true)
                    .await
            }
            Self::SendSlashConfirm {
                chat_id,
                title,
                message,
                session_key,
                confirm_id,
            } => {
                let request = SlashConfirm {
                    id: confirm_id.clone(),
                    session_key: session_key.clone(),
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
            Self::SendVoice {
                chat_id,
                audio_path,
                caption,
            } => {
                channel
                    .send_voice(&to(chat_id), audio_path, caption.as_deref())
                    .await
            }
            Self::SendVideo {
                chat_id,
                video_path,
                caption,
            } => {
                channel
                    .send_video(&to(chat_id), video_path, caption.as_deref())
                    .await
            }
            Self::SendImageFile {
                chat_id,
                image_path,
                caption,
            } => {
                channel
                    .send_image_file(&to(chat_id), image_path, caption.as_deref())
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
                        file_path,
                        file_name.as_deref(),
                        caption.as_deref(),
                    )
                    .await
            }
            Self::SendMultipleImages { chat_id, images } => {
                let images: Vec<_> = images
                    .iter()
                    .map(|(url, caption)| Image {
                        url: url.clone(),
                        caption: caption.clone(),
                    })
                    .collect();
                channel
                    .send_images(&to(chat_id), &images, Duration::ZERO)
                    .await
            }
            Self::SendClarify {
                chat_id,
                question,
                choices,
                multi_select,
            } => {
                let question = Question {
                    id: "id".to_owned(),
                    session_key: "key".to_owned(),
                    text: question.clone(),
                    choices: choices.clone().unwrap_or_default(),
                    takes_many: *multi_select,
                };
                let mut shown = shown_result(channel.send_question(&to(chat_id), &question).await);
                let awaited = mem::take(&mut *recorder.awaited.lock().unwrap());
                let awaits_text = if question.choices.is_empty() {
                    // The gateway knows by itself that a text is the answer.
                    awaited.is_empty()
                } else {
                    awaited == [question.id]
                };
                shown["awaits_text"] = awaits_text.into();
                return shown;
            }
        };
        shown_result(sent)
    }
}

/// Changes the answer of Hermes where ferrmes gives another one.
fn expected(mut answer: Outcome) -> Outcome {
    // The type of an id is always a text in Rust.
    for step in &mut answer.steps {
        if let Some(id) = step.get("message_id").and_then(Value::as_i64) {
            step["message_id"] = id.to_string().into();
        }
    }
    // The library of Rust answers a request that is not HTTP, and writes no line about it.
    answer
        .log
        .retain(|line| !line.contains("BadHttpMethod") && !line.contains("\"UNKNOWN / HTTP/1.0\""));
    answer
}

#[test]
fn the_channel_does_what_hermes_does() {
    let scenarios: Vec<Scenario> = read_json("sms_scenarios.json");
    let answers: Vec<Outcome> = read_json("sms_answers.json");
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
                    assert_eq!(runtime.block_on(scenario.run()), expected(answer));
                }
            });
        }
    });
}

/// Twilio brings a message again when it gets no answer in time. After a reconnect, Hermes still knows it
/// (`carry_inbound_dedup`).
#[tokio::test]
async fn a_new_channel_knows_what_the_old_one_took() {
    let port = free_port();
    let variables = HashMap::from([
        ("TWILIO_PHONE_NUMBER", "+15550100".to_owned()),
        ("SMS_WEBHOOK_PORT", port.to_string()),
        ("SMS_INSECURE_NO_SIGNATURE", "true".to_owned()),
    ]);
    let recorder = Arc::new(Recorder::new(&Value::Null, Proxies::default()));
    let channel = || {
        let settings = SmsSettings::read(|name| variables.get(name).cloned(), &Value::Null);
        SmsChannel::new(settings.unwrap(), recorder.clone())
    };
    let bring = async |id: &str| {
        let form = format!("From=%2B15550111&To=%2B15550100&Body={id}&MessageSid={id}");
        let url = format!("http://127.0.0.1:{port}/webhooks/twilio");
        let request = reqwest::Client::new().post(url).body(form);
        let answer = request.send().await.unwrap();
        assert_eq!(answer.status(), StatusCode::OK);
    };

    let old = channel();
    old.connect(false).await.unwrap();
    bring("SM1").await;
    old.disconnect().await;
    let new = channel();
    new.adopt_held_inbound(&old);
    new.connect(true).await.unwrap();
    bring("SM1").await;
    bring("SM2").await;
    new.disconnect().await;

    let events = recorder.events.lock().unwrap();
    let texts: Vec<_> = events.iter().map(|event| event.text.as_str()).collect();
    assert_eq!(texts, ["SM1", "SM2"]);
}
