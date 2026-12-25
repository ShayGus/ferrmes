//! Ends a gateway that runs, so that this one can take its place.
//!
//! The log lines are texts from Hermes (MIT, see test-kit/HERMES-LICENSE).

use std::{thread, time::Duration};

use chrono::Utc;
use rustix::process::{Pid, Signal, kill_process};
use serde_json::json;

use super::{
    home::ProfileHome,
    ownership::{RunningGateway, replace_file},
    stopping::TAKEOVER,
};

/// How often to look if the old gateway has ended, and the time between two looks.
const AFTER_A_REQUEST: (u32, Duration) = (20, Duration::from_millis(500));
const AFTER_A_KILL: (u32, Duration) = (20, Duration::from_millis(250));

/// Asks the old gateway to stop, and kills it if it does not. Returns whether it is gone.
pub(super) fn end(old: &RunningGateway, home: &ProfileHome) -> bool {
    let pid = old.pid;
    tracing::info!(target: "gateway.run", "Replacing existing gateway instance (PID {pid}) with --replace.");
    let note = home.path().join(TAKEOVER);
    // With the note, the old gateway ends without an error. A service manager then does not start it again.
    let written = replace_file(&note, |file| {
        let note = json!({
            "target_pid": pid,
            "target_start_time": old.start_time,
            "target_hermes_home": home.id(),
            "replacer_pid": std::process::id(),
            "replacer_hermes_home": home.id(),
            "written_at": Utc::now().to_rfc3339(),
        });
        Ok(serde_json::to_writer(file, &note)?)
    });
    if let Err(error) = written {
        tracing::debug!(target: "gateway.run", "Could not write takeover marker: {error}");
    }
    let is_gone = end_process(old);
    // An old gateway that was killed did not take its note.
    std::fs::remove_file(note).ok();
    is_gone
}

fn end_process(old: &RunningGateway) -> bool {
    let pid = old.pid;
    let Some(process) = i32::try_from(pid).ok().and_then(Pid::from_raw) else {
        return false;
    };
    let has_ended = |(looks, pause): (u32, Duration)| {
        (0..looks).any(|_| {
            let is_gone = !old.is_alive();
            if !is_gone {
                thread::sleep(pause);
            }
            is_gone
        })
    };
    match kill_process(process, Signal::TERM) {
        Err(rustix::io::Errno::SRCH) => return true,
        Err(_) => {
            tracing::error!(target: "gateway.run", "Permission denied killing PID {pid}. Cannot replace.");
            return false;
        }
        Ok(()) => {}
    }
    if has_ended(AFTER_A_REQUEST) {
        return true;
    }
    tracing::warn!(target: "gateway.run", "Old gateway (PID {pid}) did not exit after SIGTERM, sending SIGKILL.");
    // The old one can have ended since the last look, and then a new process can have its number.
    if old.is_the_same() {
        // The next looks show if this worked.
        kill_process(process, Signal::KILL).ok();
    }
    if has_ended(AFTER_A_KILL) {
        return true;
    }
    tracing::error!(
        target: "gateway.run",
        "Old gateway (PID {pid}) still appears alive after SIGKILL; aborting replacement to avoid a duplicate gateway."
    );
    false
}
