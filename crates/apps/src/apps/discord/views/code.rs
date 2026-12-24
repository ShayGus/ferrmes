//! The card that asks for the code of a sign-in. The code goes from a form of Discord to the agent.
//!
//! The code never goes into a message or a log.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{BASE, cut_text, inside, passes, start_card, view, whisper};
use crate::{
    apps::discord::{
        HERE,
        cards::{Card, head, post},
        tasks::{inner, set_all},
    },
    commands::{function, step::Step},
    python::{is_true, str_of, strip},
    rules::{Rule, live::Live, macros::flow},
};

/// The field of the form. The log drops each line with this name, see `gateway.rs` of the Discord client.
const INPUT: &str = "hermes_vault_code_value";
/// The longest title of a form, notice below a card, and text of a message.
const TITLE: usize = 45;
const FOOTER: usize = 2048;
const MESSAGE: usize = 2000;
const HINT: usize = 300;
const SUBMIT: &str =
    "plugins.platforms.discord.adapter:VaultCodeView.build_modal.<locals>.VaultCodeModal.on_submit";

pub(in crate::apps::discord) const CARD: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:VaultCodeView.__init__",
        |call| {
            let person = str_of(&call.get::<Value>("user_id")?);
            let me = Live::argument(&call, "self");
            async {
                start_card(&me, json!(me.given("timeout"))).await?;
                let rows = [
                    ("site", json!(me.given("site"))),
                    ("user_id", person.into()),
                    ("_submit", json!(me.given("submit"))),
                ];
                set_all(&me, &rows).await?;
                let keys = json!({"enter_code": "platform.shared.vault_code.button"});
                super::confirm::label(&me, keys).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:VaultCodeView._check_auth",
        |call| {
            // Only the person whose turn needs the code may give it.
            let me = Live::argument(&call, "self");
            async {
                let press = me.given("interaction");
                let all = me.other(&format!("{BASE}._check_auth"));
                if !all.part_of("", (&me, &press)).await?.is_true().await? {
                    return Ok(false);
                }
                let number: Option<Value> = press.known_field("user.id").await?;
                let number = number.map_or_default(|number| str_of(&number));
                Step::Ok(number == me.field::<String>("user_id").await?)
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:VaultCodeView.build_modal",
        |call| form(&Live::argument(&call, "self"))
            .await
            .map(|form| json!(form))
    ),
    view!("VaultCodeView.submit_code", |me, _call| {
        let code: String = me.given("code").field("").await?;
        if is_open(&me).await? {
            submit(&me, strip(&code)).await?;
        }
        Ok(())
    }),
    view!("VaultCodeView.enter_code", |me, _call| {
        if is_open(&me).await? {
            let form = me.part_of("build_modal", ()).await?;
            me.given("interaction")
                .call::<IgnoredAny>("response.send_modal", [form])
                .await?;
        }
        Ok(())
    }),
];

/// The same functions under the name that the class of the card has in itself.
pub(in crate::apps::discord) static INSIDE: [Rule; 5] = inside!(
    CARD,
    "plugins.platforms.discord.adapter_vault_code:build_vault_code_view.<locals>.VaultCodeView",
    [
        "__init__",
        "_check_auth",
        "build_modal",
        "submit_code",
        "enter_code",
    ]
);

pub(in crate::apps::discord) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.discord.adapter:VaultCodeView.build_modal.<locals>.VaultCodeModal.on_submit",
        |call| async {
            let me = Live::argument(call, "view");
            let code: Option<Value> = me.given("code.value").field("").await?;
            let code = code.filter(is_true).map_or_default(|code| str_of(&code));
            me.call::<IgnoredAny>("submit_code", (me.given("interaction"), code))
                .await
                .map(drop)
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_vault_code:DiscordVaultCodeMixin.send_vault_code_prompt",
        |call| ask(&Live::argument(&call, "self")).await
    ),
];

async fn is_open(me: &Live<'_>) -> Step<bool> {
    let say = async |end: &str| {
        let key = format!("platform.shared.vault_code.{end}");
        cut_text(me, &key, MESSAGE, json!({})).await
    };
    let ended = str_of(&say("ended").await?);
    passes(me, Some(ended), say("not_author").await?, None).await
}

async fn form<'a>(me: &Live<'a>) -> Step<Live<'a>> {
    let make = async |class: &str, named: Value| {
        me.other(&format!("{HERE}discord.ui.{class}"))
            .part_of_named("", (), named)
            .await
    };
    let site = json!({"site": me.given("self.site")});
    let title = cut_text(me, "platform.shared.vault_code.modal_title", TITLE, site).await?;
    let form = make(
        "Modal",
        json!({"title": title, "timeout": me.given("self.timeout")}),
    )
    .await?;
    let named = json!({"min_length": 1, "max_length": 32, "custom_id": INPUT});
    let field = make("TextInput", named).await?;
    form.set("code", &field).await?;
    let key = "platform.shared.vault_code.input_label";
    let label = json!({
        "text": cut_text(me, key, TITLE, json!({})).await?, "component": field,
    });
    let label = make("Label", label).await?;
    form.later("add_item", [label]).await?;
    let known = json!({"view": me, "code": field});
    let submit = inner(me, SUBMIT, known, &["interaction"]).await?;
    form.set("on_submit", submit).await?;
    Ok(form)
}

async fn submit(me: &Live<'_>, code: &str) -> Step<()> {
    let press = me.given("interaction");
    if code.is_empty() {
        // The button stays open for another try.
        return press
            .call::<IgnoredAny>("response.defer", ())
            .await
            .map(drop);
    }
    let is_taken = me.part_of("_submit", [code]).await?.is_true().await?;
    me.set("resolved", true).await?;
    me.call::<IgnoredAny>("_disable_all", ()).await?;
    me.call::<IgnoredAny>("stop", ()).await?;
    let (notice, footer) = if is_taken {
        (
            "platform.shared.vault_code.submitted",
            "platform.shared.vault_code.submitted_footer",
        )
    } else {
        (
            "platform.shared.vault_code.ended",
            "platform.discord.prompt.expired_footer",
        )
    };
    whisper(&press, cut_text(me, notice, MESSAGE, json!({})).await?).await?;
    let footer = cut_text(me, footer, FOOTER, json!({})).await?;
    me.call::<IgnoredAny>("_expire_embed", [footer])
        .await
        .map(drop)
}

/// Sends the card into the chat of the turn.
async fn ask(me: &Live<'_>) -> Step<Value> {
    let named = json!({
        "site": me.given("site"), "user_id": me.given("user_id"), "submit": me.given("submit"),
        "allowed_user_ids": me.given("self._allowed_user_ids"),
        "allowed_role_ids": me.given("self._allowed_role_ids"), "timeout": me.given("timeout_s"),
    });
    let view = me
        .other(&format!("{HERE}VaultCodeView"))
        .part_of_named("", (), named)
        .await?;
    let build = async |_: Option<Live<'_>>| {
        let site = || json!({"site": me.given("site")});
        let text = cut_text(me, "platform.shared.vault_code.body", 1500, site()).await?;
        let mut text = str_of(&text);
        let hint: Option<String> = me.given("hint").field("").await?;
        if let Some(hint) = hint.filter(|hint| !hint.is_empty()) {
            text.push('\n');
            text.extend(hint.chars().take(HINT));
        }
        let title = cut_text(me, "platform.shared.vault_code.title", 256, site()).await?;
        let shown = head(&str_of(&title), "gold", Value::Null);
        Ok(Card::new(
            json!({"content": text, "embed": shown, "view": view}),
            Some(view.clone()),
        ))
    };
    post(me, build, Some("vault code prompt")).await
}
