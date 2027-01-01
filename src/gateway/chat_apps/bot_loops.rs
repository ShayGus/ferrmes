//! Two bots that answer each other would never stop. This guard ends such an exchange.
//!
//! Ported from `gateway/bot_loop_guard.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use ferrmes_channels::python_text;
use rustix::time::{ClockId, clock_gettime};
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use tracing::info;

use super::{config::truth_token, strip};

const LOG: &str = "gateway.bot_loop_guard";

/// `gateway.bot_loop_guard` of `config.yaml`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BotLoopSettings {
    is_on: bool,
    max_events: usize,
    window_seconds: f64,
    cooldown_seconds: f64,
    max_hops: usize,
    answers_an_answer: bool,
}

impl Default for BotLoopSettings {
    fn default() -> Self {
        Self {
            is_on: true,
            max_events: 20,
            window_seconds: 300.,
            cooldown_seconds: 600.,
            max_hops: 4,
            answers_an_answer: false,
        }
    }
}

impl BotLoopSettings {
    /// A value that makes no sense keeps the default.
    pub(super) fn of(yaml: &Value) -> Self {
        let block = &yaml["gateway"]["bot_loop_guard"];
        let ours = Self::default();
        let flag = |name: &str, default| truth_token(&python_text(&block[name])).unwrap_or(default);
        let seconds = |name: &str, default| positive(&block[name]).unwrap_or(default);
        let count = |name: &str, default| {
            let count = positive(&block[name]).filter(|count| *count >= 1. && count.fract() == 0.);
            count
                .and_then(|count| format!("{count:.0}").parse().ok())
                .unwrap_or(default)
        };
        Self {
            is_on: flag("enabled", ours.is_on),
            max_events: count("max_events", ours.max_events),
            window_seconds: seconds("window_seconds", ours.window_seconds),
            cooldown_seconds: seconds("cooldown_seconds", ours.cooldown_seconds),
            max_hops: count("max_hops", ours.max_hops),
            answers_an_answer: flag("bot_replies_expect_reply", ours.answers_an_answer),
        }
    }
}

fn positive(value: &Value) -> Option<f64> {
    let number = match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => strip(text).replace('_', "").parse().ok(),
        _ => None,
    };
    number.filter(|number| *number > 0.)
}

/// What the count of the messages of bots says about one more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Count {
    Allowed,
    /// This message was one too many.
    Tripped,
    CoolingDown,
}

/// What the rules for an exchange of bots say about a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Chain {
    Goes,
    Ended(&'static str),
}

/// How a turn ended.
#[derive(Clone, Debug)]
pub(crate) enum TurnEnd {
    Finished,
    /// The provider refused the account, and a retry gives the same. `resets_in` says when it takes it again.
    Refused {
        reason: &'static str,
        resets_in: Option<Duration>,
    },
    /// Somebody stopped it, or it failed in a way that a retry can fix.
    Other,
}

/// The exchanges of bots in all chats, by chat.
#[derive(Default)]
pub(crate) struct BotLoopGuard(Mutex<State>);

#[derive(Default)]
struct State {
    events: HashMap<String, VecDeque<f64>>,
    cooldowns: HashMap<String, f64>,
    chains: HashMap<String, Exchange>,
    swept: f64,
    #[cfg(test)]
    clock: Option<f64>,
}

/// What bots wrote in a chat since the last person did.
#[derive(Default)]
struct Exchange {
    hold: Option<Hold>,
    hops: usize,
    asks: HashSet<(String, [u8; 32])>,
    replied_to: String,
    updated: f64,
}

enum Hold {
    UntilAPersonWrites,
    Until(f64),
}

impl Exchange {
    fn is_held(&self, now: f64) -> bool {
        match self.hold {
            None => false,
            Some(Hold::UntilAPersonWrites) => true,
            Some(Hold::Until(end)) => now < end,
        }
    }
}

impl State {
    /// Also counts the time in which the computer sleeps.
    #[cfg_attr(
        not(test),
        expect(clippy::unused_self, reason = "a test gives the state a clock")
    )]
    fn now(&self) -> f64 {
        #[cfg(test)]
        if let Some(clock) = self.clock {
            return clock;
        }
        let time = clock_gettime(ClockId::Boottime);
        let seconds = Duration::new(
            u64::try_from(time.tv_sec).unwrap_or_default(),
            u32::try_from(time.tv_nsec).unwrap_or_default(),
        );
        seconds.as_secs_f64()
    }

    /// Forgets quiet chats, at most once in each window.
    fn sweep(&mut self, now: f64, settings: &BotLoopSettings) {
        if now - self.swept < settings.window_seconds {
            return;
        }
        self.swept = now;
        let oldest = now - settings.window_seconds;
        self.events
            .retain(|_, events| events.back().is_some_and(|last| *last > oldest));
        self.cooldowns.retain(|_, end| *end > now);
        self.chains.retain(|_, chain| {
            chain.is_held(now) || now - chain.updated <= settings.cooldown_seconds
        });
    }

    fn is_cooling_down(&self, chat: &str, now: f64) -> bool {
        self.cooldowns.get(chat).is_some_and(|end| *end > now)
    }
}

impl BotLoopGuard {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[cfg(test)]
    pub(super) fn set_clock(&self, seconds: f64) {
        self.state().clock = Some(seconds);
    }

    pub(super) fn is_blocked(&self, settings: &BotLoopSettings, chat: &str) -> bool {
        let state = self.state();
        settings.is_on && state.is_cooling_down(chat, state.now())
    }

    /// Counts one message of a bot. Too many in a short time stop the bots of this chat for some minutes.
    pub(super) fn count(&self, settings: &BotLoopSettings, chat: &str) -> Count {
        if !settings.is_on {
            return Count::Allowed;
        }
        let mut state = self.state();
        let now = state.now();
        state.sweep(now, settings);
        if state.is_cooling_down(chat, now) {
            return Count::CoolingDown;
        }
        let events = state.events.entry(chat.to_owned()).or_default();
        let oldest = now - settings.window_seconds;
        while events.front().is_some_and(|event| *event <= oldest) {
            events.pop_front();
        }
        if events.len() >= settings.max_events {
            events.clear();
            state
                .cooldowns
                .insert(chat.to_owned(), now + settings.cooldown_seconds);
            return Count::Tripped;
        }
        events.push_back(now);
        Count::Allowed
    }

    /// The rules for an exchange. A message of a person starts a new one.
    pub(super) fn follow(
        &self,
        settings: &BotLoopSettings,
        chat: &str,
        sender: &str,
        text: &str,
        is_bot: bool,
    ) -> Chain {
        if !settings.is_on {
            return Chain::Goes;
        }
        let mut state = self.state();
        let now = state.now();
        state.sweep(now, settings);
        if !is_bot {
            state.chains.remove(chat);
            return Chain::Goes;
        }
        let chain = state.chains.entry(chat.to_owned()).or_default();
        if chain.is_held(now) {
            return Chain::Ended("held");
        }
        if chain.hold.is_some() || now - chain.updated > settings.cooldown_seconds {
            *chain = Exchange::default();
        }
        chain.updated = now;
        let words = text.split(|sign: char| strip(sign.encode_utf8(&mut [0; 4])).is_empty());
        let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
        let ask = (sender.to_owned(), Sha256::digest(words.join(" ")).into());
        if chain.asks.contains(&ask) {
            return Chain::Ended("duplicate");
        }
        if !settings.answers_an_answer && chain.replied_to == sender {
            return Chain::Ended("reply_to_reply");
        }
        if chain.hops >= settings.max_hops {
            return Chain::Ended("max_hops");
        }
        chain.hops += 1;
        chain.asks.insert(ask);
        Chain::Goes
    }

    /// Notes that an answer went out to a bot. Its next message then answers an answer.
    pub(crate) fn note_reply(&self, settings: &BotLoopSettings, chat: &str, bot: &str) {
        if settings.is_on
            && let Some(chain) = self.state().chains.get_mut(chat)
        {
            bot.clone_into(&mut chain.replied_to);
        }
    }

    /// Notes how a turn ended. After a refused account, each turn that a bot starts would fail the same way.
    pub(crate) fn settle(&self, settings: &BotLoopSettings, chat: &str, end: &TurnEnd) {
        if !settings.is_on {
            return;
        }
        let mut state = self.state();
        let now = state.now();
        let (hold, reason) = match end {
            TurnEnd::Other => return,
            TurnEnd::Finished => {
                if state
                    .chains
                    .get(chat)
                    .is_some_and(|chain| chain.hold.is_some())
                {
                    state.chains.remove(chat);
                }
                return;
            }
            TurnEnd::Refused {
                resets_in: Some(time),
                ..
            } if time.is_zero() => return,
            TurnEnd::Refused { reason, resets_in } => (resets_in, reason),
        };
        let chain = state.chains.entry(chat.to_owned()).or_default();
        chain.updated = now;
        chain.hold = Some(hold.map_or(Hold::UntilAPersonWrites, |time| {
            Hold::Until(now + time.as_secs_f64())
        }));
        let shown = format!("('', 'telegram', {})", ferrmes_types::str_repr(chat));
        match hold {
            None => {
                info!(target: LOG, "Bot loop guard is holding {shown} after a {reason} failure: bot messages start no turn until a human message arrives.");
            }
            Some(time) => {
                info!(target: LOG, "Bot loop guard is holding {shown} for {:.0}s, until its {reason} limit resets.", time.as_secs_f64());
            }
        }
    }
}
