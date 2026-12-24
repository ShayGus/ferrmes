//! The questions "do you want this command?" and "do you want this update?".

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    button, extra, name_buttons, name_of, passes, patience, presser, refusal, start_card, stranger,
    view,
};
use crate::{
    apps::discord::{HERE, say, tasks::log},
    commands::{
        function,
        step::{Step, except},
    },
    python::str_of,
    rules::{Rule, live::Live, macros::inner, values::HermesPath},
};

const REFUSES: &str =
    "plugins.platforms.discord.adapter:SlashConfirmView._resolve.<locals>.<lambda>";

pub(in crate::apps::discord) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:SlashConfirmView.__init__",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                start_card(&me, patience(&me).await?).await?;
                for name in ["session_key", "confirm_id"] {
                    me.set(name, me.given(name)).await?;
                }
                let keys = json!({
                    "approve_once": "platform.discord.slash_confirm.approve_once",
                    "approve_always": "platform.discord.slash_confirm.always_approve",
                    "cancel": "platform.discord.slash_confirm.cancel",
                });
                label(&me, keys).await
            }
            .await
        }
    ),
    view!("SlashConfirmView._resolve", |me, _call| answer_command(&me)
        .await),
    inner!(
        "plugins.platforms.discord.adapter:SlashConfirmView._resolve.<locals>.<lambda>",
        |call| async {
            let me = Live::argument(call, "self");
            let given = (
                me.given("self.session_key"),
                me.given("self.confirm_id"),
                me.given("uid"),
            );
            me.other(&format!("{HERE}slash_confirm_refusal"))
                .make_named("", given, json!({"extra": extra()}))
                .await
        }
    ),
    button!(
        "SlashConfirmView.approve_once",
        "_resolve",
        "once",
        "green",
        "platform.discord.slash_confirm.resolved_once"
    ),
    button!(
        "SlashConfirmView.approve_always",
        "_resolve",
        "always",
        "purple",
        "platform.discord.slash_confirm.resolved_always"
    ),
    button!(
        "SlashConfirmView.cancel",
        "_resolve",
        "cancel",
        "greyple",
        "platform.discord.slash_confirm.resolved_cancel"
    ),
    function!(
        "plugins.platforms.discord.adapter:UpdatePromptView.__init__",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                start_card(&me, patience(&me).await?).await?;
                me.set("session_key", me.given("session_key")).await?;
                let keys = json!({
                    "yes_btn": "platform.discord.prompt.affirm",
                    "no_btn": "platform.discord.prompt.negate",
                });
                label(&me, keys).await
            }
            .await
        }
    ),
    view!("UpdatePromptView._respond", |me, _call| answer_update(&me)
        .await),
    button!(
        "UpdatePromptView.yes_btn",
        "_respond",
        "y",
        "green",
        "platform.discord.prompt.affirm"
    ),
    button!(
        "UpdatePromptView.no_btn",
        "_respond",
        "n",
        "red",
        "platform.discord.prompt.negate"
    ),
];

pub(super) async fn label(me: &Live<'_>, keys: Value) -> Step<()> {
    match keys {
        Value::Object(keys) => name_buttons(me, &keys).await,
        _ => Ok(()),
    }
}

/// Shows on the card what somebody chose.
async fn show_answer(me: &Live<'_>) -> Step<()> {
    let press = me.given("interaction");
    let key: String = me.given("label_key").field("").await?;
    let named = json!({
        "label": say(me, &key, json!({})).await?,
        "user": name_of(&press).await?,
    });
    let footer = say(me, "platform.discord.approval.by_user", named).await?;
    me.call::<IgnoredAny>("_finalize_embed", (press, me.given("color"), footer))
        .await
        .map(drop)
}

async fn answer_command(me: &Live<'_>) -> Step<()> {
    let key = "platform.discord.slash_confirm.already_resolved";
    let done = say(me, key, json!({})).await?;
    let check = refusal(me, REFUSES).await?;
    if !passes(me, Some(done), stranger(me).await?, Some(check)).await? {
        return Ok(());
    }
    show_answer(me).await?;
    let press = me.given("interaction");
    let work = async {
        let given = (
            me.given("self.session_key"),
            me.given("self.confirm_id"),
            me.given("choice"),
        );
        let answer = me
            .other("approval.slash_confirm:resolve")
            .make("", given)
            .await?;
        if let Some(answer) = answer
            && answer.is_true().await?
        {
            press.call::<IgnoredAny>("followup.send", [answer]).await?;
        }
        let (session, choice): (Value, String) = (
            me.field("session_key").await?,
            me.given("choice").field("").await?,
        );
        let person = str_of(&presser(&press, "?").await?);
        tracing::info!(
            "Discord button resolved slash-confirm for session {} (choice={choice}, user={person})",
            str_of(&session)
        );
        Step::Ok(())
    };
    if let Err(error) = except(work.await)? {
        let text = format!("Discord slash-confirm resolve failed: {}", error.text());
        log(me, "error", &text, &error).await?;
    }
    Ok(())
}

/// The program that makes the update waits for its answer in a file.
async fn answer_update(me: &Live<'_>) -> Step<()> {
    let done = say(me, "platform.discord.prompt.already_answered", json!({})).await?;
    if !passes(me, Some(done), stranger(me).await?, None).await? {
        return Ok(());
    }
    show_answer(me).await?;
    let answer: String = me.given("answer").field("").await?;
    let work = async {
        let home: HermesPath = me.function("hermes_constants:get_hermes_home", ()).await?;
        // The other program must never see half of an answer.
        let (whole, part) = (
            home.path.join(".update_response"),
            home.path.join(".update_response.tmp"),
        );
        std::fs::write(&part, &answer)
            .and_then(|()| std::fs::rename(&part, whole))
            .map_err(|error| crate::rules::HermesError::os(&error))?;
        let person = str_of(&presser(&me.given("interaction"), "?").await?);
        tracing::info!("Discord update prompt answered '{answer}' by {person}");
        Step::Ok(())
    };
    if let Err(error) = except(work.await)? {
        tracing::error!("Failed to write update response: {}", error.text());
    }
    Ok(())
}
