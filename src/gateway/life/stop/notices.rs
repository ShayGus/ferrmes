//! The messages before the end: "the gateway stops" in each chat with an open answer, and the news that a timed job
//! did not end.

use serde_json::{Map, Value, json};

use super::{
    TARGET,
    objects::{is_on, text_of, things},
};
use crate::gateway::{
    commands::step::{Step, except},
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, Items, Tuple, members, to_text},
    },
};

const NOTICE_TARGET: &str = "gateway.run_shutdown:_notice_target_key";
const PLATFORM: &str = "gateway.run_shutdown:Platform";
const TEXT: &str = "gateway.run_shutdown:t";
const PRESENT: &str = "gateway.warning_notifications:present_notification";
const SEND_TO_CHAT: &str = "gateway.run_shutdown:GatewayShutdownMixin._notify_active_sessions_of_shutdown.<locals>._send_active";
const SEND_TO_OWNER: &str =
    "gateway.run_shutdown:GatewayShutdownMixin._notify_interrupted_cron_jobs.<locals>.send_notice";

/// A method of the gateway. The work gets the gateway itself.
macro_rules! method {
    ($name:literal, |$runner:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        flow!(concat!("gateway.run_shutdown:", $name), |call $(, $param: $type)*| async {
            let $runner = &Live::argument(call, "self");
            $work.await
        })
    };
}

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    plain!(
        "gateway.run_shutdown:_send_failed",
        &[".result.success"],
        |call| call.need::<Value>(".result.success") == Some(false.into())
    ),
    plain!(
        "gateway.run_shutdown:_send_error",
        &[".result.error"],
        |call| call
            .need::<Value>(".result.error")
            .unwrap_or_else(|| NO_REASON.into())
    ),
    plain!(
        "gateway.run_shutdown:_notice_target_key",
        &[],
        |call, platform_value: Value, chat_id: Value, thread_id: Value| {
            key(platform_value, &chat_id, &thread_id)?
        }
    ),
    plain!(
        "gateway.run_shutdown:_delivery_target_key",
        &[],
        |call, platform_value: Value, chat_id: Value, thread_id: Value, profile: Option<String>| {
            // One group can hear one goodbye for all profiles. The number of a private chat in Telegram is the number
            // of the user, so each bot has its own chat with that number.
            let profile = profile.filter(|name| {
                !name.is_empty()
                    && name != "default"
                    && platform_value == "telegram"
                    && to_text(&chat_id).is_some_and(|chat| is_private_chat(&chat))
            });
            let app = profile.map(|name| format!("{name}:telegram").into());
            key(app.unwrap_or(platform_value), &chat_id, &thread_id)?
        }
    )
    .alone(),
    method!(
        "GatewayShutdownMixin._restart_notification_allowed",
        |runner| async {
            let settings = runner.part("config.platforms").await?;
            let app = settings.make("get", [runner.given("platform")]).await?;
            match app {
                Some(app) => is_wanted(&app).await,
                None => Ok(true),
            }
        }
    ),
    method!(
        "GatewayShutdownMixin._notice_allowed",
        |runner, what: String| async {
            let platform = runner.given("platform");
            let settings = runner.given("platform_cfg").child("").await?;
            let is_allowed = if let Some(settings) = settings {
                is_wanted(&settings).await?
            } else {
                let allowed: Value = runner
                    .call("_restart_notification_allowed", [&platform])
                    .await?;
                is_true(&allowed)
            };
            if !is_allowed {
                let app: String = platform.field("value").await?;
                tracing::info!(
                    "Shutdown notification suppressed for {what}: {app} has gateway_restart_notification=false"
                );
            }
            Ok::<_, HermesError>(is_allowed)
        }
    ),
    method!(
        "GatewayShutdownMixin._notify_interrupted_cron_jobs",
        |runner| async {
            let Some(jobs) = runner.given("job_ids").child("").await? else {
                return Ok(0);
            };
            let Items(jobs) = jobs.function("builtins:list", [&jobs]).await?;
            if jobs.is_empty() {
                return Ok(0);
            }
            tell_owners(runner, &jobs).await
        }
    ),
    flow!(SEND_TO_OWNER, |call| async {
        let runner = Live::argument(call, "self");
        let given = |name: &str| runner.given(name);
        let args = (
            given("adapter"),
            given("chat_id"),
            given("msg"),
            given("app"),
            "Cron interrupt notice to %s:%s failed: %s",
            "Cron interrupt notice to %s:%s raised: %s",
        );
        let named = json!({"metadata": given("metadata")});
        if runner
            .call_named::<bool>("_send_notice_logged", args, named)
            .await?
        {
            given("notified")
                .call::<Value>("add", [given("dedup_key")])
                .await?;
        }
        Ok::<_, HermesError>(())
    }),
    method!(
        "GatewayShutdownMixin._shutdown_notification_target",
        |runner, session_key: Value| async { target_of(runner, &session_key).await }
    ),
    flow!(
        "gateway.run_shutdown:GatewayShutdownMixin._send_shutdown_notice",
        |call, chat_id: Value, msg: Value, kind: String, platform_str: Value, send_kwargs: Dict| async {
            let runner = Live::argument(call, "self");
            let place = if kind == "home channel" {
                "home channel "
            } else {
                ""
            };
            let failed = format!("Failed to send shutdown notification to {place}%s:%s: %s");
            let args = (
                runner.given("adapter"),
                &chat_id,
                msg,
                &platform_str,
                failed,
            );
            let is_sent: Value = runner
                .call_named("_send_notice_logged", args, send_kwargs.0.into())
                .await?;
            if !is_true(&is_sent) {
                return Ok(false);
            }
            let (app, chat) = (
                text_of(&runner, &platform_str).await?,
                text_of(&runner, &chat_id).await?,
            );
            tracing::info!("Sent shutdown notification to {kind} {app}:{chat}");
            Ok::<_, HermesError>(true)
        }
    ),
    flow!(
        "gateway.run_shutdown:GatewayShutdownMixin._send_notice_logged",
        |call,
         chat_id: Value,
         msg: Value,
         platform_str: Value,
         fail_fmt: String,
         raise_fmt: Option<String>,
         kw: Dict| async {
            let adapter = Live::argument(call, "adapter");
            let Dict(mut named) = kw;
            // Such a message comes while other answers are open, so it must not count as the end of one.
            let about = named.remove("metadata").unwrap_or_default();
            let about: Value = adapter
                .function("gateway.run:_interim_metadata", [about])
                .await?;
            named.insert("metadata".to_owned(), about);
            let sent = adapter
                .make_named("send", (&chat_id, msg), named.into())
                .await;
            let (form, error) = match except(sent)? {
                Err(error) => (raise_fmt.unwrap_or(fail_fmt), error.text()),
                Ok(sent) => {
                    let Some(sent) = sent else {
                        return Ok(true);
                    };
                    if sent.known_field::<Value>("success").await? != Some(false.into()) {
                        return Ok(true);
                    }
                    let error: Option<Value> = sent.known_field("error").await?;
                    let error = error.unwrap_or_else(|| NO_REASON.into());
                    (fail_fmt, text_of(&adapter, &error).await?)
                }
            };
            let (app, chat) = (
                text_of(&adapter, &platform_str).await?,
                text_of(&adapter, &chat_id).await?,
            );
            tracing::debug!("{}", filled(&form, &[&app, &chat, &error]));
            Ok::<_, HermesError>(false)
        }
    ),
    method!(
        "GatewayShutdownMixin._notify_active_sessions_of_shutdown",
        |runner| async { tell_chats(runner).await }
    ),
    flow!(SEND_TO_CHAT, |call| async {
        let runner = Live::argument(call, "self");
        let given = |name: &str| runner.given(name);
        let args = (
            given("adapter"),
            given("chat_id"),
            given("msg"),
            "active chat",
            given("platform_str"),
        );
        let named = json!({"metadata": given("metadata")});
        let is_sent: Value = runner
            .call_named("_send_shutdown_notice", args, named)
            .await?;
        if is_true(&is_sent) {
            for group in ["notified", "delivered"] {
                given(group)
                    .call::<Value>("add", [given("dedup_key")])
                    .await?;
            }
        }
        Ok::<_, HermesError>(())
    }),
];

/// What the log says when an adapter gives no reason.
const NO_REASON: &str = "send returned success=False";

/// `looks_like_telegram_private_chat_id`: the number of a group is below zero.
fn is_private_chat(chat: &str) -> bool {
    crate::gateway::python::integer(chat).is_some_and(|chat| chat > 0)
}

/// A place where a message can go. A thread of a chat is another place than the chat.
fn key(app: Value, chat: &Value, thread: &Value) -> Option<Value> {
    let thread = if is_true(thread) {
        to_text(thread)?.into()
    } else {
        Value::Null
    };
    let items = [app, to_text(chat)?.into(), thread];
    serde_json::to_value(Tuple { items }).ok()
}

/// Puts the parts into a text at each `%s`.
fn filled(form: &str, parts: &[&str]) -> String {
    let mut parts = parts.iter();
    let mut pieces = form.split("%s");
    let mut text = pieces.next().unwrap_or_default().to_owned();
    for piece in pieces {
        text.push_str(parts.next().copied().unwrap_or("%s"));
        text.push_str(piece);
    }
    text
}

/// Whether the settings of an app let the gateway say that it stops.
async fn is_wanted(settings: &Live<'_>) -> Step<bool> {
    let is_wanted: Value = settings.field("gateway_restart_notification").await?;
    Ok(is_true(&is_wanted))
}

/// Tells the owner of each timed job that it did not end. The job itself cannot, because the chat apps are gone when it
/// notices.
async fn tell_owners(runner: &Live<'_>, jobs: &[Value]) -> Step<usize> {
    let get_job = runner.other("cron.jobs:get_job");
    let targets_of = runner.other("cron.scheduler:_resolve_delivery_targets");
    for step in [&get_job, &targets_of] {
        if let Err(error) = except(step.child("").await)? {
            tracing::debug!("Cron interrupt notification unavailable: {}", error.text());
            return Ok(0);
        }
    }
    let action = if is_on(runner, "_restart_requested").await? {
        "gateway.shutdown.action_restarting"
    } else {
        "gateway.shutdown.action_shutting_down"
    };
    let action: String = runner.function(TEXT, [action]).await?;
    let notified = runner.other("builtins:set").part_of("", ()).await?;
    for id in jobs {
        let found = async {
            let job = get_job.make("", [id]).await?;
            let Some(job) = job else {
                return Ok(None);
            };
            if !job.is_true().await? {
                return Ok(None);
            }
            // A job that keeps its result here has no chat, so nobody hears about it.
            let targets: Value = targets_of
                .call_named("", [&job], json!({"for_failure": true}))
                .await?;
            let name: Value = job.call("get", ["name"]).await?;
            Ok(Some((name, targets)))
        };
        let (name, targets) = match except(found.await)? {
            Ok(Some(found)) => found,
            Ok(None) => continue,
            Err(error) => {
                let id = text_of(runner, id).await?;
                tracing::debug!(
                    "Cron interrupt targets unresolved for {id}: {}",
                    error.text()
                );
                continue;
            }
        };
        let name = if is_true(&name) { &name } else { id };
        let text: Value = runner
            .other(TEXT)
            .call_named(
                "",
                ["gateway.shutdown.cron_interrupted"],
                json!({"job": name, "action": action}),
            )
            .await?;
        for target in members(&targets).into_iter().flatten() {
            tell_owner(runner, id, &text, target, &notified).await?;
        }
    }
    let count = notified.length().await?;
    if count > 0 {
        tracing::info!("Shutdown: delivered {count} interrupted-cron-job notice(s)");
    }
    Ok(count)
}

async fn tell_owner(
    runner: &Live<'_>,
    id: &Value,
    text: &Value,
    target: &Value,
    notified: &Live<'_>,
) -> Step<()> {
    let known = |name: &str| target.get(name).cloned().unwrap_or_default();
    let app = target.get("platform").map(to_text);
    let app = app.unwrap_or_else(|| Some(String::new()));
    let platform = runner.other(PLATFORM);
    let platform = platform.part_of("", [app.unwrap_or_default().to_lowercase()]);
    let Ok(platform) = except(platform.await)? else {
        return Ok(());
    };
    let adapter = runner.make("adapters.get", [&platform]).await?;
    let Some(adapter) = adapter else {
        return Ok(());
    };
    let is_allowed: Value = runner
        .call("_restart_notification_allowed", [&platform])
        .await?;
    if !is_true(&is_allowed) {
        return Ok(());
    }
    let chat = text_of(runner, &known("chat_id")).await?;
    let thread = known("thread_id");
    let app: String = platform.field("value").await?;
    let place: Tuple<Vec<Value>> = runner
        .function(NOTICE_TARGET, (&app, &chat, &thread))
        .await?;
    let mut items = vec![id.clone()];
    items.extend(place.items);
    let key = Tuple { items };
    if notified.call("__contains__", [&key]).await? {
        return Ok(());
    }
    let work = async {
        let about = runner
            .make_named(
                "_thread_metadata_for_target",
                (&platform, &chat, &thread),
                json!({"adapter": adapter}),
            )
            .await?;
        let known = json!({
            "self": runner, "adapter": adapter, "chat_id": chat, "msg": text, "app": app, "metadata": about,
            "dedup_key": key, "notified": notified,
        });
        let send = runner.callback(SEND_TO_OWNER, known, &[]).await?;
        runner
            .other(PRESENT)
            .call_named::<Value>("", [send], json!({"platform": platform}))
            .await
    };
    if let Err(error) = except(work.await)? {
        let error = error.text();
        tracing::debug!("Cron interrupt notice to {app}:{chat} raised: {error}");
    }
    Ok(())
}

type Target<'a> = Tuple<(Option<Live<'a>>, Value, Value, Value, Value)>;

/// The chat of an open answer, and the profile whose bot speaks there: from the saved conversation, from the message
/// that started the answer, or from the key.
async fn target_of<'a>(runner: &Live<'a>, key: &Value) -> Step<Option<Target<'a>>> {
    let saved = async {
        if runner.child("session_store").await?.is_none() {
            return Ok(None);
        }
        runner
            .call::<Value>("async_session_store._ensure_loaded", ())
            .await?;
        let entry = runner.make("session_store._entries.get", [key]).await?;
        match entry {
            Some(entry) => entry.child("origin").await,
            None => Ok(None),
        }
    };
    let mut source = match except(saved.await)? {
        Ok(source) => source,
        Err(error) => {
            let key = text_of(runner, key).await?;
            let error = error.text();
            tracing::debug!(
                "Failed to load session origin for shutdown notification {key}: {error}"
            );
            None
        }
    };
    if source.is_none() {
        source = runner.make("_get_cached_session_source", [key]).await?;
    }
    if let Some(source) = source {
        let chat: Value = source.field("chat_id").await?;
        let items = (
            source.field("platform.value").await?,
            text_of(runner, &chat).await?.into(),
            source.field("thread_id").await?,
            source.known_field("profile").await?.unwrap_or_default(),
        );
        let items = (Some(source), items.0, items.1, items.2, items.3);
        return Ok(Some(Tuple { items }));
    }
    let parts: Option<Map<String, Value>> = runner
        .function("gateway.session:parse_session_key", [key])
        .await?;
    let Some(parts) = parts.filter(|parts| !parts.is_empty()) else {
        return Ok(None);
    };
    let part = |name| {
        let part = parts.get(name).cloned();
        part.ok_or_else(|| HermesError::new("builtins:KeyError", name))
    };
    let known = |name| parts.get(name).cloned().unwrap_or_default();
    let items = (
        None,
        part("platform")?,
        part("chat_id")?,
        known("thread_id"),
        known("profile"),
    );
    Ok(Some(Tuple { items }))
}

/// The home channels that hear nothing, because the gateway restarts again and again.
async fn muted_homes(runner: &Live<'_>) -> Step<Vec<Value>> {
    let outcome: Value = runner.field("_home_shutdown_notice").await?;
    if outcome != "muted" {
        return Ok(Vec::new());
    }
    let mut muted = Vec::new();
    for home in things(&runner.part_of("_served_home_channel_configs", ()).await?).await? {
        muted.extend(home_key(&home).await?);
    }
    Ok(muted)
}

/// The place of a home channel. `None` is a profile and an app without one.
pub(super) async fn home_key(home: &Live<'_>) -> Step<Option<Value>> {
    let (platform, settings) = (
        home.part_of("__getitem__", [1]).await?,
        home.part_of("__getitem__", [2]).await?,
    );
    let Some(channel) = settings.child("home_channel").await? else {
        return Ok(None);
    };
    let chat: Value = channel.field("chat_id").await?;
    if !is_true(&chat) {
        return Ok(None);
    }
    let args = (
        platform.field::<Value>("value").await?,
        chat,
        channel.field::<Value>("thread_id").await?,
    );
    let profile = json!({"profile": home.value::<Value>(0).await?});
    let key = home.other(TARGET).call_named("", args, profile).await?;
    Ok(Some(key))
}

/// What a goodbye in one chat needs.
struct Goodbye<'a> {
    platform: Live<'a>,
    adapter: Live<'a>,
    about: Option<Live<'a>>,
    /// The scope with the settings of the profile.
    scope: Option<Live<'a>>,
}

/// Where a goodbye goes to.
struct Place<'a> {
    source: Option<Live<'a>>,
    app: Value,
    chat: Value,
    thread: Value,
    profile: Value,
    /// Two chats with the same key are the same place.
    key: Value,
}

impl<'a> Place<'a> {
    async fn of(target: &Live<'a>) -> Step<Self> {
        let (app, chat, thread, profile): (Value, Value, Value, Value) = (
            target.value(1).await?,
            target.value(2).await?,
            target.value(3).await?,
            target.value(4).await?,
        );
        let key = target.other(TARGET);
        let named = json!({"profile": profile});
        Ok(Self {
            source: target.item(0).await?,
            key: key.call_named("", (&app, &chat, &thread), named).await?,
            app,
            chat,
            thread,
            profile,
        })
    }
}

/// What the goodbye in a chat needs. `asked_here` is the message that asked for the restart in this chat. `None`: the
/// chat gets no goodbye.
async fn goodbye<'a>(
    runner: &Live<'a>,
    place: &Place<'a>,
    asked_here: Option<&Live<'a>>,
) -> Step<Option<Goodbye<'a>>> {
    let platform = runner.other(PLATFORM).part_of("", [&place.app]).await?;
    // Each profile has its own bot, and the bot of another profile must not speak in its chats.
    let mut adapter = match &place.source {
        Some(source) => runner.make("_delivery_adapter_for", [source]).await?,
        None => None,
    };
    if adapter.is_none() {
        adapter = runner
            .make("_authorization_adapter", (&platform, &place.profile))
            .await?;
    }
    let Some(adapter) = adapter else {
        return Ok(None);
    };
    let is_allowed: Value = runner
        .call("_notice_allowed", (&platform, "active session"))
        .await?;
    if !is_true(&is_allowed) {
        return Ok(None);
    }
    let (mut reply_to, mut kind) = (None, None);
    if let Some(source) = &place.source {
        reply_to = source.known_field::<Value>("message_id").await?;
        kind = source.known_field::<Value>("chat_type").await?;
    }
    if let Some(asked) = asked_here.filter(|_| reply_to.as_ref().is_none_or(Value::is_null)) {
        reply_to = asked.known_field("message_id").await?;
    }
    let named = json!({"chat_type": kind, "reply_to_message_id": reply_to, "adapter": adapter});
    let about = runner
        .make_named(
            "_thread_metadata_for_target",
            (&platform, &place.chat, &place.thread),
            named,
        )
        .await?;
    let scope = match &place.source {
        Some(source) => {
            let home: Value = runner
                .call("_resolve_profile_home_for_source", [source])
                .await?;
            let scope = runner.other("gateway.run:_async_profile_runtime_scope");
            scope.later("", [home]).await?
        }
        None => None,
    };
    Ok(Some(Goodbye {
        platform,
        adapter,
        about,
        scope,
    }))
}

async fn tell_chats(runner: &Live<'_>) -> Step<()> {
    let is_restart = is_on(runner, "_restart_requested").await?;
    let (asked, text) = if is_restart {
        let asked = runner.child("_restart_command_source").await?;
        (asked, "gateway.shutdown.notice_restart")
    } else {
        (None, "gateway.shutdown.notice_shutdown")
    };
    let text: Value = runner.function(TEXT, [text]).await?;
    let asked_in = match &asked {
        Some(asked) => {
            let place = async {
                let args: (Value, Value, Value) = (
                    asked.field("platform.value").await?,
                    asked.field("chat_id").await?,
                    asked.field("thread_id").await?,
                );
                runner.function::<Value>(NOTICE_TARGET, args).await
            };
            except(place.await)?.ok()
        }
        None => None,
    };
    let set = runner.other("builtins:set");
    let (notified, delivered) = (set.part_of("", ()).await?, set.part_of("", ()).await?);
    // This counts the restart. A home channel with an open answer must not hear more than the others.
    let skip_reason: Value = runner
        .call("_home_shutdown_broadcast_skip_reason", ())
        .await?;
    let muted = muted_homes(runner).await?;
    let running = runner.part_of("_snapshot_running_agents", ()).await?;
    let running: Vec<Value> = runner.function("builtins:list", [running]).await?;
    for key in running {
        let Some(target) = runner.make("_shutdown_notification_target", [key]).await? else {
            continue;
        };
        let place = Place::of(&target).await?;
        if muted.contains(&place.key) {
            notified.call::<Value>("add", [&place.key]).await?;
            continue;
        }
        if notified.call("__contains__", [&place.key]).await? {
            continue;
        }
        let is_asked_here = asked_in.as_ref() == Some(&place.key);
        let asked_here = asked.as_ref().filter(|_| is_asked_here);
        let goodbye = goodbye(runner, &place, asked_here);
        let goodbye = match except(goodbye.await)? {
            Ok(Some(goodbye)) => goodbye,
            Ok(None) => continue,
            Err(error) => {
                let app = text_of(runner, &place.app).await?;
                let chat = text_of(runner, &place.chat).await?;
                let error = error.text();
                tracing::debug!("Failed to send shutdown notification to {app}:{chat}: {error}");
                continue;
            }
        };
        let known = json!({
            "self": runner, "msg": text, "notified": notified, "delivered": delivered, "adapter": goodbye.adapter,
            "chat_id": place.chat, "platform_str": place.app, "metadata": goodbye.about, "dedup_key": place.key,
        });
        let send = runner.callback(SEND_TO_CHAT, known, &[]).await?;
        // A user who asked for the restart in this chat gets the answer to it, also when warnings are off.
        let named = json!({"platform": goodbye.platform, "diagnostic": !is_asked_here});
        let present = runner.other(PRESENT);
        let present = present.call_named::<Value>("", [send], named);
        let is_shown = match &goodbye.scope {
            Some(scope) => scope.hold("", present).await?,
            None => present.await?,
        };
        if !is_true(&is_shown) {
            // The home channel can be the same chat. It stays quiet then too.
            notified.call::<Value>("add", [&place.key]).await?;
        }
    }
    runner
        .call_named::<Value>(
            "_notify_home_channels_of_shutdown",
            (text, notified, delivered),
            json!({"skip_reason": skip_reason}),
        )
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_is_another_place_than_its_chat() {
        let place = |chat, thread| key("telegram".into(), &chat, &thread);
        let whole = Some(json!({"$tuple": ["telegram", "42", null]}));
        assert_eq!(place(json!(42), json!(null)), whole);
        assert_eq!(place(json!("42"), json!("")), whole);
        let thread = Some(json!({"$tuple": ["telegram", "42", "7"]}));
        assert_eq!(place(json!(42), json!(7)), thread);
    }

    #[test]
    fn only_a_user_of_telegram_has_a_number_above_zero() {
        assert!(is_private_chat("42"));
        assert!(!is_private_chat("-10042"));
        assert!(!is_private_chat("general"));
    }

    #[test]
    fn a_text_for_the_log_gets_its_parts() {
        assert_eq!(filled("to %s:%s: %s", &["a", "b", "c"]), "to a:b: c");
    }
}
