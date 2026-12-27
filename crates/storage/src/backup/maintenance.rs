//! Reserve the same profile lock as the gateway, through restore publication.
//! Lock contract from Hermes v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{
    cell::RefCell,
    collections::BTreeMap,
    env,
    fs::{self, File, OpenOptions, Permissions, TryLockError},
    io::{self, Seek},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process,
};

use rustix::{
    fs::OFlags,
    process::{Pid, getuid, test_kill_process},
};
use serde_json::{Value, json};

use crate::files::{FileId, lock_file::start_ticks, resolved};

thread_local! {
    static HELD: RefCell<BTreeMap<PathBuf, File>> = const { RefCell::new(BTreeMap::new()) };
}

pub(super) struct Maintenance(Vec<PathBuf>);

impl Maintenance {
    pub(super) fn reserve(homes: [&Path; 2]) -> io::Result<Self> {
        let mut new = Self(Vec::new());
        let mut homes = homes.map(resolved);
        homes.sort();
        for home in homes {
            if HELD.with_borrow(|held| held.contains_key(&home)) {
                continue;
            }
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&home)?;
            let lock = claim(&home)?;
            HELD.with_borrow_mut(|held| held.insert(home.clone(), lock));
            new.0.push(home);
        }
        Ok(new)
    }
}

impl Drop for Maintenance {
    fn drop(&mut self) {
        for home in self.0.iter().rev() {
            HELD.with_borrow_mut(|held| drop(held.remove(home)));
        }
    }
}

fn claim(home: &Path) -> io::Result<File> {
    let path = home.join("gateway.lock");
    let mut file = match open(&path) {
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied && remove_unused(&path)? => {
            open(&path)?
        }
        result => result?,
    };
    let conflict = || {
        io::Error::new(
            io::ErrorKind::WouldBlock,
            format!(
                "Exclusive maintenance refused: Gateway runtime already owns profile {}. Drain and stop the gateway, then retry.",
                home.display()
            ),
        )
    };
    file.try_lock().map_err(|error| match error {
        TryLockError::WouldBlock => conflict(),
        TryLockError::Error(error) => error,
    })?;
    if !names_file(&path, (&file.metadata()?).into()) {
        return Err(conflict());
    }
    file.set_len(0)?;
    file.rewind()?;
    let pid = process::id();
    serde_json::to_writer(
        &file,
        &json!({
            "pid": pid, "kind": "hermes-gateway", "hermes_home": home,
            "argv": env::args_os().map(|s| s.to_string_lossy().into_owned()).collect::<Vec<_>>(),
            "start_time": start_ticks(pid),
            "pidns": fs::metadata("/proc/self/ns/pid").ok().map(|info| info.ino().to_string()),
        }),
    )?;
    file.sync_all()?;
    Ok(file)
}

fn open(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
        .open(path)?;
    let info = file.metadata()?;
    let open_to_others = info.mode() & 0o077 != 0;
    if !info.is_file() || info.uid() != getuid().as_raw() || (open_to_others && info.nlink() != 1) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "unsafe gateway lock owner or type",
        ));
    }
    if open_to_others {
        file.set_permissions(Permissions::from_mode(0o600))?;
    }
    Ok(file)
}

fn names_file(path: &Path, id: FileId) -> bool {
    fs::symlink_metadata(path).is_ok_and(|named| FileId::from(&named) == id)
}

fn remove_unused(path: &Path) -> io::Result<bool> {
    let found = fs::symlink_metadata(path)?;
    if !found.is_file()
        || found.nlink() != 1
        || live_pid_marker(&path.with_file_name("gateway.pid"))
    {
        return Ok(false);
    }
    let probe = OpenOptions::new()
        .read(true)
        .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits().cast_signed())
        .open(path)?;
    let id = FileId::from(&found);
    if FileId::from(&probe.metadata()?) != id || probe.try_lock().is_err() || !names_file(path, id)
    {
        return Ok(false);
    }
    fs::remove_file(path)?;
    Ok(true)
}

fn live_pid_marker(path: &Path) -> bool {
    let contents = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => return error.kind() != io::ErrorKind::NotFound,
    };
    let record = serde_json::from_str::<Value>(&contents).ok();
    let pid = record
        .as_ref()
        .and_then(|record| record.get("pid").unwrap_or(record).as_i64());
    let Some(pid) = pid
        .and_then(|pid| i32::try_from(pid).ok())
        .and_then(Pid::from_raw)
    else {
        return false;
    };
    !matches!(test_kill_process(pid), Err(rustix::io::Errno::SRCH))
}
