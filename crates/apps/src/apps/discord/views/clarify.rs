//! The questions of the agent, with a button for each answer and one for an own answer.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{LABEL, color, cut_text, extra, passes, patience, refusal, start_card, stranger, view};
use crate::{
    apps::discord::{
        HERE, say,
        tasks::{inner as make_inner, log},
    },
    commands::{
        function,
        step::{Step, except},
    },
    python::{repr, str_of},
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner, plain},
        values::{Object, Truth},
    },
};

const REFUSES: &str =
    "plugins.platforms.discord.adapter:ClarifyChoiceView._resolve_choice.<locals>.<lambda>";
const PRESS: &str =
    "plugins.platforms.discord.adapter:ClarifyChoiceView._make_choice_callback.<locals>._callback";
/// Discord shows up to 25 buttons, and one is for an own answer.
const MOST: usize = 24;

pub(in crate::apps::discord) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:ClarifyChoiceView.__init__",
        |call| set_up(&Live::argument(&call, "self")).await
    ),
    plain!(
        "plugins.platforms.discord.adapter:ClarifyChoiceView._button_label",
        &[],
        |_call, index: usize, choice: String| label(index, &choice)
    ),
    function!(
        "plugins.platforms.discord.adapter:ClarifyChoiceView._make_choice_callback",
        |call| {
            let me = Live::argument(&call, "self");
            let known = json!({
                "self": me, "index": Object::argument("index"), "choice": Object::argument("choice"),
            });
            make_inner(&me, PRESS, known, &["interaction"])
                .await
                .map(|press| json!(press))
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:ClarifyChoiceView._make_choice_callback.<locals>._callback",
        |call| async {
            let me = Live::argument(call, "self");
            let given = ["interaction", "index", "choice"].map(|name| me.given(name));
            me.call::<IgnoredAny>("_resolve_choice", given)
                .await
                .map(drop)
        }
    ),
    view!("ClarifyChoiceView._finish", |me, _call| finish(&me).await),
    view!("ClarifyChoiceView._resolve_choice", |me, _call| choose(&me)
        .await),
    inner!(
        "plugins.platforms.discord.adapter:ClarifyChoiceView._resolve_choice.<locals>.<lambda>",
        |call| async {
            let me = Live::argument(call, "self");
            me.other(&format!("{HERE}clarify_refusal"))
                .make_named(
                    "",
                    (me.given("self.clarify_id"), me.given("uid")),
                    json!({"extra": extra()}),
                )
                .await
        }
    ),
    view!("ClarifyChoiceView._on_other", |me, _call| wait_for_text(
        &me
    )
    .await),
];

/// The length of a text as Discord counts it.
fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// `2. choice`, cut to what a button takes. A phone breaks the line early, so the cut is at the end of a word when
/// that keeps half of the text.
fn label(index: usize, choice: &str) -> String {
    let start = format!("{}. ", index + 1);
    let room = LABEL.saturating_sub(length(&start));
    if length(choice) <= room {
        return start + choice;
    }
    const REST: &str = "…";
    let mut used = 0;
    let most = room.saturating_sub(length(REST));
    let cut: Vec<char> = choice
        .chars()
        .take_while(|letter| {
            used += letter.len_utf16();
            used <= most
        })
        .collect();
    let end = cut
        .iter()
        .rposition(|letter| !crate::python::is_space(*letter))
        .map_or(0, |last| last + 1);
    let cut = &cut[..end];
    let half = cut.len() / 2;
    let last = |letters: &[char]| cut.iter().rposition(|letter| letters.contains(letter));
    let space = last(&[' ']).filter(|at| *at >= half);
    let soft = || {
        last(&['-', ',', '.', ')'])
            .filter(|at| *at >= half)
            .map(|at| at + 1)
    };
    let end = space
        .or_else(soft)
        .filter(|end| *end > 0)
        .unwrap_or(cut.len());
    let text: String = cut[..end].iter().collect();
    format!(
        "{start}{}{REST}",
        text.trim_end_matches(crate::python::is_space)
    )
}

async fn set_up(me: &Live<'_>) -> Step<()> {
    start_card(me, patience(me).await?).await?;
    let mut choices: Vec<Value> = me.function("builtins:list", [me.given("choices")]).await?;
    choices.truncate(MOST);
    me.set("choices", &choices).await?;
    me.set("clarify_id", me.given("clarify_id")).await?;
    let question = str_of(&me.field("clarify_id").await?);
    let add = async |label: Value, style: &str, number: String, press: Live<'_>| {
        let named = json!({
            "label": label, "style": Object::name(&format!("{HERE}discord.ButtonStyle.{style}")),
            "custom_id": format!("clarify:{question}:{number}"),
        });
        let button = me
            .other(&format!("{HERE}discord.ui.Button"))
            .part_of_named("", (), named)
            .await?;
        button.set("callback", press).await?;
        me.later("add_item", [button]).await.map(drop)
    };
    for (index, choice) in choices.iter().enumerate() {
        let label: Value = me.call("_button_label", (index, choice)).await?;
        let press = me.part_of("_make_choice_callback", (index, choice)).await?;
        add(label, "primary", index.to_string(), press).await?;
    }
    let other = cut_text(me, "platform.discord.prompt.other", LABEL, json!({})).await?;
    add(
        other,
        "secondary",
        "other".to_owned(),
        me.given("self._on_other"),
    )
    .await
}

/// The name of the person who pressed. The card must work without it too.
async fn name(me: &Live<'_>) -> Step<Value> {
    let name: Option<Value> = me
        .given("interaction")
        .known_field("user.display_name")
        .await?;
    Ok(name.unwrap_or_else(|| "user".into()))
}

/// Shows the answer on the card. When Discord does not take the change, the press still gets its answer.
async fn finish(me: &Live<'_>) -> Step<()> {
    me.set("resolved", true).await?;
    me.call::<IgnoredAny>("_disable_all", ()).await?;
    let press = me.given("interaction");
    let found = match press.child("message").await? {
        Some(message) => me.make("_first_embed", [message]).await?,
        None => None,
    };
    if let Some(found) = &found
        && found.is_true().await?
    {
        let footer: Value = me.given("footer").field("").await?;
        super::stamp(found, &me.given("color"), &footer).await?;
    }
    let show = async {
        let named = json!({"embed": found, "view": me});
        let shown = press
            .call_named::<IgnoredAny>("response.edit_message", (), named)
            .await;
        if let Err(error) = except(shown)? {
            if me.given("log_edit_failure").is_true().await? {
                let question = str_of(&me.field("clarify_id").await?);
                let text = format!("Discord clarify edit_message failed for {question}");
                log(me, "debug", &text, &error).await?;
            }
            // An answer that nobody gets shows as a fault of the bot.
            drop(except(
                press.call::<IgnoredAny>("response.defer", ()).await,
            )?);
        }
        Step::Ok(())
    };
    let shown = show.await;
    me.call::<IgnoredAny>("stop", ()).await?;
    shown
}

async fn may_answer(me: &Live<'_>) -> Step<bool> {
    let key = "platform.discord.prompt.clarify_already_answered";
    let done = say(me, key, json!({})).await?;
    let check = refusal(me, REFUSES).await?;
    passes(me, Some(done), stranger(me).await?, Some(check)).await
}

async fn show(me: &Live<'_>, shade: &str, footer: String, notes: bool) -> Step<()> {
    let given = (me.given("interaction"), color(me, shade).await?, footer);
    me.call_named::<IgnoredAny>("_finish", given, json!({"log_edit_failure": notes}))
        .await
        .map(drop)
}

async fn choose(me: &Live<'_>) -> Step<()> {
    if !may_answer(me).await? {
        return Ok(());
    }
    let index: usize = me.given("index").field("").await?;
    let shown: Value = me.given("choice").field("").await?;
    let named = json!({"user": name(me).await?, "choice": shown});
    let footer = say(me, "platform.discord.prompt.answered_by", named).await?;
    show(me, "green", footer, true).await?;
    // The agent gets its own text back. The button can have a shorter one.
    let own = async {
        let find = me.other("approval.clarify_gateway:get_pending");
        let Some(question) = find.make("", [me.given("self.clarify_id")]).await? else {
            return Ok(None);
        };
        let Some(choices) = question.child("choices").await? else {
            return Ok(None);
        };
        if index >= choices.length().await? {
            return Ok(None);
        }
        choices.value::<Option<Value>>(index).await
    };
    let text = except(own.await)?.ok().flatten().unwrap_or(shown);
    let question = str_of(&me.field("clarify_id").await?);
    let give = async {
        let is_done: Truth = me
            .function(
                "approval.clarify_gateway:resolve_gateway_clarify",
                (me.given("self.clarify_id"), &text),
            )
            .await?;
        let person: Option<Value> = me.given("interaction").known_field("user.id").await?;
        let person = person.map_or_else(|| "?".to_owned(), |person| str_of(&person));
        let is_done = if is_done.0 { "True" } else { "False" };
        tracing::info!(
            "Discord clarify button resolved (id={question}, choice_index={index}, user={person}, ok={is_done})"
        );
        let text: String = repr(&text).chars().take(100).collect();
        tracing::debug!("Discord clarify choice text (id={question}): {text}");
        Step::Ok(())
    };
    if let Err(error) = except(give.await)? {
        let problem = error.text();
        tracing::error!(
            "Discord clarify resolve_gateway_clarify failed (id={question}): {problem}"
        );
    }
    Ok(())
}

/// The next message of the person is the answer.
async fn wait_for_text(me: &Live<'_>) -> Step<()> {
    if !may_answer(me).await? {
        return Ok(());
    }
    let mark = "approval.clarify_gateway:mark_awaiting_text";
    let marked = me
        .function::<IgnoredAny>(mark, [me.given("self.clarify_id")])
        .await;
    if let Err(error) = except(marked)? {
        let (question, problem) = (str_of(&me.field("clarify_id").await?), error.text());
        tracing::warn!("Discord clarify mark_awaiting_text failed (id={question}): {problem}");
    }
    let named = json!({"user": name(me).await?});
    let footer = say(me, "platform.discord.prompt.awaiting_typed", named).await?;
    show(me, "blue", footer, false).await
}
