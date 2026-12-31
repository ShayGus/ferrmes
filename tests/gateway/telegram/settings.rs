//! Settings of `config.yaml` that change what a chat gets. The task: they do what they do in Hermes v1.0.8.

use serde_json::{Value, json};

use super::{BotApi, OWNER, TOKEN, logs, requests, start, start_with};
use crate::kit::{A_MOMENT, Gateway, Model, Reply, soon};

const OTHER: i64 = OWNER + 1;

async fn start_for_two(model: &Model, api: &BotApi, more: &str) -> Gateway {
    let variables = format!("TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER},{OTHER}\n");
    let gateway = start_with(model, api, &variables, more).await;
    gateway.wait_for_the_log("✓ telegram connected").await;
    gateway
}

/// Waits until this many turns hold a place in the file that all programs share.
async fn places(gateway: &Gateway, count: usize) {
    let path = gateway.home().join("runtime/active_sessions.json");
    let held = || {
        let text = std::fs::read(&path).ok()?;
        let file: Value = serde_json::from_slice(&text).ok()?;
        file["entries"].as_array().map(Vec::len)
    };
    soon(async {
        while held() != Some(count) {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
}

/// `max_concurrent_sessions` counts the chats of all apps and of this computer together
/// (`try_acquire_active_session` in `hermes_cli/active_sessions.py`).
#[tokio::test]
async fn the_limit_counts_all_chats_together() {
    let model = Model::start([
        Reply::Held(vec!["Long answer".to_owned()]),
        Reply::Text(&["Now you"]),
        Reply::Stuck("Never"),
    ])
    .await;
    let api = BotApi::start().await;
    let gateway = start_for_two(&model, &api, "max_concurrent_sessions: 1\n").await;
    let refusal = "ferrmes is at the active session limit (1/1).";
    api.write(OWNER, "Long");
    requests(&model, 1).await;
    api.write(OTHER, "Me too");
    let refused = api.says(refusal).await;
    assert_eq!(refused["chat_id"], OTHER.to_string());
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    let refused = client.ask(&chat, "And here?").await;
    assert!(refused.to_string().contains(refusal), "{refused}");
    model.go_on();
    api.says("Long answer").await;
    places(&gateway, 0).await;

    // The next turn gets the free place, and a turn on this computer holds it against the chat app.
    api.write(OTHER, "Again");
    api.says("Now you").await;
    places(&gateway, 0).await;
    let question = json!({"session_id": chat, "input_id": "1", "text": "Long"});
    client.call("prompt.submit", question).await;
    requests(&model, 3).await;
    let before = api.texts().len();
    api.write(OWNER, "One more");
    soon(async {
        while api.texts().len() == before {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    assert!(api.texts()[before].starts_with(refusal));
    assert_eq!(model.requests().len(), 3);
}

/// `channel_overrides` can name a server from `providers:`. Its address, key, headers and fields count for that chat
/// alone (`_resolve_channel_override_runtime` in `gateway/run.py`).
#[tokio::test]
async fn a_chat_has_a_server_of_its_own() {
    let model = Model::start([Reply::Text(&["From the usual one"])]).await;
    let own = Model::start([Reply::Text(&["From its own"])]).await;
    let api = BotApi::start().await;
    let more = format!(
        "    channel_overrides:\n      '{OTHER}': {{provider: my-server, model: large}}\n\
         providers:\n  my-server:\n    base_url: {}\n    api_key: own-key\n    \
         extra_headers: {{X-Team: blue}}\n    extra_body: {{tier: fast}}\n",
        own.base_url()
    );
    let _gateway = start_for_two(&model, &api, &more).await;
    api.write(OTHER, "Hi");
    let answer = api.says("From its own").await;
    assert_eq!(answer["chat_id"], OTHER.to_string());
    api.write(OWNER, "Hi");
    let answer = api.says("From the usual one").await;
    assert_eq!(answer["chat_id"], OWNER.to_string());

    let asked = &own.requests()[0];
    assert_eq!(
        (&asked["model"], &asked["tier"]),
        (&json!("large"), &json!("fast"))
    );
    assert_eq!(
        own.headers("authorization"),
        [Some("Bearer own-key".to_owned())]
    );
    assert_eq!(own.headers("x-team"), [Some("blue".to_owned())]);
    let asked = &model.requests()[0];
    assert_eq!(
        (&asked["model"], &asked["tier"]),
        (&json!("small"), &json!(null))
    );
    assert_eq!(
        model.headers("authorization"),
        [Some("Bearer secret-1".to_owned())]
    );
    assert_eq!(model.headers("x-team"), [None]);
}

/// A proxy can name the model that it really asked, and the line below the answer has it
/// (`gateway/runtime_footer.py`).
#[tokio::test]
async fn the_line_below_an_answer_names_the_model_of_the_proxy() {
    let model = Model::start([Reply::Text(&["Hello"])]).await;
    model.adds_header("x-litellm-model-id", "large-2");
    let api = BotApi::start().await;
    let more = "display:\n  runtime_footer:\n    enabled: true\n    fields: [served_model]\n";
    let _gateway = start(&model, &api, more).await;
    api.write(OWNER, "Hi");
    let answer = api.says("large-2").await;
    let answer = answer["text"].as_str().unwrap().replace('\\', "");
    assert!(answer.starts_with("Hello"), "{answer}");
    assert!(answer.ends_with("small → large-2"), "{answer}");
}

/// `display.thinking_progress`: what the model says to itself before it uses a tool comes as a message
/// (`gateway/run_turn_progress.py`).
#[tokio::test]
async fn the_chat_shows_what_the_model_thinks_if_the_settings_say_so() {
    for shows in [true, false] {
        let model = Model::start([
            Reply::Calls {
                text: "<think>I look at the clock first</think>".to_owned(),
                calls: vec![(
                    "terminal".to_owned(),
                    json!({"command": "echo one"}).to_string(),
                )],
            },
            Reply::Text(&["Finished"]),
        ])
        .await;
        let api = BotApi::start().await;
        let more = format!("display:\n  tool_progress: 'off'\n  thinking_progress: {shows}\n");
        let _gateway = start(&model, &api, &more).await;
        api.write(OWNER, "Work");
        if shows {
            api.says("💬 I look at the clock first").await;
        }
        api.says("Finished").await;
        let texts = api.texts();
        assert_eq!(
            texts.iter().any(|text| text.contains("clock")),
            shows,
            "{texts:?}"
        );
    }
}

/// `agent.gateway_timeout`: a turn in which nothing happens ends, and the log says why
/// (`gateway/run_turn_inactivity.py`).
#[tokio::test]
async fn a_silent_turn_ends_and_the_log_says_why() {
    let model = Model::start([Reply::Stuck("Never")]).await;
    let api = BotApi::start().await;
    let more = "agent:\n  gateway_timeout: 2\n  max_turns: 7\n";
    let gateway = start(&model, &api, more).await;
    api.write(OWNER, "Hi");
    api.says("Last activity: receiving stream response (2s ago, iteration 1/7).")
        .await;
    logs(
        &gateway,
        " | last_activity=receiving stream response | iteration=1/7 | tool=none\n",
    )
    .await;
    logs(
        &gateway,
        " INFO run_agent: Interrupt requested (hard): gateway inactivity watchdog\n",
    )
    .await;
}
