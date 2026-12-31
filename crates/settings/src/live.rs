//! The three ways Hermes v1.0.8 reads `config.yaml`, with last-known-good backup recovery
//! and administrator overlays.
//!
//! Ported from `_load_config_impl` (`hermes_cli/config.py`), `load_user_config_effective` and
//! `load_user_config_raw_last_good` (`hermes_cli/config_effective.py`), `load_newest_good_backup`
//! (`hermes_cli/config_backups.py`), and `_warn_config_parse_failure`
//! (`hermes_cli/config_read_errors.py`) of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    env,
    fmt::Display,
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    string::FromUtf8Error,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use chrono::{DateTime, TimeDelta, Utc};
use ferrmes_yaml::{Yaml, YamlError, safe_load};

use crate::{
    dotenv::Environment,
    expand::{collect_env_ref_names, expand_texts},
    managed::{apply_managed_overlay, managed_dir, merged_section, read_managed_config},
    python::{PythonError, json_type},
};

/// Why nobody can read the settings in `config.yaml`.
#[derive(Debug, thiserror::Error)]
pub enum Mistake {
    #[error(transparent)]
    Read(#[from] io::Error),
    #[error(transparent)]
    Text(#[from] FromUtf8Error),
    /// The line of the mistake, if it has one.
    #[error("{0}")]
    Yaml(#[source] YamlError, Option<usize>),
}

impl Mistake {
    /// The Python exception class name, as the log of Hermes names it.
    #[must_use]
    pub fn class(&self) -> &'static str {
        match self {
            Self::Read(error) => match error.kind() {
                io::ErrorKind::PermissionDenied => "PermissionError",
                io::ErrorKind::IsADirectory => "IsADirectoryError",
                _ => "OSError",
            },
            Self::Text(_) => "UnicodeDecodeError",
            Self::Yaml(..) => "YAMLError",
        }
    }
}

/// The settings in `<home>/config.yaml`, without recovery or overlay. A missing file has none.
///
/// # Errors
///
/// Returns a [`Mistake`] if the file exists but cannot be read, decoded as UTF-8, or parsed as YAML.
pub fn settings_alone(home: &Path) -> Result<Yaml, Mistake> {
    match fs::read(home.join("config.yaml")) {
        Ok(text) => settings_in(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Yaml::Null),
        Err(error) => Err(error.into()),
    }
}

/// Parses raw UTF-8 `config.yaml` bytes with `ferrmes_yaml::safe_load`.
///
/// # Errors
///
/// Returns [`Mistake::Text`] for invalid UTF-8 or [`Mistake::Yaml`] for invalid YAML.
pub fn settings_in(text: Vec<u8>) -> Result<Yaml, Mistake> {
    let text = String::from_utf8(text)?;
    safe_load(&text).map_err(|error| {
        let line = error.line(&text);
        Mistake::Yaml(error, line)
    })
}

/// The settings of each home that somebody read. While its file has a mistake, a home keeps the last
/// good ones, or those of the newest good copy when this process has seen no good file.
///
/// Hermes has three ways to read the file. They differ only while it has a mistake and this process
/// has seen no good one: each look at the newest copy writes a warning when that copy is damaged too.
///
/// - [`Self::read`] is for the plugins. It keeps the result of the copy for as long as the file stays
///   the same. Hermes: `_load_config_impl` in `hermes_cli/config.py`.
/// - [`Self::read_anew`] is for almost every other part. It looks at the copy each time. For it, a
///   file that is no map, such as a list, is a good one without settings, which becomes the newest
///   copy. Hermes: `load_user_config_effective` in `hermes_cli/config_effective.py`.
/// - [`Self::read_for_skills`] keeps the result too, but not for a file that the system does not let
///   it read. Hermes: `load_user_config_raw_last_good` in the same file.
pub struct LiveSettings {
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
    /// The last file without a mistake that [`LiveSettings::read_anew`] found, and its settings. A home without a file
    /// leaves it as it is, so then a copy still counts.
    anew: Option<(Vec<u8>, Option<Arc<Yaml>>)>,
    /// The file with a mistake for which the skills looked at the copy, and whether it was settled.
    of_skills: Option<(Version, bool)>,
    /// The files with a mistake that somebody read.
    mistakes: HashSet<Version>,
    /// The last file that became the newest copy. It can be one that is no map.
    copied: Option<Vec<u8>>,
    /// The bytes of user `.env` and managed `.env`, and their variables.
    variables: Option<CachedVariables>,
    /// Cached expanded + overlaid `all()` result, invalidated when the user YAML, managed YAML,
    /// or any referenced variable changes (mirrors `_EFFECTIVE_CACHE` / `_LOAD_CONFIG_CACHE` in Hermes).
    expanded_all: Option<CachedExpanded>,
}

struct CachedVariables {
    user: Vec<u8>,
    managed: Option<Vec<u8>>,
    env: Arc<Environment>,
}

struct CachedExpanded {
    user: Option<Arc<Yaml>>,
    managed: Option<Yaml>,
    env_snapshot: BTreeMap<String, Option<String>>,
    result: Yaml,
}

/// The settings of the newest good copy, for as long as the file with a mistake stays the same.
struct KnownCopy {
    file: Version,
    was_settled: bool,
    settings: Option<Arc<Yaml>>,
}

/// What changes when somebody writes the file. `None` for a file that the system does not show.
pub type Version = Option<[i64; 6]>;

/// How long two writes of a file can share timestamps. After it, Hermes reads the file and backup again.
///
/// Hermes: `RACY_MTIME_WINDOW_NS` in `utils/files.py`.
const TIME_TO_SETTLE: TimeDelta = TimeDelta::seconds(2);

#[derive(Clone, Copy)]
enum UntilThen {
    Loaded,
    Copy,
    Defaults,
}

/// What a look at the file found, for [`LiveSettings::read_anew`] and its test hooks.
#[derive(Default)]
pub struct Look {
    pub settings: Option<Arc<Yaml>>,
    pub has_mistake: bool,
    /// The file has a mistake, and the newest copy is damaged.
    pub is_lost: bool,
    pub needs_copy: bool,
}

impl LiveSettings {
    /// Creates a new `LiveSettings` cache with a callback that writes a `backups/config/config.yaml.good.*` copy.
    #[must_use]
    pub fn new(back_up: fn(&Path)) -> Self {
        Self {
            homes: Mutex::default(),
            back_up,
        }
    }

    /// The `plugins` section as it counts: expanded with variables, with the administrator overlay on top.
    #[must_use]
    pub fn plugins(&self, home: &Path) -> Yaml {
        let file = self.read(home);
        self.with_overlay(home, file.as_deref(), read_managed_config().as_ref())
    }

    /// All settings as they count: expanded with variables, with the administrator overlay on top
    /// (including model-key normalization and bare-model promotion).
    ///
    /// Cached by user YAML, managed YAML, and the values of every referenced `${VAR}` so repeated
    /// reads do not re-emit `hermes_cli.config` warnings.
    #[must_use]
    pub fn all(&self, home: &Path) -> Yaml {
        let file = self.read(home);
        let variables = self.variables(home);
        let managed = read_managed_config();

        let key = name_of(home);
        {
            let homes = self.homes();
            if let Some(cached) = homes.get(&key).and_then(|k| k.expanded_all.as_ref())
                && same_arc_opt(cached.user.as_ref(), file.as_ref())
                && cached.managed == managed
                && cached
                    .env_snapshot
                    .iter()
                    .all(|(name, old)| variables.value(name) == *old)
            {
                return cached.result.clone();
            }
        }

        let mut ref_names = BTreeSet::new();
        if let Some(yaml) = file.as_deref() {
            collect_env_ref_names(yaml, &mut ref_names);
        }
        if let Some(yaml) = managed.as_ref() {
            collect_env_ref_names(yaml, &mut ref_names);
        }
        let env_snapshot: BTreeMap<String, Option<String>> = ref_names
            .into_iter()
            .map(|name| {
                let value = variables.value(&name);
                (name, value)
            })
            .collect();

        let expand = |text: String| {
            if text.contains("${") {
                variables.expand(&text)
            } else {
                text
            }
        };
        let result = apply_managed_overlay(file.as_deref(), managed.as_ref(), &expand, &expand);

        let mut homes = self.homes();
        homes.entry(key).or_default().expanded_all = Some(CachedExpanded {
            user: file,
            managed,
            env_snapshot,
            result: result.clone(),
        });
        result
    }

    fn with_overlay(&self, home: &Path, file: Option<&Yaml>, managed: Option<&Yaml>) -> Yaml {
        let variables = self.variables(home);
        let expand = |text: String| {
            if text.contains("${") {
                variables.expand(&text)
            } else {
                text
            }
        };
        let [file, managed] =
            [file, managed].map(|config| Some(expand_texts(config?.get("plugins")?, &expand)));
        merged_section(file.as_ref(), managed.as_ref()).unwrap_or(Yaml::Null)
    }

    /// Reads the file (`_load_config_impl`) and keeps a copy of a new good one. A missing file has no settings.
    pub fn read(&self, home: &Path) -> Option<Arc<Yaml>> {
        if is_ignored() {
            return None;
        }
        let (settings, needs_copy) = self.look_at(home, Utc::now());
        if needs_copy {
            (self.back_up)(home);
        }
        settings
    }

    /// The first read of the process before logging starts. Warnings go nowhere, no later read of the
    /// same broken file repeats them, and backup creation is deferred to the next read.
    pub fn read_before_the_log(&self, home: &Path) {
        if !is_ignored() {
            self.look_at(home, Utc::now());
            self.homes().entry(name_of(home)).or_default().copied = None;
        }
    }

    /// Startup read following `load_user_config_effective` (`look_anew`, no backup write): a non-mapping
    /// YAML such as a list reads as empty (taking no backup copy), whereas a broken YAML file recovers
    /// from the newest good copy in `backups/config/`.
    #[must_use]
    pub fn read_effective_startup(&self, home: &Path) -> Option<Arc<Yaml>> {
        if is_ignored() {
            return None;
        }
        self.look_anew(home, false).settings
    }

    /// Reads via `load_user_config_effective`. Returns `true` when the file has a mistake and the newest copy is damaged.
    pub fn read_anew(&self, home: &Path) -> bool {
        if is_ignored() {
            return false;
        }
        let look = self.look_anew(home, true);
        if look.needs_copy {
            (self.back_up)(home);
        }
        look.is_lost
    }

    /// Reads the root home's settings without writing a backup copy.
    #[must_use]
    pub fn read_root(&self, root: &Path) -> Option<Arc<Yaml>> {
        if is_ignored() {
            return None;
        }
        self.look_anew(root, false).settings
    }

    /// Reads via `load_user_config_raw_last_good`.
    pub fn read_for_skills(&self, home: &Path) {
        if !is_ignored() {
            self.look_for_skills(home, Utc::now());
        }
    }

    /// Testable entry point for `_load_config_impl` at an explicit timestamp.
    pub fn look_at(&self, home: &Path, now: DateTime<Utc>) -> (Option<Arc<Yaml>>, bool) {
        let (version, text) = file_of(home);
        let mut homes = self.homes();
        let known = homes.entry(name_of(home)).or_default();
        if known.has_loaded && matches!(&text, Ok(text) if *text == known.text) {
            return (known.good.clone(), known.needs_copy(text.ok().flatten()));
        }
        let problem = match text.and_then(|text| Ok((good_settings(text.clone())?, text))) {
            Ok((good, text)) => {
                known.good = good.map(Arc::new);
                known.has_loaded = true;
                known.text.clone_from(&text);
                return (known.good.clone(), known.needs_copy(text));
            }
            Err(problem) => problem,
        };
        if known.has_loaded {
            let until_then = known
                .good
                .as_ref()
                .map_or(UntilThen::Defaults, |_| UntilThen::Loaded);
            known.warn_once(home, version, &problem, until_then);
            return (known.good.clone(), false);
        }
        let was_settled = is_settled(version, now);
        let settings = match &known.copy {
            Some(copy) if copy.file == version && copy.was_settled == was_settled => {
                copy.settings.clone()
            }
            _ => {
                let copy = newest_good_copy(home).unwrap_or_default();
                let settings = copy.filter(has_settings).map(Arc::new);
                known.copy = Some(KnownCopy {
                    file: version,
                    was_settled,
                    settings: settings.clone(),
                });
                settings
            }
        };
        let until_then = settings
            .as_ref()
            .map_or(UntilThen::Defaults, |_| UntilThen::Copy);
        known.warn_once(home, version, &problem, until_then);
        (settings, false)
    }

    /// Testable entry point for `load_user_config_effective`.
    pub fn look_anew(&self, home: &Path, may_copy: bool) -> Look {
        let (version, text) = file_of(home);
        let mut homes = self.homes();
        let known = homes.entry(name_of(home)).or_default();
        known.look_anew(home, version, text, may_copy)
    }

    /// Testable entry point for `load_user_config_raw_last_good` at an explicit timestamp.
    pub fn look_for_skills(&self, home: &Path, now: DateTime<Utc>) {
        let (version, text) = file_of(home);
        let mut homes = self.homes();
        let known = homes.entry(name_of(home)).or_default();
        let file = Some((version, is_settled(version, now)));
        if known.of_skills == file {
            return;
        }
        let can_be_read = text.is_ok();
        let look = known.look_anew(home, version, text, false);
        known.of_skills = file.filter(|_| look.has_mistake && can_be_read);
    }

    /// Reads `<home>/.env` (and any administrator `.env`) using `python-dotenv` rules, memoized on
    /// exact file bytes. As in Hermes, an unreadable file has no variables.
    #[must_use]
    pub fn variables(&self, home: &Path) -> Arc<Environment> {
        let text = fs::read(home.join(".env")).unwrap_or_default();
        let managed = managed_dir().and_then(|dir| fs::read(dir.join(".env")).ok());
        let mut homes = self.homes();
        let known = homes.entry(name_of(home)).or_default();
        match &known.variables {
            Some(cached) if cached.user == text && cached.managed == managed => {
                Arc::clone(&cached.env)
            }
            _ => {
                let variables = Arc::new(Environment::from_bytes_with_managed(
                    &text,
                    managed.as_deref(),
                ));
                known.variables = Some(CachedVariables {
                    user: text,
                    managed,
                    env: Arc::clone(&variables),
                });
                variables
            }
        }
    }

    fn homes(&self) -> MutexGuard<'_, HashMap<PathBuf, Known>> {
        self.homes.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn same_arc_opt(a: Option<&Arc<Yaml>>, b: Option<&Arc<Yaml>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
        _ => false,
    }
}

impl Known {
    fn look_anew(
        &mut self,
        home: &Path,
        version: Version,
        text: Result<Option<Vec<u8>>, Problem>,
        may_copy: bool,
    ) -> Look {
        let problem = match text {
            Ok(None) => return Look::default(),
            Ok(Some(text)) => match self.good_settings_anew(&text) {
                Ok(settings) => {
                    let needs_copy = may_copy && self.needs_copy(Some(text.clone()));
                    self.anew = Some((text, settings.clone()));
                    return Look {
                        settings,
                        needs_copy,
                        ..Look::default()
                    };
                }
                Err(problem) => problem,
            },
            Err(problem) => problem,
        };
        let (settings, until_then, is_lost) = match &self.anew {
            Some((_, settings)) => (settings.clone(), UntilThen::Loaded, false),
            None => match newest_good_copy(home) {
                Ok(Some(copy)) => (Some(Arc::new(copy)), UntilThen::Copy, false),
                Ok(None) => (None, UntilThen::Defaults, false),
                Err(Damaged) => (None, UntilThen::Defaults, true),
            },
        };
        self.warn_once(home, version, &problem, until_then);
        Look {
            settings,
            has_mistake: true,
            is_lost,
            needs_copy: false,
        }
    }

    fn needs_copy(&mut self, text: Option<Vec<u8>>) -> bool {
        let needs_copy = text.as_ref().is_some_and(|text| !text.is_empty()) && self.copied != text;
        if needs_copy {
            self.copied = text;
        }
        needs_copy
    }

    fn good_settings_anew(&self, text: &Vec<u8>) -> Result<Option<Arc<Yaml>>, Problem> {
        if let Some((old, settings)) = &self.anew
            && old == text
        {
            return Ok(settings.clone());
        }
        if self.has_loaded && self.text.as_ref() == Some(text) {
            return Ok(self.good.clone());
        }
        match good_settings(Some(text.clone())) {
            Ok(settings) => Ok(settings.map(Arc::new)),
            Err(Problem::NoMap(_)) => Ok(None),
            Err(problem) => Err(problem),
        }
    }

    fn warn_once(
        &mut self,
        home: &Path,
        version: Version,
        problem: &Problem,
        until_then: UntilThen,
    ) {
        if self.mistakes.insert(version) {
            warn(home, problem, until_then);
        }
    }
}

/// `--ignore-user-config` of Hermes.
#[must_use]
pub fn is_ignored() -> bool {
    env::var_os("HERMES_IGNORE_USER_CONFIG").is_some_and(|value| value == *"1")
}

fn file_of(home: &Path) -> (Version, Result<Option<Vec<u8>>, Problem>) {
    let path = home.join("config.yaml");
    let version = version(&path);
    let text = match fs::read(&path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Problem::from(Mistake::from(error))),
    };
    (version, text)
}

fn name_of(home: &Path) -> PathBuf {
    home.canonicalize().unwrap_or_else(|_| home.to_owned())
}

/// Returned when the newest `backups/config/config.yaml.good.*` copy is unreadable or invalid YAML.
#[derive(Debug)]
pub struct Damaged;

/// Parses the newest `backups/config/config.yaml.good.*` copy.
///
/// Older copies are not tried when the newest one is damaged, matching `load_newest_good_backup`
/// in `hermes_cli/config_backups.py`.
///
/// # Errors
///
/// Returns [`Damaged`] after logging a warning on `hermes_cli.config_backups` if the backups
/// directory or newest good copy cannot be read or parsed.
pub fn newest_good_copy(home: &Path) -> Result<Option<Yaml>, Damaged> {
    let folder = home.join("backups/config");
    let warn = |path: &Path, error: &dyn Display| {
        let path = path.display();
        tracing::warn!(
            target: "hermes_cli.config_backups",
            "Last-known-good backup {path} is unreadable: {error}",
        );
        Damaged
    };
    let copies = match fs::read_dir(&folder).and_then(Iterator::collect::<io::Result<Vec<_>>>) {
        Ok(copies) => copies.into_iter().map(|copy| copy.path()),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(warn(&folder, &PythonError(&error, &folder))),
    };
    let is_good = |path: &PathBuf| {
        let name = path.file_name().unwrap_or_default().as_encoded_bytes();
        name.starts_with(b"config.yaml.good.") && path.is_file()
    };
    let Some(newest) = copies.filter(is_good).max() else {
        return Ok(None);
    };
    let text = fs::read(&newest).map_err(Mistake::from);
    match text.and_then(settings_in) {
        Ok(settings) => Ok(Some(settings).filter(|settings| matches!(settings, Yaml::Map(_)))),
        Err(Mistake::Read(error)) => Err(warn(&newest, &PythonError(&error, &newest))),
        Err(mistake) => Err(warn(&newest, &mistake)),
    }
}

fn has_settings(settings: &Yaml) -> bool {
    !matches!(settings, Yaml::Map(settings) if settings.is_empty())
}

fn good_settings(text: Option<Vec<u8>>) -> Result<Option<Yaml>, Problem> {
    match text.map_or(Ok(Yaml::Null), settings_in)? {
        Yaml::Null => Ok(None),
        settings @ Yaml::Map(_) => Ok(Some(settings).filter(has_settings)),
        other => Err(Problem::NoMap(json_type(&other.to_json()))),
    }
}

#[derive(Debug, thiserror::Error)]
enum Problem {
    #[error(transparent)]
    Mistake(#[from] Mistake),
    #[error("top-level YAML must be a mapping, got {0}")]
    NoMap(&'static str),
}

/// File signature `(mtime, mtime_nsec, ctime, ctime_nsec, size, ino)` for change detection.
#[must_use]
pub fn version(path: &Path) -> Version {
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
    let (seconds, part) = (modified, modified_part).max((changed, changed_part));
    let last = u32::try_from(part)
        .ok()
        .and_then(|part| DateTime::from_timestamp(seconds, part));
    last.is_none_or(|last| now - last >= TIME_TO_SETTLE)
}

/// The text is from Hermes (MIT, see `test-kit/HERMES-LICENSE`): `_warn_config_parse_failure` in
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
