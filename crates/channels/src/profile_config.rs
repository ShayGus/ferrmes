//! The parts of `config.yaml`, the settings of an administrator and the older `gateway.json` that say how a chat app is
//! set up. Delegates `config.yaml` layering, `${NAME}` expansion and overlays to `ferrmes_settings`.
//!
//! Ported from `gateway/config_loader.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).
use std::{collections::BTreeMap, path::Path};

pub use ferrmes_settings::{SettingsError, warn_unusable_yaml};
use serde_json::Value;
use tracing::warn;

/// The older settings. A file that cannot be read counts as no file.
#[must_use]
pub fn legacy_settings(home: &Path) -> Value {
    let path = home.join("gateway.json");
    let loaded = ferrmes_settings::read_optional_utf8(&path)
        .map_err(|error| error.to_string())
        .and_then(|file| {
            file.as_deref()
                .map(crate::web_client::json::parse)
                .transpose()
        });
    match loaded {
        Ok(None) => Value::Null,
        Ok(Some(data)) => {
            tracing::info!(target:"gateway.config","Loaded legacy {} — consider moving settings to config.yaml", path.display());
            data
        }
        Err(error) => {
            warn!(target:"gateway.config","Failed to load {}: {error}", path.display());
            Value::Null
        }
    }
}

/// `config.yaml` with the settings of the administrator over it, and those settings alone.
///
/// # Errors
/// The first mistake that keeps a gateway from using `config.yaml`.
pub fn yaml_layers(
    home: &Path,
    managed_dir: Option<&Path>,
    values: &BTreeMap<String, String>,
) -> Result<(Value, Value), SettingsError> {
    ferrmes_settings::yaml_layers(home, managed_dir, values, |name| {
        crate::Platform::from_name(name).is_some()
    })
}
