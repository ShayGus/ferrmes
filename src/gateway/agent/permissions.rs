//! What the tools may do without a question, and whom they ask.
//!
//! Hermes: `approval/context.py`, and `run_sync` in `gateway/run_turn_runner.py`.

use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::{Arc, Weak},
};

use ferrmes_approval::{
    ApprovalConfig, ApprovalContext, ApprovalState, ConfigReader, DetectionEnv, SmartReviewer,
    ToolGate, ToolGateParts,
};
use ferrmes_terminal_tool::CommandRules;
use ferrmes_tools::{Interrupt, is_truthy_value};
use ferrmes_yaml::Yaml;

use super::choices::save_always;
use crate::gateway::{plugins::live_settings, session::ChatApp};

/// The person of a turn, and what their program said about the turn.
#[derive(Clone, Default)]
pub(in crate::gateway) struct Asker {
    /// The name of the chat for the permissions.
    pub(in crate::gateway) route: String,
    /// The name of the person, as `uid:1000`.
    pub(in crate::gateway) person: String,
    pub(in crate::gateway) profile: String,
    /// The program goes away after the answer, so nobody can answer a question.
    pub(in crate::gateway) is_finite: bool,
    pub(in crate::gateway) is_from_hermes: bool,
    /// The person allowed everything before the turn (`--yolo`).
    pub(in crate::gateway) is_unattended: bool,
    /// The message of a chat app that began the turn.
    pub(in crate::gateway) chat_app: Option<Arc<ChatApp>>,
}

/// The state of the permissions of all chats. It starts with `HERMES_YOLO_MODE` as it is now: no command of a chat can
/// change it later.
pub(super) fn state(home: &Path) -> Arc<ApprovalState> {
    let variables = live_settings().variables(home);
    let is_yolo = variables.value("HERMES_YOLO_MODE");
    let is_yolo = is_yolo.is_some_and(|word| is_truthy_value(&word.into()));
    let home = home.to_owned();
    Arc::new_cyclic(|state: &Weak<ApprovalState>| {
        let new = ApprovalState::new(is_yolo);
        let state = state.clone();
        new.set_allowlist_saver(Some(Arc::new(move |_, _| {
            state
                .upgrade()
                .map_or(Ok(()), |state| save_always(&state, &home))
        })));
        new
    })
}

/// The settings about permissions as the file has them now.
///
/// While the file has a mistake, the last good settings count. Without any, a rule of the person that forbids a command
/// can be in the part that nobody can read, and then no command may run.
pub(in crate::gateway) fn config(home: &Path) -> ApprovalConfig {
    let live = live_settings();
    let mut config = ApprovalConfig::from_yaml(&live.all(home));
    if live.read(home).is_none() {
        let of_file = ApprovalConfig::load_from_file(&home.join("config.yaml"), Yaml::clone);
        config.deny_unverifiable |= of_file.deny_unverifiable;
    }
    config
}

pub(super) fn gate(
    state: Arc<ApprovalState>,
    home: &Path,
    frozen_approvals: Option<ApprovalConfig>,
    asker: Asker,
    interrupt: Interrupt,
    reviewer: Arc<dyn SmartReviewer>,
) -> Arc<ToolGate> {
    let of_config = home.to_owned();
    let config: ConfigReader = match frozen_approvals {
        Some(frozen) => Arc::new(move || frozen.clone()),
        None => Arc::new(move || self::config(&of_config)),
    };
    let env = detection(home, &asker.profile);
    let app = asker.chat_app.as_deref();
    let (platform, chat_type) = app.map_or((PLATFORM_OF_CHATS, "dm"), |chat| {
        (&*chat.platform, &*chat.chat_type)
    });
    let actor_name = app.map(|chat| chat.actor_name.clone());
    let nobody_answers = app.and_then(|chat| Some(chat.api.as_ref()?.observers.nobody_answers()));
    let has_many_actors = app.map(|chat| Arc::clone(&chat.has_many_actors));
    Arc::new(ToolGate::new(ToolGateParts {
        state,
        config,
        ctx: ApprovalContext {
            is_single_query: asker.is_finite,
            hermes_launched_single_query: asker.is_from_hermes,
            unattended_turn_yolo: asker.is_unattended,
            actor_id: asker.person,
            actor_name: actor_name.unwrap_or_default(),
            has_many_actors: has_many_actors.unwrap_or_default(),
            api_turn_without_approver: nobody_answers.unwrap_or_default(),
            chat_type: chat_type.to_owned(),
            interrupt,
            ..ApprovalContext::gateway(asker.route, platform)
        },
        env,
        reviewer: Some(reviewer),
        // The terminal of this port runs its commands on this computer, and refuses each other place.
        env_type: "local".to_owned(),
        has_host_access: true,
        hermes_home: Some(home.to_owned()),
    }))
}

/// What Hermes calls the clients on this computer. The tools themselves count as those of
/// [`PLATFORM`](super::toolsets::PLATFORM).
pub(super) const PLATFORM_OF_CHATS: &str = "local";

/// What the rules for commands know about this computer. The gateway can have another home than the variables of its own
/// process say, for example after `hermes -p`.
fn detection(home: &Path, profile: &str) -> DetectionEnv {
    let mut env = DetectionEnv::from_process();
    if env::var_os("TMPDIR").is_none_or(|v| v.is_empty()) {
        env.temp_dir = super::scratch_dir(home);
    }
    let real = fs::canonicalize(home).unwrap_or_else(|_| home.to_owned());
    let homes = [home, &real].map(|home| home.to_string_lossy().into_owned());
    env.home_fold.hermes_homes = homes.into();
    let variables = live_settings().variables(home);
    let value = |name| variables.value(name).filter(|value| !value.is_empty());
    env.sudo_password_configured = value("SUDO_PASSWORD").is_some();
    let named = ["HERMES_PROFILE_NAME", "HERMES_PROFILE"].into_iter();
    let named = named
        .filter_map(value)
        .map(|name| name.trim().to_owned())
        .find(|name| !name.is_empty());
    env.current_profile = Some(named.unwrap_or_else(|| profile.to_owned()));
    if let Some(folder) = own_environment() {
        env.runtime_protection.prefix = folder.to_string_lossy().into_owned();
    }
    env
}

/// The virtual environment that has this program, as `.venv` for `.venv/bin/hermes`.
fn own_environment() -> Option<PathBuf> {
    let program = env::current_exe().ok()?;
    let folder = program.parent().filter(|folder| folder.ends_with("bin"))?;
    let environment = folder.parent()?;
    environment
        .ends_with(".venv")
        .then(|| environment.to_owned())
}

/// What the terminal tells the model about a permission.
pub(super) struct Rules(pub(super) Arc<ToolGate>);

impl CommandRules for Rules {
    fn reason(&self, command: &str) -> Option<String> {
        self.0.reason(command)
    }

    fn are_equal(&self, command: &str, other: &str) -> bool {
        self.0.are_equal(command, other)
    }
}
