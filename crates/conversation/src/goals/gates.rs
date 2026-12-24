//! The commands that must pass before a goal can be done, and the files that must not change for them.

use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

use base16ct::lower::encode_string;
use ferrmes_commands::function;
use rustix::fs::{Mode, OFlags};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{Gate, MANAGER};
use crate::{
    files,
    held::ends,
    loose::to_text,
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        macros::inner,
        values::{HermesPath, Record, Tuple},
    },
    step::{self, Step, except},
};

const MOST_FILES: usize = 10_000;
const TAIL: usize = 3000;
/// The caches that a check writes again each time. No gate reads them.
const CACHES: [&str; 4] = ["__pycache__", ".pytest_cache", ".mypy_cache", ".ruff_cache"];

pub const RULES: &[Rule] = &[
    function!(
        "hermes_cli.goals.manager:GoalGate.changed_frozen_paths",
        |call| {
            let (gate, folder): (Record<Gate>, Value) = (call.get("self")?, call.get("cwd")?);
            changed(
                &Live::name(&call, "hermes_cli.goals.manager:freeze_digest"),
                &gate.fields,
                &folder,
            )
            .await
        }
    ),
    Rule::plain("hermes_cli.goals.manager:_file_sha256", &[], |call| {
        let path: HermesPath = call.get("path")?;
        Some(Answer::result(file_digest(&path.path)))
    }),
    Rule::plain("hermes_cli.goals.manager:freeze_digest", &[], |call| {
        let (path, folder): (String, Option<String>) = (call.get("path")?, call.get("cwd")?);
        Some(Answer::result(digest(
            &path,
            folder.as_deref(),
            call.get("adding")?,
        )))
    }),
    function!("hermes_cli.goals.manager:_gate_workspace", |call| {
        workspace(&Live::name(&call, "agent.runtime_cwd:scoped_session_cwd")).await
    }),
    inner!("hermes_cli.goals.manager:_gate_env", |call| async {
        let gate = Live::argument(call, "gate");
        if gate.field::<Value>("frozen").await? == json!({}) {
            return call.give::<Value>(Value::Null).await.map(drop);
        }
        // Python loads the cache beside a file and does not read the file. A folder of its own prevents that.
        let scratch = gate.other("hermes_constants:get_scratch_dir");
        let scratch: Value = scratch.call_named("", (), json!({"prune": false})).await?;
        let named = json!({"prefix": "goal-gate-pycache-", "dir": scratch});
        let folder = gate
            .other("hermes_cli.goals.manager:tempfile.TemporaryDirectory")
            .open("", (), named)
            .await?;
        let work = async {
            let path: Value = folder.object()?.field("").await?;
            let build = gate.other("terminal_backends.local:build_subprocess_env");
            let named = json!({
                "scrub_secrets": false,
                "inherit_profile_home": false,
                "extra": {"PYTHONPYCACHEPREFIX": path},
            });
            let environment: Value = build.call_named("", (), named).await?;
            call.give::<Value>(environment).await.map(drop)
        };
        let done = work.await;
        folder.leave(done).await
    }),
    function!("hermes_cli.goals.manager:run_gate", |call| {
        let (gate, folder): (Record<Gate>, Value) = (call.get("gate")?, call.get("cwd")?);
        run(&Live::argument(&call, "gate"), &gate.fields, folder).await
    }),
];

/// `Path(path).expanduser()`.
fn home_path(path: &str) -> PathBuf {
    let rest = path
        .strip_prefix('~')
        .filter(|rest| rest.is_empty() || rest.starts_with('/'));
    match (rest, std::env::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest.trim_start_matches('/')),
        _ => path.into(),
    }
}

fn wrong(text: String) -> HermesError {
    HermesError::new("builtins:ValueError", text)
}

fn os(error: &io::Error, path: &Path) -> HermesError {
    HermesError::os(error).with("filename", path.to_string_lossy())
}

/// The digest of a normal file. Anything else, such as a pipe in the place of the file, is an error.
fn file_digest(path: &Path) -> Result<String, HermesError> {
    // To open a pipe must not wait for its other end.
    let open = rustix::fs::open(
        path,
        OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    );
    let mut file = fs::File::from(open.map_err(|error| os(&error.into(), path))?);
    if !file.metadata().map_err(|error| os(&error, path))?.is_file() {
        return Err(wrong(format!(
            "{} is no longer a regular file",
            path.display()
        )));
    }
    let mut digest = Sha256::new();
    let mut part = vec![0; 1 << 20];
    loop {
        match file.read(&mut part).map_err(|error| os(&error, path))? {
            0 => return Ok(encode_string(&digest.finalize())),
            count => digest.update(&part[..count]),
        }
    }
}

/// The digest of a file, or of all names and files in a folder.
fn digest(path: &str, folder: Option<&str>, is_new: bool) -> Result<String, HermesError> {
    let folder = folder.filter(|folder| !folder.is_empty()).unwrap_or(".");
    let root = files::resolve(&Path::new(folder).join(home_path(path)));
    if root.is_file() {
        return file_digest(&root);
    }
    if !root.is_dir() {
        let text = format!("no such file or directory: {path}");
        return Err(HermesError::new("builtins:FileNotFoundError", text));
    }
    let mut digest = Sha256::new();
    let (mut folders, mut count) = (vec![root.clone()], 0);
    while let Some(current) = folders.pop() {
        let entries = fs::read_dir(&current).map_err(|error| os(&error, &current))?;
        let entries = entries
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| os(&error, &current))?;
        let mut entries: Vec<_> = entries
            .into_iter()
            .map(|entry| (entry.file_name().to_string_lossy().into_owned(), entry))
            .collect();
        entries.sort_by(|(one, _), (other, _)| one.cmp(other));
        for (name, entry) in entries {
            let place = entry.path();
            let short = place
                .strip_prefix(&root)
                .unwrap_or(&place)
                .to_string_lossy()
                .into_owned();
            count += 1;
            if count > MOST_FILES {
                return Err(wrong(format!(
                    "{path} holds more than {MOST_FILES} entries; freeze a narrower path"
                )));
            }
            if is_new && name == ".git" {
                let text = format!(
                    "{path} contains a repository ({short}); freeze the test files, not the repo"
                );
                return Err(wrong(text));
            }
            let kind = entry.file_type().map_err(|error| os(&error, &place))?;
            let (word, value) = if kind.is_symlink() {
                if is_new {
                    let text = format!(
                        "{path} contains a symlink ({short}); freeze the path it points to instead"
                    );
                    return Err(wrong(text));
                }
                let target = fs::read_link(&place).map_err(|error| os(&error, &place))?;
                ("link", target.to_string_lossy().into_owned())
            } else if kind.is_dir() {
                if CACHES.contains(&name.as_str()) {
                    continue;
                }
                folders.push(place);
                ("dir", String::new())
            } else if kind.is_file() {
                ("file", file_digest(&place)?)
            } else {
                ("special", String::new())
            };
            digest.update(format!("{word}\0{short}\0{value}\n"));
        }
    }
    Ok(encode_string(&digest.finalize()))
}

/// The frozen paths that are not as they were when the person added the gate.
pub(super) async fn changed(find: &Live<'_>, gate: &Gate, folder: &Value) -> Step<Vec<String>> {
    let mut changed = Vec::new();
    for (path, known) in &gate.frozen {
        let now = match except(find.call::<String>("", (path, folder)).await)? {
            Ok(now) => Some(now),
            Err(error) if is_missing(&error) => None,
            Err(error) => return Err(error),
        };
        if now.as_ref() != Some(known) {
            changed.push(path.clone());
        }
    }
    Ok(changed)
}

fn is_missing(error: &HermesError) -> bool {
    let known = [
        "ValueError",
        "OSError",
        "FileNotFoundError",
        "PermissionError",
        "NotADirectoryError",
    ];
    !error.field("errno").is_null() || known.contains(&error.class_name())
}

/// The folder in which the gates run, or why they cannot run.
async fn workspace(near: &Live<'_>) -> Step<Tuple<(Option<String>, Option<String>)>> {
    let own: Option<String> = near.call("", ()).await?;
    if let Some(own) = own.filter(|own| !own.is_empty()) {
        let path = home_path(&own);
        if path.is_dir() {
            return Ok(Tuple {
                items: (Some(path.to_string_lossy().into_owned()), None),
            });
        }
        let why = format!(
            "the session workspace {own} is not a directory on this host, and running gates anywhere else would check \
             a different project"
        );
        return Ok(Tuple {
            items: (None, Some(why)),
        });
    }
    let folder = near
        .function::<Value>("agent.runtime_cwd:resolve_agent_cwd", ())
        .await;
    let folder = match except(folder)? {
        Ok(folder) => Some(to_text(folder.get("$path").unwrap_or(&folder))),
        Err(error)
            if !error.field("errno").is_null() || error.class_name() == "FileNotFoundError" =>
        {
            None
        }
        Err(error) => return Err(error),
    };
    Ok(Tuple {
        items: (folder, None),
    })
}

/// Runs a gate in the shell and gives whether it passed, its number and the end of its output.
async fn run(near: &Live<'_>, gate: &Gate, folder: Value) -> Step<Tuple<(bool, i64, String)>> {
    let scope = near.other(&format!("{MANAGER}:_gate_env"));
    let work = async {
        let environment = scope.open("", [near], json!({})).await?;
        let variables: Value = match environment.object() {
            Ok(variables) => variables.field("").await?,
            // A gate without frozen files runs with the environment of this program.
            Err(_) => Value::Null,
        };
        let named = json!({
            "shell": true,
            "capture_output": true,
            "text": true,
            "encoding": "utf-8",
            "errors": "replace",
            "timeout": gate.timeout_seconds.max(1),
            "cwd": if crate::rules::values::is_true(&folder) { folder } else { Value::Null },
            "env": variables,
            "check": false,
        });
        let program = near.other(&format!("{MANAGER}:subprocess.run"));
        let done = async {
            let done = program.part_of_named("", [&gate.command], named).await?;
            step::read::<Tuple<(i64, Option<String>, Option<String>)>>(
                &done,
                &["returncode", "stdout", "stderr"],
            )
            .await
        };
        let done = done.await;
        environment.leave(done).await
    };
    let answer = match except(work.await)? {
        Ok(done) => {
            let (code, output, errors) = done.items;
            let errors = errors
                .filter(|text| !text.is_empty())
                .map_or_default(|text| format!("\n{text}"));
            let output = output.unwrap_or_default() + &errors;
            (code == 0, code, ends(&output, TAIL).1.to_owned())
        }
        Err(error) if error.class_name() == "TimeoutExpired" => {
            let part = |name: &str| match error.field(name) {
                Value::Null => String::new(),
                value => serde_json::from_value::<crate::rules::values::Bytes>(value.clone())
                    .map_or_else(
                        |_| to_text(value),
                        |bytes| String::from_utf8_lossy(&bytes.0).into_owned(),
                    ),
            };
            let seconds = gate.timeout_seconds;
            let output =
                part("stdout") + &part("stderr") + &format!("\n[gate timed out after {seconds}s]");
            (false, -1, ends(&output, TAIL).1.to_owned())
        }
        Err(error) => (
            false,
            -1,
            format!(
                "[gate could not run: {}: {}]",
                error.class_name(),
                error.text()
            ),
        ),
    };
    Ok(Tuple { items: answer })
}
