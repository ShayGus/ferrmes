//! The gateway's minute housekeeping for the root's emergency reserve.

use std::{fs, io, path::Path, time::Duration};

use ferrmes_storage::disk_space::{Reserve, process_paths};
use ferrmes_yaml::{Yaml, safe_load};
use tokio_util::sync::CancellationToken;

const DEFAULT_MB: u64 = 16;

pub(super) async fn keep_reserve(stop: CancellationToken) {
    let mut ticks = tokio::time::interval(Duration::from_secs(60));
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last_size = None;
    loop {
        tokio::select! {
            () = stop.cancelled() => return,
            _ = ticks.tick() => {}
        }
        let tended = tokio::task::spawn_blocking(move || {
            if let Some((root, home)) = process_paths() {
                let backend = std::env::var("HERMES_CONFIG_BACKEND").unwrap_or_default();
                tend(&root, &home, &backend, &mut last_size);
            }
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

fn tend(root: &Path, home: &Path, backend: &str, last_size: &mut Option<u64>) {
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
    let size = configured_size(root).unwrap_or_else(|| last_size.unwrap_or(DEFAULT_MB));
    *last_size = Some(size);
    reserve.ensure(size);
}

fn configured_size(root: &Path) -> Option<u64> {
    let text = match fs::read_to_string(root.join("config.yaml")) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Some(DEFAULT_MB),
        Err(_) => return None,
    };
    let config = safe_load(&text).ok()?;
    let Some(runtime) = config.get("runtime") else {
        return Some(DEFAULT_MB);
    };
    if !matches!(runtime, Yaml::Map(_)) {
        return Some(0);
    }
    Some(match runtime.get("disk_reserve_mb") {
        None => DEFAULT_MB,
        Some(Yaml::Integer(digits)) => digits.parse().unwrap_or(0),
        _ => 0,
    })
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
        tend(root.path(), &home, "file", &mut last_size);
        let armed = fs::read(&reserve).unwrap();
        fs::write(&config, "runtime: {disk_reserve_mb: 0}\n").unwrap();
        tend(root.path(), &home, "missing_backend", &mut last_size);
        assert_eq!(fs::read(&reserve).unwrap(), armed);
        tend(root.path(), &home, "file", &mut last_size);
        assert!(!reserve.exists());
    }
}
