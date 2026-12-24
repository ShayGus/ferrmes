//! The file with the timed jobs of a profile, `cron/jobs.json`, and its lock.
//!
//! Python code of the agent works with the same file at the same time. So the lock of the threads and the marks of a
//! locked part stay in the names of `cron.jobs`, and the lock between programs is the same `flock`.

use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{MetadataExt, chown},
    path::{Path, PathBuf},
    pin::Pin,
    time::Duration,
};

use ferrmes_access::access::ask::{Done, ask, except, is_a, must, things};
use ferrmes_base::{
    files,
    python::{self, NoValue},
    rules::{
        HermesError,
        live::Live,
        macros::for_python,
        values::{AnyPath, Plain, Tuple},
    },
};
use rustix::fs::{FlockOperation, flock};
use serde_json::{Map, Value, json};
use tempfile::TempPath;

use super::{
    Job, clock,
    files::{make_folder, os, os_at, read_text, secure},
    get, health,
};

const MERGE_ATTEMPTS: usize = 5;
const WAIT_FOR_LOCK: Duration = Duration::from_millis(100);

/// The files of the timed jobs of one profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    pub folder: PathBuf,
    pub jobs: PathBuf,
    pub output: PathBuf,
}

/// When a file changed, how long it is, and which one it is.
type Stamp = (i64, u64, u64);

/// The timed jobs of the profile that the program works for now.
pub struct Store<'a> {
    pub near: Live<'a>,
    pub paths: Paths,
}

/// Work that is done while a lock is held.
type Work<'b, T> = Pin<Box<dyn Future<Output = Done<T>> + Send + 'b>>;

impl Paths {
    fn below(folder: PathBuf) -> Self {
        Self {
            jobs: folder.join("jobs.json"),
            output: folder.join("output"),
            folder,
        }
    }

    async fn of(store: &Live<'_>) -> Done<Self> {
        let AnyPath(folder) = store.field("cron_dir").await?;
        let AnyPath(jobs) = store.field("jobs_file").await?;
        let AnyPath(output) = store.field("output_dir").await?;
        Ok(Self {
            folder,
            jobs,
            output,
        })
    }

    /// `_current_cron_store()`: the store that someone chose, the one that a test chose, or the one of the profile.
    pub async fn now(near: &Live<'_>) -> Done<Self> {
        let chosen = near.other("cron.jobs:_cron_store_override");
        if let Some(chosen) = chosen.make("get", ()).await? {
            return Self::of(&chosen).await;
        }
        let path = async |name: &str| -> Done<PathBuf> {
            let AnyPath(path) = near.other(&format!("cron.jobs:{name}")).field("").await?;
            Ok(path)
        };
        let constants = Self {
            folder: path("CRON_DIR").await?,
            jobs: path("JOBS_FILE").await?,
            output: path("OUTPUT_DIR").await?,
        };
        if constants != Self::of(&near.other("cron.jobs:_IMPORT_STORE")).await? {
            return Ok(constants);
        }
        let AnyPath(home) = ask(near, "cron.jobs:get_hermes_home", json!([])).await?;
        let home = files::resolve(&home);
        Ok(if home == path("HERMES_DIR").await? {
            constants
        } else {
            Self::below(home.join("cron"))
        })
    }
}

impl<'a> Store<'a> {
    pub async fn open(near: &Live<'a>) -> Done<Self> {
        Ok(Self {
            near: near.clone(),
            paths: Paths::now(near).await?,
        })
    }

    /// `ensure_dirs()`.
    pub async fn make_folders(&self) -> Done<()> {
        for folder in [&self.paths.folder, &self.paths.output] {
            make_folder(folder)?;
        }
        for folder in [&self.paths.folder, &self.paths.output] {
            secure(&self.near, folder, true).await?;
        }
        Ok(())
    }

    fn state(&self) -> Live<'a> {
        self.near.other("cron.jobs:_jobs_lock_state")
    }

    async fn depth(&self) -> Done<i64> {
        Ok(self.state().known_field("depth").await?.unwrap_or(0))
    }

    /// Does the work while nobody else changes the jobs, as `with _jobs_lock():` does. A part inside another one uses
    /// the lock of that one.
    pub fn locked<'b, T: Send + 'b>(
        &'b self,
        work: impl Future<Output = Done<T>> + Send + 'b,
    ) -> Work<'b, T> {
        let work: Work<'b, T> = Box::pin(work);
        Box::pin(async move {
            let depth = self.depth().await?;
            if depth > 0 {
                self.state().set("depth", depth + 1).await?;
                let done = work.await;
                let depth = self.depth().await?;
                self.state().set("depth", depth - 1).await?;
                return done;
            }
            let threads = self.near.other("cron.jobs:_jobs_file_lock");
            threads.hold("", self.first_locked(work)).await
        })
    }

    async fn first_locked<T>(&self, work: Work<'_, T>) -> Done<T> {
        let state = self.state();
        state.set("depth", 1).await?;
        // The stamp of an older part must not say that the file did not change.
        state.set("load_stamp", Value::Null).await?;
        let file = self.lock_file().await;
        let done = match file {
            Ok(file) => {
                let done = work.await;
                drop(file);
                done
            }
            Err(error) => Err(error),
        };
        state.set("depth", 0).await?;
        state.set("load_stamp", Value::Null).await?;
        done
    }

    /// The lock between programs. Without it the work goes on, because a job that runs is better than a file that is
    /// wrong for a moment.
    async fn lock_file(&self) -> Done<Option<File>> {
        let path = self.paths.folder.join(".jobs.lock");
        let locked = async {
            self.make_folders().await?;
            let file = open_lock(&path)?;
            Ok(if self.wait_for(&file).await? {
                Some(file)
            } else {
                let seconds = self.lock_timeout().await?;
                tracing::error!(
                    "Timed out after {seconds:.0}s waiting for the cron jobs lock ({}) — another process is holding \
                     it. Proceeding with in-process locking only so the scheduler stays alive (#60703).",
                    path.display()
                );
                None
            })
        };
        match locked.await {
            Err(error) if is_a(&self.near, &error, &["builtins:OSError"]).await? => {
                tracing::warn!(
                    "jobs.json cross-process lock unavailable ({}); proceeding with in-process lock only",
                    error.text()
                );
                Ok(None)
            }
            locked => locked,
        }
    }

    /// How many seconds a program waits for a lock.
    pub async fn lock_timeout(&self) -> Done<f64> {
        let limit = self.near.other("cron.jobs:_JOBS_LOCK_TIMEOUT_SECONDS");
        limit.field("").await
    }

    /// `_acquire_flock(file, timeout)`.
    pub async fn wait_for(&self, file: &File) -> Done<bool> {
        if try_lock(file) {
            return Ok(true);
        }
        let limit = Duration::try_from_secs_f64(self.lock_timeout().await?).unwrap_or_default();
        let waited = async {
            while !try_lock(file) {
                tokio::time::sleep(WAIT_FOR_LOCK).await;
            }
        };
        Ok(tokio::time::timeout(limit, waited).await.is_ok())
    }

    /// `load_jobs()`: all jobs. It repairs a file that a person or another tool wrote in another form.
    pub fn load(&self) -> Work<'_, Vec<Job>> {
        Box::pin(async move {
            self.make_folders().await?;
            // The stamp is from before the reading. So a change in the meantime is found later.
            let stamp = stamp_of(&self.paths.jobs);
            if !self.paths.jobs.exists() {
                self.remember(None).await?;
                return Ok(Vec::new());
            }
            let (data, is_loose) = self.read().await?;
            let mut found = Found::of(data)?;
            if is_loose && found.repair.is_none() {
                found.repair = Some("had invalid control characters");
            }
            found.clean();
            if let Some(repair) = found.repair {
                if self.depth().await? == 0 {
                    // Another program can write between the reading and the repair.
                    return self.locked(self.load()).await;
                }
                for note in &found.notes {
                    tracing::warn!("{note}");
                }
                self.save_repaired(&found, repair).await?;
            }
            self.remember(stamp).await?;
            Ok(found.jobs)
        })
    }

    async fn save_repaired(&self, found: &Found, repair: &str) -> Done<()> {
        let replace = found.is_unmergeable && self.peek().await?.is_none();
        match self.save(&found.jobs, &[], replace).await {
            Ok(()) => {
                tracing::warn!("Auto-repaired jobs.json ({repair})");
                Ok(())
            }
            Err(error) if is_a(&self.near, &error, &["builtins:OSError"]).await? => {
                let consequence = format!("jobs.json repair ({repair}) not persisted");
                health::note_unwritable(&self.near, &error, &consequence, "load", &[], None).await
            }
            Err(error) => Err(error),
        }
    }

    /// The content of the file, and whether it has control characters that JSON does not allow.
    async fn read(&self) -> Done<(Value, bool)> {
        let wrong = |error: &HermesError, text: String| {
            HermesError::new("builtins:RuntimeError", text).because(error)
        };
        let text = os_at(read_text(&self.paths.jobs), &self.paths.jobs).map_err(|error| {
            tracing::error!("IOError reading jobs.json: {}", error.text());
            wrong(
                &error,
                format!("Failed to read cron database: {}", error.text()),
            )
        })?;
        match parse(&self.near, &text).await? {
            Ok(read) => Ok(read),
            Err(error) => {
                tracing::error!("Failed to auto-repair jobs.json: {}", error.text());
                let text = format!("Cron database corrupted and unrepairable: {}", error.text());
                Err(wrong(&error, text))
            }
        }
    }

    /// `_peek_jobs_unlocked()`: the jobs in the file without a repair, or `None` for a broken file.
    pub async fn peek(&self) -> Done<Option<Vec<Value>>> {
        if !self.paths.jobs.exists() {
            return Ok(Some(Vec::new()));
        }
        let Ok(text) = read_text(&self.paths.jobs) else {
            return Ok(None);
        };
        Ok(match parse(&self.near, &text).await? {
            Ok((Value::Array(jobs), _)) => Some(jobs),
            Ok((Value::Object(mut data), _)) => match data.shift_remove("jobs") {
                None => Some(Vec::new()),
                Some(Value::Array(jobs)) => Some(jobs),
                Some(_) => None,
            },
            _ => None,
        })
    }

    /// `_record_load_stamp(stamp)`.
    async fn remember(&self, stamp: Option<Stamp>) -> Done<()> {
        if self.depth().await? == 0 {
            return Ok(());
        }
        let stamp = stamp.map(|items| Tuple { items });
        self.state().set("load_stamp", stamp).await
    }

    /// Jobs in the file that the caller does not know and did not remove.
    async fn unknown_jobs(&self, jobs: &[Job], removed: &[String]) -> Done<Vec<Job>> {
        let known: Option<Tuple<Stamp>> = self.state().known_field("load_stamp").await?;
        if known.is_some_and(|known| Some(known.items) == stamp_of(&self.paths.jobs)) {
            return Ok(Vec::new());
        }
        let Some(in_file) = self.peek().await? else {
            return Err(HermesError::new(
                "builtins:RuntimeError",
                format!(
                    "Cron database corrupted; refusing to overwrite {}",
                    self.paths.jobs.display()
                ),
            ));
        };
        let id = |job: &Job| {
            Some(get(job, "id"))
                .filter(|id| python::is_true(id))
                .map(python::str_of)
        };
        let mut seen: BTreeSet<String> = jobs.iter().filter_map(id).collect();
        seen.extend(removed.iter().filter(|id| !id.is_empty()).cloned());
        let mut unknown = Vec::new();
        for job in in_file {
            if let Value::Object(job) = job
                && let Some(id) = id(&job)
                && seen.insert(id)
            {
                unknown.push(job);
            }
        }
        Ok(unknown)
    }

    /// `_merge_unexpected_disk_jobs(jobs)`: a job that another program made at the same time stays.
    async fn merge(&self, jobs: &mut Vec<Job>, removed: &[String]) -> Done<()> {
        let unknown = self.unknown_jobs(jobs, removed).await?;
        if !unknown.is_empty() {
            let ids: Vec<Value> = unknown.iter().map(|job| get(job, "id").clone()).collect();
            let ids = python::repr(&Value::Array(ids));
            tracing::warn!(
                "Preserved {} cron job(s) present on disk but missing from the in-memory save payload (concurrent \
                 create under degraded lock or stale writer) (#80624): {ids}",
                unknown.len()
            );
            jobs.extend(unknown);
        }
        Ok(())
    }

    /// `save_jobs(jobs, removed_ids=removed, replace=replace)`.
    pub async fn save(&self, jobs: &[Job], removed: &[String], replace: bool) -> Done<()> {
        self.locked(async move {
            if !removed.is_empty() {
                let in_file = self.peek().await?.map(|jobs| Plain(Value::Array(jobs)));
                self.near
                    .function::<Value>(
                        "cron.job_definition:retire_paused_drafts",
                        (in_file, json!({"$set": removed})),
                    )
                    .await?;
            }
            self.save_locked(jobs, removed, replace).await
        })
        .await
    }

    /// `_save_jobs_unlocked`: the caller has the lock.
    pub async fn save_locked(&self, jobs: &[Job], removed: &[String], replace: bool) -> Done<()> {
        let jobs = &mut jobs.to_vec();
        let file = &self.paths.jobs;
        self.make_folders().await?;
        // The owner before the change: root can write here for a gateway with another user.
        let before = fs::metadata(file)
            .or_else(|_| fs::metadata(&self.paths.folder))
            .ok();
        for attempt in 0..=MERGE_ATTEMPTS {
            if !replace {
                self.merge(jobs, removed).await?;
            }
            let updated = clock::now(&self.near).await?.iso();
            let staged = os_at(stage(file, jobs, &updated), file)?;
            // Another program can write while this one makes its file.
            if !replace
                && attempt < MERGE_ATTEMPTS
                && !self.unknown_jobs(jobs, removed).await?.is_empty()
            {
                continue;
            }
            let target = files::resolve(file);
            os_at(
                staged.persist(&target).map_err(|error| error.error),
                &target,
            )?;
            if let Some(folder) = target.parent() {
                // Not each file system can do this.
                File::open(folder).and_then(|folder| folder.sync_all()).ok();
            }
            secure(&self.near, file, false).await?;
            if let Some(before) = before {
                keep_owner(file, &before);
            }
            // Not the new stamp: a part outside of this one can still have the old jobs.
            self.remember(None).await?;
            return health::note_writable(&self.near, &self.paths.folder).await;
        }
        Ok(())
    }

    /// `_write_marker(name, text)`: a small file for `hermes cron status`. A failure stops nothing.
    pub async fn write_marker(&self, name: &str, text: &str) -> Done<()> {
        let written = async {
            self.make_folders().await?;
            let path = self.paths.folder.join(name);
            os(files::replace_private_file(&path, |file| {
                file.write_all(text.as_bytes())
            }))
        };
        except(written.await).map(drop)
    }

    /// The path of the output of a job. An id with a `/` could lead out of the folder.
    pub fn output_of(&self, id: &Value) -> Done<PathBuf> {
        let text = match id {
            id if !python::is_true(id) => String::new(),
            id => python::strip(&python::str_of(id)).to_owned(),
        };
        if text.is_empty() || text == "." || text == ".." || text.contains(['/', '\\']) {
            return Err(super::value_error(format!(
                "Invalid cron job id for output path: {}",
                python::repr(id)
            )));
        }
        Ok(self.paths.output.join(text))
    }
}

/// The place of the first job with this id.
pub fn place_of(jobs: &[Job], id: &Value) -> Option<usize> {
    jobs.iter().position(|job| get(job, "id") == id)
}

/// What the file has, in the form of a list.
struct Found {
    jobs: Vec<Job>,
    /// Entries that are no jobs.
    others: Vec<Value>,
    notes: Vec<String>,
    repair: Option<&'static str>,
    /// Whether `peek` cannot read this form.
    is_unmergeable: bool,
}

impl Found {
    fn of(data: Value) -> Done<Self> {
        let mut found = Self {
            jobs: Vec::new(),
            others: Vec::new(),
            notes: Vec::new(),
            repair: None,
            is_unmergeable: false,
        };
        let entries = match data {
            Value::Array(jobs) => {
                found.repair = Some("bare list wrapped as dict");
                jobs
            }
            Value::Object(mut data) => match data.shift_remove("jobs") {
                None => Vec::new(),
                Some(Value::Array(jobs)) => jobs,
                Some(Value::Object(jobs)) => {
                    found.is_unmergeable = true;
                    found.repair = Some("id-keyed jobs map flattened to list");
                    found.flatten(jobs)
                }
                Some(other) => {
                    found.notes.push(format!(
                        "Replacing invalid jobs.json 'jobs' field ({}) with an empty list",
                        python::class_name(&other)
                    ));
                    found.repair = Some("invalid jobs field replaced with list");
                    found.is_unmergeable = true;
                    Vec::new()
                }
            },
            other => {
                return Err(HermesError::new(
                    "builtins:RuntimeError",
                    format!(
                        "Cron database corrupted: expected {{'jobs': [...]}}, got {}",
                        python::class_name(&other)
                    ),
                ));
            }
        };
        for entry in entries {
            match entry {
                Value::Object(job) => found.jobs.push(job),
                other => found.others.push(other),
            }
        }
        Ok(found)
    }

    /// A map from the id to the job, as some tools write it.
    fn flatten(&mut self, jobs: Map<String, Value>) -> Vec<Value> {
        let (jobs, others): (Vec<_>, Vec<_>) =
            jobs.into_iter().partition(|(_, job)| job.is_object());
        if !others.is_empty() {
            let names: Vec<String> = others
                .iter()
                .map(|(name, _)| python::quoted(name))
                .collect();
            self.notes.push(format!(
                "Skipping {} non-dict entr{} in id-keyed jobs map: {}",
                others.len(),
                if others.len() == 1 { "y" } else { "ies" },
                names.join(", ")
            ));
        }
        let with_id = |(name, job): (String, Value)| {
            let Value::Object(mut job) = job else {
                return job;
            };
            if !python::is_true(get(&job, "id")) {
                job.insert("id".to_owned(), name.into());
            }
            Value::Object(job)
        };
        jobs.into_iter().map(with_id).collect()
    }

    /// Leaves out what is no job, and repairs the count of the runs.
    fn clean(&mut self) {
        if !self.others.is_empty() {
            let kinds: BTreeSet<&str> = self.others.iter().map(python::class_name).collect();
            let kinds: Vec<&str> = kinds.into_iter().collect();
            self.notes.push(format!(
                "Skipping {} non-object entr{} in jobs.json (types: {})",
                self.others.len(),
                if self.others.len() == 1 { "y" } else { "ies" },
                kinds.join(", ")
            ));
            self.repair.get_or_insert("non-object entries dropped");
        }
        for job in &mut self.jobs {
            let Some(completed) = job
                .get_mut("repeat")
                .and_then(|repeat| repeat.get_mut("completed"))
            else {
                continue;
            };
            if completed.is_u64() {
                continue;
            }
            *completed = python::whole_number(completed).unwrap_or(0).max(0).into();
            self.repair
                .get_or_insert("invalid repeat.completed normalized");
        }
    }
}

/// `json.loads(text)`, and again with control characters in the texts. The inner error is the one of Python.
async fn parse(near: &Live<'_>, text: &str) -> Done<Done<(Value, bool)>> {
    match python::parse(text) {
        Ok(value) => return Ok(Ok((value, false))),
        Err(NoValue::OnlyPython) => return Err(for_python()),
        Err(NoValue::Broken) => {}
    }
    match python::parse(&escape_controls(text)) {
        Ok(value) => Ok(Ok((value, true))),
        Err(NoValue::OnlyPython) => Err(for_python()),
        Err(NoValue::Broken) => {
            let read = near.other("json:loads");
            let read = read.call_named::<Value>("", [text], json!({"strict": false}));
            Ok(except(read.await)?.map(|value| (value, true)))
        }
    }
}

/// Writes the control characters in the texts of a JSON file as `\u0001`.
fn escape_controls(text: &str) -> String {
    let mut new = String::with_capacity(text.len());
    let (mut is_text, mut is_escaped) = (false, false);
    for letter in text.chars() {
        if is_text && letter < ' ' {
            new.push_str(&format!("\\u{:04x}", u32::from(letter)));
            is_escaped = false;
            continue;
        }
        if letter == '"' && !is_escaped {
            is_text = !is_text;
        }
        is_escaped = is_text && letter == '\\' && !is_escaped;
        new.push(letter);
    }
    new
}

fn stamp_of(file: &Path) -> Option<Stamp> {
    let file = fs::metadata(file).ok()?;
    let nanos = file
        .mtime()
        .checked_mul(1_000_000_000)?
        .checked_add(file.mtime_nsec())?;
    Some((nanos, file.size(), file.ino()))
}

/// Opens the file of a lock, as `open(path, "a+")` does.
pub fn open_lock(path: &Path) -> Done<File> {
    os_at(
        OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .open(path),
        path,
    )
}

pub fn try_lock(file: &File) -> bool {
    flock(file, FlockOperation::NonBlockingLockExclusive).is_ok()
}

/// Writes the jobs to a file beside the real one.
fn stage(file: &Path, jobs: &[Job], updated: &str) -> io::Result<TempPath> {
    let target = files::resolve(file);
    let folder = target.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut staged = tempfile::Builder::new()
        .prefix(".jobs_")
        .suffix(".tmp")
        .tempfile_in(folder)?;
    python::write_pretty_json(&mut staged, &json!({"jobs": jobs, "updated_at": updated}))?;
    staged.flush()?;
    staged.as_file().sync_all()?;
    Ok(staged.into_temp_path())
}

/// `_preserve_file_ownership(file, before)`: root gives the file back to the user of the gateway.
fn keep_owner(file: &Path, before: &fs::Metadata) {
    let (user, group) = (rustix::process::geteuid(), rustix::process::getegid());
    let (uid, gid) = (before.uid(), before.gid());
    if !user.is_root() || (uid, gid) == (user.as_raw(), group.as_raw()) {
        return;
    }
    if let Err(error) = chown(file, Some(uid), Some(gid)) {
        tracing::warn!(
            "Could not restore ownership of {} to uid={uid} gid={gid} after rewrite: {} — if the gateway runs as a \
             different user, its cron ticker may now be locked out (see issue #68483).",
            file.display(),
            HermesError::os(&error).text()
        );
    }
}

/// The names that a Python collection of ids has.
pub async fn ids(near: &Live<'_>, collection: Value) -> Done<Vec<String>> {
    let mut ids = Vec::new();
    for id in things(near, collection).await? {
        ids.push(python::str_of(&id.field::<Value>("").await?));
    }
    Ok(ids)
}

/// An object that must be there, by its name.
pub async fn made<'a>(near: &Live<'a>, name: &str) -> Done<Live<'a>> {
    must(near.made_by(name, ()).await?)
}
