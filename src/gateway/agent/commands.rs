//! What the commands of a turn find around them: their variables, and the settings of their chat.

use std::{
    collections::{BTreeMap, HashMap},
    env,
    ffi::{OsStr, OsString},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use ferrmes_terminal_tool::{CommandRules, EnvMap, Host};
use ferrmes_tools::ToolContext;
use ferrmes_yaml::Yaml;

use super::permissions::{Asker, PLATFORM_OF_CHATS};
use crate::gateway::{plugins::live_settings, privacy};

/// What Hermes puts into its own environment when its gateway starts, so that each command finds it there.
const OWN_VARIABLES: [(&str, &str); 5] = [
    ("_HERMES_GATEWAY", "1"),
    ("HERMES_QUIET", "1"),
    ("HERMES_EXEC_ASK", "1"),
    ("AI_AGENT", "hermes-agent"),
    ("HERMES_AGENT", "true"),
];

/// The gateway of Hermes adds these to its `PATH` in this order.
const SYSTEM_FOLDERS: [&str; 4] = ["/bin", "/sbin", "/usr/bin", "/usr/sbin"];

/// What the commands of one turn need to know about it.
pub(super) struct OfTurn {
    /// The settings at the start of the chat.
    pub(super) settings: Yaml,
    pub(super) variables: BTreeMap<String, Option<String>>,
    /// The folder of the chat before each `cd`.
    pub(super) folder: Option<PathBuf>,
    pub(super) rules: Arc<dyn CommandRules>,
}

/// The turns that have tools now, by their ids.
#[derive(Clone, Default)]
pub(super) struct Turns(Arc<Mutex<HashMap<String, Arc<OfTurn>>>>);

/// Forgets a turn at its end.
pub(super) struct Known {
    turns: Turns,
    id: String,
}

impl Turns {
    pub(super) fn add(&self, id: String, turn: OfTurn) -> Known {
        self.known().insert(id.clone(), Arc::new(turn));
        Known {
            turns: self.clone(),
            id,
        }
    }

    fn known(&self) -> MutexGuard<'_, HashMap<String, Arc<OfTurn>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn of(&self, call: Option<&ToolContext>) -> Option<Arc<OfTurn>> {
        let id = call?.call_ids.turn_id.as_ref()?;
        self.known().get(id).cloned()
    }

    /// The folder that the person opened the chat of this call with.
    pub(super) fn folder(&self, call: Option<&ToolContext>) -> Option<PathBuf> {
        self.of(call)?.folder.clone()
    }

    /// The facts for one command.
    pub(super) fn host(&self, home: &Path, call: Option<&ToolContext>) -> Host {
        let live = live_settings();
        let settings = live.all(home);
        let variables = live.variables(home);
        let mut env: EnvMap = variables.all().collect();
        add_own_variables(&mut env, home, &settings);
        let mut host = Host::new(env, home.to_owned(), settings);
        host.raw_config = live
            .read(home)
            .map_or(Yaml::Null, |settings| (*settings).clone());
        host.secret_names = variables.names().map(str::to_owned).collect();
        host.is_container = privacy::is_container(|name| env::var(name).ok());
        let program = env::current_exe().ok();
        host.program_dir = program.and_then(|program| Some(program.parent()?.to_owned()));
        let of_folder = home.to_owned();
        host.close_folder = Arc::new(move |folder| {
            privacy::close(&of_folder, folder, |name| env::var(name).ok());
        });
        if let Some(turn) = self.of(call) {
            host.config_of_start = turn.settings.clone();
            host.session_env.clone_from(&turn.variables);
            host.rules = Some(Arc::clone(&turn.rules));
        }
        host
    }
}

impl Drop for Known {
    fn drop(&mut self) {
        self.turns.known().remove(&self.id);
    }
}

fn add_own_variables(env: &mut EnvMap, home: &Path, settings: &Yaml) {
    env.shift_remove(OsStr::new("HERMES_SERVE_HEADLESS"));
    let path = env.entry("PATH".into()).or_default();
    let known: Vec<_> = env::split_paths(path).collect();
    for folder in SYSTEM_FOLDERS {
        if !known.iter().any(|known| known.as_os_str() == folder) {
            path.push(":");
            path.push(folder);
        }
    }
    // The setting `terminal.cwd` goes before this value.
    let text = |env: &EnvMap, name: &str| {
        let text = env.get(OsStr::new(name));
        text.map_or_else(String::new, |text| text.to_string_lossy().into_owned())
    };
    if ["", ".", "auto", "cwd"].contains(&text(env, "TERMINAL_CWD").as_str()) {
        let folder = match text(env, "MESSAGING_CWD").trim() {
            "" => env::home_dir().map(PathBuf::into_os_string),
            folder => Some(folder.into()),
        };
        env.extend(folder.map(|folder| ("TERMINAL_CWD".into(), folder)));
    }
    for (name, value) in OWN_VARIABLES {
        env.entry(name.into()).or_insert_with(|| value.into());
    }
    let limit = |section: &str, name: &str, usual: &str| {
        let limit = settings.get(section).and_then(|section| section.get(name));
        OsString::from(limit.map_or_else(|| usual.to_owned(), Yaml::to_text))
    };
    let lease = limit("agent", "gateway_turn_lease_timeout", "5");
    env.insert("HERMES_TURN_LEASE_TIMEOUT".into(), lease);
    // Only here, the variable of the person goes before the setting.
    env.entry("HERMES_STARTUP_WATCHDOG_TIMEOUT_S".into())
        .or_insert_with(|| limit("gateway", "startup_watchdog_timeout_seconds", "300"));
    // `-p` can choose another home than the one that the variable names, and a command must work with the same.
    let named = env.get(OsStr::new("HERMES_HOME"));
    let is_same = |named: &OsString| {
        let [named, home] = [Path::new(named), home].map(|path| fs::canonicalize(path).ok());
        named.is_some() && named == home
    };
    let of_user = env
        .get(OsStr::new("HOME"))
        .map(|home| Path::new(home).join(".hermes"));
    let is_known = match named {
        Some(named) => is_same(named),
        None => of_user.is_some_and(|usual| usual == home),
    };
    if !is_known {
        env.insert("HERMES_HOME".into(), home.into());
    }
}

/// The names of the chat for its commands. An empty one hides the variable of a chat around this gateway.
///
/// Hermes: `set_session_vars` in `gateway/session_context.py`.
pub(super) fn of_chat(chat: &str, part: &str, asker: &Asker) -> BTreeMap<String, Option<String>> {
    let named = [
        ("HERMES_SESSION_ID", part),
        ("HERMES_SESSION_KEY", &asker.route),
        ("HERMES_SESSION_CHAT_ID", chat),
        ("HERMES_SESSION_CHAT_TYPE", "dm"),
        ("HERMES_SESSION_PLATFORM", PLATFORM_OF_CHATS),
        ("HERMES_SESSION_USER_ID", &asker.person),
        ("HERMES_SESSION_ACTOR_ID", &asker.person),
    ];
    let empty = [
        "HERMES_CRON_SESSION",
        "HERMES_SESSION_ACTOR_NAME",
        "HERMES_SESSION_CHAT_NAME",
        "HERMES_SESSION_MESSAGE_ID",
        "HERMES_SESSION_PARENT_CHAT_ID",
        "HERMES_SESSION_PROFILE",
        "HERMES_SESSION_SCOPE_ID",
        "HERMES_SESSION_SOURCE",
        "HERMES_SESSION_THREAD_ID",
        "HERMES_SESSION_USER_ID_ALT",
        "HERMES_SESSION_USER_NAME",
        "HERMES_UI_SESSION_ID",
    ];
    let all = named.into_iter().chain(empty.map(|name| (name, "")));
    all.map(|(name, value)| (name.to_owned(), Some(value.to_owned())))
        .collect()
}
