//! Compares gateways that have plugins or hooks in their homes with the answers of Hermes in `hermes/plugins.json`,
//! `hermes/rights.json` and `hermes/hooks.json`, which come from `in_plugins` in `test-kit/gateway_oracle.py`.

use std::{
    fs,
    os::unix::{
        fs::{MetadataExt, PermissionsExt},
        process::ExitStatusExt,
    },
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant, SystemTime},
};

use futures_util::{StreamExt, stream};
use rustix::process::Signal;
use serde_json::{Value, json};

use crate::{
    hermes::{CONFIG, Case, as_str, cases},
    kit::{A_MOMENT, Gateway, LAST_LINE, end_of, program, soon},
};

/// The lines of the gateway that the oracle looks for too. The first three show how far the start is.
const START_LINES: [&str; 4] = [
    "INFO gateway.control_socket: Gateway control socket listening",
    "INFO gateway.run: Starting Hermes Gateway",
    "INFO gateway.run: Press Ctrl+C to stop",
    "WARNING gateway.run: plugin discovery failed at gateway startup",
];
/// The loggers whose lines each answer has.
const LOGGERS: [&str; 3] = [
    "hermes_cli.plugins",
    "hermes_cli.plugin_capabilities",
    "gateway.run_plugin_rewire",
];
/// Stands for half of a surrogate pair in an answer. The oracle writes it too.
const HALF_OF_A_PAIR: &str = "<half of a pair>";
/// How long the last search of the start can take after the gateway answers.
const REST_OF_THE_START: Duration = Duration::from_secs(20);
/// How many gateways each of these tests starts at once. With all of them at once, the tests beside them miss their limits
/// of time on a busy computer.
const AT_THE_SAME_TIME: usize = 8;

/// Ticket ferrmes-1ca.2: the gateway loads plugins at the moment when Hermes does, with the same lines in each log. Ticket
/// ferrmes-1ca.12: they get the settings that count for this gateway, and write them back as Hermes does. Ticket
/// ferrmes-1ca.2.5: each read of the settings warns of a damaged copy, and the gateway reads them as often as Hermes.
#[tokio::test]
async fn the_gateway_starts_plugins_as_in_hermes() {
    // ferrmes has no `hermes pm`, so it names a command that it has.
    let answers = include_str!("hermes/plugins.json");
    let advice = "run hermes pm repair, then";
    assert!(answers.contains(advice));
    let cases = cases("plugins", answers);
    let compared =
        stream::iter(&cases).for_each_concurrent(AT_THE_SAME_TIME, async |(case, expected)| {
            let mut expected = without_copies(expected);
            let serialized = serde_json::to_string(&expected).unwrap().replace(
                advice,
                "install it again with hermes plugins install --force, then",
            );
            expected = serde_json::from_str(&serialized).unwrap();
            // Python plugin-library stderr line stays Hermes until ported.
            if let Some(lines) = expected["said"]["stderr"].as_array_mut() {
                for line in lines {
                    if line.as_str() == Some("  Run 'ferrmes doctor' for fix suggestions.") {
                        *line = Value::String("  Run 'hermes doctor' for fix suggestions.".into());
                    }
                }
            }
            assert_eq!(run(case, &expected).await, expected);
        });
    compared.await;
}

/// Ticket ferrmes-1ca.10: each folder in `hooks` with a HOOK.yaml and a handler.py loads at the start of the gateway, and
/// gets `gateway:startup`. The lines, the moments and the ways in which a hook can end the gateway are those of Hermes.
#[tokio::test]
async fn the_gateway_loads_hooks_and_tells_them_of_its_start() {
    let cases = cases("hooks", include_str!("hermes/hooks.json"));
    let compared =
        stream::iter(&cases).for_each_concurrent(AT_THE_SAME_TIME, async |(case, expected)| {
            assert_eq!(run(case, expected).await, *expected);
        });
    compared.await;
}

/// Intent: the plan for the plugin base: the rights of a plugin wait for another yes of the owner. Until then, the question
/// for a right gives an error for each right that Hermes sees, and the answer of Hermes for a plugin that has none. The
/// settings come from the same places as in Hermes.
#[tokio::test]
async fn a_right_that_hermes_sees_never_gets_the_answer_no() {
    let cases = cases("rights", include_str!("hermes/rights.json"));
    let compared =
        stream::iter(&cases).for_each_concurrent(AT_THE_SAME_TIME, async |(case, expected)| {
            let expected = without_rights(without_copies(expected));
            assert_eq!(run(case, &expected).await, expected);
        });
    compared.await;
}

/// ferrmes raises an error in place of the answer "yes", and its log has no line for that answer.
fn without_rights(mut expected: Value) -> Value {
    if expected["ran"] == true {
        expected["ran"] = "ferrmes does not have hermes_cli.plugins_context.PluginContext.has_capability of Hermes v1.0.8 \
                           yet. The settings give this plugin a right, and ferrmes has no rights of plugins."
            .into();
    }
    for name in ["agent.log", "errors.log", "gateway.log"] {
        let lines = expected["logs"][name].as_array_mut().unwrap();
        lines.retain(|line| !as_str(line).contains(" decision=allow "));
    }
    expected
}

/// What the gateway of ferrmes writes about a mistake in `config.yaml`. It saves no copy of the file, and stderr gets no
/// text beside the line of the log. That is ticket ferrmes-7th.19.13. The parser of ferrmes has words of its own for a
/// mistake in YAML, and [`words_of_the_parser`] takes both away.
fn without_copies(expected: &Value) -> Value {
    let mut expected = expected.clone();
    let lines = ["agent.log", "errors.log", "gateway.log"]
        .map(|name| format!("/logs/{name}"))
        .into_iter()
        .chain(["/said/stderr".to_owned()]);
    for pointer in lines {
        let lines = expected.pointer_mut(&pointer).unwrap();
        let lines = lines.as_array_mut().unwrap();
        lines.retain(|line| {
            let line = as_str(line);
            ![
                "⚠️  hermes config: ",
                "    Details: ",
                "Your settings file (",
            ]
            .iter()
            .any(|start| line.starts_with(start))
        });
        for line in lines {
            let text = as_str(line);
            if let Some((before, after)) =
                text.split_once(" A copy of the broken file was saved to ")
            {
                let (_, details) = after.split_once(" Details: ").unwrap();
                *line = words_of_the_parser(&format!("{before} Details: {details}")).into();
            } else {
                *line = words_of_the_parser(text).into();
            }
        }
    }
    expected
}

fn words_of_the_parser(line: &str) -> String {
    match line.split_once(" Details: ") {
        Some((before, _)) if line.contains(" formatting error at line ") => before.to_owned(),
        _ => line.to_owned(),
    }
}

async fn run(case: &Value, expected: &Value) -> Value {
    let folder = tempfile::tempdir().unwrap();
    let mut settings = case.clone();
    settings["quiet"] = false.into();
    let prepared = Case::prepare(&settings, folder.path());
    let (output, errors) = (folder.path().join("output"), folder.path().join("errors"));
    wait_until_settled(&prepared.home, case).await;
    let process = prepared
        .command(case.get("options"), None)
        .stdout(fs::File::create(&output).unwrap())
        .stderr(fs::File::create(&errors).unwrap())
        .spawn()
        .unwrap();
    let number = process.id().to_string();
    let names = |name: &str| -> Vec<String> {
        let names = case[name].as_array().into_iter().flatten();
        names.map(|name| as_str(name).to_owned()).collect()
    };
    let colors = regex::Regex::new(r"\x1b\[[0-9;]*m").unwrap();
    let read = |path: &Path| {
        let text = fs::read_to_string(path).unwrap_or_default();
        // The oracle takes them away too.
        let text = colors.replace_all(&text, "");
        text.replace(prepared.home.to_str().unwrap(), "HOME")
            .replace(&number, "PID")
    };
    let loggers = [names("loggers"), LOGGERS.map(str::to_owned).to_vec()].concat();
    let found = || {
        let lines = |path: &Path, counts| -> Vec<_> {
            let lines = lines_of_plugins(&read(path), &loggers, counts);
            lines.iter().map(|line| words_of_the_parser(line)).collect()
        };
        let logs = ["agent.log", "errors.log", "gateway.log"];
        let logs = logs.map(|name| {
            let lines = lines(&prepared.home.join("logs").join(name), false);
            (name.to_owned(), json!(lines))
        });
        let output = read(&output);
        let said = output.lines();
        let said = said.filter(|line| !line.is_empty() && !line.starts_with(['┌', '│', '├', '└']));
        let ran = fs::read_to_string(prepared.home.join("ran.json"));
        let mut left = names("looks_for");
        left.retain(|name| prepared.home.join(name).exists());
        let mut found = json!({
            "name": case["name"],
            "exit_code": expected["exit_code"],
            "logs": serde_json::Map::from_iter(logs),
            "said": {"stderr": lines(&errors, true), "stdout": said.collect::<Vec<_>>()},
            "ran": ran.map_or(Value::Null, |text| serde_json::from_str(&text).unwrap()),
            "left": left,
        });
        if case.get("reads").is_some() {
            found["files"] = files_in(&prepared.home, names("reads"));
        }
        if case.get("warnings").is_some() {
            found["warnings"] = warnings_by_moment(&prepared.home);
        }
        found
    };
    let mut gateway = Gateway::of(folder, prepared.home.clone(), process);
    let mut answers = Value::Null;
    let signals = names("signals");
    if !signals.is_empty() {
        wait_for_the_file(&prepared.home.join("loading")).await;
        // The log has a thread of its own, and SIGTERM can end the process before that thread wrote the line of the loader.
        soon(async {
            while found()["logs"]["agent.log"] == json!([]) {
                tokio::time::sleep(A_MOMENT).await;
            }
        })
        .await;
        send_signals(&gateway, &signals).await;
        fs::write(prepared.home.join("go"), "").unwrap();
    } else if case.get("ends").is_none() {
        gateway.wait_for_the_start().await;
        answers = answers_to(case, &gateway).await;
        // The gateway serves its clients while the last search for plugins still runs. When something is missing after
        // the time for it, the comparison shows what.
        let end = Instant::now() + REST_OF_THE_START;
        let before_the_stop = without_the_stop(expected);
        let is_missing = || {
            let found = found();
            ["logs", "left", "files", "warnings"]
                .iter()
                .any(|part| found[part] != before_the_stop[part])
        };
        while is_missing() && Instant::now() < end {
            tokio::time::sleep(A_MOMENT * 10).await;
        }
        if case.get("ends_after_it").is_none() {
            gateway.send_signal(Signal::TERM);
        }
    }
    let ended = gateway.wait().await;
    // As Python gives it: a process that a signal ended has the negative number of the signal.
    let exit_code = ended.code().or(ended.signal().map(|signal| -signal));
    let mut found = found();
    found["exit_code"] = json!(exit_code);
    if case.get("asks").is_some() {
        found["answers"] = answers;
    }
    add_what_the_home_has(&mut found, &gateway, case);
    found
}

/// The answer while the gateway still runs.
fn without_the_stop(expected: &Value) -> Value {
    let mut expected = expected.clone();
    if let Some(warnings) = expected["warnings"].as_array_mut() {
        warnings.pop();
    }
    expected
}

/// The rights and the text of each of these files that is there.
fn files_in(home: &Path, names: Vec<String>) -> Value {
    let files = names.into_iter().filter_map(|name| {
        let path = home.join(&name);
        let mode = path.metadata().ok()?.permissions().mode() & 0o777;
        let text = fs::read_to_string(path).ok()?;
        Some((name, json!([format!("{mode:o}"), text])))
    });
    serde_json::Map::from_iter(files).into()
}

fn add_what_the_home_has(found: &mut Value, gateway: &Gateway, case: &Value) {
    if case.get("state").is_some() {
        found["state"] = state_at_the_end(gateway);
    }
    if case.get("watchdog").is_some() {
        found["watchdog"] = of_the_watchdog(gateway);
    }
    if case.get("copies").is_some() {
        found["copies"] = copies_of_the_settings(gateway, case);
    }
}

async fn send_signals(gateway: &Gateway, names: &[String]) {
    for name in names {
        gateway.send_signal(match &**name {
            "SIGINT" => Signal::INT,
            "SIGTERM" => Signal::TERM,
            _ => unreachable!("{name}"),
        });
        // The system can make one signal of two that come at the same time. The script waits too.
        tokio::time::sleep(A_MOMENT * 25).await;
    }
}

fn state_at_the_end(gateway: &Gateway) -> Value {
    let state = gateway.state();
    json!({
        "gateway_state": state["gateway_state"],
        "exit_reason": state["exit_reason"],
        "has_pid_file": gateway.home().join("gateway.pid").exists(),
    })
}

/// How many warnings about a damaged copy the log has before each of these lines, and after the last one that is there.
/// The oracle has the same function.
fn warnings_by_moment(home: &Path) -> Value {
    let mut moments = START_LINES[..3]
        .iter()
        .chain([&"INFO gateway.run: Stopping gateway"])
        .peekable();
    let mut counts = vec![0];
    let log = fs::read_to_string(home.join("logs/agent.log")).unwrap_or_default();
    for line in log.lines() {
        if moments.next_if(|moment| line.contains(**moment)).is_some() {
            counts.push(0);
        } else if line.contains("WARNING hermes_cli.config_backups: Last-known-good backup") {
            *counts.last_mut().unwrap() += 1;
        }
    }
    json!(counts)
}

/// The copies of a good `config.yaml`, and the warnings about damaged ones. The oracle has the same function.
fn copies_of_the_settings(gateway: &Gateway, case: &Value) -> Value {
    let home = gateway.home();
    let is_old = |name: &str| {
        let mut files = case["files"].as_object().unwrap().keys();
        files.any(|file| file.rsplit('/').next() == Some(name))
    };
    let mut files = Vec::new();
    for folder in ["", "backups/config/"] {
        for file in fs::read_dir(home.join(folder)).unwrap() {
            let file = file.unwrap();
            let name = file.file_name().into_string().unwrap();
            if folder.is_empty() && !name.starts_with("config.yaml.") {
                continue;
            }
            let shown = if is_old(&name) {
                format!("{folder}{name}")
            } else {
                "a new copy".to_owned()
            };
            // Hermes takes the rights of others away from each copy when it saves the broken file, see ferrmes-7th.19.13.
            let rights = if case["copies"] == "with rights" {
                let mode = file.metadata().unwrap().permissions().mode();
                format!("0o{:o}", mode & 0o707)
            } else {
                String::new()
            };
            let text = fs::read_to_string(file.path()).unwrap();
            files.push((shown, rights, text.lines().last().unwrap().to_owned()));
        }
    }
    files.sort();
    let log = fs::read_to_string(home.join("logs/agent.log")).unwrap();
    let log = log.replace(home.to_str().unwrap(), "HOME");
    let warnings = log.lines().filter_map(|line| {
        let (_, text) = line.split_once("WARNING hermes_cli.config_backups: ")?;
        text.split_once(':').map(|(warning, _)| warning)
    });
    let mut warnings: Vec<_> = warnings.collect();
    warnings.sort_unstable();
    warnings.dedup();
    json!({ "files": files, "warnings": warnings })
}

/// What the watchdog of the loop left in the home: the parts that are the same in each run. The oracle has the same function.
fn of_the_watchdog(gateway: &Gateway) -> Value {
    let home = gateway.home();
    let text = fs::read_to_string(home.join("logs/gateway-shutdown-watchdog.log")).unwrap();
    let text = text.replace(home.to_str().unwrap(), "HOME");
    let (header, lines) = text.split_once('\n').unwrap();
    let header: Value = serde_json::from_str(header).unwrap();
    let ledger = fs::read(home.join("state/gateway.lifecycle.json")).unwrap();
    let ledger: Value = serde_json::from_slice(&ledger).unwrap();
    let names = |value: &Value, without: &str| {
        let mut names: Vec<_> = value.as_object().unwrap().keys().cloned().collect();
        names.retain(|name| name != without);
        names.sort();
        names
    };
    let snapshot = &header["snapshot"];
    json!({
        "header": {
            "event": header["event"],
            "delay_s": header["delay_s"],
            "monitored_loop_thread_name": header["monitored_loop_thread_name"],
        },
        "names": names(&header, "snapshot"),
        "snapshot": names(snapshot, ""),
        "strikes": [snapshot["strikes"], snapshot["probe_interval_s"]],
        "lines": lines
            .lines()
            .filter(|line| line.starts_with("---") || line.starts_with("  File \"HOME"))
            .collect::<Vec<_>>(),
        "ledger": {
            "phase": ledger["phase"],
            "exit_code": ledger["exit_code"],
            "exit_reason": ledger["exit_reason"],
        },
        "knows_the_memory": ledger
            .get("host_memory_pressure")
            .is_some_and(|pressure| *pressure == snapshot["host_memory_pressure"]),
        "restart_requested": gateway.state()["restart_requested"],
    })
}

/// Null when there is nothing to ask.
async fn answers_to(case: &Value, gateway: &Gateway) -> Value {
    let Some(asks) = case["asks"].as_array() else {
        return Value::Null;
    };
    // The gateway answers before it writes all lines of its start.
    gateway.wait_for_the_log(LAST_LINE).await;
    let mut answers = Vec::new();
    for ask in asks {
        change_the_home(gateway.home(), ask);
        wait_until_settled(gateway.home(), case).await;
        if ask.get("opens_a_chat").is_some() {
            open_a_chat(gateway).await;
        } else {
            answers.push(answer_to(ask, gateway).await);
        }
    }
    answers.into()
}

/// The gateway reads a file again that was less than two seconds old at the last time.
async fn wait_until_settled(home: &Path, case: &Value) {
    if case.get("settles").is_some() {
        let written = home.join("config.yaml").metadata().unwrap().modified();
        let end = written.unwrap() + Duration::from_millis(2100);
        tokio::time::sleep(end.duration_since(SystemTime::now()).unwrap_or_default()).await;
    }
}

/// The new `config.yaml` leaves a copy. ferrmes does not wait for it, because a plugin can hold Python. The test waits until
/// the copy is complete, because it changes `config.yaml` again after that. Python makes an empty file, reads
/// `config.yaml` into it, and takes the rights of others away last.
async fn open_a_chat(gateway: &Gateway) {
    let copies = || -> Vec<_> {
        let files = fs::read_dir(gateway.home().join("backups/config"));
        let files = files.into_iter().flatten();
        files.map(|file| file.unwrap().path()).collect()
    };
    let before = copies();
    // The name of a copy is its second. As in Hermes, a second copy in the same second does not come.
    let written = before.iter().map(|copy| copy.metadata().unwrap().ctime());
    let last = written.max();
    while last >= Some(chrono::Utc::now().timestamp()) {
        tokio::time::sleep(A_MOMENT).await;
    }
    let mut client = gateway.connect().await;
    client.new_chat().await;
    client.close().await;
    let settings = fs::read(gateway.home().join("config.yaml")).unwrap();
    let is_complete = |copy: &PathBuf| {
        let rights_of_others = copy.metadata().unwrap().permissions().mode() & 0o007;
        rights_of_others == 0 && fs::read(copy).unwrap() == settings
    };
    soon(async {
        while !copies()
            .iter()
            .any(|copy| !before.contains(copy) && is_complete(copy))
        {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
}

/// Null when the gateway ends without an answer.
async fn answer_to(ask: &Value, gateway: &Gateway) -> Value {
    let home = gateway.home().to_str().unwrap();
    let request = ask["request"].to_string().replace("HOME", home);
    let request = serde_json::from_str(&request).unwrap();
    let answer = gateway.control_line(&request).await;
    let answer = answer
        .replace(home, "HOME")
        .replace(r"\ud83d", HALF_OF_A_PAIR);
    match &*answer {
        "" => Value::Null,
        answer => serde_json::from_str(answer).unwrap(),
    }
}

/// What another program does before it asks for a reload.
fn change_the_home(home: &Path, change: &Value) {
    for name in change["remove"].as_array().into_iter().flatten() {
        let path = home.join(as_str(name));
        let removed = if path.is_dir() {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        };
        removed.unwrap();
    }
    for (name, text) in change["files"].as_object().into_iter().flatten() {
        let path = home.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, as_str(text)).unwrap();
    }
}

async fn wait_for_the_file(path: &Path) {
    soon(async {
        while !path.exists() {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
}

/// The lines of these loggers without their time, and the lines that say how far the start of the gateway is. The oracle
/// has the same function.
fn lines_of_plugins(text: &str, loggers: &[String], counts: bool) -> Vec<String> {
    let mut found = Vec::new();
    let (mut counts, mut is_known) = (counts, true);
    for line in text.lines() {
        let mut line = line;
        if let Some((event, logger)) = event_of(line) {
            let start = START_LINES.iter().find(|start| event.starts_with(**start));
            counts = start.is_some()
                || event.ends_with(" hook(s) loaded")
                || loggers.iter().any(|one| one == logger);
            is_known = true;
            line = start.map_or(event, |start| start);
        }
        if line.starts_with("Thread 0x") {
            // The other threads are not the same as in Hermes. An empty line is above each one.
            is_known = false;
            found.pop_if(|line: &mut String| line.is_empty());
            continue;
        }
        // `HERMES_PLUGINS_DEBUG=1` writes it. The lines of an error can come after it.
        if line.starts_with("[plugins] ") {
            (counts, is_known) = (true, true);
        }
        // In a traceback, only the places in the home are the same as in Hermes.
        if line.starts_with("  File \"") {
            is_known = line.starts_with("  File \"HOME");
        }
        // A line without a time belongs to the line before it.
        if counts && (is_known || !line.starts_with("  ")) {
            found.push(without_numbers(line));
        }
    }
    found
}

/// The number of an open file is another one in each program, and so is that of the threads.
fn without_numbers(line: &str) -> String {
    let number = match line.find("fd=") {
        Some(start) => start + "fd=".len(),
        None if line.ends_with(" more threads not shown)") => "(".len(),
        None => return line.to_owned(),
    };
    let (before, after) = line.split_at(number);
    let after = after.trim_start_matches(|one: char| one.is_ascii_digit());
    format!("{before}N{after}")
}

/// Takes the time from a line such as `2026-01-02 03:04:05,678 WARNING name: text`. Returns the rest and the name.
fn event_of(line: &str) -> Option<(&str, &str)> {
    let (time, event) = line.split_at_checked("2026-01-02 03:04:05,678 ".len())?;
    chrono::NaiveDateTime::parse_from_str(time.trim_end(), "%Y-%m-%d %H:%M:%S,%3f").ok()?;
    let (head, _) = event.split_once(": ")?;
    Some((event, head.rsplit_once(' ')?.1))
}

/// Intent: a plugin changes `os.environ` in Hermes at any time. Before glibc 2.41, `setenv` can free the text that `getenv` of
/// another thread still reads, so Python waits for each reader in Rust. The gateway reads such a variable for a new chat.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_plugin_changes_no_variable_while_the_gateway_reads_one() {
    let plugin = r#"
import os, threading
from pathlib import Path

home = Path(os.environ["HERMES_HOME"])


def work():
    number = 0
    while True:
        number += 1
        os.environ["COUNTER"] = str(number)
        if number == 1000:
            (home / "counts").touch()


def register(ctx):
    threading.Thread(target=work, daemon=True).start()
"#;
    let case = json!({
        "config": format!("{CONFIG}plugins: {{enabled: [counter]}}\n"),
        "files": {"plugins/counter/plugin.yaml": "name: counter\n", "plugins/counter/__init__.py": plugin},
    });
    let folder = tempfile::tempdir().unwrap();
    let prepared = Case::prepare(&case, folder.path());
    let library = crate::kit::compiled(folder.path(), "environment_reader.c");
    let mut command = prepared.command(None, None);
    let process = command.env("LD_PRELOAD", library).spawn().unwrap();
    let mut gateway = Gateway::of(folder, prepared.home.clone(), process);
    gateway.wait_for_the_start().await;
    wait_for_the_file(&gateway.home().join("counts")).await;
    fs::remove_file(gateway.home().join("was_read")).unwrap();
    let mut client = gateway.connect().await;
    client.new_chat().await;
    client.close().await;
    wait_for_the_file(&gateway.home().join("was_read")).await;
    gateway.send_signal(Signal::TERM);
    gateway.wait().await;
    assert!(!gateway.home().join("changed_during_a_read").exists());
}

/// Decision ferrmes-mma.20: a gateway without its Python does not start, and says what is missing. The other commands
/// need no Python.
#[tokio::test]
async fn a_program_without_its_folder_starts_no_gateway() {
    // On the disk of the program, for a hard link. A copy is open for writing, and a child that another test starts at that
    // moment keeps it open. The system does not start such a file.
    let folder = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let home = folder.path().join("home");
    fs::create_dir(&home).unwrap();
    // Not a symbolic link: the program finds its folder at the end of one.
    let alone = folder.path().join("ferrmes");
    fs::hard_link(program(), &alone).unwrap();
    let start = |arguments: &[&str]| {
        let mut command = Command::new(&alone);
        command
            .args(arguments)
            .env_clear()
            .env("HOME", folder.path())
            .env("HERMES_HOME", &home);
        command
    };
    let output = soon(tokio::process::Command::from(start(&["gateway", "run"])).output())
        .await
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let said = String::from_utf8(output.stderr).unwrap();
    let expected = "ferrmes: this program is not in a folder with the Python of ferrmes.";
    assert!(said.starts_with(expected), "{said}");
    let mut other = start(&["sessions", "optimize"]).spawn().unwrap();
    assert_eq!(end_of(&mut other).await.code(), Some(0));
}
