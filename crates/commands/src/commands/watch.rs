//! The one thread that looks for changes on the disk every half second and tells the open clients: the skin, the pet,
//! the chats, the projects, the group rooms and some more. Its loop and what it knew before stay in Python, because
//! other functions of the terminal server read them.

mod alive;
mod chats;
mod ending;
mod files;
mod idle;
mod notices;
mod pet;
mod rooms;
mod screens;
mod sessions;
mod skins;
mod tick;

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Value, json};

use super::step::{Step, new};
use crate::rules::{Rule, live::Live, values::HermesPath};

pub(super) const OF_ALIVE: &[Rule] = alive::RULES;
pub(super) const OF_CHATS: &[Rule] = chats::RULES;
pub(super) const OF_ENDING: &[Rule] = ending::RULES;
pub(super) const OF_FILES: &[Rule] = files::RULES;
pub(super) const OF_IDLE: &[Rule] = idle::RULES;
pub(super) const OF_NOTICES: &[Rule] = notices::RULES;
pub(super) const OF_PET: &[Rule] = pet::RULES;
pub(super) const OF_ROOMS: &[Rule] = rooms::RULES;
pub(super) const OF_SCREENS: &[Rule] = screens::RULES;
pub(super) const OF_SESSIONS: &[Rule] = sessions::RULES;
pub(super) const OF_SKINS: &[Rule] = skins::RULES;
pub(super) const OF_TICK: &[Rule] = tick::RULES;

/// A name of the older terminal server. This part of Hermes has its state there.
fn server<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("tui_gateway.server:{name}"))
}

/// `global name; name = value`.
async fn put(any: &Live<'_>, name: &str, value: impl Serialize) -> Step<()> {
    let module = new("importlib:import_module", ["tui_gateway.server"], json!({}));
    any.function("builtins:setattr", (module, name, value))
        .await
}

fn hermes(path: impl Into<PathBuf>) -> HermesPath {
    HermesPath { path: path.into() }
}

/// `str(path)`.
fn text(path: &Path) -> String {
    let path: PathBuf = path.components().collect();
    path.to_string_lossy().into_owned()
}

/// The home that this thread looks at.
async fn home(any: &Live<'_>) -> Step<PathBuf> {
    let home: HermesPath = server(any, "_watcher_home").call("", ()).await?;
    Ok(home.path)
}

/// The path without links. The server keeps the answers.
async fn resolved(any: &Live<'_>, path: &Path) -> Step<PathBuf> {
    let real: HermesPath = server(any, "_resolve_path_cached")
        .call("", [hermes(path)])
        .await?;
    Ok(real.path)
}

/// The gateway that runs in this program.
async fn runner<'a>(any: &Live<'a>) -> Step<Option<Live<'a>>> {
    let modules = any.other("sys:modules");
    match modules.make("get", ["gateway.run_api"]).await? {
        Some(module) => module.child("_ACTIVE_RUNNER").await,
        None => Ok(None),
    }
}

/// `f"{replay_epoch()}:{next(counter)}"`: a name that no other message of this program has.
async fn number_of_message(any: &Live<'_>, counter: &str) -> Step<String> {
    let start: String = any
        .function("tui_gateway.event_replay:replay_epoch", ())
        .await?;
    let count: Value = any
        .function("builtins:next", [server(any, counter)])
        .await?;
    Ok(format!("{start}:{count}"))
}

/// `list(things)`, which stays in Python.
async fn list_of<'a>(any: &Live<'a>, things: impl Serialize) -> Step<Live<'a>> {
    any.other("builtins:list").part_of("", [things]).await
}

/// The open chats of the older terminal server. A client of the gateway has its chat elsewhere.
async fn sessions_of_program<'a>(any: &Live<'a>) -> Step<Vec<(String, Live<'a>)>> {
    let sessions = server(any, "_sessions");
    let lock = server(any, "_sessions_lock");
    let all = async {
        let all = sessions.part_of("items", ()).await?;
        list_of(any, all).await
    };
    let all = lock.hold("", all).await?;
    let mut found = Vec::new();
    for index in 0..all.length().await? {
        let one = all.part_of("__getitem__", [index]).await?;
        if let Some(session) = one.item(1).await? {
            found.push((one.value(0).await?, session));
        }
    }
    Ok(found)
}
