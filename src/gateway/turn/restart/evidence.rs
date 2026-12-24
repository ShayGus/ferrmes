//! The calls of tools without a result, for the note to an agent whose turn was cut off.
//!
//! The history that the model sees does not have these calls. The note names each one, so that the model looks before
//! it does the same thing again.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::super::tools::or_nothing;
use crate::gateway::{
    access::{
        ask::{Done, except, must},
        dictionary::{field, rows},
    },
    busy::{fields, made},
    python::{first_letters, str_of, strip},
    rules::{
        Rule,
        live::Live,
        values::{Items, Object, Set, is_true, members},
    },
};

const EVIDENCE: &str = "gateway.run_resume_evidence:ResumeEvidence";
const NOT_READ: &str = "gateway.run_resume_evidence:_UnreadTranscript";
/// The place of a call in the turn: Rust writes it into the call, and it comes back after the repair of the turn.
const PLACE: &str = "_ferrmes_place";
const MAX_LETTERS: usize = 300;
const MAX_CALLS: usize = 8;
const NOTE_WITHOUT_LIST: &str = "\n\nWhether the interrupted turn made tool calls could not be read back; any action \
                                 requested after the last user message may have run. Inspect state before repeating it.";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_resume_evidence:resume_evidence_history",
        |call, separate_observed: bool| async {
            let turn = Live::argument(call, "ctx");
            let as_loaded = || made(EVIDENCE, &[Object::argument("agent_history")]);
            let (snapshot, session): (Value, Value) =
                fields(&turn, &["history", "session_id"]).await?;
            let snapshot = members(&snapshot).cloned().unwrap_or_default();
            let last = last_person(&snapshot);
            let entry = turn.given("entry");
            let now: Option<Value> = entry.known_field("session_id").await?;
            let same_session = now.is_some_and(|id| id == session);
            if last.is_none() || !is_true(&session) || !same_session {
                return Ok(as_loaded());
            }
            let store = turn.given("store");
            let load = store.call_named::<Vec<Value>>(
                "load_transcript",
                [&session],
                json!({"repair_alternation": false}),
            );
            let raw = match load.await {
                Err(error) if error.is("gateway.session_transcript:TranscriptReadError") => {
                    tracing::warn!(
                        "Resume note for session {} cannot list the interrupted turn's tool calls (transcript read \
                         failed); the note tells the model to inspect state before repeating any action",
                        str_of(&session)
                    );
                    let history = made(NOT_READ, &[Object::argument("agent_history")]);
                    return Ok(made(EVIDENCE, &[history]));
                }
                raw => raw?,
            };
            let raw = if separate_observed {
                let raw = without_chatter(raw);
                let asked = last_person(&without_chatter(snapshot));
                if asked.is_none() || last_person(&raw) != asked {
                    return Ok(as_loaded());
                }
                raw
            } else if last_person(&raw) == last {
                raw
            } else {
                return Ok(as_loaded());
            };
            let is_shown =
                |row: &Value| !["system", "session_meta"].iter().any(|role| is(row, role));
            let raw: Vec<_> = raw.into_iter().filter(is_shown).collect();
            let started = started_calls(&store, &session, &raw).await?;
            let started = Set {
                items: started,
                is_frozen: true,
            };
            Ok(made(EVIDENCE, &(raw, started)))
        }
    ),
    turn!(
        "gateway.run_resume_evidence:unanswered_tool_calls_record",
        |call| async {
            let mut history = Live::argument(call, "history");
            let mut started = Value::Null;
            if history.is_one_of(&[EVIDENCE]).await? {
                started = history.field("dispatched").await?;
                history = history.part("history").await?;
            }
            if history.is_one_of(&[NOT_READ]).await? {
                return Ok(NOTE_WITHOUT_LIST.to_owned());
            }
            let Items(all) = history.field("").await?;
            let Items(shown) = match Live::optional(call, "shown") {
                Some(shown) => shown.field("").await?,
                None => Items(all.clone()),
            };
            let turn = last_turn(&all);
            let own = shown_calls(&history, turn, false).await?;
            let own: HashSet<_> = own.into_iter().map(|(place, _)| place).collect();
            let shown = shown_calls(&history, last_turn(&shown), true).await?;
            let mut free: Vec<_> = shown.into_iter().map(|(_, names)| names).collect();
            let mut lines = Vec::new();
            for (row, message) in turn.iter().enumerate() {
                if !is(message, "assistant") {
                    continue;
                }
                let ids = field(message, "_tool_call_uids");
                for (index, tool) in calls(message).iter().enumerate() {
                    let names = names_of_call(tool);
                    let claim = free.iter().position(|other| !other.is_disjoint(&names));
                    if let Some(claim) = claim.filter(|_| own.contains(&(row, index))) {
                        free.remove(claim);
                        continue;
                    }
                    let mut line = line_of(&history, tool).await?;
                    let id = ids.and_then(|ids| field(ids, &call_id(tool)));
                    if id.is_some_and(|id| {
                        members(&started).is_some_and(|started| started.contains(id))
                    }) {
                        line += " — dispatch recorded; may have run, completion unconfirmed";
                    }
                    lines.push(line);
                }
            }
            Ok(note(&lines))
        }
    )
    .keeps(&["history", "shown"]),
];

fn note(lines: &[String]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let first = lines[..lines.len().min(MAX_CALLS)].join("\n");
    let more = lines.len().saturating_sub(MAX_CALLS);
    let more = (more > 0).then(|| format!("\n- … and {more} more"));
    let more = more.unwrap_or_default();
    format!(
        "\n\nThese tool calls of the interrupted turn have no result in the history (outcome UNKNOWN; they may have \
         run):\n{first}{more}"
    )
}

/// Whether the message has this role.
fn is(message: &Value, role: &str) -> bool {
    field(message, "role").is_some_and(|value| value == role)
}

/// `message_uid_or_none(message)`.
fn id_of(message: &Value) -> Option<&str> {
    let id = field(message, "message_uid").and_then(Value::as_str);
    id.filter(|id| !id.is_empty())
}

/// The id of the last message of a person. A repair can put several messages into one, and then the last one counts.
/// `gateway.run_resume_evidence:_last_user_uid` of Hermes.
fn last_person(history: &[Value]) -> Option<String> {
    let last = history.iter().rev().find(|row| is(row, "user"))?;
    let own = id_of(last)?;
    let others = field(last, "_absorbed_message_uids").and_then(Value::as_array);
    let mut others = Vec::from_iter(others.into_iter().flatten().filter_map(Value::as_str));
    others.retain(|id| !id.is_empty());
    let mut seen = HashSet::new();
    others.retain(|id| seen.insert(*id));
    Some(others.last().map_or(own, |id| id).to_owned())
}

/// The history without the messages of a group that nobody wrote to the agent.
/// `gateway.run_resume_evidence:_without_chatter` of Hermes.
fn without_chatter(mut history: Vec<Value>) -> Vec<Value> {
    let has = |row: &Value, key| field(row, key).is_some_and(is_true);
    history.retain(|row| !(is(row, "user") && has(row, "observed") && has(row, "content")));
    history
}

/// The messages after the last one of a person. `gateway.run_resume_evidence:_last_turn` of Hermes.
fn last_turn(history: &[Value]) -> &[Value] {
    let last = history.iter().rposition(|row| is(row, "user"));
    &history[last.map_or(0, |last| last + 1)..]
}

fn calls(message: &Value) -> &[Value] {
    let calls = field(message, "tool_calls").and_then(Value::as_array);
    calls.map_or(&[], Vec::as_slice)
}

/// The ids of the calls that started, as the database has them.
/// `gateway.run_resume_evidence:_dispatched_call_uids` of Hermes.
async fn started_calls(store: &Live<'_>, session: &Value, history: &[Value]) -> Done<Vec<String>> {
    let mut started = HashSet::new();
    for message in last_turn(history) {
        let has_calls = is(message, "assistant") && !calls(message).is_empty();
        let Some(id) = id_of(message).filter(|_| has_calls) else {
            continue;
        };
        let counts = store.call::<Value>("tool_attempt_counts", (session, id));
        if let Ok(counts) = except(counts.await)? {
            let counts = rows(&counts).into_iter();
            started.extend(
                counts
                    .filter(|(_, count)| is_true(count))
                    .map(|(id, _)| id.to_owned()),
            );
        } else {
            let session = str_of(session);
            tracing::warn!("Resume note for session {session} cannot read tool dispatch evidence");
        }
    }
    let mut started = Vec::from_iter(started);
    started.sort_unstable();
    Ok(started)
}

/// All ways to write the id of a call, such as `call|item`, `call` and `item`.
fn names_of(ids: [Option<&Value>; 3]) -> HashSet<String> {
    let mut names = HashSet::new();
    for id in ids.into_iter().flatten().filter_map(Value::as_str) {
        let parts = std::iter::once(id).chain(id.split('|')).map(strip);
        names.extend(parts.filter(|part| !part.is_empty()).map(str::to_owned));
    }
    names
}

fn names_of_call(call: &Value) -> HashSet<String> {
    names_of(["call_id", "id", "response_item_id"].map(|key| field(call, key)))
}

/// `coalesce_tool_call_id(call)`.
fn call_id(call: &Value) -> String {
    for id in ["call_id", "id"] {
        let id = field(call, id).and_then(Value::as_str).map_or("", strip);
        if !id.is_empty() {
            let first = strip(id.split('|').next().unwrap_or_default());
            return if first.is_empty() { id } else { first }.to_owned();
        }
    }
    String::new()
}

/// `gateway.run_resume_evidence:_call_line` of Hermes.
async fn line_of(any: &Live<'_>, call: &Value) -> Done<String> {
    let function = field(call, "function").unwrap_or(&Value::Null);
    let mut args = match field(function, "arguments") {
        Some(Value::String(args)) => args.clone(),
        args => {
            let how = json!({"ensure_ascii": false, "default": Object::name("builtins:str")});
            let write = any.other("json:dumps");
            write.call_named("", [args], how).await?
        }
    };
    let start = first_letters(&args, MAX_LETTERS);
    if start.len() < args.len() {
        args = format!("{start}…");
    }
    let named = |name: String, other: &str| if name.is_empty() { other.into() } else { name };
    let name = or_nothing(field(function, "name").unwrap_or(&Value::Null));
    let name = named(name, "(unnamed tool)");
    let id = named(call_id(call), "unknown");
    Ok(format!("- {name} {args} (call id {id})"))
}

/// The place of a call in a turn: the message, and the call in it.
type Place = (usize, usize);

/// The calls that the history shows with a result, after the same repair that the model gets.
/// `gateway.run_resume_evidence:_shown_calls` of Hermes.
async fn shown_calls(
    any: &Live<'_>,
    turn: &[Value],
    is_replay: bool,
) -> Done<Vec<(Place, HashSet<String>)>> {
    if turn.iter().all(|message| calls(message).is_empty()) {
        return Ok(Vec::new());
    }
    let mut turn = turn.to_vec();
    for (row, message) in turn.iter_mut().enumerate() {
        let calls = message.get_mut("tool_calls").and_then(Value::as_array_mut);
        for (index, call) in calls.into_iter().flatten().enumerate() {
            if let Some(call) = call.as_object_mut() {
                call.insert(PLACE.into(), json!([row, index]));
            }
        }
    }
    let mut turn = must(any.made_by("builtins:list", [turn]).await?)?;
    let repair = "session_rules.turns:repair_message_sequence";
    any.function::<Value>(repair, (Value::Null, &turn)).await?;
    if is_replay {
        let strip = "agent.replay_cleanup:strip_interrupted_tool_tails";
        turn = must(any.made_by(strip, [&turn]).await?)?;
    }
    let turn: Vec<Value> = turn.field("").await?;
    let mut shown = Vec::new();
    for (row, message) in turn.iter().enumerate() {
        if !is(message, "assistant") {
            continue;
        }
        let results = turn[row + 1..].iter().take_while(|next| is(next, "tool"));
        // A warning that stands in for a result says nothing about what happened.
        let results = results.filter(|next| !field(next, "_projected_orphan").is_some_and(is_true));
        let ids = |next: &Value| names_of([field(next, "tool_call_id"), None, None]);
        let mut results: Vec<_> = results.map(ids).collect();
        let place = |call: &Value| {
            let [row, index] = [0, 1].map(|part| {
                let place = field(call, PLACE)?.get(part)?.as_u64()?;
                usize::try_from(place).ok()
            });
            row.zip(index)
        };
        let mut calls: Vec<_> = calls(message)
            .iter()
            .filter_map(|call| Some((place(call)?, names_of_call(call))))
            .collect();
        // A result belongs to the last message that has a call with its id.
        calls.sort_by_key(|((row, _), _)| std::cmp::Reverse(*row));
        for (place, names) in calls {
            if let Some(hit) = results.iter().position(|ids| !ids.is_disjoint(&names)) {
                results.remove(hit);
                shown.push((place, names));
            }
        }
    }
    Ok(shown)
}
