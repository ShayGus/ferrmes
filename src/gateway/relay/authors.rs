//! Who may answer a question of the bot in Discord. The connector checks the writers of messages, but it gives a press
//! of a button to each gateway without a check. So a person counts only after a message of them came here.

use serde_json::{Value, json};

use crate::gateway::{
    commands::step::Step,
    python::{is_true, str_of},
    rules::{Rule, live::Live, macros::flow, values::is_word},
};

const KNOWN: &str = "gateway.relay.admitted_authors:_admitted";
/// These two commands answer a question, and the gateway checks the person again there.
const OPEN_COMMANDS: [&str; 2] = ["approve", "deny"];

macro_rules! authors {
    ($name:literal, |$any:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("gateway.relay.admitted_authors:", $name),
            |call $(, $param: $type)*| async move {
                let $any = &Live::name(call, KNOWN);
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    authors!("_relayed_discord", |any| async {
        match any.given_or_none("source") {
            Some(source) => is_from_discord(&source).await,
            None => Ok(false),
        }
    }),
    authors!("note_delivered", |any| async {
        let source = any.given("source");
        if !is_from_discord(&source).await? {
            return Ok(());
        }
        let person: Value = source.field("user_id").await?;
        if !is_true(&person) {
            return Ok(());
        }
        let person = str_of(&person);
        any.call::<Value>("__setitem__", (&person, Value::Null))
            .await?;
        any.call::<Value>("move_to_end", [person]).await?;
        let most: usize = any
            .other("gateway.relay.admitted_authors:_MAX")
            .field("")
            .await?;
        while any.length().await? > most {
            any.call_named::<Value>("popitem", (), json!({"last": false}))
                .await?;
        }
        Ok(())
    }),
    authors!("answer_admitted", |any| async {
        may_answer(any, &any.given("event")).await
    }),
    authors!("interaction_admitted", |any| async {
        let event = any.given("event");
        if may_answer(any, &event).await? {
            return Ok(true);
        }
        let person: Value = event.call("sender_id", ()).await?;
        if is_true(&person) {
            let person = str_of(&person);
            let admins: Vec<Value> = any
                .function("builtins:list", [any.given("admin_ids")])
                .await?;
            if admins.iter().any(|admin| str_of(admin) == person) {
                return Ok(true);
            }
        }
        let order: Option<String> = event.call("get_command", ()).await?;
        let Some(order) = order.filter(|order| !order.is_empty()) else {
            return Ok(false);
        };
        let find = any.other("hermes_cli.commands:resolve_command");
        let Some(order) = find.make("", [order]).await? else {
            return Ok(false);
        };
        let name: Value = order.field("name").await?;
        Ok(OPEN_COMMANDS.iter().any(|open| name == *open))
    }),
];

/// Whether the message came over the relay from Discord.
async fn is_from_discord(source: &Live<'_>) -> Step<bool> {
    let is_ours: Option<Value> = source.known_field("delivered_via_upstream_relay").await?;
    if is_ours != Some(json!(true)) {
        return Ok(false);
    }
    let app: Option<Value> = source.known_field("platform").await?;
    Ok(app.is_some_and(|app| is_word(&app, "discord")))
}

async fn may_answer(any: &Live<'_>, event: &Live<'_>) -> Step<bool> {
    let is_open = match event.child("source").await? {
        Some(source) => !is_from_discord(&source).await?,
        None => true,
    };
    if is_open {
        return Ok(true);
    }
    let person: Value = event.call("sender_id", ()).await?;
    if !is_true(&person) {
        return Ok(false);
    }
    any.call("__contains__", [str_of(&person)]).await
}
