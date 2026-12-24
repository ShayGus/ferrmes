//! The lock `gateway.lock` of a home. Only one gateway can hold it.

use std::{
    fs::{File, OpenOptions},
    io,
    path::Path,
};

use crate::gateway::files::{read_object, resolve};

/// Whether another process holds the lock of the home. A lock that this gateway cannot read counts too.
pub(super) fn is_held_by_another(home: &Path, pid: i64) -> bool {
    let path = resolve(home).join("gateway.lock");
    let Ok(file) = File::open(&path) else {
        return true;
    };
    if file.try_lock().is_ok() {
        return false;
    }
    let owner = read_object(&path).and_then(|owner| owner.get("pid")?.as_i64());
    owner != Some(pid)
}

/// Whether a process holds this lock. It is an error if there is no file, or if this user cannot open it.
pub(super) fn is_held(path: &Path) -> io::Result<bool> {
    let file = OpenOptions::new().read(true).write(true).open(path)?;
    Ok(file.try_lock().is_err())
}
