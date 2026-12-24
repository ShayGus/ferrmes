//! The regular work of the gateway that keeps the disk from getting full. It is `gateway/run_housekeeping_disk.py` of
//! Hermes.
//!
//! When the disk is nearly full, the gateway asks in the home chat of each profile whether it may delete old chats. It
//! asks once in some days, and never again after an answer. A thread of its own does the work here.

use std::path::PathBuf;

use serde_json::{Value, json};

use super::{
    homes::as_path,
    objects::{pairs, things},
};
use crate::gateway::{
    commands::step::{Step, reason},
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{HermesPath, Items, is_word},
    },
};

const CHORE: &str = "gateway.run:_housekeeping_chore";
const ONE: &str = "gateway.run_housekeeping_disk:housekeeping_media_caches.<locals>._one";
const SEND: &str = "gateway.run_housekeeping_disk:_post.<locals>._send";
const POST: &str = "gateway.run_housekeeping_disk:_post";
const TOLD: &str = "gateway.run_housekeeping_disk:_LOCAL_NOTIFIED";
const HOME: &str = "hermes_constants:get_routing_process_hermes_home";
const ADVISOR: &str = "hermes_cli.prune_advisor";
/// The folders with old files, and the function of Hermes that cleans each one.
const CACHES: [(&str, &str); 9] = [
    ("Image", "gateway.platforms.base:cleanup_image_cache"),
    ("Document", "gateway.platforms.base:cleanup_document_cache"),
    ("Audio", "gateway.platforms.base:cleanup_audio_cache"),
    ("Video", "gateway.platforms.base:cleanup_video_cache"),
    (
        "Screenshot",
        "gateway.platforms.base:cleanup_screenshot_cache",
    ),
    (RESULTS, "tools.results:cleanup_spillover_cache"),
    (
        "Terminal temp",
        "terminal_backends.local:cleanup_terminal_temp_cache",
    ),
    ("Bot DM", "bots.dm_delivery:cleanup_bot_dm_cache"),
    ("Bot relay", "bots.relay:cleanup_bot_relay_artifacts"),
];
/// Long results of tools. They stay as long as their chat.
const RESULTS: &str = "Spillover";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_housekeeping_disk:housekeeping_media_caches",
        |call| async {
            let chore = Live::name(call, CHORE);
            for (name, clean) in CACHES {
                let known = json!({"name": name, "clean": chore.other(clean).part("").await?});
                let one = chore.callback(ONE, known, &[]).await?;
                chore
                    .call::<Value>("", (format!("{name} cache cleanup"), one))
                    .await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    inner!(ONE, |call, name: String| async {
        let clean = Live::argument(call, "clean");
        let hours = "agent.provider_media:MEDIA_CACHE_MAX_AGE_HOURS";
        let hours: Value = if name == RESULTS {
            Value::Null
        } else {
            clean.other(hours).field("").await?
        };
        let count: Value = clean
            .call_named("", (), json!({"max_age_hours": hours}))
            .await?;
        if is_true(&count) {
            tracing::info!("{name} cache cleanup: removed {count} stale file(s)");
        }
        Ok::<_, HermesError>(())
    }),
    flow!(
        "gateway.run_housekeeping_disk:housekeeping_paste_sweep",
        |call| async {
            let sweep = Live::name(call, "hermes_cli.debug:_sweep_expired_pastes");
            let Items(done): Items<i64> = sweep.call("", ()).await?;
            if let [deleted, left] = done[..]
                && deleted != 0
            {
                tracing::info!("Paste sweep: deleted {deleted} expired paste(s), {left} pending");
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "gateway.run_housekeeping_disk:housekeeping_settled_results",
        |call| async {
            let chore = Live::name(call, CHORE);
            let open = chore.other("persistence_assembly:live_stores");
            let scope = open.open("", (), json!({})).await?;
            let work = async {
                for store in things(&scope.object()?).await? {
                    let clean = store.part("maintenance.compact_settled_results").await?;
                    chore
                        .call::<Value>("", ("Settled result compaction", clean))
                        .await?;
                }
                Ok(())
            };
            let done = work.await;
            scope.leave(done).await
        }
    ),
    flow!(
        "gateway.run_housekeeping_disk:housekeeping_scratch_prune",
        |call| async {
            let near = Live::name(call, HOME);
            let mut homes = vec![near.call::<HermesPath>("", ()).await?.path];
            if let Some(runner) = Live::optional(call, "runner")
                && let Some(settings) = runner.child("config").await?
            {
                homes.extend(profile_homes(&settings).await?);
            }
            let clean = near.other("hermes_constants:prune_scratch_dir_if_due");
            let mut done: Vec<PathBuf> = Vec::new();
            for home in homes {
                let folder = home.join("cache/scratch");
                if done.contains(&home) {
                    continue;
                }
                // A new folder here would be new work for each profile, so only a folder that exists counts.
                let how = json!({"running_service": true});
                if folder.is_dir() && is_true(&clean.call_named("", [as_path(folder)], how).await?)
                {
                    let home = home.display();
                    tracing::info!("Scratch prune: started the idle pass for {home}");
                }
                done.push(home);
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!("gateway.run_housekeeping_disk:tend_reserve", |call| async {
        let near = Live::name(call, "storage_space:release_reserve_if_full");
        if is_true(&near.call("", ()).await?) {
            let text = "storage_user_copy:reserve_release_notice";
            let text: String = near.function(text, ()).await?;
            tracing::warn!("{text}");
            return Ok(());
        }
        let keep = async {
            let size = "hermes_cli.resource_limits:configured_disk_reserve_mb";
            let size: Value = near.function(size, ()).await?;
            near.function::<Value>("storage_space:ensure_reserve", [size])
                .await
        };
        match keep.await {
            Err(error) if error.class_name() == "ConfigBackendUnavailable" => {
                tracing::debug!("Disk reserve: config backend unavailable");
                Ok(())
            }
            done => done.map(|_| ()),
        }
    }),
    flow!(
        "gateway.run_housekeeping_disk:maybe_post_auto_prune_prompt",
        |call| async {
            let runner = Live::optional(call, "runner");
            let (Some(runner), Some(events)) = (runner, Live::optional(call, "loop")) else {
                return Ok(());
            };
            ask_everywhere(&runner, &events).await
        }
    ),
    flow!(
        "gateway.run_housekeeping_disk:publish_local_auto_prune_notice",
        |call| async { tell_viewer(&Live::argument(call, "authority")).await }
    ),
    flow!(
        "gateway.run_housekeeping_disk:clear_local_auto_prune_notice",
        |call| async {
            let source = Live::argument(call, "source");
            let app: Option<Value> = source.known_field("platform").await?;
            if !app.is_some_and(|app| is_word(&app, "local")) {
                return Ok(());
            }
            let owner = "gateway.session_authorities:active_authority";
            let Some(owner) = source.made_by(owner, [source.given("runner")]).await? else {
                return Ok(());
            };
            let chat: Value = source.field("chat_id").await?;
            let Some(live) = owner.make("sessions.get", [&chat]).await? else {
                return Ok(());
            };
            let key: Value = source
                .other(&format!("{ADVISOR}:NOTICE_KEY"))
                .field("")
                .await?;
            let kind = json!({"event_type": "notification.clear"});
            live.call_named::<Value>("event_stream.publish", (chat, json!({"key": key})), kind)
                .await?;
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        POST,
        |call, profile: Option<String>, home: HermesPath| async {
            let runner = Live::argument(call, "runner");
            let work = post(&runner, profile.as_deref());
            if profile.is_none() {
                return work.await;
            }
            let scope = runner.other("gateway.run:_async_profile_runtime_scope");
            scope.within("", [home], work).await
        }
    ),
    flow!(SEND, |call, message: String| async {
        let runner = Live::argument(call, "runner");
        let given = |name: &str| runner.given(name);
        let failed = "Auto-prune prompt failed for %s:%s: %s";
        let args = (
            given("platform"),
            given("home_ch"),
            given("transport"),
            message,
            failed,
        );
        let is_sent: Value = runner.call("_send_home_channel_message", args).await?;
        given("sent").call::<Value>("append", [is_sent]).await?;
        Ok::<_, HermesError>(())
    }),
];

/// The homes of the profiles that a gateway for many profiles serves.
async fn profile_homes(settings: &Live<'_>) -> Step<Vec<PathBuf>> {
    let is_many: Option<Value> = settings.known_field("multiplex_profiles").await?;
    if !is_many.is_some_and(|is_many| is_true(&is_many)) {
        return Ok(Vec::new());
    }
    let homes = settings.other("gateway.run:_multiplex_profile_homes");
    let homes = homes.part_of("", [settings]).await?;
    let mut found = Vec::new();
    for profile in things(&homes).await? {
        found.push(path_of(&profile, 1).await?);
    }
    Ok(found)
}

/// `Path(value)` for a thing of a tuple. It is a text or a path.
async fn path_of(group: &Live<'_>, index: usize) -> Step<PathBuf> {
    let path = group.item(index).await?;
    let HermesPath { path } = group.function("pathlib:Path", [path]).await?;
    Ok(path)
}

/// Asks each profile that has a home chat, a disk that is nearly full and no answer yet.
async fn ask_everywhere(runner: &Live<'_>, events: &Live<'_>) -> Step<()> {
    let mut reachable: Vec<Option<String>> = Vec::new();
    for way in things(
        &runner
            .part_of("_served_home_channel_transports", ())
            .await?,
    )
    .await?
    {
        reachable.push(way.value(0).await?);
    }
    let own: HermesPath = runner.function(HOME, ()).await?;
    let mut homes = vec![(None, own.path)];
    if let Some(profiles) = runner.child("_served_profile_homes").await? {
        for (name, home) in pairs(&profiles).await? {
            let HermesPath { path } = runner.function("pathlib:Path", [home]).await?;
            homes.push((name.as_str().map(ToOwned::to_owned), path));
        }
    }
    let advisor = |name: &str| runner.other(&format!("{ADVISOR}:{name}"));
    for (profile, home) in homes {
        let home = as_path(home);
        if !reachable.contains(&profile) || advisor("should_ask").make("", [&home]).await?.is_none()
        {
            continue;
        }
        let Some(advice) = advisor("advise").make("", [&home]).await? else {
            continue;
        };
        let work = runner
            .other(POST)
            .later("", (runner, &profile, &home, advice))
            .await?;
        let about = json!({
            "logger": runner.other("gateway.run_housekeeping_disk:logger"),
            "log_message": "Auto-prune prompt scheduling error",
        });
        let run = runner.other("agent.async_utils:safe_schedule_threadsafe");
        let Some(sent) = run.later_named("", (work, events), about).await? else {
            continue;
        };
        // A question that nobody got counts as not asked.
        if is_true(
            &sent
                .call_named("result", (), json!({"timeout": 60}))
                .await?,
        ) {
            advisor("snooze").call::<Value>("", [home]).await?;
        }
    }
    Ok(())
}

/// Shows the question to a person who opens a chat of this computer in the terminal app or in the Desktop app.
async fn tell_viewer(authority: &Live<'_>) -> Step<()> {
    let reference = authority.given("ref");
    let id: Value = reference.field("session_id").await?;
    let Some(live) = authority.make("sessions.get", [&id]).await? else {
        return Ok(());
    };
    let Some(source) = live.child("source").await? else {
        return Ok(());
    };
    if !is_word(&source.field("platform").await?, "local") {
        return Ok(());
    }
    let runner = authority.child("runner").await?;
    let policy = authority.other("gateway.session_policy:policy_for_source");
    let policy = match policy.make("", (runner, &source)).await {
        // The next viewer can see it.
        Err(error) if reason(&error).is_some() => return Ok(()),
        policy => policy?,
    };
    let Some(policy) = policy else {
        return Ok(());
    };
    let kind: Value = policy.field("source").await?;
    if !["tui", "gui"].iter().any(|word| is_word(&kind, word)) {
        return Ok(());
    }
    let store = "gateway.session_persistence:authority_persistence";
    let Some(store) = authority.made_by(store, [authority]).await? else {
        return Ok(());
    };
    let home: HermesPath = store.field("scope.profile_dir").await?;
    let advisor = |name: &str| authority.other(&format!("{ADVISOR}:{name}"));
    let told = authority.other(TOLD);
    if !is_true(&advisor("notice_due").call("", (&home, &told)).await?) {
        return Ok(());
    }
    // Two viewers at the same time make only one estimate.
    let key = home.path.display().to_string();
    let now: f64 = authority.function("time:time", ()).await?;
    told.put("", &key, now).await?;
    let advice = authority
        .other("asyncio:to_thread")
        .make("", (advisor("advise"), &home))
        .await?;
    let mut is_shown = false;
    if let Some(advice) = advice
        // Somebody can have answered in the meantime.
        && advisor("should_ask").make("", [&home]).await?.is_some()
    {
        let content = advisor("notice_payload").part_of("", [advice]).await?;
        let kind = json!({"event_type": "notification.show"});
        let show = live.call_named("event_stream.publish", (id, content), kind);
        is_shown = is_true(&show.await?);
    }
    if !is_shown {
        told.call::<Value>("pop", (key, ())).await?;
    }
    Ok(())
}

/// Sends the question to the home chats of this profile. Returns whether one of them got it.
async fn post(runner: &Live<'_>, profile: Option<&str>) -> Step<bool> {
    let mut is_sent = false;
    for way in things(
        &runner
            .part_of("_served_home_channel_transports", ())
            .await?,
    )
    .await?
    {
        if way.value::<Option<String>>(0).await?.as_deref() != profile {
            continue;
        }
        let (platform, home, transport) =
            (way.item(1).await?, way.item(3).await?, way.item(4).await?);
        let adapter = match &transport {
            Some(transport) => transport.child("adapter").await?,
            None => None,
        };
        let prefix = match adapter {
            Some(adapter) => adapter.known_field::<Value>("typed_command_prefix").await?,
            None => None,
        };
        let lines: Vec<String> = runner
            .other(&format!("{ADVISOR}:advice_lines"))
            .call_named(
                "",
                [runner.given("advice")],
                json!({"command_prefix": prefix.unwrap_or_else(|| "/".into())}),
            )
            .await?;
        let answers = runner.other("builtins:list").part_of("", ()).await?;
        let known = json!({
            "runner": runner, "platform": platform, "home_ch": home, "transport": transport,
            "message": format!("⚠ {}", lines.join("\n")), "sent": answers,
        });
        let send = runner.callback(SEND, known, &[]).await?;
        let present = runner.other("gateway.warning_notifications:present_notification");
        present
            .call_named::<Value>("", [send], json!({"platform": platform}))
            .await?;
        is_sent |= answers.field::<Vec<Value>>("").await?.iter().any(is_true);
    }
    Ok(is_sent)
}
