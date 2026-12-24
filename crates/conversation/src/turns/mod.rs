//! `session_rules.turns` and the small modules beside it: who said what in a chat, which rows Hermes wrote itself, and
//! the order that a provider wants.

pub(crate) mod content;
mod repair;
mod skills;
mod spans;
pub(crate) mod summary;
mod texts;
pub(crate) mod uids;

use std::collections::BTreeSet;

use ferrmes_commands::function;
use serde_json::{Map, Value, json};

use crate::{
    rules::{
        Answer, Call, Rule,
        live::Live,
        macros::plain,
        values::{Items, Set, Tuple},
    },
    step::{Step, new},
};
use content::{Message, field};

pub(super) const RULES: &[Rule] = &[
    // What a content has in it.
    plain!(
        "session_rules.turns:sanitize_context",
        &[],
        |call, text: String| { content::sanitize(&text) }
    ),
    function!("session_rules.turns:flatten_message_text", |call| {
        let (content, sep): (Value, String) = (call.get("content")?, call.get("sep")?);
        let content = with_fields(&Live::argument(&call, "content"), content).await;
        content.map(|content| content::flatten(&content, &sep))
    }),
    plain!(
        "session_rules.turns:is_content_blank",
        &[],
        |call, content: Value| { content::is_blank(&content) }
    ),
    plain!(
        "session_rules.turns:_multimodal_text_summary",
        &[],
        |call, value: Value| { content::summary_of_result(&value) }
    ),
    plain!(
        "session_rules.turns:_durable_content",
        &[],
        |call, content: Value| { content::durable(&content) }
    ),
    plain!(
        "session_rules.turns:comparison_content",
        &[],
        |call, message: Message| { content::comparable(&message) }
    ),
    plain!(
        "session_rules.turns:_is_ephemeral_scaffolding",
        &[],
        |call, msg: Value| { content::is_scaffolding(&msg) }
    ),
    function!("session_rules.turns:decode_content", |call| {
        let decoded = content::decoded(&call.get("content")?);
        async {
            match decoded {
                Some(Ok(content)) => return Ok(content),
                Some(Err(_)) => {
                    let logger = Live::name(&call, "session_rules.turns:logger");
                    let text =
                        "Failed to decode JSON-encoded message content; returning raw string";
                    logger.call::<()>("warning", [text]).await?;
                }
                None => {}
            }
            Ok(json!(Live::argument(&call, "content")))
        }
        .await
    }),
    Rule::plain("session_rules.turns:drop_stale_api_content", &[], |call| {
        changed(&call, "msg", content::drop_stale)
    }),
    Rule::plain(
        "session_rules.turns:carry_summary_into_replay_sidecars",
        &[],
        |call| {
            let (before, after): (String, String) = (call.get("prefix")?, call.get("suffix")?);
            changed(&call, "msg", |message| {
                content::carry_summary(message, &before, &after)
            })
        },
    ),
    // The numbers of messages and calls.
    plain!("session_rules.turns:mint_uid", &[], || uids::new_uid()),
    plain!("session_rules.turns:uid_list", &[], |call, value: Value| {
        uids::uids_of(&value)
    }),
    plain!(
        "session_rules.turns:message_uid_or_none",
        &[],
        |call, msg: Message| { uids::uid_of(&msg) }
    ),
    Rule::plain("session_rules.turns:stamp_message_uid", &[], |call| {
        let mut message: Message = call.get("msg")?;
        if let Some(uid) = uids::uid_of(&message) {
            return Answer::of(&uid);
        }
        let uid = uids::new_uid();
        message.insert(uids::UID.to_owned(), uid.clone().into());
        Some(Answer::of(&uid)?.changes("msg", message))
    }),
    Rule::plain("session_rules.turns:record_absorbed_message", &[], |call| {
        let (dropped, leads): (Message, bool) = (call.get("dropped")?, call.get("dropped_leads")?);
        changed(&call, "survivor", |message| {
            uids::absorb(message, &dropped, leads)
        })
    }),
    plain!(
        "session_rules.turns:turn_row_index",
        &[],
        |call, messages: Value, turn_uid: Value| {
            let place = turn_uid
                .as_str()
                .and_then(|uid| uids::row_with(messages.as_array()?, uid));
            place.map_or(json!(-1), |place| json!(place))
        }
    ),
    plain!(
        "session_rules.turns:ordered_tool_call_uids",
        &[],
        |call, calls: Items<Value>, uids: Value| { uids::in_order(&calls.0, &uids) }
    ),
    plain!(
        "session_rules.turns:tool_call_id_variants",
        &[],
        |call, tc: Value| { frozen(uids::call_forms(&tc)) }
    ),
    plain!(
        "session_rules.turns:tool_result_id_variants",
        &[],
        |call, tool_call_id: Value| { frozen(uids::result_forms(&tool_call_id)) }
    ),
    plain!(
        "session_rules.turns:coalesce_tool_call_id",
        &[],
        |call, tc: Value| { uids::call_id(&tc) }
    ),
    plain!(
        "session_rules.turns:merge_tool_call_uids",
        &[],
        |call, into: Map<String, Value>, extra: Map<String, Value>| { uids::merged(&into, &extra) }
    ),
    plain!(
        "session_rules.turns:per_occurrence_tool_call_uids",
        &[],
        |call, uids: Map<String, Value>, tool_calls: Vec<Value>| {
            uids::for_each_call(&uids, &tool_calls)
        }
    ),
    Rule::plain("session_rules.turns:index_tool_call_uids", &[], |call| {
        let (mut index, message): (Map<_, _>, Message) =
            (call.get("index")?, call.get("assistant")?);
        let forms = frozen(uids::note_calls(&mut index, &message));
        Some(Answer::of(&forms)?.changes("index", index))
    }),
    plain!(
        "session_rules.turns:resolve_tool_call_uid",
        &[],
        |call, index: Map<String, Value>, tool_call_id: Value| {
            uids::uid_of_call(&index, &tool_call_id)
        }
    ),
    plain!(
        "session_rules.tool_call_uids:tool_call_uid_map",
        &[],
        |call, value: Value, calls: Items<Value>| { uids::numbered(&value, &calls.0) }
    ),
    // Summaries, and who wrote a row.
    plain!(
        "session_rules.turns:steer_marker_text",
        &[],
        |call, text: Value| { text.as_str().and_then(summary::steer_text) }
    ),
    plain!(
        "session_rules.turns:steer_display_text",
        &[],
        |call, message: Message| {
            let text = content::flatten(field(&message, "content"), "\n");
            summary::steer_text(&text)
                .or_else(|| summary::steer_text(field(&message, "api_content").as_str()?))
        }
    ),
    plain!(
        "session_rules.turns:sidecar_steer_text",
        &[],
        |call, message: Message| {
            let text = content::flatten(field(&message, "content"), "\n");
            let is_steer = content::is(&message, "role", "user")
                && content::is(&message, "display_kind", "steer");
            let sent = field(&message, "api_content")
                .as_str()
                .filter(|_| is_steer && summary::steer_text(&text).is_none());
            sent.and_then(summary::steer_text)
        }
    ),
    plain!(
        "session_rules.turns:needs_discard_boundary",
        &[],
        |call, role: String, row_id: i64, transcript_mark: Option<i64>, has_tool_calls: bool| {
            let is_new = match transcript_mark {
                Some(mark) => row_id > mark,
                None => role != "tool",
            };
            is_new
                && (matches!(role.as_str(), "user" | "tool")
                    || role == "assistant" && has_tool_calls)
        }
    ),
    plain!(
        "session_rules.turns:withheld_prompt_text",
        &[],
        |call, message: Value| { message.as_object().and_then(summary::withheld) }
    ),
    plain!(
        "session_rules.turns:typed_prompt_content",
        &[],
        |call, content: Value, message: Value| {
            message.as_object().map_or_else(
                || content.clone(),
                |message| summary::typed_content(&content, message),
            )
        }
    ),
    plain!(
        "session_rules.turns:classify_summary_content",
        &[],
        |call, content: Value, paraphrased: bool| {
            summary::kind_of(&content, paraphrased).map(summary::Kind::word)
        }
    ),
    plain!(
        "session_rules.turns:_is_synthetic_compression_user_turn",
        &[],
        |call, message: Value| { message.as_object().is_some_and(summary::is_synthetic) }
    ),
    plain!(
        "session_rules.turns:_is_context_summary_message",
        &[],
        |call, message: Value| { message.as_object().is_some_and(summary::is_summary) }
    ),
    plain!(
        "session_rules.turns:is_compaction_summary_message",
        &[],
        |call, message: Value| { message.as_object().is_some_and(summary::is_summary) }
    ),
    plain!(
        "session_rules.turns:_is_real_user_turn",
        &[],
        |call, message: Message| { summary::is_real(&message) }
    ),
    plain!(
        "session_rules.turns:split_user_originated_turn",
        &[],
        |call, message: Value| {
            Tuple {
                items: message.as_object().map_or((None, None), summary::split),
            }
        }
    ),
    plain!(
        "session_rules.turns:user_originated_turn_view",
        &[],
        |call, message: Value| { summary::own_view(&message) }
    ),
    Rule::plain(
        "session_rules.turns:history_before_user_originated_turn",
        &[],
        |call| {
            let (messages, index): (Vec<Value>, i64) = (call.get("messages")?, call.get("index")?);
            let split = summary::before(&messages, index).map(|items| json!(Tuple { items }));
            Some(Answer::result(split))
        },
    ),
    Rule::plain("session_rules.turns:retryable_user_text", &[], |call| {
        Some(Answer::result(summary::text_to_retry(
            &call.get("content")?,
        )))
    }),
    plain!(
        "session_rules.turns:carrier_restates_inflight_request",
        &[],
        |call, message: Value| { message.as_object().is_some_and(summary::repeats_request) }
    ),
    plain!(
        "session_rules.turns:restates_inflight_request",
        &[],
        |call, message: Value| { message.as_object().is_some_and(summary::is_restated) }
    ),
    plain!(
        "session_rules.turns:shown_without_replay_frame",
        &[],
        |call, message: Value, shown: Message| {
            match message.as_object() {
                Some(message) => summary::shown(message, shown),
                None => shown,
            }
        }
    ),
    plain!(
        "session_rules.turns:is_compression_continuation_marker",
        &[],
        |call, message: Value| { message.as_object().is_some_and(summary::is_continuation) }
    ),
    plain!(
        "session_rules.turns:project_compaction_message_for_display",
        &[],
        |call, message: Message| { summary::for_display(&message) }
    ),
    plain!("session_rules.turns:user_indices", &[], |call,
                                                     messages: Vec<
        Value,
    >| {
        let rows = messages.iter().enumerate();
        let own = rows.filter(|(_, message)| summary::own_view(message).is_some());
        own.map(|(index, _)| index).collect::<Vec<_>>()
    }),
    plain!(
        "session_rules.turns:is_interrupted_fragment",
        &[],
        |call, row: Message| {
            let about = field(&row, "display_metadata");
            let read = about
                .as_str()
                .and_then(|text| crate::python::parse(text).ok());
            let about = read.as_ref().unwrap_or(about);
            content::is(&row, "finish_reason", "interrupted") || about["interrupted"] == true
        }
    ),
    // The order of the rows.
    function!("session_rules.turns:repair_message_sequence", |call| {
        let rows: Vec<Value> = call.get("messages")?;
        let is_live = Live::optional(&call, "agent").is_some();
        repaired(&call, rows, is_live).await
    }),
    function!("session_rules.recovery:project_partial_batches", |call| {
        one_step(&call, call.get("messages")?, repair::add_missing_results).await
    }),
    function!(
        "session_rules.tool_result_order:drop_stray_tool_results",
        |call| { one_step(&call, call.get("messages")?, repair::drop_strays).await }
    ),
    function!(
        "session_rules.tool_result_order:prune_unanswered_tool_calls",
        |call| { one_step(&call, call.get("messages")?, repair::drop_open_calls).await }
    ),
    function!(
        "session_rules.tool_result_order:order_tool_results_by_call",
        |call| { one_step(&call, call.get("messages")?, repair::sort_results).await }
    ),
    plain!(
        "session_rules.recovery:tool_may_have_side_effect",
        &[],
        |call, tool_name: String| { !texts::NO_EFFECT_TOOLS.contains(&tool_name.as_str()) }
    ),
    plain!(
        "session_rules.recovery:immediate_results",
        &[],
        |call, messages: Vec<Value>, start: usize| {
            let (answered, count) = repair::results_after(&messages, start);
            Tuple {
                items: (thawed(answered), count),
            }
        }
    ),
    plain!(
        "session_rules.recovery:ordered_results",
        &[],
        |call, calls: Vec<Value>, results: Vec<Value>| { repair::in_call_order(&calls, results) }
    ),
    // The texts of the turns in one row.
    plain!(
        "session_rules.turn_spans:constituents",
        &[],
        |call, message: Message, content: String| { spans::parts_of(&message, &content) }
    ),
    plain!(
        "session_rules.turn_spans:splice_turn_constituent",
        &[],
        |call, message: Message, content: Value, replacement: Value, turn_uid: Value| {
            let texts = [&content, &replacement, &turn_uid].map(Value::as_str);
            let found = match texts {
                [Some(content), Some(text), Some(uid)] if !uid.is_empty() => {
                    spans::replace(&message, content, text, uid)
                }
                _ => None,
            };
            found.map(|items| Tuple { items })
        }
    ),
    Rule::plain(
        "session_rules.turn_spans:rewrite_user_content",
        &[],
        |call| {
            let content: Value = call.get("content")?;
            changed(&call, "message", |message| spans::rewrite(message, content))
        },
    ),
    // The texts of skills.
    function!(
        "session_rules.turns:extract_user_instruction_from_skill_message",
        |call| {
            let content: Value = call.get("content")?;
            let known = known_starts(&call, content.as_str().unwrap_or_default()).await;
            known.map(
                |known| match skills::instruction(content.as_str()?, &known) {
                    Ok(instruction) => instruction.map(Value::from),
                    Err(skills::IsPlain) => Some(json!(Live::argument(&call, "content"))),
                },
            )
        }
    ),
    function!("session_rules.turns:describe_skill_invocation", |call| {
        let (content, separator): (Value, String) = (call.get("content")?, call.get("separator")?);
        let content = content.as_str().unwrap_or_default();
        let known = known_starts(&call, content).await;
        known.map(|known| skills::describe(content, &separator, &known))
    }),
    function!("session_rules.turns:register_auto_load_scaffold", |call| {
        note_start(&call, call.get("scaffold")?).await
    }),
];

/// Keeps a text that this gateway puts before a message, so that it can find what the person typed.
async fn note_start(call: &Call, scaffold: String) -> Step<()> {
    if scaffold.is_empty() {
        return Ok(());
    }
    let near = Live::name(call, "session_rules.turns:_AUTO_LOAD_SCAFFOLDS");
    let limit = near.other("session_rules.turns:_AUTO_LOAD_SCAFFOLDS_MAX");
    let limit: usize = limit.field("").await?;
    let lock = near.other("session_rules.turns:_AUTO_LOAD_SCAFFOLDS_LOCK");
    let work = async {
        near.put("", &scaffold, Value::Null).await?;
        near.call::<()>("move_to_end", [&scaffold]).await?;
        while near.length().await? > limit {
            let oldest = near.call_named::<Value>("popitem", (), json!({"last": false}));
            oldest.await?;
        }
        Ok(())
    };
    lock.hold("", work).await
}

/// The function changes this argument and returns nothing.
fn changed(call: &Call, name: &str, change: impl FnOnce(&mut Message)) -> Option<Answer> {
    let mut message: Message = call.get(name)?;
    change(&mut message);
    Some(Answer::from(Value::Null).changes(name, message))
}

/// The place of a row in the list of the caller, while a repair moves the rows.
const PLACE: &str = "\0place";

fn with_places(rows: &[Value]) -> Vec<Value> {
    let mut rows = rows.to_vec();
    for (index, row) in rows.iter_mut().enumerate() {
        if let Value::Object(row) = row {
            row.insert(PLACE.to_owned(), index.into());
        }
    }
    rows
}

/// The rows after a repair, as the objects that the caller has. A row that changed is still the same object.
async fn settled(messages: &Live<'_>, old: &[Value], rows: Vec<Value>) -> Step<Vec<Value>> {
    let mut found = Vec::new();
    for mut row in rows {
        let place = row.as_object_mut().and_then(|row| row.shift_remove(PLACE));
        let place = place.and_then(|place| usize::try_from(place.as_u64()?).ok());
        let Some(place) = place else {
            found.push(row);
            continue;
        };
        if row != old[place]
            && let Some(object) = messages.item(place).await?
        {
            object.call::<()>("clear", ()).await?;
            object.call::<()>("update", [row]).await?;
        }
        found.push(new("operator:getitem", json!([messages, place]), json!({})));
    }
    Ok(found)
}

async fn repaired(call: &Call, old: Vec<Value>, is_live: bool) -> Step<usize> {
    let messages = Live::argument(call, "messages");
    let mut rows = with_places(&old);
    let repairs = repair::repair(&mut rows, is_live);
    let rows = settled(&messages, &old, rows).await?;
    if repairs > 0 {
        let whole = new("builtins:slice", (Value::Null, Value::Null), json!({}));
        messages.call::<()>("__setitem__", (whole, rows)).await?;
    }
    Ok(repairs)
}

/// One step of the repair alone: the rows, and how many repairs it made.
async fn one_step(
    call: &Call,
    old: Vec<Value>,
    step: impl Fn(&mut Vec<Value>) -> usize,
) -> Step<Tuple<(Vec<Value>, usize)>> {
    let mut rows = with_places(&old);
    let repairs = step(&mut rows);
    let rows = settled(&Live::argument(call, "messages"), &old, rows).await?;
    Ok(Tuple {
        items: (rows, repairs),
    })
}

fn frozen(items: BTreeSet<String>) -> Set<String> {
    Set {
        is_frozen: true,
        ..thawed(items)
    }
}

fn thawed(items: BTreeSet<String>) -> Set<String> {
    Set {
        items: items.into_iter().collect(),
        is_frozen: false,
    }
}

/// The texts that this gateway put before a message, but only when the text can start with one.
async fn known_starts(call: &Call, content: &str) -> Step<Vec<String>> {
    if !content.starts_with(texts::AUTO_LOAD_PREFIX) {
        return Ok(Vec::new());
    }
    let near = Live::name(call, "session_rules.turns:_AUTO_LOAD_SCAFFOLDS");
    let lock = near.other("session_rules.turns:_AUTO_LOAD_SCAFFOLDS_LOCK");
    lock.hold("", near.function("builtins:list", [&near])).await
}

/// Some providers give the parts of a content as objects. This reads the fields with a text of them.
async fn with_fields(all: &Live<'_>, mut content: Value) -> Step<Value> {
    for (index, part) in content.as_array_mut().into_iter().flatten().enumerate() {
        if part.get("$ref").is_none() {
            continue;
        }
        let Some(object) = all.item(index).await? else {
            continue;
        };
        let mut fields = Message::new();
        for name in ["type"].into_iter().chain(content::TEXT_FIELDS) {
            if let Some(value) = object.known_field(name).await? {
                fields.insert(name.to_owned(), value);
            }
        }
        *part = fields.into();
    }
    Ok(content)
}
