//! Who speaks next in a room. The log of the room has all that is needed for the answer, so the same log always gives
//! the same turn, also after a restart. Nothing here looks at the disk or at a model.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::checks::Check;
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    rules::{
        live::Live,
        values::{Record, Tuple},
    },
};

pub(in crate::gateway::automation) mod events;
pub(in crate::gateway::automation) mod lead;
pub(in crate::gateway::automation) mod next;
mod prompt;
pub(in crate::gateway::automation) mod publish;
pub(in crate::gateway::automation) mod roster;
pub(in crate::gateway::automation) mod router;

pub(super) const CHECK: Check<'_> =
    Check("gateway.hosted_room_discussion:DiscussionValidationError");
const MOST_IN_ID: usize = 128;
const MEMBER: &str = "gateway.hosted_room_discussion:DiscussionMember";
const ROOM: &str = "gateway.hosted_room_discussion:DiscussionRoom";
const TASK: &str = "gateway.hosted_room_discussion:DiscussionTaskPlan";
const EVENT: &str = "gateway.hosted_room_discussion:EventPlan";
const DECISION: &str = "gateway.hosted_room_discussion:DiscussionDecision";
const IDENTITY: &str = "persistence.gateway.hosted_rooms:HostedTaskIdentity";

/// A bot in a room.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[expect(clippy::struct_field_names, reason = "the names of Hermes")]
pub(super) struct Member {
    member_id: String,
    profile: String,
    /// The name that others write with an `@`.
    handle: String,
    display_name: String,
    /// The gateway that runs the bot.
    target: Value,
    /// Other names that a person can write.
    aliases: Tuple<Vec<String>>,
}

impl Member {
    /// The id of the other gateway, for a bot that is not on this one.
    /// `gateway.hosted_room_discussion:_peer_id` of Hermes.
    fn peer(&self) -> Option<String> {
        let target = Dictionary::of(&self.target)?;
        let peer = target
            .some("peer_id")
            .filter(|_| target.value("kind") == "peer");
        peer.and_then(Value::as_str).map(str::to_owned)
    }

    fn in_python(&self) -> Record<Self> {
        record(MEMBER, self.clone())
    }
}

/// An open room, with checked values.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[expect(clippy::struct_field_names, reason = "the names of Hermes")]
pub(super) struct Room {
    room_id: String,
    name: String,
    members: Tuple<Vec<Record<Member>>>,
    gateway_id: String,
    authority_epoch: i64,
}

impl Room {
    fn members(&self) -> impl Iterator<Item = &Member> {
        self.members.items.iter().map(|member| &member.fields)
    }

    /// The same room with other members.
    fn with(&self, members: &[Member]) -> Self {
        let items = members.iter().map(Member::in_python).collect();
        Self {
            members: Tuple { items },
            ..self.clone()
        }
    }

    fn has(&self, id: &Value) -> bool {
        self.members().any(|member| *id == member.member_id)
    }

    /// `gateway.hosted_room_discussion:_member_by_id` of Hermes.
    fn member(&self, id: &Value) -> Done<&Member> {
        let id = self::id(id, "member_id")?;
        let member = self.members().find(|member| member.member_id == id);
        member.ok_or_else(|| CHECK.fail(format!("unknown Discussion member '{id}'")))
    }

    /// The gateway of the room, as the writer of an event.
    fn writer(&self) -> Dictionary {
        let mut writer = Dictionary::default();
        writer.put("kind", "gateway");
        writer.put("id", self.gateway_id.clone());
        writer
    }

    /// An event for the log.
    fn event(&self, id: String, kind: &str, actor: Dictionary, payload: Dictionary) -> NewEvent {
        let event = EventFields {
            event_id: id,
            kind: kind.to_owned(),
            actor,
            payload,
            authority_gateway_id: self.gateway_id.clone(),
            authority_epoch: self.authority_epoch,
        };
        record(EVENT, event)
    }
}

/// The names of one turn.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[expect(clippy::struct_field_names, reason = "the names of Hermes")]
pub(super) struct Identity {
    room_id: String,
    task_id: String,
    thread_id: String,
    turn_id: String,
}

/// One turn of a member.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub(super) struct Task {
    pub(super) identity: Record<Identity>,
    pub(super) payload: Dictionary,
    discussion_event_id: String,
    member: Record<Member>,
    member_index: usize,
    round_index: i64,
    seen_through_seq: i64,
}

impl Task {
    fn member(&self) -> &Member {
        &self.member.fields
    }

    /// The hash in the id of the turn.
    fn digest(&self) -> &str {
        let id = &self.identity.fields.task_id;
        id.strip_prefix("dtask:").unwrap_or(id)
    }

    /// Whether the lead only gives the message to others in this turn.
    /// `gateway.hosted_room_lead:is_routing_task` of Hermes.
    fn is_routing(&self) -> bool {
        self.payload.value("lead_routing") == true
    }

    /// The names that each event of the turn has.
    /// `gateway.hosted_room_discussion:_turn_coordinates` of Hermes.
    fn place(&self) -> Dictionary {
        let names = &self.identity.fields;
        let mut place = Dictionary::default();
        place.put("discussion_event_id", self.discussion_event_id.clone());
        place.put("member_id", self.member().member_id.clone());
        place.put("member_index", self.member_index);
        place.put("round_index", self.round_index);
        place.put("task_id", names.task_id.clone());
        place.put("thread_id", names.thread_id.clone());
        place.put("turn_id", names.turn_id.clone());
        place
    }
}

/// An event that the gateway will write.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub(super) struct EventFields {
    pub(super) event_id: String,
    kind: String,
    actor: Dictionary,
    payload: Dictionary,
    authority_gateway_id: String,
    authority_epoch: i64,
}

impl EventFields {
    /// The arguments for the function that writes it into the log.
    pub(super) fn named(&self, room: &Value) -> Dictionary {
        let mut named = Dictionary::default();
        named.put("room_id", room.clone());
        named.update(Dictionary::of(&json!(self)).unwrap_or_default());
        named
    }
}

pub(super) type NewEvent = Record<EventFields>;

/// What the room does now.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(super) struct Decision {
    pub(super) status: String,
    pub(super) reason: String,
    pub(super) discussion_event_id: Option<String>,
    pub(super) source_event_seq: Option<i64>,
    pub(super) thread_id: Option<String>,
    pub(super) task: Option<Record<Task>>,
    /// How often the person let the talk go on.
    pub(super) continues: i64,
}

impl Decision {
    pub(super) fn in_python(self) -> Record<Self> {
        record(DECISION, self)
    }
}

/// The lines of one turn, in their order.
#[derive(Serialize)]
pub(super) struct Publication {
    task_id: String,
    terminal_kind: String,
    pub(super) events: Tuple<Vec<NewEvent>>,
    /// The tools of the turn. The log can refuse this line, but not the others.
    pub(super) record: Option<NewEvent>,
}

/// One room with its log, for the service of the rooms.
pub(super) struct Plan {
    room: Room,
    lines: Vec<events::Line>,
}

impl Plan {
    /// `locals` has the names of the profiles of this gateway.
    pub(super) fn of(room: &Value, events: &[Value], locals: &[String]) -> Done<Self> {
        let room = roster::room(room, locals)?;
        let lines = events::checked(events, &room)?;
        Ok(Self { room, lines })
    }

    /// The next turn. It keeps the numbers of the messages that it reads.
    pub(super) fn next(
        &self,
        seen: Dictionary,
        limits: (i64, i64),
        context: Option<&Dictionary>,
    ) -> Done<Decision> {
        let settings = next::Settings::of(context.unwrap_or(&Dictionary::default()))?;
        next::Planner::of(&self.room, &self.lines, &settings, limits, seen).decide()
    }

    /// The turn that the storage has, made again from the log. An error means that the log does not give it.
    pub(super) fn again(&self, task: &Dictionary) -> Done<Task> {
        next::again(&self.room, &self.lines, task)
    }

    /// What the log gets for a turn that is over.
    pub(super) async fn end(
        &self,
        near: &Live<'_>,
        task: &Task,
        (status, result): (&Value, Value),
        attempt: Value,
    ) -> Done<Publication> {
        let near = near.other(publish::CLASSIFY);
        let end = publish::End {
            room: &self.room,
            lines: &self.lines,
            task,
            attempt,
        };
        end.lines(&near, status, result).await
    }
}

/// The members of a new room or of a changed one, as the storage keeps them.
pub(super) fn seats(members: &Value, locals: &[String]) -> Done<Vec<Value>> {
    let seat = |member: Member| {
        let mut seat = json!({
            "member_id": member.member_id, "profile": member.profile, "handle": member.handle,
            "target": member.target,
        });
        if !member.display_name.is_empty() {
            seat["display_name"] = member.display_name.into();
        }
        seat
    };
    let members = roster::roster(members, locals)?;
    Ok(members.into_iter().map(seat).collect())
}

/// The round in the id of a turn.
pub(super) fn round_of(turn: &str) -> Option<i64> {
    next::Place::of(turn).map(|place| place.round)
}

/// The id of the message that a bot writes at the end of its turn.
pub(super) fn message_of(task: &str) -> String {
    format!("dmessage:{}", task.strip_prefix("dtask:").unwrap_or(task))
}

fn record<T>(class: &str, fields: T) -> Record<T> {
    Record {
        class: class.to_owned(),
        fields,
    }
}

fn id(value: &Value, label: &str) -> Done<String> {
    CHECK.name(value, label, MOST_IN_ID)
}

/// `gateway.hosted_room_discussion:_positive_int` of Hermes.
fn positive(value: &Value, label: &str) -> Done<i64> {
    CHECK.number(
        value,
        &format!("{label} must be a positive integer"),
        1,
        None,
    )
}

/// `gateway.hosted_room_discussion:_require_gateway_actor` of Hermes.
fn by_gateway(actor: &Dictionary, room: &Room, text: &str) -> Done<()> {
    if actor.value("kind") != "gateway" || actor.value("id") != room.gateway_id {
        return Err(CHECK.fail(text));
    }
    Ok(())
}

/// `str(value or "")`.
fn text_or_empty(value: &Value) -> String {
    crate::gateway::turn::tools::or_nothing(value)
}

/// The JSON that Hermes makes a hash of.
pub(super) fn hashed(value: &Value, is_ascii: bool) -> String {
    use crate::gateway::python::{json_compact_line, json_dumps_compact, sorted};
    let value = sorted(value.clone());
    if is_ascii {
        return json_dumps_compact(&value).unwrap_or_default();
    }
    let line = json_compact_line(&value).unwrap_or_default();
    String::from_utf8(line).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A room of three bots for the tests of this folder.
    pub(super) fn room() -> Room {
        let members: Vec<_> = ["ada", "bob", "cy"]
            .iter()
            .map(|id| json!({"member_id": id, "profile": id, "handle": id}))
            .collect();
        let room = json!({
            "room_id": "room-1", "name": "Lab", "members": members,
            "authority_gateway_id": "gate", "authority_epoch": 1,
        });
        let profiles = ["ada", "bob", "cy"].map(str::to_owned);
        roster::room(&room, &profiles).unwrap()
    }

    /// A line of the log for the tests of this folder.
    pub(super) fn line(seq: i64, kind: &str, actor: &Value, payload: &Value) -> Value {
        json!({
            "room_id": "room-1", "seq": seq, "event_id": format!("e{seq}"), "kind": kind,
            "actor": actor, "payload": payload, "authority_epoch": 1,
        })
    }

    pub(super) fn person(seq: i64, thread: &str, text: &str) -> Value {
        let actor = json!({"kind": "user", "id": "desktop"});
        line(
            seq,
            "message.user",
            &actor,
            &json!({"text": text, "thread_id": thread}),
        )
    }
}
