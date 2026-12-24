//! A gateway that restarts again and again. It is `gateway/restart_loop_guard.py` of Hermes.
//!
//! An answer can stop its own gateway. The next gateway goes on with that answer, and it stops again. So a file has the
//! times of these starts. After some starts in a row, the gateway does not go on with the old answers. A second file
//! does the same for the message about the stop. If a file does not work, nothing is held back.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};

use super::{homes::AnyPath, records::remove};
use crate::gateway::{
    python::{json_dumps, number, parse},
    rules::{Call, Rule, macros::plain, values::HermesPath},
};

const HOME: &str = "gateway.restart_loop_guard:get_hermes_home()";
/// The home of the gateway itself. Its end is one end, also when it serves many profiles.
const OWN_HOME: &str = "gateway.restart_loop_guard:get_process_hermes_home()";
const NOW: &str = "gateway.restart_loop_guard:time.time()";
/// Only the newest starts can change something.
const MOST: usize = 50;

pub(super) const RULES: &[Rule] = &[
    plain!("gateway.restart_loop_guard:_state_path", &[HOME], |call| HermesPath { path: starts(call)? }),
    plain!("gateway.restart_loop_guard:_notice_state_path", &[OWN_HOME], |call| HermesPath { path: stops(call)? }),
    plain!("gateway.restart_loop_guard:_load_boots", &[HOME], |call| times(&given_or(call, starts)?, "boots")).alone(),
    plain!("gateway.restart_loop_guard:_save_boots", &[HOME], |call, boots: Vec<Value>| {
        save(&given_or(call, starts)?, &json!({"boots": boots}));
    })
    .alone(),
    plain!("gateway.restart_loop_guard:_chain_gap", &[], |call| gap(call)?),
    plain!("gateway.restart_loop_guard:_chain_ending_at", &[], |call, boots: Vec<f64>, ts: f64, gap: f64| {
        chain(&boots, ts, gap)
    }),
    plain!("gateway.restart_loop_guard:record_restart_interrupted_boot", &[HOME, NOW], |call| record(call)?).alone(),
    plain!("gateway.restart_loop_guard:clear", &[HOME], |call| remove(&starts(call)?)).alone(),
    plain!("gateway.restart_loop_guard:check_and_record", &[HOME, NOW], |call, max_restarts: usize| {
        let boots = record(call)?.len();
        let is_loop = max_restarts > 0 && boots >= max_restarts;
        if is_loop {
            tracing::warn!(
                "Restart-loop breaker TRIPPED: {boots} chained restart-interrupted gateway boots (no gap wider than \
                 {:.0}s; threshold {max_restarts}). Skipping auto-resume to break a suspected SIGTERM-respawn loop \
                 (#30719, #81642). Restart-interrupted sessions stay resume-pending and will continue on the next real \
                 user message. If this is a false positive, delete {}.",
                gap(call)?,
                starts(call)?.display()
            );
        }
        is_loop
    })
    .alone(),
    plain!("gateway.restart_loop_guard:_load_sent", &[], |call, path: HermesPath| times(&path.path, "sent")),
    plain!("gateway.restart_loop_guard:_load_chain_start", &[], |call, path: HermesPath| first_stop(&path.path)),
    plain!(
        "gateway.restart_loop_guard:_notice_chain_start",
        &[],
        |call, chain: Vec<f64>, stored: Vec<f64>, recorded: Option<f64>, ts: f64| begin(&chain, &stored, recorded, ts)
    ),
    plain!("gateway.restart_loop_guard:notice_loop_tripped", &[OWN_HOME, NOW], |call, max_restarts: usize| {
        let (path, now, gap) = (stops(call)?, now(call)?, gap(call)?);
        let stored = times(&path, "boots");
        let mut chain = chain(&stored, now, gap);
        let start = begin(&chain, &stored, first_stop(&path), now);
        let mut sent = times(&path, "sent");
        sent.retain(|time| !chain.is_empty() && *time >= start);
        chain.push(now);
        save_stops(&path, &chain, &sent, Some(start));
        let is_loop = max_restarts > 0 && sent.len() >= max_restarts;
        if is_loop {
            tracing::warn!(
                "Restart loop: {} home-channel shutdown notices already sent with no gap wider than {gap:.0}s; this \
                 one stays quiet until the gateway stays up. If this is a false positive, delete {}.",
                sent.len(),
                path.display()
            );
        }
        is_loop
    })
    .alone(),
    plain!("gateway.restart_loop_guard:record_notice_delivered", &[OWN_HOME, NOW], |call| {
        let path = stops(call)?;
        let mut sent = times(&path, "sent");
        sent.push(now(call)?);
        save_stops(&path, &times(&path, "boots"), &sent, first_stop(&path));
    })
    .alone(),
    Rule::plain("gateway.restart_loop_guard:_save_notice_state", &[], |call| {
        let HermesPath { path } = call.get("path")?;
        let (chain, sent): (Vec<f64>, Vec<f64>) = (call.get("boots")?, call.get("sent")?);
        save_stops(&path, &chain, &sent, call.get("start")?);
        Some(Value::Null.into())
    }),
];

fn starts(call: &Call) -> Option<PathBuf> {
    let AnyPath(home) = call.need(HOME)?;
    Some(home.join("gateway/restart_loop.json"))
}

fn stops(call: &Call) -> Option<PathBuf> {
    let AnyPath(home) = call.need(OWN_HOME)?;
    Some(home.join("gateway/lifecycle_notice_loop.json"))
}

fn given_or(call: &Call, usual: impl FnOnce(&Call) -> Option<PathBuf>) -> Option<PathBuf> {
    let path: Option<HermesPath> = call.get("path")?;
    path.map_or_else(|| usual(call), |HermesPath { path }| Some(path))
}

fn now(call: &Call) -> Option<f64> {
    let now: Option<f64> = call.get("now")?;
    now.or_else(|| call.need(NOW))
}

/// The longest time between two starts of the same loop. It is never shorter than the window of the settings.
fn gap(call: &Call) -> Option<f64> {
    let (window, gap): (f64, f64) = (call.get("window_seconds")?, call.get("max_gap_seconds")?);
    Some(window.max(gap).max(1.0))
}

fn read(path: &Path) -> Map<String, Value> {
    let text = fs::read_to_string(path).unwrap_or_default();
    match parse(text.trim_start_matches('\u{feff}')) {
        Ok(Value::Object(state)) => state,
        _ => Map::new(),
    }
}

fn times(path: &Path, name: &str) -> Vec<f64> {
    let state = read(path);
    let times = state
        .get(name)
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    times
        .filter(|time| time.is_number())
        .filter_map(number)
        .collect()
}

fn first_stop(path: &Path) -> Option<f64> {
    read(path)
        .get("start")
        .filter(|start| start.is_number())
        .and_then(number)
}

fn save(path: &Path, state: &Value) {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).ok();
    }
    if let Ok(text) = json_dumps(state) {
        fs::write(path, text).ok();
    }
}

fn save_stops(path: &Path, stops: &[f64], sent: &[f64], start: Option<f64>) {
    let mut state = json!({"boots": newest(stops), "sent": newest(sent)});
    if let Some(start) = start {
        state["start"] = start.into();
    }
    save(path, &state);
}

fn newest(times: &[f64]) -> &[f64] {
    &times[times.len().saturating_sub(MOST)..]
}

/// Writes down a start that has answers from before. Returns the starts of this loop.
fn record(call: &Call) -> Option<Vec<f64>> {
    let (path, now) = (starts(call)?, now(call)?);
    let mut boots = chain(&times(&path, "boots"), now, gap(call)?);
    boots.push(now);
    save(&path, &json!({"boots": newest(&boots)}));
    Some(boots)
}

/// The times before `end` without a longer gap between two of them. A longer gap means that the loop ended there.
fn chain(times: &[f64], end: f64, gap: f64) -> Vec<f64> {
    let mut times = times.to_vec();
    times.sort_by(|a, b| b.total_cmp(a));
    let mut last = end;
    let mut chain = Vec::new();
    for time in times {
        // The clock can go back. A time after `end` is no gap then.
        if time <= end {
            if last - time > gap {
                break;
            }
            last = time;
        }
        chain.push(time);
    }
    chain.reverse();
    chain
}

/// The first stop of a loop. The file forgets the oldest stops, but not the first one.
fn begin(chain: &[f64], stored: &[f64], known: Option<f64>, now: f64) -> f64 {
    let Some(first) = chain.first().copied() else {
        return now;
    };
    let is_whole = stored.iter().all(|time| *time >= first);
    known
        .filter(|_| is_whole)
        .map_or(first, |known| known.min(first))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_gap_ends_a_loop() {
        assert_eq!(chain(&[10.0, 500.0, 600.0], 700.0, 300.0), [500.0, 600.0]);
        assert_eq!(chain(&[10.0], 700.0, 300.0), [0.0; 0]);
        assert_eq!(chain(&[600.0, 900.0], 700.0, 300.0), [600.0, 900.0]);
    }

    #[test]
    fn the_first_stop_is_older_than_the_file() {
        assert_eq!(begin(&[5.0, 6.0], &[5.0, 6.0], Some(1.0), 7.0), 1.0);
        assert_eq!(begin(&[6.0], &[1.0, 6.0], Some(1.0), 7.0), 6.0);
        assert_eq!(begin(&[], &[], None, 7.0), 7.0);
    }
}
