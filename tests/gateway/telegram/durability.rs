//! End-to-end Telegram durability tests matching Hermes v1.0.8:
//! - Waiting Telegram messages and retained media survive `SIGTERM` and `SIGKILL` in FIFO order.
//! - Mid-turn `SIGKILL` self-settles with `LOST_CHAT_TURN_NOTICE` and drains follow-ups.
//! - Revoked users' waiting messages stay queued until re-authorized.
//! - `/stop` cancels durable queued rows; duplicate `message_id` is idempotent and conflicts refuse.
//! - Drain timeout marks `resume_pending`, skips `.clean_shutdown`, and auto-resumes a chat from before the queue.
//! - Restart-loop breaker trips after 3 chained boots and leaves the session `resume_pending`.
//! - Crash-left persisted replies are adopted into `delivery_obligations` and delivered once.
//! - Flood-refused and uncertain streamed finals are ledgered and redelivered with Hermes markers.

use ferrmes_storage::{AdmissionIntent, NewAdmission, Store, StoreOptions};
use ferrmes_types::{Json, SessionId};
use rusqlite::Connection;

use super::*;

fn now_f64() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs_f64()
}

async fn restart_after(gateway: &mut Gateway, signal: Signal) {
    gateway.send_signal(signal);
    gateway.wait().await;
    gateway.process = command(gateway.home()).spawn().unwrap();
    gateway.wait_for_the_start().await;
    gateway.wait_for_the_log("✓ telegram connected").await;
}

fn count_admissions(home: &Path, status: &str) -> i64 {
    let db = Connection::open(home.join("state.db")).unwrap();
    db.query_row(
        "SELECT COUNT(*) FROM session_admissions WHERE status = ?1",
        [status],
        |row| row.get(0),
    )
    .unwrap_or(0)
}

async fn wait_admissions(home: &Path, status: &str, expected: i64) {
    let waited = timeout(PATIENCE, async {
        while count_admissions(home, status) < expected {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    if waited.is_err() {
        let db = Connection::open(home.join("state.db")).unwrap();
        let mut stmt = db
            .prepare("SELECT admission_id, status, request_id FROM session_admissions")
            .unwrap();
        let rows: Vec<(String, String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .flatten()
            .collect();
        let log = std::fs::read_to_string(home.join("logs/gateway.log")).unwrap_or_default();
        panic!("expected {expected} {status} admissions, got {rows:?}\n{log}");
    }
}

/// Returns what Telegram sends.
fn write_with_id(api: &BotApi, user: i64, message_id: i64, text: &str) -> Value {
    let mut script = api.script.lock().unwrap();
    script.updated += 1;
    let update = json!({
        "update_id": script.updated,
        "message": {
            "message_id": message_id,
            "date": now(),
            "chat": {"id": user, "type": "private", "first_name": "Ada"},
            "from": {"id": user, "is_bot": false, "first_name": "Ada"},
            "text": text,
        }
    });
    script.updates.push_back(update.clone());
    update
}

/// Saves the waiting message again as an older version did, which did not keep the connection with a message.
/// The bot then knows no message of before, as after a crash between the saved message and its receipt.
fn save_as_an_older_version(home: &Path) {
    let bot = TOKEN.split(':').next().unwrap();
    std::fs::remove_file(home.join(format!("telegram_update_receipts_{bot}.json"))).unwrap();
    let file = home.join("state.db");
    let db = Connection::open(&file).unwrap();
    let text = |name| move |row: &rusqlite::Row<'_>| row.get::<_, String>(name);
    let (principal, chat, request, payload) = db
        .query_row(
            "DELETE FROM session_admissions WHERE status = 'queued'
             RETURNING principal_id, target_session_id, request_id, json_remove(payload_json, '$.native_text_v1.provenance')",
            [],
            |row| Ok((text(0)(row)?, text(1)(row)?, text(2)(row)?, text(3)(row)?)),
        )
        .unwrap();
    let epoch = db.query_row("SELECT epoch FROM runtime_epoch", [], |row| row.get(0));
    let mut store = Store::open(&file, StoreOptions::default()).unwrap();
    let saved = store.admit_session_input(NewAdmission {
        epoch: epoch.unwrap(),
        principal_id: &principal,
        session_id: &SessionId::new(chat).unwrap(),
        request_id: &request,
        payload: &Json::parse(&payload).unwrap(),
        intent: AdmissionIntent::Queue,
        api: None,
    });
    assert!(saved.unwrap().1);
}

/// Makes the chat one from before the queue. Hermes runs only the interrupted turn of such a chat again by itself: a chat
/// with an entry of the queue waits for the next message (`holds_admission` in `gateway/session_authorities.py`).
fn forget_the_queue(home: &Path) {
    let db = Connection::open(home.join("state.db")).unwrap();
    let forgotten = db.execute("DELETE FROM session_admissions", []).unwrap();
    assert_eq!(forgotten, 1);
}

fn write_photo(api: &BotApi, user: i64, caption: &str) {
    api.put(
        "message",
        json!({
            "date": now(),
            "chat": {"id": user, "type": "private", "first_name": "Ada"},
            "from": {"id": user, "is_bot": false, "first_name": "Ada"},
            "caption": caption,
            "photo": [{"file_id": "photo", "file_unique_id": "1", "width": 10, "height": 10, "file_size": 8}],
        }),
    );
}

fn find_files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(find_files_under(&path));
        } else if path.is_file() {
            out.push(path);
        }
    }
    out
}

/// Waiting Telegram text and photo messages survive a gateway stop (even after staging media is
/// removed) and drain in FIFO order after restart.
#[tokio::test]
async fn waiting_messages_and_retained_media_survive_stop_in_fifo_order() {
    let model = Model::start([
        Reply::Held(vec!["First answer".to_owned()]),
        Reply::Text(&["Second answer"]),
        Reply::Text(&["Third photo answer"]),
    ])
    .await;
    let api = BotApi::start().await;
    let mut gateway = start(
        &model,
        &api,
        "display:\n  busy_input_mode: queue\n  busy_text_debounce_seconds: 0\n  busy_text_hard_cap_seconds: 0\nagent:\n  restart_drain_timeout: 5\n",
    )
    .await;

    api.write(OWNER, "First");
    soon(async {
        while model.requests().is_empty() {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;

    api.write(OWNER, "Second");
    wait_admissions(gateway.home(), "queued", 1).await;
    write_photo(&api, OWNER, "Third with photo");
    wait_admissions(gateway.home(), "queued", 2).await;

    // Retained content-addressed copy exists under cache/documents/native-inputs.
    let retained_dir = gateway.home().join("cache/documents/native-inputs");
    let retained = find_files_under(&retained_dir);
    assert_eq!(retained.len(), 1, "expected 1 retained photo: {retained:?}");

    // Delete original staging cache image so only the retained copy remains.
    let staging_images = gateway.home().join("cache/images");
    if staging_images.exists() {
        std::fs::remove_dir_all(&staging_images).unwrap();
    }

    // Stop cleanly while turn 1 finishes; queued rows 2 & 3 stay queued across shutdown.
    gateway.send_signal(Signal::TERM);
    soon(async {
        while gateway.state()["gateway_state"] != "draining" {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    model.go_on();
    api.says("First answer").await;
    gateway.wait().await;
    assert!(gateway.home().join(".clean_shutdown").exists());
    assert_eq!(count_admissions(gateway.home(), "queued"), 2);

    // Restart and verify FIFO drain of Second then Third with retained photo.
    gateway.process = command(gateway.home()).spawn().unwrap();
    gateway.wait_for_the_start().await;
    api.says("Second answer").await;
    api.says("Third photo answer").await;

    let texts = api.texts();
    let pos_second = texts
        .iter()
        .position(|t| t.contains("Second answer"))
        .unwrap();
    let pos_third = texts
        .iter()
        .position(|t| t.contains("Third photo answer"))
        .unwrap();
    assert!(pos_second < pos_third, "FIFO violated: {texts:?}");
    assert_eq!(model.requests().len(), 3);
    let last_user = model.last_chat().pop().unwrap();
    assert!(
        last_user.1.contains("Third with photo"),
        "expected caption in third turn: {last_user:?}"
    );
    assert!(
        last_user.1.contains("native-inputs"),
        "expected retained media path in third turn: {last_user:?}"
    );
}

/// Mid-turn SIGKILL fences the in-flight chat turn `unknown`, self-settles it with the lost-turn
/// notice without re-running it, and drains waiting follow-ups in FIFO order.
#[tokio::test]
async fn mid_turn_sigkill_settles_lost_turn_with_notice_and_drains_followup() {
    let model = Model::start([
        Reply::Held(vec!["Should never complete".to_owned()]),
        Reply::Text(&["Followup answered"]),
    ])
    .await;
    let api = BotApi::start().await;
    let mut gateway = start(
        &model,
        &api,
        "display:\n  busy_input_mode: queue\n  busy_text_debounce_seconds: 0\n  busy_text_hard_cap_seconds: 0\n",
    )
    .await;

    api.write(OWNER, "Run risky task");
    soon(async {
        while model.requests().is_empty() {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    api.write(OWNER, "Queued followup");
    wait_admissions(gateway.home(), "queued", 1).await;

    // Hard crash mid-turn.
    restart_after(&mut gateway, Signal::KILL).await;

    let notice = api
        .says("ferrmes restarted before it finished your last message")
        .await;
    assert!(
        notice["text"]
            .as_str()
            .unwrap()
            .contains("stopped and will not be run again"),
        "{notice}"
    );
    api.says("Followup answered").await;

    // Model saw only 2 requests total: the killed turn before crash and the queued followup after.
    assert_eq!(model.requests().len(), 2);
    let log = std::fs::read_to_string(gateway.home().join("logs/gateway.log")).unwrap_or_default();
    assert!(
        !log.contains("Use /discard"),
        "self-settling chat turn must not emit /discard barrier warning:\n{log}"
    );
}

/// A message that `max_concurrent_sessions` refused has its answer, so Hermes settles it as completed. A crash after it
/// neither asks it again nor calls it lost.
#[tokio::test]
async fn a_message_beyond_the_limit_is_not_lost_in_a_crash() {
    const LOST: &str = "ferrmes restarted before it finished your last message";
    let model = Model::start([
        Reply::Held(vec!["Should never complete".to_owned()]),
        Reply::Text(&["Fresh answer"]),
    ])
    .await;
    let api = BotApi::start().await;
    let mut gateway = start_for_two(&model, &api, "max_concurrent_sessions: 1\n").await;
    api.write(OWNER, "Long");
    requests(&model, 1).await;
    api.write(OTHER, "Me too");
    api.says("ferrmes is at the active session limit (1/1).")
        .await;
    wait_admissions(gateway.home(), "terminal", 1).await;

    restart_after(&mut gateway, Signal::KILL).await;

    assert_eq!(api.says(LOST).await["chat_id"], OWNER.to_string());
    api.write(OTHER, "Hello");
    let answer = api.says("Fresh answer").await;
    assert_eq!(answer["chat_id"], OTHER.to_string());
    let texts = api.texts();
    assert_eq!(texts.iter().filter(|text| text.contains(LOST)).count(), 1);
    let asked = model.requests();
    assert_eq!(asked.len(), 2);
    assert!(!asked[1].to_string().contains("Me too"), "{}", asked[1]);
}

/// A waiting Telegram message whose sender is later revoked stays queued (never dropped or run)
/// and drains automatically once the sender is re-authorized.
#[tokio::test]
async fn revoked_user_waiting_message_stays_queued_until_reauthorized() {
    let model = Model::start([
        Reply::Held(vec!["First done".to_owned()]),
        Reply::Text(&["After reauth"]),
    ])
    .await;
    let api = BotApi::start().await;
    let mut gateway = start(
        &model,
        &api,
        "display:\n  busy_input_mode: queue\n  busy_text_debounce_seconds: 0\n  busy_text_hard_cap_seconds: 0\nagent:\n  restart_drain_timeout: 5\n",
    )
    .await;

    api.write(OWNER, "First");
    soon(async {
        while model.requests().is_empty() {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    api.write(OWNER, "Wait for reauth");
    wait_admissions(gateway.home(), "queued", 1).await;

    gateway.send_signal(Signal::TERM);
    soon(async {
        while gateway.state()["gateway_state"] != "draining" {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    model.go_on();
    api.says("First done").await;
    gateway.wait().await;

    // Revoke OWNER before restart.
    std::fs::write(
        gateway.home().join(".env"),
        format!("TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS=999999\n"),
    )
    .unwrap();
    gateway.process = command(gateway.home()).spawn().unwrap();
    gateway.wait_for_the_start().await;
    gateway
        .wait_for_the_log("permission_denied (kept queued)")
        .await;
    assert_eq!(model.requests().len(), 1);
    assert_eq!(count_admissions(gateway.home(), "queued"), 1);

    // Re-authorize OWNER and restart -> queued message now drains.
    gateway.send_signal(Signal::TERM);
    gateway.wait().await;
    std::fs::write(
        gateway.home().join(".env"),
        format!("TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\n"),
    )
    .unwrap();
    gateway.process = command(gateway.home()).spawn().unwrap();
    gateway.wait_for_the_start().await;
    api.says("After reauth").await;
    assert_eq!(model.requests().len(), 2);
}

/// `/stop` cancels durable queued admissions so they do not wake up after restart.
#[tokio::test]
async fn stop_cancels_durable_queued_messages_across_restart() {
    let model = Model::start([
        Reply::Held(vec!["Held".to_owned()]),
        Reply::Text(&["Fresh after restart"]),
    ])
    .await;
    let api = BotApi::start().await;
    let mut gateway = start(
        &model,
        &api,
        "display:\n  busy_input_mode: queue\n  busy_text_debounce_seconds: 0\n  busy_text_hard_cap_seconds: 0\n",
    )
    .await;

    api.write(OWNER, "First");
    soon(async {
        while model.requests().is_empty() {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    api.write(OWNER, "Should be cancelled");
    wait_admissions(gateway.home(), "queued", 1).await;

    api.write(OWNER, "/stop");
    api.says("Stopped. You can continue this session.").await;
    soon(async {
        while count_admissions(gateway.home(), "queued") != 0 {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;

    restart_after(&mut gateway, Signal::TERM).await;
    api.write(OWNER, "Fresh");
    api.says("Fresh after restart").await;
    let chat = model.last_chat();
    assert!(
        !chat.iter().any(|(_, t)| t.contains("Should be cancelled")),
        "cancelled message leaked into model: {chat:?}"
    );
}

/// Duplicate `message_id` with identical payload is idempotent; different payload under the same
/// `message_id` refuses with `ALREADY_ADMITTED_REPLY`.
#[tokio::test]
async fn duplicate_message_id_is_idempotent_and_conflict_refuses() {
    let model = Model::start([
        Reply::Held(vec!["First".to_owned()]),
        Reply::Text(&["Second original"]),
    ])
    .await;
    let api = BotApi::start().await;
    let gateway = start(
        &model,
        &api,
        "display:\n  busy_input_mode: queue\n  busy_text_debounce_seconds: 0\n  busy_text_hard_cap_seconds: 0\n",
    )
    .await;

    api.write(OWNER, "First");
    soon(async {
        while model.requests().is_empty() {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;

    write_with_id(&api, OWNER, 777, "Original text");
    wait_admissions(gateway.home(), "queued", 1).await;
    write_with_id(&api, OWNER, 777, "Original text");
    write_with_id(&api, OWNER, 777, "Different conflicting text");

    api.says("ferrmes already received a different message under this message id")
        .await;
    assert_eq!(count_admissions(gateway.home(), "queued"), 1);

    model.go_on();
    api.says("First").await;
    api.says("Second original").await;
    assert_eq!(model.requests().len(), 2);
}

/// The task: "ferrmes starts or stops that chat app as Hermes v1.0.8 does", which keeps the connection with each message.
/// A message that an older version saved has none. It gets its answer after the update, and it is still the same message
/// when Telegram sends it again (`legacy` in `_snapshot_native` of `gateway/session_envelope.py`).
#[tokio::test]
async fn a_message_of_an_older_version_stays_the_same_message() {
    let model = Model::start([
        Reply::Held(vec!["First done".to_owned()]),
        Reply::Held(vec!["Second done".to_owned()]),
        Reply::Text(&["Third done"]),
    ])
    .await;
    let api = BotApi::start().await;
    // Without these pauses, the bot joins messages only when they come in one answer of Telegram.
    let variables = format!(
        "TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\nHERMES_TELEGRAM_TEXT_BATCH_DELAY_SECONDS=0\n"
    );
    let settings = "display:\n  busy_input_mode: queue\n  busy_text_debounce_seconds: 0\n  busy_text_hard_cap_seconds: 0\nagent:\n  restart_drain_timeout: 60\n";
    let mut gateway = start_with(&model, &api, &variables, settings).await;
    gateway.wait_for_the_log("✓ telegram connected").await;
    api.write(OWNER, "First");
    requests(&model, 1).await;
    let second = write_with_id(&api, OWNER, 777, "Second");
    wait_admissions(gateway.home(), "queued", 1).await;
    gateway.send_signal(Signal::TERM);
    soon(async {
        while gateway.state()["gateway_state"] != "draining" {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    model.go_on();
    gateway.wait().await;
    save_as_an_older_version(gateway.home());

    gateway.process = command(gateway.home()).spawn().unwrap();
    requests(&model, 2).await;
    api.script.lock().unwrap().updates.push_back(second);
    let log = || std::fs::read_to_string(gateway.home().join("logs/gateway.log")).unwrap();
    soon(async {
        while log().matches("(6 chars)").count() < 2 {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    api.write(OWNER, "Third");
    wait_admissions(gateway.home(), "queued", 1).await;
    model.go_on();
    api.says("Third done").await;
    let answers = ["First done", "Second done", "Third done"];
    let texts = api.texts().into_iter();
    let texts: Vec<_> = texts
        .filter(|text| !text.contains("No home channel is set"))
        .collect();
    assert_eq!(texts, answers);
    assert_eq!(model.last_chat().pop().unwrap().1, "Third");
}

/// When graceful shutdown drain times out with an active Telegram turn, ferrmes skips
/// `.clean_shutdown`, keeps `resume_pending=true`, and automatically resumes the turn on restart
/// with the Hermes recovery system note.
#[tokio::test]
async fn drain_timeout_auto_resumes_interrupted_turn_after_restart() {
    let model = Model::start([
        Reply::Held(vec!["Interrupted before finish".to_owned()]),
        Reply::Text(&["Automatically resumed answer"]),
    ])
    .await;
    let api = BotApi::start().await;
    let mut gateway = start(&model, &api, "agent:\n  restart_drain_timeout: 0.4\n").await;

    api.write(OWNER, "Finish this long task");
    soon(async {
        while model.requests().is_empty() {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;

    // SIGTERM without releasing the held model -> drain times out and interrupts the turn.
    gateway.send_signal(Signal::TERM);
    gateway.wait().await;
    assert!(
        !gateway.home().join(".clean_shutdown").exists(),
        ".clean_shutdown must not be written after drain timeout"
    );
    forget_the_queue(gateway.home());

    // Restart with no new user message -> turn auto-resumes with recovery note.
    gateway.process = command(gateway.home()).spawn().unwrap();
    gateway.wait_for_the_start().await;
    api.says("Automatically resumed answer").await;

    assert_eq!(model.requests().len(), 2);
    let resumed_chat = model.last_chat();
    let last_user = resumed_chat
        .iter()
        .rev()
        .find(|(role, _)| role == "user")
        .unwrap();
    assert!(
        last_user
            .1
            .contains("[System note: The previous turn was interrupted by a gateway shutdown; the gateway is now back online."),
        "missing resume recovery note: {last_user:?}"
    );

    // `resume_pending` is cleared after the resumed turn succeeds.
    let db = Connection::open(gateway.home().join("state.db")).unwrap();
    let entry_json: String = db
        .query_row(
            "SELECT entry_json FROM gateway_routing WHERE entry_json LIKE '%telegram%' LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let entry: Value = serde_json::from_str(&entry_json).unwrap();
    assert_eq!(entry["resume_pending"], false, "{entry}");
}

/// Three chained restart-interrupted boots trip the restart-loop breaker, skipping auto-resume
/// while leaving `resume_pending=true` for the next real user message.
#[tokio::test]
async fn restart_loop_guard_trips_on_third_boot_and_preserves_resume_pending() {
    let model = Model::start([
        Reply::Text(&["Initial ok"]),
        Reply::Text(&["Manual continue ok"]),
    ])
    .await;
    let api = BotApi::start().await;
    let mut gateway = start(&model, &api, "").await;

    api.write(OWNER, "Hello");
    api.says("Initial ok").await;
    gateway.send_signal(Signal::TERM);
    gateway.wait().await;

    // Simulate 2 prior chained restart-interrupted boots and a pending resume on the session.
    std::fs::remove_file(gateway.home().join(".clean_shutdown")).ok();
    let guard_dir = gateway.home().join("gateway");
    std::fs::create_dir_all(&guard_dir).unwrap();
    let ts = now_f64();
    std::fs::write(
        guard_dir.join("restart_loop.json"),
        json!({"boots": [ts - 40.0, ts - 20.0]}).to_string(),
    )
    .unwrap();
    let db = Connection::open(gateway.home().join("state.db")).unwrap();
    db.execute(
        "UPDATE gateway_routing SET entry_json = json_set(entry_json, '$.resume_pending', json('true'), '$.resume_reason', 'shutdown_timeout', '$.last_resume_marked_at', ?1)",
        [ts],
    )
    .unwrap();
    drop(db);

    gateway.process = command(gateway.home()).spawn().unwrap();
    gateway.wait_for_the_start().await;
    gateway
        .wait_for_the_log("Restart-loop breaker TRIPPED")
        .await;
    assert_eq!(model.requests().len(), 1);

    // Next real user message receives the recovery note and clears resume_pending.
    api.write(OWNER, "Go ahead now");
    api.says("Manual continue ok").await;
    assert_eq!(model.requests().len(), 2);
    let last_user = model
        .last_chat()
        .into_iter()
        .rev()
        .find(|(role, _)| role == "user")
        .unwrap();
    assert!(
        last_user
            .1
            .contains("The previous turn was interrupted by a gateway shutdown")
            && last_user.1.ends_with("\n\nGo ahead now"),
        "{last_user:?}"
    );
}

/// A persisted final assistant reply left behind when the process died before ledgering is adopted
/// on startup and delivered once with `[Recovered after gateway restart]` and zero model calls.
#[tokio::test]
async fn crash_left_persisted_reply_is_adopted_and_delivered_without_model_call() {
    let model = Model::start([Reply::Text(&["Initial"])]).await;
    let api = BotApi::start().await;
    let mut gateway = start(&model, &api, "").await;

    api.write(OWNER, "Initial q");
    api.says("Initial").await;
    gateway.send_signal(Signal::TERM);
    gateway.wait().await;

    // Simulate a hard crash right after committing the final assistant row before ledgering.
    std::fs::remove_file(gateway.home().join(".clean_shutdown")).ok();
    let db = Connection::open(gateway.home().join("state.db")).unwrap();
    let (session_key, entry_json): (String, String) = db
        .query_row(
            "SELECT session_key, entry_json FROM gateway_routing WHERE entry_json LIKE '%telegram%' LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    let entry: Value = serde_json::from_str(&entry_json).unwrap();
    let session_id = entry["session_id"].as_str().unwrap().to_owned();
    let ts = now_f64();
    db.execute(
        "INSERT INTO messages (session_id, role, content, timestamp) VALUES (?1, 'user', 'Did you save it?', ?2)",
        rusqlite::params![&session_id, ts - 2.0],
    )
    .unwrap();
    db.execute(
        "INSERT INTO messages (session_id, role, content, timestamp) VALUES (?1, 'assistant', 'Persisted before crash', ?2)",
        rusqlite::params![&session_id, ts],
    )
    .unwrap();
    db.execute(
        "UPDATE gateway_routing SET entry_json = json_set(entry_json, '$.active_turn_token', 'crash-tok-1', '$.active_turn_started_at', ?1) WHERE session_key = ?2",
        rusqlite::params![ts - 3.0, &session_key],
    )
    .unwrap();
    drop(db);

    gateway.process = command(gateway.home()).spawn().unwrap();
    gateway.wait_for_the_start().await;

    let recovered = api.says("Persisted before crash").await;
    let text = recovered["text"].as_str().unwrap().replace('\\', "");
    assert!(
        text.starts_with(
            "♻️ Recovered reply — the gateway restarted during delivery, so this may be a duplicate:\n\nPersisted before crash"
        ),
        "{text}"
    );
    // Still only 1 model request (the initial turn before restart).
    assert_eq!(model.requests().len(), 1);
}

/// A final Telegram reply refused by flood control (> 60s inline cap) is recorded in
/// `delivery_obligations`, survives a crash, and is redelivered once with the flood marker.
#[tokio::test]
async fn flood_refused_final_survives_crash_and_redelivers_with_flood_marker() {
    let model = Model::start([Reply::Text(&["Flooded answer"])]).await;
    let api = BotApi::start().await;
    api.script.lock().unwrap().flood_on_text = Some(("Flooded answer".to_owned(), 90));
    let mut gateway = start(&model, &api, "").await;

    api.write(OWNER, "Say something");
    soon(async {
        let db = Connection::open(gateway.home().join("state.db")).unwrap();
        loop {
            let count: i64 = db
                .query_row(
                    "SELECT COUNT(*) FROM delivery_obligations WHERE state = 'failed' AND last_error LIKE 'flood_control:%'",
                    [],
                    |row| row.get(0),
                )
                .unwrap_or(0);
            if count >= 1 {
                break;
            }
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;

    // Crash the gateway, clear the flood refusal, remove cooldown file, and backdate updated_at so
    // the boot sweep redelivers immediately.
    gateway.send_signal(Signal::KILL);
    gateway.wait().await;
    api.script.lock().unwrap().flood_on_text = None;
    for entry in std::fs::read_dir(gateway.home())
        .into_iter()
        .flatten()
        .flatten()
    {
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with("telegram_flood_cooldown_")
        {
            std::fs::remove_file(entry.path()).ok();
        }
    }
    let db = Connection::open(gateway.home().join("state.db")).unwrap();
    db.execute(
        "UPDATE delivery_obligations SET updated_at = updated_at - 120.0",
        [],
    )
    .unwrap();
    drop(db);

    gateway.process = command(gateway.home()).spawn().unwrap();
    gateway.wait_for_the_start().await;

    let redelivered = api
        .says("the messaging platform's rate limit refused the original")
        .await;
    let text = redelivered["text"].as_str().unwrap().replace('\\', "");
    assert!(
        text.contains(
            "♻️ Recovered reply — the messaging platform's rate limit refused the original, so part of it may already have arrived above:\n\nFlooded answer"
        ),
        "{text}"
    );
    assert_eq!(model.requests().len(), 1);
}

/// An uncertain streamed final (HTTP 504 on `sendMessage`) is ledgered as failed instead of being
/// silently duplicated right away, and redelivered once with the duplicate/recovery marker.
#[tokio::test]
async fn uncertain_streamed_final_is_ledgered_without_immediate_duplicate() {
    let model = Model::start([Reply::Text(&["Uncertain streamed answer"])]).await;
    let api = BotApi::start().await;
    api.script.lock().unwrap().status_on_text = Some((
        "Uncertain streamed answer".to_owned(),
        StatusCode::GATEWAY_TIMEOUT,
    ));
    let mut gateway = start(&model, &api, "streaming:\n  enabled: true\n").await;

    api.write(OWNER, "Stream please");
    soon(async {
        let db = Connection::open(gateway.home().join("state.db")).unwrap();
        loop {
            let count: i64 = db
                .query_row(
                    "SELECT COUNT(*) FROM delivery_obligations WHERE state = 'failed' AND last_error = 'Timed out: the streamed send may not have landed'",
                    [],
                    |row| row.get(0),
                )
                .unwrap_or(0);
            if count >= 1 {
                break;
            }
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;

    // Must NOT have immediately sent a silent second copy after the 504.
    let send_count = api
        .calls("sendMessage")
        .into_iter()
        .filter(|c| {
            c["text"]
                .as_str()
                .is_some_and(|t| t.contains("Uncertain streamed answer"))
        })
        .count();
    assert_eq!(
        send_count, 1,
        "expected exactly 1 uncertain send before redelivery"
    );

    // Clear 504, kill and restart -> boot sweep redelivers once with marker and zero second model call.
    gateway.send_signal(Signal::KILL);
    gateway.wait().await;
    api.script.lock().unwrap().status_on_text = None;
    let db = Connection::open(gateway.home().join("state.db")).unwrap();
    db.execute(
        "UPDATE delivery_obligations SET updated_at = updated_at - 120.0",
        [],
    )
    .unwrap();
    drop(db);

    gateway.process = command(gateway.home()).spawn().unwrap();
    gateway.wait_for_the_start().await;

    let redelivered = api.says("the gateway restarted during delivery").await;
    let text = redelivered["text"].as_str().unwrap().replace('\\', "");
    assert!(
        text.contains(
            "♻️ Recovered reply — the gateway restarted during delivery, so this may be a duplicate:\n\nUncertain streamed answer"
        ),
        "{text}"
    );
    assert_eq!(model.requests().len(), 1);
}

/// A Telegram message arriving while a `resume_pending` auto-resume turn is in flight drains
/// automatically once the auto-resume finishes instead of staying stranded in `session_admissions`.
#[tokio::test]
async fn queued_message_arriving_during_auto_resume_drains_after_resume() {
    let model = Model::start([
        Reply::Held(vec!["Interrupted turn".to_owned()]),
        Reply::Held(vec!["Auto-resumed turn".to_owned()]),
        Reply::Text(&["Follow-up drained after resume"]),
    ])
    .await;
    let api = BotApi::start().await;
    let mut gateway = start(
        &model,
        &api,
        "display:\n  busy_input_mode: queue\n  busy_text_debounce_seconds: 0\n  busy_text_hard_cap_seconds: 0\nagent:\n  restart_drain_timeout: 0.4\n  gateway_startup_restore_drain_timeout: 0.3\n",
    )
    .await;

    api.write(OWNER, "Start long work");
    soon(async {
        while model.requests().is_empty() {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;

    // Drain timeout marks resume_pending and skips .clean_shutdown.
    gateway.send_signal(Signal::TERM);
    gateway.wait().await;
    forget_the_queue(gateway.home());

    // Restart: auto-resume starts (request #2) and holds; once restore gate opens, send a new message.
    gateway.process = command(gateway.home()).spawn().unwrap();
    gateway.wait_for_the_start().await;
    soon(async {
        while model.requests().len() < 2 {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    api.write(OWNER, "Follow up while resuming");
    wait_admissions(gateway.home(), "queued", 1).await;

    // Release auto-resume -> follow-up must drain automatically without another message or restart.
    model.go_on();
    api.says("Auto-resumed turn").await;
    api.says("Follow-up drained after resume").await;
    assert_eq!(model.requests().len(), 3);
}

/// An uncertain streamed final containing a `MEDIA:` directive ledgers only the extracted text,
/// never raw `MEDIA:` markup.
#[tokio::test]
async fn uncertain_streamed_final_strips_media_directives_before_ledgering() {
    let dir = tempfile::tempdir().unwrap();
    let doc = dir.path().join("note.txt");
    std::fs::write(&doc, "hello").unwrap();
    let raw_answer = format!("Report ready.\nMEDIA:{}", doc.display());
    let model = Model::start([Reply::Calls {
        text: raw_answer,
        calls: vec![],
    }])
    .await;
    let api = BotApi::start().await;
    api.script.lock().unwrap().status_on_text =
        Some(("Report ready.".to_owned(), StatusCode::GATEWAY_TIMEOUT));
    let gateway = start(&model, &api, "streaming:\n  enabled: true\n").await;

    api.write(OWNER, "Send report");
    let ledgered_content = soon(async {
        let db = Connection::open(gateway.home().join("state.db")).unwrap();
        loop {
            let content: rusqlite::Result<String> = db.query_row(
                "SELECT content FROM delivery_obligations WHERE state = 'failed' LIMIT 1",
                [],
                |row| row.get(0),
            );
            if let Ok(content) = content {
                return content;
            }
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    assert_eq!(ledgered_content, "Report ready.");
    assert!(!ledgered_content.contains("MEDIA:"));
}

/// A single session interrupted across 3 consecutive restarts is auto-suspended on boot so it
/// does not loop indefinitely.
#[tokio::test]
async fn stuck_session_auto_suspends_after_three_restart_interruptions() {
    let model = Model::start([Reply::Text(&["Initial ok"])]).await;
    let api = BotApi::start().await;
    let mut gateway = start(&model, &api, "").await;

    api.write(OWNER, "Initial");
    api.says("Initial ok").await;
    gateway.send_signal(Signal::TERM);
    gateway.wait().await;

    // Seed 2 prior strikes on this conversation plus a live crash-left active_turn_token (strike 3).
    std::fs::remove_file(gateway.home().join(".clean_shutdown")).ok();
    let db = Connection::open(gateway.home().join("state.db")).unwrap();
    let (session_key, entry_json): (String, String) = db
        .query_row(
            "SELECT session_key, entry_json FROM gateway_routing WHERE entry_json LIKE '%telegram%' LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    let entry: Value = serde_json::from_str(&entry_json).unwrap();
    let session_id = entry["session_id"].as_str().unwrap().to_owned();
    let conv = entry["created_at"]
        .as_str()
        .or_else(|| entry["session_id"].as_str())
        .unwrap()
        .to_owned();
    let ts = now_f64();
    db.execute(
        "INSERT INTO messages (session_id, role, content, timestamp) VALUES (?1, 'user', 'Stuck prompt', ?2)",
        rusqlite::params![&session_id, ts - 1.0],
    )
    .unwrap();
    db.execute(
        "UPDATE gateway_routing SET entry_json = json_set(entry_json, '$.active_turn_token', 'tok-3', '$.active_turn_started_at', ?1) WHERE session_key = ?2",
        rusqlite::params![ts - 2.0, &session_key],
    )
    .unwrap();
    drop(db);
    std::fs::write(
        gateway.home().join(".restart_failure_counts"),
        json!({
            &session_key: 2,
            "_strikes": { &session_key: [conv, "tok-2"] }
        })
        .to_string(),
    )
    .unwrap();

    gateway.process = command(gateway.home()).spawn().unwrap();
    gateway.wait_for_the_start().await;
    gateway
        .wait_for_the_log("Auto-suspended stuck session")
        .await;

    let db = Connection::open(gateway.home().join("state.db")).unwrap();
    let updated: String = db
        .query_row(
            "SELECT entry_json FROM gateway_routing WHERE session_key = ?1",
            [&session_key],
            |row| row.get(0),
        )
        .unwrap();
    let updated: Value = serde_json::from_str(&updated).unwrap();
    assert_eq!(updated["suspended"], true, "{updated}");
    assert_eq!(model.requests().len(), 1);
}

/// `_run_agent_drain_pending`, `cancel_background_tasks` and `flush_overflow_to_file` in Hermes: when the gateway stops,
/// the command that is next and the one in the slot behind it are lost. The others are messages of the chat after the
/// next start.
#[tokio::test]
async fn commands_that_wait_at_the_end_stay_in_the_chat() {
    let model = Model::start([
        Reply::Held(vec!["Never".to_owned()]),
        Reply::Text(&["Go on"]),
    ])
    .await;
    let api = BotApi::start().await;
    let mut gateway = start(
        &model,
        &api,
        "agent:\n  restart_drain_timeout: 0.4\ndisplay:\n  busy_input_mode: queue\n",
    )
    .await;
    api.write(OWNER, "Work");
    requests(&model, 1).await;
    for (place, command) in ["/one", "/two", "/three"].into_iter().enumerate() {
        api.write(OWNER, command);
        if place == 0 {
            api.says("Queued for the next turn").await;
        }
    }
    api.write(OWNER, "/whoami");
    api.says("run mid-turn").await;
    gateway.send_signal(Signal::TERM);
    gateway.wait().await;
    let file = Connection::open(gateway.home().join("state.db")).unwrap();
    let mut texts = file
        .prepare("SELECT content FROM messages WHERE role = 'user' ORDER BY id")
        .unwrap();
    let texts = texts.query_map([], |row| row.get::<_, String>(0)).unwrap();
    let texts: Vec<_> = texts.map(Result::unwrap).collect();
    assert_eq!(texts, ["Work", "/three"]);
    let log = std::fs::read_to_string(gateway.home().join("logs/gateway.log")).unwrap();
    let lost = "gateway.run: Discarding pending follow-up for session agent:main:telegram:dm:42 during gateway shutdown";
    assert!(log.contains(lost), "{log}");
}

/// `_recover_one_payload` in Hermes: a message that waited in a conversation without a chat stays out of `state.db`.
#[tokio::test]
async fn commands_that_wait_at_the_end_make_no_chat() {
    let model = Model::start([]).await;
    let api = BotApi::start().await;
    let config = "quick_commands:\n  slow: {type: exec, command: sleep 60}\n";
    let mut gateway = start(&model, &api, config).await;
    api.write(OWNER, "/slow");
    api.write(OWNER, "/one");
    api.says("Interrupting current task").await;
    api.write(OWNER, "/two");
    api.write(OWNER, "/whoami");
    api.says("Slash commands").await;
    gateway.send_signal(Signal::TERM);
    gateway.wait().await;
    let file = Connection::open(gateway.home().join("state.db")).unwrap();
    let chats = file.query_row("SELECT count(*) FROM sessions", [], |row| {
        row.get::<_, i64>(0)
    });
    assert_eq!(chats.unwrap(), 0);
    let log = std::fs::read_to_string(gateway.home().join("logs/gateway.log")).unwrap();
    let lost = "Cannot recover pending message for agent:main:telegram:dm:42";
    assert!(log.contains(lost), "{log}");
}
