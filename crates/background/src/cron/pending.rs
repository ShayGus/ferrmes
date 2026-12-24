//! Messages to the Bot Chat of a profile that wait for the program of that profile: `cron/bot_chat_legacy.py`.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, PoisonError},
};

use ferrmes_access::access::ask::{Done, ask, except, is_a, must};
use ferrmes_base::{
    files, python,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{AnyPath, HermesPath, Plain, Truth, Tuple},
    },
};
use serde_json::{Map, Value, json};

use super::{
    Job,
    files::{os_at, read_text},
    get, log_to,
};

const LOG: &str = "cron.bot_chat_legacy";
const REFUSED: &str = "hermes_cli.gateway_client:GatewayRPCError";
/// How many times a person must see the same refusal before the message ends.
const MOST_REFUSALS: i64 = 3;

/// The files that already have a line in the log.
static TOLD: LazyLock<Mutex<BTreeSet<PathBuf>>> = LazyLock::new(Mutex::default);

type Record = Map<String, Value>;

fn is_told(path: &Path) -> bool {
    !TOLD
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(path.to_owned())
}

fn text<'a>(record: &'a Record, name: &str) -> &'a str {
    get(record, name).as_str().unwrap_or_default()
}

fn job_of(record: &Record) -> Job {
    get(record, "job").as_object().cloned().unwrap_or_default()
}

async fn folder(near: &Live<'_>) -> Done<PathBuf> {
    let AnyPath(home) = ask(near, "cron.bot_chat_legacy:get_hermes_home", json!([])).await?;
    Ok(files::resolve(&home).join("cron/bot_chat_pending"))
}

fn save(path: &Path, record: &Record) -> Done<()> {
    os_at(files::write_private_json(path, record), path)
}

fn read(path: &Path) -> Result<Record, String> {
    let text = read_text(path).map_err(|error| HermesError::os(&error).text())?;
    match python::parse(&text) {
        Ok(Value::Object(record)) => Ok(record),
        Ok(other) => Err(format!(
            "expected a JSON object, got {}",
            python::class_name(&other)
        )),
        Err(_) => Err("it is not JSON".to_owned()),
    }
}

/// `_records(root, statuses)`: the messages in the order in which they came.
async fn records(
    near: &Live<'_>,
    folder: &Path,
    statuses: &[&str],
) -> Done<Vec<(PathBuf, Record)>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|end| end != "json") {
            continue;
        }
        match read(&path) {
            Ok(record) if statuses.contains(&text(&record, "status")) => found.push((path, record)),
            Ok(_) => {}
            Err(error) if !is_told(&path) => {
                let path = path.display();
                let text = format!(
                    "Unreadable legacy Bot Chat pending record {path} kept as evidence: {error}"
                );
                log_to(near, LOG, "error", &text).await?;
            }
            Err(_) => {}
        }
    }
    found.sort_by_cached_key(|(path, record)| {
        let place = python::whole_number(get(record, "sequence")).unwrap_or(0);
        (place, path.file_name().map(ToOwned::to_owned))
    });
    Ok(found)
}

/// `defer(key, job, content, home, for_failure=…)`.
async fn defer(
    near: &Live<'_>,
    key: &str,
    job: &Job,
    content: &str,
    home: &Path,
    is_failure: bool,
) -> Done<()> {
    let folder = folder(near).await?;
    let make = near.other("hermes_dir_acl:make_user_dir");
    let named = json!({"parents": true, "exist_ok": true, "mode": 0o700});
    make.call_named::<Value>(
        "",
        [HermesPath {
            path: folder.clone(),
        }],
        named,
    )
    .await?;
    let path = folder.join(format!("{key}.json"));
    if path.exists() {
        return Ok(());
    }
    let mut kept = Job::new();
    for name in ["id", "name", "execution_id"] {
        if let Some(value) = job.get(name) {
            kept.insert(name.to_owned(), value.clone());
        }
    }
    let sequence: i64 = ask(near, "time:time_ns", json!([])).await?;
    let record = json!({
        "id": key, "status": "queued", "job": kept, "content": content, "home": home.to_string_lossy(),
        "for_failure": is_failure, "sequence": sequence,
    });
    save(&path, record.as_object().unwrap_or(&Record::new()))
}

/// `parked_outcome(execution_id)`: `queued` while one message of the run waits, or the error of one that failed.
async fn parked(near: &Live<'_>, run: &str) -> Done<Option<(&'static str, Option<String>)>> {
    let folder = folder(near).await?;
    let mut failure = None;
    for (_, record) in records(near, &folder, &["queued", "failed", "ambiguous", "claimed"]).await?
    {
        if *get(&job_of(&record), "execution_id") != run {
            continue;
        }
        if text(&record, "status") == "queued" {
            return Ok(Some(("queued", None)));
        }
        let error = get(&record, "error");
        let error = if python::is_true(error) {
            python::str_of(error)
        } else {
            "Bot Chat delivery failed".into()
        };
        failure = Some(("failed", Some(error)));
    }
    Ok(failure)
}

/// The words of a refusal that the program of the profile sent.
struct Refusal {
    reason: String,
    data: Value,
}

async fn refusal(near: &Live<'_>, error: &HermesError) -> Done<Option<Refusal>> {
    if !is_a(near, error, &[REFUSED]).await? {
        return Ok(None);
    }
    let data = match error.field("data") {
        data @ Value::Object(_) => data.clone(),
        _ => json!({}),
    };
    Ok(Some(Refusal {
        reason: error.text(),
        data,
    }))
}

/// `_retry(record, error)`: when the message goes out again, or that it never will.
async fn retry(near: &Live<'_>, record: &mut Record, error: &HermesError) -> Done<()> {
    const FINAL: [&str; 6] = [
        "permission_denied",
        "invalid_params",
        "profile_mismatch",
        "session_missing",
        "session_reset",
        "session_ended",
    ];
    if let Some(Refusal { mut reason, data }) = refusal(near, error).await?
        && data["admitted"] != true
    {
        if matches!(reason.as_str(), "admission_conflict" | "not_found")
            && data["field"] == "session_id"
        {
            data["detail"]
                .as_str()
                .unwrap_or("None")
                .clone_into(&mut reason);
        }
        if FINAL.contains(&reason.as_str()) {
            let count = python::whole_number(get(record, "refusals")).unwrap_or(0) + 1;
            record.insert("refusals".to_owned(), count.into());
            if count >= MOST_REFUSALS {
                record.insert("status".to_owned(), "failed".into());
                record.insert(
                    "error".to_owned(),
                    format!("Bot Chat delivery refused: {reason}").into(),
                );
                return Ok(());
            }
        }
    }
    let delay = python::whole_number(get(record, "delay")).unwrap_or(0) * 2;
    let delay = delay.clamp(30, 900);
    record.insert("delay".to_owned(), delay.into());
    if delay > 30 {
        let now: f64 = ask(near, "cron.bot_chat_legacy:_now", json!([])).await?;
        #[expect(clippy::cast_precision_loss, reason = "15 minutes at most")]
        record.insert("retry_at".to_owned(), (now + delay as f64).into());
    }
    Ok(())
}

/// `deferrable_failure(error)`: why the message can wait, or `None` for an error that stays.
async fn why_deferred(near: &Live<'_>, error: &HermesError) -> Done<Option<String>> {
    if is_a(near, error, &["bots.live_delivery:PreDialError"]).await? {
        return Ok(Some(
            "target authority unreachable before the send".to_owned(),
        ));
    }
    let Some(Refusal { reason, .. }) = refusal(near, error).await? else {
        return Ok(None);
    };
    let states = near.other("bots.failure_reasons:OWNER_STATE_REFUSALS");
    let is_state: bool = states.call("__contains__", [&reason]).await?;
    Ok(is_state.then(|| format!("target owner busy ({reason})")))
}

/// `_malformed(record)`.
fn why_broken(record: &Record) -> Option<String> {
    let missing: Vec<_> = ["id", "home", "content"]
        .into_iter()
        .filter(|name| text(record, name).is_empty())
        .collect();
    if !missing.is_empty() {
        let missing = missing.join(", ");
        return Some(format!(
            "malformed legacy bot-chat record (missing {missing}); not delivered"
        ));
    }
    let job = get(record, "job");
    (python::is_true(job) && !job.is_object()).then(|| {
        "malformed legacy bot-chat record (job is not an object); not delivered".to_owned()
    })
}

fn finish(record: &mut Record, status: &str, error: Value) {
    record.insert("status".to_owned(), status.into());
    record.insert("error".to_owned(), error);
}

/// `_dispose(path, record)`: whether something changed in the record.
async fn dispose(near: &Live<'_>, path: &Path, record: &mut Record) -> Done<bool> {
    let has_run = python::is_true(get(&job_of(record), "execution_id"));
    if let Some(reason) = why_broken(record) {
        finish(
            record,
            if has_run { "failed" } else { "ambiguous" },
            reason.into(),
        );
        return Ok(true);
    }
    let home = files::resolve(Path::new(text(record, "home")));
    let is_failure = python::is_true(get(record, "for_failure"));
    if !home.join("state.db").is_file() {
        return Ok(false);
    }
    if is_failure {
        let settings = HermesPath {
            path: home.join("config.yaml"),
        };
        let settings = near
            .other("hermes_cli.config_effective:load_user_config_effective")
            .part_of("", [settings]);
        let app = near.other("cron.scheduler_delivery:BOT_CHAT_POLICY_PLATFORM");
        let is_on = "gateway.warning_notifications:warning_notifications_enabled";
        let Truth(is_on) = ask(near, is_on, json!([app, settings.await?])).await?;
        if !is_on {
            finish(record, "suppressed", Value::Null);
            return Ok(true);
        }
    }
    let home = HermesPath { path: home };
    let owner = match near
        .made_by("bots.live_delivery:find_canonical_live_owner", [&home])
        .await
    {
        Err(error) if is_a(near, &error, &["builtins:ValueError"]).await? => return Ok(false),
        owner => owner?,
    };
    let Some(owner) = owner else {
        return Ok(false);
    };
    let job = Plain(Value::Object(job_of(record)));
    let words = near
        .other("cron.scheduler_delivery:bot_chat_message")
        .part_of("", (job, text(record, "content")));
    let send = near.other("bots.live_delivery:deliver_to_live_owner");
    let named = json!({
        "delivery_id": get(record, "id"),
        "notification_category": if is_failure { "diagnostic" } else { "result" },
    });
    let sent = async {
        let words = words.await?;
        send.call_named::<Plain>("", (&home, owner, words), named)
            .await
    };
    let receipt = match except(sent.await)? {
        Ok(Plain(receipt)) => receipt,
        Err(error) => {
            let text = format!(
                "Legacy Bot Chat pending record {} not handed off yet: {}",
                path.display(),
                error.text()
            );
            log_to(
                near,
                LOG,
                if is_told(path) { "debug" } else { "warning" },
                &text,
            )
            .await?;
            retry(near, record, &error).await?;
            return Ok(true);
        }
    };
    record.insert("receipt_status".to_owned(), receipt["status"].clone());
    // The program of an older version has no id for a message without a run.
    let is_old_answer = !has_run && receipt["status"] == "queued";
    if python::is_true(&receipt["admission_id"]) || is_old_answer {
        finish(record, "transferred", Value::Null);
        record.insert("admission_id".to_owned(), receipt["admission_id"].clone());
    } else {
        let reason = [&receipt["reason"], &receipt["error"]]
            .into_iter()
            .find(|reason| python::is_true(reason));
        let reason = reason.map_or_else(|| "no admission".to_owned(), python::str_of);
        finish(
            record,
            "failed",
            format!("Bot Chat delivery refused: {reason}").into(),
        );
    }
    Ok(true)
}

/// `_settle_parked(record, job)`: the run and its job get the end of the message.
async fn settle(near: &Live<'_>, record: &Record, job: &Job) -> Done<()> {
    let [id, run] = ["id", "execution_id"].map(|name| get(job, name));
    ask::<Value>(
        near,
        "cron.delivery_outcome:settle_quietly",
        json!([id, run]),
    )
    .await?;
    let is_notice =
        python::is_true(get(record, "for_failure")) || text(record, "status") == "suppressed";
    if is_notice || !python::is_true(id) {
        return Ok(());
    }
    let write = async {
        let job: Option<Plain> = ask(near, "cron.jobs:get_job", json!([id])).await?;
        if let Some(job) = job {
            let args = json!([job, run, get(record, "error")]);
            ask::<Value>(near, "cron.delivery_outcome:record_delivery_result", args).await?;
        }
        Ok(())
    };
    if except(write.await)?.is_err() {
        let text = format!(
            "Cron delivery {}: incident update failed",
            python::str_of(run)
        );
        log_to(near, LOG, "warning", &text).await?;
    }
    Ok(())
}

/// `drain_legacy_pending()`.
async fn drain(near: &Live<'_>) -> Done<()> {
    let folder = folder(near).await?;
    if !folder.is_dir() {
        return Ok(());
    }
    for (path, mut record) in records(near, &folder, &["queued"]).await? {
        let step = async {
            let now: f64 = ask(near, "cron.bot_chat_legacy:_now", json!([])).await?;
            let at = python::number(get(&record, "retry_at")).unwrap_or(0.0);
            if at > now || !dispose(near, &path, &mut record).await? {
                return Ok(false);
            }
            save(&path, &record).map(|()| true)
        };
        match except(step.await)? {
            Ok(true) => {}
            Ok(false) => continue,
            Err(error) => {
                let text = format!(
                    "Legacy Bot Chat pending record {} left queued: {}",
                    path.display(),
                    error.text()
                );
                log_to(
                    near,
                    LOG,
                    if is_told(&path) { "debug" } else { "warning" },
                    &text,
                )
                .await?;
                continue;
            }
        }
        let status = text(&record, "status");
        if status == "queued" {
            continue;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        log_to(
            near,
            LOG,
            "info",
            &format!("Legacy Bot Chat pending record {name} -> {status}"),
        )
        .await?;
        let job = job_of(&record);
        let is_over = matches!(status, "transferred" | "suppressed" | "failed");
        if is_over && python::is_true(get(&job, "execution_id")) {
            settle(near, &record, &job).await?;
        }
    }
    Ok(())
}

macro_rules! near {
    ($call:expr) => {
        Live::name($call, "cron.bot_chat_legacy:logger")
    };
}

pub static RULES: &[Rule] = &[
    flow!(
        "cron.bot_chat_legacy:defer",
        |call, key: String, job: Plain, content: String, home: AnyPath, for_failure: Truth| async {
            let job = job.0.as_object().cloned().unwrap_or_default();
            defer(&near!(call), &key, &job, &content, &home.0, for_failure.0).await
        }
    ),
    flow!(
        "cron.bot_chat_legacy:parked_outcome",
        |call, execution_id: String| async {
            Ok(parked(&near!(call), &execution_id)
                .await?
                .map(|items| Tuple { items }))
        }
    ),
    flow!(
        "cron.bot_chat_legacy:deferrable_failure",
        |call, exc: HermesError| async { why_deferred(&near!(call), &exc).await }
    ),
    flow!(
        "cron.bot_chat_legacy:park",
        |call,
         job: Plain,
         key: String,
         content: String,
         home: AnyPath,
         target: String,
         for_failure: Truth,
         why: String| async {
            let near = near!(call);
            let named = json!({"for_failure": for_failure.0});
            let args = (&key, &job, &content, HermesPath { path: home.0 });
            near.other("cron.bot_chat_legacy:defer")
                .call_named::<Value>("", args, named)
                .await?;
            let job = Live::argument(call, "job");
            let none = near.other("builtins:dict").part_of("", ()).await?;
            let receipts = job
                .make("setdefault", ("_bot_chat_delivery_receipts", none))
                .await?;
            let receipt = json!({"status": "queued", "delivery_id": key});
            must(receipts)?.put("", &target, receipt).await?;
            Ok(format!(
                "{target} queued (receipt {key}): {why}; admitted once it clears"
            ))
        }
    ),
    flow!("cron.bot_chat_legacy:drain_legacy_pending", |call| async {
        drain(&near!(call)).await
    }),
];
