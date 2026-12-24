//! A new gateway takes the place of an old one. It is a part of `gateway/status.py` of Hermes.
//!
//! It ends the old process and its helpers. The number of a process can come back for another program, so each step
//! compares the time of the start first. Python sends the signals, because the tests of Hermes watch them there.

use std::{path::PathBuf, time::Duration};

use serde_json::{Value, json};
use tokio::time::sleep;

use super::{
    command_line::{LAUNCHERS, Launchers},
    homes::{HOMES, Homes, PID_FILE, as_path},
    markers::{TAKEOVER, clear_takeover, write_takeover},
    process,
    records::{PID, Record, agree, command_line, pid_of, read, start_of},
};
use crate::gateway::{
    commands::step::{Step, except, is_a},
    python::{OnlyPython, strip},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::Tuple,
    },
};

/// What [`owner_of`] needs.
const OWNER: &[&str] = &[HOMES[0], HOMES[1], HOMES[2], HOMES[3], LAUNCHERS, PID];
const TAKE_OVER: &[&str] = &[
    HOMES[0],
    HOMES[1],
    HOMES[2],
    HOMES[3],
    LAUNCHERS,
    TAKEOVER[2],
    TAKEOVER[3],
];

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.status:terminate_pid",
        |call, pid: i64, force: bool, expected_start_time: Value| async {
            end(
                &Live::argument(call, "pid"),
                pid,
                force,
                &expected_start_time,
            )
            .await
        }
    )
    .alone(),
    plain!(
        "gateway.status:_scoped_lock_owner_state",
        &[],
        |call, owner_pid: i64, owner_start_time: u64| {
            match state(owner_pid, owner_start_time) {
                State::Same => "same",
                State::Gone => "exited",
                State::Unknown => "unknown",
            }
        }
    )
    .alone(),
    plain!(
        "gateway.status:_validated_scoped_lock_gateway_owner",
        OWNER,
        |call| {
            let record: Option<Record> = call.get("record");
            let owner = match &record {
                Some(record) => owner_of(call, record).ok()?,
                None => None,
            };
            owner.map(|owner| Tuple {
                items: (owner.pid, owner.start, as_path(owner.home)),
            })
        }
    )
    .alone(),
    flow!(
        "gateway.status:_wait_for_scoped_lock_owner_exit",
        |call, owner_pid: i64, owner_start_time: u64, attempts: u32, delay: f64| async {
            let items = match wait(owner_pid, owner_start_time, attempts, delay).await {
                State::Gone => (true, false),
                State::Same => (false, true),
                State::Unknown => (false, false),
            };
            Ok::<_, HermesError>(Tuple { items })
        }
    )
    .alone(),
    flow!(
        "gateway.status:_snapshot_gateway_children",
        |call, pid: i64| async { helpers(&Live::argument(call, "pid"), pid).await }
    ),
    flow!(
        "gateway.status:reap_gateway_children",
        |call, parent_pid: i64, timeout: f64| async {
            end_helpers(&Live::argument(call, "children"), parent_pid, timeout).await
        }
    )
    .keeps(&["children"]),
    flow!(
        "gateway.status:_terminate_verified_owner",
        |call,
         owner_pid: i64,
         owner_start_time: u64,
         graceful_attempts: u32,
         force_attempts: u32| async {
            let near = Live::argument(call, "owner_pid");
            let is_gone = end_owner(
                &near,
                owner_pid,
                owner_start_time,
                [graceful_attempts, force_attempts],
            )
            .await?;
            Ok::<_, HermesError>(is_gone.then_some(owner_pid))
        }
    )
    .alone(),
    flow!(
        "gateway.status:take_over_scoped_lock_holder",
        TAKE_OVER,
        |call, record: Value, graceful_attempts: u32, force_attempts: u32| async {
            let Value::Object(record) = record else {
                return Ok(None);
            };
            take_over(call, &record, [graceful_attempts, force_attempts]).await
        }
    )
    .alone(),
];

/// Whether the process is still the one that the caller means.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Same,
    Gone,
    Unknown,
}

fn state(pid: i64, start: u64) -> State {
    if !process::exists(pid) {
        return State::Gone;
    }
    match process::start(pid) {
        Some(now) if now == start => State::Same,
        // Another program has the number now.
        Some(_) => State::Gone,
        None => State::Unknown,
    }
}

/// Sends the signal to stop, or with force the one that ends the process at once.
pub(super) async fn end(near: &Live<'_>, pid: i64, force: bool, expected: &Value) -> Step<()> {
    if force && !expected.is_null() {
        let refuse = |why: &str| {
            let text = format!("refusing to force-kill PID {pid}; {why}");
            Err(HermesError::new("builtins:OSError", text))
        };
        let Some(now) = process::start(pid) else {
            return refuse("process start time is unavailable");
        };
        match agree(&json!(now), std::slice::from_ref(expected)) {
            Some(true) => {}
            Some(false) => return refuse("process identity changed"),
            None => return refuse("malformed start time"),
        }
    }
    let name = if force {
        "signal:SIGKILL"
    } else {
        "signal:SIGTERM"
    };
    near.function("gateway.status:os.kill", (pid, near.other(name)))
        .await
}

struct Owner {
    pid: i64,
    start: u64,
    home: PathBuf,
}

/// The gateway that has a lock for the whole computer. A file says only what somebody wrote, so the record, the file
/// in the home and the process must all say the same. An error is something that only Python can do.
fn owner_of(call: &Call, record: &Record) -> Result<Option<Owner>, OnlyPython> {
    let homes = Homes::of(call).ok_or(OnlyPython)?;
    let launchers = Launchers::of(call).ok_or(OnlyPython)?;
    let own: i64 = call.need(PID).ok_or(OnlyPython)?;
    let find = || {
        let pid = pid_of(record).filter(|pid| *pid > 0 && *pid != own)?;
        let start = start_of(record).as_u64()?;
        let home = record
            .get("hermes_home")?
            .as_str()
            .filter(|home| !strip(home).is_empty())?;
        let home = homes.real(home.as_ref())?;
        let line = command_line(pid);
        if !launchers.is_record_of_a_gateway(record)
            || state(pid, start) != State::Same
            || line.is_some_and(|line| !launchers.can_be_a_gateway(&line))
        {
            return None;
        }
        let other = read(&home.join(PID_FILE), false).ok().flatten()?;
        let is_same = launchers.is_record_of_a_gateway(&other)
            && pid_of(&other) == Some(pid)
            && start_of(&other).as_u64() == Some(start)
            && homes.is_same(other.get("hermes_home")?.as_str()?.as_ref(), &home);
        is_same.then_some(Owner { pid, start, home })
    };
    Ok(find())
}

/// Waits until a process has ended, but not longer than this many steps.
async fn wait(pid: i64, start: u64, steps: u32, seconds: f64) -> State {
    let pause = Duration::try_from_secs_f64(seconds.max(0.0)).unwrap_or(Duration::MAX);
    for _ in 0..steps {
        match state(pid, start) {
            State::Same => sleep(pause).await,
            other => return other,
        }
    }
    match state(pid, start) {
        State::Same => State::Same,
        _ => State::Unknown,
    }
}

/// The processes that a gateway started. They get another parent when the gateway ends, so this comes before.
async fn helpers<'a>(near: &Live<'a>, pid: i64) -> Step<Live<'a>> {
    let find = async {
        let process = near.other("psutil:Process").part_of("", [pid]).await?;
        process
            .part_of_named("children", (), json!({"recursive": true}))
            .await
    };
    if let Ok(found) = except(find.await)? {
        return Ok(found);
    }
    tracing::debug!("Could not snapshot children of gateway PID {pid}");
    near.other("builtins:list").part_of("", ()).await
}

/// Ends the helpers of a gateway that is gone. They can hold the lock of a bot. Returns how many got a signal.
async fn end_helpers(helpers: &Live<'_>, parent: i64, seconds: f64) -> Step<usize> {
    if !helpers.is_true().await? {
        return Ok(0);
    }
    let mut count = 0;
    if except(end_each(helpers, parent, seconds, &mut count).await)?.is_err() {
        tracing::debug!("Child reap for replaced gateway PID {parent} failed");
    }
    Ok(count)
}

async fn end_each(helpers: &Live<'_>, parent: i64, seconds: f64, count: &mut usize) -> Step<()> {
    let living = helpers.other("builtins:list").part_of("", ()).await?;
    for helper in helpers.items().await? {
        let stop = async {
            // The number of a helper that ended can belong to another program now. psutil sees that.
            if !helper.says("is_running", ()).await?
                || helper.call::<Value>("status", ()).await? == "zombie"
            {
                return Ok(());
            }
            if helper.call::<i64>("ppid", ()).await? == parent {
                let pid: i64 = helper.field("pid").await?;
                tracing::debug!(
                    "Skipping child PID {pid} of old gateway {parent}: parent still appears alive"
                );
                return Ok(());
            }
            helper.call::<Value>("terminate", ()).await?;
            living.call::<Value>("append", [&helper]).await.map(|_| ())
        };
        match except(stop.await)? {
            Err(error) if !is_a(helpers, &error, &["psutil:NoSuchProcess"]).await? => {
                let pid = helper.known_field::<i64>("pid").await?;
                let pid = pid.map_or_else(|| "?".to_owned(), |pid| pid.to_string());
                tracing::debug!("Could not terminate child PID {pid} of old gateway {parent}");
            }
            _ => {}
        }
    }
    if !living.is_true().await? {
        return Ok(());
    }
    let waited = helpers
        .other("psutil:wait_procs")
        .part_of_named("", [&living], json!({"timeout": seconds.max(0.0)}))
        .await?;
    *count = waited.part_of("__getitem__", [0]).await?.length().await?;
    for helper in waited.part_of("__getitem__", [1]).await?.items().await? {
        if except(helper.call::<Value>("kill", ()).await)?.is_ok() {
            *count += 1;
        } else {
            let pid = helper.known_field::<i64>("pid").await?;
            let pid = pid.map_or_else(|| "?".to_owned(), |pid| pid.to_string());
            tracing::debug!("Could not force-kill child PID {pid} of old gateway {parent}");
        }
    }
    if *count > 0 {
        tracing::info!(
            "Reaped {count} orphaned child process(es) of replaced gateway PID {parent}."
        );
    }
    Ok(())
}

/// Ends the gateway that has the lock, for a user who wants to replace it. Returns its number when it is gone.
async fn take_over(call: &Call, record: &Record, steps: [u32; 2]) -> Step<Option<i64>> {
    let Some(owner) = owner_of(call, record).ok().flatten() else {
        return Ok(None);
    };
    let near = Live::argument(call, "record");
    let left = helpers(&near, owner.pid).await?;
    // Without the note, the service of the old gateway starts it again, and both stop each other for ever.
    let start = Some(json!(owner.start));
    if write_takeover(call, owner.pid, Some(owner.home.clone()), start) != Some(true) {
        return Ok(None);
    }
    let is_gone = end_owner(&near, owner.pid, owner.start, steps).await;
    clear_takeover(call, Some(owner.home));
    if !is_gone? {
        return Ok(None);
    }
    end_helpers(&left, owner.pid, 5.0).await?;
    Ok(Some(owner.pid))
}

/// Asks the process to stop, and ends it when it does not. Returns whether it is gone.
async fn end_owner(near: &Live<'_>, pid: i64, start: u64, [soft, hard]: [u32; 2]) -> Step<bool> {
    match state(pid, start) {
        State::Same => {}
        other => return Ok(other == State::Gone),
    }
    let ways = [
        (soft, 0.5, false, Value::Null),
        (hard, 0.25, true, json!(start)),
    ];
    for (steps, seconds, force, expected) in ways {
        match end(near, pid, force, &expected).await {
            Err(error) if is_a(near, &error, &["builtins:ProcessLookupError"]).await? => {
                return Ok(true);
            }
            Err(error) if is_a(near, &error, &["builtins:OSError"]).await? => return Ok(false),
            done => done?,
        }
        match wait(pid, start, steps, seconds).await {
            State::Same => {}
            other => return Ok(other == State::Gone),
        }
    }
    Ok(false)
}
