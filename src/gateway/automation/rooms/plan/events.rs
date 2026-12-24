//! The lines of the log of a room, with checked values. A line that is wrong stops the room, because the next turn
//! comes from these lines only.

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use regex::Regex;
use serde_json::{Value, json};

use super::{CHECK, Room, by_gateway, id, lead, positive, roster, router};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    automation::rooms::files,
    python::{pattern, str_of, strip},
    rules::{
        Rule,
        macros::{flow, plain},
        values::{Items, Tuple},
    },
};

pub(super) const USER_BYTES: usize = 64 * 1024;
/// The reasons that a turn can fail for.
pub(super) const REASONS: [&str; 14] = [
    "runtime_offline",
    "queued_expired",
    "delivery_timeout",
    "agent_blocked",
    "cancelled",
    "provider_auth_or_access",
    "provider_quota_limit",
    "provider_rate_limit",
    "provider_server_error",
    "context_overflow",
    "missing_config",
    "model_unavailable",
    "target_scope_unresolved",
    "unknown",
];
const PLACE: [&str; 7] = [
    "discussion_event_id",
    "member_id",
    "member_index",
    "round_index",
    "task_id",
    "thread_id",
    "turn_id",
];

/// The last message that each member has seen, for each thread.
pub(super) type Seen = HashMap<(String, String), i64>;

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.hosted_room_discussion:validate_user_payload",
        |_call, value: Value| async { user_payload(&value) }
    ),
    plain!(
        "gateway.hosted_room_discussion:is_pass_text",
        &[],
        |_call, value: Value| is_pass(&super::text_or_empty(&value))
    ),
    flow!(
        "gateway.hosted_room_discussion:derive_member_watermarks",
        |call, room_value: Value, events: Items<Value>| async {
            let profiles = roster::local_profiles(call).await?;
            let room = roster::room(&room_value, &profiles)?;
            let seen = seen(&checked(&events.0, &room)?)?;
            let rows = seen.into_iter().map(|((thread, member), number)| {
                let items = (thread, member);
                (json!(Tuple { items }), json!(number))
            });
            Ok(Dictionary(rows.collect()))
        }
    ),
];

/// A line of the log. `gateway.hosted_room_discussion:_ValidatedEvent` of Hermes.
pub(super) struct Line {
    pub(super) seq: i64,
    pub(super) id: String,
    pub(super) kind: String,
    pub(super) actor: Dictionary,
    pub(super) payload: Dictionary,
    /// The name of the bot that wrote the message.
    pub(super) handle: Option<String>,
}

impl Line {
    pub(super) fn is(&self, kind: &str) -> bool {
        self.kind == kind
    }

    pub(super) fn text(&self, key: &str) -> String {
        str_of(&self.payload.value(key))
    }

    pub(super) fn number(&self, key: &str) -> i64 {
        self.payload.value(key).as_i64().unwrap_or_default()
    }

    /// Whether the line is about this message of a person.
    pub(super) fn is_about(&self, discussion: &str) -> bool {
        self.payload.value("discussion_event_id") == discussion
    }

    pub(super) fn is_in(&self, thread: &str) -> bool {
        self.payload.value("thread_id") == thread
    }

    /// Whether the line is the end of a turn.
    pub(super) fn is_end(&self) -> bool {
        end_keys(&self.kind).is_some()
    }
}

/// The message of a person, with clean values.
pub(in crate::gateway::automation::rooms) fn user_payload(value: &Value) -> Done<Dictionary> {
    let given = CHECK.fields(
        value,
        "user payload",
        &["text", "thread_id"],
        &["attachments"],
    )?;
    let mut payload = Dictionary::default();
    payload.put("thread_id", id(&given.value("thread_id"), "thread_id")?);
    let files = given.named("attachments").map(files_of).transpose()?;
    let has_files = files.as_ref().is_some_and(|files| !files.is_empty());
    if let Some(files) = files {
        payload.put("attachments", json!(files));
    }
    let text = given.value("text");
    let Some(text) = text.as_str().filter(|text| text.len() <= USER_BYTES) else {
        return Err(CHECK.fail("user payload text must be a bounded string"));
    };
    let text = strip(text);
    if text.is_empty() && !has_files {
        return Err(CHECK.fail("user payload must contain text or attachments"));
    }
    payload.put("text", text);
    Ok(payload)
}

/// `gateway.hosted_room_discussion:_message_manifest` of Hermes.
fn files_of(value: &Value) -> Done<Vec<Dictionary>> {
    files::of_message(value).map_err(|error| CHECK.fail(error.text()).because(&error))
}

/// Whether a bot has nothing to say.
pub(super) fn is_pass(text: &str) -> bool {
    static PASS: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?i)^\(?[\s\x1c-\x1f]*pass[\s\x1c-\x1f]*\)?\.?$"));
    let text = strip(text);
    text.is_empty() || PASS.is_match(text)
}

/// The keys of the end of a turn: those that it needs, and those that it can have.
fn end_keys(kind: &str) -> Option<(&'static [&'static str], &'static [&'static str])> {
    Some(match kind {
        "turn.settled" => (&["message_event_id", "passed"], &[]),
        "turn.failed" => (&["error"], &["reason_code"]),
        "turn.cancelled" => (&["reason"], &[]),
        "turn.deferred" => (&["execution_generation", "reason"], &[]),
        _ => return None,
    })
}

/// `gateway.hosted_room_discussion:_validate_turn_coordinates` of Hermes.
fn check_place(payload: &Dictionary, room: &Room) -> Done<()> {
    room.member(&payload.value("member_id"))?;
    // `gateway.hosted_room_discussion:_zero_based_int` of Hermes.
    let last = i64::try_from(roster::MOST - 1).unwrap_or_default();
    let message = format!("member_index must be an integer between 0 and {last}");
    CHECK.number(&payload.value("member_index"), &message, 0, Some(last))?;
    // There can be more rounds in the log than the settings allow now.
    let message = "round_index must be a non-negative integer";
    CHECK.number(&payload.value("round_index"), message, 0, None)?;
    check_ids(
        payload,
        &["thread_id", "task_id", "turn_id", "discussion_event_id"],
    )
}

/// Each of these values must be a name.
pub(super) fn check_ids(payload: &Dictionary, keys: &[&str]) -> Done<()> {
    keys.iter()
        .try_for_each(|key| id(&payload.value(key), key).map(drop))
}

/// `gateway.hosted_room_discussion:_validate_member_message` of Hermes.
fn member_message(value: &Value, actor: &Dictionary, room: &Room) -> Done<Dictionary> {
    let keys = [&PLACE[..], &["text"]].concat();
    let optional = ["attachments", "recipient_member_ids"];
    let mut payload = CHECK.fields(value, "message.member payload", &keys, &optional)?;
    if let Some(files) = payload.named("attachments") {
        let files = files_of(files)?;
        payload.put("attachments", json!(files));
    }
    if let Some(readers) = payload.named("recipient_member_ids") {
        let Some(readers) = readers.as_array().filter(|readers| !readers.is_empty()) else {
            return Err(CHECK.fail("recipient_member_ids must be a non-empty list"));
        };
        let readers = readers.iter().map(|reader| room.member(reader));
        let readers = readers.map(|reader| reader.map(|reader| reader.member_id.clone()));
        let readers: Vec<_> = readers.collect::<Done<_>>()?;
        if files::has_twins(&readers) {
            return Err(CHECK.fail("recipient_member_ids must be unique"));
        }
        payload.put("recipient_member_ids", readers);
    }
    check_place(&payload, room)?;
    let text = payload.value("text");
    if text.as_str().is_none_or(is_pass) {
        return Err(CHECK.fail("message.member text must be a non-pass string"));
    }
    let member = room.member(&payload.value("member_id"))?;
    let is_right = actor.value("kind") == "member"
        && actor.value("id") == member.member_id
        && actor.value("profile") == member.profile
        && actor.value("connection_id") == json!(member.peer());
    if !is_right {
        return Err(CHECK.fail("message.member actor does not match roster"));
    }
    Ok(payload)
}

/// `gateway.hosted_room_discussion:_validate_terminal_event` of Hermes.
fn end_of_turn(kind: &str, value: &Value, actor: &Dictionary, room: &Room) -> Done<Dictionary> {
    let (more, optional) = end_keys(kind).unwrap_or_default();
    let keys = [&PLACE[..], &["seen_through_seq"], more].concat();
    let payload = CHECK.fields(value, &format!("{kind} payload"), &keys, optional)?;
    check_place(&payload, room)?;
    positive(&payload.value("seen_through_seq"), "seen_through_seq")?;
    let text = format!("{kind} requires a gateway actor");
    if !actor.value("connection_id").is_null() {
        return Err(CHECK.fail(text));
    }
    by_gateway(actor, room, &text)?;
    if kind == "turn.settled" {
        let message = payload.value("message_event_id");
        match payload.value("passed") {
            Value::Bool(false) => {
                id(&message, "message_event_id")?;
            }
            Value::Bool(true) if message.is_null() => {}
            Value::Bool(true) => {
                return Err(CHECK.fail("a passed turn cannot reference a member message"));
            }
            _ => return Err(CHECK.fail("turn.settled passed must be a boolean")),
        }
        return Ok(payload);
    }
    let field = if kind == "turn.failed" {
        "error"
    } else {
        "reason"
    };
    let reason = payload.value(field);
    if reason.as_str().is_none_or(|text| strip(text).is_empty()) {
        return Err(CHECK.fail(format!("{kind} {field} must be non-empty")));
    }
    if kind == "turn.deferred" {
        positive(
            &payload.value("execution_generation"),
            "execution_generation",
        )?;
    }
    let code = payload
        .named("reason_code")
        .filter(|_| kind == "turn.failed");
    if code.is_some_and(|code| !REASONS.iter().any(|reason| code == reason)) {
        let text = "turn.failed reason_code must use the shared failure vocabulary";
        return Err(CHECK.fail(text));
    }
    Ok(payload)
}

/// `gateway.hosted_room_discussion:_validate_gateway_event` of Hermes.
fn note(kind: &str, value: &Value, actor: &Dictionary, room: &Room) -> Done<Dictionary> {
    let ids: &[&str] = if kind == "room.activity" {
        &["reason_code", "thread_id", "discussion_event_id"]
    } else {
        &["cancel_id"]
    };
    let mut keys = ids.to_vec();
    if kind == "room.activity" {
        keys.push("status");
    }
    let payload = CHECK.fields(value, &format!("{kind} payload"), &keys, &[])?;
    let status = payload.value("status");
    if kind == "room.activity" && status != "settled" && status != "bounded" {
        return Err(CHECK.fail("invalid room.activity status"));
    }
    check_ids(&payload, ids)?;
    by_gateway(actor, room, &format!("{kind} requires the room gateway"))?;
    Ok(payload)
}

/// `gateway.hosted_room_discussion:_validate_event` of Hermes.
fn line(value: &Value, room: &Room, last: i64) -> Done<Line> {
    let Some(raw) = Dictionary::of(value) else {
        return Err(CHECK.fail("room event must be an object"));
    };
    if raw.value("room_id") != room.room_id {
        return Err(CHECK.fail("room event belongs to a different room"));
    }
    let seq = positive(&raw.value("seq"), "event seq")?;
    if seq <= last {
        return Err(CHECK.fail("room events must be in strict sequence order"));
    }
    let id = id(&raw.value("event_id"), "event_id")?;
    let kind = raw.value("kind");
    let Some(kind) = kind.as_str() else {
        return Err(CHECK.fail("event kind must be a string"));
    };
    let Some(actor) = Dictionary::of(&raw.value("actor")) else {
        return Err(CHECK.fail("event actor must be an object"));
    };
    let value = raw.value("payload");
    let Some(payload) = Dictionary::of(&value) else {
        return Err(CHECK.fail("event payload must be an object"));
    };
    let has_epoch = end_keys(kind).is_some()
        || matches!(
            kind,
            "message.member"
                | "room.activity"
                | "room.assignment"
                | "room.continued"
                | "room.routed"
                | "room.stop_requested"
        );
    if has_epoch && raw.value("authority_epoch") != room.authority_epoch {
        return Err(CHECK.fail(format!("{kind} authority epoch does not match the room")));
    }
    // An old line can name a bot that is not in the room any more, or that nobody has any more.
    let old = raw.value("_historical_members");
    let old = if old.is_null() {
        None
    } else {
        let members = old.as_array().map_or_default(Vec::as_slice);
        let profiles = members.iter().map(|member| str_of(&member["profile"]));
        let members = roster::roster(&old, &profiles.collect::<Vec<_>>())?;
        Some(room.with(&members))
    };
    let room = old.as_ref().unwrap_or(room);
    let payload = match kind {
        "message.user" => {
            // `gateway.hosted_room_discussion:_validate_user_event` of Hermes.
            let payload = user_payload(&value)?;
            if actor.value("kind") != "user" {
                return Err(CHECK.fail("message.user requires a user actor"));
            }
            payload
        }
        "message.member" => member_message(&value, &actor, room)?,
        "room.activity" | "room.stop_requested" => note(kind, &value, &actor, room)?,
        "room.assignment" => lead::check_assignment(kind, &value, &actor, room)?,
        "room.routed" => router::check_routed(kind, &value, &actor, room)?,
        "room.continued" => router::check_continued(kind, &value, &actor, room)?,
        _ if end_keys(kind).is_some() => end_of_turn(kind, &value, &actor, room)?,
        _ => payload,
    };
    let handle = if kind == "message.member" {
        Some(room.member(&payload.value("member_id"))?.handle.clone())
    } else {
        None
    };
    Ok(Line {
        seq,
        id,
        kind: kind.to_owned(),
        actor,
        payload,
        handle,
    })
}

/// All lines of the log.
/// `gateway.hosted_room_discussion:_validated_events` of Hermes.
pub(super) fn checked(events: &[Value], room: &Room) -> Done<Vec<Line>> {
    let (mut lines, mut ids, mut last) = (Vec::new(), HashSet::new(), 0);
    for event in events {
        let line = line(event, room, last)?;
        if !ids.insert(line.id.clone()) {
            return Err(CHECK.fail("room event ids must be unique"));
        }
        last = line.seq;
        lines.push(line);
    }
    Ok(lines)
}

/// What each member has seen, from the ends of its turns.
/// `gateway.hosted_room_discussion:_derive_member_watermarks` of Hermes.
pub(super) fn seen(lines: &[Line]) -> Done<Seen> {
    let mut ends: HashMap<String, &Line> = HashMap::new();
    let mut seen = Seen::new();
    for line in lines.iter().filter(|line| line.is_end()) {
        let task = line.text("task_id");
        if let Some(before) = ends.get(&task) {
            if !before.is("turn.deferred") {
                let text = format!("task '{task}' has more than one terminal room event");
                return Err(CHECK.fail(text));
            }
            let attempt = |line: &Line| line.number("execution_generation");
            if line.is("turn.deferred") && attempt(line) <= attempt(before) {
                let text = format!("task '{task}' deferral generation did not advance");
                return Err(CHECK.fail(text));
            }
        }
        ends.insert(task, line);
        let mut number = line.number("seen_through_seq");
        if line.is("turn.settled") && line.payload.value("passed") == false {
            let id = line.text("message_event_id");
            let mut messages = lines.iter().filter(|line| line.is("message.member"));
            let is_same = |message: &&Line| {
                let keys = ["task_id", "member_id", "thread_id"];
                let mut keys = keys.iter();
                keys.all(|key| message.payload.value(key) == line.payload.value(key))
            };
            let message = messages.find(|message| message.id == id).filter(is_same);
            let Some(message) = message else {
                return Err(CHECK.fail("turn.settled references no matching member message"));
            };
            let discussion = line.payload.value("discussion_event_id");
            let Some(discussion) = lines.iter().find(|line| discussion == line.id) else {
                return Err(CHECK.fail("turn.settled references no matching user discussion"));
            };
            if number >= discussion.seq {
                number = number.max(message.seq);
            }
        }
        let place = (line.text("thread_id"), line.text("member_id"));
        let last = seen.entry(place).or_default();
        *last = number.max(*last);
    }
    Ok(seen)
}

#[cfg(test)]
mod tests {
    use super::{
        super::tests::{line as row, person, room},
        *,
    };

    fn text(events: &[Value]) -> String {
        match checked(events, &room()) {
            Ok(_) => String::new(),
            Err(error) => error.text(),
        }
    }

    #[test]
    fn silence_has_many_forms() {
        for pass in ["", "  ", "pass", "(pass)", "( PASS ).", "Pass.", "pass)"] {
            assert!(is_pass(pass), "{pass}");
        }
        for word in ["passed", "I pass", "()", ".", "((pass))", "pass.."] {
            assert!(!is_pass(word), "{word}");
        }
    }

    #[test]
    fn the_lines_are_in_order() {
        assert_eq!(text(&[person(1, "t", "a"), person(2, "t", "b")]), "");
        let order = "room events must be in strict sequence order";
        assert_eq!(text(&[person(2, "t", "a"), person(2, "t", "b")]), order);
        let mut twin = person(3, "t", "b");
        twin["event_id"] = json!("e1");
        assert_eq!(
            text(&[person(1, "t", "a"), twin]),
            "room event ids must be unique"
        );
    }

    #[test]
    fn only_the_gateway_stops_a_room() {
        let stop = |actor: Value| row(1, "room.stop_requested", &actor, &json!({"cancel_id": "c"}));
        assert_eq!(text(&[stop(json!({"kind": "gateway", "id": "gate"}))]), "");
        let wrong = "room.stop_requested requires the room gateway";
        assert_eq!(
            text(&[stop(json!({"kind": "gateway", "id": "other"}))]),
            wrong
        );
        let mut old = stop(json!({"kind": "gateway", "id": "gate"}));
        old["authority_epoch"] = json!(2);
        assert_eq!(
            text(&[old]),
            "room.stop_requested authority epoch does not match the room"
        );
    }

    #[test]
    fn a_member_has_seen_its_own_answer() {
        let place = json!({
            "discussion_event_id": "e1", "member_id": "ada", "member_index": 0, "round_index": 0,
            "task_id": "k", "thread_id": "t", "turn_id": "u",
        });
        let with = |more: Value| {
            let mut payload = Dictionary::of(&place).unwrap();
            payload.update(Dictionary::of(&more).unwrap());
            json!(payload)
        };
        let member = json!({"kind": "member", "id": "ada", "profile": "ada"});
        let gate = json!({"kind": "gateway", "id": "gate"});
        let answer = row(2, "message.member", &member, &with(json!({"text": "hi"})));
        let end = json!({"seen_through_seq": 1, "message_event_id": "e2", "passed": false});
        let end = row(3, "turn.settled", &gate, &with(end));
        let lines = [person(1, "t", "a"), answer, end.clone()];
        let seen = seen(&checked(&lines, &room()).unwrap()).unwrap();
        assert_eq!(seen[&("t".to_owned(), "ada".to_owned())], 2);
        let lines = checked(&[person(1, "t", "a"), end], &room()).unwrap();
        let error = super::seen(&lines).err().map(|error| error.text());
        assert_eq!(
            error.unwrap(),
            "turn.settled references no matching member message"
        );
    }
}
