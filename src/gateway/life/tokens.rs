//! The locks that all gateways of this user share: for one bot, only one gateway can work. It is a part of
//! `gateway/status.py`, `gateway/status_scoped_locks.py` and `gateway/status_lock_dir.py` of Hermes.
//!
//! A lock is a file with the record of the gateway that has it. The next gateway takes it over when that process is
//! gone. A gateway in a container has its own numbers, so there the lock of its home answers.

use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde_json::{Map, Value, json};

use super::{
    command_line::{LAUNCHERS, Launchers},
    homes::{HOMES, Homes, PID_FILE, as_path, hash, lock_beside, lock_folder, lock_of},
    lock, process,
    records::{
        ARGV, PID, Record, command_line, conflict, own_record, pid_of, read, read_pid, remove,
        start_of, write, write_new,
    },
};
use crate::gateway::{
    python::{is_true, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Plain, Tuple, to_text},
    },
    time::now,
};

/// The homes whose lock this process holds.
const HELD: &str = "gateway.runtime_ownership:process_ownership.homes";
const FOLDER: [&str; 2] = ["$env:HERMES_GATEWAY_LOCK_DIR", "$env:XDG_STATE_HOME"];
/// What [`acquire`] needs.
const ACQUIRE: &[&str] = &[
    HOMES[0], HOMES[1], HOMES[2], HOMES[3], FOLDER[0], FOLDER[1], PID, ARGV, LAUNCHERS, HELD,
];

/// What [`Owners`] needs.
const OWNERS: &[&str] = &[HOMES[0], HOMES[1], HOMES[2], HOMES[3], HELD];
const STALE: &[&str] = &[HOMES[0], HOMES[1], HOMES[2], HOMES[3], HELD, LAUNCHERS];

pub(super) const RULES: &[Rule] = &[
    Rule::plain("gateway.status:acquire_scoped_lock", ACQUIRE, |call| {
        let (scope, identity): (String, String) = (call.get("scope")?, call.get("identity")?);
        let path = lock_of(call, &scope, &identity)?;
        // Python tells the user when this user cannot use the folder.
        let taken = acquire(call, &path, &scope, &identity).ok()??;
        warned(|folders| Some(folders.remove(path.parent()?)));
        Answer::of(&taken)
    })
    .alone(),
    Rule::plain("gateway.status:_acquire_scoped_lock_at", ACQUIRE, |call| {
        let HermesPath { path } = call.get("lock_path")?;
        let (scope, identity): (String, String) = (call.get("scope")?, call.get("identity")?);
        Answer::of(&acquire(call, &path, &scope, &identity).ok()??)
    })
    .alone(),
    plain!(
        "gateway.status_scoped_locks:scoped_lock_pid_is_ours",
        &[],
        |call, record: Record| { is_from_here(&record) }
    )
    .alone(),
    Rule::plain(
        "gateway.status_scoped_locks:scoped_lock_record_is_own_home",
        HOMES,
        |call| {
            let record: Option<Record> = call.get("record")?;
            let homes = Homes::of(call)?;
            Some(
                record
                    .is_some_and(|record| is_of_home(&homes, &record))
                    .into(),
            )
        },
    )
    .alone(),
    plain!(
        "gateway.status_scoped_locks:scoped_lock_conflict",
        HOMES,
        |call, existing: Option<Record>, resource_desc: String| {
            let items = in_use(
                &Homes::of(call)?,
                &existing.unwrap_or_default(),
                &resource_desc,
            )?;
            Tuple { items }
        }
    )
    .alone(),
    plain!(
        "gateway.status_scoped_locks:_same_owner",
        &[],
        |call, existing: Record, holder: Option<Record>| is_same_owner(&existing, holder.as_ref())
    )
    .alone(),
    plain!(
        "gateway.status_scoped_locks:_foreign_owner_is_live",
        OWNERS,
        |call, existing: Record| Owners::of(call)?.works_elsewhere(&existing)
    )
    .alone(),
    plain!(
        "gateway.status_scoped_locks:_scoped_lock_record_is_stale",
        STALE,
        |call, existing: Record, existing_pid: Option<i64>| {
            Owners::of(call)?.is_gone(&Launchers::of(call)?, &existing, existing_pid)
        }
    )
    .alone(),
    plain!(
        "gateway.status_scoped_locks:release_scoped_lock",
        &[
            "$env:HOME",
            FOLDER[0],
            FOLDER[1],
            "gateway.status_scoped_locks:os.getpid()"
        ],
        |call, scope: String, identity: String| {
            let own: i64 = call.need("gateway.status_scoped_locks:os.getpid()")?;
            let path = lock_of(call, &scope, &identity)?;
            let record = read(&path, false).ok()?.unwrap_or_default();
            if record.get("pid") == Some(&own.into()) && is_from_here(&record) {
                remove(&path);
            }
        }
    )
    .alone(),
    plain!(
        "gateway.status_scoped_locks:release_all_scoped_locks",
        &["$env:HOME", FOLDER[0], FOLDER[1]],
        |call, owner_pid: Option<i64>, owner_start_time: Option<Value>| {
            release_all(&lock_folder(call)?, owner_pid, owner_start_time.as_ref())
        }
    )
    .alone(),
    flow!(
        "gateway.status_lock_dir:unusable_lock_dir",
        |call, lock_dir: HermesPath, exc: HermesError| async {
            let near = Live::argument(call, "exc");
            let folder = lock_dir.path;
            let is_new = warned(|folders| Some(folders.insert(folder.clone()))).unwrap_or_default();
            let text: String = near.function("builtins:str", [&near]).await?;
            let remedy = "gateway.status_lock_dir:unusable_dir_remedy";
            let remedy: String = near.function(remedy, [as_path(folder.clone())]).await?;
            let name = folder.display();
            let line = format!(
                "Gateway lock directory {name} is not usable by this process ({text}); it was likely created by an \
                 elevated (administrator) Hermes. Platforms that need a token lock stay down until it is repaired. To \
                 repair, {remedy}"
            );
            if is_new {
                tracing::warn!("{line}");
            } else {
                tracing::debug!("{line}");
            }
            let text = format!("gateway lock directory is not usable: {text}");
            let unusable = "gateway.status_lock_dir:ScopedLockDirUnusable";
            let given = (exc.field("errno"), text, folder.to_string_lossy());
            let error = near.made_by(unusable, given).await?;
            Ok::<_, HermesError>(error)
        }
    ),
    plain!(
        "gateway.status_lock_dir:unusable_lock_dir_recovered",
        &[],
        |call, lock_dir: HermesPath| {
            warned(|folders| Some(folders.remove(&lock_dir.path)));
        }
    ),
    plain!(
        "gateway.status_lock_dir:reset_unusable_lock_dir_reports",
        &[],
        || {
            warned(|folders| {
                folders.clear();
                Some(())
            });
        }
    ),
    plain!(
        "gateway.status_lock_dir:unusable_lock_dir_reported",
        &[],
        |call, lock_dir: HermesPath| {
            warned(|folders| Some(folders.contains(&lock_dir.path))).unwrap_or_default()
        }
    ),
];

/// The folders that the log already named as broken. Each platform tries again and again, and one line is enough.
fn warned<T>(work: impl FnOnce(&mut BTreeSet<PathBuf>) -> Option<T>) -> Option<T> {
    static FOLDERS: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
    work(&mut *FOLDERS.lock().ok()?)
}

/// Whether the number in a record is one of this computer or container, so that it can be compared here.
pub(super) fn is_from_here(record: &Record) -> bool {
    match record.get("pidns") {
        None | Some(Value::Null) => true,
        Some(space) => process::namespace().is_some_and(|own| *space == *own),
    }
}

fn home_of(record: &Record) -> Option<&Path> {
    let home = record.get("hermes_home")?.as_str()?;
    (!strip(home).is_empty()).then_some(home.as_ref())
}

/// Whether the lock belongs to a gateway of this home. That is nearly always the last one, which still ends.
fn is_of_home(homes: &Homes, record: &Record) -> bool {
    home_of(record).is_some_and(|home| homes.is_same(home, &homes.own))
}

/// What the user reads when another gateway has the lock, and whether that gateway is of this home.
fn in_use(homes: &Homes, record: &Record, what: &str) -> Option<(String, bool)> {
    let pid = record.get("pid").filter(|pid| is_true(pid));
    let number = match pid {
        Some(pid) => format!(" (PID {})", to_text(pid)?),
        None => String::new(),
    };
    if is_of_home(homes, record) {
        let text = format!(
            "{what} is still held by another process of this Hermes home{number}, usually the previous gateway \
             shutting down; retrying until it is released."
        );
        return Some((text, true));
    }
    let text = match homes.owner(record) {
        Some(name) => format!(
            "{what} already in use by the '{name}' profile gateway{number}. Stop that gateway first (hermes --profile \
             {name} gateway stop)."
        ),
        None => format!("{what} already in use{number}. Stop the other gateway first."),
    };
    Some((text, false))
}

/// Whether the gateway that holds the lock of a home is the one that wrote the other record. Without a full record,
/// nobody knows that it is another one.
fn is_same_owner(record: &Record, holder: Option<&Record>) -> bool {
    let Some(holder) = holder.filter(|holder| holder.get("pid").is_some_and(is_true)) else {
        return true;
    };
    let space = |record: &Record| record.get("pidns").cloned().unwrap_or_default();
    pid_of(holder) == pid_of(record)
        && space(holder) == space(record)
        && !conflict(start_of(record), start_of(holder))
}

/// What this gateway knows about the owners of the locks.
struct Owners {
    homes: Homes,
    /// The homes whose lock this process holds.
    held: Vec<HermesPath>,
}

impl Owners {
    fn of(call: &Call) -> Option<Self> {
        let Tuple { items: held } = call.need(HELD)?;
        Some(Self {
            homes: Homes::of(call)?,
            held,
        })
    }

    /// Whether a gateway in another container still works. It holds the lock of its home as long as it lives. Another
    /// kind of program never takes that lock, so nobody knows whether it is gone.
    fn works_elsewhere(&self, record: &Record) -> bool {
        let Some(home) = home_of(record) else {
            return true;
        };
        if is_of_a_program(record) {
            return true;
        }
        let Some(real) = self.homes.real(home) else {
            return true;
        };
        let is_ours = self.held.iter().any(|held| held.path == real);
        !is_ours
            && lock::is_held(&lock_beside(&real.join(PID_FILE))).unwrap_or(true)
            && is_same_owner(record, read_pid(&home.join("gateway.lock")).as_ref())
    }

    /// Whether another gateway can take the lock.
    fn is_gone(&self, launchers: &Launchers, record: &Record, pid: Option<i64>) -> bool {
        let Some(pid) = pid else {
            return true;
        };
        if !is_from_here(record) {
            if !self.works_elsewhere(record) {
                return true;
            }
            let text = |name, other: &str| {
                let value = record.get(name).filter(|value| is_true(value));
                value.and_then(to_text).unwrap_or_else(|| other.to_owned())
            };
            tracing::warn!(
                "Scoped lock for {} is held by PID {pid} in another PID namespace ({}), whose gateway.lock in {} is \
                 held or cannot be checked; treating it as live.",
                text("scope", "?"),
                text("pidns", "None"),
                text("hermes_home", "an unrecorded home"),
            );
            return false;
        }
        if !process::exists(pid) {
            return true;
        }
        let (recorded, now) = (start_of(record), json!(process::start(pid)));
        if conflict(recorded, &now) {
            return true;
        }
        let line = command_line(pid);
        let is_gateway = line.as_ref().is_some_and(|line| launchers.is_gateway(line));
        if !is_of_a_program(record) && !is_gateway {
            let is_unclear = recorded.is_null() || now.is_null();
            if line.is_some() || is_unclear && !launchers.is_record_of_a_gateway(record) {
                return true;
            }
        }
        process::is_stopped(pid)
    }
}

/// Whether the owner is no gateway, for example the program that sets up a bot.
fn is_of_a_program(record: &Record) -> bool {
    let kind = record
        .get("metadata")
        .and_then(|about| about.get("owner_kind"));
    kind.is_some_and(|kind| kind == "process")
}

/// Whether the lock is taken, and the record that was there before.
type Taken = Tuple<(bool, Option<Plain>)>;

/// Takes a lock.
/// `None` is something that only Python can do.
fn acquire(call: &Call, path: &Path, scope: &str, identity: &str) -> io::Result<Option<Taken>> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    // A lock that this user cannot read is an error, and not one that another gateway has.
    match fs::File::open(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let parts = || {
        let owners = Owners::of(call)?;
        let mut record = own_record(call)?;
        let Plain(about) = call.get("metadata")?;
        let about = if is_true(&about) {
            about
        } else {
            Map::new().into()
        };
        record.insert("scope".to_owned(), scope.into());
        record.insert("identity_hash".to_owned(), hash(identity).into());
        record.insert("metadata".to_owned(), about);
        record.insert("updated_at".to_owned(), now().into());
        if let Some(name) = owners.homes.label(&owners.homes.own) {
            record.insert("profile".to_owned(), name.into());
        }
        Some((
            owners,
            Launchers::of(call)?,
            call.need(PID)?,
            Value::Object(record),
        ))
    };
    let Some((owners, launchers, own, record)) = parts() else {
        return Ok(None);
    };
    let answer = |is_ours, old: Option<Record>| {
        let items = (is_ours, old.map(|old| Plain(old.into())));
        Ok(Some(Tuple { items }))
    };
    let Ok(old) = read(path, false) else {
        return Ok(None);
    };
    if old.is_none() {
        // Another gateway can end between the two steps that make a lock.
        remove(path);
    }
    if let Some(old) = old.filter(|old| !old.is_empty()) {
        let pid = pid_of(&old);
        if pid == Some(own) && is_from_here(&old) {
            write(path, &record)?;
            return answer(true, Some(old));
        }
        if !owners.is_gone(&launchers, &old, pid) {
            return answer(false, Some(old));
        }
        // Only one of two gateways can move the file away.
        let mut name = path.file_name().unwrap_or_default().to_owned();
        name.push(".stale");
        let grave = path.with_file_name(name);
        if fs::rename(path, &grave).is_ok() {
            remove(&grave);
        }
    }
    match write_new(path, &record) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            answer(false, read(path, false).ok().flatten())
        }
        done => {
            done?;
            answer(true, None)
        }
    }
}

/// Removes the locks of a gateway that is gone, or all of them. Returns how many.
fn release_all(folder: &Path, pid: Option<i64>, start: Option<&Value>) -> usize {
    let is_wanted = |path: &Path| {
        let Some(pid) = pid else {
            return true;
        };
        let record = read(path, false).ok().flatten().unwrap_or_default();
        let is_same_start = start.is_none_or(|start| start_of(&record) == start);
        pid_of(&record) == Some(pid) && is_from_here(&record) && is_same_start
    };
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let locks = files.map(|file| file.path()).filter(|path| {
        path.file_name()
            .is_some_and(|name| name.as_encoded_bytes().ends_with(b".lock"))
    });
    locks
        .filter(|path| is_wanted(path) && fs::remove_file(path).is_ok())
        .count()
}

/// The error for a home that a function cannot find.
pub(super) fn unknown_home() -> HermesError {
    HermesError::new(
        "builtins:RuntimeError",
        "the home of the gateway is unknown",
    )
}
