//! Does the cases of `file_cases.json`, `upgrade_cases.json` and `search_cases.json` in `tests/hermes`, and compares them with what Hermes did:
//! `test-kit/store_oracle.py` has the other side.
//!
//! Some lines and some repairs happen one time for each program. So each case runs in a program of its own: this test
//! program starts itself again.

mod dump;
mod random;
mod search;

use std::{
    collections::HashMap,
    env,
    ffi::OsString,
    fs::{self, File, OpenOptions, Permissions},
    io::{self, Seek, SeekFrom, Write},
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::{PermissionsExt, symlink},
    },
    path::{Path, PathBuf},
    process::Child,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

use assert_json_diff::{CompareMode, Config, assert_json_matches_no_panic};
use ferrmes_types::{NewSession, SessionId, Source, UserMessage};
use nix::{sys::stat::Mode, unistd::mkfifo};
use regex::Regex;
use rusqlite::{Connection, ffi, types::ValueRef};
use serde_json::{Map, Value, json};

use super::{holder::Writer, open::WAIT_TO_OPEN, write::WAIT_TO_WRITE};

use crate::{
    DatabaseSettings, FileSize, Reader, Renewal, Store, StoreError, StoreOptions, Unfinished,
    error::{
        SqliteProblem, is_file_damage, is_index_damage, is_lock, is_schema_damage, sqlite_problem,
    },
    holders::can_be_hermes_on,
    journal::set_synchronous,
    options::ConfiguredJournal,
    repair::{self, Health},
    search_index::lock_rebuild,
    testing::{
        Log, answers_of_hermes, is_alone, name_in_hermes, open_in_other_program, shown_error,
        this_program, work_in_other_program, work_succeeded,
    },
};

/// The cases, and the answers of Hermes.
struct SavedList {
    /// Its name in the answers from macOS.
    name: &'static str,
    cases: &'static str,
    answers: &'static str,
}

const FILES: SavedList = SavedList {
    cases: include_str!("../../tests/hermes/file_cases.json"),
    answers: include_str!("../../tests/hermes/file_answers.json"),
    name: "file",
};
/// The files of an older Hermes.
const UPGRADES: SavedList = SavedList {
    cases: include_str!("../../tests/hermes/upgrade_cases.json"),
    answers: include_str!("../../tests/hermes/upgrade_answers.json"),
    name: "upgrade",
};
/// `search_messages` of Hermes.
const SEARCHES: SavedList = SavedList {
    cases: include_str!("../../tests/hermes/search_cases.json"),
    answers: include_str!("../../tests/hermes/search_answers.json"),
    name: "search",
};
/// The file with the case for the new program.
const CASE: &str = "FERRMES_FILE_CASE";
/// The new program opens the store that all its parts share.
const SHARED: &str = "FERRMES_SHARED_STORE";

#[test]
fn both_generations_survive_writer_exit() -> Result<(), Box<dyn std::error::Error>> {
    use std::{
        io::{BufRead, BufReader, stdin},
        process::Stdio,
    };

    const LOSS: &str = "FERRMES_SIDECAR_LOSS";
    if let Ok(loss) = env::var(LOSS) {
        let mut store = Store::open_alone(Path::new("state.db"), StoreOptions::default())?;
        let session = |name: &str| {
            NewSession::new(SessionId::new(name).unwrap(), Source::new("cli").unwrap())
        };
        store.create_session(&session("base"))?;
        store.with_conn(|conn| conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)"))?;
        store.create_session(&session("retired"))?;
        for name in ["state.db-wal", "state.db-shm"] {
            if loss == "rename" {
                fs::rename(name, format!("{name}.old"))?;
            } else {
                fs::remove_file(name)?;
            }
        }
        assert!(matches!(
            store.create_session(&session("refused")),
            Err(StoreError::LogLost)
        ));
        println!("captured");
        stdin().read_line(&mut String::new())?;
        store.close().unwrap();
        return Ok(());
    }

    for loss in ["unlink", "rename"] {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        let mut writer = this_program("store::file_cases::both_generations_survive_writer_exit")
            .env(LOSS, loss)
            .current_dir(home.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut output = BufReader::new(writer.stdout.take().unwrap());
        assert!(
            (&mut output)
                .lines()
                .any(|line| line.unwrap().ends_with("captured"))
        );
        let saved = saved_log(home.path());
        let manifest: Value = serde_json::from_slice(&fs::read(saved.join("manifest.json"))?)?;
        assert_eq!(manifest["trigger"], "halt");
        let live = Connection::open(&path)?;
        live.execute_batch(
            "INSERT INTO sessions (id, source, started_at) VALUES ('new', 'cli', 1)",
        )?;
        let busy: i64 = live.query_one("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))?;
        assert_eq!(busy, 0);
        drop(live);
        drop(writer.stdin.take());
        assert!(writer.wait()?.success());

        for (database, expected) in [(saved.join("state.db"), "retired"), (path, "new")] {
            let conn = Connection::open(database)?;
            let integrity: String =
                conn.query_one("PRAGMA integrity_check", [], |row| row.get(0))?;
            assert_eq!(integrity, "ok");
            let rows = conn
                .prepare("SELECT id FROM sessions ORDER BY id")?
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            assert_eq!(rows, ["base", expected]);
        }
    }
    Ok(())
}

#[test]
fn each_file_case_ends_as_in_hermes() {
    compare_with_hermes("each_file_case_ends_as_in_hermes", &FILES);
}

#[test]
fn each_file_of_an_older_hermes_gets_the_new_form_as_in_hermes() {
    compare_with_hermes(
        "each_file_of_an_older_hermes_gets_the_new_form_as_in_hermes",
        &UPGRADES,
    );
}

/// The rules, with the cases that check them:
///
/// - SIDX-006: "a new store has the newest index".
/// - SIDX-008: "the indexes fit the messages after each change", "the indexes made again have the same rows".
/// - SRCH-017: "Chinese text in the result of a tool".
/// - SRCH-018: "long results of tools are in the index only with their start", "the indexes made again have the same
///   rows", "the search indexes of an old file".
/// - SRCH-019: "the index for parts of words leaves out timed jobs and helper chats", "the indexes made again have the
///   same rows", both cases with "the older index for parts of words gets the present form".
/// - SRCH-STORE-001: all cases.
#[test]
fn each_search_finds_the_same_as_in_hermes() {
    compare_with_hermes("each_search_finds_the_same_as_in_hermes", &SEARCHES);
}

/// The last user of a shared store gets the error of the close, and can try again: `release_or_close` in
/// `persistence/sqlite/_registry.py` of Hermes calls the same close.
#[test]
fn the_last_user_of_a_shared_store_can_close_it_again_after_an_error() {
    if rustix::process::geteuid().is_root() {
        return;
    }
    let parse = |text| serde_json::from_str::<Vec<Value>>(text).unwrap();
    let mut cases = parse(FILES.cases).into_iter().zip(parse(FILES.answers));
    let (case, of_hermes) = cases
        .find(|(case, _)| case["name"] == "a lost log that cannot be saved")
        .unwrap();
    assert_eq!(
        run_in_new_program(&case, true),
        crate::testing::apply_brand_file_case(of_hermes)
    );
}

fn compare_with_hermes(test: &str, cases: &SavedList) {
    // This starts hundreds of programs.
    if !is_alone(&format!("store::file_cases::{test}")) {
        return;
    }
    let SavedList {
        cases,
        answers,
        name,
    } = cases;
    let cases: Vec<Value> = serde_json::from_str(cases).unwrap();
    let names = cases.iter().map(|case| case["name"].as_str().unwrap());
    let answers = answers_of_hermes(name, answers, names);
    // This user can write to each file, so the cases about rights end in another way.
    let is_root = rustix::process::geteuid().is_root();
    let skipped: Vec<_> = cases
        .iter()
        .map(|case| {
            // The disk of a Mac refuses a name with an unknown byte.
            let has_no_name = cfg!(target_os = "macos") && case.get("home").is_some();
            let mut steps = case["steps"].as_array().unwrap().iter();
            has_no_name || (is_root && steps.any(|step| step.get("rights").is_some()))
        })
        .collect();
    if is_root {
        let names: Vec<_> = answers
            .iter()
            .zip(&skipped)
            .filter(|(_, skip)| **skip)
            .map(|(answer, _)| answer["name"].as_str().unwrap())
            .collect();
        writeln!(
            std::io::stderr(),
            "Skipped permission cases as root: {}",
            names.join(", ")
        )
        .unwrap();
    }
    let next = AtomicUsize::new(0);
    let differences = Mutex::new(Vec::new());
    let programs = thread::available_parallelism()
        .map_or(2, usize::from)
        .min(8);
    thread::scope(|scope| {
        for _ in 0..programs {
            scope.spawn(|| {
                while let Some((number, of_hermes)) = {
                    let number = next.fetch_add(1, Ordering::Relaxed);
                    answers.get(number).map(|answer| (number, answer))
                } {
                    if skipped[number] {
                        continue;
                    }
                    let of_rust = run_in_new_program(&cases[number], false);
                    let strict = Config::new(CompareMode::Strict);
                    if let Err(difference) =
                        assert_json_matches_no_panic(&of_rust, of_hermes, strict)
                    {
                        differences.lock().unwrap().push(format!(
                            "# {} (left: Rust, right: Hermes)\n{difference}",
                            of_hermes["name"]
                        ));
                    }
                }
            });
        }
    });
    let differences = differences.into_inner().unwrap();
    assert!(differences.is_empty(), "{}", differences.join("\n\n"));
}

fn run_in_new_program(case: &Value, is_shared: bool) -> Value {
    let folder = tempfile::tempdir().unwrap();
    // On macOS the temporary folder is behind a link.
    let root = folder.path().canonicalize().unwrap();
    let temporary = root.join("outside-tmp");
    fs::create_dir(&temporary).unwrap();
    // A case can be too long for the environment of a program.
    fs::write(folder.path().join("case.json"), case.to_string()).unwrap();
    let mut program = this_program("store::file_cases::one_case");
    if is_shared {
        program.env(SHARED, "1");
    }
    let done = program
        .env(CASE, "case.json")
        .env("HOME", &root)
        .env("HERMES_HOME", home_of(case, &root))
        // Hermes has no such setting, and neither has this package.
        .env("HERMES_JOURNAL_MODE", "delete")
        .env("TMPDIR", temporary)
        .current_dir(folder.path())
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{case}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
    let answer = fs::read(folder.path().join("answer.json")).unwrap();
    SameInEachRun::new(root.to_str().unwrap()).change(serde_json::from_slice(&answer).unwrap())
}

/// The work of the new program.
#[test]
fn one_case() {
    let Some(case) = env::var_os(CASE) else {
        return;
    };
    let case: Value = serde_json::from_slice(&fs::read(case).unwrap()).unwrap();
    rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o022));
    let folder = env::current_dir().unwrap().canonicalize().unwrap();
    let home = home_of(&case, &folder);
    fs::create_dir(&home).unwrap();
    let log = Log::start();

    let mut run = Run {
        home,
        stores: HashMap::new(),
        readers: HashMap::new(),
        clock: 1.7e9,
        connections: HashMap::new(),
        locks: HashMap::new(),
        programs: HashMap::new(),
        pids: Vec::new(),
        last_backup: None,
    };
    let steps = case["steps"].as_array().unwrap();
    let results: Vec<Value> = steps
        .iter()
        .map(|step| {
            let (verb, value) = step.as_object().unwrap().iter().next().unwrap();
            run.step(verb, value)
                .unwrap_or_else(|error| shown_error(&error))
        })
        .collect();
    let mut lines = log.lines();
    for (pid, name) in &run.pids {
        let pid = Regex::new(&format!(r"\b{pid}\b")).unwrap();
        for line in &mut lines {
            *line = pid.replace_all(line, format!("PID_OF_{name}")).into_owned();
        }
    }
    let answer = json!({"name": case["name"], "results": results, "log": lines});
    fs::write(folder.join("answer.json"), answer.to_string()).unwrap();
}

/// The home of a case. In its name, `\xff` stands for a byte that is no UTF-8.
fn home_of(case: &Value, folder: &Path) -> PathBuf {
    let name = case["home"].as_str().unwrap_or("home").as_bytes();
    let mut path = folder.as_os_str().as_bytes().to_vec();
    path.push(b'/');
    let mut rest = name;
    while let Some(place) = rest.windows(4).position(|part| part == br"\xff") {
        path.extend(&rest[..place]);
        path.push(0xFF);
        rest = &rest[place + 4..];
    }
    path.extend(rest);
    OsString::from_vec(path).into()
}

struct Run {
    home: PathBuf,
    stores: HashMap<String, Store>,
    readers: HashMap<String, Reader>,
    /// The time of the last message that a case wrote by itself.
    clock: f64,
    connections: HashMap<String, Connection>,
    locks: HashMap<String, File>,
    programs: HashMap<String, Child>,
    /// The number of each program that ran, and its name in the case.
    pids: Vec<(u32, String)>,
    last_backup: Option<PathBuf>,
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

impl Run {
    fn path(&self, name: &str) -> PathBuf {
        if name.starts_with("outside") {
            self.home.with_file_name(name)
        } else {
            self.home.join(name)
        }
    }

    fn options(&self) -> StoreOptions {
        let config = fs::read_to_string(self.path("config.yaml")).unwrap_or_default();
        StoreOptions {
            profile: Some("default".to_owned()),
            home: Some(self.home.clone()),
            database: DatabaseSettings::from_config(&config, |text| text),
            opened_by: None,
        }
    }

    fn store(&mut self, name: &Value) -> &mut Store {
        self.stores.get_mut(text(name)).unwrap()
    }

    #[expect(clippy::too_many_lines, reason = "one short arm for each kind of step")]
    fn step(&mut self, verb: &str, value: &Value) -> Result<Value, StoreError> {
        const FOR_AN_OPEN_STORE: [&str; 11] = [
            "close",
            "create",
            "append",
            "read",
            "pragmas",
            "merge",
            "retry_index",
            "write_for",
            "optimize",
            "optimize_available",
            "search",
        ];
        if FOR_AN_OPEN_STORE.contains(&verb) {
            let name = text(value.get(0).unwrap_or(value));
            if !self.stores.contains_key(name) && !self.readers.contains_key(name) {
                return Ok(json!({"error": "KeyError", "text": format!("'{name}'")}));
            }
        }
        match verb {
            "can_fail" => {
                let (verb, value) = value.as_object().unwrap().iter().next().unwrap();
                return Ok(self.step(verb, value).is_ok().into());
            }
            "open" => {
                let name = value.get(0).unwrap_or(value);
                let file = value.get(1).map_or("state.db", text);
                let open = if env::var_os(SHARED).is_some() {
                    Store::open
                } else {
                    Store::open_alone
                };
                let store = open(&self.path(file), self.options())?;
                self.stores.insert(text(name).to_owned(), store);
            }
            "open_here" => {
                env::set_current_dir(&self.home).unwrap();
                let store = Store::open_alone(Path::new("state.db"), self.options())?;
                self.stores.insert(text(value).to_owned(), store);
            }
            "open_for" => {
                let wait = Duration::from_secs(value[1].as_u64().unwrap());
                let store = Store::open_alone_for(wait, &self.path("state.db"), self.options())?;
                self.stores.insert(text(&value[0]).to_owned(), store);
            }
            "open_read" => self.open_read(value)?,
            "close" if self.readers.remove(text(value)).is_some() => {}
            "close" => {
                let store = self.stores.remove(text(value)).unwrap();
                if let Err((store, error)) = store.close() {
                    self.stores.insert(text(value).to_owned(), *store);
                    return Err(error);
                }
            }
            "create" => {
                let id = SessionId::new(text(&value[1])).unwrap();
                let session = NewSession::new(id, Source::new("cli").unwrap());
                self.store(&value[0]).create_session(&session)?;
            }
            "chat" => self.chat(value)?,
            "search" => return Ok(self.search(value)),
            "append" => {
                let id = SessionId::new(text(&value[1])).unwrap();
                let message = UserMessage::new(text(&value[2])).into();
                for _ in 0..value.get(3).map_or(1, |count| count.as_u64().unwrap()) {
                    self.store(&value[0]).append(&id, &message)?;
                }
            }
            "read" => {
                return self.store(&value[0]).read(|conn| {
                    let contents = conn
                        .prepare("SELECT content FROM messages WHERE session_id = ? ORDER BY id")?
                        .query_map([text(&value[1])], |row| Ok(cell(row.get_ref(0)?)))?
                        .collect::<Result<Vec<_>, _>>()?;
                    Ok(contents.into())
                });
            }
            "pragmas" => {
                let names = value.as_array().unwrap();
                let values = self.store(&names[0]).with_conn(|conn| {
                    let read = |name| {
                        conn.pragma_query_value(None, text(name), |row| Ok(cell(row.get_ref(0)?)))
                    };
                    names[1..].iter().map(read).collect::<Result<Vec<_>, _>>()
                });
                return Ok(values?.into());
            }
            "merge" => {
                return self.store(value).with_writer(|Writer { conn, state }| {
                    let before = conn.total_changes();
                    state.index.merge(conn);
                    Ok((conn.total_changes() - before).into())
                });
            }
            "is_journal_chosen" => {
                return Ok((self.options().database.journal != ConfiguredJournal::Unset).into());
            }
            "retry_index" => return Ok(self.store(value).retry_search_index().into()),
            "repair" => {
                return Ok(repair::repair(&self.path("state.db"), &self.options()).into());
            }
            "repair_for" => {
                let wait = Duration::from_secs(value.as_u64().unwrap());
                return Ok(
                    repair::repair_for(wait, &self.path("state.db"), &self.options(), true)
                        .strategy
                        .is_some()
                        .into(),
                );
            }
            "backup" => {
                return Ok(match repair::save_backup(&self.path("state.db")) {
                    Ok(path) => {
                        let last = self.last_backup.replace(path.clone());
                        json!([last == Some(path), null])
                    }
                    Err(reason) => {
                        self.last_backup = None;
                        json!([null, reason])
                    }
                });
            }
            "mark" => return Ok(repair::fingerprint(&self.path(text(value))).into()),
            "space" => {
                let [total, free] = [0, 1].map(|place| value[place].as_u64().unwrap());
                return Ok(json!(repair::space_problems(
                    &self.path("state.db"),
                    total,
                    free
                )));
            }
            "lock_index" => {
                let wait = Duration::from_secs(value.as_u64().unwrap());
                return Ok(lock_rebuild(&self.path("state.db"), wait).is_some().into());
            }
            "programs" => {
                let programs: Vec<_> = (0..value[1].as_u64().unwrap())
                    .map(|_| work_in_other_program(&self.path("state.db"), text(&value[0])))
                    .collect();
                let outputs = programs.into_iter().map(work_succeeded);
                return Ok(outputs.collect::<Vec<_>>().into());
            }
            "synchronous_on_macos" => {
                let conn = Connection::open_in_memory()?;
                let setting = ferrmes_yaml::Yaml::Text(text(value).to_owned());
                set_synchronous(&conn, "state.db", &setting, true)?;
                return Ok(
                    conn.pragma_query_value(None, "synchronous", |row| Ok(cell(row.get_ref(0)?)))?
                );
            }
            "restore_journal" => {
                let path = self.path("state.db");
                let conn = Connection::open(&path)?;
                conn.busy_timeout(Duration::ZERO)?;
                repair::restore_journal(&path, &self.options(), None, &conn);
            }
            "saved_messages" => {
                let folder = saved_log(&self.home);
                let conn = Connection::open(folder.join("state.db"))?;
                let mut query = conn.prepare("SELECT content FROM messages ORDER BY id")?;
                let contents = query.query_map([], |row| Ok(cell(row.get_ref(0)?)))?;
                return Ok(contents.collect::<Result<Vec<_>, _>>()?.into());
            }
            "saved_path" => {
                let note = saved_log(&self.home).join("manifest.json");
                let note = fs::read_to_string(note).unwrap();
                let mut lines = note.lines();
                return Ok(lines.find(|line| line.starts_with("  \"database\"")).into());
            }
            "in_transaction" => {
                let store = self.store(&value[0]);
                store.with_conn(|conn| conn.execute_batch("BEGIN IMMEDIATE"))?;
                if text(&value[1]) == "close" {
                    return self.step("close", &value[0]);
                }
                store.lease()?.holder.copy_log_into_file();
                store.with_conn(|conn| conn.execute_batch("ROLLBACK"))?;
            }
            "kinds" => {
                let answers = value.as_array().unwrap().iter().map(|error| {
                    let code = i32::try_from(error[0].as_i64().unwrap()).unwrap();
                    let error = rusqlite::Error::SqliteFailure(
                        ffi::Error::new(code),
                        Some(text(&error[1]).to_owned()),
                    );
                    json!([
                        is_lock(&error),
                        is_index_damage(&error),
                        is_schema_damage(&error),
                        is_file_damage(&error),
                        sqlite_problem(&error) == SqliteProblem::Damaged,
                        name_in_hermes(sqlite_problem(&error)),
                    ])
                });
                return Ok(answers.collect());
            }
            "read_errors" => {
                let mut runs = 0;
                let result = self.store(&value[0]).read(|_| {
                    runs += 1;
                    if runs <= value[1].as_i64().unwrap() {
                        let code = ffi::Error::new(ffi::SQLITE_IOERR);
                        return Err(rusqlite::Error::SqliteFailure(code, None).into());
                    }
                    Ok(())
                });
                let error = result
                    .err()
                    .map(|error| shown_error(&error)["text"].clone());
                return Ok(json!([runs, error]));
            }
            "write_for" => {
                let wait = Duration::from_secs(value[1].as_u64().unwrap());
                self.store(&value[0]).write_for(wait, |tx| {
                    tx.execute("UPDATE sessions SET title = NULL", [])?;
                    Ok(())
                })?;
            }
            "waits" => {
                let waits = [WAIT_TO_OPEN, WAIT_TO_WRITE];
                return Ok(waits.map(|wait| wait.as_secs_f64()).to_vec().into());
            }
            "is_suspect" => {
                let words = value.as_array().unwrap();
                let database = self.path(text(&words[0]));
                let folder = self.home.parent().unwrap().to_str().unwrap();
                let answers = words[1..].iter().map(|line| {
                    let line = text(line).split(' ');
                    let line: Vec<_> = line.map(|word| word.replace("FOLDER", folder)).collect();
                    Value::from(can_be_hermes_on(&line, &database, Some(&self.home)))
                });
                return Ok(answers.collect());
            }
            "umask" => {
                let mask = rustix::fs::RawMode::from_str_radix(text(value), 8).unwrap();
                rustix::process::umask(rustix::fs::Mode::from_raw_mode(mask));
            }
            "config" => fs::write(self.path("config.yaml"), text(value)).unwrap(),
            "sql" => {
                let mut script = text(&value[1]).to_owned();
                for (name, program) in &self.programs {
                    let pid = program.id().to_string();
                    script = script.replace(&format!("PID_OF_{name}"), &pid);
                }
                without_foreign_keys(&self.path(text(&value[0])))?.execute_batch(&script)?;
            }
            "old" => {
                let conn = without_foreign_keys(&self.path("state.db"))?;
                for name in value.as_array().unwrap() {
                    let folder =
                        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/hermes/old_files");
                    let script = fs::read_to_string(folder.join(format!("{}.sql", text(name))));
                    conn.execute_batch(&script.unwrap())?;
                }
            }
            "dump" => return Ok(dump::dump(&self.path("state.db"))?),
            "optimize_available" => {
                return Ok(self.store(value).can_renew_search_index()?.into());
            }
            "optimize" => {
                let renewal = self.store(&value[0]).renew_search_index(value[1] == true)?;
                return Ok(shown_renewal(renewal));
            }
            "backfill_cwds" => return Ok(self.store(value).fill_editor_folders()?.into()),
            "retag" => {
                let folder = text(&value[1]);
                return Ok(self.store(&value[0]).mark_board_chats(folder)?.into());
            }
            "health" => {
                return Ok(match repair::check(&self.path("state.db")) {
                    Health::Works => "works",
                    Health::Damaged { .. } => "damaged",
                    Health::Unknown(_) => "unknown",
                }
                .into());
            }
            "query" => {
                let conn = Connection::open(self.path(text(&value[0])))?;
                let mut query = conn.prepare(text(&value[1]))?;
                let columns = query.column_count();
                let rows = query.query_map([], |row| {
                    (0..columns)
                        .map(|column| Ok(cell(row.get_ref(column)?)))
                        .collect()
                })?;
                return Ok(rows.collect::<Result<Vec<Value>, _>>()?.into());
            }
            "hold" => {
                let conn = Connection::open(self.path("state.db"))?;
                conn.query_row("SELECT COUNT(*) FROM sqlite_master", [], |_| Ok(()))?;
                conn.execute_batch(text(&value[1]))?;
                if let Some(seconds) = value.get(2) {
                    let time = Duration::from_secs_f64(seconds.as_f64().unwrap());
                    thread::spawn(move || {
                        thread::sleep(time);
                        drop(conn);
                    });
                } else {
                    self.connections.insert(text(&value[0]).to_owned(), conn);
                }
            }
            "program" => {
                let statement = value.get(1).map_or("SELECT 1", text);
                let Some(program) = open_in_other_program(&self.path("state.db"), statement) else {
                    return Ok("refused".into());
                };
                let name = text(value.get(0).unwrap_or(value)).to_owned();
                self.pids.push((program.id(), name.clone()));
                self.programs.insert(name, program);
            }
            "lock_file" => {
                let mut options = OpenOptions::new();
                let options = options.create(true).append(true);
                let mut file = options.open(self.path(text(&value[1]))).unwrap();
                file.set_len(0).unwrap();
                file.write_all(text(&value[2]).as_bytes()).unwrap();
                file.lock().unwrap();
                self.locks.insert(text(&value[0]).to_owned(), file);
            }
            "end" => {
                self.connections.remove(text(value));
                self.locks.remove(text(value));
                if let Some(mut program) = self.programs.remove(text(value)) {
                    drop(program.stdin.take());
                    assert!(program.wait().unwrap().success());
                }
            }
            "write" => {
                let path = self.path(text(&value[0]));
                in_file(&path, fs::write(&path, text(&value[1])))?;
            }
            "write_at" => {
                let place = value[1].as_i64().unwrap();
                write_at(&self.path(text(&value[0])), place, text(&value[2]))?;
            }
            "flip_at" => {
                let path = self.path(text(&value[0]));
                let bytes = in_file(&path, fs::read(&path))?;
                let place = value[1].as_i64().unwrap();
                let byte = bytes.get(usize::try_from(place).unwrap()).unwrap_or(&0);
                let byte = byte ^ u8::from_str_radix(text(&value[2]), 16).unwrap();
                write_at(&path, place, &format!("{byte:02x}"))?;
            }
            "damage" => {
                let path = self.path("state.db");
                let conn = Connection::open(&path)?;
                conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
                let mut page: i64 = conn.query_one(
                    "SELECT rootpage FROM sqlite_master WHERE name = ?",
                    [text(&value[0])],
                    |row| row.get(0),
                )?;
                let size: i64 = conn.pragma_query_value(None, "page_size", |row| row.get(0))?;
                drop(conn);
                if value[1] == "last" {
                    // The first page of a large table has the numbers of the others. Its first byte is 5. A small table
                    // has only one page.
                    let start = usize::try_from((page - 1) * size).unwrap();
                    let bytes = fs::read(&path).unwrap();
                    if bytes[start] == 5 {
                        let number = bytes[start + 8..].first_chunk().unwrap();
                        page = u32::from_be_bytes(*number).into();
                    }
                }
                write_at(&path, (page - 1) * size + 3, "ffffffff")?;
            }
            "text" => return Ok(fs::read_to_string(self.path(text(value))).unwrap().into()),
            "make_folder" => fs::create_dir_all(self.path(text(value))).unwrap(),
            "rename" => {
                let path = self.path(text(&value[0]));
                in_file(&path, fs::rename(&path, self.path(text(&value[1]))))?;
            }
            "copy" => {
                let [from, to] = [0, 1].map(|place| self.path(text(&value[place])));
                let content = in_file(&from, fs::read(&from))?;
                in_file(&to, fs::write(&to, content))?;
            }
            "link" => symlink(self.path(text(&value[1])), self.path(text(&value[0]))).unwrap(),
            "hard_link" => {
                fs::hard_link(self.path(text(&value[1])), self.path(text(&value[0]))).unwrap();
            }
            "pipe" => mkfifo(&self.path(text(value)), Mode::S_IRUSR | Mode::S_IWUSR).unwrap(),
            "manifest" => {
                let text = fs::read_to_string(saved_log(&self.home).join("manifest.json")).unwrap();
                // `serde_json` cannot read half of a pair. The saved answers of Hermes show it as these letters too.
                let text = text.replace("\\udcff", "\\\\udcff");
                let manifest: Map<_, _> = serde_json::from_str(&text).unwrap();
                let names: Vec<_> = manifest.keys().cloned().collect();
                return Ok(json!([names, shape(manifest.into())]));
            }
            "remove" => {
                let path = self.path(text(value));
                in_file(&path, fs::remove_file(&path))?;
            }
            "rights" => {
                let mode = u32::from_str_radix(text(&value[1]), 8).unwrap();
                fs::set_permissions(self.path(text(&value[0])), Permissions::from_mode(mode))
                    .unwrap();
            }
            "files" => return Ok(self.files(text(value))),
            verb => panic!("unknown step {verb}"),
        }
        Ok(Value::Null)
    }

    fn files(&self, folder: &str) -> Value {
        fn add(folder: &Path, start: &str, files: &mut Vec<(String, String)>) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let name = format!("{start}{}", path.file_name().unwrap().display());
                let metadata = path.symlink_metadata().unwrap();
                let rights = metadata.permissions().mode() & 0o777;
                files.push((name.clone(), format!("{rights:#o}").replacen("0o", "0o", 1)));
                if metadata.is_dir() {
                    add(&path, &format!("{name}/"), files);
                }
            }
        }
        let folder = self.path(folder);
        let mut files = Vec::new();
        add(&folder, "", &mut files);
        if folder.components().eq(self.home.components()) {
            files.retain(|(name, _)| name.starts_with("state.db") || name.starts_with("cache"));
        }
        // Python sorts paths by their parts.
        files.sort_by(|(one, _), (other, _)| one.split('/').cmp(other.split('/')));
        json!(files)
    }
}

/// What Hermes says about its work on the search indexes.
fn shown_renewal(renewal: Renewal) -> Value {
    let vacuumed = match renewal.file {
        FileSize::Same => None,
        FileSize::Smaller => Some(true),
        FileSize::InUse | FileSize::Failed => Some(false),
    };
    match renewal.unfinished {
        Some(unfinished @ Unfinished::OutOfUse) => {
            json!({"ok": false, "reason": unfinished.name()})
        }
        Some(unfinished) => json!({"ok": false, "reason": unfinished.name(), "vacuumed": vacuumed}),
        None if renewal.file == FileSize::InUse => {
            json!({"ok": true, "vacuumed": vacuumed, "vacuum_skipped": "in_use"})
        }
        None => json!({"ok": true, "vacuumed": vacuumed}),
    }
}

/// The folder where a store put its lost log.
fn saved_log(home: &Path) -> PathBuf {
    let mut entries = fs::read_dir(home).unwrap();
    let folder = entries.find_map(|entry| {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        name.starts_with("state.db.retired-wal-").then_some(path)
    });
    folder.unwrap()
}

/// Keeps the type in place of each value that is different in each run.
fn shape(value: Value) -> Value {
    match value {
        Value::Object(items) => {
            let items = items.into_iter().map(|(name, item)| {
                let changes = ["sha256", "python", "sqlite", "captured_at"];
                let item = if changes.contains(&name.as_str()) {
                    name.clone().into()
                } else {
                    shape(item)
                };
                (name, item)
            });
            items.collect::<Map<_, _>>().into()
        }
        Value::Array(items) => items.into_iter().map(shape).collect(),
        Value::Number(_) => "number".into(),
        value => value,
    }
}

/// A connection as Python has it: the `SQLite` of this package checks foreign keys if nobody says no.
fn without_foreign_keys(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.pragma_update(None, "foreign_keys", false)?;
    Ok(conn)
}

fn in_file<T>(path: &Path, result: io::Result<T>) -> Result<T, StoreError> {
    result.map_err(|source| StoreError::File {
        path: path.to_owned(),
        source,
    })
}

fn write_at(path: &Path, place: i64, digits: &str) -> Result<(), StoreError> {
    let mut file = in_file(path, OpenOptions::new().write(true).open(path))?;
    let place = u64::try_from(place).map_or(SeekFrom::End(place), SeekFrom::Start);
    file.seek(place).unwrap();
    file.write_all(&base16ct::lower::decode_vec(digits).unwrap())
        .unwrap();
    Ok(())
}

fn cell(value: ValueRef<'_>) -> Value {
    match value {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(number) => number.into(),
        ValueRef::Real(number) => number.into(),
        ValueRef::Text(text) => String::from_utf8_lossy(text).into(),
        ValueRef::Blob(bytes) => base16ct::lower::encode_string(bytes).into(),
    }
}

/// Changes what is different in each run, as `store_oracle.py` does.
struct SameInEachRun {
    folder: String,
    changes: Vec<(Regex, &'static str)>,
}

impl SameInEachRun {
    fn new(folder: &str) -> Self {
        let changes = [
            (r"\d{8}[-_]\d{6}(-\d+)?Z?([-_]\d+)?", "TIME"),
            (r"\d{4}-\d\d-\d\dT[\d:.]+(\+00:00|Z)?", "TIME"),
            (r"\b1[789]\d{8}\.\d+", "SECONDS"),
            (r"\d+/\d+ pages", "N/N pages"),
            (r"\((\d+), '", "(PID, '"),
            (r"\bpid \d+(: [^)]*| \([^)]*\))?", "pid PID"),
            (r"\bpid (PID_OF_\w+): [^)]*", "pid $1: COMMAND"),
            (r"\bPID (\w+) \([^)]*\)", "PID $1 (COMMAND)"),
            (r"\bPID \d+", "PID N"),
            (r"acquired \d+s ago", "acquired Ns ago"),
            (r"\d{5,} min\b", "N min"),
            (r#""holder_pids":( ?)\[\d+\]"#, r#""holder_pids":$1[PID]"#),
            (r#""\d+:[0-9a-f]{32}""#, r#""SIZE:HASH""#),
            (r"\bin \d+\.\ds\.", "in N s."),
            (r"\b[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}\b", "RANDOM"),
            (r"^[0-9a-f]{32}$", "RANDOM"),
            (r"hermes-cjk-probe-\w+", "hermes-cjk-probe-RANDOM"),
            (r"\b(elapsed|admission_wait)=\d+ms", "$1=Nms"),
        ];
        Self {
            folder: folder.to_owned(),
            changes: changes
                .map(|(from, to)| (Regex::new(from).unwrap(), to))
                .into(),
        }
    }

    fn change(&self, value: Value) -> Value {
        match value {
            Value::String(text) => {
                let mut text = text.replace(&self.folder, "FOLDER");
                for (from, to) in &self.changes {
                    text = from.replace_all(&text, *to).into_owned();
                }
                text.into()
            }
            Value::Array(items) => items.into_iter().map(|item| self.change(item)).collect(),
            Value::Object(items) => items
                .into_iter()
                .map(|(name, item)| (name, self.change(item)))
                .collect::<Map<_, _>>()
                .into(),
            value => value,
        }
    }
}
