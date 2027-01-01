//! A conversation after the end of the program. The task asked: it goes on when only the program stopped, and starts new
//! when the person ended or reset it, as in Hermes (`gateway/session.py`, `gateway/session_recovery.py` and
//! `gateway/run_turn_prepare.py`).

use super::*;

const NO_QUESTION: &str = "approvals:\n  destructive_slash_confirm: false\n";

/// Ends the program with `signal`, changes `state.db`, and starts the program again.
async fn start_again_after(gateway: &mut Gateway, signal: Signal, change: &str) {
    gateway.send_signal(signal);
    gateway.wait().await;
    let file = rusqlite::Connection::open(gateway.home().join("state.db")).unwrap();
    file.execute_batch(change).unwrap();
    drop(file);
    gateway.process = command(gateway.home()).spawn().unwrap();
    gateway.wait_for_the_start().await;
}

fn said(texts: &[(&str, &str)]) -> Vec<(String, String)> {
    let owned = texts.iter();
    owned
        .map(|(role, text)| ((*role).to_owned(), (*text).to_owned()))
        .collect()
}

#[tokio::test]
async fn a_chat_goes_on_after_a_restart_a_crash_and_an_end_by_accident() {
    let answers = ["One", "Two", "Three", "Four", "Five"];
    let model = Model::start([
        Reply::Text(&["One"]),
        Reply::Text(&["Two"]),
        Reply::Text(&["Three"]),
        Reply::Text(&["Four"]),
        Reply::Text(&["Five"]),
    ])
    .await;
    let api = BotApi::start().await;
    let mut gateway = start(&model, &api, "").await;
    let ended = "UPDATE sessions SET ended_at = started_at + 1, end_reason = 'agent_close'";
    let ways = [
        (Signal::TERM, ""),
        (Signal::KILL, ""),
        (Signal::KILL, ended),
        (Signal::KILL, "DELETE FROM gateway_routing"),
    ];
    let mut chat = Vec::new();
    for (place, answer) in answers.into_iter().enumerate() {
        if let Some((signal, change)) = place.checked_sub(1).map(|place| ways[place]) {
            start_again_after(&mut gateway, signal, change).await;
        }
        let question = format!("Question {place}");
        api.write(OWNER, &question);
        api.says(answer).await;
        chat.push(("user".to_owned(), question));
        assert_eq!(model.last_chat(), chat, "before the answer {answer}");
        chat.push(("assistant".to_owned(), answer.to_owned()));
    }
}

/// Without a route, `/new` must not find the old chat: that one ended only by accident.
#[tokio::test]
async fn a_chat_that_the_person_left_stays_closed_after_a_crash() {
    let model = Model::start([
        Reply::Text(&["One"]),
        Reply::Text(&["Two"]),
        Reply::Text(&["Three"]),
    ])
    .await;
    let api = BotApi::start().await;
    let mut gateway = start(&model, &api, NO_QUESTION).await;
    api.write(OWNER, "First");
    api.says("One").await;
    api.write(OWNER, "/new");
    api.says("Session reset! Starting fresh.").await;
    let gone = "DELETE FROM gateway_routing;
        DELETE FROM sessions WHERE id NOT IN (SELECT session_id FROM messages);";
    start_again_after(&mut gateway, Signal::KILL, gone).await;
    api.write(OWNER, "Second");
    api.says("Two").await;
    assert_eq!(model.last_chat(), said(&[("user", "Second")]));
    start_again_after(&mut gateway, Signal::KILL, "DELETE FROM gateway_routing").await;
    api.write(OWNER, "/new");
    api.says("New session started!").await;
    api.write(OWNER, "Third");
    api.says("Three").await;
    assert_eq!(model.last_chat(), said(&[("user", "Third")]));
}

/// Hermes marks a chat that the person stopped. Its next message starts new, and the model and the person read why.
#[tokio::test]
async fn a_suspended_chat_starts_new_and_says_so_once() {
    let model = Model::start([
        Reply::Text(&["One"]),
        Reply::Text(&["Two"]),
        Reply::Text(&["Three"]),
    ])
    .await;
    let api = BotApi::start().await;
    let mut gateway = start(&model, &api, "").await;
    api.write(OWNER, "First");
    api.says("One").await;
    let suspended =
        "UPDATE gateway_routing SET entry_json = json_set(entry_json, '$.suspended', json('true'))";
    start_again_after(&mut gateway, Signal::KILL, suspended).await;
    api.write(OWNER, "Second");
    let notice = api.says("Session reset after being stopped.").await;
    let text = notice["text"].as_str().unwrap();
    assert!(text.contains("Model: ") && text.contains("small"), "{text}");
    api.says("Two").await;
    let note = "[System note: The user's previous session was stopped and suspended. This is a fresh conversation with no prior context.]\n\nSecond";
    assert_eq!(model.last_chat(), said(&[("user", note)]));
    api.write(OWNER, "Third");
    api.says("Three").await;
    assert_eq!(
        model.last_chat(),
        said(&[("user", note), ("assistant", "Two"), ("user", "Third")])
    );
    let notices = api.texts();
    let notices = notices
        .iter()
        .filter(|text| text.contains("after being stopped"));
    assert_eq!(notices.count(), 1);
}

/// `_prepare_gateway_turn` in Hermes: the model gets the note about the stop with the first message of the new chat.
/// When the bot refuses the files of that message, the note goes with it.
#[tokio::test]
async fn a_refused_message_on_a_suspended_chat_takes_the_note_along() {
    let model = Model::start([Reply::Text(&["One"]), Reply::Text(&["Two"])]).await;
    let api = BotApi::start().await;
    let mut gateway = start(&model, &api, "").await;
    for name in ["a.txt", "b.txt"] {
        std::fs::write(gateway.home().with_file_name(name), "x".repeat(270_000)).unwrap();
    }
    api.write(OWNER, "First");
    api.says("One").await;
    let suspended =
        "UPDATE gateway_routing SET entry_json = json_set(entry_json, '$.suspended', json('true'))";
    start_again_after(&mut gateway, Signal::KILL, suspended).await;
    api.write(OWNER, "Read @file:a.txt and @file:b.txt");
    api.says("Session reset after being stopped.").await;
    api.says("@ context injection refused").await;
    api.write(OWNER, "Second");
    api.says("Two").await;
    assert_eq!(model.last_chat(), said(&[("user", "Second")]));
}

/// `_record_model_switch` in Hermes: a typed `/model` uses the mark of the new chat up, also for one turn. The next
/// turn then has the note about the model, and no notice about the stop.
#[tokio::test]
async fn a_model_for_one_turn_on_a_suspended_chat_keeps_its_note() {
    let model = Model::start([Reply::Text(&["One"]), Reply::Text(&["Two"])]).await;
    let api = BotApi::start().await;
    let mut gateway = start(&model, &api, "").await;
    api.write(OWNER, "First");
    api.says("One").await;
    let suspended =
        "UPDATE gateway_routing SET entry_json = json_set(entry_json, '$.suspended', json('true'))";
    start_again_after(&mut gateway, Signal::KILL, suspended).await;
    api.write(OWNER, "/model big --once");
    api.says("(next turn only — restores after one response)")
        .await;
    api.write(OWNER, "Second");
    api.says("Two").await;
    let chat = model.last_chat();
    let [(role, text)] = chat.as_slice() else {
        panic!("an older chat went on: {chat:?}");
    };
    assert_eq!(role, "user");
    assert!(
        text.starts_with("[Note: model was just switched from "),
        "{text}"
    );
    assert!(text.ends_with("\n\nSecond"), "{text}");
    let texts = api.texts();
    assert!(
        !texts
            .iter()
            .any(|text| text.contains("after being stopped")),
        "{texts:?}"
    );
}

/// `_hmwa_open_session` in Hermes: the first message after a stopped chat takes away what the person chose for the old
/// one, here the model from a card and `/reasoning`.
#[tokio::test]
async fn a_choice_on_a_suspended_chat_goes_with_its_next_message() {
    let model = Model::start([Reply::Text(&["One"]), Reply::Text(&["Two"])]).await;
    model.has_models(&["small", "big"]);
    let api = BotApi::start().await;
    let mut gateway = start(&model, &api, "").await;
    api.write(OWNER, "First");
    api.says("One").await;
    let suspended =
        "UPDATE gateway_routing SET entry_json = json_set(entry_json, '$.suspended', json('true'))";
    start_again_after(&mut gateway, Signal::KILL, suspended).await;
    api.write(OWNER, "/reasoning high");
    api.says("Reasoning effort set to `high`").await;
    api.write(OWNER, "/model");
    let mut card = api.says("Model Configuration").await;
    let sent = card["sent"].take();
    for (taps, name) in ["Custom endpoint", "big"].into_iter().enumerate() {
        card["sent"] = sent.clone();
        api.press(OWNER, &card, name);
        soon(async {
            while api.calls("editMessageText").len() <= taps {
                tokio::time::sleep(A_MOMENT).await;
            }
        })
        .await;
        card = api.calls("editMessageText").remove(taps);
    }
    assert!(card["text"].as_str().unwrap().contains("big"), "{card}");
    api.write(OWNER, "Second");
    api.says("Two").await;
    assert_eq!(model.requests()[1]["model"], "small");
    api.write(OWNER, "/reasoning");
    api.says("medium (default)").await;
}
