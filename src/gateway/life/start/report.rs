//! What the gateway writes into its log at the start, and the check that not everybody can write to the bot.

use serde_json::{Value, json};

use super::{
    PLATFORM, TO_THREAD, WRITE_STATE, method,
    objects::{is_on, pairs, text_of, things},
    quiet,
};
use crate::gateway::{
    access::settings::as_float,
    commands::step::{Step, each, except},
    python::{is_true, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Items, Tuple, is_word},
    },
};

const GETENV: &str = "gateway.run_startup:os.getenv";
/// The words for yes in a variable.
const YES: [&str; 3] = ["true", "1", "yes"];

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    flow!("gateway.run_startup:_own_policy_envs", |call| async {
        let platform = Live::argument(call, "platform");
        let app: Value = platform.field("value").await?;
        let entry = platform
            .made_by("gateway.platform_registry:platform_registry.get", [&app])
            .await?;
        let field = platform.other("gateway.platform_env:authz_field");
        let own: Option<Items<Value>> = field.call("", (&app, "own_policy_env", &entry)).await?;
        let Some(mut own) = own.map(|own| own.0).filter(|own| !own.is_empty()) else {
            return Ok(None);
        };
        own.push(field.call("", (&app, "allow_all_env", &entry)).await?);
        Ok::<_, HermesError>(Some(Tuple { items: own }))
    }),
    flow!(
        "gateway.run_startup:GatewayStartupMixin._log_agent_budget",
        |call| async {
            let near = Live::name(call, GETENV);
            let given: Value = near.call("", ["HERMES_MAX_ITERATIONS"]).await?;
            let limit = "hermes_cli.config:resolve_turn_limit";
            let limit: Value = near.function(limit, [given]).await?;
            let endless = near.other("hermes_cli.config:TURN_LIMIT_UNLIMITED");
            let limit = if limit == endless.field::<Value>("").await? {
                "unlimited".to_owned()
            } else {
                str_of(&limit)
            };
            tracing::info!(
                "Agent budget: max_iterations={limit} (agent.max_turns from config.yaml, else the \
                 HERMES_MAX_ITERATIONS bridge)"
            );
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_log_startup_environment",
        |runner| async { report(runner).await }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_log_retired_session_reset",
        |runner| async {
            let text = "retired session_reset check failed";
            quiet(runner, "debug", text, warn_of_old_resets(runner)).await?;
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_log_systemd_timing_alignment",
        |runner| async {
            if let Err(error) = except(warn_of_short_stop(runner).await)? {
                let error = error.text();
                tracing::debug!("check_systemd_timing_alignment failed: {error}");
            }
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_check_access_policy",
        |runner| async {
            let names = async |name: &str| {
                let names: Items<String> = runner.field(name).await?;
                Ok::<_, HermesError>(names.0)
            };
            let mut allowed = names("_BUILTIN_ALLOWED_USERS_VARS").await?;
            let mut open = vec!["GATEWAY_ALLOW_ALL_USERS".to_owned()];
            open.extend(names("_BUILTIN_ALLOW_ALL_VARS").await?);
            // When the plugins cannot say their names, the other names still count.
            except(add_plugins(runner, &mut allowed, &mut open).await)?.ok();
            if has_chat_app(runner).await? && !is_closed(runner, allowed, open).await? {
                tracing::warn!(
                    "No env user allowlists configured. Messaging platforms default to pairing/allowlist policies and \
                 will deny unknown senders unless you configure platform allowlists (e.g., \
                 TELEGRAM_ALLOWED_USERS=your_id) or explicitly opt in with GATEWAY_ALLOW_ALL_USERS=true plus \
                 dm_policy/group_policy: open on the platform."
                );
            }
            let settings = runner.child("config").await?;
            let reason = "gateway.run:_own_policy_open_startup_violation";
            let reason: Option<String> = runner.function(reason, [settings]).await?;
            let Some(reason) = reason.filter(|reason| !reason.is_empty()) else {
                return Ok(false);
            };
            let app = reason.split(':').next().unwrap_or_default();
            let platform = runner.other(PLATFORM).part_of("", [app]).await?;
            let own = "gateway.run_startup:_own_policy_envs";
            let own: Option<Items<Option<String>>> = runner.function(own, [platform]).await?;
            let name = own.and_then(|own| own.0.into_iter().nth(2).flatten());
            let name = name
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| "a platform allow-all flag".to_owned());
            tracing::error!(
                "Refusing to start: {app} has dm_policy/group_policy set to 'open' but neither GATEWAY_ALLOW_ALL_USERS \
             nor {name} is enabled."
            );
            let state = json!({"gateway_state": "startup_failed", "exit_reason": reason});
            runner
                .other(WRITE_STATE)
                .call_named::<Value>("", (), state)
                .await?;
            runner
                .call::<Value>("_request_clean_exit", [reason])
                .await?;
            Ok::<_, HermesError>(true)
        }
    ),
];

/// The names of the variables that the plugins for chat apps read.
async fn add_plugins(
    runner: &Live<'_>,
    allowed: &mut Vec<String>,
    open: &mut Vec<String>,
) -> Step<()> {
    let registry = runner.other("gateway.platform_registry:platform_registry");
    let mut entries = things(&registry.part_of("loaded_entries", ()).await?).await?;
    // The gateway loads no plugin only to read its name of a variable.
    for (app, about) in pairs(&runner.part("config.platforms").await?).await? {
        if let Some(about) = about
            && is_on(&about, "enabled").await?
        {
            let word = super::word_of(runner, &app).await?;
            entries.extend(registry.make("get", [word]).await?);
        }
    }
    let (mut more_allowed, mut more_open) = (Vec::new(), Vec::new());
    for entry in entries {
        if entry.field::<Value>("source").await? != "plugin" {
            continue;
        }
        let name: Option<String> = entry.field("allowed_users_env").await?;
        more_allowed.extend(name.filter(|name| !name.is_empty()));
        let name: Option<String> = entry.field("allow_all_env").await?;
        more_open.extend(name.filter(|name| !name.is_empty()));
    }
    allowed.append(&mut more_allowed);
    open.append(&mut more_open);
    Ok(())
}

/// Whether the gateway has a chat app. Nobody can write to a gateway with only an HTTP API or a webhook.
async fn has_chat_app(runner: &Live<'_>) -> Step<bool> {
    for (app, about) in pairs(&runner.part("config.platforms").await?).await? {
        let is_other = ["local", "api_server", "webhook"]
            .iter()
            .any(|word| is_word(&app, word));
        if let Some(about) = about.filter(|_| !is_other)
            && is_on(&about, "enabled").await?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether the settings say who can write to the bot, or that everybody can.
async fn is_closed(runner: &Live<'_>, allowed: Vec<String>, open: Vec<String>) -> Step<bool> {
    let read = runner.other(GETENV);
    let has_text = |value: Option<String>| value.filter(|value| !value.is_empty());
    let values: Vec<Option<String>> = each(&read, allowed).await?.field("").await?;
    if values.into_iter().any(|value| has_text(value).is_some()) {
        return Ok(true);
    }
    let values: Vec<Option<String>> = each(&read, open).await?.field("").await?;
    let is_yes = |value: String| YES.contains(&value.to_lowercase().as_str());
    Ok(values.into_iter().flatten().any(is_yes))
}

/// The steps before the chat apps: the loop has its guards, and the log says how this gateway works.
async fn report(runner: &Live<'_>) -> Step<()> {
    const LOOP: &str = "_gateway_loop";
    let events = runner
        .other("gateway.run_startup:asyncio.get_running_loop")
        .part_of("", ())
        .await?;
    runner.set(LOOP, &events).await?;
    runner
        .call::<Value>("_start_loop_liveness_guards", [&events])
        .await?;
    let stop = runner.function::<Value>("hermes_startup_watchdog:disarm_startup_watchdog", ());
    quiet(runner, "debug", "Startup watchdog disarm failed", stop).await?;
    let folder: Value = runner.field("config.sessions_dir").await?;
    let folder = text_of(runner, &folder).await?;
    tracing::info!("Session storage: {folder}");
    for step in [
        "_start_log_systemd_timing_alignment",
        "_start_log_retired_session_reset",
        "_log_agent_budget",
    ] {
        runner.call::<Value>(step, ()).await?;
    }
    let raw: Step<String> = runner
        .function(GETENV, ("HERMES_REDACT_SECRETS", "true"))
        .await;
    if let Ok(raw) = except(raw)? {
        if [&YES[..], &["on"]]
            .concat()
            .contains(&raw.to_lowercase().as_str())
        {
            tracing::info!(
                "Secret redaction: ENABLED (tool output, logs, and chat responses are scrubbed before delivery)"
            );
        } else {
            tracing::warn!(
                "Secret redaction: DISABLED (HERMES_REDACT_SECRETS={raw}). API keys and tokens may appear verbatim \
                 in chat output, session JSONs, and logs. Set security.redact_secrets: true in config.yaml to \
                 re-enable."
            );
        }
    }
    let profile = runner.function::<Value>("hermes_cli.profiles:get_active_profile_name", ());
    if let Ok(profile) = except(profile.await)?
        && is_true(&profile)
        && profile != "default"
    {
        tracing::info!("Active profile: {}", str_of(&profile));
    }
    let state = json!({
        "gateway_state": "starting", "exit_reason": null, "clear_profile_platforms": true, "reload_existing": true,
        "wait_timeout": 2.0,
    });
    let write = runner.other("gateway.status:write_runtime_status");
    let write = async {
        let run = runner.other(TO_THREAD);
        run.call_named::<Value>("", [write], state).await
    };
    let text = "Initial gateway runtime-status write failed";
    if let Some(is_saved) = quiet(runner, "debug", text, write).await?
        && !is_true(&is_saved)
    {
        tracing::warn!("Timed out persisting initial gateway runtime status");
    }
    let text = "gateway health OTLP export startup failed";
    quiet(runner, "debug", text, export_health(runner)).await?;
    let text = "security advisory check failed at gateway startup";
    quiet(runner, "debug", text, warn_of_bad_packages(runner)).await?;
    Ok(())
}

async fn export_health(runner: &Live<'_>) -> Step<()> {
    const FIELD: &str = "_gateway_health_export_runtime";
    let settings = runner.made_by("hermes_cli.config:load_config", ()).await?;
    let start = "agent.monitoring.gateway_health_export:start_gateway_health_export";
    let export = runner.made_by(start, [settings]).await?;
    runner.set(FIELD, &export).await?;
    if let Some(export) = export
        && is_on(&export, "enabled").await?
    {
        tracing::info!("Gateway health OTLP export: enabled");
    }
    Ok(())
}

/// Warns the owner in the log if a package on this computer is a known bad one.
async fn warn_of_bad_packages(runner: &Live<'_>) -> Step<()> {
    let found = "hermes_cli.security_advisories:detect_compromised";
    let found = runner.made_by(found, ()).await?;
    let text = "hermes_cli.security_advisories:gateway_log_message";
    let text: Value = runner.function(text, [found]).await?;
    if is_true(&text) {
        tracing::warn!("{}", str_of(&text));
        tracing::warn!("Run `hermes doctor` on the gateway host for full remediation steps.");
    }
    Ok(())
}

/// Warns if the settings of a profile still say that a conversation ends after some time. Hermes does this no more.
async fn warn_of_old_resets(runner: &Live<'_>) -> Step<()> {
    let has_more = is_on(runner, "config.multiplex_profiles").await?;
    let served = runner
        .other("hermes_cli.profiles:profiles_to_serve")
        .part_of("", [has_more])
        .await?;
    let mut hits = Vec::new();
    for profile in things(&served).await? {
        let home = profile.item(1).await?;
        let layers = "gateway.config_loader:read_yaml_layers";
        let layers = runner.made_by(layers, [home]).await?;
        let find = "hermes_cli.session_reset_retirement:retired_reset_policy";
        if let Some(found) = runner.made_by(find, [layers]).await?
            && found.is_true().await?
        {
            hits.push((profile.value::<Value>(0).await?, found));
        }
    }
    if hits.is_empty() {
        return Ok(());
    }
    let is_plugin: Value = runner
        .function(
            "hermes_cli.session_reset_retirement:reset_plugin_enabled",
            (),
        )
        .await?;
    if is_true(&is_plugin) {
        return Ok(());
    }
    for (name, found) in hits {
        let notice = "hermes_cli.session_reset_retirement:format_notice";
        let (path, mode) = (found.item(0).await?, found.item(1).await?);
        let notice: Value = runner.function(notice, (path, mode)).await?;
        tracing::warn!("Profile {}: {}", str_of(&name), str_of(&notice));
    }
    Ok(())
}

/// Warns if systemd gives the gateway less time for its end than the gateway takes.
async fn warn_of_short_stop(runner: &Live<'_>) -> Step<()> {
    let usual = runner.other("gateway.run_startup:DEFAULT_GATEWAY_CRON_DRAIN_TIMEOUT");
    let usual: Value = usual.field("").await?;
    let limit: Value = runner.field("_restart_drain_timeout").await?;
    let jobs: Value = runner
        .known_field("_cron_drain_timeout")
        .await?
        .unwrap_or_else(|| usual.clone());
    let look = "gateway.shutdown_forensics:check_systemd_timing_alignment";
    let found: Value = runner.function(look, (limit, jobs)).await?;
    if !found.get("mismatch").is_some_and(is_true) {
        return Ok(());
    }
    let seconds = |name: &str| found.get(name).unwrap_or(&usual);
    let seconds = |name: &str| as_float(seconds(name)).unwrap_or_default();
    tracing::warn!(
        "Stale systemd unit detected: {} has TimeoutStopSec={:.0}s but drain_timeout={:.0}s \
         cron_drain_timeout={:.0}s (expected >={:.0}s). systemd may SIGKILL the gateway mid-drain. Run `hermes \
         gateway install --force` to regenerate the unit, or shorten agent.restart_drain_timeout / \
         agent.cron_drain_timeout.",
        found
            .get("unit")
            .map_or_else(|| "(unknown)".to_owned(), str_of),
        seconds("timeout_stop_sec"),
        seconds("drain_timeout"),
        seconds("cron_drain_timeout"),
        seconds("expected_min")
    );
    Ok(())
}
