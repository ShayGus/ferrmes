//! What the gateway does for `Agent2Agent` and for no other chat app. Another agent writes here, and each context that it
//! names is a chat.
//!
//! Ported from `plugins/platforms/a2a/__init__.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

mod runtime;

use std::sync::Arc;

use ferrmes_channels::{A2aChannel, A2aSettings, Channel, FileCache, Platform};
use serde_json::Value;

use super::{
    app::{App, NoChannel},
    config::{AppProfile, Warned},
    display::{Shown, is_true},
    live::LiveProfile,
    port::Port,
    variables::{Variables, is_blank},
};
use crate::gateway::home::named_profile;

const PORT: &str = "A2A_PORT";

pub(crate) struct AgentToAgent;

impl App for AgentToAgent {
    fn platform(&self) -> Platform {
        Platform::A2A
    }

    fn home_variable(&self) -> &'static str {
        "A2A_HOME_CHANNEL"
    }

    /// Only timed jobs read it in Hermes.
    fn has_home_in_variable(&self) -> bool {
        false
    }

    fn shown(&self) -> Shown {
        Shown::UNTOLD
    }

    /// Hermes writes no warning about a port beside an explicit `enabled: false`.
    fn take_variables(&self, profile: &mut AppProfile, variables: &Variables, _warned: &Warned) {
        profile.is_on_in_variables = variables.value(PORT).is_some_and(|port| !is_blank(port));
        if is_asked_for(profile) {
            profile.switch_on();
        }
    }

    /// `enabled: true` alone starts the server, and the model does not read about it among the connected platforms.
    fn can_connect(&self, profile: &AppProfile) -> bool {
        profile.has_key() || is_asked_for(profile)
    }

    fn channel(
        &self,
        live: &Arc<LiveProfile>,
        gateway: Arc<Port>,
        _files: FileCache,
    ) -> Result<Arc<dyn Channel>, NoChannel> {
        Ok(Arc::new(A2aChannel::new(settings(live)?, gateway)))
    }

    fn checks_senders(&self) -> bool {
        true
    }

    /// The id of an agent is its name.
    fn is_pii_safe(&self) -> bool {
        false
    }
}

fn is_asked_for(profile: &AppProfile) -> bool {
    profile.is_on_in_variables || profile.extra.get("enabled").is_some_and(is_true)
}

fn settings(live: &Arc<LiveProfile>) -> Result<A2aSettings, String> {
    let home = live.home();
    let name = named_profile(home).map_or("default", |(_, name)| name);
    let extra = Value::Object(live.profile().extra.clone());
    let config = live.now().choices.settings;
    let variables = Arc::clone(live);
    A2aSettings::read(home.to_owned(), name, &extra, &config, move |name| {
        variables.variable(name)
    })
}
