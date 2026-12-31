//! What comes with an answer: files, a text that grows, the calls of tools and the marks on a message
//! (`gateway/run_turn.py`, `gateway/stream_consumer.py` and the Telegram adapter of Hermes).

use axum::http::StatusCode;
use rusqlite::Connection;
use rustix::process::Signal;
use serde_json::{Value, json};

use super::{BotApi, OWNER, command, now, requests, start, start_without_grace};
use crate::kit::{A_MOMENT, Model, Reply, soon};

impl BotApi {
    fn write_with(&self, name: &str, value: &Value, text: &str) {
        self.put(
            "message",
            json!({
                "date": now(),
                "chat": {"id": OWNER, "type": "private", "first_name": "Ada"},
                "from": {"id": OWNER, "is_bot": false, "first_name": "Ada"},
                "caption": text,
                name: value,
            }),
        );
    }
}

#[tokio::test]
async fn a_file_of_an_answer_comes_as_a_file() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("plan.csv");
    std::fs::write(&path, "one,two").unwrap();
    let model = Model::start([Reply::Calls {
        text: format!("Here it is.\nMEDIA:{}", path.display()),
        calls: vec![],
    }])
    .await;
    let api = BotApi::start().await;
    let _gateway = start(&model, &api, "").await;
    api.write(OWNER, "The plan, please");
    let sent = api.call("sendDocument").await;
    let parts = sent["parts"].as_str().unwrap();
    assert!(
        parts.contains("plan.csv") && parts.contains("one,two"),
        "{parts}"
    );
    let texts = api.texts();
    assert_eq!(texts.last().unwrap(), "Here it is.");
}

/// The settings of the gateway hold its keys, so no answer sends them (`_media_delivery_denied_paths` of Hermes).
#[tokio::test]
async fn a_file_with_keys_does_not_leave_the_computer() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("plan.csv");
    std::fs::write(&path, "one,two").unwrap();
    // The home of the gateway is the folder `home` in the home of its user.
    let text = format!("Both files.\nMEDIA:~/home/.env\nMEDIA:{}", path.display());
    let calls = vec![];
    let replies = [Reply::Calls { text, calls }, Reply::Text(&["That was all"])];
    let model = Model::start(replies).await;
    let api = BotApi::start().await;
    let _gateway = start(&model, &api, "").await;
    api.write(OWNER, "Your files, please");
    let sent = api.call("sendDocument").await;
    assert!(sent["parts"].as_str().unwrap().contains("one,two"));
    // The next turn starts after all of the answer before it.
    api.write(OWNER, "Thanks");
    api.says("That was all").await;
    assert_eq!(api.calls("sendDocument").len(), 1);
}

/// An answer comes whole, or it grows in one message, or it grows in a draft that a new message replaces
/// (`GatewayStreamConsumer` of Hermes).
#[tokio::test]
async fn an_answer_grows_as_the_settings_say() {
    let whole = "First the milk, then the bread.";
    for (transport, edits, drafts) in [
        ("", false, false),
        ("edit", true, false),
        ("draft", false, true),
    ] {
        let model =
            Model::start([Reply::Held(vec![whole.to_owned()]), Reply::Text(&["Bye"])]).await;
        let api = BotApi::start().await;
        let more = if transport.is_empty() {
            String::new()
        } else {
            format!(
                "streaming:\n  enabled: true\n  transport: {transport}\n  edit_interval: 0.05\n"
            )
        };
        let _gateway = start(&model, &api, &more).await;
        api.write(OWNER, "What do I need?");
        // The model has not said yet that the answer ends.
        match transport {
            "edit" => drop(api.says(whole).await),
            "draft" => drop(api.call("sendMessageDraft").await),
            _ => requests(&model, 1).await,
        }
        // The first answer of a new bot also brings a hint about `/sethome`.
        let answers = || {
            let texts = api.texts().into_iter();
            texts
                .filter(|text| text.contains("milk"))
                .collect::<Vec<_>>()
        };
        assert_eq!(answers().len(), usize::from(edits), "{:?}", api.texts());
        model.go_on();
        let last = || {
            let changes = api.calls("editMessageText").into_iter();
            let mut changes = changes.map(|call| call["text"].as_str().unwrap().replace('\\', ""));
            changes.rfind(|text| text.contains("milk"))
        };
        soon(async {
            while last().or_else(|| answers().pop()).as_deref() != Some(whole) {
                tokio::time::sleep(A_MOMENT).await;
            }
        })
        .await;
        // The next turn starts after all of the answer before it.
        api.write(OWNER, "Thanks");
        api.says("Bye").await;
        let texts = answers();
        assert_eq!(texts.len(), 1, "{texts:?}");
        let last = last();
        assert_eq!(last.is_some(), edits, "{transport}");
        assert_eq!(last.as_ref().unwrap_or(&texts[0]), whole, "{transport}");
        assert_eq!(
            !api.calls("sendMessageDraft").is_empty(),
            drafts,
            "{transport}"
        );
    }
}

/// A path without `MEDIA:` is a file too, but a sound comes as a document then. A text that grew in the chat already shows
/// its paths (`_deliver_media_from_response` of Hermes).
#[tokio::test]
async fn a_path_in_an_answer_comes_as_a_file_if_the_text_did_not_grow() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("song.mp3");
    std::fs::write(&path, "la la").unwrap();
    let answer = format!("I wrote {} for you.", path.display());
    for (more, count) in [
        ("", 1),
        ("streaming:\n  enabled: true\n  transport: edit\n", 0),
    ] {
        let text = answer.clone();
        let calls = vec![];
        let replies = [Reply::Calls { text, calls }, Reply::Text(&["That was all"])];
        let model = Model::start(replies).await;
        let api = BotApi::start().await;
        let _gateway = start(&model, &api, more).await;
        api.write(OWNER, "A song, please");
        api.says("I wrote").await;
        if count > 0 {
            let sent = api.call("sendDocument").await;
            assert!(sent["parts"].as_str().unwrap().contains("song.mp3"));
        }
        // The next turn starts after all of the answer before it.
        api.write(OWNER, "Thanks");
        api.says("That was all").await;
        assert_eq!(api.calls("sendDocument").len(), count, "{more}");
        assert_eq!(api.calls("sendAudio").len(), 0, "{more}");
    }
}

#[tokio::test]
async fn a_file_of_the_person_reaches_the_model() {
    let model = Model::start([Reply::Text(&["Milk"])]).await;
    let api = BotApi::start().await;
    let _gateway = start(&model, &api, "").await;
    let file = json!({
        "file_id": "1", "file_unique_id": "1", "file_name": "list.txt", "mime_type": "text/plain", "file_size": 8,
    });
    api.write_with("document", &file, "What do I need?");
    api.says("Milk").await;
    let text = model.last_chat()[0].1.clone();
    assert!(
        text.starts_with("[The user sent a text document: 'list.txt'."),
        "{text}"
    );
    assert!(text.contains("Buy milk"), "{text}");
    assert!(text.ends_with("What do I need?"), "{text}");
}

/// A growing answer never shows a key, also when the key comes in parts.
#[tokio::test]
async fn a_growing_answer_hides_a_key() {
    let parts = [
        "First I read the file, and then I wrote it. ",
        "The key is sk-proj-",
        "abcdefghijklmnopqr",
        "stuvwxyz123456 and that is all.",
    ];
    let model = Model::start([Reply::Held(parts.map(str::to_owned).into())]).await;
    let api = BotApi::start().await;
    let more = "streaming:\n  enabled: true\n  transport: edit\n  edit_interval: 0.05\n";
    let _gateway = start(&model, &api, more).await;
    api.write(OWNER, "Tell me");
    api.says("First I read").await;
    model.go_on();
    let all = || {
        let edits = api.calls("editMessageText").into_iter();
        let edits = edits.map(|call| call["text"].as_str().unwrap().replace('\\', ""));
        [api.texts(), edits.collect()].concat()
    };
    soon(async {
        while !all().iter().any(|text| text.contains("and that is all.")) {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    let all = all().join("\n");
    assert!(!all.contains("abcdefghijklmnopqr"), "{all}");
}

#[tokio::test]
async fn the_chat_shows_the_calls_of_tools_and_marks_the_message() {
    let model = Model::start([
        Reply::Calls {
            text: String::new(),
            calls: vec![(
                "terminal".to_owned(),
                json!({"command": "echo one"}).to_string(),
            )],
        },
        Reply::Text(&["Finished"]),
    ])
    .await;
    let api = BotApi::start().await;
    let more = "      reactions: true\ndisplay:\n  tool_progress: all\n";
    let _gateway = start(&model, &api, more).await;
    api.write(OWNER, "Work");
    api.says("Finished").await;
    api.says("💻 terminal\n```\necho one\n```").await;
    let marks = soon(async {
        loop {
            let marks = api.calls("setMessageReaction");
            if marks.len() > 1 {
                return marks;
            }
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    let marks = marks.iter().map(|call| call["reaction"].as_str().unwrap());
    let marks: Vec<_> = marks
        .map(|mark| serde_json::from_str::<Value>(mark).unwrap()[0]["emoji"].clone())
        .collect();
    assert_eq!(marks, ["👀", "👍"]);
}

/// The person reads one message about it, without the key.
#[tokio::test]
async fn a_failure_of_the_model_server_comes_one_time() {
    let model = Model::start([Reply::Refused(
        StatusCode::UNAUTHORIZED,
        "Incorrect API key provided: secret-1",
    )])
    .await;
    let api = BotApi::start().await;
    let _gateway = start(&model, &api, "").await;
    api.write(OWNER, "Hi");
    api.says("custom rejected your API key").await;
    api.write(OWNER, "/status");
    api.says("Session").await;
    let texts = api.texts();
    let failures = texts.iter().filter(|text| text.contains("API key"));
    assert_eq!(failures.count(), 1, "{texts:?}");
    let texts = texts.join("\n");
    assert!(!texts.contains("secret-1"), "{texts}");
    assert!(!texts.contains("retrying won't help"), "{texts}");
}

#[tokio::test]
async fn a_chat_goes_on_after_a_restart() {
    let model = Model::start([Reply::Text(&["One"]), Reply::Text(&["Two"])]).await;
    let api = BotApi::start().await;
    let mut gateway = start(&model, &api, "").await;
    api.write(OWNER, "First");
    api.says("One").await;
    gateway.send_signal(Signal::TERM);
    gateway.wait().await;
    gateway.process = command(gateway.home()).spawn().unwrap();
    gateway.wait_for_the_start().await;
    api.write(OWNER, "Second");
    api.says("Two").await;
    let texts: Vec<_> = model
        .last_chat()
        .into_iter()
        .map(|(_, text)| text)
        .collect();
    assert_eq!(texts, ["First", "One", "Second"]);
    let db = Connection::open(gateway.home().join("state.db")).unwrap();
    let sources: String = db
        .query_row("SELECT group_concat(source) FROM sessions", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(sources, "telegram");
}

/// A picture is no correction, so it never changes a running turn.
#[tokio::test]
async fn a_picture_during_a_turn_waits() {
    let model = Model::start([
        Reply::Held(vec!["Long answer".to_owned()]),
        Reply::Text(&["A cat"]),
    ])
    .await;
    let api = BotApi::start().await;
    let gateway = start_without_grace(&model, &api, "").await;
    api.write(OWNER, "Long");
    requests(&model, 1).await;
    let photo = json!([{"file_id": "photo", "file_unique_id": "1", "width": 9, "height": 9, "file_size": 8}]);
    api.write_with("photo", &photo, "What is this?");
    gateway.wait_for_the_log("Flushing photo batch").await;
    // The gateway takes its messages one after the other, so now it knows the picture.
    api.write(OWNER, "/status");
    api.says("Session").await;
    assert_eq!(model.requests().len(), 1);
    model.go_on();
    api.says("Long answer").await;
    api.says("A cat").await;
    assert_eq!(model.requests().len(), 2);
    assert_eq!(model.last_chat().len(), 3);
}

#[tokio::test]
async fn a_command_that_must_wait_says_so() {
    let model = Model::start([Reply::Stuck("Never")]).await;
    let api = BotApi::start().await;
    let _gateway = start(&model, &api, "").await;
    api.write(OWNER, "/nothing");
    api.says("Unknown command `/nothing`.").await;
    api.write(OWNER, "Long");
    requests(&model, 1).await;
    api.write(OWNER, "/undo");
    api.says("⏳ Agent is running — `/undo` can't run mid-turn.")
        .await;
    assert_eq!(model.requests().len(), 1);
}
