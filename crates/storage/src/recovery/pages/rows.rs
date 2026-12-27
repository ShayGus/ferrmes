//! Puts the rows that were found on the pages into the new file.
//!
//! The rules are those of `_lost_and_found.py` of Hermes (MIT, see `test-kit/HERMES-LICENSE`).

use std::collections::{BTreeMap, HashMap};

use rusqlite::{Connection, params_from_iter, types::Value as Cell};
use serde_json::{Map, Value, json};

use crate::{
    error::sqlite_message,
    hermes_format::{cell_to_int, repr::cell_repr},
};

use super::{
    super::{
        RecoveryError, Watch,
        cleanup::{
            LOST_CHATS, LOST_PARENT, LOST_PROMPT, LOST_TOOLS, Titles, make_chat, number, start_of,
        },
        cursor::{Cursor, Record},
        tables::{self, in_transaction, lists},
    },
    layout::{Evidence, Found, KINDS, Kind, is_role, is_source, time},
    session_ids,
};

/// The first `sessions` table had so many columns, and none has fewer.
const FEWEST_OF_CHAT: usize = 14;
const COLUMNS_OF_USAGE: usize = 18;
/// The start of the title of each chat that this makes.
pub(super) const LABEL: &str = "best-effort recovered";
const RUNTIME_COLUMNS: [&str; 2] = ["runtime_revision", "runtime_generation"];
/// `.recover` puts these before the values of the row.
const BEFORE_VALUES: usize = 4;

/// What went into the new file.
#[derive(Debug, Default)]
pub(super) struct Mapping {
    pub(super) direct: BTreeMap<&'static str, u64>,
    pub(super) mapped: BTreeMap<Kind, u64>,
    /// Rows without a known order of the columns, and how many values they have.
    pub(super) guessed: u64,
    pub(super) guessed_widths: BTreeMap<Kind, Vec<usize>>,
    unmapped: u64,
    by_layout: u64,
    minimal_chats: u64,
    conflicts: u64,
    tables: Vec<String>,
    layouts: Vec<(Kind, Found)>,
}

/// The columns of a new table, and what goes into one that must not be empty.
#[derive(Clone, Debug)]
struct Target {
    columns: Vec<String>,
    /// The type of each column.
    types: HashMap<String, String>,
    instead_of_null: HashMap<String, Cell>,
}

/// A row that `.recover` found on a page.
struct Lost {
    /// `None` if nobody can say which table it was in.
    kind: Option<Kind>,
    id: Cell,
    width: i128,
    cells: Record,
}

pub(super) fn map(
    from: &Connection,
    to: &Connection,
    watch: &Watch<'_>,
) -> Result<Mapping, RecoveryError> {
    in_transaction(to, || {
        let mut mapping = Mapping {
            direct: copy_known_tables(from, to)?,
            ..Mapping::default()
        };
        let mut targets = HashMap::new();
        for kind in KINDS {
            targets.insert(kind, Target::of(to, kind)?);
        }
        mapping.tables = from
            .prepare(
                "SELECT name FROM sqlite_master WHERE type='table' AND name LIKE 'lost_and_found%'",
            )?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;

        let mut evidence = KINDS.map(Evidence::new);
        each_lost(from, &mapping.tables, watch, |lost| {
            match lost.kind {
                Some(Kind::Sessions) => evidence[0].add(lost.cells),
                Some(Kind::Messages) => evidence[1].add(lost.cells),
                Some(Kind::Usage) => evidence[2].add(lost.cells),
                None => mapping.unmapped += 1,
            }
            Ok(())
        })?;
        mapping.layouts = KINDS
            .into_iter()
            .zip(&evidence)
            .map(|(kind, evidence)| (kind, evidence.layouts(&targets[&kind].types)))
            .collect();
        drop(evidence);

        let tables = mapping.tables.clone();
        each_lost(from, &tables, watch, |lost| {
            if let Some(kind) = lost.kind {
                mapping.insert(to, kind, &targets[&kind], lost);
            }
            Ok(())
        })?;
        Ok(mapping)
    })
}

/// Copies the tables that `.recover` could still name.
fn copy_known_tables(
    from: &Connection,
    to: &Connection,
) -> Result<BTreeMap<&'static str, u64>, RecoveryError> {
    let mut copied = BTreeMap::new();
    for table in tables::CANONICAL.into_iter().chain([tables::DELIVERIES]) {
        let there = tables::columns(from, table)?;
        if there.is_empty() {
            continue;
        }
        if table == tables::DELIVERIES {
            tables::make_deliveries(to)?;
        }
        let mut columns = tables::columns(to, table)?;
        columns.retain(|column| there.contains(column));
        if columns.is_empty() {
            continue;
        }
        let (names, places) = lists(&columns);
        let mut statement = from.prepare(&format!("SELECT {names} FROM \"{table}\""))?;
        let rows = Cursor::new(&mut statement, [])?.take(usize::MAX)?;
        let before = tables::count(to, table)?;
        let mut insert = to.prepare(&format!(
            "INSERT OR IGNORE INTO \"{table}\" ({names}) VALUES ({places})"
        ))?;
        for row in rows {
            insert.execute(params_from_iter(row))?;
        }
        let added = tables::count(to, table)? - before;
        copied.insert(table, added.unsigned_abs());
    }
    Ok(copied)
}

fn each_lost(
    from: &Connection,
    tables: &[String],
    watch: &Watch<'_>,
    mut work: impl FnMut(Lost) -> Result<(), RecoveryError>,
) -> Result<(), RecoveryError> {
    for table in tables {
        if !tables::columns(from, table)?
            .starts_with(&["rootpgno", "pgno", "nfield"].map(str::to_owned))
        {
            continue;
        }
        let mut statement = from.prepare(&format!("SELECT * FROM \"{table}\""))?;
        let mut cursor = Cursor::new(&mut statement, [])?;
        while let Some(row) = cursor.next()? {
            watch.show(None)?;
            work(Lost::new(row))?;
        }
    }
    Ok(())
}

impl Lost {
    fn new(mut row: Record) -> Self {
        let width = match &row[2] {
            Cell::Null => Some(0),
            width => cell_to_int(width.into()).ok(),
        };
        let Some(width) = width else {
            return Self {
                kind: None,
                id: Cell::Null,
                width: 0,
                cells: Vec::new(),
            };
        };
        let mut cells = row.split_off(row.len().min(BEFORE_VALUES));
        cells.truncate(usize::try_from(width.max(0)).unwrap_or(usize::MAX));
        Self {
            kind: kind_of(width, &cells),
            id: row.pop().unwrap_or(Cell::Null),
            width,
            cells,
        }
    }
}

/// The table of a row, from the number of its values and from what they look like.
fn kind_of(width: i128, cells: &[Cell]) -> Option<Kind> {
    if let [Cell::Null, chat, role, ..] = cells {
        // The file does not keep the row id twice, so the first value of a message is empty.
        let is_message = matches!((chat, role), (Cell::Text(chat), Cell::Text(role))
            if !chat.is_empty() && is_role(role));
        return is_message.then_some(Kind::Messages);
    }
    if !matches!(cells.first(), Some(Cell::Text(id)) if session_ids::is_known(id)) {
        return None;
    }
    if usize::try_from(width) == Ok(COLUMNS_OF_USAGE) {
        return matches!(cells.get(1), Some(Cell::Text(model)) if !model.is_empty())
            .then_some(Kind::Usage);
    }
    let is_wide = width >= FEWEST_OF_CHAT as i128;
    (is_wide && place_of_source(cells).is_some()).then_some(Kind::Sessions)
}

/// A new table of a later release has two numbers between the id and the source. An older one has them at its end.
fn place_of_source(cells: &[Cell]) -> Option<usize> {
    let is_source_at =
        |place: usize| matches!(cells.get(place), Some(Cell::Text(text)) if is_source(text));
    let is_number = |cell: &Cell| matches!(cell, Cell::Null | Cell::Integer(_));
    if is_source_at(1) {
        Some(1)
    } else if is_source_at(3) && cells[1..3].iter().all(is_number) {
        Some(3)
    } else {
        None
    }
}

impl Target {
    fn of(conn: &Connection, kind: Kind) -> rusqlite::Result<Self> {
        // The work never makes these up. A row without them is no row of the table.
        let known: &[_] = match kind {
            Kind::Sessions => &["id", "source"],
            Kind::Messages => &["session_id", "role"],
            Kind::Usage => &["session_id", "model"],
        };
        let mut target = Self {
            columns: Vec::new(),
            types: HashMap::new(),
            instead_of_null: HashMap::new(),
        };
        let mut query = conn.prepare(&format!("PRAGMA table_info(\"{}\")", kind.table()))?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let (name, declared): (String, String) = (row.get(1)?, row.get(2)?);
            if row.get(3)? && !known.contains(&name.as_str()) {
                let default: Option<String> = row.get(4)?;
                let value = default.map_or_else(|| empty(&declared), |text| of_default(&text));
                target.instead_of_null.insert(name.clone(), value);
            }
            target.types.insert(name.clone(), declared);
            target.columns.push(name);
        }
        Ok(target)
    }
}

fn empty(declared: &str) -> Cell {
    let declared = declared.to_uppercase();
    if declared.contains("INT") || declared.contains("REAL") {
        Cell::Integer(0)
    } else {
        Cell::Text(String::new())
    }
}

/// The value of a default in the declaration of a table.
fn of_default(text: &str) -> Cell {
    let quoted = text
        .strip_prefix('\'')
        .and_then(|text| text.strip_suffix('\''));
    if let Some(text) = quoted {
        Cell::Text(text.to_owned())
    } else if let Ok(number) = text.parse::<i64>() {
        Cell::Integer(number)
    } else if let Ok(number) = text.parse::<f64>() {
        Cell::Real(number)
    } else {
        Cell::Text(text.to_owned())
    }
}

impl Mapping {
    fn insert(&mut self, to: &Connection, kind: Kind, target: &Target, lost: Lost) {
        let width = lost.cells.len();
        let layout = self
            .layouts
            .iter()
            .find(|(of, _)| *of == kind)
            .and_then(|(_, layouts)| layouts.get(&width));
        let is_minimal =
            kind == Kind::Sessions && usize::try_from(lost.width) == Ok(FEWEST_OF_CHAT);
        let inserted = if let Some(layout) = layout {
            let inserted = insert_named(to, kind, target, layout, lost);
            self.by_layout += u64::from(matches!(inserted, Ok(true)));
            inserted
        } else if is_minimal {
            let inserted = insert_minimal(to, &lost.cells);
            self.minimal_chats += u64::from(matches!(inserted, Ok(true)));
            inserted
        } else {
            self.guessed += 1;
            let widths = self.guessed_widths.entry(kind).or_default();
            if !widths.contains(&width) {
                widths.push(width);
            }
            insert_by_place(to, kind, target, lost)
        };
        match inserted {
            Ok(true) => *self.mapped.entry(kind).or_default() += 1,
            Ok(false) => self.conflicts += 1,
            Err(_) => self.unmapped += 1,
        }
    }

    /// The rows of one table that are in the new file.
    pub(super) fn count(&self, kind: Kind) -> u64 {
        let direct = self.direct.get(kind.table()).copied().unwrap_or_default();
        direct + self.mapped.get(&kind).copied().unwrap_or_default()
    }

    pub(super) fn report(&self) -> Value {
        let mapped: Map<_, _> = KINDS
            .into_iter()
            .map(|kind| {
                let count = self.mapped.get(&kind).copied().unwrap_or_default();
                (kind.table().to_owned(), json!(count))
            })
            .collect();
        let widths: Map<_, _> = self
            .guessed_widths
            .iter()
            .map(|(kind, widths)| (kind.table().to_owned(), json!(widths)))
            .collect();
        let layouts: Map<_, _> = self
            .layouts
            .iter()
            .filter(|(_, layouts)| !layouts.is_empty())
            .map(|(kind, layouts)| {
                let layouts: Map<_, _> = layouts
                    .iter()
                    .map(|(width, layout)| (width.to_string(), json!(layout)))
                    .collect();
                (kind.table().to_owned(), layouts.into())
            })
            .collect();
        json!({
            "direct_table_rows": self.direct,
            "mapped": mapped,
            "legacy_minimal_sessions": self.minimal_chats,
            "mapped_by_layout": self.by_layout,
            "unrecognized_layout_rows": self.guessed,
            "unrecognized_layout_widths": widths,
            "inferred_layouts": layouts,
            "unmapped_rows": self.unmapped,
            "insert_conflicts": self.conflicts,
            "lost_and_found_tables": self.tables,
        })
    }
}

/// A value at a place that can belong to more than one column stays out.
fn insert_named(
    to: &Connection,
    kind: Kind,
    target: &Target,
    layout: &[Option<&'static str>],
    lost: Lost,
) -> rusqlite::Result<bool> {
    let mut values: BTreeMap<&str, Cell> = target
        .instead_of_null
        .iter()
        .map(|(name, value)| (name.as_str(), value.clone()))
        .collect();
    for (name, cell) in layout.iter().zip(lost.cells) {
        let Some(name) = name.filter(|name| target.types.contains_key(*name)) else {
            continue;
        };
        if cell != Cell::Null || !values.contains_key(name) {
            values.insert(name, cell);
        }
    }
    if kind == Kind::Messages {
        values.insert("id", lost.id);
    }
    let (columns, values): (Vec<_>, Vec<_>) = values.into_iter().unzip();
    insert(to, kind.table(), &columns, &values)
}

/// Nobody can say what most values of this row are, so only its id, its source and its time stay.
fn insert_minimal(to: &Connection, cells: &[Cell]) -> rusqlite::Result<bool> {
    let source = match cells.get(1) {
        Some(Cell::Text(text)) if is_source(text) => text,
        _ => "recovered",
    };
    let start = cells.iter().find_map(time).unwrap_or(0.0);
    let title = format!("[{LABEL}] legacy session row (layout unknown)");
    let count = to.execute(
        "INSERT OR IGNORE INTO sessions (id, source, started_at, title) VALUES (?, ?, ?, ?)",
        (cells.first(), source, start, title),
    )?;
    Ok(count == 1)
}

/// The best guess: the order of the columns in the new table.
fn insert_by_place(
    to: &Connection,
    kind: Kind,
    target: &Target,
    lost: Lost,
) -> rusqlite::Result<bool> {
    let mut columns: Vec<_> = target.columns.iter().map(String::as_str).collect();
    let mut cells = lost.cells;
    cells.truncate(columns.len());
    match kind {
        Kind::Messages => cells[0] = lost.id,
        Kind::Sessions => {
            columns.retain(|column| !RUNTIME_COLUMNS.contains(column));
            let place = if place_of_source(&cells) == Some(3) {
                1
            } else {
                columns.len()
            };
            columns.splice(place..place, RUNTIME_COLUMNS);
        }
        Kind::Usage => {}
    }
    columns.truncate(cells.len());
    for (name, cell) in columns.iter().zip(&mut cells) {
        if *cell == Cell::Null
            && let Some(value) = target.instead_of_null.get(*name)
        {
            *cell = value.clone();
        }
    }
    insert(to, kind.table(), &columns, &cells)
}

fn insert(
    to: &Connection,
    table: &str,
    columns: &[&str],
    values: &[Cell],
) -> rusqlite::Result<bool> {
    let (names, places) = lists(columns);
    let count = to
        .prepare_cached(&format!(
            "INSERT OR IGNORE INTO \"{table}\" ({names}) VALUES ({places})"
        ))?
        .execute(params_from_iter(values))?;
    Ok(count == 1)
}

/// The chats that this made for rows without one.
#[derive(Debug, Default)]
pub(super) struct Made {
    pub(super) chats: u64,
    pub(super) messages: u64,
    usage: u64,
}

impl Made {
    pub(super) fn report(&self) -> Value {
        json!({
            "sessions_stubbed": self.chats,
            "messages_retained": self.messages,
            "usage_rows_retained": self.usage,
        })
    }
}

/// No row goes away because its chat is lost.
pub(super) fn make_missing_chats(to: &Connection) -> Result<Made, RecoveryError> {
    in_transaction(to, || {
        let mut lost: BTreeMap<String, (f64, u64)> = BTreeMap::new();
        for row in read(to, LOST_CHATS)? {
            let [chat, first, count] = row.try_into().unwrap_or([const { Cell::Null }; 3]);
            lost.insert(text_of(&chat), (start_of(&first)?, number(&count)));
        }
        let of_usage = "SELECT DISTINCT u.session_id FROM session_model_usage AS u WHERE u.session_id IS NOT NULL AND NOT \
             EXISTS (SELECT 1 FROM sessions WHERE sessions.id = u.session_id)";
        for row in read(to, of_usage)? {
            lost.entry(row.first().map_or_else(String::new, text_of))
                .or_insert((0.0, 0));
        }
        let mut titles = Titles::new(LABEL);
        let mut made = Made::default();
        for (chat, (start, count)) in lost {
            let title = titles.next(to)?;
            make_chat(to, &Cell::Text(chat), start, &title, count)?;
            made.chats += 1;
            made.messages += count;
        }
        made.usage = tables::count(to, "session_model_usage")?.unsigned_abs();
        for (column, lost) in [
            ("parent_session_id", LOST_PARENT),
            ("system_prompt_hash", LOST_PROMPT),
            ("tool_names", LOST_TOOLS),
        ] {
            to.execute(
                &format!("UPDATE sessions SET {column} = NULL WHERE {lost}"),
                [],
            )?;
        }
        Ok(made)
    })
}

fn read(conn: &Connection, sql: &str) -> rusqlite::Result<Vec<Record>> {
    let mut statement = conn.prepare(sql)?;
    Cursor::new(&mut statement, [])?.take(usize::MAX)
}

/// `str(cell)` of Python.
fn text_of(cell: &Cell) -> String {
    match cell {
        Cell::Text(text) => text.clone(),
        cell => cell_repr(cell.into()),
    }
}

pub(super) fn make_search_indexes(to: &Connection) -> rusqlite::Result<Value> {
    let mut results = Map::new();
    for index in ["messages_fts", "messages_fts_trigram"] {
        if tables::columns(to, index)?.is_empty() {
            continue;
        }
        let sql = format!("INSERT INTO \"{index}\" (\"{index}\") VALUES ('rebuild')");
        let result = match to.execute(&sql, []) {
            Ok(_) => "rebuilt".to_owned(),
            Err(error) => format!("rebuild failed: {}", sqlite_message(&error)),
        };
        results.insert(index.to_owned(), result.into());
    }
    Ok(results.into())
}
