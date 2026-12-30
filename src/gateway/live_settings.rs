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
/// Hermes has three ways to read the file. They differ only while it has a mistake and this process has seen no good one:
/// each look at the newest copy writes a warning when that copy is damaged too.
///
/// - [`Self::read`] is for the plugins. It keeps the result of the copy for as long as the file stays the same.
///   Hermes: `_load_config_impl` in `hermes_cli/config.py`.
/// - [`Self::read_anew`] is for almost every other part. It looks at the copy each time. For it, a file that is no map, such
///   as a list, is a good one without settings, which becomes the newest copy. So the next process starts with no settings.
///   Hermes: `load_user_config_effective` in `hermes_cli/config_effective.py`.
/// - [`Self::read_for_skills`] keeps the result too, but not for a file that the system does not let it read.
///   Hermes: `load_user_config_raw_last_good` in the same file.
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
    /// The last file without a mistake that [`LiveSettings::read_anew`] found, and its settings. A home without a file
    /// leaves it as it is, so then a copy still counts.
    anew: Option<(Vec<u8>, Option<Arc<Yaml>>)>,
    /// The file with a mistake for which the skills looked at the copy, and whether it was settled.
    of_skills: Option<(Version, bool)>,
    /// The files with a mistake that somebody read.
    mistakes: HashSet<Version>,
    /// The last file that became the newest copy. It can be one that is no map.
    copied: Option<Vec<u8>>,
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
pub(super) type Version = Option<[i64; 6]>;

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

    /// The same for all settings.
    pub(super) fn all(&self, home: &Path) -> Yaml {
        let file = self.read(home);
        let variables = self.variables(home);
        let expand = |text: String| {
            if text.contains("${") {
                variables.expand(&text)
            } else {
                text
            }
        };
        let managed = read_managed_config();
        let [file, managed] =
            [file.as_deref(), managed.as_ref()].map(|config| Some(expand_texts(config?, &expand)));
        merged_section(file.as_ref(), managed.as_ref()).unwrap_or(Yaml::Null)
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
        if is_ignored() {
            return None;
        }
        let (settings, needs_copy) = self.look_at(home, Utc::now());
        if needs_copy {
            (self.back_up)(home);
        }
        settings
    }

    /// The first read of the process. Hermes has no log yet at that moment, so its warnings go nowhere here, and no later
    /// read of the same file repeats them. Nobody can make a copy yet either: that is left to the next read.
    pub(super) fn read_before_the_log(&self, home: &Path) {
        if !is_ignored() {
            self.look_at(home, Utc::now());
            self.homes().entry(name_of(home)).or_default().copied = None;
        }
    }

    /// Whether the settings are lost: the file has a mistake, and the newest copy is damaged. If they are not, a second read
    /// of the same file has nothing to say.
    pub(super) fn read_anew(&self, home: &Path) -> bool {
        if is_ignored() {
            return false;
        }
        let look = self.look_anew(home, true);
        if look.needs_copy {
            (self.back_up)(home);
        }
        look.is_lost
    }

    /// The settings of the root for a gateway of any home. Hermes copies only the file of its own home.
    pub(super) fn read_root(&self, root: &Path) -> Option<Arc<Yaml>> {
        if is_ignored() {
            return None;
        }
        self.look_anew(root, false).settings
    }

    pub(super) fn read_for_skills(&self, home: &Path) {
        if !is_ignored() {
            self.look_for_skills(home, Utc::now());
        }
    }

    /// The second value says that the file must become the newest copy.
    fn look_at(&self, home: &Path, now: DateTime<Utc>) -> (Option<Arc<Yaml>>, bool) {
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

    fn look_anew(&self, home: &Path, may_copy: bool) -> Look {
        let (version, text) = file_of(home);
        let mut homes = self.homes();
        let known = homes.entry(name_of(home)).or_default();
        known.look_anew(home, version, text, may_copy)
    }

    fn look_for_skills(&self, home: &Path, now: DateTime<Utc>) {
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

    /// As in Hermes, a file that nobody can read has no variables.
    pub(super) fn variables(&self, home: &Path) -> Arc<Environment> {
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

/// What a look at the file found, for the readers that do not keep the result of the copy.
#[derive(Default)]
struct Look {
    settings: Option<Arc<Yaml>>,
    has_mistake: bool,
    /// The file has a mistake, and the newest copy is damaged.
    is_lost: bool,
    needs_copy: bool,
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

    /// Whether this good file has to become the newest copy, and then keeps that it did. An empty one never does.
    fn needs_copy(&mut self, text: Option<Vec<u8>>) -> bool {
        let needs_copy = text.as_ref().is_some_and(|text| !text.is_empty()) && self.copied != text;
        if needs_copy {
            self.copied = text;
        }
        needs_copy
    }

    /// A gateway reads the same file many times, and parses it once.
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

    /// Hermes: `_warn_config_parse_failure` in `hermes_cli/config_read_errors.py`.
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
pub(super) fn is_ignored() -> bool {
    env::var_os("HERMES_IGNORE_USER_CONFIG").is_some_and(|value| value == *"1")
}

/// The bytes of the file as it is now. A missing file has none.
fn file_of(home: &Path) -> (Version, Result<Option<Vec<u8>>, Problem>) {
    let path = home.join("config.yaml");
    // Before the file itself: a file that somebody writes in between gets one more warning, and not none.
    let version = version(&path);
    let text = match fs::read(&path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Problem::from(Mistake::from(error))),
    };
    (version, text)
}

/// The plugins know a home by the name that the person gave it, and the chats know its folder.
fn name_of(home: &Path) -> PathBuf {
    home.canonicalize().unwrap_or_else(|_| home.to_owned())
}

/// Nobody can read the newest copy. The log has a warning about it.
struct Damaged;

/// The settings of the file as it was when somebody last read it without a mistake. An older copy does not count when the
/// newest one is damaged: the person perhaps never saw it as the present one.
///
/// Hermes: `load_newest_good_backup` in `hermes_cli/config_backups.py`.
fn newest_good_copy(home: &Path) -> Result<Option<Yaml>, Damaged> {
    let folder = home.join("backups/config");
    let warn = |path: &Path, error: &dyn Display| {
        let path = path.display();
        tracing::warn!(target: "hermes_cli.config_backups", "Last-known-good backup {path} is unreadable: {error}");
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
    // The end of the name is the time.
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

pub(super) fn version(path: &Path) -> Version {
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
            "ferrmes is running on the settings it loaded before the edit until it is fixed, so recent changes are not \
             applied."
        }
        UntilThen::Copy => {
            "ferrmes is running on your last good settings until it is fixed, so recent changes are not applied."
        }
        UntilThen::Defaults => {
            "ferrmes is running on default settings until it is fixed, so none of your saved settings are applied."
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
pub(super) mod tests {
    use std::{
        sync::atomic::{AtomicUsize, Ordering},
        time::{Duration, SystemTime},
    };

    use serde_json::{Value, json};
    use tracing_subscriber::{
        Layer,
        layer::{Context, SubscriberExt as _},
    };

    use super::*;

    /// Counts the warnings about a damaged copy.
    #[derive(Default)]
    pub(in crate::gateway) struct Warnings(AtomicUsize);

    impl<S: tracing::Subscriber> Layer<S> for &'static Warnings {
        fn on_event(&self, event: &tracing::Event<'_>, _: Context<'_, S>) {
            if event.metadata().target() == "hermes_cli.config_backups" {
                self.0.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    impl Warnings {
        /// The number of warnings of the work.
        fn of<T>(work: impl FnOnce() -> T) -> (T, usize) {
            let (warnings, subscriber) = Self::counter();
            let result = tracing::dispatcher::with_default(&subscriber, work);
            (result, warnings.count())
        }

        /// The subscriber that counts them.
        pub(in crate::gateway) fn counter() -> (&'static Self, tracing::Dispatch) {
            let warnings: &'static Self = Box::leak(Box::default());
            let subscriber = tracing_subscriber::registry().with(warnings);
            (warnings, subscriber.into())
        }

        pub(in crate::gateway) fn count(&self) -> usize {
            self.0.load(Ordering::Relaxed)
        }
    }

    /// Intent: the review of the plugin base, a `config.yaml` that is only a list or a text. The gateway keeps the plugins
    /// of the good copy for as long as Hermes does, and leaves the copy that Hermes leaves for the next start. Also
    /// ferrmes-1ca.2.5: each reader warns of a damaged copy as often as the one of Hermes. The answers come from `in_looks`
    /// in `test-kit/gateway_oracle.py`.
    #[test]
    fn each_reader_keeps_the_settings_and_warns_as_in_hermes() {
        let cases: Value =
            serde_json::from_str(include_str!("../../tests/gateway/hermes/cases.json")).unwrap();
        let answers: Vec<Value> =
            serde_json::from_str(include_str!("../../tests/gateway/hermes/looks.json")).unwrap();
        let cases = cases["looks"].as_array().unwrap();
        assert_eq!(cases.len(), answers.len());
        for (case, answer) in cases.iter().zip(&answers) {
            assert_eq!(&looks_at(case), answer);
        }
    }

    #[test]
    fn a_restored_copy_counts_at_the_next_read_as_in_hermes() {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path();
        let copies = home.join("backups/config");
        fs::create_dir_all(&copies).unwrap();
        fs::write(home.join("config.yaml"), "broken: [\n").unwrap();
        fs::write(
            copies.join("config.yaml.good.20260101-000000"),
            "plugins: {enabled: [older]}\n",
        )
        .unwrap();
        let newest = copies.join("config.yaml.good.20260102-000000");
        let settings = LiveSettings::new(|_| ());
        let restored = "plugins: {enabled: [restored]}\n";
        let copies = [
            "broken: [\n",
            "broken: [\n",
            "broken: [\n",
            restored,
            "broken: [\n",
        ];
        let verdicts = copies.map(|copy| {
            fs::write(&newest, copy).unwrap();
            let (look, warnings) = Warnings::of(|| settings.look_anew(home, true));
            json!({"enabled": enabled_in(look.settings.as_deref()), "backup_warnings": warnings})
        });
        let saved: Value = serde_json::from_str(include_str!(
            "../../crates/plugins/tests/hermes/python_runtime.json"
        ))
        .unwrap();
        assert_eq!(json!(verdicts), saved["settings_reads"]);
    }

    fn enabled_in(settings: Option<&Yaml>) -> Value {
        let enabled = || Some(settings?.get("plugins")?.get("enabled")?.to_json());
        enabled().into()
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
            let now = last + TimeDelta::seconds(look["age"].as_i64().unwrap());
            let mut copy = |is_needed, number| {
                if is_needed {
                    fs::copy(&path, name(number)).unwrap();
                    newest = fs::read_to_string(&path).ok();
                }
            };
            let ((found, needs_copy), plugins) = Warnings::of(|| settings.look_at(home, now));
            copy(needs_copy, 2 * number);
            let (look, others) = Warnings::of(|| settings.look_anew(home, true));
            copy(look.needs_copy, 2 * number + 1);
            let ((), skills) = Warnings::of(|| settings.look_for_skills(home, now));
            json!({
                "enabled": enabled_in(found.as_deref()),
                "newest_copy": newest,
                "warnings": {"plugins": plugins, "others": others, "skills": skills},
            })
        });
        json!({"name": case["name"], "looks": looks.collect::<Vec<_>>()})
    }
}
