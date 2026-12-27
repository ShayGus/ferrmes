//! Finds out which column each value of a row without a table belongs to.
//!
//! A row on a page has only its values. But one program wrote all rows, so one order of the columns must fit all of them.
//! The rules are those of `_lost_and_found.py` and `_schema_history.py` of Hermes (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    sync::LazyLock,
};

use regex::Regex;
use rusqlite::types::Value as Cell;

use super::{
    super::cursor::Record,
    history::{Edit, History, MESSAGES, SESSIONS, USAGE},
    session_ids,
};

/// The times that a chat can have: from 2001 to 2096.
pub(super) const FIRST_TIME: f64 = 1_000_000_000.0;
const LAST_TIME: f64 = 4_000_000_000.0;
/// So many different values of one place tell enough.
const MOST_SAMPLES: usize = 512;

/// A table whose rows can be found without the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Kind {
    Sessions,
    Messages,
    Usage,
}

pub(super) const KINDS: [Kind; 3] = [Kind::Sessions, Kind::Messages, Kind::Usage];

impl Kind {
    pub(super) fn table(self) -> &'static str {
        match self {
            Self::Sessions => "sessions",
            Self::Messages => "messages",
            Self::Usage => "session_model_usage",
        }
    }

    fn history(self) -> &'static History {
        match self {
            Self::Sessions => &SESSIONS,
            Self::Messages => &MESSAGES,
            Self::Usage => &USAGE,
        }
    }

    /// Columns whose values must look like their name. They tell an order that is wrong.
    fn has_strict(self, column: &str) -> bool {
        let strict: &[_] = match self {
            Self::Sessions => &["id", "source", "started_at"],
            Self::Messages => &["session_id", "role", "timestamp"],
            Self::Usage => &["session_id", "model"],
        };
        strict.contains(&column)
    }
}

/// The names of the columns, in the order that the rows have.
type Layout = Vec<&'static str>;

/// `None` for a place that can belong to more than one column.
pub(super) type Found = BTreeMap<usize, Vec<Option<&'static str>>>;

/// The values of all rows of one table that count for the order of the columns.
#[derive(Debug)]
pub(super) struct Evidence {
    kind: Kind,
    widths: BTreeSet<usize>,
    by_place: Vec<Samples>,
    chats: BTreeMap<usize, Vec<Record>>,
}

/// The different values of one place, in the order in which they came.
#[derive(Debug, Default)]
struct Samples {
    seen: HashSet<Same>,
    values: Vec<Cell>,
}

/// For Python, `1` and `1.0` are the same value.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Same {
    Whole(i64),
    Part(u64),
    Text(String),
    Bytes(Vec<u8>),
}

impl Same {
    fn of(cell: &Cell) -> Option<Self> {
        Some(match cell {
            Cell::Null => return None,
            Cell::Integer(number) => Self::Whole(*number),
            Cell::Real(number) => whole(*number).map_or(Self::Part(number.to_bits()), Self::Whole),
            Cell::Text(text) => Self::Text(text.clone()),
            Cell::Blob(bytes) => Self::Bytes(bytes.clone()),
        })
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "the number is whole and fits"
)]
fn whole(number: f64) -> Option<i64> {
    const LIMIT: f64 = 9_223_372_036_854_775_808.0;
    (number.fract() == 0.0 && (-LIMIT..LIMIT).contains(&number)).then_some(number as i64)
}

impl Evidence {
    pub(super) fn new(kind: Kind) -> Self {
        Self {
            kind,
            widths: BTreeSet::new(),
            by_place: Vec::new(),
            chats: BTreeMap::new(),
        }
    }

    pub(super) fn add(&mut self, cells: Record) {
        self.widths.insert(cells.len());
        if self.by_place.len() < cells.len() {
            self.by_place.resize_with(cells.len(), Samples::default);
        }
        for (samples, cell) in self.by_place.iter_mut().zip(&cells) {
            if samples.values.len() < MOST_SAMPLES
                && let Some(same) = Same::of(cell)
                && samples.seen.insert(same)
            {
                samples.values.push(cell.clone());
            }
        }
        if self.kind == Kind::Sessions {
            self.chats.entry(cells.len()).or_default().push(cells);
        }
    }

    /// The column of each place, for each number of values that a row can have. `types` are those of the new table.
    pub(super) fn layouts(&self, types: &HashMap<String, String>) -> Found {
        if self.widths.is_empty() {
            return Found::new();
        }
        let mut judge = Judge {
            evidence: self,
            types,
            values: HashMap::new(),
            handoffs: HashMap::new(),
        };
        // A row has as many values as the table had columns at that time.
        let mut fitting: BTreeMap<usize, Vec<Layout>> = self
            .widths
            .iter()
            .map(|width| (*width, Vec::new()))
            .collect();
        for layout in possible(self.kind, |layout, first_new| judge.fits(layout, first_new)) {
            if let Some(layouts) = fitting.get_mut(&layout.len())
                && !layouts.contains(&layout)
            {
                layouts.push(layout);
            }
        }
        fitting.retain(|_, layouts| !layouts.is_empty());
        let agreed = |(width, layouts): (usize, Vec<Layout>)| {
            let name_at = |place: usize| {
                let mut names = layouts.iter().map(|layout| layout[place]);
                let name = names.next()?;
                names.all(|other| other == name).then_some(name)
            };
            (width, (0..width).map(name_at).collect())
        };
        fitting.into_iter().map(agreed).collect()
    }
}

/// Remembers its answers, because most layouts have most columns at the same place.
struct Judge<'a> {
    evidence: &'a Evidence,
    types: &'a HashMap<String, String>,
    values: HashMap<(&'static str, Same), bool>,
    handoffs: HashMap<(usize, usize, usize), bool>,
}

impl Judge<'_> {
    fn fits(&mut self, layout: &Layout, first_new: usize) -> bool {
        let evidence = self.evidence;
        let places = layout.iter().zip(&evidence.by_place).skip(first_new);
        for (name, samples) in places {
            for cell in &samples.values {
                let Some(same) = Same::of(cell) else {
                    continue;
                };
                let fits = *self
                    .values
                    .entry((*name, same))
                    .or_insert_with(|| cell_fits(evidence.kind, name, cell, self.types));
                if !fits {
                    return false;
                }
            }
        }
        self.has_good_handoffs(layout)
    }

    /// Hermes writes the error of a handoff only together with its state.
    fn has_good_handoffs(&mut self, layout: &Layout) -> bool {
        let Some(chats) = self.evidence.chats.get(&layout.len()) else {
            return true;
        };
        let place = |name| layout.iter().position(|column| *column == name);
        let (Some(error), Some(state)) = (place("handoff_error"), place("handoff_state")) else {
            return true;
        };
        *self
            .handoffs
            .entry((layout.len(), error, state))
            .or_insert_with(|| {
                chats
                    .iter()
                    .all(|chat| chat[error] == Cell::Null || chat[state] != Cell::Null)
            })
    }
}

/// The columns of each release, from the first one on.
fn declared(kind: Kind) -> Vec<Layout> {
    let history = kind.history();
    let mut columns = history.first.to_vec();
    let mut all = vec![columns.clone()];
    for edits in history.releases {
        for edit in *edits {
            match edit {
                Edit::Remove(name) => columns.retain(|column| column != name),
                Edit::Add(name, before) => {
                    let place = columns.iter().position(|column| column == before);
                    columns.insert(place.map_or(0, |place| place + 1), name);
                }
            }
        }
        all.push(columns.clone());
    }
    all
}

/// All orders that the columns of a real file can have: those of one release, and then the new columns of any later ones
/// at the end. `accept` gets a layout and its first new place. After a `false`, the search does not go on from there.
fn possible(kind: Kind, mut accept: impl FnMut(&Layout, usize) -> bool) -> Vec<Layout> {
    let releases = declared(kind);
    let mut seen: HashMap<Layout, usize> = HashMap::new();
    let mut found = Vec::new();
    let mut edge = Vec::new();
    for (release, layout) in releases.iter().enumerate() {
        if !seen.contains_key(layout) && accept(layout, 0) {
            seen.insert(layout.clone(), release);
            edge.push((layout.clone(), release));
        }
    }
    while !edge.is_empty() {
        let mut next = Vec::new();
        for (layout, release) in &edge {
            for (later, columns) in releases.iter().enumerate().skip(release + 1) {
                let mut longer = layout.clone();
                longer.extend(columns.iter().filter(|column| !layout.contains(column)));
                if longer.len() == layout.len()
                    || seen.get(&longer).is_some_and(|before| *before <= later)
                    || !accept(&longer, layout.len())
                {
                    continue;
                }
                seen.insert(longer.clone(), later);
                next.push((longer, later));
            }
        }
        found.extend(edge.into_iter().map(|(layout, _)| layout));
        edge = next;
    }
    found
}

fn cell_fits(kind: Kind, name: &str, cell: &Cell, types: &HashMap<String, String>) -> bool {
    if kind.has_strict(name) && !is_like(name, cell) {
        return false;
    }
    // A column that Hermes removed can have each value, because it does not go into the new file.
    let Some(declared) = types.get(name) else {
        return true;
    };
    has_type(cell, declared)
        && match cell {
            Cell::Text(text) => has_form(kind, name, text),
            _ => true,
        }
}

fn is_like(name: &str, cell: &Cell) -> bool {
    match (name, cell) {
        ("started_at" | "timestamp", cell) => time(cell).is_some(),
        ("id", Cell::Text(text)) => session_ids::is_known(text),
        ("source", Cell::Text(text)) => is_source(text),
        ("role", Cell::Text(text)) => is_role(text),
        (_, Cell::Text(text)) => !text.is_empty(),
        _ => false,
    }
}

/// A number that can be the time of a chat.
pub(super) fn time(cell: &Cell) -> Option<f64> {
    #[expect(clippy::cast_precision_loss, reason = "Python rounds in the same way")]
    let number = match cell {
        Cell::Integer(number) => *number as f64,
        Cell::Real(number) => *number,
        _ => return None,
    };
    (FIRST_TIME..=LAST_TIME).contains(&number).then_some(number)
}

pub(super) fn is_role(text: &str) -> bool {
    ["user", "assistant", "tool", "system"].contains(&text)
}

/// Hermes also has a list of known names, and each of them has this form.
pub(super) fn is_source(text: &str) -> bool {
    let mut letters = text.chars();
    letters
        .next()
        .is_some_and(|first| first.is_ascii_lowercase())
        && text.len() <= 32
        && letters.all(|letter| {
            letter.is_ascii_lowercase() || letter.is_ascii_digit() || "_-".contains(letter)
        })
}

/// Hermes never writes a text into a column for numbers. `SQLite` would keep it.
fn has_type(cell: &Cell, declared: &str) -> bool {
    let declared = declared.to_uppercase();
    let has = |names: &[&str]| names.iter().any(|name| declared.contains(name));
    match cell {
        Cell::Null => true,
        cell if has(&["CHAR", "CLOB", "TEXT"]) => matches!(cell, Cell::Text(_)),
        cell if has(&["REAL", "FLOA", "DOUB"]) => matches!(cell, Cell::Real(_)),
        cell if has(&["INT"]) => matches!(cell, Cell::Integer(_)),
        _ => true,
    }
}

fn has_form(kind: Kind, name: &str, text: &str) -> bool {
    match (kind, name) {
        (Kind::Sessions, "session_key") => SESSION_KEY.is_match(text),
        (
            Kind::Sessions,
            "chat_type"
            | "end_reason"
            | "cost_status"
            | "cost_source"
            | "billing_mode"
            | "last_activity_provenance"
            | "handoff_platform",
        )
        | (Kind::Messages, "effect_disposition" | "finish_reason" | "display_kind") => {
            TOKEN.is_match(text)
        }
        (Kind::Sessions, "pricing_version") => {
            let is_part = |letter: char| letter.is_ascii_lowercase() || letter.is_ascii_digit();
            text.starts_with(is_part)
                && text
                    .chars()
                    .all(|letter| is_part(letter) || "._-".contains(letter))
        }
        (Kind::Sessions, "title_source") => ["derived", "llm", "user"].contains(&text),
        (Kind::Sessions, "handoff_state") => {
            ["pending", "running", "completed", "failed"].contains(&text)
        }
        (Kind::Sessions, "parent_session_id") => session_ids::is_known(text),
        (Kind::Sessions, "system_prompt_hash") => {
            text.len() == 64
                && text
                    .bytes()
                    .all(|letter| matches!(letter, b'0'..=b'9' | b'a'..=b'f'))
        }
        (Kind::Sessions, "model_config" | "origin_json")
        | (
            Kind::Messages,
            "tool_calls"
            | "reasoning_details"
            | "codex_reasoning_items"
            | "codex_message_items"
            | "api_content"
            | "display_metadata",
        ) => text.is_empty() || text.starts_with(['{', '[']),
        (Kind::Sessions, "cwd" | "git_repo_root") => {
            text.is_empty() || text.starts_with(['/', '~']) || text.chars().nth(1) == Some(':')
        }
        (Kind::Sessions, "billing_base_url") => text.contains("://"),
        (Kind::Usage, "billing_base_url") => text.is_empty() || text.contains("://"),
        (Kind::Usage, "billing_mode" | "cost_status" | "cost_source") => {
            text.is_empty() || TOKEN.is_match(text)
        }
        _ => true,
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "the pattern never changes, and a test uses it"
)]
static SESSION_KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new("^agent:[^:]+:").unwrap());
/// Python lets `$` match before a last end of line too.
#[expect(
    clippy::unwrap_used,
    reason = "the pattern never changes, and a test uses it"
)]
static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9_.:-]*\n?$").unwrap());

#[cfg(test)]
mod tests {
    use super::*;

    /// `test_session_schema_history.py` of Hermes: a table that this release makes must have the last layout of the history, or its
    /// rows match no layout.
    #[test]
    fn the_history_ends_at_the_tables_of_today() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.db");
        drop(crate::Store::open(&path, crate::StoreOptions::default()).unwrap());
        let conn = rusqlite::Connection::open(&path).unwrap();
        for kind in KINDS {
            let columns: Vec<String> = conn
                .prepare("SELECT name FROM pragma_table_info(?) ORDER BY cid")
                .unwrap()
                .query_map([kind.table()], |row| row.get(0))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            assert_eq!(*declared(kind).last().unwrap(), columns, "{}", kind.table());
        }
    }

    /// The answers are those of `_cell_fits` in `_lost_and_found.py` of Hermes. A wrong order of the columns puts such a
    /// value into the wrong column.
    #[test]
    fn a_value_fits_its_column_as_in_hermes() {
        let text = |text: &str| Cell::Text(text.to_owned());
        let types = HashMap::from(
            [
                ("id", "TEXT"),
                ("source", "TEXT"),
                ("started_at", "REAL"),
                ("ended_at", "REAL"),
                ("message_count", "INTEGER"),
                ("title", "TEXT"),
                ("role", "TEXT"),
                ("session_id", "TEXT"),
            ]
            .map(|(name, declared)| (name.to_owned(), declared.to_owned())),
        );
        let blob = Cell::Blob(b"x".to_vec());
        for (kind, name, cell, fits) in [
            (Kind::Sessions, "id", text("20260810_101110_ab12c0"), true),
            (Kind::Sessions, "id", text("Chat 1"), false),
            (Kind::Sessions, "source", text("telegram"), true),
            (Kind::Sessions, "source", text("api_server-2"), true),
            (Kind::Sessions, "source", text(&"a".repeat(32)), true),
            (Kind::Sessions, "source", text(&"a".repeat(33)), false),
            (Kind::Sessions, "source", text("2fast"), false),
            (Kind::Sessions, "source", text("Telegram"), false),
            (Kind::Sessions, "source", text("my source"), false),
            (Kind::Sessions, "source", text(""), false),
            (Kind::Sessions, "source", Cell::Integer(5), false),
            (
                Kind::Sessions,
                "started_at",
                Cell::Real(1_786_300_000.5),
                true,
            ),
            (Kind::Sessions, "started_at", Cell::Real(5.0), false),
            (
                Kind::Sessions,
                "started_at",
                Cell::Integer(1_786_300_000),
                false,
            ),
            (Kind::Sessions, "ended_at", text("soon"), false),
            (Kind::Sessions, "ended_at", Cell::Integer(5), false),
            (Kind::Sessions, "message_count", Cell::Integer(3), true),
            (Kind::Sessions, "message_count", text("3"), false),
            (Kind::Sessions, "message_count", Cell::Real(3.5), false),
            (Kind::Sessions, "title", blob.clone(), false),
            (Kind::Sessions, "old_column", blob, true),
            (Kind::Messages, "role", text("user"), true),
            (Kind::Messages, "role", text("robot"), false),
            (Kind::Messages, "session_id", text("any"), true),
            (Kind::Messages, "session_id", text(""), false),
        ] {
            assert_eq!(
                cell_fits(kind, name, &cell, &types),
                fits,
                "{name} {cell:?}"
            );
        }
        // A column that this release does not have takes a whole number as a time too.
        for (number, fits) in [(1_786_300_000, true), (5, false)] {
            let cell = Cell::Integer(number);
            let types = HashMap::new();
            assert_eq!(cell_fits(Kind::Sessions, "started_at", &cell, &types), fits);
        }
    }
}
