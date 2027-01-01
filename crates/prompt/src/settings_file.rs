//! Changes settings in `config.yaml` for a command of the person. The rules are from Hermes (MIT, see
//! `test-kit/HERMES-LICENSE`): `utils/files.py::atomic_roundtrip_yaml_patch`, `hermes_cli/config.py::save_config` and the
//! emitter of `ruamel.yaml`.
//!
//! Hermes reads the file and writes all of it again. This code changes only the lines of the setting, so the other lines
//! keep the layout that the person gave them.

use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{
        self,
        ErrorKind::{CrossesDevices, ResourceBusy},
        Write,
    },
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

use ferrmes_yaml::{
    Yaml, YamlError,
    granit_parser::{Event, Parser, ScalarStyle, ScanError, StructureStyle},
    safe_load,
};
use thiserror::Error;

use crate::personality::is_yaml_truthy;

/// One new value.
#[derive(Clone, Debug)]
pub enum Setting<'a> {
    Text(TextSetting<'a>),
    /// All values of a list at the root.
    List {
        key: &'a str,
        values: Vec<String>,
    },
    /// A number at the root that stays as it is if the file has one.
    Default {
        key: &'a str,
        value: u32,
    },
    /// One value at any depth. The sections above it come into being if they are missing.
    At {
        path: Vec<&'a str>,
        value: Leaf<'a>,
    },
    /// One value of an entry in a list at the root. Nothing happens if the list does not have the entry.
    InItem {
        list: &'a str,
        place: usize,
        key: &'a str,
        value: Part<'a>,
    },
}

/// A value inside an entry of a list.
#[derive(Clone, Copy, Debug)]
pub enum Part<'a> {
    Leaf(Leaf<'a>),
    /// A map with these names, each with an empty map.
    Names(&'a [String]),
}

impl Part<'_> {
    fn value(self) -> Yaml {
        match self {
            Self::Leaf(leaf) => leaf.value(),
            Self::Names(names) => {
                let mut map = Vec::new();
                for name in names {
                    set(&mut map, name, Yaml::Map(Vec::new()));
                }
                Yaml::Map(map)
            }
        }
    }
}

/// A value that has no parts.
#[derive(Clone, Copy, Debug)]
pub enum Leaf<'a> {
    Text(&'a str),
    Switch(bool),
    Nothing,
    /// The name goes away with its value.
    Absent,
}

impl Leaf<'_> {
    fn value(self) -> Yaml {
        match self {
            Self::Text(text) => Yaml::Text(text.to_owned()),
            Self::Switch(is_on) => Yaml::Bool(is_on),
            Self::Nothing | Self::Absent => Yaml::Null,
        }
    }

    fn written(self, quote: Option<char>, is_flow: bool) -> String {
        match self {
            Self::Text(text) => written(text, quote, is_flow),
            Self::Switch(is_on) => is_on.to_string(),
            Self::Nothing | Self::Absent => "null".to_owned(),
        }
    }
}

/// A text in a section. As in Hermes, a key `section.key` at the root goes before the section.
#[derive(Clone, Copy, Debug)]
pub struct TextSetting<'a> {
    pub section: &'a str,
    pub key: &'a str,
    pub value: &'a str,
    /// Without it, the old quotes stay, and a new value has them only if it needs them.
    pub quote: Option<char>,
}

/// Why `config.yaml` stays as it was.
#[derive(Debug, Error)]
pub enum SettingsFileError {
    #[error("failed to read or write config at {path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("invalid YAML in {path}: {reason}")]
    InvalidYaml { path: PathBuf, reason: String },
    #[error("{0}")]
    Refused(String),
}

/// Changes the settings that `change` names after it saw the present ones. All other settings and the comments stay.
///
/// `keeps_mode` leaves the permissions of the file as they are. Without it, only the owner can read the file afterward.
/// A program that also changes the file can hold its lock. Then this function waits up to 15 seconds.
///
/// # Errors
///
/// Returns [`SettingsFileError`] if the file or its folder refuses the change, if its text is not YAML, if `change`
/// refuses, or if the change would damage another setting. Then the file stays as it was.
pub fn change_settings<'a>(
    config_path: &Path,
    keeps_mode: bool,
    change: impl FnOnce(&Yaml) -> Result<Vec<Setting<'a>>, String>,
) -> Result<(), SettingsFileError> {
    let io = |source| SettingsFileError::Io {
        path: config_path.to_path_buf(),
        source,
    };
    let invalid = |error: EditError| SettingsFileError::InvalidYaml {
        path: config_path.to_path_buf(),
        reason: error.to_string(),
    };
    if let Some(folder) = config_path.parent() {
        fs::create_dir_all(folder).map_err(io)?;
    }
    // A link stays a link, and all homes that share the file have one lock.
    let file = if config_path.is_symlink() {
        fs::canonicalize(config_path).map_err(io)?
    } else {
        config_path.to_path_buf()
    };
    let _lock = lock(&file).map_err(io)?;
    let old = match fs::read_to_string(&file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        text => text.map_err(io)?,
    };
    let present = safe_load(&old).map_err(|error| invalid(error.into()))?;
    let mut text = None;
    for setting in &change(&present).map_err(SettingsFileError::Refused)? {
        let edited = with_setting(text.as_deref().unwrap_or(&old), setting);
        text = edited.map_err(invalid)?.or(text);
    }
    if let Some(text) = text {
        replace(&file, &text).map_err(io)?;
    }
    #[cfg(unix)]
    if !keeps_mode {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).ok();
    }
    Ok(())
}

#[derive(Debug, Error)]
enum EditError {
    #[error(transparent)]
    Yaml(#[from] YamlError),
    #[error(transparent)]
    Places(#[from] ScanError),
    #[error("the settings have no names")]
    NoNames,
    #[error("the rewritten YAML reads back as different values")]
    Unsafe,
}

/// The text with this setting, or nothing if it has it already.
fn with_setting(text: &str, setting: &Setting<'_>) -> Result<Option<String>, EditError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let Some(wanted) = values_with(safe_load(&text)?, setting)? else {
        return Ok(None);
    };
    let edited = edit(&text, setting)?;
    // The file can be the only copy of the settings, and a text can have a shape that `edit` does not know. The text of
    // two values is also equal for `.nan`.
    if safe_load(&edited).is_ok_and(|read| read.to_text() == wanted.to_text()) {
        Ok(Some(edited))
    } else {
        Err(EditError::Unsafe)
    }
}

fn values_with(settings: Yaml, setting: &Setting<'_>) -> Result<Option<Yaml>, EditError> {
    let mut settings = match settings {
        Yaml::Map(entries) => entries,
        settings if is_yaml_truthy(&settings) => return Err(EditError::NoNames),
        _ => Vec::new(),
    };
    let is_new = match *setting {
        Setting::Text(TextSetting {
            section,
            key,
            value,
            ..
        }) => {
            let value = Yaml::Text(value.to_owned());
            if let Some(old) = value_of(&mut settings, &format!("{section}.{key}")) {
                put(old, value)
            } else if let Some(Yaml::Map(entries)) = value_of(&mut settings, section) {
                set(entries, key, value)
            } else {
                let new = Yaml::Map(vec![(Yaml::Text(key.to_owned()), value)]);
                set(&mut settings, section, new)
            }
        }
        Setting::List { key, ref values } => {
            let values = values.iter().cloned().map(Yaml::Text).collect();
            set(&mut settings, key, Yaml::List(values))
        }
        Setting::Default { key, .. } if value_of(&mut settings, key).is_some() => false,
        Setting::Default { key, value } => {
            set(&mut settings, key, Yaml::Integer(value.to_string()))
        }
        Setting::At {
            ref path,
            value: Leaf::Absent,
        } => remove_at(&mut settings, path),
        Setting::At { ref path, value } => set_at(&mut settings, path, value.value()),
        Setting::InItem {
            list,
            place,
            key,
            value,
        } => match value_of(&mut settings, list) {
            Some(Yaml::List(items)) => match items.get_mut(place) {
                Some(Yaml::Map(entry)) => set(entry, key, value.value()),
                _ => false,
            },
            _ => false,
        },
    };
    Ok(is_new.then_some(Yaml::Map(settings)))
}

fn value_of<'a>(entries: &'a mut [(Yaml, Yaml)], name: &str) -> Option<&'a mut Yaml> {
    let is_name = |key: &Yaml| matches!(key, Yaml::Text(key) if key == name);
    let entry = entries.iter_mut().find(|(key, _)| is_name(key));
    entry.map(|(_, value)| value)
}

/// Whether the value is another one now.
fn set(entries: &mut Vec<(Yaml, Yaml)>, name: &str, value: Yaml) -> bool {
    if let Some(old) = value_of(entries, name) {
        return put(old, value);
    }
    entries.push((Yaml::Text(name.to_owned()), value));
    true
}

fn set_at(entries: &mut Vec<(Yaml, Yaml)>, path: &[&str], value: Yaml) -> bool {
    let Some((name, below)) = path.split_first() else {
        return false;
    };
    if below.is_empty() {
        return set(entries, name, value);
    }
    if let Some(Yaml::Map(inner)) = value_of(entries, name) {
        return set_at(inner, below, value);
    }
    let mut inner = Vec::new();
    set_at(&mut inner, below, value);
    set(entries, name, Yaml::Map(inner))
}

/// Whether the name was there.
fn remove_at(entries: &mut Vec<(Yaml, Yaml)>, path: &[&str]) -> bool {
    match path {
        [] => false,
        [name] => {
            let count = entries.len();
            entries.retain(|(key, _)| !matches!(key, Yaml::Text(key) if key == name));
            entries.len() < count
        }
        [name, below @ ..] => match value_of(entries, name) {
            Some(Yaml::Map(inner)) => remove_at(inner, below),
            _ => false,
        },
    }
}

fn put(old: &mut Yaml, new: Yaml) -> bool {
    let is_new = *old != new;
    *old = new;
    is_new
}

fn edit(text: &str, setting: &Setting<'_>) -> Result<String, EditError> {
    let mut edited = match read(text)? {
        None if text.is_empty() || text.ends_with('\n') => text.to_owned() + &whole(setting),
        None => format!("{text}\n{}", whole(setting)),
        Some(root) if root.entries.is_empty() => whole(setting),
        Some(root) => {
            // From the last one, so that the places of the others stay right.
            let edits = edits(text, &root, setting).into_iter().rev();
            edits.fold(text.to_owned(), |text, edit| edit.apply(&text))
        }
    };
    if !edited.ends_with('\n') {
        edited.push('\n');
    }
    Ok(edited)
}

/// The setting as the only one of a file.
fn whole(setting: &Setting<'_>) -> String {
    match *setting {
        Setting::Text(TextSetting {
            section,
            key,
            value,
            quote,
        }) => format!("{section}:\n  {key}: {}", written(value, quote, false)),
        Setting::List { key, ref values } => format!("{key}:{}", lines(values, 2)),
        Setting::Default { key, value } => format!("{key}: {value}"),
        Setting::At { ref path, value } => below(path, value, 0),
        // A file without the entry stays as it is.
        Setting::InItem { .. } => String::new(),
    }
}

/// The value with the names that lead to it, each on its own line.
fn below(path: &[&str], value: Leaf<'_>, indent: usize) -> String {
    let mut lines = String::new();
    for (depth, name) in path.iter().enumerate() {
        if depth > 0 {
            lines += "\n";
            lines += &" ".repeat(indent + 2 * depth);
        }
        lines += name;
        lines.push(':');
    }
    format!("{lines} {}", value.written(None, false))
}

/// The same in braces: `a: {b: value}`.
fn in_braces(path: &[&str], value: Leaf<'_>) -> String {
    let start = path.join(": {");
    let ends = "}".repeat(path.len().saturating_sub(1));
    format!("{start}: {}{ends}", value.written(None, true))
}

/// Without the entry at this path. In a map without braces its lines go away.
fn removal(text: &str, root: &Node, path: &[&str]) -> Option<Edit> {
    let (name, above) = path.split_last()?;
    let (mut map, mut braces) = (root, root.braces());
    for name in above {
        map = &map.entry(name)?.value;
        braces = braces.max(map.braces());
    }
    let place = map.entries.iter().position(|entry| entry.name == *name)?;
    let entry = &map.entries[place];
    let (from, to) = if !map.is_flow {
        let line = text[..entry.colon].rfind('\n').unwrap_or_default();
        (line, entry.value.last_line.max(line_end(text, entry.colon)))
    } else if let Some(before) = place.checked_sub(1) {
        (map.entries[before].value.end, entry.value.end)
    } else {
        let end = entry.value.end;
        let comma = text[end..map.end].find(',').map_or(end, |at| end + at + 1);
        (map.start + 1, comma)
    };
    Some(Edit {
        from,
        to,
        new: String::new(),
        braces,
    })
}

fn leaf_edit(text: &str, root: &Node, path: &[&str], value: Leaf<'_>) -> Option<Edit> {
    let (mut map, mut outer) = (root, root);
    for (depth, name) in path.iter().enumerate() {
        let missing = &path[depth..];
        let Some(entry) = map.entry(name) else {
            let new = if map.is_flow {
                in_braces(missing, value)
            } else {
                below(missing, value, column(text, map.start))
            };
            return Some(map.add(text, &new, outer));
        };
        let rest = &missing[1..];
        if rest.is_empty() {
            let new = value.written(entry.value.quote, map.is_flow);
            return Some(entry.replace(&new, outer));
        }
        if entry.value.entries.is_empty() {
            if map.is_flow {
                let new = format!("{{{}}}", in_braces(rest, value));
                return Some(entry.replace(&new, outer));
            }
            let indent = column(text, map.start) + 2;
            let lines = format!("\n{}{}", " ".repeat(indent), below(rest, value, indent));
            return Some(entry.fill(text, &lines));
        }
        map = &entry.value;
        if map.is_flow && !outer.is_flow {
            outer = map;
        }
    }
    None
}

fn edits(text: &str, root: &Node, setting: &Setting<'_>) -> Vec<Edit> {
    match setting {
        Setting::Text(setting) => vec![text_edit(text, root, setting)],
        Setting::List { key, values } => list_edits(text, root, key, values),
        Setting::Default { .. } => vec![root.add(text, &whole(setting), root)],
        Setting::At {
            path,
            value: Leaf::Absent,
        } => removal(text, root, path).into_iter().collect(),
        Setting::At { path, value } => leaf_edit(text, root, path, *value).into_iter().collect(),
        Setting::InItem {
            list,
            place,
            key,
            value,
        } => {
            let edit = item_edit(text, root, (list, *place, key), *value);
            edit.into_iter().collect()
        }
    }
}

/// The edit for the value of `key` in the entry at a place of a list.
fn item_edit(
    text: &str,
    root: &Node,
    (list, place, key): (&str, usize, &str),
    value: Part<'_>,
) -> Option<Edit> {
    let list = &root.entry(list)?.value;
    let item = list.items.get(place)?;
    let outer = [root, list].into_iter().find(|node| node.is_flow);
    let outer = outer.unwrap_or(item);
    let old = item.entry(key);
    let new = match value {
        Part::Leaf(leaf) => leaf.written(old.and_then(|old| old.value.quote), item.is_flow),
        Part::Names(_) => {
            let Yaml::Map(names) = value.value() else {
                return None;
            };
            let names = names.iter();
            let names =
                names.map(|(name, _)| written(&name.to_text(), None, item.is_flow) + ": {}");
            let names: Vec<_> = names.collect();
            if item.is_flow || names.is_empty() {
                format!("{{{}}}", names.join(", "))
            } else {
                let next = format!("\n{}", " ".repeat(column(text, item.start) + 2));
                let lines = next.clone() + &names.join(&next);
                return Some(match old {
                    Some(old) => old.fill(text, &lines),
                    None => item.add(text, &format!("{key}:{lines}"), outer),
                });
            }
        }
    };
    Some(match old {
        Some(old) => old.replace(&new, outer),
        None => item.add(text, &format!("{key}: {new}"), outer),
    })
}

fn text_edit(text: &str, root: &Node, setting: &TextSetting<'_>) -> Edit {
    let TextSetting {
        section: name,
        key,
        value,
        quote,
    } = *setting;
    let new = |is_flow| format!("{key}: {}", written(value, quote, is_flow));
    let in_braces = format!("{{{}}}", new(true));
    let indent = " ".repeat(column(text, root.start) + 2);
    let line = format!("\n{indent}{}", new(false));
    if let Some(entry) = root.entry(&format!("{name}.{key}")) {
        return entry.set(value, quote, root);
    }
    let Some(entry) = root.entry(name) else {
        let new = if root.is_flow {
            format!(" {in_braces}")
        } else {
            line
        };
        return root.add(text, &format!("{name}:{new}"), root);
    };
    let section = &entry.value;
    let outer = if root.is_flow { root } else { section };
    if let Some(old) = section.entry(key) {
        old.set(value, quote, outer)
    } else if !section.entries.is_empty() {
        section.add(text, &new(section.is_flow), outer)
    } else if root.is_flow {
        entry.replace(&in_braces, outer)
    } else {
        entry.fill(text, &line)
    }
}

fn list_edits(text: &str, root: &Node, key: &str, values: &[String]) -> Vec<Edit> {
    let old: &[Node] = root.entry(key).map_or(&[], |entry| &entry.value.items);
    let quote = |place: usize| old.get(place).and_then(|item| item.quote);
    let in_brackets = || {
        let values = values.iter().enumerate();
        let values = values.map(|(place, value)| written(value, quote(place), true));
        format!("[{}]", values.collect::<Vec<_>>().join(", "))
    };
    let below = lines(values, column(text, root.start) + 2);
    let Some(entry) = root.entry(key) else {
        let new = if root.is_flow {
            format!(" {}", in_brackets())
        } else {
            below
        };
        return vec![root.add(text, &format!("{key}:{new}"), root)];
    };
    let list = &entry.value;
    if root.is_flow || (list.is_flow && !list.items.is_empty()) {
        let outer = if root.is_flow { root } else { list };
        return vec![entry.replace(&in_brackets(), outer)];
    }
    // The text of an item in the form `|` has no known start.
    if list.items.is_empty() || list.items.iter().any(|item| item.start == 0) {
        return vec![entry.fill(text, &below)];
    }
    let pairs = list.items.iter().zip(values);
    let new = pairs.filter(|(item, value)| item.text != **value);
    let mut edits: Vec<_> = new
        .map(|(item, value)| Edit {
            from: item.start,
            to: item.end,
            new: written(value, item.quote, false),
            braces: 0,
        })
        .collect();
    let kept = values.len().min(list.items.len());
    // For a list at the margin, the parser gives the place of the first value as its start.
    let first = list.items.first().map_or(list.start, |item| item.start);
    let dash = text[..first].rfind('-').unwrap_or(list.start);
    let end_of_kept = kept
        .checked_sub(1)
        .map_or(entry.colon, |last| list.items[last].last_line);
    edits.push(Edit {
        from: end_of_kept,
        to: list.last_line,
        new: lines(&values[kept..], column(text, dash)),
        braces: 0,
    });
    edits
}

/// A line for each value.
fn lines(values: &[String], indent: usize) -> String {
    let indent = " ".repeat(indent);
    let lines = values
        .iter()
        .map(|value| format!("\n{indent}- {}", written(value, None, false)));
    lines.collect()
}

/// The part of the text that gets other words.
struct Edit {
    from: usize,
    to: usize,
    new: String,
    /// The end of the braces around it, or zero. A comment can stand only after them.
    braces: usize,
}

impl Edit {
    fn apply(self, text: &str) -> String {
        let end = self.to.max(self.braces);
        let mut edited = [&text[..self.from], &self.new, &text[self.to..end]].concat();
        edited += &rest_of_line(text, end, column(&edited, edited.len()));
        edited + &text[line_end(text, end)..]
    }
}

/// A value and its places in the text.
#[derive(Default)]
struct Node {
    start: usize,
    end: usize,
    /// The end of the line after which the next entry can stand.
    last_line: usize,
    /// Whether it is a map in braces or a list in brackets.
    is_flow: bool,
    text: String,
    quote: Option<char>,
    entries: Vec<Entry>,
    /// The values of a list.
    items: Vec<Node>,
}

struct Entry {
    name: String,
    /// The place after the colon.
    colon: usize,
    value: Node,
}

impl Node {
    fn entry(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.name == name)
    }

    fn braces(&self) -> usize {
        if self.is_flow { self.end } else { 0 }
    }

    /// A new entry after the last one. `outer` is the map with the outer braces.
    fn add(&self, text: &str, entry: &str, outer: &Self) -> Edit {
        let last = self.entries.last().map_or(self.end, |last| last.value.end);
        let (place, new) = if self.is_flow {
            (last, format!(", {entry}"))
        } else {
            let indent = " ".repeat(column(text, self.start));
            (self.last_line, format!("\n{indent}{entry}"))
        };
        Edit {
            from: place,
            to: place,
            new,
            braces: outer.braces(),
        }
    }
}

impl Entry {
    /// `ruamel.yaml` keeps the quotes of the old value.
    fn set(&self, value: &str, quote: Option<char>, map: &Node) -> Edit {
        let quote = quote.or(self.value.quote);
        self.replace(&written(value, quote, map.is_flow), map)
    }

    fn replace(&self, value: &str, outer: &Node) -> Edit {
        Edit {
            from: self.colon,
            to: self.value.end,
            new: format!(" {value}"),
            braces: outer.braces(),
        }
    }

    /// Puts a map or a list with these lines in the place of the value. The comment beside the key stays.
    fn fill(&self, text: &str, lines: &str) -> Edit {
        let is_below = self.value.start > line_end(text, self.colon);
        let rest = if is_below { self.colon } else { self.value.end };
        Edit {
            from: self.colon,
            to: line_end(text, self.value.end),
            new: rest_of_line(text, rest, column(text, self.colon)) + lines,
            braces: 0,
        }
    }
}

/// A map or a list whose end did not come yet.
struct Open {
    node: Node,
    is_map: bool,
    key: Option<Node>,
}

/// The root of the document, or nothing if it has no value.
fn read(text: &str) -> Result<Option<Node>, ScanError> {
    let mut open: Vec<Open> = Vec::new();
    for event in Parser::new_from_str(text) {
        let (event, span) = event?;
        let place = span.byte_range().unwrap_or_default();
        let (start, end) = (place.start, place.end);
        let node = match event {
            Event::MappingStart { ref style, .. } | Event::SequenceStart { ref style, .. } => {
                let is_flow = *style == StructureStyle::Flow;
                open.push(Open {
                    node: Node {
                        start,
                        end,
                        is_flow,
                        ..Node::default()
                    },
                    is_map: matches!(event, Event::MappingStart { .. }),
                    key: None,
                });
                continue;
            }
            Event::MappingEnd { .. } | Event::SequenceEnd { .. } => {
                let Some(closed) = open.pop() else { continue };
                let mut node = closed.node;
                if node.is_flow {
                    node.end = end;
                    node.last_line = line_end(text, end);
                }
                node
            }
            Event::Scalar { value, style, .. } => scalar(text, start, end, value.into(), style),
            Event::Alias { .. } => Node {
                start,
                end,
                last_line: line_end(text, end),
                ..Node::default()
            },
            _ => continue,
        };
        match open.last_mut() {
            Some(parent) => parent.take(text, node),
            None => return Ok(Some(node)),
        }
    }
    Ok(None)
}

fn scalar(text: &str, start: usize, end: usize, value: String, style: ScalarStyle) -> Node {
    let mut node = Node {
        start,
        end,
        last_line: line_end(text, end),
        text: value,
        ..Node::default()
    };
    match style {
        ScalarStyle::SingleQuoted { .. } => node.quote = Some('\''),
        ScalarStyle::DoubleQuoted { .. } => node.quote = Some('"'),
        ScalarStyle::Literal { .. } | ScalarStyle::Folded { .. } => {
            // The `|` before the text is a part of the value, and blank lines after it can be.
            node.start = 0;
            node.end = text[..end].trim_end().len();
            node.last_line = line_end(text, node.end);
            while node.last_line + 1 < text.len() {
                let next = line_end(text, node.last_line + 1);
                if !text[node.last_line..next].trim().is_empty() {
                    break;
                }
                node.last_line = next;
            }
        }
        _ => {}
    }
    node
}

impl Open {
    fn take(&mut self, text: &str, mut child: Node) {
        if self.is_map && self.key.is_none() {
            self.key = Some(child);
            return;
        }
        let key = self.key.take();
        let colon = key.as_ref().map(|key| {
            let rest = &text[key.end..];
            let after_blanks = rest.trim_start();
            let blanks = rest.len() - after_blanks.len();
            // In `{a}`, the key has no colon.
            let has_colon = after_blanks.starts_with(':');
            key.end + if has_colon { blanks + 1 } else { 0 }
        });
        if let Some(colon) = colon {
            // For the parser, an empty value stands before the colon.
            child.start = child.start.max(colon);
            child.end = child.end.max(colon);
            child.last_line = child.last_line.max(line_end(text, colon));
        }
        if !self.node.is_flow {
            self.node.end = child.end;
            self.node.last_line = child.last_line;
        }
        if let Some((key, colon)) = key.zip(colon) {
            self.node.entries.push(Entry {
                name: key.text,
                colon,
                value: child,
            });
        } else if !self.is_map {
            self.node.items.push(child);
        }
    }
}

/// The value as `ruamel.yaml` writes it (`choose_scalar_style`).
fn written(name: &str, quote: Option<char>, is_flow: bool) -> String {
    let is_special = name.contains(|ch: char| ch.is_control() || ch == '\u{feff}');
    let quote = quote.or_else(|| {
        let is_double = name.contains('\'') || is_special;
        needs_quotes(name, is_flow).then_some(if is_double { '"' } else { '\'' })
    });
    match quote {
        None => name.to_owned(),
        Some('\'') if !is_special => format!("'{}'", name.replace('\'', "''")),
        // The escapes of JSON are escapes of YAML too.
        Some(_) => serde_json::Value::from(name).to_string(),
    }
}

fn needs_quotes(name: &str, is_flow: bool) -> bool {
    let text = Yaml::Text(name.to_owned());
    let (plain, value) = if is_flow {
        (format!("[{name}]"), Yaml::List(vec![text]))
    } else {
        (name.to_owned(), text)
    };
    // `ruamel.yaml` puts quotes around such a start also where it needs none.
    name.starts_with("---")
        || name.starts_with("...")
        || name.contains(char::is_control)
        || !safe_load(&plain).is_ok_and(|read| read == value)
}

/// The rest of the line after `place`. The new text before it ends at the column `column_before`. A comment keeps its own
/// column if it can.
fn rest_of_line(text: &str, place: usize, column_before: usize) -> String {
    let end = line_end(text, place);
    let rest = &text[place..end];
    let comment = rest.trim_start_matches([' ', '\t']);
    if !comment.starts_with('#') {
        return rest.to_owned();
    }
    let blanks = column(text, end - comment.len()).saturating_sub(column_before);
    " ".repeat(blanks.max(1)) + comment
}

fn line_end(text: &str, place: usize) -> usize {
    text[place..]
        .find('\n')
        .map_or(text.len(), |length| place + length)
}

fn column(text: &str, place: usize) -> usize {
    let line = text[..place].rfind('\n').map_or(0, |end| end + 1);
    text[line..place].chars().count()
}

/// Hermes takes the same lock.
fn lock(file: &Path) -> io::Result<File> {
    const LONGEST: Duration = Duration::from_secs(15);
    let mut name = file.file_name().unwrap_or_default().to_os_string();
    name.push(".lock");
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    let lock = options.open(file.with_file_name(name))?;
    let start = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(lock),
            Err(TryLockError::Error(error)) => return Err(error),
            Err(TryLockError::WouldBlock) if start.elapsed() >= LONGEST => {
                return Err(io::ErrorKind::TimedOut.into());
            }
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// Puts the text in the place of the file, which nobody sees half written.
fn replace(file: &Path, text: &str) -> io::Result<()> {
    static NUMBER: AtomicU64 = AtomicU64::new(0);
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    let new = file.with_file_name(format!(".config_{}_{number}.tmp", std::process::id()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let write = || {
        let mut target = options.open(&new)?;
        target.write_all(text.as_bytes())?;
        target.sync_all()?;
        #[cfg(unix)]
        if let Ok(old) = fs::metadata(file) {
            use std::os::unix::fs::{MetadataExt, chown};
            // A command of the administrator must not take the file from its owner.
            chown(&new, Some(old.uid()), Some(old.gid())).ok();
            fs::set_permissions(&new, old.permissions())?;
        }
        match fs::rename(&new, file) {
            // A container can have the file as a mount of its own, and nothing can take the place of a mount.
            Err(error) if [ResourceBusy, CrossesDevices].contains(&error.kind()) => {
                fs::write(file, text)?;
                fs::remove_file(&new)
            }
            renamed => renamed,
        }
    };
    write().inspect_err(|_| {
        fs::remove_file(&new).ok();
    })
}
