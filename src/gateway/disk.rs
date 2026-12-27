//! The gateway's minute housekeeping for the root's emergency reserve.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use ferrmes_storage::disk_space::Reserve;
use ferrmes_yaml::{Yaml, safe_load};
use tokio_util::sync::CancellationToken;

const DEFAULT_MB: u64 = 16;

pub(super) async fn keep_reserve(home: PathBuf, stop: CancellationToken) {
    let root = super::home::root_of(&home);
    let mut ticks = tokio::time::interval(Duration::from_secs(60));
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last_size = None;
    loop {
        tokio::select! {
            () = stop.cancelled() => return,
            _ = ticks.tick() => {}
        }
        let (root, home) = (root.clone(), home.clone());
        let tended = tokio::task::spawn_blocking(move || {
            let backend = std::env::var("HERMES_CONFIG_BACKEND").unwrap_or_default();
            let managed = managed_dir();
            tend(&root, &home, &backend, managed.as_deref(), &mut last_size);
            last_size
        })
        .await;
        match tended {
            Ok(size) => last_size = size,
            Err(error) => {
                tracing::debug!(target: "gateway.run_housekeeping_disk", "Disk reserve: {error}");
            }
        }
    }
}

fn tend(
    root: &Path,
    home: &Path,
    backend: &str,
    managed: Option<&Path>,
    last_size: &mut Option<u64>,
) {
    let reserve = Reserve::at(root);
    if reserve.release_if_full() {
        tracing::warn!(target: "gateway.run_housekeeping_disk", "{}", reserve.release_notice(home));
        return;
    }
    let backend = backend.trim();
    if !backend.is_empty() && !backend.eq_ignore_ascii_case("file") {
        tracing::debug!(target: "gateway.run_housekeeping_disk", "Disk reserve: config backend unavailable");
        return;
    }
    let size = configured_size(root, managed).unwrap_or_else(|| last_size.unwrap_or(DEFAULT_MB));
    *last_size = Some(size);
    reserve.ensure(size);
}

fn managed_dir() -> Option<PathBuf> {
    let override_dir = std::env::var("HERMES_MANAGED_DIR").unwrap_or_default();
    let path = if !override_dir.trim().is_empty() {
        override_dir.trim().into()
    } else if cfg!(unix) && std::env::var_os("PYTEST_CURRENT_TEST").is_none() {
        PathBuf::from("/etc/hermes")
    } else {
        return None;
    };
    path.is_dir().then_some(path)
}

fn configured_size(root: &Path, managed: Option<&Path>) -> Option<u64> {
    let managed = managed.and_then(|dir| read_layer(dir).ok());
    let pinned = managed.as_ref().and_then(|layer| layer.get("runtime"));
    if let Some(value) = pinned.and_then(reserve_size) {
        return Some(value);
    }
    let config = read_layer(root).ok()?;
    let user = config.get("runtime");
    // A managed mapping replaces a non-mapping user section, but otherwise keeps its unpinned fields.
    let effective = if pinned.is_some() && !matches!(user, Some(Yaml::Map(_))) {
        pinned
    } else {
        user
    };
    Some(effective.and_then(reserve_size).unwrap_or(DEFAULT_MB))
}

fn read_layer(folder: &Path) -> io::Result<Yaml> {
    match fs::read_to_string(folder.join("config.yaml")) {
        Ok(text) => safe_load(text.trim_start_matches('\u{feff}')).map_err(io::Error::other),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Yaml::Null),
        Err(error) => Err(error),
    }
}

fn reserve_size(runtime: &Yaml) -> Option<u64> {
    if !matches!(runtime, Yaml::Map(_)) {
        return Some(0);
    }
    match runtime.get("disk_reserve_mb")? {
        Yaml::Integer(digits) => Some(digits.parse().unwrap_or(0)),
        _ => Some(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // DISK-003: an unavailable backend must not strand the loop or replace the existing reserve.
    #[test]
    fn disk_watchdog_housekeeping_keeps_the_reserve_through_backend_loss() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("profiles/research");
        let config = root.path().join("config.yaml");
        let reserve = root.path().join(ferrmes_storage::disk_space::RESERVE_NAME);
        let mut last_size = None;
        fs::write(&config, "runtime: {disk_reserve_mb: 1}\n").unwrap();
        tend(root.path(), &home, "file", None, &mut last_size);
        let armed = fs::read(&reserve).unwrap();
        fs::write(&config, "runtime: {disk_reserve_mb: 0}\n").unwrap();
        tend(root.path(), &home, "missing_backend", None, &mut last_size);
        assert_eq!(fs::read(&reserve).unwrap(), armed);
        tend(root.path(), &home, "file", None, &mut last_size);
        assert!(!reserve.exists());
    }
}
