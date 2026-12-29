//! Keys whose exact value is known, such as the ones that a password manager gave to this program.
//!
//! No pattern can find a password that looks like a word. The rules are the ones of `agent/redact_secret_sources.py`,
//! `agent/redact_vault_values.py` and `agent/redaction/exact_stream.py` in Hermes Agent v1.0.8.

use std::{
    collections::HashSet,
    sync::{LazyLock, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard},
};

use ferrmes_types::Json;
use serde_json::Value;

use crate::{
    Options, Redactor, keys,
    pattern::{Flags, Pattern, whole},
    python::{ends_line, is_space},
};

/// In place of a key from a source such as Bitwarden.
const SOURCE_HIDDEN: &str = "«redacted:secret-source»";
/// In place of a key that a browser tool filled into a page.
const VAULT_HIDDEN: &str = "«redacted-vault-secret»";
/// Shorter values are too often a part of a normal text.
const MIN_LENGTH: usize = 8;
/// The same for a value that is known to be a password.
const MIN_LENGTH_OF_PASSWORD: usize = 4;
const MAX_VAULT_VALUES: usize = 64;
const PEM_START: &str = "-----BEGIN ";

/// The known keys of one Hermes home. Only the memory has them, never a file or the log.
#[derive(Debug, Default)]
pub struct KnownSecrets {
    values: RwLock<Values>,
}

#[derive(Default)]
struct Values {
    /// With the part of the program that gave them, in the order of the first call. The longest one is first.
    sources: Vec<(String, Vec<String>)>,
    /// The oldest one is first.
    vault: Vec<String>,
}

impl Values {
    /// A value can be a part of a longer one. Two of the same length keep their order, as in Python: if both are in a
    /// text and share some letters, only the first one is found.
    fn longest_first(&self, with_vault: bool) -> Vec<(&str, &'static str)> {
        let vault = self.vault.iter().filter(|_| with_vault);
        let sources = self.sources.iter().flat_map(|(_, values)| values);
        let mut values: Vec<_> = vault
            .map(|value| (value.as_str(), VAULT_HIDDEN))
            .chain(sources.map(|value| (value.as_str(), SOURCE_HIDDEN)))
            .collect();
        values.sort_by_key(|(value, _)| std::cmp::Reverse(value.chars().count()));
        values
    }
}

pub(crate) fn hide_all(mut text: String, values: &[(&str, &'static str)]) -> String {
    for (value, hidden) in values {
        if text.contains(value) {
            text = text.replace(value, hidden);
        }
    }
    text
}

impl std::fmt::Debug for Values {
    /// Without the values.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Values").finish_non_exhaustive()
    }
}

/// How sure the caller is that a value is a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sureness {
    /// A source also has normal settings, so the name and the form of a value decide, and it needs 8 letters.
    Setting,
    /// The person typed it as a password. Then 4 letters are enough.
    Password,
}

impl KnownSecrets {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Hides `values` (names and values) from now on, in place of the ones that `origin` gave before.
    pub fn publish(&self, origin: &str, values: &[(&str, &str)], sureness: Sureness) {
        let mut forms = Vec::new();
        for (name, value) in values {
            if is_worth_hiding(name, value, sureness) {
                add_forms(value, &mut forms);
            }
        }
        longest_first(&mut forms);
        let sources = &mut self.write().sources;
        let place = sources.iter().position(|(known, _)| known == origin);
        match (place, forms.is_empty()) {
            (Some(place), true) => drop(sources.remove(place)),
            (Some(place), false) => sources[place].1 = forms,
            (None, true) => {}
            (None, false) => sources.push((origin.to_owned(), forms)),
        }
    }

    /// Hides a value that a browser tool fills into a page. Call it before the page gets the value. After 64 values,
    /// the oldest one is forgotten.
    pub fn add_vault_value(&self, value: &str) {
        let mut all = self.write();
        // A field of a page has no line breaks.
        for form in [value.to_owned(), value.replace(['\r', '\n'], "")] {
            if !form.is_empty() {
                all.vault.retain(|known| *known != form);
                all.vault.push(form);
            }
        }
        let extra = all.vault.len().saturating_sub(MAX_VAULT_VALUES);
        all.vault.drain(..extra);
    }

    pub fn clear_vault_values(&self) {
        self.write().vault.clear();
    }

    /// Hides each known value in a text. Do this before a text is cut: a part of a key is not found any more.
    #[must_use]
    pub fn redact(&self, text: &str) -> String {
        self.hide(text, true)
    }

    /// Hides only the values from [`Self::publish`], as Hermes does for each result of a tool.
    #[must_use]
    pub fn redact_sources(&self, text: &str) -> String {
        self.hide(text, false)
    }

    fn hide(&self, text: &str, with_vault: bool) -> String {
        hide_all(text.to_owned(), &self.read().longest_first(with_vault))
    }

    /// Gives `work` each value and the text in its place, the longest one first.
    pub(crate) fn with_all<T>(&self, work: impl FnOnce(&[(&str, &'static str)]) -> T) -> T {
        work(&self.read().longest_first(true))
    }

    fn read(&self) -> RwLockReadGuard<'_, Values> {
        self.values.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> RwLockWriteGuard<'_, Values> {
        self.values.write().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A source also has settings such as `AWS_REGION=eu-central-1`. If they were hidden, paths and names in each later
/// result would be too.
fn is_worth_hiding(name: &str, value: &str, sureness: Sureness) -> bool {
    /// `AUTH_MODE=password` and `AUTH_PROVIDER=localhost` are settings about keys, not keys.
    static WORD_OR_HOST: LazyLock<Pattern> =
        LazyLock::new(|| whole(r"[A-Za-z][a-z]*|[a-z0-9-]+(?:\.[a-z0-9-]+)+", Flags::NONE));
    static SEARCH: LazyLock<Redactor> = LazyLock::new(|| Redactor::new(true));

    let value = value.trim_matches(is_space);
    let least = match sureness {
        Sureness::Setting => MIN_LENGTH,
        Sureness::Password => MIN_LENGTH_OF_PASSWORD,
    };
    if value.chars().count() < least {
        return false;
    }
    let always = Options {
        always: true,
        ..Options::default()
    };
    if value.contains('\n') || SEARCH.redact(value, always) != value {
        return true;
    }
    // A search that failed hides the value.
    if keys::has_password_word(name).unwrap_or(true) || keys::is_known_variable(name) {
        return true;
    }
    keys::has_key_word(name).unwrap_or(true) && !WORD_OR_HOST.is_match(value).unwrap_or(false)
}

/// The forms in which an output can have a value.
fn add_forms(value: &str, forms: &mut Vec<String>) {
    let ascii = Json::from(value);
    let ascii = ascii.as_str();
    let unicode = Value::from(value).to_string();
    let in_quotes = |text: &str| text[1..text.len() - 1].to_owned();
    forms.extend([
        value.to_owned(),
        value.trim_matches(is_space).to_owned(),
        in_quotes(ascii),
        in_quotes(&unicode),
    ]);
    if value.contains(['\n', '\r']) {
        let joined = value.replace(['\r', '\n'], "");
        if joined.chars().count() >= MIN_LENGTH * 2 {
            forms.push(joined);
        }
    }
    for text in pem_texts(value) {
        let lines = text
            .split(ends_line)
            .map(|line| line.trim_matches(is_space));
        forms.extend(lines.filter(|line| is_pem_line(line)).map(str::to_owned));
    }
}

/// Each text with a PEM key: the value itself, and the ones inside if it is JSON, such as the file of a service account.
fn pem_texts(value: &str) -> Vec<String> {
    let mut texts = Vec::new();
    if !value.contains(PEM_START) {
        return texts;
    }
    texts.push(value.to_owned());
    if !value.contains("\\n") {
        return texts;
    }
    // Python reads more JSON than `serde_json`, such as `NaN` and half of a sign.
    let inner = Json::parse(value);
    let mut open = vec![inner.unwrap_or_else(|_| Json::from(&*value.replace("\\n", "\n")))];
    while let Some(item) = open.pop() {
        if let Some(fields) = item.to_object() {
            open.extend(fields.iter().map(|(_, value)| value.clone()));
        } else if let Some(items) = item.to_items() {
            open.extend(items);
        } else if let Some(text) = item.to_text() {
            let text = text.to_string_lossy();
            if !text.contains(PEM_START) {
                continue;
            }
            texts.push(text.clone().into_owned());
            if text.contains("\\n") {
                texts.push(text.replace("\\r\\n", "\n").replace("\\n", "\n"));
            }
        }
    }
    texts
}

fn is_pem_line(line: &str) -> bool {
    line.len() >= 16
        && line
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"+/=".contains(&byte))
}

/// Each form one time.
fn longest_first(forms: &mut Vec<String>) {
    let mut known = HashSet::new();
    forms.retain(|form| known.insert(form.clone()));
    forms.sort_by_key(|form| std::cmp::Reverse(form.chars().count()));
}
