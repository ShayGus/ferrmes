//! The settings of a running bot. A changed list of allowed people counts for the next message.

use std::{
    collections::BTreeMap,
    fs, io,
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use ferrmes_channels::{TelegramSettings, yaml_layers};
use ferrmes_tools::is_truthy_value;
use tracing::warn;

use super::{
    bot_loops::BotLoopSettings,
    config::{Load, ProfileError, TelegramProfile},
    variables::Variables,
};
use crate::gateway::disk::managed_dir;

/// Telegram of one profile, with the files that it comes from.
pub(crate) struct LiveProfile {
    home: PathBuf,
    managed: Option<PathBuf>,
    process: Arc<BTreeMap<String, String>>,
    state: Mutex<State>,
}

struct State {
    profile: Arc<TelegramProfile>,
    files: [Option<Version>; 2],
    choices: Choices,
    choice_files: [Option<Version>; 2],
    /// The files of the last mistake, so the log has each mistake once.
    failed: Option<[Option<Version>; 2]>,
}

/// The settings that each message reads again, so a change needs no restart.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Choices {
    pub(crate) bot_loops: BotLoopSettings,
    /// `privacy.redact_pii`: the model gets no ids.
    pub(crate) hides_ids: bool,
}

impl Choices {
    fn of(home: &Path, managed: Option<&Path>, variables: &Variables) -> Self {
        // Hermes takes the defaults when it cannot read the file.
        let yaml = yaml_layers(home, managed, &variables.all()).map(|(yaml, _)| yaml);
        let yaml = yaml.unwrap_or_default();
        Self {
            bot_loops: BotLoopSettings::of(&yaml),
            hides_ids: is_truthy_value(&yaml["privacy"]["redact_pii"]),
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
    variables: Variables,
}

impl Moment {
    /// The value of a variable, with the ones that `config.yaml` sets.
    pub(crate) fn variable(&self, name: &str) -> Option<String> {
        self.profile.variable(name, &self.variables)
    }

    #[cfg(test)]
    pub(super) fn shown(&self) -> serde_json::Value {
        self.profile.shown(&self.variables)
    }

    fn settings(&self) -> TelegramSettings {
        self.profile.settings(&self.variables)
    }
}

impl LiveProfile {
    pub(crate) fn load(home: &Path) -> Result<Self, ProfileError> {
        Self::with(home, managed_dir(), Variables::of_process())
    }

    pub(super) fn with(
        home: &Path,
        managed: Option<PathBuf>,
        process: Arc<BTreeMap<String, String>>,
    ) -> Result<Self, ProfileError> {
        // Before the read, so a change during the read counts as a change.
        let files = versions(home, managed.as_deref());
        let variables = Variables::now(home, managed.as_deref(), &process)?;
        let profile = TelegramProfile::load(home, managed.as_deref(), &variables, Load::First)?;
        let state = State {
            profile: Arc::new(profile),
            files,
            choices: Choices::of(home, managed.as_deref(), &variables),
            choice_files: versions(home, managed.as_deref()),
            failed: None,
        };
        Ok(Self {
            home: home.to_owned(),
            managed,
            process,
            state: Mutex::new(state),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The settings of the bot. They read the lists of this profile again when a file changed.
    pub(crate) fn settings(self: &Arc<Self>) -> io::Result<TelegramSettings> {
        let mut settings = self.now()?.settings();
        let live = Arc::clone(self);
        let seen = Mutex::new(self.profile());
        settings.set_profile_loader(move || live.newer_settings(&seen));
        Ok(settings)
    }

    /// `None` if the lists are the ones that the caller has.
    pub(super) fn newer_settings(
        &self,
        seen: &Mutex<Arc<TelegramProfile>>,
    ) -> io::Result<Option<TelegramSettings>> {
        let now = self.now()?;
        let mut seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
        if Arc::ptr_eq(&seen, &now.profile) {
            return Ok(None);
        }
        seen.clone_from(&now.profile);
        Ok(Some(now.settings()))
    }

    /// Reads the lists again if `config.yaml` changed. After a mistake in the file, the old lists stay and the next
    /// call tries again.
    fn refresh(&self, state: &mut State, variables: &Variables) {
        let managed = self.managed.as_deref();
        let files = versions(&self.home, managed);
        if files == state.files {
            return;
        }
        match TelegramProfile::load(&self.home, managed, variables, Load::Again) {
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

    /// The settings of this moment. A changed list counts at once, and so does an approved person, who stands in
    /// `.env`.
    pub(crate) fn now(&self) -> io::Result<Moment> {
        let managed = self.managed.as_deref();
        let variables = Variables::now(&self.home, managed, &self.process)?;
        let mut state = self.state();
        self.refresh(&mut state, &variables);
        let files = versions(&self.home, managed);
        if files != state.choice_files {
            state.choices = Choices::of(&self.home, managed, &variables);
            state.choice_files = files;
        }
        Ok(Moment {
            profile: Arc::clone(&state.profile),
            choices: state.choices.clone(),
            variables,
        })
    }

    /// The folder of the profile.
    pub(super) fn home(&self) -> &Path {
        &self.home
    }

    pub(crate) fn profile(&self) -> Arc<TelegramProfile> {
        Arc::clone(&self.state().profile)
    }
}

fn versions(home: &Path, managed: Option<&Path>) -> [Option<Version>; 2] {
    let of = |folder: &Path| Version::of(&folder.join("config.yaml"));
    [of(home), managed.and_then(of)]
}
