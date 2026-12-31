//! `/topic`: a direct chat with topics.
//!
//! The rules are those of `gateway/run_topics.py`, `gateway/slash_commands_session.py` and
//! `gateway/run_turn_prepare.py` of Hermes v1.0.8.

use rusqlite::{Connection, Row};
use serde_json::json;

use super::{BotApi, OWNER, start};
use crate::kit::{A_MOMENT, Gateway, Model, Reply, soon};

/// The owner of the bot turned on topics with `@BotFather`.
async fn with_topics() -> BotApi {
    let api = BotApi::start().await;
    api.says_of_itself(true);
    api
}

impl BotApi {
    fn says_of_itself(&self, has_topics: bool) {
        let me = json!({"has_topics_enabled": has_topics, "allows_users_to_create_topics": true});
        self.script.lock().unwrap().me = me;
    }

    pub(super) fn count(&self, part: &str) -> usize {
        let texts = self.texts();
        texts.iter().filter(|text| text.contains(part)).count()
    }
}

fn chat(texts: &[(&str, &str)]) -> Vec<(String, String)> {
    let owned = |(role, text): &(&str, &str)| ((*role).to_owned(), (*text).to_owned());
    texts.iter().map(owned).collect()
}

pub(super) async fn ready(model: &Model, more: &str) -> (BotApi, Gateway) {
    let api = with_topics().await;
    let gateway = start(model, &api, more).await;
    (api, gateway)
}

const LOBBY: &str = "This main chat is reserved for system commands.";

/// The main chat takes no questions, and its reminder does not come for each message.
#[tokio::test]
async fn the_main_chat_only_takes_commands() {
    let model = Model::start([]).await;
    let (api, _gateway) = ready(&model, "").await;
    api.write(OWNER, "/topic");
    let status = api.says("Telegram multi-session topics are enabled.").await;
    assert!(
        status["text"]
            .as_str()
            .unwrap()
            .contains("No previous unlinked Telegram sessions found")
    );
    api.write(OWNER, "Hello");
    api.says(LOBBY).await;
    api.write(OWNER, "Hello?");
    api.write(OWNER, "/new");
    api.says("To start a new parallel ferrmes chat").await;
    assert_eq!(api.count(LOBBY), 1);
    api.write(OWNER, "/topic off");
    api.says("Multi-session topic mode is now OFF").await;
    api.write(OWNER, "/topic off");
    api.says("is not currently enabled for this chat").await;
    assert_eq!(model.requests().len(), 0);
}

/// Each topic is a chat of its own. A text in the main chat goes on in the last topic.
#[tokio::test]
async fn each_topic_is_a_chat() {
    let model = Model::start([
        Reply::Text(&["One"]),
        Reply::Text(&["Two"]),
        Reply::Text(&["Three"]),
        Reply::Text(&["Four"]),
    ])
    .await;
    let (api, _gateway) = ready(&model, "").await;
    api.write(OWNER, "/topic");
    api.says("topics are enabled").await;
    api.write_in(OWNER, Some(5), "First");
    assert_eq!(api.says("One").await["message_thread_id"], "5");
    api.write_in(OWNER, Some(6), "Second");
    assert_eq!(api.says("Two").await["message_thread_id"], "6");
    assert_eq!(model.last_chat(), chat(&[("user", "Second")]));
    api.write(OWNER, "Third");
    assert_eq!(api.says("Three").await["message_thread_id"], "6");
    let second = [("user", "Second"), ("assistant", "Two"), ("user", "Third")];
    assert_eq!(model.last_chat(), chat(&second));
    api.write_in(OWNER, Some(5), "Fourth");
    api.says("Four").await;
    let first = [("user", "First"), ("assistant", "One"), ("user", "Fourth")];
    assert_eq!(model.last_chat(), chat(&first));
}

/// As in Hermes (`_expand_inbound_context_references`), the bot refuses files that are too large outside the topic.
#[tokio::test]
async fn a_refusal_of_files_comes_outside_the_topic() {
    let model = Model::start([]).await;
    let (api, gateway) = ready(&model, "").await;
    for name in ["a.txt", "b.txt"] {
        std::fs::write(gateway.home().with_file_name(name), "x".repeat(270_000)).unwrap();
    }
    api.write(OWNER, "/topic");
    api.says("topics are enabled").await;
    api.write_in(OWNER, Some(5), "Read @file:a.txt and @file:b.txt");
    let refusal = api.says("@ context injection refused").await;
    assert_eq!(refusal.get("message_thread_id"), None);
    assert_eq!(model.requests().len(), 0);
    let file = Connection::open(gateway.home().join("state.db")).unwrap();
    let ended = "SELECT status, outcome FROM session_admissions";
    soon(async {
        let read = |row: &Row<'_>| Ok((row.get(0)?, row.get(1)?));
        let done = ("terminal".to_owned(), Some("completed".to_owned()));
        while file.query_row(ended, [], read).unwrap() != done {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
}

/// `/title` also names the topic. `/new` gives the topic a new chat, and the next message goes to that one.
#[tokio::test]
async fn new_and_title_change_the_topic() {
    let model = Model::start([Reply::Text(&["One"]), Reply::Text(&["Two"])]).await;
    let more = "approvals:\n  destructive_slash_confirm: false\n";
    let (api, _gateway) = ready(&model, more).await;
    api.write(OWNER, "/topic");
    api.says("topics are enabled").await;
    api.write_in(OWNER, Some(5), "First");
    api.says("One").await;
    api.write_in(OWNER, Some(5), "/title Garden   plans");
    api.says("Session title set: *Garden plans*").await;
    let renamed = api.call("editForumTopic").await;
    assert_eq!(renamed["message_thread_id"], "5");
    assert_eq!(renamed["name"], "Garden plans");
    api.write_in(OWNER, Some(5), "/topic");
    api.says("Session: Garden plans").await;
    api.write_in(OWNER, Some(5), "/new");
    api.says("Started a new ferrmes session in this topic.")
        .await;
    api.write_in(OWNER, Some(5), "Second");
    api.says("Two").await;
    assert_eq!(model.last_chat(), chat(&[("user", "Second")]));
}

/// A chat from before `/topic` goes on in the topic where the person wants it.
#[tokio::test]
async fn an_earlier_chat_goes_on_in_a_topic() {
    let model = Model::start([Reply::Text(&["One"]), Reply::Text(&["Two"])]).await;
    let (api, _gateway) = ready(&model, "").await;
    api.write(OWNER, "First");
    api.says("One").await;
    api.write(OWNER, "/topic");
    let status = api.says("Previous unlinked sessions:").await;
    let status = status["text"].as_str().unwrap().replace('\\', "");
    let example = status.rsplit("Send /topic ").next().unwrap();
    let id = example.split_whitespace().next().unwrap();
    api.write(OWNER, &format!("/topic {id}"));
    api.says("first create or open a Telegram topic").await;
    api.write_in(OWNER, Some(5), "/topic nothing");
    api.says("Session not found: nothing").await;
    api.write_in(OWNER, Some(5), &format!("/topic {id}"));
    let restored = api.says("Session restored: ").await;
    assert!(
        restored["text"]
            .as_str()
            .unwrap()
            .ends_with("Last ferrmes message:\nOne")
    );
    api.write_in(OWNER, Some(6), &format!("/topic {id}"));
    api.says("already linked to another Telegram topic").await;
    api.write_in(OWNER, Some(5), "Second");
    api.says("Two").await;
    let whole = [("user", "First"), ("assistant", "One"), ("user", "Second")];
    assert_eq!(model.last_chat(), chat(&whole));
}

/// Without the switch at `@BotFather`, a picture shows where it is, but not each time.
#[tokio::test]
async fn a_bot_without_topics_says_how_to_get_them() {
    let model = Model::start([Reply::Text(&["One"])]).await;
    let (api, _gateway) = ready(&model, "").await;
    api.says_of_itself(false);
    for _ in 0..2 {
        api.write(OWNER, "/topic");
    }
    api.write(OWNER, "Hello");
    api.says("One").await;
    assert_eq!(
        api.count("Telegram topics are not enabled for this bot yet."),
        2
    );
    assert_eq!(api.calls("sendPhoto").len(), 1);
}

/// `dm_topic_auto_transfer`: a text in the main chat gets a topic of its own.
#[tokio::test]
async fn a_text_in_the_main_chat_can_get_a_new_topic() {
    let model = Model::start([Reply::Text(&["One"])]).await;
    let api = with_topics().await;
    let more = "telegram:\n  extra:\n    dm_topic_auto_transfer: true\n";
    let _gateway = start(&model, &api, more).await;
    api.write(OWNER, "/topic");
    api.says("topics are enabled").await;
    api.write(OWNER, "First");
    assert_eq!(api.says("One").await["message_thread_id"], "9");
    assert_eq!(api.calls("createForumTopic")[0]["name"], "ferrmes Chat");
}
