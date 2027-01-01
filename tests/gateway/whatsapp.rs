//! Runs the program with a stand-in for the bridge of a linked `WhatsApp` account and one for the model server.
//!
//! The gateway takes a bridge that already runs, so no test needs an account. The rules are those of the `WhatsApp`
//! gateway of Hermes v1.0.8: `plugins/platforms/whatsapp/adapter.py`, `gateway/run_inbound.py` and
//! `gateway/run_startup.py`. The texts name ferrmes.

mod talks;

use std::{
    path::PathBuf,
    process::Command,
    sync::{Arc, Mutex},
};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use ferrmes_channels::test_kit::whatsapp;
use serde_json::{Map, Value, json};
use tempfile::TempDir;
use tokio::{net::TcpListener, sync::watch, time::timeout};

use crate::kit::{self, A_MOMENT, Gateway, Model, PATIENCE, Reply, soon};

const TOKEN: &str = "made-up-bridge-token";
const OWNER: &str = "15550001001@s.whatsapp.net";
const FOR_THE_OWNER: &str =
    "WHATSAPP_ENABLED=true\nWHATSAPP_MODE=bot\nWHATSAPP_ALLOWED_USERS=15550001001\n";
const NO_LIST: &str = " WARNING gateway.run: No env user allowlists configured.";
const FOR_NOBODY: &str = "WHATSAPP_ENABLED=true\nWHATSAPP_MODE=bot\n";

#[derive(Default)]
struct Script {
    session: PathBuf,
    /// What the gateway gets with its next question for messages.
    records: Vec<Value>,
    received: usize,
    calls: Vec<(String, Value)>,
    /// The log of the gateway, for the message of a test that fails.
    log: PathBuf,
}

/// The bridge: it gives the messages of a test and keeps all calls.
#[derive(Clone, Default)]
struct Bridge {
    port: u16,
    script: Arc<Mutex<Script>>,
    /// Whether it keeps its answers to the calls that send something.
    holds: Arc<watch::Sender<bool>>,
}

impl Bridge {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let bridge = Self {
            port: listener.local_addr().unwrap().port(),
            ..Self::default()
        };
        let router = Router::new()
            .route("/auth-proof", get(prove))
            .route("/health", get(tell_health))
            .route("/messages", get(give_messages))
            .route("/chat/{chat}", get(describe))
            .route("/{route}", post(receive))
            .with_state(bridge.clone());
        tokio::spawn(async move { axum::serve(listener, router).await });
        bridge
    }

    /// Gives records with one answer. What a message does not name is as in a text of the owner in private.
    fn put(&self, records: &[Value]) {
        let mut script = self.script.lock().unwrap();
        for record in records {
            let mut full = record.clone();
            if record.get("event").is_none() {
                script.received += 1;
                let person = record["senderId"].as_str().unwrap_or(OWNER);
                let chat = record["chatId"].as_str().unwrap_or(person);
                let is_group = chat.ends_with("@g.us");
                full = json!({
                    "messageId": format!("IN{}", script.received),
                    "chatId": chat,
                    "senderId": person,
                    "senderName": "Ada",
                    "chatName": if is_group { "Kitchen" } else { "Ada" },
                    "isGroup": is_group,
                    "fromOwner": false,
                    "body": "",
                    "hasMedia": false,
                    "mediaType": "",
                    "mediaUrls": [],
                    "mentionedIds": [],
                    "botIds": ["15550001000@s.whatsapp.net", "900000001000@lid"],
                    "timestamp": 1_767_225_600,
                });
                let record = record.as_object().unwrap().clone();
                full.as_object_mut().unwrap().extend(record);
            }
            script.records.push(full);
        }
    }

    /// The owner writes in private.
    fn write(&self, text: &str) {
        self.put(&[json!({"body": text})]);
    }

    fn calls(&self, route: &str) -> Vec<Value> {
        let script = self.script.lock().unwrap();
        let calls = script.calls.iter().filter(|(name, _)| name == route);
        calls.map(|(_, call)| call.clone()).collect()
    }

    /// Waits for a text of the bot, and gives the call that sent it.
    async fn says(&self, part: &str) -> Value {
        let has = |call: &Value| call["message"].as_str().unwrap().contains(part);
        let found = timeout(PATIENCE, async {
            loop {
                if let Some(call) = self.calls("send").into_iter().find(has) {
                    return call;
                }
                tokio::time::sleep(A_MOMENT).await;
            }
        });
        let found = found.await;
        found.unwrap_or_else(|_| {
            let script = self.script.lock().unwrap();
            let log = std::fs::read_to_string(&script.log).unwrap_or_default();
            panic!("nobody said {part}, only {:#?}\n{log}", script.calls)
        })
    }
}

async fn prove(headers: HeaderMap) -> Json<Value> {
    let challenge = headers["x-hermes-bridge-challenge"].as_bytes();
    Json(json!({"authProof": whatsapp::proof(TOKEN, challenge)}))
}

fn is_ours(headers: &HeaderMap) -> bool {
    headers["authorization"].as_bytes() == format!("Bearer {TOKEN}").as_bytes()
}

async fn tell_health(State(bridge): State<Bridge>, headers: HeaderMap) -> Json<Value> {
    assert!(is_ours(&headers), "a question without the token");
    Json(json!({
        "status": "connected",
        "session": bridge.script.lock().unwrap().session,
        "scriptHash": whatsapp::VERSION,
        "sendReadReceipts": false,
        "uptime": 5,
    }))
}

async fn give_messages(State(bridge): State<Bridge>, headers: HeaderMap) -> Json<Value> {
    assert!(is_ours(&headers), "a question without the token");
    let records = std::mem::take(&mut bridge.script.lock().unwrap().records);
    Json(records.into())
}

async fn describe(Path(chat): Path<String>) -> Json<Value> {
    let is_group = chat.ends_with("@g.us");
    Json(json!({"name": "Kitchen", "isGroup": is_group, "participants": []}))
}

async fn receive(
    State(bridge): State<Bridge>,
    Path(route): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> (StatusCode, Json<Value>) {
    assert!(is_ours(&headers), "a call without the token");
    let call = serde_json::from_slice(&body).unwrap();
    let sends = route != "typing";
    let id = {
        let mut script = bridge.script.lock().unwrap();
        script.calls.push((route, call));
        let messages = script.calls.iter().filter(|(route, _)| route != "typing");
        format!("OUT{}", messages.count())
    };
    if sends {
        let mut holds = bridge.holds.subscribe();
        holds.wait_for(|holds| !holds).await.unwrap();
    }
    let answer = json!({"success": true, "messageId": id, "messageIds": [id]});
    (StatusCode::OK, Json(answer))
}

/// What a linked account has: its variables in `.env`, its `extra` in `config.yaml`, and more of that file.
#[derive(Default)]
struct Account {
    variables: Vec<(String, String)>,
    extra: Map<String, Value>,
    config: String,
}

impl Account {
    fn of(lines: &str) -> Self {
        let pairs = lines.lines().filter_map(|line| line.split_once('='));
        let variables = pairs.map(|(name, value)| (name.to_owned(), value.to_owned()));
        Self {
            variables: variables.collect(),
            ..Self::default()
        }
    }

    /// The program for this account, in the `home` of the folder. Its bridge runs already.
    fn program(mut self, folder: &std::path::Path, model: &Model, bridge: &Bridge) -> Command {
        let home = folder.join("home");
        std::fs::create_dir_all(&home).unwrap();
        self.extra
            .insert("bridge_port".to_owned(), bridge.port.into());
        let config = format!(
            "model: {{default: small, provider: custom, base_url: {}, api_key: test-key, context_length: 200000}}\n\
             platforms: {{whatsapp: {{extra: {}}}}}\n\
             auxiliary: {{title_generation: {{enabled: false}}}}\n{}",
            model.base_url(),
            Value::from(self.extra.clone()),
            self.config
        );
        std::fs::write(home.join("config.yaml"), config).unwrap();
        let lines = self
            .variables
            .iter()
            .map(|(name, value)| format!("{name}={value}\n"));
        std::fs::write(home.join(".env"), lines.collect::<String>()).unwrap();
        let variables = self.variables;
        let variable = move |name: &str| {
            let mut pairs = variables.iter().filter(|pair| pair.0 == name);
            pairs.next().map(|pair| pair.1.clone())
        };
        let session = whatsapp::link(home.clone(), &self.extra, variable, TOKEN).unwrap();
        let mut script = bridge.script.lock().unwrap();
        script.session = session;
        script.log = home.join("logs/gateway.log");
        let mut command = kit::command(&home);
        command.env("HERMES_GATEWAY_LOCK_DIR", folder.join("locks"));
        command
    }

    async fn start(self, folder: TempDir, model: &Model, bridge: &Bridge) -> Gateway {
        let process = self.program(folder.path(), model, bridge).spawn().unwrap();
        let home = folder.path().join("home");
        let gateway = Gateway::of(folder, home, process);
        gateway.wait_for_the_log("✓ whatsapp connected").await;
        gateway
    }
}

async fn start(model: &Model, bridge: &Bridge, variables: &str) -> Gateway {
    let folder = tempfile::tempdir().unwrap();
    Account::of(variables).start(folder, model, bridge).await
}

fn log_of(gateway: &Gateway) -> String {
    std::fs::read_to_string(gateway.home().join("logs/gateway.log")).unwrap()
}

/// The way of one message: the bridge gives it, the model gets it, and the chat gets the answer.
#[tokio::test]
async fn a_message_of_the_owner_gets_the_answer_of_the_model() {
    let model = Model::start([Reply::Text(&["**Hello** ", "Ada"]), Reply::Text(&["Again"])]).await;
    let bridge = Bridge::start().await;
    let gateway = start(&model, &bridge, FOR_THE_OWNER).await;
    bridge.write("Good morning");
    let answer = bridge.says("Hello").await;
    assert_eq!(answer["chatId"], OWNER);
    assert_eq!(answer["message"], "*Hello* Ada");
    bridge.write("And now?");
    bridge.says("Again").await;
    let texts: Vec<_> = model
        .last_chat()
        .into_iter()
        .map(|(_, text)| text)
        .collect();
    assert_eq!(texts, ["Good morning", "**Hello** Ada", "And now?"]);
    assert!(
        !bridge.calls("typing").is_empty(),
        "nobody saw that the bot writes"
    );
    let request = &model.requests()[0];
    let system = request["messages"][0]["content"].as_str().unwrap();
    // `PLATFORM_HINTS["whatsapp"]` in `agent/prompt_builder.py` of Hermes.
    assert!(
        system
            .contains("\nYou are on WhatsApp. Standard markdown auto-converts to WhatsApp syntax"),
        "{system}"
    );
    let file = rusqlite::Connection::open(gateway.home().join("state.db")).unwrap();
    let source: String = file
        .query_row("SELECT source FROM sessions", [], |row| row.get(0))
        .unwrap();
    assert_eq!(source, "whatsapp");
}

/// An account can be connected and still not read its messages. `gateway_state.json` then says why
/// (`_apply_session_health` in the adapter of Hermes).
#[tokio::test]
async fn the_state_names_the_trouble_of_a_session_until_it_is_over() {
    let model = Model::start([]).await;
    let bridge = Bridge::start().await;
    let gateway = start(&model, &bridge, FOR_THE_OWNER).await;
    let becomes = async |state: &str| {
        soon(async {
            loop {
                let entry = gateway.state()["platforms"]["whatsapp"].take();
                if entry["state"] == state {
                    return entry;
                }
                tokio::time::sleep(A_MOMENT).await;
            }
        })
        .await
    };
    assert_eq!(becomes("connected").await["error_code"], Value::Null);
    bridge.put(&[json!({
        "event": "session_health", "state": "failing", "failedMessages": 5, "lastError": "Bad MAC",
    })]);
    let entry = becomes("retrying").await;
    assert_eq!(entry["error_code"], "whatsapp_session_desync");
    assert_eq!(
        entry["error_message"],
        "WhatsApp is connected but cannot decrypt incoming messages (5 failed, last: Bad MAC); the paired session is \
         out of sync. Re-pair from the dashboard or run `ferrmes whatsapp`."
    );
    bridge.put(&[json!({"event": "session_health", "state": "ok"})]);
    let entry = becomes("connected").await;
    assert_eq!(entry["error_code"], Value::Null);
    assert_eq!(entry["error_message"], Value::Null);
}

/// `_start_check_access_policy` in `gateway/run_startup.py` of Hermes: an account that lets everybody in needs a second
/// yes, and a yes for another chat app is none. This is so too for a gateway that connects no account. A running Hermes
/// gave these lines for both.
#[tokio::test]
async fn no_gateway_starts_for_everybody_without_a_second_yes() {
    for options in [&[][..], &["--sessions-only"][..]] {
        refuses_an_open_account(options).await;
    }
}

async fn refuses_an_open_account(options: &[&str]) {
    let model = Model::start([]).await;
    let bridge = Bridge::start().await;
    let variables =
        "WHATSAPP_ENABLED=true\nWHATSAPP_DM_POLICY=open\nTELEGRAM_ALLOW_ALL_USERS=true\n";
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    let mut command = Account::of(variables).program(folder.path(), &model, &bridge);
    let status = kit::end_of(&mut command.args(options).spawn().unwrap()).await;
    let log = std::fs::read_to_string(home.join("logs/gateway.log")).unwrap();
    assert_eq!(status.code(), Some(0), "{log}");
    let lines = [
        " ERROR gateway.run: Refusing to start: whatsapp has dm_policy/group_policy set to 'open' but neither \
         GATEWAY_ALLOW_ALL_USERS nor WHATSAPP_ALLOW_ALL_USERS is enabled.",
        " ERROR gateway.run: Gateway exiting cleanly: whatsapp: open policy without allow-all opt-in",
    ];
    let places = lines.map(|line| {
        log.find(line)
            .unwrap_or_else(|| panic!("no {line}:\n{log}"))
    });
    assert!(places.is_sorted(), "{log}");
    let state: Value =
        serde_json::from_slice(&std::fs::read(home.join("gateway_state.json")).unwrap()).unwrap();
    assert_eq!(state["gateway_state"], "startup_failed");
    assert_eq!(
        state["exit_reason"],
        "whatsapp: open policy without allow-all opt-in"
    );
    assert_eq!(state["platforms"], json!({}));
    assert_eq!(bridge.calls("send"), [] as [Value; 0]);
}

/// The same place warns when no list names a person.
#[tokio::test]
async fn the_log_says_when_no_list_names_a_person() {
    for (variables, warns) in [(FOR_NOBODY, true), (FOR_THE_OWNER, false)] {
        let model = Model::start([]).await;
        let bridge = Bridge::start().await;
        let gateway = start(&model, &bridge, variables).await;
        let log = log_of(&gateway);
        assert_eq!(log.contains(NO_LIST), warns, "{log}");
    }
}

/// A profile can have more than one chat app. The model reads about all of them, and the list of one of them in
/// `config.yaml` is enough for the look at the start. Hermes gave these lines for the same settings
/// (`build_session_context_prompt` and `_start_check_access_policy`).
#[tokio::test]
async fn the_model_reads_about_each_chat_app_of_the_profile() {
    let model = Model::start([Reply::Text(&["Hello"])]).await;
    let bridge = Bridge::start().await;
    let folder = tempfile::tempdir().unwrap();
    let mut account = Account::of(
        "WHATSAPP_ENABLED=true\nWHATSAPP_MODE=bot\nWHATSAPP_HOME_CHANNEL=15550001001@s.whatsapp.net\n\
         TELEGRAM_BOT_TOKEN=123456:made-up-token\nTELEGRAM_HOME_CHANNEL=42\nTELEGRAM_HOME_CHANNEL_NAME=Desk\n\
         HERMES_TELEGRAM_DISABLE_FALLBACK_IPS=1\n",
    );
    account
        .extra
        .insert("allow_from".to_owned(), json!(["15550001001"]));
    // Nobody listens there. An app that is set up counts as connected.
    account.config =
        "gateway: {platforms: {telegram: {extra: {base_url: \"http://127.0.0.1:1/bot\"}}}}\n"
            .to_owned();
    let gateway = account.start(folder, &model, &bridge).await;
    bridge.write("Hi");
    bridge.says("Hello").await;
    let request = &model.requests()[0];
    let system = request["messages"][0]["content"].as_str().unwrap();
    for lines in [
        "\n**Connected Platforms:** local (files on this machine), telegram: Connected ✓, whatsapp: Connected ✓\n",
        "\n  - telegram: \"Desk\" (ID: \"42\")\n  - whatsapp: \"Home\" (ID: \"15550001001@s.whatsapp.net\")\n",
        "\n- `\"telegram\"` → Home channel (\"Desk\")\n- `\"whatsapp\"` → Home channel (\"Home\")\n",
    ] {
        assert!(system.contains(lines), "no {lines} in:\n{system}");
    }
    let log = log_of(&gateway);
    assert!(!log.contains(NO_LIST), "{log}");
}
