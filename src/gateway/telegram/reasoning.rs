//! `/reasoning`: how long the model thinks before it answers, and whether the chat shows it.
//!
//! The rules and the texts are from `gateway/slash_commands_model.py`, `gateway/run_config_loaders.py` and
//! `hermes_cli/reasoning_persistent.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::sync::PoisonError;

use ferrmes_approval::fnmatch::shlex_split_posix;
use ferrmes_tools::is_truthy_value;
use ferrmes_yaml::Yaml;
use serde_json::{Value, json};
use tracing::error;

use super::{
    cards::{Does, Shows},
    chats,
    commands::{CommandError, Order, Reply},
    strip,
};
use crate::gateway::dialect::{LEVELS, Thinking, label};

const LOG: &str = "gateway.run";
const DEFAULT: &str = "medium";
const OFF: &str = "none";
/// Only for one model of `OpenAI`, on a server that ferrmes cannot use.
const PERSISTENT: &str = "persistent";

/// The level or the word, and whether it is for all conversations.
fn parse(words: &str) -> (String, bool) {
    // Phones write two hyphens as one long line.
    let words = strip(words).replace('—', "--");
    let split = shlex_split_posix(&words);
    let words = split.unwrap_or_else(|| words.split_whitespace().map(str::to_owned).collect());
    let is_for_all = words.iter().any(|word| word == "--global");
    let rest: Vec<_> = words
        .into_iter()
        .filter(|word| word != "--global")
        .collect();
    (strip(&rest.join(" ")).to_lowercase(), is_for_all)
}

impl Order<'_> {
    pub(super) async fn reasoning(&self, words: &str) -> Result<Reply, CommandError> {
        let (value, is_for_all) = parse(words);
        if !value.is_empty() {
            return Ok(self.think(&value, is_for_all).await.into());
        }
        let own = self.talk.thinking.lock();
        let own = own.unwrap_or_else(PoisonError::into_inner).clone();
        let scope = if own.is_some() {
            "session override"
        } else {
            "global config"
        };
        let thinking = match own {
            None => self.usual_thinking().await?,
            own => own,
        };
        let (now, level) = match thinking {
            None | Some(Thinking::Unsaid) => (DEFAULT.to_owned(), "medium (default)".to_owned()),
            Some(Thinking::Off) => (OFF.to_owned(), "none (disabled)".to_owned()),
            Some(Thinking::Level(level)) => {
                let shown = label(&level);
                (level, shown)
            }
        };
        // Without the setting of the chat app, as Hermes reads it here.
        let shows = &self.now.choices.settings["display"]["show_reasoning"];
        let display = if is_truthy_value(shows) {
            "on ✓"
        } else {
            "off"
        };
        let head = format!(
            "🧠 **Reasoning Settings**\n\n**Effort:** `{level}`\n**Scope:** {scope}\n**Display:** {display}\n\n"
        );
        let levels = LEVELS.iter().filter(|level| **level != PERSISTENT);
        let levels: Vec<_> = levels.copied().collect();
        let usage = format!(
            "{head}_Usage:_ `/reasoning <{}|reset|show|hide> [--global]`",
            levels.join("|")
        );
        let card = Shows::Choices {
            title: format!("{head}Pick an option:"),
            choices: choices(&levels, &now, is_for_all),
        };
        let card = self.card(card, Does::Think { is_for_all }, usage);
        Ok(Reply::Card(Box::new(card)))
    }

    /// What the settings say for the model of this conversation, or for the usual model.
    async fn usual_thinking(&self) -> Result<Option<Thinking>, CommandError> {
        let model = self.chosen_model().await?;
        let settings = self.gateway.read_settings().await.ok();
        Ok(settings.and_then(|settings| settings.thinking(model.as_deref())))
    }

    /// The model of `/model`, which a chat of a group with its own settings does not count as.
    async fn chosen_model(&self) -> Result<Option<String>, CommandError> {
        let once = self.talk.once.lock();
        let once = once.unwrap_or_else(PoisonError::into_inner).clone();
        if let Some(once) = once {
            return Ok(Some(once.model));
        }
        let entry = chats::entry(self.gateway, self.place).await?;
        Ok(entry.and_then(|entry| chats::own_model(&entry).map(str::to_owned)))
    }

    /// Does what a word after the command or a tap on the card asks for. Returns the answer for the person.
    pub(super) async fn think(&self, value: &str, is_for_all: bool) -> String {
        let value = strip(value).to_lowercase();
        let keep = |thinking: Option<Thinking>| {
            *self
                .talk
                .thinking
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = thinking;
        };
        match &*value {
            "show" | "on" => {
                self.show_thoughts(true).await;
                return "🧠 ✓ Reasoning display: **ON**\nModel thinking will be shown before each response on **telegram**.".to_owned();
            }
            "hide" | "off" => {
                self.show_thoughts(false).await;
                return "🧠 ✓ Reasoning display: **OFF** for **telegram**".to_owned();
            }
            "reset" if is_for_all => {
                return "⚠️ `/reasoning reset --global` is not supported. Use `/reasoning <level> --global` to change the global default.".to_owned();
            }
            "reset" => {
                keep(None);
                return "🧠 ✓ Session reasoning override cleared; falling back to global config."
                    .to_owned();
            }
            PERSISTENT => {
                let chosen = self.chosen_model().await.ok().flatten();
                let usual = || self.now.choices.settings["model"]["default"].as_str();
                let model = chosen.as_deref().or_else(usual).map_or("", strip);
                let model = if model.is_empty() { "unknown" } else { model };
                return format!(
                    "⚠️ Persistent reasoning is only available for GPT-6.3 Astra on OpenAI or ChatGPT/Codex routes (current model: {model})."
                );
            }
            _ => {}
        }
        let Some(thinking) = Thinking::from_setting(&Yaml::Text(value.clone())) else {
            return format!(
                "⚠️ Unknown argument: `{value}`\n\n**Valid levels:** none, minimal, low, medium, high, xhigh, max, ultra\n**Display:** show, hide\n**Persist:** add `--global` to save beyond this session"
            );
        };
        let path = vec!["agent", "reasoning_effort"];
        let (kept, how) = if !is_for_all {
            (Some(thinking), "session only — add `--global` to persist")
        } else if self.save_or_log(path, value.clone().into()).await {
            (None, "saved to config")
        } else {
            (Some(thinking), "session only — config save failed")
        };
        keep(kept);
        format!("🧠 ✓ Reasoning effort set to `{value}` ({how})\n_(takes effect on next message)_")
    }

    async fn show_thoughts(&self, shows: bool) {
        let path = vec!["display", "platforms", "telegram", "show_reasoning"];
        self.save_or_log(path, shows.into()).await;
    }

    async fn save_or_log(&self, path: Vec<&'static str>, value: Value) -> bool {
        let name = path.join(".");
        let saved = self.save(path, value).await;
        if let Err(problem) = &saved {
            error!(target: LOG, "Failed to save config key {name}: {problem}");
        }
        saved.is_ok()
    }
}

/// The buttons: the levels, then the words. `reset` takes the choice of one conversation back, so it is not for all.
fn choices(levels: &[&str], now: &str, is_for_all: bool) -> Vec<Value> {
    let of_levels = levels.iter().map(|level| {
        let label = if *level == OFF {
            "none — disable reasoning".to_owned()
        } else {
            label(level)
        };
        json!({"value": level, "label": label, "is_current": *level == now})
    });
    let words = [
        ("reset", "reset — clear session override"),
        ("show", "show reasoning in replies"),
        ("hide", "hide reasoning from replies"),
    ];
    let words = words.into_iter().skip(usize::from(is_for_all));
    let words =
        words.map(|(value, label)| json!({"value": value, "label": label, "is_current": false}));
    of_levels.chain(words).collect()
}
