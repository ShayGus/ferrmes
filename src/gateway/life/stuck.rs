//! Chats that stop each gateway: a turn that hangs until somebody kills the gateway, and that the next gateway starts
//! again. It is `gateway/stuck_loop_counts.py` of Hermes.
//!
//! The file `.restart_failure_counts` has the number of stops in a row for each chat. After too many, the chat waits
//! for its user.

use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Mutex, PoisonError},
};

use serde_json::{Map, Value, json};

use super::records::{Record, remove};
use crate::gateway::{
    commands::step::{Step, except},
    files::{make_folder, read_object, replace_file},
    python::{is_true, write_json_line},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, members},
    },
};

/// Two chats can end at the same time. Each change reads the file, so only one of them can work with it.
static FILE: Mutex<()> = Mutex::new(());
/// The entry of the file with the last counted turn of each chat.
const STRIKES: &str = "_strikes";

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.stuck_loop_counts:read_restart_failure_counts",
        &[],
        |call, path: HermesPath| { Counts::read(&path.path).numbers }
    ),
    plain!(
        "gateway.stuck_loop_counts:increment_restart_failure_counts",
        &[],
        |call, path: HermesPath, strikes: Value| {
            let turns = turns_of(&strikes)?;
            change(&path.path, |old| {
                let mut new = Counts::default();
                for (chat, turn) in &turns {
                    new.take(old, chat);
                    new.add(chat, turn.as_ref());
                }
                *old = new;
            });
        }
    ),
    plain!(
        "gateway.stuck_loop_counts:add_restart_failure_counts",
        &[],
        |call, path: HermesPath, strikes: Value| {
            let turns = turns_of(&strikes)?;
            change(&path.path, |counts| {
                for (chat, turn) in &turns {
                    counts.add(chat, turn.as_ref());
                }
            });
        }
    ),
    plain!(
        "gateway.stuck_loop_counts:drop_restart_failure_counts",
        &[],
        |call, path: HermesPath, session_keys: Value| {
            let chats: Vec<&str> = members(&session_keys)?
                .iter()
                .filter_map(Value::as_str)
                .collect();
            forget(&path.path, &chats);
        }
    ),
    plain!(
        "gateway.stuck_loop_counts:clear_restart_failure_count",
        &[],
        |call, path: HermesPath, session_key: String| forget(&path.path, &[&session_key])
    ),
    flow!(
        "gateway.stuck_loop_counts:count_crash_left_turns",
        |call, max_age_seconds: Value| async {
            let runner = Live::argument(call, "runner");
            let turns: Value = runner
                .call("async_session_store.turn_strikes", [max_age_seconds])
                .await?;
            if is_true(&turns) {
                let path: HermesPath = runner.call("_stuck_loop_counts_path", ()).await?;
                let add = "gateway.stuck_loop_counts:add_restart_failure_counts";
                runner
                    .function::<Value>(
                        "gateway.stuck_loop_counts:asyncio.to_thread",
                        (runner.other(add), path, turns),
                    )
                    .await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.stuck_loop_counts:suspend_stuck_loop_sessions",
        |call, path: HermesPath, threshold: i64| async {
            suspend(&Live::argument(call, "store"), &path.path, threshold).await
        }
    ),
];

/// The conversation and the turn that a stop hit.
type Turn = [Value; 2];

/// `gateway.stuck_loop_counts:_load` of Hermes, and with it `gateway.stuck_loop_counts:_strike` of Hermes.
#[derive(Default)]
struct Counts {
    numbers: Map<String, Value>,
    turns: BTreeMap<String, Turn>,
}

impl Counts {
    /// A broken file has no numbers, because a gateway that stops must not fail here.
    fn read(path: &Path) -> Self {
        let mut numbers = read_object(path).unwrap_or_default();
        let turns = numbers.shift_remove(STRIKES);
        numbers.retain(|_, number| number.is_i64());
        let turns = turns
            .as_ref()
            .and_then(Value::as_object)
            .into_iter()
            .flatten();
        let turns = turns
            .filter(|(chat, _)| numbers.contains_key(*chat))
            .filter_map(|(chat, turn)| {
                let turn = <[Value; 2]>::try_from(turn.as_array()?.clone()).ok()?;
                Some((chat.clone(), turn))
            });
        let turns = turns.collect();
        Self { numbers, turns }
    }

    /// Writes the file: `gateway.stuck_loop_counts:_write_counts` of Hermes. Without a number there is no file.
    fn write(&self, path: &Path) {
        if self.numbers.is_empty() {
            remove(path);
            return;
        }
        let mut content = self.numbers.clone();
        let turns: Record = self
            .turns
            .iter()
            .map(|(chat, turn)| (chat.clone(), json!(turn)))
            .collect();
        if !turns.is_empty() {
            content.insert(STRIKES.to_owned(), turns.into());
        }
        let write = path.parent().map_or(Ok(()), make_folder);
        let written =
            write.and_then(|()| replace_file(path, |file| write_json_line(file, &content)));
        if written.is_err() {
            tracing::debug!(
                "Could not write restart-failure counters to {}",
                path.display()
            );
        }
    }

    fn take(&mut self, old: &mut Self, chat: &str) {
        if let Some(number) = old.numbers.get(chat) {
            self.numbers.insert(chat.to_owned(), number.clone());
            if let Some(turn) = old.turns.remove(chat) {
                self.turns.insert(chat.to_owned(), turn);
            }
        }
    }

    /// Counts a stop. A new conversation in the same chat begins at zero, and the same turn counts only once.
    fn add(&mut self, chat: &str, turn: Option<&Turn>) {
        if let (Some([conversation, turn]), Some([last_conversation, last_turn])) =
            (turn, self.turns.get(chat))
        {
            if conversation != last_conversation {
                self.numbers.shift_remove(chat);
            } else if is_true(turn) && turn == last_turn {
                return;
            }
        }
        let number = self.numbers.get(chat).and_then(Value::as_i64).unwrap_or(0);
        self.numbers.insert(chat.to_owned(), (number + 1).into());
        match turn {
            Some(turn) => self.turns.insert(chat.to_owned(), turn.clone()),
            None => self.turns.remove(chat),
        };
    }

    fn drop(&mut self, chat: &str) -> bool {
        self.turns.remove(chat);
        self.numbers.shift_remove(chat).is_some()
    }
}

/// The turns of an argument, a dictionary or only the names of the chats. It is
/// `gateway.stuck_loop_counts:_as_strikes` of Hermes.
fn turns_of(turns: &Value) -> Option<Vec<(String, Option<Turn>)>> {
    if let Some(chats) = members(turns) {
        return chats
            .iter()
            .map(|chat| Some((chat.as_str()?.to_owned(), None)))
            .collect();
    }
    let each = |(chat, turn): (&String, &Value)| {
        let turn = match turn {
            Value::Null => None,
            turn => Some(<[Value; 2]>::try_from(members(turn)?.clone()).ok()?),
        };
        Some((chat.clone(), turn))
    };
    turns.as_object()?.iter().map(each).collect()
}

fn change(path: &Path, work: impl FnOnce(&mut Counts)) {
    let _guard = FILE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut counts = Counts::read(path);
    work(&mut counts);
    counts.write(path);
}

/// Forgets the numbers of these chats. All others stay.
fn forget(path: &Path, chats: &[&str]) {
    let _guard = FILE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut counts = Counts::read(path);
    let dropped = chats.iter().filter(|chat| counts.drop(chat)).count();
    if dropped > 0 {
        counts.write(path);
    }
}

/// Lets each chat wait for its user that was at work in too many stops. Returns how many.
async fn suspend(store: &Live<'_>, path: &Path, most: i64) -> Step<usize> {
    let counts = Counts::read(path).numbers;
    let is_stuck = |number: &Value| number.as_i64().is_some_and(|number| number >= most);
    let stuck: Vec<&String> = counts
        .iter()
        .filter(|(_, number)| is_stuck(number))
        .map(|(chat, _)| chat)
        .collect();
    if stuck.is_empty() {
        return Ok(0);
    }
    let has = async |name: &str| {
        store
            .function::<bool>("builtins:hasattr", (store, name))
            .await
    };
    let mut done: Vec<String> = Vec::new();
    let mut is_saved = false;
    // An older store does not have the method, and neither does the one of some tests.
    if has("suspend_sessions").await? && !has("_mock_name").await? {
        if let Ok(chats) = except(store.call("suspend_sessions", [&stuck]).await)? {
            (done, is_saved) = (chats, true);
        }
    } else {
        for chat in &stuck {
            let work = async {
                let Some(entry) = store.make("_entries.get", [chat]).await? else {
                    return Ok(false);
                };
                let is_new = entry.is_true().await? && !is_true(&entry.field("suspended").await?);
                if is_new {
                    entry.set("suspended", true).await?;
                }
                Ok(is_new)
            };
            if except(work.await)?.unwrap_or_default() {
                done.push((*chat).clone());
            }
        }
        is_saved = done.is_empty() || except(store.call::<Value>("_save", ()).await)?.is_ok();
    }
    for chat in &done {
        let number = &counts[chat.as_str()];
        tracing::warn!(
            "Auto-suspended stuck session {chat} (active across {number} consecutive restarts — likely a stuck loop)"
        );
    }
    if is_saved {
        let forget = "gateway.stuck_loop_counts:drop_restart_failure_counts";
        let path = HermesPath {
            path: path.to_owned(),
        };
        store.function::<Value>(forget, (path, &stuck)).await?;
    }
    Ok(done.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_turn_counts_once() {
        let mut counts = Counts::default();
        let turn = |conversation: &str, turn: &str| [json!(conversation), json!(turn)];
        counts.add("chat", Some(&turn("a", "1")));
        counts.add("chat", Some(&turn("a", "1")));
        counts.add("chat", Some(&turn("a", "2")));
        assert_eq!(counts.numbers["chat"], 2);
        counts.add("chat", Some(&turn("b", "3")));
        assert_eq!(counts.numbers["chat"], 1);
        counts.add("chat", None);
        assert_eq!(
            (counts.numbers["chat"].clone(), counts.turns.len()),
            (json!(2), 0)
        );
    }

    #[test]
    fn turns_come_as_a_dictionary_or_as_names() {
        assert_eq!(turns_of(&json!(["a"])), Some(vec![("a".to_owned(), None)]));
        let turns = json!({"a": {"$tuple": ["c", null]}, "b": null});
        let turn = Some([json!("c"), Value::Null]);
        assert_eq!(
            turns_of(&turns),
            Some(vec![("a".to_owned(), turn), ("b".to_owned(), None)])
        );
    }
}
