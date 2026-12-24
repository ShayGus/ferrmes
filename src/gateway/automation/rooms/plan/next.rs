//! The next turn of a room. A message with no name in it is for all members. After the first round only a member that
//! a bot named, and that did not speak since, gets a turn.

use std::{collections::HashSet, sync::LazyLock};

use regex::Regex;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use super::{
    CHECK, Decision, IDENTITY, Identity, Member, Room, TASK, Task,
    events::{self, Line, Seen, checked},
    hashed, lead, positive,
    prompt::{Reason, Turn, about, job_of},
    record, roster, router, text_or_empty,
};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    automation::rooms::{
        context::post_kind,
        files::OF_TASK,
        work::{OPTIONAL, PROMPT_BYTES, REQUIRED, task_files, task_input},
    },
    python::{equal, first_letters, pattern, strip, whole_number, words},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Items, Tuple, is_true},
    },
};

const CHANGED: &str = "gateway.hosted_room_discussion:DiscussionReconstructionError";
const PURPOSE_LETTERS: usize = 500;
const NOTES_BYTES: usize = 4 * 1024;
static TURN: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^d([1-9][0-9]*)\.r(0|[1-9][0-9]*)\.p([0-5])\.s([1-9][0-9]*)\.m([0-9a-f]{24})$")
});

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    plain!(
        "gateway.hosted_room_discussion:turn_round",
        &[],
        |_call, turn_id: String| Place::of(&turn_id).map(|place| place.round)
    ),
    flow!(
        "gateway.hosted_room_discussion:plan_next_task",
        |call,
         room_value: Value,
         events: Items<Value>,
         initial_watermarks: Option<Dictionary>,
         freeze_input_context: Value,
         limits: Value,
         room_context: Option<Dictionary>| async {
            let profiles = roster::local_profiles(call).await?;
            let room = roster::room(&room_value, &profiles)?;
            let settings = Settings::of(&room_context.unwrap_or_default())?;
            let lines = checked(&events.0, &room)?;
            let limit = |name: &str| limits["f"][name].as_i64().unwrap_or_default();
            let planner = Planner {
                is_frozen: is_true(&freeze_input_context),
                ..Planner::of(
                    &room,
                    &lines,
                    &settings,
                    (limit("max_rounds"), limit("max_messages")),
                    initial_watermarks.unwrap_or_default(),
                )
            };
            Ok(planner.decide()?.in_python())
        }
    ),
    flow!(
        "gateway.hosted_room_discussion:DiscussionLimits.__post_init__",
        |call| async {
            let limits = Live::argument(call, "self");
            for name in ["max_rounds", "max_messages"] {
                let limit: Value = limits.field(name).await?;
                positive(&limit, &format!("hosted_rooms.discussion.{name}"))?;
            }
            Ok(())
        }
    )
    .keeps(&["self"]),
    flow!(
        "gateway.hosted_room_discussion:reconstruct_task_plan",
        |call, room_value: Value, events: Items<Value>, task: Dictionary| async {
            let profiles = roster::local_profiles(call).await?;
            let room = roster::room(&room_value, &profiles)?;
            let lines = checked(&events.0, &room)?;
            Ok(record(TASK, again(&room, &lines, &task)?))
        }
    ),
];

/// What the person set for a room.
#[derive(Default)]
pub(super) struct Settings {
    pub(super) purpose: String,
    pub(super) notes: String,
    pub(super) routing: String,
    pub(super) lead: String,
}

impl Settings {
    /// `session_rules.hosted_rooms.validate_context` of Hermes, with its error in the class of this module.
    pub(super) fn of(given: &Dictionary) -> Done<Self> {
        let text = |key: &str| text_or_empty(&given.value(key));
        let purpose = words(&text("purpose")).collect::<Vec<_>>().join(" ");
        if purpose.chars().count() > PURPOSE_LETTERS {
            let text = format!("purpose must be at most {PURPOSE_LETTERS} characters");
            return Err(CHECK.fail(text));
        }
        let notes = strip(&text("notes")).to_owned();
        if notes.len() > NOTES_BYTES {
            return Err(CHECK.fail(format!("notes must be at most {NOTES_BYTES} bytes")));
        }
        let mut routing = text("routing");
        if routing.is_empty() {
            "everyone".clone_into(&mut routing);
        }
        if !matches!(routing.as_str(), "everyone" | "lead" | "auto") {
            return Err(CHECK.fail("routing must be 'everyone', 'lead' or 'auto'"));
        }
        let mut lead = String::new();
        if routing == "lead" {
            strip(&text("lead_member_id")).clone_into(&mut lead);
            if lead.is_empty() {
                return Err(CHECK.fail("lead routing needs a lead_member_id"));
            }
        }
        Ok(Self {
            purpose,
            notes,
            routing,
            lead,
        })
    }
}

/// The parts of the id of a turn.
pub(super) struct Place {
    source: i64,
    pub(super) round: i64,
    position: usize,
    seen: i64,
    member: String,
}

impl Place {
    pub(super) fn of(id: &str) -> Option<Self> {
        let found = TURN.captures(id)?;
        Some(Self {
            source: found[1].parse().ok()?,
            round: found[2].parse().ok()?,
            position: found[3].parse().ok()?,
            seen: found[4].parse().ok()?,
            member: found[5].to_owned(),
        })
    }
}

/// `gateway.hosted_room_discussion:_member_digest` of Hermes.
fn digest_of(member: &Member) -> String {
    let target = if is_true(&member.target) {
        member.target.clone()
    } else {
        json!({"kind": "local", "profile": member.profile})
    };
    let target = hashed(&target, false);
    let (id, profile, handle) = (&member.member_id, &member.profile, &member.handle);
    let text = format!("{id}\0{profile}\0{handle}\0{target}");
    first_letters(&hash(&text), 24).to_owned()
}

fn hash(text: &str) -> String {
    base16ct::lower::encode_string(&Sha256::digest(text))
}

/// The files of a message that a member may see, each with its message.
/// `gateway.hosted_room_discussion:_event_attachments` of Hermes.
fn files_for(line: &Line, member: &Member) -> Vec<Dictionary> {
    if line.is("message.member") {
        let readers = line.payload.value("recipient_member_ids");
        let is_reader = |readers: &Vec<Value>| readers.iter().any(|id| *id == member.member_id);
        if line.payload.value("member_id") == member.member_id
            || readers
                .as_array()
                .is_some_and(|readers| !is_reader(readers))
        {
            return Vec::new();
        }
    }
    let files = line.payload.value("attachments");
    let files = files.as_array().map_or_default(Vec::as_slice);
    let files = files.iter().map(|file| {
        let mut file = Dictionary::or_empty(Some(file));
        file.put("event_id", line.id.clone());
        file
    });
    files.collect()
}

/// The new messages that fit into one turn, and their files.
/// `gateway.hosted_room_discussion:_bounded_task_delta` of Hermes.
fn new_for<'l>(
    messages: &[&'l Line],
    seen: i64,
    member: &Member,
) -> (Vec<&'l Line>, Vec<Dictionary>) {
    let (mut lines, mut files, mut bytes) = (Vec::new(), Vec::new(), 0);
    for line in messages.iter().filter(|line| line.seq > seen) {
        let more = files_for(line, member);
        let sizes = more.iter().filter_map(|file| file.value("size").as_i64());
        bytes += sizes.sum::<i64>();
        // The files of one message always fit, so a turn takes whole messages only.
        if files.len() + more.len() > OF_TASK.0 || bytes > OF_TASK.1 {
            break;
        }
        lines.push(*line);
        files.extend(more);
    }
    (lines, files)
}

/// Whether the person wrote the name of the member, so that it must answer.
/// `gateway.hosted_room_discussion:_requires_direct_reply` of Hermes.
pub(super) fn must_answer(room: &Room, source: Option<&Line>, member: &Member, round: i64) -> bool {
    let source = source.filter(|line| round == 0 && line.is("message.user"));
    source.is_some_and(|line| {
        let members: Vec<_> = room.members().collect();
        roster::mentioned([line.text("text")], &members, false).contains(&member)
    })
}

/// A turn, before it has its id.
struct Draft<'r> {
    room: &'r Room,
    message: &'r Line,
    member: &'r Member,
    position: usize,
    round: i64,
    until: i64,
    prompt: String,
    input: Option<Dictionary>,
    files: Vec<Dictionary>,
    is_routing: bool,
}

impl Draft<'_> {
    /// `gateway.hosted_room_discussion:_make_task_plan` of Hermes.
    fn task(self) -> Done<Task> {
        let (message, member) = (self.message, self.member);
        let (source, round, position, until) = (message.seq, self.round, self.position, self.until);
        let turn = format!(
            "d{source}.r{round}.p{position}.s{until}.m{}",
            digest_of(member)
        );
        let files = if self.files.is_empty() {
            None
        } else {
            Some(json!(task_files(&json!(self.files))?))
        };
        let thread = message.payload.value("thread_id");
        let mut seed = json!({
            "discussion_event_id": message.id, "member_id": member.member_id, "member_index": position,
            "room_id": self.room.room_id, "round_index": round, "seen_through_seq": until,
            "source_event_seq": source, "thread_id": thread,
        });
        if self.is_routing {
            // The text of this turn has the names of the room and its members. They can change, and the id must not.
            seed["lead_routing"] = json!(true);
        } else {
            seed["prompt_sha256"] = json!(hash(&self.prompt));
        }
        let mut payload = Dictionary::default();
        payload.put("target_member_id", member.member_id.clone());
        payload.put("target_profile", member.profile.clone());
        payload.put("prompt", self.prompt);
        payload.put("source_event_seq", source);
        if let Some(files) = files {
            seed["attachments"] = files.clone();
            payload.put("attachments", files);
        }
        if let Some(input) = self.input {
            seed["input_context"] = json!(input);
            payload.put("input_context", input);
        }
        if self.is_routing {
            payload.put("lead_routing", true);
        }
        let identity = Identity {
            room_id: self.room.room_id.clone(),
            task_id: format!("dtask:{}", first_letters(&hash(&hashed(&seed, true)), 48)),
            thread_id: message.text("thread_id"),
            turn_id: turn,
        };
        Ok(Task {
            identity: record(IDENTITY, identity),
            payload,
            discussion_event_id: message.id.clone(),
            member: member.in_python(),
            member_index: position,
            round_index: round,
            seen_through_seq: until,
        })
    }
}

/// The oldest message of a person that waits for an answer. Only the newest one of a thread counts.
/// `gateway.hosted_room_discussion:_pending_discussion` of Hermes.
fn waiting(lines: &[Line]) -> Option<&Line> {
    let stops = lines.iter().filter(|line| line.is("room.stop_requested"));
    let stopped = stops.map(|line| line.seq).max().unwrap_or(0);
    // `gateway.hosted_room_router:continued_through` of Hermes.
    let goes_on = |id: &str, seq: i64| router::continues(lines, id).any(|line| line.seq > seq);
    let is_over = |message: &&Line| {
        let mut ends = lines.iter().filter(|line| line.is("room.activity"));
        ends.any(|line| line.is_about(&message.id) && !goes_on(&message.id, line.seq))
    };
    let mut threads = HashSet::new();
    let messages = lines.iter().rev().filter(|line| line.is("message.user"));
    let messages = messages.filter(|line| threads.insert(line.text("thread_id")));
    messages
        .filter(|line| line.seq > stopped && !is_over(line))
        .last()
}

/// The messages of a thread.
struct Thread<'l> {
    all: Vec<&'l Line>,
    /// The messages of the bots about the message of the person.
    answers: Vec<&'l Line>,
}

impl<'l> Thread<'l> {
    /// The storage writes the message of a bot before the end of its turn. When the gateway stops between the two,
    /// the message is not a part of the talk yet, and the same turn comes again.
    /// `gateway.hosted_room_discussion:_thread_messages` of Hermes.
    fn of(lines: &'l [Line], message: &Line) -> Self {
        let thread = message.text("thread_id");
        let ends = lines.iter().filter(|line| line.is("turn.settled"));
        let known: HashSet<_> = ends.map(|line| line.text("message_event_id")).collect();
        let in_thread = lines.iter().filter(|line| line.is_in(&thread));
        let is_message = |line: &&Line| {
            line.is("message.user") || (line.is("message.member") && known.contains(&line.id))
        };
        let all: Vec<_> = in_thread.filter(is_message).collect();
        let answers = all.iter().copied();
        let answers =
            answers.filter(|line| line.is("message.member") && line.is_about(&message.id));
        Self {
            answers: answers.collect(),
            all,
        }
    }

    /// The members that a bot named, and that did not write since.
    /// `gateway.hosted_room_discussion:_unaddressed_member_mentions` of Hermes.
    fn named_by_bots<'r>(&self, room: &'r Room, from: i64) -> Vec<&'r Member> {
        let members: Vec<_> = room.members().collect();
        let (mut named, mut wrote) = (Vec::new(), Vec::new());
        let messages = self.all.iter().filter(|line| line.seq >= from);
        for line in messages.filter(|line| line.is("message.member")) {
            let writer = line.text("member_id");
            for member in roster::mentioned([line.text("text")], &members, false) {
                if member.member_id != writer {
                    named.push((&member.member_id, line.seq));
                }
            }
            wrote.push((writer, line.seq));
        }
        let mut members = members;
        members.retain(|member| {
            let named = named.iter().filter(|(id, _)| **id == member.member_id);
            let wrote = wrote.iter().filter(|(id, _)| *id == member.member_id);
            let wrote = wrote.map(|(_, seq)| *seq).max().unwrap_or(0);
            named
                .map(|(_, seq)| *seq)
                .max()
                .is_some_and(|named| wrote <= named)
        });
        members
    }
}

/// Who has the first round.
enum First<'r> {
    /// The members that the text names, or all.
    Named,
    /// The small model picked them.
    Picked(Vec<&'r Member>),
    /// The lead gave them the message.
    Given(&'r Member, Vec<&'r Member>),
}

/// The turn in which the lead gives the message to others.
struct LeadRound<'r> {
    task: Task,
    lead: &'r Member,
    /// Who has the message, when the turn is over.
    members: Option<Vec<&'r Member>>,
}

pub(super) struct Planner<'r> {
    room: &'r Room,
    lines: &'r [Line],
    settings: &'r Settings,
    /// The most rounds, and the most messages of bots, for one message of a person.
    limits: (i64, i64),
    /// What the members have seen in the lines that are not in the log any more.
    before: Dictionary,
    /// Whether the turn keeps the numbers of the messages that it reads.
    is_frozen: bool,
}

impl<'r> Planner<'r> {
    pub(super) fn of(
        room: &'r Room,
        lines: &'r [Line],
        settings: &'r Settings,
        limits: (i64, i64),
        before: Dictionary,
    ) -> Self {
        Self {
            room,
            lines,
            settings,
            limits,
            before,
            is_frozen: true,
        }
    }

    pub(super) fn decide(&self) -> Done<Decision> {
        let Some(message) = waiting(self.lines) else {
            return Ok(Decision {
                status: "idle".to_owned(),
                reason: "no_pending_user_event".to_owned(),
                ..Decision::default()
            });
        };
        let times = router::continues(self.lines, &message.id).count();
        let times = i64::try_from(times).unwrap_or(i64::MAX - 1);
        let is = |status: &str, reason: &str, task: Option<Task>| Decision {
            status: status.to_owned(),
            reason: reason.to_owned(),
            discussion_event_id: Some(message.id.clone()),
            source_event_seq: Some(message.seq),
            thread_id: Some(message.text("thread_id")),
            task: task.map(|task| record(TASK, task)),
            continues: times,
        };
        let (rounds, messages) = self.limits;
        let (rounds, messages) = (rounds * (times + 1), messages * (times + 1));
        let thread = Thread::of(self.lines, message);
        if i64::try_from(thread.answers.len()).is_ok_and(|count| count >= messages) {
            return Ok(is("bounded", "max_messages", None));
        }
        let mut routing = None;
        let first = match router::choice(self.room, message, self.lines, self.settings) {
            router::Choice::Waits => return Ok(is("route", "router_pending", None)),
            router::Choice::Is(members) => First::Picked(members),
            router::Choice::Off => match self.lead_round(message)? {
                None => First::Named,
                Some(LeadRound {
                    task,
                    lead,
                    members,
                }) => {
                    let Some(members) = members else {
                        return Ok(is("task", "lead_routing", Some(task)));
                    };
                    routing = Some(task.identity.fields.task_id);
                    First::Given(lead, members)
                }
            },
        };
        let talk = Talk {
            planner: self,
            message,
            seen: self.seen()?,
            over: self.over(message, routing.as_deref()),
            again: router::next_round(self.lines, &message.id, &thread.answers),
            thread,
            first,
        };
        for round in 0..rounds {
            if let Some(task) = talk.turn_in(round)? {
                return Ok(is("task", "member_turn", Some(task)));
            }
            let mut answers = talk.thread.answers.iter();
            if !answers.any(|line| line.number("round_index") == round) {
                return Ok(is("settled", "silent_round", None));
            }
        }
        Ok(is("bounded", "max_rounds", None))
    }

    /// `gateway.hosted_room_discussion:_lead_round` of Hermes.
    fn lead_round(&self, message: &Line) -> Done<Option<LeadRound<'r>>> {
        let (room, lines) = (self.room, self.lines);
        let Some(lead) = lead::lead(room, self.settings) else {
            return Ok(None);
        };
        if !lead::needs_a_choice(message, room, lines) {
            return Ok(None);
        }
        let draft = Draft {
            room,
            message,
            member: lead,
            position: 0,
            round: 0,
            until: message.seq - 1,
            prompt: lead::question(room, lead, message, &about(self.settings)),
            input: None,
            files: Vec::new(),
            is_routing: true,
        };
        let task = draft.task()?;
        let id = &task.identity.fields.task_id;
        let members = lead::takers(room, lead, lines, &message.id, id);
        Ok(Some(LeadRound {
            task,
            lead,
            members,
        }))
    }

    /// `gateway.hosted_room_discussion:_effective_watermarks` of Hermes.
    fn seen(&self) -> Done<Seen> {
        let mut seen = events::seen(self.lines)?;
        for (place, number) in &self.before.0 {
            let place: Option<Tuple<(Value, Value)>> = serde_json::from_value(place.clone()).ok();
            let (Some(place), Some(number)) = (place, whole_number(number)) else {
                continue;
            };
            let (thread, member) = place.items;
            let place = (
                crate::gateway::python::str_of(&thread),
                crate::gateway::python::str_of(&member),
            );
            let last = seen.entry(place).or_default();
            *last = number.max(*last);
        }
        Ok(seen)
    }

    /// The turns about the message that are over. The turn in which the lead gave the message away does not count.
    fn over(&self, message: &Line, routing: Option<&str>) -> HashSet<(i64, String)> {
        let ends = self
            .lines
            .iter()
            .filter(|line| line.is_end() && line.is_about(&message.id));
        let ends = ends.filter(|line| routing.is_none_or(|id| line.payload.value("task_id") != id));
        ends.map(|line| (line.number("round_index"), line.text("member_id")))
            .collect()
    }
}

/// The talk about one message of a person.
struct Talk<'r, 'p> {
    planner: &'p Planner<'r>,
    message: &'r Line,
    thread: Thread<'r>,
    seen: Seen,
    over: HashSet<(i64, String)>,
    /// The first round after the person let the talk go on.
    again: Option<i64>,
    first: First<'r>,
}

impl<'r> Talk<'r, '_> {
    /// The members with a turn in this round. Each round starts with the next member.
    /// `gateway.hosted_room_discussion:_rotate` of Hermes.
    fn members(&self, round: i64) -> Vec<&'r Member> {
        let room = self.planner.room;
        let mut members = if round == 0 {
            match &self.first {
                First::Named => self.named(),
                First::Picked(members) | First::Given(_, members) => members.clone(),
            }
        } else {
            self.thread.named_by_bots(room, self.message.seq)
        };
        if members.is_empty() && Some(round) == self.again {
            members = room.members().collect();
        }
        let count = i64::try_from(members.len()).unwrap_or(1).max(1);
        members.rotate_left(usize::try_from(round % count).unwrap_or_default());
        members
    }

    /// A message of a person with no name in it is for all. The result of a timed job is only for those that it
    /// names, and the notice about a job that failed is for nobody.
    /// `gateway.hosted_room_discussion:_first_round_responders` of Hermes.
    fn named(&self) -> Vec<&'r Member> {
        let kind = post_kind(&self.message.actor);
        if kind == Some("notice") {
            return Vec::new();
        }
        let members: Vec<_> = self.planner.room.members().collect();
        roster::mentioned([self.message.text("text")], &members, kind.is_none())
    }

    fn turn_in(&self, round: i64) -> Done<Option<Task>> {
        let planner = self.planner;
        for (position, member) in self.members(round).into_iter().enumerate() {
            let place = (self.message.text("thread_id"), member.member_id.clone());
            let seen = self.seen.get(&place).copied().unwrap_or(0);
            let (new, files) = new_for(&self.thread.all, seen, member);
            let is_over = self.over.contains(&(round, member.member_id.clone()));
            let Some(last) = new.last().filter(|_| !is_over || !files.is_empty()) else {
                continue;
            };
            let input = if planner.is_frozen || !files.is_empty() {
                let numbers: Vec<_> = new.iter().map(|line| line.seq).collect();
                let input = task_input(&json!({"watermark": seen, "event_seqs": numbers}))?;
                Some(input)
            } else {
                None
            };
            let turn = Turn {
                room: planner.room,
                member,
                messages: &self.thread.all,
                seen,
                until: last.seq,
                reason: self.reason(member, round),
                settings: planner.settings,
            };
            let draft = Draft {
                room: planner.room,
                message: self.message,
                member,
                position,
                round,
                until: last.seq,
                prompt: turn.text()?,
                input,
                files,
                is_routing: false,
            };
            return draft.task().map(Some);
        }
        Ok(None)
    }

    fn reason(&self, member: &Member, round: i64) -> Reason<'r> {
        let room = self.planner.room;
        if let First::Given(lead, _) = &self.first
            && round == 0
            && *lead != member
        {
            return Reason::Lead(lead);
        }
        let job = job_of(self.message);
        let is_picked = match &self.first {
            First::Picked(members) => round == 0 && members.len() < room.members.items.len(),
            _ => false,
        };
        let must = must_answer(room, Some(self.message), member, round);
        match job {
            Some(job) if must || is_picked => Reason::Named(Some(job)),
            _ if is_picked => Reason::Picked,
            _ if must => Reason::Named(None),
            _ => Reason::Present,
        }
    }
}

/// The same turn from the log again, after a restart. Any difference is an error.
pub(super) fn again(room: &Room, lines: &[Line], task: &Dictionary) -> Done<Task> {
    let fail = |text: &str| HermesError::new(CHANGED, text);
    let identity = Dictionary::of(&task.value("identity")["f"]);
    let identity = identity.filter(|_| task.value("identity")["$"] == IDENTITY);
    let (Some(identity), Some(payload)) = (identity, Dictionary::of(&task.value("payload"))) else {
        return Err(fail("driver task has no valid identity or payload"));
    };
    let is_known = |key: &Value| REQUIRED.iter().chain(&OPTIONAL).any(|name| key == name);
    if !REQUIRED.iter().all(|name| payload.has(name))
        || !payload.0.iter().all(|(key, _)| is_known(key))
    {
        return Err(fail("driver task payload shape changed"));
    }
    let turn = identity.value("turn_id");
    let place = turn.as_str().and_then(Place::of);
    let place = place.ok_or_else(|| fail("turn_id is not a Discussion coordinate"))?;
    if payload.value("source_event_seq") != place.source {
        return Err(fail("task source event does not match turn_id"));
    }
    let mut messages = lines.iter().filter(|line| line.is("message.user"));
    let message = messages.find(|line| line.seq == place.source);
    let message = message.ok_or_else(|| fail("task source user event is missing"))?;
    let thread = message.payload.value("thread_id");
    if identity.value("room_id") != room.room_id || identity.value("thread_id") != thread {
        return Err(fail("task identity does not match its room thread"));
    }
    let (profile, id) = (
        payload.value("target_profile"),
        payload.value("target_member_id"),
    );
    let mut members = room.members().filter(|member| profile == member.profile);
    let member = members.find(|member| id.is_null() || id == member.member_id);
    let member = member.filter(|member| digest_of(member) == place.member);
    let member = member.ok_or_else(|| fail("task target member does not match turn_id"))?;
    let prompt = payload.value("prompt");
    let prompt = prompt.as_str().filter(|prompt| !strip(prompt).is_empty());
    let prompt = prompt.ok_or_else(|| fail("task prompt is missing"))?;
    if prompt.len() > PROMPT_BYTES {
        return Err(fail("task prompt exceeds the driver limit"));
    }
    let input = payload.named("input_context");
    let input = input.map(|input| input_again(input, lines, &place, &thread));
    let input = input.transpose()?;
    let mut files = Vec::new();
    if payload.has("attachments") {
        let Some(input) = &input else {
            return Err(fail("attachment task requires frozen input_context"));
        };
        let numbers = input.value("event_seqs");
        let numbers = numbers.as_array().map_or_default(Vec::as_slice);
        for line in lines
            .iter()
            .filter(|line| numbers.iter().any(|seq| *seq == line.seq))
        {
            files.extend(files_for(line, member));
        }
    }
    let is_routing = is_lead_turn(&payload, &place)?;
    let draft = Draft {
        room,
        message,
        member,
        position: place.position,
        round: place.round,
        until: place.seen,
        prompt: prompt.to_owned(),
        input,
        files,
        is_routing,
    };
    let task = draft.task()?;
    let is_same = json!(task.identity.fields) == json!(identity)
        && equal(&json!(task.payload), &json!(payload));
    is_same
        .then_some(task)
        .ok_or_else(|| fail("driver task failed deterministic reconstruction"))
}

fn input_again(input: &Value, lines: &[Line], place: &Place, thread: &Value) -> Done<Dictionary> {
    let fail = |text: &str| HermesError::new(CHANGED, text);
    let input = task_input(input).map_err(|error| fail(&error.text()).because(&error))?;
    let numbers = input.value("event_seqs");
    let numbers = numbers.as_array().map_or_default(Vec::as_slice);
    if numbers.last().is_none_or(|last| *last != place.seen) {
        return Err(fail("task input does not match turn_id"));
    }
    let is_message = |line: &Line| {
        (line.is("message.user") || line.is("message.member"))
            && line.payload.value("thread_id") == *thread
    };
    let has = |seq: &Value| {
        lines
            .iter()
            .any(|line| *seq == line.seq && is_message(line))
    };
    if !numbers.iter().all(has) {
        return Err(fail("task input message is missing"));
    }
    Ok(input)
}

/// Whether a turn is the one in which the lead gives the message away. Such a turn is always the first one.
/// `gateway.hosted_room_discussion:_reconstructed_lead_routing` of Hermes.
fn is_lead_turn(payload: &Dictionary, place: &Place) -> Done<bool> {
    let Some(routing) = payload.named("lead_routing") else {
        return Ok(false);
    };
    let is_right = *routing == true
        && (place.round, place.position) == (0, 0)
        && place.seen == place.source - 1
        && !payload.has("input_context")
        && !payload.has("attachments");
    let text = "lead routing task does not match its turn_id";
    let error = || HermesError::new(CHANGED, text);
    is_right.then_some(true).ok_or_else(error)
}

#[cfg(test)]
mod tests {
    use super::{
        super::tests::{line, person, room},
        *,
    };

    fn plan(room: &Room, events: &[Value]) -> (Decision, Vec<Line>) {
        let lines = checked(events, room).unwrap();
        let settings = Settings::of(&Dictionary::default()).unwrap();
        let planner = Planner {
            room,
            lines: &lines,
            settings: &settings,
            limits: (3, 10),
            before: Dictionary::default(),
            is_frozen: true,
        };
        let decision = planner.decide().unwrap();
        (decision, lines)
    }

    fn task(decision: Decision) -> Task {
        decision.task.unwrap().fields
    }

    #[test]
    fn a_message_without_a_name_is_for_all() {
        let room = room();
        let (decision, _) = plan(&room, &[person(1, "t", "hello")]);
        assert_eq!(decision.status, "task");
        assert_eq!(decision.reason, "member_turn");
        assert_eq!(task(decision).member().handle, "ada");
        let (decision, _) = plan(&room, &[person(1, "t", "hello @cy")]);
        let task = task(decision);
        assert_eq!(
            (task.member().handle.as_str(), task.member_index),
            ("cy", 0)
        );
        let text = task.payload.value("prompt");
        assert!(
            text.as_str()
                .unwrap()
                .contains("- The user directly addressed you. Reply with")
        );
    }

    #[test]
    fn a_stop_ends_the_talk() {
        let stop = json!({"kind": "gateway", "id": "gate"});
        let stop = line(2, "room.stop_requested", &stop, &json!({"cancel_id": "c"}));
        let (decision, _) = plan(&room(), &[person(1, "t", "hello"), stop]);
        assert_eq!(decision.status, "idle");
    }

    #[test]
    fn the_same_turn_comes_after_a_restart() {
        let room = room();
        let (decision, lines) = plan(&room, &[person(1, "t", "hello")]);
        let task = task(decision);
        let row = |task: &Task| {
            let row = json!({"identity": task.identity, "payload": task.payload});
            Dictionary::of(&row).unwrap()
        };
        assert_eq!(again(&room, &lines, &row(&task)).unwrap(), task);
        // A turn of an old program can have another text, and then its id has the hash of that text.
        let mut old = task.clone();
        old.payload.put("prompt", "Old room prompt");
        let error = again(&room, &lines, &row(&old)).unwrap_err();
        assert_eq!(
            error.text(),
            "driver task failed deterministic reconstruction"
        );
        let draft = Draft {
            room: &room,
            message: &lines[0],
            member: room.members().next().unwrap(),
            position: 0,
            round: 0,
            until: 1,
            prompt: "Old room prompt".to_owned(),
            input: None,
            files: Vec::new(),
            is_routing: false,
        };
        let old = draft.task().unwrap();
        assert_eq!(again(&room, &lines, &row(&old)).unwrap(), old);
    }

    #[test]
    fn a_turn_has_its_round_in_its_id() {
        let id = format!("d12.r3.p2.s14.m{}", "a".repeat(24));
        assert_eq!(Place::of(&id).map(|place| place.round), Some(3));
        assert!(Place::of("d0.r1").is_none());
    }
}
