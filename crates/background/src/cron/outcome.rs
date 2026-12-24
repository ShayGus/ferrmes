//! What became of the message of a run: `cron/delivery_outcome.py`. A message that did not arrive gives a notice in
//! another chat.

use ferrmes_access::access::ask::{Done, ask, except};
use ferrmes_base::{
    python,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Plain, Truth, Tuple},
    },
};
use serde_json::{Value, json};

use super::{
    Job, errors, get, log_to,
    store::{Store, place_of},
};

const LOG: &str = "cron.delivery_outcome";
const MOST_LETTERS: usize = 180;

/// What a target is: the app, the chat and the thread.
type Target = (String, String, Value);

/// `_settle_job_record(job_id, execution_id, error)`: only the newest run can change its job.
async fn settle_job(near: &Live<'_>, id: &str, run: &str, error: &Value) -> Done<bool> {
    let error = errors::sanitize(near, error).await?;
    let latest: Option<Plain> = ask(near, "cron.executions:latest_execution", json!([id])).await?;
    if latest.is_none_or(|Plain(latest)| latest["id"] != run) {
        return Ok(false);
    }
    let store = Store::open(near).await?;
    let change = async {
        let mut jobs = store.load().await?;
        let Some(place) = place_of(&jobs, &id.into()) else {
            return Ok(false);
        };
        let job = &mut jobs[place];
        let last = get(job, "canonical_completions")
            .as_array()
            .and_then(|runs| runs.last());
        if last.is_none_or(|last| *last != run) {
            return Ok(false);
        }
        let status = match get(job, "last_status") {
            status if *status != "delivery_queued" => status.clone(),
            _ if python::is_true(&error) => json!("delivery_failed"),
            _ => json!("ok"),
        };
        if status == *get(job, "last_status") && error == *get(job, "last_delivery_error") {
            return Ok(true);
        }
        job.insert("last_status".to_owned(), status);
        job.insert("last_delivery_error".to_owned(), error);
        store.save(&jobs, &[], false).await?;
        Ok(true)
    };
    store.locked(change).await
}

/// `_terminal(execution_id)`: how the message ended, and its error. `None` while it is not over.
async fn end_of(near: &Live<'_>, run: &str) -> Done<Option<(String, Option<String>)>> {
    let row: Option<Plain> = ask(near, "cron.delivery_queue:get_status", json!([run])).await?;
    let Some(Plain(row)) = row else {
        return Ok(None);
    };
    let status = row["status"].as_str().unwrap_or_default();
    let outcome = match status {
        "delivered" | "suppressed" | "failed" => status,
        "unknown" => "failed",
        _ => return Ok(None),
    };
    if status == "delivered" {
        let parked = "cron.bot_chat_legacy:parked_outcome";
        let parked: Option<Tuple<(String, Option<String>)>> =
            ask(near, parked, json!([run])).await?;
        if let Some(Tuple { items }) = parked {
            return Ok(Some(items).filter(|(state, _)| state != "queued"));
        }
    }
    let error = matches!(status, "failed" | "unknown").then(|| match &row["error"] {
        error if python::is_true(error) => python::str_of(error),
        _ => format!("delivery {status}"),
    });
    Ok(Some((outcome.to_owned(), error)))
}

/// `settle_queued_delivery(job_id, execution_id)`.
async fn settle(near: &Live<'_>, id: &Value, run: &Value) -> Done<bool> {
    if !python::is_true(id) || !python::is_true(run) {
        return Ok(false);
    }
    let [id, run] = [id, run].map(python::str_of);
    let Some((outcome, error)) = end_of(near, &run).await? else {
        return Ok(false);
    };
    ask::<Value>(
        near,
        "cron.executions:settle_delivery_outcome",
        json!([run, outcome]),
    )
    .await?;
    settle_job(near, &id, &run, &json!(error)).await?;
    Ok(true)
}

/// `_due_delivery_incident(job, has_lane=…)`: the id of the trouble when a notice must go out now.
async fn due_incident(near: &Live<'_>, job: &Job, has_lane: bool) -> Done<Option<String>> {
    let lane = match get(job, "deliver") {
        Value::Array(targets) => targets
            .iter()
            .map(python::str_of)
            .collect::<Vec<_>>()
            .join(","),
        lane if python::is_true(lane) => python::str_of(lane),
        _ => "local".to_owned(),
    };
    let note = near.other("cron.incidents:upsert_incident");
    let error = format!("output delivery to {lane} failed");
    let named = json!({"job_name": get(job, "name"), "failure_type": "delivery_failed"});
    let Tuple { items: (id, _) } = note
        .call_named::<Tuple<(String, bool)>>("", json!([get(job, "id"), error]), named)
        .await?;
    if !has_lane {
        return Ok(None);
    }
    let incident: Option<Plain> = ask(near, "cron.incidents:get_incident", json!([id])).await?;
    let Plain(incident) = incident.unwrap_or(Plain(json!({})));
    let is_due = match incident["state"].as_str() {
        Some("detected") => true,
        Some("alerted") => {
            let withheld = "cron.scheduler:_repeat_alert_withheld";
            !ask::<bool>(near, withheld, json!([Plain(incident)])).await?
        }
        _ => false,
    };
    if !is_due {
        return Ok(None);
    }
    ask::<Value>(
        near,
        "cron.incidents:set_incident_state",
        json!([id, "alerted"]),
    )
    .await?;
    Ok(Some(id))
}

async fn targets(near: &Live<'_>, job: &Job, changes: &[(&str, Value)]) -> Done<Vec<Target>> {
    let mut job = job.clone();
    for (name, value) in changes {
        job.insert((*name).to_owned(), value.clone());
    }
    let resolve = "cron.scheduler_delivery:_resolve_delivery_targets";
    let targets: Vec<Plain> = ask(near, resolve, json!([Plain(Value::Object(job))])).await?;
    let target = |Plain(target): Plain| {
        let app = python::str_of(&target["platform"]).to_lowercase();
        (
            app,
            python::str_of(&target["chat_id"]),
            target["thread_id"].clone(),
        )
    };
    Ok(targets.into_iter().map(target).collect())
}

/// `_notice_lane(job)`: where the notice can go, and whether Hermes chose the place and not the user.
async fn notice_lane(near: &Live<'_>, job: &Job) -> Done<(Option<String>, bool)> {
    let refused = targets(near, job, &[("failure_deliver", Value::Null)]).await?;
    let lane = get(job, "failure_deliver");
    let lane = if python::is_true(lane) {
        python::str_of(lane)
    } else {
        String::new()
    };
    let lane = python::strip(&lane);
    let mut parts: Vec<String> = Vec::new();
    let mut is_built = lane.is_empty();
    if is_built {
        for (app, _, _) in &refused {
            if !parts.contains(app) {
                parts.push(app.clone());
            }
        }
    } else {
        let normal = "cron.scheduler_delivery:_normalize_deliver_value";
        if ask::<Value>(near, normal, json!([lane])).await? == "local" {
            return Ok((None, false));
        }
        for part in lane
            .split(',')
            .map(python::strip)
            .filter(|part| !part.is_empty())
        {
            let expand = "cron.scheduler_delivery:_expand_routing_tokens";
            let expanded: Vec<String> = ask(near, expand, json!([part])).await?;
            is_built = is_built || expanded != [part];
            parts.extend(expanded);
        }
    }
    let mut free = Vec::new();
    for part in parts {
        let changes = [("deliver", json!(part)), ("failure_deliver", Value::Null)];
        let reached = targets(near, job, &changes).await?;
        if !reached.is_empty() && !reached.iter().any(|target| refused.contains(target)) {
            free.push(part);
        }
    }
    Ok(((!free.is_empty()).then(|| free.join(",")), is_built))
}

/// What `record_delivery_result` knows about the message.
struct Sent<'a> {
    run: &'a str,
    error: &'a Value,
    /// The gateway sends nothing for this job, so the notice goes out here.
    is_direct: bool,
    is_uncertain: bool,
}

async fn record(near: &Live<'_>, job: &Job, sent: &Sent<'_>) -> Done<()> {
    let id = get(job, "id");
    if !python::is_true(sent.error) {
        if python::is_true(get(job, "_bot_chat_delivery_receipts")) {
            let parked = "cron.bot_chat_legacy:parked_outcome";
            if python::is_true(&ask::<Value>(near, parked, json!([sent.run])).await?) {
                return Ok(());
            }
        }
        let resolve = "cron.incidents:resolve_delivery_incidents";
        return ask::<Value>(near, resolve, json!([id])).await.map(drop);
    }
    let (lane, is_built) = notice_lane(near, job).await?;
    let incident = due_incident(near, job, lane.is_some()).await?;
    let (Some(lane), Some(incident)) = (lane, incident) else {
        let text = format!(
            "Cron delivery {}: no failure notice (no lane other than the refused target, or the incident was already \
             raised)",
            sent.run
        );
        return log_to(near, LOG, "info", &text).await;
    };
    let redact = near.other("agent.redact:redact_sensitive_text");
    let named = json!({"force": true, "redact_url_credentials": true});
    let error: String = redact
        .call_named("", [python::str_of(sent.error)], named)
        .await?;
    let error = python::words(&error).collect::<Vec<_>>().join(" ");
    let name = Some(get(job, "name"))
        .filter(|name| python::is_true(name))
        .unwrap_or(id);
    let notice = near.other("cron.scheduler_failure_copy:delivery_failed_notice");
    let args = json!([name, id, python::first_letters(&error, MOST_LETTERS)]);
    let text: String = notice
        .call_named("", args, json!({"uncertain": sent.is_uncertain}))
        .await?;
    let mut copy = job.clone();
    copy.insert("failure_deliver".to_owned(), lane.into());
    copy.insert("_failure_incident_id".to_owned(), incident.into());
    if is_built {
        copy.insert("attach_to_session".to_owned(), false.into());
    }
    let notice = format!("{}:delivery-failure", sent.run);
    let add = near.other("cron.delivery_queue:enqueue");
    let args = json!([notice, Plain(Value::Object(copy)), text]);
    add.call_named::<Value>("", args, json!({"for_failure": true}))
        .await?;
    if sent.is_direct {
        let send = near
            .callback(
                SEND,
                json!({"notice_id": notice}),
                &["job", "text", "for_failure"],
            )
            .await?;
        let drain = near.other("cron.delivery_queue:drain");
        drain
            .call_named::<Value>("", [send], json!({"limit": 1, "execution_id": notice}))
            .await?;
    }
    Ok(())
}

const SEND: &str = "cron.delivery_outcome:_send_notice_now.<locals>.send";

/// `reported_outcomes(rows)`: a message that the queue does not know the end of is "unknown", and not "failed".
async fn reported(near: &Live<'_>, rows: Vec<Plain>) -> Done<Job> {
    let mut outcomes = Job::new();
    for Plain(row) in rows {
        outcomes.insert(python::str_of(&row["id"]), row["delivery_outcome"].clone());
    }
    let is_open = |value: &Value| matches!(value.as_str(), Some("failed" | "queued"));
    let open: Vec<_> = outcomes
        .iter()
        .filter(|(_, value)| is_open(value))
        .map(|(id, _)| id.clone())
        .collect();
    match super::queue::unknown(near, open).await {
        Ok(unknown) => {
            for id in unknown {
                outcomes.insert(id, "unknown".into());
            }
        }
        Err(error) if error.is("builtins:OSError") || error.class_name().starts_with("sqlite3") => {
            let path: String = ask(
                near,
                "builtins:str",
                json!([near
                    .other("cron.delivery_outcome:queue_path")
                    .make("", ())
                    .await?]),
            )
            .await?;
            let text = format!(
                "Cron delivery queue {path} could not be read ({}); failed sends are shown as 'failed or cut off' \
                 until it can. Check the file's permissions and integrity.",
                error.text()
            );
            log_to(near, LOG, "warning", &text).await?;
            for value in outcomes.values_mut().filter(|value| **value == "failed") {
                *value = "unverified".into();
            }
        }
        Err(error) => return Err(error),
    }
    Ok(outcomes)
}

/// `_last_message_outcome(job_id)`: the end of the newest message that the user should have.
async fn last_message(near: &Live<'_>, id: &str) -> Done<Option<String>> {
    const PAGE: usize = 500;
    let mut before = Value::Null;
    loop {
        let list = near.other("cron.executions:list_executions");
        let named = json!({"job_id": id, "limit": PAGE, "before_claimed_at": before});
        let rows: Vec<Plain> = list.call_named("", (), named).await?;
        let count = rows.len();
        let Some(Plain(last)) = rows.last() else {
            return Ok(None);
        };
        before = last["claimed_at"].clone();
        let is_message = |Plain(row): &Plain| {
            !matches!(
                row["delivery_outcome"].as_str(),
                None | Some("suppressed" | "suppressed_acked")
            )
        };
        if let Some(row) = rows.into_iter().find(is_message) {
            let id = python::str_of(&row.0["id"]);
            let mut outcomes = reported(near, vec![row]).await?;
            return Ok(outcomes
                .remove(&id)
                .and_then(|value| value.as_str().map(str::to_owned)));
        }
        if count < PAGE {
            return Ok(None);
        }
    }
}

/// `previous_output_delivery_note(job)`: what the next run must know about the last message.
async fn note_for_next(near: &Live<'_>, job: &Job) -> Done<String> {
    let id = get(job, "id");
    let id = if python::is_true(id) {
        python::str_of(id)
    } else {
        String::new()
    };
    let Ok(outcome) = except(last_message(near, &id).await)? else {
        log_to(
            near,
            LOG,
            "debug",
            &format!("Cron job {id}: ledger unreadable for continuity note"),
        )
        .await?;
        return Ok(String::new());
    };
    let error = get(job, "last_delivery_error");
    let error = if python::is_true(error) {
        python::str_of(error)
    } else {
        String::new()
    };
    let error = python::words(&error).collect::<Vec<_>>().join(" ");
    let error = python::first_letters(&error, 160);
    let reason = if error.is_empty() {
        String::new()
    } else {
        format!(" ({error})")
    };
    Ok(match outcome.unwrap_or_default().as_str() {
        "failed" => format!(
            "That output was NOT delivered: the platform refused it{reason}. The user has not seen it, so do not \
             treat it as already reported."
        ),
        "not_configured" => "That output was not delivered anywhere (the job had no delivery target). The user has \
                             not seen it."
            .to_owned(),
        "queued" => "Delivery of that output was never confirmed; the user may not have seen it.".to_owned(),
        "unknown" => "Delivery of that output is unknown. It may already have reached the user. Do not resend it \
                      solely because confirmation is missing."
            .to_owned(),
        "unverified" => format!(
            "Sending that output failed or was cut off{reason}, and the delivery queue could not be read to tell \
             which. The user may not have seen it."
        ),
        _ => String::new(),
    })
}

macro_rules! near {
    ($call:expr) => {
        Live::name($call, "cron.delivery_outcome:logger")
    };
}

fn given(Plain(job): Plain) -> Job {
    job.as_object().cloned().unwrap_or_default()
}

pub static RULES: &[Rule] = &[
    flow!(
        "cron.delivery_outcome:settled_outcome",
        |call, execution_id: String| async {
            Ok(end_of(&near!(call), &execution_id)
                .await?
                .map(|(outcome, _)| outcome))
        }
    ),
    flow!(
        "cron.delivery_outcome:settle_queued_delivery",
        |call, job_id: Value, execution_id: Value| async {
            settle(&near!(call), &job_id, &execution_id).await
        }
    ),
    flow!(
        "cron.delivery_outcome:settle_quietly",
        |call, job_id: Value, execution_id: Value| async {
            let near = near!(call);
            let settle = near.other("cron.delivery_outcome:settle_queued_delivery");
            let done = settle.call::<Value>("", (&job_id, &execution_id)).await;
            if except(done)?.is_err() {
                let id = python::str_of(&execution_id);
                let text = format!("Cron delivery {id}: outcome write-back failed");
                log_to(&near, LOG, "warning", &text).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "cron.delivery_outcome:record_delivery_result",
        |call,
         job: Plain,
         execution_id: String,
         delivery_error: Value,
         for_failure: Truth,
         direct: Truth,
         uncertain: Truth| async {
            let near = near!(call);
            if for_failure.0 {
                return Ok(());
            }
            let sent = Sent {
                run: &execution_id,
                error: &delivery_error,
                is_direct: direct.0,
                is_uncertain: uncertain.0,
            };
            if except(record(&near, &given(job), &sent).await)?.is_err() {
                let text =
                    format!("Cron delivery {execution_id}: could not record delivery result");
                log_to(&near, LOG, "warning", &text).await?;
            }
            Ok(())
        }
    ),
    inner!(
        "cron.delivery_outcome:_send_notice_now.<locals>.send",
        |call, job: Plain, text: Value, for_failure: Value, notice_id: String| async {
            let near = near!(call);
            let deliver = near.other("cron.scheduler:_deliver_result");
            // The delivery writes into the job what it did.
            let copy = json!([Plain(job.0)]);
            let copy = near.other("builtins:dict").part_of("", copy).await?;
            copy.put("", "execution_id", &notice_id).await?;
            let error: Value = deliver
                .call_named("", json!([copy, text]), json!({"for_failure": for_failure}))
                .await?;
            if !python::is_true(&error) {
                let suppressed: Value = copy
                    .call("get", ["_notification_all_targets_suppressed"])
                    .await?;
                if !python::is_true(&suppressed) {
                    let incident: Value = copy.call("get", ["_failure_incident_id"]).await?;
                    ask::<Value>(
                        &near,
                        "cron.scheduler:_mark_incident_alerted",
                        json!([incident]),
                    )
                    .await?;
                }
            }
            Ok(error)
        }
    ),
    flow!("cron.delivery_outcome:reported_outcomes", |call,
                                                      rows: Vec<
        Plain,
    >| async {
        reported(&near!(call), rows)
            .await
            .map(|outcomes| Plain(Value::Object(outcomes)))
    }),
    flow!(
        "cron.delivery_outcome:previous_output_delivery_note",
        |call, job: Plain| async { note_for_next(&near!(call), &given(job)).await }
    ),
];
