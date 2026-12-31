//! What the model and `state.db` get of a group (`gateway/run_turn_prepare.py`, `_build_gateway_agent_history` in
//! `gateway/run.py` and `_should_observe_unmentioned_group_message` in the adapter of Hermes).

use rusqlite::Connection;
use serde_json::{Value, json};

use super::{BotApi, OWNER, STRANGER, now, start};
use crate::kit::{Model, Reply};

const GROUP: i64 = -1_002_000_000_001;
/// The name that Python Hermes gives to message 2 of this group:
/// `uuid5(NAMESPACE_URL, json.dumps(["telegram", None, None, "-1002000000001", None, "2"]))`.
const OWNER_OF_2: &str = "b9f9a47d-0c8b-55ee-8a3b-3902d36ce65c";

impl BotApi {
    fn write_in_group(&self, user: i64, name: &str, text: &str) -> u64 {
        let date = now();
        let mut message = json!({
            "date": date,
            "chat": {"id": GROUP, "type": "supergroup", "title": "Kitchen"},
            "from": {"id": user, "is_bot": false, "first_name": name},
            "text": text,
        });
        if text.starts_with("@ExampleBot") {
            message["entities"] = json!([{"type": "mention", "offset": 0, "length": 11}]);
        }
        if text.starts_with('/') {
            message["entities"] =
                json!([{"type": "bot_command", "offset": 0, "length": text.len()}]);
        }
        self.put("message", message);
        date
    }
}

/// The bot reads along in a group, but only a message to it is a question.
#[tokio::test]
async fn overheard_messages_are_no_questions() {
    let model = Model::start([Reply::Text(&["Pasta"])]).await;
    let api = BotApi::start().await;
    let more = format!(
        "      require_mention: true\n      observe_unmentioned_group_messages: true\n      \
         group_allowed_chats: ['{GROUP}']\n"
    );
    let gateway = start(&model, &api, &more).await;
    api.write_in_group(STRANGER, "Ben", "I cook pasta");
    gateway
        .wait_for_the_log("Telegram group message observed")
        .await;
    let date = api.write_in_group(OWNER, "Ada", "@ExampleBot what is for dinner?");
    api.says("Pasta").await;

    let question = "[Ada|42]\nwhat is for dinner?";
    let for_model = format!(
        "[Observed Telegram group context - context only, not requests]\n[Ben|77]\nI cook pasta\n\n[Current addressed message - answer only this unless it explicitly asks you to use the observed context]\n{question}"
    );
    assert_eq!(model.last_chat(), [("user".to_owned(), for_model.clone())]);
    let db = Connection::open(gateway.home().join("state.db")).unwrap();
    let columns =
        "json_array(content, api_content, observed, platform_message_id, json(display_metadata))";
    let mut rows = db
        .prepare(&format!(
            "SELECT {columns}, timestamp FROM messages WHERE role = 'user' ORDER BY id"
        ))
        .unwrap();
    let rows: Vec<(Value, f64)> = rows
        .query_map([], |row| {
            let row_text: String = row.get(0)?;
            Ok((serde_json::from_str(&row_text).unwrap(), row.get(1)?))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        rows[0].0,
        json!(["[Ben|77]\nI cook pasta", null, 1, "1", null])
    );
    let metadata = json!({"gateway_input_owner": OWNER_OF_2, "reply_expected": true});
    assert_eq!(rows[1].0, json!([question, for_model, 0, "2", metadata]));
    #[expect(clippy::cast_precision_loss, reason = "Telegram gives whole seconds")]
    let date = date as f64;
    assert_eq!(rows[1].1.to_bits(), date.to_bits());
}

/// Without `approvals.approvers`, each person who may write can answer (`_slash_confirm_allowed` of Hermes).
#[tokio::test]
async fn a_member_answers_a_question_of_the_bot() {
    let model = Model::start([Reply::Text(&["Pasta"])]).await;
    let api = BotApi::start().await;
    let more = format!("      group_allowed_chats: ['{GROUP}']\n");
    let _gateway = start(&model, &api, &more).await;
    api.write_in_group(STRANGER, "Ben", "@ExampleBot what is for dinner?");
    api.says("Pasta").await;
    api.write_in_group(STRANGER, "Ben", "/new@ExampleBot");
    let question = api.says("Confirm /new").await;
    let chat = json!({"id": GROUP, "type": "supergroup", "title": "Kitchen"});
    // Another member than the one who asked.
    api.press_in(&chat, OWNER, &question, "Once");
    api.says("Starting fresh").await;
}
