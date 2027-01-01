//! A PTB button tap resolves a gateway record before the card is edited.

use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;

use crate::{
    ApprovalAnswer, Channel, ChannelSettings, ChatKind, Gateway, MessageEvent, Notices, Picker,
    Recipient,
    telegram::{api::Api, runtime::Link},
};

use super::{cases, peer::Peer, wire::card};

struct Resolver {
    expired: bool,
    answers: Mutex<Vec<Value>>,
    reply: Option<String>,
}

fn refusal(actor: &str) -> Option<String> {
    (actor == "43").then(|| "Only Ada".to_owned())
}

fn label(choice: ApprovalAnswer) -> &'static str {
    match choice {
        ApprovalAnswer::Once => "once",
        ApprovalAnswer::Always => "always",
        ApprovalAnswer::Session => "session",
        ApprovalAnswer::Deny => "deny",
    }
}

impl Gateway for Resolver {
    fn settings(&self) -> ChannelSettings {
        ChannelSettings {
            notices: Notices::in_language("en").unwrap(),
            shows_warnings: true,
            proxies: None,
        }
    }
    fn handle_message(&self, _: MessageEvent) {}
    fn is_sender_authorized(&self, user: &str, _: ChatKind, _: &str) -> Option<bool> {
        Some(user != "41")
    }
    fn resolve_approval(
        &self,
        session: &str,
        request: Option<&str>,
        actor: &str,
        choice: ApprovalAnswer,
    ) -> Result<bool, String> {
        if let Some(text) = refusal(actor) {
            return Err(text);
        }
        self.answers.lock().unwrap().push(json!([
            "approval",
            session,
            request,
            label(choice),
            actor
        ]));
        Ok(!self.expired)
    }
    fn resolve_slash_confirm(
        &self,
        session: &str,
        id: &str,
        actor: &str,
        choice: ApprovalAnswer,
    ) -> Result<Option<String>, String> {
        if let Some(text) = refusal(actor) {
            return Err(text);
        }
        let name = if choice == ApprovalAnswer::Deny {
            "cancel"
        } else {
            label(choice)
        };
        self.answers
            .lock()
            .unwrap()
            .push(json!(["confirm", session, id, name]));
        Ok(self.reply.clone())
    }
    fn question_refusal(&self, _: &str, actor: &str) -> Option<String> {
        refusal(actor)
    }
    fn question_pending(&self, _: &str) -> bool {
        !self.expired
    }
    fn resolve_question(&self, _: &str, id: &str, _: &str, answer: &str) -> bool {
        self.answers
            .lock()
            .unwrap()
            .push(json!(["question", id, answer]));
        !self.expired
    }
    fn await_typed_answer(&self, id: &str) {
        self.answers.lock().unwrap().push(json!(["typed", id]));
    }
    fn try_await_typed_answer(&self, id: &str) -> bool {
        self.await_typed_answer(id);
        !self.expired
    }
}

#[tokio::test]
async fn keyboard_authorization_expiry_and_toggles_follow_the_ptb_handler() {
    for (mut input, expected) in cases::<Value, Value>("callback") {
        let peer = Peer::new(&input).await;
        let gateway = Arc::new(Resolver {
            expired: input["expired"] == true,
            answers: Mutex::default(),
            reply: input["reply"].as_str().map(str::to_owned),
        });
        let channel = peer.channel(&input, gateway.clone());
        channel.core.controls.seed(400);
        let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
        channel.live.send_replace(Link::Live(Arc::clone(&api)));
        input["choices"] = json!(["Red <x>", "Blue", "☀️"]);
        card(
            &channel,
            &Recipient::chat("-12"),
            &input,
            input["op"].as_str().unwrap(),
            "Prompt".to_owned(),
        )
        .await
        .unwrap();
        for (i, tap) in input["taps"].as_array().unwrap().iter().enumerate() {
            let mut query = json!({
                "id":format!("tap-{i}"),"chat_instance":"chat","data":tap[0],
                "from":{"id":tap[1],"first_name":"Sam <S>","is_bot":false}
            });
            if input["no_message"] != true {
                query["message"] = json!({"message_id":input["message_id"].as_i64().unwrap_or(211),"date":1_700_000_000,
                    "chat":{"id":-12,"type":"supergroup","title":"Sample"},"text":"Prompt <X>"});
            }
            channel.core.callback(&api, &query).await;
        }
        assert_eq!(
            json!(*gateway.answers.lock().unwrap()),
            expected["answers"],
            "{input}"
        );
        let calls = peer.take();
        for (index, item) in calls.iter().enumerate() {
            assert_eq!(item, &expected["calls"][index], "{input} call {index}");
        }
        assert_eq!(
            calls.len(),
            expected["calls"].as_array().unwrap().len(),
            "{input}"
        );
        api.close().await;
        peer.close().await;
    }
}

struct Choices {
    picks: Mutex<Vec<Value>>,
    /// The title and text for each model that Hermes asks about first.
    warnings: Value,
    answer: Result<String, String>,
}

impl Picker for Choices {
    fn refusal(&self, actor: &str) -> Option<String> {
        (actor != "42").then(|| "Only Ada can answer this approval.".to_owned())
    }

    fn warning(&self, _: &str, model: &str) -> Option<(String, String)> {
        let warning = &self.warnings[model];
        Some((
            warning[0].as_str()?.to_owned(),
            warning[1].as_str()?.to_owned(),
        ))
    }

    fn pick<'p>(
        &'p self,
        provider: Option<&'p str>,
        value: &'p str,
    ) -> BoxFuture<'p, Result<String, String>> {
        self.picks.lock().unwrap().push(json!([value, provider]));
        Box::pin(async { self.answer.clone() })
    }
}

/// The cards of `/model` and `/reasoning`, by the adapter of Hermes: who may tap, wrong and old
/// taps, pages, warnings and the text that takes the place of the card.
#[tokio::test]
async fn pickers_do_what_hermes_does_for_each_tap() {
    for (input, expected) in cases::<Value, Value>("pickers") {
        let peer = Peer::new(&input).await;
        let gateway = Arc::new(Resolver {
            expired: false,
            answers: Mutex::default(),
            reply: None,
        });
        let channel = peer.channel(&input, gateway);
        let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
        channel.live.send_replace(Link::Live(Arc::clone(&api)));
        let choices = Arc::new(Choices {
            picks: Mutex::default(),
            warnings: expected["warnings"].clone(),
            answer: if input["fails"] == true {
                Err("server *gone*".to_owned())
            } else {
                Ok("Now *new*.".to_owned())
            },
        });
        let to = Recipient::chat("-12");
        let cards = input["cards"].as_i64().unwrap_or(1);
        let mut error = Value::Null;
        for _ in 0..cards {
            let sent = if let Some(items) = input["choices"].as_array() {
                let title = "🧠 **Which one?**";
                channel
                    .send_choice_picker(&to, title, items.clone(), choices.clone())
                    .await
            } else {
                let providers = input["providers"].as_array().unwrap().clone();
                let model = input["model"].as_str().unwrap_or("small");
                channel
                    .send_model_picker(&to, providers, model, "Custom endpoint", choices.clone())
                    .await
            };
            error = sent.err().map_or(Value::Null, |error| error.text.into());
        }
        assert_eq!(error, expected["error"], "{input}");
        for (i, tap) in input["taps"].as_array().unwrap().iter().enumerate() {
            let mut query = json!({
                "id":format!("tap-{i}"),"chat_instance":"chat","data":tap[0],
                "from":{"id":tap[1],"first_name":"Sam","is_bot":false}
            });
            if input["no_message"] != true {
                query["message"] = json!({
                    "message_id":input["message_id"].as_i64().unwrap_or(210 + cards),
                    "date":1_700_000_000,"text":"Card",
                    "chat":{"id":-12,"type":"supergroup","title":"Sample"}});
                for (key, value) in input["place"].as_object().into_iter().flatten() {
                    query["message"][key] = value.clone();
                }
            }
            channel.core.callback(&api, &query).await;
        }
        assert_eq!(
            json!(*choices.picks.lock().unwrap()),
            expected["picks"],
            "{input}"
        );
        assert_eq!(json!(peer.take()), expected["calls"], "{input}");
        api.close().await;
        peer.close().await;
    }
}

/// `_handle_model_picker_callback` of Hermes: a chat has one card, the newest. A tap on an older one, still on its way,
/// does not bring that one back.
#[tokio::test]
async fn a_slow_tap_on_an_old_picker_leaves_the_newer_one() {
    let input = json!({});
    let peer = Peer::new(&input).await;
    let gateway = Arc::new(Resolver {
        expired: false,
        answers: Mutex::default(),
        reply: None,
    });
    let channel = peer.channel(&input, gateway);
    let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
    channel.live.send_replace(Link::Live(Arc::clone(&api)));
    let picks = Arc::new(Choices {
        picks: Mutex::default(),
        warnings: Value::Null,
        answer: Ok("Now *new*.".to_owned()),
    });
    let show = async || {
        let row = json!({"slug": "custom", "name": "Custom endpoint", "models": ["small", "big"]});
        let to = Recipient::chat("-12");
        let sent = channel
            .send_model_picker(&to, vec![row], "small", "Custom endpoint", picks.clone())
            .await;
        sent.unwrap().message_id.unwrap()
    };
    let tap = async |id: &str, card: &str| {
        let query = json!({
            "id": id, "chat_instance": "chat", "data": "mp:custom",
            "from": {"id": 42, "first_name": "Sam", "is_bot": false},
            "message": {"message_id": card.parse::<i64>().unwrap(), "date": 1_700_000_000, "text": "Card",
                "chat": {"id": -12, "type": "supergroup", "title": "Sample"}},
        });
        channel.core.callback(&api, &query).await;
    };
    let edited = || {
        let state = peer.state.lock().unwrap();
        let edits = state.calls.iter();
        let edits = edits.filter(|call| call[0] == "editMessageText");
        Vec::from_iter(edits.map(|call| call[1]["message_id"].as_str().unwrap().to_owned()))
    };
    let old = show().await;
    let gate = Arc::new(tokio::sync::Notify::new());
    peer.state.lock().unwrap().edit_gate = Some(Arc::clone(&gate));
    let (new, ()) = tokio::join!(
        async {
            while edited().is_empty() {
                tokio::task::yield_now().await;
            }
            let new = show().await;
            gate.notify_one();
            new
        },
        tap("old", &old),
    );
    tap("new", &new).await;
    assert_eq!(edited(), [old, new]);
    api.close().await;
    peer.close().await;
}

#[tokio::test]
async fn hermes_vault_replies_are_author_bound_deleted_and_retired() {
    use std::time::Duration;
    let input = json!({});
    let peer = Peer::new(&input).await;
    let gateway = Arc::new(Resolver {
        expired: false,
        answers: Mutex::default(),
        reply: None,
    });
    let channel = peer.channel(&input, gateway);
    let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
    channel.live.send_replace(Link::Live(api.clone()));
    let to = Recipient::chat("-12");
    let answers = Arc::new(Mutex::new(Vec::new()));
    for timeout in [Duration::ZERO, Duration::from_secs(60)] {
        let answers = answers.clone();
        channel
            .send_vault_code_prompt(
                &to,
                "example.test",
                "<hint>",
                "42",
                move |code| {
                    answers.lock().unwrap().push(code.to_owned());
                    true
                },
                timeout,
            )
            .await
            .unwrap();
        if timeout.is_zero() {
            tokio::time::timeout(Duration::from_secs(3), async {
                while !peer
                    .state
                    .lock()
                    .unwrap()
                    .calls
                    .iter()
                    .any(|call| call[0] == "editMessageText")
                {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
        }
    }
    let calls = peer.take();
    assert!(
        calls[0][1]["text"]
            .as_str()
            .unwrap()
            .contains("&lt;hint&gt;")
    );
    assert!(
        calls[1][1]["text"]
            .as_str()
            .unwrap()
            .contains("request has ended")
    );
    let mut msg = json!({"message_id":900,"chat":{"id":-12,"type":"supergroup"},"from":{"id":43},"text":"  synthetic  ","reply_to_message":{"message_id":213}});
    assert!(!channel.core.consume_vault_code_reply(&api, &msg).await);
    assert_eq!(peer.take(), Vec::<Value>::new());
    msg["from"]["id"] = json!(42);
    msg["reply_to_message"]["message_id"] = json!(211);
    assert!(channel.core.consume_vault_code_reply(&api, &msg).await);
    assert!(answers.lock().unwrap().is_empty());
    msg["reply_to_message"]["message_id"] = json!(213);
    assert!(channel.core.consume_vault_code_reply(&api, &msg).await);
    assert!(channel.core.consume_vault_code_reply(&api, &msg).await);
    assert_eq!(*answers.lock().unwrap(), ["synthetic"]);
    let calls = peer.take();
    assert_eq!(
        calls
            .iter()
            .map(|v| v[0].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "deleteMessage",
            "sendMessage",
            "deleteMessage",
            "editMessageText",
            "deleteMessage",
            "sendMessage"
        ]
    );
    assert!(
        calls[3][1]["text"]
            .as_str()
            .unwrap()
            .ends_with("✓ Code submitted")
    );
    assert!(!serde_json::to_string(&calls).unwrap().contains("synthetic"));
    peer.close().await;
}
