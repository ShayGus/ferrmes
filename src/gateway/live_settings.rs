//! The settings of `config.yaml` for the parts of the gateway that read the file again while it runs.

use std::{
    collections::{HashMap, HashSet},
    env,
    fmt::Display,
    fs, io, mem,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use chrono::{DateTime, TimeDelta, Utc};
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
/// A file that is no map, such as a list, is a mistake too, and still it becomes the newest good copy. So the next process
/// starts with no settings.
///
/// Hermes: `_load_config_impl` in `hermes_cli/config.py`, and for the copy of a file that is no map
/// `load_user_config_effective` in `hermes_cli/config_effective.py`.
pub(super) struct LiveSettings {
    /// By folder, see [`name_of`].
    homes: Mutex<HashMap<PathBuf, Known>>,
    /// Makes the file the newest good copy. It can wait long for Python.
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
    copy: Option<KnownCopy>,
    /// The files with a mistake that somebody read.
    mistakes: HashSet<Version>,
    /// The newest copy is a later file that is no map, so `text` needs a new one when it comes back.
    needs_copy: bool,
    /// The bytes of `.env`, and its variables.
    variables: Option<(Vec<u8>, Arc<Environment>)>,
}

/// The settings of the newest good copy, for as long as the file with a mistake stays the same.
struct KnownCopy {
    file: Version,
    was_settled: bool,
    settings: Option<Arc<Yaml>>,
}

/// What changes when somebody writes the file. Nothing for a file that the system does not show.
type Version = Option<[i64; 6]>;

/// How long two writes of a file can have the same times. After it, Hermes reads the file and the newest copy again.
///
/// Hermes: `RACY_MTIME_WINDOW_NS` in `utils/files.py`.
const TIME_TO_SETTLE: TimeDelta = TimeDelta::seconds(2);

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

    /// Reads the file, and keeps a copy of a new one. A missing file has no settings.
    pub(super) fn read(&self, home: &Path) -> Option<Arc<Yaml>> {
        if env::var_os("HERMES_IGNORE_USER_CONFIG").is_some_and(|value| value == *"1") {
            return None;
        }
        let (settings, needs_copy) = self.look_at(home, Utc::now());
        if needs_copy {
            (self.back_up)(home);
        }
        settings
    }

    /// The second value says that the file must become the newest copy.
    fn look_at(&self, home: &Path, now: DateTime<Utc>) -> (Option<Arc<Yaml>>, bool) {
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
            return (known.good.clone(), mem::take(&mut known.needs_copy));
        }
        let problem = match text.and_then(|text| Ok((good_settings(text.clone())?, text))) {
            Ok((good, text)) => {
                known.good = good.map(Arc::new);
                known.text = text;
                known.has_loaded = true;
                known.needs_copy = false;
                return (known.good.clone(), known.text.is_some());
            }
            Err(problem) => problem,
        };
        let settings = if known.has_loaded {
            known.good.clone()
        } else {
            let is_settled = is_settled(version, now);
            match &known.copy {
                Some(copy) if copy.file == version && copy.was_settled == is_settled => {
                    copy.settings.clone()
                }
                _ => {
                    let settings = newest_good_copy(home).map(Arc::new);
                    known.copy = Some(KnownCopy {
                        file: version,
                        was_settled: is_settled,
                        settings: settings.clone(),
                    });
                    settings
                }
            }
        };
        let is_new = known.mistakes.insert(version);
        // Hermes reads the file for the first time before it has a log.
        if is_new && !is_first {
            let until_then = match &settings {
                Some(_) if known.has_loaded => UntilThen::Loaded,
                Some(_) => UntilThen::Copy,
                None => UntilThen::Defaults,
            };
            warn(home, &problem, until_then);
        }
        let needs_copy = is_new && matches!(problem, Problem::NoMap(_));
        known.needs_copy |= needs_copy;
        (settings, needs_copy)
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

/// Hermes: `racy_content_digest` in `utils/files.py`.
fn is_settled(version: Version, now: DateTime<Utc>) -> bool {
    let Some([modified, modified_part, changed, changed_part, ..]) = version else {
        return true;
    };
    // A program can set an older time for the text, and never for the change of the file.
    let (seconds, part) = (modified, modified_part).max((changed, changed_part));
    let last = u32::try_from(part)
        .ok()
        .and_then(|part| DateTime::from_timestamp(seconds, part));
    last.is_none_or(|last| now - last >= TIME_TO_SETTLE)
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

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use serde_json::{Value, json};

    use super::*;

    /// Intent: the review of the plugin base, a `config.yaml` that is only a list or a text. The gateway keeps the plugins
    /// of the good copy for as long as Hermes does, and leaves the copy that Hermes leaves for the next start. The answers
    /// come from `in_looks` in `test-kit/gateway_oracle.py`.
    #[test]
    fn a_config_that_is_no_map_counts_and_leaves_a_copy_as_in_hermes() {
        let mut cases: Value =
            serde_json::from_str(include_str!("../../tests/gateway/hermes/cases.json")).unwrap();
        let answers: Value =
            serde_json::from_str(include_str!("../../tests/gateway/hermes/looks.json")).unwrap();
        let cases = cases["looks"].take();
        let looks = cases.as_array().unwrap().iter().map(looks_at);
        assert_eq!(looks.collect::<Value>(), answers);
    }

    fn looks_at(case: &Value) -> Value {
        let home = tempfile::tempdir().unwrap();
        let (home, path) = (home.path(), home.path().join("config.yaml"));
        let copies = home.join("backups/config");
        fs::create_dir_all(&copies).unwrap();
        let name = |number| copies.join(format!("config.yaml.good.20260101-{number:06}"));
        let mut newest = None;
        for (number, text) in (0..).zip(case["copies"].as_array().unwrap()) {
            fs::write(name(number), text.as_str().unwrap()).unwrap();
            newest = text.as_str().map(str::to_owned);
        }
        let settings = LiveSettings::new(|_| ());
        let looks = (100..).zip(case["looks"].as_array().unwrap());
        let looks = looks.map(|(number, look)| {
            match look.get("text") {
                Some(Value::String(text)) => {
                    fs::write(&path, text).unwrap();
                    // Two writes in the same moment can leave the same times.
                    let time = SystemTime::UNIX_EPOCH + Duration::from_secs(number);
                    let file = fs::File::options().write(true).open(&path).unwrap();
                    file.set_modified(time).unwrap();
                }
                Some(_) if path.exists() => fs::remove_file(&path).unwrap(),
                _ => {}
            }
            let last = version(&path).map_or(DateTime::UNIX_EPOCH, |version| {
                DateTime::from_timestamp(version[2], version[3].try_into().unwrap()).unwrap()
            });
            let age = TimeDelta::seconds(look["age"].as_i64().unwrap());
            let (found, needs_copy) = settings.look_at(home, last + age);
            if needs_copy {
                fs::copy(&path, name(number)).unwrap();
                newest = fs::read_to_string(&path).ok();
            }
            let plugins = found.as_ref().and_then(|found| found.get("plugins"));
            let enabled = plugins.and_then(|plugins| plugins.get("enabled"));
            json!({"enabled": enabled.map(Yaml::to_json), "newest_copy": newest})
        });
        json!({"name": case["name"], "looks": looks.collect::<Vec<_>>()})
    }
}
