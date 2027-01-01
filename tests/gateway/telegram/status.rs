//! The lines of `/status`, `/usage` and `/context` that need a server, a clock or a restart. The task: they are those of
//! Hermes v1.0.8 (`gateway/slash_commands_status.py`).

use chrono::{Local, NaiveDateTime, TimeDelta};
use tokio::net::TcpSocket;

use super::{BotApi, OWNER, logs, start};
use crate::kit::{Model, Reply};

/// `/status` names each way to the gateway, in the order in which they came.
#[tokio::test]
async fn status_names_the_chats_of_this_computer_too() {
    let model = Model::start([]).await;
    let api = BotApi::start().await;
    let gateway = start(&model, &api, "").await;
    let mut client = gateway.connect().await;
    client.new_chat().await;
    api.write(OWNER, "/status");
    let status = api.says("Connected Platforms").await;
    let status = status["text"].as_str().unwrap().replace('\\', "");
    assert!(
        status.ends_with("\n\n*Connected Platforms:* telegram, local"),
        "{status}"
    );
}

/// Nobody takes connections at the address of the model server, so the turn waits for the network. The line about it
/// changes when the server is there.
#[tokio::test]
async fn status_tells_how_long_a_turn_waits_for_the_network() {
    let model = Model::start([]).await;
    let api = BotApi::start().await;
    // The address stays taken, so that no other test gets it and answers there.
    let gone = TcpSocket::new_v4().unwrap();
    gone.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let address = gone.local_addr().unwrap();
    let more = format!(
        "    channel_overrides:\n      '{OWNER}': {{provider: gone, model: small}}\n\
         providers:\n  gone: {{base_url: 'http://{address}/v1', api_key: x}}\nagent:\n  offline_wait_minutes: 90\n"
    );
    let gateway = start(&model, &api, &more).await;
    let begin = Local::now().naive_local();
    api.write(OWNER, "Hi");
    logs(&gateway, "Network unreachable").await;
    api.write(OWNER, "/status");
    let status = api.says("Network wait recorded").await;
    let end = Local::now().naive_local();
    let status = status["text"].as_str().unwrap().replace('\\', "");
    let line = status.lines().find(|line| line.contains("Network wait"));
    let (since, limit) = line
        .and_then(|line| line.strip_prefix("*Network wait recorded:* "))
        .and_then(|line| line.strip_suffix('.'))
        .and_then(|line| line.split_once("; original limit "))
        .unwrap_or_else(|| panic!("{status}"));
    let time = |text: &str| NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M").unwrap();
    // The line has no seconds.
    let begin = begin - TimeDelta::minutes(1);
    assert!((begin..=end).contains(&time(since)), "{since}");
    let limit = time(limit) - TimeDelta::minutes(90);
    assert!((begin..=end).contains(&limit), "{limit}");

    let _server = gone.listen(8).unwrap();
    let change = api.call("editMessageText").await;
    assert!(
        change["text"].as_str().unwrap().contains("Network back"),
        "{change}"
    );
    let wait = api.says("Waiting for network").await;
    assert_eq!(change["message_id"], wait["sent"].to_string());
}

/// What a server says about its limits is the first line of `/usage`.
#[tokio::test]
async fn usage_begins_with_the_limits_of_the_server() {
    let model = Model::start([Reply::Text(&["Hello"])]).await;
    for (name, value) in [
        ("x-ratelimit-limit-requests", "800"),
        ("x-ratelimit-remaining-requests", "795"),
        ("x-ratelimit-limit-tokens", "8000000"),
        ("x-ratelimit-remaining-tokens", "7999900"),
    ] {
        model.adds_header(name, value);
    }
    let api = BotApi::start().await;
    let _gateway = start(&model, &api, "").await;
    api.write(OWNER, "Hi");
    api.says("Hello").await;
    api.write(OWNER, "/usage");
    let usage = api.says("Session Token Usage").await;
    let usage = usage["text"].as_str().unwrap().replace('\\', "");
    assert!(
        usage.starts_with("⏱️ *Rate Limits:* RPM: 795/800 | TPM: 8.0M/8.0M\n\n"),
        "{usage}"
    );
}

/// After a restart, `/context` still knows how full the window was.
#[tokio::test]
async fn context_goes_on_after_a_restart() {
    let model = Model::start([Reply::Text(&["Hello"])]).await;
    let api = BotApi::start().await;
    let mut gateway = start(&model, &api, "").await;
    api.write(OWNER, "Hi");
    api.says("Hello").await;
    gateway.send_signal(rustix::process::Signal::TERM);
    gateway.wait().await;
    gateway.process = super::command(gateway.home()).spawn().unwrap();
    gateway.wait_for_the_start().await;
    api.write(OWNER, "/context");
    let context = api.says("Context Window").await;
    let context = context["text"].as_str().unwrap().replace('\\', "");
    assert!(
        context.contains("In use: 100 / 256,000 (0%)\n"),
        "{context}"
    );
    assert!(
        context.ends_with(
            "(Full compression and throughput stats available after the first agent response)_"
        ),
        "{context}"
    );
}
