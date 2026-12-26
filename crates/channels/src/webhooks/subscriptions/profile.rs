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

fn profiles(home: &Path) -> PathBuf {
    // A lexical child of the native home can be an alias for a standalone
    // installation. Compare real locations before choosing the profile set.
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
    if let Some(base) = env::home_dir().map(|user| user.join(".hermes"))
        && real(home).starts_with(real(&base))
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

fn normalize(input: &str) -> Result<String, String> {
    let name = strip(input).to_lowercase();
    if name.is_empty() {
        return Err("profile name cannot be empty".into());
    }
    if !valid_name(&name) || name.len() > 64 {
        static INVALID: LazyLock<regex::Regex> = LazyLock::new(|| pattern("[^a-z0-9_-]+"));
        let suggestion = INVALID.replace_all(&name, "-");
        let suggestion = suggestion.trim_matches(['-', '_']);
        let suggestion = if suggestion.is_empty() {
            "my-work"
        } else {
            &suggestion[..suggestion.len().min(64)]
        };
        return Err(format!(
            "{} is not a valid profile name. Use lowercase letters, numbers, '-' or '_', starting with a letter or number, up to 64 characters (for example: {suggestion}). Then run \x60hermes profile create {suggestion}\x60.",
            str_repr(&name)
        ));
    }
    Ok(name)
}

pub(super) fn select(home: &Path, input: &str) -> Result<String, String> {
    let name = normalize(input)?;
    if name == "default" {
        return Ok(name);
    }
    if matches!(name.as_str(), "hermes" | "test" | "tmp" | "root" | "sudo") {
        return Err(format!(
            "Profile name '{name}' is reserved — it collides with either the Hermes installation itself or a common system binary.  Pick a different name."
        ));
    }
    let profiles = profiles(home);
    let path = profiles.join(&name);
    let markers = [
        "config.yaml",
        ".env",
        "SOUL.md",
        "profile.yaml",
        "auth.json",
        "state.db",
    ];
    if !path.is_dir()
        || profiles.join(".deleted").join(&name).exists()
        || !markers.iter().any(|key| {
            let marker = path.join(key);
            marker.is_file() || marker.is_symlink()
        })
    {
        return Err(format!("Profile '{name}' does not exist."));
    }
    Ok(name)
}

fn jobs(home: &Path) -> Result<Value, String> {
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
        for dir in [&directory, &output] {
            if chmod {
                let _ = fs::set_permissions(
                    dir,
                    fs::Permissions::from_mode(u32::from_str_radix(mode, 8).unwrap_or(0o700)),
                );
            }
            if uid.is_some() || gid.is_some() {
                let _ = chown(dir, uid, gid);
            }
        }
    }
    let path = directory.join("jobs.json");
    static REPAIR: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let mut guard = None;
    let mut _lock = None;
    loop {
        let raw = match fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Value::Array(Vec::new())),
            Err(e) => return Err(format!("Failed to read cron database: {e}")),
        };
        let input = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
        let mut repair = false;
        let data = parse(input)
            .or_else(|err| {
                if !input.chars().any(char::is_control) {
                    return Err(err);
                }
                let mut quoted = false;
                let mut escaped = false;
                let mut clean = String::new();
                for ch in input.chars() {
                    if quoted && ch < ' ' {
                        clean.push_str(&format!("\\u{:04x}", u32::from(ch)));
                    } else {
                        clean.push(ch);
                    }
                    if !escaped && ch == '"' {
                        quoted = !quoted;
                    }
                    escaped = !escaped && ch == '\\';
                }
                repair = true;
                parse(&clean)
            })
            .map_err(|err| format!("Cron database corrupted and unrepairable: {err}"))?;
        let mut jobs = match data {
            Value::Object(mut obj) => match obj.shift_remove("jobs") {
                None => vec![],
                Some(Value::Array(items)) => items,
                Some(Value::Object(entries)) => {
                    repair = true;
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
                _ => {
                    repair = true;
                    vec![]
                }
            },
            Value::Array(items) => {
                repair = true;
                items
            }
            other => {
                return Err(format!(
                    "Cron database corrupted: expected {{'jobs': [...]}}, got {}",
                    crate::python::json_type(&other)
                ));
            }
        };
        jobs.retain(|job| {
            repair |= !job.is_object();
            job.is_object()
        });
        for job in &mut jobs {
            if let Some(done) = job.get_mut("repeat").and_then(|r| r.get_mut("completed"))
                && !done.is_u64()
            {
                *done = Value::from(super::super::value::integer(done).unwrap_or(0).max(0));
                repair = true;
            }
        }
        if repair {
            if guard.is_none() {
                guard = Some(
                    REPAIR
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner),
                );
                _lock = fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(directory.join(".jobs.lock"))
                    .and_then(|file| {
                        let start = std::time::Instant::now();
                        loop {
                            match file.try_lock() {
                                Ok(()) => return Ok(file),
                                Err(fs::TryLockError::WouldBlock)
                                    if start.elapsed().as_secs() < 30 =>
                                {
                                    std::thread::sleep(std::time::Duration::from_millis(100))
                                }
                                Err(e) => return Err(e.into()),
                            }
                        }
                    })
                    .inspect_err(|err| {
                        tracing::warn!(
                            "Could not lock jobs.json, proceeding with in-process lock only: {err}"
                        )
                    })
                    .ok();
                continue;
            } else {
                match fs::read_to_string(&path) {
                    Ok(current) if current != raw => continue,
                    Err(err) => return Err(format!("Failed to read cron database: {err}")),
                    _ => (),
                }
                tracing::warn!("Repairing malformed jobs.json");
                let snapshot = serde_json::json!({"jobs":jobs,"updated_at":chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Micros,false)});
                if let Err(err) = super::super::receipts::publish(
                    &path,
                    &super::super::value::pretty(&snapshot, false),
                ) {
                    tracing::warn!("jobs.json repair not persisted: {err}");
                } else if let Ok(target) = path.canonicalize()
                    && let Some(parent) = target.parent()
                {
                    let _ = fs::File::open(parent).and_then(|dir| dir.sync_all());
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
        jobs(home)?
    } else {
        jobs(&profiles(home).join(profile))?
    };
    let mut matches = vec![];
    let query = reference.to_lowercase();
    for job in data.as_array().into_iter().flatten() {
        let Some(id) = job["id"].as_str() else {
            continue;
        };
        if id == reference {
            return Ok(id.to_owned());
        }
        if job["name"]
            .as_str()
            .is_some_and(|name| name.to_lowercase() == query)
        {
            matches.push(id);
        }
    }
    match matches.as_slice() {
        [] => Err(format!(
            "no cron job matches '{reference}'. List jobs with: hermes cron list"
        )),
        [id] => Ok((*id).to_owned()),
        _ => Err(format!(
            "Job name '{reference}' is ambiguous — matches {} jobs: {}. Use the job ID instead.",
            matches.len(),
            matches.join(", ")
        )),
    }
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
    jobs(home.path()).unwrap();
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
        assert_eq!(jobs(&home).unwrap(), serde_json::json!([]));
        assert!(home.join("cron/output").is_dir());
    }
}
