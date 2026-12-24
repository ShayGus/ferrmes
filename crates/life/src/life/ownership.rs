//! The locks of the homes that a gateway works for. Only one program can hold the lock of a home.
//!
//! The lock belongs to an open file, so nobody deletes this file: a second file would be a second lock. The only
//! exception is a file of another user that no program holds. A gateway that once ran as root leaves such a file.

use std::path::PathBuf;

use rustix::fs::{FlockOperation, OFlags};
use serde::de::IgnoredAny;
use serde_json::{Value, json};

use crate::{
    access::settings::as_float,
    commands::step::{Step, is_a},
    python::{is_true, json_dumps},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Dict, HermesPath, Tuple},
    },
};

const CONFLICT: &str = "gateway.runtime_ownership:OwnershipConflict";
const OWNERSHIP: &str = "gateway.runtime_ownership:ProfileOwnership";
/// The kind of a file in its mode, and the kind of a usual file.
const KIND: u32 = 0o170_000;
const USUAL: u32 = 0o100_000;

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.runtime_ownership:tighten_lock_mode",
        |call| async { tighten(&Live::argument(call, "fd")).await }
    ),
    flow!("gateway.runtime_ownership:_open_checked", |call| async {
        let path = Live::argument(call, "path");
        let file: i64 = own(&path, "os.open")
            .call("", (&path, path.given("flags"), 0o600))
            .await?;
        let checked = own(&path, "tighten_lock_mode")
            .call::<IgnoredAny>("", [file])
            .await;
        if let Err(error) = checked {
            own(&path, "os.close")
                .call::<IgnoredAny>("", [file])
                .await?;
            return Err(error);
        }
        Ok(file)
    }),
    flow!(
        "gateway.runtime_ownership:_unlink_stale_lock",
        |call| async {
            let path = Live::argument(call, "path");
            unlink_stale(&path).await
        }
    ),
    flow!(
        "gateway.runtime_ownership:foreign_lock_recovery",
        |call| async { recovery(&Live::argument(call, "path")).await }
    ),
    // `None` means that this user can read the file, or that there is no file.
    flow!(
        "gateway.runtime_ownership:unreadable_lock_recovery",
        |call| async {
            let path = Live::argument(call, "path");
            match open_to_read(&path).await {
                Ok(file) => {
                    own(&path, "os.close")
                        .call::<IgnoredAny>("", [file])
                        .await?;
                    Ok(None)
                }
                Err(error) if is_a(&path, &error, &["builtins:PermissionError"]).await? => {
                    let text = own(&path, "foreign_lock_recovery");
                    text.call::<String>("", [&path]).await.map(Some)
                }
                Err(error) if is_a(&path, &error, &["builtins:OSError"]).await? => Ok(None),
                Err(error) => Err(error),
            }
        }
    ),
    flow!("gateway.runtime_ownership:_unlink_if_same", |call| async {
        let path = Live::argument(call, "path");
        let now = own(&path, "os.lstat").part_of("", [&path]).await?;
        if !are_same(&now, &path.given("info")).await? {
            return Ok(false);
        }
        own(&path, "os.unlink")
            .call::<IgnoredAny>("", [&path])
            .await?;
        Ok(true)
    }),
    flow!("gateway.runtime_ownership:_same_inode", |call| async {
        are_same(
            &Live::argument(call, "left"),
            &Live::argument(call, "right"),
        )
        .await
    }),
    flow!("gateway.runtime_ownership:_open_lock", |call| async {
        let path = Live::argument(call, "path");
        let open = async || {
            let open = own(&path, "_open_checked");
            open.call::<Value>("", (&path, own(&path, "_LOCK_FLAGS")))
                .await
        };
        match open().await {
            Err(error) if is_a(&path, &error, &["builtins:PermissionError"]).await? => {
                let is_gone = own(&path, "_unlink_stale_lock");
                if !is_true(&is_gone.call("", [&path]).await?) {
                    return Err(error);
                }
                // Another program can make the new file first. Then both try to get its lock, as always.
                open().await
            }
            file => file,
        }
    }),
    flow!(
        "gateway.runtime_ownership:_still_names",
        |call, fd: Value| async {
            let path = Live::argument(call, "path");
            let now = match own(&path, "os.lstat").part_of("", [&path]).await {
                Ok(now) => now,
                Err(error) if is_a(&path, &error, &["builtins:FileNotFoundError"]).await? => {
                    return Ok(false);
                }
                Err(error) => return Err(error),
            };
            let held = own(&path, "os.fstat").part_of("", [fd]).await?;
            are_same(&now, &held).await
        }
    ),
    flow!(
        "gateway.runtime_ownership:held_by_this_process",
        |call| async {
            let home = Live::argument(call, "home");
            let held = async {
                let known: Value = own(&home, "_held_here")
                    .call("get", [canonical(&home).await?])
                    .await?;
                Ok(known == own(&home, "os.getpid").call::<Value>("", ()).await?)
            };
            own(&home, "_held_here_mutex").hold("", held).await
        }
    ),
    flow!(
        "gateway.runtime_ownership:ProfileOwnership.__init__",
        |call| async {
            let this = Live::argument(call, "self");
            this.set("_handles", json!({})).await?;
            this.set("_writers", json!([])).await?;
            let lock = own(&this, "threading.RLock").part_of("", ()).await?;
            this.set("_mutex", lock).await
        }
    ),
    flow!(
        "gateway.runtime_ownership:ProfileOwnership.homes",
        |call| async {
            let this = Live::argument(call, "self");
            let homes = async {
                let all = this.other("builtins:tuple");
                all.part_of("", [this.part("_handles").await?]).await
            };
            this.hold("_mutex", homes).await
        }
    ),
    flow!(
        "gateway.runtime_ownership:ProfileOwnership.reserve",
        |call, purpose: Option<String>| async {
            let this = Live::argument(call, "self");
            this.hold("_mutex", reserve(&this, purpose.as_deref()))
                .await
        }
    ),
    flow!(
        "gateway.runtime_ownership:ProfileOwnership.owns",
        |call| async {
            let this = Live::argument(call, "self");
            let owns = async {
                let home = canonical(&this.given("home")).await?;
                this.call::<bool>("_handles.__contains__", [home]).await
            };
            this.hold("_mutex", owns).await
        }
    ),
    flow!(
        "gateway.runtime_ownership:ProfileOwnership.release",
        |call| async {
            let this = Live::argument(call, "self");
            this.hold("_mutex", release(&this)).await
        }
    ),
    // The thread is in the list before it starts, so nobody forgets a thread that works.
    flow!(
        "gateway.runtime_ownership:ProfileOwnership.start_writer",
        |call| async {
            let this = Live::argument(call, "self");
            let thread = this.given("thread");
            let start = async {
                this.call::<IgnoredAny>("_writers.append", [&thread])
                    .await?;
                thread.call::<IgnoredAny>("start", ()).await.map(drop)
            };
            this.hold("_mutex", start).await
        }
    ),
    flow!(
        "gateway.runtime_ownership:ProfileOwnership.close",
        |call| async {
            let this = Live::argument(call, "self");
            this.hold("_mutex", close(&this)).await
        }
    ),
    flow!(
        "gateway.runtime_ownership:_conflicting_homes",
        |call| async {
            let homes = Live::argument(call, "homes");
            let mut taken = Vec::new();
            for home in homes.items().await? {
                let probe = homes.other(OWNERSHIP).part_of("", ()).await?;
                let tried = probe.call::<IgnoredAny>("reserve", [[&home]]).await;
                let is_taken = match tried {
                    Ok(_) => Ok(false),
                    Err(error) if is_a(&homes, &error, &[CONFLICT]).await? => Ok(true),
                    Err(error) => Err(error),
                };
                probe.call::<IgnoredAny>("close", ()).await?;
                if is_taken? {
                    taken.push(home);
                }
            }
            Ok(taken)
        }
    ),
    flow!(
        "gateway.runtime_ownership:reserve_waiting_out_transient_holders",
        |call, wait_s: Value| async {
            let ownership = Live::argument(call, "ownership");
            let most = as_float(&wait_s).unwrap_or_default();
            wait_and_reserve(&ownership, most).await
        }
    ),
    flow!(
        "gateway.runtime_ownership:exclusive_maintenance",
        |call| async { maintain(call).await }
    ),
    flow!("gateway.status:_try_acquire_file_lock", |call| async {
        let file = Live::argument(call, "handle");
        let how = FlockOperation::NonBlockingLockExclusive as u32;
        Ok(is_os_free(&file, flock(&file, how).await).await?)
    }),
    flow!("gateway.status:_release_file_lock", |call| async {
        let file = Live::argument(call, "handle");
        let done = flock(&file, FlockOperation::Unlock as u32).await;
        is_os_free(&file, done).await.map(drop)
    }),
    flow!("gateway.status:_probe_lock_file", |call| async {
        let file = Live::argument(call, "handle");
        let probe = async {
            let take = file.other("gateway.status:_try_acquire_file_lock");
            let took = take.call_named("", [&file], json!({"initialize": false}));
            let is_held = !is_true(&took.await?);
            if !is_held {
                let release = file.other("gateway.status:_release_file_lock");
                release.call::<IgnoredAny>("", [&file]).await?;
            }
            Ok(is_held)
        };
        let is_held = probe.await;
        let closed = file.call::<IgnoredAny>("close", ()).await;
        is_os_free(&file, closed).await?;
        is_held
    }),
];

/// A name of the module.
fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("gateway.runtime_ownership:{name}"))
}

async fn canonical<'a>(home: &Live<'a>) -> Step<Live<'a>> {
    own(home, "canonical_home").part_of("", [home]).await
}

async fn flock(file: &Live<'_>, how: u32) -> Step<IgnoredAny> {
    let number: Value = file.call("fileno", ()).await?;
    let lock = file.other("gateway.status:fcntl.flock");
    lock.call("", (number, how)).await
}

/// Whether the step worked. An error of the computer is no.
async fn is_os_free(near: &Live<'_>, done: Step<IgnoredAny>) -> Step<bool> {
    match done {
        Ok(_) => Ok(true),
        Err(error) if is_a(near, &error, &["builtins:OSError"]).await? => Ok(false),
        Err(error) => Err(error),
    }
}

/// An open file to look at. It follows no link and does not wait.
async fn open_to_read(path: &Live<'_>) -> Step<i64> {
    let how = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    own(path, "os.open").call("", (path, how.bits())).await
}

async fn are_same(left: &Live<'_>, right: &Live<'_>) -> Step<bool> {
    for name in ["st_dev", "st_ino"] {
        if left.field::<Value>(name).await? != right.field::<Value>(name).await? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn unsafe_lock(what: &str) -> HermesError {
    HermesError::new(
        "builtins:PermissionError",
        format!("unsafe gateway lock {what}"),
    )
}

/// Older gateways made a lock that other users can read. Clients refuse such a lock, and the file stays forever.
async fn tighten(file: &Live<'_>) -> Step<()> {
    let info = own(file, "os.fstat").part_of("", [file]).await?;
    let mode: u32 = info.field("st_mode").await?;
    let user: Value = own(file, "os.getuid").call("", ()).await?;
    if mode & KIND != USUAL || info.field::<Value>("st_uid").await? != user {
        return Err(unsafe_lock("owner or type"));
    }
    if mode & 0o077 != 0 {
        if info.field::<u64>("st_nlink").await? != 1 {
            return Err(unsafe_lock("link count"));
        }
        own(file, "os.fchmod")
            .call::<IgnoredAny>("", (file, 0o600))
            .await?;
    }
    Ok(())
}

/// Deletes the lock of another user when it is sure that no program holds it.
async fn unlink_stale(path: &Live<'_>) -> Step<bool> {
    let info = own(path, "os.lstat").part_of("", [path]).await?;
    let mode: u32 = info.field("st_mode").await?;
    if mode & KIND != USUAL || info.field::<u64>("st_nlink").await? != 1 {
        return Ok(false);
    }
    let beside = path.part_of("with_name", ["gateway.pid"]).await?;
    let record = path.other("gateway.status:_read_pid_record");
    let record = record.make("", [beside]).await?;
    let alive = path.other("gateway.status:_live_pid_from_record");
    if !alive.call::<Value>("", [record]).await?.is_null() {
        return Ok(false);
    }
    let file = match open_to_read(path).await {
        Ok(file) => file,
        Err(error) if is_a(path, &error, &["builtins:PermissionError"]).await? => {
            let text: String = own(path, "foreign_lock_recovery").call("", [path]).await?;
            return Err(HermesError::new("builtins:PermissionError", text));
        }
        Err(error) => return Err(error),
    };
    let done = async {
        let now = own(path, "os.fstat").part_of("", [file]).await?;
        if !are_same(&now, &info).await? {
            return Ok(false);
        }
        let how = FlockOperation::NonBlockingLockExclusive as u32;
        let locked = path.other("fcntl:flock").call("", (file, how)).await;
        if !is_os_free(path, locked).await? {
            return Ok(false);
        }
        // It goes away while it is locked, so no other program can get this old lock.
        let unlink = own(path, "_unlink_if_same");
        Ok(is_true(&unlink.call("", (path, &info)).await?))
    };
    let done = done.await;
    own(path, "os.close").call::<IgnoredAny>("", [file]).await?;
    done
}

async fn recovery(path: &Live<'_>) -> Step<String> {
    let path: String = path.function("builtins:str", [path]).await?;
    Ok(format!(
        "foreign_stale_lock: {path} is not readable by this user (left by a gateway run as root?) and cannot be proven \
         unheld. If `sudo lsof {path}` lists no process, run `sudo rm {path}`."
    ))
}

/// Takes the locks of all homes or of none.
async fn reserve(this: &Live<'_>, purpose: Option<&str>) -> Step<()> {
    let mut homes = Vec::new();
    for home in this.given("homes").items().await? {
        homes.push(canonical(&home).await?);
    }
    let homes = this.other("builtins:set").part_of("", [homes]).await?;
    let homes = this.other("builtins:sorted").part_of("", [homes]).await?;
    let mut added = Vec::new();
    for home in homes.items().await? {
        match reserve_one(this, &home, purpose).await {
            Ok(true) => added.push(home),
            Ok(false) => (),
            Err(error) => {
                for home in added.iter().rev() {
                    this.call::<IgnoredAny>("release", [home]).await?;
                }
                return Err(error);
            }
        }
    }
    Ok(())
}

/// Whether the lock is new here. This gateway can hold it already.
async fn reserve_one(this: &Live<'_>, home: &Live<'_>, purpose: Option<&str>) -> Step<bool> {
    if this.call("_handles.__contains__", [home]).await? {
        return Ok(false);
    }
    let how = json!({"mode": 0o700, "parents": true, "exist_ok": true});
    own(this, "make_user_dir")
        .call_named::<IgnoredAny>("", [home], how)
        .await?;
    let path = home.part_of("joinpath", ["gateway.lock"]).await?;
    let number: i64 = own(this, "_open_lock").call("", [&path]).await?;
    let open = own(this, "os.fdopen");
    let file = open.part_of_named("", (number, "r+"), json!({"encoding": "utf-8"}));
    let file = file.await?;
    if let Err(error) = sign(this, home, &path, &file, purpose).await {
        file.call::<IgnoredAny>("close", ()).await?;
        return Err(error);
    }
    this.put("_handles", home, file).await?;
    let held = async {
        let pid: Value = own(this, "os.getpid").call("", ()).await?;
        own(this, "_held_here").put("", home, pid).await
    };
    own(this, "_held_here_mutex").hold("", held).await?;
    Ok(true)
}

/// Locks the file and writes the owner into it.
async fn sign(
    this: &Live<'_>,
    home: &Live<'_>,
    path: &Live<'_>,
    file: &Live<'_>,
    purpose: Option<&str>,
) -> Step<()> {
    let text: String = this.function("builtins:str", [home]).await?;
    let take = this.other("gateway.status:_try_acquire_file_lock");
    let is_ours = is_true(&take.call("", [file]).await?) && {
        let number: Value = file.call("fileno", ()).await?;
        is_true(&own(this, "_still_names").call("", (path, number)).await?)
    };
    if !is_ours {
        let text = format!("Gateway runtime already owns profile {text}");
        return Err(HermesError::new(CONFLICT, text));
    }
    let record = this.other("gateway.status:_build_pid_record");
    let Dict(mut record) = record.call("", ()).await?;
    record.insert("hermes_home".to_owned(), text.into());
    if let Some(purpose) = purpose.filter(|purpose| !purpose.is_empty()) {
        record.insert("purpose".to_owned(), purpose.into());
    }
    let record = json_dumps(&Value::Object(record))
        .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))?;
    file.call::<IgnoredAny>("seek", [0]).await?;
    file.call::<IgnoredAny>("truncate", ()).await?;
    file.call::<IgnoredAny>("write", [record]).await?;
    file.call::<IgnoredAny>("flush", ()).await?;
    let number: Value = file.call("fileno", ()).await?;
    own(this, "os.fsync")
        .call::<IgnoredAny>("", [number])
        .await
        .map(drop)
}

async fn release(this: &Live<'_>) -> Step<()> {
    let home = canonical(&this.given("home")).await?;
    let Some(file) = this.make("_handles.pop", (&home, ())).await? else {
        return Ok(());
    };
    let forget = async {
        let held = own(this, "_held_here");
        held.call::<IgnoredAny>("pop", (&home, ())).await.map(drop)
    };
    own(this, "_held_here_mutex").hold("", forget).await?;
    let release = this.other("gateway.status:_release_file_lock");
    release.call::<IgnoredAny>("", [&file]).await?;
    file.call::<IgnoredAny>("close", ()).await.map(drop)
}

/// Gives all locks back. While a thread still writes, they stay until the program ends, and Linux gives them back.
async fn close(this: &Live<'_>) -> Step<()> {
    for thread in this.part("_writers").await?.items().await? {
        if is_true(&thread.call("is_alive", ()).await?) {
            return Ok(());
        }
    }
    this.call::<IgnoredAny>("_writers.clear", ()).await?;
    for home in this.part("homes").await?.items().await?.iter().rev() {
        this.call::<IgnoredAny>("release", [home]).await?;
    }
    Ok(())
}

async fn homes_of(ownership: &Live<'_>) -> Step<Vec<PathBuf>> {
    let Tuple::<Vec<HermesPath>> { items } = ownership.field("homes").await?;
    Ok(items.into_iter().map(|home| home.path).collect())
}

/// A program holds the lock of a home for a moment when it looks at it, or for a short time of care. This waits for them.
/// A gateway that works for one of the homes is an error at once.
async fn wait_and_reserve(ownership: &Live<'_>, most: f64) -> Step<()> {
    let cancel = match ownership.given("cancel").child("").await? {
        Some(cancel) => cancel,
        None => own(ownership, "threading.Event").part_of("", ()).await?,
    };
    let time = own(ownership, "time.monotonic");
    let homes = ownership.given("homes");
    let end = time.call::<f64>("", ()).await? + most;
    let mut has_said = false;
    while !is_true(&cancel.call("is_set", ()).await?) {
        let before = homes_of(ownership).await?;
        if let Err(error) = ownership.call::<IgnoredAny>("reserve", [&homes]).await {
            if !is_a(ownership, &error, &[CONFLICT]).await? {
                return Err(error);
            }
            let taken = own(ownership, "_conflicting_homes")
                .part_of("", [&homes])
                .await?;
            let taken = taken.items().await?;
            let mut short = Vec::new();
            for home in &taken {
                if is_short(home).await? {
                    short.push(home);
                }
            }
            if short.len() < taken.len() || time.call::<f64>("", ()).await? >= end {
                return Err(error);
            }
            let Some(first) = short.first() else {
                // The other program only looked at the lock.
                let pause = own(ownership, "PROBE_RETRY_BACKOFF_S");
                cancel.call::<IgnoredAny>("wait", [pause]).await?;
                continue;
            };
            if !has_said {
                let home: String = first.function("builtins:str", [first]).await?;
                tracing::info!(
                    "Profile {home} is held by a short session-store schema catch-up; waiting up to {most:.0}s"
                );
                has_said = true;
            }
            let pause = own(ownership, "TRANSIENT_HOLDER_POLL_S");
            cancel.call::<IgnoredAny>("wait", [pause]).await?;
            continue;
        }
        if !is_true(&cancel.call("is_set", ()).await?) {
            return Ok(());
        }
        // Nobody waits for these locks any more.
        let mut done = before;
        for home in homes.items().await? {
            let home = canonical(&home).await?;
            let HermesPath { path } = home.field("").await?;
            if !done.contains(&path) {
                ownership.call::<IgnoredAny>("release", [home]).await?;
                done.push(path);
            }
        }
    }
    let mut names = Vec::new();
    for home in homes.items().await? {
        names.push(home.function::<String>("builtins:str", [&home]).await?);
    }
    let text = format!("Reservation of {} cancelled", names.join(", "));
    let class = "gateway.runtime_ownership:ReservationCancelled";
    Err(HermesError::new(class, text))
}

/// Whether the program that holds the lock does some care, or did not write yet who it is.
async fn is_short(home: &Live<'_>) -> Step<bool> {
    let care = home.other("persistence.core.admin:BROWSE_RECONCILE_PURPOSE");
    let holder = own(home, "maintenance_holder");
    let holder: Value = holder.call("", (home, care)).await?;
    if is_true(&holder) {
        return Ok(true);
    }
    let is_unknown = own(home, "lock_record_unpublished");
    Ok(is_true(&is_unknown.call("", [home]).await?))
}

/// Holds the locks while somebody changes the files of these homes, so no gateway can start there. The same thread can
/// do this inside of itself. A gateway that holds the locks gets no permission from that.
async fn maintain(call: &Call) -> Step<()> {
    let homes = &Live::argument(call, "homes");
    let threads = own(homes, "_maintenance");
    let pid: Value = own(homes, "os.getpid").call("", ()).await?;
    let state = threads.child("state").await?;
    let outer = match &state {
        Some(state) if state.value::<Value>(0).await? == pid => state.item(1).await?,
        _ => None,
    };
    let is_outermost = outer.is_none();
    let owner = match outer {
        Some(owner) => owner,
        None => homes.other(OWNERSHIP).part_of("", ()).await?,
    };
    let before = homes_of(&owner).await?;
    let work = async {
        let purpose = json!({"purpose": homes.given("purpose")});
        owner
            .call_named::<IgnoredAny>("reserve", [homes], purpose)
            .await?;
        if is_outermost {
            let items = (pid, &owner);
            threads.set("state", Tuple { items }).await?;
        }
        call.give::<IgnoredAny>(Value::Null).await.map(drop)
    };
    let mut done = work.await;
    if let Err(error) = &done
        && is_a(homes, error, &[CONFLICT]).await?
    {
        let text = format!(
            "Exclusive maintenance refused: {}. Drain and stop the gateway, then retry.",
            error.text()
        );
        done = Err(HermesError::new(CONFLICT, text).because(error));
    }
    for home in owner.part("homes").await?.items().await?.iter().rev() {
        let HermesPath { path } = home.field("").await?;
        if !before.contains(&path) {
            owner.call::<IgnoredAny>("release", [home]).await?;
        }
    }
    if is_outermost {
        threads.set("state", ()).await?;
    }
    done
}
