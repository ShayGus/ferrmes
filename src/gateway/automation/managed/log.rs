//! The log file of the programs that run turns. Only its owner can read it, no secret goes into it, and it has a
//! largest size.

use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions, Permissions},
    io::{self, Write as _},
    os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _},
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, PoisonError},
};

use serde_json::{Value, json};

use super::KEPT;
use crate::gateway::{
    automation::bots::door::text_of,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::HermesPath,
    },
};

const APPEND: &str = "gateway.session_managed_worker_log:_append";
const NAME: &str = "managed-worker.log";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    plain!(
        "gateway.session_managed_worker_log:worker_log_path",
        &[],
        |call, profile_id: Value| {
            let home = PathBuf::from(text_of(&profile_id));
            home.is_absolute().then(|| HermesPath {
                path: home.join("logs").join(NAME),
            })
        }
    ),
    flow!(APPEND, |call, path: HermesPath, text: String| async {
        let near = Live::name(call, APPEND);
        let folder = path.path.parent().unwrap_or(Path::new("."));
        let folder = HermesPath {
            path: folder.to_owned(),
        };
        let lock = lock_of(&path.path);
        near.other("hermes_constants:mkdir_under_hermes_home")
            .make("", [folder])
            .await?;
        let most = near.other("gateway.session_managed_worker_log:MAX_LOG_BYTES");
        let most: usize = near.function("builtins:int", [most]).await?;
        let _alone = lock.lock().unwrap_or_else(PoisonError::into_inner);
        append(&path.path, text.as_bytes(), most).map_err(|error| HermesError::os(&error))
    }),
    flow!(
        "gateway.session_managed_worker_log:_redact",
        |call, line: String| async {
            let secrets = Live::argument(call, "scrub");
            let mut all: Vec<Value> = secrets.call("", ()).await?;
            all.retain(|value| value.as_str().is_some_and(|text| !text.is_empty()));
            let line = without(line, all.iter().filter_map(Value::as_str).collect());
            let redact = secrets.other("agent.redact:redact_sensitive_text");
            let named = json!({"force": true});
            redact.call_named::<String>("", [line], named).await
        }
    )
    .keeps(KEPT),
];

/// The lock of a file. More than one program can write into the same file.
fn lock_of(path: &Path) -> Arc<Mutex<()>> {
    static LOCKS: LazyLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = LazyLock::new(Mutex::default);
    let mut locks = LOCKS.lock().unwrap_or_else(PoisonError::into_inner);
    locks.entry(path.to_owned()).or_default().clone()
}

/// The line without the secrets, the longest secret first.
fn without(mut line: String, mut secrets: Vec<&str>) -> String {
    secrets.sort_by_key(|secret| std::cmp::Reverse(secret.chars().count()));
    for secret in secrets {
        line = line.replace(secret, "***");
    }
    line
}

/// Writes to the end of the file. A file that would be too large gets another name first, and a new one starts.
fn append(path: &Path, text: &[u8], most: usize) -> io::Result<()> {
    let size = match fs::metadata(path) {
        Ok(file) => file.len(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => 0,
        Err(error) => return Err(error),
    };
    let new = u64::try_from(text.len()).unwrap_or(u64::MAX);
    let most_bytes = u64::try_from(most).unwrap_or(u64::MAX);
    if size > 0 && size.saturating_add(new) > most_bytes {
        fs::rename(path, path.with_file_name(format!("{NAME}.1")))?;
    }
    let mut file: File = OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .open(path)?;
    file.set_permissions(Permissions::from_mode(0o600))?;
    file.write_all(&text[..text.len().min(most)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_file_gets_another_name() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(NAME);
        for text in ["one\n", "two\n", "three\n"] {
            append(&path, text.as_bytes(), 8).unwrap();
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), "three\n");
        let old = folder.path().join(format!("{NAME}.1"));
        assert_eq!(fs::read_to_string(old).unwrap(), "one\ntwo\n");
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn the_longest_secret_goes_first() {
        let line = without("a key-long and a key".into(), vec!["key", "key-long"]);
        assert_eq!(line, "a *** and a ***");
    }
}
