//! A loopback Telegram API. It decodes what actually reached the socket, in
//! the same representation as the pinned python-telegram-bot `BaseRequest`.

use std::{
    collections::VecDeque,
    fmt::Write as _,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::{Value, json};
use tokio::time::sleep;

use super::setting;
use crate::{FileCache, Gateway, TelegramChannel, TelegramSettings, listener::Listener};

#[derive(Default)]
pub(super) struct Script {
    pub calls: Vec<Value>,
    pub failures: VecDeque<Value>,
    pub fail_inline: bool,
    pub updates: VecDeque<Vec<Value>>,
    pub files: VecDeque<Vec<u8>>,
    pub file_gate: Option<Arc<tokio::sync::Notify>>,
    pub file_errors: VecDeque<Value>,
    /// The next change of a message gets its answer after this.
    pub edit_gate: Option<Arc<tokio::sync::Notify>>,
    pub polls: usize,
    /// The answers to the requests for messages: messages, the status of an error, or null for no answer.
    outage: Option<VecDeque<Value>>,
    sent: i64,
    topics: i64,
    pub description: String,
    pub username: Option<String>,
}

pub(super) struct Peer {
    pub listener: Listener,
    pub state: Arc<Mutex<Script>>,
    pub home: tempfile::TempDir,
}

impl Peer {
    pub async fn new(input: &Value) -> Self {
        let script = Script {
            description: input["description"].as_str().unwrap_or_default().to_owned(),
            failures: input["errors"]
                .as_array()
                .into_iter()
                .flatten()
                .cloned()
                .collect(),
            outage: input["polls"].as_array().cloned().map(VecDeque::from),
            ..Script::default()
        };
        let state = Arc::new(Mutex::new(script));
        let router = Router::new()
            .route("/file/{*name}", get(file))
            .route("/{*operation}", post(receive))
            .with_state(Arc::clone(&state));
        let listener = Listener::open(router, "127.0.0.1", "0").await.unwrap();
        Self {
            listener,
            state,
            home: tempfile::tempdir().unwrap(),
        }
    }

    pub fn channel(&self, input: &Value, gateway: Arc<dyn Gateway>) -> TelegramChannel {
        self.channel_at(input, gateway, self.listener.base_url())
    }

    pub fn channel_at(
        &self,
        input: &Value,
        gateway: Arc<dyn Gateway>,
        base: &str,
    ) -> TelegramChannel {
        let mut options = TelegramSettings::read(
            |key| match key {
                "HERMES_TELEGRAM_DISABLE_FALLBACK_IPS" => Some("true".to_owned()),
                "HERMES_GATEWAY_LOCK_DIR" => Some(self.home.path().to_str().unwrap().to_owned()),
                "TELEGRAM_BOT_TOKEN" => Some(
                    input["config"]["token"]
                        .as_str()
                        .unwrap_or("123456:made-up")
                        .to_owned(),
                ),
                "TELEGRAM_REPLY_TO_MODE" => setting(&input["config"]["reply_to_mode"]),
                _ => setting(&input["env"][key]),
            },
            |key| match key {
                "base_url" => Some(Value::from(base)),
                "typing_indicator" => input["config"].get(key).cloned(),
                _ => input["extra"].get(key).cloned(),
            },
        );
        if input["owned"] == true {
            let home = self.home.path().to_owned();
            options.set_profile_loader(move || {
                #[derive(serde::Deserialize, Default)]
                struct Config {
                    #[serde(default)]
                    telegram: Value,
                    #[serde(default)]
                    platforms: std::collections::HashMap<String, PlatformConfig>,
                }
                #[derive(serde::Deserialize)]
                struct PlatformConfig {
                    home_channel: Option<std::collections::HashMap<String, String>>,
                }
                let mut profile = Config::default();
                for file in ["config.yaml", "managed.yaml"] {
                    let path = home.join(file);
                    if !path.try_exists()? {
                        continue;
                    }
                    let layer = ferrmes_yaml::safe_load(&std::fs::read_to_string(path)?)
                        .map_err(std::io::Error::other)?;
                    let layer: Config = serde_json::from_value(layer.to_json())?;
                    if layer.platforms.values().any(|p| {
                        p.home_channel
                            .as_ref()
                            .is_some_and(|c| !c.contains_key("chat_id"))
                    }) {
                        return Err(std::io::Error::other("missing chat_id"));
                    }
                    if !layer.telegram.is_null() {
                        profile.telegram = layer.telegram;
                    }
                }
                let users = profile.telegram["allow_from"].as_array().map(|ids| {
                    ids.iter()
                        .map(Value::to_string)
                        .collect::<Vec<_>>()
                        .join(",")
                });
                Ok(Some(TelegramSettings::read(
                    |key| {
                        if key == "TELEGRAM_ALLOWED_USERS" {
                            users.clone()
                        } else {
                            None
                        }
                    },
                    |key| profile.telegram.get(key).cloned(),
                )))
            });
        }
        if let Some(name) = input["env"]["HERMES_PROFILE"].as_str() {
            options.set_profile_name(name);
        }
        TelegramChannel::new(
            options,
            gateway,
            FileCache::new(self.home.path().to_owned(), None, None).with_url_policy(
                crate::UrlPolicy::read(&Value::Null, &Value::Null, input["allow_private"].as_str()),
            ),
        )
    }

    pub fn take(&self) -> Vec<Value> {
        std::mem::take(&mut self.state.lock().unwrap().calls)
    }

    pub async fn close(self) {
        self.listener.close().await;
    }
}

fn decode(headers: &HeaderMap, body: &str) -> (Value, Value) {
    let mut fields = json!({});
    let mut files = json!({});
    let boundary = headers
        .get("content-type")
        .and_then(|header| header.to_str().ok())
        .and_then(|text| text.strip_prefix("multipart/form-data; boundary="));
    if let Some(boundary) = boundary {
        for part in body.split(&format!("--{boundary}")).skip(1) {
            if part == "--\r\n" {
                break;
            }
            let (info, bytes) = part
                .strip_prefix("\r\n")
                .unwrap()
                .strip_suffix("\r\n")
                .unwrap()
                .split_once("\r\n\r\n")
                .unwrap();
            let key = info
                .split_once("name=\"")
                .unwrap()
                .1
                .split_once('"')
                .unwrap()
                .0;
            if let Some((_, name)) = info.split_once("filename=\"") {
                let filename = name.split_once('"').unwrap().0;
                let mime = info.split_once("Content-Type: ").unwrap().1;
                let mut hex = String::new();
                for byte in bytes.as_bytes() {
                    write!(&mut hex, "{byte:02x}").unwrap();
                }
                files[key] = json!([filename, mime, hex]);
            } else {
                fields[key] = json!(bytes);
            }
        }
    } else {
        for (key, value) in form_urlencoded::parse(body.as_bytes()) {
            fields[key.as_ref()] = json!(value);
        }
    }
    (fields, files)
}

async fn file(State(state): State<Arc<Mutex<Script>>>) -> Response {
    let (bytes, gate) = {
        let mut state = state.lock().unwrap();
        (state.files.pop_front(), state.file_gate.take())
    };
    if let Some(gate) = gate {
        gate.notified().await;
    }
    bytes.map_or_else(
        || StatusCode::NOT_FOUND.into_response(),
        IntoResponse::into_response,
    )
}

async fn receive(
    State(state): State<Arc<Mutex<Script>>>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let method = uri.path().rsplit('/').next().unwrap();
    let (fields, files) = decode(&headers, std::str::from_utf8(&body).unwrap());
    let answer = {
        let mut state = state.lock().unwrap();
        if method == "getUpdates" {
            state.outage_answer(&fields)
        } else {
            None
        }
    };
    if let Some(answer) = answer {
        if answer.is_null() {
            std::future::pending::<()>().await;
        }
        let Some(code) = answer.as_u64() else {
            return axum::Json(json!({"ok": true, "result": answer})).into_response();
        };
        let error = json!({"ok": false, "error_code": code, "description": "outage"});
        let status = StatusCode::from_u16(code.try_into().unwrap()).unwrap();
        return (status, axum::Json(error)).into_response();
    }
    let (next, gate) = {
        let mut state = state.lock().unwrap();
        let is_edit = method == "editMessageText";
        let gate = is_edit.then(|| state.edit_gate.take()).flatten();
        let next = if method == "getUpdates" && fields["timeout"] != "0" {
            state.polls += 1;
            if state.polls > 1 && state.updates.is_empty() {
                None
            } else {
                Some(state.response(method, &fields, &files))
            }
        } else {
            Some(state.response(method, &fields, &files))
        };
        (next, gate)
    };
    if let Some(gate) = gate {
        gate.notified().await;
    }
    if let Some(response) = next {
        return response;
    }
    // Empty long polls stay pending until the adapter disconnects.
    sleep(Duration::from_millis(100)).await;
    axum::Json(json!({"ok":true,"result":[]})).into_response()
}

impl Script {
    fn outage_answer(&mut self, fields: &Value) -> Option<Value> {
        let answer = self.outage.as_mut()?.pop_front().unwrap_or_default();
        self.polls += 1;
        self.calls
            .push(json!(["getUpdates", fields["timeout"], fields["offset"]]));
        Some(if answer.is_null() && fields["timeout"] == "0" {
            json!([])
        } else {
            answer
        })
    }

    fn response(&mut self, method: &str, fields: &Value, files: &Value) -> Response {
        self.calls.push(json!([method, fields, files]));
        if method == "answerInlineQuery" && self.fail_inline {
            return StatusCode::BAD_GATEWAY.into_response();
        }
        let error = if method == "getFile" && !self.file_errors.is_empty() {
            self.file_errors.pop_front()
        } else {
            self.failures.pop_front()
        };
        if let Some(error) = error.filter(|value| !value.is_null()) {
            let code = error[0].as_u64().unwrap();
            let mut response = json!({"ok":false,"description":error[1],"error_code":code});
            if !error[2].is_null() {
                response["parameters"] = json!({"retry_after":error[2]});
            }
            return (
                StatusCode::from_u16(code.try_into().unwrap()).unwrap(),
                axum::Json(response),
            )
                .into_response();
        }
        let chat = json!({"id":-12,"type":"supergroup","title":"Sample","username":"ExampleRoom","is_forum":true});
        let result = match method {
            "getMe" => {
                json!({"id":123_456,"is_bot":true,"first_name":"Example","username":self.username.as_deref().unwrap_or("ExampleBot")})
            }
            "getUpdates" => json!(self.updates.pop_front().unwrap_or_default()),
            "getMyShortDescription" => json!({"short_description":self.description}),
            "setMyShortDescription" => {
                self.description = fields["short_description"].as_str().unwrap().to_owned();
                json!(true)
            }
            "createForumTopic" => {
                self.topics += 1;
                json!({"message_thread_id":400+self.topics,"name":fields["name"],"icon_color":7_322_096})
            }
            "getChat" => chat,
            "getFile" => {
                json!({"file_id":fields["file_id"],"file_unique_id":"ABC","file_path":"documents/demo.txt"})
            }
            "sendMessageDraft"
            | "sendRichMessageDraft"
            | "sendChatAction"
            | "editForumTopic"
            | "editMessageReplyMarkup" => json!(true),
            "sendMediaGroup" => json!([{"message_id":101},{"message_id":102}]),
            name if name.starts_with("send") || name.starts_with("edit") => {
                self.sent += 1;
                let id = fields["message_id"]
                    .as_str()
                    .map_or(self.sent + 210, |s| s.parse().unwrap());
                let chat = if fields["chat_id"] == "42" {
                    json!({"id":42,"type":"private","first_name":"Ada"})
                } else {
                    chat
                };
                json!({"message_id":id,"chat":chat,"date":1_700_000_000,"text":fields["text"]})
            }
            _ => json!(true),
        };
        axum::Json(json!({"ok":true,"result":result})).into_response()
    }
}
