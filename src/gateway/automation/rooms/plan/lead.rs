//! Rooms with a lead. A message that names nobody goes to the lead first, and the lead says who takes it. An answer
//! that names no member leaves the message with the lead: it never wakes the whole room.

use serde_json::{Value, json};

use super::{
    CHECK, Member, NewEvent, Room, Task, by_gateway,
    events::Line,
    next::Settings,
    publish::end_text,
    roster::{MENTION, fold, mentioned},
};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    automation::rooms::context::post_kind,
    python::{str_of, strip, words},
    rules::{
        Rule,
        macros::plain,
        values::{Record, Tuple},
    },
};

pub(super) const ASSIGNMENT: &str = "room.assignment";
const HOW: [&str; 2] = [
    "You are the lead of this room. A message arrived that names nobody, so you decide who takes it: pick the \
     member(s) whose role the request touches (yourself included when it is yours). Do not answer the message \
     itself here; whoever you pick answers it next.",
    r#"Reply with only a JSON object and nothing else, for example {"assign": ["handle"]}."#,
];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[plain!(
    "gateway.hosted_room_lead:parse_assignment",
    &[],
    |_call, text: Value, room: Record<Room>| Tuple {
        items: assigned(&super::text_or_empty(&text), &room.fields),
    }
)];

/// `gateway.hosted_room_lead:lead_member` of Hermes.
pub(super) fn lead<'r>(room: &'r Room, settings: &Settings) -> Option<&'r Member> {
    let mut members = room.members();
    let is_lead = |member: &&Member| member.member_id == settings.lead;
    (settings.routing == "lead").then(|| members.find(is_lead))?
}

/// Whether a message of a person starts a new thread and names nobody.
/// `gateway.hosted_room_lead:routes_through_lead` of Hermes.
pub(super) fn needs_a_choice(message: &Line, room: &Room, lines: &[Line]) -> bool {
    let members: Vec<_> = room.members().collect();
    if post_kind(&message.actor).is_some()
        || !mentioned([message.text("text")], &members, false).is_empty()
    {
        return false;
    }
    let thread = message.payload.value("thread_id");
    !lines.iter().any(|line| {
        line.seq < message.seq
            && (line.is("message.user") || line.is("message.member"))
            && line.payload.value("thread_id") == thread
    })
}

/// The question for the lead. `gateway.hosted_room_lead:routing_prompt` of Hermes.
pub(super) fn question(room: &Room, lead: &Member, message: &Line, about: &[String]) -> String {
    let (name, handle) = (&room.name, &lead.handle);
    let mut lines = vec![
        format!(r#"[Discussion: "{name}"] You are @{handle}, the lead of this room."#),
        String::new(),
    ];
    lines.extend_from_slice(about);
    lines.push("Members:".to_owned());
    for member in room.members() {
        let mut line = format!("- @{}", member.handle);
        if !member.display_name.is_empty() {
            line = format!("{line} ({})", member.display_name);
        }
        if member.member_id == lead.member_id {
            line.push_str(" (you)");
        }
        lines.push(line);
    }
    lines.push(String::new());
    lines.push("The message (from the user):".to_owned());
    lines.push(format!("  {}", message.text("text")));
    lines.extend(file_lines(message));
    lines.push(String::new());
    lines.extend(HOW.map(str::to_owned));
    lines.join("\n")
}

/// The names of the files of a message. Only the member who takes the message gets the files.
/// `gateway.hosted_room_lead:_attachment_lines` of Hermes.
fn file_lines(message: &Line) -> Vec<String> {
    let files = message.payload.value("attachments");
    let files = files.as_array().map_or_default(Vec::as_slice);
    let mut lines = Vec::new();
    for file in files.iter().map(|file| Dictionary::or_empty(Some(file))) {
        let name = file.some("name").map_or_else(|| "file".into(), str_of);
        let name: Vec<_> = words(&name).collect();
        let kind = str_of(&file.value("kind"));
        let mime = file.some("mime").map(|mime| format!(", {}", str_of(mime)));
        let mime = mime.unwrap_or_default();
        lines.push(format!("  - {} ({kind}{mime})", name.join(" ")));
    }
    if !lines.is_empty() {
        lines.insert(0, "Attached files:".to_owned());
    }
    lines
}

/// The first JSON object of a text that has the key `assign`. There can be other braces before it.
/// `gateway.hosted_room_lead:_first_assign_object` of Hermes.
fn answer_in(text: &str) -> Option<Value> {
    let starts = text.match_indices('{').map(|(at, _)| at);
    let mut values = starts.filter_map(|at| {
        let mut values = serde_json::Deserializer::from_str(&text[at..]).into_iter::<Value>();
        values.next()?.ok()
    });
    values.find(|value| value.get("assign").is_some())
}

/// The ids of the members that the lead names.
fn assigned(text: &str, room: &Room) -> Vec<String> {
    let answer = answer_in(text).unwrap_or_default();
    let picked = answer["assign"].as_array().map(Vec::as_slice);
    let picked = picked.unwrap_or_default().iter().filter_map(Value::as_str);
    let names = picked.filter_map(|name| {
        let name = strip(name).trim_start_matches('@');
        let tag = format!("@{name}");
        let found = MENTION.find(&tag)?;
        let is_all = matches!(fold(name).as_str(), "all" | "everyone");
        (found.as_str() == tag && !is_all).then_some(tag)
    });
    let members: Vec<_> = room.members().collect();
    let picked = mentioned(names, &members, false);
    picked
        .iter()
        .map(|member| member.member_id.clone())
        .collect()
}

/// Who takes the message. Nothing means that the lead still thinks. A turn of the lead that somebody stopped leaves
/// the message with the lead.
/// `gateway.hosted_room_lead:first_round_members` of Hermes.
pub(super) fn takers<'r>(
    room: &'r Room,
    lead: &'r Member,
    lines: &[Line],
    discussion: &str,
    task: &str,
) -> Option<Vec<&'r Member>> {
    // `gateway.hosted_room_lead:assignment` of Hermes.
    let mut assignments = lines.iter().filter(|line| line.is(ASSIGNMENT));
    if let Some(line) = assignments.find(|line| line.is_about(discussion)) {
        return Some(chosen(room, line));
    }
    let is_end = |line: &Line| line.kind.starts_with("turn.") && !line.is("turn.deferred");
    let mut ends = lines.iter().filter(|line| is_end(line));
    ends.any(|line| line.payload.value("task_id") == task)
        .then(|| vec![lead])
}

/// The members that a line of the log names.
pub(super) fn chosen<'r>(room: &'r Room, line: &Line) -> Vec<&'r Member> {
    let ids = line.payload.value("member_ids");
    let ids = ids.as_array().map_or_default(Vec::as_slice);
    let is_in = |member: &&Member| ids.iter().any(|id| *id == member.member_id);
    room.members().filter(is_in).collect()
}

/// `gateway.hosted_room_lead:validate_assignment_event` of Hermes.
pub(super) fn check_assignment(
    kind: &str,
    value: &Value,
    actor: &Dictionary,
    room: &Room,
) -> Done<Dictionary> {
    let keys = [
        "discussion_event_id",
        "thread_id",
        "task_id",
        "lead_member_id",
        "member_ids",
        "fallback",
    ];
    let payload = CHECK.fields(value, &format!("{kind} payload"), &keys, &[])?;
    by_gateway(actor, room, &format!("{kind} requires the room gateway"))?;
    let ids = payload.value("member_ids");
    let is_seated = |ids: &Vec<Value>| !ids.is_empty() && ids.iter().all(|id| room.has(id));
    let is_right = ids.as_array().is_some_and(is_seated)
        && room.has(&payload.value("lead_member_id"))
        && payload.value("fallback").is_boolean();
    if !is_right {
        return Err(CHECK.fail(format!("{kind} must name seated members and a seated lead")));
    }
    Ok(payload)
}

/// The event about the choice of the lead. A turn that failed, or that names nobody, leaves the message with the lead.
/// `gateway.hosted_room_lead:assignment_effect` of Hermes.
pub(super) fn assignment(
    result: &Value,
    task: &Task,
    room: &Room,
    status: &str,
) -> Option<NewEvent> {
    if !matches!(status, "settled" | "failed") {
        return None;
    }
    let mut chosen = Vec::new();
    if status == "settled" {
        chosen = assigned(&end_text(result, "text", ""), room);
    }
    let is_nobody = chosen.is_empty();
    let lead = task.member().member_id.clone();
    if is_nobody {
        chosen.push(lead.clone());
    }
    let names = &task.identity.fields;
    let mut payload = Dictionary::default();
    payload.put("discussion_event_id", task.discussion_event_id.clone());
    payload.put("thread_id", names.thread_id.clone());
    payload.put("task_id", names.task_id.clone());
    payload.put("lead_member_id", lead);
    payload.put("member_ids", json!(chosen));
    payload.put("fallback", is_nobody);
    let id = format!("dassign:{}", task.digest());
    Some(room.event(id, ASSIGNMENT, room.writer(), payload))
}

#[cfg(test)]
mod tests {
    use super::{super::tests::room, *};

    #[test]
    fn the_answer_of_the_lead_can_have_words_around_it() {
        let of = |text: &str| assigned(text, &room());
        assert_eq!(
            of(r#"see {notes}: {"assign": ["@Bob", "cy"]} ok"#),
            ["bob", "cy"]
        );
        assert_eq!(of(r#"{"a": {"assign": ["ada"]}}"#), ["ada"]);
        for text in [
            "",
            "bob",
            r#"{"assign": "bob"}"#,
            r#"{"assign": ["all", "b b", 3]}"#,
        ] {
            assert_eq!(of(text), [""; 0], "{text}");
        }
    }
}
