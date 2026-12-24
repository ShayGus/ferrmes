//! What became of a message to a bot. The queue in the database knows it, and never the last lines of the chat.

use serde_json::{Value, json};

use super::{KEPT, TITLE, UNKNOWN, reason_of, retry::WATCH, shape::retry_name};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    automation::tools::{refusal, storage},
    busy::values,
    python::{str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner, plain},
        values::{Tuple, is_true, is_word},
    },
    turn::tools::{attributes, some, tell},
};

/// The result of an attempt, and from then on somebody who waits for its end when it has none yet.
pub(super) const FOLLOWED: &str = "gateway.session_bot:_result.<locals>.followed";
const RESULT: &str = "gateway.session_results:admission_result";
const NO_ANSWER: &str = "Bot Chat delivery failed";
const STOPPED_ERROR: &str = "its gateway stopped or restarted mid-turn, so the turn was interrupted and is not run \
                             again (some steps may already have run)";
const LAST_WORDS: &str = "[no final reply; their last message this turn:] ";
/// The sender says with this that it wants no answer.
const NO_REPLY: &str = "[no reply needed]";
const IS_SILENT: &str = "gateway.response_filters:is_intentional_silence_response";
/// `gateway.run` gives these reasons to a turn that ends with its gateway.
const STOPS: [&str; 2] = [
    "gateway.run:_INTERRUPT_REASON_GATEWAY_RESTART",
    "gateway.run:_INTERRUPT_REASON_GATEWAY_SHUTDOWN",
];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_bot:_admission_at",
        |call, session_id: Value, request_id: Value| async {
            admission_at(&Live::argument(call, "authority"), &session_id, &request_id).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:_retry_admission",
        |call, record: Dictionary| async {
            retry_of(&Live::argument(call, "authority"), &record).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:_pin_committed",
        |call, record: Dictionary, request_id: Value| async {
            let owner = Live::argument(call, "authority");
            is_committed(&owner, &record, &request_id).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:_admission_outcome",
        |call, admission_id: Value, fallback: Option<Dictionary>| async {
            let owner = Live::argument(call, "authority");
            let items = outcome(&owner, &admission_id, fallback.as_ref()).await?;
            Ok(Tuple { items })
        }
    )
    .keeps(KEPT),
    flow!("gateway.session_bot:_expired_outcome", |call,
                                                   record: Option<
        Dictionary,
    >| async {
        let record = record.unwrap_or_default();
        let items = expired(&Live::argument(call, "authority"), &record).await?;
        Ok(Tuple { items })
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:_result",
        |call, record: Dictionary| async {
            result(&Live::argument(call, "authority"), &record).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:_failure",
        |call, admission_id: Value| async {
            let items = failure(&Live::argument(call, "authority"), &admission_id).await?;
            Ok(Tuple { items })
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:_delivery_result",
        |call, record: Dictionary| async {
            delivery_result(&Live::argument(call, "authority"), &record).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:_retry_eligible",
        |call, record: Dictionary| async {
            may_retry(&Live::argument(call, "authority"), &record).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:peer_wait_admission",
        |call, record: Dictionary| async {
            let items = awaited(&Live::argument(call, "authority"), &record).await?;
            Ok(Tuple { items })
        }
    )
    .keeps(KEPT),
    inner!(FOLLOWED, |call, home: Value, record: Dictionary| async {
        let (owner, mut record) = (Live::argument(call, "authority"), record);
        record.update(result(&owner, &record).await?);
        if super::is_open(&record) {
            let admission = record.some("retry_admission_id").cloned();
            let admission = admission.unwrap_or_else(|| record.value("admission_id"));
            let args = (&owner, home, record.value("delivery_id"), admission);
            tell(&owner.other(WATCH), "", args).await?;
        }
        Ok(record)
    })
    .keeps(KEPT),
    flow!("gateway.session_bot_outcome:owner_stopped", |call| async {
        was_stopped(&Live::argument(call, "result")).await
    })
    .keeps(&["result"]),
    flow!(
        "gateway.session_bot_outcome:forgotten_reply",
        |call, admission_id: Value, record: Dictionary| async {
            forgotten(&Live::argument(call, "authority"), &admission_id, &record).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_bot_outcome:_last_words",
        |call, messages: Vec<Value>, sender: String| async {
            last_words(&Live::name(call, IS_SILENT), &messages, &sender).await
        }
    ),
    plain!(
        "gateway.session_bot_outcome:_reply_attempt",
        &[],
        |_call, call: Value, sender: String| reply_attempt(&call, &sender)
    ),
    flow!(
        "gateway.session_bot_state:bot_chat_state",
        |call, session_id: Value| async {
            state(&Live::argument(call, "authority"), &session_id).await
        }
    )
    .keeps(KEPT),
];

/// The row of the queue for one request to a chat.
pub(super) async fn admission_at(
    owner: &Live<'_>,
    chat: &Value,
    request: &Value,
) -> Done<Option<Value>> {
    let store = storage(owner).await?;
    let named = json!({"session_id": chat, "request_id": request});
    let rows = store.part_of_named("admissions.match", (), named).await?;
    match rows.item(0).await {
        Ok(Some(row)) => Ok(Some(row.field("admission_id").await?)),
        Ok(None) => Ok(None),
        Err(error) if error.is("builtins:IndexError") => Ok(None),
        Err(error) => Err(error),
    }
}

/// The one new attempt of a delivery. Its name comes from the delivery, so each reader finds the same one.
pub(super) async fn retry_of(owner: &Live<'_>, record: &Dictionary) -> Done<Option<Value>> {
    let request = retry_name(&str_of(&record.value("delivery_id")));
    admission_at(owner, &record.value("session_id"), &request.into()).await
}

/// Whether the queue may have taken the message of a pin. A chat that is gone took its rows with it.
pub(super) async fn is_committed(
    owner: &Live<'_>,
    record: &Dictionary,
    request: &Value,
) -> Done<bool> {
    let chat = record.value("session_id");
    if admission_at(owner, &chat, request).await?.is_some() {
        return Ok(true);
    }
    let store = storage(owner).await?;
    store.says("runtime.retired_session", [chat]).await
}

async fn row_of<'a>(store: &Live<'a>, id: &Value) -> Done<Option<Live<'a>>> {
    let named = json!({"admission_id": id});
    store.make_named("admissions.get", (), named).await
}

/// The saved result of a turn.
async fn saved_result<'a>(store: &Live<'a>, id: &Value) -> Done<Option<Live<'a>>> {
    let Some(saved) = store.made_by(RESULT, (store, id)).await? else {
        return Ok(None);
    };
    saved.part_of("__getitem__", ["result"]).await.map(Some)
}

/// The status and the reply of one attempt.
async fn outcome(
    owner: &Live<'_>,
    id: &Value,
    fallback: Option<&Dictionary>,
) -> Done<(String, Value)> {
    let store = storage(owner).await?;
    let Some(mut row) = row_of(&store, id).await? else {
        let none = Dictionary::default();
        return expired(owner, fallback.unwrap_or(&none)).await;
    };
    let saved = saved_result(&store, id).await?;
    if saved.is_some() && !is_word(&row.field("status").await?, "terminal") {
        // The turn ended between these two looks. The row and the result came together, so now the row is right.
        let find = || refusal("storage_unavailable");
        row = row_of(&store, id).await?.ok_or_else(find)?;
    }
    let [status, end] = attributes(&row, ["status", "outcome"]).await?;
    let status = match word_of(&status) {
        "queued" => "queued",
        "started" => "claimed",
        "unknown" => "ambiguous",
        // Nobody ran it, or it failed. Without a result, all others can have done a part of their work.
        "terminal" => match word_of(&end) {
            "cancelled" => "cancelled",
            "rejected" | "failed" => "failed",
            _ => "ambiguous",
        },
        other => return Err(HermesError::new("builtins:KeyError", other)),
    };
    let known = |key: &str| fallback.and_then(|record| record.named(key));
    let Some(saved) = saved else {
        let reply = known("reply").cloned().unwrap_or_else(|| "".into());
        let last = known("status").and_then(Value::as_str);
        let last = last.filter(|status| ["settled", "failed"].contains(status));
        return Ok((last.unwrap_or(status).to_owned(), reply));
    };
    let reply: Value = saved.call("get", ("final_response", "")).await?;
    let status = match word_of(&end) {
        "completed" => "settled",
        // Somebody stopped it, so nobody shall see an error. But a turn that ended with its gateway did fail.
        "interrupted" if !was_stopped(&saved).await? => "cancelled",
        _ => "failed",
    };
    if status != "settled" {
        return Ok((status.to_owned(), reply));
    }
    let reply = if owner.function(IS_SILENT, [&reply]).await? {
        "".into()
    } else {
        let strip = "gateway.response_filters:strip_trailing_silence_marker";
        owner.function(strip, [reply]).await?
    };
    Ok((status.to_owned(), reply))
}

/// The text of a value that can also be a member of an enumeration.
fn word_of(value: &Value) -> &str {
    value.get("v").unwrap_or(value).as_str().unwrap_or_default()
}

/// The outcome when the queue has no row for it any more.
async fn expired(owner: &Live<'_>, record: &Dictionary) -> Done<(String, Value)> {
    let reply = || record.named("reply").cloned().unwrap_or_else(|| "".into());
    let status = record.value("status");
    let status = status.as_str().unwrap_or_default();
    if ["settled", "failed", "cancelled", "ambiguous"].contains(&status) {
        return Ok((status.to_owned(), reply()));
    }
    let Some(chat) = record.some("session_id") else {
        return Err(refusal("storage_unavailable"));
    };
    let store = storage(owner).await?;
    if store.says("runtime.retired_session", [chat]).await? {
        return Ok(("ambiguous".to_owned(), reply()));
    }
    if store.make("sessions.get", [chat]).await?.is_none() {
        let id = str_of(&record.value("delivery_id"));
        let chat = str_of(chat);
        tracing::warn!(
            "Bot delivery {id}: session {chat} is gone with no deletion marker; settled as ambiguous"
        );
        return Ok(("ambiguous".to_owned(), reply()));
    }
    Err(refusal("storage_unavailable"))
}

/// The receipt as a sender sees it. After the one new attempt, its outcome is the one that counts.
pub(super) async fn result(owner: &Live<'_>, record: &Dictionary) -> Done<Dictionary> {
    let retry = retry_of(owner, record).await?;
    let first = record.value("admission_id");
    let current = retry.as_ref().unwrap_or(&first);
    let (mut status, mut reply) = match &retry {
        Some(retry) => outcome(owner, retry, None).await?,
        None => outcome(owner, &first, Some(record)).await?,
    };
    if retry.is_none() && status == "failed" && record.part("retry").value("refused") == "cancelled"
    {
        // Its sender took it back, and the new attempt never ran.
        "cancelled".clone_into(&mut status);
    }
    if status == "settled" && !is_true(&reply) {
        let words = forgotten(owner, current, record).await?;
        reply = words.unwrap_or_default().into();
    }
    let mut answer = Dictionary::default();
    if status == "failed" {
        let (error, reason) = match failure(owner, current).await {
            Err(error) if reason_of(owner, &error).await?.as_deref() == Some("not_found") => {
                // The chat is gone, and the receipt keeps what it knows.
                let error = record.some("error").cloned();
                let reason = record.some("reason").cloned();
                (
                    error.unwrap_or_else(|| NO_ANSWER.into()),
                    reason.unwrap_or_else(|| UNKNOWN.into()),
                )
            }
            found => found?,
        };
        answer.put("error", error);
        answer.put("reason", reason);
    }
    answer.put("status", status);
    for key in [
        "delivery_id",
        "profile_home",
        "session_id",
        "admission_id",
        "message",
    ] {
        answer.put(key, record.value(key));
    }
    answer.put("reply", reply);
    answer.put("retry_admission_id", retry.unwrap_or_default());
    answer.0.retain(|(_, value)| !value.is_null());
    Ok(answer)
}

/// The error of an attempt that failed, and its kind.
async fn failure(owner: &Live<'_>, id: &Value) -> Done<(Value, Value)> {
    let store = storage(owner).await?;
    let saved = saved_result(&store, id).await?;
    if let Some(saved) = &saved
        && was_stopped(saved).await?
    {
        // A new attempt could do the same steps two times.
        return Ok((STOPPED_ERROR.into(), UNKNOWN.into()));
    }
    let keys = ["error", "failure_reason", "final_response"];
    let [error, kind, reply]: [Value; 3] = match &saved {
        Some(saved) => values(saved, &keys).await?,
        None => Default::default(),
    };
    let text = some(&error).or_else(|| some(&reply));
    let text = text.cloned().unwrap_or_else(|| NO_ANSWER.into());
    let find = "bots.failure_reasons:turn_failure_text";
    let known: Value = owner.function(find, (error, kind)).await?;
    let known = some(&known).unwrap_or(&text);
    let classify = "bots.failure_reasons:classify_agent_error";
    let reason = owner.function(classify, [known]).await?;
    Ok((text, reason))
}

/// The same as [`result`], but a delivery that still gets its new attempt is not at its end.
pub(super) async fn delivery_result(owner: &Live<'_>, record: &Dictionary) -> Done<Dictionary> {
    let mut answer = result(owner, record).await?;
    if answer.value("status") == "failed" && may_retry(owner, record).await? {
        answer.put("status", "claimed");
    }
    Ok(answer)
}

/// Whether the delivery gets a new attempt: its turn failed because of the model provider, and it had only one.
pub(super) async fn may_retry(owner: &Live<'_>, record: &Dictionary) -> Done<bool> {
    let refused = record.part("retry").value("refused");
    if is_true(&refused) || retry_of(owner, record).await?.is_some() {
        return Ok(false);
    }
    let store = storage(owner).await?;
    let id = record.value("admission_id");
    let Some(row) = row_of(&store, &id).await? else {
        return Ok(false);
    };
    let [status, end] = attributes(&row, ["status", "outcome"]).await?;
    if !is_word(&status, "terminal") || !is_word(&end, "failed") {
        return Ok(false);
    }
    let Some(saved) = saved_result(&store, &id).await? else {
        return Ok(false);
    };
    let find = "bots.failure_reasons:result_retry_action";
    let action: Value = owner.function(find, [saved]).await?;
    Ok(!is_word(&action, "none"))
}

/// The attempt that somebody must wait for, and whether another one follows it.
async fn awaited(owner: &Live<'_>, record: &Dictionary) -> Done<(Option<Value>, bool)> {
    let is_open = |status: &str| ["queued", "claimed"].contains(&status);
    if let Some(retry) = retry_of(owner, record).await? {
        let (status, _) = outcome(owner, &retry, None).await?;
        return Ok((is_open(&status).then_some(retry), false));
    }
    let id = record.value("admission_id");
    let (status, _) = outcome(owner, &id, Some(record)).await?;
    if is_open(&status) {
        return Ok((Some(id), false));
    }
    if status == "failed" {
        let find = "bots.live_delivery:read_delivery_result";
        let args = (record.value("profile_home"), record.value("delivery_id"));
        let saved: Option<Dictionary> = owner.function(find, args).await?;
        let saved = saved.filter(|saved| !saved.0.is_empty());
        let mut now = record.clone();
        now.put("retry", saved.as_ref().unwrap_or(record).value("retry"));
        if may_retry(owner, &now).await? {
            return Ok((Some(id), true));
        }
    }
    Ok((None, false))
}

/// Whether the gateway of the bot stopped or restarted during the turn.
async fn was_stopped(result: &Live<'_>) -> Done<bool> {
    let why: Value = result.call("get", ["interrupt_message"]).await?;
    if why.is_null() {
        return Ok(false);
    }
    let reasons = STOPS.map(crate::gateway::rules::values::Object::name);
    let reasons: Vec<Value> = result.function("builtins:list", [reasons]).await?;
    Ok(reasons.contains(&why))
}

/// The last words of a bot that ended its turn without an answer to another bot.
async fn forgotten(owner: &Live<'_>, id: &Value, record: &Dictionary) -> Done<Option<String>> {
    let author = record.part("author");
    if !is_true(&author.value("is_bot")) {
        return Ok(None);
    }
    let message = record.value("message");
    if message.as_str().is_some_and(|text| text.contains(NO_REPLY)) {
        return Ok(None);
    }
    let store = storage(owner).await?;
    let Some(saved) = saved_result(&store, id).await? else {
        return Ok(None);
    };
    let messages: Value = saved.call("get", ["messages"]).await?;
    let messages = messages.as_array().map_or(&[][..], Vec::as_slice);
    let name = author.some("name").map_or_default(str_of);
    let silent = owner.other(IS_SILENT);
    let words = last_words(&silent, messages, &name.to_lowercase()).await?;
    Ok(words.map(|words| format!("{LAST_WORDS}{words}")))
}

async fn last_words(
    is_silent: &Live<'_>,
    messages: &[Value],
    sender: &str,
) -> Done<Option<String>> {
    let messages = messages.iter().rev().filter_map(Dictionary::of);
    for message in messages {
        if message.value("role") != "assistant" {
            continue;
        }
        let calls = message.value("tool_calls");
        let mut calls = calls.as_array().into_iter().flatten().rev();
        if let Some(text) = calls.find_map(|call| reply_attempt(call, sender)) {
            return Ok(Some(text));
        }
        let text = message.value("content");
        let text = strip(text.as_str().unwrap_or_default()).to_owned();
        if !text.is_empty() && !is_silent.says("", [message.value("content")]).await? {
            return Ok(Some(text));
        }
    }
    Ok(None)
}

/// The text that a bot tried to send back to its sender with the tool for messages.
fn reply_attempt(call: &Value, sender: &str) -> Option<String> {
    let function = Dictionary::of(call)?.part("function");
    if function.value("name") != "message_agent" {
        return None;
    }
    let args = function
        .some("arguments")
        .map_or("{}", |args| args.as_str().unwrap_or_default());
    let args = Dictionary::of(&serde_json::from_str(args).ok()?)?;
    let word = |key| args.some(key).map_or_default(str_of);
    let target = word("target");
    if strip(&target).trim_start_matches('@').to_lowercase() != sender {
        return None;
    }
    let text = word("message");
    let text = strip(&text);
    (!text.is_empty()).then(|| text.to_owned())
}

/// What the chat of a bot does now. A sender hears it together with its receipt.
async fn state(owner: &Live<'_>, chat: &Value) -> Done<String> {
    let [retires] = attributes(owner, ["retiring"]).await?;
    if is_true(&retires) || is_true(&owner.field("runner._draining").await?) {
        return Ok("paused".to_owned());
    }
    let Some(live) = owner.make("sessions.get", [chat]).await? else {
        return Ok("idle".to_owned());
    };
    let profile: Value = owner.field("profile_id").await?;
    let near = owner.other("gateway.session_contract:SessionRef");
    let near = near.part_of("", (profile, chat)).await?;
    let handle = owner.part_of("_handle", [near]).await?;
    let names = ["execution_state", "execution_generation"];
    let [state, generation] = attributes(&handle, names).await?;
    if !is_word(&state, "running") {
        return Ok("idle".to_owned());
    }
    let asked: Value = live.call("controls.snapshot", (chat, generation)).await?;
    let asked = crate::gateway::rules::values::members(&asked);
    let is_asked = |kind: &str| {
        let mut prompts = asked.into_iter().flatten().filter_map(Dictionary::of);
        prompts.any(|prompt| is_word(&prompt.value("kind"), kind))
    };
    let kinds = ["approval", "clarify"];
    let kind = kinds.into_iter().find(|kind| is_asked(kind));
    Ok(kind.map_or_else(|| "working".to_owned(), |kind| format!("waiting_{kind}")))
}

/// The conversation that has the title of the chat for bots.
pub(super) async fn titled<'a>(store: &Live<'a>) -> Done<Option<Live<'a>>> {
    store.make("sessions.get_by_title", [TITLE]).await
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::reply_attempt;

    #[test]
    fn a_bot_that_writes_back_with_the_tool_has_said_its_answer() {
        let call = |target: &str| {
            let args = json!({"target": target, "message": " It works. "});
            json!({"function": {"name": "message_agent", "arguments": args.to_string()}})
        };
        let said = |target| reply_attempt(&call(target), "anna");
        assert_eq!(said("@Anna ").as_deref(), Some("It works."));
        assert_eq!(said("bert"), None);
        let other = json!({"function": {"name": "read_file", "arguments": "{}"}});
        assert_eq!(reply_attempt(&other, "anna"), None);
        assert_eq!(reply_attempt(&json!(null), "anna"), None);
    }
}
