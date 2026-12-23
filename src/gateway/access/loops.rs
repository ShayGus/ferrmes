//! Stops bots that answer each other without end. It is `gateway/bot_loop_guard.py` and `gateway/bot_peer_notices.py`
//! of Hermes.
//!
//! Two bots in one chat can talk forever, and each answer costs money. So a chat takes only some messages of bots in a
//! time, a bot gets only a few answers in a row, and a bot that only answers an answer gets none. A person who writes
//! starts all this again.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::ask::{Done, except, must};
use crate::gateway::{
    python::{known_repr, number, strip, words, yes_or_no},
    rules::{
        Answer, Call, Rule,
        live::Live,
        values::{Object, Record, Truth, Tuple, is_true, to_text},
    },
};

const GUARD: &str = "_number";
const SETTINGS: &str = "_settings()";
const NOW: &str = "_clock()";
/// The settings can change while the gateway runs, so each call reads them.
const NEEDS: &[&str] = &[GUARD, SETTINGS, NOW];

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.bot_peer_notices:automatic_notices_allowed",
        &[".source.is_bot"],
        |call| Some((call.need(".source.is_bot") != Some(Value::Bool(true))).into()),
    ),
    Rule::plain("gateway.bot_loop_guard:settings_from_config", &[], |call| {
        let config: Value = call.get("cfg")?;
        Settings::of(&config["gateway"]["bot_loop_guard"])?.answer()
    }),
    Rule::plain(
        "gateway.bot_loop_guard:configured_bot_user",
        &[".platform_config.extra"],
        |call| is_known_bot(call).map(Answer::from),
    ),
    Rule::flow("gateway.bot_loop_guard:load_settings", &[], |call| {
        Box::pin(async move {
            match load(&call).await {
                Ok(settings) => settings?.answer(),
                Err(error) => Some(Answer::raises(error)),
            }
        })
    }),
    Rule::plain("gateway.bot_loop_guard:BotLoopGuard.__init__", &[], |_| {
        let field = |name| serde_json::to_value(Object::argument(name)).ok();
        let answer = Answer::from(Value::Null)
            .changes("self._settings", field("settings")?)
            .changes("self._clock", field("clock")?);
        Some(answer.changes("self._number", Guards::add()))
    }),
    Rule::plain(
        "gateway.bot_loop_guard:BotLoopGuard.tracked_conversations",
        &[GUARD],
        |call| Some(guards().get(call)?.messages.len().into()),
    ),
    Rule::plain(
        "gateway.bot_loop_guard:BotLoopGuard.tracking_chains",
        &[GUARD],
        |call| Some((!guards().get(call)?.chains.is_empty()).into()),
    ),
    Rule::plain(
        "gateway.bot_loop_guard:BotLoopGuard.blocked",
        NEEDS,
        |call| {
            let Turn {
                settings,
                now,
                chat,
            } = Turn::of(call)?;
            Some((settings.enabled && guards().get(call)?.is_paused(&chat, now)).into())
        },
    ),
    Rule::plain("gateway.bot_loop_guard:BotLoopGuard.admit", NEEDS, |call| {
        let Turn {
            settings,
            now,
            chat,
        } = Turn::of(call)?;
        verdict(if settings.enabled {
            guards().get(call)?.count(chat, now, &settings)
        } else {
            Verdict::Off
        })
    }),
    Rule::plain(
        "gateway.bot_loop_guard:BotLoopGuard.chain_admit",
        NEEDS,
        |call| {
            let Turn {
                settings,
                now,
                chat,
            } = Turn::of(call)?;
            let sender = call.get::<Truth>("is_bot")?.0.then(|| call.get("sender"));
            let text = call.get::<Option<String>>("text")?.unwrap_or_default();
            verdict(match sender {
                _ if !settings.enabled => Verdict::Off,
                None => guards().get(call)?.person(&chat, now, &settings),
                Some(sender) => guards()
                    .get(call)?
                    .next_hop(chat, now, &settings, sender?, &text),
            })
        },
    ),
    Rule::plain(
        "gateway.bot_loop_guard:BotLoopGuard.settle_turn",
        &[GUARD, SETTINGS, NOW, "time:time()"],
        settle,
    ),
    Rule::plain("gateway.bot_loop_guard:BotLoopGuard.hold", NEEDS, |call| {
        let Turn {
            settings,
            now,
            chat,
        } = Turn::of(call)?;
        if settings.enabled {
            let end = call.get::<Option<f64>>("seconds")?;
            guards()
                .get(call)?
                .hold(chat, now, end.map(|seconds| now + seconds));
        }
        Some(Value::Null.into())
    }),
    Rule::plain(
        "gateway.bot_loop_guard:BotLoopGuard.release",
        &[GUARD],
        |call| {
            guards().get(call)?.release(&chat(call)?);
            Some(Value::Null.into())
        },
    ),
    Rule::plain(
        "gateway.bot_loop_guard:BotLoopGuard.note_reply",
        &[GUARD, SETTINGS],
        |call| {
            let Record {
                fields: settings, ..
            } = call.need::<Record<Settings>>(SETTINGS)?;
            if settings.enabled
                && let Some(chain) = guards().get(call)?.chains.get_mut(&chat(call)?)
            {
                chain.answered = call.get("recipient")?;
            }
            Some(Value::Null.into())
        },
    ),
];

/// `gateway.bot_loop_guard` in the settings.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
struct Settings {
    enabled: bool,
    /// So many messages of bots in `window_seconds` are fine. After them, the chat takes none for `cooldown_seconds`.
    max_events: usize,
    window_seconds: f64,
    cooldown_seconds: f64,
    /// So many answers to bots in a row are fine.
    max_hops: usize,
    /// A bot that answers an answer gets one again.
    bot_replies_expect_reply: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            max_events: 20,
            window_seconds: 300.0,
            cooldown_seconds: 600.0,
            max_hops: 4,
            bot_replies_expect_reply: false,
        }
    }
}

impl Settings {
    /// A value that makes no sense counts as the default. `None` is something that only Python can read.
    fn of(block: &Value) -> Option<Self> {
        let normal = Self::default();
        if !block.is_object() {
            return Some(normal);
        }
        let word = |name, default| Some(yes_or_no(&to_text(&block[name])?, default));
        // It is `gateway.bot_loop_guard:_as_positive` of Hermes.
        let positive = |name: &str| {
            let value = &block[name];
            number(value).filter(|number| !value.is_boolean() && *number > 0.0)
        };
        // It is `gateway.bot_loop_guard:_as_positive_int` of Hermes.
        let count = |name, default: usize| match positive(name) {
            // Python cannot make a whole number of it, and says so with an error.
            Some(number) if number.is_infinite() => None,
            Some(number) if number >= 1.0 && number.fract() == 0.0 => {
                format!("{number:.0}").parse().ok()
            }
            _ => Some(default),
        };
        Some(Self {
            enabled: word("enabled", normal.enabled)?,
            max_events: count("max_events", normal.max_events)?,
            window_seconds: positive("window_seconds").unwrap_or(normal.window_seconds),
            cooldown_seconds: positive("cooldown_seconds").unwrap_or(normal.cooldown_seconds),
            max_hops: count("max_hops", normal.max_hops)?,
            bot_replies_expect_reply: word(
                "bot_replies_expect_reply",
                normal.bot_replies_expect_reply,
            )?,
        })
    }

    fn answer(self) -> Option<Answer> {
        Answer::of(&Record {
            class: "gateway.bot_loop_guard:BotLoopGuardSettings".to_owned(),
            fields: self,
        })
    }
}

/// The settings in the file of now. The normal ones count if nobody can read the file.
async fn load(call: &Call) -> Done<Option<Settings>> {
    let config = Live::name(call, "hermes_cli.config:load_config_readonly");
    let block = async {
        let config = must(config.make("", json!([])).await?)?;
        let mut block: Value = config.call("get", json!(["gateway"])).await?;
        Ok(block["bot_loop_guard"].take())
    };
    Ok(match except(block.await)? {
        Ok(block) => Settings::of(&block),
        Err(_) => Some(Settings::default()),
    })
}

/// Some chat apps do not say who is a bot. Then the owner can name the bots in `bot_users`.
fn is_known_bot(call: &Call) -> Option<bool> {
    let user: Value = call.get("user_id")?;
    if user.is_null() || user == "" {
        return Some(false);
    }
    let user = to_text(&user)?;
    let extra: Option<Value> = call.maybe(".platform_config.extra").ok()?;
    let bots = extra.and_then(|mut extra| Some(extra.get_mut("bot_users")?.take()));
    let bots = match &bots {
        Some(Value::String(bots)) => {
            return Some(bots.split(',').any(|bot| strip(bot) == user));
        }
        Some(Value::Array(bots)) => bots,
        Some(Value::Object(bots)) => match bots.iter().next()? {
            (tag, Value::Array(bots)) if tag == "$tuple" => bots,
            (tag, Value::Array(items)) if tag == "$set" && bots["frozen"] == false => items,
            _ => return Some(false),
        },
        _ => return Some(false),
    };
    let bots: Option<Vec<_>> = bots.iter().map(to_text).collect();
    Some(bots?.iter().any(|bot| strip(bot) == user))
}

/// The guards of this program, by their numbers. The Python object of a guard has the number.
#[derive(Default)]
struct Guards {
    all: HashMap<u64, Guard>,
    last: u64,
}

impl Guards {
    fn add() -> u64 {
        let mut guards = guards();
        guards.last += 1;
        let number = guards.last;
        guards.all.insert(number, Guard::default());
        number
    }

    fn get(&mut self, call: &Call) -> Option<&mut Guard> {
        self.all.get_mut(&call.need(GUARD)?)
    }
}

fn guards() -> MutexGuard<'static, Guards> {
    static GUARDS: LazyLock<Mutex<Guards>> = LazyLock::new(Mutex::default);
    GUARDS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What most calls need: the settings, the time and the chat.
struct Turn {
    settings: Settings,
    now: f64,
    chat: String,
}

impl Turn {
    fn of(call: &Call) -> Option<Self> {
        Some(Self {
            settings: call.need::<Record<Settings>>(SETTINGS)?.fields,
            now: call.need(NOW)?,
            chat: chat(call)?,
        })
    }
}

/// The name of a chat. It is often a tuple, so its JSON is the key.
fn chat(call: &Call) -> Option<String> {
    call.get::<Value>("conversation")
        .map(|chat| chat.to_string())
}

/// What happens with a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    /// The owner switched the guard off.
    Off,
    /// A person writes, so all bots start again.
    Person,
    Fine,
    /// This message is one too many, and the pause starts.
    TooMany,
    Paused,
    /// Money or a login is missing, so each turn would fail.
    Held,
    TooManyHops,
    Repeated,
    AnswerToAnswer,
}

fn verdict(verdict: Verdict) -> Option<Answer> {
    let (is_allowed, name) = match verdict {
        Verdict::Off => (true, "disabled"),
        Verdict::Person => (true, "human"),
        Verdict::Fine => (true, "ok"),
        Verdict::TooMany => (false, "tripped"),
        Verdict::Paused => (false, "cooldown"),
        Verdict::Held => (false, "held"),
        Verdict::TooManyHops => (false, "max_hops"),
        Verdict::Repeated => (false, "duplicate"),
        Verdict::AnswerToAnswer => (false, "reply_to_reply"),
    };
    let items = (is_allowed, name);
    Answer::of(&Tuple { items })
}

/// What the bots did in each chat.
#[derive(Default)]
struct Guard {
    /// When each message came.
    messages: HashMap<String, VecDeque<f64>>,
    /// When a pause ends.
    pauses: HashMap<String, f64>,
    chains: HashMap<String, Chain>,
    last_sweep: f64,
}

/// The messages of bots since a person wrote.
/// It is `gateway.bot_loop_guard:_Chain.__init__` of Hermes.
#[derive(Default)]
struct Chain {
    hold: Option<Hold>,
    hops: usize,
    /// Who asked, with the check sum of the text.
    asks: HashSet<(String, [u8; 32])>,
    /// The bot that got the last answer.
    answered: String,
    changed: f64,
}

/// No bot gets an answer.
#[derive(Clone, Copy)]
enum Hold {
    /// Until a person writes, or until a turn works.
    Open,
    Until(f64),
}

impl Chain {
    fn is_held(&self, now: f64) -> bool {
        match self.hold {
            None => false,
            Some(Hold::Open) => true,
            Some(Hold::Until(end)) => now < end,
        }
    }
}

impl Guard {
    fn is_paused(&self, chat: &str, now: f64) -> bool {
        self.pauses.get(chat).is_some_and(|end| *end > now)
    }

    fn count(&mut self, chat: String, now: f64, settings: &Settings) -> Verdict {
        self.sweep(now, settings);
        if self.is_paused(&chat, now) {
            return Verdict::Paused;
        }
        let messages = self.messages.entry(chat.clone()).or_default();
        let start = now - settings.window_seconds;
        while messages.front().is_some_and(|time| *time <= start) {
            messages.pop_front();
        }
        if messages.len() >= settings.max_events {
            messages.clear();
            self.pauses.insert(chat, now + settings.cooldown_seconds);
            return Verdict::TooMany;
        }
        messages.push_back(now);
        Verdict::Fine
    }

    fn person(&mut self, chat: &str, now: f64, settings: &Settings) -> Verdict {
        self.sweep(now, settings);
        self.chains.remove(chat);
        Verdict::Person
    }

    fn next_hop(
        &mut self,
        chat: String,
        now: f64,
        settings: &Settings,
        sender: String,
        text: &str,
    ) -> Verdict {
        self.sweep(now, settings);
        let chain = self.chains.entry(chat).or_default();
        if chain.is_held(now) {
            return Verdict::Held;
        }
        if chain.hold.is_some() || now - chain.changed > settings.cooldown_seconds {
            *chain = Chain::default();
        }
        chain.changed = now;
        let text = words(text).collect::<Vec<_>>().join(" ");
        let ask = (sender, Sha256::digest(text).into());
        if chain.asks.contains(&ask) {
            return Verdict::Repeated;
        }
        if !settings.bot_replies_expect_reply && chain.answered == ask.0 {
            return Verdict::AnswerToAnswer;
        }
        if chain.hops >= settings.max_hops {
            return Verdict::TooManyHops;
        }
        chain.hops += 1;
        chain.asks.insert(ask);
        Verdict::Fine
    }

    fn hold(&mut self, chat: String, now: f64, end: Option<f64>) {
        let chain = self.chains.entry(chat).or_default();
        chain.hold = Some(end.map_or(Hold::Open, Hold::Until));
        chain.changed = now;
    }

    /// A turn worked, so the account is fine again.
    fn release(&mut self, chat: &str) {
        if self
            .chains
            .get(chat)
            .is_some_and(|chain| chain.hold.is_some())
        {
            self.chains.remove(chat);
        }
    }

    /// Forgets the quiet chats, but not more often than the time of the window.
    /// It is `gateway.bot_loop_guard:BotLoopGuard._sweep` of Hermes.
    fn sweep(&mut self, now: f64, settings: &Settings) {
        if now - self.last_sweep < settings.window_seconds {
            return;
        }
        self.last_sweep = now;
        let start = now - settings.window_seconds;
        self.messages
            .retain(|_, messages| messages.back().is_some_and(|time| *time > start));
        self.pauses.retain(|_, end| *end > now);
        self.chains.retain(|_, chain| {
            chain.is_held(now) || now - chain.changed <= settings.cooldown_seconds
        });
    }
}

/// A turn that failed because of money or a login holds the chat, and a turn that worked ends that. Only a person can
/// make such an account work again, so each new turn would fail too.
fn settle(call: &Call) -> Option<Answer> {
    let Turn {
        settings,
        now,
        chat,
    } = Turn::of(call)?;
    let done = Some(Value::Null.into());
    let result: Value = call.get("result")?;
    if !settings.enabled || result.get("$ref").is_some() {
        return done;
    }
    let is = |name| result.get(name).is_some_and(is_true);
    let is_exactly = |name| result.get(name) == Some(&Value::Bool(true));
    if is_exactly("completed") && !is("failed") && !is("interrupted") {
        guards().get(call)?.release(&chat);
        return done;
    }
    let reason = result.get("failure_reason").and_then(Value::as_str);
    let reason = reason.unwrap_or_default();
    if !["billing", "billing_unverified", "auth", "auth_permanent"].contains(&reason)
        || is_exactly("failure_retryable")
    {
        return done;
    }
    let name = known_repr(&call.get("conversation")?)?;
    let Some(end) = result.get("failure_resets_at").and_then(Value::as_f64) else {
        guards().get(call)?.hold(chat, now, None);
        tracing::info!(
            "Bot loop guard is holding {name} after a {reason} failure: bot messages start no turn until a human \
             message arrives."
        );
        return done;
    };
    let rest = end - call.need::<f64>("time:time()")?;
    if rest > 0.0 {
        guards().get(call)?.hold(chat, now, Some(now + rest));
        tracing::info!(
            "Bot loop guard is holding {name} for {rest:.0}s, until its {reason} limit resets."
        );
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setting_that_makes_no_sense_counts_as_the_default() {
        let block = json!({
            "enabled": "maybe", "max_events": "3", "window_seconds": true, "cooldown_seconds": -1, "max_hops": 2.5,
            "bot_replies_expect_reply": "yes",
        });
        let expected = Settings {
            max_events: 3,
            bot_replies_expect_reply: true,
            ..Settings::default()
        };
        assert_eq!(Settings::of(&block), Some(expected));
        assert_eq!(Settings::of(&json!({"max_hops": "inf"})), None);
    }

    #[test]
    fn a_hold_with_an_end_starts_a_new_chain_after_it() {
        let settings = Settings::default();
        let mut guard = Guard::default();
        let hop = |guard: &mut Guard, now| {
            guard.next_hop("chat".to_owned(), now, &settings, "bot".to_owned(), "hi")
        };
        assert_eq!(hop(&mut guard, 1.0), Verdict::Fine);
        assert_eq!(hop(&mut guard, 2.0), Verdict::Repeated);
        guard.hold("chat".to_owned(), 3.0, Some(10.0));
        assert_eq!(hop(&mut guard, 9.0), Verdict::Held);
        assert_eq!(hop(&mut guard, 10.0), Verdict::Fine);
    }
}
