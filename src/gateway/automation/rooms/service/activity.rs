//! What each member does now: the tool of its turn, and when it did something the last time. The list of the rooms shows
//! it. The list of it is in Python, because the frames of the older terminal server write there too.

use serde_json::{Map, Value, json};

use crate::gateway::busy::{NONE, made};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple},
    },
    turn::tools::{or_nothing, tell},
};

const HOOK: &str = "on_room_member_activity";
const MOST: usize = 512;
const LETTERS: usize = 128;
/// The time of the last work changes the look of a room only in steps of this many seconds.
const STEP: f64 = 30.0;
const LOCK: &str = "tui_gateway.hosted_room_member_activity:_progress_lock";
const LIST: &str = "tui_gateway.hosted_room_member_activity:_progress";
/// The frames of a turn that show what the member does, and their names for a plugin.
const FRAMES: [(&str, &str); 7] = [
    ("tool.start", STARTED),
    ("tool.complete", COMPLETED),
    ("tool.output_risk", "tool.output_risk"),
    ("message.delta", "message.delta"),
    ("message.interim", "message.interim"),
    ("reasoning.delta", "reasoning.delta"),
    ("error", "turn.error"),
];
/// `tui_gateway.hosted_room_member_activity:forget_task_progress` of Hermes, for a turn that is over.
pub(super) const FORGET: &str = "tui_gateway.hosted_room_member_activity:forget_task_progress";
const STARTED: &str = "tool.started";
const COMPLETED: &str = "tool.completed";
const COORDINATES: [&str; 6] = [
    "room_id",
    "thread_id",
    "member_id",
    "turn_id",
    "task_id",
    "execution_generation",
];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.hosted_room_member_activity:record_task_progress",
        |call,
         room_id: Value,
         task_id: String,
         execution_generation: i64,
         info: Dictionary,
         owner: Value| async {
            let list = List::of(&Live::name(call, LIST));
            let update = reported(&info, &task_id, execution_generation);
            let key = key(owner, room_id, task_id);
            list.locked(list.write(&key, execution_generation, update))
                .await
        }
    ),
    flow!(FORGET, |call,
                   room_id: Value,
                   task_id: String,
                   execution_generation: i64,
                   owner: Value| async {
        let list = List::of(&Live::name(call, LIST));
        let key = key(owner, room_id, task_id);
        let forget = async {
            let entry = list.entry(&key).await?;
            if entry.is_some_and(|entry| generation(&entry) > Some(execution_generation)) {
                // The next attempt can have its first frame already.
                return Ok(());
            }
            tell(&list.0, "pop", (&key, Value::Null)).await?;
            // An empty entry of the next attempt: a late frame of this one cannot come back then.
            list.write(&key, execution_generation + 1, Dictionary::default())
                .await
        };
        list.locked(forget).await
    }),
    flow!(
        "tui_gateway.hosted_room_member_activity:live_progress",
        |call| async {
            let list = List::of(&Live::name(call, LIST));
            let all = made("builtins:dict", &[Object::name(LIST)]);
            let all: Dictionary = list.locked(list.0.function("builtins:dict", [all])).await?;
            Ok(all.0.iter().filter_map(shown).collect::<Vec<_>>())
        }
    ),
    flow!(
        "tui_gateway.hosted_room_member_activity:task_is_active",
        |call, room_id: Value, task_id: String, execution_generation: i64, owner: Value| async {
            let list = List::of(&Live::name(call, LIST));
            let key = key(owner, room_id, task_id);
            let entry = list.of_attempt(&key, execution_generation).await?;
            Ok(entry.some("active").is_some())
        }
    ),
    flow!(
        "tui_gateway.hosted_room_member_activity:task_progress",
        |call, room_id: Value, task_id: String, execution_generation: i64, owner: Value| async {
            let list = List::of(&Live::name(call, LIST));
            let key = key(owner, room_id, task_id);
            let entry = list.of_attempt(&key, execution_generation).await?;
            Ok(work_of(entry))
        }
    ),
    flow!(
        "tui_gateway.hosted_room_member_activity:emit_room_member_activity",
        |call, hosted_task: Dictionary, kind: Value, payload: Value, seq: Value| async {
            let payload = Dictionary::or_empty(Some(&payload));
            tell_plugins(&Live::name(call, LIST), &hosted_task, &kind, payload, seq).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_member_activity:project_room_member_activity",
        |call, frame: Dictionary| async {
            let Some((params, kind, payload)) = seen(&frame) else {
                return Ok(false);
            };
            let sessions = Live::argument(call, "sessions");
            let id = or_nothing(&params.value("session_id"));
            let Some(chat) = sessions.make("get", [id]).await? else {
                return Ok(false);
            };
            let task: Value = chat.call("get", ["_hosted_room_task"]).await?;
            let Some(task) = Dictionary::of(&task) else {
                return Ok(false);
            };
            let id = or_nothing(&task.value("task_id"));
            if let Some(attempt) = task.value("execution_generation").as_i64()
                && !id.is_empty()
            {
                let owner = or_nothing(&task.value("owner"));
                let key = key(owner.into(), str_of(&task.value("room_id")).into(), id);
                note(&sessions, &key, attempt, kind, &payload).await?;
            }
            tell_plugins(&sessions, &task, &kind.into(), payload, params.value("seq")).await
        }
    )
    .keeps(&["sessions"]),
];

/// What the list has about this attempt.
pub(super) async fn of_attempt(
    near: &Live<'_>,
    owner: &Value,
    (room, task): (Value, String),
    attempt: i64,
) -> Done<Dictionary> {
    let key = key(owner.clone(), room, task);
    List::of(near).of_attempt(&key, attempt).await
}

/// The tool of a member, and the time of its last work.
pub(super) fn work_of(mut entry: Dictionary) -> Dictionary {
    entry
        .0
        .retain(|(key, value)| (key == "tool" || key == "progress_at") && !value.is_null());
    entry
}

type Key = Tuple<(Value, Value, String)>;

fn key(owner: Value, room: Value, task: String) -> Key {
    Tuple {
        items: (owner, room, task),
    }
}

fn generation(entry: &Dictionary) -> Option<i64> {
    entry.value("generation").as_i64()
}

/// The list of all turns that this program saw. The oldest one goes when it is full.
struct List<'a>(Live<'a>);

impl<'a> List<'a> {
    fn of(near: &Live<'a>) -> Self {
        Self(near.other(LIST))
    }

    async fn locked<T>(&self, work: impl Future<Output = Done<T>>) -> Done<T> {
        self.0.other(LOCK).hold("", work).await
    }

    async fn entry(&self, key: &Key) -> Done<Option<Dictionary>> {
        self.0.call("get", [key]).await
    }

    /// The entry, if it belongs to this attempt.
    async fn of_attempt(&self, key: &Key, attempt: i64) -> Done<Dictionary> {
        let entry = self.locked(self.entry(key)).await?;
        let entry = entry.filter(|entry| generation(entry) == Some(attempt));
        Ok(entry.unwrap_or_default())
    }

    /// Writes what is new for an attempt. An older attempt cannot write over a newer one.
    /// `tui_gateway.hosted_room_member_activity:_store` of Hermes.
    async fn write(&self, key: &Key, attempt: i64, update: Dictionary) -> Done<()> {
        let known = self.entry(key).await?;
        if known.is_some() {
            tell(&self.0, "move_to_end", [key]).await?;
        }
        let known = known.filter(|known| generation(known) >= Some(attempt));
        if known
            .as_ref()
            .is_some_and(|known| generation(known) > Some(attempt))
        {
            return Ok(());
        }
        let mut entry = known.unwrap_or_else(|| {
            let new =
                json!({"generation": attempt, "tool": null, "progress_at": null, "active": false});
            Dictionary::or_empty(Some(&new))
        });
        entry.update(update);
        self.0.put("", key, entry).await?;
        for _ in MOST..self.0.length().await? {
            self.0
                .call_named::<()>("popitem", (), json!({"last": false}))
                .await?;
        }
        Ok(())
    }
}

/// What a member says about its turn. The time comes from the clock of the member.
fn reported(info: &Dictionary, task: &str, attempt: i64) -> Dictionary {
    // `tui_gateway.hosted_room_member_activity:_generation` of Hermes.
    let said = info.value("execution_generation").as_i64();
    let is_own =
        or_nothing(&info.value("task_id")) == task && said.is_none_or(|said| said == attempt);
    let is_active = is_own && said == Some(attempt) && info.value("active") == true;
    let mut update = Dictionary::default();
    update.put("active", is_active);
    if let Some(time) = info.value("progress_at").as_f64().filter(|_| is_own) {
        let tool = info.value("tool");
        let tool = tool.as_str().filter(|tool| !tool.is_empty());
        let tool = tool.map(|tool| tool.chars().take(LETTERS).collect::<String>());
        update.put("tool", tool);
        update.put("progress_at", time);
    }
    update
}

/// One row for the look of the rooms, or nothing for an entry that only stops a late frame.
fn shown((key, entry): &(Value, Value)) -> Option<Tuple<Vec<Value>>> {
    let key = crate::gateway::rules::values::members(key)?;
    let entry = Dictionary::of(entry)?;
    let [owner, room, task] = key.as_slice() else {
        return None;
    };
    let is_active = entry.some("active").is_some();
    let time = entry.value("progress_at").as_f64();
    let tool = entry.value("tool");
    if entry.some("tool").is_none() && !is_active && time.is_none() {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a time in steps of 30 seconds"
    )]
    let step = time.map(|time| (time / STEP).floor() as i64);
    let items = [room, owner, task].map(Value::clone).into_iter();
    let more = [
        entry.value("generation"),
        tool,
        is_active.into(),
        step.into(),
    ];
    Some(Tuple {
        items: items.chain(more).collect(),
    })
}

/// Keeps what a frame says. `tui_gateway.hosted_room_member_activity:_note_progress` of Hermes.
async fn note(
    near: &Live<'_>,
    key: &Key,
    attempt: i64,
    kind: &str,
    payload: &Dictionary,
) -> Done<()> {
    let now = made("tui_gateway.hosted_room_member_activity:time.time", &NONE);
    let mut update = Dictionary::default();
    update.put("progress_at", now);
    if kind == STARTED {
        let tool = or_nothing(&payload.value("name"));
        update.put("tool", Some(tool).filter(|tool| !tool.is_empty()));
    } else if kind == COMPLETED {
        update.put("tool", Value::Null);
    }
    let list = List::of(near);
    list.locked(list.write(key, attempt, update)).await
}

/// The arguments, the name and the content of a frame that shows what a member does.
fn seen(frame: &Dictionary) -> Option<(Dictionary, &'static str, Dictionary)> {
    let params = Dictionary::of(&frame.value("params"))?;
    if frame.value("method") == "event" {
        let of = or_nothing(&params.value("type"));
        let (_, kind) = FRAMES.iter().find(|(frame, _)| *frame == of)?;
        let payload = Dictionary::of(&params.value("payload")).unwrap_or_default();
        return Some((params, kind, payload));
    }
    if !frame.has("id") || or_nothing(&frame.value("method")) != "approval" {
        return None;
    }
    let mut payload = params.clone();
    payload.remove(&"session_id".into());
    Some((params, "request.opened", payload))
}

/// Tells each plugin that wants to know what the members do. Whether there is one.
async fn tell_plugins(
    near: &Live<'_>,
    task: &Dictionary,
    kind: &Value,
    payload: Dictionary,
    seq: Value,
) -> Done<bool> {
    let coordinates = COORDINATES.map(|field| (field.to_owned(), task.value(field)));
    let mut named = Map::from_iter(coordinates);
    named.extend([
        ("kind".to_owned(), kind.clone()),
        ("seq".to_owned(), seq),
        ("payload".to_owned(), payload.into()),
    ]);
    let queue = near.other("agent.plugin_stream_hooks:enqueue_plugin_stream_hook");
    queue.call_named("", [HOOK], named.into()).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(value: Value) -> Dictionary {
        Dictionary::or_empty(Some(&value))
    }

    #[test]
    fn only_the_own_attempt_counts_as_active() {
        let said = json!({"task_id": "t", "execution_generation": 2, "active": true, "progress_at": 5, "tool": "web"});
        let own = reported(&of(said.clone()), "t", 2);
        assert_eq!(
            Value::from(own),
            json!({"active": true, "tool": "web", "progress_at": 5.0})
        );
        let other = reported(&of(said), "t", 3);
        assert_eq!(Value::from(other), json!({"active": false}));
    }

    #[test]
    fn a_frame_of_the_chat_itself_shows_nothing() {
        let frame = |of: &str| json!({"method": "event", "params": {"type": of, "payload": {"name": "web"}}});
        assert!(seen(&of(frame("session.info"))).is_none());
        let (_, kind, payload) = seen(&of(frame("tool.start"))).unwrap();
        assert_eq!((kind, payload.value("name")), (STARTED, "web".into()));
        let (_, kind, payload) =
            seen(&of(json!({"id": "srq-1", "method": "approval", "params": {"session_id": "s", "command": "ls"}})))
                .unwrap();
        assert_eq!(
            (kind, Value::from(payload)),
            ("request.opened", json!({"command": "ls"}))
        );
    }
}
