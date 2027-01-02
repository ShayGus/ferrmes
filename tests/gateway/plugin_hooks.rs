//! End-to-end tests for gateway plugin and hook extension points:
//! `pre_gateway_dispatch`, `post_gateway_admission`, `pre_command`, `command:<name>`,
//! `gateway_platform_event`, and `command.observe`.
//!
//! Expected results are compared against Hermes v1.0.8 recordings in `hermes/plugin_hooks.json`
//! (recorded by `test-kit/plugin_hooks_oracle.py`).

use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use base64::{Engine as _, prelude::BASE64_STANDARD};
use hmac::{Hmac, KeyInit as _, Mac as _};
use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::Sha256;
use tokio::time::{sleep, timeout};

use crate::{
    email::{Mail, start_the_servers},
    kit::{A_MOMENT, Gateway, Model, PATIENCE, Reply, command},
    port::free_port,
    sms::Twilio,
    talks::{self, Servers},
    telegram::BotApi,
};

const ORACLE: &str = include_str!("hermes/plugin_hooks.json");
const TOKEN: &str = "123456:made-up-token";
const OWNER: i64 = 42;
const OTHER: i64 = 43;
const STRANGER: i64 = 77;
const WEBHOOK_SECRET: &str = "made-up-secret";

fn write_plugin(home: &Path, name: &str, code: &str) {
    let dir = home.join("plugins").join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("plugin.yaml"), format!("name: {name}\n")).unwrap();
    fs::write(dir.join("__init__.py"), code).unwrap();
}

fn write_hook(home: &Path, name: &str, events: &[&str], code: &str) {
    let dir = home.join("hooks").join(name);
    fs::create_dir_all(&dir).unwrap();
    let list = events
        .iter()
        .map(|e| format!("  - \"{e}\""))
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(
        dir.join("HOOK.yaml"),
        format!("name: {name}\nevents:\n{list}\n"),
    )
    .unwrap();
    fs::write(dir.join("handler.py"), code).unwrap();
}

fn read_jsonl(path: &Path) -> Vec<Value> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn user_prompts(model: &Model) -> Vec<String> {
    model
        .requests()
        .into_iter()
        .filter_map(|req| {
            req["messages"]
                .as_array()?
                .iter()
                .rev()
                .find(|m| m["role"] == "user")
                .and_then(|m| m["content"].as_str())
                .map(str::to_owned)
        })
        .collect()
}

async fn wait_jsonl_count(path: &Path, expected: usize) -> Vec<Value> {
    timeout(PATIENCE, async {
        loop {
            let items = read_jsonl(path);
            if items.len() >= expected {
                return items;
            }
            sleep(A_MOMENT).await;
        }
    })
    .await
    .unwrap_or_else(|_| {
        panic!(
            "timed out waiting for {expected} records in {}",
            path.display()
        )
    })
}

async fn wait_telegram_send(api: &BotApi, expected: usize) -> Vec<Value> {
    timeout(PATIENCE, async {
        loop {
            let calls = api.calls("sendMessage");
            if calls.len() >= expected {
                return calls;
            }
            sleep(A_MOMENT).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {expected} Telegram sendMessage calls"))
}

async fn start_telegram_gateway(
    model: &Model,
    api: &BotApi,
    variables: &str,
    plugin_name: &str,
    setup: impl FnOnce(&Path),
) -> Gateway {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let config = format!(
        "model:\n  provider: custom\n  base_url: {}\n  default: small\n  api_key: secret-1\n\
         auxiliary:\n  title_generation:\n    enabled: false\n\
         plugins:\n  enabled:\n    - {plugin_name}\n\
         platforms:\n  telegram:\n    extra:\n      base_url: {}\n      unauthorized_dm_behavior: pair\n",
        model.base_url(),
        api.base_url
    );
    fs::write(home.join("config.yaml"), config).unwrap();
    fs::write(
        home.join(".env"),
        format!("{variables}TELEGRAM_HOME_CHANNEL={OWNER}\n"),
    )
    .unwrap();
    setup(&home);
    let process = command(&home).spawn().unwrap();
    let gateway = Gateway::of(folder, home, process);
    gateway.wait_for_the_start().await;
    gateway.wait_for_the_log("✓ telegram connected").await;
    gateway
}

/// Tests `pre_gateway_dispatch` on Telegram against Hermes v1.0.8 oracle answers:
/// stranger skip before auth, rewrite, fail-open error, side-channel `gateway.adapters[platform].send`,
/// and `NotImplementedError` on unported proxy attributes (`ferrmes-qbh.1`).
#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end integration test covering five sequential pre_gateway_dispatch cases"
)]
async fn telegram_pre_gateway_dispatch_matches_hermes_oracle() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let model = Model::start([
        Reply::Text(&["agent:rewritten-by-plugin"]),
        Reply::Text(&["agent:boom"]),
    ])
    .await;
    let api = BotApi::start().await;

    let mut record_path = std::path::PathBuf::new();
    let _gateway = start_telegram_gateway(
        &model,
        &api,
        &format!("TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\n"),
        "pre_test",
        |home| {
            record_path = home.join("pre_records.jsonl");
            let code = format!(
                r#"
import json
from pathlib import Path

LOG = Path({log:?})

async def on_pre(event, gateway, session_store):
    rec = {{"text": event.text, "user_id": event.source.user_id, "platform": event.source.platform.value}}
    if event.text == "check-missing":
        errs = []
        for obj, attr in ((gateway, "no_such_attr"), (session_store, "no_such_attr")):
            try:
                getattr(obj, attr)
            except NotImplementedError as e:
                errs.append(str(e))
        rec["missing_errors"] = errs
        with LOG.open("a") as f:
            f.write(json.dumps(rec) + "\n")
        return {{"action": "skip", "reason": "checked"}}
    with LOG.open("a") as f:
        f.write(json.dumps(rec) + "\n")
    if event.text == "drop-stranger":
        return {{"action": "skip", "reason": "stranger-policy"}}
    if event.text == "rewrite-me":
        return {{"action": "rewrite", "text": "rewritten-by-plugin"}}
    if event.text == "boom":
        raise RuntimeError("plugin failure")
    if event.text == "side-send":
        res = await gateway.adapters[event.source.platform].send(event.source.chat_id, "side-channel")
        assert res.success
        return {{"action": "skip", "reason": "side-sent"}}
    return {{"action": "allow"}}

def register(ctx):
    ctx.register_hook("pre_gateway_dispatch", on_pre)
"#,
                log = record_path.to_string_lossy()
            );
            write_plugin(home, "pre_test", &code);
        },
    )
    .await;

    // 1. Stranger message is seen BEFORE auth/pairing and skipped (no pairing/decline reply sent)
    api.write(STRANGER, "drop-stranger");
    let records = wait_jsonl_count(&record_path, 1).await;
    assert_eq!(records[0], oracle["behaviors"]["stranger_skip"]["seen"][0]);

    // 2. Owner message is rewritten before reaching the LLM
    api.write(OWNER, "rewrite-me");
    let sends = wait_telegram_send(&api, 1).await;
    assert_eq!(
        sends[0]["text"].as_str().unwrap().replace("\\-", "-"),
        oracle["behaviors"]["pre_rewrite_and_error"]["r_rw"]
            .as_str()
            .unwrap()
    );

    // 3. Raising plugin fails open and message still reaches the LLM
    api.write(OWNER, "boom");
    let sends = wait_telegram_send(&api, 2).await;
    assert_eq!(
        sends[1]["text"],
        oracle["behaviors"]["pre_rewrite_and_error"]["r_err"]
    );

    // 4. Side-channel adapter.send works and skip suppresses the agent turn
    api.write(OWNER, "side-send");
    let sends = wait_telegram_send(&api, 3).await;
    assert_eq!(
        sends[2]["text"].as_str().unwrap().replace("\\-", "-"),
        "side-channel"
    );

    // 5. Missing attributes on gateway and session_store raise NotImplementedError (ferrmes-qbh.1)
    api.write(OWNER, "check-missing");
    let records = wait_jsonl_count(&record_path, 5).await;
    let missing = records[4]["missing_errors"].as_array().unwrap();
    assert_eq!(missing.len(), 2);
    assert!(
        missing[0]
            .as_str()
            .unwrap()
            .contains("ferrmes does not have gateway.no_such_attr of Hermes v1.0.8 yet")
    );
    assert!(
        missing[1]
            .as_str()
            .unwrap()
            .contains("ferrmes does not have session_store.no_such_attr of Hermes v1.0.8 yet")
    );

    let prompts = user_prompts(&model);
    assert_eq!(prompts.len(), 2);
    assert!(
        prompts[0].contains("rewritten-by-plugin"),
        "got {:?}",
        prompts[0]
    );
    assert!(prompts[1].contains("boom"), "got {:?}", prompts[1]);
}

/// Verifies `pre_gateway_dispatch` runs off the desk loop so another chat and `/stop` proceed
/// while a plugin thinks (matching `ordering` in `hermes/plugin_hooks.json`).
#[tokio::test]
async fn telegram_pre_gateway_dispatch_runs_off_desk_loop_as_in_hermes() {
    let model = Model::start([Reply::Text(&["reply:msgB"]), Reply::Text(&["reply:msgA"])]).await;
    let api = BotApi::start().await;

    let mut gate_file = std::path::PathBuf::new();
    let mut started_file = std::path::PathBuf::new();
    let _gateway = start_telegram_gateway(
        &model,
        &api,
        &format!("TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER},{OTHER}\n"),
        "slow_pre",
        |home| {
            gate_file = home.join("release_gate");
            started_file = home.join("started_a");
            let code = format!(
                r#"
import asyncio
from pathlib import Path

GATE = Path({gate:?})
STARTED = Path({started:?})

async def on_pre(event, gateway, session_store):
    if event.text == "msgA":
        STARTED.write_text("1")
        while not GATE.exists():
            await asyncio.sleep(0.02)
    return {{"action": "allow"}}

def register(ctx):
    ctx.register_hook("pre_gateway_dispatch", on_pre)
"#,
                gate = gate_file.to_string_lossy(),
                started = started_file.to_string_lossy()
            );
            write_plugin(home, "slow_pre", &code);
        },
    )
    .await;

    // Chat A starts thinking in pre_gateway_dispatch
    api.write(OWNER, "msgA");
    timeout(PATIENCE, async {
        while !started_file.exists() {
            sleep(A_MOMENT).await;
        }
    })
    .await
    .unwrap();

    // While Chat A thinks, Chat B completes AND /stop on Chat A replies immediately
    api.write(OTHER, "msgB");
    api.write(OWNER, "/stop");
    let sends = wait_telegram_send(&api, 2).await;
    let texts: Vec<String> = sends
        .iter()
        .filter_map(|c| c["text"].as_str())
        .map(|t| t.replace("\\.", "."))
        .collect();
    assert!(
        texts.iter().any(|t| t == "reply:msgB"),
        "expected reply:msgB, got {texts:?}"
    );
    assert!(
        texts.iter().any(|t| t == "No active task to stop."),
        "expected /stop reply while pre_gateway_dispatch thinks, got {texts:?}"
    );

    // Now release Chat A; msgA proceeds to the agent
    fs::write(&gate_file, "go").unwrap();
    let sends = wait_telegram_send(&api, 3).await;
    assert_eq!(sends[2]["text"], "reply:msgA");
}

/// Tests `post_gateway_admission` (rule PLUG-004 and `ferrmes-1ca.4.1`) against Hermes v1.0.8 oracle:
/// handled with reply (no DB commit, no LLM call, snapshot-only keys), silent consume, fail-open error.
#[tokio::test]
async fn telegram_post_gateway_admission_matches_hermes_oracle() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let model = Model::start([Reply::Text(&["agent:consume-boom"])]).await;
    let api = BotApi::start().await;

    let mut record_path = std::path::PathBuf::new();
    let gateway = start_telegram_gateway(
        &model,
        &api,
        &format!("TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\n"),
        "post_test",
        |home| {
            record_path = home.join("post_records.jsonl");
            let code = format!(
                r#"
import json
from pathlib import Path

LOG = Path({log:?})

def on_post(**kwargs):
    with LOG.open("a") as f:
        f.write(json.dumps({{"keys": sorted(kwargs.keys()), "text": kwargs["text"], "platform": kwargs["platform"]}}) + "\n")
    if kwargs["text"] == "consume-reply":
        return {{"action": "handled", "reply": "handled by plugin"}}
    if kwargs["text"] == "consume-silent":
        return {{"action": "handled"}}
    if kwargs["text"] == "consume-boom":
        raise RuntimeError("post boom")
    return None

def register(ctx):
    ctx.register_hook("post_gateway_admission", on_post)
"#,
                log = record_path.to_string_lossy()
            );
            write_plugin(home, "post_test", &code);
        },
    )
    .await;

    api.write(OWNER, "consume-reply");
    let sends = wait_telegram_send(&api, 1).await;
    assert_eq!(
        sends[0]["text"],
        oracle["behaviors"]["post_admission"]["r_reply"]
    );

    api.write(OWNER, "consume-silent");
    let _ = wait_jsonl_count(&record_path, 2).await;

    api.write(OWNER, "consume-boom");
    let sends = wait_telegram_send(&api, 2).await;
    assert_eq!(
        sends[1]["text"].as_str().unwrap().replace("\\-", "-"),
        oracle["behaviors"]["post_admission"]["r_boom"]
            .as_str()
            .unwrap()
    );

    let records = read_jsonl(&record_path);
    assert_eq!(
        records[0]["keys"],
        oracle["behaviors"]["post_admission"]["payload_keys"]
    );
    let prompts = user_prompts(&model);
    assert_eq!(prompts.len(), 1);
    assert!(prompts[0].contains("consume-boom"));

    // Consumed messages were never committed to session_admissions
    let db = Connection::open(gateway.home().join("state.db")).unwrap();
    let count: i64 = db
        .query_row("SELECT COUNT(*) FROM session_admissions", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(
        count, 1,
        "only the non-consumed boom message should be admitted"
    );
}

/// Tests `pre_command` (observer, canonical alias resolution) and `command:<name>` (deny/handled/rewrite)
/// on Telegram against Hermes v1.0.8 oracle answers.
#[tokio::test]
async fn telegram_pre_command_and_command_hooks_match_hermes_oracle() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let model = Model::start([Reply::Text(&["ok"])]).await;
    let api = BotApi::start().await;

    let mut pre_log = std::path::PathBuf::new();
    let _gateway = start_telegram_gateway(
        &model,
        &api,
        &format!("TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\n"),
        "pre_cmd_obs",
        |home| {
            pre_log = home.join("pre_cmd.jsonl");
            let plugin_code = format!(
                r#"
import json
from pathlib import Path

LOG = Path({log:?})

def on_pre_cmd(**kwargs):
    rec = {{k: kwargs[k] for k in ("surface", "command", "alias_used", "args_raw", "platform")}}
    with LOG.open("a") as f:
        f.write(json.dumps(rec) + "\n")
    return {{"decision": "deny"}}  # observer-only: must be ignored

def register(ctx):
    ctx.register_hook("pre_command", on_pre_cmd)
"#,
                log = pre_log.to_string_lossy()
            );
            write_plugin(home, "pre_cmd_obs", &plugin_code);

            write_hook(
                home,
                "cmd_policy",
                &["command:help", "command:status", "command:new"],
                r#"
def handle(event_type, context):
    if event_type == "command:help":
        return {"decision": "deny"}
    if event_type == "command:status":
        return {"decision": "handled", "message": f"custom status for {context['command']}"}
    if event_type == "command:new":
        return {"decision": "rewrite", "command_name": "whoami", "raw_args": ""}
    return None
"#,
            );
        },
    )
    .await;

    api.write(OWNER, "/help");
    let sends = wait_telegram_send(&api, 1).await;
    assert_eq!(
        sends[0]["text"].as_str().unwrap().replace("\\.", "."),
        oracle["behaviors"]["command_hooks"]["r_deny"]
            .as_str()
            .unwrap()
    );

    api.write(OWNER, "/status");
    let sends = wait_telegram_send(&api, 2).await;
    assert_eq!(
        sends[1]["text"],
        oracle["behaviors"]["command_hooks"]["r_handled"]
    );

    // Alias `/reset` resolves to canonical `new`, then hook rewrites to `/whoami`
    api.write(OWNER, "/reset");
    let sends = wait_telegram_send(&api, 3).await;
    let whoami_reply = sends[2]["text"].as_str().unwrap_or_default();
    assert!(
        whoami_reply.contains("42") || whoami_reply.to_lowercase().contains("user"),
        "expected /whoami output after rewrite, got: {whoami_reply}"
    );

    let pre_records = wait_jsonl_count(&pre_log, 3).await;
    assert_eq!(
        pre_records[0],
        oracle["behaviors"]["command_hooks"]["pre_seen"][0]
    );
    assert_eq!(
        pre_records[1],
        oracle["behaviors"]["command_hooks"]["pre_seen"][1]
    );
    assert_eq!(pre_records[2]["command"], "new");
    assert_eq!(pre_records[2]["alias_used"], "reset");
}

/// Tests `gateway_platform_event` for Telegram reactions and edited messages:
/// authorized user delivers normalized envelope; unauthorized stranger is dropped.
#[tokio::test]
async fn telegram_gateway_platform_event_authorized_vs_unauthorized() {
    let model = Model::start([Reply::Text(&["ok"])]).await;
    let api = BotApi::start().await;

    let mut event_log = std::path::PathBuf::new();
    let _gateway = start_telegram_gateway(
        &model,
        &api,
        &format!("TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\n"),
        "pe_obs",
        |home| {
            event_log = home.join("platform_events.jsonl");
            let code = format!(
                r#"
import json
from pathlib import Path

LOG = Path({log:?})

def on_pe(**kwargs):
    with LOG.open("a") as f:
        f.write(json.dumps({{
            "platform": kwargs["platform"],
            "event_type": kwargs["event_type"],
            "payload": kwargs["payload"],
        }}) + "\n")

def register(ctx):
    ctx.register_hook("gateway_platform_event", on_pe)
"#,
                log = event_log.to_string_lossy()
            );
            write_plugin(home, "pe_obs", &code);
        },
    )
    .await;

    // Unauthorized reaction must be dropped
    api.put(
        "message_reaction",
        json!({
            "chat": {"id": STRANGER, "type": "private"},
            "message_id": 10,
            "user": {"id": STRANGER, "is_bot": false, "first_name": "Mallory"},
            "date": 1_700_000_000,
            "old_reaction": [],
            "new_reaction": [{"type": "emoji", "emoji": "👎"}],
        }),
    );

    // Authorized reaction
    api.put(
        "message_reaction",
        json!({
            "chat": {"id": OWNER, "type": "private"},
            "message_id": 11,
            "user": {"id": OWNER, "is_bot": false, "first_name": "Ada"},
            "date": 1_700_000_001,
            "old_reaction": [],
            "new_reaction": [
                {"type": "emoji", "emoji": "👍"},
                {"type": "custom_emoji", "custom_emoji_id": "999"}
            ],
        }),
    );

    // Authorized edited message
    api.put(
        "edited_message",
        json!({
            "message_id": 12,
            "chat": {"id": OWNER, "type": "private"},
            "from": {"id": OWNER, "is_bot": false, "first_name": "Ada"},
            "date": 1_700_000_000,
            "edit_date": 1_700_000_005,
            "text": "updated text",
        }),
    );

    let events = wait_jsonl_count(&event_log, 2).await;
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["platform"], "telegram");
    assert_eq!(events[0]["event_type"], "reaction");
    assert_eq!(events[0]["payload"]["chat_id"], OWNER.to_string());
    assert_eq!(events[0]["payload"]["message_id"], "11");
    assert_eq!(events[0]["payload"]["emojis"], json!(["👍"]));
    assert_eq!(events[0]["payload"]["custom_emoji_ids"], json!(["999"]));

    assert_eq!(events[1]["platform"], "telegram");
    assert_eq!(events[1]["event_type"], "message_edited");
    assert_eq!(events[1]["payload"]["message_id"], "12");
    assert_eq!(events[1]["payload"]["text"], "updated text");
    assert!(
        events[1]["payload"]["edited_at"]
            .as_str()
            .unwrap()
            .starts_with("2023-11-14T")
    );
}

/// Tests `pre_gateway_dispatch` (after auth, skip, rewrite + retry dedupe) and `post_gateway_admission`
/// on Webhooks.
#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end integration test covering auth, skip, consume, rewrite, and retry dedupe"
)]
async fn webhook_pre_gateway_dispatch_and_post_gateway_admission() {
    let model = Model::start([Reply::Text(&["webhook-reply"])]).await;

    let port = free_port();
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let config = format!(
        "model:\n  provider: custom\n  base_url: {}\n  default: small\n  api_key: secret-1\n\
         auxiliary:\n  title_generation:\n    enabled: false\n\
         plugins:\n  enabled:\n    - wh_hooks\n\
         platforms:\n  webhook:\n    enabled: true\n    extra:\n      host: 127.0.0.1\n      port: {port}\n      routes:\n        hook:\n          secret: {WEBHOOK_SECRET}\n          prompt: '{{text}}'\n          deliver: log\n",
        model.base_url()
    );
    fs::write(home.join("config.yaml"), config).unwrap();
    let log_path = home.join("webhook_hooks.jsonl");
    let code = format!(
        r#"
import json
from pathlib import Path

LOG = Path({log:?})

def on_pre(event, gateway, session_store):
    with LOG.open("a") as f:
        f.write(json.dumps({{"hook": "pre", "text": event.text, "id": event.message_id}}) + "\n")
    if event.text == "skip-me":
        return {{"action": "skip", "reason": "filtered"}}
    if event.text == "rewrite-me":
        return {{"action": "rewrite", "text": "rewritten-webhook"}}
    return {{"action": "allow"}}

def on_post(**kwargs):
    with LOG.open("a") as f:
        f.write(json.dumps({{"hook": "post", "text": kwargs["text"], "id": kwargs["message_id"]}}) + "\n")
    if kwargs["text"] == "consume-me":
        return {{"action": "handled", "reply": "consumed-webhook"}}
    return None

def register(ctx):
    ctx.register_hook("pre_gateway_dispatch", on_pre)
    ctx.register_hook("post_gateway_admission", on_post)
"#,
        log = log_path.to_string_lossy()
    );
    write_plugin(&home, "wh_hooks", &code);

    let process = command(&home).spawn().unwrap();
    let gateway = Gateway::of(folder, home.clone(), process);
    gateway.wait_for_the_start().await;
    gateway.wait_for_the_log("[webhook] Listening on").await;

    let http = reqwest::Client::new();
    let url = format!("http://127.0.0.1:{port}/webhooks/hook");
    let sign = |delivery_id: &str, body: &str| {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            .to_string();
        let mut mac = Hmac::<Sha256>::new_from_slice(WEBHOOK_SECRET.as_bytes()).unwrap();
        mac.update(format!("{delivery_id}.{ts}.{body}").as_bytes());
        let sig = format!("v1,{}", BASE64_STANDARD.encode(mac.finalize().into_bytes()));
        (ts, sig)
    };

    // 1. Bad signature -> rejected BEFORE pre_gateway_dispatch (Hermes returns 404 to hide routes)
    let bad = http
        .post(&url)
        .header("webhook-id", "d-bad")
        .header("webhook-timestamp", "1700000000")
        .header("webhook-signature", "v1,invalid")
        .body(r#"{"text":"bad-auth"}"#)
        .send()
        .await
        .unwrap();
    assert_eq!(bad.status().as_u16(), 404);

    // 2. Skip delivery -> 202 accepted, nothing committed
    let body_skip = r#"{"text":"skip-me"}"#;
    let (ts, sig) = sign("d-skip", body_skip);
    let r_skip = http
        .post(&url)
        .header("webhook-id", "d-skip")
        .header("webhook-timestamp", &ts)
        .header("webhook-signature", &sig)
        .body(body_skip)
        .send()
        .await
        .unwrap();
    assert_eq!(r_skip.status().as_u16(), 202);

    // 3. Consume delivery in post_gateway_admission -> 202 accepted, nothing committed
    let body_consume = r#"{"text":"consume-me"}"#;
    let (ts, sig) = sign("d-consume", body_consume);
    let r_consume = http
        .post(&url)
        .header("webhook-id", "d-consume")
        .header("webhook-timestamp", &ts)
        .header("webhook-signature", &sig)
        .body(body_consume)
        .send()
        .await
        .unwrap();
    assert_eq!(r_consume.status().as_u16(), 202);

    // 4. Rewrite delivery -> 202 accepted, LLM gets rewritten text; provider retry does NOT re-run hooks
    let body_rw = r#"{"text":"rewrite-me"}"#;
    let (ts, sig) = sign("d-rw", body_rw);
    let r_rw = http
        .post(&url)
        .header("webhook-id", "d-rw")
        .header("webhook-timestamp", &ts)
        .header("webhook-signature", &sig)
        .body(body_rw)
        .send()
        .await
        .unwrap();
    assert_eq!(r_rw.status().as_u16(), 202);

    // Wait for the LLM to receive the rewritten prompt
    timeout(PATIENCE, async {
        loop {
            if !model.requests().is_empty() {
                break;
            }
            sleep(A_MOMENT).await;
        }
    })
    .await
    .unwrap();

    // Provider retry of d-rw: must NOT call pre or post hooks again
    let r_retry = http
        .post(&url)
        .header("webhook-id", "d-rw")
        .header("webhook-timestamp", &ts)
        .header("webhook-signature", &sig)
        .body(body_rw)
        .send()
        .await
        .unwrap();
    assert!(matches!(r_retry.status().as_u16(), 200 | 202));

    let events = read_jsonl(&log_path);
    assert_eq!(
        events,
        vec![
            json!({"hook": "pre", "text": "skip-me", "id": "d-skip"}),
            json!({"hook": "pre", "text": "consume-me", "id": "d-consume"}),
            json!({"hook": "post", "text": "consume-me", "id": "d-consume"}),
            json!({"hook": "pre", "text": "rewrite-me", "id": "d-rw"}),
            json!({"hook": "post", "text": "rewritten-webhook", "id": "d-rw"}),
        ]
    );
    let prompts = user_prompts(&model);
    assert_eq!(prompts.len(), 1);
    assert!(
        prompts[0].contains("rewritten-webhook"),
        "got {:?}",
        prompts[0]
    );

    let db = Connection::open(gateway.home().join("state.db")).unwrap();
    let count: i64 = db
        .query_row("SELECT COUNT(*) FROM session_admissions", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(count, 1, "only d-rw should be admitted");
}

/// Tests `command.observe` and `slash.exec` RPC methods firing `pre_command` with `surface="cli"`.
#[tokio::test]
async fn local_cli_command_observe_and_slash_exec_fire_pre_command() {
    let model = Model::start([Reply::Text(&["ok"])]).await;
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let config = format!(
        "model:\n  provider: custom\n  base_url: {}\n  default: small\n  api_key: secret-1\n\
         plugins:\n  enabled:\n    - cli_obs\n",
        model.base_url()
    );
    fs::write(home.join("config.yaml"), config).unwrap();
    let log_path = home.join("cli_pre_cmd.jsonl");
    let code = format!(
        r#"
import json
from pathlib import Path

LOG = Path({log:?})

def on_pre_cmd(**kwargs):
    rec = {{k: kwargs[k] for k in ("surface", "command", "alias_used", "args_raw", "session_key", "platform")}}
    with LOG.open("a") as f:
        f.write(json.dumps(rec) + "\n")

def register(ctx):
    ctx.register_hook("pre_command", on_pre_cmd)
"#,
        log = log_path.to_string_lossy()
    );
    write_plugin(&home, "cli_obs", &code);

    let process = command(&home).spawn().unwrap();
    let gateway = Gateway::of(folder, home.clone(), process);
    gateway.wait_for_the_start().await;

    let mut client = gateway.connect().await;
    let session_id = client.new_chat().await;

    // 1. command.observe with alias "ctx" -> canonical "context", queued=true
    let obs = client
        .call(
            "command.observe",
            json!({"session_id": &session_id, "name": "ctx", "arg": "brief"}),
        )
        .await;
    assert_eq!(obs["result"]["queued"], true, "got {obs}");

    // 2. command.observe with unknown command -> unsupported_command
    let err = client
        .call(
            "command.observe",
            json!({"session_id": &session_id, "name": "not_a_real_cmd"}),
        )
        .await;
    assert_eq!(
        err["error"]["data"]["reason"], "unsupported_command",
        "got {err}"
    );

    // 3. command.observe with wrong profile -> profile_mismatch
    let err = client
        .call(
            "command.observe",
            json!({"session_id": &session_id, "name": "help", "profile": "other-profile"}),
        )
        .await;
    assert_eq!(
        err["error"]["data"]["reason"], "profile_mismatch",
        "got {err}"
    );

    // 4. slash.exec with accepted command /ctx -> fires pre_command
    let exec = client
        .call(
            "slash.exec",
            json!({"session_id": &session_id, "command": "/ctx"}),
        )
        .await;
    assert!(exec.get("result").is_some(), "expected result, got {exec}");

    // 5. slash.exec with unknown command -> does NOT fire pre_command
    let err = client
        .call(
            "slash.exec",
            json!({"session_id": &session_id, "command": "/not_a_real_cmd"}),
        )
        .await;
    assert!(err.get("error").is_some(), "expected error, got {err}");

    let records = wait_jsonl_count(&log_path, 2).await;
    assert_eq!(records.len(), 2);
    assert_eq!(
        records[0],
        json!({
            "surface": "cli",
            "command": "context",
            "alias_used": "ctx",
            "args_raw": "brief",
            "session_key": &session_id,
            "platform": "cli",
        })
    );
    assert_eq!(
        records[1],
        json!({
            "surface": "cli",
            "command": "context",
            "alias_used": "ctx",
            "args_raw": "",
            "session_key": &session_id,
            "platform": "cli",
        })
    );
}

/// Verifies that a stranger's message on Email reaches `pre_gateway_dispatch` BEFORE auth
/// and can be skipped cleanly.
#[tokio::test]
async fn email_stranger_reaches_pre_gateway_dispatch_before_auth() {
    let model = Model::start([Reply::Text(&["ok"])]).await;
    let mail = Arc::new(Mutex::new(Mail::default()));
    let env_text = start_the_servers(
        &mail,
        &json!({
            "EMAIL_ALLOWED_USERS": "owner@example.test",
            "EMAIL_POLL_INTERVAL": "1",
        }),
    )
    .await;

    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let config = format!(
        "model:\n  provider: custom\n  base_url: {}\n  default: small\n  api_key: secret-1\n\
         plugins:\n  enabled:\n    - email_pre\n\
         platforms:\n  email:\n    enabled: true\n    extra:\n      unauthorized_dm_behavior: pair\n      authserv_id: mx.example.test\n",
        model.base_url()
    );
    fs::write(home.join("config.yaml"), config).unwrap();
    fs::write(home.join(".env"), env_text).unwrap();
    let log_path = home.join("email_pre.jsonl");
    let code = format!(
        r#"
import json
from pathlib import Path

LOG = Path({log:?})

def on_pre(event, gateway, session_store):
    with LOG.open("a") as f:
        f.write(json.dumps({{"platform": event.source.platform.value, "user_id": event.source.user_id, "text": event.text.strip()}}) + "\n")
    return {{"action": "skip", "reason": "stranger-email"}}

def register(ctx):
    ctx.register_hook("pre_gateway_dispatch", on_pre)
"#,
        log = log_path.to_string_lossy()
    );
    write_plugin(&home, "email_pre", &code);

    let process = command(&home).spawn().unwrap();
    let gateway = Gateway::of(folder, home, process);
    gateway.wait_for_the_start().await;
    gateway.wait_for_the_log("✓ email connected").await;

    mail.lock().unwrap().inbox.push(
        "Authentication-Results: mx.example.test; dmarc=pass header.from=example.test\r\n\
         From: Stranger <stranger@example.test>\r\n\
         To: agent@example.test\r\n\
         Subject: Hi\r\n\
         Message-ID: <m1@example.test>\r\n\
         Date: Fri, 01 Jan 2027 10:00:00 +0000\r\n\
         MIME-Version: 1.0\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\
         \r\n\
         drop-stranger-email\r\n"
            .to_owned(),
    );

    let records = wait_jsonl_count(&log_path, 1).await;
    assert_eq!(records[0]["platform"], "email");
    assert_eq!(records[0]["user_id"], "stranger@example.test");
    assert!(
        records[0]["text"]
            .as_str()
            .unwrap()
            .contains("drop-stranger-email")
    );
    assert!(
        mail.lock().unwrap().sent.is_empty(),
        "skipped stranger email should get no reply"
    );
}

/// Verifies that a stranger's SMS reaches `pre_gateway_dispatch` BEFORE auth and can be skipped cleanly.
#[tokio::test]
async fn sms_stranger_reaches_pre_gateway_dispatch_before_auth() {
    let model = Model::start([Reply::Text(&["ok"])]).await;
    let folder = tempfile::tempdir().unwrap();
    let twilio = Twilio::start(&json!({}), folder.path()).await;
    let home = folder.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let config = format!(
        "model:\n  provider: custom\n  base_url: {}\n  default: small\n  api_key: secret-1\n\
         plugins:\n  enabled:\n    - sms_pre\n\
         platforms:\n  sms:\n    enabled: true\n",
        model.base_url()
    );
    fs::write(home.join("config.yaml"), config).unwrap();
    fs::write(home.join(".env"), talks::env_file(&twilio.variables())).unwrap();
    let log_path = home.join("sms_pre.jsonl");
    let code = format!(
        r#"
import json
from pathlib import Path

LOG = Path({log:?})

def on_pre(event, gateway, session_store):
    with LOG.open("a") as f:
        f.write(json.dumps({{"platform": event.source.platform.value, "user_id": event.source.user_id, "text": event.text}}) + "\n")
    return {{"action": "skip", "reason": "stranger-sms"}}

def register(ctx):
    ctx.register_hook("pre_gateway_dispatch", on_pre)
"#,
        log = log_path.to_string_lossy()
    );
    write_plugin(&home, "sms_pre", &code);

    let mut proc = command(&home);
    for (k, v) in twilio.environment() {
        proc.env(k, v);
    }
    let gateway = Gateway::of(folder, home, proc.spawn().unwrap());
    gateway.wait_for_the_start().await;
    gateway.wait_for_the_log("✓ sms connected").await;

    twilio
        .act(&json!({"from": "+15550999", "text": "drop-stranger-sms"}))
        .await;

    let records = wait_jsonl_count(&log_path, 1).await;
    assert_eq!(records[0]["platform"], "sms");
    assert_eq!(records[0]["user_id"], "+15550999");
    assert_eq!(records[0]["text"], "drop-stranger-sms");
    assert_eq!(
        twilio.sent_count(),
        0,
        "skipped stranger SMS should get no reply"
    );
}
