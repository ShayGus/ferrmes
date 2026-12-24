//! The texts of errors in the files of the timed jobs: `cron/jobs_error_text.py`.

use ferrmes_access::access::ask::{Done, except};
use ferrmes_base::{python, rules::live::Live};
use serde_json::{Value, json};

use super::{Job, get, log_to};

const MOST: usize = 2000;

/// `sanitize_persisted_error(error)`: an error without secrets, and not too long.
pub async fn sanitize(near: &Live<'_>, error: &Value) -> Done<Value> {
    if !python::is_true(error) {
        return Ok(error.clone());
    }
    let redact = near.other("agent.redact:redact_sensitive_text");
    let named = json!({"force": true, "redact_url_credentials": true});
    let text = redact
        .call_named::<String>("", [python::str_of(error)], named)
        .await;
    Ok(match except(text)? {
        Ok(text) => python::first_letters(&text, MOST).into(),
        Err(wrong) => {
            let text = format!(
                "Failed to redact cron error before persisting it: {}",
                wrong.class_name()
            );
            log_to(near, "cron.jobs_error_text", "warning", &text).await?;
            "[REDACTED - redaction failed]".into()
        }
    })
}

/// `scrub_retained_stamps(job)`: old errors in the file can have secrets from an older version.
pub async fn scrub(near: &Live<'_>, job: &mut Job) -> Done<()> {
    for name in ["last_failure", "last_fire_error"] {
        let detail = match get(job, name).get("detail") {
            Some(detail) if python::is_true(detail) => python::str_of(detail).into(),
            _ => continue,
        };
        let detail = sanitize(near, &detail).await?;
        if let Some(Value::Object(kept)) = job.get_mut(name) {
            kept.insert("detail".to_owned(), detail);
        }
    }
    Ok(())
}
