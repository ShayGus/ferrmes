//! A program of the owner that a command in a chat starts, such as `/backup`. The settings have its text, and a shell
//! runs it. Hermes stops it after some time, or when the gateway ends, together with all programs that it started. It
//! is a part of `gateway/run_inbound_hooks.py` of Hermes.

use std::{collections::HashMap, fs, process::Stdio, time::Duration};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use rustix::process::{Pid, Signal, kill_process, kill_process_group};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::Command,
    time::timeout,
};

use super::ask::{Done, except};
use crate::gateway::{
    python::strip,
    rules::{
        Answer, Rule,
        live::Live,
        values::{Object, is_true},
    },
};

const LIMIT: &str = ":_EXEC_QUICK_COMMAND_TIMEOUT";

pub(super) const RULES: &[Rule] = &[Rule::flow(
    "gateway.run_inbound_hooks:GatewayInboundHooksMixin._hm_run_exec_quick_command",
    &[LIMIT],
    |call| {
        Box::pin(async move {
            let limit = Duration::try_from_secs_f64(call.need(LIMIT)?).ok()?;
            let near = Live::argument(&call, "command");
            let (line, folder) = (call.get("exec_cmd")?, call.get("cwd")?);
            Some(Answer::result(answer(&near, line, folder, limit).await))
        })
    },
)];

/// The words of the program, for the person. A plugin can run the profile elsewhere, and then nothing runs here.
async fn answer(
    near: &Live<'_>,
    line: String,
    folder: Option<String>,
    limit: Duration,
) -> Done<Value> {
    let elsewhere = "hermes_cli.profiles_run_elsewhere:run_elsewhere_refusal";
    let refusal: Value = near.function(elsewhere, [Object::argument("home")]).await?;
    if is_true(&refusal) {
        return Ok(refusal);
    }
    let say = near.other("gateway.run_inbound_hooks:t");
    let words = async {
        // The gateway has the keys of all apps in its environment. The program gets only the safe part.
        let build = "terminal_backends.local:build_subprocess_env";
        let environment: HashMap<String, String> = near.function(build, ()).await?;
        let folder = match folder {
            Some(folder) => folder,
            None => near.function("os:getcwd", ()).await?,
        };
        let Some(words) = run(&line, &folder, environment, limit).await else {
            return say.call("", ["gateway.quick_command.timed_out"]).await;
        };
        let words = match words {
            Ok(words) => String::from_utf8(words),
            Err(error) => return failed(&say, json!(error)).await,
        };
        let words = match words {
            Ok(words) => strip(&words).to_owned(),
            Err(error) => {
                // Python has its own words for a wrong text.
                let bytes = json!({"$bytes": STANDARD.encode(error.as_bytes())});
                near.function("builtins:str", (bytes, "utf-8")).await?
            }
        };
        if !words.is_empty() {
            let clean = "agent.redact:redact_sensitive_text";
            let words: Value = near.function(clean, [words]).await?;
            if is_true(&words) {
                return Ok(words);
            }
        }
        say.call("", ["gateway.quick_command.no_output"]).await
    };
    match except(words.await)? {
        Ok(words) => Ok(words),
        Err(error) => failed(&say, json!(error)).await,
    }
}

async fn failed(say: &Live<'_>, error: Value) -> Done<Value> {
    let named = json!({"error": error});
    say.call_named("", ["gateway.quick_command.error"], named)
        .await
}

/// What the program wrote, or its errors when it wrote nothing else. `None` means that it took too long. When the
/// work ends early, the programs end too.
/// It is `gateway.run_inbound_hooks:_spawn_exec_shell` of Hermes and
/// `gateway.run_inbound_hooks:_communicate_off_loop` of Hermes.
async fn run(
    line: &str,
    folder: &str,
    environment: HashMap<String, String>,
    limit: Duration,
) -> Option<Result<Vec<u8>, String>> {
    let program = Command::new("/bin/sh")
        .args(["-c", line])
        .current_dir(folder)
        .env_clear()
        .envs(environment)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // All programs of the shell are in one group, so that one signal reaches them.
        .process_group(0)
        .kill_on_drop(true)
        .spawn();
    let mut program = match program {
        Ok(program) => program,
        Err(error) => return Some(Err(reason(&error, folder))),
    };
    let mut tree = Tree(program.id().and_then(|id| Pid::from_raw(id.cast_signed())));
    let (output, errors) = (program.stdout.take(), program.stderr.take());
    let work = async {
        let (output, errors) = tokio::join!(read(output), read(errors));
        program.wait().await.ok();
        if output.is_empty() { errors } else { output }
    };
    let words = timeout(limit, work).await.ok()?;
    tree.0 = None;
    Some(Ok(words))
}

async fn read(pipe: Option<impl AsyncRead + Unpin>) -> Vec<u8> {
    let mut bytes = Vec::new();
    if let Some(mut pipe) = pipe {
        pipe.read_to_end(&mut bytes).await.ok();
    }
    bytes
}

/// The words of Python for a program that did not start.
fn reason(error: &std::io::Error, folder: &str) -> String {
    let number = error.raw_os_error().unwrap_or_default();
    let text = error.to_string();
    let text = text.split(" (os error").next().unwrap_or_default();
    let what = if fs::metadata(folder).is_ok() {
        "/bin/sh"
    } else {
        folder
    };
    format!("[Errno {number}] {text}: '{what}'")
}

/// A shell with all programs that it started. They end when Hermes forgets it.
/// It is `gateway.run_inbound_hooks:_stop_exec_tree` of Hermes.
struct Tree(Option<Pid>);

impl Drop for Tree {
    fn drop(&mut self) {
        let Some(shell) = self.0 else {
            return;
        };
        // A program can start another one in this time, so a stopped program comes first.
        let mut known = vec![shell];
        while let Some(next) = started_by(&known)
            .into_iter()
            .find(|pid| !known.contains(pid))
        {
            kill_process(next, Signal::STOP).ok();
            known.push(next);
        }
        for pid in known.into_iter().rev() {
            kill_process(pid, Signal::KILL).ok();
        }
        // This also finds a program whose parent ended before.
        kill_process_group(shell, Signal::KILL).ok();
    }
}

/// The programs whose parent is one of these. On a computer without `/proc` there is only the group.
fn started_by(parents: &[Pid]) -> Vec<Pid> {
    let mut found = Vec::new();
    for entry in fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse().ok())
        else {
            continue;
        };
        // The name of the program is in brackets and can have spaces. The state and the parent come after it.
        let Ok(line) = fs::read_to_string(entry.path().join("stat")) else {
            continue;
        };
        let parent = line
            .rsplit_once(')')
            .and_then(|(_, rest)| rest.split_whitespace().nth(1));
        let parent = parent.and_then(|parent| Pid::from_raw(parent.parse().ok()?));
        if parent.is_some_and(|parent| parents.contains(&parent)) {
            found.extend(Pid::from_raw(pid));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use std::{path::Path, time::Instant};

    use super::*;

    const TREE: &str = "sleep 120 & echo $! > child.pid; wait";

    fn environment() -> HashMap<String, String> {
        let path = std::env::var("PATH").unwrap_or_default();
        HashMap::from([("PATH".to_owned(), path)])
    }

    async fn child(folder: &Path) -> Pid {
        loop {
            let text = fs::read_to_string(folder.join("child.pid")).unwrap_or_default();
            if let Some(pid) = text.trim().parse().ok().and_then(Pid::from_raw) {
                return pid;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    /// A program that ended can stay in the list until its parent looks at it.
    async fn wait_for_the_end(pid: Pid) {
        let path = format!("/proc/{}/stat", pid.as_raw_nonzero());
        let start = Instant::now();
        while fs::read_to_string(&path).is_ok_and(|line| !line.contains(") Z ")) {
            assert!(start.elapsed() < Duration::from_secs(10), "it still runs");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    #[tokio::test]
    async fn a_slow_program_ends_with_all_that_it_started() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().to_string_lossy();
        let limit = Duration::from_millis(300);
        assert_eq!(run(TREE, &path, environment(), limit).await, None);
        wait_for_the_end(child(folder.path()).await).await;
    }

    #[tokio::test]
    async fn a_program_ends_when_nobody_waits_for_it() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().to_string_lossy().into_owned();
        let work =
            tokio::spawn(
                async move { run(TREE, &path, environment(), Duration::from_secs(60)).await },
            );
        let child = child(folder.path()).await;
        work.abort();
        assert!(work.await.is_err());
        wait_for_the_end(child).await;
    }

    #[tokio::test]
    async fn the_errors_of_a_program_come_only_when_it_wrote_nothing() {
        let limit = Duration::from_secs(10);
        let words = async |line| run(line, "/", environment(), limit).await;
        assert_eq!(words("echo a; echo b >&2").await, Some(Ok(b"a\n".to_vec())));
        assert_eq!(words("echo b >&2").await, Some(Ok(b"b\n".to_vec())));
        let missing = run("true", "/no/such", environment(), limit).await;
        let text = "[Errno 2] No such file or directory: '/no/such'";
        assert_eq!(missing, Some(Err(text.to_owned())));
    }
}
