//! What the first version with Telegram saved still opens: its chats, its topics, a waiting message, the approved
//! people, a muted chat and the numbers of the messages it has.
//!
//! ferrmes 0.1.0 wrote the files in `saved` for the conversation of this test. Nobody writes them again.

use ferrmes_storage::{Store, StoreOptions};
use rusqlite::Connection;

use super::*;

/// A person without a chat in the old files.
const NEW: i64 = STRANGER + 1;

#[tokio::test]
async fn a_saved_installation_goes_on() {
    let model = Model::start([
        Reply::Text(&["The window is open."]),
        Reply::Text(&["Oat milk."]),
        Reply::Text(&["Welcome back."]),
        Reply::Text(&["Hello."]),
        Reply::Text(&["Buy milk."]),
    ])
    .await;
    let api = BotApi::start().await;
    // Telegram sends the last /mute again. The old version has it already.
    api.script.lock().unwrap().updated = 9;
    api.write(STRANGER, "/mute");
    api.script.lock().unwrap().updated = 12;

    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    write_old_files(&home, &model, &api);
    *api.log.lock().unwrap() = home.join("logs/gateway.log");
    let process = command(&home).spawn().unwrap();
    let gateway = Gateway::of(folder, home, process);
    gateway.wait_for_the_start().await;

    // The waiting message gets its answer, and the model knows the chat before it.
    let answer = api.says("The window is open.").await;
    assert_eq!(answer["chat_id"], OWNER.to_string());
    assert_eq!(
        said(&model, 0),
        [
            "What do I do today?",
            "Water the roses.",
            "Is the door closed?",
            "The door is closed.",
            "And the window?"
        ]
    );

    // The muted chat gets no answer, and the topic goes on with its own chat.
    api.write(STRANGER, "Is somebody there?");
    api.write_in(OTHER, Some(5), "Which milk?");
    let answer = api.says("Oat milk.").await;
    assert_eq!(answer["message_thread_id"], "5");
    assert_eq!(
        said(&model, 1),
        ["What do I buy?", "Buy milk.", "Which milk?"]
    );

    // The muted chat is muted until its person ends that.
    api.write(STRANGER, "/mute");
    api.says("nmuted").await;
    api.write(STRANGER, "I am back");
    api.says("Welcome back.").await;
    assert_eq!(said(&model, 2), ["Hello", "Hello.", "I am back"]);

    // A new chat and a new topic have the same rows as the old ones.
    let database = Connection::open(gateway.home().join("state.db")).unwrap();
    let old = [
        rows_of(&database, "dm:77", "77"),
        rows_of(&database, "dm:43:5", "5"),
    ];
    assert_eq!(old.each_ref().map(Vec::len), [4, 5]);
    api.write(NEW, "Hello");
    api.says("Hello.").await;
    api.write_in(OTHER, Some(6), "What do I buy?");
    api.says("Buy milk.").await;
    let new = || {
        [
            rows_of(&database, "dm:78", "78"),
            rows_of(&database, "dm:43:6", "6"),
        ]
    };
    // The last rows come after the answer.
    timeout(Duration::from_secs(5), async {
        while new() != old {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await
    .ok();
    assert_eq!(new(), old);
    let topic = r#"["telegram","telegram","agent:main:telegram:dm:43:X","dm","X","#;
    assert!(old[1][0].starts_with(topic), "{}", old[1][0]);
}

fn write_old_files(home: &Path, model: &Model, api: &BotApi) {
    let pairing = home.join("platforms/pairing");
    std::fs::create_dir_all(&pairing).unwrap();
    let saved = |text: &str| {
        text.replace("{time}", &(now() - 600).to_string())
            .replace("{home}", home.to_str().unwrap())
            .replace("{model}", model.base_url())
    };
    let config = format!(
        "model:\n  provider: custom\n  base_url: {}\n  default: small\n  api_key: secret-1\nplatforms:\n  telegram:\n    \
         extra:\n      base_url: {}\n",
        model.base_url(),
        api.base_url
    );
    for (file, text) in [
        (home.join("config.yaml"), config.as_str()),
        (
            home.join(".env"),
            &format!("TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={NEW}\n"),
        ),
        (
            pairing.join("telegram-approved.json"),
            include_str!("saved/approved.json"),
        ),
        (
            home.join(".chat_mutes.json"),
            include_str!("saved/mutes.json"),
        ),
        (
            home.join("telegram_update_receipts_123456.json"),
            include_str!("saved/receipts.json"),
        ),
    ] {
        std::fs::write(file, saved(text)).unwrap();
    }
    let database = home.join("state.db");
    drop(Store::open(&database, StoreOptions::default()).unwrap());
    let rows = saved(include_str!("saved/state.sql"));
    let database = Connection::open(database).unwrap();
    database.execute_batch(&rows).unwrap();
}

/// What the tables have about the first turn of a chat, without its numbers and times. `X` stands for its own `id`.
fn rows_of(database: &Connection, route: &str, id: &str) -> Vec<String> {
    let mut rows = Vec::new();
    for query in [
        "SELECT json_array(source, created_source, session_key, chat_type, thread_id, display_name, \
         json_remove(origin_json, '$.message_id')) FROM sessions WHERE session_key = ?",
        "SELECT json_remove(entry_json, '$.session_id', '$.created_at', '$.updated_at', '$.origin.message_id') \
         FROM gateway_routing WHERE session_key = ?",
        "SELECT json_array(principal_id, intent, status, outcome, json_remove(payload_json, \
         '$.native_text_v1.event.message_id', '$.native_text_v1.event.platform_update_id', \
         '$.native_text_v1.source.message_id', '$.native_text_v1.timestamp')) FROM session_admissions \
         WHERE json_extract(payload_json, '$.native_text_v1.route') = ? ORDER BY seq LIMIT 1",
        "SELECT json_array(session_key, platform, chat_id, thread_id, content, state, adapter_profile, \
         routing_metadata) FROM delivery_obligations WHERE session_key = ? ORDER BY created_at LIMIT 1",
        "SELECT json_array(profile_name, chat_id, thread_id, user_id, session_key, managed_mode, session_id = \
         (SELECT id FROM sessions s WHERE s.session_key = b.session_key)) FROM telegram_dm_topic_bindings b \
         WHERE session_key = ?",
    ] {
        let mut query = database.prepare(query).unwrap();
        let found = query.query_map([format!("agent:main:telegram:{route}")], |row| {
            row.get::<_, String>(0)
        });
        rows.extend(found.unwrap().map(|row| {
            [("\"", "\""), ("\"", "\\"), (":", "\"")].iter().fold(
                row.unwrap(),
                |row, (before, after)| {
                    let own = format!("{before}{id}{after}");
                    row.replace(&own, &format!("{before}X{after}"))
                },
            )
        }));
    }
    rows
}

/// The texts of the chat in this request, without the first rules.
fn said(model: &Model, request: usize) -> Vec<String> {
    let messages = kit::chat_in(&model.requests()[request]);
    let texts = messages
        .iter()
        .filter(|message| message["role"] != "system");
    texts
        .map(|message| message["content"].as_str().unwrap().to_owned())
        .collect()
}
