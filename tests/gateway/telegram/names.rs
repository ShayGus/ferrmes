//! Where the name of the chat app stands: in the settings, the variables and the files of a home.
//!
//! The rules are those of `_handle_set_home_command` in `gateway/slash_commands.py`, `gateway/display_config.py`,
//! `hermes_cli/tools_config.py` and `hermes_cli/active_sessions.py` of Hermes v1.0.8.

use super::*;

/// `/sethome` turns the bot on in the settings, and the variables of the old home count no more.
#[tokio::test]
async fn a_new_home_stands_in_the_settings_and_the_variables() {
    let model = Model::start([]).await;
    let api = BotApi::start().await;
    let variables = format!(
        "TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\nTELEGRAM_HOME_CHANNEL=-5\n\
         TELEGRAM_HOME_CHANNEL_THREAD_ID=7\n"
    );
    let gateway = start_with(&model, &api, &variables, "").await;
    api.write(OWNER, "/sethome");
    api.says("Home channel set to").await;
    let settings = std::fs::read_to_string(gateway.home().join("config.yaml")).unwrap();
    let settings = ferrmes_yaml::safe_load(&settings).unwrap().to_json();
    let bot = &settings["platforms"]["telegram"];
    assert_eq!(bot["enabled"], true);
    let home = json!({"platform": "telegram", "chat_id": "42", "name": "Ada", "user_id": "42"});
    assert_eq!(bot["home_channel"], home);
    let variables = std::fs::read_to_string(gateway.home().join(".env")).unwrap();
    let homes = variables.lines().filter(|line| line.contains("HOME"));
    assert_eq!(
        Vec::from_iter(homes),
        [
            "TELEGRAM_HOME_CHANNEL=42",
            "TELEGRAM_HOME_CHANNEL_THREAD_ID="
        ]
    );
}

/// The settings of this chat app count in its turns, and the list of the turns names it.
#[tokio::test]
async fn a_turn_has_the_settings_of_its_chat_app() {
    let model = Model::start([Reply::Halves("All is", " well."), Reply::Text(&["Bye"])]).await;
    let api = BotApi::start().await;
    let more = "platform_toolsets:\n  telegram: [terminal]\nstreaming:\n  enabled: true\n  transport: edit\n  \
                edit_interval: 0.05\ndisplay:\n  platforms:\n    telegram:\n      streaming: false\n";
    let gateway = start(&model, &api, more).await;
    api.write(OWNER, "How is it?");
    requests(&model, 1).await;
    let turns = std::fs::read(gateway.home().join("runtime/active_sessions.json")).unwrap();
    let turns: Value = serde_json::from_slice(&turns).unwrap();
    let turn = &turns["entries"][0];
    assert_eq!(turn["surface"], "gateway:telegram");
    assert_eq!(turn["metadata"]["platform"], "telegram");
    let tools = model.requests()[0]["tools"].clone();
    let tools = tools.as_array().unwrap().iter();
    let tools = Vec::from_iter(tools.map(|tool| tool["function"]["name"].clone()));
    assert_eq!(tools, ["terminal"]);
    model.go_on();
    api.says("All is well.").await;
    api.write(OWNER, "Thanks");
    api.says("Bye").await;
    assert_eq!(api.calls("editMessageText"), Vec::<Value>::new());
}

/// The menu of the chat app has the commands of the gateway.
#[tokio::test]
async fn the_menu_has_the_commands_of_the_gateway() {
    let model = Model::start([]).await;
    let api = BotApi::start().await;
    let _gateway = start(&model, &api, "").await;
    let menu = api.call("setMyCommands").await;
    let menu: Value = serde_json::from_str(menu["commands"].as_str().unwrap()).unwrap();
    let names = menu
        .as_array()
        .unwrap()
        .iter()
        .map(|command| &command["command"]);
    let names = Vec::from_iter(names);
    assert!(
        ["new", "topic", "sethome"]
            .iter()
            .all(|name| names.contains(&&json!(name))),
        "{names:?}"
    );
}
