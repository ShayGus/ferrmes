//! The settings of the section `terminal` as `TERMINAL_*` variables. The tool reads them there, and so do its commands.
//!
//! The rules are copied from `hermes_cli/terminal_env.py` of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::ffi::OsStr;
use std::path::Path;
use std::sync::Once;

use ferrmes_tools::json_fmt::python_json;
use ferrmes_yaml::Yaml;

use crate::host::{EnvMap, Host};
use crate::loggers;
use crate::paths::expand_user;
use crate::text::python_strip;

/// A name of a setting on each line. Behind `=` is the value that Hermes gives it without a config file.
const SETTINGS: &str = include_str!("data/settings.txt");
const BACKEND: &str = "TERMINAL_ENV";
const DOCKER_IMAGE: &str = "TERMINAL_DOCKER_IMAGE";
const DOCKER_IMAGE_PINNED: &str = "TERMINAL_DOCKER_IMAGE_PINNED";

/// Puts the settings in the environment. A setting of the config file wins over a variable, which can be old. Without a
/// section `terminal`, variables that say where commands run stay as they are.
///
/// A section that is no map, or a setting that JSON cannot hold, leaves the whole environment as it is.
pub(crate) fn bridge(host: &mut Host) {
    let section = host.config_of_start.get("terminal");
    let has_section = match section {
        None | Some(Yaml::Null) => false,
        Some(Yaml::Map(_)) => true,
        Some(_) => return,
    };
    if !has_section && host.env.contains_key(OsStr::new(BACKEND)) {
        return;
    }
    let is_broken = |name| {
        let value = section.and_then(|section| setting(section, name));
        value.is_some_and(|value| {
            matches!(value, Yaml::List(_) | Yaml::Map(_)) && is_refused_by_json(value)
        })
    };
    if setting_names().any(|(name, _)| is_broken(name)) {
        return;
    }
    let home = host.user_home();
    let env = &mut host.env;
    let has_image = env.contains_key(OsStr::new(DOCKER_IMAGE));
    let mut is_image_named = false;
    for (name, usual) in setting_names() {
        let variable = match name {
            "backend" => BACKEND.to_owned(),
            name => format!("TERMINAL_{}", name.to_uppercase()),
        };
        let named = section
            .and_then(|section| setting(section, name))
            .filter(|value| is_named(name, value))
            .map(|value| as_variable(name, value, home.as_deref()));
        let wins = has_section && named.is_some();
        is_image_named |= wins && variable == DOCKER_IMAGE;
        if !wins && env.contains_key(OsStr::new(&variable)) {
            continue;
        }
        if let Some(value) = named.or_else(|| usual.map(str::to_owned)) {
            env.insert(variable.into(), value.into());
        }
    }
    mark_image(env, is_image_named, has_image);
}

/// Each setting with its usual value.
fn setting_names() -> impl Iterator<Item = (&'static str, Option<&'static str>)> {
    SETTINGS.lines().map(|line| match line.split_once('=') {
        Some((name, usual)) => (name, Some(usual)),
        None => (line, None),
    })
}

/// Whether `json.dumps` of Python raises an error: for a date, and for a list that is inside itself.
fn is_refused_by_json(value: &Yaml) -> bool {
    match value {
        Yaml::Date(_) | Yaml::Time(_) | Yaml::ListAgain | Yaml::MapAgain => true,
        Yaml::List(items) => items.iter().any(is_refused_by_json),
        Yaml::Map(pairs) => pairs
            .iter()
            .any(|(name, value)| is_refused_by_json(name) || is_refused_by_json(value)),
        _ => false,
    }
}

/// The setting, or the backend under its old name.
fn setting<'a>(section: &'a Yaml, name: &str) -> Option<&'a Yaml> {
    let value = section.get(name);
    if name != "backend" {
        return value;
    }
    let old = section.get("env_type");
    if old.is_some() {
        static LOGGED: Once = Once::new();
        LOGGED.call_once(|| {
            tracing::warn!(
                target: loggers::SETTINGS,
                "config.yaml: `terminal.env_type` is deprecated; rename it to `terminal.backend`."
            );
        });
    }
    value.or(old)
}

/// Whether the setting has a value. A word such as `auto` for the folder is none.
fn is_named(name: &str, value: &Yaml) -> bool {
    match value {
        Yaml::Null => false,
        value if name == "cwd" => !matches!(python_strip(&value.to_text()), "." | "auto" | "cwd"),
        _ => true,
    }
}

fn as_variable(name: &str, value: &Yaml, home: Option<&Path>) -> String {
    match value {
        Yaml::List(_) | Yaml::Map(_) => ascii(&python_json(&value.to_json())),
        Yaml::Text(folder) if name == "cwd" => {
            expand_user(folder, home).to_string_lossy().into_owned()
        }
        value => value.to_text(),
    }
}

/// JSON with an escape for each letter that is not ASCII, as `json.dumps` writes it.
fn ascii(json: &str) -> String {
    let escaped = |letter: char| match letter.encode_utf16(&mut [0; 2]) {
        [_] if matches!(letter, ' '..='~') => letter.to_string(),
        [unit] => format!("\\u{unit:04x}"),
        [high, low] => format!("\\u{high:04x}\\u{low:04x}"),
        _ => String::new(),
    };
    json.chars().map(escaped).collect()
}

/// Says whether the user chose the image. Hermes takes another one of its own images only when the user did not.
fn mark_image(env: &mut EnvMap, is_named: bool, had_image: bool) {
    let is_pinned = is_named
        || env
            .get(OsStr::new(DOCKER_IMAGE_PINNED))
            .map_or(had_image, |value| value == "1");
    let value = if is_pinned { "1" } else { "0" };
    env.insert(DOCKER_IMAGE_PINNED.into(), value.into());
}
