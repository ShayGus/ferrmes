//! Record the actual profile description and outgoing calls, including
//! clean disconnect, later reconfiguration and an intervening operator edit.

use std::sync::Arc;

use serde_json::{Value, json};

use super::{cases, peer::Peer, wire::recorder};
use crate::{
    Channel, MessageEvent, MessageKind, Platform, ProcessingOutcome, RawMessage, Recipient,
    SessionSource,
    telegram::{api::Api, runtime::Link, status::Description},
};

#[tokio::test]
async fn status_reactions_and_operator_descriptions_match_hermes() {
    for (input, expected) in cases::<Value, Value>("lifecycle") {
        let peer = Peer::new(&input).await;
        let channel = peer.channel(&input, recorder());
        let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
        channel.live.send_replace(Link::Live(Arc::clone(&api)));
        // The oracle calls initialize() to give PTB its bot id, clearing
        // that getMe call before the first lifecycle notification.
        api.identify().await.unwrap();
        assert_eq!(peer.take().len(), 1);
        crate::testing::Log::start();
        let mut status = Description::new(
            peer.home.path(),
            123_456,
            channel.core.settings.indicator.clone(),
        );
        let mut event = MessageEvent::new(
            SessionSource::new(Platform::Telegram, "42"),
            "hello",
            MessageKind::Text,
            RawMessage::Json(json!({})),
        );
        event.message_id = "72".to_owned();
        let mut snapshots = Vec::new();
        for action in input["actions"].as_array().unwrap() {
            let op = action.as_str().unwrap();
            match op {
                "start" => channel.on_processing_start(&event).await,
                "SUCCESS" | "FAILURE" | "CANCELLED" => {
                    let outcome = match op {
                        "SUCCESS" => ProcessingOutcome::Success,
                        "FAILURE" => ProcessingOutcome::Failure,
                        _ => ProcessingOutcome::Cancelled,
                    };
                    channel.on_processing_complete(&event, outcome, None).await;
                }
                "online" | "offline" => {
                    status.update(&api, op == "online").await;
                    let path = peer.home.path().join("telegram_status_description.json");
                    snapshots.push(if path.exists() {
                        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
                    } else {
                        Value::Null
                    });
                }
                "customize" => {
                    peer.state.lock().unwrap().description = "Updated by operator".to_owned();
                }
                "disable" => {
                    let disabled = peer.channel(&json!({}), recorder());
                    status = Description::new(
                        peer.home.path(),
                        123_456,
                        disabled.core.settings.indicator.clone(),
                    );
                }
                _ => {
                    let (key, text) = op.strip_prefix("status:").unwrap().split_once(':').unwrap();
                    let result = channel
                        .send_or_update_status(&Recipient::chat("42"), key, text)
                        .await
                        .unwrap();
                    snapshots.push(json!([result.message_id, true]));
                }
            }
        }
        api.close().await;
        let lines = crate::testing::Log::lines();
        if input["description"] == "A user description"
            && input["actions"] == json!(["online", "offline", "disable", "online"])
        {
            for suffix in [
                "Set bot status indicator to 'Online'",
                "Set bot status indicator to 'Offline'",
                "status_indicator is off: restored the bot's own short description",
            ] {
                assert!(lines.iter().any(|line| line.ends_with(suffix)), "{lines:?}");
            }
        }
        if input["description"] == "Original" && input["errors"].is_array() {
            assert!(
                lines
                    .iter()
                    .any(|line| line.contains("Bot short description capture/restore failed:")),
                "{lines:?}"
            );
        }
        assert_eq!(json!(snapshots), expected["snapshots"], "{input}");
        assert_eq!(json!(peer.take()), expected["calls"], "{input}");
        peer.close().await;
    }
}

#[derive(Default)]
struct Commands {
    blocked: std::sync::Mutex<
        Option<(
            tokio::sync::oneshot::Sender<()>,
            std::sync::mpsc::Receiver<()>,
        )>,
    >,
    received: std::sync::Mutex<Vec<MessageKind>>,
    rows: std::sync::Mutex<Vec<(String, String)>>,
    language: std::sync::Mutex<String>,
    caps: std::sync::Mutex<Vec<usize>>,
}

impl crate::Gateway for Commands {
    fn handle_message(&self, event: MessageEvent) {
        self.received.lock().unwrap().push(event.kind);
    }
    fn await_typed_answer(&self, _: &str) {}
    fn settings(&self) -> crate::ChannelSettings {
        crate::ChannelSettings {
            notices: crate::Notices::in_language(&self.language.lock().unwrap()).unwrap(),
            shows_warnings: true,
            proxies: None,
        }
    }
    fn telegram_menu(&self, limit: usize) -> Option<(Vec<(String, String)>, usize)> {
        let rows = self.telegram_menu_commands(limit)?;
        let hidden = self.rows.lock().unwrap().len().saturating_sub(limit);
        Some((rows, hidden))
    }
    fn telegram_menu_commands(&self, limit: usize) -> Option<Vec<(String, String)>> {
        if let Some((notify, release)) = self.blocked.lock().unwrap().take() {
            notify.send(()).unwrap();
            release
                .recv_timeout(std::time::Duration::from_secs(3))
                .unwrap();
        }
        self.caps.lock().unwrap().push(limit);
        Some(
            self.rows
                .lock()
                .unwrap()
                .iter()
                .take(limit)
                .cloned()
                .collect(),
        )
    }
}

#[tokio::test]
async fn menu_scope_language_and_forum_retries_match_hermes() {
    for (input, expected) in cases::<Value, Value>("menu") {
        let peer = Peer::new(&input).await;
        let gateway = Arc::new(Commands::default());
        *gateway.rows.lock().unwrap() = serde_json::from_value(input["rows"].clone()).unwrap();
        let channel = peer.channel(&input, gateway.clone());
        let api = Api::new(&channel.core.settings, None).await.unwrap();
        for action in input["actions"].as_array().unwrap() {
            if let Some(rows) = action.get("rows") {
                *gateway.rows.lock().unwrap() = serde_json::from_value(rows.clone()).unwrap();
            }
            *gateway.language.lock().unwrap() =
                action["language"].as_str().unwrap_or("en").to_owned();
            if let Some(chat) = action["chat"].as_i64() {
                channel
                    .core
                    .forum_menu(&api, chat, action["forum"] != false)
                    .await;
            } else {
                channel.core.register_menu(&api).await;
            }
        }
        assert_eq!(
            json!(*gateway.caps.lock().unwrap()),
            expected["caps"],
            "{input}"
        );
        assert_eq!(json!(peer.take()), expected["calls"], "{input}");
        api.close().await;
        peer.close().await;
    }
}

#[tokio::test]
async fn webhook_probes_follow_renames_and_keep_the_last_good_username() {
    use crate::telegram::{
        entities::Bot,
        runtime::{IDENTITY_TIMEOUT, IDENTITY_TTL, refresh_identity},
    };
    for (input, expected) in cases::<Value, Value>("identity") {
        let peer = Peer::new(&input).await;
        let channel = peer.channel(&input, recorder());
        let api = Api::new(&channel.core.settings, None).await.unwrap();
        let bot = std::sync::Mutex::new(Bot::new(123_456, "ExampleBot"));
        {
            let mut script = peer.state.lock().unwrap();
            script.username = input["handle"].as_str().map(str::to_owned);
            if input["error"] == true {
                script.failures.push_back(json!([504, "Gateway Timeout"]));
            }
        }
        refresh_identity(&api, &bot).await;
        let probes = peer.take();
        assert_eq!(probes[0][0], "getMe");
        assert_eq!(
            json!({
                "handle":bot.into_inner().unwrap().username,"probes":probes.len(),
                "timeout":IDENTITY_TIMEOUT.as_secs(),"delay":IDENTITY_TTL.as_secs()
            }),
            expected
        );
        api.close().await;
        peer.close().await;
    }
}

#[tokio::test]
async fn hermes_menu_reports_scopes_hidden_count_and_forum() {
    let input = json!({"extra":{"command_menu":{"max_commands":1}}});
    let peer = Peer::new(&input).await;
    let gateway = Arc::new(Commands::default());
    *gateway.language.lock().unwrap() = "en".into();
    *gateway.rows.lock().unwrap() = vec![("a".into(), "A".into()), ("b".into(), "B".into())];
    let channel = peer.channel(&input, gateway);
    let api = Api::new(&channel.core.settings, None).await.unwrap();
    crate::testing::Log::start();
    channel.core.register_menu(&api).await;
    channel.core.forum_menu(&api, -200, true).await;
    let logs = crate::testing::Log::lines();
    assert_eq!(
        logs.iter()
            .filter(|l| l.contains("set_my_commands OK for scope BotCommandScope"))
            .count(),
        3
    );
    assert!(
        logs.iter()
            .any(|l| l.contains("1 commands registered, 1 hidden (over 1 limit)"))
    );
    assert!(
        logs.iter()
            .any(|l| l.ends_with("Lazy-registered 1 commands for forum chat -200"))
    );
    api.close().await;
    peer.close().await;
}

#[tokio::test]
async fn hermes_menu_discovery_yields_and_concurrent_forums_publish_once() {
    let input = json!({});
    let peer = Peer::new(&input).await;
    let gateway = Arc::new(Commands::default());
    *gateway.language.lock().unwrap() = "en".into();
    let channel = peer.channel(&input, gateway.clone());
    let api = Api::new(&channel.core.settings, None).await.unwrap();
    for forum in [false, true] {
        let (notify, entered) = tokio::sync::oneshot::channel();
        let (release, wait) = std::sync::mpsc::channel();
        *gateway.blocked.lock().unwrap() = Some((notify, wait));
        let publish = async {
            if forum {
                tokio::join!(
                    channel.core.forum_menu(&api, -42, true),
                    channel.core.forum_menu(&api, -42, true)
                );
            } else {
                channel.core.register_menu(&api).await;
            }
        };
        tokio::join!(publish, async {
            entered.await.unwrap();
            release.send(()).unwrap();
        });
        let calls = peer.take();
        assert_eq!(calls.len(), if forum { 1 } else { 3 });
        if forum {
            assert_eq!(
                serde_json::from_str::<Value>(calls[0][1]["scope"].as_str().unwrap()).unwrap()["chat_id"],
                -42
            );
        }
    }
    api.close().await;
    peer.close().await;
}

#[tokio::test]
async fn hermes_forum_menu_skips_contact_dice_and_edited_text() {
    let input = json!({"env":{"TELEGRAM_ALLOWED_USERS":"42"}});
    let peer = Peer::new(&input).await;
    let gateway = Arc::new(Commands::default());
    *gateway.language.lock().unwrap() = "en".into();
    let channel = peer.channel(&input, gateway.clone());
    channel.connect(false).await.unwrap();
    for (id, key, mut message, register) in [
        (
            100,
            "message",
            json!({"dice":{"emoji":"🎲","value":2}}),
            false,
        ),
        (
            101,
            "message",
            json!({"contact":{"first_name":"Ada","phone_number":"123"}}),
            false,
        ),
        (
            102,
            "edited_message",
            json!({"text":"edit","edit_date":1_700_000_001}),
            false,
        ),
        (103, "message", json!({"text":"hello"}), true),
        (
            104,
            "edited_message",
            json!({"text":"/help","entities":[{"type":"bot_command","offset":0,"length":5}],"edit_date":1_700_000_001}),
            true,
        ),
    ] {
        message["message_id"] = json!(id);
        message["date"] = json!(1_700_000_000);
        message["chat"] = json!({"id":-id,"type":"supergroup","title":"test","is_forum":true});
        message["from"] = json!({"id":42,"is_bot":false,"first_name":"Ada"});
        peer.state
            .lock()
            .unwrap()
            .updates
            .push_back(vec![json!({"update_id":id,(key):message})]);
        tokio::time::timeout(std::time::Duration::from_secs(4), async {
            while gateway.received.lock().unwrap().is_empty() {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        gateway.received.lock().unwrap().clear();
        assert_eq!(peer.take().iter().any(|call|call[0]=="setMyCommands" && serde_json::from_str::<Value>(call[1]["scope"].as_str().unwrap()).unwrap()["chat_id"] == -id),register,"{id}");
    }
    channel.disconnect().await;
    peer.close().await;
}
