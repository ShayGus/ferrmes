//! `/discard`: drops the message that a restart cut, so that the messages behind it can run.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    command::{Place, Step, text},
    loose::is_true,
    origin::Source,
};
use crate::gateway::rules::{
    Answer, HermesError, Rule,
    live::Live,
    values::{Member, Record},
};

pub(super) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._handle_discard_command",
        &[],
        |call| {
            Box::pin(async move { Some(Answer::result(discard(&Place::of_event(&call)?).await)) })
        },
    ),
    Rule::flow(
        "gateway.slash_commands_session:discard_lost_turns",
        &[],
        |call| {
            Box::pin(async move {
                let id = call.get("session_id")?;
                Some(Answer::result(
                    drop_lost(&Live::argument(&call, "authority"), &id).await,
                ))
            })
        },
    ),
    Rule::flow(
        "gateway.slash_commands_session:paused_followers",
        &[],
        |call| {
            Box::pin(async move {
                let id = call.get("session_id")?;
                let gateway = Live::argument(&call, "runner");
                Some(Answer::result(waiting_messages(&gateway, &id).await))
            })
        },
    ),
    Rule::plain(
        "gateway.slash_commands_session:discard_command_for",
        &[],
        |call| Some(Source::argument(call, "source")?.discard_command().into()),
    ),
];

/// A message that waits, runs or ran.
#[derive(Deserialize)]
struct Admission {
    #[serde(rename = "admission_id")]
    id: Value,
    generation: Value,
    principal_id: String,
    status: Member<String>,
}

async fn discard(place: &Place<'_>) -> Step<String> {
    let nothing = || place.text("gateway.discard.nothing", json!({}));
    let may_write = place
        .ask("_authorize_source_prepared", json!([place.source]))
        .await?;
    if !is_true(&may_write) {
        return nothing().await;
    }
    let Some(authority) = authority(&place.gateway).await? else {
        return nothing().await;
    };
    let key = place.chat_key().await?;
    let id: Value = place
        .ask("session_store.peek_session_id", json!([key]))
        .await?;
    let id: Value = authority
        .call("logical_owner", json!([id]), json!({}))
        .await?;
    if !is_true(&id) {
        return nothing().await;
    }
    let is_live: bool = authority
        .call("sessions.__contains__", json!([id]), json!({}))
        .await?;
    if !is_live {
        // The app uses the chat, but nobody wrote in it since the restart. A new chat would leave the message where
        // it is.
        authority
            .call::<Value>("_publish_route", json!([place.source, id, key]), json!({}))
            .await?;
    }
    drop_lost(&authority, &id).await
}

/// Drops each message of the chat that a restart cut. It never runs again.
async fn drop_lost(authority: &Live<'_>, id: &Value) -> Step<String> {
    let store = authority
        .other("gateway.slash_commands_session:_authority_store")
        .make("", json!([authority]), json!({}))
        .await?;
    let mut dropped = 0;
    let messages = messages(store.as_ref(), id).await?;
    let chat = authority
        .other("gateway.session_contract:SessionRef")
        .make(
            "",
            json!([authority.field::<Value>("profile_id").await?, id]),
            json!({}),
        )
        .await?;
    for message in messages
        .iter()
        .filter(|message| message.status.value == "unknown")
    {
        let result: Step<Value> = authority
            .call(
                "resolve_unknown_as_owner",
                json!([chat, message.id, message.generation]),
                json!({}),
            )
            .await;
        match result {
            Ok(_) => dropped += 1,
            Err(error) if error.is("persistence.core.errors:AuthorityRefusal") => {
                authority
                    .other("gateway.slash_commands_session:logger")
                    .call::<Value>(
                        "warning",
                        json!([
                            "/discard of %s refused: %s",
                            message.id,
                            error.field("reason"),
                        ]),
                        json!({}),
                    )
                    .await?;
            }
            Err(error) => return Err(error),
        }
    }
    if dropped == 0 {
        text(authority, "gateway.discard.nothing", json!({})).await
    } else {
        text(authority, "gateway.discard.done", json!({"count": dropped})).await
    }
}

/// How many messages of the chat apps wait behind a message that a restart cut.
async fn waiting_messages(gateway: &Live<'_>, id: &Value) -> Step<usize> {
    let Some(authority) = authority(gateway).await?.filter(|_| is_true(id)) else {
        return Ok(0);
    };
    let store = authority
        .other("gateway.session_persistence:authority_persistence")
        .make("", json!([authority]), json!({}))
        .await?;
    let id: Value = authority
        .call("logical_owner", json!([id]), json!({}))
        .await?;
    let messages = messages(store.as_ref(), &id).await?;
    if !messages
        .iter()
        .any(|message| message.status.value == "unknown")
    {
        return Ok(0);
    }
    let waits = |message: &&Admission| {
        message.status.value == "queued" && message.principal_id.starts_with("messaging:")
    };
    Ok(messages.iter().filter(waits).count())
}

/// The part of the gateway that has the chats of the profile.
async fn authority<'a>(gateway: &Live<'a>) -> Step<Option<Live<'a>>> {
    gateway
        .other("gateway.session_authorities:active_authority")
        .make("", json!([gateway]), json!({}))
        .await
}

async fn messages(store: Option<&Live<'_>>, id: &Value) -> Step<Vec<Admission>> {
    let store = store
        .ok_or_else(|| HermesError::new("builtins:RuntimeError", "the gateway has no database"))?;
    let list = store.child("admissions.list").await?;
    let messages: Vec<Record<Admission>> = store
        .other("asyncio:to_thread")
        .call("", json!([list]), json!({"session_id": id}))
        .await?;
    Ok(messages.into_iter().map(|message| message.fields).collect())
}
