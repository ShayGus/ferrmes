//! Commands that change the settings and the model of a chat.
//!
//! The rules are those of `gateway/slash_commands.py`, `gateway/slash_commands_model.py` and
//! `gateway/run_busy_session.py` of Hermes v1.0.8.

use serde_json::{Value, json};

use super::{BotApi, OWNER, TOKEN, logs, requests, start, start_with};
use crate::kit::{A_MOMENT, Gateway, Model, Reply, soon};

fn settings(gateway: &Gateway) -> Value {
    let text = std::fs::read_to_string(gateway.home().join("config.yaml")).unwrap();
    ferrmes_yaml::safe_load(&text).unwrap().to_json()
}

fn saved_chat(gateway: &Gateway) -> (String, Value) {
    let file = rusqlite::Connection::open(gateway.home().join("state.db")).unwrap();
    file.query_row("SELECT model, model_config FROM sessions", [], |row| {
        let config: String = row.get(1)?;
        Ok((row.get(0)?, serde_json::from_str(&config).unwrap()))
    })
    .unwrap()
}

fn models(model: &Model) -> Vec<Value> {
    let requests = model.requests().into_iter();
    requests.map(|request| request["model"].clone()).collect()
}

/// `/model --once` counts for one turn, also in `/status` while that turn runs. The next turn tells the model that it is
/// over, because the note about the switch stays in the chat.
#[tokio::test]
async fn a_model_for_one_turn_ends_with_it() {
    let model = Model::start([
        Reply::Held(vec!["One".to_owned()]),
        Reply::Text(&["Two"]),
        Reply::Text(&["Three"]),
    ])
    .await;
    let api = BotApi::start().await;
    let gateway = start(&model, &api, "").await;
    api.write(OWNER, "/model big --once");
    api.says("(next turn only — restores after one response)")
        .await;
    assert_eq!(saved_chat(&gateway).0, "big");
    api.write(OWNER, "First");
    requests(&model, 1).await;
    api.write(OWNER, "/status");
    let status = api.says("Agent Running:").await;
    let status = status["text"].as_str().unwrap().replace('\\', "");
    assert!(status.contains("`big` (custom)"), "{status}");
    model.go_on();
    api.says("One").await;
    api.write(OWNER, "Second");
    api.says("Two").await;
    let second = model.last_chat().pop().unwrap().1;
    assert!(
        second.starts_with("[Note: the one-turn model override has ended."),
        "{second}"
    );
    api.write(OWNER, "Third");
    api.says("Three").await;
    assert_eq!(
        model.last_chat().pop().unwrap(),
        ("user".to_owned(), "Third".to_owned())
    );
    assert_eq!(models(&model), ["big", "small", "small"]);
}

/// Parity with Hermes, `_release_running_agent_state` in `gateway/run_inbound.py`: a turn is over for commands before its
/// answer is sent. While the next turn works, a command sees it.
#[tokio::test]
async fn a_command_that_comes_with_the_answer_finds_no_turn() {
    let model = Model::start([Reply::Text(&["One"]), Reply::Held(vec!["Two".to_owned()])]).await;
    let api = BotApi::start().await;
    api.script.lock().unwrap().unconfirmed = Some("One".to_owned());
    let gateway = start(&model, &api, "").await;
    api.write(OWNER, "First");
    api.says("One").await;
    api.write(OWNER, "/model big");
    // The bot sends one text at a time to a chat, so only the saved chat shows that the command has worked.
    soon(async {
        while saved_chat(&gateway).0 != "big" {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    api.script.lock().unwrap().unconfirmed = None;
    api.write(OWNER, "Second");
    requests(&model, 2).await;
    api.write(OWNER, "/model large");
    api.says("Agent is running").await;
    model.go_on();
    api.says("Two").await;
    assert_eq!(models(&model), ["small", "big"]);
    assert_eq!(saved_chat(&gateway).0, "big");
}

/// `/model --global` saves the model with its server, and the size of the context goes, because it belongs to the old
/// model. `/model reset` takes only a model of this chat away.
#[tokio::test]
async fn a_model_for_all_goes_into_the_settings() {
    let model = Model::start([Reply::Text(&["One"]), Reply::Text(&["Two"])]).await;
    let api = BotApi::start().await;
    let gateway = start(&model, &api, "").await;
    let file = gateway.home().join("config.yaml");
    let text = std::fs::read_to_string(&file).unwrap();
    let text = text.replacen(
        "  default: small\n",
        "  default: small # mine\n  context_length: 70000\n",
        1,
    );
    std::fs::write(&file, text).unwrap();
    api.write(OWNER, "/model big");
    api.says("Model switched to `big`").await;
    api.write(OWNER, "First");
    api.says("One").await;
    assert_eq!(settings(&gateway)["model"]["default"], "small");
    let (name, noted) = saved_chat(&gateway);
    assert_eq!((&*name, &noted["model"]), ("big", &json!("big")));
    api.write(OWNER, "/model reset --refresh");
    api.says("now using `small`").await;
    assert_eq!(saved_chat(&gateway).0, "small");
    api.write(OWNER, "/model large --global");
    api.says("Saved to config.yaml").await;
    let saved = settings(&gateway)["model"].clone();
    assert_eq!(saved["default"], "large");
    assert_eq!(saved["base_url"], model.base_url());
    assert_eq!(saved.get("context_length"), None, "{saved}");
    api.write(OWNER, "Second");
    api.says("Two").await;
    assert_eq!(models(&model), ["big", "large"]);
}

/// `_channel_default_route`: `/model reset` goes back to the model of the place, and `state.db` names the provider of
/// the place beside it.
#[tokio::test]
async fn a_reset_goes_back_to_the_model_and_the_provider_of_the_place() {
    let model = Model::start([]).await;
    let api = BotApi::start().await;
    let place = format!(
        "    channel_overrides:\n      '{OWNER}':\n        model: roomy\n        provider: openrouter\n"
    );
    let gateway = start(&model, &api, &place).await;
    api.write(OWNER, "/model big --provider custom");
    api.says("Model switched to `big`").await;
    let (name, noted) = saved_chat(&gateway);
    assert_eq!((&*name, &noted["provider"]), ("big", &json!("custom")));
    api.write(OWNER, "/model reset");
    api.says("now using `roomy`").await;
    let (name, noted) = saved_chat(&gateway);
    assert_eq!(
        (&*name, &noted["provider"]),
        ("roomy", &json!("openrouter"))
    );
    assert_eq!(noted.get("base_url"), None, "{noted}");
}

/// `_resolve_session_agent_runtime` in `gateway/run.py`: without the server that a person chose, a turn goes to the usual
/// one, and the chat says so once. The choice stays, so the turn after the server is back goes to it.
#[tokio::test]
async fn a_turn_goes_elsewhere_while_the_chosen_server_is_gone() {
    let usual = [Reply::Text(&["Usual one"]), Reply::Text(&["Usual two"])];
    let model = Model::start(usual).await;
    let own = Model::start([Reply::Text(&["Own one"]), Reply::Text(&["Own two"])]).await;
    let api = BotApi::start().await;
    let server = format!(
        "providers:\n  my-server: {{base_url: '{}', api_key: own-key}}\n",
        own.base_url()
    );
    let mut gateway = start(&model, &api, &server).await;
    api.write(OWNER, "/model large --provider my-server");
    api.says("Model switched to `large`").await;
    api.write(OWNER, "/status");
    let status = api.says("Model:").await;
    let status = status["text"].as_str().unwrap().replace('\\', "");
    assert!(status.contains("`large` (my-server)\n"), "{status}");
    api.write(OWNER, "First");
    api.says("Own one").await;

    gateway.send_signal(rustix::process::Signal::TERM);
    gateway.wait().await;
    let file = gateway.home().join("config.yaml");
    let with_server = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, with_server.replace(&server, "")).unwrap();
    gateway.process = super::command(gateway.home()).spawn().unwrap();
    gateway.wait_for_the_start().await;
    let notice =
        "Provider fallback: my-server/large unavailable; using custom/small for this response.";
    for (question, answer) in [("Second", "Usual one"), ("Third", "Usual two")] {
        api.write(OWNER, question);
        api.says(answer).await;
    }
    let texts = api.texts().into_iter().map(|text| text.replace('\\', ""));
    let notices: Vec<_> = texts.filter(|text| text.contains("unavailable")).collect();
    assert_eq!(notices, [format!("⚠️ {notice}")]);
    logs(
        &gateway,
        " WARNING gateway.run: Session /model override provider my-server unavailable: ",
    )
    .await;

    std::fs::write(&file, with_server).unwrap();
    api.write(OWNER, "Fourth");
    api.says("Own two").await;
    assert_eq!(models(&own), ["large", "large"]);
    assert_eq!(models(&model), ["small", "small"]);
}

/// The answer of the person counts at once and until the end of the gateway, also over the variable.
#[tokio::test]
async fn the_chosen_way_of_a_second_message_wins_over_the_variable() {
    let model = Model::start([
        Reply::Held(vec!["Long answer".to_owned()]),
        Reply::Text(&["Short answer"]),
    ])
    .await;
    let api = BotApi::start().await;
    let variables = format!(
        "TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\nHERMES_TELEGRAM_FOLLOWUP_GRACE_SECONDS=0\n\
         HERMES_GATEWAY_BUSY_INPUT_MODE=interrupt\nHERMES_GATEWAY_BUSY_TEXT_MODE=interrupt\n"
    );
    let gateway = start_with(&model, &api, &variables, "").await;
    gateway.wait_for_the_log("✓ telegram connected").await;
    api.write(OWNER, "/busy");
    api.says("Busy input mode: `interrupt`").await;
    api.write(OWNER, "/busy queue");
    api.says("Busy input mode set to").await;
    assert_eq!(settings(&gateway)["display"]["busy_input_mode"], "queue");
    api.write(OWNER, "/busy");
    api.says("Busy input mode: `queue`").await;
    api.write(OWNER, "Long");
    requests(&model, 1).await;
    api.write(OWNER, "Short");
    api.says("Queued for the next turn").await;
    model.go_on();
    api.says("Long answer").await;
    api.says("Short answer").await;
}

/// The new home chat has nothing of the old one.
#[tokio::test]
async fn a_new_home_drops_the_topic_of_the_old_one() {
    let model = Model::start([]).await;
    let api = BotApi::start().await;
    let more = "    home_channel:\n      platform: telegram\n      chat_id: '-5'\n      name: Old\n      thread_id: '7'\n";
    let gateway = start(&model, &api, more).await;
    api.write(OWNER, "/sethome");
    api.says("Home channel set to").await;
    let home = settings(&gateway)["platforms"]["telegram"]["home_channel"].clone();
    assert_eq!(home["chat_id"], OWNER.to_string());
    assert_eq!(home.get("thread_id"), None, "{home}");
}
