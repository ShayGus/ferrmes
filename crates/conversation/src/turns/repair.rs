//! Repairs the order of the rows of a chat. A provider wants a person and the agent in turns, and each result of a tool
//! after its call.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde_json::{Map, Value, json};

use super::{
    content::{Message, decoded, drop_stale, field, has, is, is_encoded},
    spans::{SPANS, parts_of},
    summary::{IS_STORED, split},
    texts::{NO_EFFECT_TOOLS, UNKNOWN_EFFECT},
    uids::{ABSORBED, CALL_UIDS, absorb, call_forms, call_id, for_each_call, merged, result_forms},
};
use crate::{loose::whole, python::strip, rules::values::is_true};

/// How many rows of the store are in one row of a person.
const MERGED_ROWS: &str = "_merged_durable_rows";
/// How many other rows of the store a row stands for, when the rows have no numbers.
const UNNAMED_ROWS: &str = "_unnamed_durable_rows";
/// What these rows had in them.
const RETIRED_ROWS: &str = "_retired_durable_rows";
const OWN_ROW: &str = "_own_row";
const ROW: &str = "_row_id";
const ABSORBED_ROWS: &str = "_absorbed_row_ids";
/// The text before the newest turn in a row with more than one turn.
pub(super) const MERGED_PREFIX: &str = "_merged_turn_prefix";

type Rows = Vec<Value>;

/// Repairs the rows and returns how many repairs it made. The content of a picture that is JSON gets its form back,
/// also when nothing else is wrong. `is_live` is for the chat of an agent that works now.
pub(crate) fn repair(messages: &mut Rows, is_live: bool) -> usize {
    for message in messages.iter_mut().filter_map(Value::as_object_mut) {
        if field(message, "content").as_str().is_some_and(is_encoded) {
            let content = field(message, "content");
            let content = decoded(content)
                .and_then(Result::ok)
                .unwrap_or_else(|| content.clone());
            message.insert("content".to_owned(), content);
        }
    }
    let steps = [
        add_missing_results,
        merge_agent,
        drop_strays,
        drop_open_calls,
        sort_results,
        merge_person,
    ];
    let mut rows = messages.clone();
    let mut repairs = 0;
    for step in steps {
        repairs += step(&mut rows);
    }
    if repairs > 0 {
        *messages = rows;
        if !is_live {
            for message in messages.iter_mut().filter_map(Value::as_object_mut) {
                message.shift_remove(SPANS);
            }
        }
    }
    repairs
}

fn calls_of(message: &Message) -> &[Value] {
    field(message, "tool_calls")
        .as_array()
        .map_or(&[], Vec::as_slice)
}

/// A turn of Codex that is not finished. It has its own state, so nothing may change it.
fn is_open_codex(message: &Message) -> bool {
    has(message, "codex_reasoning_items")
        || has(message, "codex_message_items")
        || is(message, "finish_reason", "incomplete")
}

/// A row of the agent with calls that a repair can change.
fn with_calls(message: &Value) -> Option<&Message> {
    let message = message.as_object()?;
    let is_good =
        is(message, "role", "assistant") && has(message, "tool_calls") && !is_open_codex(message);
    is_good.then_some(message)
}

/// All numbers of the results directly after a row, and how many results there are.
pub(super) fn results_after(messages: &[Value], start: usize) -> (BTreeSet<String>, usize) {
    let results = messages
        .iter()
        .skip(start)
        .take_while(|row| row["role"] == "tool");
    let (mut answered, mut count) = (BTreeSet::new(), 0);
    for result in results {
        answered.extend(result_forms(&result["tool_call_id"]));
        count += 1;
    }
    (answered, count)
}

/// A note for each call without a result that could have changed something.
pub(super) fn notes_for(calls: &[Value], answered: &BTreeSet<String>) -> Rows {
    let mut owners: HashMap<String, usize> = HashMap::new();
    for form in calls.iter().flat_map(call_forms) {
        *owners.entry(form).or_default() += 1;
    }
    let note = |call: &Value| {
        let (id, forms) = (call_id(call), call_forms(call));
        if id.is_empty()
            || !forms.is_disjoint(answered)
            || forms.iter().any(|form| owners[form] != 1)
        {
            return None;
        }
        let name = call["function"]["name"]
            .as_str()
            .filter(|name| !name.is_empty())?;
        (!NO_EFFECT_TOOLS.contains(&name)).then(|| {
            json!({
                "role": "tool", "tool_call_id": id, "content": UNKNOWN_EFFECT, "effect_disposition": "unknown",
                (IS_STORED): true, "_projected_orphan": true,
            })
        })
    };
    calls.iter().filter_map(note).collect()
}

/// The results in the order of their calls.
pub(super) fn in_call_order(calls: &[Value], mut results: Rows) -> Rows {
    let mut order = HashMap::new();
    for (place, call) in calls.iter().enumerate() {
        order.extend(call_forms(call).into_iter().map(|form| (form, place)));
    }
    results.sort_by_cached_key(|result| {
        let forms = result_forms(&result["tool_call_id"]);
        let places = forms.iter().filter_map(|form| order.get(form));
        places.min().copied().unwrap_or(calls.len())
    });
    results
}

/// Writes a note for a call whose result is not there, when the store has other results of the same row.
pub(super) fn add_missing_results(messages: &mut Rows) -> usize {
    let (mut found, mut repairs, mut next) = (Vec::new(), 0, 0);
    for index in 0..messages.len() {
        let Some(message) = with_calls(&messages[index]).filter(|message| has(message, IS_STORED))
        else {
            continue;
        };
        let calls = calls_of(message);
        let (answered, count) = results_after(messages, index + 1);
        let is_answered = |call: &Value| !call_forms(call).is_disjoint(&answered);
        if answered.is_empty() || calls.iter().all(is_answered) {
            continue;
        }
        let end = index + 1 + count;
        let results = &messages[index + 1..end];
        let known: BTreeSet<_> = calls.iter().flat_map(call_forms).collect();
        // A result that is not from this row says nothing about it.
        let is_stored = |row: &Value| {
            is_true(&row[IS_STORED]) && !result_forms(&row["tool_call_id"]).is_disjoint(&known)
        };
        if !results.iter().any(is_stored) {
            continue;
        }
        let notes = notes_for(calls, &answered);
        if !notes.is_empty() {
            repairs += notes.len();
            found.extend_from_slice(&messages[next..=index]);
            found.extend(in_call_order(calls, [results, &notes].concat()));
            next = end;
        }
    }
    if repairs > 0 {
        found.extend(messages.drain(next..));
        *messages = found;
    }
    repairs
}

/// The number of a row of the store.
fn row_number(value: &Value) -> Option<i64> {
    value.as_i64().filter(|number| *number > 0)
}

/// What names a row that has no number.
fn retired(message: &Message) -> Message {
    let mut row = Message::new();
    for name in ["role", "content"] {
        row.insert(name.to_owned(), field(message, name).clone());
    }
    if has(message, "tool_call_id") {
        row.insert(
            "tool_call_id".to_owned(),
            field(message, "tool_call_id").clone(),
        );
    }
    let calls = calls_of(message).iter().filter(|call| call.is_object());
    let ids: Vec<_> = calls.map(|call| call["id"].clone()).collect();
    if !ids.is_empty() {
        row.insert("tool_call_ids".to_owned(), ids.into());
    }
    row
}

fn has_own_row(message: &Message) -> bool {
    let rows = field(message, RETIRED_ROWS).as_array();
    rows.into_iter().flatten().any(|row| is_true(&row[OWN_ROW]))
}

fn list_of<'a>(message: &'a mut Message, name: &str) -> Option<&'a mut Rows> {
    message
        .entry(name)
        .or_insert_with(|| json!([]))
        .as_array_mut()
}

/// Counts a row that goes away, because it has no number that another one could keep.
fn count_unnamed(kept: &mut Message, dropped: &Message) {
    let is_loaded = |message: &Message| has(message, IS_STORED) || has(message, UNNAMED_ROWS);
    if !is_loaded(kept)
        || !is_loaded(dropped)
        || field(dropped, ROW).is_i64()
        || field(dropped, ROW).is_boolean()
    {
        return;
    }
    let count = whole(field(kept, UNNAMED_ROWS)) + 1;
    kept.insert(UNNAMED_ROWS.to_owned(), count.into());
    if !has_own_row(dropped)
        && let Some(rows) = list_of(kept, RETIRED_ROWS)
    {
        rows.push(retired(dropped).into());
    }
}

/// Keeps what a row had before its text changes.
fn note_own_row(message: &mut Message) {
    let has_number = field(message, ROW).is_i64() || field(message, ROW).is_boolean();
    if !has(message, IS_STORED) || has_number || has_own_row(message) {
        return;
    }
    let mut row = retired(message);
    row.insert(OWN_ROW.to_owned(), true.into());
    if let Some(rows) = list_of(message, RETIRED_ROWS) {
        rows.push(row.into());
    }
}

/// Gives the numbers of a row that goes away to the row that stays. `has_text` says that its text stays too.
fn note_absorbed(kept: &mut Message, dropped: &Message, has_text: bool) {
    let own = field(kept, ROW).clone();
    let mut ids: Vec<i64> = Vec::new();
    if let Some(id) = row_number(field(dropped, ROW)).filter(|id| own != *id) {
        ids.push(id);
    }
    for id in field(dropped, ABSORBED_ROWS)
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(row_number)
    {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    if !ids.is_empty()
        && let Some(known) = list_of(kept, ABSORBED_ROWS)
    {
        for id in ids {
            if !known.iter().any(|known| *known == id) {
                known.push(id.into());
            }
        }
    }
    if has(dropped, UNNAMED_ROWS) {
        let count = whole(field(kept, UNNAMED_ROWS)) + whole(field(dropped, UNNAMED_ROWS));
        kept.insert(UNNAMED_ROWS.to_owned(), count.into());
    }
    if has(dropped, RETIRED_ROWS)
        && let Some(rows) = list_of(kept, RETIRED_ROWS)
    {
        for row in field(dropped, RETIRED_ROWS)
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_object)
        {
            let mut row = row.clone();
            row.shift_remove(OWN_ROW);
            rows.push(row.into());
        }
    }
    if has_text {
        absorb(kept, dropped, false);
    }
}

/// The rows that stay, and those that went away before the first of them.
#[derive(Default)]
struct Kept {
    rows: Rows,
    before: Vec<Message>,
    repairs: usize,
}

impl Kept {
    /// The row before a row that goes away stands for it.
    fn drop(&mut self, dropped: Message) {
        self.repairs += 1;
        match self.rows.last_mut() {
            Some(Value::Object(kept)) => {
                count_unnamed(kept, &dropped);
                note_absorbed(kept, &dropped, false);
            }
            Some(_) => {}
            None => self.before.push(dropped),
        }
    }

    fn end(mut self, messages: &mut Rows) -> usize {
        if let Some(Value::Object(kept)) = self.rows.first_mut() {
            for dropped in &self.before {
                count_unnamed(kept, dropped);
                note_absorbed(kept, dropped, false);
            }
        }
        *messages = self.rows;
        self.repairs
    }
}

/// Puts a row of the agent into the one before it. Returns whether its text is there too.
fn add_agent(kept: &mut Message, message: &Message) -> bool {
    let (own, new) = (calls_of(kept).to_vec(), calls_of(message));
    let mut has_change = false;
    if !new.is_empty() {
        if let Value::Object(uids) = field(message, CALL_UIDS)
            && !uids.is_empty()
        {
            let empty = Map::new();
            let known = field(kept, CALL_UIDS).as_object().unwrap_or(&empty);
            let all = merged(&for_each_call(known, &own), &for_each_call(uids, new));
            kept.insert(CALL_UIDS.to_owned(), all.into());
        }
        kept.insert("tool_calls".to_owned(), [&own, new].concat().into());
        has_change = true;
    } else if own.is_empty() {
        // Some providers refuse an empty list.
        has_change = kept.shift_remove("tool_calls").is_some();
    }
    let (old, new) = (field(kept, "content"), field(message, "content"));
    let mut has_text = !is_true(new);
    let mut has_new_content = false;
    if let (Value::String(old), Value::String(new)) = (old, new) {
        has_text = true;
        let parts = [strip(old), strip(new)]
            .into_iter()
            .filter(|part| !part.is_empty());
        let joined = parts.collect::<Vec<_>>().join("\n");
        has_new_content = joined != *old;
        kept.insert("content".to_owned(), joined.into());
    } else if !is_true(old) && !new.is_null() {
        has_text = true;
        has_new_content = new != old;
        kept.insert("content".to_owned(), new.clone());
    }
    let has_thoughts = !has(kept, "reasoning_content") && has(message, "reasoning_content");
    if has_thoughts {
        let thoughts = field(message, "reasoning_content").clone();
        kept.insert("reasoning_content".to_owned(), thoughts);
    }
    if has_new_content {
        drop_stale(kept);
    }
    // The row is no longer the same as in the store.
    if has_new_content || has_change || has_thoughts {
        kept.shift_remove(IS_STORED);
    }
    has_text
}

/// Makes one row from rows of the agent that follow each other.
pub(super) fn merge_agent(messages: &mut Rows) -> usize {
    let mut found: Rows = Vec::new();
    let mut repairs = 0;
    let is_plain = |message: &Message| is(message, "role", "assistant") && !is_open_codex(message);
    for mut message in std::mem::take(messages) {
        let (Some(Value::Object(kept)), Value::Object(next)) = (found.last_mut(), &mut message)
        else {
            found.push(message);
            continue;
        };
        if !is_plain(kept) || !is_plain(next) {
            found.push(message);
            continue;
        }
        repairs += 1;
        // An answer that Hermes only checked goes away as a whole.
        if is(kept, "finish_reason", "verification_required")
            || is(kept, "finish_reason", "verify_hook_continue")
        {
            count_unnamed(next, kept);
            note_absorbed(next, kept, false);
            *kept = std::mem::take(next);
        } else {
            count_unnamed(kept, next);
            note_own_row(kept);
            let has_text = add_agent(kept, next);
            note_absorbed(kept, next, has_text);
        }
    }
    *messages = found;
    repairs
}

/// Drops a result without a call before it. All forms of the number of a call count as one.
pub(super) fn drop_strays(messages: &mut Rows) -> usize {
    let mut kept = Kept::default();
    let mut open: HashMap<String, usize> = HashMap::new();
    let mut answered = HashSet::new();
    let mut next = 0;
    for message in std::mem::take(messages) {
        let Value::Object(message) = message else {
            kept.rows.push(message);
            continue;
        };
        if is(&message, "role", "assistant") || is(&message, "role", "user") {
            open.clear();
            answered.clear();
            let calls = if is(&message, "role", "assistant") {
                calls_of(&message)
            } else {
                &[]
            };
            for forms in calls
                .iter()
                .map(call_forms)
                .filter(|forms| !forms.is_empty())
            {
                for form in forms {
                    open.entry(form).or_insert(next);
                }
                next += 1;
            }
        } else if is(&message, "role", "tool") {
            let forms = result_forms(field(&message, "tool_call_id"));
            let calls = forms.iter().filter_map(|form| open.get(form).copied());
            let call = calls.filter(|call| !answered.contains(call)).min();
            if !forms.is_empty() && call.is_none() {
                kept.drop(message);
                continue;
            }
            answered.extend(call);
        }
        kept.rows.push(message.into());
    }
    kept.end(messages)
}

fn has_content(content: &Value) -> bool {
    match content {
        Value::Null => false,
        Value::String(text) => !strip(text).is_empty(),
        Value::Array(parts) => parts.iter().any(|part| match part {
            Value::Object(_) if part["type"] == "text" => part["text"]
                .as_str()
                .is_some_and(|text| !strip(text).is_empty()),
            Value::Object(_) => true,
            other => is_true(other),
        }),
        _ => true,
    }
}

/// Whether a provider would take the row without its calls.
fn has_payload(message: &Message) -> bool {
    let thoughts = field(message, "reasoning_content").as_str();
    let names = [
        "reasoning",
        "reasoning_details",
        "codex_message_items",
        "codex_reasoning_items",
    ];
    has_content(field(message, "content"))
        || thoughts.is_some_and(|text| !strip(text).is_empty())
        || names.iter().any(|name| has(message, name))
}

/// Drops the calls that have no result directly after their row.
pub(super) fn drop_open_calls(messages: &mut Rows) -> usize {
    let mut kept = Kept::default();
    for index in 0..messages.len() {
        let calls = with_calls(&messages[index]).map(|message| {
            let (answered, _) = results_after(messages, index + 1);
            let calls = calls_of(message);
            let good = calls
                .iter()
                .filter(|call| !call_forms(call).is_disjoint(&answered));
            (good.cloned().collect::<Vec<_>>(), calls.len())
        });
        let (Some((calls, count)), Value::Object(message)) = (calls, &messages[index]) else {
            kept.rows.push(messages[index].clone());
            continue;
        };
        let mut message = message.clone();
        if calls.len() != count {
            if calls.is_empty() {
                if !has_payload(&message) {
                    kept.drop(message);
                    continue;
                }
                message.shift_remove("tool_calls");
            } else {
                message.insert("tool_calls".to_owned(), calls.into());
            }
            message.shift_remove(IS_STORED);
            kept.repairs += 1;
        }
        kept.rows.push(message.into());
    }
    kept.end(messages)
}

/// The place of the call for each result. It is `None` when a result does not belong to exactly one call.
pub(super) fn places(message: &Message, results: &[Value]) -> Option<Vec<usize>> {
    let mut owners: HashMap<String, BTreeSet<usize>> = HashMap::new();
    for (place, call) in calls_of(message).iter().enumerate() {
        for form in call_forms(call) {
            owners.entry(form).or_default().insert(place);
        }
    }
    let mut places = Vec::new();
    for result in results {
        let forms = result_forms(&result["tool_call_id"]);
        let calls: BTreeSet<_> = forms
            .iter()
            .filter_map(|form| owners.get(form))
            .flatten()
            .collect();
        let place = *calls.first().filter(|_| calls.len() == 1)?;
        if places.contains(place) {
            return None;
        }
        places.push(*place);
    }
    Some(places)
}

/// Puts results in the order of their calls, as the model saw them. A fast tool is in the store before a slow one.
pub(super) fn sort_results(messages: &mut Rows) -> usize {
    let mut repairs = 0;
    let mut next = 0;
    while next < messages.len() {
        let index = next;
        next += 1;
        let Some(message) = messages[index].as_object() else {
            continue;
        };
        if !is(message, "role", "assistant") || !has(message, "tool_calls") {
            continue;
        }
        let (_, count) = results_after(messages, next);
        let results = next..next + count;
        next += count;
        let Some(places) = places(message, &messages[results.clone()]) else {
            continue;
        };
        if places.is_sorted() {
            continue;
        }
        let mut sorted: Vec<_> = places
            .into_iter()
            .zip(messages[results.clone()].iter().cloned())
            .collect();
        sorted.sort_by_key(|(place, _)| *place);
        messages.splice(results, sorted.into_iter().map(|(_, result)| result));
        repairs += 1;
    }
    repairs
}

/// The text of a row of a person that can go together with another one. JSON that nobody can read stays alone.
fn plain_text(message: &Message) -> Option<&str> {
    match message.get("content") {
        None => Some(""),
        Some(content) => content.as_str().filter(|text| !is_encoded(text)),
    }
}

fn can_merge(kept: &Message, next: &Message) -> bool {
    is(kept, "role", "user")
        && is(next, "role", "user")
        && split(kept).0.is_none()
        && !is(kept, "display_kind", "steer")
        && plain_text(kept).is_some()
        && plain_text(next).is_some()
        && has(kept, "observed") == has(next, "observed")
}

/// Makes one row from rows of a person that follow each other. No text goes away.
pub(super) fn merge_person(messages: &mut Rows) -> usize {
    let mut found: Rows = Vec::new();
    let mut repairs = 0;
    for message in std::mem::take(messages) {
        match (found.last_mut(), message) {
            (Some(Value::Object(kept)), Value::Object(next)) if can_merge(kept, &next) => {
                add_person(kept, &next);
                repairs += 1;
            }
            (_, message) => found.push(message),
        }
    }
    *messages = found;
    repairs
}

fn add_person(kept: &mut Message, next: &Message) {
    let old = plain_text(kept).unwrap_or_default().to_owned();
    let new = plain_text(next).unwrap_or_default();
    let all = if old.is_empty() || new.is_empty() {
        format!("{old}{new}")
    } else {
        format!("{old}\n\n{new}")
    };
    let mut spans = if old.is_empty() {
        Vec::new()
    } else {
        parts_of(kept, &old)
    };
    if !new.is_empty() {
        spans.extend(parts_of(next, new));
    }
    if spans
        .iter()
        .any(|(uid, _)| uid.as_ref().is_some_and(|uid| !uid.is_empty()))
    {
        kept.insert(SPANS.to_owned(), json!(spans));
    } else {
        kept.shift_remove(SPANS);
    }
    let had_copy = kept.contains_key("api_content");
    if (has(kept, IS_STORED) || has(kept, MERGED_ROWS)) && has(next, IS_STORED) {
        let count = whole(field(kept, MERGED_ROWS)).max(1) + 1;
        kept.insert(MERGED_ROWS.to_owned(), count.into());
    } else {
        kept.shift_remove(MERGED_ROWS);
    }
    let is_same = all == old;
    kept.insert("content".to_owned(), all.into());
    if !old.is_empty() {
        kept.insert(MERGED_PREFIX.to_owned(), old.into());
    }
    drop_stale(kept);
    // A row that is only for the screen must not hide the row of a person.
    if has(kept, "display_kind") && !has(next, "display_kind") {
        kept.shift_remove("display_kind");
        if let Some(id) = next.get(ROW).filter(|id| !id.is_null()) {
            let own = field(kept, ROW).clone();
            if own.is_i64()
                && let Some(ids) = list_of(kept, ABSORBED_ROWS)
                && !ids.contains(&own)
            {
                ids.push(own);
            }
            kept.insert(ROW.to_owned(), id.clone());
        }
        kept.shift_remove(IS_STORED);
    }
    if !is_same || had_copy {
        kept.shift_remove(IS_STORED);
    }
    note_absorbed(kept, next, true);
}

/// Whether other rows went into this one, so that nobody knows where its texts start.
pub(super) fn is_composite(message: &Message) -> bool {
    !super::uids::uids_of(field(message, ABSORBED)).is_empty()
        || message.contains_key(MERGED_PREFIX)
}
