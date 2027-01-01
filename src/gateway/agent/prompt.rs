//! The system text of a chat.

use std::{collections::HashSet, env, path::PathBuf};

use ferrmes_prompt::{
    CodingContextMode, ContextLoadOptions, EnvironmentHintsInput, ModelGate, PromptBuildInput,
    credential_store_dirs, has_telegram_rich_messages, parse_coding_instructions,
    parse_platform_hint_overrides, plugin_platform_hints, resolve_embedder_environment_hint,
    resolve_ephemeral_system_prompt_with_env,
};
use ferrmes_yaml::Yaml;
use jiff::{Timestamp, ZonedDateTime, tz::TimeZone};

use super::Agent;

/// The facts about one chat that its system text depends on.
pub(super) struct Facts<'a> {
    pub(super) settings: &'a Yaml,
    pub(super) platform: &'a str,
    pub(super) reply_surface: Option<&'a str>,
    pub(super) model: &'a str,
    pub(super) provider: &'a str,
    /// The part of the chat that has its messages now, and its first part.
    pub(super) part: &'a str,
    pub(super) first_part: &'a str,
    pub(super) started_at: f64,
    pub(super) cwd: Option<PathBuf>,
    pub(super) context_length: u64,
    pub(super) is_one_shot: bool,
    pub(super) tools: HashSet<String>,
}

/// A setting that is on unless the file says no.
pub(super) fn is_on(agent: Option<&Yaml>, name: &str) -> bool {
    let value = agent.and_then(|agent| agent.get(name));
    value.is_none_or(|value| ferrmes_tools::is_truthy_value(&value.to_json()))
}

/// The time as the person has it.
pub(super) fn now(settings: &Yaml, variable: Option<String>) -> (ZonedDateTime, Option<String>) {
    let (zone, name) = zone(settings, variable);
    (Timestamp::now().to_zoned_datetime(zone), name)
}

/// The time zone of the person, and its name if they chose one.
pub(in crate::gateway) fn zone(
    settings: &Yaml,
    variable: Option<String>,
) -> (TimeZone, Option<String>) {
    let named = variable.filter(|name| !name.trim().is_empty()).or_else(|| {
        match settings.get("timezone") {
            Some(Yaml::Text(name)) => Some(name.clone()),
            _ => None,
        }
    });
    let named = named.map(|name| name.trim().to_owned());
    let zone = named.and_then(|name| match TimeZone::get(&name) {
        Ok(zone) => Some((zone, name)),
        Err(error) => {
            // The text is from Hermes (MIT, see test-kit/HERMES-LICENSE): `_resolve_zone` in `hermes_time.py`.
            tracing::warn!(target: "hermes_time", "Invalid timezone '{name}': {error}. Falling back to server local time.");
            None
        }
    });
    match zone {
        Some((zone, name)) => (zone, Some(name)),
        None => (TimeZone::system(), None),
    }
}

impl Agent {
    /// What the system text of a chat is made from, as `agent/system_prompt.py` of Hermes reads it.
    pub(super) fn prompt_input(&self, facts: Facts<'_>) -> PromptBuildInput {
        let settings = Some(facts.settings);
        let agent = facts.settings.get("agent");
        let (now, zone_name) = now(facts.settings, self.variable("HERMES_TIMEZONE"));
        let mut input =
            PromptBuildInput::cli_defaults(self.home.clone(), self.root.clone(), now.clone());
        let backend = self.backend(facts.settings);
        if is_on(agent, "environment_probe") {
            input.environment_probe_line = self.probe.get_line(&backend, false);
        }
        let mut environment = EnvironmentHintsInput::from_host(
            env::home_dir().unwrap_or_else(|| PathBuf::from("/")),
            facts.cwd.clone().or_else(|| env::current_dir().ok()),
            &self.home,
            backend,
        );
        let hint = self.variable("HERMES_ENVIRONMENT_HINT");
        let hint = resolve_embedder_environment_hint(hint.as_deref(), settings);
        environment.embedder_hint = Some(hint).filter(|hint| !hint.is_empty());
        input.environment = Some(environment);
        facts.model.clone_into(&mut input.model);
        facts.provider.clone_into(&mut input.provider);
        facts.platform.clone_into(&mut input.platform);
        input.reply_surface = facts.reply_surface.map(str::to_owned);
        facts.part.clone_into(&mut input.session_id);
        input.lineage_root_session_id = Some(facts.first_part.to_owned());
        input.session_start = started_at(facts.started_at, now.time_zone());
        input.box_local_timezone = Some(TimeZone::system());
        input.configured_timezone_iana = zone_name;
        input.valid_tool_names = facts.tools;
        input.plugin_platform_hints = plugin_platform_hints(&input.valid_tool_names);
        input.telegram_rich_messages = has_telegram_rich_messages(facts.settings);
        input.context_length = usize::try_from(facts.context_length).ok();
        input.is_oneshot = facts.is_one_shot;
        input.task_completion_guidance = is_on(agent, "task_completion_guidance");
        input.parallel_tool_call_guidance = is_on(agent, "parallel_tool_call_guidance");
        let gate = |name| ModelGate::from_yaml(agent.and_then(|agent| agent.get(name)));
        input.tool_use_enforcement = gate("tool_use_enforcement");
        input.execution_guidance = gate("execution_guidance");
        input.coding_context_mode = CodingContextMode::from_config(settings);
        input.coding_instructions = parse_coding_instructions(settings);
        input.platform_hint_overrides = parse_platform_hint_overrides(settings);
        input.context_options = self.rule_options(facts.settings);
        input.context_cwd.clone_from(&facts.cwd);
        input.coding_cwd = facts.cwd;
        input
    }

    /// How the files with the rules of a project are read.
    pub(super) fn rule_options(&self, settings: &Yaml) -> ContextLoadOptions {
        ContextLoadOptions {
            user_home: env::home_dir(),
            hermes_credential_dirs: credential_store_dirs(&self.home, &self.root),
            ..ContextLoadOptions::from_config(Some(settings))
        }
    }

    /// Where the commands of the model run.
    pub(super) fn backend(&self, settings: &Yaml) -> String {
        let section = settings.get("terminal");
        let named = |name| match section?.get(name)? {
            Yaml::Text(name) => Some(name.trim().to_owned()).filter(|name| !name.is_empty()),
            _ => None,
        };
        named("backend")
            .or_else(|| named("env_type"))
            .or_else(|| self.variable("TERMINAL_ENV"))
            .unwrap_or_else(|| "local".to_owned())
    }

    /// The text that comes after the system text in each request, and that the chat does not keep: the personality.
    pub(super) fn personality(&self, settings: &Yaml) -> String {
        let variable = self.variable("HERMES_EPHEMERAL_SYSTEM_PROMPT");
        resolve_ephemeral_system_prompt_with_env(Some(settings), variable.as_deref())
    }
}

fn started_at(seconds: f64, zone: &TimeZone) -> Option<ZonedDateTime> {
    let time = jiff::SignedDuration::try_from_secs_f64(seconds).ok()?;
    let time = Timestamp::from_duration(time).ok()?;
    Some(time.to_zoned_datetime(zone.clone()))
}
