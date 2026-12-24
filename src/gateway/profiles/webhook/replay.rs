//! The deliveries that already had their effect.
//!
//! Some routes act before the gateway saves the event, or without that: a timed job, a message to a chat, and events
//! that become one. This file is their only protection against an old request that somebody sends again after a restart.
//! So a file that is broken stops the delivery. It never counts as empty.

use std::{
    fs, io,
    path::Path,
    sync::{Mutex, PoisonError},
};

use serde_json::{Map, Value};

use crate::gateway::{
    files::replace_private_file,
    python::{NoValue, parse, write_json_line},
    rules::{
        Answer, HermesError, Rule,
        values::{HermesPath, Record, members},
    },
};

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain("gateway.platforms.webhook_replay:claim", &[], |call| {
        let HermesPath { path: home } = call.get("home")?;
        let (now, seconds) = (call.get("now")?, call.get("ttl")?);
        let key = key(
            &call.get::<String>("route")?,
            &call.get::<String>("delivery_id")?,
        );
        match claim(&home.join(FILE), key, now, seconds) {
            Ok(old) => Answer::of(&Record {
                class: "gateway.platforms.webhook_replay:Receipt".to_owned(),
                fields: serde_json::json!({"fresh": old.is_none(), "at": old.unwrap_or(now)}),
            }),
            Err(problem) => problem.answer(),
        }
    }),
    Rule::plain("gateway.platforms.webhook_replay:release", &[], |call| {
        let HermesPath { path: home } = call.get("home")?;
        let route: String = call.get("route")?;
        let ids: Value = call.get("delivery_ids")?;
        let keys = members(&ids)?
            .iter()
            .map(|id| Some(key(&route, id.as_str()?)));
        match release(&home.join(FILE), &keys.collect::<Option<Vec<_>>>()?) {
            Ok(()) => Some(Value::Null.into()),
            Err(problem) => problem.answer(),
        }
    }),
];

const FILE: &str = "webhook_replay_receipts.json";
const MOST: usize = 4096;

/// Each function reads the file and writes it again, so only one can do it at a time.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

enum Problem {
    /// Only Python can read the file.
    ForPython,
    Raise(HermesError),
}

impl Problem {
    /// The file is broken. The service has to send the delivery again.
    fn broken(path: &Path, what: &str) -> Self {
        let text = format!("replay receipt ledger {} {what}", path.display());
        Self::Raise(HermesError::new(
            "gateway.platforms.webhook_replay:LedgerUnavailable",
            text,
        ))
    }

    fn answer(self) -> Option<Answer> {
        match self {
            Self::ForPython => None,
            Self::Raise(error) => Some(Answer::raises(error)),
        }
    }
}

impl From<io::Error> for Problem {
    fn from(error: io::Error) -> Self {
        Self::Raise(HermesError::os(&error))
    }
}

/// `gateway.platforms.webhook_replay:_key` of Hermes.
fn key(route: &str, id: &str) -> String {
    format!("{}:{route}:{id}", route.chars().count())
}

/// Saves the time of a delivery. The result is the time of the first one, if there was one in the last seconds.
fn claim(path: &Path, key: String, now: f64, seconds: f64) -> Result<Option<f64>, Problem> {
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let mut times = read(path)?;
    times.retain(|(_, time)| now - *time < seconds);
    if let Some((_, time)) = times.iter().find(|(name, _)| *name == key) {
        return Ok(Some(*time));
    }
    times.push((key, now));
    if times.len() > MOST {
        times.sort_by(|(_, a), (_, b)| a.total_cmp(b));
        times.drain(..times.len() - MOST);
    }
    write(path, times)?;
    Ok(None)
}

/// Forgets deliveries that had no effect, so that the service can send them again.
fn release(path: &Path, keys: &[String]) -> Result<(), Problem> {
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let mut times = read(path)?;
    let all = times.len();
    times.retain(|(name, _)| !keys.contains(name));
    if times.len() < all {
        write(path, times)?;
    }
    Ok(())
}

/// `gateway.platforms.webhook_replay:_read` of Hermes.
fn read(path: &Path) -> Result<Vec<(String, f64)>, Problem> {
    let shown = path.display();
    let unreadable = |error: String| {
        tracing::warn!("[webhook] Replay receipt ledger {shown} is unreadable: {error}");
        Problem::broken(path, "is unreadable")
    };
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(unreadable(error.to_string())),
    };
    let text = String::from_utf8(bytes).map_err(|error| unreadable(error.to_string()))?;
    // A person can have written the file with an editor that puts a mark at its start.
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let content = match parse(text) {
        Ok(content) => content,
        Err(NoValue::OnlyPython) => return Err(Problem::ForPython),
        Err(NoValue::Broken) => return Err(unreadable("it is no JSON".to_owned())),
    };
    let Value::Object(times) = content else {
        tracing::warn!("[webhook] Replay receipt ledger {shown} is not a JSON object");
        return Err(Problem::broken(path, "is not a JSON object"));
    };
    let times = times.into_iter().map(|(name, time)| {
        let time = time.as_f64().ok_or_else(|| {
            tracing::warn!("[webhook] Replay receipt ledger {shown} has non-numeric timestamp");
            Problem::broken(path, "has non-numeric timestamp")
        })?;
        Ok((name, time))
    });
    times.collect()
}

fn write(path: &Path, times: Vec<(String, f64)>) -> io::Result<()> {
    let times = times.into_iter().map(|(name, time)| (name, time.into()));
    let times: Map<String, Value> = times.collect();
    replace_private_file(path, |file| write_json_line(file, &times))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_delivery_counts_one_time_until_it_is_old_or_released() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE);
        let claim = |id: &str, now| claim(&path, key("é", id), now, 10.0).ok().unwrap();
        assert_eq!(claim("a", 1.0), None);
        assert_eq!(claim("a", 10.5), Some(1.0));
        assert_eq!(claim("b", 10.5), None);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            r#"{"1:é:a": 1.0, "1:é:b": 10.5}"#
        );
        assert_eq!(claim("a", 11.0), None);
        release(&path, &[key("é", "a")]).ok().unwrap();
        assert_eq!(claim("a", 11.0), None);
    }

    #[test]
    fn a_broken_file_never_counts_as_empty() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE);
        for broken in ["", "[]", "{\"a\": \"1\"}", "{\"a\": true}", "{\"a\": 1"] {
            fs::write(&path, broken).unwrap();
            assert!(claim(&path, key("r", "a"), 1.0, 10.0).is_err(), "{broken}");
            assert_eq!(fs::read_to_string(&path).unwrap(), broken);
        }
    }
}
