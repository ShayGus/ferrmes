//! The notes for a gateway that somebody stops on purpose. It is a part of `gateway/status.py` of Hermes.
//!
//! A service starts a gateway again when it ends with an error, and a gateway that gets the signal to stop ends with
//! one. So a new gateway that takes the place of the old one, and the command `hermes gateway stop`, write a note with
//! the number of the process first. A gateway that finds its own number there ends without an error.

use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use super::{
    homes::{
        AnyPath, HOME, HOMES, Homes, STOP_FILE, TAKEOVER_FILE, USER, as_path, own, real, user,
    },
    process,
    records::{PID, Record, conflict, object, read, remove, write},
    state::is_old,
    tokens::unknown_home,
};
use crate::gateway::{
    commands::step::{Step, is_a},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Object, Plain, Tuple},
    },
    time::now,
};

/// The file about an update that waits until the gateway has stopped. Only an update on Windows writes it.
const PAUSE: &str = "hermes_cli.update_pause_record:record_path()";
/// A note counts for this many seconds.
const LIFETIME: i64 = 60;
/// How long a gateway waits for another program that changes the file about an update.
const WAIT: f64 = 2.0;

pub(super) const RULES: &[Rule] = &[
    plain!("gateway.status:_update_pause_on_disk", &[PAUSE], |call| {
        let HermesPath { path } = call.need(PAUSE)?;
        has_pause(&path)
    }),
    plain!("gateway.status:_read_live_pid_marker", &[PAUSE], |call,
                                                              path: HermesPath,
                                                              ttl_s: i64| {
        let HermesPath { path: pause } = call.need(PAUSE)?;
        let note = Note::read(&path.path, ttl_s, &pause);
        note.map(|note| {
            let start = note.start().clone();
            let items = (Plain(note.record.into()), note.pid, start);
            Tuple { items }
        })
    })
    .alone(),
    plain!(
        "gateway.status:_pid_marker_names_self",
        &[PID],
        |call, target_pid: i64, target_start_time: Value| {
            is_us(call.need(PID)?, target_pid, &target_start_time)
        }
    )
    .alone(),
    flow!(
        "gateway.status:_consume_pid_marker_for_self",
        NOTES,
        |call, path: HermesPath, ttl_s: i64, keep: bool| async {
            let done = Live::optional(call, "on_consume");
            Notes::of(call)?.take(&path.path, ttl_s, done, keep).await
        }
    )
    .alone(),
    Rule::plain("gateway.status:write_takeover_marker", TAKEOVER, |call| {
        let given: Option<AnyPath> = call.get("target_home")?;
        let start: Value = call.get("target_start_time")?;
        // A home from the caller comes with the time that the caller checked.
        let is_known = start != json!(call.need::<Object>(UNSET)?);
        let start = is_known.then_some(start);
        let pid = call.get("target_pid")?;
        Some(write_takeover(call, pid, given.map(|AnyPath(home)| home), start)?.into())
    })
    .alone(),
    plain!("gateway.status:_write_marker", &[], |call, path: HermesPath, record: Plain| {
        write(&path.path, &record.0).is_ok()
    })
    .alone(),
    flow!("gateway.status:consume_takeover_marker_for_self", NOTES, |call| async {
        let notes = Notes::of(call)?;
        let home = notes.homes.real(&notes.homes.own).unwrap_or_else(|| notes.homes.own.clone());
        notes.take(&home.join(TAKEOVER_FILE), LIFETIME, None, false).await
    })
    .alone(),
    plain!("gateway.status:clear_takeover_marker", &[HOME, USER], |call| {
        let given: Option<AnyPath> = call.get("target_home")?;
        clear_takeover(call, given.map(|AnyPath(home)| home))?;
    })
    .alone(),
    plain!("gateway.status:write_planned_stop_marker", &[HOME, PID], |call, target_pid: i64| {
        let pid: i64 = call.need(PID)?;
        let note = json!({
            "target_pid": target_pid, "target_start_time": process::start(target_pid), "stopper_pid": pid,
            "written_at": now(),
        });
        write(&own(call)?.join(STOP_FILE), &note).is_ok()
    })
    .alone(),
    flow!(
        "gateway.status:_checkpoint_planned_stop",
        &[PAUSE],
        |call, path: HermesPath, record: Plain| async {
            let near = Live::argument(call, "path");
            let Some(HermesPath { path: pause }) = call.need(PAUSE) else {
                return Ok(());
            };
            // An update writes its file before its note, so it can be there only now.
            if has_pause(&pause) {
                let mark = async { of_update(&near, "mark_stop_consumed").call::<Value>("", (path, record)).await };
                of_update(&near, "_mutex").within("", [WAIT], mark).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!("gateway.status:consume_planned_stop_marker_for_self", NOTES, |call| take_stop(call)).alone(),
    plain!("gateway.status:planned_stop_marker_targets_self", &[HOME, PID, PAUSE], |call| {
        let HermesPath { path: pause } = call.need(PAUSE)?;
        let note = Note::read(&own(call)?.join(STOP_FILE), LIFETIME, &pause);
        let pid = call.need(PID)?;
        note.is_some_and(|note| is_us(pid, note.pid, note.start()))
    })
    .alone(),
];

const UNSET: &str = "gateway.status:_UNSET";
/// What [`write_takeover`] needs.
pub(super) const TAKEOVER: &[&str] = &[HOME, USER, PID, UNSET];
/// What [`Notes`] needs.
const NOTES: &[&str] = &[HOMES[0], HOMES[1], HOMES[2], HOMES[3], PID, PAUSE];

fn of_update<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("hermes_cli.update_pause_record:{name}"))
}

/// Whether an update still waits for a gateway. A folder that this user cannot read counts too.
fn has_pause(file: &Path) -> bool {
    let (Some(folder), Some(name)) = (
        file.parent(),
        file.file_name().and_then(|name| name.to_str()),
    ) else {
        return true;
    };
    let is_it = |entry: &str| {
        let rest = entry.strip_prefix(name);
        rest.is_some_and(|rest| {
            let is_claim = rest
                .strip_suffix(".claim")
                .is_some_and(|rest| rest.starts_with('.'));
            rest.is_empty() || is_claim
        })
    };
    match fs::read_dir(folder) {
        Ok(entries) => entries
            .flatten()
            .any(|entry| entry.file_name().to_str().is_some_and(is_it)),
        Err(error) => error.kind() != ErrorKind::NotFound,
    }
}

/// A note that still counts.
struct Note {
    record: Record,
    pid: i64,
}

impl Note {
    /// Reads a note. It removes one that is broken or too old, because no gateway can use it. But one that a gateway
    /// took can be all that tells an update that this gateway stops.
    fn read(path: &Path, seconds: i64, pause: &Path) -> Option<Self> {
        let record = read(path, false)
            .ok()?
            .filter(|record| !record.is_empty())?;
        let written = record.get("written_at").unwrap_or(&Value::Null);
        let pid = record
            .get("target_pid")
            .and_then(crate::gateway::python::whole_number);
        if let Some(pid) = pid.filter(|_| !is_old(written, seconds)) {
            return Some(Self { record, pid });
        }
        let is_accepted = record.get("accepted") == Some(&true.into());
        if !is_accepted || !has_pause(pause) {
            remove(path);
        }
        None
    }

    fn start(&self) -> &Value {
        self.record.get("target_start_time").unwrap_or(&Value::Null)
    }
}

/// Whether a note with this number is about this process. Without both times, the number alone decides.
fn is_us(own: i64, pid: i64, start: &Value) -> bool {
    pid == own && !conflict(start, &json!(process::start(pid)))
}

struct Notes<'a> {
    near: Live<'a>,
    homes: Homes,
    pid: i64,
    pause: PathBuf,
}

impl<'a> Notes<'a> {
    fn of(call: &'a Call) -> Step<Self> {
        let parts = || {
            let HermesPath { path } = call.need(PAUSE)?;
            Some((Homes::of(call)?, call.need(PID)?, path))
        };
        let (homes, pid, pause) = parts().ok_or_else(unknown_home)?;
        let near = Live::name(call, "gateway.status:logger");
        Ok(Self {
            near,
            homes,
            pid,
            pause,
        })
    }

    /// Whether a note tells this gateway to stop. It removes the note, and calls `done` before that.
    async fn take(
        &self,
        path: &Path,
        seconds: i64,
        done: Option<Live<'_>>,
        keeps: bool,
    ) -> Step<bool> {
        let Some(note) = Note::read(path, seconds, &self.pause) else {
            return Ok(false);
        };
        // A new note names the home that it is for. An old one only names the home of the new gateway.
        let is_here = |home: &Value| {
            home.as_str()
                .is_some_and(|home| self.homes.is_same(home.as_ref(), &self.homes.own))
        };
        let field = |name| note.record.get(name).filter(|home| !home.is_null());
        let home = field("target_hermes_home").or_else(|| field("replacer_hermes_home"));
        if home.is_some_and(|home| !is_here(home)) {
            return Ok(false);
        }
        let is_us = is_us(self.pid, note.pid, note.start());
        if let Some(done) = done.filter(|_| is_us) {
            let record = Plain(note.record.into());
            done.call::<Value>("", (as_path(path.to_owned()), record))
                .await?;
        }
        if !keeps {
            remove(path);
        }
        Ok(is_us)
    }
}

/// Writes the note for the gateway that this one replaces. A gateway of another home reads it in its own home.
pub(super) fn write_takeover(
    call: &Call,
    pid: i64,
    home: Option<PathBuf>,
    start: Option<Value>,
) -> Option<bool> {
    let user = user(call);
    let own = real(&own(call)?, user.as_deref())?;
    let home = match home {
        Some(home) => real(&home, user.as_deref())?,
        None => own.clone(),
    };
    let note = object(json!({
        "target_pid": pid,
        "target_start_time": start.unwrap_or_else(|| json!(process::start(pid))),
        "target_hermes_home": home.to_str()?,
        "replacer_pid": call.need::<i64>(PID)?,
        "replacer_hermes_home": own.to_str()?,
        "written_at": now(),
    }));
    Some(write(&home.join(TAKEOVER_FILE), &note.into()).is_ok())
}

pub(super) fn clear_takeover(call: &Call, home: Option<PathBuf>) -> Option<()> {
    let home = home.map_or_else(|| own(call), Some)?;
    remove(&real(&home, user(call).as_deref())?.join(TAKEOVER_FILE));
    Some(())
}

/// Whether the user stops this gateway. An update that waits for it must see the note or its own mark in each moment.
async fn take_stop(call: &Call) -> Step<bool> {
    let notes = Notes::of(call)?;
    let near = &notes.near;
    let path = notes.homes.own.join(STOP_FILE);
    let mark = near.other("gateway.status:_checkpoint_planned_stop");
    let take = notes.take(&path, LIFETIME, Some(mark), false);
    let taken = if has_pause(&notes.pause) {
        of_update(near, "_mutex").within("", [WAIT], take).await
    } else {
        // It is of an update that is over.
        let accepted: HermesPath = of_update(near, "_accepted_path")
            .call("", [as_path(path.clone())])
            .await?;
        remove(&accepted.path);
        take.await
    };
    match taken {
        Err(error) if is_a(near, &error, &["builtins:OSError"]).await? => {
            // The file about the update does not decide whether the user stops the gateway.
            let text = error.text();
            tracing::warn!(
                "Planned-stop checkpoint skipped ({text}); the stop request stays on disk"
            );
            let mark = of_update(near, "mark_stop_accepted");
            notes.take(&path, LIFETIME, Some(mark), true).await
        }
        taken => taken,
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use tempfile::TempDir;

    use super::*;

    #[test]
    fn a_note_that_nobody_can_use_goes_away() -> io::Result<()> {
        let folder = TempDir::new()?;
        let (note, pause) = (
            folder.path().join("note.json"),
            folder.path().join("updates/pause.json"),
        );
        let read = |record: Value| {
            write(&note, &record)?;
            Ok::<_, io::Error>((Note::read(&note, 60, &pause).is_some(), note.exists()))
        };
        let good = json!({"target_pid": 7, "written_at": now()});
        assert_eq!(read(good)?, (true, true));
        let old =
            json!({"target_pid": 7, "written_at": "2026-01-01T00:00:00+00:00", "accepted": true});
        assert_eq!(read(old.clone())?, (false, false));
        fs::create_dir(folder.path().join("updates"))?;
        fs::write(folder.path().join("updates/pause.json.7.claim"), "")?;
        assert_eq!(read(old)?, (false, true));
        assert_eq!(read(json!({"written_at": now()}))?, (false, false));
        Ok(())
    }
}
