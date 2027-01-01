//! Finds messages by their text.
//!
//! The word index finds whole words. The substring index finds parts of words, and Chinese, Japanese and Korean text. It
//! does not have the output of tools, the timed jobs and the helper chats, and the word index has only the start of a long
//! output. A search for these reads the messages themselves. The same happens while an index is damaged.
//!
//! The order of the ways is the one of `_search_messages_impl` in `search.py` of Hermes (MIT, see
//! `test-kit/HERMES-LICENSE`), and so are the lines for the log.

mod context;
mod query;
pub(crate) mod sql;

use std::time::Instant;

use ferrmes_types::{MessageId, Role, SessionId, Timestamp, UnusualValues, Wtf8Buf};
use rusqlite::{Connection, ffi, types::Value};
use tracing::{debug, info, warn};

use crate::{
    DatabaseSettings, StoreError,
    columns::is_truthy,
    error::{is_disk_error, is_index_damage, is_operational, sqlite_message},
    hermes_format::{LOG, cell_to_int, is_blank, repr::str_repr},
    schema::meta,
    search_index::{HIGH_WATER, PROGRESS, STALE, SUBSTRINGS, Usable, WORDS},
    store::SearchPlace,
};

use sql::{Found, Statement, Term};

/// The substring index leaves out the chats from these sources.
const NOT_IN_SUBSTRINGS: [&str; 2] = ["cron", "subagent"];

/// What to look for, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageSearch {
    /// Words, `"parts of a text"`, `AND`, `OR`, `NOT` and `start*`.
    pub text: String,
    /// Only chats from these sources.
    pub sources: Option<Vec<String>>,
    pub without_sources: Option<Vec<String>>,
    /// Only messages with these roles. An empty list allows each one.
    pub roles: Vec<Role>,
    /// A number below zero stands for no limit.
    pub limit: i64,
    pub offset: i64,
    pub order: SearchOrder,
    /// Also messages that the user took back, and each copy of a message.
    pub with_inactive: bool,
    /// Only chats that started at this time or later, in seconds since 1970.
    pub started_from: Option<i64>,
    /// Only chats that started before this time, in seconds since 1970.
    pub started_before: Option<i64>,
    pub sessions: Option<Vec<SessionId>>,
    /// Only what this chat no longer sends to the model, because Hermes made it shorter.
    pub compacted_in: Option<SessionId>,
    /// Whether each hit comes with the messages before and after it.
    pub needs_context: bool,
}

impl MessageSearch {
    /// The 20 best messages of all chats.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            sources: None,
            without_sources: None,
            roles: Vec::new(),
            limit: 20,
            offset: 0,
            order: SearchOrder::default(),
            with_inactive: false,
            started_from: None,
            started_before: None,
            sessions: None,
            compacted_in: None,
            needs_context: true,
        }
    }
}

/// Which hits come first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchOrder {
    /// A search without an index does not know it, and gives the newest first.
    #[default]
    Relevance,
    Newest,
    /// Chinese, Japanese and Korean text that is not in the substring index still comes with the newest first.
    Oldest,
}

impl SearchOrder {
    fn in_index(self) -> &'static str {
        match self {
            Self::Relevance => "rank",
            Self::Newest => "timestamp DESC, rank",
            Self::Oldest => "timestamp ASC, rank",
        }
    }
}

/// A found message.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchHit {
    /// A text in a file from an old Hermes. It is then in `unusual`.
    pub id: Option<MessageId>,
    pub session_id: Option<SessionId>,
    pub role: Role,
    /// The text near the found words. With an index, they are between `>>>` and `<<<`.
    pub snippet: Option<String>,
    pub timestamp: Option<Timestamp>,
    pub tool_name: Option<String>,
    pub source: Option<String>,
    pub model: Option<String>,
    pub session_started: Option<Timestamp>,
    /// The message before, this one and the one after.
    pub context: Vec<SearchContext>,
    pub unusual: UnusualValues,
}

/// A message near a found one, or the found one itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchContext {
    pub role: Role,
    /// The first 200 characters. The last one can be half of a surrogate pair.
    pub content: Wtf8Buf,
}

/// Does the search, and writes a line into the log if it took long.
pub(crate) fn search_messages(
    place: &SearchPlace<'_>,
    settings: &DatabaseSettings,
    search: &MessageSearch,
) -> Result<Vec<SearchHit>, StoreError> {
    let asked = Instant::now();
    let permit = place.permit();
    let started = Instant::now();
    let found = Run { place, search }.found();
    let elapsed = started.elapsed().as_secs_f64() * 1000.0;
    // The line needs no place, and others can wait for it.
    drop(permit);
    if elapsed >= settings.search_slow_ms() {
        let waited = (started - asked).as_secs_f64() * 1000.0;
        let rows = found
            .as_ref()
            .map_or_else(|_| "err".to_owned(), |found| found.len().to_string());
        let text: String = search.text.chars().take(200).collect();
        info!(
            target: LOG,
            "slow session search: path={} elapsed={elapsed:.0}ms admission_wait={waited:.0}ms rows={rows} query={}",
            way_of(place, &search.text),
            str_repr(text.as_str()),
        );
    }
    Ok(found?.into_iter().map(|found| found.hit).collect())
}

fn way_of(place: &SearchPlace<'_>, text: &str) -> &'static str {
    let usable = place.usable_index().get();
    if usable == Usable::OutOfUse {
        return "like_scan_fts_stale";
    }
    let query = query::sanitized(text);
    if query.is_empty() {
        "empty"
    } else if !query::has_cjk(&query) {
        "fts5"
    } else if usable == Usable::WordsAndSubstrings
        && query::has_only_long_cjk_terms(query::bare(&query))
    {
        "trigram"
    } else {
        "like_scan"
    }
}

struct Run<'a> {
    place: &'a SearchPlace<'a>,
    search: &'a MessageSearch,
}

impl Run<'_> {
    fn found(&self) -> Result<Vec<Found>, StoreError> {
        let mut found = self.without_context()?;
        if self.search.needs_context {
            context::add(self.place, &mut found);
        }
        Ok(found)
    }

    fn without_context(&self) -> Result<Vec<Found>, StoreError> {
        if is_blank(self.search.text.as_str()) {
            return Ok(Vec::new());
        }
        let query = query::sanitized(&self.search.text);
        if query.is_empty() {
            return Ok(Vec::new());
        }
        if self.search.roles.contains(&Role::Tool) {
            return self.in_messages(&query);
        }
        self.look_for_gap()?;
        match self.usable() {
            Usable::OutOfUse => return self.without_index(&query),
            Usable::Nothing => return Ok(Vec::new()),
            Usable::Words | Usable::WordsAndSubstrings => {}
        }
        let has_cjk = query::has_cjk(&query);
        let mut found = if has_cjk {
            self.cjk(&query)?
        } else {
            match self.in_index(WORDS, &query) {
                Ok(found) => found,
                Err(error) if error.is_operational() => return Ok(Vec::new()),
                Err(error) => {
                    if self.place.leave_index(&error)? {
                        return self.without_index(&query);
                    }
                    return Err(error);
                }
            }
        };
        self.add_from_gap(&query, &mut found)?;
        if found.is_empty() && !has_cjk {
            found = self.in_another_way(&query)?;
        }
        if found.is_empty() && self.usable() == Usable::OutOfUse {
            return self.without_index(&query);
        }
        Ok(found)
    }

    fn usable(&self) -> Usable {
        self.place.usable_index().get()
    }

    /// Another program can take the indexes out of use.
    fn look_for_gap(&self) -> Result<(), StoreError> {
        if !self.usable().has_words() {
            return Ok(());
        }
        match self.place.read(|conn| Ok(meta::has(conn, STALE)?)) {
            Ok(true) => self.place.usable_index().set(Usable::OutOfUse),
            Err(error @ StoreError::WriterInUseForRead { .. }) => return Err(error),
            // The search itself meets the same error, and says it.
            Ok(false) | Err(_) => {}
        }
        Ok(())
    }

    fn without_index(&self, query: &str) -> Result<Vec<Found>, StoreError> {
        let found = self.in_messages(query)?;
        if found.is_empty()
            && !query::has_cjk(query)
            && let Some(any) = query::any_of(query)
        {
            return self.in_messages(&any);
        }
        Ok(found)
    }

    /// Reads the messages with the same words as in an index.
    fn in_messages(&self, query: &str) -> Result<Vec<Found>, StoreError> {
        let groups = query::groups(query);
        let anchor = groups.iter().flatten().find(|part| !part.is_excluded);
        let Some(anchor) = anchor else {
            return Ok(Vec::new());
        };
        let groups = groups.iter().map(|group| {
            let parts = group.iter();
            Term::join(
                parts.map(|part| Term::part(part.text, part.is_excluded)),
                " AND ",
            )
        });
        let order = if self.search.order == SearchOrder::Oldest {
            "timestamp ASC, m.id ASC"
        } else {
            "timestamp DESC, m.id DESC"
        };
        self.scan(anchor.text, [Term::join(groups, " OR ")], order)
    }

    fn scan(
        &self,
        anchor: &str,
        terms: impl IntoIterator<Item = Term>,
        order: &str,
    ) -> Result<Vec<Found>, StoreError> {
        let page = (self.search.limit, self.search.offset);
        let statement = Statement::of_messages(anchor, terms, self.search, order, page);
        self.place.read(|conn| statement.run(conn))
    }

    /// The word index has each Chinese sign as part of a longer word, so it does not help here.
    fn cjk(&self, query: &str) -> Result<Vec<Found>, StoreError> {
        let query = query::without_end_stars(query);
        let query = query::bare(&query);
        let mut sources = self.search.sources.iter().flatten();
        let has_left_out_source =
            sources.any(|source| NOT_IN_SUBSTRINGS.contains(&source.as_str()));
        if self.usable() == Usable::WordsAndSubstrings
            && query::has_only_long_cjk_terms(query)
            && !has_left_out_source
            && let Some(found) = self.try_index("Trigram", SUBSTRINGS, &query::quoted(query))?
        {
            return Ok(found);
        }
        let mut terms = query::terms(query);
        if terms.is_empty() {
            terms.push(query);
        }
        let any = Term::join(terms.iter().map(|term| Term::has(term)), " OR ");
        self.scan(terms[0], [any], "timestamp DESC")
    }

    /// While Hermes makes the indexes again, they do not have some of the messages yet.
    fn add_from_gap(&self, query: &str, found: &mut Vec<Found>) -> Result<(), StoreError> {
        let Some((done, end)) = self.place.read(gap)? else {
            return Ok(());
        };
        let left = self.search.limit - i64::try_from(found.len()).unwrap_or(i64::MAX);
        let parts = query::parts(query);
        let Some(anchor) = parts.first() else {
            return Ok(());
        };
        if left <= 0 {
            return Ok(());
        }
        let too_large = |_| StoreError::TooLarge;
        let ids = Term::ids(
            i64::try_from(done).map_err(too_large)?,
            i64::try_from(end).map_err(too_large)?,
        );
        let terms = std::iter::once(ids).chain(parts.iter().map(|part| Term::has(part)));
        let page = (left, 0);
        let statement = Statement::of_messages(anchor, terms, self.search, "timestamp DESC", page);
        match self.place.read(|conn| statement.run(conn)) {
            Ok(more) => {
                let known: Vec<Value> = found.iter().map(|found| found.id.clone()).collect();
                found.extend(more.into_iter().filter(|more| !known.contains(&more.id)));
                Ok(())
            }
            Err(error) if error.is_operational() => {
                debug!(target: LOG, "Unindexed-gap supplement skipped: {}", error.log_message());
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    /// The words were not found. So this looks for parts of words, and then for messages with one of the words.
    fn in_another_way(&self, query: &str) -> Result<Vec<Found>, StoreError> {
        if self.usable() == Usable::WordsAndSubstrings && query::has_only_long_terms(query) {
            let parts = query::quoted(query::bare(query));
            let found = self.try_index("Trigram", SUBSTRINGS, &parts)?;
            if let Some(found) = found.filter(|found| !found.is_empty()) {
                return Ok(found);
            }
        }
        if self.usable() != Usable::OutOfUse
            && let Some(any) = query::any_of(query)
        {
            return Ok(self.try_index(ANY_WORD, WORDS, &any)?.unwrap_or_default());
        }
        Ok(Vec::new())
    }

    /// `None` if the index does not understand the query, or if it is damaged and now out of use.
    fn try_index(
        &self,
        name: &str,
        table: &str,
        query: &str,
    ) -> Result<Option<Vec<Found>>, StoreError> {
        match self.in_index(table, query) {
            Ok(found) => Ok(Some(found)),
            Err(error) if error.is_operational() => {
                if name == ANY_WORD {
                    debug!(target: LOG, "OR-relaxed FTS retry failed; keeping empty result\n{}", error.log_message());
                }
                Ok(None)
            }
            Err(error) => {
                if !self.place.leave_index(&error)? {
                    return Err(error);
                }
                warn!(
                    target: LOG,
                    "{name} FTS search hit a corruption error ({}); detached FTS and falling back to canonical LIKE.",
                    error.log_message(),
                );
                Ok(None)
            }
        }
    }

    fn in_index(&self, table: &str, query: &str) -> Result<Vec<Found>, StoreError> {
        let order = self.search.order;
        let statement = Statement::of_index(table, query, self.search, order.in_index());
        if order != SearchOrder::Relevance {
            return self.place.read(|conn| statement.run(conn));
        }
        let mut unexplained = None;
        let found = self.place.read(|conn| {
            unexplained = None;
            // Another program can make the index again between the error and its explanation.
            let _same_state = conn.unchecked_transaction()?;
            statement
                .run(conn)
                .map_err(|error| explained(conn, table, query, error, &mut unexplained))
        });
        match (found, unexplained) {
            (Err(_), Some(original)) => {
                self.place.note(&original);
                Err(original)
            }
            (found, _) => found,
        }
    }
}

/// The name in the log of the search for one of the words.
const ANY_WORD: &str = "OR-relaxed";

/// The place of the work that fills the indexes: what it did, and where it ends.
fn gap(conn: &Connection) -> Result<Option<(i128, i128)>, StoreError> {
    let end = match meta::value(conn, HIGH_WATER)? {
        Some(value) => cell_to_int((&value).into())?,
        None => return Ok(None),
    };
    if end <= 0 {
        return Ok(None);
    }
    let done = match meta::value(conn, PROGRESS)? {
        Some(value) if is_truthy((&value).into()) => cell_to_int((&value).into())?,
        _ => 0,
    };
    Ok(Some((done, end)))
}

/// `SQLite` sorts by rank in a statement inside the statement, and Python gets only the first number of an error in there.
/// So damage of the index looks like damage of the file, and Hermes asks the index without the sort. A disk error there
/// says nothing, so the read starts again, and `unexplained` has the first error for the case that this does not help.
fn explained(
    conn: &Connection,
    table: &str,
    query: &str,
    error: StoreError,
    unexplained: &mut Option<StoreError>,
) -> StoreError {
    let Some(error) = as_in_python(&error) else {
        return error;
    };
    let Err(reason) = rank_all(conn, table, query) else {
        return error;
    };
    let text = sqlite_message(&reason);
    if is_disk_error(&reason) {
        *unexplained = Some(error);
        return reason.into();
    }
    if is_operational(&reason) {
        debug!(target: LOG, "{table} rank-corruption probe could not run; keeping the original error\n{text}");
    } else if is_index_damage(&reason) {
        warn!(
            target: LOG,
            "{table} ranked MATCH reported bare SQLITE_CORRUPT; the index alone reports {text}, so this is index damage, \
             not a corrupt state.db",
        );
        return reason.into();
    } else {
        debug!(target: LOG, "{table} rank-corruption probe failed another way; keeping the original error\n{text}");
    }
    error
}

/// `rusqlite` asks for the whole number, also from the inner statement. The error of the outer one has a text about the
/// index, and Python gets its whole number too.
fn as_in_python(error: &StoreError) -> Option<StoreError> {
    const TEXT: &str = "database disk image is malformed";
    let StoreError::Sqlite(error) = error else {
        return None;
    };
    let is_bare = error
        .sqlite_error()
        .is_some_and(|error| error.extended_code.get() == ffi::SQLITE_CORRUPT);
    let text = sqlite_message(error);
    let is_inner = is_bare || (is_index_damage(error) && text == TEXT);
    let bare = ffi::Error::new(ffi::SQLITE_CORRUPT);
    is_inner.then(|| rusqlite::Error::SqliteFailure(bare, Some(text)).into())
}

fn rank_all(conn: &Connection, table: &str, query: &str) -> rusqlite::Result<()> {
    let mut statement = conn.prepare(&format!(
        "SELECT bm25({table}) FROM {table} WHERE {table} MATCH ?"
    ))?;
    let mut rows = statement.query([query])?;
    while rows.next()?.is_some() {}
    Ok(())
}
