//! The screen of a bot: a desktop of its own that a person can watch and take over: `bots.desktop`.

pub(super) mod lease;
pub(super) mod memory;
pub(super) mod place;
pub(super) mod processes;
pub(super) mod sandbox;
pub(super) mod screen;

use std::{fs, path::Path};

use serde_json::{Map, Value};

use crate::{python::strip, rules::live::Live, skins::texts, step::Step};

/// The part `bot_desktop` of the settings.
async fn settings(near: &Live<'_>) -> Step<Map<String, Value>> {
    let load = near.other("hermes_cli.config:load_config_readonly");
    let config = load.part_of("", ()).await?;
    let settings: Value = config.call("get", ["bot_desktop"]).await?;
    Ok(texts(&settings).unwrap_or_default())
}

/// The text of a small file, without the space around it. It is `None` for an empty file, and for one that nobody can
/// read.
fn read(file: &Path) -> Option<String> {
    let text = fs::read_to_string(file).ok()?;
    let text = strip(text.strip_prefix('\u{feff}').unwrap_or(&text));
    Some(text.into()).filter(|text: &String| !text.is_empty())
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|letter| letter.is_ascii_digit())
}
