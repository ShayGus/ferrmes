//! The card that asks a person before the agent runs a dangerous command.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    button, color, confirm::label, inside, name_of, passes, patience, presser, start_card,
    stranger, view, whisper,
};
use crate::{
    apps::discord::{
        say,
        tasks::{is_on, log, set_all},
    },
    commands::{
        function,
        step::{Step, except, new},
    },
    python::{is_true, str_of, strip},
    rules::{
        Rule,
        live::Live,
        values::{Set, members},
    },
};

const BASE: &str = "plugins.platforms.discord.adapter:ExecApprovalView.__base__";

pub(in crate::apps::discord) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:ExecApprovalView.__init__",
        |call| set_up(&Live::argument(&call, "self")).await
    ),
    function!(
        "plugins.platforms.discord.adapter:ExecApprovalView._check_auth",
        |call| may_press(&Live::argument(&call, "self")).await
    ),
    view!("ExecApprovalView.on_timeout", |me, _call| {
        let named = json!({"backend_settled": false});
        me.call_named::<IgnoredAny>("retire", ["timeout"], named)
            .await
            .map(drop)
    }),
    view!("ExecApprovalView.retire", |me, _call| {
        me.call::<IgnoredAny>("stop", ()).await?;
        // A text answer can come just after the time is up. The later change must not hide the first one.
        me.hold("_retire_lock", retire(&me)).await
    }),
    view!("ExecApprovalView._resolve", |me, _call| resolve(&me).await),
    button!(
        "ExecApprovalView.allow_once",
        "_resolve",
        "once",
        "green",
        "platform.discord.approval.resolved_once"
    ),
    button!(
        "ExecApprovalView.allow_session",
        "_resolve",
        "session",
        "blue",
        "platform.discord.approval.resolved_session"
    ),
    button!(
        "ExecApprovalView.allow_always",
        "_resolve",
        "always",
        "purple",
        "platform.discord.approval.resolved_always"
    ),
    button!(
        "ExecApprovalView.deny",
        "_resolve",
        "deny",
        "red",
        "platform.discord.approval.resolved_deny"
    ),
];

/// The same functions under the name that the class of the card has in itself.
pub(in crate::apps::discord) static INSIDE: [Rule; 9] = inside!(
    RULES,
    "plugins.platforms.discord.adapter_exec_approval_view:build_exec_approval_view.<locals>.ExecApprovalView",
    [
        "__init__",
        "_check_auth",
        "on_timeout",
        "retire",
        "_resolve",
        "allow_once",
        "allow_session",
        "allow_always",
        "deny",
    ]
);

async fn set_up(me: &Live<'_>) -> Step<()> {
    start_card(me, patience(me).await?).await?;
    let admins: Option<Value> = me.given("admin_user_ids").field("").await?;
    let admins: Set<String> = Set {
        items: admins
            .as_ref()
            .and_then(members)
            .into_iter()
            .flatten()
            .map(|admin| strip(&str_of(admin)).to_owned())
            .filter(|admin| !admin.is_empty())
            .collect(),
        is_frozen: false,
    };
    set_all(
        me,
        &[
            ("session_key", json!(me.given("session_key"))),
            ("request_id", json!(me.given("request_id"))),
            // Why the request ended, when it ended before the card was there.
            ("pending_retire", Value::Null),
            ("_backend_settled", false.into()),
            ("_retire_lock", new("asyncio:Lock", (), json!({}))),
            ("require_admin", json!(me.given("require_admin"))),
            ("admin_user_ids", json!(admins)),
            // The admins in the settings of the chat may answer, also when no admin has to.
            ("approval_extra", json!(me.given("approval_extra"))),
        ],
    )
    .await?;
    let keys = json!({
        "allow_once": "gateway.exec_approval.action_once",
        "allow_session": "gateway.exec_approval.action_session",
        "allow_always": "gateway.exec_approval.action_always",
        "deny": "gateway.exec_approval.action_deny",
    });
    label(me, keys).await?;
    let is = async |name: &str| me.given(name).is_true().await;
    let mut gone = Vec::new();
    if is("smart_denied").await? || !is("allow_session").await? {
        gone.extend(["allow_session", "allow_always"]);
    } else if !is("allow_permanent").await? {
        gone.push("allow_always");
    }
    // The card could not show the whole command. Then a person can only refuse it.
    if !is("allow_once").await? {
        gone.push("allow_once");
    }
    for name in gone {
        let part = me.part(name).await?;
        me.later("remove_item", [part]).await?;
    }
    Ok(())
}

/// The owner can want that only an admin allows a command. Without an admin nobody can then.
async fn may_press(me: &Live<'_>) -> Step<bool> {
    let press = me.given("interaction");
    let all = me.other(&format!("{BASE}._check_auth"));
    if !all.part_of("", (me, &press)).await?.is_true().await? {
        return Ok(false);
    }
    if !is_on(me, "require_admin").await? {
        return Ok(true);
    }
    let number: Option<Value> = press.known_field("user.id").await?;
    let number = number
        .filter(is_true)
        .map_or_default(|number| str_of(&number));
    let admins: Set<String> = me.field("admin_user_ids").await?;
    if !number.is_empty() && admins.items.contains(&number) {
        return Ok(true);
    }
    if admins.items.is_empty() {
        tracing::warn!(
            "[Discord] require_admin_for_exec_approval is enabled but no admins are configured (allow_admin_from is empty) — exec approval buttons are disabled for everyone. Add admin user IDs under the discord platform's allow_admin_from, or disable the toggle."
        );
    }
    Ok(false)
}

/// Closes the card of a request that does not wait any more.
async fn retire(me: &Live<'_>) -> Step<()> {
    if is_on(me, "_backend_settled").await? {
        return Ok(());
    }
    me.set("_backend_settled", me.given("backend_settled"))
        .await?;
    me.set("resolved", true).await?;
    me.call::<IgnoredAny>("_disable_all", ()).await?;
    let reason: Option<String> = me.given("reason").field("").await?;
    let key = match reason.as_deref() {
        Some("resolved") => "platform.discord.approval.already_resolved",
        Some("timeout") => "platform.discord.prompt.expired_footer",
        Some("gone") => "platform.discord.approval.no_longer_pending",
        _ => "platform.discord.slash_confirm.resolved_cancel",
    };
    let footer = say(me, key, json!({})).await?;
    // The notice of the bot about the time changes only the text, so the buttons do not come back.
    let named = json!({"keep_controls": false});
    me.call_named::<IgnoredAny>("_expire_embed", [footer], named)
        .await
        .map(drop)
}

/// What a person chose. The agent goes on first, and then the card shows it.
async fn resolve(me: &Live<'_>) -> Step<()> {
    let say_it = async |key: &str| say(me, key, json!({})).await;
    let done = say_it("platform.discord.approval.already_resolved").await?;
    if !passes(me, Some(done), stranger(me).await?, None).await? {
        return Ok(());
    }
    let press = me.given("interaction");
    let person = presser(&press, "").await?;
    let settings = me.child("approval_extra").await?;
    let settings = match settings {
        Some(settings) if settings.is_true().await? => json!(settings),
        _ => json!({}),
    };
    let named = json!({
        "extra": settings, "request_id": me.given("self.request_id"), "choice": me.given("choice"),
    });
    let owner = me
        .other("gateway.approval_actor:approval_refusal")
        .make_named("", (me.given("self.session_key"), &person), named)
        .await?;
    if let Some(owner) = owner
        && owner.is_true().await?
    {
        let why: Value = me
            .function("gateway.approval_actor:refusal_text", [owner])
            .await?;
        return whisper(&press, why).await;
    }
    let key: String = me.given("label_key").field("").await?;
    let mut label = say_it(&key).await?;
    let settled = async |is: bool| {
        me.set("resolved", is).await?;
        me.set("_backend_settled", is).await
    };
    settled(true).await?;
    let answer = async {
        let given = (
            me.given("self.session_key"),
            me.given("choice"),
            me.given("self.request_id"),
        );
        let count: Option<i64> = me
            .other("approval.gate:resolve_gateway_approval_card")
            .call_named("", given, json!({"actor_id": person, "extra": settings}))
            .await?;
        let count = count.unwrap_or(0);
        let (session, choice): (Value, Value) = (
            me.field("session_key").await?,
            me.given("choice").field("").await?,
        );
        tracing::info!(
            "Discord button resolved {count} approval(s) for session {} (choice={}, user={})",
            str_of(&session),
            str_of(&choice),
            str_of(&presser(&press, "?").await?)
        );
        Step::Ok(count)
    };
    let count = match except(answer.await)? {
        Ok(count) => count,
        Err(error) => {
            let text = format!(
                "Failed to resolve gateway approval from button: {}",
                error.text()
            );
            log(me, "error", &text, &error).await?;
            // The request can still wait, so the person can press again.
            settled(false).await?;
            return whisper(
                &press,
                say_it("platform.discord.approval.click_failed").await?,
            )
            .await;
        }
    };
    let shade;
    let footer = if count == 0 {
        me.set("_backend_settled", false).await?;
        if is_on(me, "request_id").await? {
            // Another answer came first, and its own change of the card must stay.
            let key = "platform.discord.approval.no_longer_pending";
            return whisper(&press, say_it(key).await?).await;
        }
        shade = color(me, "dark_grey").await?;
        label = say_it("platform.discord.approval.expired").await?;
        label
    } else {
        shade = me.given("color");
        let named = json!({"label": label, "user": name_of(&press).await?});
        say(me, "platform.discord.approval.by_user", named).await?
    };
    let shown = me
        .call::<IgnoredAny>("_finalize_embed", (press, shade, footer))
        .await;
    if let Err(error) = shown {
        if count > 0 && !error.is_cancel() {
            // The answer counts, only the card does not show it yet. So the bot changes the message itself.
            me.set("_backend_settled", false).await?;
            me.call::<IgnoredAny>("retire", ["resolved"]).await?;
        }
        return Err(error);
    }
    Ok(())
}
