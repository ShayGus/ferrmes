//! The messages of the gateway itself to the home chats of all profiles: "the gateway is back", and "the gateway
//! cannot save the chats". It is the first part of `gateway/run_notifications.py` of Hermes.

use serde_json::{Value, json};

use super::{
    Result, caught,
    objects::{error_of, is_refused, shown, translated},
    restart::{read_json, read_text, remove},
    values::is_true,
};
use crate::rules::{
    HermesError, Rule,
    live::Live,
    values::{HermesPath, Object, Set, Tuple},
};

/// The chat of a message: the app, the chat and the topic.
type Target = Tuple<(String, String, Option<String>)>;

const SEND_WARNING: &str = "gateway.run_notifications:GatewayNotificationsMixin._send_session_db_warning_notifications.\
                            <locals>.<lambda>";

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.run_notifications:_served_notice_target_key",
        &[],
        |_call,
         profile: Option<String>,
         platform_value: String,
         chat_id: Value,
         thread_id: Value| {
            target_of(profile.as_deref(), &platform_value, &chat_id, &thread_id)
        }
    ),
    flow!(
        "gateway.run_notifications:_safe_delivery_transport",
        &[],
        |call, profile: Option<String>| async {
            let platform = Live::argument(call, "platform");
            let place = (
                &platform,
                Live::argument(call, "config"),
                Live::argument(call, "adapters"),
            );
            let find = "gateway.delivery:resolve_delivery_transport";
            match caught(platform.made_by(find, place).await)? {
                Ok(transport) => Ok(transport),
                Err(error) => {
                    // The other profiles still get their messages.
                    let profile = profile.filter(|name| !name.is_empty());
                    let profile = profile.map_or_default(|name| name + ":");
                    let app: Option<Value> = platform.known_field("value").await?;
                    let app = shown(&app.unwrap_or_default());
                    let error = error.text();
                    tracing::debug!(
                        "Home-channel transport unavailable for {profile}{app}: {error}"
                    );
                    Ok(None)
                }
            }
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._deliver_platform_notice",
        &[],
        |call, content: Value| async {
            let this = Live::argument(call, "self");
            notice(&this, &Live::argument(call, "source"), &content).await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._home_channel_transports",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let (config, adapters) = (this.part("config").await?, this.child("adapters").await?);
            let homes = homes_of(&config, adapters.as_ref(), None).await?;
            let homes = homes.into_iter().map(|home: Home<'_>| Tuple {
                items: (home.platform, home.settings, home.chat, home.transport),
            });
            call.give_all(homes.collect::<Vec<_>>()).await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._served_home_channel_configs",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let mut all = Vec::new();
            let mut add = |profile: Option<Value>, apps: Vec<(Live<'_>, Live<'_>)>| {
                all.extend(apps.into_iter().map(|(platform, settings)| Tuple {
                    items: (json!(profile), json!(platform), json!(settings)),
                }));
            };
            add(None, apps_of(&this.part("config").await?).await?);
            for (profile, config) in profiles_of(&this).await? {
                add(Some(profile), apps_of(&config).await?);
            }
            call.give_all(all).await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._served_home_channel_transports",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let mut all = Vec::new();
            for home in this
                .part_of("_home_channel_transports", ())
                .await?
                .items()
                .await?
            {
                let part = async |index| home.item(index).await;
                let items = (
                    Value::Null,
                    json!(part(0).await?),
                    json!(part(1).await?),
                    json!(part(2).await?),
                    json!(part(3).await?),
                );
                all.push(Tuple { items });
            }
            for (profile, config) in profiles_of(&this).await? {
                let adapters = match this.child("_profile_adapters").await? {
                    Some(all) => all.make("get", [&profile]).await?,
                    None => None,
                };
                for home in homes_of(&config, adapters.as_ref(), Some(&profile)).await? {
                    let items = (
                        profile.clone(),
                        json!(home.platform),
                        json!(home.settings),
                        json!(home.chat),
                        json!(home.transport),
                    );
                    all.push(Tuple { items });
                }
            }
            call.give_all(all).await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._send_home_channel_message",
        &[],
        |call, message: Value, failure_fmt: String| async {
            let this = Live::argument(call, "self");
            let (platform, home) = (
                Live::argument(call, "platform"),
                Live::argument(call, "home"),
            );
            let transport = Live::argument(call, "transport");
            let sent = send(&this, &platform, &home, &transport, &message).await;
            let error = match caught(sent)? {
                Ok(None) => return Ok(true),
                Ok(Some(error)) => error,
                Err(error) => error.text(),
            };
            let app = shown(&platform.field("value").await?);
            let chat = shown(&home.field("chat_id").await?);
            let mut line = failure_fmt;
            for part in [app, chat, error] {
                line = line.replacen("%s", &part, 1);
            }
            tracing::warn!("{line}");
            Ok(false)
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._replay_pending_planned_restart_notification",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            this.call::<Value>("_note_restart_notice_boot", ()).await?;
            let lock = "_planned_restart_notice_lock";
            if this.child(lock).await?.is_none() {
                let asyncio = this.other("gateway.run_notifications:asyncio");
                this.set(lock, asyncio.make("Lock", ()).await?).await?;
            }
            this.hold(lock, say_back_again(&this)).await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._send_home_channel_startup_notifications",
        &[],
        |call, skip_targets: Option<Set<Target>>| async {
            let told = skip_targets.map_or_default(|told| told.items);
            let items = say_back(&Live::argument(call, "self"), &told).await?;
            Ok(Set {
                items,
                is_frozen: false,
            })
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._send_session_db_warning_notifications",
        &[],
        |call| async { warn_about_storage(&Live::argument(call, "self")).await }
    ),
    inner!(SEND_WARNING, &[], |call| async {
        let message = [
            Object::argument("platform"),
            Object::argument("home"),
            Object::argument("transport"),
            Object::argument("message"),
            Object::argument("failure"),
        ];
        Live::argument(call, "self")
            .later("_send_home_channel_message", message)
            .await
    }),
];

/// The key of a chat, to send each message only once. A profile that is not the main one has its name in front.
fn target_of(profile: Option<&str>, app: &str, chat: &Value, topic: &Value) -> Target {
    let app = profile.map_or_else(|| app.to_owned(), |profile| format!("{profile}:{app}"));
    Tuple {
        items: (app, shown(chat), is_true(topic).then(|| shown(topic))),
    }
}

/// The apps in the settings of one profile.
async fn apps_of<'a>(config: &Live<'a>) -> Result<Vec<(Live<'a>, Live<'a>)>> {
    pairs(&config.part_of("platforms.items", ()).await?).await
}

/// The things of `dictionary.items()`.
async fn pairs<'a>(items: &Live<'a>) -> Result<Vec<(Live<'a>, Live<'a>)>> {
    let mut pairs = Vec::new();
    for item in items.items().await? {
        if let (Some(key), Some(value)) = (item.item(0).await?, item.item(1).await?) {
            pairs.push((key, value));
        }
    }
    Ok(pairs)
}

/// The other profiles that this gateway works for, with their settings.
async fn profiles_of<'a>(this: &Live<'a>) -> Result<Vec<(Value, Live<'a>)>> {
    let mut profiles = Vec::new();
    if let Some(all) = this.child("_profile_configs").await? {
        for (name, config) in pairs(&all.part_of("items", ()).await?).await? {
            profiles.push((name.field("").await?, config));
        }
    }
    Ok(profiles)
}

/// A home chat with a way to send to it.
struct Home<'a> {
    platform: Live<'a>,
    settings: Live<'a>,
    chat: Live<'a>,
    transport: Live<'a>,
}

/// The home chats of one profile that a message can go to now.
async fn homes_of<'a>(
    config: &Live<'a>,
    adapters: Option<&Live<'a>>,
    profile: Option<&Value>,
) -> Result<Vec<Home<'a>>> {
    let find = config.other("gateway.run_notifications:_safe_delivery_transport");
    let mut homes = Vec::new();
    for (platform, settings) in apps_of(config).await? {
        let Some(home) = settings.child("home_channel").await? else {
            continue;
        };
        if !home.is_on("chat_id").await? {
            continue;
        }
        let adapters = adapters.map_or_else(|| json!({}), |adapters| json!(adapters));
        let named = profile.map_or_else(|| json!({}), |profile| json!({"profile": profile}));
        let place = (&platform, config, adapters);
        if let Some(transport) = find.make_named("", place, named).await? {
            homes.push(Home {
                platform,
                settings,
                chat: home,
                transport,
            });
        }
    }
    Ok(homes)
}

/// Sends one message to a home chat. The answer is why it did not go out.
async fn send(
    this: &Live<'_>,
    platform: &Live<'_>,
    home: &Live<'_>,
    transport: &Live<'_>,
    message: &Value,
) -> Result<Option<String>> {
    let chat: Value = home.field("chat_id").await?;
    let topic: Value = home.field("thread_id").await?;
    let adapter = transport.part("adapter").await?;
    let named = json!({"adapter": adapter});
    let place = (platform, &chat, topic);
    let mut metadata: Value = this
        .call_named("_thread_metadata_for_target", place, named)
        .await?;
    let is_relay = transport.is_on("is_relay").await?;
    if is_relay {
        let mut more = metadata.as_object().cloned().unwrap_or_default();
        for name in ["user_id", "scope_id"] {
            let value: Value = home.field(name).await?;
            if is_true(&value) {
                more.insert(name.to_owned(), value);
            }
        }
        metadata = more.into();
    }
    let mark = this.other("gateway.run:_non_conversational_metadata");
    let metadata: Value = mark
        .call_named("", [metadata], json!({"platform": platform}))
        .await?;
    let chat = shown(&chat);
    let result = if is_relay || !metadata.is_null() {
        let named = json!({"metadata": metadata});
        transport
            .make_named("send", (platform, chat, message), named)
            .await?
    } else {
        adapter.make("send", (chat, message)).await?
    };
    match result {
        Some(result) if is_refused(Some(&result)).await? => error_of(&result).await.map(Some),
        _ => Ok(None),
    }
}

/// Sends a note to a person in a chat, such as a note about the setup. Slack can show it to this person alone.
async fn notice(this: &Live<'_>, source: &Live<'_>, text: &Value) -> Result<()> {
    let may_send = this.other("gateway.bot_peer_notices:automatic_notices_allowed");
    if !may_send.says("", [source]).await? {
        return Ok(());
    }
    let Some(adapter) = this.make("_delivery_adapter_for", [source]).await? else {
        return Ok(());
    };
    let config = this.child("config").await?;
    let chat: Value = source.known_field("chat_id").await?.unwrap_or_default();
    let app: Value = source.known_field("platform").await?.unwrap_or_default();
    if let Some(config) = &config
        && app["v"] == "slack"
    {
        let is_ignored = this.other("gateway.run:_is_slack_ignored_channel");
        if is_ignored.says("", (config, &chat, &adapter)).await? {
            let chat = shown(&chat);
            tracing::info!("Skipping Slack platform notice for configured ignored channel {chat}");
            return Ok(());
        }
    }
    // The adapter has the settings of its own profile. The ones of the gateway belong to the main profile.
    let own = match adapter.child("config.extra").await? {
        Some(own) if own.is_one_of(&["builtins:dict"]).await? => Some(own),
        _ => None,
    };
    let way = "notice_delivery";
    let way: Value = if let Some(own) = own
        && own.says("__contains__", [way]).await?
    {
        let clean = this.other("gateway.config:_normalize_choice");
        let ways = Set {
            items: vec!["public", "private"],
            is_frozen: false,
        };
        let way: Value = own.call("get", [way]).await?;
        clean.call("", (way, ways, "public")).await?
    } else {
        let known = match &config {
            Some(config) => config.child("get_notice_delivery").await?,
            None => None,
        };
        match known {
            Some(known) => known.call("", [app.clone()]).await?,
            None => "public".into(),
        }
    };
    let metadata: Value = this.call("_thread_metadata_for_source", [source]).await?;
    let metadata = json!({"metadata": metadata});
    if way == "private" && source.is_on("user_id").await? {
        let person: Value = source.field("user_id").await?;
        let sent = async {
            let message = (&chat, person, text);
            let sent = adapter.make_named("send_private_notice", message, metadata.clone());
            match sent.await? {
                Some(sent) => sent.is_on("success").await,
                None => Ok(false),
            }
        };
        match caught(sent.await)? {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(_) => {
                let app = source.function::<String>("builtins:str", [app]).await?;
                tracing::debug!("[{app}] send_private_notice failed, falling back to public");
            }
        }
    }
    let sent = adapter.make_named("send", (&chat, text), metadata);
    sent.await.map(drop)
}

/// Says "the gateway is back" to the home chats that still wait for it after a planned restart. The note about the
/// restart goes away when all of them have the message.
async fn say_back_again(this: &Live<'_>) -> Result<()> {
    let note = this.other("gateway.run:_planned_restart_notification_path");
    let HermesPath { path } = note.call("", ()).await?;
    if !path.exists() {
        return Ok(());
    }
    let work = async {
        let note = read_json(&read_text(&path)?)?;
        let Value::Object(mut note) = note else {
            return Err(HermesError::new(
                "builtins:AttributeError",
                "the note is no dictionary",
            ));
        };
        let mut told = Vec::new();
        for target in note
            .get("delivered_targets")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let target = serde_json::from_value(target.clone());
            let target = target
                .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))?;
            told.push(Tuple { items: target });
        }
        // From the settings, and not from the apps that work now: a chat that is not in the settings any more must
        // not keep the note for ever.
        let mut owed = Vec::new();
        for item in this
            .part_of("_served_home_channel_configs", ())
            .await?
            .items()
            .await?
        {
            let (Some(platform), Some(settings)) = (item.item(1).await?, item.item(2).await?)
            else {
                continue;
            };
            let Some(home) = settings.child("home_channel").await? else {
                continue;
            };
            if home.is_on("chat_id").await?
                && settings.is_on("gateway_restart_notification").await?
            {
                let profile: Option<String> = item.value(0).await?;
                owed.push(target_for(profile.as_deref(), &platform, &home).await?);
            }
        }
        let named = json!({"skip_targets": Set { items: told.clone(), is_frozen: false }});
        let more: Set<Target> = this
            .call_named("_send_home_channel_startup_notifications", (), named)
            .await?;
        for target in more.items {
            if !told.contains(&target) {
                told.push(target);
            }
        }
        if owed.iter().all(|target| told.contains(target)) {
            return remove(&path);
        }
        let told: Vec<_> = told.into_iter().map(|target| target.items).collect();
        note.insert("delivered_targets".to_owned(), json!(told));
        let save = this.other("utils:atomic_json_write");
        let path = HermesPath { path: path.clone() };
        save.call_named::<Value>("", (path, note), json!({"indent": null}))
            .await
            .map(drop)
    };
    if caught(work.await)?.is_err() {
        tracing::warn!("Planned-restart notification remains pending");
    }
    Ok(())
}

async fn target_for(profile: Option<&str>, platform: &Live<'_>, home: &Live<'_>) -> Result<Target> {
    let app: String = platform.field("value").await?;
    let chat: Value = home.field("chat_id").await?;
    let topic: Value = home.field("thread_id").await?;
    Ok(target_of(profile, &app, &chat, &topic))
}

/// The chat without the profile, because two profiles can have the same chat. It is
/// `gateway.run_shutdown:_delivery_target_key` of Hermes.
async fn chat_for(profile: Option<&str>, platform: &Live<'_>, home: &Live<'_>) -> Result<Target> {
    let app: String = platform.field("value").await?;
    let chat: Value = home.field("chat_id").await?;
    let topic: Value = home.field("thread_id").await?;
    let key = platform.other("gateway.run_shutdown:_delivery_target_key");
    key.call_named("", (app, chat, topic), json!({"profile": profile}))
        .await
}

/// Says "the gateway is back" to the home chats of all profiles, once for each chat. The answer is the chats that
/// have the message.
async fn say_back(this: &Live<'_>, told: &[Target]) -> Result<Vec<Target>> {
    let message = translated(this, "gateway.startup.online", json!({})).await?;
    let mut homes = Vec::new();
    let mut told_chats = Vec::new();
    for item in this
        .part_of("_served_home_channel_transports", ())
        .await?
        .items()
        .await?
    {
        let profile: Option<String> = item.value(0).await?;
        let (Some(platform), Some(settings), Some(home), Some(transport)) = (
            item.item(1).await?,
            item.item(2).await?,
            item.item(3).await?,
            item.item(4).await?,
        ) else {
            continue;
        };
        let target = target_for(profile.as_deref(), &platform, &home).await?;
        let chat = chat_for(profile.as_deref(), &platform, &home).await?;
        if told.contains(&target) {
            told_chats.push(chat.clone());
        }
        homes.push((target, chat, platform, settings, home, transport));
    }
    let mut done = Vec::new();
    for (target, chat, platform, settings, home, transport) in homes {
        let app = target
            .items
            .0
            .rsplit(':')
            .next()
            .unwrap_or_default()
            .to_owned();
        if !settings.is_on("gateway_restart_notification").await? {
            tracing::info!(
                "Home-channel startup notification suppressed: {app} has gateway_restart_notification=false"
            );
            continue;
        }
        if told.contains(&target) || done.contains(&target) {
            continue;
        }
        if told_chats.contains(&chat) {
            done.push(target);
            continue;
        }
        let failure = "Home-channel startup notification failed for %s:%s: %s";
        let to = (&platform, &home, &transport, &message, failure);
        if this.says("_send_home_channel_message", to).await? {
            told_chats.push(chat);
            let chat = &target.items.1;
            tracing::info!("Sent home-channel startup notification to {app}:{chat}");
            done.push(target);
        }
    }
    Ok(done)
}

/// Tells all home chats that the gateway cannot save the chats. Without this message, `/resume` and the search
/// simply find nothing.
async fn warn_about_storage(this: &Live<'_>) -> Result<()> {
    let name = "_session_db_init_error";
    let Some(mut error) = this.child(name).await? else {
        return Ok(());
    };
    if !error.is_true().await? {
        return Ok(());
    }
    // A database that another program held at the start often works again a moment later.
    if this.child("_session_db_handle_cache").await?.is_some() {
        this.call::<Value>("_open_session_db_for_active_scope", ())
            .await?;
        match this.child(name).await? {
            Some(now) if now.is_true().await? => error = now,
            _ => {
                tracing::info!(
                    "state.db recovered before the home-channel warning went out; not broadcasting"
                );
                return Ok(());
            }
        }
    }
    let cause: Value = this
        .function("storage_errors:classify_persistence_error", [&error])
        .await?;
    // The person copies the command, so it names the profile.
    let profile: Value = this
        .function("hermes_constants:profile_cli_selector", ())
        .await?;
    let message = match cause.as_str() {
        Some("corrupt") => {
            let scope = this
                .made_by("persistence_assembly:profile_scope", ())
                .await?;
            let database = this
                .made_by("persistence_assembly:store_location", [scope])
                .await?;
            let root: HermesPath = this
                .function("hermes_constants:get_default_hermes_root", ())
                .await?;
            let backups = HermesPath {
                path: root.path.join("backups"),
            };
            let values = json!({
                "profile_arg": profile, "db_path": database, "backups_dir": backups,
            });
            translated(this, "gateway.startup.db_corrupt", values).await?
        }
        // Only the search is broken. The advice for a broken database would do harm here.
        Some("fts_index") => {
            let values = json!({"profile_arg": profile});
            translated(this, "gateway.startup.db_fts_corrupt", values).await?
        }
        _ => {
            let failure = this.other("storage_user_copy:describe_storage_failure");
            let failure = failure.part_of("", [&error]).await?;
            let mut action: Value = failure.field("action").await?;
            let cause: Value = failure.field("cause").await?;
            let ends_alone = "gateway.run_notifications:_SELF_CLEARING_STORAGE_CAUSES";
            if !this.other(ends_alone).says("__contains__", [cause]).await? {
                let values = json!({"action": action, "profile_arg": profile});
                action = translated(this, "gateway.startup.db_then_restart", values)
                    .await?
                    .into();
            }
            let values = json!({"cause": failure.field::<Value>("gloss").await?, "action": action});
            translated(this, "gateway.startup.db_unavailable", values).await?
        }
    };
    let error: String = this.function("builtins:str", [error]).await?;
    tracing::warn!("Broadcasting state.db failure warning to home channels: {error}");
    let present = this.other("gateway.warning_notifications:present_notification");
    for item in this
        .part_of("_home_channel_transports", ())
        .await?
        .items()
        .await?
    {
        let platform = item.item(0).await?;
        let known = json!({
            "self": this,
            "platform": platform,
            "home": item.item(2).await?,
            "transport": item.item(3).await?,
            "message": message,
            "failure": "state.db warning notification failed for %s:%s: %s",
        });
        let work = this.callback(SEND_WARNING, known, &[]).await?;
        present
            .call_named::<Value>("", [work], json!({"platform": platform}))
            .await?;
    }
    Ok(())
}
