//! The settings of a running bot. A changed list of allowed people counts for the next message.

use std::{
    collections::BTreeMap,
    fs, io,
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    time::Duration,
};

use ferrmes_channels::{
    Platform, RelaySettings, WhatsAppPeople, WhatsAppRules, warn_unusable_yaml, yaml_layers,
};
use ferrmes_settings::{expand_texts, expand_variables, managed_config, settings_alone};
use ferrmes_tools::is_truthy_value;
use ferrmes_yaml::Yaml;
use serde_json::Value;
use tokio::{
    runtime::{Handle, RuntimeFlavor},
    task::block_in_place,
};
use tracing::{debug, warn};

use super::{
    app::App,
    bot_loops::BotLoopSettings,
    commands::{Busy, BusyMode},
    config::{AppProfile, HomeChannel, Load, ProfileError, Warned},
    display::Display,
    relay,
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

/// A chat app of one profile, with the files that its settings come from.
pub(crate) struct LiveProfile {
    pub(crate) app: &'static dyn App,
    home: PathBuf,
    managed: Option<PathBuf>,
    pauses: Pauses,
    warned: Warned,
    state: Mutex<State>,
    /// The credentials that a connector gives are only here, so each connection has the same ones.
    pub(super) relay: OnceLock<RelaySettings>,
}

/// The settings of each chat app of the gateway. The bots have theirs here, and so has each app that has no bot, because
/// its messages come through the relay.
#[derive(Default)]
pub(super) struct Profiles(Mutex<Vec<Arc<LiveProfile>>>);

impl Profiles {
    fn known(&self) -> MutexGuard<'_, Vec<Arc<LiveProfile>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn find(&self, platform: Platform) -> Option<Arc<LiveProfile>> {
        let known = self.known();
        let mut known = known.iter();
        known
            .find(|live| live.app.platform() == platform)
            .map(Arc::clone)
    }

    pub(super) fn add(&self, live: &Arc<LiveProfile>) {
        self.known().push(Arc::clone(live));
    }

    /// Reads the files the first time that an app without a bot is asked for. `None`: they have a mistake now.
    pub(super) fn of(&self, platform: Platform, home: &Path) -> Option<Arc<LiveProfile>> {
        if let Some(live) = self.find(platform) {
            return Some(live);
        }
        let loaded = Self::read(platform, home)?;
        // Another message of the same app can be faster.
        if let Some(live) = self.find(platform) {
            return Some(live);
        }
        self.add(&loaded);
        Some(loaded)
    }

    /// The settings of the relay, also when no connector is set.
    pub(super) fn relay(&self, home: &Path) -> Option<Arc<LiveProfile>> {
        self.find(Platform::Relay)
            .or_else(|| Self::read(Platform::Relay, home))
    }

    fn read(platform: Platform, home: &Path) -> Option<Arc<LiveProfile>> {
        let app = relay::app_of(platform);
        let loaded = reading(|| LiveProfile::load(app, home, Warned::of_the_next_app()));
        let loaded = loaded.inspect_err(|problem| {
            debug!(target: "gateway.run", "{} has no settings: {}", app.name(), crate::with_causes(problem));
        });
        loaded.ok().map(Arc::new)
    }

    pub(super) fn all(&self) -> Vec<Arc<LiveProfile>> {
        self.known().clone()
    }
}

struct State {
    profile: Arc<AppProfile>,
    own_rules: Option<WhatsAppRules>,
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
    /// `privacy.redact_pii`, see [`Moment::hides_ids`].
    hides_ids: bool,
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

/// What the files say now about the app. The bot that runs does not have it yet.
pub(super) struct Newer {
    pub(super) profile: AppProfile,
    files: [Option<Version>; 2],
}

/// The settings and the variables that decide about one message.
pub(crate) struct Moment {
    pub(super) app: &'static dyn App,
    home: PathBuf,
    pub(crate) profile: Arc<AppProfile>,
    pub(crate) choices: Choices,
    variables: Arc<Variables>,
    own_rules: Option<WhatsAppRules>,
    pub(super) busy: Busy,
}

impl Moment {
    pub(crate) fn variable(&self, name: &str) -> Option<&str> {
        self.variables.value(name)
    }

    /// Who is who in this app. `None`: each person has one id.
    pub(super) fn people(&self) -> Option<WhatsAppPeople> {
        self.app
            .people(&self.home, &self.profile, self.variable("HOME"))
    }

    /// The rules that the bot itself has for the people who write to it. Each connection has those of its start, and only
    /// a list in a variable changes later.
    pub(super) fn own_rules(&self) -> Option<WhatsAppRules> {
        let variable = |name: &str| self.variable(name).map(str::to_owned);
        let rules = self.own_rules.as_ref();
        rules.map(|rules| rules.with_list_of_now(variable))
    }

    pub(super) fn display(&self) -> Display {
        Display::new(self.choices.settings.clone(), self.app)
    }

    /// Whether the model gets a hash in place of each id.
    pub(super) fn hides_ids(&self) -> bool {
        self.choices.hides_ids && self.app.is_pii_safe()
    }

    pub(super) fn variables(&self) -> &Variables {
        &self.variables
    }
}

impl LiveProfile {
    /// `warned` says which warnings the log has already.
    pub(super) fn load(
        app: &'static dyn App,
        home: &Path,
        warned: Warned,
    ) -> Result<Self, ProfileError> {
        Self::with(app, home, managed_dir(), &Variables::of_process(), warned)
    }

    pub(super) fn with(
        app: &'static dyn App,
        home: &Path,
        managed: Option<PathBuf>,
        process: &BTreeMap<String, String>,
        warned: Warned,
    ) -> Result<Self, ProfileError> {
        // Before the read, so a change during the read counts as a change.
        let files = versions(home, managed.as_deref());
        let mut variables = Variables::start_after_the_loader(home, managed.as_deref(), process)?;
        let profile = AppProfile::load(
            app,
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
            own_rules: app.own_rules(&profile, &variables),
            profile: Arc::new(profile),
            files,
            variables: Arc::new(variables),
            failed: None,
            busy,
            is_before_first_busy: true,
        };
        Ok(Self {
            app,
            home: home.to_owned(),
            managed,
            pauses: Pauses::of(&settings["display"]),
            warned,
            state: Mutex::new(state),
            relay: OnceLock::new(),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reads the lists again if `config.yaml` changed. After a mistake in the file, the old lists stay and the next
    /// call tries again.
    fn refresh(&self, state: &mut State) {
        if !self.app.has_live_lists() {
            return;
        }
        let managed = self.managed.as_deref();
        let files = versions(&self.home, managed);
        if files == state.files {
            return;
        }
        match AppProfile::load(
            self.app,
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
                    let name = self.app.log_name();
                    warn!(target: "gateway.platforms._shared", "[{name}] config.yaml changed but cannot be loaded; keeping the current allowlists: {error}");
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
            let profile = AppProfile::load(
                self.app,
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

    /// A new connection reads the rules of the bot for the people who write to it.
    pub(super) fn settle_own_rules(&self) {
        let mut state = self.state();
        state.own_rules = self.app.own_rules(&state.profile, &state.variables);
    }

    /// The settings of this moment, with the lists of the last event.
    pub(crate) fn now(&self) -> Moment {
        reading(|| {
            let state = self.state();
            Moment {
                app: self.app,
                home: self.home.clone(),
                profile: Arc::clone(&state.profile),
                choices: Choices::of(&self.home),
                variables: Arc::clone(&state.variables),
                own_rules: state.own_rules.clone(),
                busy: state.busy,
            }
        })
    }

    /// The settings for an event of the app. A changed list of `config.yaml` counts at once. As in Hermes
    /// (`refresh_live_gate_extra`), nothing else reads the lists again, or warns that it cannot.
    pub(super) fn at_an_event(&self) -> Moment {
        reading(|| self.refresh(&mut self.state()));
        self.now()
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
    pub(in crate::gateway) fn variable(&self, name: &str) -> Option<String> {
        self.state().variables.value(name).map(str::to_owned)
    }

    /// `config.yaml` with the administrator overlay. It is empty when the gateway cannot use it (`with_yaml_fallback`).
    pub(super) fn usable_yaml(&self) -> Value {
        let variables = Arc::clone(&self.state().variables);
        // The log has the lines about the text of the file already, from the load of the settings.
        let layers = Warned::of_the_next_app()
            .for_all(|| yaml_layers(&self.home, self.managed.as_deref(), variables.all()));
        match layers {
            Ok((yaml, _)) => yaml,
            Err(error) => {
                warn_unusable_yaml(&self.home, &error);
                Value::Null
            }
        }
    }

    /// Unmerged `<home>/config.yaml` and administrator overlay for `UrlPolicy::read`, read
    /// independently without gateway block validation (`_resolve_allow_private_urls` /
    /// `_managed_allow_private_urls`).
    pub(super) fn raw_policy_layers(&self) -> (Value, Value) {
        reading(|| {
            let profile = settings_alone(&self.home)
                .ok()
                .filter(|yaml| matches!(yaml, Yaml::Map(_)))
                .map_or(Value::Null, |yaml| yaml.to_json());
            let managed = managed_config(self.managed.as_deref()).map_or(Value::Null, |yaml| {
                // Hermes expands `${VAR}` in managed config against process env only.
                expand_texts(&yaml, &|text| {
                    expand_variables(&text, |name| std::env::var(name).ok())
                })
                .to_json()
            });
            (profile, managed)
        })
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

    /// The same as [`Moment::people`], without a look at the files of the settings.
    pub(super) fn people(&self) -> Option<WhatsAppPeople> {
        let user_home = self.variable("HOME");
        self.app
            .people(&self.home, &self.profile(), user_home.as_deref())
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

    pub(crate) fn profile(&self) -> Arc<AppProfile> {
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
