//! Runs the commands that check, repair and shrink `state.db` on the files of the cases in `tests/sessions`, and compares
//! them with what `test-kit/sessions_cli_oracle.py` saw at Hermes: the text, the exit code, the files and their rows.

mod common;
use common as brand_oracle;

use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs::{self, File, OpenOptions, Permissions},
    io::{BufRead as _, BufReader, Read as _, Seek as _, SeekFrom, Write as _},
    os::{fd::OwnedFd, unix::fs::PermissionsExt as _},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Mutex, RwLock,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use assert_json_diff::{CompareMode, Config, assert_json_matches_no_panic};
use regex::Regex;
use rusqlite::{Connection, types::ValueRef};
use rustix::{
    process::{Pid, Signal, kill_process},
    pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const TABLES: &str = include_str!("../crates/storage/tests/hermes/tables.sql");

/// A new process has the open files of all threads of this test until it is the new program, and the commands count each
/// process that has a store open. So no process starts while a thread makes the files of a case.
static STARTS: RwLock<()> = RwLock::new(());

const LOCKED_FILE: &str = "FERRMES_LOCKED_FILE";

#[derive(Deserialize)]
struct Case {
    name: String,
    setup: Vec<Step>,
    /// A file that another program has open during the runs.
    held: Option<String>,
    /// A file that another program writes to during the runs.
    locked: Option<String>,
    /// These files go away when the other program has its file.
    #[serde(default)]
    removed: Vec<String>,
    /// Folders with a gateway that runs, and more members of its state file.
    #[serde(default)]
    gateways: BTreeMap<String, Value>,
    runs: Vec<Run>,
    #[serde(default)]
    queries: Vec<(String, String)>,
    /// Files whose text the answer has. A name can have `*`.
    #[serde(default)]
    texts: Vec<String>,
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
    /// A symbolic link and its target.
    Link(String, String),
    Bytes(Vec<Value>),
    /// A new file with a write-ahead log that holds all rows.
    Log(String, String),
    /// Bytes in a page of a table: the file, the table, the leaf (-1 is the last) or nothing for the root, the place and the bytes.
    Page(String, String, Option<i64>, u64, String),
    Folder(String),
    Mode(String, String),
}

#[derive(Deserialize)]
struct Run {
    args: Vec<String>,
    #[serde(default)]
    stdin: String,
    /// The person types `stdin` on a terminal. There, U+0004 is Ctrl-D.
    #[serde(default)]
    terminal: bool,
    #[serde(default)]
    env: BTreeMap<String, String>,
    /// Ctrl-C comes after this text.
    interrupt: Option<String>,
    /// The person sees the text on a terminal.
    #[serde(default)]
    screen: bool,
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
            (r#""mtime_ns": \d+"#, r#""mtime_ns": "<time>""#),
            (r#"_free_bytes": \d+"#, r#"_free_bytes": "<free>""#),
            (r"\(pid \d+\)", "(pid <pid>)"),
            (r#"(total_size"|\.db"): \d+"#, "$1: <size>"),
            // After the first step, the time of a step decides the size of the next one, and so the numbers in these lines.
            (
                r"\r  Reclaiming old index: [^\r\n]* ( [1-9]|[1-9]\d)% [^\r\n]*",
                "",
            ),
            (r"\r  Rebuilding index:  [5-9]\d% [^\r\n]*", ""),
            // One line for each second.
            (r"(\r  Compacting database [^\r\n]*)+", "$1"),
            // The second snapshot of one second has a number.
            (r"-repair-profiles-\d+", "-repair-profiles"),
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
        let _no_start = STARTS.read().unwrap();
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
                Step::Link(path, target) => {
                    std::os::unix::fs::symlink(target, folder.join(path)).unwrap();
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
                Step::Log(path, text) => make_log(&folder.join(path), text),
                Step::Page(path, table, leaf, place, bytes) => {
                    write_in_page(&folder.join(path), table, *leaf, *place, &from_hex(bytes));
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
        let environment = step
            .env
            .iter()
            .map(|(name, value)| (name, value.replace("<home>", shown_home)));
        let terminal = step.terminal.then(open_terminal);
        let mut program = Command::new(env!("CARGO_BIN_EXE_ferrmes"));
        program
            .args(arguments)
            .current_dir(&home)
            .env_clear()
            .env("HOME", home.parent().unwrap())
            .env("HERMES_HOME", &home)
            .env("PATH", std::env::var_os("PATH").unwrap())
            .envs(environment)
            .stdin(terminal.as_ref().map_or_else(Stdio::piped, |(_, theirs)| {
                theirs.try_clone().unwrap().into()
            }))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let screen = step.screen.then(|| {
            let (ours, theirs) = open_terminal();
            program.stdout(theirs);
            ours
        });
        let mut program = {
            // This `Command` has the side of the program open. The text ends when all have closed it.
            let mut command = program;
            start(&mut command)
        };
        let stdin = program.stdin.take();
        let mut start = Vec::new();
        if let Some(text) = &step.interrupt {
            let stdout = program.stdout.as_mut().unwrap();
            while !String::from_utf8_lossy(&start).contains(text) {
                let mut byte = [0];
                assert_eq!(stdout.read(&mut byte).unwrap(), 1, "{start:?}");
                start.extend(byte);
            }
            kill_process(Pid::from_child(&program), Signal::INT).unwrap();
        } else if let Some((ours, _)) = &terminal {
            rustix::io::write(ours, step.stdin.as_bytes()).unwrap();
        } else {
            // A command that asks nothing can end before it reads.
            stdin.unwrap().write_all(step.stdin.as_bytes()).ok();
        }
        // A program that fills one of its outputs waits until somebody reads it, so both are read at the same time.
        let screen = screen.map(|screen| {
            thread::spawn(move || {
                let mut text = Vec::new();
                // Linux gives an error, and not an end, when nobody has the other side of a terminal.
                File::from(screen).read_to_end(&mut text).ok();
                text
            })
        });
        let end = program.wait_with_output().unwrap();
        start.extend(end.stdout);
        start.extend(screen.map_or_else(Vec::new, |text| text.join().unwrap()));
        let lines = |text: Vec<u8>| self.shown(&String::from_utf8(text).unwrap(), moving);
        Ended {
            code: end.status.code().unwrap_or(-1),
            stdout: lines(start),
            stderr: lines(end.stderr),
        }
    }

    fn shown(&self, text: &str, moving: &Moving) -> Vec<String> {
        let home = self.path();
        let text = text.replace(home.parent().unwrap().to_str().unwrap(), "<user>");
        split_lines(&moving.hide(&text))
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
                let is_of_a_store = [".db", "recovered", "voice_mode", "sessions.json"]
                    .iter()
                    .any(|part| name.contains(part));
                if is_of_a_store && path.is_file() && !name.starts_with("logs/") {
                    let mode = path.metadata().unwrap().permissions().mode() & 0o777;
                    found.insert(moving.hide(name), format!("{mode:o}"));
                }
            }
        }
        found
    }

    /// `Path.glob` of Python, with one `*` in each part.
    fn find(&self, pattern: &str) -> Vec<PathBuf> {
        let mut found = vec![self.path()];
        for part in pattern.split('/') {
            let Some((start, end)) = part.split_once('*') else {
                found = found.iter().map(|path| path.join(part)).collect();
                continue;
            };
            let entries = found.iter().filter_map(|path| fs::read_dir(path).ok());
            let paths = entries.flatten().map(|entry| entry.unwrap().path());
            found = paths
                .filter(|path| {
                    let name = path.file_name().unwrap().to_str().unwrap();
                    name.starts_with(start) && name.ends_with(end)
                })
                .collect();
        }
        found.retain(|path| path.exists());
        found.sort();
        found
    }

    fn text(&self, path: &Path, moving: &Moving) -> String {
        let user = self.user.path().canonicalize().unwrap();
        let text = fs::read_to_string(path).unwrap();
        moving.hide(&text.replace(user.to_str().unwrap(), "<user>"))
    }

    /// A process that looks like the gateway of the home in this folder, until its input ends.
    fn start_gateway(&self, name: &str, more: &Value) -> Child {
        let folder = self.path().join(name);
        let program = self.user.path().canonicalize().unwrap().join("hermes");
        fs::write(&program, "echo\nread -r end\nexit 0\n").unwrap();
        let mut words = vec![program.to_str().unwrap()];
        if let Some((_, profile)) = name.rsplit_once('/') {
            words.extend(["--profile", profile]);
        }
        words.extend(["gateway", "run"]);
        let mut process = start(
            Command::new("sh")
                .args(&words)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped()),
        );
        // `spawn` can return a moment before the system knows the new command. The line comes after that.
        let mut line = [0];
        let output = process.stdout.as_mut().unwrap();
        output.read_exact(&mut line).unwrap();
        let stat = fs::read_to_string(format!("/proc/{}/stat", process.id())).unwrap();
        let started_at = stat.rsplit_once(')').unwrap().1.split_whitespace().nth(19);
        let started_at: u64 = started_at.unwrap().parse().unwrap();
        let mut record = json!({
            "pid": process.id(), "start_time": started_at, "kind": "hermes-gateway", "argv": words,
            "hermes_home": folder, "gateway_state": "running",
        });
        let members = record.as_object_mut().unwrap();
        members.extend(more.as_object().unwrap().clone());
        fs::write(folder.join("gateway_state.json"), record.to_string()).unwrap();
        process
    }

    fn query(&self, name: &str, text: &str) -> Value {
        let files = self.find(name);
        let [path] = files.as_slice() else {
            panic!("{name}: {files:?}")
        };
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

/// The SQLite of the recorded answers does not check foreign keys unless a case asks for it.
fn open(path: &Path) -> Connection {
    let conn = Connection::open(path).unwrap();
    conn.pragma_update(None, "foreign_keys", false).unwrap();
    conn
}

fn sql(path: &Path, text: &str) {
    let conn = open(path);
    conn.execute_batch(text).unwrap();
}

fn make_log(path: &Path, text: &str) {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("log.db");
    let conn = open(&source);
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    conn.execute_batch(text).unwrap();
    for suffix in ["", "-wal"] {
        let with_suffix = |path: &Path| format!("{}{suffix}", path.display());
        fs::copy(with_suffix(&source), with_suffix(path)).unwrap();
    }
}

fn write_in_page(path: &Path, table: &str, leaf: Option<i64>, place: u64, bytes: &[u8]) {
    let root: u64 = Connection::open(path)
        .unwrap()
        .query_row(
            "SELECT rootpage FROM sqlite_schema WHERE name = ?",
            [table],
            |row| row.get(0),
        )
        .unwrap();
    let file = fs::read(path).unwrap();
    let number = |bytes: &[u8]| {
        bytes
            .iter()
            .fold(0, |sum, byte| sum << 8 | u64::from(*byte))
    };
    let size = number(&file[16..18]);
    let page = leaf.map_or(root, |leaf| {
        let page = &file[usize::try_from((root - 1) * size).unwrap()..];
        assert_eq!(page[0], 5, "each page under the root must be a leaf");
        let cells = page[12..]
            .chunks(2)
            .take(number(&page[3..5]).try_into().unwrap());
        let places: Vec<_> = cells
            .map(|cell| usize::try_from(number(cell)).unwrap())
            .chain([8])
            .collect();
        let last = i64::try_from(places.len()).unwrap();
        assert!(leaf < last, "the table has only {last} leaves");
        let child = places[usize::try_from(leaf.rem_euclid(last)).unwrap()];
        number(&page[child..child + 4])
    });
    let mut file = OpenOptions::new().write(true).open(path).unwrap();
    file.seek(SeekFrom::Start((page - 1) * size + place))
        .unwrap();
    file.write_all(bytes).unwrap();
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

/// Both sides of a new terminal, first the one of the person.
fn open_terminal() -> (OwnedFd, File) {
    let ours = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
    grantpt(&ours).unwrap();
    unlockpt(&ours).unwrap();
    let path = ptsname(&ours, Vec::new()).unwrap().into_string().unwrap();
    let theirs = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .unwrap();
    (ours, theirs)
}

fn start(program: &mut Command) -> Child {
    let _no_open_store = STARTS.write().unwrap();
    program.spawn().unwrap()
}

/// A program that has the file open until its input ends.
fn hold(path: &Path) -> Child {
    let _no_open_store = STARTS.write().unwrap();
    Command::new("cat")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(File::open(path).unwrap())
        .spawn()
        .unwrap()
}

/// A program that writes to the file until its input ends: this test program, with only `another_program_writes`.
fn lock(path: &Path) -> Child {
    let mut program = start(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "another_program_writes", "--ignored"])
            .arg("--nocapture")
            .env(LOCKED_FILE, path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped()),
    );
    let output = BufReader::new(program.stdout.as_mut().unwrap());
    let mut lines = output.lines().map(Result::unwrap);
    assert!(lines.any(|line| line.ends_with("it has the lock")));
    program
}

#[test]
#[ignore = "the cases with `locked` start it as another program"]
fn another_program_writes() {
    let Some(path) = std::env::var_os(LOCKED_FILE) else {
        return;
    };
    let conn = open(Path::new(&path));
    conn.execute_batch("BEGIN EXCLUSIVE").unwrap();
    println!("it has the lock");
    std::io::stdin().read_to_end(&mut Vec::new()).unwrap();
}

fn answer(case: &Case, moving: &Moving) -> Value {
    let home = Home::make(&case.setup);
    let writer = case
        .locked
        .as_ref()
        .map(|name| lock(&home.path().join(name)));
    let gateways = case.gateways.iter();
    let gateways: Vec<_> = gateways
        .map(|(name, more)| home.start_gateway(name, more))
        .collect();
    let holder = case.held.as_ref().map(|name| hold(&home.path().join(name)));
    for name in &case.removed {
        fs::remove_file(home.path().join(name)).unwrap();
    }
    let runs: Vec<_> = case
        .runs
        .iter()
        .map(|step| home.run(step, moving))
        .collect();
    for mut holder in writer.into_iter().chain(holder).chain(gateways) {
        drop(holder.stdin.take());
        holder.wait().unwrap();
    }
    let files = home.files(moving);
    let rows: Vec<_> = case
        .queries
        .iter()
        .map(|(path, text)| home.query(path, text))
        .collect();
    let texts: Vec<Vec<_>> = case
        .texts
        .iter()
        .map(|name| {
            let files = home.find(name).into_iter();
            files.map(|path| home.text(&path, moving)).collect()
        })
        .collect();
    json!({"name": case.name, "runs": runs, "files": files, "texts": texts, "rows": rows})
}

fn compare(cases: &str, answers: &str) {
    let cases: Vec<Case> = serde_json::from_str(cases).unwrap();
    let answers: Vec<Value> = serde_json::from_str(answers).unwrap();
    assert_eq!(cases.len(), answers.len());
    let only = std::env::var("FERRMES_CASE").unwrap_or_default();
    // The saved answers have the rights of new files. This is the value in the script for Hermes.
    rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o002));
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
                    let mut expected = brand_oracle::apply_json(
                        expected.expect("Hermes has no answer for this case").clone(),
                    );
                    // Recovery guide docs URL line removed under ferrmes-mma.48.
                    if let Some(runs) = expected.get_mut("runs").and_then(Value::as_array_mut) {
                        for run in runs {
                            if let Some(lines) = run.get_mut("stdout").and_then(Value::as_array_mut)
                            {
                                lines.retain(|line| {
                                    line.as_str()
                                        != Some(
                                            "Recovery guide: https://hermes-agent.nousresearch.com/docs/user-guide/session-storage-recovery",
                                        )
                                });
                            }
                        }
                    }
                    let found = answer(case, &moving);
                    let config = Config::new(CompareMode::Strict);
                    if let Err(text) = assert_json_matches_no_panic(&found, &expected, config) {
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
compare!(recover_works_as_in_hermes, "recover");

compare!(rare_states_of_the_file_work_as_in_hermes, "rare");
compare!(
    chats_find_their_profile_their_place_and_their_text_as_in_hermes,
    "profiles"
);

/// A new home with a file of many messages, so that its work takes some time.
fn home_with_many_messages(name: &str) -> Vec<Step> {
    let rows = "INSERT INTO sessions (id, source, started_at) VALUES ('s', 'cli', 1);
        WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 20000)
        INSERT INTO messages (session_id, role, content, timestamp)
        SELECT 's', 'user', 'word' || i || ' and more words of a chat', i FROM n;";
    vec![
        Step::Tables(name.to_owned()),
        Step::Sql(name.to_owned(), rows.to_owned()),
    ]
}

/// The exit code and the text of a command. Ctrl-C comes after the text in `interrupt`.
fn end_of(home: &Home, args: &[&str], interrupt: Option<&str>) -> (i32, String) {
    let step = Run {
        args: args.iter().map(ToString::to_string).collect(),
        stdin: String::new(),
        terminal: false,
        screen: false,
        env: BTreeMap::new(),
        interrupt: interrupt.map(str::to_owned),
    };
    let end = home.run(&step, &Moving::new());
    (end.code, end.stdout.join("\n"))
}

/// `_cmd_optimize_storage` of Hermes catches `KeyboardInterrupt` and says how to go on. Hermes sometimes loses a Ctrl-C at
/// this moment, so there is no saved answer.
#[test]
fn ctrl_c_ends_the_new_search_index_and_another_run_goes_on() {
    let mut steps = home_with_many_messages("state.db");
    steps.push(Step::Old(vec![
        "no_index".to_owned(),
        "inline_index".to_owned(),
    ]));
    let version = "INSERT INTO schema_version VALUES (22)";
    steps.push(Step::Sql("state.db".to_owned(), version.to_owned()));
    let home = Home::make(&steps);
    let command = ["sessions", "optimize-storage", "-y", "--no-vacuum"];
    let (code, text) = end_of(&home, &command, Some("Optimizing search-index storage…"));
    assert_eq!(code, 130, "{text}");
    let last = text.lines().last();
    assert_eq!(
        last,
        Some("Interrupted — no data was lost; re-run to resume.")
    );
    let (code, text) = end_of(&home, &command, None);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("✓ Search index optimized."), "{text}");
}

/// `recover_session_database` of Hermes makes its private copy in a `TemporaryDirectory`, which also goes away after a
/// `KeyboardInterrupt`.
#[test]
fn ctrl_c_ends_a_recovery_and_its_private_copy_goes_away() {
    let mut steps = home_with_many_messages("damaged.db");
    steps.push(Step::Folder("work".to_owned()));
    let home = Home::make(&steps);
    let command = "sessions recover --source <home>/damaged.db --output <home>/recovered.db --work-dir <home>/work \
                   --chunk-size 100";
    let command: Vec<_> = command.split(' ').collect();
    let (code, text) = end_of(&home, &command, Some("  messages: "));
    assert_eq!(code, 130, "{text}");
    let left: Vec<_> = fs::read_dir(home.path().join("work")).unwrap().collect();
    assert!(left.is_empty(), "{left:?}");
}
