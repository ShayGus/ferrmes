//! Which process is the gateway of a home. It is a part of `gateway/status.py` of Hermes.
//!
//! A gateway holds the lock of its home as long as it works. The lock says that there is one, and the records say which
//! process it is. Another program can change the files, so each number is compared with the process that has it now.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use super::{
    command_line::{LAUNCHERS, Launchers},
    homes::{AnyPath, HOME, HOMES, Homes, PID_FILE, STATUS_FILE, as_path, lock_beside, own},
    lock, process,
    records::{
        ARGV, PID, Record, agree, is_of_a_gateway, is_own, living, own_record, pid_of, read,
        read_pid, remove, start_of, strict_records, write_new,
    },
    tokens::{is_from_here, unknown_home},
};
use crate::gateway::{
    commands::step::{Step, is_a},
    python::{is_true, number},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{HermesPath, Tuple},
    },
};

/// Whether the Python program of this gateway holds the lock of its own home.
const OWNS: &str = "gateway.status:owns_gateway_runtime_lock()";
/// What [`Search`] needs.
const SEARCH: &[&str] = &[HOMES[0], HOMES[1], HOMES[2], HOMES[3], LAUNCHERS, PID, OWNS];

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.status:acquire_gateway_runtime_lock",
        |call| async {
            let owner = Live::name(call, OWNERSHIP);
            let home: Value = owner
                .function("gateway.status:_get_process_hermes_home", ())
                .await?;
            match owner.call::<Value>("reserve", [[home]]).await {
                Err(error) if is_busy(&owner, &error).await? => return Ok(false),
                done => done?,
            };
            forget(&owner).await?;
            Ok::<_, HermesError>(true)
        }
    ),
    flow!(
        "gateway.status:release_gateway_runtime_lock",
        |call| async {
            let owner = Live::name(call, OWNERSHIP);
            owner.call::<Value>("close", ()).await?;
            forget(&owner).await
        }
    ),
    flow!("gateway.status:owns_gateway_runtime_lock", |call| async {
        let owner = Live::name(call, OWNERSHIP);
        let home: Value = owner
            .function("gateway.status:_get_process_hermes_home", ())
            .await?;
        owner.call::<Value>("owns", [home]).await
    }),
    Rule::plain(
        "gateway.status:is_gateway_runtime_lock_active",
        &[HOME, OWNS],
        |call| {
            let own = lock_beside(&own(call)?.join(PID_FILE));
            let given: Option<HermesPath> = call.get("lock_path")?;
            let path = given.map_or_else(|| own.clone(), |HermesPath { path }| path);
            let is_held = call.need(OWNS)? && path == own;
            Some((is_held || is_locked(&path).ok()?).into())
        },
    )
    .alone(),
    Rule::plain("gateway.status:_strict_path_exists", &[], |call| {
        let HermesPath { path } = call.get("path")?;
        Some(path.try_exists().ok()?.into())
    })
    .alone(),
    Rule::plain(
        "gateway.status:_is_gateway_runtime_lock_active_strict",
        &[],
        |call| {
            let HermesPath { path } = call.get("lock_path")?;
            Some(is_locked_for_sure(&path).ok()?.into())
        },
    )
    .alone(),
    Rule::plain(
        "gateway.status:write_pid_file",
        &[PID, ARGV, HOME, "$env:HOME"],
        |call| {
            let path = own(call)?.join(PID_FILE);
            fs::create_dir_all(path.parent()?).ok()?;
            // Python raises the error when another gateway was faster.
            write_new(&path, &own_record(call)?.into()).ok()?;
            Some(Value::Null.into())
        },
    )
    .alone(),
    Rule::plain("gateway.status:remove_pid_file", &[PID, HOME], |call| {
        // The next gateway can write its own file before this one ends.
        let path = own(call)?.join(PID_FILE);
        let pid = read(&path, false).ok()?.as_ref().and_then(pid_of);
        if pid.is_none_or(|pid| call.need(PID) == Some(pid)) {
            remove(&path);
        }
        Some(Value::Null.into())
    })
    .alone(),
    flow!(
        "gateway.status:_cleanup_invalid_pid_path",
        |call, pid_path: HermesPath, cleanup_stale: bool| async {
            clean(
                &Live::argument(call, "pid_path"),
                &pid_path.path,
                cleanup_stale,
            )
            .await
        }
    ),
    flow!(
        "gateway.status:get_running_pid",
        SEARCH,
        |call, pid_path: Option<HermesPath>, cleanup_stale: bool| async {
            let path = pid_path.map(|HermesPath { path }| path);
            Search::of(call)?
                .running(path.as_deref(), cleanup_stale)
                .await
        }
    )
    .alone(),
    flow!(
        "gateway.status:get_running_pid_identity_strict",
        &[LAUNCHERS],
        |call, pid_path: AnyPath| identity(call, pid_path)
    )
    .alone(),
    flow!(
        "gateway.status:get_runtime_status_running_pid",
        SEARCH,
        |call, runtime: Value, expected_home: Option<HermesPath>| async {
            let search = Search::of(call)?;
            let runtime = if runtime.is_null() {
                search.own_status()
            } else {
                runtime
            };
            let expected = expected_home.as_ref().map(|home| home.path.as_path());
            match runtime {
                Value::Object(record) => search.in_status(&record, expected).await,
                _ => Ok(None),
            }
        }
    )
    .alone(),
    flow!(
        "gateway.status:live_gateway_pid_for_home",
        |call, home: AnyPath| async {
            let near = Live::argument(call, "home");
            let AnyPath(home) = home;
            // The answer stays for a moment, because the dashboard asks for each profile again and again.
            let known = near.other("gateway.status:get_running_pid_cached");
            let path = as_path(home.join(PID_FILE));
            let pid: Option<i64> = known
                .call_named("", [path], json!({"cleanup_stale": false}))
                .await?;
            if pid.is_some() {
                return Ok(pid);
            }
            let status = read(&home.join(STATUS_FILE), false).ok().flatten();
            let find = near.other("gateway.status:get_runtime_status_running_pid");
            find.call_named("", [status], json!({"expected_home": as_path(home)}))
                .await
        }
    ),
    flow!(
        "gateway.runtime_ownership:runtime_lock_held_elsewhere",
        |call, home: AnyPath| async {
            let owner = Live::name(call, OWNERSHIP);
            is_held_elsewhere(&owner, &home.0).await
        }
    ),
    flow!(
        "gateway.runtime_ownership:lock_record_unpublished",
        &[PID],
        |call, home: AnyPath| async {
            let near = Live::argument(call, "home");
            let record = lock_record(&near, home).await?;
            let own: Option<i64> = call.need(PID);
            let living = record.as_ref().and_then(living);
            Ok::<_, HermesError>(
                record.is_none_or(|record| record.is_empty()) || living.is_none() || living == own,
            )
        }
    ),
    flow!(
        "gateway.runtime_ownership:maintenance_holder",
        |call, home: AnyPath, purpose: String| async {
            let record = lock_record(&Live::argument(call, "home"), home).await?;
            let is_it = |record: &Record| {
                record
                    .get("purpose")
                    .is_some_and(|known| *known == *purpose)
                    && living(record).is_some()
            };
            Ok::<_, HermesError>(record.filter(is_it))
        }
    ),
    flow!(
        "gateway.runtime_ownership:live_runtime_owner",
        |call, home: AnyPath| async {
            let near = Live::argument(call, "home");
            let home: AnyPath = near
                .function(
                    "gateway.runtime_ownership:canonical_home",
                    [as_path(home.0)],
                )
                .await?;
            let record = read_pid(&lock_beside(&home.0.join(PID_FILE)));
            let owner = record.as_ref().and_then(living);
            let purpose = record.as_ref().and_then(|record| record.get("purpose"));
            if owner.is_some() && purpose.is_some_and(is_true) {
                return Ok(None);
            }
            let find = near.other("gateway.status:get_running_pid");
            let path = as_path(home.0.join(PID_FILE));
            let pid: Option<i64> = find
                .call_named("", [path], json!({"cleanup_stale": false}))
                .await?;
            Ok(pid.or(owner))
        }
    ),
    flow!("gateway.status:_clear_running_pid_cache", |call| async {
        let known = Live::name(call, "gateway.status:_gateway_running_pid_cache");
        let lock = known.other("gateway.status:_gateway_running_pid_cache_lock");
        lock.hold("", async { known.call::<Value>("clear", ()).await })
            .await
    }),
];

/// The locks of this process for the homes that it works for.
const OWNERSHIP: &str = "gateway.runtime_ownership:process_ownership";

/// Whether another gateway has the home, or the file of the lock does not work.
async fn is_busy(near: &Live<'_>, error: &HermesError) -> Step<bool> {
    let classes = [
        "gateway.runtime_ownership:OwnershipConflict",
        "builtins:OSError",
    ];
    is_a(near, error, &classes).await
}

/// Python must not give a known answer again.
async fn forget(near: &Live<'_>) -> Step<Value> {
    near.function("gateway.status:_clear_running_pid_cache", ())
        .await
}

/// Removes the file of a gateway that is gone. The lock file stays, because another gateway can already have it open,
/// and with a new file two gateways would each have a lock.
async fn clean(near: &Live<'_>, path: &Path, is_wanted: bool) -> Step<()> {
    if is_wanted {
        forget(near).await?;
        remove(path);
    }
    Ok(())
}

/// Whether a process has the lock of this file now.
fn is_locked(path: &Path) -> io::Result<bool> {
    match lock::is_held(path) {
        // What nobody can read can still belong to a gateway of another user.
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => Ok(true),
        _ => is_locked_for_sure(path),
    }
}

/// The same, but a file that this user cannot open is an error.
fn is_locked_for_sure(path: &Path) -> io::Result<bool> {
    match lock::is_held(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        is_held => is_held,
    }
}

async fn is_held_elsewhere(owner: &Live<'_>, home: &Path) -> Step<bool> {
    let home: AnyPath = owner
        .function(
            "gateway.runtime_ownership:canonical_home",
            [as_path(home.to_owned())],
        )
        .await?;
    if owner.call("owns", [as_path(home.0.clone())]).await? {
        return Ok(false);
    }
    let path = lock_beside(&home.0.join(PID_FILE));
    if !path.exists() {
        return Ok(true);
    }
    let probe = "gateway.status:is_gateway_runtime_lock_active";
    match owner.function(probe, [as_path(path)]).await {
        Err(error) if is_a(owner, &error, &["builtins:OSError"]).await? => Ok(true),
        is_held => is_held,
    }
}

async fn lock_record(near: &Live<'_>, home: AnyPath) -> Step<Option<Record>> {
    let home: AnyPath = near
        .function(
            "gateway.runtime_ownership:canonical_home",
            [as_path(home.0)],
        )
        .await?;
    Ok(read_pid(&lock_beside(&home.0.join(PID_FILE))))
}

/// The search for the gateway of a home.
struct Search<'a> {
    near: Live<'a>,
    homes: Homes,
    launchers: Launchers,
    pid: i64,
    owns: bool,
}

impl<'a> Search<'a> {
    fn of(call: &'a Call) -> Step<Self> {
        let parts = || {
            Some((
                Homes::of(call)?,
                Launchers::of(call)?,
                call.need(PID)?,
                call.need(OWNS)?,
            ))
        };
        let (homes, launchers, pid, owns) = parts().ok_or_else(unknown_home)?;
        let near = Live::name(call, OWNERSHIP);
        Ok(Self {
            near,
            homes,
            launchers,
            pid,
            owns,
        })
    }

    fn own_status(&self) -> Value {
        json!(
            read(&self.homes.own.join(STATUS_FILE), false)
                .ok()
                .flatten()
        )
    }

    /// The gateway that the status file names, if it still works. Without the other files, only this one knows it, for
    /// example when a service of the computer runs the gateway.
    async fn in_status(&self, record: &Record, expected: Option<&Path>) -> Step<Option<i64>> {
        let state = record.get("gateway_state").unwrap_or(&Value::Null);
        if state.is_null() || state == "stopped" || state == "startup_failed" {
            return Ok(None);
        }
        let Some(pid) = living(record) else {
            return Ok(None);
        };
        let is_of_home = match expected {
            None => is_own(&self.homes, record),
            Some(home) => !self.homes.is_foreign(record, home),
        };
        let is_it = is_of_home && self.is_gateway(record, pid, expected).await?;
        Ok(is_it.then_some(pid))
    }

    async fn is_gateway(&self, record: &Record, pid: i64, expected: Option<&Path>) -> Step<bool> {
        is_of_a_gateway(&self.near, &self.launchers, record, pid, expected).await
    }

    async fn in_own_status(&self) -> Step<Option<i64>> {
        match self.own_status() {
            Value::Object(record) => self.in_status(&record, None).await,
            _ => Ok(None),
        }
    }

    /// The number of the gateway of a home. Without a path it is the home of this gateway.
    async fn running(&self, given: Option<&Path>, cleans: bool) -> Step<Option<i64>> {
        let own = self.homes.own.join(PID_FILE);
        let path: PathBuf = given.map_or_else(|| own.clone(), Path::to_owned);
        let lock = lock_beside(&path);
        let is_held = self.owns && lock == lock_beside(&own);
        if !is_held && !is_locked(&lock).map_err(|error| HermesError::os(&error))? {
            let pid = match given {
                None => self.in_own_status().await?,
                Some(_) => None,
            };
            // This gateway can have its own status before it has the other file.
            if pid.is_none_or(|pid| pid == self.pid) {
                clean(&self.near, &path, cleans).await?;
            }
            return Ok(pid);
        }
        let expected = given.and_then(Path::parent);
        // Somebody holds the lock. A record that does not fit can still be the one of a real gateway, so it stays, but
        // not when it names the gateway of another home inside of this one.
        let mut is_unclear = false;
        for record in [read_pid(&path), read_pid(&lock)].into_iter().flatten() {
            if !is_from_here(&record) {
                is_unclear = true;
                continue;
            }
            let Some(pid) = living(&record) else {
                continue;
            };
            let is_of_home = match expected {
                None => is_own(&self.homes, &record),
                Some(home) => !self.homes.is_foreign(&record, home),
            };
            if is_of_home && self.is_gateway(&record, pid, expected).await? {
                return Ok(Some(pid));
            }
            is_unclear |= is_of_home || expected.is_some();
        }
        if !is_unclear {
            clean(&self.near, &path, cleans).await?;
        }
        match given {
            None => self.in_own_status().await,
            Some(_) => Ok(None),
        }
    }
}

/// The gateway of a home and the time of its start. It is an error if something about it is not clear.
async fn identity(call: &Call, AnyPath(path): AnyPath) -> Step<Option<Tuple<(i64, f64)>>> {
    let near = Live::argument(call, "pid_path");
    let launchers = super::records::launchers(call)?;
    let lock = lock_beside(&path);
    let wrong = |text: &str| Err(HermesError::new("builtins:RuntimeError", text));
    let check = async |path: &Path, label: &str| -> Step<bool> {
        let check = "gateway.status:_strict_path_exists";
        near.function(check, (as_path(path.to_owned()), label))
            .await
    };
    let is_there = check(&path, "gateway PID").await?;
    let probe = "gateway.status:_is_gateway_runtime_lock_active_strict";
    if !check(&lock, "gateway lock").await?
        || !near.function(probe, [as_path(lock.clone())]).await?
    {
        return Ok(None);
    }
    let records = strict_records(&path, read_pid(&lock), is_there);
    let records: Option<Vec<Record>> = records
        .ok()
        .and_then(|records| records.into_iter().collect());
    let Some(records) = records.filter(|records| records.iter().all(|record| !record.is_empty()))
    else {
        return wrong("gateway PID or lock metadata is malformed");
    };
    let mut pids = records.iter().map(pid_of);
    let Some(pid) = pids
        .next()
        .flatten()
        .filter(|pid| *pid > 0 && pids.all(|other| other == Some(*pid)))
    else {
        return wrong("gateway PID and lock identities disagree");
    };
    if !process::exists(pid) {
        return wrong("gateway identity is not live");
    }
    let starts: Vec<Value> = records
        .iter()
        .map(|record| start_of(record).clone())
        .collect();
    let Some(now) = process::start(pid).filter(|_| starts.iter().all(|start| !start.is_null()))
    else {
        return wrong("gateway creation time is unavailable");
    };
    let now = json!(now);
    match agree(&now, &starts) {
        Some(true) => {}
        Some(false) => return wrong("gateway process identity changed"),
        None => return wrong("gateway creation time is malformed"),
    }
    for record in &records {
        if !is_of_a_gateway(&near, &launchers, record, pid, None).await? {
            return wrong("runtime metadata does not identify a live gateway");
        }
    }
    Ok(number(&now).map(|start| Tuple {
        items: (pid, start),
    }))
}
