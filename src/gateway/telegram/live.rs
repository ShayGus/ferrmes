//! The settings of a running bot. A changed list of allowed people counts for the next message.

use std::{
    collections::BTreeMap,
    fs, io,
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use ferrmes_channels::TelegramSettings;
use ferrmes_tools::is_truthy_value;
use ferrmes_yaml::Yaml;
use serde_json::Value;
use tokio::{
    runtime::{Handle, RuntimeFlavor},
    task::block_in_place,
};
use tracing::warn;

use super::{
    bot_loops::BotLoopSettings,
    commands::{Busy, BusyMode},
    config::{HomeChannel, Load, ProfileError, TelegramProfile, Warned},
    talk::Pauses,
    variables::{Variables, is_blank},
};
use crate::gateway::{disk::managed_dir, plugins::live_settings};

/// How long a turn has before its connection goes down.
pub(super) const DRAIN_TIME: (&str, &str, &str) = (
    "agent",
    "restart_drain_timeout",
    "HERMES_RESTART_DRAIN_TIMEOUT",
);
/// `_DISPLAY_ENV_BRIDGE` and `_AGENT_ENV_BRIDGE`: at the start, these settings replace their variables. The next turn
/// reads `.env` again, and a variable in there counts from then on.
const BRIDGED_AT_THE_START: [(&str, &str, &str); 4] = [
    (
        "display",
        "busy_input_mode",
        "HERMES_GATEWAY_BUSY_INPUT_MODE",
    ),
    ("display", "busy_text_mode", "HERMES_GATEWAY_BUSY_TEXT_MODE"),
    (
        "display",
        "busy_ack_enabled",
        "HERMES_GATEWAY_BUSY_ACK_ENABLED",
    ),
    DRAIN_TIME,
];

/// Telegram of one profile, with the files that it comes from.
pub(crate) struct LiveProfile {
    home: PathBuf,
    managed: Option<PathBuf>,
    pauses: Pauses,
    warned: Warned,
    state: Mutex<State>,
}

struct State {
    profile: Arc<TelegramProfile>,
    files: [Option<Version>; 2],
    variables: Arc<Variables>,
    /// The files of the last mistake, so the log has each mistake once.
    failed: Option<[Option<Version>; 2]>,
    busy: Busy,
    is_before_first_busy: bool,
}

/// The settings that each message reads again, so a change needs no restart.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Choices {
    pub(crate) bot_loops: BotLoopSettings,
    /// `privacy.redact_pii`: the model gets no ids.
    pub(crate) hides_ids: bool,
    /// The whole `config.yaml`.
    pub(crate) settings: Value,
}

impl Choices {
    /// While `config.yaml` has a mistake, the last good settings count.
    fn of(home: &Path) -> Self {
        let yaml = live_settings().all(home).to_json();
        Self {
            bot_loops: BotLoopSettings::of(&yaml),
            hides_ids: is_truthy_value(&yaml["privacy"]["redact_pii"]),
            settings: yaml,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Version([i128; 5]);

impl Version {
    pub(super) fn of(path: &Path) -> Option<Self> {
        let data = fs::metadata(path).ok()?;
        Some(Self([
            data.ino().into(),
            data.size().into(),
            i128::from(data.mtime()) * 1_000_000_000 + i128::from(data.mtime_nsec()),
            i128::from(data.ctime()) * 1_000_000_000 + i128::from(data.ctime_nsec()),
            data.dev().into(),
        ]))
    }
}

/// What the files say now about Telegram. The bot that runs does not have it yet.
pub(super) struct Newer {
    pub(super) profile: TelegramProfile,
    files: [Option<Version>; 2],
}

/// The settings and the variables that decide about one message.
pub(crate) struct Moment {
    pub(crate) profile: Arc<TelegramProfile>,
    pub(crate) choices: Choices,
    variables: Arc<Variables>,
    pub(super) busy: Busy,
}

impl Moment {
    pub(crate) fn variable(&self, name: &str) -> Option<&str> {
        self.variables.value(name)
    }

    #[cfg(test)]
    pub(super) fn variables(&self) -> &Variables {
        &self.variables
    }

    fn settings(&self) -> TelegramSettings {
        self.profile.settings(&self.variables)
    }
}

impl LiveProfile {
    pub(crate) fn load(home: &Path) -> Result<Self, ProfileError> {
        Self::with(home, managed_dir(), &Variables::of_process())
    }

    pub(super) fn with(
        home: &Path,
        managed: Option<PathBuf>,
        process: &BTreeMap<String, String>,
    ) -> Result<Self, ProfileError> {
        // Before the read, so a change during the read counts as a change.
        let files = versions(home, managed.as_deref());
        let mut variables = Variables::start_after_the_loader(home, managed.as_deref(), process)?;
        let warned = Warned::default();
        let profile = TelegramProfile::load(
            home,
            managed.as_deref(),
            &mut variables,
            Load::First,
            &warned,
        )?;
        let yaml = live_settings().all(home);
        for (section, setting, variable) in BRIDGED_AT_THE_START {
            if let Some(value) = yaml.get(section).and_then(|section| section.get(setting)) {
                variables.replace(variable, value.to_text());
            }
        }
        let settings = yaml.to_json();
        let busy = Busy::of(&variables, &settings["display"]);
        let state = State {
            profile: Arc::new(profile),
            files,
            variables: Arc::new(variables),
            failed: None,
            busy,
            is_before_first_busy: true,
        };
        Ok(Self {
            home: home.to_owned(),
            managed,
            pauses: Pauses::of(&settings["display"]),
            warned,
            state: Mutex::new(state),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The settings of the bot. They read the lists of this profile again when a file changed.
    pub(crate) fn settings(self: &Arc<Self>) -> TelegramSettings {
        let mut settings = self.now().settings();
        let live = Arc::clone(self);
        let seen = Mutex::new(self.profile());
        settings.set_profile_loader(move || Ok(live.newer_settings(&seen)));
        settings
    }

    /// `None` if the lists are the ones that the caller has.
    pub(super) fn newer_settings(
        &self,
        seen: &Mutex<Arc<TelegramProfile>>,
    ) -> Option<TelegramSettings> {
        let now = self.now();
        let mut seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
        if Arc::ptr_eq(&seen, &now.profile) {
            return None;
        }
        seen.clone_from(&now.profile);
        Some(now.settings())
    }

    /// Reads the lists again if `config.yaml` changed. After a mistake in the file, the old lists stay and the next
    /// call tries again.
    fn refresh(&self, state: &mut State) {
        let managed = self.managed.as_deref();
        let files = versions(&self.home, managed);
        if files == state.files {
            return;
        }
        match TelegramProfile::load(
            &self.home,
            managed,
            Arc::make_mut(&mut state.variables),
            Load::Again,
            &self.warned,
        ) {
            Ok(mut newer) => {
                Arc::make_mut(&mut state.profile).take_lists(&mut newer);
                state.files = files;
            }
            Err(error) => {
                if state.failed.as_ref() != Some(&files) {
                    warn!(target: "gateway.platforms._shared", "[Telegram] config.yaml changed but cannot be loaded; keeping the current allowlists: {error}");
                    state.failed = Some(files);
                }
            }
        }
    }

    /// Reads the files again for a running gateway. `before` and `now` are the values of `.env`. Its changes count from
    /// here on, and so does a new home channel. After a mistake in `config.yaml`, nothing changes.
    pub(super) fn reload(
        &self,
        before: &BTreeMap<String, String>,
        now: &BTreeMap<String, String>,
    ) -> Result<Newer, ProfileError> {
        reading(|| {
            let mut state = self.state();
            let managed = self.managed.as_deref();
            let files = versions(&self.home, managed);
            let mut variables = Variables::clone(&state.variables);
            variables.take_changes(before, now);
            let profile = TelegramProfile::load(
                &self.home,
                managed,
                &mut variables,
                Load::Again,
                &self.warned,
            )?;
            state.variables = Arc::new(variables);
            if state.profile.is_known && profile.is_known {
                Arc::make_mut(&mut state.profile)
                    .home_channel
                    .clone_from(&profile.home_channel);
            }
            Ok(Newer { profile, files })
        })
    }

    /// The next connection gets these settings.
    pub(super) fn use_newer(&self, newer: Newer) {
        let mut state = self.state();
        Arc::make_mut(&mut state.profile).take_platform(newer.profile);
        state.files = newer.files;
    }

    /// The settings of this moment. A changed list of `config.yaml` counts at once.
    pub(crate) fn now(&self) -> Moment {
        reading(|| {
            let mut state = self.state();
            self.refresh(&mut state);
            Moment {
                profile: Arc::clone(&state.profile),
                choices: Choices::of(&self.home),
                variables: Arc::clone(&state.variables),
                busy: state.busy,
            }
        })
    }

    /// Reads `.env` again. Hermes does it when a turn starts and at no other time, so a changed list in this file counts
    /// from the message after that turn.
    pub(crate) fn read_variables(&self) -> io::Result<()> {
        reading(|| {
            let mut state = self.state();
            Arc::make_mut(&mut state.variables).read_files(&self.home, self.managed.as_deref())
        })
    }

    /// A variable as the gateway has it now. This reads no file, so it says nothing about a mistake in one.
    pub(super) fn variable(&self, name: &str) -> Option<String> {
        self.state().variables.value(name).map(str::to_owned)
    }

    /// How long the turns have before their connection goes down (`_get_restart_drain_timeout`).
    pub(super) fn drain_time(&self) -> Duration {
        let (section, setting, variable) = DRAIN_TIME;
        reading(|| {
            let variables = Arc::clone(&self.state().variables);
            let chosen = variables.value(variable).filter(|text| !is_blank(text));
            let text = chosen.map_or_else(
                || {
                    let yaml = live_settings().all(&self.home);
                    let set = yaml.get(section).and_then(|section| section.get(setting));
                    set.map_or_default(Yaml::to_text)
                },
                str::to_owned,
            );
            let seconds = Yaml::Text(text).to_float().unwrap_or_default();
            Duration::try_from_secs_f64(seconds.max(0.0)).unwrap_or(Duration::MAX)
        })
    }

    /// The folder of the profile.
    pub(super) fn home(&self) -> &Path {
        &self.home
    }

    /// The home channel that `/sethome` chose. The files have it too, and the running bot does not read them for it.
    pub(super) fn set_home_channel(&self, home: HomeChannel) {
        Arc::make_mut(&mut self.state().profile).home_channel = Some(home);
    }

    pub(super) fn pauses(&self) -> Pauses {
        self.pauses
    }

    /// Before `/busy` saves its mode. The first time, it loads the module `cli` of Hermes, which reads `.env`.
    pub(super) fn prepare_for_busy(&self) -> io::Result<()> {
        if self.state().is_before_first_busy {
            self.read_variables()?;
            self.state().is_before_first_busy = false;
        }
        Ok(())
    }

    pub(super) fn set_busy_mode(&self, mode: BusyMode) {
        reading(|| {
            let display = Choices::of(&self.home).settings["display"].take();
            let mut state = self.state();
            state.busy = Busy::of(&state.variables, &display).with_mode(mode);
        });
    }

    pub(crate) fn profile(&self) -> Arc<TelegramProfile> {
        Arc::clone(&self.state().profile)
    }
}

/// Reads files, also for a caller that cannot wait: the connection asks for the settings in functions that are not
/// `async`. The other tasks of this thread go to another one for that time.
pub(super) fn reading<T>(read: impl FnOnce() -> T) -> T {
    let has_other_threads = Handle::try_current()
        .is_ok_and(|runtime| runtime.runtime_flavor() == RuntimeFlavor::MultiThread);
    if has_other_threads {
        block_in_place(read)
    } else {
        read()
    }
}

fn versions(home: &Path, managed: Option<&Path>) -> [Option<Version>; 2] {
    let of = |folder: &Path| Version::of(&folder.join("config.yaml"));
    [of(home), managed.and_then(of)]
}
