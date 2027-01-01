//! The title that a chat gets by itself, and the name of its topic.
//!
//! Intent: chat titles in Telegram work as in Hermes v1.0.8: `agent/title_generator.py`,
//! `_maybe_title_session_at_turn_start` in `agent/turn_context.py` and `gateway/run_turn_progress.py`. What the title is
//! has a test beside `src/gateway/titles.rs`.

use rusqlite::Connection;

use super::{BotApi, OWNER, start, topics::ready};
use crate::kit::{A_MOMENT, Gateway, Model, Reply, soon};

/// The title of the newest chat in the file and who gave it.
fn title(gateway: &Gateway) -> (String, String) {
    let file = Connection::open(gateway.home().join("state.db")).unwrap();
    let read = "SELECT coalesce(title, ''), coalesce(title_source, '') FROM sessions ORDER BY started_at DESC";
    file.query_row(read, [], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
}

fn is(title: &str, source: &str) -> (String, String) {
    (title.to_owned(), source.to_owned())
}

async fn until(is_so: impl Fn() -> bool) {
    soon(async {
        while !is_so() {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
}

/// The words of the person are the title at once. The server of the chat gets the question for a better one after its
/// turn, because it can be one that answers one question at a time. A second message asks no more.
#[tokio::test]
async fn a_topic_gets_the_title_that_the_model_finds() {
    let answer = || Reply::Held(vec!["Fine".to_owned()]);
    let model = Model::start([answer(), answer()]).await;
    model.give_title("Rose garden plan");
    let (api, gateway) = ready(&model, "").await;
    api.write(OWNER, "/topic");
    api.says("topics are enabled").await;
    api.write_in(OWNER, Some(5), "Plan my garden\nwith roses");
    until(|| model.requests().len() == 1).await;
    assert_eq!(title(&gateway), is("Plan my garden", "derived"));
    assert_eq!(model.title_requests().len(), 0);
    model.go_on();
    let renamed = api.call("editForumTopic").await;
    assert_eq!(renamed["message_thread_id"], "5");
    assert_eq!(renamed["name"], "Rose garden plan");
    assert_eq!(title(&gateway), is("Rose garden plan", "llm"));
    let request = model.title_requests().remove(0);
    let question = &request["messages"][1];
    assert_eq!(question["content"], "Plan my garden\nwith roses");

    api.says("Fine").await;
    api.write_in(OWNER, Some(5), "/title");
    api.says("Title: *Rose garden plan*").await;
    api.write_in(OWNER, Some(5), "And tulips?");
    until(|| model.requests().len() == 2).await;
    model.go_on();
    until(|| api.count("Fine") == 2).await;
    api.write_in(OWNER, Some(5), "/title Tulips");
    api.says("Session title set: *Tulips*").await;
    assert_eq!(title(&gateway), is("Tulips", "user"));
    assert_eq!(model.title_requests().len(), 1);
}

/// A server that only gives titles does not wait for the turn.
#[tokio::test]
async fn a_server_for_titles_gets_its_question_at_once() {
    let model = Model::start([Reply::Held(vec!["Fine".to_owned()])]).await;
    let of_titles = Model::start([]).await;
    of_titles.give_title("Rose garden plan");
    let more = format!(
        "auxiliary:\n  title_generation:\n    base_url: {}\n    api_key: secret-2\n    model: tiny\n",
        of_titles.base_url()
    );
    let api = BotApi::start().await;
    let gateway = start(&model, &api, &more).await;
    api.write(OWNER, "Plan my garden");
    until(|| of_titles.title_requests().len() == 1).await;
    assert_eq!(of_titles.title_requests()[0]["model"], "tiny");
    until(|| title(&gateway) == is("Rose garden plan", "llm")).await;
    model.go_on();
    api.says("Fine").await;
    assert_eq!(model.title_requests().len(), 0);
}

/// Hermes checks this before the question: it would make a server load a model again that the person left. The chat then
/// gets the words of the person, here with a number because another chat has them already.
#[tokio::test]
async fn a_model_that_the_person_left_finds_no_title() {
    let answer = || Reply::Held(vec!["Fine".to_owned()]);
    let model = Model::start([Reply::Text(&["One"]), answer(), answer()]).await;
    model.has_models(&["small", "big"]);
    model.give_title("Rose garden plan");
    let api = BotApi::start().await;
    let more = "approvals:\n  destructive_slash_confirm: false\n";
    let gateway = start(&model, &api, more).await;
    api.write(OWNER, "/title Plan my garden");
    api.says("Session title set: *Plan my garden*").await;
    api.write(OWNER, "First");
    api.says("One").await;
    api.write(OWNER, "/new");
    api.says("Session reset").await;
    api.write(OWNER, "/model");
    let mut card = api.says("Model Configuration").await;
    let sent = card["sent"].take();
    api.write(OWNER, "Plan my garden");
    until(|| model.requests().len() == 2).await;
    for (taps, name) in ["Custom endpoint", "big"].into_iter().enumerate() {
        card["sent"] = sent.clone();
        api.press(OWNER, &card, name);
        until(|| api.calls("editMessageText").len() > taps).await;
        card = api.calls("editMessageText").remove(taps);
    }
    assert!(card["text"].as_str().unwrap().contains("big"), "{card}");
    model.go_on();
    until(|| title(&gateway) == is("Plan my garden #2", "derived")).await;
    until(|| api.count("Fine") == 1).await;
    api.write(OWNER, "And tulips?");
    until(|| model.requests().len() == 3).await;
    model.go_on();
    until(|| !model.title_requests().is_empty()).await;
    assert_eq!(model.title_requests()[0]["model"], "big");
}
