//! Administrator managed-scope configuration overlay.
//!
//! Ported from `hermes_cli/managed_scope.py` of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::HashMap,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, PoisonError},
};

use ferrmes_yaml::{Yaml, safe_load};
use serde_json::Value;

/// Whether the configured backend uses local `config.yaml` files.
#[must_use]
pub fn file_backend(backend: &str) -> bool {
    let backend = backend.trim();
    backend.is_empty() || backend.eq_ignore_ascii_case("file")
}

/// The administrator managed directory, if configured and present on disk.
///
/// Mirrors `get_managed_dir` in `hermes_cli/managed_scope.py`.
#[must_use]
pub fn managed_dir() -> Option<PathBuf> {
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

/// Reads the administrator `config.yaml` when the active config backend is `file`.
#[must_use]
pub fn read_managed_config() -> Option<Yaml> {
    let backend = std::env::var("HERMES_CONFIG_BACKEND").unwrap_or_default();
    if !file_backend(&backend) {
        return None;
    }
    managed_config(managed_dir().as_deref())
}

/// The folder of the administrator, if their settings fix this value.
///
/// Hermes: `is_key_managed` in `hermes_cli/managed_scope.py`.
#[must_use]
pub fn owner_of_setting(section: &str, key: Option<&str>) -> Option<PathBuf> {
    let settings = read_managed_config()?;
    let section = settings.get(section)?;
    key.map_or(Some(section), |key| section.get(key))?;
    managed_dir()
}

/// Reads `<folder>/config.yaml` as the administrator overlay, logging once per distinct broken version.
#[must_use]
pub fn managed_config(folder: Option<&Path>) -> Option<Yaml> {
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
                tracing::warn!(
                    target: "hermes_cli.managed_scope",
                    "managed scope: failed to parse {}: {error} — IGNORING this managed file. Admin policy from this file is NOT being applied. Fix and restart.",
                    path.display(),
                );
            }
            None
        }
    }
}

/// Deep-merges a managed YAML section over a user YAML section.
/// A `Null` managed value does not erase a user mapping.
#[must_use]
pub fn merged_section(base: Option<&Yaml>, managed: Option<&Yaml>) -> Option<Yaml> {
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

/// Puts `source` over `target`. Two JSON objects merge recursively; any other value replaces the old one.
pub fn overlay_json(target: &mut Value, source: &Value) {
    if let (Some(dst), Some(src)) = (target.as_object_mut(), source.as_object()) {
        for (name, value) in src {
            overlay_json(dst.entry(name.clone()).or_insert(Value::Null), value);
        }
    } else {
        *target = source.clone();
    }
}

fn parse_layer(text: &str) -> io::Result<Yaml> {
    safe_load(text.trim_start_matches('\u{feff}')).map_err(io::Error::other)
}
