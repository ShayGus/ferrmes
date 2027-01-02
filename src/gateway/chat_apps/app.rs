//! What one chat app has to say about itself. All else in this folder is the same for each of them.
//!
//! It is the part of `PlatformEntry` in `gateway/platform_registry.py` of Hermes Agent v1.0.8 that this gateway needs.

use std::{error::Error, path::Path, sync::Arc, time::Duration};

use ferrmes_channels::{
    Channel, FileCache, Platform, SettingsError, WhatsAppPeople, WhatsAppRules,
};
use serde_json::{Map, Value};

use super::{
    config::{AppProfile, Bridge, Warned},
    display::Shown,
    live::LiveProfile,
    port::Port,
    variables::Variables,
};

/// Why an app has no connection with the settings of now. The log gets the text.
pub(crate) type NoChannel = Box<dyn Error + Send + Sync>;

/// A chat app of the gateway. A new one implements the methods without a body. The others are for an app that differs
/// from what Hermes does for all of them.
pub(crate) trait App: Send + Sync {
    fn platform(&self) -> Platform;

    /// The variable with the chat that gets the messages which answer nobody (`cron_deliver_env_var`).
    fn home_variable(&self) -> &'static str;

    /// Whether that variable gives the app its home channel (`env_overrides`), and not only timed jobs.
    fn has_home_in_variable(&self) -> bool {
        true
    }

    /// What a chat shows while no setting says it (`display_tier` and `display_overrides`).
    fn shown(&self) -> Shown;

    /// Takes the settings that only this app has from the variables. What the app needs to connect turns it on, see
    /// [`AppProfile::turn_on`].
    fn take_variables(&self, profile: &mut AppProfile, variables: &Variables, warned: &Warned);

    /// Whether the settings have all that the app needs to connect (`is_connected`).
    fn can_connect(&self, profile: &AppProfile) -> bool;

    /// Whether a connection of the app can start (`check_fn`). An app that counts as connected can still lack something.
    fn can_start(&self, _profile: &AppProfile) -> bool {
        true
    }

    /// Whether the gateway has the adapter of the app. Only a relay without an address has none.
    fn is_registered(&self, _live: &Arc<LiveProfile>) -> bool {
        true
    }

    /// What the log says after a start that could not be (`install_hint`), with the space before it.
    fn install_hint(&self) -> &'static str {
        ""
    }

    /// A new connection with the settings of now (`adapter_factory`). An error says that only other settings help.
    fn channel(
        &self,
        live: &Arc<LiveProfile>,
        gateway: Arc<Port>,
        files: FileCache,
    ) -> Result<Arc<dyn Channel>, NoChannel>;

    /// The setting that no connection can be made with. The gateway does not start with it, as in Hermes, where the error
    /// of the constructor ends the start.
    fn wrong_setting(&self, _live: &LiveProfile) -> Option<String> {
        None
    }

    /// Whether people write here. A program starts the turns of any other app: its connection checked who sent the
    /// request, nobody can answer a question, and what comes back stays as the agent wrote it.
    fn is_for_people(&self) -> bool {
        true
    }

    /// Whether its connection checked who writes, so no list of allowed people counts (`authorization_is_upstream`).
    fn checks_senders(&self) -> bool {
        false
    }

    /// The name in the settings and in the files.
    fn name(&self) -> &'static str {
        self.platform().as_str()
    }

    /// The name in the log lines of its connection.
    fn log_name(&self) -> &'static str {
        self.platform().log_name()
    }

    /// The name of the app for a person (`label`).
    fn label(&self) -> &'static str {
        self.log_name()
    }

    /// The name of a variable of this app, such as `ALLOWED_USERS`.
    fn variable(&self, rest: &str) -> String {
        format!("{}_{rest}", self.name().to_uppercase())
    }

    /// The start of the names of its variables that do not begin with the name of the app
    /// (`_PLATFORM_ENV_PREFIX_ALIASES` in `hermes_cli/profile_channels.py`).
    fn other_variables(&self) -> Option<&'static str> {
        None
    }

    /// The variable of the only key that the app needs. The start of the gateway says if it cannot be right.
    fn token_variable(&self) -> Option<&'static str> {
        None
    }

    /// The settings of a block that go into `extra` for this app and for no other one.
    fn own_keys(&self) -> &'static [&'static str] {
        &[]
    }

    /// Gives the variables what the block of this app in `config.yaml` sets, and returns what belongs into `extra`
    /// (`apply_yaml_config_fn`).
    fn bridge(
        &self,
        _bridge: &mut Bridge,
        _yaml: &Value,
        _block: &Map<String, Value>,
    ) -> Result<Map<String, Value>, SettingsError> {
        Ok(Map::new())
    }

    /// The same for a setting of this app at the top of `config.yaml`.
    fn bridge_top(
        &self,
        _bridge: &mut Bridge,
        _yaml: &Value,
        _platforms: &mut Map<String, Value>,
    ) -> Result<(), SettingsError> {
        Ok(())
    }

    /// Whether variables name the groups, and the people of groups, that may use the bot.
    fn has_group_lists(&self) -> bool {
        false
    }

    /// Whether the people of `allow_from` may also use the bot in groups (`allow_from_covers_groups`).
    fn allow_from_covers_groups(&self) -> bool {
        false
    }

    /// Whether a changed list in `config.yaml` counts for the next message (`refresh_live_gate_extra`). The others get it
    /// with the next look of the gateway at its files.
    fn has_live_lists(&self) -> bool {
        false
    }

    /// Whether a stranger gets no answer while the settings of this app do not ask for one.
    fn ignores_strangers(&self) -> bool {
        false
    }

    /// Whether the app itself goes on with what waited for it before the start.
    fn has_own_queue(&self) -> bool {
        false
    }

    /// Whether the state file says that the connection ended with the gateway (`_mark_disconnected`).
    fn tells_its_end(&self) -> bool {
        true
    }

    /// Whether a setting can let other bots in (`allow_bots_env`).
    fn can_allow_bots(&self) -> bool {
        false
    }

    /// Whether `privacy.redact_pii` hides the ids of this app from the model (`pii_safe`). Other apps need their ids in an
    /// answer, for example to name a person.
    fn is_pii_safe(&self) -> bool {
        true
    }

    /// Whether the state file says why a connection that lives receives no messages (`DEGRADED_STATUS_CODE`).
    fn names_its_trouble(&self) -> bool {
        false
    }

    /// Whether the bot itself can let everybody in, with `dm_policy` or `group_policy` (`own_policy_env`).
    fn has_own_policies(&self) -> bool {
        false
    }

    /// The rules that the bot itself has for the people who write to it (`OwnAccessPolicyMixin`).
    fn own_rules(&self, _profile: &AppProfile, _variables: &Variables) -> Option<WhatsAppRules> {
        None
    }

    /// Who is who, if a person can have more than one id. `user_home` is the folder that `~` means.
    fn people(
        &self,
        _home: &Path,
        _profile: &AppProfile,
        _user_home: Option<&str>,
    ) -> Option<WhatsAppPeople> {
        None
    }

    /// The time of a try to connect at the start, and of each later one. At the start, the gateway waits for it.
    fn times_to_connect(&self) -> (Duration, Duration) {
        const USUAL: Duration = Duration::from_secs(30);
        (USUAL, USUAL)
    }

    /// A message that comes so soon after the first one of a turn belongs to it, so it does not stop the turn. Gives the
    /// variable with the seconds, and the usual ones.
    fn followup_grace(&self) -> Option<(&'static str, f64)> {
        None
    }
}
