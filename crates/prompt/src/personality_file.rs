//! Writes the name of the personality into the text of `config.yaml`. The rules are from Hermes (MIT, see
//! `test-kit/HERMES-LICENSE`): `utils/files.py::atomic_roundtrip_yaml_patch` and the emitter of `ruamel.yaml`.
//!
//! Hermes reads the file and writes all of it again. This code changes only the lines of the personality, so the other
//! lines keep the layout that the person gave them.

use ferrmes_yaml::{
    Yaml, YamlError,
    granit_parser::{Event, Parser, ScalarStyle, ScanError, StructureStyle},
    safe_load,
};
use thiserror::Error;

use crate::personality::is_yaml_truthy;

const SECTION: &str = "display";
const KEY: &str = "personality";
/// As in Hermes, a key with this name goes before the section.
const DOTTED: &str = "display.personality";

#[derive(Debug, Error)]
pub(crate) enum EditError {
    #[error(transparent)]
    Yaml(#[from] YamlError),
    #[error(transparent)]
    Places(#[from] ScanError),
    #[error("the settings have no names")]
    NoNames,
    #[error("the rewritten YAML reads back as different values")]
    Unsafe,
}

/// The text with this personality, or nothing if it has this personality already.
pub(crate) fn with_personality(text: &str, name: &str) -> Result<Option<String>, EditError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let Some(wanted) = values_with(safe_load(&text)?, name)? else {
        return Ok(None);
    };
    let edited = edit(&text, name)?;
    // The file can be the only copy of the settings, and a text can have a shape that `edit` does not know. The text of
    // two values is also equal for `.nan`.
    if safe_load(&edited).is_ok_and(|read| read.to_text() == wanted.to_text()) {
        Ok(Some(edited))
    } else {
        Err(EditError::Unsafe)
    }
}

fn values_with(settings: Yaml, name: &str) -> Result<Option<Yaml>, EditError> {
    let mut settings = match settings {
        Yaml::Map(entries) => entries,
        settings if is_yaml_truthy(&settings) => return Err(EditError::NoNames),
        _ => Vec::new(),
    };
    let name = Yaml::Text(name.to_owned());
    if let Some(value) = value_of(&mut settings, DOTTED) {
        let is_new = *value != name;
        *value = name;
        return Ok(is_new.then_some(Yaml::Map(settings)));
    }
    let section = value_of(&mut settings, SECTION);
    if let Some(Yaml::Map(section)) = section {
        match value_of(section, KEY) {
            Some(value) if *value == name => return Ok(None),
            Some(value) => *value = name,
            None => section.push((Yaml::Text(KEY.to_owned()), name)),
        }
        return Ok(Some(Yaml::Map(settings)));
    }
    let new = Yaml::Map(vec![(Yaml::Text(KEY.to_owned()), name)]);
    match section {
        Some(section) => *section = new,
        None => settings.push((Yaml::Text(SECTION.to_owned()), new)),
    }
    Ok(Some(Yaml::Map(settings)))
}

fn value_of<'a>(entries: &'a mut [(Yaml, Yaml)], name: &str) -> Option<&'a mut Yaml> {
    let is_name = |key: &Yaml| matches!(key, Yaml::Text(key) if key == name);
    let entry = entries.iter_mut().find(|(key, _)| is_name(key));
    entry.map(|(_, value)| value)
}

fn edit(text: &str, name: &str) -> Result<String, EditError> {
    let whole = format!("{SECTION}:\n  {KEY}: {}", written(name, None, false));
    let mut edited = match read(text)? {
        None if text.is_empty() || text.ends_with('\n') => text.to_owned() + &whole,
        None => format!("{text}\n{whole}"),
        Some(root) if root.entries.is_empty() => whole,
        Some(root) => change(text, &root, name).apply(text),
    };
    if !edited.ends_with('\n') {
        edited.push('\n');
    }
    Ok(edited)
}

fn change(text: &str, root: &Node, name: &str) -> Change {
    let new = |is_flow| format!("{KEY}: {}", written(name, None, is_flow));
    let in_braces = format!("{{{}}}", new(true));
    let indent = " ".repeat(column(text, root.start) + 2);
    let line = format!("\n{indent}{}", new(false));
    if let Some(entry) = root.entry(DOTTED) {
        return entry.set(name, root);
    }
    let Some(entry) = root.entry(SECTION) else {
        let new = if root.is_flow {
            format!(" {in_braces}")
        } else {
            line
        };
        return root.add(text, &format!("{SECTION}:{new}"), root);
    };
    let section = &entry.value;
    let outer = if root.is_flow { root } else { section };
    if let Some(personality) = section.entry(KEY) {
        personality.set(name, outer)
    } else if !section.entries.is_empty() {
        section.add(text, &new(section.is_flow), outer)
    } else if root.is_flow {
        entry.replace(&in_braces, outer)
    } else {
        entry.fill(text, &line)
    }
}

/// The part of the text that gets other words.
struct Change {
    from: usize,
    to: usize,
    new: String,
    /// The end of the braces around it, or zero. A comment can stand only after them.
    braces: usize,
}

impl Change {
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
    /// The entries of the root and of the maps in it. No other map matters.
    entries: Vec<Entry>,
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
    fn add(&self, text: &str, entry: &str, outer: &Self) -> Change {
        let last = self.entries.last().map_or(self.end, |last| last.value.end);
        let (place, new) = if self.is_flow {
            (last, format!(", {entry}"))
        } else {
            let indent = " ".repeat(column(text, self.start));
            (self.last_line, format!("\n{indent}{entry}"))
        };
        Change {
            from: place,
            to: place,
            new,
            braces: outer.braces(),
        }
    }
}

impl Entry {
    /// `ruamel.yaml` keeps the quotes of the old value.
    fn set(&self, name: &str, map: &Node) -> Change {
        self.replace(&written(name, self.value.quote, map.is_flow), map)
    }

    fn replace(&self, value: &str, outer: &Node) -> Change {
        Change {
            from: self.colon,
            to: self.value.end,
            new: format!(" {value}"),
            braces: outer.braces(),
        }
    }

    /// Puts a map with this line in the place of the value. The comment beside the key stays.
    fn fill(&self, text: &str, line: &str) -> Change {
        let is_below = self.value.start > line_end(text, self.colon);
        let rest = if is_below { self.colon } else { self.value.end };
        Change {
            from: self.colon,
            to: line_end(text, self.value.end),
            new: rest_of_line(text, rest, column(text, self.colon)) + line,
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
        let is_near_root = open.len() <= 2;
        match open.last_mut() {
            Some(parent) => parent.take(text, node, is_near_root),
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
    fn take(&mut self, text: &str, mut child: Node, is_wanted: bool) {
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
        if is_wanted && let Some((key, colon)) = key.zip(colon) {
            self.node.entries.push(Entry {
                name: key.text,
                colon,
                value: child,
            });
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
