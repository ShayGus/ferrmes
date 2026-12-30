//! A route may bind to a different profile. Only the job lookup follows
//! that binding: the subscriptions file always belongs to the launch home.

use super::super::pattern;
use crate::{
    python::{str_repr, strip},
    web_client::json::parse,
};
use serde_json::Value;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    sync::LazyLock,
};

#[must_use]
pub fn default_channel_home(mut user: PathBuf) -> PathBuf {
    let mut name = std::ffi::OsString::from(".hermes");
    name.push(env::var_os("HERMES_DATA_DIR_SUFFIX").unwrap_or_default());
    user.push(name);
    user
}

#[must_use]
pub fn profile_layout(home: PathBuf) -> PathBuf {
    use std::path::Component;
    if !home.components().any(|c| c == Component::ParentDir) {
        return home;
    }
    let mut path = if home.is_absolute() {
        PathBuf::new()
    } else {
        env::current_dir().unwrap_or_default()
    };
    for part in home.components() {
        if part == Component::ParentDir {
            if path.is_symlink()
                && let Ok(target) = path.canonicalize()
            {
                path = target;
            }
            path.pop();
        } else {
            path.push(part);
        }
    }
    path
}

pub(in crate::webhooks) fn profiles(home: &Path) -> PathBuf {
    let home = profile_layout(home.to_owned());
    // A lexical child of the native home can be an alias for a standalone
    // installation. Compare real locations before choosing the profile set.
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
    if let Some(base) = env::home_dir().map(default_channel_home)
        && real(&home).starts_with(real(&base))
    {
        return base.join("profiles");
    }
    if let Some(parent) = home.parent().filter(|path| path.ends_with("profiles")) {
        return parent.to_owned();
    }
    home.join("profiles")
}

pub(super) fn valid_name(name: &str) -> bool {
    name.as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

/// Fold the explicit `--profile` flag as Hermes’ command-line scanner does.
///
/// # Errors
///
/// Returns Hermes' suggested spelling when the name has invalid characters,
/// starts with punctuation, is empty or exceeds 64 characters.
pub fn normalize_profile(input: &str) -> Result<String, String> {
    let mut name = String::new();
    let lower = strip(input).to_lowercase();
    for ch in lower.chars() {
        if ch == 'ı' {
            name.push(ch);
        } else {
            name.extend(ch.to_uppercase().flat_map(char::to_lowercase));
        }
    }
    validate_name(&name, input)?;
    Ok(name)
}

fn validate_name(name: &str, input: &str) -> Result<(), String> {
    if !valid_name(name) || name.len() > 64 {
        static INVALID: LazyLock<regex::Regex> = LazyLock::new(|| pattern("[^a-z0-9_-]+"));
        let lower = strip(input).to_lowercase();
        let suggestion = INVALID.replace_all(&lower, "-");
        let suggestion = suggestion.trim_matches(['-', '_']);
        let suggestion = if suggestion.is_empty() {
            "my-work"
        } else {
            &suggestion[..suggestion.len().min(64)]
        };
        return Err(format!(
            "{} is not a valid profile name. Use lowercase letters, numbers, '-' or '_', starting with a letter or number, up to 64 characters (for example: {suggestion}). Then run \x60hermes profile create {suggestion}\x60.",
            str_repr(input)
        ));
    }
    Ok(())
}

pub(super) fn select(home: &Path, input: &str) -> Result<String, String> {
    let name = checked_name(normalize(input)?)?;
    if name != "default" && !live(&profiles(home), &name) {
        return Err(format!("Profile '{name}' does not exist."));
    }
    Ok(name)
}

/// Locate a profile in the launch home or the original user's home.
///
/// # Errors
///
/// Returns a diagnostic for an invalid, reserved or missing profile.
/// Missing saved profiles include the command for switching back to default.
pub fn select_profile(
    root: &Path,
    input: &str,
    saved: bool,
    sudo: impl FnOnce() -> Option<PathBuf>,
) -> Result<PathBuf, String> {
    let name = checked_name(if saved {
        normalize(input)?
    } else {
        normalize_profile(input)?
    })?;
    if name == "default" {
        return Ok(root.to_owned());
    }
    let profiles = root.join("profiles");
    if live(&profiles, &name) {
        return Ok(profiles.join(name));
    }
    if let Some(other) = sudo().map(|root| root.join("profiles"))
        && live(&other, &name)
    {
        return Ok(other.join(name));
    }
    Err(if saved {
        format!(
            "Saved profile '{input}' no longer exists. Switch back with: hermes profile use default"
        )
    } else {
        format!("Profile '{name}' does not exist. Create it with: hermes profile create {name}")
    })
}

fn normalize(input: &str) -> Result<String, String> {
    if strip(input).is_empty() {
        return Err("profile name cannot be empty".into());
    }
    let name = strip(input).to_lowercase();
    validate_name(&name, &name)?;
    Ok(name)
}

fn checked_name(name: String) -> Result<String, String> {
    if matches!(name.as_str(), "hermes" | "test" | "tmp" | "root" | "sudo") {
        return Err(format!(
            "Profile name '{name}' is reserved — it collides with either the ferrmes installation itself or a common system binary.  Pick a different name."
        ));
    }
    Ok(name)
}

/// The names of the profiles in the folder `profiles` of a Hermes home, without the default one. A folder is a profile
/// only if it has one of its files.
///
/// # Errors
///
/// If nobody can list the folder. A missing one has no profiles.
pub fn live_profiles(profiles: &Path) -> io::Result<Vec<String>> {
    if !profiles.is_dir() {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(profiles)? {
        if let Ok(name) = entry?.file_name().into_string()
            && name != "default"
            && is_live_profile(profiles, &name)
        {
            names.push(name);
        }
    }
    names.sort_unstable();
    Ok(names)
}

/// Whether the folder `profiles` has a profile with this name that was not deleted.
#[must_use]
pub fn is_live_profile(profiles: &Path, name: &str) -> bool {
    is_profile_name(name) && live(profiles, name)
}

/// Whether a profile can have this name.
#[must_use]
pub fn is_profile_name(name: &str) -> bool {
    valid_name(name) && name.len() <= 64
}

fn live(profiles: &Path, name: &str) -> bool {
    let path = profiles.join(name);
    let markers = [
        "config.yaml",
        ".env",
        "SOUL.md",
        "profile.yaml",
        "auth.json",
        "state.db",
    ];
    path.is_dir()
        && !profiles.join(".deleted").join(name).exists()
        && markers.iter().any(|key| {
            let marker = path.join(key);
            marker.is_file() || marker.is_symlink()
        })
}

fn updated_at(home: &Path) -> String {
    let name = env::var("HERMES_TIMEZONE")
        .ok()
        .filter(|s| !strip(s).is_empty())
        .or_else(|| {
            super::config::settings(home)["timezone"]
                .as_str()
                .map(str::to_owned)
        });
    let now = chrono::Local::now().fixed_offset();
    let time = name
        .as_deref()
        .and_then(|s| jiff::tz::TimeZone::get(strip(s)).ok())
        .and_then(|tz| {
            chrono::FixedOffset::east_opt(tz.to_offset(jiff::Timestamp::now()).seconds())
        })
        .map_or(now, |offset| now.with_timezone(&offset));
    time.to_rfc3339_opts(chrono::SecondsFormat::Micros, false)
}

fn publish_repair(home: &Path, path: &Path, jobs: &[Value], original: &str) -> io::Result<()> {
    let mut jobs = jobs.to_vec();
    let mut baseline = original.to_owned();
    for attempt in 0..=5 {
        let snapshot = serde_json::json!({"jobs":jobs,"updated_at":updated_at(home)});
        let staged = crate::atomic::publish_if(
            path,
            super::super::value::pretty(&snapshot, false).as_bytes(),
            true,
            || {
                let current = fs::read_to_string(path)?;
                if current == baseline {
                    return Ok(true);
                }
                baseline = current;
                Ok(false)
            },
        )?;
        if staged {
            return Ok(());
        }
        if attempt == 5 {
            break;
        }
        let mut data = parse(baseline.trim_start_matches('\u{feff}')).map_err(io::Error::other)?;
        let incoming = match &mut data {
            Value::Array(_) => data,
            Value::Object(obj) => obj
                .shift_remove("jobs")
                .unwrap_or_else(|| Value::Array(Vec::new())),
            _ => Value::Null,
        };
        let Value::Array(items) = incoming else {
            return Err(io::Error::other(
                "Cron database corrupted; refusing to overwrite jobs.json",
            ));
        };
        let mut seen: std::collections::HashSet<_> = jobs
            .iter()
            .map(|j| super::super::value::text(&j["id"]))
            .collect();
        let mut recovered = Vec::new();
        for job in items {
            let id = &job["id"];
            if crate::python::truth(id) && seen.insert(super::super::value::text(id)) {
                recovered.push(id.clone());
                jobs.push(job);
            }
        }
        if !recovered.is_empty() {
            tracing::warn!(target:"cron.jobs","Preserved {} cron job(s) present on disk but missing from the in-memory save payload (concurrent create under degraded lock or stale writer) (#80624): {}",recovered.len(),super::super::value::repr(&serde_json::Value::Array(recovered)));
        }
    }
    Err(io::Error::other("concurrent modification"))
}

fn cron_directory(home: &Path) -> Result<PathBuf, String> {
    let directory = home.join("cron");
    let output = directory.join("output");
    for dir in [&directory, &output] {
        ferrmes_storage::make_profile_dir(dir, Some(home)).map_err(|e| e.to_string())?;
    }
    if crate::atomic::managed(home, std::env::var("HERMES_MANAGED").ok()).is_none() {
        use std::os::unix::fs::{PermissionsExt as _, chown};
        let mode = std::env::var("HERMES_HOME_MODE").unwrap_or_default();
        let mode = mode.trim();
        let chmod = !mode.is_empty()
            || !([
                "HERMES_CONTAINER",
                "HERMES_SKIP_CHMOD",
                "KUBERNETES_SERVICE_HOST",
            ]
            .iter()
            .any(|key| std::env::var_os(key).is_some_and(|v| !v.is_empty()))
                || crate::atomic::container());
        let id = |key| {
            std::env::var(key)
                .ok()
                .and_then(|s| s.trim().parse::<u32>().ok())
        };
        let (uid, gid) = (id("HERMES_UID"), id("HERMES_GID"));
        // As in Hermes, directory creation is required and later mode or owner changes are best effort.
        for dir in [&directory, &output] {
            if chmod {
                drop(fs::set_permissions(
                    dir,
                    fs::Permissions::from_mode(u32::from_str_radix(mode, 8).unwrap_or(0o700)),
                ));
            }
            if uid.is_some() || gid.is_some() {
                drop(chown(dir, uid, gid));
            }
        }
    }
    Ok(directory)
}

struct CronJobs {
    jobs: Vec<Value>,
    repair: Option<&'static str>,
    notes: Vec<String>,
}

fn escape_controls(input: &str) -> Result<String, String> {
    use std::fmt::Write as _;
    let mut quoted = false;
    let mut escaped = false;
    let mut clean = String::new();
    for ch in input.chars() {
        if quoted && ch < ' ' {
            write!(clean, "\\u{:04x}", u32::from(ch)).map_err(|e| e.to_string())?;
        } else {
            clean.push(ch);
        }
        if !escaped && ch == '"' {
            quoted = !quoted;
        }
        escaped = !escaped && ch == '\\';
    }
    Ok(clean)
}

fn parse_jobs(raw: &str) -> Result<CronJobs, String> {
    let input = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut repair = None;
    let mut notes = Vec::new();
    let data = parse(input)
        .or_else(|err| {
            if !input.chars().any(char::is_control) {
                return Err(err);
            }
            repair = Some("had invalid control characters");
            parse(&escape_controls(input)?)
        })
        .map_err(|err| format!("Cron database corrupted and unrepairable: {err}"))?;
    let mut jobs = match data {
        Value::Object(mut obj) => match obj.shift_remove("jobs") {
            None => vec![],
            Some(Value::Array(items)) => items,
            Some(Value::Object(entries)) => {
                repair = Some("id-keyed jobs map flattened to list");
                let skipped: Vec<_> = entries
                    .iter()
                    .filter(|(_, v)| !v.is_object())
                    .map(|(k, _)| str_repr(k))
                    .collect();
                let n = skipped.len();
                if n > 0 {
                    notes.push(format!(
                        "Skipping {n} non-dict entr{} in id-keyed jobs map: {}",
                        if n == 1 { "y" } else { "ies" },
                        skipped.join(", ")
                    ));
                }
                entries
                    .into_iter()
                    .filter_map(|(id, mut job)| {
                        if !job.is_object() {
                            return None;
                        }
                        if !crate::python::truth(&job["id"]) {
                            job["id"] = Value::String(id);
                        }
                        Some(job)
                    })
                    .collect()
            }
            Some(other) => {
                notes.push(format!(
                    "Replacing invalid jobs.json 'jobs' field ({}) with an empty list",
                    crate::python::json_type(&other)
                ));
                repair = Some("invalid jobs field replaced with list");
                vec![]
            }
        },
        Value::Array(items) => {
            repair = Some("bare list wrapped as dict");
            items
        }
        other => {
            return Err(format!(
                "Cron database corrupted: expected {{'jobs': [...]}}, got {}",
                crate::python::json_type(&other)
            ));
        }
    };
    let mut junk: Vec<_> = jobs
        .iter()
        .filter(|j| !j.is_object())
        .map(crate::python::json_type)
        .collect();
    let n = junk.len();
    if n > 0 {
        junk.sort_unstable();
        junk.dedup();
        notes.push(format!(
            "Skipping {n} non-object entr{} in jobs.json (types: {})",
            if n == 1 { "y" } else { "ies" },
            junk.join(", ")
        ));
        jobs.retain(Value::is_object);
        repair.get_or_insert("non-object entries dropped");
    }
    for job in &mut jobs {
        if let Some(done) = job.get_mut("repeat").and_then(|r| r.get_mut("completed"))
            && !done.is_u64()
        {
            *done = Value::from(super::super::value::integer(done).unwrap_or(0).max(0));
            repair.get_or_insert("invalid repeat.completed normalized");
        }
    }
    Ok(CronJobs {
        jobs,
        repair,
        notes,
    })
}

fn repair_lock(directory: &Path) -> Option<fs::File> {
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(directory.join(".jobs.lock"))
        .and_then(|file| {
            let start = std::time::Instant::now();
            loop {
                match file.try_lock() {
                    Ok(()) => return Ok(file),
                    Err(fs::TryLockError::WouldBlock) if start.elapsed().as_secs() < 30 => {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    Err(e) => return Err(e.into()),
                }
            }
        })
        .inspect_err(|err| {
            tracing::warn!("Could not lock jobs.json, proceeding with in-process lock only: {err}");
        })
        .ok()
}

fn jobs(home: &Path, launch: &Path) -> Result<Value, String> {
    static REPAIR: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let directory = cron_directory(home)?;
    let path = directory.join("jobs.json");
    let mut guard = None;
    let mut _lock = None;
    loop {
        let raw = match fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Value::Array(Vec::new())),
            Err(e) => return Err(format!("Failed to read cron database: {e}")),
        };
        let CronJobs {
            jobs,
            repair,
            notes,
        } = parse_jobs(&raw)?;
        if let Some(reason) = repair {
            if guard.is_none() {
                guard = Some(
                    REPAIR
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner),
                );
                _lock = repair_lock(&directory);
                // Re-read under the process lock, even if the file lock was unavailable.
                continue;
            }
            for note in notes {
                tracing::warn!(target:"cron.jobs","{note}");
            }
            match publish_repair(launch, &path, &jobs, &raw) {
                Ok(()) => {
                    if let Ok(target) = path.canonicalize()
                        && let Some(parent) = target.parent()
                    {
                        drop(fs::File::open(parent).and_then(|dir| dir.sync_all()));
                    }
                    tracing::warn!(target:"cron.jobs","Auto-repaired jobs.json ({reason})");
                }
                Err(err) => {
                    tracing::warn!(target:"cron.jobs","jobs.json repair ({reason}) not persisted: {err}");
                }
            }
        }
        return Ok(Value::Array(jobs));
    }
}

pub(super) fn job_id(home: &Path, profile: &str, reference: &str) -> Result<String, String> {
    // A retained binding from the file also has to be a valid path component.
    let profile = normalize(profile)?;
    let data = if profile == "default" {
        jobs(home, home)?
    } else {
        jobs(&profiles(home).join(profile), home)?
    };
    let mut matches = vec![];
    let query = reference.to_lowercase();
    for job in data.as_array().into_iter().flatten() {
        let id = job.get("id").ok_or("KeyError: 'id'")?;
        if id == reference {
            return Ok(reference.to_owned());
        }
        if job["name"]
            .as_str()
            .is_some_and(|name| name.to_lowercase() == query)
        {
            matches.push(if id.is_null() {
                "unknown".to_owned()
            } else {
                crate::python::json_str(id)
            });
        }
    }
    match matches.as_slice() {
        [] => Err(format!(
            "no cron job matches '{reference}'. List jobs with: hermes cron list"
        )),
        [id] => Ok(id.clone()),
        _ => Err(format!(
            "Job name '{reference}' is ambiguous — matches {} jobs: {}. Use the job ID instead.",
            matches.len(),
            matches.join(", ")
        )),
    }
}

#[test]
fn hermes_name_lookup_counts_numeric_ids_and_prefers_exact_ids() {
    let home = tempfile::tempdir().unwrap();
    fs::create_dir(home.path().join("cron")).unwrap();
    fs::write(home.path().join("cron/jobs.json"),r#"{"jobs":[{"id":7,"name":"daily"},{"id":"other","name":"Daily"},{"id":42,"name":"weekly"},{"id":"weekly","name":"special"}]}"#).unwrap();
    let lookup = |name| job_id(home.path(), "default", name);
    assert!(lookup("daily").unwrap_err().contains("7, other"));
    assert_eq!(lookup("WEEKLY").unwrap(), "42");
    assert_eq!(lookup("weekly").unwrap(), "weekly");
    assert!(lookup("7").is_err());
    let path = home.path().join("cron/jobs.json");
    fs::write(&path, r#"{"jobs":[{"id":null,"name":"daily"}]}"#).unwrap();
    assert_eq!(lookup("daily").unwrap(), "unknown");
    super::WebhookSubscription {
        name: "test".into(),
        cron_job: "daily".into(),
        ..Default::default()
    }
    .save(home.path(), &|_| false)
    .unwrap();
    assert_eq!(
        super::store::object(&home.path().join(super::FILE))["test"]["cron_job"],
        "unknown"
    );
    fs::write(
        &path,
        r#"{"jobs":[{"id":null,"name":"daily"},{"id":3,"name":"Daily"}]}"#,
    )
    .unwrap();
    assert!(lookup("daily").unwrap_err().contains("unknown, 3"));
    fs::write(
        &path,
        r#"{"jobs":[{"id":"first"},{"name":"daily"},{"id":"daily"}]}"#,
    )
    .unwrap();
    assert_eq!(lookup("first").unwrap(), "first");
    assert_eq!(lookup("daily").unwrap_err(), "KeyError: 'id'");
}

#[test]
fn hermes_repair_publishes_to_shared_cron_database() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("cron");
    fs::create_dir(&dir).unwrap();
    let path = dir.join("jobs.json");
    let shared = home.path().join("shared");
    fs::write(&shared, r#"[{"id":"one"},{"id":"two"}]"#).unwrap();
    std::os::unix::fs::symlink("../shared", &path).unwrap();
    jobs(home.path(), home.path()).unwrap();
    assert!(path.is_symlink());
    let saved: Value = serde_json::from_slice(&fs::read(shared).unwrap()).unwrap();
    assert_eq!(
        saved["jobs"],
        serde_json::json!([{"id":"one"},{"id":"two"}])
    );
}

#[test]
fn hermes_missing_jobs_creates_output_under_selected_home() {
    let root = tempfile::tempdir().unwrap();
    for home in [root.path().to_owned(), root.path().join("profiles/test")] {
        fs::create_dir_all(&home).unwrap();
        assert_eq!(jobs(&home, &home).unwrap(), serde_json::json!([]));
        assert!(home.join("cron/output").is_dir());
    }
}

#[test]
fn hermes_cron_repair_preserves_a_concurrent_create() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("jobs.json");
    let original = r#"[{"id":"old"}]"#;
    let pending: Vec<Value> = serde_json::from_str(original).unwrap();
    fs::write(&path, r#"{"jobs":[{"id":"old"},{"id":"created"}]}"#).unwrap();
    publish_repair(home.path(), &path, &pending, original).unwrap();
    assert_eq!(pending, [serde_json::json!({"id":"old"})]);
    let saved: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(
        saved["jobs"],
        serde_json::json!([{"id":"old"},{"id":"created"}])
    );
}

#[test]
fn hermes_cron_repair_uses_profile_timezone_and_logs_skipped_entries() {
    let home = tempfile::tempdir().unwrap();
    let launch = tempfile::tempdir().unwrap();
    fs::write(launch.path().join("config.yaml"), "timezone: Asia/Tokyo").unwrap();
    fs::write(home.path().join("config.yaml"), "timezone: UTC").unwrap();
    fs::create_dir(home.path().join("cron")).unwrap();
    let path = home.path().join("cron/jobs.json");
    fs::write(&path, r#"{"jobs":{"ok":{},"junk":1}}"#).unwrap();
    crate::testing::Log::start();
    jobs(home.path(), launch.path()).unwrap();
    let saved: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    if env::var("HERMES_TIMEZONE").is_err() {
        assert!(saved["updated_at"].as_str().unwrap().ends_with("+09:00"));
    }
    let logs = crate::testing::Log::lines();
    assert!(
        logs.iter()
            .any(|l| l.ends_with("Skipping 1 non-dict entry in id-keyed jobs map: 'junk'"))
    );
    assert!(
        logs.iter()
            .any(|l| l.ends_with("Auto-repaired jobs.json (id-keyed jobs map flattened to list)"))
    );
}

#[test]
fn hermes_sudo_profile_requires_a_live_marker() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("profiles/work");
    fs::create_dir_all(&dir).unwrap();
    let select = || {
        select_profile(&root.path().join("other"), "work", false, || {
            Some(root.path().to_owned())
        })
    };
    assert!(select().is_err());
    fs::write(dir.join(".env"), "").unwrap();
    assert_eq!(select().unwrap(), dir);
}

#[test]
fn hermes_only_folds_the_explicit_profile_flag() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("profiles/strasse");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(".env"), "").unwrap();
    let select_home = |saved| select_profile(root.path(), "straße", saved, || None);
    assert_eq!(select_home(false).unwrap(), dir);
    let recorded: Value = crate::testing::read_json("webhook_cli.json");
    let expected = &recorded["route_lowercase"]["answer"]["stdout"];
    for error in [
        select_home(true).unwrap_err(),
        select(root.path(), "straße").unwrap_err(),
        job_id(root.path(), "straße", "daily").unwrap_err(),
    ] {
        assert_eq!(format!("Error: {error}\n"), expected.as_str().unwrap());
    }
}
