//! Safety and lifecycle cases of Telegram turns: sudo, revoked access, corrections, a slow start, shutdown, and the
//! source of the window size (`agent/context_pin.py`, `agent/turn_iteration_prep.py`,
//! `gateway/run_turn_setup_guard.py` and `gateway/run_busy.py` of Hermes v1.0.8).

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use rusqlite::Connection;
use rustix::process::Signal;
use serde_json::json;

use super::{BotApi, OWNER, TOKEN, requests, start, start_with, start_with_parts};
use crate::kit::{A_MOMENT, Model, Reply, soon};

/// Runs `ferrmes pairing ...` against the home of a gateway.
fn pairing(home: &Path, args: &[&str]) -> std::process::Output {
    let output = Command::new(env!("CARGO_BIN_EXE_ferrmes"))
        .arg("pairing")
        .args(args)
        .env_clear()
        .env("HOME", home.parent().unwrap())
        .env("HERMES_HOME", home)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    output
}

fn approve_code(home: &Path, code: &str) {
    pairing(home, &["approve", "telegram", code]);
}

fn code_in(text: &str) -> String {
    let (_, rest) = text.split_once("approve telegram ").unwrap();
    rest.chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect()
}

fn texts_to(api: &BotApi, user: i64) -> Vec<String> {
    let chat = json!(user.to_string());
    let calls = api.calls("sendMessage").into_iter();
    calls
        .filter(|call| call["chat_id"] == chat)
        .map(|call| call["text"].as_str().unwrap().replace('\\', ""))
        .collect()
}

fn tool_texts(model: &Model) -> Vec<String> {
    let messages = model.last_chat().into_iter();
    messages
        .filter(|(role, _)| role == "tool")
        .map(|(_, text)| text)
        .collect()
}

/// The fake `sudo` of `tests/tools/test_sudo_askpass_delivery.py` in Hermes. The password is `synthetic-pw-7`.
const FAKE_SUDO: &str = r#"#!/bin/sh
# Stands in for sudo. The password is `synthetic-pw-7`. From the tests of Hermes (test_sudo_askpass_delivery.py).
mode=none
case "$1" in
  -A) mode=askpass; shift ;;
  -S) mode=stdin; shift; if [ "$1" = "-p" ]; then shift 2; fi ;;
  -n) echo "sudo: a password is required" >&2; exit 1 ;;
esac
while [ "$1" = "-S" ]; do shift; done
if [ "$1" = "-V" ]; then echo "stand-in"; exit 0; fi
case $mode in
  askpass) answer=$("$SUDO_ASKPASS" "Password: ") ;;
  stdin) IFS= read -r answer ;;
  *) echo "sudo: a terminal is required to read the password" >&2; exit 1 ;;
esac
if [ "$answer" != "synthetic-pw-7" ]; then echo "sudo: 1 incorrect password attempt" >&2; exit 1; fi
exec "$@"
"#;

fn fake_sudo() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    let bin = folder.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let sudo = bin.join("sudo");
    std::fs::write(&sudo, FAKE_SUDO).unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&sudo, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    folder
}

/// Hermes keeps the password of a chat command out of the chat: without `SUDO_PASSWORD` in `.env` the command after
/// `sudo` does not run and the bot tells the model the tip; with `SUDO_PASSWORD` the command runs without a question.
/// The saved answers are in `crates/terminal-tool/tests/hermes/sessions.json` (MIT, see `test-kit/HERMES-LICENSE`).
#[tokio::test]
async fn sudo_in_a_chat_never_asks_for_a_password() {
    let bin = fake_sudo();
    let path = format!(
        "{}:/usr/local/bin:/usr/bin:/bin",
        bin.path().join("bin").display()
    );
    for password in [None, Some("synthetic-pw-7")] {
        let model = Model::start([
            Reply::Calls {
                text: String::new(),
                calls: vec![(
                    "terminal".to_owned(),
                    json!({"command": "sudo echo granted"}).to_string(),
                )],
            },
            Reply::Text(&["Finished"]),
        ])
        .await;
        let api = BotApi::start().await;
        let variables = match password {
            Some(password) => format!(
                "TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\nSUDO_PASSWORD={password}\n"
            ),
            None => format!("TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\n"),
        };
        let gateway = start_with_parts(
            &model,
            &api,
            &variables,
            "",
            "approvals:\n  mode: off\n",
            &[],
            &[("PATH", &path), ("HERMES_GATEWAY_SESSION", "1")],
        )
        .await;
        gateway.wait_for_the_log("✓ telegram connected").await;
        api.write(OWNER, "Use sudo");
        api.says("Finished").await;
        let tool = tool_texts(&model)
            .pop()
            .expect("the terminal result reached the model");
        if password.is_some() {
            assert!(tool.contains("\"output\": \"granted\""), "{tool}");
            assert!(!tool.contains("sudo: a terminal is required"), "{tool}");
        } else {
            assert!(
                tool.contains("sudo: a terminal is required to read the password"),
                "{tool}"
            );
            assert!(
                tool.contains("💡 Tip: To enable sudo over messaging, add SUDO_PASSWORD to"),
                "{tool}"
            );
            assert!(tool.contains("home/.env on the agent machine."), "{tool}");
            assert!(!tool.contains("granted"), "{tool}");
        }
        let said = api.texts().join("\n").to_lowercase();
        assert!(
            !said.contains("password"),
            "the chat asked for a password or showed the tip: {said}"
        );
    }
}

/// Hermes reads the approved list again for every message. A person removed while their turn waits for a command
/// cannot approve it by button or by text, and cannot start a new turn. The answer already on its way still reaches
/// their chat.
#[tokio::test]
async fn access_taken_back_during_a_turn_stops_approval_and_new_turns() {
    let folder = tempfile::tempdir().unwrap();
    let target = folder.path().join("one");
    std::fs::create_dir(&target).unwrap();
    let command = format!("rm -rf {}", target.display());
    let model = Model::start([
        Reply::Calls {
            text: String::new(),
            calls: vec![(
                "terminal".to_owned(),
                json!({"command": command}).to_string(),
            )],
        },
        Reply::Text(&["Removed"]),
    ])
    .await;
    let api = BotApi::start().await;
    let variables = format!("TELEGRAM_BOT_TOKEN={TOKEN}\n");
    let more = format!(
        "approvals:\n  mode: manual\n  timeout: 2\nterminal:\n  cwd: {}\n",
        folder.path().display()
    );
    let gateway = start_with(&model, &api, &variables, &more).await;
    gateway.wait_for_the_log("✓ telegram connected").await;

    // The bot only makes a pairing code; the CLI lets the owner in.
    api.write(OWNER, "Hello");
    soon(async {
        while texts_to(&api, OWNER).is_empty() {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    let code = code_in(texts_to(&api, OWNER).last().unwrap());
    approve_code(gateway.home(), &code);

    api.write(OWNER, "Remove one");
    let question = api.says("rm -rf").await;
    assert!(target.exists());

    // Take the owner away while the command waits.
    pairing(gateway.home(), &["revoke", "telegram", &OWNER.to_string()]);
    let log = gateway.home().join("logs/gateway.log");
    let unauthorized = || {
        std::fs::read_to_string(&log).map_or(0, |text| {
            text.matches(&format!("Unauthorized user: {OWNER} on telegram"))
                .count()
        })
    };

    // A button press from the removed person is refused, and the command does not run.
    let before = api.calls("answerCallbackQuery").len();
    api.press(OWNER, &question, "Once");
    soon(async {
        while api.calls("answerCallbackQuery").len() == before {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    let refused = api.calls("answerCallbackQuery").pop().unwrap();
    assert!(
        refused["text"]
            .as_str()
            .unwrap()
            .starts_with("This bot is private"),
        "{refused}"
    );
    assert!(target.exists(), "the removed person approved the command");
    assert_eq!(model.requests().len(), 1);

    // A word from the removed person does not answer the question either. The pairing store gives no second code
    // so soon, so the gateway logs the unauthorized user and sends nothing.
    let warnings = unauthorized();
    let said_before = texts_to(&api, OWNER).len();
    api.write(OWNER, "yes");
    soon(async {
        while unauthorized() == warnings {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    assert_eq!(texts_to(&api, OWNER).len(), said_before);
    assert!(target.exists(), "the removed person approved by text");
    assert_eq!(model.requests().len(), 1);

    // The command waits out its approval window and the answer still reaches the removed person's chat.
    let answer = api.says("Removed").await;
    assert_eq!(answer["chat_id"], OWNER.to_string());
    assert!(target.exists());

    // The next message starts no turn.
    let warnings = unauthorized();
    let said_before = texts_to(&api, OWNER).len();
    api.write(OWNER, "Another");
    soon(async {
        while unauthorized() == warnings {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    assert_eq!(texts_to(&api, OWNER).len(), said_before);
    assert_eq!(model.requests().len(), 2);
}

/// `apply_retry_restarts` in `agent/turn_iteration_prep.py` of Hermes: the correction that tries to restart a request
/// more than `api_max_retries` (default 3) times ends the turn. The last correction is then the next user turn.
#[tokio::test]
async fn corrections_in_one_turn_stop_at_the_limit() {
    let model = Model::start([
        Reply::Stuck("Wrong 1"),
        Reply::Stuck("Wrong 2"),
        Reply::Stuck("Wrong 3"),
        Reply::Stuck("Wrong 4"),
        Reply::Text(&["Done after correction"]),
    ])
    .await;
    let api = BotApi::start().await;
    let gateway = start_with(
        &model,
        &api,
        &format!("TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\nHERMES_TELEGRAM_FOLLOWUP_GRACE_SECONDS=0\n"),
        "",
    )
    .await;
    gateway.wait_for_the_log("✓ telegram connected").await;
    api.write(OWNER, "Start");
    requests(&model, 1).await;
    for (index, correction) in ["one", "two", "three"].iter().enumerate() {
        api.write(OWNER, correction);
        requests(&model, index + 2).await;
    }
    api.write(OWNER, "four");
    let failed = api
        .says("⚠️ No reply: the request was cancelled by a new correction on every attempt")
        .await;
    let text = failed["text"].as_str().unwrap().replace('\\', "");
    assert!(
        text.ends_with(
            "the request was cancelled by a new correction on every attempt, so the turn stopped instead of retrying forever. Your last correction is queued as the next message."
        ),
        "{text}"
    );
    api.says("Done after correction").await;
    assert_eq!(model.requests().len(), 5);
    let last = model.last_chat().pop().unwrap();
    assert_eq!(last.0, "user");
    assert!(last.1.ends_with("\n\nfour"), "{last:?}");
    assert!(
        api.texts()
            .iter()
            .any(|text| text.contains("Redirected current run"))
    );
    assert!(!api.texts().iter().any(|text| text.contains("Wrong")));
}

/// `pending_setup_busy_notice` in `gateway/run_turn_setup_guard.py` of Hermes: a follow-up behind a turn that is still
/// starting stays quiet until `HERMES_SESSION_STALL_TIMEOUT`, then gets the notice with at least one minute.
#[tokio::test]
async fn a_slow_start_tells_the_person_that_their_message_waits() {
    let model = Model::start([Reply::Text(&["Finished"]), Reply::Text(&["Later"])]).await;
    let api = BotApi::start().await;
    let variables = format!(
        "TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\nHERMES_SESSION_STALL_TIMEOUT=0.05\n"
    );
    let gateway = start_with(&model, &api, &variables, "").await;
    gateway.wait_for_the_log("✓ telegram connected").await;
    // Hold the write lock that opening the chat needs, so the first turn stays in setup.
    let db = Connection::open(gateway.home().join("state.db")).unwrap();
    db.execute_batch("BEGIN IMMEDIATE").unwrap();
    api.write(OWNER, "First");
    soon(async {
        while api.calls("sendChatAction").is_empty() {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    api.write(OWNER, "Second");
    let notice = api.says("Still starting this turn").await;
    assert_eq!(
        notice["text"].as_str().unwrap().replace('\\', ""),
        "⏳ Still starting this turn (1 min, no agent activity yet). Your message is queued. Use /stop to cancel it and everything queued."
    );
    db.execute_batch("COMMIT").unwrap();
    api.says("Finished").await;
    api.says("Later").await;
    let notices = api
        .texts()
        .into_iter()
        .filter(|text| text.contains("Still starting this turn"))
        .count();
    assert_eq!(notices, 1);
    assert_eq!(model.requests().len(), 2);
}

/// `_hm_busy_preempt` in `gateway/run_inbound.py` of Hermes: while a turn runs and the gateway drains, a new message
/// gets the text for another turn, not the text for new work.
#[tokio::test]
async fn a_message_during_a_turn_is_refused_when_the_gateway_shuts_down() {
    let model = Model::start([Reply::Held(vec!["Final answer".to_owned()])]).await;
    let api = BotApi::start().await;
    let mut gateway = start(&model, &api, "agent:\n  restart_drain_timeout: 5\n").await;
    api.write(OWNER, "First");
    requests(&model, 1).await;
    gateway.send_signal(Signal::TERM);
    soon(async {
        while gateway.state()["gateway_state"] != "draining" {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    api.write(OWNER, "Second");
    let refused = api.says("not accepting another turn right now").await;
    assert_eq!(
        refused["text"].as_str().unwrap().replace('\\', ""),
        "⏳ Gateway is shutting down and is not accepting another turn right now."
    );
    assert_eq!(model.requests().len(), 1);
    model.go_on();
    api.says("Final answer").await;
    gateway.wait().await;
}

/// `drain_rejected_new_work` in `gateway/run_inbound_hooks.py` of Hermes: during a drain, a person with no turn gets
/// the text for new work, not the text for another turn.
#[tokio::test]
async fn a_message_is_refused_when_the_gateway_shuts_down_with_no_turn() {
    let other = OWNER + 1;
    let model = Model::start([Reply::Held(vec!["Final answer".to_owned()])]).await;
    let api = BotApi::start().await;
    let variables = format!("TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER},{other}\n");
    let mut gateway = start_with(
        &model,
        &api,
        &variables,
        "agent:\n  restart_drain_timeout: 5\n",
    )
    .await;
    gateway.wait_for_the_log("✓ telegram connected").await;
    api.write(OWNER, "First");
    requests(&model, 1).await;
    gateway.send_signal(Signal::TERM);
    soon(async {
        while gateway.state()["gateway_state"] != "draining" {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    api.write(other, "Second");
    let refused = api.says("not accepting new work right now").await;
    assert_eq!(
        refused["text"].as_str().unwrap().replace('\\', ""),
        "⏳ Gateway is shutting down and is not accepting new work right now."
    );
    assert_eq!(model.requests().len(), 1);
    model.go_on();
    api.says("Final answer").await;
    gateway.wait().await;
}

/// Hermes marks the window of `/status` and `/context` with `(pinned)` when `model.context_length` set it in the
/// settings (`agent/context_pin.py` and `agent/context_breakdown.py`). The saved `/context` answers are in
/// `crates/prompt/tests/hermes/context_command.json` (MIT, see `test-kit/HERMES-LICENSE`).
#[tokio::test]
async fn status_and_context_say_pinned_for_a_window_from_the_settings() {
    let model = Model::start([Reply::Text(&["Hello"])]).await;
    let api = BotApi::start().await;
    let variables = format!("TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\n");
    let gateway = start_with_parts(
        &model,
        &api,
        &variables,
        "  context_length: 131072\n",
        "",
        &[],
        &[],
    )
    .await;
    gateway.wait_for_the_log("✓ telegram connected").await;
    api.write(OWNER, "Hi");
    api.says("Hello").await;
    api.write(OWNER, "/status");
    let status = api.says("(pinned)").await;
    let status = status["text"].as_str().unwrap().replace('\\', "");
    assert!(status.contains(" / 131,072 (0%) (pinned)"), "{status}");
    assert!(!status.contains("(fallback)"), "{status}");
    api.write(OWNER, "/context");
    let context = api.says("Window: 131,072 tokens (pinned)").await;
    let context = context["text"].as_str().unwrap().replace('\\', "");
    assert!(
        context.contains("Window: 131,072 tokens (pinned)"),
        "{context}"
    );
    assert!(!context.contains("(fallback)"), "{context}");
}
