//! What the bot does on the side: it tells the owner about a refused command, it closes the card of a request that
//! ended elsewhere, and it looks at the roles of a person again.

use std::collections::BTreeSet;

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    HERE, say,
    tasks::{inner as make_inner, is_on, start},
};
use crate::{
    commands::{
        function,
        step::{Step, except, is_a, new},
    },
    python::{str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{HermesPath, Object, Set, Tuple},
    },
};

const SEND: &str = "plugins.platforms.discord.adapter:DiscordAdapter._deliver_unauthorized_slash_alert.<locals>.send_alert";
const RETIRE: &str = "plugins.platforms.discord.adapter:DiscordAdapter._observe_exec_approval_settle.<locals>.retire";
const CLOSE: &str = "plugins.platforms.discord.adapter:DiscordAdapter._observe_exec_approval_settle.<locals>.retire.<locals>.schedule";
const SCOPE: &str = "gateway.run:_async_profile_runtime_scope";
const FOLDER: &str = "hermes_cli.profiles:get_profile_dir";

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._alert_adapters_and_config",
        |call| {
            let runner = Live::argument(&call, "runner");
            async {
                let own = runner.part("adapters").await?;
                let profile = runner.given("profile");
                let settings = "gateway.config:load_gateway_config";
                let (apps, settings) = if profile.is_true().await? {
                    let apps = runner.part_of("_adapters_for_profile", [&profile]).await?;
                    if apps.same(&own).await? {
                        (apps, runner.part("config").await?)
                    } else {
                        let folder = runner.other(FOLDER).part_of("", [&profile]).await?;
                        let load = runner.other(settings);
                        let settings = runner
                            .other(SCOPE)
                            .within("", [folder], load.part_of("", ()))
                            .await?;
                        (apps, settings)
                    }
                } else {
                    (own, runner.part("config").await?)
                };
                Step::Ok(json!(Tuple {
                    items: (apps, settings)
                }))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._notify_unauthorized_slash",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let Some(runner) = me.child("gateway_runner").await? else {
                    return Ok(());
                };
                if !runner.is_true().await? {
                    return Ok(());
                }
                let profile = me.child("_owner_profile").await?;
                if let Err(error) = except(tell(&me, &runner, profile.as_ref()).await)? {
                    let profile: Option<String> = me.known_field("_owner_profile").await?;
                    let profile = profile.map_or("None".to_owned(), |name| format!("'{name}'"));
                    tracing::debug!(
                        "[Discord] Admin notify: profile {profile} scope failed: {}",
                        error.text()
                    );
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._deliver_unauthorized_slash_alert",
        |call| deliver(&Live::argument(&call, "self")).await
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter._deliver_unauthorized_slash_alert.<locals>.send_alert",
        |call| async {
            let app = Live::argument(call, "adapter");
            let done = app
                .part_of("send", (app.given("chat"), app.given("msg")))
                .await?;
            app.given("result")
                .call::<IgnoredAny>("append", [done])
                .await
                .map(drop)
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._observe_exec_approval_settle",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let view = me.given("view");
                let events = me.other(&format!("{HERE}asyncio.get_running_loop"));
                let events = events.part_of("", ()).await?;
                let known = json!({"self": me, "view": view, "loop": events});
                let retire = make_inner(&me, RETIRE, known, &["reason"]).await?;
                let given = (me.given("session_key"), me.given("view.request_id"), retire);
                me.function::<Value>("approval.gate:observe_gateway_settle", given)
                    .await
            }
            .await
        }
    ),
    inner!(
        "plugins.platforms.discord.adapter:DiscordAdapter._observe_exec_approval_settle.<locals>.retire",
        |call| async {
            // Another thread calls this. The card belongs to the event loop.
            let me = Live::argument(call, "self");
            let known = json!({
                "self": me, "view": me.given("view"), "reason": me.given("reason"),
            });
            let close = make_inner(&me, CLOSE, known, &[]).await?;
            me.given("loop")
                .call::<IgnoredAny>("call_soon_threadsafe", [close])
                .await
                .map(drop)
        }
    ),
    inner!(
        "plugins.platforms.discord.adapter:DiscordAdapter._observe_exec_approval_settle.<locals>.retire.<locals>.schedule",
        |call| async {
            let me = Live::argument(call, "self");
            let (view, reason) = (me.given("view"), me.given("reason"));
            if view.child("_message").await?.is_none() {
                // The card is not in the chat yet. The step that sends it closes it then.
                return view.set("pending_retire", reason).await;
            }
            let task = view.later("retire", [reason]).await?;
            let task = start(&me, task).await?;
            me.call::<IgnoredAny>("_background_tasks.add", [&task])
                .await?;
            let forget = me.part("_background_tasks.discard").await?;
            let read = me.other(&format!("{HERE}_consume_background_task_result"));
            for then in [forget, read] {
                task.call::<IgnoredAny>("add_done_callback", [then]).await?;
            }
            Step::Ok(())
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_authorization:DiscordAuthorizationMixin.reauthorize_native_roles",
        |call| may_still_write(&Live::argument(&call, "self")).await
    ),
];

/// Tells the owner in the profile that this bot belongs to.
async fn tell(me: &Live<'_>, runner: &Live<'_>, profile: Option<&Live<'_>>) -> Step<()> {
    let about = [
        "user_name",
        "user_id",
        "chan_id",
        "guild_id",
        "command_text",
        "reason",
    ];
    let mut given = vec![json!(runner), json!(profile)];
    given.extend(about.map(|name| json!(me.given(name))));
    let work = async {
        me.call::<IgnoredAny>("_deliver_unauthorized_slash_alert", given)
            .await
            .map(drop)
    };
    match profile {
        Some(profile) if profile.is_true().await? => {
            let folder = me.other(FOLDER).part_of("", [profile]).await?;
            me.other(SCOPE).within("", [folder], work).await
        }
        _ => work.await,
    }
}

/// The owner reads it in Telegram, or in Slack when Telegram does not work.
async fn deliver(me: &Live<'_>) -> Step<()> {
    let found = me
        .part_of(
            "_alert_adapters_and_config",
            (me.given("runner"), me.given("profile")),
        )
        .await;
    let found = match except(found)? {
        Ok(found) => found,
        Err(error) => {
            let profile: Option<String> = me.given("profile").field("").await?;
            let profile = profile.map_or("None".to_owned(), |name| format!("'{name}'"));
            let problem = error.text();
            tracing::debug!(
                "[Discord] Admin notify: profile {profile} resolution failed: {problem}"
            );
            return Ok(());
        }
    };
    let (Some(apps), Some(settings)) = (found.item(0).await?, found.item(1).await?) else {
        return Ok(());
    };
    for name in ["TELEGRAM", "SLACK"] {
        let target = me.other(&format!("{HERE}Platform.{name}"));
        match except(tell_in(me, &apps, &settings, &target).await)? {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(error) => {
                let problem = error.text();
                tracing::debug!("[Discord] Admin notify via Platform.{name} failed: {problem}");
            }
        }
    }
    Ok(())
}

/// Whether the owner has the message, or wants no such messages.
async fn tell_in(
    me: &Live<'_>,
    apps: &Live<'_>,
    settings: &Live<'_>,
    target: &Live<'_>,
) -> Step<bool> {
    let Some(app) = apps.make("get", [target]).await? else {
        return Ok(false);
    };
    let Some(home) = settings.make("get_home_channel", [target]).await? else {
        return Ok(false);
    };
    if !app.is_true().await? || !home.is_true().await? || !is_on(&home, "chat_id").await? {
        return Ok(false);
    }
    let about = [
        "user_name",
        "user_id",
        "chan_id",
        "guild_id",
        "command_text",
        "reason",
    ];
    let named: serde_json::Map<_, _> = about
        .iter()
        .map(|name| ((*name).to_owned(), json!(me.given(name))))
        .collect();
    let key = "platform.discord.security.unauthorized_slash_alert";
    let text = say(me, key, named.into()).await?;
    let result = me.other("builtins:list").part_of("", ()).await?;
    let chat: Value = home.field("chat_id").await?;
    let known = json!({"adapter": app, "chat": str_of(&chat), "msg": text, "result": result});
    let send = make_inner(me, SEND, known, &[]).await?;
    let named = json!({"platform": target, "diagnostic": true});
    let show = me.other("gateway.warning_notifications:present_notification");
    if !show
        .part_of_named("", [send], named)
        .await?
        .is_true()
        .await?
    {
        return Ok(true);
    }
    let Some(done) = result.item(0).await? else {
        return Ok(true);
    };
    if done.known_field::<Value>("success").await? != Some(false.into()) {
        return Ok(true);
    }
    let problem: Option<Value> = done.known_field("error").await?;
    let problem = crate::python::repr(&problem.unwrap_or_default());
    let target = str_of(&me.function("builtins:str", [target]).await?);
    tracing::debug!(
        "[Discord] Admin notify via {target} returned success=False (error={problem}); falling through"
    );
    Ok(false)
}

/// The roles that may write, and the server that counts.
async fn policy(me: &Live<'_>) -> Step<(BTreeSet<u64>, Option<Value>)> {
    let source = me.given("source");
    let settings = me
        .other("gateway.config:load_gateway_config")
        .part_of("", ())
        .await?;
    let app = Object::name("gateway.config:Platform.DISCORD");
    let own = match settings.make("platforms.get", [app]).await? {
        Some(own) if own.is_true().await? => json!(own),
        _ => new("gateway.config:PlatformConfig", (), json!({})),
    };
    let named = json!({"config": own});
    let given = ("allowed_roles", "DISCORD_ALLOWED_ROLES");
    let roles: Value = me.call_named("_gate_raw", given, named).await?;
    let roles: Set<Value> = me.call("_gate_csv_set", [roles]).await?;
    let number = |role: &Value| {
        let role = str_of(role);
        let role = strip(&role);
        role.chars()
            .all(char::is_numeric)
            .then(|| role.parse().ok())?
    };
    let roles = roles.items.iter().filter_map(number).collect();
    let server = if source.field::<String>("chat_type").await? == "dm" {
        me.function(&format!("{HERE}_read_dm_role_auth_guild"), ())
            .await?
    } else {
        source.field("scope_id").await?
    };
    Ok((roles, server))
}

/// `int(value)`, or `None` when it is no number.
async fn number(me: &Live<'_>, value: &Value) -> Step<Option<u64>> {
    let number = me.function("builtins:int", [value]).await;
    let is_text = |error: &HermesError| matches!(error.class_name(), "TypeError" | "ValueError");
    match number {
        Ok(number) => Ok(Some(number)),
        Err(error) if is_text(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Asks Discord again whether the person of an older message still has one of the roles. The settings can change while
/// Discord answers, so they must be the same after it.
async fn may_still_write(me: &Live<'_>) -> Step<bool> {
    let before = policy(me).await?;
    let (roles, Some(server)) = &before else {
        return Ok(false);
    };
    let Some(client) = me.child("_client").await?.filter(|_| !roles.is_empty()) else {
        return Ok(false);
    };
    let Some(server) = number(me, server).await? else {
        return Ok(false);
    };
    let guild = client.make("get_guild", [server]).await?;
    let person: Value = me.given("source").field("user_id").await?;
    let (Some(person), Some(guild)) = (number(me, &person).await?, guild) else {
        return Ok(false);
    };
    let ask = guild.later("fetch_member", [person]).await?;
    let wait = me.other("asyncio:wait_for");
    let member = match wait.part_of_named("", [ask], json!({"timeout": 10})).await {
        Ok(member) => member,
        Err(error) => {
            let known = [
                "discord:HTTPException",
                "builtins:TimeoutError",
                "builtins:OSError",
            ];
            return if is_a(me, &error, &known).await? {
                Ok(false)
            } else {
                Err(error)
            };
        }
    };
    let home: HermesPath = me.function("hermes_constants:get_hermes_home", ()).await?;
    let scope = me.other("gateway.run:_profile_runtime_scope");
    let after = scope.within("", [home], policy(me)).await?;
    let is_same = match me.child("_client").await? {
        Some(now) => now.same(&client).await?,
        None => false,
    };
    if !is_same || after != before {
        return Ok(false);
    }
    let (id, place): (u64, u64) = (member.field("id").await?, member.field("guild.id").await?);
    if id != person || place != server {
        return Ok(false);
    }
    let own = super::field_of_each(&member.part("roles").await?, "id").await?;
    let mut own = own.iter().filter_map(Value::as_u64);
    Ok(own.any(|role| roles.contains(&role)))
}
