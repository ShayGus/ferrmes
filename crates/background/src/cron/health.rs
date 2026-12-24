//! What Hermes does when nobody can write to the folder of the timed jobs: `cron/store_health.py`.

use std::{
    fs,
    io::{self, Write},
    path::Path,
};

use chrono::DateTime;
use ferrmes_access::access::ask::{Done, ask, except, is_a};
use ferrmes_base::{
    files,
    rules::{
        HermesError,
        live::Live,
        log::blocking,
        values::{Set, Tuple},
    },
};
use rustix::{
    fs::{Access, access},
    io::Errno,
};
use serde_json::{Value, json};

use super::{
    Job,
    files::os_at,
    get, log_to,
    store::{Paths, Store},
};

const PROBE_INTERVAL: f64 = 60.0;
const DEGRADED: &str = "cron.store_health:_degraded";
const RECOVERED: &str = "cron.store_health:_recovered";
const LOCK: &str = "cron.store_health:_lock";

/// The errors that say that the folder takes no writes.
pub const UNWRITABLE: [Errno; 5] = [
    Errno::ROFS,
    Errno::ACCESS,
    Errno::PERM,
    Errno::NOSPC,
    Errno::DQUOT,
];

pub fn is_unwritable(error: &HermesError) -> bool {
    let number = error.field("errno").as_i64();
    number.is_some_and(|number| {
        UNWRITABLE
            .iter()
            .any(|known| i64::from(known.raw_os_error()) == number)
    })
}

/// `describe_error(error)`: the name of the error and its text.
pub fn describe(error: &HermesError) -> String {
    let text = match error.field("strerror") {
        Value::String(text) if !text.is_empty() => text.clone(),
        _ => error.text(),
    };
    let name = error.field("errno").as_i64().and_then(errno_name);
    match name {
        Some(name) => format!("{name}: {text}"),
        None => text,
    }
}

/// The names of the errors that a write to a folder can have.
fn errno_name(number: i64) -> Option<&'static str> {
    let names = [
        (Errno::PERM, "EPERM"),
        (Errno::NOENT, "ENOENT"),
        (Errno::IO, "EIO"),
        (Errno::ACCESS, "EACCES"),
        (Errno::BUSY, "EBUSY"),
        (Errno::EXIST, "EEXIST"),
        (Errno::NOTDIR, "ENOTDIR"),
        (Errno::ISDIR, "EISDIR"),
        (Errno::INVAL, "EINVAL"),
        (Errno::NFILE, "ENFILE"),
        (Errno::MFILE, "EMFILE"),
        (Errno::FBIG, "EFBIG"),
        (Errno::NOSPC, "ENOSPC"),
        (Errno::ROFS, "EROFS"),
        (Errno::NAMETOOLONG, "ENAMETOOLONG"),
        (Errno::LOOP, "ELOOP"),
        (Errno::STALE, "ESTALE"),
        (Errno::DQUOT, "EDQUOT"),
    ];
    let known = names
        .iter()
        .find(|(known, _)| i64::from(known.raw_os_error()) == number)?;
    Some(known.1)
}

fn hint(store: &str) -> String {
    format!("free disk space, remount it read-write, or fix permissions on {store}")
}

/// `_report_fields(store, error, since)`.
pub fn report(store: &str, error: &str, since: Option<f64>) -> Value {
    let since = since.map_or_else(
        || "unknown".to_owned(),
        |since| {
            let local = DateTime::from_timestamp_micros(micros_of(since)).unwrap_or_default();
            local
                .with_timezone(&chrono::Local)
                .format("%Y-%m-%dT%H:%M:%S%:z")
                .to_string()
        },
    );
    json!({"store": store, "error": error, "since": since, "fix": hint(store)})
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a time of today in microseconds fits"
)]
fn micros_of(seconds: f64) -> i64 {
    (seconds * 1e6).round() as i64
}

/// `_key(folder)`: the name of a store in the lists.
pub async fn key(near: &Live<'_>, folder: Option<&Path>) -> Done<String> {
    let folder = match folder {
        Some(folder) => folder.to_owned(),
        None => Paths::now(near).await?.folder,
    };
    Ok(files::resolve(&folder).to_string_lossy().into_owned())
}

/// What names a run: the id of the job and the time.
fn runs(jobs: &[Job]) -> Value {
    let run = |job: &Job| {
        let items = [get(job, "id").clone(), get(job, "next_run_at").clone()];
        json!(Tuple { items })
    };
    let items: Vec<Value> = jobs.iter().map(run).collect();
    json!(Set {
        items,
        is_frozen: false
    })
}

async fn monotonic(near: &Live<'_>) -> Done<f64> {
    ask(near, "time:monotonic", json!([])).await
}

/// `note_unwritable(error, consequence, site, skipped, folder)`.
pub async fn note_unwritable(
    near: &Live<'_>,
    error: &HermesError,
    consequence: &str,
    site: &str,
    skipped: &[Job],
    folder: Option<&Path>,
) -> Done<()> {
    let store = key(near, folder).await?;
    let text = describe(error);
    let (record, is_new, is_new_site) = near
        .other(LOCK)
        .hold("", async {
            let degraded = near.other(DEGRADED);
            let known = degraded.make("get", [&store]).await?;
            let is_new = known.is_none();
            let record = match known {
                Some(record) => record,
                None => {
                    // The store was good for a moment only: it is still the same time of trouble.
                    let ended = near
                        .other(RECOVERED)
                        .make("pop", (&store, Value::Null))
                        .await?;
                    let since: f64 = match ended {
                        Some(ended) => ended.field("since").await?,
                        None => ask(near, "time:time", json!([])).await?,
                    };
                    let record = near.other("cron.store_health:StoreDegraded");
                    let record = record.part_of("", (&store, since, &text)).await?;
                    degraded.put("", &store, &record).await?;
                    record
                }
            };
            let is_new_site = !record.call::<bool>("sites.__contains__", [site]).await?;
            record.call::<()>("sites.add", [site]).await?;
            let probed: Option<f64> = record.field("last_probe").await?;
            if site == "advance" || site == "claim" || probed.is_some() {
                record.set("last_probe", monotonic(near).await?).await?;
            }
            record.set("error", &text).await?;
            record.call::<()>("skipped.update", [runs(skipped)]).await?;
            Ok((record, is_new, is_new_site))
        })
        .await?;
    let shown = error.text();
    if is_new {
        let text = format!(
            "Cron store {store} is unwritable ({shown}); {consequence}. Scheduled jobs are skipped until it accepts \
             writes again, then each due job fires once. Fix: {}.",
            hint(&store)
        );
        log_to(near, "cron.store_health", "warning", &text).await?;
        tell(near, "unwritable", &record).await?;
    } else if is_new_site {
        let text = format!("Cron store {store} still unwritable ({shown}); {consequence}");
        log_to(near, "cron.store_health", "info", &text).await?;
    }
    Ok(())
}

/// Tells the gateway about a change. It writes to the person.
async fn tell(near: &Live<'_>, event: &str, record: &Live<'_>) -> Done<()> {
    let Some(listener) = near.other("cron.store_health:_listener").child("").await? else {
        return Ok(());
    };
    if except(listener.call::<()>("", (event, record)).await)?.is_err() {
        let text = format!("Cron store {event} transition listener failed");
        log_to(near, "cron.store_health", "debug", &text).await?;
    }
    Ok(())
}

/// `note_writable(folder)`.
pub async fn note_writable(near: &Live<'_>, folder: &Path) -> Done<()> {
    let degraded = near.other(DEGRADED);
    if !degraded.is_true().await? {
        return Ok(());
    }
    let store = key(near, Some(folder)).await?;
    let record = near
        .other(LOCK)
        .hold("", async {
            let record = degraded.make("pop", (&store, Value::Null)).await?;
            if let Some(record) = &record {
                let now: f64 = ask(near, "time:time", json!([])).await?;
                record.set("recovered_at", now).await?;
                near.other(RECOVERED).put("", &store, record).await?;
            }
            Ok(record)
        })
        .await?;
    let Some(record) = record else {
        return Ok(());
    };
    let skipped: usize = record.call("skipped.__len__", ()).await?;
    let text = format!(
        "Cron store {store} is writable again; {skipped} skipped run(s), catching up once per job"
    );
    log_to(near, "cron.store_health", "warning", &text).await?;
    tell(near, "recovered", &record).await
}

/// `outage_covers(folder, due_at, grace)`: whether the store took no writes at that time.
pub async fn outage_covers(near: &Live<'_>, folder: &Path, due_at: f64, grace: f64) -> Done<bool> {
    let store = key(near, Some(folder)).await?;
    for records in [DEGRADED, RECOVERED] {
        let Some(record) = near.other(records).make("get", [&store]).await? else {
            continue;
        };
        let since: f64 = record.field("since").await?;
        let until: Option<f64> = record.field("recovered_at").await?;
        if since <= due_at + grace && until.is_none_or(|until| due_at <= until) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `dispatch_blocked(due)`: whether the jobs must wait, because each write of them would fail.
pub async fn blocks(near: &Live<'_>, folder: &Path, due: &[Job]) -> Done<bool> {
    let store = key(near, Some(folder)).await?;
    let Some(record) = near.other(DEGRADED).make("get", [&store]).await? else {
        return Ok(false);
    };
    let Some(probed) = record.field::<Option<f64>>("last_probe").await? else {
        return Ok(false);
    };
    let now = monotonic(near).await?;
    let is_early = now - probed < PROBE_INTERVAL;
    let error = if is_early { None } else { probe(folder).await? };
    let blocked = is_early || error.is_some();
    near.other(LOCK)
        .hold("", async {
            if !is_early {
                record.set("last_probe", now).await?;
            }
            if let Some(error) = &error {
                record.set("error", describe(error)).await?;
            }
            if blocked {
                record.call::<()>("skipped.update", [runs(due)]).await?;
            }
            Ok(())
        })
        .await?;
    Ok(blocked)
}

/// `end_recovery_window(folder)`.
pub async fn end_recovery(near: &Live<'_>, folder: &Path) -> Done<()> {
    let recovered = near.other(RECOVERED);
    if !recovered.is_true().await? {
        return Ok(());
    }
    let store = key(near, Some(folder)).await?;
    let forget = recovered.call::<()>("pop", (store, Value::Null));
    near.other(LOCK).hold("", forget).await
}

/// `recheck_idle()`: tries the store again when no job is due.
pub async fn recheck_idle(near: &Live<'_>) -> Done<()> {
    let degraded = near.other(DEGRADED);
    if !degraded.is_true().await? {
        return Ok(());
    }
    let store = Store::open(near).await?;
    let folder = store.paths.folder.as_path();
    let name = key(near, Some(folder)).await?;
    let record = degraded.make("get", [name]).await?;
    let now = monotonic(near).await?;
    let Some(record) = record else {
        return Ok(());
    };
    let probed: Option<f64> = record.field("last_probe").await?;
    if probed.is_some_and(|probed| now - probed < PROBE_INTERVAL) {
        return Ok(());
    }
    record.set("last_probe", now).await?;
    let error = match probe(folder).await? {
        Some(error) => error,
        None => {
            let saved = store.locked(async {
                let jobs = store.load().await?;
                store.save(&jobs, &[], false).await
            });
            match saved.await {
                Ok(()) => return Ok(()),
                Err(error) if is_a(near, &error, &["builtins:OSError"]).await? => error,
                Err(error) => return Err(error),
            }
        }
    };
    let note = record.set("error", describe(&error));
    near.other(LOCK).hold("", note).await
}

/// `probe_report(folder)`.
pub async fn probe_report(folder: &Path) -> Done<Option<Value>> {
    let Some(error) = probe(folder).await? else {
        return Ok(None);
    };
    let since = fs::metadata(folder.join("jobs.json")).ok();
    let since = since.map(|file| ferrmes_base::time::changed_at(&file));
    Ok(Some(report(
        &folder.to_string_lossy(),
        &describe(&error),
        since,
    )))
}

/// `free_bytes(folder)`: what this user can still write.
pub fn free_bytes(folder: &Path) -> Option<u64> {
    let space = rustix::fs::statvfs(folder).ok()?;
    let blocks = if rustix::process::geteuid().is_root() {
        space.f_bfree
    } else {
        space.f_bavail
    };
    Some(blocks.saturating_mul(space.f_frsize))
}

/// `probe_store(folder)`: writes as much as a save would, and gives the error.
pub async fn probe(folder: &Path) -> Done<Option<HermesError>> {
    let folder = folder.to_owned();
    blocking(move || probe_now(&folder)).await
}

fn probe_now(folder: &Path) -> Option<HermesError> {
    if !folder.is_dir() {
        return None;
    }
    let jobs = folder.join("jobs.json");
    let size = fs::metadata(&jobs).map_or(0, |file| file.len()) + 4096;
    let target = files::resolve(&jobs);
    for file in [&target, &folder.join(".tick.lock")] {
        if file.exists() && access(file, Access::WRITE_OK).is_err() {
            let error = io::Error::from_raw_os_error(Errno::ACCESS.raw_os_error());
            return os_at(Err::<(), _>(error), file).err();
        }
    }
    let place = target.parent().unwrap_or(&folder);
    let written = || -> io::Result<()> {
        let mut file = tempfile::Builder::new()
            .prefix(".probe_")
            .tempfile_in(place)?;
        io::copy(&mut io::Read::take(io::repeat(0), size), &mut file)?;
        file.flush()?;
        file.as_file().sync_all()
    };
    written().err().map(|error| HermesError::os(&error))
}

/// `forget_stores(stores)`: no profile of this program uses them now.
pub async fn forget(near: &Live<'_>, stores: impl IntoIterator<Item = String>) -> Done<()> {
    let forget = async {
        for store in stores {
            for records in [DEGRADED, RECOVERED] {
                let records = near.other(records);
                records.call::<Value>("pop", json!([store, null])).await?;
            }
        }
        Ok(())
    };
    near.other(LOCK).hold("", forget).await
}
