//! What happens with a message before a turn starts, and what a person gets who may not use the bot.
//!
//! Ported from `gateway/run_inbound.py` and `gateway/run_inbound_unauthorized.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use std::{collections::VecDeque, sync::Mutex, sync::PoisonError};

use ferrmes_channels::{ChatKind, MessageEvent, SessionSource};
use tracing::{debug, warn};

use super::{
    access::Access,
    config::{HomeChannel, UnauthorizedDm},
    session_context::one_line,
};

const LOG: &str = "gateway.run";
const RATE_LIMITED: &str =
    "Too many pairing requests right now. Wait a few minutes, then send your message again.";
const DECLINE: &str = "Hi! I'm a personal assistant and can only chat with my owner, so I can't help you directly. Sorry!";
/// A stranger chooses their name, so the owner sees only a short part of it.
const MAX_NAME_SIGNS: usize = 64;
/// A bot with new ids all the time must not fill the memory.
const MAX_SEEN: usize = 2048;

/// What the gateway does with a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    Admitted,
    Dropped,
    /// The sender may not use the bot and gets this text.
    Answer(String),
    /// The sender gets nothing. The owner gets this text, as a warning, in their home channel.
    TellOwner(HomeChannel, String),
}

/// The strangers about whom the owner knows already.
#[derive(Default)]
pub(crate) struct Seen(Mutex<VecDeque<String>>);

impl Seen {
    fn is_first(&self, user: &str) -> bool {
        let mut seen = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let known = seen.iter().position(|id| id == user);
        if let Some(at) = known {
            seen.remove(at);
        }
        seen.push_back(user.to_owned());
        if seen.len() > MAX_SEEN {
            seen.pop_front();
        }
        known.is_none()
    }
}

impl Access {
    /// Decides about a new message. It waits for the lock of the pairing store, so call it where a thread may block.
    pub(crate) fn admit(&self, event: &MessageEvent) -> Entry {
        let source = &event.source;
        let live = self.live_of(source);
        let app = live.app.name();
        if self.may_use(source) {
            let now = live.now();
            let is_admitted = self.admit_bot(&now, source, &event.text);
            return if is_admitted {
                Entry::Admitted
            } else {
                Entry::Dropped
            };
        }
        let Some(user) = source.user_id.as_deref() else {
            debug!(target: LOG, "Ignoring message with no user_id from {app}");
            return Entry::Dropped;
        };
        let now = live.now();
        // A bot cannot ask for a code, and an answer to it would go on with the loop.
        let behavior = (source.chat_kind == ChatKind::Direct && !source.is_bot)
            .then(|| Self::for_strangers(&now));
        if behavior == Some(UnauthorizedDm::Ignore) {
            return self.report(now.profile.home_channel.as_ref(), source, user);
        }
        warn!(target: LOG, "Unauthorized user: {user} on {app}");
        match behavior {
            Some(UnauthorizedDm::Pair) => self.offer_code(user, source),
            Some(UnauthorizedDm::Decline) => self.decline(user, &now.profile.decline_message),
            _ => Entry::Dropped,
        }
    }

    fn offer_code(&self, user: &str, source: &SessionSource) -> Entry {
        let app = self.live.app.name();
        if self.pairing.is_rate_limited(app, user) {
            return Entry::Dropped;
        }
        let name = source.user_name.as_deref().unwrap_or_default();
        let code = self.pairing.generate_code(app, user, name);
        match code {
            Ok(Some(code)) => Entry::Answer(format!(
                "Hi! I don't recognize you yet, so I can't reply until the person running this bot approves you.\n\nYour pairing code: `{code}` (valid for 1 hour)\n\nIf you run this bot, open a terminal and run: `ferrmes pairing approve {app} {code}`. Otherwise send that command to the bot owner. After approval, send your message again."
            )),
            Ok(None) => {
                if let Err(error) = self.pairing.record_rate_limit(app, user) {
                    warn!(target: LOG, "Could not record a rate limit on {app}: {error}");
                }
                Entry::Answer(RATE_LIMITED.to_owned())
            }
            Err(error) => {
                warn!(target: LOG, "Could not record a pairing code on {app}: {error}");
                Entry::Dropped
            }
        }
    }

    fn decline(&self, user: &str, text: &str) -> Entry {
        let app = self.live.app.name();
        if self.pairing.has_recent_decline(app, user) {
            return Entry::Dropped;
        }
        if let Err(error) = self.pairing.record_decline(app, user) {
            warn!(target: LOG, "Could not record an unauthorized-DM decline on {app}: {error}");
            return Entry::Dropped;
        }
        let text = if text.is_empty() { DECLINE } else { text };
        Entry::Answer(text.to_owned())
    }

    fn report(&self, channel: Option<&HomeChannel>, source: &SessionSource, user: &str) -> Entry {
        let name = source.user_name.as_deref().unwrap_or_default();
        let hint = |program| self.owner_hint(program, user, name);
        // The log keeps the text of Hermes, and a message to a person has the name of ferrmes.
        warn!(target: LOG, "Unauthorized user (ignored): {}", hint("hermes"));
        if !self.seen.is_first(user) {
            return Entry::Dropped;
        }
        // If the home channel is the chat of the stranger, the text would go to them.
        match channel.filter(|channel| channel.chat_id != source.chat_id) {
            Some(channel) => Entry::TellOwner(channel.clone(), format!("⚠️ {}", hint("ferrmes"))),
            None => Entry::Dropped,
        }
    }

    /// Who wrote, and how the owner lets them in.
    fn owner_hint(&self, program: &str, user: &str, name: &str) -> String {
        // Without these signs a name cannot call people or show a link.
        let name: String = one_line(name, MAX_NAME_SIGNS)
            .chars()
            .filter(|sign| !"@<>[]()`*_~#".contains(*sign))
            .collect();
        let who = match super::strip(&name) {
            "" => user.to_owned(),
            name => format!("{name} ({user})"),
        };
        let home = crate::gateway::shown_path(self.live.home());
        let app = self.live.app;
        let (list, app) = (app.variable("ALLOWED_USERS"), app.name());
        format!(
            "Dropped a message from unrecognized {app} user {who}. If that is you or someone you trust, add the ID to {list} in {home}/.env and restart the gateway; or set `unauthorized_dm_behavior: pair` for {app} in {home}/config.yaml so unknown senders receive a pairing code you can approve with `{program} pairing approve {app} <code>`."
        )
    }
}
