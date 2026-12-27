//! Chats that a gateway saved without the key of their place, for example after a crash.
//!
//! No message can find such a chat again. The rules and the texts are those of
//! `persistence/sqlite/gateway/routing.py` of Hermes (MIT, see `test-kit/HERMES-LICENSE`).

use std::collections::HashMap;

use ferrmes_types::Timestamp;
use rusqlite::{Connection, OptionalExtension, Row, named_params};

use crate::{Store, StoreError};

const ORPHANS: &str = include_str!("orphans.sql");
const EARLIER_NEIGHBOURS: &str = include_str!("earlier_neighbours.sql");
const PARENT: &str = "SELECT d.id, d.session_key FROM sessions d
     WHERE d.id = :parent AND d.session_key IS NOT NULL AND COALESCE(d.source, '') = COALESCE(:source, '')
         AND (:owner IS NULL OR COALESCE(d.profile_name, :owner) = :profile)";
const ADOPT: &str = "UPDATE sessions
     SET session_key = d.session_key, chat_id = COALESCE(sessions.chat_id, d.chat_id),
         chat_type = COALESCE(sessions.chat_type, d.chat_type),
         thread_id = COALESCE(sessions.thread_id, d.thread_id),
         user_id = COALESCE(sessions.user_id, d.user_id),
         origin_json = COALESCE(sessions.origin_json, d.origin_json),
         display_name = COALESCE(sessions.display_name, d.display_name),
         parent_session_id = COALESCE(sessions.parent_session_id, d.id)
     FROM sessions d WHERE d.id = ?2 AND sessions.id = ?1 AND sessions.session_key IS NULL";
/// A search for the chat of a place takes a chat with another reason, so it could win again.
const RETIRE: &str =
    "UPDATE sessions SET ended_at = COALESCE(ended_at, ?), end_reason = 'superseded_by_repair'
     WHERE id = ?";

/// A chat with messages and without a key.
#[derive(Clone, Debug, PartialEq)]
pub struct Orphan {
    pub id: String,
    pub source: Option<String>,
    pub messages: i64,
    /// The chat that this one continues, or why nobody can say it.
    pub donor: Result<Donor, String>,
}

/// The earlier chat that gives its place to an [`Orphan`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Donor {
    pub id: String,
    pub session_key: String,
    pub evidence: &'static str,
}

impl Donor {
    fn from_row(row: &Row<'_>, evidence: &'static str) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            session_key: row.get(1)?,
            evidence,
        })
    }
}

impl Store {
    /// The chats without a key. A chat without a parent belongs to the only earlier chat that ended at most `gap` seconds
    /// before its start.
    ///
    /// # Errors
    ///
    /// If nobody can read the file.
    pub fn orphans(&self, gap: f64) -> Result<Vec<Orphan>, StoreError> {
        let owner = self.store_owner();
        let mut orphans = self.read_once(|conn| {
            let mut statement = conn.prepare(ORPHANS)?;
            let mut rows = statement.query([])?;
            let mut orphans = Vec::new();
            while let Some(row) = rows.next()? {
                orphans.push(Orphan {
                    id: row.get("id")?,
                    source: row.get("source")?,
                    messages: row.get("message_count")?,
                    donor: find_donor(conn, row, owner.as_deref(), gap)?,
                });
            }
            Ok(orphans)
        })?;
        let mut claims = HashMap::<_, usize>::new();
        for donor in orphans.iter().flat_map(|orphan| &orphan.donor) {
            *claims.entry(donor.id.clone()).or_default() += 1;
        }
        for orphan in &mut orphans {
            if orphan
                .donor
                .as_ref()
                .is_ok_and(|donor| claims[&donor.id] > 1)
            {
                orphan.donor =
                    Err("ambiguous: more than one unkeyed session claims this predecessor".into());
            }
        }
        Ok(orphans)
    }

    /// Gives the place of one chat to another one, and ends the first one. Returns `false` if one of them changed since
    /// [`orphans`](Self::orphans), and changes nothing then.
    ///
    /// # Errors
    ///
    /// If nobody can write the file.
    pub fn adopt_orphan(&self, orphan: &str, donor: &str) -> Result<bool, StoreError> {
        if orphan.is_empty() || donor.is_empty() || orphan == donor {
            return Ok(false);
        }
        let owner = self.store_owner();
        self.write(|tx| {
            let read = |id| {
                tx.query_row(
                    "SELECT session_key, source, profile_name FROM sessions WHERE id = ?",
                    [id],
                    |row| {
                        let text = |at| {
                            let text = row.get::<_, Option<String>>(at)?;
                            Ok::<_, rusqlite::Error>(text.unwrap_or_default())
                        };
                        Ok((text(0)?, text(1)?, text(2)?))
                    },
                )
                .optional()
            };
            let (Some(from), Some(to)) = (read(donor)?, read(orphan)?) else {
                return Ok(false);
            };
            let has_other_owner = owner.as_ref().is_some_and(|owner| {
                let of = |name: String| if name.is_empty() { owner.clone() } else { name };
                of(from.2) != of(to.2)
            });
            if from.0.is_empty() || !to.0.is_empty() || from.1 != to.1 || has_other_owner {
                return Ok(false);
            }
            tx.execute(ADOPT, [orphan, donor])?;
            tx.execute(RETIRE, (Timestamp::now().as_secs_f64(), donor))?;
            Ok(true)
        })
    }
}

fn find_donor(
    conn: &Connection,
    orphan: &Row<'_>,
    owner: Option<&str>,
    gap: f64,
) -> Result<Result<Donor, String>, StoreError> {
    let text = |name| orphan.get::<_, Option<String>>(name);
    let source = text("source")?;
    let profile = text("profile_name")?.filter(|name| !name.is_empty());
    let profile = profile.as_deref().or(owner);
    if let Some(parent) = text("parent_session_id")?.filter(|id| !id.is_empty()) {
        let donor = conn
            .prepare_cached(PARENT)?
            .query_row(
                named_params! {":parent": parent, ":source": source, ":owner": owner, ":profile": profile},
                |row| Donor::from_row(row, "lineage"),
            )
            .optional()?;
        return Ok(donor.ok_or_else(|| {
            "parent session carries no gateway identity of this source".to_owned()
        }));
    }
    let started_at = orphan.get::<_, Option<f64>>("started_at")?.unwrap_or(0.0);
    let mut donors = conn
        .prepare_cached(EARLIER_NEIGHBOURS)?
        .query_map(
            named_params! {
                ":orphan": text("id")?, ":source": source, ":user": text("user_id")?, ":owner": owner,
                ":profile": profile, ":from": started_at - gap, ":to": started_at + gap,
                ":last_active": orphan.get::<_, Option<f64>>("last_active")?,
            },
            |row| Donor::from_row(row, "contiguity"),
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(match (donors.pop(), donors.is_empty()) {
        (Some(donor), true) => Ok(donor),
        (Some(_), false) => {
            Err("ambiguous: more than one keyed predecessor matches this window".to_owned())
        }
        (None, _) => {
            let gap = if gap.is_nan() {
                "nan".to_owned()
            } else {
                format!("{gap:.0}")
            };
            Err(format!(
                "no keyed predecessor fell quiet within {gap}s of this session's start"
            ))
        }
    })
}
