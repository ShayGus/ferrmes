//! The settings of a running bot. A changed list of allowed people counts for the next message.

use std::{
    collections::BTreeMap,
    fs, io,
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use ferrmes_channels::TelegramSettings;
use ferrmes_tools::is_truthy_value;
use serde_json::Value;
use tokio::{
    runtime::{Handle, RuntimeFlavor},
    task::block_in_place,
};
use tracing::warn;

use super::{
    bot_loops::BotLoopSettings,
    commands::BusyMode,
    config::{HomeChannel, Load, ProfileError, TelegramProfile},
    variables::Variables,
};
use crate::gateway::{disk::managed_dir, plugins::live_settings};

/// Telegram of one profile, with the files that it comes from.
pub(crate) struct LiveProfile {
    home: PathBuf,
    managed: Option<PathBuf>,
    state: Mutex<State>,
}

struct State {
    profile: Arc<TelegramProfile>,
    files: [Option<Version>; 2],
    variables: Arc<Variables>,
    /// The files of the last mistake, so the log has each mistake once.
    failed: Option<[Option<Version>; 2]>,
    busy_mode: Option<BusyMode>,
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

#[derive(PartialEq, Eq)]
struct Version([i128; 5]);

impl Version {
    fn of(path: &Path) -> Option<Self> {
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

/// The settings and the variables that decide about one message.
pub(crate) struct Moment {
    pub(crate) profile: Arc<TelegramProfile>,
    pub(crate) choices: Choices,
    variables: Arc<Variables>,
    /// What `/busy` chose since the start. It wins over the variable and the file.
    pub(super) busy_mode: Option<BusyMode>,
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
        let profile = TelegramProfile::load(home, managed.as_deref(), &mut variables, Load::First)?;
        let state = State {
            profile: Arc::new(profile),
            files,
            variables: Arc::new(variables),
            failed: None,
            busy_mode: None,
        };
        Ok(Self {
            home: home.to_owned(),
            managed,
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

    /// The settings of this moment. A changed list of `config.yaml` counts at once.
    pub(crate) fn now(&self) -> Moment {
        reading(|| {
            let mut state = self.state();
            self.refresh(&mut state);
            Moment {
                profile: Arc::clone(&state.profile),
                choices: Choices::of(&self.home),
                variables: Arc::clone(&state.variables),
                busy_mode: state.busy_mode,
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

    /// The folder of the profile.
    pub(super) fn home(&self) -> &Path {
        &self.home
    }

    /// The home channel that `/sethome` chose. The files have it too, and the running bot does not read them for it.
    pub(super) fn set_home_channel(&self, home: HomeChannel) {
        Arc::make_mut(&mut self.state().profile).home_channel = Some(home);
    }

    pub(super) fn set_busy_mode(&self, mode: BusyMode) {
        self.state().busy_mode = Some(mode);
    }

    pub(crate) fn profile(&self) -> Arc<TelegramProfile> {
        Arc::clone(&self.state().profile)
    }
}

/// Reads files, also for a caller that cannot wait: the connection asks for the settings in functions that are not
/// `async`. The other tasks of this thread go to another one for that time.
fn reading<T>(read: impl FnOnce() -> T) -> T {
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
