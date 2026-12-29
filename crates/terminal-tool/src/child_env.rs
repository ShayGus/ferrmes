//! The environment of a command: that of the program without the keys of Hermes, with a full `PATH` and the names of the
//! chat.
//!
//! The rules are copied from `terminal_backends/local.py` of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use ferrmes_tools::json_fmt::sha256_hex;
use ferrmes_types::str_repr;
use ferrmes_yaml::Yaml;

use crate::env_policy::{
    NamedKeys, is_always_hidden, is_buzz, is_internal_secret, is_key_of_hermes, is_provider_key,
};
use crate::errors::key_error;
use crate::home::{apply_home, user_folder};
use crate::host::{EnvMap, Host};
use crate::loggers;
use crate::paths::{entries, join_once, real};
use crate::script::is_shell_name;
use crate::text::python_strip;

/// A variable with this prefix gives a command a key that it would not get.
const FORCE: &str = "_HERMES_FORCE_";
/// A digest that says which values came from the config file.
const BRIDGED: &str = "HERMES_BRIDGED_";
/// The usual folders of programs, for a program that starts with a short `PATH`.
const USUAL_PATH: &str = "/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";
/// With these a tool such as `uv` would change the Python environment of Hermes and not the one of the project.
const PYTHON_MARKERS: [&str; 3] = ["VIRTUAL_ENV", "CONDA_PREFIX", "PYTHONHOME"];
/// What a supervisor such as systemd tells only the program that it started.
const SUPERVISOR_NAMES: [&str; 6] = [
    "HERMES_LAUNCHD_LABEL",
    "HERMES_GATEWAY_EXTERNAL_SUPERVISOR",
    "NOTIFY_SOCKET",
    "WATCHDOG_USEC",
    "WATCHDOG_PID",
    "HERMES_SERVE_HEADLESS",
];

/// The setting `terminal.env_passthrough` of each home, as the first command found it. A command can change the config
/// file, and it must not give itself a secret that way. So a new value counts after a restart, as in Hermes.
#[derive(Debug, Default)]
pub(crate) struct Passthrough(Mutex<BTreeMap<PathBuf, Arc<BTreeSet<String>>>>);

impl Passthrough {
    fn of(&self, host: &Host, keys: &NamedKeys) -> Arc<BTreeSet<String>> {
        let mut homes = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let names = homes
            .entry(real(&host.hermes_home))
            .or_insert_with(|| Arc::new(accepted_names(host, keys)));
        Arc::clone(names)
    }
}

/// The names in the setting without the keys of Hermes itself.
fn accepted_names(host: &Host, keys: &NamedKeys) -> BTreeSet<String> {
    let names = match host.terminal_setting("env_passthrough") {
        Some(Yaml::List(names)) => names.as_slice(),
        _ => &[],
    };
    let names = names.iter().filter_map(|name| match name {
        Yaml::Text(name) => Some(python_strip(name)),
        _ => None,
    });
    let is_free = |name: &&str| {
        let is_refused = is_key_of_hermes(name, keys);
        if is_refused {
            tracing::warn!(
                target: loggers::PASSTHROUGH,
                "env passthrough: refusing to register Hermes provider credential {} from config.yaml (blocked by \
                 _HERMES_PROVIDER_ENV_BLOCKLIST). Operator configuration must not override the execute_code sandbox's \
                 credential scrubbing; see GHSA-rhgp-j443-p4rf.",
                str_repr(*name)
            );
        }
        !is_refused
    };
    names
        .filter(|name| !name.is_empty())
        .filter(is_free)
        .map(str::to_owned)
        .collect()
}

/// The names whose value a command gets or does not get, for one call.
#[derive(Debug)]
pub(crate) struct KeyRules {
    named: NamedKeys,
    plugin_secrets: BTreeSet<String>,
    allowed: BTreeSet<String>,
}

impl KeyRules {
    pub(crate) fn new(host: &Host, passthrough: &Passthrough) -> Self {
        let named = NamedKeys::from_config(&host.raw_config, |name| host.variable(name));
        let from_config = passthrough.of(host, &named);
        let from_config = from_config.iter().map(String::as_str);
        let of_skills = host.skill_variables.iter().map(|name| python_strip(name));
        // A name can become a key of Hermes after the start, so each call looks again.
        let allowed = from_config
            .chain(of_skills)
            .filter(|name| !name.is_empty() && !is_key_of_hermes(name, &named))
            .map(str::to_owned)
            .collect();
        Self {
            named,
            plugin_secrets: host
                .plugin_secrets
                .iter()
                .map(|name| name.to_uppercase())
                .collect(),
            allowed,
        }
    }

    /// Whether the value stays out of a command.
    fn hides(&self, name: &str, is_buzz_agent: bool) -> bool {
        let is_own = is_buzz_agent && is_buzz(name);
        is_internal_secret(name)
            || (is_always_hidden(name) && !is_own)
            || ((is_provider_key(name, &self.named)
                || self.plugin_secrets.contains(&name.to_uppercase()))
                && !is_own
                && !self.allowed.contains(name))
    }

    /// The names that a snapshot of the shell must not keep: the keys that the settings and the plugins name, in each
    /// spelling that the shell can hold.
    pub(crate) fn excluded(&self, captured: &BTreeSet<String>) -> BTreeSet<String> {
        let live = captured.iter().map(String::as_str).filter(|name| {
            self.named.contains(name) || self.plugin_secrets.contains(&name.to_uppercase())
        });
        self.named
            .iter()
            .chain(self.plugin_secrets.iter().map(String::as_str))
            .chain(live)
            .filter(|name| is_shell_name(name))
            .map(str::to_owned)
            .collect()
    }
}

/// Where a command runs. Hermes builds the two environments in two places, which do not do the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Foreground,
    Background,
}

/// The environment of a command on this computer.
pub(crate) fn command_env(host: &Host, rules: &KeyRules, place: Place) -> io::Result<EnvMap> {
    let mut source = host.env.clone();
    drop_bridged(&mut source)?;
    // Hermes looks for the programs of the user in both places, so without a home folder no command runs.
    let user_folder = user_folder(host)?;
    let is_buzz_agent = is_buzz_agent(host);
    let mut env = EnvMap::new();
    for (name, value) in &source {
        let text = name.to_string_lossy();
        if let Some(forced) = text.strip_prefix(FORCE) {
            if place == Place::Foreground && !is_internal_secret(forced) {
                env.insert(forced.into(), value.clone());
            }
        } else if !rules.hides(&text, is_buzz_agent) {
            env.insert(name.clone(), value.clone());
        }
    }
    let path = env.get(OsStr::new("PATH")).cloned().unwrap_or_default();
    let path = match place {
        Place::Foreground => with_program_dir(&full_path(&path, host, &user_folder), host),
        Place::Background => with_program_dir(&path, host),
    };
    env.insert("PATH".into(), path);
    apply_home(host, &mut env);
    for (name, value) in &host.session_env {
        match value {
            Some(value) => env.insert(name.into(), value.into()),
            None => env.shift_remove(OsStr::new(name)),
        };
    }
    for name in PYTHON_MARKERS {
        env.shift_remove(OsStr::new(name));
    }
    drop_supervisor(&mut env);
    // A `hermes chat` that this command starts then knows that no person asked for it.
    env.insert("HERMES_TURN_LINEAGE".into(), "1".into());
    Ok(env)
}

fn is_buzz_agent(host: &Host) -> bool {
    const PLATFORM: &str = "HERMES_SESSION_PLATFORM";
    let platform = match host.session_env.get(PLATFORM) {
        Some(platform) => platform.clone(),
        None => host.variable(PLATFORM),
    };
    host.variable("BUZZ_MANAGED_AGENT")
        .is_some_and(|value| !value.is_empty())
        || platform.is_some_and(|platform| python_strip(&platform).to_lowercase() == "buzz")
}

/// Takes the values out that came from the config file. A gateway that a command starts must read its own file.
fn drop_bridged(env: &mut EnvMap) -> io::Result<()> {
    let markers: Vec<OsString> = env
        .keys()
        .filter(|name| name.to_string_lossy().to_uppercase().starts_with(BRIDGED))
        .cloned()
        .collect();
    for marker in &markers {
        let text = marker.to_string_lossy();
        let name = OsStr::new(&text[BRIDGED.len()..]);
        let digest = env.get(name).map(|value| {
            let digest = sha256_hex(&value.to_string_lossy());
            OsString::from(format!("sha256:{digest}"))
        });
        if digest.is_some() && digest.as_ref() == env.get(marker) {
            env.shift_remove(name);
        }
    }
    for marker in &markers {
        // A digest can name another digest. Python then takes the second one out twice, which is an error.
        if env.shift_remove(marker).is_none() {
            return Err(key_error(&marker.to_string_lossy()));
        }
    }
    Ok(())
}

/// `PATH` with the usual folders at its end.
fn full_path(path: &OsStr, host: &Host, user_folder: &Path) -> OsString {
    let usual = entries(OsStr::new(USUAL_PATH));
    let managed = Some(host.hermes_home.join("bin")).filter(|folder| folder.is_dir());
    let of_user = Some(user_folder.join(".local/bin")).filter(|folder| folder.is_dir());
    let own = entries(path).into_iter();
    let all: Vec<PathBuf> = own.chain(usual).chain(managed).chain(of_user).collect();
    join_once(all.iter().map(Path::new))
}

/// `PATH` with the folder of this program at its start, when no other place in it has the folder.
fn with_program_dir(path: &OsStr, host: &Host) -> OsString {
    let own = entries(path);
    let missing = host.program_dir.as_deref().filter(|folder| {
        !own.iter()
            .any(|entry| entry.as_os_str() == folder.as_os_str())
    });
    let Some(folder) = missing else {
        return path.to_owned();
    };
    let mut result = folder.as_os_str().to_owned();
    for entry in &own {
        result.push(":");
        result.push(entry);
    }
    result
}

/// Takes out what belongs to the program that a supervisor started. A gateway that a command starts would otherwise wait
/// for that supervisor. The marker that stays keeps such a gateway on the same profile.
fn drop_supervisor(env: &mut EnvMap) {
    let value = |name: &str| {
        env.get(OsStr::new(name))
            .map_or_default(|value| value.to_string_lossy().into_owned())
    };
    let has_external = matches!(
        python_strip(&value("HERMES_GATEWAY_EXTERNAL_SUPERVISOR"))
            .to_lowercase()
            .as_str(),
        "1" | "true" | "yes" | "on"
    );
    if has_external || !value("HERMES_SUPERVISED_CHILD").is_empty() {
        env.insert("HERMES_GATEWAY_PROFILE_PIN".into(), "1".into());
    }
    env.retain(|name, _| {
        !SUPERVISOR_NAMES.contains(&name.to_string_lossy().to_uppercase().as_str())
    });
}
