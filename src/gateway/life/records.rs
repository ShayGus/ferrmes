//! What a gateway writes about itself: the files `gateway.pid`, `gateway.lock` and `gateway_state.json`.
//!
//! It is a part of `gateway/status.py` of Hermes. Other programs find the gateway with these files. The number of a
//! process that ended can come back for another one, so a record also has the time of the start.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

use serde_json::{Map, Value, json};

use super::{
    command_line::{LAUNCHERS, Launchers, is_of_profile},
    homes::{
        AnyPath, HOME, HOMES, Homes, LOCK_FILE, PID_FILE, STATUS_FILE, USER, as_path, own, real,
        user,
    },
    process,
};
use crate::gateway::{
    commands::step::Step,
    files::replace_file,
    python::{
        self, NoValue, equal, integer, is_true, json_compact_line, json_dumps, number, strip,
        whole_number,
    },
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Items, Plain, Tuple},
    },
    time::now,
};

pub(super) type Record = Map<String, Value>;

/// The number of this gateway. The Python program that works for it has another one.
pub(super) const PID: &str = "gateway.status:os.getpid()";
pub(super) const ARGV: &str = "gateway.status:_record_argv()";
pub(super) const CODE: &str = "gateway.status:_get_code_identity_fields()";
const KIND: &str = "hermes-gateway";
/// What [`own_record`] needs.
pub(super) const RECORD: &[&str] = &[PID, ARGV, HOME, USER];

pub(super) const RULES: &[Rule] = &[
    plain!("gateway.status:_start_times_agree", &[], |call| {
        let current: Value = call.get("current")?;
        let Items::<Value>(recorded) = call.get("recorded")?;
        agree(&current, &recorded)?
    }),
    plain!(
        "gateway.status:start_time_fingerprints_match",
        &[],
        |call, recorded: Value, current: Value, tolerance: i64| {
            let difference = whole_number(&current)?.checked_sub(whole_number(&recorded)?)?;
            difference.checked_abs()? <= tolerance
        }
    ),
    plain!(
        "gateway.status:_read_process_cmdline",
        &[],
        |call, pid: i64| { command_line(pid) }
    )
    .alone(),
    plain!(
        "gateway.status:_looks_like_gateway_process",
        &[LAUNCHERS],
        |call, pid: i64| {
            let launchers = Launchers::of(call)?;
            command_line(pid).is_some_and(|line| launchers.is_gateway(&line))
        }
    )
    .alone(),
    plain!(
        "gateway.status:_process_is_stopped",
        &[],
        |call, pid: i64| { process::is_stopped(pid) }
    ),
    flow!(
        "gateway.status:_host_gateway_serves_home",
        |call, profile_home: AnyPath, pid: i64| {
            serves_home(Live::argument(call, "pid"), pid, profile_home)
        }
    ),
    flow!(
        "gateway.status:_record_matches_live_gateway_pid",
        &[LAUNCHERS],
        |call, record: Record, pid: i64, expected_home: Option<HermesPath>| async {
            let launchers = launchers(call)?;
            let expected = expected_home.as_ref().map(|home| home.path.as_path());
            is_of_a_gateway(
                &Live::argument(call, "pid"),
                &launchers,
                &record,
                pid,
                expected,
            )
            .await
        }
    )
    .alone(),
    flow!(
        "gateway.status:_record_argv",
        &["gateway.status:sys.argv"],
        |call| argv(call)
    ),
    plain!("gateway.status:_build_pid_record", RECORD, |call| Plain(
        own_record(call)?.into()
    ))
    .alone(),
    flow!("gateway.status:_get_code_identity_fields", |call| async {
        let version = Live::name(call, "hermes_cli.version_info:get_code_identity");
        let code: Result<Value, HermesError> = version.call("", ()).await;
        Ok::<_, HermesError>(match code {
            Ok(code) if code.is_object() => {
                json!({"code_sha": code["sha"], "code_version": code["version"]})
            }
            Err(error) if error.is_cancel() => return Err(error),
            _ => json!({}),
        })
    }),
    Rule::plain(
        "gateway.status:_pid_record_belongs_to_current_profile",
        HOMES,
        |call| {
            let Some(record) = call.get::<Record>("record") else {
                return Some(false.into());
            };
            Some(is_own(&Homes::of(call)?, &record).into())
        },
    )
    .alone(),
    plain!(
        "gateway.status:_build_runtime_status_record",
        &[PID, ARGV, HOME, USER, CODE],
        |call| Plain(first_status(call)?.into())
    )
    .alone(),
    Rule::plain("gateway.status:_read_json_file", &[], |call| {
        let HermesPath { path } = call.get("path")?;
        let record = read(&path, call.get("bare_pid_ok")?).ok()?;
        Answer::of(&record.map(|record| Plain(record.into())))
    }),
    Rule::plain("gateway.status:_read_pid_record", &[HOME], |call| {
        let path: Option<HermesPath> = call.get("pid_path")?;
        read_or_own(call, path, PID_FILE)
    })
    .alone(),
    Rule::plain(
        "gateway.status:_read_gateway_lock_record",
        &[HOME],
        |call| {
            let path: Option<HermesPath> = call.get("lock_path")?;
            read_or_own(call, path, LOCK_FILE)
        },
    )
    .alone(),
    Rule::plain("gateway.status:read_runtime_status", &[HOME], |call| {
        let HermesPath { path } = match call.get("path")? {
            Some(path) => path,
            None => as_path(own(call)?.join(STATUS_FILE)),
        };
        let record = read(&path, false).ok()?;
        Answer::of(&record.map(|record| Plain(record.into())))
    })
    .alone(),
    Rule::plain("gateway.status:_write_json_file", &[], |call| {
        let HermesPath { path } = call.get("path")?;
        let Plain(record) = call.get("payload")?;
        write(&path, &record).ok().map(|()| Value::Null.into())
    }),
    Rule::plain("gateway.status:_write_json_excl", &[], |call| {
        let HermesPath { path } = call.get("path")?;
        let Plain(record) = call.get("record")?;
        write_new(&path, &record).ok().map(|()| Value::Null.into())
    }),
    Rule::plain("gateway.status:_merge_over_on_disk", &[], |call| {
        let HermesPath { path } = call.get("path")?;
        let Plain(new) = call.get("payload")?;
        Answer::of(&Plain(over_old(&path, new).ok()?))
    })
    .alone(),
    Rule::plain("gateway.status:_unlink_quietly", &[], |call| {
        let HermesPath { path } = call.get("path")?;
        remove(&path);
        Some(Value::Null.into())
    }),
    Rule::plain("gateway.status:_pid_from_record", &[], |call| {
        let record: Option<Record> = call.get("record")?;
        let key: String = call.get("key")?;
        let value = record.and_then(|mut record| record.remove(&key));
        Some(Answer::from(match value {
            None | Some(Value::Null) => None,
            // Python can read numbers that Rust cannot.
            Some(value) => Some(whole_number(&value)?),
        }))
    }),
    plain!(
        "gateway.status:_start_times_conflict",
        &[],
        |call, recorded_start: Value, current_start: Value| {
            conflict(&recorded_start, &current_start)
        }
    ),
    Rule::plain("gateway.status:_live_pid_from_record", &[], |call| {
        let record: Option<Record> = call.get("record")?;
        Some(Answer::from(record.as_ref().and_then(living)))
    })
    .alone(),
    Rule::plain("gateway.status:runtime_status_pid_is_live", &[], |call| {
        let record: Option<Record> = call.get("record")?;
        Some(record.as_ref().and_then(living).is_some().into())
    })
    .alone(),
    plain!(
        "gateway.status:_file_cache_signature",
        &[],
        |call, path: HermesPath| {
            let items = mark(&path.path);
            Tuple { items }
        }
    ),
    plain!(
        "gateway.status_pid_records:names_a_previous_gateway",
        &[],
        |call, pid_record: Record, lock_record: Record| is_left_over(&pid_record, &lock_record)
    )
    .alone(),
    Rule::plain(
        "gateway.status_pid_records:strict_identity_records",
        &[],
        |call| {
            let HermesPath { path } = call.get("pid_path")?;
            let lock: Option<Record> = call.get("lock_record")?;
            let records = strict_records(&path, lock, call.get("pid_exists")?).ok()?;
            let items: Vec<_> = records
                .into_iter()
                .map(|record| record.map(|record| Plain(record.into())))
                .collect();
            Answer::of(&Tuple { items })
        },
    )
    .alone(),
];

/// Whether all times are the start of the same process. `None` is a value that is no number, an error in Python.
pub(super) fn agree(current: &Value, recorded: &[Value]) -> Option<bool> {
    let current = number(current)?;
    let recorded: Option<Vec<f64>> = recorded.iter().map(number).collect();
    let is_same = |recorded: f64| recorded > 0.0 && (recorded - current).abs() <= 0.001;
    Some(current > 0.0 && recorded?.into_iter().all(is_same))
}

/// Whether both times are known and are the start of two processes.
pub(super) fn conflict(recorded: &Value, current: &Value) -> bool {
    !recorded.is_null() && !current.is_null() && !equal(recorded, current)
}

/// The command line of a process. A process of the kernel and one that ended have only a name, as `ps` shows it.
pub(super) fn command_line(pid: i64) -> Option<String> {
    let mut line = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    if line.is_empty() {
        let name = fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
        return Some(format!("[{}]", name.trim_end()));
    }
    for byte in &mut line {
        *byte = if *byte == 0 { b' ' } else { *byte };
    }
    let line: String = line.utf8_chunks().map(|part| part.valid()).collect();
    Some(strip(&line).to_owned())
}

pub(super) fn launchers(call: &Call) -> Step<Launchers> {
    Launchers::of(call).ok_or_else(|| {
        HermesError::new("builtins:TypeError", "the names of the command are unknown")
    })
}

/// Whether the one gateway for the whole computer has this number and answers for the profile with this home. Its
/// command line shows only the home that it started with.
async fn serves_home(near: Live<'_>, pid: i64, AnyPath(home): AnyPath) -> Step<bool> {
    let attach = |name: &str| near.other(&format!("gateway.host_attach:{name}"));
    let owner = match attach("host_gateway").make("", ()).await {
        Ok(Some(owner)) => owner,
        Err(error) if error.is_cancel() => return Err(error),
        Ok(None) | Err(_) => return Ok(false),
    };
    if owner.field::<Value>("pid").await? != json!(pid) {
        return Ok(false);
    }
    let name: Value = attach("profile_name_for_home")
        .call("", [as_path(home)])
        .await?;
    let serves: Value = owner.call("serves", [name]).await?;
    Ok(is_true(&serves))
}

/// Whether the process is the gateway of a record. What the process shows now counts more than what the file says.
pub(super) async fn is_of_a_gateway(
    near: &Live<'_>,
    launchers: &Launchers,
    record: &Record,
    pid: i64,
    expected: Option<&Path>,
) -> Step<bool> {
    let Some(line) = command_line(pid).filter(|line| !line.is_empty()) else {
        return Ok(launchers.is_record_of_a_gateway(record));
    };
    let (true, Some(home)) = (launchers.can_be_a_gateway(&line), expected) else {
        return Ok(expected.is_none() && launchers.can_be_a_gateway(&line));
    };
    let host = "gateway.status:_host_gateway_serves_home";
    let is_served: bool = near.function(host, (pid, as_path(home.to_owned()))).await?;
    Ok(is_served || is_of_profile(&line, home))
}

/// The command line of this gateway. A start script gives its text to Python, and then the first word is only `-c`.
async fn argv(call: &Call) -> Step<Vec<Value>> {
    let mut argv: Vec<Value> = Live::name(call, "gateway.status:sys").field("argv").await?;
    if argv.first().is_some_and(|word| word == "-c") {
        let main = Live::name(call, "gateway.status:sys")
            .make("modules.get", ["hermes_cli.main"])
            .await?;
        let file: Option<Value> = match main {
            Some(main) => main.known_field("__file__").await?,
            None => None,
        };
        if let Some(file) = file.filter(|file| file.as_str().is_some_and(|file| !file.is_empty())) {
            argv[0] = file;
        }
    }
    Ok(argv)
}

/// Who this gateway is.
pub(super) fn own_record(call: &Call) -> Option<Record> {
    let pid: i64 = call.need(PID)?;
    let argv: Vec<Value> = call.need(ARGV)?;
    let home = real(&own(call)?, user(call).as_deref())?;
    Some(object(json!({
        "pid": pid,
        "kind": KIND,
        "argv": argv,
        "start_time": process::start(pid),
        "hermes_home": home.to_str()?,
        "pidns": process::namespace(),
    })))
}

/// The status of a gateway that starts.
pub(super) fn first_status(call: &Call) -> Option<Record> {
    let mut record = own_record(call)?;
    record.extend(object(json!({
        "gateway_state": "starting",
        "exit_reason": null,
        "restart_requested": false,
        "active_agents": 0,
        "platforms": {},
        "session_store": {"status": "unknown"},
        "updated_at": now(),
    })));
    record.extend(call.need::<Record>(CODE)?);
    Some(record)
}

pub(super) fn object(value: Value) -> Record {
    match value {
        Value::Object(object) => object,
        _ => Map::new(),
    }
}

/// Whether the record is of this home. An old one without a home counts as its own.
pub(super) fn is_own(homes: &Homes, record: &Record) -> bool {
    match record.get("hermes_home") {
        Some(home) if is_true(home) => home
            .as_str()
            .is_some_and(|home| homes.is_same(home.as_ref(), &homes.own)),
        _ => true,
    }
}

/// The record in a file. `None` is no file or a broken one. An old file has only the number of the process.
/// An error is a text that only Python can read.
pub(super) fn read(
    path: &Path,
    can_be_a_number: bool,
) -> Result<Option<Record>, python::OnlyPython> {
    let Ok(text) = fs::read_to_string(path) else {
        return Ok(None);
    };
    let text = strip(text.trim_start_matches('\u{feff}'));
    match python::parse(text) {
        Ok(Value::Object(record)) => Ok(Some(record)),
        Ok(value) if can_be_a_number && (value.is_i64() || value.is_boolean()) => {
            Ok(Some(object(json!({"pid": value}))))
        }
        Err(NoValue::OnlyPython) => Err(python::OnlyPython),
        Err(NoValue::Broken) if can_be_a_number => {
            Ok(integer(text).map(|pid| object(json!({"pid": pid}))))
        }
        Ok(_) | Err(NoValue::Broken) => Ok(None),
    }
}

fn read_or_own(call: &Call, path: Option<HermesPath>, name: &str) -> Option<Answer> {
    let path = match path {
        Some(HermesPath { path }) => path,
        None => own(call)?.join(name),
    };
    let record = read(&path, true).ok()?;
    Answer::of(&record.map(|record| Plain(record.into())))
}

/// The record with the number of a gateway.
pub(super) fn read_pid(path: &Path) -> Option<Record> {
    read(path, true).ok().flatten()
}

pub(super) fn write(path: &Path, record: &Value) -> io::Result<()> {
    replace_file(path, |file| file.write_all(&json_compact_line(record)?))
}

/// Writes a file that must not be there yet. Only one of two gateways can do it.
pub(super) fn write_new(path: &Path, record: &Value) -> io::Result<()> {
    let text = json_dumps(record)?;
    // Python gives a new file these rights, less the ones that the user takes away.
    let mut how = OpenOptions::new();
    let mut file = how.write(true).create_new(true).mode(0o777).open(path)?;
    file.write_all(text.as_bytes())
        .inspect_err(|_| remove(path))
}

/// A new status over the one in the file. What the user wants is only in the file, because another program writes it.
fn over_old(path: &Path, new: Value) -> Result<Value, python::OnlyPython> {
    let Some(mut record) = read(path, false)? else {
        return Ok(new);
    };
    record.extend(
        object(new)
            .into_iter()
            .filter(|(name, _)| name != "desired_state"),
    );
    Ok(record.into())
}

/// It is no problem if the file is not there, or if this user cannot remove it.
pub(super) fn remove(path: &Path) {
    fs::remove_file(path).ok();
}

pub(super) fn pid_of(record: &Record) -> Option<i64> {
    whole_number(record.get("pid")?)
}

pub(super) fn start_of(record: &Record) -> &Value {
    record.get("start_time").unwrap_or(&Value::Null)
}

/// The number of the process of a record, if that process still works.
pub(super) fn living(record: &Record) -> Option<i64> {
    let pid = pid_of(record).filter(|pid| process::exists(*pid))?;
    let now = json!(process::start(pid));
    (!conflict(start_of(record), &now)).then_some(pid)
}

/// What changes when somebody writes a file: whether it is there, its time and its length.
fn mark(path: &Path) -> (bool, Option<i64>, Option<u64>) {
    match fs::metadata(path) {
        Ok(file) => (
            true,
            Some(file.mtime() * 1_000_000_000 + file.mtime_nsec()),
            Some(file.len()),
        ),
        Err(_) => (false, None, None),
    }
}

/// The records that must be about the same process. A gateway that holds the lock does not always have the other file:
/// somebody can remove it, or it is still the one of the last gateway.
pub(super) fn strict_records(
    path: &Path,
    lock: Option<Record>,
    is_there: bool,
) -> Result<Vec<Option<Record>>, python::OnlyPython> {
    if !is_there {
        return Ok(vec![lock]);
    }
    let own = read(path, true)?;
    Ok(match (&own, &lock) {
        (Some(own), Some(held)) if is_left_over(own, held) => vec![lock],
        _ => vec![own, lock],
    })
}

/// Whether the file with the number is of a gateway that is gone, and not of the one that holds the lock.
fn is_left_over(own: &Record, held: &Record) -> bool {
    let (recorded, held) = (start_of(own), start_of(held));
    let agree = |current: &Value| agree(current, std::slice::from_ref(recorded));
    let Some(pid) = pid_of(own).filter(|pid| *pid > 0) else {
        return false;
    };
    if agree(held) != Some(false) {
        return false;
    }
    if !process::exists(pid) {
        return true;
    }
    process::start(pid).is_some_and(|start| agree(&json!(start)) == Some(false))
}
