//! A PTB button tap resolves a gateway record before the card is edited.

use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

use crate::{
    ApprovalAnswer, ChannelSettings, ChatKind, Gateway, MessageEvent, Notices, Recipient,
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
