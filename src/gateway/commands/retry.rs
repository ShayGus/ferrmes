//! `/retry`: takes back the last message of the person and sends it again.

use serde_json::{Value, json};

use super::{
    command::{Place, text},
    discard::{authority, storage},
    loose::text as text_of,
    status::{UNREADABLE, unreadable},
    step::{Step, except, is_a},
    switch::home_of,
};
use crate::gateway::rules::{HermesError, Rule, live::Live, values::is_true};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._handle_retry_command",
        retry
    ),
    function!(ON_COMMIT, |call| {
        let gateway = Live::argument(&call, "self");
        let chat = Live::argument(&call, "session_entry");
        let source = Live::argument(&call, "source");
        committed(&gateway, &chat, &source).await
    }),
    function!(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._retry_readmission_reply",
        |call| {
            let place = Place::of_source(&call).await?;
            refusal(&place, call.get("resend_text")?).await
        }
    ),
    function!(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._record_model_friction",
        |call| {
            let gateway = Live::argument(&call, "self");
            let source = Live::argument(&call, "source");
            let what = (
                call.get("signal")?,
                call.get("session_id")?,
                call.get("turns")?,
            );
            count(&gateway, &source, what).await
        }
    ),
];

/// The function that the database calls when the change is saved.
const ON_COMMIT: &str = "gateway.slash_commands_session:GatewaySessionCommandsMixin._retry_in_admission.<locals>.committed";

const REFUSAL: &str = "persistence.core.errors:AuthorityRefusal";

/// How the text about an image begins.
const IMAGE: &str = "[The user sent an image";

/// The last message of the person, and the chat without it.
struct Last<'a> {
    text: String,
    /// The messages before it.
    before: Live<'a>,
    /// Whether its row also has the summary of older messages. The summary must stay.
    has_summary: bool,
}

async fn retry(place: &Place<'_>) -> Step<Value> {
    let (gateway, chat) = (&place.gateway, place.chat().await?);
    let owner = owner(gateway, &chat.id).await?;
    let read = async {
        // The numbers of the rows are read first. So a message that comes in between stops the change.
        let rows = match &owner {
            Some(owner) => {
                let rows = storage(owner).await?;
                let rows = rows.child("messages.active_message_ids").await?;
                place.off_loop((rows, &chat.id)).await?
            }
            None => Value::Null,
        };
        let messages = "async_session_store.load_transcript";
        Ok((rows, gateway.part_of(messages, [&chat.id]).await?))
    };
    let (rows, messages) = match except(read.await)? {
        Ok(found) => found,
        Err(error) => {
            if !is_a(gateway, &error, &[UNREADABLE]).await? {
                let id = text_of(&chat.id);
                tracing::debug!("/retry could not read the active rows of {id}");
            }
            return Ok(unreadable(gateway).await?.into());
        }
    };
    let last = match last_message(place, &messages).await? {
        Ok(last) => last,
        Err(answer) => return Ok(answer.into()),
    };
    // The same message can be refused now. Then the chat must stay as it is, so the question comes first.
    let refusal = "_retry_readmission_reply";
    let refusal: Value = place.ask(refusal, (&place.source, &last.text)).await?;
    if !refusal.is_null() {
        return Ok(refusal);
    }
    if let Some(owner) = owner {
        let answer = in_one_step(place, &chat.entry, &owner, rows, last).await?;
        return Ok(Some(answer).filter(is_true).unwrap_or_else(|| "".into()));
    }
    let mut again = last.text;
    let unchanged = || text(gateway, "gateway.retry.failed_unchanged", json!({}));
    if last.has_summary {
        let take_back = "async_session_store.rewind_session";
        let named = json!({"require_retryable_composite": true});
        let taken = gateway.make_named(take_back, (&chat.id, 1), named).await;
        let taken = match taken {
            Err(error) if is_a(gateway, &error, &["builtins:ValueError"]).await? => {
                return unsafe_answer(gateway, error).await.map(Value::from);
            }
            taken => taken?,
        };
        let Some(taken) = taken else {
            return Ok(unchanged().await?.into());
        };
        again = taken.call("__getitem__", ["target_text"]).await?;
    } else {
        let named = json!({"active_only": true, "reject_active_turn_lease": true});
        let write = "async_session_store.rewrite_transcript";
        let is_done: Value = gateway
            .call_named(write, (&chat.id, last.before), named)
            .await?;
        if !is_true(&is_done) {
            return Ok(unchanged().await?.into());
        }
    }
    chat.entry.set("last_prompt_tokens", 0).await?;
    count(gateway, &place.source, ("retry".into(), chat.id, 1.into())).await?;
    let again = message(place, &again).await?;
    gateway.call("_handle_message", [again]).await
}

/// The owner of the chats, when its database has both this chat and the list of the waiting messages. Then one step
/// changes both.
async fn owner<'a>(gateway: &Live<'a>, id: &Value) -> Step<Option<Live<'a>>> {
    let Some(authority) = authority(gateway).await? else {
        return Ok(None);
    };
    let find = "gateway.session_persistence:authority_persistence";
    let own = gateway.made_by(find, [&authority]).await?;
    let find = "session_store._persistence_for_session_id";
    let of_chat = gateway.make(find, [id]).await?;
    let (Some(own), Some(of_chat)) = (own, of_chat) else {
        return Ok(None);
    };
    let scopes = (own.child("scope").await?, of_chat.child("scope").await?);
    let is_same: Value = gateway.function("operator:eq", scopes).await?;
    Ok(is_true(&is_same).then_some(authority))
}

/// Finds the last message that a person wrote, or gives the answer when it cannot be sent again.
async fn last_message<'a>(
    place: &Place<'a>,
    messages: &Live<'a>,
) -> Step<Result<Last<'a>, String>> {
    let gateway = &place.gateway;
    let mut index = messages.length().await?;
    let row = loop {
        let Some(next) = index.checked_sub(1) else {
            let none = place.text("gateway.retry.no_previous", json!({}));
            return none.await.map(Err);
        };
        index = next;
        let row = messages.item(index).await?;
        let find = "session_rules.turns:user_originated_turn_view";
        if gateway.made_by(find, [&row]).await?.is_some() {
            break row;
        }
    };
    let read = async {
        let find = "session_rules.turns:history_before_user_originated_turn";
        let found = gateway.other(find).part_of("", (messages, index)).await?;
        let content: Value = match found.item(1).await? {
            Some(message) => message.call("get", ["content"]).await?,
            None => Value::Null,
        };
        let again = "session_rules.turns:retryable_user_text";
        let again: String = gateway.function(again, [content]).await?;
        let split = "session_rules.turns:split_user_originated_turn";
        let split = gateway.other(split).part_of("", [&row]).await?;
        let empty = || HermesError::new("builtins:TypeError", "there are no messages");
        Ok(Last {
            text: again,
            before: found.item(0).await?.ok_or_else(empty)?,
            has_summary: split.item(0).await?.is_some(),
        })
    };
    let last: Last<'_> = match read.await {
        Err(error) if is_a(gateway, &error, &["builtins:ValueError"]).await? => {
            return unsafe_answer(gateway, error).await.map(Err);
        }
        last => last?,
    };
    // The text about an image is not in the message itself. So the message would go out without the image.
    let sent: Value = match &row {
        Some(row) => row.call("get", ["api_content"]).await?,
        None => Value::Null,
    };
    if text_of(&sent).contains(IMAGE) && !last.text.contains(IMAGE) {
        let error = "retry does not support media content";
        return unsafe_answer(gateway, error).await.map(Err);
    }
    Ok(Ok(last))
}

async fn unsafe_answer(any: &Live<'_>, error: impl serde::Serialize) -> Step<String> {
    text(any, "gateway.retry.unsafe", json!({"error": error})).await
}

/// Why the gateway would refuse the message now, or `null`.
async fn refusal(place: &Place<'_>, again: Value) -> Step<Value> {
    let gateway = &place.gateway;
    let named = json!({
        "text": again, "source": place.source,
        "message_type": gateway.other("gateway.platforms.event:MessageType.TEXT"),
    });
    let event = gateway
        .other("gateway.platforms.event:MessageEvent")
        .make_named("", (), named)
        .await?;
    let args = (event, &place.source, false);
    let is_paused: Value = place.ask("_hm_estop_gate", args).await?;
    if !is_paused.is_null() {
        return Ok(is_paused);
    }
    let is_ending: Option<Value> = gateway.known_field("_external_drain_active").await?;
    if is_ending.as_ref().is_some_and(is_true) {
        let key = "gateway.busy.draining_maintenance";
        return Ok(place.text(key, json!({})).await?.into());
    }
    if let Some(authority) = authority(gateway).await? {
        let refusal = refusal_of(place, &authority).await?;
        if !refusal.is_null() {
            return Ok(refusal);
        }
    }
    let key = place.chat_key().await?;
    place.ask("_active_session_limit_message", [key]).await
}

/// Why the owner of the chats would refuse the message now, or `null`.
async fn refusal_of(place: &Place<'_>, authority: &Live<'_>) -> Step<Value> {
    let is_open = authority.call::<Value>("_require_admission_open", ()).await;
    match is_open {
        Err(error) if is_a(authority, &error, &[REFUSAL]).await? => {
            return ending(place).await;
        }
        is_open => is_open?,
    };
    let key = place.chat_key().await?;
    let find = "session_store.lookup_by_session_key";
    let Some(chat) = place.gateway.make(find, [key]).await? else {
        return Ok(Value::Null);
    };
    let id: Value = chat.field("session_id").await?;
    let id: Value = authority.call("logical_owner", [id]).await?;
    let store = storage(authority).await?;
    let waiting: Vec<Value> = store
        .call_named("admissions.list", (), json!({"session_id": id}))
        .await?;
    let is_waiting = |row: &&Value| {
        let status = &row["f"]["status"];
        status.get("v").unwrap_or(status) == "queued"
    };
    let count = waiting.iter().filter(is_waiting).count();
    let most = "persistence.authority.vocabulary:ADMISSION_QUEUE_MAX";
    if count >= authority.other(most).field("").await? {
        let full = "gateway.session_ingress:QUEUE_FULL_REPLY";
        return authority.other(full).field("").await;
    }
    Ok(Value::Null)
}

/// The answer when the gateway ends or starts again.
async fn ending(place: &Place<'_>) -> Step<Value> {
    let action: Value = place.ask("_status_action_gerund", ()).await?;
    let values = json!({"action": action});
    let answer = place.text("gateway.busy.drain_rejected", values);
    Ok(answer.await?.into())
}

/// Takes the message back and sends it again in one step of the database. When the message is refused, the chat stays
/// as it was. The same happens when somebody changed the chat since the rows were read.
async fn in_one_step(
    place: &Place<'_>,
    chat: &Live<'_>,
    owner: &Live<'_>,
    rows: Value,
    last: Last<'_>,
) -> Step<Value> {
    let (gateway, source) = (&place.gateway, &place.source);
    let store = storage(owner).await?;
    let id: Value = chat.field("session_id").await?;
    let mut again = last.text;
    let change = if last.has_summary {
        let plan = match plan(place, &store, &id).await? {
            Ok(plan) => plan,
            Err(answer) => return Ok(answer.into()),
        };
        let expected: Value = plan.field("expected_active_ids").await?;
        if expected != rows {
            let key = "gateway.retry.failed_unchanged";
            return Ok(place.text(key, json!({})).await?.into());
        }
        again = plan.field("live_text").await?;
        let args = (
            &id,
            plan.field::<Value>("target_row_id").await?,
            gateway.made_by("builtins:tuple", [expected]).await?,
            plan.child("expected_target_content").await?,
        );
        let change = "persistence.authority.admissions:CarrierRewind";
        gateway.made_by(change, args).await?
    } else {
        let copies = (gateway.other("builtins:dict"), last.before);
        let copies = gateway.made_by("builtins:map", copies).await?;
        let args = (
            &id,
            gateway.made_by("builtins:tuple", [copies]).await?,
            gateway.made_by("builtins:tuple", [rows]).await?,
        );
        let change = "persistence.authority.admissions:ActiveReplace";
        gateway.made_by(change, args).await?
    };
    let known = json!({"self": gateway, "session_entry": chat, "source": source});
    let named = json!({
        "store": store, "rewrite": change, "source": source,
        "on_commit": gateway.callback(ON_COMMIT, known, &[]).await?,
    });
    let change = gateway
        .other("gateway.session_retry_admission:RetryRewrite")
        .part_of_named("", (), named)
        .await?;
    let again = message(place, &again).await?;
    let bind = "gateway.session_retry_admission:bind";
    let bound = gateway.made_by(bind, [&change]).await?;
    let sent = gateway.call::<Value>("_handle_message", [again]).await;
    let answer = match sent {
        Err(error) => explain(place, &change, &id, error).await,
        sent => sent,
    };
    let unbind = "gateway.session_retry_admission:unbind";
    place.function::<Value>(unbind, [bound]).await?;
    answer
}

/// The answer for a refused message.
async fn explain(
    place: &Place<'_>,
    change: &Live<'_>,
    id: &Value,
    error: HermesError,
) -> Step<Value> {
    let changed = "persistence.authority.admissions:RetryRewriteRefused";
    if is_a(change, &error, &[changed]).await? {
        let (id, error) = (text_of(id), error.text());
        tracing::info!("/retry refused with the transcript unchanged for {id}: {error}");
        let key = "gateway.retry.failed_unchanged";
        return Ok(place.text(key, json!({})).await?.into());
    }
    if error.field("reason") == "runtime_draining"
        && is_a(change, &error, &[REFUSAL]).await?
        && !is_true(&change.field("applied").await?)
    {
        return ending(place).await;
    }
    Err(error)
}

/// How the last message goes and the summary in its row stays.
async fn plan<'a>(
    place: &Place<'a>,
    store: &Live<'a>,
    id: &Value,
) -> Step<Result<Live<'a>, String>> {
    let gateway = &place.gateway;
    let plan = store.child("messages.plan_user_turn_rewind").await?;
    let named = json!({"require_retryable": true, "require_composite": true});
    let plan = gateway
        .other("asyncio:to_thread")
        .part_of_named("", (plan, id, -1), named)
        .await;
    let error = match plan {
        Ok(plan) => return Ok(Ok(plan)),
        Err(error) => error,
    };
    let gone = "persistence.conversation.messages:RewindTargetUnavailable";
    let is_value = is_a(gateway, &error, &["builtins:ValueError"]).await?;
    if is_value && !is_a(gateway, &error, &[gone]).await? {
        return unsafe_answer(gateway, error).await.map(Err);
    }
    if !is_value {
        if !is_a(gateway, &error, &["builtins:RuntimeError"]).await? {
            return Err(error);
        }
        let id = text_of(id);
        tracing::debug!("/retry carrier plan refused for {id}");
    }
    let key = "gateway.retry.failed_unchanged";
    place.text(key, json!({})).await.map(Err)
}

/// The chat is shorter now.
async fn committed(gateway: &Live<'_>, chat: &Live<'_>, source: &Live<'_>) -> Step<Value> {
    let id: Value = chat.field("session_id").await?;
    gateway
        .call::<Value>("session_store._clear_dirty_transcript", [&id])
        .await?;
    chat.set("last_prompt_tokens", 0).await?;
    count(gateway, source, ("retry".into(), id, 1.into())).await
}

/// The message once more, with all that belongs to the message with the command.
async fn message<'a>(place: &Place<'a>, text: &str) -> Step<Live<'a>> {
    let (gateway, event) = (&place.gateway, place.event());
    let named = json!({
        "text": text, "source": place.source,
        "message_type": gateway.other("gateway.platforms.event:MessageType.TEXT"),
        "raw_message": event.child("raw_message").await?,
        "channel_prompt": event.child("channel_prompt").await?,
    });
    let again = gateway
        .other("gateway.platforms.event:MessageEvent")
        .part_of_named("", (), named)
        .await?;
    // The gateway serves many profiles, and the new message must count for the same one.
    let carry = "gateway.session_ingress_context:carry_callback";
    place.function::<Value>(carry, (event, &again)).await?;
    Ok(again)
}

/// Counts for the statistics that a person was not happy with an answer. `what` is the name of the sign, the chat and
/// the number of its messages.
pub(super) async fn count(
    gateway: &Live<'_>,
    source: &Live<'_>,
    (signal, id, turns): (Value, Value, Value),
) -> Step<Value> {
    let home = home_of(gateway, Some(source)).await;
    let home = except(home)?.unwrap_or_default();
    let named = json!({"session_id": id, "hermes_home": home, "turns": turns});
    gateway
        .other("hermes_cli.observability.shared_metrics_model:record_model_friction")
        .call_named("", [signal], named)
        .await
}
