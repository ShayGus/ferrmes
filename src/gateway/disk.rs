//! The gateway's minute housekeeping for the root's emergency reserve.

use std::{
    collections::HashMap,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, PoisonError},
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
    if !file_backend(backend) {
        tracing::debug!(target: "gateway.run_housekeeping_disk", "Disk reserve: config backend unavailable");
        return;
    }
    let size = configured_size(root, managed).unwrap_or_else(|| last_size.unwrap_or(DEFAULT_MB));
    *last_size = Some(size);
    reserve.ensure(size);
}

pub(super) fn read_managed_config() -> Option<Yaml> {
    let backend = std::env::var("HERMES_CONFIG_BACKEND").unwrap_or_default();
    if !file_backend(&backend) {
        return None;
    }
    managed_config(managed_dir().as_deref())
}

fn file_backend(backend: &str) -> bool {
    let backend = backend.trim();
    backend.is_empty() || backend.eq_ignore_ascii_case("file")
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
    let managed = managed_config(managed);
    let pinned = managed.as_ref().and_then(|layer| layer.get("runtime"));
    let Ok(config) = read_layer(root) else {
        return pinned
            .filter(|section| **section != Yaml::Null)
            .and_then(reserve_size);
    };
    let runtime = merged_section(config.get("runtime"), pinned);
    Some(
        runtime
            .as_ref()
            .and_then(reserve_size)
            .unwrap_or(DEFAULT_MB),
    )
}

pub(super) fn managed_config(folder: Option<&Path>) -> Option<Yaml> {
    static REPORTED: LazyLock<Mutex<HashMap<PathBuf, u64>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));

    let path = folder?.join("config.yaml");
    let metadata = fs::metadata(&path);
    let text = fs::read(&path);
    let layer = match &text {
        Ok(bytes) => std::str::from_utf8(bytes)
            .map_err(io::Error::other)
            .and_then(parse_layer),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Yaml::Null),
        Err(error) => Err(io::Error::other(error.to_string())),
    };
    match layer {
        Ok(layer) => {
            REPORTED
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&path);
            if matches!(layer, Yaml::Map(_)) {
                Some(layer)
            } else {
                None
            }
        }
        Err(error) => {
            // Startup and housekeeping share the warning, including for same-size edits within a filesystem tick.
            let mut version = DefaultHasher::new();
            if let Ok(metadata) = metadata {
                metadata.modified().ok().hash(&mut version);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    (metadata.ino(), metadata.ctime(), metadata.ctime_nsec()).hash(&mut version);
                }
            }
            match text {
                Ok(bytes) => bytes.hash(&mut version),
                Err(error) => error.kind().hash(&mut version),
            }
            let version = version.finish();
            let previous = REPORTED
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(path.clone(), version);
            if previous != Some(version) {
                tracing::warn!(target: "hermes_cli.managed_scope", "managed scope: failed to parse {}: {error} — IGNORING this managed file. Admin policy from this file is NOT being applied. Fix and restart.", path.display());
            }
            None
        }
    }
}

pub(super) fn merged_section(base: Option<&Yaml>, managed: Option<&Yaml>) -> Option<Yaml> {
    match (base, managed) {
        (base, None) | (base @ Some(Yaml::Map(_)), Some(Yaml::Null)) => base.cloned(),
        (Some(Yaml::Map(base)), Some(Yaml::Map(managed))) => {
            let mut merged = base.clone();
            for (key, value) in managed {
                if let Some((_, old)) = merged.iter_mut().find(|(current, _)| current == key) {
                    if let Some(merged) = merged_section(Some(old), Some(value)) {
                        *old = merged;
                    }
                } else {
                    merged.push((key.clone(), value.clone()));
                }
            }
            Some(Yaml::Map(merged))
        }
        (_, managed) => managed.cloned(),
    }
}

fn read_layer(folder: &Path) -> io::Result<Yaml> {
    match fs::read_to_string(folder.join("config.yaml")) {
        Ok(text) => parse_layer(&text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Yaml::Null),
        Err(error) => Err(error),
    }
}

fn parse_layer(text: &str) -> io::Result<Yaml> {
    safe_load(text.trim_start_matches('\u{feff}')).map_err(io::Error::other)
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

    // DISK-003: a null managed section cannot replace a mapping in the root's config.
    #[test]
    fn disk_watchdog_empty_admin_section_keeps_the_root_reserve() {
        let root = tempfile::tempdir().unwrap();
        let managed = tempfile::tempdir().unwrap();
        fs::write(
            root.path().join("config.yaml"),
            "runtime: {disk_reserve_mb: 1}\n",
        )
        .unwrap();
        fs::write(managed.path().join("config.yaml"), "runtime:\n").unwrap();
        let mut last_size = None;
        tend(
            root.path(),
            root.path(),
            "file",
            Some(managed.path()),
            &mut last_size,
        );
        let oracle: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/gateway/hermes/disk-watchdog.json"
        ))
        .unwrap();
        assert_eq!(
            root.path()
                .join(ferrmes_storage::disk_space::RESERVE_NAME)
                .exists(),
            oracle["reserve"]["managed_empty_exists"]
        );
        fs::write(root.path().join("config.yaml"), "runtime: [\n").unwrap();
        tend(
            root.path(),
            root.path(),
            "file",
            Some(managed.path()),
            &mut last_size,
        );
        assert_eq!(
            root.path()
                .join(ferrmes_storage::disk_space::RESERVE_NAME)
                .exists(),
            oracle["reserve"]["managed_empty_broken_root_exists"]
        );
    }

    // ferrmes-3fk: a broken administrator file must not silently drop the administrator's policy.
    #[test]
    fn disk_watchdog_reports_a_broken_managed_config() {
        let managed = tempfile::tempdir().unwrap();
        let config = managed.path().join("config.yaml");
        fs::write(&config, "runtime: [\n").unwrap();
        let output = managed.path().join("captured.log");
        let writer = fs::File::create(&output).unwrap();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(writer)
            .finish();
        let ticks = tracing::subscriber::with_default(subscriber, || {
            let mut previous = 0;
            std::array::from_fn::<_, 3, _>(|tick| {
                if tick == 2 {
                    fs::write(&config, "runtime: [bad\n").unwrap();
                }
                assert!(managed_config(Some(managed.path())).is_none());
                let current = fs::read_to_string(&output)
                    .unwrap()
                    .matches("IGNORING this managed file")
                    .count();
                current > std::mem::replace(&mut previous, current)
            })
        });
        let oracle: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/gateway/hermes/disk-watchdog.json"
        ))
        .unwrap();
        assert_eq!(
            serde_json::json!(ticks),
            oracle["reserve"]["managed_fault_warning_ticks"]
        );
        let text = fs::read_to_string(output).unwrap();
        assert!(
            text.contains(&format!(
                "WARN hermes_cli.managed_scope: managed scope: failed to parse {}:",
                config.display()
            )),
            "{text}"
        );
        assert!(text.contains("IGNORING this managed file. Admin policy from this file is NOT being applied. Fix and restart."), "{text}");
    }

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
