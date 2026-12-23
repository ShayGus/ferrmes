//! The files that another program leaves in the home to say what its signal means.
//!
//! A service manager starts a gateway again that ended with an error. So `hermes gateway stop`, and a
//! new gateway that takes the place of this one, first write such a file, and then send SIGTERM. A
//! SIGTERM without such a file came from somewhere else, and the gateway must come back.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Map, Value};

use super::{health::read_object, home::ProfileHome, ownership::ProcessRecord};

/// An older file means nothing anymore.
const LIFETIME: TimeDelta = TimeDelta::seconds(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Marker {
    /// A person wants the gateway to stop.
    PlannedStop,
    /// A new gateway takes the place of this one.
    Takeover,
}

impl Marker {
    fn file(self) -> &'static str {
        match self {
            Self::PlannedStop => ".gateway-planned-stop.json",
            Self::Takeover => ".gateway-takeover.json",
        }
    }
}

/// The markers in one home, for one process.
pub(super) struct Markers {
    home: PathBuf,
    process: ProcessRecord,
}

impl Markers {
    pub(super) fn new(home: &ProfileHome, process: ProcessRecord) -> Self {
        Self {
            home: home.path().to_owned(),
            process,
        }
    }

    /// Whether another program wrote the marker for this process. The marker stays.
    pub(super) fn is_for_me(&self, marker: Marker) -> bool {
        self.read(marker)
            .is_some_and(|record| self.names_me(&record))
    }

    /// The same as [`Markers::is_for_me`], and removes the marker.
    ///
    /// A marker that names another home stays, because it can be on its way to that home's gateway.
    pub(super) fn take(&self, marker: Marker) -> bool {
        let Some(record) = self.read(marker) else {
            return false;
        };
        // Older versions of Hermes wrote only the home of the new gateway.
        let home = ["target_hermes_home", "replacer_hermes_home"]
            .into_iter()
            .filter_map(|name| record.get(name))
            .find(|home| !home.is_null());
        if home.is_some_and(|home| !self.is_my_home(home)) {
            return false;
        }
        remove(&self.home.join(marker.file()));
        self.names_me(&record)
    }

    /// Reads a marker that can still mean something. Any other one is removed.
    fn read(&self, marker: Marker) -> Option<Map<String, Value>> {
        let path = self.home.join(marker.file());
        let record = read_object(&path).filter(|record| !record.is_empty())?;
        let is_fresh = record
            .get("written_at")
            .and_then(Value::as_str)
            .and_then(parse_time)
            .is_some_and(|written_at| Utc::now() - written_at <= LIFETIME);
        if is_fresh && record.get("target_pid").and_then(Value::as_u64).is_some() {
            Some(record)
        } else {
            remove(&path);
            None
        }
    }

    /// Whether the marker names this process. The start time counts only if both sides know it.
    fn names_me(&self, marker: &Map<String, Value>) -> bool {
        marker.get("target_pid") == Some(&self.process.pid.into())
            && marker
                .get("target_start_time")
                .filter(|time| !time.is_null())
                .zip(self.process.start_time)
                .is_none_or(|(theirs, mine)| *theirs == mine)
    }

    fn is_my_home(&self, home: &Value) -> bool {
        home.as_str()
            .is_some_and(|home| fs::canonicalize(home).is_ok_and(|home| home == self.home))
    }
}

fn remove(path: &Path) {
    if let Err(error) = fs::remove_file(path)
        && error.kind() != io::ErrorKind::NotFound
    {
        tracing::debug!(%error, path = %path.display(), "cannot remove a file");
    }
}

/// Reads a time as Hermes does. Without a zone, it is not a time that Hermes wrote.
fn parse_time(text: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|time| time.to_utc())
}
