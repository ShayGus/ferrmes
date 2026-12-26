//! What the store needs to know beside the place of the file.

use std::{
    fmt, fs,
    path::{Path, PathBuf},
};

use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, SeqAccess, Visitor},
};

use crate::hermes_format::{
    is_whitespace, parse_integer,
    repr::{float_repr, str_repr},
};

/// How to open a `state.db`.
#[derive(Clone, Debug, Default)]
pub struct StoreOptions {
    /// The profile that the home belongs to, if it is one. A new chat gets it.
    pub profile: Option<String>,
    /// The Hermes home. Inside it, the store repairs the rights of files that nobody can write to.
    pub home: Option<PathBuf>,
    pub database: DatabaseSettings,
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

/// The `database` section of `config.yaml`.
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
    pub(crate) sizes: Vec<(&'static str, Setting)>,
    pub(crate) synchronous: Option<Setting>,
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
        let options = serde_saphyr::options! {
            with_snippet: false,
            duplicate_keys: serde_saphyr::DuplicateKeyPolicy::Error,
            legacy_octal_numbers: true,
            lowercase_radix_prefixes_only: true,
            non_finite_float_policy: serde_saphyr::NonFiniteFloatPolicy::PassThrough,
        };
        match serde_saphyr::from_str_with_options::<Setting>(yaml, options) {
            Ok(Setting::Map(file)) => Self::from_section(&file, expand),
            Ok(Setting::Null) => Self::default(),
            Ok(_) | Err(_) => Self::unreadable(),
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

    fn from_section(file: &[(Setting, Setting)], expand: impl Fn(String) -> String) -> Self {
        let Some(Setting::Map(section)) = value_of(file, "database") else {
            return Self::default();
        };
        let setting = |name| {
            let value = value_of(section, name).filter(|value| **value != Setting::Null)?;
            Some(value.expanded(&expand))
        };
        let journal = match setting("journal_mode") {
            Some(Setting::Text(mode)) if is_delete(&mode) => ConfiguredJournal::Delete,
            Some(Setting::Text(_)) => ConfiguredJournal::WriteAheadLog,
            _ => ConfiguredJournal::Unset,
        };
        let sizes = SIZES
            .into_iter()
            .filter_map(|name| Some((name, setting(name)?)));
        Self {
            journal,
            sizes: sizes.collect(),
            synchronous: setting("synchronous"),
        }
    }
}

fn is_delete(mode: &str) -> bool {
    mode.to_lowercase().trim_matches(is_whitespace) == "delete"
}

fn value_of<'a>(map: &'a [(Setting, Setting)], name: &str) -> Option<&'a Setting> {
    let is_name = |key: &Setting| matches!(key, Setting::Text(text) if text == name);
    map.iter()
        .find(|(key, _)| is_name(key))
        .map(|(_, value)| value)
}

/// A value of `config.yaml`. It prints as in Python, because the log shows a wrong value in this form.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Setting {
    Null,
    Bool(bool),
    /// The decimal digits, because Python has no limit for a whole number.
    Integer(String),
    Float(f64),
    Text(String),
    List(Vec<Self>),
    Map(Vec<(Self, Self)>),
}

impl Setting {
    /// `int(str(value).strip())`, as decimal digits.
    pub(crate) fn to_integer(&self) -> Option<String> {
        match self {
            Self::Integer(digits) => Some(digits.clone()),
            Self::Text(text) => parse_integer(text),
            _ => None,
        }
    }

    fn expanded(&self, expand: &impl Fn(String) -> String) -> Self {
        match self {
            Self::Text(text) => Self::Text(expand(text.clone())),
            Self::List(values) => {
                Self::List(values.iter().map(|value| value.expanded(expand)).collect())
            }
            Self::Map(values) => {
                let values = values.iter();
                let values = values.map(|(key, value)| (key.clone(), value.expanded(expand)));
                Self::Map(values.collect())
            }
            other => other.clone(),
        }
    }
}

impl fmt::Display for Setting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Null => f.write_str("None"),
            Self::Bool(true) => f.write_str("True"),
            Self::Bool(false) => f.write_str("False"),
            Self::Integer(digits) => f.write_str(digits),
            Self::Float(number) => f.write_str(&float_repr(*number)),
            Self::Text(text) => f.write_str(&str_repr(text.as_str())),
            Self::List(values) => {
                let values: Vec<_> = values.iter().map(Self::to_string).collect();
                write!(f, "[{}]", values.join(", "))
            }
            Self::Map(values) => {
                let values = values.iter().map(|(key, value)| format!("{key}: {value}"));
                write!(f, "{{{}}}", values.collect::<Vec<_>>().join(", "))
            }
        }
    }
}

impl<'de> Deserialize<'de> for Setting {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(SettingVisitor)
    }
}

struct SettingVisitor;

impl<'de> Visitor<'de> for SettingVisitor {
    type Value = Setting;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a value")
    }

    fn visit_unit<E>(self) -> Result<Setting, E> {
        Ok(Setting::Null)
    }

    fn visit_bool<E>(self, value: bool) -> Result<Setting, E> {
        Ok(Setting::Bool(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Setting, E> {
        Ok(Setting::Integer(value.to_string()))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Setting, E> {
        Ok(Setting::Integer(value.to_string()))
    }

    fn visit_i128<E>(self, value: i128) -> Result<Setting, E> {
        Ok(Setting::Integer(value.to_string()))
    }

    fn visit_u128<E>(self, value: u128) -> Result<Setting, E> {
        Ok(Setting::Integer(value.to_string()))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Setting, E> {
        Ok(Setting::Float(value))
    }

    fn visit_str<E>(self, value: &str) -> Result<Setting, E> {
        Ok(Setting::Text(value.to_owned()))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut values: A) -> Result<Setting, A::Error> {
        let mut list = Vec::new();
        while let Some(value) = values.next_element()? {
            list.push(value);
        }
        Ok(Setting::List(list))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut values: A) -> Result<Setting, A::Error> {
        let mut map = Vec::new();
        while let Some(value) = values.next_entry()? {
            map.push(value);
        }
        Ok(Setting::Map(map))
    }
}

#[cfg(test)]
mod tests {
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
}
