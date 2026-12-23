//! `/discard`: drops the message that a restart cut, so that the messages behind it can run.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    command::{Place, text},
    loose::text as text_of,
    origin::Source,
    step::Step,
};
use crate::gateway::rules::{
    HermesError, Rule,
    live::Live,
    values::{Member, Record, is_true},
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._handle_discard_command",
        discard
    ),
    function!(
        "gateway.slash_commands_session:discard_lost_turns",
        |call| {
            let id = call.get("session_id")?;
            drop_lost(&Live::argument(&call, "authority"), &id).await
        }
    )
    .in_step(),
    function!("gateway.slash_commands_session:paused_followers", |call| {
        let id = call.get("session_id")?;
        let gateway = Live::argument(&call, "runner");
        waiting_messages(&gateway, &id).await
    })
    .in_step(),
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
        .ask("_authorize_source_prepared", [&place.source])
        .await?;
    if !is_true(&may_write) {
        return nothing().await;
    }
    let Some(authority) = authority(&place.gateway).await? else {
        return nothing().await;
    };
    let key = place.chat_key().await?;
    let id: Value = place.ask("session_store.peek_session_id", [&key]).await?;
    let id: Value = authority.call("logical_owner", [&id]).await?;
    if !is_true(&id) {
        return nothing().await;
    }
    let is_live: bool = authority.call("sessions.__contains__", [&id]).await?;
    if !is_live {
        // The app uses the chat, but nobody wrote in it since the restart. A new chat would leave the message where
        // it is.
        authority
            .call::<Value>("_publish_route", (&place.source, &id, &key))
            .await?;
    }
    drop_lost(&authority, &id).await
}

/// Drops each message of the chat that a restart cut. It never runs again.
async fn drop_lost(authority: &Live<'_>, id: &Value) -> Step<String> {
    let store = storage(authority).await?;
    let mut dropped = 0;
    let messages = messages(Some(&store), id).await?;
    let chat = authority
        .other("gateway.session_contract:SessionRef")
        .make("", (authority.field::<Value>("profile_id").await?, &id))
        .await?;
    for message in messages
        .iter()
        .filter(|message| message.status.value == "unknown")
    {
        let result: Step<Value> = authority
            .call(
                "resolve_unknown_as_owner",
                (&chat, &message.id, &message.generation),
            )
            .await;
        match result {
            Ok(_) => dropped += 1,
            Err(error) if error.is("persistence.core.errors:AuthorityRefusal") => {
                authority
                    .other("gateway.slash_commands_session:logger")
                    .call::<Value>(
                        "warning",
                        (
                            "/discard of %s refused: %s",
                            &message.id,
                            error.field("reason"),
                        ),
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
        .make("", [&authority])
        .await?;
    let id: Value = authority.call("logical_owner", [&id]).await?;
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
/// The database of this owner of the chats.
pub(super) async fn storage<'a>(authority: &Live<'a>) -> Step<Live<'a>> {
    let find = "gateway.session_persistence:authority_persistence";
    if let Some(store) = authority.made_by(find, [authority]).await? {
        return Ok(store);
    }
    let profile = text_of(&authority.field("profile_id").await?);
    let error = format!("no storage handle for the {profile} session authority");
    Err(HermesError::new(
        "persistence.core.errors:StoreUnavailable",
        error,
    ))
}

/// The part of the gateway that owns the chats. Only one program at a time can be the owner.
pub(super) async fn authority<'a>(gateway: &Live<'a>) -> Step<Option<Live<'a>>> {
    gateway
        .other("gateway.session_authorities:active_authority")
        .make("", [&gateway])
        .await
}

async fn messages(store: Option<&Live<'_>>, id: &Value) -> Step<Vec<Admission>> {
    let store = store
        .ok_or_else(|| HermesError::new("builtins:RuntimeError", "the gateway has no database"))?;
    let list = store.child("admissions.list").await?;
    let messages: Vec<Record<Admission>> = store
        .other("asyncio:to_thread")
        .call_named("", [&list], json!({"session_id": id}))
        .await?;
    Ok(messages.into_iter().map(|message| message.fields).collect())
}
