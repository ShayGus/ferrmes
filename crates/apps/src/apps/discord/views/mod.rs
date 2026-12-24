//! The cards with buttons: who may press them, and what a press changes on the card.
//!
//! Each card is a class of Hermes that comes from `discord.ui.View`. The parts that all cards have are here.

pub(super) mod approval;
pub(super) mod clarify;
pub(super) mod code;
pub(super) mod confirm;
pub(super) mod picker;

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{
    HERE, say,
    tasks::{is_on, log, set_all},
};
use crate::{
    commands::{
        function,
        step::{Step, except, new},
    },
    rules::{
        Call, Rule,
        live::Live,
        values::{Object, Truth},
    },
};

/// The longest text on a button.
const LABEL: usize = 80;
/// The class that all cards come from. It has no name of its own in the module.
const BASE: &str = "plugins.platforms.discord.adapter:SlashConfirmView.__base__";

/// A function of a card that waits. It gets the card and the call.
macro_rules! view {
    ($name:literal, |$me:ident, $call:ident| $work:expr) => {
        $crate::rules::macros::flow!(
            concat!("plugins.platforms.discord.adapter:", $name),
            |$call| async {
                let $me = $crate::rules::live::Live::argument($call, "self");
                $work
            }
        )
    };
}

/// A button of a card: its name, what it does, and the color of the card after it.
macro_rules! button {
    ($name:literal, $method:literal, $answer:literal, $color:literal, $label:literal) => {
        $crate::apps::discord::views::view!($name, |me, _call| {
            let color = $crate::apps::discord::views::color(&me, $color).await?;
            let press = (me.given("interaction"), $answer, color, $label);
            me.call::<serde::de::IgnoredAny>($method, press)
                .await
                .map(drop)
        })
    };
}

/// The functions of a class under the name that it has inside of the function that makes it.
macro_rules! inside {
    ($rules:expr, $class:literal, [$($name:literal),+ $(,)?]) => {
        $crate::rules::called($rules, [$(concat!($class, ".", $name)),+])
    };
}

use {button, inside, view};

pub(super) const COMMON: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:SlashConfirmView.__base__.__init__",
        |call| set_up(&Live::argument(&call, "self")).await
    ),
    function!(
        "plugins.platforms.discord.adapter:SlashConfirmView._check_auth",
        |call| may_press(&Live::argument(&call, "self")).await
    ),
    view!("SlashConfirmView._gate", |me, call| is_open_for(&me, call)
        .await),
    function!(
        "plugins.platforms.discord.adapter:SlashConfirmView._disable_all",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                for part in parts(&me).await? {
                    part.set("disabled", true).await?;
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:SlashConfirmView._first_embed",
        |call| {
            first_box(&Live::argument(&call, "message"))
                .await
                .map(|found| json!(found))
        }
    ),
    view!("SlashConfirmView._expire_embed", |me, _call| {
        let (footer, keeps): (Value, bool) = (
            me.given("footer").field("").await?,
            me.given("keep_controls").is_true().await?,
        );
        end(&me, &footer, keeps).await
    }),
    view!("SlashConfirmView._finalize_embed", |me, _call| {
        finish(&me).await
    }),
    function!(
        "plugins.platforms.discord.adapter:SlashConfirmView._localize_buttons",
        |call| {
            let keys: Map<String, Value> = call.get("keys_by_attr")?;
            name_buttons(&Live::argument(&call, "self"), &keys).await
        }
    ),
    view!("SlashConfirmView.on_timeout", |me, _call| {
        if is_on(&me, "resolved").await? {
            // A press came at the same moment. Its answer stays on the card.
            return Ok(());
        }
        me.set("resolved", true).await?;
        me.call::<IgnoredAny>("_disable_all", ()).await?;
        let footer = say(&me, "platform.discord.prompt.expired_footer", json!({})).await?;
        me.call::<IgnoredAny>("_expire_embed", [footer])
            .await
            .map(drop)
    }),
];

/// The same functions under the name that the class of all cards has in itself.
pub(super) static COMMON_INSIDE: [Rule; 9] = inside!(
    COMMON,
    "plugins.platforms.discord.adapter:_define_discord_view_classes.<locals>._HermesView",
    [
        "__init__",
        "_check_auth",
        "_gate",
        "_disable_all",
        "_first_embed",
        "_expire_embed",
        "_finalize_embed",
        "_localize_buttons",
        "on_timeout",
    ]
);

/// The buttons and the lists of a card.
async fn parts<'a>(me: &Live<'a>) -> Step<Vec<Live<'a>>> {
    let Some(list) = me.child("children").await? else {
        return Ok(Vec::new());
    };
    let list = me.other("builtins:list").part_of("", [list]).await?;
    let mut parts = Vec::new();
    for number in 0..list.length().await? {
        parts.extend(list.item(number).await?);
    }
    Ok(parts)
}

async fn set_up(me: &Live<'_>) -> Step<()> {
    // The class of the library is the next one after the class of all cards.
    let above = me.other(&format!("{BASE}.__base__.__init__"));
    let named = json!({"timeout": me.given("timeout")});
    above.call_named::<IgnoredAny>("", [me], named).await?;
    let roles = match me.given_or_none("allowed_role_ids") {
        Some(roles) if roles.is_true().await? => json!(roles),
        _ => new("builtins:set", (), json!({})),
    };
    set_all(
        me,
        &[
            ("allowed_user_ids", json!(me.given("allowed_user_ids"))),
            ("allowed_role_ids", roles),
            // The bot sets these when it sends the card.
            ("live_auth", Value::Null),
            ("answer_extra", json!({})),
            ("current_gates", Value::Null),
            ("resolved", false.into()),
            ("_message", Value::Null),
        ],
    )
    .await
}

/// The start that all cards share.
async fn start_card(me: &Live<'_>, timeout: Value) -> Step<()> {
    let base = me.other(&format!("{BASE}.__init__"));
    let given = (
        me,
        me.given("allowed_user_ids"),
        me.given_or_none("allowed_role_ids"),
    );
    base.call_named::<IgnoredAny>("", given, json!({"timeout": timeout}))
        .await
        .map(drop)
}

/// How long a question waits for an answer.
async fn patience(me: &Live<'_>) -> Step<Value> {
    me.function(&format!("{HERE}_read_discord_prompt_timeout"), ())
        .await
}

async fn may_press(me: &Live<'_>) -> Step<bool> {
    let gates = match me.child("current_gates").await? {
        Some(gates) => {
            let gates = gates.part_of("", ()).await?;
            [gates.item(0).await?, gates.item(1).await?]
        }
        None => [
            me.child("allowed_user_ids").await?,
            me.child("allowed_role_ids").await?,
        ],
    };
    let [people, roles] = gates;
    let named = json!({"live_auth": me.given("self.live_auth")});
    let check = "plugins.platforms.discord.adapter_component_auth:_component_check_auth";
    let answer = me
        .other(check)
        .call_named::<Truth>("", (me.given("interaction"), people, roles), named)
        .await?;
    Ok(answer.0)
}

/// Whether the press may go on. The person reads why not, and nobody else does.
async fn is_open_for(me: &Live<'_>, call: &Call) -> Step<bool> {
    let press = me.given("interaction");
    if let Some(done) = me.given_or_none("resolved_msg")
        && is_on(me, "resolved").await?
    {
        whisper(&press, done).await?;
        return Ok(false);
    }
    if !me.call::<Truth>("_check_auth", [&press]).await?.0 {
        whisper(&press, me.given("unauth_msg")).await?;
        return Ok(false);
    }
    let opener = me.other(&format!("{HERE}opener_refusal"));
    let mut why: Option<Value> = opener.call("", (me, &press)).await?;
    if let (None, Some(refuses)) = (&why, Live::optional(call, "refusal"))
        && refuses.is_true().await?
    {
        let person = presser(&press, "").await?;
        if let Some(owner) = refuses.make("", [person]).await?
            && owner.is_true().await?
        {
            let words = format!("{HERE}refusal_text");
            why = me.function(&words, [owner]).await?;
        }
    }
    let Some(why) = why else { return Ok(true) };
    // The card stays open for its owner.
    whisper(&press, why).await?;
    Ok(false)
}

/// The number of the person who pressed, `getattr(interaction.user, "id", other)`.
async fn presser(press: &Live<'_>, other: &str) -> Step<Value> {
    let number: Option<Value> = press.part("user").await?.known_field("id").await?;
    Ok(number.unwrap_or_else(|| other.into()))
}

/// The name of the person who pressed.
async fn name_of(press: &Live<'_>) -> Step<Value> {
    press.field("user.display_name").await
}

/// Answers a press with a text that only this person sees.
async fn whisper(press: &Live<'_>, text: impl serde::Serialize) -> Step<()> {
    press
        .call_named::<IgnoredAny>("response.send_message", [text], json!({"ephemeral": true}))
        .await
        .map(drop)
}

/// `await self._gate(interaction, resolved_msg=.., unauth_msg=.., refusal=..)`.
async fn passes(
    me: &Live<'_>,
    done: Option<String>,
    stranger: Value,
    refusal: Option<Live<'_>>,
) -> Step<bool> {
    let mut named = json!({"resolved_msg": done, "unauth_msg": stranger});
    if let Some(refusal) = refusal {
        named["refusal"] = json!(refusal);
    }
    let press = [me.given("interaction")];
    Ok(me.call_named::<Truth>("_gate", press, named).await?.0)
}

/// What a stranger reads.
async fn stranger(me: &Live<'_>) -> Step<Value> {
    me.function(&format!("{HERE}_unauthorized"), ()).await
}

/// One of the colors of Discord, such as `green`.
async fn color<'a>(near: &Live<'a>, name: &str) -> Step<Live<'a>> {
    near.other(&format!("{HERE}discord.Color.{name}"))
        .part_of("", ())
        .await
}

/// `t(key)`, cut to the limit of Discord for this place.
async fn cut_text(me: &Live<'_>, key: &str, most: usize, named: Value) -> Step<Value> {
    me.other(&format!("{HERE}_t_discord"))
        .call_named("", (key, most), named)
        .await
}

/// Discord calls the colored box of a message an embed.
async fn first_box<'a>(message: &Live<'a>) -> Step<Option<Live<'a>>> {
    let Some(boxes) = message.child("embeds").await? else {
        return Ok(None);
    };
    if boxes.is_true().await? {
        boxes.item(0).await
    } else {
        Ok(None)
    }
}

async fn stamp(of: &Live<'_>, color: &Live<'_>, footer: &Value) -> Step<()> {
    of.set("color", color).await?;
    of.call_named::<IgnoredAny>("set_footer", (), json!({"text": footer}))
        .await
        .map(drop)
}

/// Makes the card grey and writes this line below it. The card can be deleted or too old, and that is no problem.
async fn end(me: &Live<'_>, footer: &Value, keeps: bool) -> Step<()> {
    let Some(message) = me.child("_message").await? else {
        return Ok(());
    };
    if !message.is_true().await? {
        return Ok(());
    }
    let change = async {
        let found = me.make("_first_embed", [&message]).await?;
        if let Some(found) = &found
            && found.is_true().await?
        {
            stamp(found, &color(me, "greyple").await?, footer).await?;
        }
        let named = json!({"embed": found, "view": keeps.then_some(me)});
        message.call_named::<IgnoredAny>("edit", (), named).await
    };
    if let Err(error) = except(change.await)? {
        log(me, "debug", "[Discord] Could not stamp prompt card", &error).await?;
    }
    Ok(())
}

/// Shows the answer on the card and ends the card, also when Discord does not take the change.
async fn finish(me: &Live<'_>) -> Step<()> {
    me.set("resolved", true).await?;
    let press = me.given("interaction");
    let message = press.part("message").await?;
    let found = me.make("_first_embed", [message]).await?;
    if let Some(found) = &found
        && found.is_true().await?
    {
        let footer = me.given("footer").field("").await?;
        stamp(found, &me.given("color"), &footer).await?;
    }
    me.call::<IgnoredAny>("_disable_all", ()).await?;
    let named = json!({"embed": found, "view": me});
    let shown = press
        .call_named::<IgnoredAny>("response.edit_message", (), named)
        .await;
    // An open card would later say that its time is up.
    me.call::<IgnoredAny>("stop", ()).await?;
    shown.map(drop)
}

/// The texts of the buttons in the language of the person. The class has English ones.
async fn name_buttons(me: &Live<'_>, keys: &Map<String, Value>) -> Step<()> {
    for (name, key) in keys {
        let mut found = me.child(name).await?;
        if let Some(part) = &found
            && !has_label(part).await?
        {
            found = None;
        }
        if found.is_none() {
            found = part_that_calls(me, name).await?;
        }
        if let Some(part) = found
            && has_label(&part).await?
        {
            let key = key.as_str().unwrap_or_default();
            let label = cut_text(me, key, LABEL, json!({})).await?;
            part.set("label", label).await?;
        }
    }
    Ok(())
}

/// The button that runs this method.
async fn part_that_calls<'a>(me: &Live<'a>, name: &str) -> Step<Option<Live<'a>>> {
    for part in parts(me).await? {
        for path in ["callback.__name__", "callback.callback.__name__"] {
            if part.known_field::<Value>(path).await?.as_ref() == Some(&json!(name)) {
                return Ok(Some(part));
            }
        }
    }
    Ok(None)
}

async fn has_label(part: &Live<'_>) -> Step<bool> {
    part.function("builtins:hasattr", (part, "label")).await
}

/// The function that a card gives to the check of the asker. `known` has the names that it uses.
async fn refusal<'a>(me: &Live<'a>, name: &str) -> Step<Live<'a>> {
    super::tasks::inner(me, name, json!({"self": me}), &["uid"]).await
}

/// The rest of a chat's settings that says who may answer.
fn extra() -> Object {
    Object::argument("self.answer_extra")
}
