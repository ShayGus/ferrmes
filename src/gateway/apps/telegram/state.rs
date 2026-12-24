//! The short text in the profile of the bot can show whether the gateway runs, if the owner wants it.
//!
//! The text of the owner stays safe. Hermes keeps it in a file before the first change, and puts it back when the
//! owner switches this off. Without a safe copy, the bot writes nothing.

use std::path::PathBuf;

use serde_json::{Map, Value, json};

use super::{Done, adapter::Adapter, errors::Problem};
use crate::gateway::{
    delivery::caught,
    python::quoted,
    rules::{
        Rule,
        macros::{flow, for_python},
        values::{Dict, HermesPath, is_true, to_text},
    },
};

const FILE: &str = "telegram_status_description.json";
const IS_ON: &str = "_status_indicator_enabled";
const IS_SAFE: &str = "_status_capture_saved";
/// The most letters of the short text.
const MOST: usize = 120;

/// The texts of the owner that Hermes keeps, by bot.
struct Kept {
    path: PathBuf,
    all: Map<String, Value>,
    bot: String,
}

impl Kept {
    fn entry(&self) -> Map<String, Value> {
        self.all
            .get(&self.bot)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    }
}

impl Adapter<'_> {
    /// The text for a gateway that runs, or for one that does not run.
    fn state_text(&self, is_running: bool) -> Done<String> {
        let name = if is_running {
            "_status_online_text"
        } else {
            "_status_offline_text"
        };
        let text: String = self.setting(name).ok_or_else(for_python)?;
        Ok(text.chars().take(MOST).collect())
    }

    async fn kept(&self) -> Done<Kept> {
        let HermesPath { path } = self.setting("_update_receipt_dir").ok_or_else(for_python)?;
        let path = path.join(FILE);
        let file = HermesPath { path: path.clone() };
        let Dict(all) = self.it.function("utils:read_json_or_empty", [file]).await?;
        let mut bot = "bot".to_owned();
        for name in ["_bot.id", "_bot.username"] {
            let value: Value = self.it.known_field(name).await?.unwrap_or_default();
            if is_true(&value) {
                bot = to_text(&value).ok_or_else(for_python)?;
                break;
            }
        }
        Ok(Kept { path, all, bot })
    }

    async fn write_kept(&self, Kept { path, all, .. }: Kept) -> Done<()> {
        self.it
            .function("utils:atomic_json_write", (HermesPath { path }, all))
            .await
    }

    async fn text_in_profile(&self) -> Done<String> {
        let shown = self.it.part_of("_bot.get_my_short_description", ()).await?;
        let text: Value = shown
            .known_field("short_description")
            .await?
            .unwrap_or_default();
        Ok(text.as_str().unwrap_or_default().to_owned())
    }

    /// Whether Hermes wrote this text.
    fn is_own_text(&self, entry: &Map<String, Value>, text: &str) -> Done<bool> {
        let written = entry.get("written").and_then(Value::as_array);
        Ok(
            written.is_some_and(|written| written.iter().any(|own| own == text))
                || text == self.state_text(true)?
                || text == self.state_text(false)?,
        )
    }

    /// Keeps the text of the owner, also a new one from the time since the last start.
    async fn keep_text(&self) -> Done<()> {
        let live = self.text_in_profile().await?;
        let mut kept = self.kept().await?;
        let mut entry = kept.entry();
        if !self.is_own_text(&entry, &live)? {
            entry.insert("original".to_owned(), live.into());
        }
        // Each text of Hermes is in the list before it is in the profile.
        let before = entry
            .get("written")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut written: Vec<String> = before
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        written.extend([self.state_text(true)?, self.state_text(false)?]);
        written.sort_unstable();
        written.dedup();
        entry.insert("written".to_owned(), written.into());
        kept.all.insert(kept.bot.clone(), entry.into());
        self.write_kept(kept).await
    }

    /// Puts the text of the owner back and forgets it. A newer text of the owner stays.
    async fn give_text_back(&self) -> Done<()> {
        let mut kept = self.kept().await?;
        let Some(entry) = kept.all.get(&kept.bot).and_then(Value::as_object).cloned() else {
            return Ok(());
        };
        let live = self.text_in_profile().await?;
        if let Some(text) = entry.get("original").and_then(Value::as_str)
            && self.is_own_text(&entry, &live)?
        {
            let text: String = text.chars().take(MOST).collect();
            self.write_profile(&text).await?;
            tracing::info!(
                "[{}] status_indicator is off: restored the bot's own short description",
                self.name()
            );
        }
        kept.all.shift_remove(&kept.bot);
        self.write_kept(kept).await
    }

    async fn write_profile(&self, text: &str) -> Done<()> {
        self.it
            .call_named(
                "_bot.set_my_short_description",
                (),
                json!({"short_description": text}),
            )
            .await
    }

    /// Shows whether the gateway runs. An error goes only into the log.
    async fn show_state(&self, is_running: bool) -> Done<()> {
        if self.it.child("_bot").await?.is_none() {
            return Ok(());
        }
        let (own, is_on) = (self.name(), self.is(IS_ON, false));
        let mut is_safe = self.is(IS_SAFE, false);
        let work = async {
            if !is_on {
                return if is_running {
                    self.give_text_back().await
                } else {
                    Ok(())
                };
            }
            // The owner can write a new text while the gateway runs, so this comes before the last text too.
            if is_running || is_safe {
                is_safe = false;
                self.it.set(IS_SAFE, false).await?;
                self.keep_text().await?;
                self.it.set(IS_SAFE, true).await?;
                is_safe = true;
            }
            Ok(())
        };
        if let Err(error) = caught(work.await)? {
            let error = Problem::new(&self.it, error).await?.safe_text().await;
            tracing::debug!("[{own}] Bot short description capture/restore failed: {error}");
        }
        if !is_on || !is_safe {
            return Ok(());
        }
        let text = self.state_text(is_running)?;
        let shown = quoted(&text);
        if let Err(error) = caught(self.write_profile(&text).await)? {
            let error = Problem::new(&self.it, error).await?.safe_text().await;
            tracing::debug!("[{own}] Failed to set bot status indicator to {shown}: {error}");
        } else {
            tracing::info!("[{own}] Set bot status indicator to {shown}");
        }
        Ok(())
    }
}

macro_rules! needs_of_the_state {
    ($on:literal) => {
        &[
            concat!($on, "name"),
            concat!($on, "_status_capture_saved"),
            concat!($on, "_status_indicator_enabled"),
            concat!($on, "_status_offline_text"),
            concat!($on, "_status_online_text"),
            concat!($on, "_update_receipt_dir"),
        ]
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.telegram_status_indicator:set_status_indicator",
        needs_of_the_state!(".adapter."),
        |call, online: bool| async { Adapter::given(call).show_state(online).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_status_indicator:_capture_original",
        needs_of_the_state!(".adapter."),
        |call| async { Adapter::given(call).keep_text().await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_status_indicator:_restore_original",
        needs_of_the_state!(".adapter."),
        |call| async { Adapter::given(call).give_text_back().await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._set_status_indicator",
        needs_of_the_state!(""),
        |call, online: bool| async { Adapter::of(call).show_state(online).await }
    ),
];
