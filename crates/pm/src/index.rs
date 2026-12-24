//! The variables for the programs of the package tool. It is `pm/index_config.py`, and `_base_environment` of
//! `pm/environment.py`.
//!
//! The tool `uv` installs the Python packages. Variables of the user for `uv` and for Python must not change what it
//! does, but the addresses of package servers must reach it: some networks have only a server of their own. `uv` does
//! not read the settings of `pip`, so Hermes gives it the address from there.

use std::{
    fs,
    path::{Path, PathBuf},
};

use configparser::ini::{Ini, IniDefault};

use crate::{
    Step,
    near::{Fields, value_error, variables},
    python::strip,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{HermesPath, Plain},
    },
};

const MODULE: &str = "pm.index_config";

macro_rules! named {
    ($name:literal) => {
        concat!("pm.index_config:", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    plain!(named!("is_forwarded"), &[], |call, key: String| {
        is_forwarded(&key)
    }),
    flow!(named!("pip_config_candidates"), |call, env: Plain| async {
        let files = pip_files(&Live::name(call, MODULE), fields(&env)?).await?;
        let files = files.into_iter().map(|path| HermesPath { path });
        Ok::<_, HermesError>(files.collect::<Vec<_>>())
    }),
    flow!(named!("pip_conf_index_url"), |call, env: Plain| async {
        pip_index(&Live::name(call, MODULE), fields(&env)?).await
    })
    .alone(),
    flow!(
        named!("bridged_index_settings"),
        |call, ambient: Plain| async {
            let settings = for_uv(&Live::name(call, MODULE), fields(&ambient)?).await?;
            Ok::<_, HermesError>(Plain(settings.into()))
        }
    )
    .alone(),
    flow!(
        "pm.environment:_base_environment",
        |call, env: Option<Plain>| async {
            let near = Live::name(call, "pm.environment");
            let base = match &env {
                Some(env) => own_variables(fields(env)?),
                None => base(&near).await?,
            };
            Ok::<_, HermesError>(Plain(base.into()))
        }
    )
    .alone(),
];

/// The settings of `uv` that say where packages come from, and how to get them.
const FORWARDED: &[&str] = &[
    "UV_INDEX_URL",
    "UV_EXTRA_INDEX_URL",
    "UV_DEFAULT_INDEX",
    "UV_INDEX",
    "UV_NO_INDEX",
    "UV_FIND_LINKS",
    "UV_INDEX_STRATEGY",
    "UV_KEYRING_PROVIDER",
    "UV_NATIVE_TLS",
    "UV_INSECURE_HOST",
    "UV_HTTP_TIMEOUT",
    "UV_CONCURRENT_DOWNLOADS",
    "UV_HTTP_RETRIES",
];

/// Settings of `pip`, and the ones of `uv` with the same meaning.
const FROM_PIP: [(&str, &str); 2] = [
    ("PIP_EXTRA_INDEX_URL", "UV_EXTRA_INDEX_URL"),
    ("PIP_TRUSTED_HOST", "UV_INSECURE_HOST"),
];

fn fields(env: &Plain) -> Step<&Fields> {
    env.0.as_object().ok_or_else(for_python)
}

fn is_forwarded(key: &str) -> bool {
    FORWARDED.contains(&key) || key.starts_with("UV_INDEX_")
}

fn word<'a>(env: &'a Fields, name: &str) -> &'a str {
    env.get(name)
        .and_then(|value| value.as_str())
        .unwrap_or_default()
}

/// The variables without the ones that would change the work of `uv` or of Python.
fn own_variables(env: &Fields) -> Fields {
    env.iter()
        .filter(|(name, _)| {
            let is_for_uv = name.starts_with("UV_") && !is_forwarded(name);
            !name.starts_with("PYTHON") && *name != "VIRTUAL_ENV" && !is_for_uv
        })
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

/// The variables of this process for a program of the package tool.
pub(crate) async fn base(near: &Live<'_>) -> Step<Fields> {
    let all = variables(near).await?;
    let mut base = own_variables(&all);
    base.extend(for_uv(near, &all).await?);
    Ok(base)
}

/// The settings for `uv` that these variables ask for. The ones of `pip` count when `uv` has none.
async fn for_uv(near: &Live<'_>, env: &Fields) -> Step<Fields> {
    let forwarded = env.iter().filter(|(name, _)| is_forwarded(name));
    let mut settings: Fields = forwarded
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    let own = ["UV_INDEX_URL", "UV_DEFAULT_INDEX", "UV_INDEX"];
    if own.iter().all(|name| word(&settings, name).is_empty()) {
        let address = match strip(word(env, "PIP_INDEX_URL")) {
            "" => pip_index(near, env).await?,
            address => Some(address.to_owned()),
        };
        if let Some(address) = address {
            settings.insert("UV_INDEX_URL".into(), address.into());
        }
    }
    for (pip, uv) in FROM_PIP {
        let value = strip(word(env, pip));
        if !value.is_empty() && word(&settings, uv).is_empty() {
            settings.insert(uv.into(), value.into());
        }
    }
    Ok(settings)
}

/// The files with settings that `pip` reads. A later one wins.
async fn pip_files(near: &Live<'_>, env: &Fields) -> Step<Vec<PathBuf>> {
    let explicit = word(env, "PIP_CONFIG_FILE");
    if explicit == "/dev/null" {
        return Ok(Vec::new());
    }
    let system: String = near.other("sys:platform").field("").await?;
    let home: HermesPath = near.other("pathlib:Path").call("home", ()).await?;
    let home = home.path;
    let mut files = Vec::new();
    let of_user = match system.as_str() {
        "win32" => return Err(for_python()),
        "darwin" => {
            files.push("/Library/Application Support/pip/pip.conf".into());
            let support = home.join("Library/Application Support/pip");
            if support.is_dir() {
                support
            } else {
                home.join(".config/pip")
            }
        }
        _ => {
            let folders = match word(env, "XDG_CONFIG_DIRS") {
                "" => "/etc/xdg",
                folders => folders,
            };
            let folders = folders.split(':').filter(|folder| !folder.is_empty());
            files.extend(folders.map(|folder| Path::new(folder).join("pip/pip.conf")));
            files.push("/etc/pip.conf".into());
            match word(env, "XDG_CONFIG_HOME") {
                "" => home.join(".config/pip"),
                folder => Path::new(folder).join("pip"),
            }
        }
    };
    if !Path::new(explicit).is_file() {
        files.push(home.join(".pip/pip.conf"));
        files.push(of_user.join("pip.conf"));
    }
    // The Python of Hermes: this name of `sys` is not the one of the gateway.
    let prefix: PathBuf = near.other("site:sys").field("prefix").await?;
    files.push(prefix.join("pip.conf"));
    files.extend((!explicit.is_empty()).then(|| explicit.into()));
    Ok(files)
}

/// The address of the package server in the settings of `pip`. Settings that `pip` cannot read have none.
async fn pip_index(near: &Live<'_>, env: &Fields) -> Step<Option<String>> {
    let mut rules = IniDefault::default();
    // Python takes a line before the first section as an error. No section can have this name.
    rules.default_section = "\n".into();
    rules.comment_symbols = vec!['#', ';'];
    rules.inline_comment_symbols = Some(Vec::new());
    rules.delimiters = vec!['=', ':'];
    rules.case_sensitive = true;
    rules.multiline = true;
    let mut address = None;
    let mut has_global = false;
    for file in pip_files(near, env).await? {
        let Ok(bytes) = fs::read(file) else {
            continue;
        };
        let text = String::from_utf8(bytes).map_err(|error| {
            value_error(format!("'utf-8' codec can't decode pip.conf: {error}"))
        })?;
        let mut settings = Ini::new_from_defaults(rules.clone());
        let Ok(sections) = settings.read(text) else {
            return Ok(None);
        };
        if sections.contains_key("\n") {
            return Ok(None);
        }
        has_global |= sections.contains_key("global");
        for section in ["DEFAULT", "global"] {
            let mut names = sections.get(section).into_iter().flatten();
            let found = names.find(|(name, _)| name.to_lowercase() == "index-url");
            if let Some((_, value)) = found {
                // `[global]` wins over `[DEFAULT]`, also over one in a later file.
                if section == "global" || address.as_ref().is_none_or(|(is_own, _)| !is_own) {
                    address = Some((section == "global", value.clone().unwrap_or_default()));
                }
            }
        }
    }
    let address = address.map(|(_, address)| strip(&address).to_owned());
    Ok(address.filter(|address| has_global && !address.is_empty()))
}
