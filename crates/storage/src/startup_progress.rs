//! Reports storage phase progress to the process's startup watchdog, if present.

use std::{
    sync::{OnceLock, mpsc},
    thread,
    time::Duration,
};

type Reporter = fn(Duration, &'static str) -> bool;
static REPORTER: OnceLock<Reporter> = OnceLock::new();

/// Install the process-wide reporter. It returns whether a startup watchdog received the lease.
pub fn install(reporter: Reporter) {
    let _installed = REPORTER.set(reporter);
}

pub(crate) fn report(duration: Duration, phase: &'static str) -> bool {
    REPORTER.get().is_some_and(|report| report(duration, phase))
}

pub(crate) fn during_check<T>(work: impl FnOnce() -> T) -> T {
    const PHASE: &str = "state_db_repair_integrity_check";
    const LEASE: Duration = Duration::from_mins(15);
    const RENEWAL: Duration = Duration::from_secs(60);
    if !report(LEASE, PHASE) {
        return work();
    }
    with_heartbeat(RENEWAL, || report(LEASE, PHASE), work)
}

fn with_heartbeat<T>(
    interval: Duration,
    renew: impl Fn() -> bool + Send,
    work: impl FnOnce() -> T,
) -> T {
    // One SQLite opcode can scan many pages without giving the SQLite progress callback a turn.
    thread::scope(|scope| {
        let (stop, stopped) = mpsc::channel::<()>();
        let heartbeat =
            thread::Builder::new().name("sqlite-lease-state_db_repair_integrity_check".into());
        let _thread = heartbeat.spawn_scoped(scope, move || {
            while stopped.recv_timeout(interval) == Err(mpsc::RecvTimeoutError::Timeout) {
                if !renew() {
                    break;
                }
            }
        });
        let result = work();
        drop(stop);
        result
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::{Store, StoreOptions, repair};

    thread_local! {
        static PHASES: RefCell<Option<Vec<(&'static str, f64)>>> = const { RefCell::new(None) };
    }

    // START-006: repair checks a real state.db under its lock and reports both leases to the watchdog.
    #[test]
    fn disk_watchdog_repair_reports_the_repair_and_integrity_leases() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let options = StoreOptions::default();
        let store = Store::open(&path, options.clone()).unwrap();
        store.close().unwrap();
        install(|length, phase| {
            PHASES.with_borrow_mut(|capture| {
                capture.as_mut().is_some_and(|phases| {
                    phases.push((phase, length.as_secs_f64()));
                    true
                })
            })
        });
        PHASES.with_borrow_mut(|capture| *capture = Some(Vec::new()));
        assert!(repair::repair(&path, &options));
        let actual = PHASES.with_borrow_mut(Option::take).unwrap();
        let oracle: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/gateway/hermes/disk-watchdog.json"
        ))
        .unwrap();
        assert_eq!(
            serde_json::to_value(actual).unwrap(),
            oracle["repair_phases"]
        );
    }

    // START-006 in ferrmes-7th.12.1: the check may renew without any callback from SQLite, but must stop at return.
    #[test]
    fn disk_watchdog_integrity_heartbeat_renews_a_parked_check_and_joins() {
        let (renewed, heard) = mpsc::channel();
        let sql = || {
            let db = rusqlite::Connection::open_in_memory().unwrap();
            db.execute_batch(
                "CREATE TABLE message(body TEXT); INSERT INTO message VALUES ('saved chat');",
            )
            .unwrap();
            heard.recv_timeout(Duration::from_secs(5)).unwrap();
            heard.recv_timeout(Duration::from_secs(5)).unwrap();
            db.query_one("PRAGMA integrity_check", [], |row| row.get::<_, String>(0))
                .unwrap()
        };
        let answer = with_heartbeat(
            Duration::from_millis(2),
            move || renewed.send(()).is_ok(),
            sql,
        );
        assert_eq!(answer, "ok");
        while heard.try_recv().is_ok() {}
        assert_eq!(heard.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    }
}
