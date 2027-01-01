//! One gateway with two chat apps, Telegram and email.

use mail_parser::MessageParser;

use super::*;
use crate::{
    email::{Shared, start_the_servers},
    kit::warnings,
};

const LETTER: &str = "Authentication-Results: mx.example.test; dmarc=pass header.from=example.test\r\n\
    From: Ann <ann@example.test>\r\nTo: agent@example.test\r\nSubject: Plans\r\nMessage-ID: <one@example.test>\r\n\r\n\
    By letter\r\n";

/// Each person gets the answer in the own chat app, also while a turn of the other app runs. The log has a warning about
/// the whole `config.yaml` once.
#[tokio::test]
async fn each_answer_goes_back_to_its_own_chat_app() {
    let model = Model::start([
        Reply::Held(vec!["For the chat".to_owned()]),
        Reply::Text(&["For the letter"]),
    ])
    .await;
    let (api, mail) = (BotApi::start().await, Shared::default());
    let variables = start_the_servers(&mail, &json!({"EMAIL_ALLOWED_USERS": null})).await;
    let variables = format!("{variables}TELEGRAM_BOT_TOKEN={TOKEN}\n");
    let more = "allow_all_users: true\nauxiliary: {title_generation: {enabled: false}}\n";
    let gateway = start_with(&model, &api, &variables, more).await;
    gateway
        .wait_for_the_log("Gateway running with 2 platform(s)")
        .await;

    api.write(OWNER, "By chat");
    requests(&model, 1).await;
    mail.lock().unwrap().inbox.push(LETTER.to_owned());
    let letters = || {
        let sent = mail.lock().unwrap().sent.clone();
        let text = |letter: &str| {
            let letter = MessageParser::default().parse(letter).unwrap();
            letter.body_text(0).unwrap().trim_end().to_owned()
        };
        let letters = sent.iter().map(|(to, letter)| (to.join(" "), text(letter)));
        letters.collect::<Vec<_>>()
    };
    let for_ann = |text: &str| ("ann@example.test".to_owned(), text.to_owned());
    soon(async {
        while !letters().contains(&for_ann("For the letter")) {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    assert!(!api.texts().iter().any(|text| text.starts_with("For")));
    model.go_on();
    api.says("For the chat").await;
    assert!(!api.texts().contains(&"For the letter".to_owned()));
    assert!(!letters().contains(&for_ann("For the chat")));

    let about_all = warnings(gateway.home(), &["gateway.config", "gateway.run"]);
    assert_eq!(about_all.len(), 1, "{about_all:?}");
    assert!(
        about_all[0].contains("allow_all_users: true grants every sender"),
        "{about_all:?}"
    );
}
