//! The settings of `config.yaml` for the parts of the gateway that read the file again while it runs.

use std::{
    collections::{HashMap, HashSet},
    env,
    fmt::Display,
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use ferrmes_storage::expand_texts;
use ferrmes_yaml::Yaml;

use super::{
    config::{Environment, Mistake, settings_in},
    disk::{merged_section, read_managed_config},
    host::PythonError,
    python_type_name,
};

/// The settings of each home that somebody read. While its file has a mistake, a home keeps the last good ones, or those of
/// the newest good copy when this process has seen no good file.
///
/// Hermes: `_load_config_impl` in `hermes_cli/config.py`.
pub(super) struct LiveSettings {
    /// By folder, see [`name_of`].
    homes: Mutex<HashMap<PathBuf, Known>>,
    /// Keeps a copy of a file without a mistake. It can wait long for Python.
    back_up: fn(&Path),
}

#[derive(Default)]
struct Known {
    /// Also for a home without a file: from then on, no copy counts.
    has_loaded: bool,
    /// The bytes that `good` comes from. A plugin can ask for a setting in each message, so an unchanged file is not
    /// parsed again.
    text: Option<Vec<u8>>,
    /// Nothing if the last file without a mistake had no settings.
    good: Option<Arc<Yaml>>,
    /// What the newest copy had when the file with a mistake was this one.
    copy: Option<(Version, Option<Arc<Yaml>>)>,
    /// The files with a mistake that the log has a warning for.
    warned: HashSet<Version>,
    /// The bytes of `.env`, and its variables.
    variables: Option<(Vec<u8>, Arc<Environment>)>,
}

/// What changes when somebody writes the file. Nothing for a file that the system does not show.
type Version = Option<[i64; 6]>;

/// Which settings count while the file has a mistake.
#[derive(Clone, Copy)]
enum UntilThen {
    Loaded,
    Copy,
    Defaults,
}

impl LiveSettings {
    pub(super) fn new(back_up: fn(&Path)) -> Self {
        Self {
            homes: Mutex::default(),
            back_up,
        }
    }

    /// The part `plugins` as it counts: with the values of the variables, and with the settings of the administrator on
    /// top.
    pub(super) fn plugins(&self, home: &Path) -> Yaml {
        let file = self.read(home);
        self.with_overlay(home, file.as_deref(), read_managed_config().as_ref())
    }

    /// Hermes: `_merge_managed_overlay` in `hermes_cli/config.py`.
    fn with_overlay(&self, home: &Path, file: Option<&Yaml>, managed: Option<&Yaml>) -> Yaml {
        let expand = |text: String| {
            if text.contains("${") {
                self.variables(home).expand(&text)
            } else {
                text
            }
        };
        let [file, managed] =
            [file, managed].map(|config| Some(expand_texts(config?.get("plugins")?, &expand)));
        merged_section(file.as_ref(), managed.as_ref()).unwrap_or(Yaml::Null)
    }

    /// Reads the file, and keeps a copy of a new one without a mistake. A missing file has no settings.
    pub(super) fn read(&self, home: &Path) -> Option<Arc<Yaml>> {
        if env::var_os("HERMES_IGNORE_USER_CONFIG").is_some_and(|value| value == *"1") {
            return None;
        }
        let (settings, is_new) = self.look_at(home);
        if is_new {
            (self.back_up)(home);
        }
        settings
    }

    /// The second value says that the file changed and has no mistake.
    fn look_at(&self, home: &Path) -> (Option<Arc<Yaml>>, bool) {
        let path = home.join("config.yaml");
        // Before the file itself: a file that somebody writes in between gets one more warning, and not none.
        let version = version(&path);
        let text = match fs::read(&path) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(Problem::from(Mistake::from(error))),
        };
        let mut homes = self.homes();
        let name = name_of(home);
        let is_first = !homes.contains_key(&name);
        let known = homes.entry(name).or_default();
        if known.has_loaded && matches!(&text, Ok(text) if *text == known.text) {
            return (known.good.clone(), false);
        }
        let problem = match text.and_then(|text| Ok((good_settings(text.clone())?, text))) {
            Ok((good, text)) => {
                known.good = good.map(Arc::new);
                known.text = text;
                known.has_loaded = true;
                return (known.good.clone(), known.text.is_some());
            }
            Err(problem) => problem,
        };
        let settings = if known.has_loaded {
            known.good.clone()
        } else {
            match &known.copy {
                Some((of, copy)) if *of == version => copy.clone(),
                _ => {
                    let copy = newest_good_copy(home).map(Arc::new);
                    known.copy = Some((version, copy.clone()));
                    copy
                }
            }
        };
        // Hermes reads the file for the first time before it has a log.
        if known.warned.insert(version) && !is_first {
            let until_then = match &settings {
                Some(_) if known.has_loaded => UntilThen::Loaded,
                Some(_) => UntilThen::Copy,
                None => UntilThen::Defaults,
            };
            warn(home, &problem, until_then);
        }
        (settings, false)
    }

    /// As in Hermes, a file that nobody can read has no variables.
    fn variables(&self, home: &Path) -> Arc<Environment> {
        let text = fs::read(home.join(".env")).unwrap_or_default();
        let mut homes = self.homes();
        let known = homes.entry(name_of(home)).or_default();
        match &known.variables {
            Some((old, variables)) if *old == text => Arc::clone(variables),
            _ => {
                let variables = Arc::new(Environment::from_bytes(text.clone()));
                known.variables = Some((text, Arc::clone(&variables)));
                variables
            }
        }
    }

    fn homes(&self) -> MutexGuard<'_, HashMap<PathBuf, Known>> {
        self.homes.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The plugins know a home by the name that the person gave it, and the chats know its folder.
fn name_of(home: &Path) -> PathBuf {
    home.canonicalize().unwrap_or_else(|_| home.to_owned())
}

/// The settings of the file as it was when somebody last read it without a mistake. An older copy does not count when the
/// newest one is damaged: the person perhaps never saw it as the present one.
///
/// Hermes: `load_newest_good_backup` in `hermes_cli/config_backups.py`.
fn newest_good_copy(home: &Path) -> Option<Yaml> {
    let folder = home.join("backups/config");
    let warn = |path: &Path, error: &dyn Display| {
        let path = path.display();
        tracing::warn!(target: "hermes_cli.config_backups", "Last-known-good backup {path} is unreadable: {error}");
    };
    let copies = match fs::read_dir(&folder).and_then(Iterator::collect::<io::Result<Vec<_>>>) {
        Ok(copies) => copies.into_iter().map(|copy| copy.path()),
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                warn(&folder, &PythonError(&error, &folder));
            }
            return None;
        }
    };
    // The end of the name is the time.
    let is_good = |path: &PathBuf| {
        let name = path.file_name().unwrap_or_default().as_encoded_bytes();
        name.starts_with(b"config.yaml.good.") && path.is_file()
    };
    let newest = copies.filter(is_good).max()?;
    let text = fs::read(&newest).map_err(|error| Problem::from(Mistake::from(error)));
    match text.and_then(|text| good_settings(Some(text))) {
        Ok(settings) => settings,
        Err(Problem::NoMap(_)) => None,
        Err(Problem::Mistake(Mistake::Read(error))) => {
            warn(&newest, &PythonError(&error, &newest));
            None
        }
        Err(problem) => {
            warn(&newest, &problem);
            None
        }
    }
}

fn good_settings(text: Option<Vec<u8>>) -> Result<Option<Yaml>, Problem> {
    match text.map_or(Ok(Yaml::Null), settings_in)? {
        Yaml::Null => Ok(None),
        Yaml::Map(settings) => Ok((!settings.is_empty()).then_some(Yaml::Map(settings))),
        other => Err(Problem::NoMap(python_type_name(&other.to_json()))),
    }
}

#[derive(Debug, thiserror::Error)]
enum Problem {
    #[error(transparent)]
    Mistake(#[from] Mistake),
    #[error("top-level YAML must be a mapping, got {0}")]
    NoMap(&'static str),
}

fn version(path: &Path) -> Version {
    let found = fs::metadata(path).ok()?;
    Some([
        found.mtime(),
        found.mtime_nsec(),
        found.ctime(),
        found.ctime_nsec(),
        found.size().cast_signed(),
        found.ino().cast_signed(),
    ])
}

/// The text is from Hermes (MIT, see test-kit/HERMES-LICENSE): `_warn_config_parse_failure` in
/// `hermes_cli/config_read_errors.py`.
fn warn(home: &Path, problem: &Problem, until_then: UntilThen) {
    let until_then = match until_then {
        UntilThen::Loaded => {
            "Hermes is running on the settings it loaded before the edit until it is fixed, so recent changes are not \
             applied."
        }
        UntilThen::Copy => {
            "Hermes is running on your last good settings until it is fixed, so recent changes are not applied."
        }
        UntilThen::Defaults => {
            "Hermes is running on default settings until it is fixed, so none of your saved settings are applied."
        }
    };
    let path = home.join("config.yaml");
    let file = format!("Your settings file ({})", path.display());
    let (message, details) = match problem {
        Problem::Mistake(Mistake::Read(error)) => {
            let repair = if error.kind() == io::ErrorKind::PermissionDenied {
                "Fix the file permissions or move it aside first."
            } else {
                "Try again; run `hermes config check` if it keeps failing."
            };
            let message = format!("{file} could not be read. {until_then} {repair}");
            (message, PythonError(error, &path).to_string())
        }
        Problem::Mistake(Mistake::Text(_) | Mistake::Yaml(..)) | Problem::NoMap(_) => {
            let line = match problem {
                Problem::Mistake(Mistake::Yaml(_, line)) => *line,
                _ => None,
            };
            let (at, what) = line.map_or_else(
                || (String::new(), "the problem".to_owned()),
                |line| (format!(" at line {line}"), format!("line {line}")),
            );
            let message = format!(
                "{file} has a formatting error{at}. {until_then} Open it with `hermes config edit`, fix {what}, then \
                 run `hermes config check`."
            );
            (message, problem.to_string())
        }
    };
    tracing::warn!(target: "hermes_cli.config_read_errors", "{message} Details: {details}");
}
