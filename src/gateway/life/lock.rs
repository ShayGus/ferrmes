//! The lock `gateway.lock` of a home. Only one gateway can hold it.

use std::{fs::File, path::Path};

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
