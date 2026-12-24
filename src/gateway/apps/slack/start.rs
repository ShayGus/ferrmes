//! Advice for the owner when the bot connects, and small settings of the connection.

use serde_json::{Map, Value, json};

use super::{HERE, cards::say, values::first};
use crate::gateway::{
    apps::text::text_of,
    commands::{
        function,
        step::{Step, except, new},
    },
    python::{is_true, number, repr, strip},
    rules::{Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._socket_transport_connected",
        |call| { is_open(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._socket_ping_pong_stale",
        |call| { is_silent(&Live::argument(&call, "self")).await }
    ),
    function!("plugins.platforms.slack.gateway_env:_home", |call| {
        home(
            &Live::name(&call, "plugins.platforms.slack.gateway_env:getenv"),
            &Live::argument(&call, "config"),
        )
        .await
    }),
    function!(
        "plugins.platforms.slack.adapter:_model_picker_expired_notice",
        |call| {
            let any = Live::name(&call, "plugins.platforms.slack.adapter:t");
            say(&any, "platform.shared.model_picker_expired", json!({})).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:_session_status_method",
        |call| {
            method(
                &Live::argument(&call, "client"),
                "agents_sessions_setStatus",
                "assistant_threads_setStatus",
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:_session_title_method",
        |call| {
            method(
                &Live::argument(&call, "client"),
                "agents_sessions_rename",
                "assistant_threads_setTitle",
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:_resolve_slack_proxy_url",
        |call| {
            way(&Live::name(
                &call,
                "plugins.platforms.slack.adapter:resolve_proxy_url",
            ))
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:_slack_dedup_ttl_seconds",
        |call| {
            let read = Live::name(&call, "plugins.platforms.slack.adapter:_get_scoped_secret");
            async {
                // Slack sends a message again after a new connection, sometimes minutes later.
                const USUAL: f64 = 3600.0;
                let raw: Option<String> = read.call("", ("SLACK_DEDUP_TTL_SECONDS", "")).await?;
                let Some(raw) = raw.filter(|raw| !raw.is_empty()) else {
                    return Ok(USUAL);
                };
                let raw = Value::from(raw);
                let seconds = number(&raw);
                if seconds.is_none() {
                    let raw = repr(&raw);
                    tracing::warn!("[Slack] Invalid SLACK_DEDUP_TTL_SECONDS={raw}; using default");
                }
                Step::Ok(seconds.filter(|seconds| *seconds > 0.0).unwrap_or(USUAL))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._fatal_missing_env",
        |call| {
            let name: String = call.get("env_name")?;
            tracing::error!(
                "[Slack] {name} not set — this is a permanent config error; set {name} via `hermes gateway setup` or in \
             the active profile's ~/.hermes/.env file, then restart the gateway."
            );
            let text = format!(
                "{name} not configured. Use `hermes gateway setup` or add it to your active profile's ~/.hermes/.env \
             file, then restart the gateway."
            );
            let me = Live::argument(&call, "self");
            let args = (format!("missing_{}", name.to_lowercase()), text);
            me.call_named::<()>("_set_fatal_error", args, json!({"retryable": false}))
                .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._hint_allow_bots",
        |call| {
            let policy = Live::argument(&call, "self")
                .call::<String>("_slack_allow_bots", ())
                .await;
            policy.map(|policy| {
            if policy != "none" {
                tracing::info!(
                    "[Slack] allow_bots={policy} — for bot-to-bot interop also ensure: (a) the Slack app manifest \
                     subscribes to message.channels / message.groups / message.im as appropriate (run 'hermes slack \
                     manifest' if unsure), and (b) the other bot's Slack user id is in SLACK_ALLOWED_USERS or \
                     GATEWAY_ALLOW_ALL_USERS=true. Without these, bot events are silently dropped upstream of the \
                     allow_bots gate."
                );
            }
        })
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._warn_if_missing_group_dm_scopes",
        |call| {
            let team: Option<String> = call.get("team_name")?;
            // Advice must never stop the connection.
            except(check_rights(&Live::argument(&call, "self"), &team.unwrap_or_default()).await)
                .map(|_| ())
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._warn_if_not_bot_token",
        |call| {
            let team: Option<String> = call.get("team_name")?;
            except(check_token(&Live::argument(&call, "self"), &team.unwrap_or_default()).await)
                .map(|_| ())
        }
    ),
];

/// The newer method of `slack_sdk`, when it is there. Slack ends the older one in 2027.
async fn method(client: &Live<'_>, new: &str, old: &str) -> Step<Value> {
    if is_true(
        &client
            .function(&format!("{HERE}_sdk_supports_agent_sessions"), ())
            .await?,
    ) && let Some(method) = client.child(new).await?
    {
        return Ok(json!(method));
    }
    client.part(old).await.map(|method| json!(method))
}

/// The proxy for Slack, when the library can use it.
async fn way(find: &Live<'_>) -> Step<Option<String>> {
    let address: Option<String> = find.call("", ()).await?;
    let Some(address) = address.filter(|address| !address.is_empty()) else {
        return Ok(None);
    };
    let start = address.to_lowercase();
    if !start.starts_with("http://") && !start.starts_with("https://") {
        let shown: String = find
            .function(&format!("{HERE}safe_proxy_url_for_log"), [&address])
            .await?;
        tracing::info!("[Slack] Ignoring unsupported proxy scheme for Slack transport: {shown}");
        return Ok(None);
    }
    for host in ["slack.com", "files.slack.com", "wss-primary.slack.com"] {
        if find
            .function(&format!("{HERE}is_host_excluded_by_no_proxy"), [host])
            .await?
        {
            tracing::info!("[Slack] NO_PROXY bypasses Slack proxy configuration");
            return Ok(None);
        }
    }
    Ok(Some(address))
}

/// The workspaces that got an advice already.
async fn warned<'a>(me: &Live<'a>, name: &str) -> Step<Live<'a>> {
    me.part_of("_lazy_attr", (name, me.other("builtins:set")))
        .await
}

fn place(team: &str) -> &str {
    if team.is_empty() {
        "this workspace"
    } else {
        team
    }
}

/// Tells the owner when the bot gets no messages of a group chat. Slack gives no error for that.
async fn check_rights(me: &Live<'_>, team: &str) -> Step<()> {
    let warned = warned(me, "_group_dm_scope_warned").await?;
    let Some(head) = me.given("auth_response").child("headers").await? else {
        return Ok(());
    };
    if !head.is_true().await? {
        return Ok(());
    }
    let mut rights: Option<String> = head.call("get", ["x-oauth-scopes"]).await?;
    if rights.as_ref().is_none_or(String::is_empty) {
        rights = head.call("get", ["X-OAuth-Scopes"]).await?;
    }
    let rights = rights.unwrap_or_default();
    let has = |name: &str| rights.split(',').any(|right| strip(right) == name);
    if !has("im:history") || has("mpim:history") || warned.call("__contains__", [team]).await? {
        return Ok(());
    }
    warned.call::<()>("add", [team]).await?;
    tracing::warn!(
        "[Slack] Group DMs (multi-person DMs) will not work in workspace {}: the app is missing the 'mpim:history' \
         scope and 'message.mpim' event. Add 'mpim:history' (and 'mpim:read') to bot scopes, add 'message.mpim' to \
         event subscriptions, then REINSTALL the app to the workspace. Regenerating the app from `hermes slack` \
         produces a manifest with these already included.",
        place(team)
    );
    Ok(())
}

/// Tells the owner when the key belongs to a person and not to a bot. Then each message to that person looks like one
/// to the bot.
async fn check_token(me: &Live<'_>, team: &str) -> Step<()> {
    let warned = warned(me, "_user_token_warned").await?;
    if warned.call("__contains__", [team]).await? {
        return Ok(());
    }
    let answer = me.given("auth_response");
    let read = async {
        let (bot, user): (Value, Value) = (
            answer.call("get", ("bot_id", "")).await?,
            answer.call("get", ("user_id", "")).await?,
        );
        Step::Ok((text_of(Some(&bot)), text_of(Some(&user))))
    };
    let (bot, user) = if let Ok(ids) = except(read.await)? {
        ids
    } else {
        let data: Option<Map<String, Value>> = match answer.child("data").await? {
            Some(data) => data.field("").await?,
            None => None,
        };
        let data = data.unwrap_or_default();
        (
            text_of(first(&data, &["bot_id"])),
            text_of(first(&data, &["user_id"])),
        )
    };
    if user.is_empty() || !bot.is_empty() {
        return Ok(());
    }
    warned.call::<()>("add", [team]).await?;
    tracing::warn!(
        "[Slack] The configured Slack token for workspace {} authenticated as a USER (member {user}), not a bot — the \
         auth.test response has no 'bot_id'. This is almost certainly a user token (xoxp-...) instead of a Bot User \
         OAuth Token (xoxb-...). The bot's identity is now bound to that member's ID, so mentions OF THAT PERSON will \
         be misrouted as mentions of the bot (the bot replies to messages merely addressed to them). Use the 'Bot \
         User OAuth Token' (xoxb-...) from your Slack app's 'OAuth & Permissions' page in SLACK_BOT_TOKEN.",
        place(team)
    );
    Ok(())
}
/// Whether the connection to Slack is open. `None` means that the library cannot tell it.
async fn is_open(me: &Live<'_>) -> Step<Option<bool>> {
    let Some(client) = me.child("_handler.client").await? else {
        return Ok(None);
    };
    let Some(state) = client.child("is_connected").await? else {
        return Ok(None);
    };
    let read = async {
        // Some versions of the library have a function here, and some have a value.
        let is_function: bool = me.function("builtins:callable", [&state]).await?;
        if is_function {
            state.part_of("", ()).await?.is_true().await
        } else {
            state.is_true().await
        }
    };
    match except(read.await)? {
        Ok(is_open) => Ok(Some(is_open)),
        Err(error) => {
            tracing::debug!(
                "[Slack] Could not inspect Socket Mode transport state: {}",
                error.text()
            );
            Ok(None)
        }
    }
}

/// Whether Slack was silent for too long. Slack sends a sign of life at a fixed pace, also when nobody writes. A
/// connection that looks open but is silent is broken.
async fn is_silent(me: &Live<'_>) -> Step<bool> {
    let real = |value: Option<Value>| {
        value
            .filter(|value| !value.is_string())
            .as_ref()
            .and_then(number)
    };
    let Some(client) = me.child("_handler.client").await? else {
        return Ok(false);
    };
    let Some(pace) = real(client.known_field("ping_interval").await?).filter(|pace| *pace > 0.0)
    else {
        return Ok(false);
    };
    let last: Option<Value> = client.known_field("last_ping_pong_time").await?;
    if last.is_some() {
        let Some(last) = real(last) else {
            return Ok(false);
        };
        let now: f64 = me.function(&format!("{HERE}time.time"), ()).await?;
        let factor: f64 = me.field("_socket_ping_stale_factor").await?;
        return Ok(now - last > pace * factor);
    }
    // A new connection had no sign of life yet, so it gets some time.
    let Some(start) = me
        .known_field::<f64>("_socket_handler_started_monotonic")
        .await?
    else {
        return Ok(false);
    };
    let first: f64 = me.field("_socket_first_ping_grace_s").await?;
    let now: f64 = me.function(&format!("{HERE}time.monotonic"), ()).await?;
    Ok(now - start > first.max(pace * 2.0))
}

/// Puts the home channel from the environment into the settings. The person and the workspace stay when the channel is
/// the same.
async fn home(read: &Live<'_>, config: &Live<'_>) -> Step<()> {
    let variable = async |name: &str| -> Step<Value> { read.call("", [name]).await };
    let chat = variable("SLACK_HOME_CHANNEL").await?;
    if !is_true(&chat) {
        return Ok(());
    }
    let slack = read.other("gateway.config:Platform.SLACK");
    let none = new(
        "gateway.config:PlatformConfig",
        (),
        json!({"enabled": false}),
    );
    let own = config
        .part_of("platforms.setdefault", (&slack, none))
        .await?;
    let known = match own.child("home_channel").await? {
        Some(known) if known.field::<Value>("chat_id").await? == chat => Some(known),
        _ => None,
    };
    let kept = async |name: &str| match &known {
        Some(known) => known.field(name).await,
        None => Ok(Value::Null),
    };
    let thread = variable("SLACK_HOME_CHANNEL_THREAD_ID").await?;
    let named = json!({
        "platform": slack, "chat_id": chat, "name": variable("SLACK_HOME_CHANNEL_NAME").await?,
        "thread_id": Some(thread).filter(is_true),
        "user_id": kept("user_id").await?, "scope_id": kept("scope_id").await?,
    });
    own.set("home_channel", new("gateway.config:HomeChannel", (), named))
        .await
}
