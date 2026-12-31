//! When the bot runs, and what it does when Telegram does not answer (`gateway/run_adapters.py` of Hermes).

use axum::http::StatusCode;
use rustix::process::Signal;
use serde_json::{Value, json};

use super::{BotApi, OWNER, TOKEN, command, start, start_with, start_with_options};
use crate::kit::{A_MOMENT, Gateway, LAST_LINE, Model, Reply, soon};

impl BotApi {
    pub(super) fn refuse(&self, refused: Option<(&'static str, StatusCode)>) {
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
        assert_eq!(api.all_calls(), 0, "{more}{options:?}");
        assert_eq!(gateway.state()["platforms"], json!({}), "{more}{options:?}");
    }
}

/// `gateway:startup` names the chat apps that are connected, and the hooks load before them (`_start_recover_previous_run`
/// and `_start_post_connect_services` in `gateway/run_startup.py`).
#[tokio::test]
async fn a_hook_of_the_start_knows_the_bot() {
    let model = Model::start([]).await;
    let api = BotApi::start().await;
    let mut gateway = start(&model, &api, "").await;
    gateway.send_signal(Signal::TERM);
    gateway.wait().await;
    let hook = gateway.home().join("hooks/a");
    std::fs::create_dir_all(&hook).unwrap();
    std::fs::write(
        hook.join("HOOK.yaml"),
        "name: a\nevents: [gateway:startup]\n",
    )
    .unwrap();
    let handler = "import json, pathlib\n\nWHERE = pathlib.Path(__file__).parent\nlog = WHERE.parents[1] / 'logs/agent.log'\n\
                   connections = log.read_text().count('Connecting to telegram')\n\n\n\
                   def handle(event, context):\n    (WHERE / 'seen').write_text(json.dumps([connections, context['platforms']]))\n";
    std::fs::write(hook.join("handler.py"), handler).unwrap();
    gateway.process = command(gateway.home()).spawn().unwrap();
    let seen = soon(async {
        loop {
            if let Ok(text) = std::fs::read_to_string(hook.join("seen"))
                && let Ok(seen) = serde_json::from_str::<Value>(&text)
            {
                return seen;
            }
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    // The one connection is that of the first start.
    assert_eq!(seen, json!([1, ["telegram"]]));
    gateway
        .wait_for_the_log("Gateway running with 1 platform(s)")
        .await;
}

/// The bot tries again until Telegram answers, and then the messages come. While only the requests for messages fail,
/// the state stays connected: `_polling_error_callback` of Hermes does not change it.
#[tokio::test]
async fn the_bot_comes_back_after_a_failure() {
    let model = Model::start([Reply::Text(&["Here again"])]).await;
    let api = BotApi::start().await;
    let gateway = start(&model, &api, "").await;
    comes_to(&gateway, "connected").await;
    let before = api.calls("getUpdates").len();
    api.refuse(Some(("getUpdates", StatusCode::BAD_GATEWAY)));
    // The second refusal comes after the bot dealt with the first one.
    soon(async {
        while api.calls("getUpdates").len() < before + 2 {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    assert_eq!(
        gateway.state()["platforms"]["telegram"]["state"],
        "connected"
    );
    api.refuse(None);
    api.write(OWNER, "Are you there?");
    api.says("Here again").await;
}

/// Telegram does not answer at the start. The gateway goes on without the bot and connects it later
/// (`_platform_reconnect_watcher`).
#[tokio::test]
async fn a_bot_that_misses_the_start_comes_later() {
    let model = Model::start([Reply::Text(&["Here now"])]).await;
    let api = BotApi::start().await;
    api.refuse(Some(("getMe", StatusCode::BAD_GATEWAY)));
    let variables = format!(
        "TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\nHERMES_GATEWAY_PLATFORM_CONNECT_TIMEOUT=3\n"
    );
    let gateway = start_with(&model, &api, &variables, "").await;
    comes_to(&gateway, "retrying").await;
    // Only a bot that gave up makes the gateway "degraded" (`_serving_state`).
    gateway.wait_for_the_log(LAST_LINE).await;
    assert_eq!(gateway.state()["gateway_state"], "running");
    api.refuse(None);
    comes_to(&gateway, "connected").await;
    api.write(OWNER, "Are you there?");
    api.says("Here now").await;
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
    gateway.wait_for_the_log(LAST_LINE).await;
    assert_eq!(gateway.state()["gateway_state"], "degraded");
}
