//! The same steps on Hermes and on this channel must give the same answers, requests, events and log lines.
//!
//! `test-kit/channel_oracle.py` does the steps of `hermes/whatsapp_business_scenarios.json` on Hermes v1.0.8. This test
//! does them here, with a false Graph API too.

use std::{
    collections::{HashMap, VecDeque},
    fs,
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
    ApprovalAnswer, ChannelSettings, MessageEvent, Proxies, RawMessage,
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
    taps: StdMutex<Vec<Value>>,
}

impl Taps {
    fn answer(&self, name: &str) -> &Value {
        &self.answers[name]
    }

    fn note(&self, tap: Value) {
        self.taps.lock().unwrap().push(tap);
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
            taps: StdMutex::default(),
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
                settings.has_ffmpeg = false;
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
        outcome.taps = gateway.taps.lock().unwrap().clone();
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
