//! The settings that decide in which groups and topics the bot answers.
//!
//! A variable of the environment wins over `config.yaml`. With several profiles, each one reads its own secrets, and a
//! variable of another profile must never open a group. So Rust reads the variables itself only when there is one
//! profile, and else it asks the function of Hermes for each one.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use super::{ADAPTER, Done, adapter::Adapter};
use crate::gateway::{
    delivery::python_text::lines,
    python::{NoValue, integer, parse, repr, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Dict, Object, Set, Tuple, is_true, to_text},
    },
};

const HAS_PROFILES: &str = "agent.secret_scope:is_multiplex_active()";

/// The needs of a rule that asks for these settings, besides the ones of the adapter.
pub(super) const GATES: &[&str] = &[
    "config.extra",
    "_live_gate_version",
    HAS_PROFILES,
    "$env:GATEWAY_ALLOWED_USERS",
    "$env:GATEWAY_ALLOW_ALL_USERS",
    "$env:TELEGRAM_ALLOWED_CHATS",
    "$env:TELEGRAM_ALLOWED_TOPICS",
    "$env:TELEGRAM_ALLOWED_USERS",
    "$env:TELEGRAM_ALLOW_ALL_USERS",
    "$env:TELEGRAM_BOTS_REQUIRE_MENTION",
    "$env:TELEGRAM_EXCLUSIVE_BOT_MENTIONS",
    "$env:TELEGRAM_FREE_RESPONSE_CHATS",
    "$env:TELEGRAM_FREE_RESPONSE_TOPICS",
    "$env:TELEGRAM_GROUP_ALLOWED_CHATS",
    "$env:TELEGRAM_GROUP_ALLOWED_USERS",
    "$env:TELEGRAM_GUEST_MODE",
    "$env:TELEGRAM_IGNORED_THREADS",
    "$env:TELEGRAM_MENTION_PATTERNS",
    "$env:TELEGRAM_OBSERVE_UNMENTIONED_GROUP_MESSAGES",
    "$env:TELEGRAM_REACTIONS",
    "$env:TELEGRAM_REQUIRE_MENTION",
];

/// The settings of the profile of this bot.
pub(super) struct Gates<'a, 'b> {
    pub(super) adapter: &'b Adapter<'a>,
    /// The settings of the app in `config.yaml`.
    pub(super) extra: Map<String, Value>,
    /// Whether the variables of the program are the ones of this profile, and Rust has their newest values.
    knows_variables: bool,
}

impl<'a, 'b> Gates<'a, 'b> {
    pub(super) async fn new(adapter: &'b Adapter<'a>) -> Done<Self> {
        let has_profiles = adapter.outside::<bool>(HAS_PROFILES).unwrap_or(true);
        let scope = adapter.it.other("agent.secret_scope:current_secret_scope");
        let knows_variables = !has_profiles && scope.make("", ()).await?.is_none();
        Ok(Self {
            adapter,
            extra: adapter
                .setting::<Dict>("config.extra")
                .ok_or_else(for_python)?
                .0,
            knows_variables,
        })
    }

    /// The same after a look at `config.yaml`: a change of the lists there counts from the next message on.
    pub(super) async fn newest(adapter: &'b Adapter<'a>) -> Done<Self> {
        let known = adapter
            .setting::<Value>("_live_gate_version")
            .unwrap_or_default();
        let home = known.get("$tuple").and_then(|known| known.get(0));
        let mut gates = Self::new(adapter).await?;
        let Some(home) = home.filter(|home| is_true(home)) else {
            return Ok(gates);
        };
        let version = "gateway.platforms._shared:gate_config_version";
        let version: Value = adapter.it.function(version, [home]).await?;
        if version != known {
            read_again(&adapter.it).await?;
            gates.extra = adapter.it.field::<Dict>("config.extra").await?.0;
            gates.knows_variables = false;
        }
        Ok(gates)
    }

    /// A setting of `config.yaml`.
    pub(super) fn get(&self, key: &str) -> &Value {
        self.extra.get(key).unwrap_or(&Value::Null)
    }

    /// A variable that is not empty.
    async fn variable(&self, name: &str) -> Done<Option<Value>> {
        let value = if self.knows_variables {
            self.adapter
                .outside(&format!("$env:{name}"))
                .unwrap_or_default()
        } else {
            let read = "gateway.platforms._shared:get_scoped_secret";
            self.adapter.it.function(read, (name, None::<()>)).await?
        };
        Ok(Some(value).filter(|value| !strip(&Self::text(value)).is_empty()))
    }

    fn text(value: &Value) -> String {
        if value.is_null() {
            String::new()
        } else {
            to_text(value).unwrap_or_else(|| repr(value))
        }
    }

    /// A variable for the rules of access. An empty text means that it is not there.
    pub(super) async fn grant(&self, name: &str) -> Done<String> {
        let value: Option<String> = if self.knows_variables {
            self.adapter.outside(&format!("$env:{name}"))
        } else {
            let read = "gateway.platforms._shared:platform_gate_env";
            self.adapter.it.function(read, [name]).await?
        };
        Ok(strip(&value.unwrap_or_default()).to_owned())
    }

    /// `_extra_or_secret(config.extra, key, env, None)`.
    async fn value(&self, key: &str, env: &str) -> Done<Value> {
        let variable = self.variable(env).await?;
        let is_empty = |value: &Value| value.as_str().is_some_and(|text| strip(text).is_empty());
        Ok(variable.unwrap_or_else(|| {
            let value = self.get(key);
            if is_empty(value) {
                Value::Null
            } else {
                value.clone()
            }
        }))
    }

    async fn is_on(&self, key: &str, env: &str, other_key: &str, default: bool) -> Done<bool> {
        let mut value = self.value(key, env).await?;
        if value.is_null() && !other_key.is_empty() {
            value = self.get(other_key).clone();
        }
        Ok(match value {
            Value::Null => default,
            Value::Bool(value) => value,
            value => {
                let text = to_text(&value).ok_or_else(for_python)?.to_lowercase();
                ["true", "1", "yes", "on"].contains(&strip(&text))
            }
        })
    }

    /// The items of a list, from a variable or from `config.yaml`.
    async fn items(&self, key: &str, env: &str) -> Done<Vec<Value>> {
        match self.variable(env).await? {
            Some(value) => items(&value),
            None => items(self.get(key)),
        }
    }

    async fn ids(&self, key: &str, env: &str) -> Done<BTreeSet<String>> {
        ids(self.items(key, env).await?)
    }

    /// The people that `config.yaml` allows. `None` means that it says nothing.
    pub(super) fn people(&self, keys: &[&str]) -> Done<Option<BTreeSet<String>>> {
        let mut all = None;
        for list in keys
            .iter()
            .map(|key| self.get(key))
            .filter(|list| !list.is_null())
        {
            all.get_or_insert_with(BTreeSet::new)
                .extend(ids(items(list)?)?);
        }
        Ok(all)
    }

    /// Whether a message in a group must name the bot.
    pub(super) async fn wants_name(&self) -> Done<bool> {
        self.is_on("require_mention", "TELEGRAM_REQUIRE_MENTION", "", false)
            .await
    }

    /// Whether the agent later sees the messages that did not name the bot.
    pub(super) async fn observes(&self) -> Done<bool> {
        let env = "TELEGRAM_OBSERVE_UNMENTIONED_GROUP_MESSAGES";
        let other_key = "ingest_unmentioned_group_messages";
        self.is_on("observe_unmentioned_group_messages", env, other_key, false)
            .await
    }

    /// Whether a message in any group reaches the bot when it names the bot.
    pub(super) async fn takes_guests(&self) -> Done<bool> {
        self.is_on("guest_mode", "TELEGRAM_GUEST_MODE", "", false)
            .await
    }

    /// Whether the bot leaves a message alone that speaks to another bot.
    pub(super) async fn leaves_others(&self) -> Done<bool> {
        self.is_on(
            "exclusive_bot_mentions",
            "TELEGRAM_EXCLUSIVE_BOT_MENTIONS",
            "",
            true,
        )
        .await
    }

    /// Whether another bot must name this one. Else two bots can answer each other without an end.
    pub(super) async fn wants_name_from_bots(&self) -> Done<bool> {
        self.is_on(
            "bots_require_mention",
            "TELEGRAM_BOTS_REQUIRE_MENTION",
            "",
            false,
        )
        .await
    }

    /// The groups where the bot answers each message.
    pub(super) async fn free_chats(&self) -> Done<BTreeSet<String>> {
        self.ids("free_response_chats", "TELEGRAM_FREE_RESPONSE_CHATS")
            .await
    }

    /// The same for topics, as `chat:topic`.
    pub(super) async fn free_topics(&self) -> Done<BTreeSet<String>> {
        self.ids("free_response_topics", "TELEGRAM_FREE_RESPONSE_TOPICS")
            .await
    }

    /// The groups where the bot answers. An empty list means all groups.
    pub(super) async fn chats(&self) -> Done<BTreeSet<String>> {
        self.ids("allowed_chats", "TELEGRAM_ALLOWED_CHATS").await
    }

    /// The groups where each member may write to the bot.
    pub(super) async fn open_chats(&self) -> Done<BTreeSet<String>> {
        self.ids("group_allowed_chats", "TELEGRAM_GROUP_ALLOWED_CHATS")
            .await
    }

    /// The groups whose messages the agent can see without a name in them.
    pub(super) async fn observed_chats(&self) -> Done<BTreeSet<String>> {
        let mut open = self.open_chats().await?;
        if open.is_empty() {
            return Ok(open);
        }
        let answered = self.chats().await?;
        open.retain(|chat| answered.is_empty() || answered.contains(chat));
        Ok(open)
    }

    /// The topics where the bot answers. An empty list means all topics.
    pub(super) async fn topics(&self) -> Done<BTreeSet<String>> {
        self.ids("allowed_topics", "TELEGRAM_ALLOWED_TOPICS").await
    }

    /// The topics that the bot leaves alone.
    pub(super) async fn ignored_topics(&self) -> Done<BTreeSet<i64>> {
        let mut ignored = BTreeSet::new();
        for item in self
            .items("ignored_threads", "TELEGRAM_IGNORED_THREADS")
            .await?
        {
            let text = to_text(&item).ok_or_else(for_python)?;
            let text = strip(&text);
            if text.is_empty() {
                continue;
            }
            if let Some(topic) = integer(text) {
                ignored.insert(topic);
            } else {
                tracing::warn!(
                    "[{}] Ignoring invalid Telegram thread id: {}",
                    self.adapter.name(),
                    repr(&item)
                );
            }
        }
        Ok(ignored)
    }

    /// Whether the bot shows its work with a small picture on the message.
    pub(super) async fn reacts(&self) -> Done<bool> {
        let value = self.value("reactions", "TELEGRAM_REACTIONS").await?;
        if value.is_null() {
            return Ok(false);
        }
        let text = to_text(&value).ok_or_else(for_python)?.to_lowercase();
        Ok(!["false", "0", "no"].contains(&&*text))
    }

    /// The patterns of the words that wake the bot.
    async fn patterns(&self) -> Done<Value> {
        let variable = self.grant("TELEGRAM_MENTION_PATTERNS").await?;
        let patterns = if variable.is_empty() {
            self.get("mention_patterns").clone()
        } else {
            match parse(&variable) {
                Ok(patterns) => patterns,
                Err(NoValue::OnlyPython) => return Err(for_python()),
                // The variable is not empty, so there is always a line.
                Err(NoValue::Broken) => {
                    let parts = lines(&variable).into_iter().map(strip);
                    parts.filter(|part| !part.is_empty()).collect()
                }
            }
        };
        if patterns.is_null() {
            return Ok(json!([]));
        }
        let named = json!({
            "log_prefix": self.adapter.name(),
            "platform_label": "telegram",
            "display_label": "Telegram",
            "logger_": Object::name(&format!("{ADAPTER}:logger")),
        });
        let compile = self
            .adapter
            .it
            .other(&format!("{ADAPTER}:compile_mention_patterns"));
        let patterns: Live<'_> = compile.part_of_named("", [patterns], named).await?;
        Ok(json!(patterns))
    }
}

/// The items of a list. A person can write it as a list, as JSON, or with commas.
fn items(value: &Value) -> Done<Vec<Value>> {
    if let Value::Array(items) = value {
        return Ok(items.clone());
    }
    if value.is_null() {
        return Ok(Vec::new());
    }
    let text = to_text(value).ok_or_else(for_python)?;
    if value.is_string() && strip(&text).starts_with('[') {
        match parse(&text) {
            Ok(Value::Array(items)) => return Ok(items),
            Ok(_) | Err(NoValue::Broken) => {}
            Err(NoValue::OnlyPython) => return Err(for_python()),
        }
    }
    Ok(text.split(',').map(Value::from).collect())
}

fn ids(items: Vec<Value>) -> Done<BTreeSet<String>> {
    let mut ids = BTreeSet::new();
    for item in items {
        let id = to_text(&item).ok_or_else(for_python)?;
        ids.insert(strip(&id).to_owned());
    }
    ids.remove("");
    Ok(ids)
}

/// Reads the lists of `config.yaml` that say who may write again, if the file is new.
pub(super) async fn read_again(adapter: &Live<'_>) -> Done<()> {
    let lists = Tuple {
        items: (
            "allow_from",
            "group_allow_from",
            "allowed_chats",
            "group_allowed_chats",
            "allowed_topics",
            "allow_bots",
        ),
    };
    let read = "gateway.platforms._shared:refresh_live_gate_extra";
    adapter.function(read, (adapter, lists)).await
}

/// A rule that gives one of the settings.
macro_rules! gate {
    ($name:literal, |$gates:ident| $work:expr) => {
        flow!(
            concat!("plugins.platforms.telegram.adapter:TelegramAdapter.", $name),
            super::message::needs!(super::adapter::settings!(""), GATES),
            |call| async {
                let adapter = Adapter::of(call);
                let $gates = Gates::new(&adapter).await?;
                $work.await
            }
        )
    };
}

async fn set<T>(items: impl Future<Output = Done<BTreeSet<T>>>) -> Done<Set<T>> {
    let items = items.await?.into_iter().collect();
    Ok(Set {
        items,
        is_frozen: false,
    })
}

/// These functions also do the work of the helpers that only they call:
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._extra_bool` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._extra_str_set` of Hermes
pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.telegram_live_gates:refresh_telegram_gates",
        |call| async { read_again(&Live::argument(call, "adapter")).await }
    ),
    gate!("_telegram_require_mention", |gates| gates.wants_name()),
    gate!("_telegram_observe_unmentioned_group_messages", |gates| {
        gates.observes()
    }),
    gate!("_telegram_guest_mode", |gates| gates.takes_guests()),
    gate!("_telegram_exclusive_bot_mentions", |gates| gates
        .leaves_others()),
    gate!("_telegram_bots_require_mention", |gates| gates
        .wants_name_from_bots()),
    gate!("_telegram_free_response_chats", |gates| set(
        gates.free_chats()
    )),
    gate!("_telegram_free_response_topics", |gates| set(
        gates.free_topics()
    )),
    gate!("_telegram_allowed_chats", |gates| set(gates.chats())),
    gate!("_telegram_group_allowed_chats", |gates| set(
        gates.open_chats()
    )),
    gate!("_telegram_observe_allowed_chats", |gates| set(
        gates.observed_chats()
    )),
    gate!("_telegram_allowed_topics", |gates| set(gates.topics())),
    gate!("_telegram_ignored_threads", |gates| set(
        gates.ignored_topics()
    )),
    gate!("_reactions_enabled", |gates| gates.reacts()),
    gate!("_compile_mention_patterns", |gates| gates.patterns()),
];
