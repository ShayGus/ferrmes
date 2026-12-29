//! What the terminal reads from the program around it.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ferrmes_yaml::Yaml;
use indexmap::IndexMap;

use crate::env_policy::is_true;
use crate::home::account_home;
use crate::paths::{expand_user, expand_variables};
use crate::sudo::SudoUser;
use crate::text::python_strip;

/// The variables of a process in the order of its environment. When two names give one variable a value, the later one
/// counts.
pub type EnvMap = IndexMap<OsString, OsString>;

/// Gives a folder of the home the rights that the user wants for it.
pub type CloseFolder = Arc<dyn Fn(&Path) + Send + Sync>;

/// What the rules for permissions know about a command. The question for a permission itself goes to the
/// [`ApprovalGate`](ferrmes_tools::ApprovalGate) of the call, whose answer has no words about the command.
pub trait CommandRules: Send + Sync {
    /// Why the rules flag the command, in the words for the model. Nothing for a harmless command.
    fn reason(&self, command: &str) -> Option<String>;

    /// Whether each permission and each refusal of one command also counts for the other one.
    fn are_equal(&self, command: &str, other: &str) -> bool;
}

/// The facts of the program at the time of one call. The keys and the names of secrets can change between two calls, so
/// the program gives a new value for each call.
#[derive(Clone)]
pub struct Host {
    /// The environment of the program, with the values of `.env` and of the secret stores. The tool itself adds the
    /// settings of the section `terminal` as `TERMINAL_*` variables.
    pub env: EnvMap,
    pub hermes_home: PathBuf,
    /// The settings in force, with the value for each `${NAME}`. The usual values of Hermes are not in it, because a
    /// setting that the user names wins over a variable, and a usual value does not.
    pub config: Yaml,
    /// The config file as it is written.
    pub raw_config: Yaml,
    /// The settings that the `TERMINAL_*` variables come from. `hermes chat` reads them once, at its start, and the
    /// gateway for each turn. What a command writes into the config file must not count before that time.
    pub config_of_start: Yaml,
    /// The names that `.env` and the secret stores define. Each is a secret, whatever it is called.
    pub secret_names: BTreeSet<String>,
    /// The names that plugins keep their own secrets under.
    pub plugin_secrets: BTreeSet<String>,
    /// The names that a loaded skill asks for.
    pub skill_variables: BTreeSet<String>,
    /// The `HERMES_SESSION_*` variables of this turn. A name without a value leaves the environment.
    pub session_env: BTreeMap<String, Option<String>>,
    /// The folder with the program itself. It comes first in `PATH`, so a command can start it.
    pub program_dir: Option<PathBuf>,
    pub is_container: bool,
    pub close_folder: CloseFolder,
    pub sudo_user: SudoUser,
    /// Without them, the answer does not say why a command needed a permission.
    pub rules: Option<Arc<dyn CommandRules>>,
}

impl fmt::Debug for Host {
    /// The environment holds keys, so only facts without them are shown.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Host")
            .field("hermes_home", &self.hermes_home)
            .field("program_dir", &self.program_dir)
            .field("is_container", &self.is_container)
            .finish_non_exhaustive()
    }
}

impl Host {
    /// The facts for one profile whose settings are in one file.
    #[must_use]
    pub fn new(env: EnvMap, hermes_home: PathBuf, config: Yaml) -> Self {
        Self {
            env,
            hermes_home,
            raw_config: config.clone(),
            config_of_start: config.clone(),
            config,
            secret_names: BTreeSet::new(),
            plugin_secrets: BTreeSet::new(),
            skill_variables: BTreeSet::new(),
            session_env: BTreeMap::new(),
            program_dir: None,
            is_container: false,
            sudo_user: SudoUser::default(),
            rules: None,
            close_folder: Arc::new(|folder| {
                // As in Hermes, a system that refuses the change does not stop the command.
                fs::set_permissions(folder, fs::Permissions::from_mode(0o700)).ok();
            }),
        }
    }

    /// The value of a variable. Bytes that are no text become U+FFFD.
    pub(crate) fn variable(&self, name: &str) -> Option<String> {
        self.env
            .get(OsStr::new(name))
            .map(|value| value.to_string_lossy().into_owned())
    }

    /// Whether a variable has one of the words for yes.
    pub(crate) fn is_on(&self, name: &str) -> bool {
        self.variable(name).is_some_and(|value| {
            let value = python_strip(&value).to_lowercase();
            matches!(value.as_str(), "1" | "true" | "yes" | "on")
        })
    }

    /// A value of the chat. A name that the chat does not set comes from the environment of the program.
    pub(crate) fn session_value(&self, name: &str) -> Option<String> {
        match self.session_env.get(name) {
            Some(value) => value.clone(),
            None => self.variable(name),
        }
    }

    /// The folder of Hermes as a user reads it.
    pub(crate) fn shown_home(&self) -> String {
        let shown = self
            .user_home()
            .and_then(|home| Some(self.hermes_home.strip_prefix(home).ok()?.to_owned()));
        match shown {
            Some(rest) if rest.as_os_str().is_empty() => "~/.".to_owned(),
            Some(rest) => format!("~/{}", rest.display()),
            None => self.hermes_home.display().to_string(),
        }
    }

    /// A setting of the section `terminal`.
    pub(crate) fn terminal_setting(&self, name: &str) -> Option<&Yaml> {
        self.config.get("terminal")?.get(name)
    }

    /// The folder that `~` means.
    pub(crate) fn user_home(&self) -> Option<PathBuf> {
        match self.env.get(OsStr::new("HOME")) {
            Some(home) => Some(home.into()),
            None => account_home(),
        }
    }

    pub(crate) fn expand_user(&self, path: &str) -> PathBuf {
        expand_user(path, self.user_home().as_deref())
    }

    /// The path with a value for each `$NAME`, then for `~`.
    pub(crate) fn expand_all(&self, path: &str) -> PathBuf {
        self.expand_user(&expand_variables(path, |name| self.variable(name)))
    }

    /// The files that the login shell loads first: those of the setting, or else the usual ones of the user.
    pub(crate) fn shell_init_files(&self) -> Vec<String> {
        let named: Vec<String> = match self.terminal_setting("shell_init_files") {
            Some(Yaml::List(files)) => files
                .iter()
                .filter(|file| is_true(file))
                .map(Yaml::to_text)
                .collect(),
            _ => Vec::new(),
        };
        let loads_usual = self
            .terminal_setting("auto_source_bashrc")
            .is_none_or(is_true);
        let files = if !named.is_empty() {
            named
        } else if loads_usual {
            ["~/.profile", "~/.bash_profile", "~/.bashrc"]
                .map(str::to_owned)
                .to_vec()
        } else {
            Vec::new()
        };
        files
            .into_iter()
            .map(|file| {
                let path = self.expand_user(&file).to_string_lossy().into_owned();
                expand_variables(&path, |name| self.variable(name))
            })
            .filter(|path| Path::new(path).is_file())
            .collect()
    }
}
