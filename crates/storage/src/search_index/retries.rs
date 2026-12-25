//! When to try the repair of the indexes again, and what stops it.

use std::time::{Duration, Instant};

use ferrmes_types::Timestamp;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tracing::{error, warn};

use crate::{
    hermes_format::{LOG, python_json},
    holders::{Holder, command_line, end_orphans, foreign_holders},
    schema::meta,
};

use super::{DEFERRAL, Place};

pub(super) const FIRST_PAUSE: Duration = Duration::from_mins(1);
const LONGEST_PAUSE: Duration = Duration::from_hours(1);
/// After so many tries in so much time, the log says it louder, and programs that nobody uses are ended.
const MANY_TRIES: u64 = 3;
const LONG_TIME: f64 = 60.0;
/// After so many tries, the same programs will not end by themselves.
const TOO_MANY_TRIES: u64 = 10;
const TOO_LONG_TIME: f64 = 1800.0;

#[derive(Debug, Default)]
pub(super) struct Retries {
    next_try: Option<Instant>,
    pause: Duration,
    /// The programs that stopped the last try.
    stopped_by: Option<Vec<u32>>,
}

/// The note in `state_meta` that also other programs of Hermes read and write.
#[derive(Serialize)]
struct Deferral {
    // In the order of the alphabet, as Hermes writes it.
    attempts: u64,
    first_seen: f64,
    futile: bool,
    holder_pids: Vec<u32>,
    holders_attempts: u64,
    holders_since: f64,
    last_seen: f64,
}

/// The same note from an earlier try. An older Hermes did not write all of it.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Earlier {
    attempts: u64,
    first_seen: Option<f64>,
    holder_pids: Option<Vec<u32>>,
    holders_attempts: u64,
    holders_since: Option<f64>,
}

impl Retries {
    /// Whether it is time to try again. After each try the pause gets longer. But if another program ended, there is no
    /// reason to wait.
    pub(super) fn is_due(&mut self, place: Place<'_>) -> bool {
        let now = Instant::now();
        if self.next_try.is_some_and(|next_try| now < next_try) {
            let Some(stopped_by) = &self.stopped_by else {
                return false;
            };
            if numbers(&foreign_holders(place.database, place.hermes_home)) == *stopped_by {
                return false;
            }
            self.pause = Duration::ZERO;
        }
        let pause = self.pause.max(FIRST_PAUSE);
        self.next_try = Some(now + pause);
        self.pause = (pause * 2).min(LONGEST_PAUSE);
        true
    }

    pub(super) fn start_pauses_again(&mut self) {
        self.pause = Duration::ZERO;
    }

    pub(super) fn forget_pauses(&mut self) {
        self.next_try = None;
        self.pause = Duration::ZERO;
    }

    /// Whether other programs use the database, so that the repair must wait. Writes down how long it waits already.
    pub(super) fn is_stopped(
        &mut self,
        conn: &Connection,
        place: Place<'_>,
    ) -> rusqlite::Result<bool> {
        let mut holders = foreign_holders(place.database, place.hermes_home);
        if holders.is_empty() {
            return Ok(false);
        }
        let now = Timestamp::now().as_secs_f64();
        let earlier = meta::get(conn, DEFERRAL).ok().flatten();
        let earlier = earlier.and_then(|text| serde_json::from_str::<Earlier>(&text).ok());
        let earlier = earlier.unwrap_or_default();
        let mut pids = numbers(&holders);
        let mut note = Deferral {
            attempts: earlier.attempts + 1,
            first_seen: earlier
                .first_seen
                .filter(|first| (0.0..=now).contains(first))
                .unwrap_or(now),
            futile: false,
            holder_pids: Vec::new(),
            holders_attempts: earlier.holders_attempts + 1,
            holders_since: earlier.holders_since.unwrap_or(now),
            last_seen: now,
        };
        if earlier.holder_pids.as_ref() != Some(&pids) {
            note.holders_attempts = 1;
            note.holders_since = now;
        }
        let waits_long = note.attempts >= MANY_TRIES && now - note.first_seen >= LONG_TIME;
        if waits_long {
            let ended = end_orphans(place.database, &holders, Duration::from_mins(1));
            if !ended.is_empty() {
                error!(
                    target: LOG,
                    "Reaped inactive orphan Desktop backend(s) {ended:?} after {} state.db FTS rebuild deferrals; checking \
                     holders again.",
                    note.attempts,
                );
                holders = foreign_holders(place.database, place.hermes_home);
                pids = numbers(&holders);
            }
        }
        note.futile = !pids.is_empty()
            && note.holders_attempts >= TOO_MANY_TRIES
            && now - note.holders_since >= TOO_LONG_TIME;
        note.holder_pids.clone_from(&pids);
        meta::set(conn, DEFERRAL, &python_json(&note))?;
        if holders.is_empty() {
            self.stopped_by = None;
            return Ok(false);
        }
        log(&note, &holders, waits_long);
        self.stopped_by = Some(pids);
        Ok(true)
    }
}

fn log(note: &Deferral, holders: &[Holder], waits_long: bool) {
    let attempts = note.attempts;
    let holders = holders.iter().map(ToString::to_string);
    let holders = format!("[{}]", holders.collect::<Vec<_>>().join(", "));
    if note.futile {
        let programs = note.holder_pids.iter().map(|pid| {
            let command = command_line(*pid).map_or_else(
                || "<cmdline unavailable>".to_owned(),
                |arguments| arguments.join(" ").chars().take(120).collect(),
            );
            format!("pid {pid}: {command}")
        });
        error!(
            target: LOG,
            "state.db FTS repair has been blocked by the same holder(s) for {} deferrals over {:.0} min ({}); waiting is \
             futile. Stop ONLY the other holder(s) — this process keeps running and its own retry admits the rebuild within \
             {}s of the holder leaving. `hermes doctor` shows this.",
            note.holders_attempts,
            (note.last_seen - note.holders_since) / 60.0,
            programs.collect::<Vec<_>>().join(", "),
            FIRST_PAUSE.as_secs(),
        );
    } else if waits_long {
        error!(
            target: LOG,
            "state.db FTS repair remains blocked after {attempts} deferrals by holder(s) {holders}. Stop the listed \
             processes (this process's own retry then rebuilds), or run `hermes sessions optimize-storage` with every \
             holder stopped. `hermes doctor` reports this degraded state.",
        );
    }
    warn!(
        target: LOG,
        "Deferred stale state.db FTS rebuild while foreign processes hold the database or WAL sidecars ({holders}); \
         canonical writes and LIKE search remain available (deferral {attempts}).",
    );
}

/// The numbers of the programs, in order and each one time.
fn numbers(holders: &[Holder]) -> Vec<u32> {
    let mut pids: Vec<u32> = holders.iter().filter_map(|holder| holder.pid).collect();
    pids.sort_unstable();
    pids.dedup();
    pids
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn each_pause_is_longer_until_a_repair_works() {
        let home = tempfile::tempdir().unwrap();
        let place = Place {
            database: &home.path().join("state.db"),
            hermes_home: None::<&Path>,
        };
        let mut retries = Retries::default();
        let next_pause = |retries: &mut Retries| {
            assert!(retries.is_due(place));
            assert!(!retries.is_due(place));
            let pause = retries.next_try.take().unwrap() - Instant::now();
            // The number of whole minutes, some moments later.
            (pause.as_secs() + 30) / 60
        };
        for minutes in [1, 2, 4, 8, 16, 32, 60, 60] {
            assert_eq!(next_pause(&mut retries), minutes);
        }
        retries.start_pauses_again();
        assert_eq!(next_pause(&mut retries), 1);
        assert!(retries.is_due(place));
        assert!(!retries.is_due(place));
        retries.forget_pauses();
        assert_eq!(next_pause(&mut retries), 1);
    }
}
