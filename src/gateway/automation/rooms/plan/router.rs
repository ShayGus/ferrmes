//! Rooms in which a small model says who takes a message, and the button that lets a long talk go on. The log has the
//! answer of the model before a turn starts, so nobody asks the model a second time.

use serde_json::Value;

use super::{
    CHECK, Member, Room, by_gateway,
    events::{Line, check_ids},
    lead::{chosen, needs_a_choice},
    next::Settings,
};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    automation::rooms::files::has_twins,
    python::{first_letters, parse, str_of, strip, words},
    rules::{
        Rule,
        macros::plain,
        values::{Items, Tuple},
    },
};

pub(in crate::gateway::automation::rooms) const ROUTED: &str = "room.routed";
pub(in crate::gateway::automation::rooms) const CONTINUED: &str = "room.continued";
/// How often a person can let one talk go on.
pub(in crate::gateway::automation::rooms) const MOST_CONTINUES: i64 = 5;
const MOST_IN_MESSAGE: usize = 600;

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    plain!(
        "gateway.hosted_room_router:routed_event_id",
        &[],
        |_call, discussion_event_id: String| format!("droute:{discussion_event_id}")
    ),
    plain!(
        "gateway.hosted_room_router:paused_discussion",
        &[],
        |_call, events: Items<Dictionary>, discussion_event_id: String| {
            paused(&events.0, &discussion_event_id)
        }
    ),
    plain!(
        "gateway.hosted_room_router:routed_payload",
        &[],
        |_call,
         discussion_event_id: String,
         thread_id: String,
         member_ids: Option<Items<String>>| {
            let members = member_ids.map(|members| members.0);
            routed(&discussion_event_id, &thread_id, members)
        }
    ),
    plain!(
        "gateway.hosted_room_router:router_prompt",
        &[],
        |_call,
         room_name: String,
         purpose: String,
         notes: String,
         roster: Items<Dictionary>,
         recent: Items<Dictionary>,
         message: String,
         attachments: Items<String>| {
            let mut lines = vec![format!("Room: {room_name}")];
            if !purpose.is_empty() {
                lines.push(format!("Purpose: {purpose}"));
            }
            if !notes.is_empty() {
                lines.push(format!("Notes: {}", first_letters(&notes, 2000)));
            }
            lines.extend(["", "Members:"].map(str::to_owned));
            lines.extend(roster.0.iter().map(member_line));
            if !recent.0.is_empty() {
                lines.extend(["", "Recent messages (oldest first):"].map(str::to_owned));
                lines.extend(recent.0.iter().map(|item| {
                    let text = one_line(&item.value("text"));
                    format!("  {}: {text}", str_of(&item.value("author")))
                }));
            }
            lines.extend(["", "The user's new message:"].map(str::to_owned));
            lines.push(format!("  {}", first_letters(&message, 20_000)));
            if !attachments.0.is_empty() {
                lines.push(format!("Attached files: {}", attachments.0.join(", ")));
            }
            lines.join("\n")
        }
    ),
    plain!(
        "gateway.hosted_room_router:parse_router_answer",
        &[],
        |_call, text: Value, handles: Dictionary| {
            let items = answer(&super::text_or_empty(&text), &handles);
            items.map(|items| Tuple { items })
        }
    ),
];

/// What the log keeps of the answer of the model. `None` means that it gave no good one.
pub(in crate::gateway::automation::rooms) fn routed(
    discussion: &str,
    thread: &str,
    members: Option<Vec<String>>,
) -> Dictionary {
    let is_fallback = members.is_none();
    let members = members.unwrap_or_default();
    let mut payload = Dictionary::default();
    payload.put("discussion_event_id", discussion);
    payload.put("thread_id", thread);
    let is_everyone = members.is_empty();
    payload.put("member_ids", members);
    payload.put("everyone", is_everyone);
    payload.put("fallback", is_fallback);
    payload
}

/// Who the small model picked.
pub(super) enum Choice<'r> {
    /// This room, or this message, does not ask the model.
    Off,
    /// The answer of the model is not in the log yet.
    Waits,
    Is(Vec<&'r Member>),
}

/// `gateway.hosted_room_router:routed_responders` of Hermes.
pub(super) fn choice<'r>(
    room: &'r Room,
    message: &Line,
    lines: &[Line],
    settings: &Settings,
) -> Choice<'r> {
    if settings.routing != "auto" || !needs_a_choice(message, room, lines) {
        return Choice::Off;
    }
    // `gateway.hosted_room_router:routed_event` of Hermes.
    let mut routed = lines.iter().filter(|line| line.is(ROUTED));
    let Some(line) = routed.find(|line| line.is_about(&message.id)) else {
        return Choice::Waits;
    };
    Choice::Is(if line.payload.value("everyone") == true {
        room.members().collect()
    } else {
        chosen(room, line)
    })
}

/// The times that a person let this talk go on.
/// `gateway.hosted_room_router:continue_count` of Hermes.
pub(super) fn continues<'l>(lines: &'l [Line], id: &'l str) -> impl Iterator<Item = &'l Line> {
    let continued = lines.iter().filter(|line| line.is(CONTINUED));
    continued.filter(move |line| line.is_about(id))
}

/// The round in which a talk goes on: the one after the last answer before the button.
/// `gateway.hosted_room_router:resume_round` of Hermes.
pub(super) fn next_round(lines: &[Line], id: &str, answers: &[&Line]) -> Option<i64> {
    let last = continues(lines, id).map(|line| line.seq).max()?;
    let before = answers.iter().filter(|line| line.seq < last);
    let round = before.map(|line| line.number("round_index")).max();
    Some(1 + round.unwrap_or(-1))
}

/// `gateway.hosted_room_router:validate_routed_event` of Hermes.
pub(super) fn check_routed(
    kind: &str,
    value: &Value,
    actor: &Dictionary,
    room: &Room,
) -> Done<Dictionary> {
    let keys = [
        "discussion_event_id",
        "thread_id",
        "member_ids",
        "everyone",
        "fallback",
    ];
    let payload = CHECK.fields(value, &format!("{kind} payload"), &keys, &[])?;
    by_gateway(actor, room, &format!("{kind} requires the room gateway"))?;
    check_ids(&payload, &keys[..2])?;
    let ids = payload.value("member_ids");
    let is_everyone = payload.value("everyone");
    let is_right = |ids: &Vec<Value>| {
        !has_twins(ids) && ids.iter().all(|id| room.has(id)) && is_everyone == ids.is_empty()
    };
    if !payload.value("fallback").is_boolean() || !ids.as_array().is_some_and(is_right) {
        return Err(CHECK.fail(format!("{kind} must name seated members or everyone")));
    }
    Ok(payload)
}

/// `gateway.hosted_room_router:validate_continued_event` of Hermes.
pub(super) fn check_continued(
    kind: &str,
    value: &Value,
    actor: &Dictionary,
    room: &Room,
) -> Done<Dictionary> {
    let keys = ["discussion_event_id", "thread_id", "grant"];
    let payload = CHECK.fields(value, &format!("{kind} payload"), &keys, &[])?;
    by_gateway(actor, room, &format!("{kind} requires the room gateway"))?;
    check_ids(&payload, &keys[..2])?;
    let message = format!("{kind} grant must be a positive integer");
    CHECK.number(&payload.value("grant"), &message, 1, Some(MOST_CONTINUES))?;
    Ok(payload)
}

/// The thread of a talk that came to its limit, and the number of the next time that it goes on. A stop, or a newer
/// message in the thread, ends the talk for good.
pub(in crate::gateway::automation::rooms) fn paused(
    events: &[Dictionary],
    id: &str,
) -> Option<Dictionary> {
    let (mut limit, mut times) = (None, 0);
    for event in events {
        let payload = event.part("payload");
        if payload.value("discussion_event_id") != id {
            continue;
        }
        let kind = event.value("kind");
        if kind == CONTINUED {
            (limit, times) = (None, times + 1);
        } else if kind == "room.activity" {
            limit = (payload.value("status") == "bounded").then_some(event);
        }
    }
    let limit = limit?;
    let thread = limit.part("payload").value("thread_id");
    let seq = |event: &Dictionary| event.value("seq").as_i64().unwrap_or_default();
    let source = events.iter().find(|event| event.value("event_id") == id);
    let source = seq(source.unwrap_or(limit));
    let is_over = |event: &Dictionary| {
        let kind = event.value("kind");
        let is_new = || event.part("payload").value("thread_id") == thread;
        kind == "room.stop_requested"
            || kind == "room.members_changed"
            || (kind == "message.user" && is_new())
    };
    let mut later = events.iter().filter(|event| seq(event) > source);
    if later.any(is_over) {
        return None;
    }
    let mut paused = Dictionary::default();
    paused.put("thread_id", thread);
    paused.put("grant", times + 1);
    Some(paused)
}

/// A member, for the question to the small model.
fn member_line(member: &Dictionary) -> String {
    let handle = str_of(&member.value("handle"));
    let about = member.some("description").map_or_default(str_of);
    let about = words(&about).collect::<Vec<_>>().join(" ");
    let about = first_letters(&about, 300);
    let name = member.some("name").map(str_of);
    let name = name.filter(|name| *name != handle);
    let name = name.map_or_default(|name| format!(" ({name})"));
    let about = if about.is_empty() {
        String::new()
    } else {
        format!(": {about}")
    };
    format!("- @{handle}{name}{about}")
}

/// `gateway.hosted_room_router:_one_line` of Hermes.
fn one_line(text: &Value) -> String {
    let text = super::text_or_empty(text);
    let text = words(&text).collect::<Vec<_>>().join(" ");
    let short = first_letters(&text, MOST_IN_MESSAGE);
    if short.len() == text.len() {
        text
    } else {
        format!("{short}...")
    }
}

/// The ids of the members in the answer of the small model. Nobody means everyone, and nothing means a wrong answer.
fn answer(text: &str, handles: &Dictionary) -> Option<Vec<Value>> {
    let mut text = strip(text);
    if text.starts_with("```") {
        text = text.trim_matches('`');
        text = strip(text.strip_prefix("json").unwrap_or(text));
    }
    let answer = Dictionary::of(&parse(text).ok()?).filter(|answer| answer.0.len() == 1)?;
    let picked = answer.named("members")?;
    if picked == "everyone" {
        return Some(Vec::new());
    }
    let picked = picked.as_array().filter(|picked| !picked.is_empty())?;
    let names: Option<Vec<_>> = picked.iter().map(Value::as_str).collect();
    let names = names?.into_iter();
    let names: Vec<_> = names
        .map(|name| super::roster::fold(strip(name).trim_start_matches('@')))
        .collect();
    if has_twins(&names) {
        return None;
    }
    names
        .iter()
        .map(|name| handles.named(name).cloned())
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_answer_of_the_model_is_strict() {
        let handles = Dictionary::of(&json!({"ada": "1", "bob": "2"})).unwrap();
        let of = |text: &str| answer(text, &handles);
        assert_eq!(of(r#"{"members": ["@Ada"]}"#), Some(vec![json!("1")]));
        assert_eq!(
            of("```json\n{\"members\": \"everyone\"}\n```"),
            Some(vec![])
        );
        for wrong in [
            "ada",
            r#"{"members": []}"#,
            r#"{"members": ["ada", "ADA"]}"#,
            r#"{"members": ["dan"]}"#,
            r#"{"members": ["ada"], "why": 1}"#,
        ] {
            assert_eq!(of(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_talk_waits_at_its_limit() {
        let event = |seq: i64, kind: &str, payload: Value| {
            let event = json!({"seq": seq, "event_id": format!("e{seq}"), "kind": kind, "payload": payload});
            Dictionary::of(&event).unwrap()
        };
        let limit = json!({"discussion_event_id": "e1", "status": "bounded", "thread_id": "t"});
        let mut events = vec![
            event(1, "message.user", json!({"thread_id": "t"})),
            event(2, "room.activity", limit),
        ];
        let pause = paused(&events, "e1").unwrap();
        assert_eq!(json!(pause), json!({"thread_id": "t", "grant": 1}));
        events.push(event(3, "message.user", json!({"thread_id": "t"})));
        assert!(paused(&events, "e1").is_none());
        events[2] = event(3, "room.continued", json!({"discussion_event_id": "e1"}));
        assert!(paused(&events, "e1").is_none());
    }

    #[test]
    fn a_member_has_one_line() {
        let member = json!({"handle": "ada", "name": "Ada", "description": " writes\ncode "});
        let member = Dictionary::of(&member).unwrap();
        assert_eq!(member_line(&member), "- @ada (Ada): writes code");
        let member = Dictionary::of(&json!({"handle": "ada", "name": "ada"})).unwrap();
        assert_eq!(member_line(&member), "- @ada");
    }
}
