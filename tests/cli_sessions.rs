//! Runs the commands that check, repair and shrink `state.db` on the files of the cases in `tests/sessions`, and compares
//! them with what `test-kit/sessions_cli_oracle.py` saw at Hermes: the text, the exit code, the files and their rows.

use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs::{self, File, OpenOptions, Permissions},
    io::{Read as _, Seek as _, SeekFrom, Write as _},
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use assert_json_diff::{CompareMode, Config, assert_json_matches_no_panic};
use regex::Regex;
use rusqlite::{Connection, types::ValueRef};
use rustix::process::{Pid, Signal, kill_process};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const TABLES: &str = include_str!("../crates/storage/tests/hermes/tables.sql");

#[derive(Deserialize)]
struct Case {
    name: String,
    setup: Vec<Step>,
    /// A file that another program has open during the runs.
    held: Option<String>,
    /// These files go away when the other program has its file.
    #[serde(default)]
    removed: Vec<String>,
    runs: Vec<Run>,
    #[serde(default)]
    queries: Vec<(String, String)>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Step {
    /// A new file with all tables of Hermes.
    Tables(String),
    Sql(String, String),
    /// The parts of an older `state.db`, from the tests of the storage.
    Old(Vec<String>),
    Write(String, String),
    Bytes(Vec<Value>),
    Folder(String),
    Mode(String, String),
}

#[derive(Deserialize)]
struct Run {
    args: Vec<String>,
    #[serde(default)]
    stdin: String,
    #[serde(default)]
    env: BTreeMap<String, String>,
    /// Ctrl-C comes after this text.
    interrupt: Option<String>,
}

#[derive(Deserialize, Serialize)]
struct Ended {
    code: i32,
    stdout: Vec<String>,
    stderr: Vec<String>,
}

struct Home {
    user: tempfile::TempDir,
}

/// What another run shows in another way.
struct Moving(Vec<(Regex, &'static str)>);

impl Moving {
    fn new() -> Self {
        let rules = [
            (r"\d{8}[_-]\d{6}([_-]\d+)?", "<time>"),
            (r"\d{8}T\d{6}(\.\d+)?Z?", "<time>"),
            (r"\d{4}-\d\d-\d\dT[\d:.]+(\+00:00|Z)?", "<time>"),
            (r"Free disk: \d+ MB", "Free disk: <free> MB"),
            (r"\d+m \d\ds elapsed", "<elapsed>"),
            (
                r"(?m)(PID|pid) \d+ (\(|— ).*?(\)|)(: |$|\)?,)",
                "$1 <pid>$4",
            ),
            (r"/tmp/[A-Za-z0-9_.-]+", "<temp>"),
        ];
        Self(
            rules
                .map(|(rule, new)| (Regex::new(rule).unwrap(), new))
                .into(),
        )
    }

    fn hide(&self, text: &str) -> String {
        let hide =
            |text: String, (rule, new): &(Regex, &str)| rule.replace_all(&text, *new).into_owned();
        self.0.iter().fold(text.to_owned(), hide)
    }
}

impl Home {
    fn path(&self) -> PathBuf {
        self.user.path().canonicalize().unwrap().join(".hermes")
    }

    fn make(steps: &[Step]) -> Self {
        let home = Self {
            user: tempfile::tempdir().unwrap(),
        };
        let folder = home.path();
        fs::create_dir(&folder).unwrap();
        for step in steps {
            match step {
                Step::Tables(path) => sql(&folder.join(path), TABLES),
                Step::Sql(path, text) => sql(&folder.join(path), text),
                Step::Old(parts) => {
                    let old = Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("crates/storage/tests/hermes/old_files");
                    for part in parts {
                        let text = fs::read_to_string(old.join(format!("{part}.sql"))).unwrap();
                        sql(&folder.join("state.db"), &text);
                    }
                }
                Step::Write(path, text) => {
                    let path = folder.join(path);
                    fs::create_dir_all(path.parent().unwrap()).unwrap();
                    fs::write(path, text).unwrap();
                }
                Step::Bytes(values) => {
                    let path = folder.join(values[0].as_str().unwrap());
                    let mut file = OpenOptions::new().write(true).open(path).unwrap();
                    file.seek(SeekFrom::Start(values[1].as_u64().unwrap()))
                        .unwrap();
                    let bytes = from_hex(values[2].as_str().unwrap());
                    let count = values.get(3).map_or(1, |count| count.as_u64().unwrap());
                    file.write_all(&bytes.repeat(count.try_into().unwrap()))
                        .unwrap();
                }
                Step::Folder(path) => fs::create_dir_all(folder.join(path)).unwrap(),
                Step::Mode(path, mode) => {
                    let mode = u32::from_str_radix(mode, 8).unwrap();
                    fs::set_permissions(folder.join(path), Permissions::from_mode(mode)).unwrap();
                }
            }
        }
        home
    }

    fn run(&self, step: &Run, moving: &Moving) -> Ended {
        let home = self.path();
        let shown_home = home.to_str().unwrap();
        let arguments = step
            .args
            .iter()
            .map(|word| word.replace("<home>", shown_home));
        let mut program = Command::new(env!("CARGO_BIN_EXE_ferrmes"))
            .args(arguments)
            .current_dir(&home)
            .env_clear()
            .env("HOME", home.parent().unwrap())
            .env("HERMES_HOME", &home)
            .env("PATH", std::env::var_os("PATH").unwrap())
            .envs(&step.env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = program.stdin.take().unwrap();
        let mut start = Vec::new();
        if let Some(text) = &step.interrupt {
            let stdout = program.stdout.as_mut().unwrap();
            while !String::from_utf8_lossy(&start).contains(text) {
                let mut byte = [0];
                assert_eq!(stdout.read(&mut byte).unwrap(), 1, "{start:?}");
                start.extend(byte);
            }
            kill_process(Pid::from_child(&program), Signal::INT).unwrap();
        } else {
            // A command that asks nothing can end before it reads.
            stdin.write_all(step.stdin.as_bytes()).ok();
            drop(stdin);
        }
        let end = program.wait_with_output().unwrap();
        start.extend(end.stdout);
        let lines = |text: Vec<u8>| {
            let text = String::from_utf8(text).unwrap();
            let text = text.replace(home.parent().unwrap().to_str().unwrap(), "<user>");
            split_lines(&moving.hide(&text))
        };
        Ended {
            code: end.status.code().unwrap_or(-1),
            stdout: lines(start),
            stderr: lines(end.stderr),
        }
    }

    fn files(&self, moving: &Moving) -> BTreeMap<String, String> {
        let home = self.path();
        let mut folders = vec![home.clone()];
        let mut found = BTreeMap::new();
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                let name = path.strip_prefix(&home).unwrap().to_str().unwrap();
                let is_of_a_store = name.contains(".db") || name.contains("recovered");
                if is_of_a_store && !name.starts_with("logs/") {
                    let mode = path.metadata().unwrap().permissions().mode() & 0o777;
                    found.insert(
                        moving.0[0].0.replace(name, "<time>").into(),
                        format!("{mode:o}"),
                    );
                }
            }
        }
        found
    }

    fn query(&self, name: &str, text: &str) -> Value {
        let (start, end) = name.split_once('*').unwrap_or((name, ""));
        let mut files = fs::read_dir(self.path()).unwrap().filter_map(|file| {
            let path = file.unwrap().path();
            let found = path.file_name()?.to_str()?;
            let is_it = if name.contains('*') {
                found.starts_with(start) && found.ends_with(end)
            } else {
                found == name
            };
            is_it.then_some(path)
        });
        let path = files.next().unwrap();
        assert_eq!(files.next(), None);
        let read = || {
            let conn = Connection::open(path)?;
            let mut query = conn.prepare(text)?;
            let columns = query.column_count();
            query
                .query_map([], |row| {
                    let cells = (0..columns).map(|column| {
                        Ok(match row.get_ref(column)? {
                            ValueRef::Null => Value::Null,
                            ValueRef::Integer(number) => number.into(),
                            ValueRef::Real(number) => number.into(),
                            ValueRef::Text(text) => String::from_utf8_lossy(text).into(),
                            ValueRef::Blob(bytes) => to_hex(bytes).into(),
                        })
                    });
                    cells.collect::<rusqlite::Result<Vec<Value>>>()
                })?
                .collect::<rusqlite::Result<Vec<_>>>()
        };
        read().map_or_else(
            |error| match error {
                rusqlite::Error::SqliteFailure(_, Some(text)) => text.into(),
                error => error.to_string().into(),
            },
            |rows| json!(rows),
        )
    }
}

/// `str.splitlines` of Python, for the ends of lines that are here.
fn split_lines(text: &str) -> Vec<String> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<_> = text.split('\n').map(str::to_owned).collect();
    lines.pop_if(|line| line.is_empty());
    lines
}

fn sql(path: &Path, text: &str) {
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(text).unwrap();
}

fn from_hex(text: &str) -> Vec<u8> {
    let byte = |at| u8::from_str_radix(&text[at..at + 2], 16).unwrap();
    (0..text.len()).step_by(2).map(byte).collect()
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").unwrap();
        text
    })
}

/// A program that has the file open until its input ends.
fn hold(path: &Path) -> Child {
    Command::new("cat")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(File::open(path).unwrap())
        .spawn()
        .unwrap()
}

fn answer(case: &Case, moving: &Moving) -> Value {
    let home = Home::make(&case.setup);
    let holder = case.held.as_ref().map(|name| hold(&home.path().join(name)));
    for name in &case.removed {
        fs::remove_file(home.path().join(name)).unwrap();
    }
    let runs: Vec<_> = case
        .runs
        .iter()
        .map(|step| home.run(step, moving))
        .collect();
    if let Some(mut holder) = holder {
        drop(holder.stdin.take());
        holder.wait().unwrap();
    }
    let files = home.files(moving);
    let rows: Vec<_> = case
        .queries
        .iter()
        .map(|(path, text)| home.query(path, text))
        .collect();
    json!({"name": case.name, "runs": runs, "files": files, "rows": rows})
}

fn compare(cases: &str, answers: &str) {
    let cases: Vec<Case> = serde_json::from_str(cases).unwrap();
    let answers: Vec<Value> = serde_json::from_str(answers).unwrap();
    assert_eq!(cases.len(), answers.len());
    let only = std::env::var("FERRMES_CASE").unwrap_or_default();
    let moving = Moving::new();
    let next = AtomicUsize::new(0);
    let differences = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                while let Some(case) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if !case.name.contains(&only) {
                        continue;
                    }
                    let expected = answers.iter().find(|answer| answer["name"] == case.name);
                    let expected = expected.expect("Hermes has no answer for this case");
                    let found = answer(case, &moving);
                    let config = Config::new(CompareMode::Strict);
                    if let Err(text) = assert_json_matches_no_panic(&found, expected, config) {
                        differences
                            .lock()
                            .unwrap()
                            .push(format!("{}:\n{text}", case.name));
                    }
                }
            });
        }
    });
    let differences = differences.into_inner().unwrap();
    assert!(differences.is_empty(), "{}", differences.join("\n\n"));
}

macro_rules! compare {
    ($name:ident, $file:literal) => {
        #[test]
        fn $name() {
            compare(
                include_str!(concat!("sessions/", $file, "_cases.json")),
                include_str!(concat!("sessions/", $file, "_answers.json")),
            );
        }
    };
}

compare!(repair_optimize_journal_and_doctor_work_as_in_hermes, "core");
