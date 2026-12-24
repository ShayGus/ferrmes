//! The files with variables (`.env`). It is `hermes_cli.dotenv_parser`, which uses `python-dotenv`.
//!
//! The parser is our own: `dotenvy` stops at the first line that it does not understand, and it puts the values of
//! variables in while it reads. Hermes keeps the rest of the file, and it does the second step later.

use std::{collections::BTreeSet, sync::LazyLock};

use regex::{Captures, Regex};
use serde_json::{Map, Value, json};

use super::log_warning;
use crate::{
    helpers::folders::failed,
    python::{is_space, pattern},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{AnyPath, Bytes, Set, Tuple},
    },
    step::Step,
};

macro_rules! dotenv {
    ($name:literal) => {
        concat!("hermes_cli.dotenv_parser:", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    plain!(dotenv!("decode_dotenv_bytes"), &[], |call, raw: Bytes| {
        decode(&raw.0, call.get("decode_utf16")?, call.get("strip_nul")?)
    }),
    flow!(
        dotenv!("parse_dotenv_text"),
        |call, text: String| async move {
            Ok::<_, HermesError>(sent(
                assignments(&Live::name(call, "os:environ"), &text).await?,
            ))
        }
    )
    .alone(),
    flow!(
        dotenv!("parse_dotenv_file"),
        |call, path: AnyPath, decode_utf16: bool, strip_nul: bool| {
            async move {
                let raw = std::fs::read(&path.0).map_err(|error| failed(&error, &path.0))?;
                let text = decode(&raw, decode_utf16, strip_nul);
                Ok::<_, HermesError>(sent(
                    assignments(&Live::name(call, "os:environ"), &text).await?,
                ))
            }
        }
    )
    .alone(),
    flow!(
        dotenv!("resolve_dotenv_assignments"),
        |call,
         assignments: Vec<Tuple<(String, Option<String>)>>,
         lookup_env: Value,
         r#override: bool| async move {
            let given = assignments
                .into_iter()
                .map(|row| row.items)
                .collect::<Vec<_>>();
            let live = Live::optional(call, "live_env");
            let Some(live) = live else {
                return Ok(resolve(&given, &table(&lookup_env), r#override));
            };
            let names = Live::optional(call, "live_names");
            let mut known = table(&live.field("").await?);
            let all = resolve_live(&given, &table(&lookup_env), &mut known, names.as_ref()).await?;
            live.call::<Value>("update", [&known]).await?;
            Ok::<_, HermesError>(all)
        }
    ),
    flow!(
        dotenv!("load_dotenv_dict"),
        |call, path: AnyPath, lookup_env: Value, r#override: bool| async move {
            let Ok(raw) = std::fs::read(&path.0) else {
                return Ok(Map::new());
            };
            let given =
                assignments(&Live::name(call, "os:environ"), &decode(&raw, true, true)).await?;
            let mut all = resolve(&given, &table(&lookup_env), r#override);
            all.retain(|_, value| !value.is_null());
            Ok::<_, HermesError>(all)
        }
    )
    .alone(),
    plain!(dotenv!("outside_env_reads"), &[], |call,
                                               assignments: Vec<
        Tuple<(String, Option<String>)>,
    >| {
        let mut outside: Vec<(String, BTreeSet<String>)> = Vec::new();
        for (name, value) in assignments.into_iter().map(|row| row.items) {
            let Some(value) = value else { continue };
            let mut reads = BTreeSet::new();
            for found in VARIABLE.captures_iter(&value) {
                let read = &found[1];
                match outside.iter().find(|(known, _)| known == read) {
                    Some((_, known)) => reads.extend(known.iter().cloned()),
                    None => drop(reads.insert(read.to_owned())),
                }
            }
            outside.retain(|(known, _)| *known != name);
            outside.push((name, reads));
        }
        let rows = outside.into_iter().map(|(name, reads)| {
            let reads = Set {
                items: reads.into_iter().collect::<Vec<_>>(),
                is_frozen: false,
            };
            (name, json!(reads))
        });
        rows.collect::<Map<_, _>>()
    }),
    plain!(dotenv!("dotenv_multiline"), &[], |call, raw: Bytes| {
        bindings(&latin(&raw.0)).iter().any(Binding::has_lines)
    }),
    plain!(dotenv!("dotenv_assigned"), &[], |call, raw: Bytes| {
        bindings(&latin(&raw.0))
            .into_iter()
            .filter(|it| !it.is_error)
            .filter_map(|it| it.key)
            .collect::<Vec<_>>()
    }),
    plain!(
        dotenv!("dotenv_has_quoted_name"),
        &[],
        |call, raw: Bytes, key: String| {
            let all = bindings(&latin(&raw.0));
            all.iter()
                .any(|it| it.key.as_ref() == Some(&key) && !it.is_error && it.is_quoted())
        }
    ),
];

/// A name and its text. `None` is a line with a name only.
pub(crate) type Assignment = (String, Option<String>);

fn sent(rows: Vec<Assignment>) -> Vec<Tuple<Assignment>> {
    rows.into_iter().map(|items| Tuple { items }).collect()
}

/// Each byte is one letter.
fn latin(raw: &[u8]) -> String {
    let text: String = raw.iter().copied().map(char::from).collect();
    text.strip_prefix("\u{ef}\u{bb}\u{bf}")
        .map(str::to_owned)
        .unwrap_or(text)
}

pub(crate) fn decode(raw: &[u8], with_utf16: bool, without_nul: bool) -> String {
    let wide = with_utf16 && (raw.starts_with(b"\xff\xfe") || raw.starts_with(b"\xfe\xff"));
    let mut text = if wide {
        wide_text(raw).unwrap_or_else(|| raw.iter().copied().map(char::from).collect())
    } else {
        let raw = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw);
        std::str::from_utf8(raw).map_or_else(
            |_| raw.iter().copied().map(char::from).collect(),
            str::to_owned,
        )
    };
    if without_nul {
        text.retain(|letter| letter != '\0');
    }
    text
}

fn wide_text(raw: &[u8]) -> Option<String> {
    let (mark, content) = raw.split_first_chunk::<2>()?;
    let (pairs, rest) = content.as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    let to_unit = if mark == b"\xff\xfe" {
        u16::from_le_bytes
    } else {
        u16::from_be_bytes
    };
    let units = pairs.iter().map(|pair| to_unit(*pair));
    let text: Result<String, _> = char::decode_utf16(units).collect();
    // The file is open as a text there, and a text file has one kind of line end.
    text.ok()
        .map(|text| text.replace("\r\n", "\n").replace('\r', "\n"))
}

/// One line of the file, or more when a value goes on in the next one.
#[derive(Default)]
pub(crate) struct Binding {
    pub(crate) key: Option<String>,
    pub(crate) value: Option<String>,
    pub(crate) original: String,
    pub(crate) line: usize,
    pub(crate) is_error: bool,
}

impl Binding {
    /// Whether the name is in quotes.
    pub(crate) fn is_quoted(&self) -> bool {
        let text = self.original.trim_matches(is_space);
        let text = text.strip_prefix("export").unwrap_or(text);
        text.trim_start_matches(is_space).starts_with('\'')
    }

    /// Whether the value goes on in the next line.
    pub(crate) fn has_lines(&self) -> bool {
        self.key.is_some() && !self.is_error && self.original.trim_matches(is_space).contains('\n')
    }
}

/// All names with their texts. A line that nobody can read gives a warning.
pub(crate) async fn assignments(near: &Live<'_>, text: &str) -> Step<Vec<Assignment>> {
    let mut rows = Vec::new();
    for binding in bindings(text) {
        if binding.is_error {
            let text = "python-dotenv could not parse statement starting at line %s";
            log_warning(near, "dotenv.main", (text, binding.line)).await?;
        }
        if let Some(key) = binding.key {
            rows.push((key, binding.value));
        }
    }
    Ok(rows)
}

pub(crate) fn bindings(text: &str) -> Vec<Binding> {
    let mut reader = Reader {
        rest: text.strip_prefix('\u{feff}').unwrap_or(text),
        line: 1,
    };
    let mut all = Vec::new();
    while !reader.rest.is_empty() {
        all.push(reader.binding());
    }
    all
}

struct Reader<'a> {
    rest: &'a str,
    line: usize,
}

/// The text does not go on as it must.
struct Wrong;

static KEY: LazyLock<Regex> = LazyLock::new(|| pattern(r"^'([^']+)'"));
static PLAIN_KEY: LazyLock<Regex> = LazyLock::new(|| pattern(r"^([^=#\s]+)"));
static EXPORT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:export[^\S\r\n]+)?"));
static SINGLE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?s)'((?:\\.|[^'\\])*)'"));
static DOUBLE: LazyLock<Regex> = LazyLock::new(|| pattern(r#"^(?s)"((?:\\.|[^"\\])*)""#));
static NOTE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:[^\S\r\n]*#[^\r\n]*)?"));
static END: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[^\S\r\n]*(?:\r\n|\n|\r|$)"));
static REST: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[^\r\n]*(?:\r|\n|\r\n)?"));
static NOTE_IN_VALUE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\s+#.*"));
static DOUBLE_SIGNS: LazyLock<Regex> = LazyLock::new(|| pattern(r#"\\([\\'"abfnrtv])"#));
static SINGLE_SIGNS: LazyLock<Regex> = LazyLock::new(|| pattern(r"\\([\\'])"));
static VARIABLE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$\{([^}:]*)(?::-([^}]*))?\}"));

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> &'a str {
        let (taken, rest) = self.rest.split_at(length);
        self.rest = rest;
        self.line += taken.replace("\r\n", "\n").matches(['\n', '\r']).count();
        taken
    }

    fn read(&mut self, pattern: &Regex) -> Result<&'a str, Wrong> {
        let found = pattern.captures(self.rest).ok_or(Wrong)?;
        let inner = found.get(1).map_or("", |it| it.as_str());
        let length = found.get(0).map_or(0, |it| it.len());
        let start = self.rest;
        self.take(length);
        let at = inner.as_ptr() as usize - start.as_ptr() as usize;
        Ok(if inner.is_empty() {
            ""
        } else {
            &start[at..at + inner.len()]
        })
    }

    fn skip_space(&mut self, with_lines: bool) -> usize {
        let is_line = |letter: char| letter == '\r' || letter == '\n';
        let end = self
            .rest
            .find(|letter: char| !is_space(letter) || !with_lines && is_line(letter));
        let length = end.unwrap_or(self.rest.len());
        self.take(length);
        length
    }

    fn binding(&mut self) -> Binding {
        let (start, line) = (self.rest, self.line);
        let found = self.parts();
        let is_error = found.is_err();
        if is_error {
            // It fits each text.
            self.read(&REST).ok();
        }
        let (key, value) = found.unwrap_or_default();
        let original = start[..start.len() - self.rest.len()].to_owned();
        Binding {
            key,
            value,
            original,
            line,
            is_error,
        }
    }

    fn parts(&mut self) -> Result<(Option<String>, Option<String>), Wrong> {
        self.skip_space(true);
        if self.rest.is_empty() {
            return Ok((None, None));
        }
        self.read(&EXPORT)?;
        let key = match self.rest.chars().next() {
            Some('#') => None,
            Some('\'') => Some(self.read(&KEY)?.to_owned()),
            _ => Some(self.read(&PLAIN_KEY)?.to_owned()),
        };
        self.skip_space(false);
        let value = if self.rest.starts_with('=') {
            self.take(1);
            let has_space = self.skip_space(false) > 0;
            Some(if has_space && self.rest.starts_with('#') {
                String::new()
            } else {
                self.value()?
            })
        } else {
            None
        };
        self.read(&NOTE)?;
        self.read(&END)?;
        Ok((key, value))
    }

    fn value(&mut self) -> Result<String, Wrong> {
        let read = |found: &Captures<'_>| {
            match &found[1] {
                "a" => "\u{7}",
                "b" => "\u{8}",
                "f" => "\u{c}",
                "n" => "\n",
                "r" => "\r",
                "t" => "\t",
                "v" => "\u{b}",
                "\\" => "\\",
                "'" => "'",
                _ => "\"",
            }
            .to_owned()
        };
        Ok(match self.rest.chars().next() {
            Some('\'') => SINGLE_SIGNS
                .replace_all(self.read(&SINGLE)?, read)
                .into_owned(),
            Some('"') => DOUBLE_SIGNS
                .replace_all(self.read(&DOUBLE)?, read)
                .into_owned(),
            None | Some('\n' | '\r') => String::new(),
            Some(_) => {
                let end = self.rest.find(['\r', '\n']).unwrap_or(self.rest.len());
                let text = self.take(end);
                NOTE_IN_VALUE
                    .replace_all(text, "")
                    .trim_end_matches(is_space)
                    .to_owned()
            }
        })
    }
}

/// The names and the texts of a dictionary. A value that is no text does not count.
pub(crate) fn table(value: &Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

#[derive(Default)]
struct Resolved {
    all: Map<String, Value>,
    values: Map<String, Value>,
    live: Map<String, Value>,
    live_values: Map<String, Value>,
}

impl Resolved {
    fn add(
        &mut self,
        name: &str,
        value: Option<&str>,
        known: &Map<String, Value>,
        wins: bool,
        is_live: bool,
    ) {
        let Some(value) = value else {
            self.all.entry(name).or_insert(Value::Null);
            return;
        };
        let live = expand(value, &[&self.live_values, &self.live]);
        self.live_values
            .insert(name.to_owned(), live.clone().into());
        let text = if is_live {
            live
        } else if wins {
            expand(value, &[&self.values, known])
        } else {
            expand(value, &[known, &self.values])
        };
        self.all.insert(name.to_owned(), text.clone().into());
        self.values.insert(name.to_owned(), text.into());
    }
}

/// Puts the variables into the texts. With `wins`, a name of the file counts more than one of `known`.
pub(crate) fn resolve(
    given: &[Assignment],
    known: &Map<String, Value>,
    wins: bool,
) -> Map<String, Value> {
    let mut state = Resolved::default();
    for (name, value) in given {
        state.add(name, value.as_deref(), known, wins, false);
    }
    state.all
}

/// The same with the variables of the running program beside those of the file. A name in `live_names` gets its value
/// from them.
pub(crate) async fn resolve_live(
    given: &[Assignment],
    known: &Map<String, Value>,
    live: &mut Map<String, Value>,
    live_names: Option<&Live<'_>>,
) -> Step<Map<String, Value>> {
    let mut state = Resolved {
        live: live.clone(),
        ..Resolved::default()
    };
    for (name, value) in given {
        let is_live = match (live_names, value) {
            (Some(names), Some(_)) => names.call("", [name]).await?,
            _ => false,
        };
        state.add(name, value.as_deref(), known, true, is_live);
    }
    live.extend(state.live_values);
    Ok(state.all)
}

fn expand(text: &str, tables: &[&Map<String, Value>]) -> String {
    let read = |found: &Captures<'_>| {
        let known = tables.iter().find_map(|table| table.get(&found[1]));
        match known {
            Some(known) => known.as_str().unwrap_or_default().to_owned(),
            None => found
                .get(2)
                .map_or_else(String::new, |it| it.as_str().to_owned()),
        }
    };
    VARIABLE.replace_all(text, read).into_owned()
}
