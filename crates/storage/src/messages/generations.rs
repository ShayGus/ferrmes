//! Shows each message of a long chat one time.
//!
//! When Hermes makes a chat shorter, it copies the last messages: into the same chat, or into the next part of it. A
//! copy has the uid of the message. An older Hermes wrote copies with other marks, and some with a small change. The
//! rules are those of `messages.py`, `uid_projection.py` and `compaction_display.py` of Hermes (MIT, see
//! `test-kit/HERMES-LICENSE`).

use std::{
    collections::{BTreeSet, HashMap, HashSet, hash_map::Entry},
    hash::Hash,
};

use ferrmes_types::{Content, Wtf8};
use indexmap::IndexMap;
use rusqlite::types::ValueRef;

use super::{
    author::STEER,
    cells::Row,
    client::{IN_PROGRESS, RESTATED, Said},
    read,
};
use crate::{StoreError, hermes_format::strip};

/// The frame of a repeated request is near the start of the text. In a list of parts, its dash is an escape.
const FRAME_LEAD: &str = "[STILL IN PROGRESS";

/// A message and the place of its row.
pub(super) struct Shown {
    pub(super) place: usize,
    /// The time of the first copy.
    pub(super) time: Option<f64>,
    /// The first row that this message ever had. No later copy changes it.
    pub(super) first: i64,
    /// The order of the messages.
    pub(super) position: i64,
}

/// All rows with one uid in one part of the chat.
#[derive(Debug)]
pub(super) struct Group {
    pub(super) first: i64,
    pub(super) earliest: Option<f64>,
    pub(super) live: BTreeSet<i64>,
    pub(super) count: usize,
}

impl Group {
    pub(super) fn new(first: i64) -> Self {
        Self {
            first,
            earliest: None,
            live: BTreeSet::new(),
            count: 0,
        }
    }

    pub(super) fn add(&mut self, id: i64, time: f64, is_live: bool) {
        self.count += 1;
        self.first = self.first.min(id);
        if self.earliest.is_none_or(|earliest| time < earliest) {
            self.earliest = Some(time);
        }
        if is_live {
            self.live.insert(id);
        }
    }

    /// The row that the place of row `id` shows. `None` if the row has no place of its own. Two live rows with one uid
    /// are a mistake of a writer, and both stay visible.
    pub(super) fn choose(&self, id: i64) -> Option<i64> {
        if self.live.len() > 1 {
            return self.live.contains(&id).then_some(id);
        }
        (id == self.first).then(|| self.live.first().copied().unwrap_or(self.first))
    }
}

/// The first characters of a stored text.
fn head(text: &str) -> &str {
    let end = text.char_indices().nth(IN_PROGRESS.chars().count() + 200);
    end.map_or(text, |(end, _)| &text[..end])
}

pub(super) fn is_model_only(
    row: &Row,
    warnings: &mut Vec<&'static str>,
) -> Result<bool, StoreError> {
    let metadata = read::metadata(row.cell("display_metadata"), warnings)?;
    Ok(metadata
        .and_then(|metadata| {
            metadata
                .get("model_only")
                .map(crate::hermes_format::json::is_truthy)
        })
        .unwrap_or_default())
}

/// Whether the row can be one of the copies of a message.
pub(super) fn is_copy(row: &Row) -> Result<bool, StoreError> {
    if !(row.is("active") || row.is("compacted"))
        || row.filled("message_uid").is_none()
        || row.is("_compressed_summary")
        || row
            .text("display_metadata")
            .is_some_and(|metadata| metadata.contains(RESTATED))
        || row
            .text("content")
            .is_some_and(|content| head(content).contains(FRAME_LEAD))
    {
        return Ok(false);
    }
    Ok(!is_model_only(row, &mut Vec::new())?)
}

/// The place of a message in the list.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Row(i64),
    Uid(String, String),
    /// One of more than one live row with the same uid.
    Live(i64),
    Identity(Vec<u8>),
}

struct Groups {
    of_uid: HashMap<(String, String), Group>,
    /// The place of each row of a group with more than one.
    places: HashMap<i64, usize>,
    has_more_parts: bool,
    /// The first row of an old copy, by the row that it points to.
    linked: HashMap<i64, i64>,
    handoffs: HashMap<Vec<u8>, Vec<Key>>,
    used: HashMap<(String, Vec<u8>), usize>,
}

fn uid_of(row: &Row) -> (String, String) {
    let text = |name| row.text(name).unwrap_or_default().to_owned();
    (text("session_id"), text("message_uid"))
}

enum Place {
    /// The row is an extra copy.
    None,
    Of(Key),
    /// The identity of the message says it.
    Open,
}

impl Groups {
    fn new(rows: &[Row], later: &HashSet<i64>) -> Result<Self, StoreError> {
        let mut of_uid = HashMap::new();
        for row in rows {
            if later.contains(&row.id()) || !is_copy(row)? {
                continue;
            }
            of_uid
                .entry(uid_of(row))
                .or_insert_with(|| Group::new(row.id()))
                .add(row.id(), row.time(), row.is("active"));
        }
        let parts: HashSet<&String> = of_uid.keys().map(|(part, _)| part).collect();
        Ok(Self {
            has_more_parts: parts.len() > 1,
            of_uid,
            places: HashMap::new(),
            linked: HashMap::new(),
            handoffs: HashMap::new(),
            used: HashMap::new(),
        })
    }

    fn place(&mut self, at: usize, row: &Row) -> Result<Place, StoreError> {
        let id = row.id();
        // A checked old copy is a link, also before it has a uid.
        let order = row.integer("display_order").unwrap_or_default();
        if !row.is("active") && order > id {
            self.linked.entry(order).or_insert(id);
            return Ok(Place::None);
        }
        if row.filled("message_uid").is_none() {
            return Ok(Place::Of(Key::Row(id)));
        }
        if !is_copy(row)? {
            return Ok(Place::Open);
        }
        let uid = uid_of(row);
        let Some(group) = self.of_uid.get(&uid) else {
            return Ok(Place::Open);
        };
        if group.count > 1 {
            self.places.insert(id, at);
            if group.choose(id).is_none() {
                return Ok(Place::None);
            }
            if group.live.len() > 1 {
                return Ok(Place::Of(Key::Live(id)));
            }
        }
        Ok(Place::Of(Key::Uid(uid.0, uid.1)))
    }

    fn is_single(&self, key: &Key) -> bool {
        let Key::Uid(part, uid) = key else {
            return false;
        };
        let group = self.of_uid.get(&(part.clone(), uid.clone()));
        group.is_some_and(|group| group.count == 1)
    }

    /// The next part of a chat can begin with the last messages of the part before. Each place takes one copy from each
    /// part, and two equal messages in one part stay two.
    fn handoff(&mut self, row: &Row, key: Key, identity: &[u8]) -> Key {
        let part = uid_of(row).0;
        let keys = self.handoffs.entry(identity.to_vec()).or_default();
        let used = self.used.entry((part, identity.to_vec())).or_default();
        if *used == keys.len() {
            keys.push(key);
        }
        let key = keys[*used].clone();
        *used += 1;
        key
    }

    /// The row that a place shows, and its time. A summary can have the place of an older message.
    fn shown(&self, key: &Key, at: usize, rows: &[Row]) -> (usize, Option<f64>) {
        let Key::Uid(part, uid) = key else {
            return (at, None);
        };
        let group = self.of_uid.get(&(part.clone(), uid.clone()));
        let Some(group) = group.filter(|group| group.count > 1 && group.live.len() <= 1) else {
            return (at, None);
        };
        let chosen = group
            .choose(group.first)
            .and_then(|id| self.places.get(&id));
        let at = match chosen {
            Some(chosen) if !group.live.is_empty() || !rows[at].is("active") => *chosen,
            _ => at,
        };
        (at, group.earliest)
    }
}

/// The uids of the request that this row repeats.
fn restated_uids(row: &Row, warnings: &mut Vec<&'static str>) -> Result<Vec<String>, StoreError> {
    let role = row.text("role").unwrap_or_default();
    let is_summary = row.is("_compressed_summary");
    let has_mark = row
        .text("display_metadata")
        .is_some_and(|metadata| metadata.contains(RESTATED));
    let has_frame = row
        .text("content")
        .is_some_and(|content| head(content).contains(FRAME_LEAD));
    if !is_summary && (role != "user" || !(has_mark || has_frame)) {
        return Ok(Vec::new());
    }
    let content: Content = read::content(row.cell("content"), warnings)?;
    let is_restated = !is_summary
        && read::metadata(row.cell("display_metadata"), warnings)?
            .and_then(|metadata| metadata.get(RESTATED).cloned())
            == Some(true.into());
    let said = Said {
        role,
        content: &content,
        has_calls: false,
        is_summary,
        is_restated,
    };
    if !said.is_restatement() {
        return Ok(Vec::new());
    }
    Ok(if is_summary {
        row.uids("absorbed_message_uids", warnings)
    } else {
        row.text("message_uid")
            .map(str::to_owned)
            .into_iter()
            .collect()
    })
}

/// A summary has the uid of a message but other words, so it stands for the first row with that uid. The copy of a request
/// stands for the request.
pub(super) fn fold<K: Clone>(
    row: &Row,
    key: K,
    first_of_uid: &mut HashMap<String, K>,
    warnings: &mut Vec<&'static str>,
) -> Result<K, StoreError> {
    let Some(uid) = row.filled("message_uid") else {
        return Ok(key);
    };
    let restated = restated_uids(row, warnings)?;
    if let Some(first) = restated.iter().find_map(|uid| first_of_uid.get(uid)) {
        return Ok(first.clone());
    }
    if row.is("_compressed_summary") {
        return Ok(first_of_uid.get(uid).cloned().unwrap_or(key));
    }
    first_of_uid
        .entry(uid.to_owned())
        .or_insert_with(|| key.clone());
    Ok(key)
}

pub(super) fn has_restated_uid(
    row: &Row,
    warnings: &mut Vec<&'static str>,
) -> Result<bool, StoreError> {
    Ok(!restated_uids(row, warnings)?.is_empty())
}

/// The later copies of a tool result, and in a list for a person also those of a text that lost its spaces.
fn later_copies(rows: &[Row], is_displayed: bool) -> Result<HashSet<i64>, StoreError> {
    let mut later = later_results(rows)?;
    if is_displayed {
        later.extend(later_texts(rows)?);
    }
    Ok(later)
}

/// A float has no `Hash`.
fn time_key(row: &Row) -> u64 {
    row.time().to_bits()
}

fn later_results(rows: &[Row]) -> Result<HashSet<i64>, StoreError> {
    let results = || {
        rows.iter().filter_map(|row| {
            let is_result = row.text("role") == Some("tool")
                && (row.is("active") || row.is("compacted"))
                && row.filled("message_uid").is_some();
            let order = row.integer("display_order").filter(|_| is_result)?;
            Some((row, (row.text("message_uid"), time_key(row)), order))
        })
    };
    let mut first: HashMap<_, (&Row, i64)> = HashMap::new();
    for (row, key, order) in results() {
        if is_model_only(row, &mut Vec::new())? {
            continue;
        }
        match first.entry(key) {
            Entry::Occupied(mut known) if order < known.get().1 => {
                known.insert((row, order));
            }
            Entry::Occupied(_) => {}
            Entry::Vacant(place) => {
                place.insert((row, order));
            }
        }
    }
    Ok(results()
        .filter(|(row, key, order)| {
            first.get(key).is_some_and(|(original, place)| {
                place < order
                    && (!original.is("active") || original.cell("content") != row.cell("content"))
            })
        })
        .map(|(row, ..)| row.id())
        .collect())
}

fn later_texts(rows: &[Row]) -> Result<HashSet<i64>, StoreError> {
    let mut originals: HashMap<_, &Row> = HashMap::new();
    let mut later = HashSet::new();
    for row in rows {
        let (Some(role @ ("user" | "assistant")), Some(uid), Some(content)) = (
            row.text("role"),
            row.filled("message_uid"),
            row.text("content"),
        ) else {
            continue;
        };
        let kind = row.text("display_kind");
        if !(row.is("active") || row.is("compacted"))
            || kind == Some(STEER)
            || row.is("_compressed_summary")
            || row.cell("tool_calls") != ValueRef::Null
        {
            continue;
        }
        let key = |text| (uid, role, time_key(row), kind, text);
        if let Some(original) = originals.get(&key(content)) {
            if !original.is("active") || original.text("session_id") != row.text("session_id") {
                later.insert(row.id());
            }
            continue;
        }
        let stripped = strip(Wtf8::new(content)).as_str().unwrap_or(content);
        if stripped != content && !is_model_only(row, &mut Vec::new())? {
            originals.entry(key(stripped)).or_insert(row);
        }
    }
    Ok(later)
}

/// A mark that the copies of one message share.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Mark {
    Identity(Vec<u8>),
    Uid(String),
}

/// The rows that the user took back, and what is known of them.
#[derive(Default)]
struct TakenBack {
    times: HashSet<u64>,
    /// Whether the newest copy with this mark is such a row.
    is_last: HashMap<Mark, bool>,
    first: HashMap<Mark, i64>,
}

/// What a row that stays says about its copies.
#[derive(Default)]
struct Copies {
    identity: Option<Vec<u8>>,
    marks: Vec<Mark>,
    /// The first copy that the user took back.
    first_gone: Option<i64>,
}

impl TakenBack {
    fn is_one(row: &Row) -> bool {
        !row.is("active") && !row.is("compacted")
    }

    fn of(rows: &[Row]) -> Self {
        let gone = rows.iter().filter(|row| Self::is_one(row));
        Self {
            times: gone.map(time_key).collect(),
            ..Self::default()
        }
    }

    /// `None` if the user took this row back.
    fn copies_of(
        &mut self,
        row: &Row,
        has_more_parts: bool,
        warnings: &mut Vec<&'static str>,
    ) -> Result<Option<Copies>, StoreError> {
        if self.times.is_empty() {
            return Ok(Some(Copies::default()));
        }
        let (is_gone, uid) = (Self::is_one(row), row.filled("message_uid"));
        let stored = match row.cell("display_identity") {
            ValueRef::Blob(stored)
                if is_gone && !stored.is_empty() && row.text("display_kind") != Some(STEER) =>
            {
                Some(stored.to_vec())
            }
            _ => None,
        };
        let mut identity = None;
        if stored.is_none() && (is_gone || self.times.contains(&time_key(row))) {
            identity = Some(row.identity(warnings)?);
        }
        let by_identity = stored.or_else(|| identity.clone()).map(Mark::Identity);
        let mut marks = Vec::new();
        if has_more_parts || uid.is_none() {
            marks.extend(by_identity.clone());
        }
        marks.extend(uid.map(|uid| Mark::Uid(uid.to_owned())));
        let absorbed = row.uids("absorbed_message_uids", warnings);
        marks.extend(absorbed.into_iter().map(Mark::Uid));
        let each = marks.iter().map(|mark| (mark.clone(), is_gone));
        self.is_last.extend(each);
        if is_gone {
            for mark in marks.into_iter().chain(by_identity) {
                self.first.entry(mark).or_insert(row.id());
            }
            return Ok(None);
        }
        Ok(Some(Copies {
            identity,
            marks,
            first_gone: by_identity.and_then(|mark| self.first.get(&mark).copied()),
        }))
    }
}

/// Each message of the rows one time, in order. The rows are in the order of their ids. The live copy counts, or else
/// the newest one. With `is_displayed`, the rows also have those that the user took back: a message whose newest copy is
/// such a row is not in the list.
pub(super) fn distinct(
    rows: &[Row],
    is_displayed: bool,
    warnings: &mut Vec<&'static str>,
) -> Result<Vec<Shown>, StoreError> {
    struct Found {
        place: usize,
        marks: Vec<Mark>,
        position: i64,
    }

    let later = later_copies(rows, is_displayed)?;
    let mut groups = Groups::new(rows, &later)?;
    let mut taken_back = if is_displayed {
        TakenBack::of(rows)
    } else {
        TakenBack::default()
    };
    let mut found: IndexMap<Key, Found> = IndexMap::new();
    let mut first_of_uid = HashMap::new();
    for (at, row) in rows.iter().enumerate() {
        let id = row.id();
        let Some(copies) = taken_back.copies_of(row, groups.has_more_parts, warnings)? else {
            continue;
        };
        let (marks, identity) = (copies.marks, copies.identity);
        if is_model_only(row, warnings)? || later.contains(&id) {
            continue;
        }
        let key = match groups.place(at, row)? {
            Place::None => continue,
            Place::Of(key) if groups.has_more_parts && groups.is_single(&key) => {
                let identity = match identity {
                    Some(identity) => identity,
                    None => row.identity(warnings)?,
                };
                groups.handoff(row, key, &identity)
            }
            Place::Of(key) => key,
            Place::Open => Key::Identity(match identity {
                Some(identity) => identity,
                None => row.identity(warnings)?,
            }),
        };
        let key = fold(row, key, &mut first_of_uid, warnings)?;
        let position = match copies
            .first_gone
            .filter(|_| row.filled("message_uid").is_some())
        {
            Some(first) if row.integer("display_order") == Some(first) => first,
            _ => groups.linked.get(&id).copied().unwrap_or(id),
        };
        match found.entry(key) {
            indexmap::map::Entry::Vacant(free) => {
                free.insert(Found {
                    place: at,
                    marks,
                    position,
                });
            }
            indexmap::map::Entry::Occupied(mut known) => {
                let known = known.get_mut();
                let rank = |row: &Row| (row.integer("active").unwrap_or_default(), row.id());
                if rank(row) > rank(&rows[known.place]) {
                    known.place = at;
                    known.marks = marks;
                }
                known.position = known.position.min(position);
            }
        }
    }
    found.sort_by(|_, one, _, other| one.position.cmp(&other.position));
    Ok(found
        .into_iter()
        .filter(|(_, found)| {
            !found
                .marks
                .iter()
                .any(|mark| taken_back.is_last.get(mark) == Some(&true))
        })
        .map(|(key, found)| {
            let (place, time) = groups.shown(&key, found.place, rows);
            let removed = found
                .marks
                .iter()
                .filter_map(|mark| taken_back.first.get(mark));
            Shown {
                place,
                time,
                first: removed.copied().fold(found.position, i64::min),
                position: found.position,
            }
        })
        .collect())
}
