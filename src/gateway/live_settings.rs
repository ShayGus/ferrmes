//! The settings of `config.yaml` for the parts of the gateway that read the file again while it runs.

use std::{
    collections::{HashMap, HashSet},
    env, fs, io,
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

/// The settings of each home that somebody read. While its file has a mistake, a home keeps the last good ones.
///
/// Hermes: `_load_config_impl` in `hermes_cli/config.py`.
#[derive(Default)]
pub(super) struct LiveSettings(Mutex<HashMap<PathBuf, Known>>);

#[derive(Default)]
struct Known {
    /// The bytes that `good` comes from. A plugin can ask for a setting in each message, so an unchanged file is not
    /// parsed again.
    text: Option<Vec<u8>>,
    /// Nothing if the last file without a mistake had no settings.
    good: Option<Arc<Yaml>>,
    /// The files with a mistake that the log has a warning for.
    warned: HashSet<Version>,
    /// The bytes of `.env`, and its variables.
    variables: Option<(Vec<u8>, Arc<Environment>)>,
}

/// What changes when somebody writes the file. Nothing for a file that the system does not show.
type Version = Option<[i64; 6]>;

impl LiveSettings {
    /// The part `plugins` as it counts: with the values of the variables, and with the settings of the administrator on
    /// top.
    pub(super) fn plugins(&self, home: &Path) -> Yaml {
        let is_ignored =
            env::var_os("HERMES_IGNORE_USER_CONFIG").is_some_and(|value| value == *"1");
        let file = if is_ignored { None } else { self.read(home) };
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

    /// Reads the file. A missing file has no settings, and neither has a file with a mistake that never had good ones.
    fn read(&self, home: &Path) -> Option<Arc<Yaml>> {
        let path = home.join("config.yaml");
        // Before the file itself: a file that somebody writes in between gets one more warning, and not none.
        let version = version(&path);
        let text = match fs::read(&path) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(Problem::from(Mistake::from(error))),
        };
        let mut homes = self.homes();
        let is_first = !homes.contains_key(home);
        let known = homes.entry(home.to_owned()).or_default();
        if matches!(&text, Ok(text) if *text == known.text) {
            return known.good.clone();
        }
        match text.and_then(|text| Ok((good_settings(text.clone())?, text))) {
            Ok((good, text)) => {
                known.good = good.map(Arc::new);
                known.text = text;
            }
            Err(problem) => {
                // Hermes reads the file for the first time before it has a log.
                if known.warned.insert(version) && !is_first {
                    warn(home, &problem, known.good.is_some());
                }
            }
        }
        known.good.clone()
    }

    /// As in Hermes, a file that nobody can read has no variables.
    fn variables(&self, home: &Path) -> Arc<Environment> {
        let text = fs::read(home.join(".env")).unwrap_or_default();
        let mut homes = self.homes();
        let known = homes.entry(home.to_owned()).or_default();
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
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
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
fn warn(home: &Path, problem: &Problem, has_good_settings: bool) {
    let until_then = if has_good_settings {
        "Hermes is running on the settings it loaded before the edit until it is fixed, so recent changes are not \
         applied."
    } else {
        "Hermes is running on default settings until it is fixed, so none of your saved settings are applied."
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
