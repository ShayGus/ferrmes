//! Keep the gateway profile lock while a file of the profile changes.

use std::{
    cell::RefCell,
    collections::BTreeMap,
    env,
    fs::{self, DirBuilder, File, Metadata},
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
    process,
};

use serde_json::json;

use crate::{
    StoreError,
    files::{folder_of, resolved},
    hermes_format::{path_text, show_path},
    profile_lock::{self, OwnershipError},
};

thread_local! {
    static HELD: RefCell<BTreeMap<PathBuf, File>> = const { RefCell::new(BTreeMap::new()) };
}

pub(crate) struct Maintenance(Vec<PathBuf>);

impl Maintenance {
    pub(crate) fn reserve(homes: &[&Path]) -> Result<Self, StoreError> {
        let mut new = Self(Vec::new());
        let mut homes: Vec<_> = homes.iter().map(|home| resolved(home)).collect();
        homes.sort();
        for home in homes {
            if HELD.with_borrow(|held| held.contains_key(&home)) {
                continue;
            }
            let path = home.join("gateway.lock");
            fs::create_dir_all(folder_of(&home))
                .and_then(|()| DirBuilder::new().mode(0o700).create(&home))
                .or_else(|error| {
                    if error.kind() == std::io::ErrorKind::AlreadyExists && home.is_dir() {
                        Ok(())
                    } else {
                        Err(error)
                    }
                })
                .map_err(|source| StoreError::File {
                    path: home.clone(),
                    source,
                })?;
            let record = json!({
                "pid": process::id(), "kind": "hermes-gateway", "hermes_home": path_text(&home).to_string_lossy(),
                "argv": env::args_os().map(|s| path_text(&s).to_string_lossy().into_owned()).collect::<Vec<_>>(),
                "start_time": profile_lock::process_stat("self").map(|stat| stat.start_time),
                "pidns": fs::metadata("/proc/self/ns/pid").ok().as_ref().map(Metadata::ino).map(|id| id.to_string()),
            });
            let lock = profile_lock::lock(&path, &record).map_err(|error| match error {
                OwnershipError::AlreadyRunning(_) => StoreError::Backup(format!("Exclusive maintenance refused: Gateway runtime already owns profile {}. Drain and stop the gateway, then retry.", show_path(&home))),
                OwnershipError::Write {path, source} => StoreError::File {path, source},
                other => StoreError::Backup(other.to_string()),
            })?;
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
