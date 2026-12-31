//! When the bot runs, and what it does when Telegram does not answer (`gateway/run_adapters.py` of Hermes).

use axum::http::StatusCode;
use serde_json::{Value, json};

use super::{BotApi, OWNER, TOKEN, start, start_with, start_with_options};
use crate::kit::{A_MOMENT, Gateway, LAST_LINE, Model, Reply, soon};

impl BotApi {
    fn refuse(&self, refused: Option<(&'static str, StatusCode)>) {
        self.script.lock().unwrap().refused = refused;
    }
}

async fn comes_to(gateway: &Gateway, state: &str) -> Value {
    soon(async {
        loop {
            let platform = gateway.state()["platforms"]["telegram"].clone();
            if platform["state"] == state {
                return platform;
            }
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await
}

/// A token alone is not enough: the person can turn the bot off, and a gateway for the desktop app has no bots.
#[tokio::test]
async fn a_bot_that_is_off_calls_nobody() {
    let variables = format!("TELEGRAM_BOT_TOKEN={TOKEN}\n");
    for (more, options) in [
        ("    enabled: false\n", &[][..]),
        ("", &["--sessions-only"][..]),
    ] {
        let model = Model::start([]).await;
        let api = BotApi::start().await;
        let gateway = start_with_options(&model, &api, &variables, more, options).await;
        gateway.wait_for_the_log(LAST_LINE).await;
        assert_eq!(
            api.script.lock().unwrap().calls.len(),
            0,
            "{more}{options:?}"
        );
        assert_ne!(
            gateway.state()["platforms"]["telegram"]["state"],
            "connected"
        );
    }
}

/// The bot tries again until Telegram answers, and then the messages come.
#[tokio::test]
async fn the_bot_comes_back_after_a_failure() {
    let model = Model::start([Reply::Text(&["Here again"])]).await;
    let api = BotApi::start().await;
    let gateway = start(&model, &api, "").await;
    comes_to(&gateway, "connected").await;
    api.refuse(Some(("getUpdates", StatusCode::BAD_GATEWAY)));
    comes_to(&gateway, "retrying").await;
    api.refuse(None);
    comes_to(&gateway, "connected").await;
    api.write(OWNER, "Are you there?");
    api.says("Here again").await;
}

/// A wrong token stays wrong, so the bot does not try it again.
#[tokio::test]
async fn a_refused_token_ends_the_bot() {
    let model = Model::start([]).await;
    let api = BotApi::start().await;
    api.refuse(Some(("getMe", StatusCode::UNAUTHORIZED)));
    let variables = format!("TELEGRAM_BOT_TOKEN={TOKEN}\n");
    let gateway = start_with(&model, &api, &variables, "").await;
    let platform = comes_to(&gateway, "fatal").await;
    let count = api.calls("getMe").len();
    assert_eq!(count, 1, "{platform}");
    assert_eq!(platform["next_retry_at"], json!(null));
}
