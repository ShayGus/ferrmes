//! Counts how often the preparation of a room failed. After three times the room gets one message, and nothing more
//! happens there until a person writes or tries it again.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Items, Record, Tuple},
    },
    turn::tools::{or_nothing, set_all, tell},
};

const MOST_TRIES: i64 = 3;
/// The start of the id that a new try has instead of the id of a turn.
pub(in crate::gateway::automation::rooms) const RETRY: &str = "prepare:";
const EVENT: &str = "prepare-stalled:";
const LETTERS: usize = 300;
/// `tui_gateway.hosted_room_prepare_stall:report_stall` of Hermes writes the message about a room that waits.
pub(super) const REPORT: &str = "tui_gateway.hosted_room_prepare_stall:report_stall";
const CLASS: &str = "tui_gateway.hosted_room_prepare_stall:_Streak";
/// Somebody else works on the room, or owns it now. The room itself is not broken.
const PASSING: [&str; 7] = [
    "persistence.core.errors:TransientStoreError",
    "persistence.gateway.hosted_rooms:AuthorityConflictError",
    "persistence.gateway.hosted_rooms:EventCursorConflictError",
    "persistence.gateway.hosted_rooms:RoomNotFoundError",
    "persistence.gateway.hosted_rooms:LeaseHeldError",
    "persistence.gateway.hosted_rooms:StaleLeaseError",
    "persistence.gateway.hosted_rooms:RoomUnavailableError",
];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.hosted_room_prepare_stall:PrepareStallTracker.__init__",
        |call| async {
            let rows = [
                ("_lock", made("threading:Lock", &NONE)),
                ("_rooms", Map::new().into()),
            ];
            set_all(&Live::argument(call, "self"), &rows).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_prepare_stall:PrepareStallTracker.stalled",
        |call, room_id: Value| async {
            let of = Stalls(Live::argument(call, "self")).of(&room_id).await?;
            Ok(of.is_some_and(|of| of.stalled))
        }
    ),
    flow!(
        "tui_gateway.hosted_room_prepare_stall:PrepareStallTracker.states",
        |call| async {
            let stalls = Stalls(Live::argument(call, "self"));
            let rooms: Dictionary = stalls.locked(stalls.0.call("_rooms.copy", ())).await?;
            let state = |(room, streak): (Value, Value)| {
                let streak: Record<Streak> = serde_json::from_value(streak).ok()?;
                let items = (streak.fields.stalled, streak.fields.error);
                Some((room, json!(Tuple { items })))
            };
            Ok(Dictionary(rooms.0.into_iter().filter_map(state).collect()))
        }
    ),
    flow!(
        "tui_gateway.hosted_room_prepare_stall:PrepareStallTracker.last_error",
        |call, room_id: Value| async {
            let of = Stalls(Live::argument(call, "self")).of(&room_id).await?;
            Ok(of.and_then(|of| of.error))
        }
    ),
    flow!(
        "tui_gateway.hosted_room_prepare_stall:PrepareStallTracker.clear",
        |call, room_id: Value| async {
            let stalls = Stalls(Live::argument(call, "self"));
            let clear = tell(&stalls.0, "_rooms.pop", (room_id, Value::Null));
            stalls.locked(clear).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_prepare_stall:PrepareStallTracker.failed",
        |call, room_id: Value| async {
            let error = Live::argument(call, "exc");
            Stalls(Live::argument(call, "self"))
                .failed(&room_id, &error)
                .await
        }
    )
    .keeps(&["exc"]),
    flow!(
        "tui_gateway.hosted_room_prepare_stall:PrepareStallTracker.stall",
        |call, room_id: Value| async {
            let stalls = Stalls(Live::argument(call, "self"));
            let streak = Streak {
                failures: MOST_TRIES,
                error: Some(described(&Live::argument(call, "exc")).await?),
                stalled: true,
            };
            stalls
                .locked(stalls.0.put("_rooms", room_id, streak.in_python()))
                .await
        }
    )
    .keeps(&["exc"]),
    plain!(
        "tui_gateway.hosted_room_prepare_stall:retry_action",
        &[],
        |_call, room_id: String, room: Dictionary| retry_action(&room_id, &room)
    ),
    flow!(REPORT, |call, room_id: Value, placement: Value| async {
        let store = Live::argument(call, "store");
        let done = report(&store, &room_id, &Live::argument(call, "exc"), &placement).await;
        let Err(error) = except(done)? else {
            return Ok(());
        };
        // The rooms still show that this one can be tried again.
        let room = str_of(&room_id);
        let line = format!("hosted room {room}: recording the stalled preparation failed");
        let log = store.other("tui_gateway.hosted_room_prepare_stall:logger");
        log.call_named::<()>("warning", ("%s", line), json!({"exc_info": error}))
            .await
    })
    .keeps(&["exc", "store"]),
];

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
struct Streak {
    failures: i64,
    error: Option<String>,
    stalled: bool,
}

impl Streak {
    fn in_python(self) -> Record<Self> {
        Record {
            class: CLASS.to_owned(),
            fields: self,
        }
    }
}

struct Stalls<'a>(Live<'a>);

impl Stalls<'_> {
    async fn locked<T>(&self, work: impl Future<Output = Done<T>>) -> Done<T> {
        self.0.hold("_lock", work).await
    }

    async fn known(&self, room: &Value) -> Done<Option<Streak>> {
        let streak: Option<Record<Streak>> = self.0.call("_rooms.get", [room]).await?;
        Ok(streak.map(|streak| streak.fields))
    }

    async fn of(&self, room: &Value) -> Done<Option<Streak>> {
        self.locked(self.known(room)).await
    }

    /// Counts one failure. Whether the room stops with this one.
    async fn failed(&self, room: &Value, error: &Live<'_>) -> Done<bool> {
        let text = described(error).await?;
        let is_passing = is_passing(error).await?;
        let count = async {
            let mut streak = self.known(room).await?.unwrap_or_default();
            streak.error = Some(text);
            let is_new = !is_passing && !streak.stalled;
            if is_new {
                streak.failures += 1;
                streak.stalled = streak.failures >= MOST_TRIES;
            }
            let is_stalled = is_new && streak.stalled;
            self.0.put("_rooms", room, streak.in_python()).await?;
            Ok(is_stalled)
        };
        self.locked(count).await
    }
}

/// Whether the error says nothing about the room.
/// `tui_gateway.hosted_room_prepare_stall:_missing_table` of Hermes.
async fn is_passing(error: &Live<'_>) -> Done<bool> {
    if error.is_one_of(&PASSING).await? {
        return Ok(true);
    }
    // The file of the storage has not all tables yet.
    if !error
        .is_one_of(&["persistence.core.errors:PermanentStoreError"])
        .await?
    {
        return Ok(false);
    }
    let Some(cause) = error.child("__cause__").await? else {
        return Ok(false);
    };
    let text: String = error.function("builtins:str", [&cause]).await?;
    Ok(text.starts_with("no such table") && cause.is_one_of(&["sqlite3:OperationalError"]).await?)
}

/// The text of an error, or its class when it has none. `tui_gateway.hosted_room_prepare_stall:_describe` of Hermes.
async fn described(error: &Live<'_>) -> Done<String> {
    let text: String = error.function("builtins:str", [error]).await?;
    let text = strip(&text);
    if text.is_empty() {
        return error.field("__class__.__name__").await;
    }
    Ok(short(text))
}

fn short(text: &str) -> String {
    match text.char_indices().nth(LETTERS) {
        None => text.to_owned(),
        Some(_) => text.chars().take(LETTERS - 1).chain(['…']).collect(),
    }
}

/// The row of a room that a person can try again. It names the members that got nothing.
pub(super) fn retry_action(id: &str, room: &Dictionary) -> Value {
    let members: Items<Dictionary> =
        serde_json::from_value(room.value("members")).unwrap_or(Items(Vec::new()));
    let names = members.0.iter().map(|member| {
        let name = member.some("handle").cloned();
        or_nothing(&name.unwrap_or_else(|| member.value("member_id")))
    });
    let names: Vec<_> = names.filter(|name| !name.is_empty()).collect();
    let names = if names.is_empty() {
        id.to_owned()
    } else {
        names.join(", ")
    };
    json!({
        "kind": "retry", "member_id": names, "task_id": format!("{RETRY}{id}"),
        "execution_generation": 1,
    })
}

/// Writes the one message about it into the room, if it is not the last one there already.
async fn report(
    store: &Live<'_>,
    room_id: &Value,
    error: &Live<'_>,
    placement: &Value,
) -> Done<()> {
    let step = |name: &str| store.other(&format!("gateway.hosted_rooms:{name}"));
    let named = json!({"placement": placement, "room_id": room_id});
    let room: Dictionary = step("room_state").call_named("", [store], named).await?;
    let last = room.value("latest_seq").as_i64().unwrap_or_default();
    let named = json!({
        "placement": placement, "room_id": room_id, "since_seq": (last - 1).max(0), "limit": 1,
    });
    let page: Dictionary = step("read_events").call_named("", [store], named).await?;
    let page = page.value("events");
    let end = page.as_array().and_then(|events| events.last());
    if end.is_some_and(|event| str_of(&event["event_id"]).starts_with(EVENT)) {
        return Ok(());
    }
    let gateway = str_of(&room.value("authority_gateway_id"));
    let text = described(error).await?;
    let named = json!({
        "placement": placement, "room_id": room_id, "event_id": format!("{EVENT}{last}"),
        "kind": "member.unavailable", "actor": {"kind": "gateway", "id": gateway},
        "payload": {
            "error": format!("Members could not be woken: {text}"), "reason_code": "prepare_failed",
        },
        "authority_gateway_id": gateway, "authority_epoch": room.value("authority_epoch"),
        "control_reserve": true,
    });
    step("append_event").call_named("", [store], named).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_ends_with_a_mark() {
        assert_eq!(short("ä"), "ä");
        let text = short(&"ä".repeat(301));
        assert_eq!((text.chars().count(), text.ends_with('…')), (300, true));
        assert_eq!(short(&"a".repeat(300)).len(), 300);
    }

    #[test]
    fn the_row_names_all_members() {
        let room = json!({"members": [{"handle": "ada"}, {"member_id": "bo"}, {}]});
        let row = retry_action("r", &Dictionary::of(&room).unwrap());
        assert_eq!(row["member_id"], "ada, bo");
        assert_eq!(retry_action("r", &Dictionary::default())["member_id"], "r");
    }
}
