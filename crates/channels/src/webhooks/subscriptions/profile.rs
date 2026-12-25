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

// Read just the ID and name columns needed by subscribe. Recovery and
// rewrites of the cron database belong to the scheduler.
fn jobs(home: &Path) -> Result<Value, String> {
    let raw = match fs::read_to_string(home.join("cron/jobs.json")) {
        Ok(contents) => contents,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Value::Array(vec![])),
        Err(e) => return Err(format!("Failed to read cron database: {e}")),
    };
    let mut data = parse(raw.strip_prefix('\u{feff}').unwrap_or(&raw))
        .map_err(|error| format!("Cron database corrupted and unrepairable: {error}"))?;
    if let Some(map) = data.as_object_mut() {
        data = map.shift_remove("jobs").unwrap_or(Value::Null);
    }
    if let Value::Object(entries) = data {
        let mut jobs = vec![];
        for (id, mut job) in entries {
            if job.is_object() {
                if !crate::python::truth(&job["id"]) {
                    job["id"] = Value::String(id);
                }
                jobs.push(job);
            }
        }
        return Ok(Value::Array(jobs));
    }
    Ok(data)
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
