//! The variables of a profile while its gateway runs.
//!
//! Hermes keeps them in the environment of its process, and three writers take turns there: the start of the program,
//! `.env` and `config.yaml`. Who wrote a value last decides what the next writer may do with it.
//!
//! Ported from `hermes_cli/env_loader.py` and `gateway/platforms/_shared.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use std::{
    collections::{BTreeMap, BTreeSet},
    env, io,
    path::Path,
    sync::{Arc, Mutex, PoisonError},
};

use ferrmes_settings::{env_values, tidy_env_file};
use ferrmes_types::str_repr;
use tracing::{info, warn};

const ALLOW_ALL: &str = "GATEWAY_ALLOW_ALL_USERS";
/// Only the program that starts the gateway sets these.
const LAUNCH_ONLY: [&str; 5] = [
    "HERMES_MANAGED_DIR",
    "HERMES_HOME",
    "GATEWAY_STATUS_REPORT_URL",
    "HERMES_INSTALL_STATE_DIR",
    "HERMES_POOL_CLAIM_SECRET",
];

#[derive(Clone, Default)]
pub(crate) struct Variables {
    values: BTreeMap<String, String>,
    /// What the `.env` files gave. A name that leaves the file keeps its value until [`Self::take_changes`].
    from_files: BTreeMap<String, FromFile>,
    /// What `config.yaml` gave.
    bridged: BTreeMap<&'static str, String>,
    /// `config.yaml` opened the bot to everybody.
    is_open: bool,
}

#[derive(Clone)]
struct FromFile {
    before: Option<String>,
    value: String,
}

impl Variables {
    /// The variables that this process started with.
    pub(super) fn of_process() -> Arc<BTreeMap<String, String>> {
        env::vars_os()
            .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
            .collect::<BTreeMap<_, _>>()
            .into()
    }

    pub(super) fn start(
        home: &Path,
        managed: Option<&Path>,
        process: &BTreeMap<String, String>,
    ) -> io::Result<Self> {
        Self::first(home, managed, process, Warnings::BeforeTheLog)
    }

    /// The start in the gateway: the loader of the plugins read the same files before, and gave the warnings about them.
    pub(super) fn start_after_the_loader(
        home: &Path,
        managed: Option<&Path>,
        process: &BTreeMap<String, String>,
    ) -> io::Result<Self> {
        Self::first(home, managed, process, Warnings::Given)
    }

    fn first(
        home: &Path,
        managed: Option<&Path>,
        process: &BTreeMap<String, String>,
        warnings: Warnings,
    ) -> io::Result<Self> {
        let mut variables = Self {
            values: process.clone(),
            ..Self::default()
        };
        variables.read(home, managed, warnings)?;
        Ok(variables)
    }

    /// `load_hermes_dotenv`. The file of an administrator replaces the one of the profile.
    pub(super) fn read_files(&mut self, home: &Path, managed: Option<&Path>) -> io::Result<()> {
        self.read(home, managed, Warnings::InTheLog)
    }

    fn read(&mut self, home: &Path, managed: Option<&Path>, warnings: Warnings) -> io::Result<()> {
        // A line such as `PATH=/x:${PATH}` would grow with each read if it saw its own last value.
        let mut outer = self.values.clone();
        for (name, file) in &self.from_files {
            if outer.get(name) == Some(&file.value) {
                match &file.before {
                    Some(before) => outer.insert(name.clone(), before.clone()),
                    None => outer.remove(name),
                };
            }
        }
        for folder in [Some(home), managed].into_iter().flatten() {
            tidy_env_file(folder);
            if !folder.join(".env").exists() {
                continue;
            }
            for (name, value) in env_values(folder, &outer)? {
                if is_launch_only(&name) {
                    warn_launch_only(folder, &name, warnings);
                    continue;
                }
                let value = clean_credential(&name, value, warnings);
                outer.insert(name.clone(), value.clone());
                self.take_from_file(name, value);
            }
            for (name, value) in &mut self.values {
                *value = clean_credential(name, std::mem::take(value), warnings);
            }
        }
        Ok(())
    }

    /// Takes what changed in `.env` while the gateway runs, with the values as they stand in the file. A name that left
    /// the file goes too, unless it has another value by now (`_apply_dotenv_changes` in
    /// `gateway/run_platform_reconcile.py`).
    pub(super) fn take_changes(
        &mut self,
        before: &BTreeMap<String, String>,
        now: &BTreeMap<String, String>,
    ) {
        let allowed = now.iter().filter(|(name, _)| !is_launch_only(name));
        self.values
            .extend(allowed.map(|(name, value)| (name.clone(), value.clone())));
        for (name, value) in before {
            if !now.contains_key(name) && self.values.get(name) == Some(value) {
                self.values.remove(name);
            }
        }
    }

    fn take_from_file(&mut self, name: String, value: String) {
        let current = self.values.insert(name.clone(), value.clone());
        let before = match self.from_files.remove(&name) {
            Some(file) if current.as_ref() == Some(&file.value) => file.before,
            _ => current,
        };
        if !is_blank(&value) {
            self.bridged.remove(name.as_str());
        }
        self.from_files.insert(name, FromFile { before, value });
    }

    /// The owner wrote the value into `.env`, so it wins over `config.yaml`.
    fn is_chosen(&self, name: &str) -> bool {
        let file = self.from_files.get(name);
        file.is_some_and(|file| !is_blank(&file.value))
    }

    fn is_bridged(&self, name: &str) -> bool {
        self.bridged
            .get(name)
            .is_some_and(|ours| self.values.get(name) == Some(ours))
    }

    /// `yaml_env_setter`: sets a value of `config.yaml`. It wins over a value that this process started with.
    pub(super) fn bridge(&mut self, name: &'static str, text: String) {
        let current = self.values.get(name).filter(|value| !is_blank(value));
        if let Some(current) = current {
            if self.is_chosen(name) {
                return;
            }
            if !self.is_bridged(name) {
                if *current == text {
                    return;
                }
                info!(target: "gateway.platforms._shared", "config.yaml sets {name}; replacing the inherited environment value");
            }
        }
        self.values.insert(name.to_owned(), text.clone());
        self.bridged.insert(name, text);
    }

    /// Takes away what an older `config.yaml` set and the one of now does not. The value that the process started with
    /// does not come back.
    pub(super) fn retract(&mut self, seen: &BTreeSet<&'static str>) {
        let old: Vec<_> = self
            .bridged
            .keys()
            .copied()
            .filter(|name| !seen.contains(name) && self.is_bridged(name) && !self.is_chosen(name))
            .collect();
        for name in old {
            self.values.remove(name);
            self.bridged.remove(name);
        }
    }

    /// `allow_all_users` of `config.yaml`. A value from another place wins.
    pub(super) fn open_to_all(&mut self, is_open: bool) {
        let is_set = self
            .values
            .get(ALLOW_ALL)
            .is_some_and(|value| !value.is_empty());
        if is_set && !self.is_open {
            return;
        }
        self.is_open = is_open;
        if is_open {
            self.values.insert(ALLOW_ALL.to_owned(), "true".to_owned());
            warn!(target: "gateway.config", "config.yaml allow_all_users: true grants every sender on every platform access (bridged to {ALLOW_ALL}; an explicit env var wins).");
        } else {
            self.values.remove(ALLOW_ALL);
        }
    }

    /// A value of `config.yaml` that wins over each other one until the next read of `.env`.
    pub(super) fn replace(&mut self, name: &str, text: String) {
        self.values.insert(name.to_owned(), text);
    }

    pub(super) fn value(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }

    /// A variable with a text in it.
    pub(super) fn filled(&self, name: &str) -> Option<&str> {
        self.value(name).filter(|value| !value.is_empty())
    }

    pub(super) fn all(&self) -> &BTreeMap<String, String> {
        &self.values
    }
}

fn is_launch_only(name: &str) -> bool {
    LAUNCH_ONLY.contains(&name.to_uppercase().as_str())
}

pub(super) fn is_blank(value: &str) -> bool {
    super::strip(value).is_empty()
}

/// Where the warnings about these files go. Each comes once in a process.
#[derive(Clone, Copy, PartialEq)]
enum Warnings {
    /// The person has them already.
    Given,
    /// Hermes reads the files of a command before it opens the log, so these are on stderr only.
    BeforeTheLog,
    InTheLog,
}

/// True for the first time in this process.
fn is_new(warned: &Mutex<BTreeSet<String>>, what: String) -> bool {
    let mut warned = warned.lock().unwrap_or_else(PoisonError::into_inner);
    warned.insert(what)
}

fn warn_launch_only(folder: &Path, name: &str, warnings: Warnings) {
    static WARNED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let file = folder.join(".env");
    if is_new(&WARNED, format!("{} {name}", file.display())) && warnings != Warnings::Given {
        let text = format!(
            "dotenv {}: ignoring launch-only key {name} — only the launch environment may set it",
            file.display()
        );
        if warnings == Warnings::BeforeTheLog {
            eprintln!("{text}");
        } else {
            warn!(target: "hermes_cli.env_loader", "{text}");
        }
    }
}

/// `cleaned_credential`: a key goes into a header of HTTP, and a copy from a web page can have signs that nobody sees.
fn clean_credential(name: &str, value: String, warnings: Warnings) -> String {
    static WARNED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let is_credential = ["_API_KEY", "_TOKEN", "_SECRET", "_KEY"]
        .iter()
        .any(|end| name.ends_with(end));
    if value.is_ascii() || !is_credential {
        return value;
    }
    if is_new(&WARNED, name.to_owned()) && warnings != Warnings::Given {
        let mut shown: Vec<String> = Vec::new();
        for sign in value.chars().filter(|sign| !sign.is_ascii()) {
            let mut label = format!("U+{:04X}", u32::from(sign));
            let text = str_repr(sign.encode_utf8(&mut [0; 4]) as &str);
            if !text.contains('\\') {
                label.extend([" (", &text, ")"]);
            }
            if !shown.contains(&label) {
                shown.push(label);
            }
            if shown.len() == 3 {
                break;
            }
        }
        let count = value.chars().filter(|sign| !sign.is_ascii()).count();
        let end = if count == 1 { "" } else { "s" };
        eprintln!(
            "  Warning: {name} contained {count} non-ASCII character{end} ({}) — stripped so the key can be sent as an HTTP header.\n  \
             This usually means the key was copy-pasted from a PDF, rich-text editor, or web page that substituted lookalike\n  \
             Unicode glyphs for ASCII letters. If authentication fails (e.g. \"API key not valid\"), re-copy the key from the\n  \
             provider's dashboard and run `ferrmes setup` (or edit the .env file in a plain-text editor).",
            shown.join(", ")
        );
    }
    value.chars().filter(char::is_ascii).collect()
}
