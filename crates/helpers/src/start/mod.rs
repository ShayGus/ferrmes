//! What the start of a gateway and each of its messages need besides the settings: the language, the time zone, the
//! pause and the memory of the computer.

pub(crate) mod clock;
pub(crate) mod language;
pub(crate) mod layers;
pub(crate) mod memory;
pub(crate) mod pause;

use ferrmes_access::access::dictionary::Dictionary;
use serde_json::Value;

use crate::{
    rules::{HermesError, Rule, live::Live},
    step::Step,
};

pub static RULES: &[&[Rule]] = &[
    clock::RULES,
    language::RULES,
    layers::RULES,
    memory::RULES,
    pause::RULES,
];

/// Whether Python catches the error with `except Exception`.
pub(crate) async fn is_exception(near: &Live<'_>, error: &HermesError) -> Step<bool> {
    if error.is_cancel() {
        return Ok(false);
    }
    crate::step::is_a(near, error, &["builtins:Exception"]).await
}

/// One part of the settings of the active home. `None` when it is no dictionary.
pub(crate) async fn section(near: &Live<'_>, name: &str) -> Step<Option<Dictionary>> {
    let load = near.other("hermes_cli.config:load_config_readonly");
    let Some(settings) = load.make("", ()).await? else {
        return Ok(None);
    };
    if !settings.is_one_of(&["builtins:dict"]).await? {
        return Ok(None);
    }
    let section: Value = settings.call("get", [name]).await?;
    Ok(Dictionary::of(&section))
}
