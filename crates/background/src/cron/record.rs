//! What the fields of one job say.

use ferrmes_base::python;
use serde_json::{Value, json};

use super::{Job, get};

pub const RESUMED_AT: &str = "skip_missed_resumed_at";
const SKIP_ON_RESUME: &str = "skip_missed_on_resume";

/// `job.get("name", job.get("id", "?"))`, as a text.
pub fn label(job: &Job) -> String {
    let unknown = Value::from("?");
    python::str_of(
        job.get("name")
            .or_else(|| job.get("id"))
            .unwrap_or(&unknown),
    )
}

/// `job.get("schedule", {}).get("kind")`.
pub fn kind(job: &Job) -> &str {
    get(job, "schedule")["kind"].as_str().unwrap_or_default()
}

pub fn is_recurring(job: &Job) -> bool {
    matches!(kind(job), "cron" | "interval")
}

/// `bool(job.get("enabled", True))`.
pub fn is_enabled(job: &Job) -> bool {
    job.get("enabled").is_none_or(python::is_true)
}

/// `_coerce_job_text(value).strip()`.
fn text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        value => python::strip(&python::str_of(value)).to_owned(),
    }
}

/// `_has_pause_marker(job)`.
pub fn has_pause_marker(job: &Job) -> bool {
    text(get(job, "state")) == "paused" || python::is_true(get(job, "paused_at"))
}

/// `is_job_runnable(job)`.
pub fn is_runnable(job: &Job) -> bool {
    is_enabled(job) && !has_pause_marker(job)
}

/// `is_terminal_job(job)`.
pub fn is_terminal(job: &Job) -> bool {
    matches!(get(job, "state").as_str(), Some("completed" | "error"))
}

/// Whether a job is at its end, and also not one that starts again after an error.
pub fn is_over(job: &Job) -> bool {
    is_terminal(job) && !is_recoverable_error(job)
}

/// `_is_recoverable_error_job(job)`.
pub fn is_recoverable_error(job: &Job) -> bool {
    get(job, "state") == "error" && is_recurring(job)
}

/// `effective_job_state(job)`.
pub fn state(job: &Job) -> String {
    let stored = text(get(job, "state"));
    if matches!(stored.as_str(), "completed" | "error") {
        return stored;
    }
    if !is_enabled(job) {
        return if has_pause_marker(job) || stored.is_empty() {
            "paused".to_owned()
        } else {
            stored
        };
    }
    if stored.is_empty() || stored == "paused" || python::is_true(get(job, "paused_at")) {
        return "scheduled".to_owned();
    }
    stored
}

/// `_normalize_skill_list(skill, skills)`.
pub fn skills(job: &Job) -> Vec<String> {
    let skills = match (get(job, "skill"), get(job, "skills")) {
        (skill, Value::Null) if python::is_true(skill) => vec![skill],
        (_, Value::Null) => Vec::new(),
        (_, Value::Array(skills)) => skills.iter().collect(),
        (_, Value::Object(skills)) => {
            let names: Vec<Value> = skills.keys().map(|name| name.as_str().into()).collect();
            return cleaned(names.iter());
        }
        (_, skill) => vec![skill],
    };
    cleaned(skills.into_iter())
}

fn cleaned<'a>(skills: impl Iterator<Item = &'a Value>) -> Vec<String> {
    let mut names = Vec::new();
    for skill in skills.filter(|skill| python::is_true(skill)) {
        let name = text(skill);
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// `_apply_skill_fields(job)`.
pub fn with_skills(mut job: Job) -> Job {
    let skills = skills(&job);
    job.insert("skill".to_owned(), skills.first().cloned().into());
    job.insert("skills".to_owned(), skills.into());
    job
}

/// `job_payload_is_empty(job)`.
pub fn is_payload_empty(job: &Job) -> bool {
    if !text(get(job, "prompt")).is_empty() || !text(get(job, "script")).is_empty() {
        return false;
    }
    skills(job).is_empty()
        && ["prompt", "script", "skill", "skills"]
            .iter()
            .any(|name| job.contains_key(*name))
}

/// `_schedule_display_for_job(job)`.
pub fn shown_schedule(job: &Job) -> String {
    let shown = text(get(job, "schedule_display"));
    if !shown.is_empty() {
        return shown;
    }
    match get(job, "schedule") {
        Value::Null => "?".to_owned(),
        Value::Object(schedule) => ["display", "value", "expr", "run_at"]
            .iter()
            .map(|name| text(get(schedule, name)))
            .find(|text| !text.is_empty())
            .unwrap_or_else(|| "?".to_owned()),
        other => python::str_of(other),
    }
}

/// `_normalize_job_record(job)`: the job as other parts of Hermes see it.
pub fn normalized(job: &Job) -> Job {
    let mut job = with_skills(job.clone());
    let or = |value: &Value, other: &str| match value {
        Value::Null => other.to_owned(),
        value => python::str_of(value),
    };
    let id = or(get(&job, "id"), "unknown");
    let prompt = or(get(&job, "prompt"), "");
    let mut name = text(get(&job, "name"));
    if name.is_empty() {
        let first_skill = get(&job, "skill").as_str().unwrap_or_default().to_owned();
        let sources = [
            prompt.clone(),
            first_skill,
            text(get(&job, "script")),
            id.clone(),
        ];
        let source = sources.into_iter().find(|source| !source.is_empty());
        let source = source.unwrap_or_else(|| "cron job".to_owned());
        python::strip(python::first_letters(&source, 50)).clone_into(&mut name);
        if name.is_empty() {
            "cron job".clone_into(&mut name);
        }
    }
    job.insert("id".to_owned(), id.into());
    job.insert("prompt".to_owned(), prompt.into());
    job.insert("name".to_owned(), name.into());
    let shown = shown_schedule(&job);
    job.insert("schedule_display".to_owned(), shown.into());
    let state = state(&job);
    job.insert("state".to_owned(), state.into());
    job
}

/// How many times a job may run, and how many times it ran. `None` is without an end.
pub fn budget(job: &Job) -> Option<(i64, i64)> {
    let repeat = get(job, "repeat");
    let times = python::whole_number(repeat.get("times")?)?;
    let completed = repeat
        .get("completed")
        .and_then(python::whole_number)
        .unwrap_or(0);
    (times > 0).then_some((completed, times))
}

/// Counts a run.
pub fn set_completed(job: &mut Job, count: i64) {
    if let Some(Value::Object(repeat)) = job.get_mut("repeat") {
        repeat.insert("completed".to_owned(), count.into());
    }
}

/// `_complete_job_record(job)`.
pub fn complete(job: &mut Job) {
    job.insert("enabled".to_owned(), false.into());
    job.insert("state".to_owned(), "completed".into());
    job.insert("next_run_at".to_owned(), Value::Null);
}

/// `_activate_job_record(job)`.
pub fn activate(job: &mut Job) {
    job.insert("enabled".to_owned(), true.into());
    job.insert("state".to_owned(), "scheduled".into());
    job.insert("paused_at".to_owned(), Value::Null);
    job.insert("paused_reason".to_owned(), Value::Null);
    job.shift_remove(SKIP_ON_RESUME);
}

/// A job after `job.update(...)` with these fields.
pub fn update(job: &mut Job, fields: impl IntoIterator<Item = (&'static str, Value)>) {
    for (name, value) in fields {
        job.insert(name.to_owned(), value);
    }
}

/// `{"at": ..., "by": ...}`.
pub fn claim(at: &str, by: &str) -> Value {
    json!({"at": at, "by": by})
}
