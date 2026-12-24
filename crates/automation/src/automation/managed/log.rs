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
use crate::{
    access::ask::{Done, is_a},
    automation::bots::door::text_of,
    busy::{NONE, made},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Bytes, HermesPath},
    },
    turn::tools::{given, tell},
};

const APPEND: &str = "gateway.session_managed_worker_log:_append";
const NAME: &str = "managed-worker.log";

pub(in crate::automation) const RULES: &[Rule] = &[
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
    flow!(
        "gateway.session_managed_worker_log:_lock_for",
        |call| async {
            let guard = Live::name(call, "gateway.session_managed_worker_log:_locks_guard");
            let locks = guard.other("gateway.session_managed_worker_log:_locks");
            let path = made("builtins:str", &[given("path")]);
            let find = locks.part_of("setdefault", (path, made("threading:Lock", &NONE)));
            guard.hold("", async { find.await }).await
        }
    ),
    flow!(
        "gateway.session_managed_worker_log:drain_worker_stderr",
        |call, pid: i64| async {
            let stream = Live::argument(call, "stream");
            let done = drain(&stream, pid).await;
            tell(&stream, "close", ()).await?;
            done
        }
    )
    .keeps(KEPT),
];

/// Reads the errors of a program to their end, and writes them into the file. It also reads on when the file does not
/// work: a program that cannot write its errors stops.
async fn drain(stream: &Live<'_>, pid: i64) -> Done<()> {
    let near = |name: &str| stream.other(&format!("gateway.session_managed_worker_log:{name}"));
    let longest: usize = near("MAX_LINE_BYTES").field("").await?;
    let kept: usize = near("KEPT_LINE_CHARS").field("").await?;
    let (mut skips, mut has_warned) = (false, false);
    loop {
        let Bytes(chunk) = stream.call("readline", [longest]).await?;
        if chunk.is_empty() {
            return Ok(());
        }
        let is_whole = chunk.ends_with(b"\n");
        let is_rest = std::mem::replace(&mut skips, !is_whole);
        if is_rest {
            continue; // the rest of a line that is too long
        }
        let write = async {
            let line = (String::from_utf8_lossy(&chunk), given("scrub"));
            let mut line: String = near("_redact").call("", line).await?;
            if !is_whole {
                line = line.chars().take(kept).collect::<String>() + " [truncated]\n";
            }
            let text = format!("[pid {pid}] {line}");
            tell(&near("_append"), "", (given("path"), text)).await
        };
        match write.await {
            Err(error)
                if is_a(stream, &error, &["builtins:OSError", "builtins:ValueError"]).await? =>
            {
                if !has_warned {
                    has_warned = true;
                    let path: String = stream.function("builtins:str", [given("path")]).await?;
                    let class = error.class_name();
                    let near = near("logger");
                    let text = "managed worker log %s not written (%s); dropping its lines";
                    tell(&near, "warning", (text, path, class)).await?;
                }
            }
            done => done?,
        }
    }
}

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
