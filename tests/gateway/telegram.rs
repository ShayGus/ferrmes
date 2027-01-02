//! Runs the program with a stand-in for the Bot API of Telegram and one for the model server.
//!
//! The rules are those of the Telegram gateway of Hermes v1.0.8: `gateway/run_inbound.py`, `gateway/run_busy.py`,
//! `gateway/slash_commands.py` and `plugins/platforms/telegram/adapter.py`. The texts name ferrmes.

mod beside_email;
mod changes;
mod choices;
mod commands;
mod connection;
mod durability;
mod groups;
mod names;
mod rare;
mod replies;
mod restarts;
mod safety;
mod saved;
mod settings;
mod status;
mod talks;
mod titles;
mod topics;

use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use axum::{
    Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::any,
};
use rustix::process::Signal;
use serde_json::{Value, json};
use tokio::{net::TcpListener, time::timeout};

use crate::kit::{self, A_MOMENT, Gateway, LAST_LINE, Model, PATIENCE, Reply, soon};

const TOKEN: &str = "123456:made-up-token";
const OWNER: i64 = 42;
/// A second person that the bot may answer.
const OTHER: i64 = OWNER + 1;
const STRANGER: i64 = 77;

#[derive(Default)]
struct Script {
    updates: VecDeque<Value>,
    calls: Vec<(String, Value)>,
    /// How often the bot asked for messages.
    polls: usize,
    /// The number of the last update, message and answer.
    updated: i64,
    sent: i64,
    /// More of what Telegram says about the bot.
    me: Value,
    /// A method that fails, and how.
    refused: Option<(&'static str, StatusCode)>,
    /// A method without an answer for now.
    held: Option<&'static str>,
    /// A `sendMessage` containing this substring returns HTTP 429 with `retry_after`.
    flood_on_text: Option<(String, u64)>,
    /// A `sendMessage` or `editMessageText` containing this substring returns this HTTP status.
    status_on_text: Option<(String, StatusCode)>,
    /// This method returns HTTP 429 with this `retry_after`.
    flood_on: Option<(&'static str, u64)>,
    /// No topic is there any more.
    without_topic: bool,
    /// Another program asks for the messages of the bot, and the last request of the bot gets no answer.
    is_taken_over: bool,
    /// Telegram takes no message with buttons.
    refuses_cards: bool,
    /// A text that Telegram has, but does not confirm yet.
    unconfirmed: Option<String>,
}

/// The Bot API: it gives the messages of a test and keeps all calls.
pub struct BotApi {
    pub base_url: String,
    script: Arc<Mutex<Script>>,
    /// The log of the gateway, for the message of a test that fails.
    log: Mutex<PathBuf>,
}

impl BotApi {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}/bot", listener.local_addr().unwrap());
        let script = Arc::<Mutex<Script>>::default();
        let router = Router::new()
            .route("/{*operation}", any(receive))
            .with_state(Arc::clone(&script));
        tokio::spawn(async move { axum::serve(listener, router).await });
        Self {
            base_url,
            script,
            log: Mutex::default(),
        }
    }

    fn put(&self, kind: &str, mut update: Value) {
        let mut script = self.script.lock().unwrap();
        script.updated += 1;
        let id = script.updated;
        if kind == "message" {
            update["message_id"] = id.into();
        }
        script
            .updates
            .push_back(json!({"update_id": id, kind: update}));
    }

    /// Somebody writes to the bot in private.
    fn write(&self, user: i64, text: &str) {
        self.write_in(user, None, text);
    }

    /// `None`: outside the topics of the chat.
    fn write_in(&self, user: i64, topic: Option<i64>, text: &str) {
        let mut message = json!({
            "date": now(),
            "chat": {"id": user, "type": "private", "first_name": "Ada"},
            "from": {"id": user, "is_bot": false, "first_name": "Ada"},
            "text": text,
        });
        if text.starts_with('/') {
            let length = text.split_whitespace().next().unwrap().len();
            message["entities"] = json!([{"type": "bot_command", "offset": 0, "length": length}]);
        }
        if let Some(topic) = topic {
            message["message_thread_id"] = topic.into();
            message["is_topic_message"] = true.into();
        }
        self.put("message", message);
    }

    /// Somebody presses the button with this name under the message that `call` sent to the owner.
    fn press(&self, user: i64, call: &Value, name: &str) {
        let chat = json!({"id": OWNER, "type": "private", "first_name": "Ada"});
        self.press_in(&chat, user, call, name);
    }

    fn press_in(&self, chat: &Value, user: i64, call: &Value, name: &str) {
        self.press_button(chat, user, call, &Self::button(call, name));
    }

    /// Presses the button with this data.
    fn press_button(&self, chat: &Value, user: i64, call: &Value, data: &str) {
        let message = json!({
            "message_id": call["sent"], "date": now(), "text": "question",
            "chat": chat,
        });
        self.put(
            "callback_query",
            json!({
                "id": "tap", "chat_instance": "1", "data": data, "message": message,
                "from": {"id": user, "is_bot": false, "first_name": "Ada"},
            }),
        );
    }

    pub fn calls(&self, method: &str) -> Vec<Value> {
        let script = self.script.lock().unwrap();
        let calls = script.calls.iter().filter(|(name, _)| name == method);
        calls.map(|(_, fields)| fields.clone()).collect()
    }

    /// How many calls of any kind came.
    fn all_calls(&self) -> usize {
        let script = self.script.lock().unwrap();
        script.calls.len() + script.polls
    }

    /// Waits for the first call of this method.
    async fn call(&self, method: &str) -> Value {
        soon(async {
            loop {
                if let Some(call) = self.calls(method).into_iter().next() {
                    return call;
                }
                tokio::time::sleep(A_MOMENT).await;
            }
        })
        .await
    }

    /// All texts that the bot sent, without the marks of `MarkdownV2` before the signs.
    fn texts(&self) -> Vec<String> {
        let calls = self.calls("sendMessage").into_iter();
        calls
            .map(|call| call["text"].as_str().unwrap().replace('\\', ""))
            .collect()
    }

    /// Waits for a text of the bot, and gives the call that sent it.
    async fn says(&self, part: &str) -> Value {
        self.says_times(1, part).await
    }

    /// The message that is the last one of so many with this text.
    async fn says_times(&self, times: usize, part: &str) -> Value {
        let shown = |call: &Value| call["text"].as_str().unwrap().replace('\\', "");
        let found = timeout(PATIENCE, async {
            loop {
                let calls = self.calls("sendMessage");
                let mut found = calls.into_iter().filter(|call| shown(call).contains(part));
                if let Some(call) = found.nth(times - 1) {
                    return call;
                }
                tokio::time::sleep(A_MOMENT).await;
            }
        });
        let found = found.await;
        found.unwrap_or_else(|_| {
            let log = std::fs::read_to_string(&*self.log.lock().unwrap()).unwrap_or_default();
            panic!("nobody said {part}, only {:#?}\n{log}", self.texts())
        })
    }

    /// The data of the button with this name.
    fn button(call: &Value, name: &str) -> String {
        let keyboard: Value = serde_json::from_str(call["reply_markup"].as_str().unwrap()).unwrap();
        let rows = keyboard["inline_keyboard"].as_array().unwrap().iter();
        let mut buttons = rows.flat_map(|row| row.as_array().unwrap());
        let button = buttons.find(|button| button["text"].as_str().unwrap().contains(name));
        let button = button.unwrap_or_else(|| panic!("no button {name} in {keyboard}"));
        button["callback_data"].as_str().unwrap().to_owned()
    }
}

fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    now.as_secs()
}

async fn receive(
    State(script): State<Arc<Mutex<Script>>>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let method = uri.path().rsplit('/').next().unwrap().to_owned();
    if uri.path().contains("/documents/") {
        return "Buy milk".into_response();
    }
    if uri.path().contains("/photos/") {
        return b"\x89PNG\r\n\x1a\n".as_slice().into_response();
    }
    let mut fields = json!({});
    let body = String::from_utf8_lossy(&body);
    let kind = headers.get("content-type");
    if kind.is_some_and(|kind| kind.as_bytes().starts_with(b"multipart/")) {
        fields["parts"] = json!(body);
    } else {
        let form = format!("http://form/?{body}");
        for (key, value) in reqwest::Url::parse(&form).unwrap().query_pairs() {
            fields[key.as_ref()] = json!(value);
        }
    }
    if method == "getUpdates" {
        script.lock().unwrap().polls += 1;
    }
    if method == "getMe" {
        let token = uri.path().trim_start_matches("/bot").split('/').next();
        fields["token"] = token.into();
    }
    let (refused, flood_on_text, flood_on, without_topic, status_on) = {
        let guard = script.lock().unwrap();
        (
            guard.refused,
            guard.flood_on_text.clone(),
            guard.flood_on,
            guard.without_topic,
            guard.status_on_text.clone(),
        )
    };
    if let Some((_, status)) = refused.filter(|(refused, _)| *refused == method) {
        script.lock().unwrap().calls.push((method, fields));
        let answer =
            json!({"ok": false, "error_code": status.as_u16(), "description": status.as_str()});
        return (status, axum::Json(answer)).into_response();
    }
    let has = |needle: &str| {
        let text = fields["text"].as_str();
        text.is_some_and(|text| text.replace('\\', "").contains(needle))
    };
    let flood = flood_on_text
        .filter(|(needle, _)| method == "sendMessage" && has(needle))
        .map(|(_, wait)| wait)
        .or(flood_on
            .filter(|(name, _)| *name == method)
            .map(|(_, wait)| wait));
    if let Some(wait) = flood {
        script.lock().unwrap().calls.push((method, fields));
        let answer = json!({
            "ok": false,
            "error_code": 429,
            "description": format!("Too Many Requests: retry after {wait}"),
            "parameters": {"retry_after": wait},
        });
        return (StatusCode::TOO_MANY_REQUESTS, axum::Json(answer)).into_response();
    }
    if without_topic && fields.get("message_thread_id").is_some() {
        let text = "Bad Request: message thread not found";
        let answer = json!({"ok": false, "error_code": 400, "description": text});
        return (StatusCode::BAD_REQUEST, axum::Json(answer)).into_response();
    }
    if matches!(method.as_str(), "sendMessage" | "editMessageText")
        && let Some((needle, status)) = status_on
        && fields["text"]
            .as_str()
            .is_some_and(|text| text.replace('\\', "").contains(&needle))
    {
        script.lock().unwrap().calls.push((method, fields));
        let answer =
            json!({"ok": false, "error_code": status.as_u16(), "description": status.as_str()});
        return (status, axum::Json(answer)).into_response();
    }
    if script.lock().unwrap().refuses_cards && fields.get("reply_markup").is_some() {
        let answer = json!({"ok": false, "error_code": 403, "description": "Forbidden"});
        return (StatusCode::FORBIDDEN, axum::Json(answer)).into_response();
    }
    if method == "getUpdates" {
        return updates(&script, &fields["timeout"]).await;
    }
    let result = answer(&mut script.lock().unwrap(), &method, &mut fields);
    let is_unconfirmed = || {
        let text = &script.lock().unwrap().unconfirmed;
        method == "sendMessage" && text.as_ref().is_some_and(|text| fields["text"] == *text)
    };
    let is_held = || script.lock().unwrap().held == Some(&*method);
    while is_unconfirmed() || is_held() {
        tokio::time::sleep(A_MOMENT).await;
    }
    axum::Json(json!({"ok": true, "result": result})).into_response()
}

/// The next message for the bot.
async fn updates(script: &Mutex<Script>, time: &Value) -> Response {
    let waits = time.as_str().is_some_and(|time| time != "0");
    let is_taken_over = || script.lock().unwrap().is_taken_over;
    if is_taken_over() {
        while !waits && is_taken_over() {
            tokio::time::sleep(A_MOMENT).await;
        }
        let answer = json!({"ok": false, "error_code": 409, "description": "Conflict"});
        return (StatusCode::CONFLICT, axum::Json(answer)).into_response();
    }
    let until = tokio::time::Instant::now() + Duration::from_millis(500);
    let mut update = None;
    while update.is_none() && waits && tokio::time::Instant::now() < until {
        update = script.lock().unwrap().updates.pop_front();
        tokio::time::sleep(A_MOMENT).await;
    }
    let updates: Vec<_> = update.into_iter().collect();
    axum::Json(json!({"ok": true, "result": updates})).into_response()
}

/// Keeps the call, and gives what Telegram says to it.
fn answer(script: &mut Script, method: &str, fields: &mut Value) -> Value {
    if matches!(method, "sendMessage" | "editMessageText") {
        script.sent += 1;
        fields["sent"] = (1000 + script.sent).into();
    }
    script.calls.push((method.to_owned(), fields.clone()));
    match method {
        "getMe" => {
            let mut me = json!({"id": 123_456, "is_bot": true, "first_name": "Example", "username": "ExampleBot"});
            for (name, value) in script.me.as_object().into_iter().flatten() {
                me[name] = value.clone();
            }
            me
        }
        "sendMessage" | "editMessageText" => {
            let chat = json!({"id": OWNER, "type": "private", "first_name": "Ada"});
            json!({"message_id": fields["sent"], "chat": chat, "date": now(), "text": fields["text"]})
        }
        "createForumTopic" => {
            json!({"message_thread_id": 9, "name": fields["name"], "icon_color": 7_322_096})
        }
        "sendMediaGroup" => {
            let chat = json!({"id": OWNER, "type": "private", "first_name": "Ada"});
            let photos = [json!({"file_id": "1", "file_unique_id": "1", "width": 1, "height": 1})];
            json!([{"message_id": 900, "chat": chat, "date": now(), "photo": photos}])
        }
        "sendDocument" => {
            let chat = json!({"id": OWNER, "type": "private", "first_name": "Ada"});
            let file = json!({"file_id": "1", "file_unique_id": "1"});
            json!({"message_id": 900, "chat": chat, "date": now(), "document": file})
        }
        "getFile" => {
            let id = &fields["file_id"];
            let path = if id == "photo" {
                "photos/a.png"
            } else {
                "documents/a"
            };
            json!({"file_id": id, "file_unique_id": "1", "file_path": path, "file_size": 8})
        }
        _ => json!(true),
    }
}

/// A gateway whose bot the owner may use. `more` is more of `config.yaml`.
async fn start(model: &Model, api: &BotApi, more: &str) -> Gateway {
    let variables = format!("TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\n");
    let gateway = start_with(model, api, &variables, more).await;
    gateway.wait_for_the_log("✓ telegram connected").await;
    gateway
}

async fn start_for_two(model: &Model, api: &BotApi, more: &str) -> Gateway {
    let variables = format!("TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER},{OTHER}\n");
    let gateway = start_with(model, api, &variables, more).await;
    gateway.wait_for_the_log("✓ telegram connected").await;
    gateway
}

async fn start_with(model: &Model, api: &BotApi, variables: &str, more: &str) -> Gateway {
    start_with_options(model, api, variables, more, &[]).await
}

async fn start_with_options(
    model: &Model,
    api: &BotApi,
    variables: &str,
    more: &str,
    options: &[&str],
) -> Gateway {
    start_with_parts(model, api, variables, "", more, options, &[]).await
}

async fn start_with_parts(
    model: &Model,
    api: &BotApi,
    variables: &str,
    model_more: &str,
    more: &str,
    options: &[&str],
    envs: &[(&str, &str)],
) -> Gateway {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let config = format!(
        "model:\n  provider: custom\n  base_url: {}\n  default: small\n  api_key: secret-1\n{model_more}platforms:\n  telegram:\n    \
         extra:\n      base_url: {}\n{more}",
        model.base_url(),
        api.base_url
    );
    std::fs::write(home.join("config.yaml"), config).unwrap();
    std::fs::write(home.join(".env"), variables).unwrap();
    *api.log.lock().unwrap() = home.join("logs/gateway.log");
    let mut process = command(&home);
    for (name, value) in envs {
        process.env(name, value);
    }
    let process = process.args(options).spawn().unwrap();
    let gateway = Gateway::of(folder, home, process);
    gateway.wait_for_the_start().await;
    gateway
}

fn command(home: &Path) -> Command {
    let mut command = kit::command(home);
    command
        .env("HERMES_GATEWAY_LOCK_DIR", home.with_file_name("locks"))
        // Without this, the bot asks real servers for more addresses of Telegram.
        .env("HERMES_TELEGRAM_DISABLE_FALLBACK_IPS", "1");
    command
}

/// The way of one message: the bot marks it, the model gets it, and the chat gets the answer. The next message goes on
/// in the same chat.
#[tokio::test]
async fn a_message_of_the_owner_gets_the_answer_of_the_model() {
    let model = Model::start([Reply::Text(&["Hello ", "Ada"]), Reply::Text(&["Again"])]).await;
    let api = BotApi::start().await;
    let gateway = start(&model, &api, "").await;
    api.write(OWNER, "Good morning");
    let answer = api.says("Hello Ada").await;
    assert_eq!(answer["chat_id"], OWNER.to_string());
    api.write(OWNER, "And now?");
    api.says("Again").await;
    let texts: Vec<_> = model
        .last_chat()
        .into_iter()
        .map(|(_, text)| text)
        .collect();
    assert_eq!(texts, ["Good morning", "Hello Ada", "And now?"]);
    assert!(
        !api.calls("sendChatAction").is_empty(),
        "nobody saw that the bot writes"
    );
    drop(gateway);
}

/// Without a token, the bot is completely off.
#[tokio::test]
async fn without_a_token_no_call_goes_to_telegram() {
    let model = Model::start([]).await;
    let api = BotApi::start().await;
    let gateway = start_with(&model, &api, "", "").await;
    gateway.wait_for_the_log(LAST_LINE).await;
    assert_eq!(api.all_calls(), 0);
    assert_eq!(gateway.state()["platforms"], json!({}));
}

/// With a list of people, a stranger gets no turn and no answer.
#[tokio::test]
async fn a_stranger_gets_no_turn() {
    let model = Model::start([Reply::Text(&["For the owner"])]).await;
    let api = BotApi::start().await;
    let gateway = start(&model, &api, "").await;
    api.write(STRANGER, "Let me in");
    api.write(STRANGER, "/status");
    api.write(OWNER, "Hi");
    api.says("For the owner").await;
    gateway
        .wait_for_the_log("Blocked unauthorized user 77 in chat 77")
        .await;
    assert_eq!(model.requests().len(), 1);
    let to_stranger = api.calls("sendMessage").into_iter();
    let stranger = json!(STRANGER.to_string());
    let to_stranger = to_stranger.filter(|call| call["chat_id"] == stranger);
    assert_eq!(to_stranger.count(), 0);
}

/// Without a list of people, a stranger gets a code.
#[tokio::test]
async fn a_stranger_gets_a_code_when_nobody_is_on_a_list() {
    let model = Model::start([]).await;
    let api = BotApi::start().await;
    let variables = format!("TELEGRAM_BOT_TOKEN={TOKEN}\n");
    let _gateway = start_with(&model, &api, &variables, "").await;
    api.write(STRANGER, "Hi");
    let answer = api.says("Your pairing code").await;
    assert_eq!(answer["chat_id"], STRANGER.to_string());
    assert_eq!(model.requests().len(), 0);
}

/// `ferrmes pairing approve` lets a person in while the gateway runs (`gateway/pairing.py` of Hermes).
#[tokio::test]
async fn an_approved_code_opens_the_bot_for_its_person() {
    let model = Model::start([Reply::Text(&["Welcome"])]).await;
    let api = BotApi::start().await;
    let variables = format!("TELEGRAM_BOT_TOKEN={TOKEN}\n");
    let gateway = start_with(&model, &api, &variables, "").await;
    api.write(STRANGER, "Hi");
    api.says("Your pairing code").await;
    let text = api.texts().concat();
    let (_, rest) = text.split_once("approve telegram ").unwrap();
    let code: String = rest
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect();
    let approve = Command::new(env!("CARGO_BIN_EXE_ferrmes"))
        .args(["pairing", "approve", "telegram", &code])
        .env_clear()
        .env("HOME", gateway.home().parent().unwrap())
        .env("HERMES_HOME", gateway.home())
        .output()
        .unwrap();
    assert!(approve.status.success(), "{approve:?}");
    api.write(STRANGER, "Hi again");
    let answer = api.says("Welcome").await;
    assert_eq!(answer["chat_id"], STRANGER.to_string());
    assert_eq!(model.requests().len(), 1);
}

#[tokio::test]
async fn a_command_gets_its_answer_without_the_model() {
    let model = Model::start([]).await;
    let api = BotApi::start().await;
    let gateway = start(&model, &api, "").await;
    api.write(OWNER, "/whoami");
    api.says(&OWNER.to_string()).await;
    api.write(OWNER, "/nothing");
    api.says("Unknown command").await;
    api.write(OWNER, "/voice on");
    api.says("is not available in ferrmes yet").await;
    api.write(OWNER, "/stop");
    api.says("No active task to stop.").await;
    api.write(OWNER, "/queue");
    api.says("Usage: /queue").await;
    api.write(OWNER, "/status");
    api.says("Session").await;
    api.write(OWNER, "/model");
    api.says("Current model: `small`").await;
    api.write(OWNER, "/mute");
    api.says("Muted.").await;
    // Hermes finds the chat under the same name.
    let muted = std::fs::read_to_string(gateway.home().join(".chat_mutes.json")).unwrap();
    assert!(muted.contains(&format!("\"telegram:{OWNER}\"")), "{muted}");
    assert_eq!(model.requests().len(), 0);
}

/// `/new` asks first. Then the next message starts without the messages from before.
#[tokio::test]
async fn new_starts_a_chat_after_a_yes() {
    let model = Model::start([Reply::Text(&["One"]), Reply::Text(&["Two"])]).await;
    let api = BotApi::start().await;
    let _gateway = start(&model, &api, "").await;
    api.write(OWNER, "First");
    api.says("One").await;
    api.write(OWNER, "/new");
    let question = api.says("Confirm /new").await;
    api.press(OWNER, &question, "Once");
    api.says("Starting fresh").await;
    api.write(OWNER, "Second");
    api.says("Two").await;
    assert_eq!(
        model.last_chat(),
        [("user".to_owned(), "Second".to_owned())]
    );
}

#[tokio::test]
async fn undo_and_retry_change_what_the_model_gets() {
    let model = Model::start([
        Reply::Text(&["One"]),
        Reply::Text(&["Two"]),
        Reply::Text(&["Three"]),
    ])
    .await;
    let api = BotApi::start().await;
    let more = "approvals:\n  destructive_slash_confirm: false\n";
    let _gateway = start(&model, &api, more).await;
    api.write(OWNER, "First");
    api.says("One").await;
    api.write(OWNER, "/retry");
    api.says("Two").await;
    let first = [("user".to_owned(), "First".to_owned())];
    assert_eq!(model.last_chat(), first);
    api.write(OWNER, "/undo");
    // The third one is the row that Hermes adds after the first turn of a chat.
    api.says("Undid 1 turn(s) (3 message(s))").await;
    api.write(OWNER, "Third");
    api.says("Three").await;
    assert_eq!(model.last_chat(), [("user".to_owned(), "Third".to_owned())]);
    api.write(OWNER, "/undo all");
    api.says("Invalid count \"all\"").await;
}

/// A dangerous command waits for a yes of the person: with a button, and with a word.
#[tokio::test]
async fn a_dangerous_command_runs_only_after_a_yes() {
    let call = |name: &str| {
        let command = json!({"command": format!("rm -rf {name} && sleep 3")}).to_string();
        Reply::Calls {
            text: String::new(),
            calls: vec![("terminal".to_owned(), command)],
        }
    };
    let model = Model::start([
        call("one"),
        Reply::Text(&["Gone one"]),
        call("two"),
        Reply::Text(&["Gone two"]),
        call("three"),
        Reply::Text(&["Kept three"]),
    ])
    .await;
    let api = BotApi::start().await;
    let folder = tempfile::tempdir().unwrap();
    let place = |name: &str| folder.path().join(name);
    for name in ["one", "two", "three"] {
        std::fs::create_dir(place(name)).unwrap();
    }
    let more = format!(
        "approvals:\n  mode: manual\nterminal:\n  cwd: {}\n",
        folder.path().display()
    );
    let _gateway = start(&model, &api, &more).await;
    api.write(OWNER, "Remove one");
    let question = api.says("rm -rf one").await;
    api.press(STRANGER, &question, "Once");
    let refusal = api.call("answerCallbackQuery").await;
    let refusal = refusal["text"].as_str().unwrap();
    assert!(refusal.starts_with("This bot is private"), "{refusal}");
    assert!(place("one").exists());
    // The line "typing…" comes each 2 seconds, and not while the command waits.
    let types_until = async |last: &str| {
        let before = api.calls("sendChatAction").len();
        api.says(last).await;
        assert!(api.calls("sendChatAction").len() > before, "{last}");
    };
    api.press(OWNER, &question, "Once");
    types_until("Gone one").await;
    assert!(!place("one").exists());
    api.write(OWNER, "Remove two");
    api.says("rm -rf two").await;
    api.write(OWNER, "yes");
    types_until("Gone two").await;
    assert!(!place("two").exists());
    api.write(OWNER, "Remove three");
    api.says("rm -rf three").await;
    api.write(OWNER, "/deny");
    api.says("Kept three").await;
    assert!(place("three").exists());
}

/// A message during a turn waits for the end of the turn, if `display.busy_input_mode` says so.
#[tokio::test]
async fn a_message_during_a_turn_waits_in_the_queue_mode() {
    let model = Model::start([
        Reply::Held(vec!["Long answer".to_owned()]),
        Reply::Text(&["Short answer"]),
    ])
    .await;
    let api = BotApi::start().await;
    let more = "display:\n  busy_input_mode: queue\n  busy_text_mode: interrupt\n";
    let _gateway = start(&model, &api, more).await;
    api.write(OWNER, "Long");
    requests(&model, 1).await;
    api.write(OWNER, "Short");
    api.says("Queued for the next turn").await;
    model.go_on();
    api.says("Long answer").await;
    api.says("Short answer").await;
    assert_eq!(model.requests().len(), 2);
}

/// The first seconds of a turn have a rule of their own for a second message.
async fn start_without_grace(model: &Model, api: &BotApi, more: &str) -> Gateway {
    let variables = format!(
        "TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\nHERMES_TELEGRAM_FOLLOWUP_GRACE_SECONDS=0\n"
    );
    let gateway = start_with(model, api, &variables, more).await;
    gateway.wait_for_the_log("✓ telegram connected").await;
    gateway
}

/// Without a setting, a message during an answer changes the turn: the model stops and answers again. The notice is a
/// reply to the new message. The answer stays one to the first message, as in a run of the whole Hermes:
/// `_redirect_active_turn` in `gateway/run_busy.py` moves the anchor of a copy that the last send does not read.
#[tokio::test]
async fn a_message_during_an_answer_corrects_the_turn() {
    let model = Model::start([Reply::Stuck("Wrong"), Reply::Text(&["Right"])]).await;
    let api = BotApi::start().await;
    let _gateway = start_without_grace(&model, &api, "").await;
    api.write(OWNER, "Look at one");
    requests(&model, 1).await;
    api.write(OWNER, "No, at two");
    let notice = api.says("Redirected current run").await;
    let answer = api.says("Right").await;
    assert_eq!(notice["reply_parameters"], "{\"message_id\": 2}");
    assert_eq!(answer["reply_parameters"], "{\"message_id\": 1}");
    assert_eq!(model.requests().len(), 2);
    let chat = model.last_chat();
    let (who, last) = chat.last().unwrap();
    assert_eq!(who, "user");
    assert!(last.contains("\"chat_id\": \"42\""), "{last}");
    assert!(last.ends_with("\n\nNo, at two"), "{last}");
    assert!(!api.texts().iter().any(|text| text.contains("Wrong")));
}

/// In the steer mode a message waits for the next result of a tool, and so does the text of `/steer`.
#[tokio::test]
async fn a_message_during_a_tool_goes_with_its_result() {
    let folder = tempfile::tempdir().unwrap();
    let command = "touch began; until [ -e go ]; do sleep 0.05; done";
    let model = Model::start([
        Reply::Calls {
            text: String::new(),
            calls: vec![(
                "terminal".to_owned(),
                json!({"command": command}).to_string(),
            )],
        },
        Reply::Text(&["All seen"]),
    ])
    .await;
    let api = BotApi::start().await;
    let more = format!(
        "approvals:\n  mode: manual\ndisplay:\n  busy_input_mode: steer\nterminal:\n  cwd: {}\n",
        folder.path().display()
    );
    let _gateway = start_without_grace(&model, &api, &more).await;
    api.write(OWNER, "Work");
    let began = folder.path().join("began");
    soon(async {
        while !began.exists() {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    api.write(OWNER, "Look at two");
    api.says("Steered into current run").await;
    api.write(OWNER, "/steer And at three");
    api.says("Steer queued into current run — arrives after the next tool call: 'And at three'")
        .await;
    std::fs::write(folder.path().join("go"), "").unwrap();
    api.says("All seen").await;
    assert_eq!(model.requests().len(), 2);
    let chat = model.last_chat();
    let last = &chat.last().unwrap().1;
    let (two, three) = (last.find("Look at two"), last.find("And at three"));
    assert!(two.is_some() && two < three, "{chat:?}");
}

/// A text that comes after the last tool gets its own turn, and none of it is a command (`_carry_over_event`).
#[tokio::test]
async fn a_steer_that_comes_too_late_is_the_next_message() {
    let model = Model::start([
        Reply::Held(vec!["First answer".to_owned()]),
        Reply::Text(&["Second answer"]),
    ])
    .await;
    let api = BotApi::start().await;
    let _gateway = start_without_grace(&model, &api, "").await;
    api.write(OWNER, "Question");
    requests(&model, 1).await;
    api.write(OWNER, "/steer /help me");
    api.says("Steer queued into current run").await;
    model.go_on();
    api.says("First answer").await;
    api.says("Second answer").await;
    let chat = model.last_chat();
    assert_eq!(chat.len(), 3);
    assert!(chat[2].1.ends_with("\n\n/help me"), "{chat:?}");
    let answers = api.texts().into_iter();
    let answers: Vec<_> = answers.filter(|text| text.ends_with("answer")).collect();
    assert_eq!(answers, ["First answer", "Second answer"]);
}

/// `/new` during a turn ends the turn and drops its answer.
#[tokio::test]
async fn new_ends_a_turn_that_goes_on() {
    let model = Model::start([Reply::Stuck("Never"), Reply::Text(&["Fresh"])]).await;
    let api = BotApi::start().await;
    let _gateway = start(&model, &api, "").await;
    api.write(OWNER, "Long");
    requests(&model, 1).await;
    api.write(OWNER, "/new");
    api.says("Session reset!").await;
    api.write(OWNER, "Next");
    api.says("Fresh").await;
    assert_eq!(model.last_chat(), [("user".to_owned(), "Next".to_owned())]);
    assert!(!api.texts().iter().any(|text| text.contains("Never")));
}

/// The owner can have a list of people and still answer strangers.
#[tokio::test]
async fn a_stranger_gets_a_refusal_once_when_the_owner_wants_it() {
    let model = Model::start([Reply::Text(&["For the owner"])]).await;
    let api = BotApi::start().await;
    let more = "unauthorized_dm_behavior: decline\nunauthorized_dm_decline_message: Not for you.\n";
    let _gateway = start(&model, &api, more).await;
    api.write(STRANGER, "Let me in");
    let answer = api.says("Not for you.").await;
    assert_eq!(answer["chat_id"], STRANGER.to_string());
    api.write(STRANGER, "Please");
    api.write(OWNER, "Hi");
    api.says("For the owner").await;
    let texts = api.texts();
    let refusals = texts.iter().filter(|text| *text == "Not for you.");
    assert_eq!(refusals.count(), 1);
    assert_eq!(model.requests().len(), 1);
}

/// Waits until the log of all parts has this text.
async fn logs(gateway: &Gateway, text: &str) {
    let log = gateway.home().join("logs/agent.log");
    soon(async {
        while !std::fs::read_to_string(&log).unwrap().contains(text) {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
}

async fn requests(model: &Model, count: usize) {
    soon(async {
        while model.requests().len() < count {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
}

/// Another program can keep `state.db` busy for longer than one try takes. The message waits for it, as in Hermes.
#[tokio::test]
async fn a_message_waits_while_the_database_is_busy() {
    let model = Model::start([Reply::Text(&["One"]), Reply::Text(&["Two"])]).await;
    let api = BotApi::start().await;
    let gateway = start(&model, &api, "").await;
    api.write(OWNER, "First");
    api.says("One").await;
    let db = rusqlite::Connection::open(gateway.home().join("state.db")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER busy BEFORE UPDATE OF status ON session_admissions WHEN NEW.status = 'started'
         BEGIN SELECT RAISE(ABORT, 'database is locked'); END",
    )
    .unwrap();
    api.write(OWNER, "Second");
    logs(&gateway, "retrying in 0.5s\n").await;
    assert_eq!(model.requests().len(), 1);
    db.execute_batch("DROP TRIGGER busy").unwrap();
    api.says("Two").await;
}

#[tokio::test]
async fn stop_ends_the_turn_and_the_next_message_goes_on() {
    let model = Model::start([Reply::Stuck("Never"), Reply::Text(&["Back"])]).await;
    let api = BotApi::start().await;
    let gateway = start(&model, &api, "").await;
    api.write(OWNER, "Long");
    requests(&model, 1).await;
    api.write(OWNER, "/stop");
    let stopped = api.says("Stopped. You can continue this session.").await;
    logs(
        &gateway,
        " INFO run_agent: Interrupt requested (hard): explicit stop requested\n",
    )
    .await;
    let length = stopped["text"].as_str().unwrap().replace('\\', "");
    let length = length.chars().count();
    logs(
        &gateway,
        &format!(" INFO gateway.platforms.base: [Telegram] Sending command '/stop' response ({length} chars) to 42\n"),
    )
    .await;
    api.write(OWNER, "Go on");
    api.says("Back").await;
    let texts = api.texts();
    assert!(
        !texts.iter().any(|text| text.contains("Never")),
        "{texts:?}"
    );
}

/// The bot ends with the gateway, after the last answer.
#[tokio::test]
async fn the_bot_ends_with_the_gateway() {
    let model = Model::start([Reply::Text(&["Last"])]).await;
    let api = BotApi::start().await;
    let mut gateway = start(&model, &api, "").await;
    api.write(OWNER, "Hi");
    api.says("Last").await;
    let claim = gateway.home().join("gateway.pid");
    assert!(claim.exists());
    gateway.send_signal(Signal::TERM);
    // Nobody announced the end, so the program says that it failed, and a supervisor starts it again.
    assert_eq!(gateway.wait().await.code(), Some(1));
    assert!(!claim.exists());
    gateway.wait_for_the_log("✓ telegram disconnected").await;
    let polls = api.script.lock().unwrap().polls;
    assert!(polls > 0);
}

/// No text of the bot, no log and no state has the token or a key, also when a server refuses a call and says the key.
#[tokio::test]
async fn a_secret_reaches_no_chat_and_no_log() {
    const SECRETS: [&str; 3] = [TOKEN, "secret-1", "abcdefghijklmnopqrstuvwxyz"];
    let model = Model::start([
        Reply::Text(&["The key is sk-proj-", "abcdefghijklmnopqrstuvwxyz123456"]),
        Reply::Refused(
            StatusCode::UNAUTHORIZED,
            "Incorrect API key provided: secret-1 or sk-proj-abcdefghijklmnopqrstuvwxyz123456",
        ),
    ])
    .await;
    let api = BotApi::start().await;
    api.refuse(Some(("getMe", StatusCode::BAD_GATEWAY)));
    let variables = format!("TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\n");
    let first_call_fails = async {
        api.call("getMe").await;
        api.refuse(None);
    };
    let (mut gateway, ()) =
        tokio::join!(start_with(&model, &api, &variables, ""), first_call_fails);
    gateway
        .wait_for_the_log("[Telegram] Connect attempt 1/8 failed")
        .await;
    api.write(OWNER, "Tell me");
    api.says("The key is").await;
    api.write(OWNER, "And now?");
    api.says("rejected your API key").await;
    let texts = api.texts().join("\n");
    let state = gateway.state().to_string();
    gateway.send_signal(Signal::TERM);
    gateway.wait().await;
    let read = |name: &str| std::fs::read_to_string(gateway.home().join(name)).unwrap();
    for (name, text) in [
        ("the chat", texts),
        ("the state", state),
        ("the last state", read("gateway_state.json")),
        ("gateway.log", read("logs/gateway.log")),
        ("agent.log", read("logs/agent.log")),
        ("errors.log", read("logs/errors.log")),
    ] {
        for secret in SECRETS {
            assert!(!text.contains(secret), "{name} has {secret}:\n{text}");
        }
    }
    let db = rusqlite::Connection::open(gateway.home().join("state.db")).unwrap();
    let note =
        "SELECT content || display_metadata FROM messages WHERE display_kind = 'failed_turn'";
    let note: String = db.query_row(note, [], |row| row.get(0)).unwrap();
    assert!(note.contains("Incorrect API key provided"), "{note}");
    for secret in SECRETS {
        assert!(!note.contains(secret), "{note}");
    }
}
