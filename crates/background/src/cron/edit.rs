//! The changes that a person or an agent makes in the job list: a new job, other settings, pause, start, remove.

use std::{fs, path::Path};

use ferrmes_access::access::ask::{Done, ask, except};
use ferrmes_base::{
    files, python,
    rules::{
        HermesError,
        live::Live,
        values::{AnyText, HermesPath, Plain, Tuple},
    },
};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{
    Job, claims, clock,
    executions::Runs,
    extra,
    files::os_at,
    get, hold, record,
    store::{Store, place_of},
    timing::{ONESHOT_GRACE, Times, next_run, parse, repeat},
    value_error,
};

const EMPTY_PAYLOAD: &str = "Cron job has nothing to run: the prompt is blank and no script or skill(s) are set. \
                             Provide a prompt, a script, or at least one skill.";
const NOT_RECURRING: &str =
    "Cannot re-arm recurring jobs: re-arm is one-shot-only; use plain resume or cron run.";
const EFFORTS: &str =
    "none, minimal, low, medium, high, xhigh, max, ultra (empty string clears the override).";
const SKIP: &str = "skip_missed_on_resume";

/// `_normalize_job_optional_text(value)`.
pub fn optional_text(value: &Value) -> Option<String> {
    let text = python::strip(value.as_str()?);
    (!text.is_empty()).then(|| text.to_owned())
}

fn base_url(value: &Value) -> Option<String> {
    let text = python::strip(value.as_str()?).trim_end_matches('/');
    (!text.is_empty()).then(|| text.to_owned())
}

/// The texts of a list without spaces around them, and without empty ones.
fn texts(items: &[Value]) -> Vec<String> {
    let texts = items
        .iter()
        .map(|item| python::strip(&python::str_of(item)).to_owned());
    texts.filter(|text| !text.is_empty()).collect()
}

fn items_of(value: &Value) -> Option<&Vec<Value>> {
    value.as_array().or_else(|| value.get("$tuple")?.as_array())
}

fn context_from(value: &Value) -> Option<Vec<String>> {
    let texts = match value {
        Value::String(_) => texts(std::slice::from_ref(value)),
        Value::Array(items) => texts(items),
        _ => return None,
    };
    (!texts.is_empty()).then_some(texts)
}

fn failure_deliver(value: &Value) -> Option<String> {
    let Some(items) = items_of(value) else {
        return optional_text(value);
    };
    let text = texts(items).join(",");
    (!text.is_empty()).then_some(text)
}

/// `_normalize_enabled_toolsets(value)`.
fn toolsets(value: &Value) -> Done<Value> {
    match value {
        Value::Null => Ok(Value::Null),
        Value::Array(items) => Ok(json!(texts(items))),
        _ => Err(value_error(
            "enabled_toolsets must be a list of toolset names (or [] for none).",
        )),
    }
}

/// A setting that is on, off, or not set.
fn choice(value: &Value, name: &str) -> Done<Value> {
    match value {
        Value::Null | Value::Bool(_) => Ok(value.clone()),
        _ => Err(value_error(format!(
            "{name} must be true, false, or null ({}).",
            match name {
                "catch_up" => "use the default",
                _ => "inherit cron.wrap_response",
            }
        ))),
    }
}

/// `_normalize_workdir(value)`.
async fn workdir(near: &Live<'_>, value: &Value) -> Done<Value> {
    let raw = match value {
        Value::Null => return Ok(Value::Null),
        value => python::strip(&python::str_of(value)).to_owned(),
    };
    if raw.is_empty() {
        return Ok(Value::Null);
    }
    let AnyText(path) = ask(near, "os.path:expanduser", json!([raw])).await?;
    let path = Path::new(&path);
    if !path.is_absolute() {
        return Err(value_error(format!(
            "Cron workdir must be an absolute path (got {}). Cron jobs run detached from any shell cwd, so relative \
             paths are ambiguous.",
            python::quoted(&raw)
        )));
    }
    let path = files::resolve(path);
    let shown = path.to_string_lossy().into_owned();
    if !path.exists() {
        return Err(value_error(format!("Cron workdir does not exist: {shown}")));
    }
    if !path.is_dir() {
        return Err(value_error(format!(
            "Cron workdir is not a directory: {shown}"
        )));
    }
    Ok(shown.into())
}

/// `_normalize_reasoning_effort(value)`.
async fn effort(near: &Live<'_>, value: &Value) -> Done<Value> {
    let text = match value {
        Value::Null => return Ok(Value::Null),
        value => python::strip(&python::str_of(value)).to_lowercase(),
    };
    if text.is_empty() {
        return Ok(Value::Null);
    }
    let known: Value = ask(
        near,
        "hermes_constants:parse_reasoning_effort",
        json!([text]),
    )
    .await?;
    if known.is_null() {
        let value = python::repr(value);
        return Err(value_error(format!(
            "Invalid reasoning_effort {value}. Valid levels: {EFFORTS}"
        )));
    }
    Ok(match text.as_str() {
        "false" | "disabled" => "none".into(),
        _ => text.into(),
    })
}

/// The settings with a form that a new job and a changed job share.
async fn checked(near: &Live<'_>, name: &str, value: &Value) -> Done<Option<Value>> {
    Ok(Some(match name {
        "enabled_toolsets" => toolsets(value)?,
        "monitor_script" | "monitor_url" | "interpreter" => json!(optional_text(value)),
        "reasoning_effort" => effort(near, value).await?,
        "timezone" => json!(clock::timezone(value)?),
        "grace_minutes" => json!(clock::grace_minutes(value)?),
        "jitter_seconds" => json!(clock::jitter_seconds(value)?),
        "catch_up" | "wrap_response" => choice(value, name)?,
        "workdir" => workdir(near, value).await?,
        _ => return Ok(None),
    }))
}

fn past_grace(run_at: &Value) -> HermesError {
    let run_at = python::str_of(run_at);
    value_error(format!(
        "Requested one-shot time {run_at} is more than {ONESHOT_GRACE}s in the past and cannot be scheduled."
    ))
}

/// `_next_run_or_reject_past_oneshot(schedule, label, fallback, what, timezone)`.
async fn next_or_refuse(
    near: &Live<'_>,
    schedule: &Value,
    label: &str,
    fallback: &Value,
    what: &str,
    timezone: &Value,
) -> Done<Option<String>> {
    let times = Times::read(near).await?;
    let next = next_run(near, &times, schedule, &Value::Null, timezone).await?;
    if schedule["kind"] == "once" && next.is_none() {
        let run_at = schedule
            .get("run_at")
            .filter(|at| python::is_true(at))
            .unwrap_or(fallback);
        let shown = python::str_of(run_at);
        tracing::warn!(
            "Rejecting one-shot cron job {what}'{label}': run_at {shown} is outside the {ONESHOT_GRACE}s grace window"
        );
        return Err(past_grace(run_at));
    }
    Ok(next)
}

/// `_validate_job_mode_invariants(…)`.
async fn check_mode(near: &Live<'_>, job: &Job) -> Done<()> {
    let [monitor, url, script] =
        ["monitor_script", "monitor_url", "script"].map(|name| get(job, name));
    let is_script_only = python::is_true(get(job, "no_agent"));
    if python::is_true(monitor) && python::is_true(url) {
        return Err(value_error(
            "monitor_script and monitor_url are mutually exclusive — a job can only have one monitor source.",
        ));
    }
    if (python::is_true(monitor) || python::is_true(url)) && is_script_only {
        return Err(value_error(
            "monitor_script/monitor_url cannot be combined with no_agent=True — the whole point of a monitor job is \
             to suppress or wake the AGENT based on source changes. Use a plain no_agent script job instead.",
        ));
    }
    let Some(script) = optional_text(script) else {
        return if is_script_only {
            Err(value_error(
                "no_agent=True requires a script — with no agent and no script there is nothing for the job to run.",
            ))
        } else {
            Ok(())
        };
    };
    if !script.contains(python::is_space) {
        return Ok(());
    }
    let path: Option<HermesPath> = ask(
        near,
        "cron.lifecycle_guard:_resolve_script_path",
        json!([script]),
    )
    .await?;
    if path.is_some_and(|path| path.path.is_file()) {
        return Ok(());
    }
    let home: String = ask(near, "hermes_constants:display_hermes_home", json!([])).await?;
    let script = python::quoted(&script);
    Err(value_error(format!(
        "script must name a file under {home}/scripts/ (e.g. 'watchdog.sh'), not a shell command line: {script} has \
         no such file. Write the command into a script there and pass its filename."
    )))
}

/// `validate_schedule_knobs(schedule, timezone, grace_minutes)`.
pub fn check_knobs(schedule: &Value, timezone: &Value, minutes: &Value) -> Done<()> {
    clock::timezone(timezone)?;
    if clock::grace_minutes(minutes)?.is_none() || schedule["kind"] == "cron" {
        return Ok(());
    }
    let kind = python::repr(schedule.get("kind").unwrap_or(&Value::Null));
    Err(value_error(format!(
        "grace_minutes only applies to cron schedules (a fixed wall clock that can be missed); this job's schedule \
         kind is {kind}."
    )))
}

/// `_main_model_pin()`: the provider and the model that the user has now.
async fn main_model(near: &Live<'_>) -> Done<(Option<String>, Option<String>)> {
    let Tuple { items } = ask(near, "cron.jobs:_main_model_pin", json!([])).await?;
    Ok(items)
}

/// `validate_pause_options(paused, paused_reason)`.
pub fn check_pause(paused: &Value, reason: &Value) -> Done<()> {
    Err(value_error(if !paused.is_boolean() {
        "paused must be a boolean."
    } else if !reason.is_null() && !reason.is_string() {
        "paused_reason must be a string."
    } else if !reason.is_null() && *paused != true {
        "paused_reason requires paused=True."
    } else {
        return Ok(());
    }))
}

/// `create_job(…)`. `given` has all arguments.
pub async fn create(near: &Live<'_>, given: &Job) -> Done<Job> {
    let (paused, reason) = (get(given, "paused"), get(given, "paused_reason"));
    check_pause(paused, reason)?;
    let is_paused = *paused == true;
    let timezone = json!(clock::timezone(get(given, "timezone"))?);
    let written = get(given, "schedule");
    let schedule = parse(near, written.as_str().unwrap_or_default(), &timezone).await?;
    let mut times = repeat(get(given, "repeat"))?;
    if schedule["kind"] == "once" && times.is_none() {
        times = Some(1);
    }
    let origin = get(given, "origin");
    let deliver = match get(given, "deliver") {
        Value::Null if python::is_true(origin) => json!("origin"),
        Value::Null => json!("local"),
        deliver => deliver.clone(),
    };
    let now = clock::now(near).await?.iso();
    let mut fields = Job::new();
    for name in [
        "model",
        "provider",
        "script",
        "monitor_script",
        "monitor_url",
        "interpreter",
    ] {
        fields.insert(name.to_owned(), json!(optional_text(get(given, name))));
    }
    fields.insert(
        "base_url".to_owned(),
        json!(base_url(get(given, "base_url"))),
    );
    fields.insert(
        "no_agent".to_owned(),
        python::is_true(get(given, "no_agent")).into(),
    );
    fields.insert(
        "context_from".to_owned(),
        json!(context_from(get(given, "context_from"))),
    );
    fields.insert(
        "failure_deliver".to_owned(),
        json!(failure_deliver(get(given, "failure_deliver"))),
    );
    for name in [
        "enabled_toolsets",
        "workdir",
        "timezone",
        "grace_minutes",
        "jitter_seconds",
        "catch_up",
        "wrap_response",
        "reasoning_effort",
    ] {
        let value = checked(near, name, get(given, name)).await?;
        fields.insert(name.to_owned(), value.unwrap_or_default());
    }
    let skills = record::skills(given);
    check_mode(near, &fields).await?;
    check_knobs(&schedule, &fields["timezone"], &fields["grace_minutes"])?;
    let prompt = match get(given, "prompt") {
        Value::Null => String::new(),
        prompt => python::strip(&python::str_of(prompt)).to_owned(),
    };
    if prompt.is_empty() && fields["script"].is_null() && skills.is_empty() {
        return Err(value_error(EMPTY_PAYLOAD));
    }
    let guard = "cron.lifecycle_guard:check_gateway_lifecycle";
    ask::<Value>(near, guard, json!([prompt, fields["script"]])).await?;
    let name = match get(given, "name") {
        name if python::is_true(name) => python::str_of(name),
        _ => {
            let script = fields["script"]
                .as_str()
                .filter(|_| fields["no_agent"] == true);
            let source = [
                Some(prompt.as_str()),
                skills.first().map(String::as_str),
                script,
            ];
            let mut source = source.into_iter().flatten().filter(|text| !text.is_empty());
            let source = source.next().unwrap_or("cron job");
            python::strip(python::first_letters(source, 50)).to_owned()
        }
    };
    if python::is_true(get(given, "pinned")) && fields["model"].is_null() {
        let (provider, model) = main_model(near).await?;
        fields.insert("provider".to_owned(), json!(provider));
        fields.insert("model".to_owned(), json!(model));
    }
    let next = next_or_refuse(near, &schedule, &name, written, "", &fields["timezone"]).await?;
    let reason = is_paused.then(|| match reason.as_str().map(python::strip) {
        Some(reason) if !reason.is_empty() => reason.to_owned(),
        _ => "Created paused; awaiting operator approval.".to_owned(),
    });
    let mut id = Uuid::new_v4().simple().to_string();
    id.truncate(12);
    let made = json!({
        "id": id, "name": name, "prompt": prompt, "skills": skills, "skill": skills.first(),
        "model": fields["model"], "provider": fields["provider"], "base_url": fields["base_url"],
        "script": fields["script"], "no_agent": fields["no_agent"], "monitor_script": fields["monitor_script"],
        "monitor_url": fields["monitor_url"], "monitor_state": null, "context_from": fields["context_from"],
        "schedule": schedule, "schedule_display": schedule.get("display").unwrap_or(written),
        "repeat": {"times": times, "completed": 0}, "enabled": !is_paused,
        "state": if is_paused { "paused" } else { "scheduled" }, "paused_at": is_paused.then_some(&now),
        "paused_reason": reason, "created_at": now, "next_run_at": next.filter(|_| !is_paused), "last_run_at": null,
        "last_status": null, "last_error": null, "last_delivery_error": null, "last_delivery_unverified": null,
        "last_failure": null, "failure_streak": 0, "deliver": deliver, "origin": origin,
        "enabled_toolsets": fields["enabled_toolsets"], "workdir": fields["workdir"],
    });
    let Value::Object(mut job) = made else {
        return Err(value_error("a new job is a dictionary"));
    };
    let attach = get(given, "attach_to_session");
    fields.insert("attach_to_session".to_owned(), attach.as_bool().into());
    fields.insert(
        "paused_draft".to_owned(),
        get(given, "_paused_draft").clone(),
    );
    for name in [
        "attach_to_session",
        "reasoning_effort",
        "failure_deliver",
        "interpreter",
        "timezone",
        "grace_minutes",
        "jitter_seconds",
        "catch_up",
        "wrap_response",
        "paused_draft",
    ] {
        let value = get(&fields, name);
        if !value.is_null() {
            job.insert(name.to_owned(), value.clone());
        }
    }
    let store = Store::open(near).await?;
    let add = async {
        let mut jobs = store.load().await?;
        jobs.push(job.clone());
        store.save(&jobs, &[], false).await
    };
    store.locked(add).await?;
    Ok(job)
}

/// The jobs in the file, as `load_jobs()` gives them.
async fn all(near: &Live<'_>) -> Done<Vec<Job>> {
    super::due::jobs_of(near, "cron.jobs:load_jobs").await
}

/// `get_job(id)`.
pub async fn find(near: &Live<'_>, id: &str) -> Done<Option<Job>> {
    let jobs = all(near).await?;
    Ok(place_of(&jobs, &id.into()).map(|place| record::normalized(&jobs[place])))
}

/// `resolve_job_ref(ref)`: the job with this id or with this name.
pub async fn resolve(near: &Live<'_>, wanted: &str) -> Done<Option<Job>> {
    if wanted.is_empty() {
        return Ok(None);
    }
    let jobs = all(near).await?;
    if let Some(place) = place_of(&jobs, &wanted.into()) {
        return Ok(Some(record::normalized(&jobs[place])));
    }
    let name = wanted.to_lowercase();
    let is_named =
        |job: &&Job| get(job, "name").as_str().unwrap_or_default().to_lowercase() == name;
    let found: Vec<_> = jobs
        .iter()
        .filter(is_named)
        .map(record::normalized)
        .collect();
    if found.len() > 1 {
        let ids: Vec<_> = found
            .iter()
            .map(|job| python::str_of(get(job, "id")))
            .collect();
        let text = format!(
            "Job name '{wanted}' is ambiguous — matches {} jobs: {}. Use the job ID instead.",
            found.len(),
            ids.join(", ")
        );
        let matches: Vec<_> = found
            .into_iter()
            .map(|job| Plain(Value::Object(job)))
            .collect();
        return Err(HermesError::new("cron.jobs:AmbiguousJobReference", text)
            .with("ref", wanted)
            .with("matches", json!(matches)));
    }
    Ok(found.into_iter().next())
}

/// `list_jobs(include_disabled)`.
pub async fn list(near: &Live<'_>, has_disabled: bool) -> Done<Vec<Job>> {
    let mut jobs: Vec<_> = all(near).await?.iter().map(record::normalized).collect();
    jobs.retain(|job| has_disabled || record::is_enabled(job));
    let ids: Vec<String> = jobs
        .iter()
        .filter_map(|job| get(job, "id").as_str().map(str::to_owned))
        .collect();
    let runs = async {
        let runs = Runs::open(near).await?;
        Ok((runs.latest(ids.clone()).await?, runs.live(ids).await?))
    };
    let (latest, live) = except(runs.await)?.unwrap_or_default();
    for job in &mut jobs {
        let of = |runs: &Map<String, Value>| {
            let run = get(job, "id").as_str().and_then(|id| runs.get(id));
            run.cloned().unwrap_or_default()
        };
        let (latest, live) = (of(&latest), of(&live));
        job.insert("latest_execution".to_owned(), latest);
        job.insert("live_execution".to_owned(), live);
    }
    Ok(jobs)
}

/// `_reject_terminal_activation(job, updated, id)`.
fn refuse_finished(job: &Job, updated: &Job, id: &str) -> Done<()> {
    let stays = matches!(get(updated, "state").as_str(), Some("completed" | "error"))
        && *get(updated, "enabled") != true
        && get(updated, "next_run_at").is_null();
    if !record::is_over(job) || stays {
        return Ok(());
    }
    let name = job
        .get("name")
        .map_or_else(|| id.to_owned(), python::str_of);
    Err(value_error(format!(
        "Cannot activate terminal cron job '{name}' through update_job; use cron resume --run-now or --at."
    )))
}

/// `_rederive_repeat_for_schedule_change(job, updates)`: a job that runs once counts to one.
async fn fit_repeat(near: &Live<'_>, job: &Job, updates: &mut Job) -> Done<()> {
    if !updates.contains_key("schedule") || updates.contains_key("repeat") {
        return Ok(());
    }
    if let Value::String(text) = get(updates, "schedule") {
        let timezone = updates.get("timezone").unwrap_or(get(job, "timezone"));
        let parsed = parse(near, text, timezone).await?;
        updates.insert("schedule".to_owned(), parsed);
    }
    let new = get(updates, "schedule")["kind"].clone();
    let old = get(job, "schedule")["kind"].clone();
    if old == new {
        return Ok(());
    }
    let mut repeat = get(job, "repeat").as_object().cloned().unwrap_or_default();
    let times = repeat.get("times").cloned().unwrap_or_default();
    if new == "once" && times.is_null() {
        repeat.insert("times".to_owned(), 1.into());
    } else if new != "once" && old == "once" && times == 1 {
        repeat.insert("times".to_owned(), Value::Null);
    } else {
        return Ok(());
    }
    repeat.entry("completed").or_insert(0.into());
    updates.insert("repeat".to_owned(), repeat.into());
    Ok(())
}

/// `_normalize_job_updates(job, updates)`.
async fn normalize(near: &Live<'_>, job: &Job, updates: &mut Job) -> Done<()> {
    const CHECKED: [&str; 11] = [
        "enabled_toolsets",
        "workdir",
        "monitor_script",
        "monitor_url",
        "interpreter",
        "reasoning_effort",
        "timezone",
        "grace_minutes",
        "jitter_seconds",
        "catch_up",
        "wrap_response",
    ];
    for name in CHECKED {
        let Some(value) = updates.get(name) else {
            continue;
        };
        let value = if name == "workdir" && *value == false {
            Value::Null
        } else {
            checked(near, name, value).await?.unwrap_or_default()
        };
        updates.insert(name.to_owned(), value);
    }
    let Some(new) = updates.get("repeat").cloned() else {
        return Ok(());
    };
    let completed = get(job, "repeat")
        .get("completed")
        .cloned()
        .unwrap_or(0.into());
    let new = match new {
        Value::Object(mut new) => {
            let times = repeat(new.get("times").unwrap_or(&Value::Null))?;
            new.insert("times".to_owned(), json!(times));
            new.entry("completed").or_insert(completed);
            new.into()
        }
        new => json!({"times": repeat(&new)?, "completed": completed}),
    };
    updates.insert("repeat".to_owned(), new);
    Ok(())
}

/// `_apply_pin_update(job, updates)`: the job keeps the model that the user has now, or follows the user again.
async fn pin(near: &Live<'_>, job: &Job, updates: &mut Job) -> Done<()> {
    let Some(is_pinned) = updates.remove("pinned") else {
        return Ok(());
    };
    if updates.contains_key("model") {
        return Ok(());
    }
    let (provider, model) = if !python::is_true(&is_pinned) {
        (None, None)
    } else if optional_text(get(job, "model")).is_none() {
        main_model(near).await?
    } else {
        return Ok(());
    };
    updates.insert("provider".to_owned(), json!(provider));
    updates.insert("model".to_owned(), json!(model));
    Ok(())
}

/// `_apply_schedule_update(updated, updates, id)`.
async fn change_schedule(near: &Live<'_>, updated: &mut Job, updates: &Job, id: &str) -> Done<()> {
    if let Value::String(text) = get(updated, "schedule") {
        let parsed = parse(near, text, &Value::Object(updated.clone())).await?;
        updated.insert("schedule".to_owned(), parsed);
    }
    let schedule = get(updated, "schedule").clone();
    let shown = updates.get("schedule_display").or(schedule.get("display"));
    let shown = shown.unwrap_or(get(updated, "schedule_display")).clone();
    updated.insert("schedule_display".to_owned(), shown);
    if get(updated, "state") != "paused" {
        let name = updated
            .get("name")
            .map_or_else(|| id.to_owned(), python::str_of);
        let timezone = get(updated, "timezone");
        let next = next_or_refuse(near, &schedule, &name, &schedule, "update ", timezone).await?;
        updated.insert("next_run_at".to_owned(), json!(next));
    }
    Ok(())
}

/// The next time from now on.
async fn next_of(near: &Live<'_>, job: &Job) -> Done<Option<String>> {
    let times = Times::read(near).await?;
    next_run(
        near,
        &times,
        get(job, "schedule"),
        &Value::Null,
        get(job, "timezone"),
    )
    .await
}

/// `_fill_missing_next_run(updated)`.
async fn fill_next(near: &Live<'_>, updated: &mut Job) -> Done<()> {
    let is_set = python::is_true(get(updated, "next_run_at"));
    if !record::is_enabled(updated) || get(updated, "state") == "paused" || is_set {
        return Ok(());
    }
    let next = next_of(near, updated).await?;
    if next.is_none() && record::kind(updated) == "once" {
        let run_at = get(updated, "schedule").get("run_at");
        let run_at = run_at.map_or_else(|| "unknown".to_owned(), python::str_of);
        return Err(value_error(format!(
            "Requested one-shot time {run_at} is in the past (grace window: {ONESHOT_GRACE}s) and cannot be scheduled."
        )));
    }
    updated.insert("next_run_at".to_owned(), json!(next));
    Ok(())
}

/// The job with its new settings.
async fn updated(near: &Live<'_>, job: &Job, updates: &mut Job, id: &str) -> Done<Job> {
    fit_repeat(near, job, updates).await?;
    normalize(near, job, updates).await?;
    pin(near, job, updates).await?;
    let mut updated = job.clone();
    updated.extend(updates.clone());
    let mut updated = record::with_skills(updated);
    refuse_finished(job, &updated, id)?;
    let has = |names: &[&str]| names.iter().any(|name| updates.contains_key(*name));
    if has(&["monitor_script", "monitor_url", "no_agent", "script"]) {
        check_mode(near, &updated).await?;
    }
    if has(&["prompt", "script", "skill", "skills", "no_agent"])
        && record::is_payload_empty(&updated)
    {
        return Err(value_error(EMPTY_PAYLOAD));
    }
    if has(&["timezone", "grace_minutes"]) {
        let [schedule, timezone, minutes] =
            ["schedule", "timezone", "grace_minutes"].map(|name| get(&updated, name));
        check_knobs(schedule, timezone, minutes)?;
    }
    if has(&["timezone", "grace_minutes", "jitter_seconds"]) {
        clock::drop_empty_settings(&mut updated);
    }
    if has(&["schedule"]) {
        change_schedule(near, &mut updated, updates, id).await?;
        hold::clear_hold(&mut updated);
    } else if has(&["timezone"]) && get(&updated, "state") != "paused" {
        let next = next_of(near, &updated).await?;
        if let Some(next) = next {
            updated.insert("next_run_at".to_owned(), next.into());
        }
    }
    if has(&["schedule", "next_run_at", "enabled", "state", "timezone"]) {
        updated.remove("pending_slot");
    }
    fill_next(near, &mut updated).await?;
    refuse_finished(job, &updated, id)?;
    Ok(updated)
}

/// `update_job(id, updates)`.
pub async fn update(near: &Live<'_>, id: &str, mut updates: Job) -> Done<Option<Job>> {
    let fixed: Vec<_> = ["id", "paused_draft"]
        .into_iter()
        .filter(|name| updates.contains_key(*name))
        .collect();
    if !fixed.is_empty() {
        let fixed = fixed.join(", ");
        return Err(value_error(format!(
            "Cron job field(s) cannot be updated: {fixed}"
        )));
    }
    let store = Store::open(near).await?;
    let change = async {
        let mut jobs = store.load().await?;
        let Some(place) = place_of(&jobs, &id.into()) else {
            return Ok(None);
        };
        let new = updated(near, &jobs[place], &mut updates, id).await?;
        jobs[place].clone_from(&new);
        store.save(&jobs, &[], false).await?;
        Ok(Some(record::normalized(&new)))
    };
    store.locked(change).await
}

/// `cron.jobs:update_job` by the name that a test can replace.
async fn update_by_name(near: &Live<'_>, job: &Job, updates: Value) -> Done<Option<Value>> {
    let updated: Option<Plain> = near
        .other("cron.jobs:update_job")
        .call("", (get(job, "id"), Plain(updates)))
        .await?;
    Ok(updated.map(|Plain(job)| job))
}

fn name_of(job: &Job, default: &str) -> String {
    job.get("name")
        .map_or_else(|| default.to_owned(), python::str_of)
}

/// `pause_job(id, reason, skip_missed=…)`.
pub async fn pause(near: &Live<'_>, id: &str, reason: &Value, skips: bool) -> Done<Option<Value>> {
    let Some(job) = resolve(near, id).await? else {
        return Ok(None);
    };
    if record::is_over(&job) {
        let name = name_of(&job, &python::str_of(get(&job, "id")));
        return Err(value_error(format!(
            "Cannot pause '{name}': it has finished and has no scheduled runs left."
        )));
    }
    let now = clock::now(near).await?.iso();
    let mut updates =
        json!({"enabled": false, "state": "paused", "paused_at": now, "paused_reason": reason});
    if skips {
        updates[SKIP] = true.into();
    }
    update_by_name(near, &job, updates).await
}

/// `resume_job(id)`.
pub async fn resume(near: &Live<'_>, id: &str) -> Done<Option<Value>> {
    let Some(job) = resolve(near, id).await? else {
        return Ok(None);
    };
    let now = clock::now(near).await?;
    let is_past = async |time: &Value| -> Done<bool> {
        if !python::is_true(time) {
            return Ok(false);
        }
        let time = clock::parse_aware(near, time, now.zone()).await?;
        Ok(time.is_some_and(|time| time <= now))
    };
    let stored = get(&job, "next_run_at");
    let skips = python::is_true(get(&job, SKIP));
    let next = if record::is_recurring(&job) && !skips && is_past(stored).await? {
        let (name, stored) = (
            name_of(&job, &python::str_of(get(&job, "id"))),
            python::str_of(stored),
        );
        tracing::info!(
            "Job '{name}' resumed with occurrence {stored} that elapsed while paused kept due; the next tick fires it \
             (late/catch-up) or logs the skip."
        );
        json!(stored)
    } else {
        json!(next_of(near, &job).await?)
    };
    if record::kind(&job) == "once" && (next.is_null() || skips && is_past(&next).await?) {
        let run_at = get(&job, "schedule").get("run_at");
        let run_at = run_at.map_or_else(|| "unknown".to_owned(), python::str_of);
        let grace = if skips { 0.0 } else { ONESHOT_GRACE };
        return Err(value_error(format!(
            "Cannot resume: one-shot time {run_at} is in the past (grace window: {grace}s) and will never fire."
        )));
    }
    let mut updates = json!({
        "enabled": true, "state": "scheduled", "paused_at": null, "paused_reason": null, "next_run_at": next,
    });
    if skips {
        updates[SKIP] = Value::Null;
        updates[record::RESUMED_AT] = clock::now(near).await?.iso().into();
    }
    update_by_name(near, &job, updates).await
}

/// `trigger_job(id, extra_prompt)`.
pub async fn trigger(near: &Live<'_>, id: &str, prompt: Option<&str>) -> Done<Option<Value>> {
    let Some(job) = resolve(near, id).await? else {
        return Ok(None);
    };
    if record::is_terminal(&job) {
        let (name, state) = (name_of(&job, id), python::str_of(get(&job, "state")));
        return Err(value_error(format!(
            "Cannot run: job '{name}' is {state} (terminal). Create a new occurrence with 'hermes cron resume {name} \
             --run-now' or '--at <ISO-8601>'."
        )));
    }
    let now = clock::now(near).await?.iso();
    let mut updates = json!({
        "enabled": true, "state": "scheduled", "paused_at": null, "paused_reason": null, "next_run_at": now,
        "manual_run_at": now, "manual_run_prompt": prompt.filter(|prompt| !prompt.is_empty()),
    });
    updates[extra::RESTORE] = extra::restore_target(&job).clone();
    if python::is_true(get(&job, SKIP)) {
        updates[SKIP] = Value::Null;
    }
    update_by_name(near, &job, updates).await
}

/// `rearm_oneshot(id, run_at)`: a job that ran once runs again at another time.
pub async fn rearm(near: &Live<'_>, id: &str, run_at: &str) -> Done<Option<Job>> {
    let Some(found) = resolve(near, id).await? else {
        return Ok(None);
    };
    let schedule = parse(near, run_at, &Value::Object(found.clone())).await?;
    if schedule["kind"] != "once" {
        return Err(value_error(NOT_RECURRING));
    }
    let times = Times::read(near).await?;
    let next = next_run(
        near,
        &times,
        &schedule,
        &Value::Null,
        get(&found, "timezone"),
    )
    .await?;
    let Some(next) = next else {
        let at = schedule
            .get("run_at")
            .filter(|at| python::is_true(at))
            .cloned();
        return Err(past_grace(&at.unwrap_or_else(|| run_at.into())));
    };
    let store = Store::open(near).await?;
    let change = async {
        let mut jobs = store.load().await?;
        let Some(place) = place_of(&jobs, get(&found, "id")) else {
            return Ok(None);
        };
        let job = &mut jobs[place];
        let now = clock::now(near).await?;
        let ttl = claims::oneshot_ttl(near).await?;
        for (claim, ttl, what) in [
            ("run_claim", ttl, "run"),
            ("fire_claim", claims::FIRE_CLAIM_TTL, "fire"),
        ] {
            if claims::is_live(near, get(job, claim), &now, ttl).await? {
                return Err(value_error(format!(
                    "Cannot re-arm one-shot over a live {what} claim."
                )));
            }
        }
        if record::kind(job) != "once" {
            return Err(value_error(NOT_RECURRING));
        }
        let mut repeat = get(job, "repeat").as_object().cloned().unwrap_or_default();
        repeat.insert("completed".to_owned(), 0.into());
        let shown = schedule
            .get("display")
            .cloned()
            .unwrap_or_else(|| run_at.into());
        let fields = [
            ("schedule", schedule),
            ("schedule_display", shown),
            ("repeat", repeat.into()),
            ("run_claim", Value::Null),
            ("fire_claim", Value::Null),
        ];
        record::update(job, fields);
        record::activate(job);
        job.insert("next_run_at".to_owned(), next.into());
        let job = record::normalized(job);
        store.save(&jobs, &[], false).await?;
        Ok(Some(job))
    };
    store.locked(change).await
}

/// `remove_job(id)`.
pub async fn remove(near: &Live<'_>, id: &str) -> Done<bool> {
    let Some(job) = resolve(near, id).await? else {
        return Ok(false);
    };
    let id = get(&job, "id").clone();
    let store = Store::open(near).await?;
    let removal = async {
        let mut jobs = store.load().await?;
        let count = jobs.len();
        jobs.retain(|job| *get(job, "id") != id);
        if jobs.len() == count {
            return Ok(false);
        }
        let output = store.output_of(&id)?;
        store.save(&jobs, &[python::str_of(&id)], false).await?;
        let marker = near
            .other("cron.jobs:_self_removal_delivery")
            .part_of("get", ())
            .await
            .ok();
        let is_own = match &marker {
            Some(marker) => marker.field::<Value>("job_id").await? == id,
            None => false,
        };
        if let Some(marker) = marker.filter(|_| is_own) {
            marker.set("removed", true).await?;
        } else {
            let cancel = near.other("cron.jobs:cancel_job_run");
            cancel
                .call_named::<Value>("", [&id], json!({"reason": "job removed while running"}))
                .await?;
        }
        if output.exists() {
            os_at(fs::remove_dir_all(&output), &output)?;
        }
        if except(ask::<Value>(near, "cron.notepad:clear_notepad", json!([id])).await)?.is_err() {
            let id = python::str_of(&id);
            tracing::debug!("Failed to clear notepad for removed job {id}");
        }
        let fence = claims::fence_key(&store, &python::str_of(&id));
        let fences = near.other("cron.jobs:_fire_fence_locks");
        fences.call::<Value>("pop", (fence, Value::Null)).await?;
        Ok(true)
    };
    store.locked(removal).await
}

/// `retire_paused_drafts(jobs, removed_ids)`: a deleted draft must not come back with a second save. `jobs` is what the
/// file has, or `None` for a broken file.
pub fn retire_drafts(store: &Store<'_>, jobs: Option<&[Value]>, removed: &[String]) -> Done<()> {
    let jobs = jobs.ok_or_else(|| {
        let text = "Cannot verify deleted draft keys in a corrupt cron store.";
        HermesError::new("builtins:RuntimeError", text)
    })?;
    for job in jobs {
        let id = job.get("id").and_then(Value::as_str);
        let is_removed = id.is_some_and(|id| removed.iter().any(|gone| gone == id));
        let draft = job
            .get("paused_draft")
            .and_then(|draft| draft["id"].as_str());
        if let Some(draft) = draft.filter(|_| is_removed) {
            let path = retired_draft(&store.paths.folder, draft);
            os_at(files::replace_private_file(&path, |_| Ok(())), &path)?;
        }
    }
    Ok(())
}

/// `_retired_draft(draft_id)`.
fn retired_draft(folder: &Path, draft: &str) -> std::path::PathBuf {
    let key: String = Sha256::digest(draft.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    folder.join(format!(".retired-draft-{key}"))
}

/// `create_paused_draft(draft_id, …)`.
pub async fn create_draft(near: &Live<'_>, draft: &str, fields: &Job) -> Done<Job> {
    const CONFLICT: &str = "cron.job_definition:PausedDraftConflict";
    if *get(fields, "paused") != true {
        return Err(value_error("Paused creation requires paused=true."));
    }
    let digest =
        python::json_dumps(&python::sorted(Value::Object(fields.clone()))).unwrap_or_default();
    let digest: String = Sha256::digest(digest.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let receipt = json!({"id": draft, "digest": digest});
    let store = Store::open(near).await?;
    claims::with_fence(&store, "paused-drafts", async |is_locked| {
        if !is_locked {
            return Err(value_error("Could not lock the routine store. Retry saving paused."));
        }
        store
            .locked(async {
                for job in store.load().await? {
                    let saved = get(&job, "paused_draft");
                    if saved.get("id").and_then(Value::as_str) != Some(draft) {
                        continue;
                    }
                    let is_changed = *saved != receipt
                        || python::is_true(get(&job, "enabled"))
                        || get(&job, "state") != "paused"
                        || python::is_true(get(&job, "next_run_at"));
                    if is_changed {
                        let text = "This routine was already saved. Open it in Routines to review or edit it.";
                        return Err(HermesError::new(CONFLICT, text));
                    }
                    return Ok(job);
                }
                match fs::symlink_metadata(retired_draft(&store.paths.folder, draft)) {
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => return Err(HermesError::os(&error)),
                    Ok(_) => {
                        let text = "This routine was deleted. Start a new draft to create another routine.";
                        return Err(HermesError::new(CONFLICT, text));
                    }
                }
                let mut named = fields.clone();
                named.insert("_paused_draft".to_owned(), receipt.clone());
                let named = json!(Plain(Value::Object(named)));
                let create = near.other("cron.job_definition:create_job");
                let Plain(job) = create.call_named("", (), named).await?;
                Ok(job.as_object().cloned().unwrap_or_default())
            })
            .await
    })
    .await
}

/// `_main_model_pin()`.
pub async fn read_main_model(near: &Live<'_>) -> Done<Tuple<(Option<String>, Option<String>)>> {
    let home: HermesPath = ask(near, "cron.jobs_model_pin:get_hermes_home", json!([])).await?;
    let file = HermesPath {
        path: home.path.join("config.yaml"),
    };
    let read = async {
        if !ask::<bool>(
            near,
            "hermes_cli.config_backend:config_exists",
            json!([file]),
        )
        .await?
        {
            return Ok(json!({}));
        }
        let Plain(settings) = ask(
            near,
            "hermes_cli.config_effective:load_user_config_effective",
            json!([file]),
        )
        .await?;
        Done::Ok(settings)
    };
    let settings = match read.await {
        Err(error) if error.is("hermes_cli.config_backend:ConfigBackendUnavailable") => {
            let code = python::str_of(error.field("code"));
            return Err(
                value_error(format!("cannot pin the job to the main model: {code}"))
                    .because(&error),
            );
        }
        settings => settings?,
    };
    let model = match &settings["model"] {
        Value::Object(model) => {
            let mut names = ["default", "model"]
                .into_iter()
                .map(|name| get(model, name));
            names
                .find(|name| python::is_true(name))
                .unwrap_or(&Value::Null)
        }
        model => model,
    };
    let Some(model) = optional_text(model) else {
        return Ok(Tuple {
            items: (None, None),
        });
    };
    let mut provider = None;
    // The model is enough. Without a provider the job asks for it later.
    except(read_provider(near, &mut provider).await)?.ok();
    let provider = provider
        .filter(|name| !name.is_empty())
        .map(|name| name.to_lowercase());
    Ok(Tuple {
        items: (provider, Some(model)),
    })
}

async fn read_provider(near: &Live<'_>, provider: &mut Option<String>) -> Done<()> {
    let resolve = near.other("hermes_cli.runtime_provider:resolve_runtime_provider");
    let runtime = resolve
        .part_of_named("", (), json!({"requested": null}))
        .await?;
    let known: Value = runtime.call("get", ["provider"]).await?;
    *provider = optional_text(&known);
    if provider.as_deref().map(str::to_lowercase).as_deref() != Some("custom") {
        return Ok(());
    }
    let requested: Value = runtime.call("get", ["requested_provider"]).await?;
    let requested = optional_text(&requested);
    if let Some(name) = &requested
        && !matches!(name.to_lowercase().as_str(), "custom" | "auto")
    {
        let find = "hermes_cli.runtime_provider_custom:_get_named_custom_provider";
        if ask::<Value>(near, find, json!([name])).await?.is_null() {
            *provider = requested;
            return Ok(());
        }
    }
    let url: Option<String> = runtime.call("get", ["base_url"]).await?;
    let name = requested.unwrap_or_default();
    let how =
        json!({"base_url": url.unwrap_or_default(), "config_provider": name, "requested": name});
    let identity = near.other("hermes_cli.runtime_provider:canonical_custom_identity");
    let identity: Option<String> = identity.call_named("", (), how).await?;
    if let Some(identity) = identity.filter(|identity| !identity.is_empty()) {
        *provider = Some(identity);
    }
    Ok(())
}
