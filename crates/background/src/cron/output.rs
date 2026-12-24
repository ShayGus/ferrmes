//! The files with the output of the timed jobs.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use ferrmes_access::access::ask::{Done, ask, except};
use ferrmes_base::{
    files, python,
    rules::{
        live::Live,
        values::{HermesPath, Plain},
    },
};
use serde_json::{Value, json};

use super::{
    Job, clock,
    files::{make_folder, os_at, secure},
    get, log_to, record,
    store::Store,
    timing::ONESHOT_GRACE,
};

const KEPT: i64 = 50;

/// `_cron_config_number(name, default, cast)`: a value of the part `cron` in the settings.
pub async fn setting(near: &Live<'_>, name: &str) -> Done<Option<Value>> {
    let settings = ask::<Plain>(near, "hermes_cli.config:load_config", json!([]));
    Ok(match except(settings.await)? {
        Ok(Plain(settings)) => settings["cron"].get(name).cloned(),
        Err(_) => None,
    })
}

/// `_prune_job_output(folder, keep)`: how many old files are gone.
pub fn prune(folder: &Path, keep: i64) -> usize {
    let Some(keep) = usize::try_from(keep).ok().filter(|keep| *keep > 0) else {
        return 0;
    };
    let Ok(entries) = fs::read_dir(folder) else {
        return 0;
    };
    let is_output =
        |path: &PathBuf| path.extension().is_some_and(|end| end == "md") && path.is_file();
    let mut found: Vec<PathBuf> = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(is_output)
        .collect();
    found.sort_unstable_by(|a, b| b.file_name().cmp(&a.file_name()));
    let remove = |path: &PathBuf| match fs::remove_file(path) {
        Ok(()) => true,
        Err(error) => {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            tracing::debug!("Failed to prune cron output {name}: {error}");
            false
        }
    };
    found.iter().skip(keep).filter(|path| remove(path)).count()
}

/// `save_job_output(id, text)`.
pub async fn save(near: &Live<'_>, id: &Value, text: &str) -> Done<PathBuf> {
    let store = Store::open(near).await?;
    store.make_folders().await?;
    let folder = store.output_of(id)?;
    make_folder(&folder)?;
    secure(near, &folder, true).await?;
    let now = clock::now(near).await?;
    let file = folder.join(format!("{}.md", now.clock().format("%Y-%m-%d_%H-%M-%S")));
    let write = |to: &mut dyn io::Write| to.write_all(text.as_bytes());
    os_at(files::replace_private_file(&file, |to| write(to)), &file)?;
    secure(near, &file, false).await?;
    let keep = setting(near, "output_retention").await?;
    prune(
        &folder,
        keep.as_ref().and_then(python::whole_number).unwrap_or(KEPT),
    );
    Ok(file)
}

/// Writes why a job is gone into its output. A failure stops nothing.
async fn explain(near: &Live<'_>, job: &Job, text: &str, what: &str) -> Done<bool> {
    let id = job.get("id").cloned().unwrap_or_else(|| "".into());
    let saved = near
        .function::<HermesPath>("cron.jobs:save_job_output", (&id, text))
        .await;
    let Err(error) = except(saved)? else {
        return Ok(true);
    };
    let text = format!(
        "Failed to write {what} diagnostic for job {}: {}",
        python::repr(&id),
        error.text()
    );
    log_to(near, "cron.jobs", "debug", &text).await?;
    Ok(false)
}

fn shown(value: &Value, or: &str) -> String {
    match value {
        Value::Null => or.to_owned(),
        value => python::str_of(value),
    }
}

/// `write_wedged(job)`: the job started, but its run never ended.
pub async fn write_wedged(near: &Live<'_>, job: &Job) -> Done<()> {
    if !get(job, "last_run_at").is_null() {
        return Ok(());
    }
    let part = |name: &str, field: &str, or: &str| {
        let field = get(job, name).get(field);
        field.map_or_else(|| or.to_owned(), python::str_of)
    };
    let text = format!(
        "# Cron job removed without producing output\n\n- job id: {}\n- name: {}\n- dispatch claimed: {}/{}\n- run \
         claimed at: {} by {}\n- removed at: {}\n\nThis one-shot job's dispatch was claimed, but the run never \
         completed (`last_run_at` was never written) — the scheduler process was most likely killed or restarted \
         mid-execution. The job has been removed to stop it re-firing; recreate it to run again.\n",
        shown(get(job, "id"), "None"),
        shown(get(job, "name"), "None"),
        part("repeat", "completed", "?"),
        part("repeat", "times", "?"),
        part("run_claim", "at", "unknown"),
        part("run_claim", "by", "unknown"),
        clock::now(near).await?.iso(),
    );
    if explain(near, job, &text, "wedged-oneshot").await? {
        let text = format!(
            "Job '{}': removed without a completed run — diagnostic written to its output directory",
            record::label(job)
        );
        log_to(near, "cron.jobs", "warning", &text).await?;
    }
    Ok(())
}

/// `write_missed(job, next_run)`: the job never started.
pub async fn write_missed(near: &Live<'_>, job: &Job, planned: &str) -> Done<()> {
    let text = format!(
        "# Cron job removed before firing (run time outside grace window)\n\n- job id: {}\n- name: {}\n- scheduled run \
         time: {planned}\n- grace window: {ONESHOT_GRACE:.0}s\n- removed at: {}\n\nThis one-shot's run time is more \
         than the grace window in the past (scheduler down past the window, host asleep, or jobs.json edited), which \
         is outside the 'will never fire' contract enforced at create/update/resume time. The job was removed without \
         running; recreate it (or use the Run button) to schedule it again.\n",
        shown(get(job, "id"), "None"),
        shown(get(job, "name"), "None"),
        clock::now(near).await?.iso(),
    );
    explain(near, job, &text, "missed-oneshot").await.map(drop)
}
