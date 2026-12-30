//! The rules in the folders below the work folder, against Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).
//!
//! `test-kit/subdirectory_hints_oracle.py` asked the real `SubdirectoryHintTracker` for the answers in
//! `hermes/subdirectory_hints.json`. It also explains the fields of a case. The cases follow the tests of Hermes, and need
//! the links and the permissions of a Unix system.
#![cfg(unix)]

use std::{
    error::Error,
    fs, io,
    os::unix::fs::{PermissionsExt as _, symlink},
    path::Path,
    sync::{Arc, Mutex, PoisonError},
};

use fancy_regex::{Captures, Regex};
use ferrmes_prompt::{ContextLoadOptions, SubdirectoryHints, credential_store_dirs};
use ferrmes_types::Json;
use pretty_assertions::assert_eq;
use serde_json::{Map, Value, json};
use tempfile::TempDir;
use tracing::Level;

type Outcome<T = ()> = Result<T, Box<dyn Error>>;

const FILE: &str = include_str!("hermes/subdirectory_hints.json");
const START: &str = "\n\n[Subdirectory context discovered: ";

fn text(value: &Value) -> Outcome<&str> {
    Ok(value.as_str().ok_or("no text")?)
}

fn list(value: &Value) -> Outcome<&Vec<Value>> {
    Ok(value.as_array().ok_or("no list")?)
}

fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

fn write(folder: &Path, files: &Map<String, Value>) -> Outcome {
    for (name, about) in files {
        let path = folder.join(name);
        fs::create_dir_all(path.parent().ok_or("no folder")?)?;
        if about.is_null() {
            fs::create_dir_all(&path)?;
        } else if let Some(text) = about.as_str() {
            fs::write(&path, text)?;
        } else if let Some(target) = about["link"].as_str() {
            symlink(target.replace("FOLDER", &folder.to_string_lossy()), &path)?;
        } else if let Some(bytes) = about["bytes"].as_str() {
            let bytes = bytes.split(' ').map(|byte| u8::from_str_radix(byte, 16));
            fs::write(&path, bytes.collect::<Result<Vec<_>, _>>()?)?;
        } else if let Some(text) = about["text"].as_str() {
            let times = usize::try_from(about["times"].as_u64().unwrap_or(1))?;
            let after = about["after"].as_str().unwrap_or_default();
            fs::write(&path, text.repeat(times) + after)?;
        }
        if let Some(mode) = about["mode"].as_str() {
            set_mode(&path, u32::from_str_radix(mode, 8)?)?;
        }
    }
    Ok(())
}

/// Lets the end of the test remove all folders.
fn open_folders(folder: &Path) -> io::Result<()> {
    set_mode(folder, 0o700)?;
    for file in fs::read_dir(folder)? {
        let file = file?;
        if file.file_type()?.is_dir() {
            open_folders(&file.path())?;
        }
    }
    Ok(())
}

/// The text without the name of the test folder, and with a short sign for a long run of one letter.
fn clean(folder: &Path, text: &str) -> Outcome<String> {
    let folder = folder.to_string_lossy();
    let text = text
        .replace(&*folder, "FOLDER")
        .replace(folder.trim_start_matches('/'), "FOLDER");
    let run = |run: &Captures<'_, str>| format!("<{} {}>", run[0].chars().count(), &run[1]);
    Ok(Regex::new(r"(.)\1{99,}")?
        .replace_all(&text, run)
        .into_owned())
}

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut log = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        log.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn play(folder: &Path, case: &Value) -> Outcome<Value> {
    for name in ["user", "home", "work"] {
        fs::create_dir(folder.join(name))?;
    }
    write(folder, case["files"].as_object().ok_or("no files")?)?;
    let home = folder.join("home");
    let options = ContextLoadOptions {
        user_home: Some(folder.join(case["user"].as_str().unwrap_or("user"))),
        hermes_credential_dirs: credential_store_dirs(&home, &home),
        ..ContextLoadOptions::default()
    };
    let work = folder.join(case["work"].as_str().unwrap_or("work"));
    let mut hints = SubdirectoryHints::new(&work, &options);
    let mut answers = Vec::new();
    for call in list(&case["calls"])? {
        if let Some(files) = call["files"].as_object() {
            write(folder, files)?;
            continue;
        }
        let args = text(&call[1])?.replace("FOLDER", &folder.to_string_lossy());
        let args = Json::parse(&args)?.to_object().ok_or("no object")?;
        let found = hints.check_tool_call(text(&call[0])?, &args, &options);
        let found = found.unwrap_or_default();
        let mut found = found.split(START);
        assert_eq!(found.next(), Some(""));
        let mut found = found
            .map(|one| clean(folder, &format!("{START}{one}")))
            .collect::<Outcome<Vec<_>>>()?;
        found.sort_unstable();
        answers.push(found);
    }
    Ok(json!(answers))
}

/// Which folders a call touches, which file of a folder counts, and what is not read or not shown again.
#[test]
fn a_call_brings_the_rules_of_the_folders_that_it_touches() -> Outcome {
    let file: Value = serde_json::from_str(FILE)?;
    let probe = TempDir::new()?;
    let closed = probe.path().join("closed");
    fs::write(&closed, "")?;
    set_mode(&closed, 0)?;
    let is_root = fs::read(&closed).is_ok();
    for case in list(&file["cases"])? {
        let name = text(&case["name"])?;
        if is_root && case["files"].to_string().contains("\"mode\"") {
            eprintln!("skipped, because this user may read everything: {name}");
            continue;
        }
        let folder = TempDir::with_prefix("hints-")?;
        let folder = folder.path().canonicalize()?;
        let log = Log::default();
        let lines = log.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(Level::WARN)
            .with_writer(move || lines.clone())
            .with_ansi(false)
            .with_level(false)
            .with_target(false)
            .without_time()
            .finish();
        let answers = tracing::subscriber::with_default(subscriber, || play(&folder, case));
        open_folders(&folder)?;
        let answers = answers.map_err(|error| format!("{name}: {error}"))?;
        let log = log.0.lock().unwrap_or_else(PoisonError::into_inner);
        let log = clean(&folder, std::str::from_utf8(&log)?)?;
        let log: Vec<_> = log.lines().map(str::trim_start).collect();
        let expected_log = case.get("log").cloned().unwrap_or_else(|| json!([]));
        assert_eq!(answers, case["answers"], "{name}");
        assert_eq!(json!(log), expected_log, "{name}");
    }
    Ok(())
}
