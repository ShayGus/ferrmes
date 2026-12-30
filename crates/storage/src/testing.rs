//! What the tests share that compare this package with saved answers of Hermes.

use std::{
    env,
    io::{self, BufRead, BufReader, Read, stdin},
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};
#[cfg(target_os = "linux")]
use std::{thread, time::Instant};

use rusqlite::Connection;
use serde_json::{Value, json};
use tracing::Level;

#[cfg(target_os = "linux")]
use crate::holders::command_line;
use crate::{
    Store, StoreError, StoreOptions,
    error::{SqliteProblem, is_lock},
    repair,
};

/// Applies exact approved `[hermes, ferrmes]` brand replacements from `brand_decisions.json`
/// (Beads decision `ferrmes-mma.48`) to a saved Hermes oracle string without modifying the recording.
pub(crate) fn apply_brand_str(text: &str) -> String {
    #[derive(serde::Deserialize)]
    struct BrandDecisions {
        decision: String,
        replacements: Vec<[String; 2]>,
    }
    static DECISIONS: std::sync::LazyLock<BrandDecisions> = std::sync::LazyLock::new(|| {
        let parsed: BrandDecisions =
            serde_json::from_str(include_str!("../../../brand_decisions.json")).unwrap();
        assert_eq!(parsed.decision, "ferrmes-mma.48");
        parsed
    });
    let mut out = text.to_owned();
    for [from, to] in &DECISIONS.replacements {
        if out.contains(from.as_str()) {
            out = out.replace(from.as_str(), to.as_str());
        }
    }
    out
}

/// Recursively applies [`apply_brand_str`] to all string leaves of a saved Hermes JSON value.
pub(crate) fn apply_brand_json(value: Value) -> Value {
    match value {
        Value::String(s) => Value::String(apply_brand_str(&s)),
        Value::Array(items) => Value::Array(items.into_iter().map(apply_brand_json).collect()),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| (k, apply_brand_json(v)))
                .collect(),
        ),
        other => other,
    }
}

/// Applies [`apply_brand_str`] only to `StoreError::LogLost` / `StoreError::Damaged` error lines
/// inside `file_cases` answers while leaving `hermes_state` log lines untouched per `ferrmes-3fk`.
pub(crate) fn apply_brand_file_case(mut value: Value) -> Value {
    let apply_error_only = |s: &str| {
        if s.contains("FATAL: session storage stopped writing")
            || s.contains("FATAL: state.db reported structural corruption")
            || s.contains("another Hermes process held the state.db write lock")
        {
            apply_brand_str(s)
        } else {
            s.to_owned()
        }
    };
    if let Some(results) = value.get_mut("results").and_then(Value::as_array_mut) {
        for item in results {
            if let Some(text) = item.get("text").and_then(Value::as_str) {
                let updated = apply_error_only(text);
                item["text"] = Value::String(updated);
            }
        }
    }
    if let Some(logs) = value.get_mut("log").and_then(Value::as_array_mut) {
        for entry in logs {
            if let Some(text) = entry.as_str() {
                *entry = Value::String(apply_error_only(text));
            }
        }
    }
    value
}

/// The saved answers of Hermes for these cases, in the same order. They come from Linux, and those that are different on
/// macOS have a second list.
pub(crate) fn answers_of_hermes<'a>(
    list: &str,
    answers: &str,
    names: impl ExactSizeIterator<Item = &'a str>,
) -> Vec<Value> {
    let mut answers: Vec<Value> = serde_json::from_str(answers).unwrap();
    assert_eq!(names.len(), answers.len());
    if cfg!(target_os = "macos") {
        let mut on_macos: Value =
            serde_json::from_str(include_str!("../tests/hermes/macos_answers.json")).unwrap();
        let on_macos = on_macos[list].as_object_mut().unwrap();
        for (name, answer) in names.zip(&mut answers) {
            if let Some(other) = on_macos.remove(name) {
                *answer = other;
            }
        }
        assert!(on_macos.is_empty(), "no case for {on_macos:?}");
    }
    if list == "file" {
        answers.into_iter().map(apply_brand_file_case).collect()
    } else {
        answers
    }
}

/// This test program again, for one test only. Hermes writes some lines and tries some repairs one time for each
/// program, so a comparison needs a new program for them.
pub(crate) fn this_program(test: &str) -> Command {
    let mut command = Command::new(env::current_exe().unwrap());
    command.args(["--exact", test, "--nocapture", "--quiet"]);
    command
}

/// Runs a test in a program of its own, and returns `true` there. In the first program there is nothing left to do then.
///
/// A new program has the open files of the old one for a moment. If another test starts one at this time, a store sees
/// that somebody uses its file.
pub(crate) fn is_alone(test: &str) -> bool {
    const ALONE: &str = "FERRMES_TEST_ALONE";
    if env::var_os(ALONE).is_some() {
        return true;
    }
    let done = this_program(test).env(ALONE, "1").status().unwrap();
    assert!(done.success());
    false
}

/// Waits for the name of a new program. The system can show an empty command line for a moment after the start.
#[cfg(target_os = "linux")]
pub(crate) fn wait_for_name(pid: u32, name: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while command_line(pid).is_none_or(|line| line[0] != name) {
        assert!(Instant::now() < deadline, "{pid} is not {name}");
        thread::sleep(Duration::from_millis(5));
    }
}

/// The file for [`other_program`], and a statement that can lock it.
pub(crate) const FILE: &str = "FERRMES_OPEN_FILE";
const STATEMENT: &str = "FERRMES_STATEMENT";
/// What the other program does with the file, in place of a connection that stays open.
const WORK: &str = "FERRMES_WORK";
/// What the other program says when its work is done.
const IT_WORKS: &str = "it works";
const REFUSED: &str = "work refused";

/// Another program that has the database open until its input ends. `None` if it cannot open the file.
pub(crate) fn open_in_other_program(database: &Path, statement: &str) -> Option<Child> {
    let mut program = this_program("testing::other_program")
        .env(FILE, database)
        .env(STATEMENT, statement)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(program.stdout.take().unwrap());
    let mut lines = output.by_ref().lines();
    if !lines.any(|line| line.unwrap().ends_with("open")) {
        assert!(!program.wait().unwrap().success());
        return None;
    }
    program.stdout = Some(output.into_inner());
    Some(program)
}

/// A file with the index for Chinese text of an earlier Hermes.
pub(crate) fn with_chinese_index(folder: &Path) -> PathBuf {
    let path = folder.join("state.db");
    drop(Store::open(&path, StoreOptions::default()).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(include_str!("../tests/hermes/old_files/chinese_index.sql"))
        .unwrap();
    path
}

/// Another program that opens or repairs the database, and ends. It says if that worked.
pub(crate) fn work_in_other_program(database: &Path, work: &str) -> Child {
    working_program(database, work)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}

pub(crate) fn working_program(database: &Path, work: &str) -> Command {
    let mut program = this_program("testing::other_program");
    program.env(FILE, database).env(WORK, work);
    program
}

/// Whether another program gets the lock for a write.
pub(crate) fn can_write_in_other_program(database: &Path) -> bool {
    work_succeeded(work_in_other_program(database, "write"))
}

pub(crate) fn work_succeeded(program: Child) -> bool {
    result_of_work(program.wait_with_output().unwrap()).is_ok()
}

/// The error is all that the program wrote.
pub(crate) fn result_of_work(output: Output) -> Result<(), String> {
    assert!(output.status.success(), "{}", output.status);
    let text = String::from_utf8(output.stdout).unwrap();
    let success = text.contains(IT_WORKS);
    assert_ne!(success, text.contains(REFUSED), "{text}");
    if success { Ok(()) } else { Err(text) }
}

#[test]
fn other_program() {
    let Some(file) = env::var_os(FILE) else {
        return;
    };
    if let Ok(work) = env::var(WORK) {
        let path = Path::new(&file);
        let options = StoreOptions {
            home: path.parent().map(Path::to_owned),
            ..StoreOptions::default()
        };
        let works = match work.as_str() {
            "repair" => repair::repair(path, &options),
            "write" => {
                let conn = Connection::open(path).unwrap();
                conn.busy_timeout(Duration::ZERO).unwrap();
                match conn.execute_batch("BEGIN EXCLUSIVE; COMMIT") {
                    Ok(()) => true,
                    Err(error) if is_lock(&error) => false,
                    Err(error) => panic!("unexpected write error: {error}"),
                }
            }
            _ => match Store::open(path, options) {
                Ok(_) => true,
                Err(error) => {
                    println!("{error}");
                    false
                }
            },
        };
        println!("{}", if works { IT_WORKS } else { REFUSED });
        return;
    }
    let conn = Connection::open(file).unwrap();
    // All values, or this program does not see damage that the one of `store_oracle.py` sees.
    let mut query = conn.prepare("SELECT * FROM sessions").unwrap();
    let mut rows = query.query([]).unwrap();
    while rows.next().unwrap().is_some() {}
    drop(rows);
    drop(query);
    conn.execute_batch(&env::var(STATEMENT).unwrap()).unwrap();
    println!("open");
    stdin().read_line(&mut String::new()).unwrap();
}

/// All lines of the log of this program, in the form of Hermes.
#[derive(Clone, Default)]
pub(crate) struct Log(Arc<Mutex<Vec<u8>>>);

impl Log {
    /// A log for one thread can lose lines when other threads run tests, so this is for a program with one test.
    pub(crate) fn start() -> Self {
        let log = Self::default();
        let writer = log.clone();
        let subscriber = tracing_subscriber::fmt()
            .without_time()
            .with_ansi(false)
            .with_max_level(Level::TRACE)
            .with_writer(move || writer.clone())
            .finish();
        tracing::subscriber::set_global_default(subscriber).unwrap();
        log
    }

    pub(crate) fn lines(&self) -> Vec<String> {
        const LEVELS: [(&str, &str); 5] = [
            ("TRACE ", "TRACE "),
            ("DEBUG ", "DEBUG "),
            (" INFO ", "INFO "),
            (" WARN ", "WARNING "),
            ("ERROR ", "ERROR "),
        ];
        let text = String::from_utf8(self.0.lock().unwrap().clone()).unwrap();
        let mut lines: Vec<String> = Vec::new();
        for line in text.lines() {
            let level = LEVELS
                .iter()
                .find_map(|(level, in_python)| Some((in_python, line.strip_prefix(level)?)));
            if let Some((level, rest)) = level {
                lines.push(format!("{level}{rest}"));
            } else {
                let last = lines.last_mut().unwrap();
                last.push('\n');
                last.push_str(line);
            }
        }
        lines
    }
}

impl io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(crate) fn name_in_hermes(problem: SqliteProblem) -> &'static str {
    match problem {
        SqliteProblem::DiskFull => "DiskFull",
        SqliteProblem::Busy => "StoreContention",
        SqliteProblem::DiskError => "TransientStoreError",
        SqliteProblem::DamagedIndex => "SearchIndexCorrupt",
        SqliteProblem::DamagedSchema => "MalformedSchema",
        SqliteProblem::Damaged => "CorruptStoreError",
        SqliteProblem::CannotOpen => "StoreUnavailable",
        SqliteProblem::Permanent => "PermanentStoreError",
    }
}

/// The type and the text that the error has in Hermes.
pub(crate) fn shown_error(error: &StoreError) -> Value {
    if let StoreError::NoSession(_) = error {
        // Hermes gives this error a type of its own later.
        return json!({"error": "IntegrityError", "text": "FOREIGN KEY constraint failed"});
    }
    let name = error.name_in_python();
    assert_ne!(name, "RuntimeStoreError", "{error:?}");
    json!({"error": name, "text": error.to_string()})
}
