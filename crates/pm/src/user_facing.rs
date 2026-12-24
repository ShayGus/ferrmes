//! `PATH` for the terminal: the programs of the user first, and the ones of Hermes after them. It is
//! `pm/user_facing.py`.
//!
//! The code of Hermes uses its own programs, so `PATH` has them at its start. A command in the terminal belongs to the
//! user, so there they are only for a computer that has none of its own.

use std::{collections::HashSet, fs, path::Path};

use serde_json::Value;

use crate::{
    Step,
    client::bring,
    installed::{Look, folders, is_installed, variables_for},
    near::{Fields, install_error, text, variables},
    packages::package,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Plain, Tuple},
    },
};

const MODULE: &str = "pm.user_facing";

macro_rules! named {
    ($name:literal) => {
        concat!("pm.user_facing:", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!(named!("user_facing_path"), |call, path: String| async {
        user_path(&Live::name(call, MODULE), path).await
    })
    .alone(),
    inner!(
        named!("npm_command"),
        |call, base_env: Option<Plain>, explicit: bool| async {
            let near = Live::name(call, MODULE);
            let base = match base_env {
                Some(Plain(Value::Object(base))) => base,
                _ => variables(&near).await?,
            };
            let (npm, all) = npm(&near, base, explicit).await?;
            Ok::<_, HermesError>(Tuple {
                items: (npm, Plain(all.into())),
            })
        }
    )
    .alone(),
];

/// The program `npm` of Hermes, and the variables with the Node.js that belongs to it.
async fn npm(near: &Live<'_>, base: Fields, is_asked: bool) -> Step<(String, Fields)> {
    if !is_installed(near, "node").await? || !is_installed(near, "npm").await? {
        bring(near, "npm", is_asked, true).await?;
    }
    let all = variables_for(near, &["npm"], base).await?;
    let mut look = Look::new(near).await?;
    let found = look.find(near, package("npm")?, false).await?;
    let found =
        found.ok_or_else(|| install_error("npm", "npm binary is missing after preparation", ""))?;
    let npm = found
        .program
        .ok_or_else(|| install_error("npm", "npm has no executable for this platform", ""))?;
    Ok((text(&npm), all))
}

/// In Windows, this folder has a `python.exe` that only opens a shop. Linux in Windows (WSL) has it in `PATH` too.
fn has_false_python(folder: &str) -> bool {
    let place = Path::new(folder);
    if !place.ends_with("Microsoft/WindowsApps") {
        return false;
    }
    let files = fs::read_dir(place).into_iter().flatten().flatten();
    !files.into_iter().any(|file| {
        let name = file.file_name();
        let name = name.to_string_lossy();
        name.starts_with("python3.") && name.ends_with(".exe")
    })
}

async fn user_path(near: &Live<'_>, path: String) -> Step<String> {
    let own = folders(near).await?;
    if own.is_empty() {
        return Ok(path);
    }
    let mut base = Fields::new();
    base.insert("PATH".into(), "".into());
    let python = variables_for(near, &["python"], base).await?;
    let python = python["PATH"].as_str().unwrap_or_default();
    let python: Vec<_> = python.split(':').collect();
    let mut kept: Vec<_> = path
        .split(':')
        .filter(|folder| !folder.is_empty() && !own.iter().any(|known| known == folder))
        .collect();
    // The Python of Hermes comes before the false one, so that a computer without Python still starts a real one.
    let shop = kept.iter().position(|folder| has_false_python(folder));
    let after = kept.split_off(shop.unwrap_or(kept.len()));
    let (early, late): (Vec<_>, Vec<_>) = own
        .iter()
        .map(String::as_str)
        .partition(|folder| python.contains(folder));
    let mut known = HashSet::new();
    let all = kept.into_iter().chain(early).chain(after).chain(late);
    let all: Vec<_> = all.filter(|folder| known.insert(*folder)).collect();
    Ok(all.join(":"))
}
