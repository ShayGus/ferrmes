//! What the store needs to know beside the place of the file.

use std::{
    borrow::Cow,
    cell::OnceCell,
    fmt, fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use ferrmes_yaml::{Yaml, safe_load};

use crate::{
    StoreError,
    files::folder_of,
    hermes_format::{cell_to_f64, is_whitespace, parse_integer},
};

/// How to open a `state.db`.
#[derive(Clone, Debug, Default)]
pub struct StoreOptions {
    /// The profile name printed in repair command suggestions, if known.
    pub profile: Option<String>,
    /// The Hermes home. Inside it, the store repairs the rights of files that nobody can write to.
    pub home: Option<PathBuf>,
    pub database: DatabaseSettings,
    /// The function that opens the file. The log names it when too many stores have the file open.
    pub opened_by: Option<&'static str>,
}

impl StoreOptions {
    /// Hermes looks for the program that keeps the chats by its name, and it has only one.
    pub(crate) fn check_provider(&self, path: &Path) -> Result<(), StoreError> {
        let settings = self.database.now();
        let provider = match self.database.provider_from {
            ProviderFrom::Variables => &settings.provider,
            ProviderFrom::Literal => &settings.literal_provider,
            ProviderFrom::Nothing => &None,
        };
        match provider {
            Some(provider) if provider != "sqlite" => Err(StoreError::UnknownProvider {
                provider: provider.clone(),
                home: self
                    .home
                    .clone()
                    .unwrap_or_else(|| folder_of(path).to_owned()),
            }),
            _ => Ok(()),
        }
    }
}

/// The option for the profile in a command of Hermes, with a space after it. It is empty if the command uses this
/// profile also without it. `home` is the home of the profile.
#[must_use]
pub fn profile_option(profile: &str, home: Option<&Path>) -> String {
    if profile != "default" {
        return format!("-p {profile} ");
    }
    let chosen = home
        .and_then(|home| fs::read_to_string(home.join("active_profile")).ok())
        .unwrap_or_default();
    let chosen = chosen.strip_prefix('\u{feff}').unwrap_or(&chosen);
    let chosen = chosen.trim_matches(is_whitespace);
    if chosen.is_empty() || chosen == "default" {
        String::new()
    } else {
        "-p default ".to_owned()
    }
}

/// The `database` section of `config.yaml`, the provider of the `persistence` section, and `search_slow_ms` of the
/// `sessions` section.
///
/// ```
/// use ferrmes_storage::{DatabaseSettings, StoreOptions};
///
/// let config = "database: {journal_mode: delete, cache_size: -8000}";
/// let options = StoreOptions {
///     profile: Some("default".to_owned()),
///     database: DatabaseSettings::from_config(config, |text| text),
///     ..StoreOptions::default()
/// };
/// ```
#[derive(Clone, Debug, Default)]
pub struct DatabaseSettings {
    pub(crate) journal: ConfiguredJournal,
    /// The settings with a number, in the order in which Hermes uses them.
    pub(crate) sizes: Vec<(&'static str, Yaml)>,
    pub(crate) synchronous: Option<Yaml>,
    /// `persistence.provider`, if it has a value.
    provider: Option<String>,
    /// The same before the names of variables were replaced.
    literal_provider: Option<String>,
    provider_from: ProviderFrom,
    /// `sessions.search_slow_ms`, if it is a number.
    search_slow_ms: Option<f64>,
    source: Option<Source>,
}

/// Which provider counts. The rules are those of `_provider_for_home` in `persistence_assembly.py` of Hermes.
#[derive(Clone, Copy, Debug, Default)]
enum ProviderFrom {
    /// The home of the program: names of variables have their values.
    #[default]
    Variables,
    /// Another home: its `config.yaml` as it is.
    Literal,
    /// Another home without `config.yaml`: these settings are borrowed, and it has `sqlite`.
    Nothing,
}

/// Where a new connection finds the present settings.
#[derive(Clone)]
struct Source(Arc<SettingsFile>);

type Variable = dyn Fn(&str) -> Option<String>;

struct SettingsFile {
    path: PathBuf,
    variables: Box<dyn Fn() -> Option<Box<Variable>> + Send + Sync>,
    /// What was in the file when somebody could read it.
    last_good: Mutex<DatabaseSettings>,
}

impl fmt::Debug for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Source").field(&self.0.path).finish()
    }
}

/// The value of `database.journal_mode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ConfiguredJournal {
    /// Nobody chose. Hermes takes the write-ahead log, but not for a new file on a network disk.
    #[default]
    Unset,
    WriteAheadLog,
    Delete,
}

const SIZES: [&str; 5] = [
    "cache_size",
    "mmap_size",
    "temp_store",
    "wal_autocheckpoint",
    "journal_size_limit",
];

impl DatabaseSettings {
    /// Takes the settings from the text of `config.yaml`. `expand` replaces the names of variables, such as `${NAME}`,
    /// in a value.
    ///
    /// Only the store says that a value is wrong, at each open, as Hermes does.
    #[must_use]
    pub fn from_config(yaml: &str, expand: impl Fn(String) -> String) -> Self {
        Self::parse(yaml, expand).unwrap_or_else(Self::unreadable)
    }

    /// Keeps WAL as an explicit choice when `config.yaml` was unreadable and recovered from a good
    /// copy that does not set `database.journal_mode` (`_journal_mode_explicitly_configured`).
    #[must_use]
    pub fn keep_wal_if_unset(self) -> Self {
        if self.journal == ConfiguredJournal::Unset {
            Self {
                journal: ConfiguredJournal::WriteAheadLog,
                ..self
            }
        } else {
            self
        }
    }

    /// Reads the settings from an already parsed `config.yaml` value (such as a last-known-good copy).
    #[must_use]
    pub fn from_yaml(file: &Yaml, expand: impl Fn(String) -> String) -> Self {
        match file {
            Yaml::Map(_) => Self {
                provider: provider_in(file, &expand),
                literal_provider: provider_in(file, &|text| text),
                search_slow_ms: search_slow_ms_in(file, &expand),
                ..Self::from_section(file, &expand)
            },
            Yaml::Null => Self::default(),
            _ => Self::unreadable(),
        }
    }

    /// Reads the settings again from this `config.yaml` for each new connection, as Hermes does. While nobody can read
    /// the file, the last settings stay. `variables` gives what looks up a `${NAME}` in the file. It runs at most one time
    /// for each look at the file, and only if the file has such a name. `None` means that nobody can read the variables now, and
    /// then the last settings stay too.
    #[must_use]
    pub fn following<V: Fn(&str) -> Option<String> + 'static>(
        self,
        config: PathBuf,
        variables: impl Fn() -> Option<V> + Send + Sync + 'static,
    ) -> Self {
        let source = Source(Arc::new(SettingsFile {
            path: config,
            variables: Box::new(move || Some(Box::new(variables()?))),
            last_good: Mutex::new(self.clone()),
        }));
        Self {
            source: Some(source),
            ..self
        }
    }

    /// The settings for a home that has no `config.yaml`. Hermes takes all of them from the home of the program, but not the
    /// provider: without a file of its own, a home has `sqlite`.
    #[must_use]
    pub fn for_a_home_without_settings(self) -> Self {
        Self {
            provider_from: ProviderFrom::Nothing,
            ..self
        }
    }

    /// The settings of a home that is not the one of the program. Hermes does not replace the names of variables in its
    /// provider.
    #[must_use]
    pub fn for_another_home(self) -> Self {
        Self {
            provider_from: ProviderFrom::Literal,
            ..self
        }
    }

    /// The journal that `config.yaml` asks for: `delete` or `wal`.
    #[must_use]
    pub fn configured_journal(&self) -> &'static str {
        match self.now().journal {
            ConfiguredJournal::Delete => "delete",
            ConfiguredJournal::Unset | ConfiguredJournal::WriteAheadLog => "wal",
        }
    }

    /// The settings for a connection that opens now.
    pub(crate) fn now(&self) -> Cow<'_, Self> {
        let managed = ferrmes_settings::read_managed_config();
        self.now_with_managed(managed.as_ref())
    }

    pub(crate) fn now_with_managed(&self, managed: Option<&Yaml>) -> Cow<'_, Self> {
        let Some(Source(file)) = &self.source else {
            return Cow::Borrowed(self);
        };
        let text = match fs::read_to_string(&file.path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Some(String::new()),
            text => text.ok(),
        };
        let variables = OnceCell::new();
        let variable = |name: &str| {
            let variables = variables.get_or_init(|| (file.variables)());
            variables.as_ref().and_then(|variable| variable(name))
        };
        let parsed = text.and_then(|text| match safe_load(&text) {
            Ok(user @ (Yaml::Map(_) | Yaml::Null)) => Some(user),
            Ok(_) | Err(_) => None,
        });
        // Hermes `_provider_for_home` reads another profile's file as it is, without the
        // administrator overlay, and keeps no older value when the file cannot be read.
        let literal_provider = parsed
            .as_ref()
            .and_then(|user| provider_in(user, &|text| text));
        let read = parsed.map(|user| {
            let merged =
                ferrmes_settings::merged_section(Some(&user), managed).unwrap_or(Yaml::Null);
            Self::from_yaml(&merged, |text| expand_variables(&text, variable))
        });
        let read = read.filter(|_| !matches!(variables.get(), Some(None)));
        let mut last_good = file
            .last_good
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(read) = read {
            *last_good = read;
        }
        Cow::Owned(Self {
            literal_provider,
            ..last_good.clone()
        })
    }

    /// The log names each search that takes at least so many milliseconds.
    pub(crate) fn search_slow_ms(&self) -> f64 {
        self.now().search_slow_ms.unwrap_or(1000.0)
    }

    /// `None` if this is no `config.yaml`.
    fn parse(yaml: &str, expand: impl Fn(String) -> String) -> Option<Self> {
        match safe_load(yaml) {
            Ok(file @ (Yaml::Map(_) | Yaml::Null)) => Some(Self::from_yaml(&file, expand)),
            Ok(_) | Err(_) => None,
        }
    }

    /// The settings when nobody can read `config.yaml`. Hermes does not guess then that nobody chose a journal.
    #[must_use]
    pub fn unreadable() -> Self {
        Self {
            journal: ConfiguredJournal::WriteAheadLog,
            ..Self::default()
        }
    }

    fn from_section(file: &Yaml, expand: &impl Fn(String) -> String) -> Self {
        let Some(section) = file.get("database") else {
            return Self::default();
        };
        let setting = |name| {
            let value = section.get(name).filter(|value| **value != Yaml::Null)?;
            Some(expand_texts(value, expand))
        };
        let journal = match setting("journal_mode") {
            Some(Yaml::Text(mode)) if is_delete(&mode) => ConfiguredJournal::Delete,
            Some(Yaml::Text(_)) => ConfiguredJournal::WriteAheadLog,
            _ => ConfiguredJournal::Unset,
        };
        let sizes = SIZES
            .into_iter()
            .filter_map(|name| Some((name, setting(name)?)));
        Self {
            journal,
            sizes: sizes.collect(),
            synchronous: setting("synchronous"),
            provider: None,
            literal_provider: None,
            provider_from: ProviderFrom::default(),
            search_slow_ms: None,
            source: None,
        }
    }
}

pub use ferrmes_settings::{expand_texts, expand_variables};

fn provider_in(file: &Yaml, expand: &impl Fn(String) -> String) -> Option<String> {
    let provider = expand_texts(file.get("persistence")?.get("provider")?, expand);
    is_true(&provider).then(|| provider.to_text())
}

/// `float(value)` of Python, as `_search_slow_ms` of Hermes takes it.
fn search_slow_ms_in(file: &Yaml, expand: &impl Fn(String) -> String) -> Option<f64> {
    match expand_texts(file.get("sessions")?.get("search_slow_ms")?, expand) {
        Yaml::Bool(value) => Some(f64::from(u8::from(value))),
        Yaml::Integer(digits) => digits.parse().ok(),
        Yaml::Float(number) => Some(number),
        Yaml::Text(text) => cell_to_f64(text.as_str().into()),
        _ => None,
    }
}

/// `bool(value)` of Python.
fn is_true(value: &Yaml) -> bool {
    match value {
        Yaml::Null => false,
        Yaml::Bool(value) => *value,
        Yaml::Integer(digits) => digits != "0",
        Yaml::Float(number) => *number != 0.0,
        Yaml::Text(text) => !text.is_empty(),
        Yaml::List(values) => !values.is_empty(),
        Yaml::Map(pairs) => !pairs.is_empty(),
        Yaml::Date(_) | Yaml::Time(_) | Yaml::ListAgain | Yaml::MapAgain => true,
    }
}

fn is_delete(mode: &str) -> bool {
    mode.to_lowercase().trim_matches(is_whitespace) == "delete"
}

/// `int(str(value).strip())`, as decimal digits.
pub(crate) fn to_integer(value: &Yaml) -> Option<String> {
    match value {
        Yaml::Integer(digits) => Some(digits.clone()),
        Yaml::Text(text) => parse_integer(text),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// The rules are those of `profile_cli_selector` in Hermes.
    #[test]
    fn a_command_names_the_profile_if_it_would_use_another_one() {
        let home = tempfile::tempdir().unwrap();
        let active = home.path().join("active_profile");
        for (chosen, of_default) in [
            (None, ""),
            (Some(""), ""),
            (Some("default\n"), ""),
            (Some("\u{feff}default"), ""),
            (Some("coder\n"), "-p default "),
        ] {
            if let Some(chosen) = chosen {
                fs::write(&active, chosen).unwrap();
            }
            let home = Some(home.path());
            assert_eq!(profile_option("default", home), of_default, "{chosen:?}");
            assert_eq!(profile_option("coder", home), "-p coder ");
        }
    }

    /// `_expand_env_vars` in `hermes_cli/config.py` of Hermes gave these answers.
    #[test]
    fn a_name_gets_its_value_as_in_hermes() {
        let variable = |name: &str| {
            let value = match name {
                "DB" => "sqlite",
                "EMPTY" => "",
                "PADDED" => " sqlite ",
                "env:DB" => "twice",
                "file:DB" => "file",
                "A:B" => "ab",
                "aB:C" => "mixed",
                "1a:B" => "digit",
                _ => return None,
            };
            Some(value.to_owned())
        };
        for (text, expected) in [
            ("${DB}", "sqlite"),
            ("${env:DB}", "sqlite"),
            ("${env: DB}", "sqlite"),
            ("${ env:DB }", "sqlite"),
            ("${ DB }", "sqlite"),
            ("${env:env:DB}", "twice"),
            ("a${EMPTY}b", "ab"),
            ("${env:EMPTY}", ""),
            ("${PADDED}", " sqlite "),
            ("${A:B}", "ab"),
            ("${aB:C}", "mixed"),
            ("${1a:B}", "digit"),
            ("${DB}$${DB}", "sqlite$sqlite"),
        ] {
            assert_eq!(expand_variables(text, variable), expected, "{text}");
        }
        for text in [
            "${}",
            "${ }",
            "${env:}",
            "${env: }",
            "${NONE}",
            "${env:NONE}",
            "${file:DB}",
            "${vault:DB}",
            "${1a:DB}",
            "${x${DB}}",
            "${DB",
        ] {
            assert_eq!(expand_variables(text, variable), text);
        }
    }

    /// `one_override_scope_per_read` in `hermes_cli/config_env_refs.py` of Hermes: all names of one read have their values
    /// from the same time.
    #[test]
    fn one_read_of_the_settings_reads_the_variables_one_time() {
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join("config.yaml");
        fs::write(
            &config,
            "database: {synchronous: '${A}', cache_size: '${B}'}",
        )
        .unwrap();
        let reads = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&reads);
        let settings = DatabaseSettings::default().following(config, move || {
            count.fetch_add(1, Ordering::Relaxed);
            Some(|_: &str| None)
        });
        for read in 1..3 {
            settings.now();
            assert_eq!(reads.load(Ordering::Relaxed), read);
        }
    }

    /// The rules are those of `_provider_for_home` in `persistence_assembly.py` of Hermes, and the names are its answers.
    #[test]
    fn a_provider_without_a_name_is_sqlite_and_each_other_one_is_refused() {
        for (value, refused) in [
            ("sqlite", None),
            ("''", None),
            ("null", None),
            ("false", None),
            ("0", None),
            ("0.0", None),
            ("[]", None),
            ("{}", None),
            ("true", Some("'True'")),
            ("5", Some("'5'")),
            ("1.5", Some("'1.5'")),
            ("[a]", Some("\"['a']\"")),
            ("{a: 1}", Some("\"{'a': 1}\"")),
            ("SQLite", Some("'SQLite'")),
        ] {
            let config = format!("persistence: {{provider: {value}}}");
            let options = StoreOptions {
                home: Some("/home".into()),
                database: DatabaseSettings::from_config(&config, |text| text),
                ..StoreOptions::default()
            };
            let error = options.check_provider(Path::new("/home/state.db")).err();
            let expected = refused.map(|name| {
                format!("unknown persistence provider {name} for /home (known: sqlite)")
            });
            assert_eq!(error.map(|error| error.to_string()), expected, "{value}");
        }
    }

    /// Intent: `ferrmes-9xd` — `keep_wal_if_unset` turns an unset journal into an explicit
    /// `WriteAheadLog` choice (matching `_journal_mode_explicitly_configured` on unreadable files)
    /// while preserving an explicit `delete` choice.
    #[test]
    fn keep_wal_if_unset_marks_unset_journal_as_wal_and_preserves_delete() {
        let unset = DatabaseSettings::from_config("agent: {restart_drain_timeout: 5}", |s| s);
        assert_eq!(unset.journal, ConfiguredJournal::Unset);
        assert_eq!(
            unset.keep_wal_if_unset().journal,
            ConfiguredJournal::WriteAheadLog
        );

        let delete = DatabaseSettings::from_config("database: {journal_mode: delete}", |s| s);
        assert_eq!(delete.journal, ConfiguredJournal::Delete);
        assert_eq!(
            delete.keep_wal_if_unset().journal,
            ConfiguredJournal::Delete
        );
    }

    /// Intent: `ferrmes-9xd` — `DatabaseSettings::now_with_managed` applies administrator
    /// database overrides (`resolve_journal_mode`) while taking `literal_provider` for another
    /// profile from the user's file alone (`_provider_for_home`).
    #[test]
    fn following_applies_managed_database_settings_and_keeps_user_literal_provider() {
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join("config.yaml");
        fs::write(
            &config,
            "database: {journal_mode: wal}\npersistence: {provider: user_db}\n",
        )
        .unwrap();
        let managed =
            safe_load("database: {journal_mode: delete}\npersistence: {provider: admin_db}\n")
                .unwrap();

        let settings = DatabaseSettings::default().following(config, || Some(|_: &str| None));
        let now = settings.now_with_managed(Some(&managed));
        assert_eq!(now.journal, ConfiguredJournal::Delete);
        assert_eq!(now.provider.as_deref(), Some("admin_db"));
        assert_eq!(now.literal_provider.as_deref(), Some("user_db"));
    }
}
