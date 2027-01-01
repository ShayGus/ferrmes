//! What only a failure, a second gateway or an older installation reaches.
//!
//! The rules are those of `gateway/stream_consumer.py`, `gateway/run_turn_final_reconcile.py`,
//! `gateway/delivery_ledger.py` and `gateway/run_startup.py` of Hermes v1.0.8.

use axum::http::StatusCode;
use rusqlite::Connection;
use rustix::process::Signal;
use serde_json::json;

use super::{BotApi, OWNER, TOKEN, command, replies::PHOTO, start, start_with, topics};
use crate::kit::{self, A_MOMENT, Gateway, Model, Reply, soon};

const IN_ONE_MESSAGE: &str =
    "streaming:\n  enabled: true\n  transport: edit\n  edit_interval: 0.05\n";

impl BotApi {
    fn set(&self, change: impl FnOnce(&mut super::Script)) {
        change(&mut self.script.lock().unwrap());
    }
}

/// Telegram takes no last change of the message, so the answer comes as a new one and the old one goes away.
#[tokio::test]
async fn an_answer_that_cannot_change_any_more_comes_as_a_new_message() {
    let model = Model::start([Reply::Held(vec!["All is well.".to_owned()])]).await;
    let api = BotApi::start().await;
    let _gateway = start(&model, &api, IN_ONE_MESSAGE).await;
    api.write(OWNER, "How is it?");
    let first = api.says("All is well.").await;
    api.set(|script| script.flood_on = Some(("editMessageText", 1)));
    model.go_on();
    api.says_times(2, "All is well.").await;
    let gone = api.call("deleteMessage").await;
    assert_eq!(gone["message_id"], first["sent"].to_string());
}

/// Telegram takes no new message either. Then the first one changes after the pause that Telegram wants.
#[tokio::test]
async fn an_answer_waits_when_telegram_takes_nothing() {
    let model = Model::start([Reply::Halves("All is", " well.")]).await;
    let api = BotApi::start().await;
    let gateway = start(&model, &api, IN_ONE_MESSAGE).await;
    api.write(OWNER, "How is it?");
    api.says("All is").await;
    api.set(|script| {
        script.flood_on = Some(("editMessageText", 1));
        script.status_on_text = Some(("well.".to_owned(), StatusCode::BAD_REQUEST));
    });
    model.go_on();
    gateway
        .wait_for_the_log("final edit flood-refused, retrying in 1s")
        .await;
    api.set(|script| {
        script.flood_on = None;
        script.status_on_text = None;
    });
    gateway.wait_for_the_log("Finished streamed preview").await;
}

/// The chat has only the start of the first word, and the message cannot change. The whole answer takes its place.
#[tokio::test]
async fn the_whole_answer_takes_the_place_of_a_fragment() {
    let model = Model::start([Reply::Halves("Watermel", "ons need a lot of water.")]).await;
    let api = BotApi::start().await;
    let _gateway = start(&model, &api, IN_ONE_MESSAGE).await;
    api.refuse(Some(("editMessageText", StatusCode::BAD_REQUEST)));
    api.write(OWNER, "What now?");
    let first = api.says("Watermel").await;
    model.go_on();
    api.says("Watermelons need a lot of water.").await;
    let gone = api.call("deleteMessage").await;
    assert_eq!(gone["message_id"], first["sent"].to_string());
}

#[tokio::test]
async fn the_next_call_of_a_tool_goes_into_the_same_message() {
    let call = |text: &str| Reply::Calls {
        text: String::new(),
        calls: vec![(
            "terminal".to_owned(),
            // The list changes only 1.5 seconds after it came, and it came up to a second after its call.
            json!({"command": format!("echo {text}; sleep 3")}).to_string(),
        )],
    };
    let model = Model::start([call("one"), call("two"), Reply::Text(&["Finished"])]).await;
    let api = BotApi::start().await;
    let _gateway = start(&model, &api, "display:\n  tool_progress: all\n").await;
    api.write(OWNER, "Work");
    let list = api.says("echo one").await;
    let change = api.call("editMessageText").await;
    assert_eq!(change["message_id"], list["sent"].to_string());
    let text = change["text"].as_str().unwrap();
    assert!(
        text.contains("echo one") && text.contains("echo two"),
        "{text}"
    );
    api.says("Finished").await;
}

/// An answer that Telegram refused comes half a minute later, in its topic.
#[tokio::test]
async fn a_refused_answer_comes_later_in_its_topic() {
    let model = Model::start([Reply::Text(&["All is well."])]).await;
    let (api, gateway) = topics::ready(&model, "").await;
    api.write(OWNER, "/topic");
    api.says("topics are enabled").await;
    let refusal = ("All is well.".to_owned(), StatusCode::BAD_REQUEST);
    api.set(|script| script.status_on_text = Some(refusal));
    api.write_in(OWNER, Some(5), "How is it?");
    gateway.wait_for_the_log("Failed to deliver response").await;
    api.set(|script| script.status_on_text = None);
    let answer = api.says("Recovered reply").await;
    assert_eq!(answer["message_thread_id"], "5");
}

/// A topic that the person deleted has no chat any more.
#[tokio::test]
async fn a_deleted_topic_loses_its_chat() {
    let model = Model::start([Reply::Text(&["One"]), Reply::Text(&["Two"])]).await;
    let (api, gateway) = topics::ready(&model, "").await;
    api.write(OWNER, "/topic");
    api.says("topics are enabled").await;
    api.write_in(OWNER, Some(5), "First");
    api.says("One").await;
    let file = Connection::open(gateway.home().join("state.db")).unwrap();
    let topics = || -> i64 {
        let count = "SELECT COUNT(*) FROM telegram_dm_topic_bindings";
        file.query_row(count, [], |row| row.get(0)).unwrap()
    };
    assert_eq!(topics(), 1);
    api.set(|script| script.without_topic = true);
    api.write_in(OWNER, Some(5), "Second");
    gateway
        .wait_for_the_log("Pruned stale Telegram DM topic binding chat=42 thread=5")
        .await;
    assert_eq!(topics(), 0);
}

/// Without buttons, a question about a command that is too long for the chat shows only its start, and takes no yes.
#[tokio::test]
async fn a_very_long_command_can_only_be_refused() {
    let words = "\necho one".repeat(4000);
    let arguments = json!({"command": format!("rm -rf one{words}")}).to_string();
    let calls = vec![("terminal".to_owned(), arguments)];
    let text = String::new();
    let model = Model::start([Reply::Calls { text, calls }, Reply::Text(&["Kept"])]).await;
    let api = BotApi::start().await;
    api.set(|script| script.refuses_cards = true);
    let _gateway = start(&model, &api, "approvals:\n  mode: manual\n").await;
    api.write(OWNER, "Remove it");
    api.says("so only Deny is offered").await;
    api.write(OWNER, "/deny");
    api.says("Kept").await;
}

/// `--replace` ends the gateway of another home that has the same bot.
#[tokio::test]
async fn a_gateway_takes_the_bot_from_another_home() {
    let model = Model::start([Reply::Text(&["From the second"])]).await;
    let (old, new) = (BotApi::start().await, BotApi::start().await);
    let mut first = start(&model, &old, "").await;
    // A gateway that names no profile is the one of its home.
    let mut again = kit::command_with_umask(first.home(), "077", false);
    let locks = first.home().with_file_name("locks");
    again
        .env("HERMES_GATEWAY_LOCK_DIR", &locks)
        .env("HERMES_TELEGRAM_DISABLE_FALLBACK_IPS", "1");
    first.start_again_as(again).await;
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    std::fs::create_dir(&home).unwrap();
    let config = std::fs::read_to_string(first.home().join("config.yaml")).unwrap();
    let config = config.replace(&old.base_url, &new.base_url);
    std::fs::write(home.join("config.yaml"), config).unwrap();
    std::fs::copy(first.home().join(".env"), home.join(".env")).unwrap();
    let process = command(&home)
        .env("HERMES_GATEWAY_LOCK_DIR", locks)
        .arg("--replace")
        .spawn()
        .unwrap();
    let second = Gateway::of(folder, home, process);
    second.wait_for_the_log("✓ telegram connected").await;
    first.wait().await;
    new.write(OWNER, "Who is there?");
    new.says("From the second").await;
}

/// The settings changed during a turn that took too long. What it does then shows through the next connection.
#[tokio::test]
async fn a_turn_goes_on_in_the_next_connection() {
    let folder = tempfile::tempdir().unwrap();
    let call = |command: &str| Reply::Calls {
        text: String::new(),
        calls: vec![(
            "terminal".to_owned(),
            json!({"command": command}).to_string(),
        )],
    };
    let model = Model::start([
        call("until [ -e go ]; do sleep 0.05; done"),
        call("echo two; sleep 2"),
        Reply::Text(&["Finished"]),
    ])
    .await;
    let api = BotApi::start().await;
    let more = format!(
        "agent:\n  restart_drain_timeout: 0.2\ndisplay:\n  tool_progress: all\nterminal:\n  cwd: {}\n",
        folder.path().display()
    );
    let gateway = start(&model, &api, &more).await;
    api.write(OWNER, "Work");
    api.says("until").await;
    let config = gateway.home().join("config.yaml");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(
        &config,
        format!("{text}telegram:\n  typing_indicator: false\n"),
    )
    .unwrap();
    gateway.wait_for_the_log("✓ telegram disconnected").await;
    std::fs::write(folder.path().join("go"), "").unwrap();
    api.says("echo two").await;
}

#[tokio::test]
async fn the_footer_names_its_chat_app() {
    let model = Model::start([]).await;
    let api = BotApi::start().await;
    let _gateway = start(&model, &api, "").await;
    api.write(OWNER, "/footer status");
    let status = api.says("Runtime footer").await;
    let status = status["text"].as_str().unwrap().replace('\\', "");
    assert!(status.ends_with("Platform: `telegram`"), "{status}");
}

/// The last text of each message that has this part.
fn messages_with(api: &BotApi, part: &str) -> Vec<String> {
    let mut messages = Vec::new();
    for (method, call) in &api.script.lock().unwrap().calls {
        let text = call["text"].as_str().unwrap_or_default().to_owned();
        let changed = |message: &&mut (String, String)| call["message_id"] == message.0;
        match method.as_str() {
            "sendMessage" => messages.push((call["sent"].to_string(), text)),
            "editMessageText" => messages.iter_mut().find(changed).unwrap().1 = text,
            _ => (),
        }
    }
    let texts = messages.into_iter().map(|(_, text)| text);
    texts.filter(|text| text.contains(part)).collect()
}

/// Waits until the messages with this part have it so often, and gives them.
async fn grown(api: &BotApi, part: &str, times: usize) -> Vec<String> {
    soon(async {
        loop {
            let messages = messages_with(api, part);
            if messages
                .iter()
                .map(|text| text.matches(part).count())
                .sum::<usize>()
                == times
                && !messages.iter().any(|text| text.contains('▉'))
            {
                return messages;
            }
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await
}

/// Telegram counts units of UTF-16, and takes 4,096 in one message.
#[tokio::test]
async fn a_long_answer_that_grows_fits_its_messages() {
    let answer = format!("{} That is all.", "😀".repeat(3000));
    let model = Model::start([Reply::Held(vec![answer])]).await;
    let api = BotApi::start().await;
    let _gateway = start(&model, &api, IN_ONE_MESSAGE).await;
    api.write(OWNER, "Smile");
    api.says("😀").await;
    model.go_on();
    let messages = grown(&api, "😀", 3000).await;
    let lengths = messages.iter().map(|text| text.encode_utf16().count());
    let lengths = Vec::from_iter(lengths);
    assert!(
        lengths.len() == 2 && lengths.iter().all(|length| *length <= 4096),
        "{lengths:?}"
    );
}

/// A list of tasks goes as a rich message, which takes more than 4,096 units.
#[tokio::test]
async fn a_rich_answer_grows_in_one_message() {
    let (first, rest) = ("- [ ] milk\n".repeat(300), "- [ ] bread\n".repeat(300));
    let model = Model::start([Reply::Halves(first.leak(), rest.leak())]).await;
    let api = BotApi::start().await;
    // The chat gets the rest together with the end.
    let more = format!("      rich_messages: true\n{IN_ONE_MESSAGE}  buffer_threshold: 100000\n")
        .replace("0.05", "30");
    let _gateway = start(&model, &api, &more).await;
    api.write(OWNER, "What do I need?");
    let first = api.says("milk").await;
    model.go_on();
    let last = api.call("editMessageText").await;
    assert_eq!(last["message_id"], first["sent"].to_string());
    let text = last["rich_message"].as_str().unwrap();
    assert_eq!(
        (text.matches("milk").count(), text.matches("bread").count()),
        (300, 300)
    );
}

/// Without a sign at the end of the growing text, the last change only brings the format.
#[tokio::test]
async fn an_answer_gets_its_format_at_the_end() {
    let model = Model::start([Reply::Held(vec!["All is **well**.".to_owned()])]).await;
    let api = BotApi::start().await;
    let _gateway = start(&model, &api, &format!("{IN_ONE_MESSAGE}  cursor: ''\n")).await;
    api.write(OWNER, "How is it?");
    let first = api.says("All is").await;
    model.go_on();
    let last = api.call("editMessageText").await;
    assert_eq!(last["message_id"], first["sent"].to_string());
    assert_eq!(last["text"], "All is *well*\\.");
}

/// A gateway that stopped before the answer arrived can be an older one, which names no profile.
#[tokio::test]
async fn an_answer_of_an_older_gateway_arrives() {
    let model = Model::start([Reply::Text(&["All is well."])]).await;
    let api = BotApi::start().await;
    let mut gateway = start(&model, &api, "").await;
    api.write(OWNER, "How is it?");
    api.says("All is well.").await;
    gateway.send_signal(Signal::TERM);
    gateway.wait().await;
    let file = Connection::open(gateway.home().join("state.db")).unwrap();
    let change = "UPDATE delivery_obligations SET state = 'pending', adapter_profile = NULL";
    assert_eq!(file.execute(change, []).unwrap(), 1);
    gateway.process = command(gateway.home()).spawn().unwrap();
    gateway.wait_for_the_start().await;
    api.says_times(2, "All is well.").await;
}

/// The connection ends while a picture waits for the rest of its album. The next connection takes it, because Telegram
/// does not send it again.
#[tokio::test]
async fn a_picture_goes_over_to_the_next_connection() {
    let model = Model::start([Reply::Text(&["A cat"])]).await;
    let api = BotApi::start().await;
    let variables = format!(
        "TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\n\
         HERMES_TELEGRAM_MEDIA_BATCH_DELAY_SECONDS=300\n"
    );
    let gateway = start_with(&model, &api, &variables, "").await;
    let photo = serde_json::from_str(PHOTO).unwrap();
    api.write_with("photo", &photo, "What is this?");
    api.call("getFile").await;
    api.set(|script| script.is_taken_over = true);
    gateway
        .wait_for_the_log("rebuilding the adapter instead")
        .await;
    assert_eq!(model.requests(), Vec::<serde_json::Value>::new());
    api.set(|script| script.is_taken_over = false);
    api.says("A cat").await;
}

/// A message beside the answer stays in its topic through the message that it belongs to.
#[tokio::test]
async fn a_list_of_tools_answers_its_message_in_a_topic() {
    let call = (
        "terminal".to_owned(),
        json!({"command": "echo one"}).to_string(),
    );
    let text = String::new();
    let calls = Reply::Calls {
        text,
        calls: vec![call],
    };
    let model = Model::start([calls, Reply::Text(&["Finished"])]).await;
    let (api, _gateway) = topics::ready(&model, "display:\n  tool_progress: all\n").await;
    api.write(OWNER, "/topic");
    api.says("topics are enabled").await;
    api.write_in(OWNER, Some(5), "Work");
    let list = api.says("echo one").await;
    assert_eq!(list["message_thread_id"], "5");
    assert_eq!(list["reply_parameters"], r#"{"message_id": 2}"#);
    api.says("Finished").await;
}

/// The tables of the topics come from a Hermes before profiles. The topic goes on with its chat.
#[tokio::test]
async fn a_topic_in_the_tables_of_an_older_hermes_goes_on() {
    let model = Model::start([Reply::Text(&["Buy milk."]), Reply::Text(&["Oat milk."])]).await;
    let (api, mut gateway) = topics::ready(&model, "").await;
    api.write(OWNER, "/topic");
    api.says("topics are enabled").await;
    api.write_in(OWNER, Some(5), "What do I buy?");
    api.says("Buy milk.").await;
    gateway.start_again().await;
    let database = Connection::open(gateway.home().join("state.db")).unwrap();
    database
        .execute_batch(
            "PRAGMA foreign_keys = OFF;
             CREATE TABLE old_mode (chat_id TEXT PRIMARY KEY, user_id TEXT NOT NULL,
                 enabled INTEGER NOT NULL DEFAULT 1, activated_at REAL NOT NULL, updated_at REAL NOT NULL,
                 has_topics_enabled INTEGER, allows_users_to_create_topics INTEGER, capability_checked_at REAL,
                 intro_message_id TEXT, pinned_message_id TEXT);
             INSERT INTO old_mode SELECT chat_id, user_id, enabled, activated_at, updated_at, has_topics_enabled,
                 allows_users_to_create_topics, capability_checked_at, intro_message_id, pinned_message_id
                 FROM telegram_dm_topic_mode;
             DROP TABLE telegram_dm_topic_mode;
             ALTER TABLE old_mode RENAME TO telegram_dm_topic_mode;
             CREATE TABLE old_bindings (chat_id TEXT NOT NULL, thread_id TEXT NOT NULL, user_id TEXT NOT NULL,
                 session_key TEXT NOT NULL, session_id TEXT NOT NULL REFERENCES sessions(id),
                 managed_mode TEXT NOT NULL DEFAULT 'auto', linked_at REAL NOT NULL, updated_at REAL NOT NULL,
                 PRIMARY KEY (chat_id, thread_id));
             INSERT INTO old_bindings SELECT chat_id, thread_id, user_id, session_key, session_id, managed_mode,
                 linked_at, updated_at FROM telegram_dm_topic_bindings;
             DROP TABLE telegram_dm_topic_bindings;
             ALTER TABLE old_bindings RENAME TO telegram_dm_topic_bindings;",
        )
        .unwrap();
    drop(database);
    gateway.start_again().await;
    api.write_in(OWNER, Some(5), "Which milk?");
    api.says("Oat milk.").await;
    let said = model.last_chat().into_iter().map(|(_, text)| text);
    assert_eq!(
        said.collect::<Vec<_>>(),
        ["What do I buy?", "Buy milk.", "Which milk?"]
    );
    let database = Connection::open(gateway.home().join("state.db")).unwrap();
    let profile = "SELECT profile_name FROM telegram_dm_topic_bindings WHERE thread_id = '5'";
    let profile = database.query_row(profile, [], |row| row.get::<_, String>(0));
    assert_eq!(profile.unwrap(), "default");
}
