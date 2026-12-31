//! Administrator managed-scope configuration overlay and model-section canonicalization.
//!
//! Ported from `hermes_cli/managed_scope.py` and `hermes_cli/config_model_section.py` of
//! Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::{HashMap, HashSet},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Write as _},
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, PoisonError},
};

use ferrmes_yaml::{Yaml, safe_load};
use serde_json::Value;

use crate::expand::{expand_texts, has_log_subscriber};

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

static REPORTED: LazyLock<Mutex<HashMap<PathBuf, u64>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Reads the administrator `config.yaml` when the active config backend is `file`.
#[must_use]
pub fn read_managed_config() -> Option<Yaml> {
    let backend = std::env::var("HERMES_CONFIG_BACKEND").unwrap_or_default();
    if !file_backend(&backend) {
        return None;
    }
    managed_config(managed_dir().as_deref())
}

/// Clears the per-version broken-managed-file suppression so the next read can emit the warning
/// again after `stderr` logging attaches.
pub fn reset_managed_warning() {
    REPORTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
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

/// Reads `<folder>/config.yaml` as the administrator overlay, logging once per distinct broken version
/// once logging is active (and writing a bare `stderr` line before logging starts, as in Hermes).
#[must_use]
pub fn managed_config(folder: Option<&Path>) -> Option<Yaml> {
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
            if has_log_subscriber() {
                REPORTED
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(&path);
            }
            if matches!(layer, Yaml::Map(_)) {
                Some(layer)
            } else {
                None
            }
        }
        Err(error) => {
            let message = format!(
                "managed scope: failed to parse {}: {error} — IGNORING this managed file. Admin policy from this file is NOT being applied. Fix and restart.",
                path.display(),
            );
            if !has_log_subscriber() {
                writeln!(io::stderr(), "{message}").ok();
                return None;
            }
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
                .insert(path, version);
            if previous != Some(version) {
                tracing::warn!(target: "hermes_cli.managed_scope", "{message}");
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

/// Promotes bare root `model: x` strings to `model: {default: x}` before deep merging:
/// always on the managed side, and on the user side when the managed `model` is a mapping.
///
/// Ported from `promote_bare_models` in `hermes_cli/managed_scope.py` of Hermes v1.0.8.
#[must_use]
pub fn promote_bare_models(mut user: Yaml, mut managed: Yaml) -> (Yaml, Yaml) {
    if let Yaml::Map(pairs) = &mut managed
        && let Some((_, value)) = pairs.iter_mut().find(|(k, _)| k.to_text() == "model")
        && let Yaml::Text(name) = value
    {
        *value = Yaml::Map(vec![(
            Yaml::Text("default".to_owned()),
            Yaml::Text(name.clone()),
        )]);
    }
    let managed_model_is_map = matches!(managed.get("model"), Some(Yaml::Map(_)));
    if managed_model_is_map
        && let Yaml::Map(pairs) = &mut user
        && let Some((_, value)) = pairs.iter_mut().find(|(k, _)| k.to_text() == "model")
        && let Yaml::Text(name) = value
    {
        *value = Yaml::Map(vec![(
            Yaml::Text("default".to_owned()),
            Yaml::Text(name.clone()),
        )]);
    }
    (user, managed)
}

/// Canonicalizes root-level model keys (`provider`, `base_url`, `context_length`, `api_base`),
/// `model.api_base`, nested `{model, default, provider}` dicts, and `model.model`/`model.name`
/// into `model.default`.
///
/// Ported from `_normalize_root_model_keys` in `hermes_cli/config_model_section.py` of Hermes v1.0.8.
#[must_use]
pub fn normalize_root_model_keys(config: Yaml) -> Yaml {
    let Yaml::Map(mut root) = config else {
        return config;
    };
    let model_in = map_get(&root, "model");
    let model_provider_non_str = model_in
        .and_then(|m| m.get("provider"))
        .is_some_and(|p| !matches!(p, Yaml::Null | Yaml::Text(_)));
    let needs_model_work = model_provider_non_str
        || matches!(model_in, Some(Yaml::Map(_)))
            && model_in.is_some_and(|m| {
                is_truthy_yaml(m.get("api_base"))
                    || is_truthy_yaml(m.get("model"))
                    || is_truthy_yaml(m.get("name"))
                    || ["default", "model", "name"]
                        .iter()
                        .any(|k| matches!(m.get(k), Some(Yaml::Map(_))))
            });
    let has_root = ["provider", "base_url", "context_length", "api_base"]
        .iter()
        .any(|k| is_truthy_yaml(map_get(&root, k)));
    if !has_root && !needs_model_work {
        return Yaml::Map(root);
    }

    let mut model = match map_remove(&mut root, "model") {
        Some(Yaml::Map(pairs)) => pairs,
        Some(other) if is_truthy_yaml(Some(&other)) => {
            vec![(Yaml::Text("default".to_owned()), other)]
        }
        _ => Vec::new(),
    };

    for key in ["default", "model", "name"] {
        if let Some(Yaml::Map(nested)) = map_get(&model, key).cloned() {
            let nested_model = map_get(&nested, "model")
                .filter(|v| is_truthy_yaml(Some(v)))
                .or_else(|| map_get(&nested, "default"))
                .map_or_default(|v| v.to_text().trim().to_owned());
            let nested_provider = map_get(&nested, "provider")
                .filter(|v| is_truthy_yaml(Some(v)))
                .map_or_default(|v| v.to_text().trim().to_owned());
            map_set(&mut model, key, Yaml::Text(nested_model));
            if !nested_provider.is_empty() {
                let outer = map_get(&model, "provider")
                    .filter(|v| is_truthy_yaml(Some(v)))
                    .map_or_default(|v| v.to_text().trim().to_owned());
                if outer.is_empty() || outer == "auto" {
                    map_set(&mut model, "provider", Yaml::Text(nested_provider));
                }
            }
            for (extra_key, _) in &nested {
                let extra = extra_key.to_text();
                if matches!(extra.as_str(), "model" | "default" | "provider") {
                    continue;
                }
                warn_discarded_model_key(key, &extra);
            }
        }
    }

    for key in ["provider", "base_url", "context_length"] {
        if let Some(root_val) = map_remove(&mut root, key)
            && is_truthy_yaml(Some(&root_val))
            && !is_truthy_yaml(map_get(&model, key))
        {
            map_set(&mut model, key, root_val);
        }
    }

    if let Some(provider) = map_get(&model, "provider")
        && !matches!(provider, Yaml::Null | Yaml::Text(_))
    {
        let coerced = Yaml::Text(provider.to_text().trim().to_owned());
        map_set(&mut model, "provider", coerced);
    }

    let root_api_base = map_remove(&mut root, "api_base");
    let model_api_base = map_remove(&mut model, "api_base");
    for alias in [root_api_base, model_api_base].into_iter().flatten() {
        if is_truthy_yaml(Some(&alias)) && !is_truthy_yaml(map_get(&model, "base_url")) {
            map_set(&mut model, "base_url", alias);
        }
    }

    let alias = map_get(&model, "model")
        .filter(|v| is_truthy_yaml(Some(v)))
        .or_else(|| map_get(&model, "name").filter(|v| is_truthy_yaml(Some(v))))
        .cloned();
    if !is_truthy_yaml(map_get(&model, "default"))
        && let Some(alias) = alias
    {
        map_set(&mut model, "default", alias);
    }
    if is_truthy_yaml(map_get(&model, "default")) {
        map_remove(&mut model, "model");
        map_remove(&mut model, "name");
    }

    map_set(&mut root, "model", Yaml::Map(model));
    Yaml::Map(root)
}

/// Expands user and managed layers once, normalizes model keys, promotes bare models,
/// and deep-merges the managed layer over the user layer.
///
/// Mirrors `apply_managed_overlay` (`hermes_cli/managed_scope.py`) and `_effective`
/// (`hermes_cli/config_effective.py`) of Hermes v1.0.8.
#[must_use]
pub fn apply_managed_overlay(
    user: Option<&Yaml>,
    managed: Option<&Yaml>,
    expand_user: &impl Fn(String) -> String,
    expand_managed: &impl Fn(String) -> String,
) -> Yaml {
    let expanded_user = user.map_or(Yaml::Null, |yaml| expand_texts(yaml, expand_user));
    let normalized_user = normalize_root_model_keys(expanded_user);
    let Some(managed) = managed else {
        return normalized_user;
    };
    let expanded_managed = expand_texts(managed, expand_managed);
    let normalized_managed = normalize_root_model_keys(expanded_managed);
    let (user, managed) = promote_bare_models(normalized_user, normalized_managed);
    let merged = merged_section(Some(&user), Some(&managed)).unwrap_or(Yaml::Null);
    normalize_root_model_keys(merged)
}

fn map_get<'a>(pairs: &'a [(Yaml, Yaml)], key: &str) -> Option<&'a Yaml> {
    pairs
        .iter()
        .find(|(k, _)| matches!(k, Yaml::Text(name) if name == key))
        .map(|(_, v)| v)
}

fn map_remove(pairs: &mut Vec<(Yaml, Yaml)>, key: &str) -> Option<Yaml> {
    let idx = pairs
        .iter()
        .position(|(k, _)| matches!(k, Yaml::Text(name) if name == key))?;
    Some(pairs.remove(idx).1)
}

fn map_set(pairs: &mut Vec<(Yaml, Yaml)>, key: &str, value: Yaml) {
    if let Some((_, existing)) = pairs
        .iter_mut()
        .find(|(k, _)| matches!(k, Yaml::Text(name) if name == key))
    {
        *existing = value;
    } else {
        pairs.push((Yaml::Text(key.to_owned()), value));
    }
}

fn is_truthy_yaml(value: Option<&Yaml>) -> bool {
    match value {
        None | Some(Yaml::Null) => false,
        Some(Yaml::Bool(b)) => *b,
        Some(Yaml::Integer(s)) => s != "0",
        Some(Yaml::Float(f)) => *f != 0.0,
        Some(Yaml::Text(s)) => !s.is_empty(),
        Some(Yaml::List(items)) => !items.is_empty(),
        Some(Yaml::Map(pairs)) => !pairs.is_empty(),
        Some(Yaml::Date(_) | Yaml::Time(_) | Yaml::ListAgain | Yaml::MapAgain) => true,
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

fn warn_discarded_model_key(key: &str, extra: &str) {
    static WARNED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));
    let tag = format!("discarded:{key}.{extra}");
    if WARNED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(tag)
    {
        crate::expand::warn_config(&format!(
            "config.yaml: unsupported model.{key}.{extra} is discarded when normalizing the model ID; move it to model.{extra} if intended",
        ));
    }
}

fn parse_layer(text: &str) -> io::Result<Yaml> {
    safe_load(text.trim_start_matches('\u{feff}')).map_err(io::Error::other)
}
